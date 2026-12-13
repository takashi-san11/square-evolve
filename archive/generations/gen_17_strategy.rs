// Gen 17: Passage à l'échelle adaptatif O(N) des schedules de diffusion PBD/LS + accélération spatiale Sweep-and-Prune sur X sans allocation (n >= 16).
// Adapte les durées de rampe/relaxation/SOR à la taille N et élimine >75 % des paires distantes pour franchir la barrière L=6 sur N=27..29.
use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use verifier::{Square, TOLERANCE};

static LAST_ITERATIONS: AtomicU64 = AtomicU64::new(0);

/// Returns the total number of sweeps performed across all threads by the most recent [`solve`] call.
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
/// Activated automatically for `n >= 16`; `n < 16` uses direct all-pairs scan with zero overhead.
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

    /// Insertion-sorts `x_order` by `bodies[idx].x` (O(N) on nearly-sorted positions)
    /// and populates candidate pairs within `cutoff` (`cutoff > sqrt(2)`).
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

/// Exact max pairwise SAT penetration across all pairs (using exact X-SAP cutoff > sqrt(2) when `n >= 16`).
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
        // Max possible h_a + h_b for two unit squares is sqrt(2) = 1.4142135623730951.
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
                let hsum = a.h + b.h;
                if dx >= hsum {
                    continue;
                }
                let dy = b.y - a.y;
                if dy.abs() >= hsum || dx * dx + dy * dy >= 2.0 {
                    continue;
                }
                let cos_d = a.c * b.c + a.s * b.s;
                let sin_d = a.s * b.c - a.c * b.s;
                let r = 0.5 * (1.0 + cos_d.abs() + sin_d.abs());
                let d0 = (dx * a.c + dy * a.s).abs();
                let d1 = (-dx * a.s + dy * a.c).abs();
                let d2 = (dx * b.c + dy * b.s).abs();
                let d3 = (-dx * b.s + dy * b.c).abs();
                let pen = r - d0.max(d1).max(d2).max(d3);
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
            let b = &bodies[j];
            let dx = b.x - a.x;
            let hsum = a.h + b.h;
            if dx.abs() >= hsum {
                continue;
            }
            let dy = b.y - a.y;
            if dy.abs() >= hsum || dx * dx + dy * dy >= 2.0 {
                continue;
            }
            let cos_d = a.c * b.c + a.s * b.s;
            let sin_d = a.s * b.c - a.c * b.s;
            let r = 0.5 * (1.0 + cos_d.abs() + sin_d.abs());
            let d0 = (dx * a.c + dy * a.s).abs();
            let d1 = (-dx * a.s + dy * a.c).abs();
            let d2 = (dx * b.c + dy * b.s).abs();
            let d3 = (-dx * b.s + dy * b.c).abs();
            let pen = r - d0.max(d1).max(d2).max(d3);
            if pen > max_pen {
                max_pen = pen;
            }
        }
    }
    max_pen
}

#[inline]
fn resolve_pair(bodies: &mut [Body], i: usize, j: usize, omega: f64, max_pair_pen: &mut f64) {
    const W_ROT: f64 = 2.5;
    let a = bodies[i];
    let b = bodies[j];
    let dx = b.x - a.x;
    let hsum = a.h + b.h;
    if dx.abs() >= hsum {
        return;
    }
    let dy = b.y - a.y;
    if dy.abs() >= hsum || dx * dx + dy * dy >= 2.0 {
        return;
    }

    let cos_d = a.c * b.c + a.s * b.s;
    let sin_d = a.s * b.c - a.c * b.s;
    let r = 0.5 * (1.0 + cos_d.abs() + sin_d.abs());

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
    let dr_ddelta = 0.5 * (s_sin * cos_d - s_cos * sin_d);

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
    let denom = 2.0 + W_ROT * (ga * ga + gb * gb);
    let lambda = omega * pen / denom;

    bodies[i].x -= lambda * nx;
    bodies[i].y -= lambda * ny;
    bodies[i].rotate_fast((lambda * W_ROT * ga).clamp(-0.18, 0.18));

    bodies[j].x += lambda * nx;
    bodies[j].y += lambda * ny;
    bodies[j].rotate_fast((lambda * W_ROT * gb).clamp(-0.18, 0.18));
}

fn pbd_sweep(
    bodies: &mut [Body],
    sap: &SpatialAccel,
    box_l: f64,
    omega: f64,
    wall_rot_scale: f64,
    reverse: bool,
) -> (f64, f64) {
    const W_ROT: f64 = 2.5;
    let w_wall_rot = W_ROT * wall_rot_scale;
    let n = bodies.len();
    let mut max_pair_pen = 0.0_f64;
    let mut max_wall_pen = 0.0_f64;

    if sap.use_sap {
        if reverse {
            for &(lo, hi) in sap.pairs.iter().rev() {
                resolve_pair(bodies, lo as usize, hi as usize, omega, &mut max_pair_pen);
            }
        } else {
            for &(lo, hi) in &sap.pairs {
                resolve_pair(bodies, lo as usize, hi as usize, omega, &mut max_pair_pen);
            }
        }
    } else {
        for step_i in 0..n {
            let i = if reverse { n - 1 - step_i } else { step_i };
            for j in (i + 1)..n {
                resolve_pair(bodies, i, j, omega, &mut max_pair_pen);
            }
        }
    }

    for b in bodies.iter_mut() {
        let v_lo_x = b.h - b.x;
        if v_lo_x > 0.0 {
            if v_lo_x > max_wall_pen { max_wall_pen = v_lo_x; }
            let lam = omega * v_lo_x / (1.0 + w_wall_rot * b.dh * b.dh);
            b.x += lam;
            b.rotate_fast(-(lam * w_wall_rot * b.dh).clamp(-0.18, 0.18));
        }
        let v_hi_x = b.x + b.h - box_l;
        if v_hi_x > 0.0 {
            if v_hi_x > max_wall_pen { max_wall_pen = v_hi_x; }
            let lam = omega * v_hi_x / (1.0 + w_wall_rot * b.dh * b.dh);
            b.x -= lam;
            b.rotate_fast(-(lam * w_wall_rot * b.dh).clamp(-0.18, 0.18));
        }

        let v_lo_y = b.h - b.y;
        if v_lo_y > 0.0 {
            if v_lo_y > max_wall_pen { max_wall_pen = v_lo_y; }
            let lam = omega * v_lo_y / (1.0 + w_wall_rot * b.dh * b.dh);
            b.y += lam;
            b.rotate_fast(-(lam * w_wall_rot * b.dh).clamp(-0.18, 0.18));
        }
        let v_hi_y = b.y + b.h - box_l;
        if v_hi_y > 0.0 {
            if v_hi_y > max_wall_pen { max_wall_pen = v_hi_y; }
            let lam = omega * v_hi_y / (1.0 + w_wall_rot * b.dh * b.dh);
            b.y -= lam;
            b.rotate_fast(-(lam * w_wall_rot * b.dh).clamp(-0.18, 0.18));
        }
    }

    (max_pair_pen, max_wall_pen)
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

        // Over-relaxation schedule scaled for multi-square pressure wave propagation at large N.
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

fn init_diverse_layout(bodies: &mut [Body], init_box: f64, mode: usize, rng: &mut Rng) {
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

fn search_worker(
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
    let mut sap = SpatialAccel::new(n);

    // Diffusion scaling factor: O(N) wave propagation for larger N while keeping N <= 12 untouched.
    let large_n = n >= 16;
    let scale = if large_n { n as f64 / 11.0 } else { 1.0 };
    let untangle_sweeps = if large_n { (60.0 * scale) as usize } else { 60 };
    let ramp_sweeps = if large_n { (260.0 * scale * 1.35) as usize } else { 260 };
    let settle_sweeps = if large_n { (650.0 * scale * 1.85) as usize } else { 650 };
    let shrink_coarse_sweeps = if large_n { (800.0 * scale * 1.4) as usize } else { 800 };
    let shrink_fine_sweeps = if large_n { (1800.0 * scale * 1.4) as usize } else { 1800 };

    let grid_barrier = cols as f64;
    let has_grid_defect = cols * cols >= n + 2;

    let mut iterations = 0u64;
    let mut restart_idx = 0usize;

    while start.elapsed() < search_budget {
        restart_idx += 1;

        let use_basin_hop = restart_idx > 3 && (restart_idx % 4 == 0);
        let screen_target = if restart_idx == 1 && !large_n {
            (lower_bound * 1.24).min(local_best_side)
        } else if large_n && has_grid_defect && local_best_side >= grid_barrier - 0.005 {
            // Force buckling below the integer grid barrier `cols` (where head-on axis-aligned columns have 0 torque).
            (grid_barrier - 0.035).max(lower_bound + 1e-3)
        } else {
            (local_best_side - 0.0012).max(lower_bound + 1e-4)
        };

        if use_basin_hop {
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
        } else {
            let base_slack = if large_n { 0.16 + 0.05 * scale } else { 0.14 };
            let slack = base_slack + rng.next_f64() * 0.12;
            let init_box = screen_target + slack;
            let init_mode = match restart_idx % 4 {
                1 => 0,
                2 => 1,
                _ => 2,
            };
            init_diverse_layout(&mut bodies, init_box, init_mode, &mut rng);

            for sw in 0..untangle_sweeps {
                if sap.use_sap && (sw & 7 == 0) {
                    sap.rebuild(&bodies, 1.90);
                }
                if sw & 0x1F == 0 {
                    sync_all_trig(&mut bodies);
                }
                iterations += 1;
                let (mp, mw) = pbd_sweep(&mut bodies, &sap, init_box, 0.88, 0.30, (sw & 1) == 1);
                if mp <= 1e-4 && mw <= 1e-4 {
                    break;
                }
            }

            let ramp_omega = if large_n { 0.90 } else { 0.82 };
            for sw in 0..ramp_sweeps {
                if sap.use_sap && (sw & 7 == 0) {
                    sap.rebuild(&bodies, 1.75);
                }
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
                pbd_sweep(&mut bodies, &sap, cur_box, ramp_omega, wall_rot, (sw & 1) == 1);
            }
            sync_all_trig(&mut bodies);
            recenter_in_box(&mut bodies, screen_target);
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
    start_bodies: &[Body],
    start_side: f64,
    lower_bound: f64,
    thread_seed: u64,
    start_with_jitter: bool,
    start: Instant,
    budget: Duration,
) -> (f64, Vec<Body>, u64) {
    let n = start_bodies.len();
    let scale = if n >= 16 { (n as f64 / 11.0).sqrt() } else { 1.0 };
    let mut rng = Rng::new(thread_seed);
    let mut best_bodies = start_bodies.to_vec();
    let mut best_valid_side = start_side;
    let mut work = start_bodies.to_vec();
    let mut sap = SpatialAccel::new(n);
    let mut iterations = 0u64;
    let mut pass = 0usize;

    while start.elapsed() < budget {
        pass += 1;
        let use_jitter = start_with_jitter || pass > 1;
        let mut step = if !use_jitter { 0.004 } else { 0.002 };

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
                        champ_ref,
                        champ_side,
                        lower_bound,
                        t_seed,
                        tid > 0,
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
