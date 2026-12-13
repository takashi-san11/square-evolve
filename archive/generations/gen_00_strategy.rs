use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use verifier::{bounding_square_side, sat_penetration, Square, TOLERANCE};

static LAST_ITERATIONS: AtomicU64 = AtomicU64::new(0);

/// Returns the number of iterations performed by the most recent [`solve`] call.
pub fn last_iterations() -> u64 {
    LAST_ITERATIONS.load(Ordering::Relaxed)
}

/// Minimal deterministic PRNG (SplitMix64) so `strategy.rs` stays dependency-free.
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

    /// Uniform f64 in [0, 1).
    #[inline]
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    /// Uniform f64 in [-bound, bound].
    #[inline]
    fn uniform_sym(&mut self, bound: f64) -> f64 {
        (self.next_f64() * 2.0 - 1.0) * bound
    }

    /// Uniform usize in 0..upper.
    #[inline]
    fn gen_index(&mut self, upper: usize) -> usize {
        (self.next_u64() as usize) % upper
    }
}

/// Evaluates the current layout: returns `(side_length, total_penetration, max_penetration)`.
fn evaluate(squares: &[Square]) -> (f64, f64, f64) {
    let side = bounding_square_side(squares);
    let mut total_pen = 0.0;
    let mut max_pen = 0.0_f64;

    for i in 0..squares.len() {
        for j in (i + 1)..squares.len() {
            let pen = sat_penetration(&squares[i], &squares[j]);
            if pen > 0.0 {
                total_pen += pen;
                if pen > max_pen {
                    max_pen = pen;
                }
            }
        }
    }

    (side, total_pen, max_pen)
}

/// Generation 0 baseline: basic simulated annealing that perturbs one random square
/// along `x`, `y`, or `theta` per step.
pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square> {
    LAST_ITERATIONS.store(0, Ordering::Relaxed);

    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![Square::new(0.0, 0.0, 0.0)];
    }

    // Start from a guaranteed valid loose grid.
    let cols = (n as f64).sqrt().ceil() as usize;
    let spacing = 1.15;
    let mut current: Vec<Square> = (0..n)
        .map(|i| {
            let col = (i % cols) as f64;
            let row = (i / cols) as f64;
            Square::new(col * spacing, row * spacing, 0.0)
        })
        .collect();

    if time_budget_ms == 0 {
        return current;
    }

    let penalty_weight = 25.0;
    let t_start = 0.4_f64;
    let t_end = 1e-4_f64;
    let t_ratio = t_end / t_start;

    let (mut cur_side, mut cur_total_pen, _) = evaluate(&current);
    let mut cur_energy = cur_side + penalty_weight * cur_total_pen;

    let mut best_valid = current.clone();
    let mut best_valid_side = cur_side;

    let mut rng = Rng::new(seed);
    let start = Instant::now();
    let budget = Duration::from_millis(time_budget_ms);
    let budget_secs = budget.as_secs_f64().max(1e-6);

    let mut iterations = 0u64;
    let mut temp = t_start;
    let mut step_scale = 1.0_f64;

    loop {
        if iterations & 0xFF == 0 {
            let elapsed = start.elapsed();
            if elapsed >= budget {
                break;
            }
            let progress = (elapsed.as_secs_f64() / budget_secs).clamp(0.0, 1.0);
            temp = t_start * t_ratio.powf(progress);
            step_scale = (temp / t_start).sqrt();
        }
        iterations += 1;

        let idx = rng.gen_index(n);
        let prev = current[idx];

        // Basic Gen-0 move: randomly perturb x, y, or theta of a single square.
        match rng.gen_index(3) {
            0 => current[idx].x += rng.uniform_sym(0.45 * step_scale),
            1 => current[idx].y += rng.uniform_sym(0.45 * step_scale),
            _ => current[idx].theta += rng.uniform_sym(0.65 * step_scale),
        }

        let (new_side, new_total_pen, new_max_pen) = evaluate(&current);
        let new_energy = new_side + penalty_weight * new_total_pen;
        let delta = new_energy - cur_energy;

        if delta <= 0.0 || rng.next_f64() < (-delta / temp).exp() {
            cur_side = new_side;
            cur_total_pen = new_total_pen;
            cur_energy = new_energy;

            if new_max_pen <= TOLERANCE && cur_side < best_valid_side {
                best_valid_side = cur_side;
                best_valid.copy_from_slice(&current);
            }
        } else {
            current[idx] = prev;
        }
    }

    let _ = (cur_side, cur_total_pen);
    LAST_ITERATIONS.store(iterations, Ordering::Relaxed);
    best_valid
}
