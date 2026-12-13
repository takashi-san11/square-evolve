// Gen 21: Basin-Hopping « Ruin-and-Recreate » guidé par les contraintes (cisaillement collectif de bande inclinée, guérison/renucléation d'amas sous stress, téléportation vers cavité) + polissage final couplé L-BFGS (3n+1).
// Préserve 100 % du débit d'exploration soft-core en Phase 1 tout en débloquant les transitions topologiques asymétriques et les rotations collectives en Phase 2.
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use verifier::{Square, TOLERANCE};

static LAST_ITERATIONS: AtomicU64 = AtomicU64::new(0);

/// Returns the total number of sweeps/gradient steps performed across all threads by the most recent [`solve`] call.
pub fn last_iterations() -> u64 {
    LAST_ITERATIONS.load(Ordering::Relaxed)
}

struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9e37_79b9_7f4a_7c15),
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    #[inline]
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    #[inline]
    fn uniform_sym(&mut self, bound: f64) -> f64 {
        (self.next_f64() * 2.0 - 1.0) * bound
    }

    #[inline]
    fn gen_index(&mut self, upper: usize) -> usize {
        (self.next_u64() as usize) % upper
    }
}

#[inline]
fn derive_thread_seed(seed: u64, tid: usize) -> u64 {
    if tid == 0 {
        return seed;
    }
    let mut z = seed.wrapping_add((tid as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[derive(Clone, Copy)]
struct Body {
    x: f64,
    y: f64,
    theta: f64,
    c: f64,
    s: f64,
    h: f64,
    dh: f64,
}

impl Body {
    #[inline]
    fn new(x: f64, y: f64, theta: f64) -> Self {
        let mut b = Self {
            x,
            y,
            theta,
            c: 1.0,
            s: 0.0,
            h: 0.5,
            dh: 0.0,
        };
        b.update_trig();
        b
    }

    #[inline]
    fn update_trig(&mut self) {
        let (s, c) = self.theta.sin_cos();
        self.c = c;
        self.s = s;
        self.h = 0.5 * (c.abs() + s.abs());
        let sc = if c > 0.0 { 1.0 } else if c < 0.0 { -1.0 } else { 0.0 };
        let ss = if s > 0.0 { 1.0 } else if s < 0.0 { -1.0 } else { 0.0 };
        self.dh = 0.5 * (ss * c - sc * s);
    }

    #[inline]
    fn rotate_fast(&mut self, dtheta: f64) {
        if dtheta.abs() < 1e-15 {
            return;
        }
        self.theta += dtheta;
        if dtheta.abs() < 0.025 {
            let dt2 = dtheta * dtheta;
            let cd = 1.0 - 0.5 * dt2 + (1.0 / 24.0) * dt2 * dt2;
            let sd = dtheta * (1.0 - (1.0 / 6.0) * dt2);
            let nc = self.c * cd - self.s * sd;
            let ns = self.s * cd + self.c * sd;
            self.c = nc;
            self.s = ns;
            self.h = 0.5 * (nc.abs() + ns.abs());
            let sc = if nc > 0.0 { 1.0 } else if nc < 0.0 { -1.0 } else { 0.0 };
            let ss = if ns > 0.0 { 1.0 } else if ns < 0.0 { -1.0 } else { 0.0 };
            self.dh = 0.5 * (ss * nc - sc * ns);
        } else {
            self.update_trig();
        }
    }

    #[inline]
    fn to_square(self) -> Square {
        Square::new(self.x, self.y, self.theta)
    }
}

/// Reusable zero-allocation spatial accelerator (1D X-sorted Sweep-and-Prune).
struct SpatialAccel {
    use_sap: bool,
    x_order: Vec<usize>,
    pairs: Vec<(u16, u16)>,
}

impl SpatialAccel {
    fn new(n: usize) -> Self {
        let use_sap = n >= 16;
        Self {
            use_sap,
            x_order: (0..n).collect(),
            pairs: Vec::with_capacity(if use_sap { n * n / 2 } else { 0 }),
        }
    }

    #[inline]
    fn rebuild(&mut self, bodies: &[Body], cutoff: f64) {
        let n = bodies.len();
        for k in 1..n {
            let key = self.x_order[k];
            let kx = bodies[key].x;
            let mut p = k;
            while p > 0 && bodies[self.x_order[p - 1]].x > kx {
                self.x_order[p] = self.x_order[p - 1];
                p -= 1;
            }
            self.x_order[p] = key;
        }

        self.pairs.clear();
        let cutoff_sq = cutoff * cutoff;
        for a in 0..n {
            let ia = self.x_order[a];
            let xa = bodies[ia].x;
            let ya = bodies[ia].y;
            for b in (a + 1)..n {
                let ib = self.x_order[b];
                let dx = bodies[ib].x - xa;
                if dx >= cutoff {
                    break;
                }
                let dy = bodies[ib].y - ya;
                if dy.abs() < cutoff && dx * dx + dy * dy < cutoff_sq {
                    let (lo, hi) = if ia < ib { (ia, ib) } else { (ib, ia) };
                    self.pairs.push((lo as u16, hi as u16));
                }
            }
        }
    }
}

#[inline]
fn sgn_nonzero(v: f64) -> f64 {
    if v >= 0.0 { 1.0 } else { -1.0 }
}

#[inline]
fn sync_all_trig(bodies: &mut [Body]) {
    for b in bodies.iter_mut() {
        b.update_trig();
    }
}

#[inline]
fn safe_clamp(val: f64, lo: f64, hi: f64) -> f64 {
    if lo >= hi {
        0.5 * (lo + hi)
    } else {
        val.clamp(lo, hi)
    }
}

#[inline]
fn angle_mod_90(theta: f64) -> f64 {
    theta.rem_euclid(FRAC_PI_2)
}

#[inline]
fn exact_pair_pen(a: &Body, b: &Body) -> f64 {
    let dx = b.x - a.x;
    let hsum = a.h + b.h;
    if dx.abs() >= hsum {
        return 0.0;
    }
    let dy = b.y - a.y;
    if dy.abs() >= hsum || dx * dx + dy * dy >= 2.0 {
        return 0.0;
    }
    let cos_d = a.c * b.c + a.s * b.s;
    let sin_d = a.s * b.c - a.c * b.s;
    let r = 0.5 * (1.0 + cos_d.abs() + sin_d.abs());
    let d0 = (dx * a.c + dy * a.s).abs();
    let d1 = (-dx * a.s + dy * a.c).abs();
    let d2 = (dx * b.c + dy * b.s).abs();
    let d3 = (-dx * b.s + dy * b.c).abs();
    let pen = r - d0.max(d1).max(d2).max(d3);
    if pen > 0.0 { pen } else { 0.0 }
}

#[inline]
fn bbox_and_side(bodies: &[Body]) -> (f64, f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for b in bodies {
        let x0 = b.x - b.h;
        let x1 = b.x + b.h;
        let y0 = b.y - b.h;
        let y1 = b.y + b.h;
        if x0 < min_x { min_x = x0; }
        if x1 > max_x { max_x = x1; }
        if y0 < min_y { min_y = y0; }
        if y1 > max_y { max_y = y1; }
    }
    let side = (max_x - min_x).max(max_y - min_y);
    (min_x, max_x, min_y, max_y, side)
}

fn recenter_in_box(bodies: &mut [Body], box_l: f64) {
    let (min_x, max_x, min_y, max_y, _) = bbox_and_side(bodies);
    let sx = 0.5 * (box_l - (min_x + max_x));
    let sy = 0.5 * (box_l - (min_y + max_y));
    for b in bodies.iter_mut() {
        b.x += sx;
        b.y += sy;
    }
}

fn max_pair_penetration(bodies: &[Body], sap: &mut SpatialAccel) -> f64 {
    let n = bodies.len();
    let mut max_pen = 0.0_f64;

    if sap.use_sap {
        for k in 1..n {
            let key = sap.x_order[k];
            let kx = bodies[key].x;
            let mut p = k;
            while p > 0 && bodies[sap.x_order[p - 1]].x > kx {
                sap.x_order[p] = sap.x_order[p - 1];
                p -= 1;
            }
            sap.x_order[p] = key;
        }
        const EXACT_CUTOFF: f64 = 1.414_213_65;
        for a_idx in 0..n {
            let i = sap.x_order[a_idx];
            let a = &bodies[i];
            for b_idx in (a_idx + 1)..n {
                let j = sap.x_order[b_idx];
                let b = &bodies[j];
                let dx = b.x - a.x;
                if dx >= EXACT_CUTOFF {
                    break;
                }
                let pen = exact_pair_pen(a, b);
                if pen > max_pen {
                    max_pen = pen;
                }
            }
        }
        return max_pen;
    }

    for i in 0..n {
        let a = &bodies[i];
        for j in (i + 1)..n {
            let pen = exact_pair_pen(a, &bodies[j]);
            if pen > max_pen {
                max_pen = pen;
            }
        }
    }
    max_pen
}

// ============================================================================
// Coupled Continuous L-BFGS Optimizer (Final Polish Phase Only)
// ============================================================================

struct LbfgsWorkspace {
    dim: usize,
    m: usize,
    z: Vec<f64>,
    z_try: Vec<f64>,
    g: Vec<f64>,
    g_prev: Vec<f64>,
    z_prev: Vec<f64>,
    dir: Vec<f64>,
    s_hist: Vec<Vec<f64>>,
    y_hist: Vec<Vec<f64>>,
    rho_hist: Vec<f64>,
    alpha_buf: Vec<f64>,
    sincos_buf: Vec<(f64, f64, f64, f64)>,
}

impl LbfgsWorkspace {
    fn new(n: usize, m: usize) -> Self {
        let dim = 3 * n + 1;
        Self {
            dim,
            m,
            z: vec![0.0; dim],
            z_try: vec![0.0; dim],
            g: vec![0.0; dim],
            g_prev: vec![0.0; dim],
            z_prev: vec![0.0; dim],
            dir: vec![0.0; dim],
            s_hist: (0..m).map(|_| vec![0.0; dim]).collect(),
            y_hist: (0..m).map(|_| vec![0.0; dim]).collect(),
            rho_hist: vec![0.0; m],
            alpha_buf: vec![0.0; m],
            sincos_buf: vec![(1.0, 0.0, 0.5, 0.0); n],
        }
    }
}

fn eval_smooth_objective_and_grad(
    n: usize,
    z: &[f64],
    mu: f64,
    beta: f64,
    sincos_buf: &mut [(f64, f64, f64, f64)],
    grad: &mut [f64],
) -> f64 {
    const EPS_SQ: f64 = 1e-14;
    const EPS: f64 = 1e-7;
    const LN_QUARTER: f64 = -1.386_294_361_119_890_6;

    for v in grad.iter_mut() {
        *v = 0.0;
    }

    let box_l = z[3 * n];
    let mut obj = box_l;
    grad[3 * n] = 1.0;

    for i in 0..n {
        let xi = z[i];
        let yi = z[n + i];
        let thi = z[2 * n + i];
        let (si, ci) = thi.sin_cos();

        let ac = (ci * ci + EPS_SQ).sqrt();
        let as_ = (si * si + EPS_SQ).sqrt();
        let dac = ci / ac;
        let das = si / as_;

        let hi = 0.5 * (ac + as_);
        let dhi = 0.5 * (-dac * si + das * ci);
        sincos_buf[i] = (ci, si, hi, dhi);

        let v_lox = hi - xi;
        if v_lox > 0.0 {
            obj += 0.5 * mu * v_lox * v_lox;
            let gv = mu * v_lox;
            grad[i] -= gv;
            grad[2 * n + i] += gv * dhi;
        }
        let v_hix = xi + hi - box_l;
        if v_hix > 0.0 {
            obj += 0.5 * mu * v_hix * v_hix;
            let gv = mu * v_hix;
            grad[i] += gv;
            grad[2 * n + i] += gv * dhi;
            grad[3 * n] -= gv;
        }
        let v_loy = hi - yi;
        if v_loy > 0.0 {
            obj += 0.5 * mu * v_loy * v_loy;
            let gv = mu * v_loy;
            grad[n + i] -= gv;
            grad[2 * n + i] += gv * dhi;
        }
        let v_hiy = yi + hi - box_l;
        if v_hiy > 0.0 {
            obj += 0.5 * mu * v_hiy * v_hiy;
            let gv = mu * v_hiy;
            grad[n + i] += gv;
            grad[2 * n + i] += gv * dhi;
            grad[3 * n] -= gv;
        }
    }

    let inv_beta = 1.0 / beta;
    let margin_cutoff = 1.45;

    for i in 0..n {
        let xi = z[i];
        let yi = z[n + i];
        let (ci, si, _, _) = sincos_buf[i];

        for j in (i + 1)..n {
            let dx = z[j] - xi;
            if dx.abs() >= margin_cutoff {
                continue;
            }
            let dy = z[n + j] - yi;
            if dy.abs() >= margin_cutoff || dx * dx + dy * dy >= 2.10 {
                continue;
            }

            let (cj, sj, _, _) = sincos_buf[j];

            let cos_d = ci * cj + si * sj;
            let sin_d = si * cj - ci * sj;
            let acos = (cos_d * cos_d + EPS_SQ).sqrt();
            let asin = (sin_d * sin_d + EPS_SQ).sqrt();
            let r_smooth = 0.5 * (1.0 + acos + asin);

            let p0 = dx * ci + dy * si;
            let p1 = -dx * si + dy * ci;
            let p2 = dx * cj + dy * sj;
            let p3 = -dx * sj + dy * cj;

            let s0 = (p0 * p0 + EPS_SQ).sqrt();
            let s1 = (p1 * p1 + EPS_SQ).sqrt();
            let s2 = (p2 * p2 + EPS_SQ).sqrt();
            let s3 = (p3 * p3 + EPS_SQ).sqrt();

            let d0 = s0 - EPS;
            let d1 = s1 - EPS;
            let d2 = s2 - EPS;
            let d3 = s3 - EPS;

            let m = d0.max(d1).max(d2).max(d3);
            if r_smooth - (m + LN_QUARTER * inv_beta) <= 0.0 && r_smooth - m <= -0.02 {
                continue;
            }

            let e0 = (beta * (d0 - m)).exp();
            let e1 = (beta * (d1 - m)).exp();
            let e2 = (beta * (d2 - m)).exp();
            let e3 = (beta * (d3 - m)).exp();
            let sum_e = e0 + e1 + e2 + e3;

            let d_lme = m + (sum_e.ln() + LN_QUARTER) * inv_beta;
            let pen = r_smooth - d_lme;
            if pen <= 0.0 {
                continue;
            }

            obj += 0.5 * mu * pen * pen;
            let g_pen = mu * pen;

            let inv_sum = 1.0 / sum_e;
            let w0 = (e0 * inv_sum) * (p0 / s0);
            let w1 = (e1 * inv_sum) * (p1 / s1);
            let w2 = (e2 * inv_sum) * (p2 / s2);
            let w3 = (e3 * inv_sum) * (p3 / s3);

            let dd_ddx = w0 * ci - w1 * si + w2 * cj - w3 * sj;
            let dd_ddy = w0 * si + w1 * ci + w2 * sj + w3 * cj;
            let dd_dti = w0 * p1 - w1 * p0;
            let dd_dtj = w2 * p3 - w3 * p2;

            let r_phi = 0.5 * (-(cos_d / acos) * sin_d + (sin_d / asin) * cos_d);

            grad[i] += g_pen * dd_ddx;
            grad[j] -= g_pen * dd_ddx;
            grad[n + i] += g_pen * dd_ddy;
            grad[n + j] -= g_pen * dd_ddy;
            grad[2 * n + i] += g_pen * (r_phi - dd_dti);
            grad[2 * n + j] += g_pen * (-r_phi - dd_dtj);
        }
    }

    obj
}

#[allow(clippy::too_many_arguments)]
fn coupled_lbfgs_compress(
    bodies: &mut Vec<Body>,
    cur_best_side: f64,
    lower_bound: f64,
    ws: &mut LbfgsWorkspace,
    sap: &mut SpatialAccel,
    stages: &[(f64, f64, usize)],
    polish_sweeps: usize,
    iterations: &mut u64,
    start: Instant,
    deadline: Duration,
) -> Option<f64> {
    let n = bodies.len();
    let dim = ws.dim;
    let m_cap = ws.m;

    let mut work = bodies.clone();
    recenter_in_box(&mut work, cur_best_side);

    for i in 0..n {
        ws.z[i] = work[i].x;
        ws.z[n + i] = work[i].y;
        ws.z[2 * n + i] = work[i].theta;
    }
    ws.z[3 * n] = cur_best_side;

    for &(mu, beta, max_iters) in stages {
        if start.elapsed() >= deadline {
            break;
        }

        let mut f_cur = eval_smooth_objective_and_grad(
            n,
            &ws.z,
            mu,
            beta,
            &mut ws.sincos_buf,
            &mut ws.g,
        );
        *iterations += 1;

        let mut hist_len = 0usize;
        let mut hist_head = 0usize;

        for _it in 0..max_iters {
            if (_it & 0x1F == 0) && start.elapsed() >= deadline {
                break;
            }

            let mut g_norm2 = 0.0_f64;
            for &gv in &ws.g {
                g_norm2 += gv * gv;
            }
            if !g_norm2.is_finite() || g_norm2 < 1e-22 {
                break;
            }

            ws.dir.copy_from_slice(&ws.g);
            for k in (0..hist_len).rev() {
                let slot = (hist_head + m_cap - 1 - (hist_len - 1 - k)) % m_cap;
                let mut dot = 0.0;
                for d in 0..dim {
                    dot += ws.s_hist[slot][d] * ws.dir[d];
                }
                let a = ws.rho_hist[slot] * dot;
                ws.alpha_buf[k] = a;
                for d in 0..dim {
                    ws.dir[d] -= a * ws.y_hist[slot][d];
                }
            }

            if hist_len > 0 {
                let newest = (hist_head + m_cap - 1) % m_cap;
                let mut sy = 0.0;
                let mut yy = 0.0;
                for d in 0..dim {
                    sy += ws.s_hist[newest][d] * ws.y_hist[newest][d];
                    yy += ws.y_hist[newest][d] * ws.y_hist[newest][d];
                }
                let gamma = if yy > 1e-30 { (sy / yy).clamp(1e-8, 1e4) } else { 1.0 };
                for v in ws.dir.iter_mut() {
                    *v *= gamma;
                }
            } else {
                let scale = (1.0 / g_norm2.sqrt()).min(0.05);
                for v in ws.dir.iter_mut() {
                    *v *= scale;
                }
            }

            for k in 0..hist_len {
                let slot = (hist_head + m_cap - hist_len + k) % m_cap;
                let mut dot = 0.0;
                for d in 0..dim {
                    dot += ws.y_hist[slot][d] * ws.dir[d];
                }
                let b = ws.rho_hist[slot] * dot;
                let diff = ws.alpha_buf[k] - b;
                for d in 0..dim {
                    ws.dir[d] += diff * ws.s_hist[slot][d];
                }
            }

            for v in ws.dir.iter_mut() {
                *v = -*v;
            }

            let mut g_dot_d = 0.0;
            let mut d_inf = 0.0_f64;
            for d in 0..dim {
                g_dot_d += ws.g[d] * ws.dir[d];
                let av = ws.dir[d].abs();
                if av > d_inf {
                    d_inf = av;
                }
            }
            if g_dot_d >= -1e-20 || !d_inf.is_finite() {
                hist_len = 0;
                let scale = (1.0 / g_norm2.sqrt()).min(0.02);
                g_dot_d = 0.0;
                d_inf = 0.0;
                for d in 0..dim {
                    ws.dir[d] = -ws.g[d] * scale;
                    g_dot_d += ws.g[d] * ws.dir[d];
                    d_inf = d_inf.max(ws.dir[d].abs());
                }
            }

            let mut step = if d_inf > 0.12 { 0.12 / d_inf } else { 1.0 };
            ws.z_prev.copy_from_slice(&ws.z);
            ws.g_prev.copy_from_slice(&ws.g);

            let mut accepted = false;
            for _ls in 0..12 {
                for d in 0..dim {
                    ws.z_try[d] = ws.z_prev[d] + step * ws.dir[d];
                }
                ws.z_try[3 * n] = ws.z_try[3 * n].max(lower_bound);

                let f_try = eval_smooth_objective_and_grad(
                    n,
                    &ws.z_try,
                    mu,
                    beta,
                    &mut ws.sincos_buf,
                    &mut ws.g,
                );
                *iterations += 1;

                if f_try.is_finite() && f_try <= f_cur + 1e-4 * step * g_dot_d {
                    ws.z.copy_from_slice(&ws.z_try);
                    f_cur = f_try;
                    accepted = true;
                    break;
                }
                step *= 0.5;
            }

            if !accepted {
                ws.g.copy_from_slice(&ws.g_prev);
                if hist_len > 0 {
                    hist_len = 0;
                    continue;
                } else {
                    break;
                }
            }

            let mut sy = 0.0;
            let mut sn2 = 0.0;
            let mut yn2 = 0.0;
            for d in 0..dim {
                let sd = ws.z[d] - ws.z_prev[d];
                let yd = ws.g[d] - ws.g_prev[d];
                sy += sd * yd;
                sn2 += sd * sd;
                yn2 += yd * yd;
            }
            if sy > 1e-14 * (sn2 * yn2).sqrt() && sy > 1e-28 {
                let slot = hist_head;
                for d in 0..dim {
                    ws.s_hist[slot][d] = ws.z[d] - ws.z_prev[d];
                    ws.y_hist[slot][d] = ws.g[d] - ws.g_prev[d];
                }
                ws.rho_hist[slot] = 1.0 / sy;
                hist_head = (hist_head + 1) % m_cap;
                if hist_len < m_cap {
                    hist_len += 1;
                }
            }
        }
    }

    for i in 0..n {
        if !ws.z[i].is_finite() || !ws.z[n + i].is_finite() || !ws.z[2 * n + i].is_finite() {
            return None;
        }
        work[i] = Body::new(ws.z[i], ws.z[n + i], ws.z[2 * n + i]);
    }
    let target_l = ws.z[3 * n].max(lower_bound);
    recenter_in_box(&mut work, target_l);

    let ok = relax_pbd_polish(
        &mut work,
        sap,
        target_l,
        polish_sweeps,
        iterations,
        start,
        deadline,
    );
    let valid_now = ok || max_pair_penetration(&work, sap) <= TOLERANCE;
    if valid_now {
        let actual_side = bbox_and_side(&work).4;
        if actual_side < cur_best_side - 1e-9 {
            bodies.copy_from_slice(&work);
            return Some(actual_side);
        }
    }
    None
}

// ============================================================================
// Soft-Core & Hard-Core Gauss-Seidel PBD
// ============================================================================

#[inline]
#[allow(clippy::too_many_arguments)]
fn resolve_pair_scaled(
    bodies: &mut [Body],
    i: usize,
    j: usize,
    side_s: f64,
    omega: f64,
    w_rot: f64,
    max_disp: f64,
    max_pair_pen: &mut f64,
) {
    let a = bodies[i];
    let b = bodies[j];
    let dx = b.x - a.x;
    let hsum = side_s * (a.h + b.h);
    if dx.abs() >= hsum {
        return;
    }
    let dy = b.y - a.y;
    if dy.abs() >= hsum || dx * dx + dy * dy >= 2.0 * side_s * side_s {
        return;
    }

    let cos_d = a.c * b.c + a.s * b.s;
    let sin_d = a.s * b.c - a.c * b.s;
    let r = side_s * 0.5 * (1.0 + cos_d.abs() + sin_d.abs());

    let p0 = dx * a.c + dy * a.s;
    let p1 = -dx * a.s + dy * a.c;
    let p2 = dx * b.c + dy * b.s;
    let p3 = -dx * b.s + dy * b.c;

    let d0 = p0.abs();
    let d1 = p1.abs();
    let d2 = p2.abs();
    let d3 = p3.abs();

    let mut axis = 0usize;
    let mut d_max = d0;
    if d1 > d_max { d_max = d1; axis = 1; }
    if d2 > d_max { d_max = d2; axis = 2; }
    if d3 > d_max { d_max = d3; axis = 3; }

    let pen = r - d_max;
    if pen <= 0.0 {
        return;
    }
    if pen > *max_pair_pen {
        *max_pair_pen = pen;
    }

    let s_cos = if cos_d > 0.0 { 1.0 } else if cos_d < 0.0 { -1.0 } else { 0.0 };
    let s_sin = if sin_d > 0.0 { 1.0 } else if sin_d < 0.0 { -1.0 } else { 0.0 };
    let dr_ddelta = side_s * 0.5 * (s_sin * cos_d - s_cos * sin_d);

    let (nx, ny, dd_dta, dd_dtb) = match axis {
        0 => {
            let sg = sgn_nonzero(p0);
            (sg * a.c, sg * a.s, sg * p1, 0.0)
        }
        1 => {
            let sg = sgn_nonzero(p1);
            (-sg * a.s, sg * a.c, -sg * p0, 0.0)
        }
        2 => {
            let sg = sgn_nonzero(p2);
            (sg * b.c, sg * b.s, 0.0, sg * p3)
        }
        _ => {
            let sg = sgn_nonzero(p3);
            (-sg * b.s, sg * b.c, 0.0, -sg * p2)
        }
    };

    let ga = dd_dta - dr_ddelta;
    let gb = dd_dtb + dr_ddelta;
    let denom = 2.0 + w_rot * (ga * ga + gb * gb);
    let eff_pen = if pen > max_disp { max_disp } else { pen };
    let lambda = omega * eff_pen / denom;

    bodies[i].x -= lambda * nx;
    bodies[i].y -= lambda * ny;
    bodies[i].rotate_fast((lambda * w_rot * ga).clamp(-0.18, 0.18));

    bodies[j].x += lambda * nx;
    bodies[j].y += lambda * ny;
    bodies[j].rotate_fast((lambda * w_rot * gb).clamp(-0.18, 0.18));
}

#[allow(clippy::too_many_arguments)]
fn pbd_sweep_scaled(
    bodies: &mut [Body],
    sap: &SpatialAccel,
    box_l: f64,
    side_s: f64,
    omega: f64,
    w_rot: f64,
    wall_rot_scale: f64,
    max_disp: f64,
    reverse: bool,
) -> (f64, f64) {
    let w_wall_rot = w_rot * wall_rot_scale;
    let n = bodies.len();
    let mut max_pair_pen = 0.0_f64;
    let mut max_wall_pen = 0.0_f64;

    if sap.use_sap {
        if reverse {
            for &(lo, hi) in sap.pairs.iter().rev() {
                resolve_pair_scaled(
                    bodies,
                    lo as usize,
                    hi as usize,
                    side_s,
                    omega,
                    w_rot,
                    max_disp,
                    &mut max_pair_pen,
                );
            }
        } else {
            for &(lo, hi) in &sap.pairs {
                resolve_pair_scaled(
                    bodies,
                    lo as usize,
                    hi as usize,
                    side_s,
                    omega,
                    w_rot,
                    max_disp,
                    &mut max_pair_pen,
                );
            }
        }
    } else {
        for step_i in 0..n {
            let i = if reverse { n - 1 - step_i } else { step_i };
            for j in (i + 1)..n {
                resolve_pair_scaled(
                    bodies,
                    i,
                    j,
                    side_s,
                    omega,
                    w_rot,
                    max_disp,
                    &mut max_pair_pen,
                );
            }
        }
    }

    for b in bodies.iter_mut() {
        let hs = side_s * b.h;
        let dhs = side_s * b.dh;
        let denom_w = 1.0 + w_wall_rot * dhs * dhs;

        let v_lo_x = hs - b.x;
        if v_lo_x > 0.0 {
            if v_lo_x > max_wall_pen { max_wall_pen = v_lo_x; }
            let lam = omega * v_lo_x / denom_w;
            b.x += lam;
            b.rotate_fast(-(lam * w_wall_rot * dhs).clamp(-0.18, 0.18));
        }
        let v_hi_x = b.x + hs - box_l;
        if v_hi_x > 0.0 {
            if v_hi_x > max_wall_pen { max_wall_pen = v_hi_x; }
            let lam = omega * v_hi_x / denom_w;
            b.x -= lam;
            b.rotate_fast(-(lam * w_wall_rot * dhs).clamp(-0.18, 0.18));
        }

        let hs2 = side_s * b.h;
        let dhs2 = side_s * b.dh;
        let denom_w2 = 1.0 + w_wall_rot * dhs2 * dhs2;

        let v_lo_y = hs2 - b.y;
        if v_lo_y > 0.0 {
            if v_lo_y > max_wall_pen { max_wall_pen = v_lo_y; }
            let lam = omega * v_lo_y / denom_w2;
            b.y += lam;
            b.rotate_fast(-(lam * w_wall_rot * dhs2).clamp(-0.18, 0.18));
        }
        let v_hi_y = b.y + hs2 - box_l;
        if v_hi_y > 0.0 {
            if v_hi_y > max_wall_pen { max_wall_pen = v_hi_y; }
            let lam = omega * v_hi_y / denom_w2;
            b.y -= lam;
            b.rotate_fast(-(lam * w_wall_rot * dhs2).clamp(-0.18, 0.18));
        }
    }

    (max_pair_pen, max_wall_pen)
}

#[inline]
fn pbd_sweep(
    bodies: &mut [Body],
    sap: &SpatialAccel,
    box_l: f64,
    omega: f64,
    wall_rot_scale: f64,
    reverse: bool,
) -> (f64, f64) {
    pbd_sweep_scaled(bodies, sap, box_l, 1.0, omega, 2.5, wall_rot_scale, 10.0, reverse)
}

#[allow(clippy::too_many_arguments)]
fn soft_core_growth_ramp(
    bodies: &mut [Body],
    sap: &mut SpatialAccel,
    init_box: f64,
    target_box: f64,
    s_start: f64,
    ramp_sweeps: usize,
    omega: f64,
    iterations: &mut u64,
    start: Instant,
    deadline: Duration,
) {
    for sw in 0..ramp_sweeps {
        if sap.use_sap && (sw & 7 == 0) {
            sap.rebuild(bodies, 1.78);
        }
        if sw & 0x1F == 0 {
            sync_all_trig(bodies);
            if sw & 0x7F == 0 && start.elapsed() >= deadline {
                break;
            }
        }
        *iterations += 1;

        let frac = (sw + 1) as f64 / ramp_sweeps as f64;
        let growth_t = (frac / 0.88).min(1.0);
        let side_s = s_start + (1.0 - s_start) * growth_t;
        let cur_box = init_box - frac * (init_box - target_box);

        let max_disp = if growth_t < 0.85 {
            0.025 + 0.30 * growth_t * growth_t
        } else {
            10.0
        };
        let w_rot = 3.4 - 0.9 * growth_t;
        let wall_rot = 0.25 + 0.75 * frac;

        pbd_sweep_scaled(
            bodies,
            sap,
            cur_box,
            side_s,
            omega,
            w_rot,
            wall_rot,
            max_disp,
            (sw & 1) == 1,
        );
    }
    sync_all_trig(bodies);
    recenter_in_box(bodies, target_box);
}

fn relax_pbd(
    bodies: &mut [Body],
    sap: &mut SpatialAccel,
    box_l: f64,
    max_sweeps: usize,
    iterations: &mut u64,
    start: Instant,
    deadline: Duration,
) -> bool {
    let n = bodies.len();
    let large_n = n >= 16;
    let scale = (n as f64 / 11.0).max(1.0);
    let stag_warmup = (240.0 * scale) as usize;
    let stag_pen_floor = if large_n { 0.015 } else { 0.008 };
    let stag_ratio = if large_n { 0.995 } else { 0.990 };
    let stag_limit = if large_n { 5 } else { 4 };

    let mut prev_pen = f64::INFINITY;
    let mut stagnant = 0usize;

    for sweep in 0..max_sweeps {
        if sap.use_sap && (sweep & 7 == 0) {
            let cutoff = if sweep < 32 { 1.85 } else { 1.68 };
            sap.rebuild(bodies, cutoff);
        }
        if sweep & 0x1F == 0 {
            sync_all_trig(bodies);
            if sweep & 0x7F == 0 && start.elapsed() >= deadline {
                break;
            }
        }
        *iterations += 1;

        let omega = if large_n {
            if sweep < max_sweeps * 2 / 5 {
                0.96
            } else if sweep < max_sweeps * 3 / 4 {
                0.84
            } else {
                0.72
            }
        } else if sweep < 80 {
            0.85
        } else {
            0.72
        };

        let (max_pair_pen, max_wall_pen) =
            pbd_sweep(bodies, sap, box_l, omega, 1.0, (sweep & 1) == 1);

        if max_pair_pen <= TOLERANCE && max_wall_pen <= 1e-8 {
            sync_all_trig(bodies);
            if max_pair_penetration(bodies, sap) <= TOLERANCE {
                return true;
            }
            if sap.use_sap {
                sap.rebuild(bodies, 1.75);
            }
        }

        if sweep > stag_warmup && (sweep & 0x3F) == 0 {
            let cur_pen = max_pair_pen.max(max_wall_pen);
            if cur_pen > stag_pen_floor && cur_pen > prev_pen * stag_ratio {
                stagnant += 1;
                if stagnant >= stag_limit {
                    break;
                }
            } else {
                stagnant = 0;
            }
            prev_pen = cur_pen;
        }
    }

    sync_all_trig(bodies);
    max_pair_penetration(bodies, sap) <= TOLERANCE && bbox_and_side(bodies).4 <= box_l + 1e-7
}

fn relax_pbd_polish(
    bodies: &mut [Body],
    sap: &mut SpatialAccel,
    box_l: f64,
    max_sweeps: usize,
    iterations: &mut u64,
    start: Instant,
    budget: Duration,
) -> bool {
    let half = max_sweeps / 2;
    let three_quarters = (max_sweeps * 3) / 4;

    for sweep in 0..max_sweeps {
        if sap.use_sap && (sweep & 7 == 0) {
            sap.rebuild(bodies, 1.65);
        }
        if sweep & 0x1F == 0 {
            sync_all_trig(bodies);
            if sweep & 0x7F == 0 && start.elapsed() >= budget {
                break;
            }
        }
        *iterations += 1;

        let omega = if sweep < half {
            1.05
        } else if sweep < three_quarters {
            0.82
        } else {
            0.60
        };
        let (max_pair_pen, max_wall_pen) =
            pbd_sweep(bodies, sap, box_l, omega, 1.0, (sweep & 1) == 1);

        if max_pair_pen <= TOLERANCE && max_wall_pen <= 1e-9 {
            sync_all_trig(bodies);
            if max_pair_penetration(bodies, sap) <= TOLERANCE {
                return true;
            }
            if sap.use_sap {
                sap.rebuild(bodies, 1.72);
            }
        }
    }

    sync_all_trig(bodies);
    max_pair_penetration(bodies, sap) <= TOLERANCE && bbox_and_side(bodies).4 <= box_l + 1e-8
}

// ============================================================================
// Stress-Guided Ruin-and-Recreate Basin-Hopping Operators
// ============================================================================

/// Probes contact + wall stress on a copy squeezed slightly below `base_side`
/// and detects the dominant off-axis crystal angle (if any).
fn probe_stress_and_dominant_tilt(
    base_bodies: &[Body],
    base_side: f64,
    lower_bound: f64,
    probe_buf: &mut [Body],
    stresses: &mut [f64],
    sap: &mut SpatialAccel,
    iterations: &mut u64,
) -> Option<f64> {
    let n = base_bodies.len();
    probe_buf.copy_from_slice(base_bodies);
    let probe_l = (base_side - 0.018).max(lower_bound);
    recenter_in_box(probe_buf, probe_l);

    if sap.use_sap {
        sap.rebuild(probe_buf, 1.72);
    }
    for sw in 0..20 {
        *iterations += 1;
        pbd_sweep(probe_buf, sap, probe_l, 0.82, 1.0, (sw & 1) == 1);
    }
    sync_all_trig(probe_buf);

    for s in stresses.iter_mut() {
        *s = 0.0;
    }
    for i in 0..n {
        let a = &probe_buf[i];
        stresses[i] += (a.h - a.x).max(0.0)
            + (a.x + a.h - probe_l).max(0.0)
            + (a.h - a.y).max(0.0)
            + (a.y + a.h - probe_l).max(0.0);
        for j in (i + 1)..n {
            let pen = exact_pair_pen(a, &probe_buf[j]);
            if pen > 0.0 {
                stresses[i] += pen;
                stresses[j] += pen;
            }
        }
    }

    // Circular mean of tilted angles in (0.10, pi/2 - 0.10) via 4*theta doubling
    let mut sum_sin = 0.0_f64;
    let mut sum_cos = 0.0_f64;
    let mut tilted_cnt = 0usize;
    for b in base_bodies {
        let a90 = angle_mod_90(b.theta);
        if a90 > 0.10 && a90 < FRAC_PI_2 - 0.10 {
            let (s4, c4) = (4.0 * a90).sin_cos();
            sum_sin += s4;
            sum_cos += c4;
            tilted_cnt += 1;
        }
    }
    if tilted_cnt >= 2 {
        let mean4 = sum_sin.atan2(sum_cos).rem_euclid(std::f64::consts::TAU);
        Some(0.25 * mean4)
    } else {
        None
    }
}

/// Applies one of three targeted Ruin-and-Recreate macro-moves to escape topological traps
/// (e.g. symmetric 45° basins or single-square crystal dislocations), followed by a soft-core growth anneal.
#[allow(clippy::too_many_arguments)]
fn apply_ruin_and_recreate(
    bodies: &mut [Body],
    base_bodies: &[Body],
    base_side: f64,
    screen_target: f64,
    lower_bound: f64,
    hop_idx: usize,
    probe_buf: &mut [Body],
    stresses: &mut [f64],
    sap: &mut SpatialAccel,
    anneal_sweeps: usize,
    rng: &mut Rng,
    iterations: &mut u64,
    start: Instant,
    deadline: Duration,
) {
    let n = bodies.len();
    bodies.copy_from_slice(base_bodies);
    let inflate_box = screen_target + 0.04;
    recenter_in_box(bodies, inflate_box);

    let dom_tilt = probe_stress_and_dominant_tilt(
        base_bodies,
        base_side,
        lower_bound,
        probe_buf,
        stresses,
        sap,
        iterations,
    );

    let op = match (hop_idx % 3, dom_tilt) {
        (0, Some(_)) => 0, // Coherent tilted-domain shear + boundary recruitment
        (1, _) | (0, None) => 1, // Stress-hotspot cluster ruin & crystal healing/re-nucleation
        _ => 2,            // Stressed-square void teleportation
    };

    match op {
        0 => {
            // Operator 0: Coherent Tilted-Domain Shear & Boundary Recruitment
            let mean_alpha = dom_tilt.unwrap_or(FRAC_PI_4);
            let mut tilted_indices: Vec<usize> = Vec::with_capacity(n);
            let mut axis_indices: Vec<usize> = Vec::with_capacity(n);
            let mut cx = 0.0;
            let mut cy = 0.0;

            for (i, b) in bodies.iter().enumerate() {
                let a90 = angle_mod_90(b.theta);
                if a90 > 0.10 && a90 < FRAC_PI_2 - 0.10 {
                    tilted_indices.push(i);
                    cx += b.x;
                    cy += b.y;
                } else {
                    axis_indices.push(i);
                }
            }

            let t_cnt = tilted_indices.len().max(1) as f64;
            cx /= t_cnt;
            cy /= t_cnt;

            // Collective angle shift: 30% snap toward 45°, 70% explore sheared angles (+-13 deg)
            let d_alpha = if rng.next_f64() < 0.30 {
                (FRAC_PI_4 - mean_alpha) + rng.uniform_sym(0.04)
            } else {
                rng.uniform_sym(0.23)
            };
            let (s_half, c_half) = (0.45 * d_alpha).sin_cos();

            for &idx in &tilted_indices {
                let rx = bodies[idx].x - cx;
                let ry = bodies[idx].y - cy;
                let nx = safe_clamp(cx + rx * c_half - ry * s_half + rng.uniform_sym(0.04), 0.5, inflate_box - 0.5);
                let ny = safe_clamp(cy + rx * s_half + ry * c_half + rng.uniform_sym(0.04), 0.5, inflate_box - 0.5);
                bodies[idx] = Body::new(nx, ny, bodies[idx].theta + d_alpha + rng.uniform_sym(0.03));
            }

            // Recruit 0..=2 closest axis-aligned boundary squares into the tilted domain (changes domain partition!)
            if !axis_indices.is_empty() && rng.next_f64() < 0.70 {
                axis_indices.sort_by(|&a, &b| {
                    let da = (bodies[a].x - cx).powi(2) + (bodies[a].y - cy).powi(2);
                    let db = (bodies[b].x - cx).powi(2) + (bodies[b].y - cy).powi(2);
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                });
                let recruit = (1 + rng.gen_index(2)).min(axis_indices.len());
                let target_th = (mean_alpha + d_alpha).rem_euclid(FRAC_PI_2);
                for &idx in axis_indices.iter().take(recruit) {
                    let nx = safe_clamp(bodies[idx].x + 0.15 * (cx - bodies[idx].x) + rng.uniform_sym(0.08), 0.5, inflate_box - 0.5);
                    let ny = safe_clamp(bodies[idx].y + 0.15 * (cy - bodies[idx].y) + rng.uniform_sym(0.08), 0.5, inflate_box - 0.5);
                    bodies[idx] = Body::new(nx, ny, target_th + rng.uniform_sym(0.05));
                }
            }
        }
        1 => {
            // Operator 1: Stress-Hotspot Cluster Ruin & Crystal Healing / Re-Nucleation
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| stresses[b].partial_cmp(&stresses[a]).unwrap_or(std::cmp::Ordering::Equal));
            let hub = order[rng.gen_index(3.min(n))];
            let (hx, hy) = (bodies[hub].x, bodies[hub].y);

            let mut neighbors: Vec<(f64, usize)> = (0..n)
                .map(|j| ((bodies[j].x - hx).powi(2) + (bodies[j].y - hy).powi(2), j))
                .collect();
            neighbors.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

            let k = (3 + rng.gen_index(4)).min(n);
            let roll = rng.next_f64();
            let target_theta = if roll < 0.38 {
                // Heal dislocation to dominant tilted crystal angle (if present) or fresh tilt
                dom_tilt.unwrap_or_else(|| 0.25 + rng.next_f64() * (FRAC_PI_2 - 0.50))
            } else if roll < 0.62 {
                // Heal to axis-aligned crystal
                0.0
            } else {
                // Nucleate a fresh tilted micro-domain angle
                0.20 + rng.next_f64() * (FRAC_PI_2 - 0.40)
            };

            for &(_, idx) in neighbors.iter().take(k) {
                let nx = safe_clamp(bodies[idx].x + rng.uniform_sym(0.22), 0.5, inflate_box - 0.5);
                let ny = safe_clamp(bodies[idx].y + rng.uniform_sym(0.22), 0.5, inflate_box - 0.5);
                bodies[idx] = Body::new(nx, ny, target_theta + rng.uniform_sym(0.06));
            }
        }
        _ => {
            // Operator 2: Stressed-Square Void Teleportation
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| stresses[b].partial_cmp(&stresses[a]).unwrap_or(std::cmp::Ordering::Equal));
            let target_idx = order[rng.gen_index(2.min(n))];

            let margin = 0.52;
            let span = (inflate_box - 2.0 * margin).max(0.1);
            let mut best_cand = bodies[target_idx];
            let mut best_pen = f64::INFINITY;

            for sample in 0..24 {
                let cx = margin + rng.next_f64() * span;
                let cy = margin + rng.next_f64() * span;
                let cth = match sample % 3 {
                    0 => rng.uniform_sym(0.03),
                    1 => dom_tilt.unwrap_or(FRAC_PI_4) + rng.uniform_sym(0.04),
                    _ => rng.next_f64() * FRAC_PI_2,
                };
                let cand = Body::new(cx, cy, cth);
                let mut pen = (cand.h - cand.x).max(0.0)
                    + (cand.x + cand.h - inflate_box).max(0.0)
                    + (cand.h - cand.y).max(0.0)
                    + (cand.y + cand.h - inflate_box).max(0.0);
                for (j, other) in bodies.iter().enumerate() {
                    if j != target_idx {
                        pen += exact_pair_pen(&cand, other);
                    }
                }
                if pen < best_pen {
                    best_pen = pen;
                    best_cand = cand;
                }
            }
            bodies[target_idx] = best_cand;
        }
    }

    // Soft-core re-growth anneal from 0.86 -> 1.00 so the modified region meshes without T-junction locking.
    let omega = if n >= 16 { 0.90 } else { 0.84 };
    soft_core_growth_ramp(
        bodies,
        sap,
        inflate_box,
        screen_target,
        0.86,
        anneal_sweeps,
        omega,
        iterations,
        start,
        deadline,
    );
}

// ============================================================================
// Parametric Structural & Stochastic Multi-Domain Initializers
// ============================================================================

fn apply_random_d4_symmetry(bodies: &mut [Body], init_box: f64, rng: &mut Rng) {
    let flip_x = (rng.next_u64() & 1) != 0;
    let flip_y = (rng.next_u64() & 2) != 0;
    let swap_xy = (rng.next_u64() & 4) != 0;

    for b in bodies.iter_mut() {
        let mut x = b.x;
        let mut y = b.y;
        let mut th = b.theta;
        if flip_x {
            x = init_box - x;
            th = -th;
        }
        if flip_y {
            y = init_box - y;
            th = -th;
        }
        if swap_xy {
            std::mem::swap(&mut x, &mut y);
            th = FRAC_PI_2 - th;
        }
        *b = Body::new(x, y, th);
    }
}

fn init_diagonal_staircases_and_band(bodies: &mut [Body], init_box: f64, cols: usize, rng: &mut Rng) {
    let n = bodies.len();
    let max_k = cols.saturating_sub(2).max(1);

    let pick_depth = |r: &mut Rng| -> usize {
        if max_k >= 2 && r.next_f64() < 0.78 {
            (max_k - 1) + r.gen_index(2)
        } else {
            r.gen_index(max_k + 1)
        }
    };
    let k1 = pick_depth(rng);
    let k2 = pick_depth(rng);

    let sp = 1.003;
    let mut placed = 0usize;

    let trim1 = k1 >= 2 && rng.next_f64() < 0.30;
    let trim2 = k2 >= 2 && rng.next_f64() < 0.30;

    'bl: for iy in 0..k1 {
        let row_len = k1 - iy;
        for ix in 0..row_len {
            if placed + 1 >= n {
                break 'bl;
            }
            if trim1 && iy == k1 - 1 && ix == 0 {
                continue;
            }
            let x = 0.502 + ix as f64 * sp + rng.uniform_sym(0.008);
            let y = 0.502 + iy as f64 * sp + rng.uniform_sym(0.008);
            bodies[placed] = Body::new(x, y, rng.uniform_sym(0.02));
            placed += 1;
        }
    }

    'tr: for iy in 0..k2 {
        let row_len = k2 - iy;
        for ix in 0..row_len {
            if placed + 1 >= n {
                break 'tr;
            }
            if trim2 && iy == k2 - 1 && ix == 0 {
                continue;
            }
            let x = init_box - 0.502 - ix as f64 * sp + rng.uniform_sym(0.008);
            let y = init_box - 0.502 - iy as f64 * sp + rng.uniform_sym(0.008);
            bodies[placed] = Body::new(x, y, rng.uniform_sym(0.02));
            placed += 1;
        }
    }

    let n_rem = n - placed;
    if n_rem > 0 {
        let s_lo = k1 as f64 + 1.0;
        let s_hi = (2.0 * init_box - (k2 as f64 + 1.0)).max(s_lo + 0.4);
        let s_mid = 0.5 * (s_lo + s_hi);

        let alpha = if rng.next_f64() < 0.65 {
            FRAC_PI_4 + rng.uniform_sym(0.24)
        } else {
            0.20 + rng.next_f64() * (FRAC_PI_2 - 0.40)
        };
        let (sa, ca) = alpha.sin_cos();
        let (ux, uy) = (-sa, ca);
        let (vx, vy) = (ca, sa);

        let w_chan = ((s_hi - s_lo) / std::f64::consts::SQRT_2).max(0.9);
        let est_rows = (w_chan.round() as usize).clamp(1, n_rem);
        let b_rows = match rng.gen_index(3) {
            0 => est_rows.saturating_sub(1).max(1),
            1 => est_rows,
            _ => (est_rows + 1).min(n_rem),
        };

        let sp_v = 1.01;
        let box_center = 0.5 * init_box;
        let base_shift_v = (s_mid - init_box) / std::f64::consts::SQRT_2;
        let eff_half = (0.5 * init_box - 0.65).max(0.5);

        let mut row_weights = vec![0.0_f64; b_rows];
        let mut row_gv = vec![0.0_f64; b_rows];
        let mut weight_sum = 0.0_f64;
        for r in 0..b_rows {
            let gv = base_shift_v + (r as f64 - 0.5 * (b_rows - 1) as f64) * sp_v;
            row_gv[r] = gv;
            let chord = (2.0 * std::f64::consts::SQRT_2 * eff_half - 2.0 * gv.abs()).max(0.8);
            row_weights[r] = chord;
            weight_sum += chord;
        }

        let mut row_counts = vec![0usize; b_rows];
        let mut assigned = 0usize;
        for r in 0..b_rows {
            let cnt = ((n_rem as f64) * row_weights[r] / weight_sum).floor() as usize;
            row_counts[r] = cnt;
            assigned += cnt;
        }
        while assigned < n_rem {
            let mut best_r = 0;
            let mut best_gap = f64::NEG_INFINITY;
            for r in 0..b_rows {
                let ideal = (n_rem as f64) * row_weights[r] / weight_sum;
                let gap = ideal - row_counts[r] as f64;
                if gap > best_gap {
                    best_gap = gap;
                    best_r = r;
                }
            }
            row_counts[best_r] += 1;
            assigned += 1;
        }

        let sp_u = 1.005;
        let stagger = rng.uniform_sym(0.35);
        let mut idx = placed;

        for r in 0..b_rows {
            let len_r = row_counts[r];
            if len_r == 0 {
                continue;
            }
            let gv = row_gv[r];
            let rcx = box_center + gv * vx;
            let rcy = box_center + gv * vy;
            let row_shift = (r as f64 - 0.5 * (b_rows - 1) as f64) * stagger;

            for c in 0..len_r {
                let gu = (c as f64 - 0.5 * (len_r - 1) as f64) * sp_u + row_shift;
                let th = alpha + rng.uniform_sym(0.035);
                let h_est = 0.5 * (th.cos().abs() + th.sin().abs());
                let raw_x = rcx + gu * ux + rng.uniform_sym(0.02);
                let raw_y = rcy + gu * uy + rng.uniform_sym(0.02);
                let x = safe_clamp(raw_x, h_est, init_box - h_est);
                let y = safe_clamp(raw_y, h_est, init_box - h_est);
                bodies[idx] = Body::new(x, y, th);
                idx += 1;
            }
        }
    }

    apply_random_d4_symmetry(bodies, init_box, rng);
}

fn init_frame_and_tilted_cavity(bodies: &mut [Body], init_box: f64, cols: usize, rng: &mut Rng) {
    let n = bodies.len();
    let max_span = cols.saturating_sub(2).max(1);

    let r_bot = rng.gen_index(max_span.min(2) + 1);
    let r_top = if r_bot < max_span && rng.next_f64() < 0.40 { 1 } else { 0 };
    let c_left = rng.gen_index(max_span.min(2) + 1);
    let c_right = if c_left < max_span && rng.next_f64() < 0.40 { 1 } else { 0 };

    let (r_bot, c_left) = if r_bot + r_top + c_left + c_right == 0 {
        (1, 1.min(max_span))
    } else {
        (r_bot, c_left)
    };

    let side_cap = cols.saturating_sub(1).max(1);
    let sp = ((init_box - 1.0) / (side_cap.saturating_sub(1).max(1) as f64)).clamp(1.002, 1.12);
    let mut placed = 0usize;

    for iy in 0..r_bot {
        for ix in 0..side_cap {
            if placed + 1 >= n { break; }
            let x = 0.502 + ix as f64 * sp.min(1.03);
            let y = 0.502 + iy as f64 * 1.004;
            if x <= init_box - 0.49 {
                bodies[placed] = Body::new(x, y, rng.uniform_sym(0.02));
                placed += 1;
            }
        }
    }
    for iy in 0..r_top {
        for ix in 0..side_cap {
            if placed + 1 >= n { break; }
            let x = init_box - 0.502 - ix as f64 * sp.min(1.03);
            let y = init_box - 0.502 - iy as f64 * 1.004;
            if x >= 0.49 {
                bodies[placed] = Body::new(x, y, rng.uniform_sym(0.02));
                placed += 1;
            }
        }
    }
    let y_start = r_bot as f64 * 1.004 + 0.502;
    let y_end = init_box - r_top as f64 * 1.004 - 0.502;
    for ix in 0..c_left {
        let mut y = y_start;
        while y <= y_end + 0.02 && placed + 1 < n {
            let x = 0.502 + ix as f64 * 1.004;
            bodies[placed] = Body::new(x, y, rng.uniform_sym(0.02));
            placed += 1;
            y += 1.01;
        }
    }
    for ix in 0..c_right {
        let mut y = y_start;
        while y <= y_end + 0.02 && placed + 1 < n {
            let x = init_box - 0.502 - ix as f64 * 1.004;
            bodies[placed] = Body::new(x, y, rng.uniform_sym(0.02));
            placed += 1;
            y += 1.01;
        }
    }

    let n_rem = n - placed;
    if n_rem > 0 {
        let cav_x0 = c_left as f64 * 1.004;
        let cav_x1 = init_box - c_right as f64 * 1.004;
        let cav_y0 = r_bot as f64 * 1.004;
        let cav_y1 = init_box - r_top as f64 * 1.004;

        let dual_domain = n_rem >= 6 && rng.next_f64() < 0.45;
        let domains: [(usize, f64, f64); 2] = if dual_domain {
            let n1 = n_rem / 2;
            let n2 = n_rem - n1;
            if (cav_x1 - cav_x0) >= (cav_y1 - cav_y0) {
                let xm = 0.5 * (cav_x0 + cav_x1);
                [
                    (n1, 0.5 * (cav_x0 + xm), 0.5 * (cav_y0 + cav_y1)),
                    (n2, 0.5 * (xm + cav_x1), 0.5 * (cav_y0 + cav_y1)),
                ]
            } else {
                let ym = 0.5 * (cav_y0 + cav_y1);
                [
                    (n1, 0.5 * (cav_x0 + cav_x1), 0.5 * (cav_y0 + ym)),
                    (n2, 0.5 * (cav_x0 + cav_x1), 0.5 * (ym + cav_y1)),
                ]
            }
        } else {
            [(n_rem, 0.5 * (cav_x0 + cav_x1), 0.5 * (cav_y0 + cav_y1)), (0, 0.0, 0.0)]
        };

        let mut idx = placed;
        for &(cnt, dcx, dcy) in &domains {
            if cnt == 0 {
                continue;
            }
            let alpha = 0.18 + rng.next_f64() * (FRAC_PI_2 - 0.36);
            let (sa, ca) = alpha.sin_cos();
            let gcols = if cnt >= 4 && rng.next_f64() < 0.40 {
                2
            } else {
                (cnt as f64).sqrt().ceil() as usize
            };
            let grows = cnt.div_ceil(gcols);
            let l_sp = 1.015;
            let stag = rng.uniform_sym(0.30);

            for k in 0..cnt {
                let col = k % gcols;
                let row = k / gcols;
                let gx = (col as f64 - 0.5 * (gcols - 1) as f64) * l_sp + (row as f64) * stag;
                let gy = (row as f64 - 0.5 * (grows - 1) as f64) * l_sp;
                let rx = gx * ca - gy * sa;
                let ry = gx * sa + gy * ca;
                let th = alpha + rng.uniform_sym(0.04);
                let h_est = 0.5 * (th.cos().abs() + th.sin().abs());
                let x = safe_clamp(dcx + rx + rng.uniform_sym(0.03), cav_x0 + h_est * 0.7, cav_x1 - h_est * 0.7);
                let y = safe_clamp(dcy + ry + rng.uniform_sym(0.03), cav_y0 + h_est * 0.7, cav_y1 - h_est * 0.7);
                let x = safe_clamp(x, h_est, init_box - h_est);
                let y = safe_clamp(y, h_est, init_box - h_est);
                bodies[idx] = Body::new(x, y, th);
                idx += 1;
            }
        }
    }

    apply_random_d4_symmetry(bodies, init_box, rng);
}

fn init_vacancy_sheared_grid(bodies: &mut [Body], init_box: f64, cols: usize, rng: &mut Rng) {
    let n = bodies.len();
    let total_cells = cols * cols;
    let sp = ((init_box - 1.0) / (cols.saturating_sub(1).max(1) as f64)).max(0.85);

    let vx = rng.next_f64() * (cols as f64 - 1.0);
    let vy = rng.next_f64() * (cols as f64 - 1.0);
    let mut cells: Vec<(f64, usize, usize)> = Vec::with_capacity(total_cells);
    for iy in 0..cols {
        for ix in 0..cols {
            let dx = ix as f64 - vx;
            let dy = iy as f64 - vy;
            let dist2 = dx * dx + dy * dy + rng.uniform_sym(0.25);
            cells.push((dist2, ix, iy));
        }
    }
    cells.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let shear_alpha = 0.22 + rng.next_f64() * (FRAC_PI_2 - 0.44);
    let cavity_rad_sq = ((total_cells.saturating_sub(n) as f64) * 1.65).max(2.2);

    for (idx, &(dist2, ix, iy)) in cells.iter().take(n).enumerate() {
        let base_x = 0.5 + ix as f64 * sp;
        let base_y = 0.5 + iy as f64 * sp;
        let th = if dist2 < cavity_rad_sq * 2.2 {
            shear_alpha + rng.uniform_sym(0.08)
        } else {
            rng.uniform_sym(0.04)
        };
        let h_est = 0.5 * (th.cos().abs() + th.sin().abs());
        let x = safe_clamp(base_x + rng.uniform_sym(0.05), h_est, init_box - h_est);
        let y = safe_clamp(base_y + rng.uniform_sym(0.05), h_est, init_box - h_est);
        bodies[idx] = Body::new(x, y, th);
    }

    apply_random_d4_symmetry(bodies, init_box, rng);
}

fn init_diverse_layout(bodies: &mut [Body], init_box: f64, cols: usize, mode: usize, rng: &mut Rng) {
    let n = bodies.len();
    let margin = 0.5;
    let span = (init_box - 2.0 * margin).max(0.1);

    match mode {
        0 => {
            let max_tilted = ((n as f64 * 0.65).ceil() as usize).max(1).min(n);
            let n_tilted = 1 + rng.gen_index(max_tilted);
            let alpha = 0.30 + rng.next_f64() * (FRAC_PI_2 - 0.60);
            for (i, b) in bodies.iter_mut().enumerate() {
                let x = margin + rng.next_f64() * span;
                let y = margin + rng.next_f64() * span;
                let theta = if i < n_tilted {
                    alpha + rng.uniform_sym(0.10)
                } else {
                    rng.uniform_sym(0.08)
                };
                *b = Body::new(x, y, theta);
            }
        }
        1 => {
            let max_tilted = ((n as f64 * 0.60).ceil() as usize).max(1).min(n);
            let n_tilted = 1 + rng.gen_index(max_tilted);
            let alpha = 0.35 + rng.next_f64() * (FRAC_PI_2 - 0.70);
            let cx = margin + (0.25 + 0.5 * rng.next_f64()) * span;
            let cy = margin + (0.25 + 0.5 * rng.next_f64()) * span;
            let cluster_rad = (n_tilted as f64).sqrt() * 0.55;

            for (i, b) in bodies.iter_mut().enumerate() {
                if i < n_tilted {
                    let x = (cx + rng.uniform_sym(cluster_rad)).clamp(margin, init_box - margin);
                    let y = (cy + rng.uniform_sym(cluster_rad)).clamp(margin, init_box - margin);
                    *b = Body::new(x, y, alpha + rng.uniform_sym(0.08));
                } else {
                    let (x, y) = match rng.gen_index(4) {
                        0 => (margin + rng.next_f64() * 0.35, margin + rng.next_f64() * span),
                        1 => (init_box - margin - rng.next_f64() * 0.35, margin + rng.next_f64() * span),
                        2 => (margin + rng.next_f64() * span, margin + rng.next_f64() * 0.35),
                        _ => (margin + rng.next_f64() * span, init_box - margin - rng.next_f64() * 0.35),
                    };
                    *b = Body::new(x, y, rng.uniform_sym(0.06));
                }
            }
        }
        3 => init_diagonal_staircases_and_band(bodies, init_box, cols, rng),
        4 => init_frame_and_tilted_cavity(bodies, init_box, cols, rng),
        5 => init_vacancy_sheared_grid(bodies, init_box, cols, rng),
        _ => {
            for b in bodies.iter_mut() {
                let x = margin + rng.next_f64() * span;
                let y = margin + rng.next_f64() * span;
                let theta = rng.next_f64() * FRAC_PI_2;
                *b = Body::new(x, y, theta);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn search_worker(
    tid: usize,
    num_threads: usize,
    n: usize,
    cols: usize,
    lower_bound: f64,
    init_bodies: &[Body],
    init_side: f64,
    thread_seed: u64,
    start: Instant,
    search_budget: Duration,
) -> (f64, Vec<Body>, u64) {
    let mut rng = Rng::new(thread_seed);
    let mut local_best_bodies = init_bodies.to_vec();
    let mut local_best_side = init_side;

    let mut bodies = vec![Body::new(0.0, 0.0, 0.0); n];
    let mut saved_bodies = vec![Body::new(0.0, 0.0, 0.0); n];
    let mut probe_buf = vec![Body::new(0.0, 0.0, 0.0); n];
    let mut stresses = vec![0.0_f64; n];
    let mut sap = SpatialAccel::new(n);

    let large_n = n >= 16;
    let scale = if large_n { n as f64 / 11.0 } else { 1.0 };
    let untangle_sweeps = if large_n { (50.0 * scale) as usize } else { 60 };
    let ramp_sweeps = if large_n { (300.0 * scale * 1.30) as usize } else { 260 };
    let settle_sweeps = if large_n { (650.0 * scale * 1.85) as usize } else { 650 };
    let shrink_coarse_sweeps = if large_n { (800.0 * scale * 1.4) as usize } else { 800 };
    let shrink_fine_sweeps = if large_n { (1800.0 * scale * 1.4) as usize } else { 1800 };

    let grid_barrier = cols as f64;
    let has_grid_defect = cols * cols >= n + 2;

    let mut iterations = 0u64;
    let mut restart_idx = 0usize;
    let mut hop_count = 0usize;

    let structural_primary = if num_threads == 1 {
        false
    } else {
        (tid & 1) == 1
    };

    while start.elapsed() < search_budget {
        restart_idx += 1;

        let is_structural_restart = if num_threads == 1 {
            (restart_idx & 1) == 1
        } else if !structural_primary {
            large_n && (restart_idx % 5 == 3)
        } else {
            restart_idx % 4 != 2
        };

        let hop_period = if is_structural_restart { 6 } else { 4 };
        let use_basin_hop = restart_idx > 3
            && (restart_idx % hop_period == 0)
            && (!large_n || local_best_side < grid_barrier - 0.01);

        let screen_target = if restart_idx == 1 && !large_n {
            (lower_bound * 1.24).min(local_best_side)
        } else if large_n && has_grid_defect && local_best_side >= grid_barrier - 0.005 {
            let drop = match restart_idx % 3 {
                0 => 0.015,
                1 => 0.030,
                _ => 0.048,
            };
            (grid_barrier - drop).max(lower_bound + 1e-3)
        } else {
            (local_best_side - 0.0012).max(lower_bound + 1e-4)
        };

        if use_basin_hop {
            hop_count += 1;
            if large_n {
                apply_ruin_and_recreate(
                    &mut bodies,
                    &local_best_bodies,
                    local_best_side,
                    screen_target,
                    lower_bound,
                    hop_count + tid,
                    &mut probe_buf,
                    &mut stresses,
                    &mut sap,
                    ramp_sweeps / 2,
                    &mut rng,
                    &mut iterations,
                    start,
                    search_budget,
                );
            } else {
                bodies.copy_from_slice(&local_best_bodies);
                recenter_in_box(&mut bodies, screen_target);
                let kicks = 2 + rng.gen_index(3.min(n));
                for _ in 0..kicks {
                    let idx = rng.gen_index(n);
                    bodies[idx].x += rng.uniform_sym(0.35);
                    bodies[idx].y += rng.uniform_sym(0.35);
                    bodies[idx].theta += rng.uniform_sym(0.60);
                    bodies[idx].update_trig();
                }
            }
        } else {
            let init_mode = if !is_structural_restart {
                match restart_idx % 4 {
                    1 => 0,
                    2 => 1,
                    _ => 2,
                }
            } else {
                match restart_idx % 6 {
                    0 | 1 | 3 => 3,
                    2 | 4 => 4,
                    _ => 5,
                }
            };

            let slack = if init_mode >= 3 {
                0.04 + rng.next_f64() * 0.07
            } else {
                let base_slack = if large_n { 0.12 + 0.04 * scale } else { 0.14 };
                base_slack + rng.next_f64() * 0.10
            };
            let init_box = screen_target + slack;
            init_diverse_layout(&mut bodies, init_box, cols, init_mode, &mut rng);

            let use_soft_growth = large_n || is_structural_restart;
            if use_soft_growth {
                let s_start = if init_mode >= 3 {
                    0.90 + rng.next_f64() * 0.04
                } else {
                    0.80 + rng.next_f64() * 0.06
                };
                let ramp_omega = if large_n { 0.92 } else { 0.85 };
                soft_core_growth_ramp(
                    &mut bodies,
                    &mut sap,
                    init_box,
                    screen_target,
                    s_start,
                    ramp_sweeps,
                    ramp_omega,
                    &mut iterations,
                    start,
                    search_budget,
                );
            } else {
                for sw in 0..untangle_sweeps {
                    if sw & 0x1F == 0 {
                        sync_all_trig(&mut bodies);
                    }
                    iterations += 1;
                    let (mp, mw) = pbd_sweep(&mut bodies, &sap, init_box, 0.88, 0.30, (sw & 1) == 1);
                    if mp <= 1e-4 && mw <= 1e-4 {
                        break;
                    }
                }
                for sw in 0..ramp_sweeps {
                    if sw & 0x1F == 0 {
                        sync_all_trig(&mut bodies);
                        if sw & 0x7F == 0 && start.elapsed() >= search_budget {
                            break;
                        }
                    }
                    iterations += 1;
                    let frac = (sw + 1) as f64 / ramp_sweeps as f64;
                    let cur_box = init_box - frac * (init_box - screen_target);
                    let wall_rot = 0.25 + 0.75 * frac;
                    pbd_sweep(&mut bodies, &sap, cur_box, 0.82, wall_rot, (sw & 1) == 1);
                }
                sync_all_trig(&mut bodies);
                recenter_in_box(&mut bodies, screen_target);
            }
        }

        let feasible = relax_pbd(
            &mut bodies,
            &mut sap,
            screen_target,
            settle_sweeps,
            &mut iterations,
            start,
            search_budget,
        );
        let pair_ok = feasible || max_pair_penetration(&bodies, &mut sap) <= TOLERANCE;
        if !pair_ok {
            continue;
        }

        let mut cur_side = bbox_and_side(&bodies).4;
        if cur_side >= local_best_side - 1e-6 && restart_idx > 1 {
            continue;
        }

        if cur_side < local_best_side {
            local_best_side = cur_side;
            local_best_bodies.copy_from_slice(&bodies);
        }
        saved_bodies.copy_from_slice(&bodies);

        let mut shrink = if large_n { 0.028 } else { 0.020 };
        let max_shrink = if large_n { 0.035 } else { 0.025 };
        while shrink >= 1e-6 && start.elapsed() < search_budget {
            let try_l = (cur_side - shrink).max(lower_bound);
            bodies.copy_from_slice(&saved_bodies);
            recenter_in_box(&mut bodies, try_l);

            let jitter = (shrink * 0.25).min(0.005);
            for b in bodies.iter_mut() {
                b.x += rng.uniform_sym(jitter);
                b.y += rng.uniform_sym(jitter);
                b.theta += rng.uniform_sym(jitter * 2.0);
                b.update_trig();
            }

            let sweep_limit = if shrink > 0.002 {
                shrink_coarse_sweeps
            } else {
                shrink_fine_sweeps
            };
            let ok = relax_pbd(
                &mut bodies,
                &mut sap,
                try_l,
                sweep_limit,
                &mut iterations,
                start,
                search_budget,
            );
            let valid_now = ok || max_pair_penetration(&bodies, &mut sap) <= TOLERANCE;

            if valid_now {
                let actual_side = bbox_and_side(&bodies).4;
                if actual_side < cur_side - 1e-8 {
                    cur_side = actual_side;
                    saved_bodies.copy_from_slice(&bodies);
                    if cur_side < local_best_side {
                        local_best_side = cur_side;
                        local_best_bodies.copy_from_slice(&bodies);
                    }
                    shrink = (shrink * 1.15).min(max_shrink);
                    continue;
                }
            }
            shrink *= 0.5;
        }
    }

    (local_best_side, local_best_bodies, iterations)
}

fn polish_worker(
    tid: usize,
    start_bodies: &[Body],
    start_side: f64,
    lower_bound: f64,
    thread_seed: u64,
    start: Instant,
    budget: Duration,
) -> (f64, Vec<Body>, u64) {
    let n = start_bodies.len();
    let scale = if n >= 16 { (n as f64 / 11.0).sqrt() } else { 1.0 };
    let mut rng = Rng::new(thread_seed);
    let mut best_bodies = start_bodies.to_vec();
    let mut best_valid_side = start_side;
    let mut work = start_bodies.to_vec();
    let mut probe_buf = vec![Body::new(0.0, 0.0, 0.0); n];
    let mut stresses = vec![0.0_f64; n];
    let mut sap = SpatialAccel::new(n);
    let mut lbfgs = LbfgsWorkspace::new(n, 10);
    let mut iterations = 0u64;

    let deep_lbfgs_stages: [(f64, f64, usize); 4] = [
        (500.0, 220.0, 90),
        (10_000.0, 1_400.0, 90),
        (220_000.0, 10_000.0, 100),
        (2_500_000.0, 35_000.0, 100),
    ];

    let mut pass = 0usize;
    while start.elapsed() < budget {
        pass += 1;
        let use_jitter = tid > 0 || pass > 1;

        // Thread >= 1 (on pass >= 2) also attempts a targeted Ruin-and-Recreate jump on the global champion
        // before running coupled L-BFGS, while Thread 0 performs pure coupled L-BFGS + adiabatic compression!
        if tid > 0 && pass >= 2 && n >= 11 && start.elapsed() < budget {
            let target_l = (best_valid_side - 0.002).max(lower_bound);
            apply_ruin_and_recreate(
                &mut work,
                &best_bodies,
                best_valid_side,
                target_l,
                lower_bound,
                pass + tid,
                &mut probe_buf,
                &mut stresses,
                &mut sap,
                (180.0 * scale) as usize,
                &mut rng,
                &mut iterations,
                start,
                budget,
            );
            let ok = relax_pbd(
                &mut work,
                &mut sap,
                target_l,
                (900.0 * scale * scale) as usize,
                &mut iterations,
                start,
                budget,
            );
            if ok || max_pair_penetration(&work, &mut sap) <= TOLERANCE {
                let actual = bbox_and_side(&work).4;
                if actual < best_valid_side {
                    best_valid_side = actual;
                    best_bodies.copy_from_slice(&work);
                }
            }
        }

        // Part A: Coupled L-BFGS continuous slide+rotation on (x, y, theta, L)
        work.copy_from_slice(&best_bodies);
        if use_jitter {
            let jit = if pass == 1 { 0.003 } else { 0.010 };
            for b in work.iter_mut() {
                b.x += rng.uniform_sym(jit);
                b.y += rng.uniform_sym(jit);
                b.theta += rng.uniform_sym(jit * 3.0);
                b.update_trig();
            }
        }
        if let Some(improved_l) = coupled_lbfgs_compress(
            &mut work,
            best_valid_side,
            lower_bound,
            &mut lbfgs,
            &mut sap,
            &deep_lbfgs_stages,
            (4000.0 * scale) as usize,
            &mut iterations,
            start,
            budget,
        ) {
            best_valid_side = improved_l;
            best_bodies.copy_from_slice(&work);
        }

        // Part B: Adiabatic PBD micro-compression down to 1e-7
        let mut step = if !use_jitter { 0.003 } else { 0.0015 };
        while step >= 1e-7 && start.elapsed() < budget {
            let try_l = (best_valid_side - step).max(lower_bound);
            work.copy_from_slice(&best_bodies);
            recenter_in_box(&mut work, try_l);

            if use_jitter {
                let jitter = (step * 0.5).min(0.0012);
                for b in work.iter_mut() {
                    b.x += rng.uniform_sym(jitter);
                    b.y += rng.uniform_sym(jitter);
                    b.theta += rng.uniform_sym(jitter * 2.5);
                    b.update_trig();
                }
            }

            let sweeps = if step >= 1e-4 {
                (3500.0 * scale) as usize
            } else {
                (5500.0 * scale) as usize
            };
            let ok = relax_pbd_polish(&mut work, &mut sap, try_l, sweeps, &mut iterations, start, budget);
            let valid_now = ok || max_pair_penetration(&work, &mut sap) <= TOLERANCE;

            if valid_now {
                let actual_side = bbox_and_side(&work).4;
                if actual_side < best_valid_side - 1e-9 {
                    best_valid_side = actual_side;
                    best_bodies.copy_from_slice(&work);
                    step = (step * 1.15).min(0.005);
                    continue;
                }
            }
            step *= 0.5;
        }
    }

    (best_valid_side, best_bodies, iterations)
}

pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square> {
    LAST_ITERATIONS.store(0, Ordering::Relaxed);

    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![Square::new(0.0, 0.0, 0.0)];
    }

    let cols = (n as f64).sqrt().ceil() as usize;
    let init_bodies: Vec<Body> = (0..n)
        .map(|i| Body::new((i % cols) as f64 * 1.001 + 0.5, (i / cols) as f64 * 1.001 + 0.5, 0.0))
        .collect();
    let init_side = bbox_and_side(&init_bodies).4;

    if time_budget_ms == 0 {
        return init_bodies.iter().map(|b| b.to_square()).collect();
    }

    let lower_bound = (n as f64).sqrt();
    let start = Instant::now();
    let total_budget = Duration::from_millis(time_budget_ms);
    let search_budget = Duration::from_secs_f64(total_budget.as_secs_f64() * 0.85);

    let num_threads = thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(1)
        .max(1);

    let mut total_iterations = 0u64;
    let mut best_side = init_side;
    let mut best_bodies = init_bodies.clone();

    let search_results: Vec<(f64, Vec<Body>, u64)> = thread::scope(|s| {
        let mut handles = Vec::with_capacity(num_threads);
        for tid in 0..num_threads {
            let t_seed = derive_thread_seed(seed, tid);
            let init_ref = &init_bodies;
            handles.push(s.spawn(move || {
                search_worker(
                    tid,
                    num_threads,
                    n,
                    cols,
                    lower_bound,
                    init_ref,
                    init_side,
                    t_seed,
                    start,
                    search_budget,
                )
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    for (side, bodies, iters) in search_results {
        total_iterations += iters;
        if side < best_side {
            best_side = side;
            best_bodies = bodies;
        }
    }

    if start.elapsed() < total_budget {
        let champ_ref = &best_bodies;
        let champ_side = best_side;
        let polish_results: Vec<(f64, Vec<Body>, u64)> = thread::scope(|s| {
            let mut handles = Vec::with_capacity(num_threads);
            for tid in 0..num_threads {
                let t_seed = derive_thread_seed(seed ^ 0x517c_c1b7_2722_0a95, tid);
                handles.push(s.spawn(move || {
                    polish_worker(
                        tid,
                        champ_ref,
                        champ_side,
                        lower_bound,
                        t_seed,
                        start,
                        total_budget,
                    )
                }));
            }
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        for (side, bodies, iters) in polish_results {
            total_iterations += iters;
            if side < best_side {
                best_side = side;
                best_bodies = bodies;
            }
        }
    }

    LAST_ITERATIONS.store(total_iterations, Ordering::Relaxed);
    best_bodies.iter().map(|b| b.to_square()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use verifier::sat_penetration;

    #[test]
    fn rng_and_thread_seed_are_deterministic() {
        let mut r1 = Rng::new(42);
        let mut r2 = Rng::new(42);
        for _ in 0..64 {
            let v1 = r1.next_f64();
            let v2 = r2.next_f64();
            assert_eq!(v1.to_bits(), v2.to_bits());
            assert!((0.0..1.0).contains(&v1));
        }

        assert_eq!(derive_thread_seed(1337, 0), 1337);
        assert_ne!(derive_thread_seed(1337, 0), derive_thread_seed(1337, 1));
        assert_ne!(derive_thread_seed(1337, 1), derive_thread_seed(1337, 2));
        assert_eq!(derive_thread_seed(1337, 3), derive_thread_seed(1337, 3));
    }

    #[test]
    fn body_fast_taylor_rotation_matches_exact_trig() {
        let mut fast = Body::new(1.2, 2.3, 0.35);
        let mut exact_theta = 0.35_f64;

        for step in 0..31 {
            let dtheta = if step % 2 == 0 { 0.018 } else { -0.011 };
            fast.rotate_fast(dtheta);
            exact_theta += dtheta;
        }

        let (es, ec) = exact_theta.sin_cos();
        assert!((fast.c - ec).abs() < 1e-8);
        assert!((fast.s - es).abs() < 1e-8);

        let mut bodies = [fast];
        sync_all_trig(&mut bodies);
        assert!((bodies[0].c - ec).abs() < 1e-15);
        assert!((bodies[0].s - es).abs() < 1e-15);
    }

    #[test]
    fn exact_pair_pen_matches_verifier_sat_penetration() {
        let mut rng = Rng::new(2026);
        for _ in 0..200 {
            let a = Body::new(
                rng.uniform_sym(1.2),
                rng.uniform_sym(1.2),
                rng.uniform_sym(3.14),
            );
            let b = Body::new(
                rng.uniform_sym(1.2),
                rng.uniform_sym(1.2),
                rng.uniform_sym(3.14),
            );
            let p_internal = exact_pair_pen(&a, &b);
            let p_referee = sat_penetration(&a.to_square(), &b.to_square());
            assert!(
                (p_internal - p_referee).abs() < 1e-13,
                "Mismatch: internal={p_internal} vs referee={p_referee}"
            );
        }
    }

    #[test]
    fn spatial_accel_sweep_and_prune_captures_all_overlaps() {
        let n = 20;
        let mut rng = Rng::new(99);
        let bodies: Vec<Body> = (0..n)
            .map(|_| {
                Body::new(
                    0.5 + rng.next_f64() * 3.8,
                    0.5 + rng.next_f64() * 3.8,
                    rng.next_f64() * FRAC_PI_2,
                )
            })
            .collect();

        let mut sap = SpatialAccel::new(n);
        assert!(sap.use_sap);
        sap.rebuild(&bodies, 1.78);

        // Verify SAP max penetration matches exhaustive O(N^2) scan bit-for-bit.
        let sap_max = max_pair_penetration(&bodies, &mut sap);
        let mut brute_max = 0.0_f64;
        for i in 0..n {
            for j in (i + 1)..n {
                let pen = exact_pair_pen(&bodies[i], &bodies[j]);
                if pen > brute_max {
                    brute_max = pen;
                }
                if pen > 0.0 {
                    assert!(
                        sap.pairs.contains(&(i as u16, j as u16)),
                        "SAP missed overlapping pair ({i}, {j}) with pen={pen}"
                    );
                }
            }
        }
        assert!((sap_max - brute_max).abs() < 1e-14);
    }

    #[test]
    fn fixed_seed_pbd_trajectory_and_edge_cases_are_deterministic() {
        assert!(solve(0, 50, 42).is_empty());
        assert_eq!(solve(1, 50, 42).len(), 1);

        let zero_budget_a = solve(11, 0, 42);
        let zero_budget_b = solve(11, 0, 42);
        assert_eq!(zero_budget_a, zero_budget_b);
        assert!(verifier::verify(&zero_budget_a).valid);

        // Fixed-sweep PBD relaxation trajectory from an overlapping initial state
        // with identical seed must converge to a valid packing and be bit-identical.
        let run_fixed_trajectory = |seed: u64| -> Vec<Square> {
            let n = 5;
            let mut rng = Rng::new(seed);
            let mut bodies: Vec<Body> = (0..n)
                .map(|_| {
                    Body::new(
                        0.9 + rng.next_f64() * 1.6,
                        0.9 + rng.next_f64() * 1.6,
                        rng.next_f64() * FRAC_PI_2,
                    )
                })
                .collect();
            let sap = SpatialAccel::new(n);
            for sw in 0..250 {
                pbd_sweep(&mut bodies, &sap, 3.4, 0.90, 1.0, sw & 1 == 1);
                if sw & 15 == 0 {
                    sync_all_trig(&mut bodies);
                }
            }
            sync_all_trig(&mut bodies);
            bodies.into_iter().map(|b| b.to_square()).collect()
        };

        let traj_a = run_fixed_trajectory(1337);
        let traj_b = run_fixed_trajectory(1337);
        assert_eq!(traj_a, traj_b);
        assert!(verifier::verify(&traj_a).valid);
    }
}
