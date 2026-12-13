# Evolutionary Research Log (`Gen 0` → `Gen 21`)

This document records the chronological trajectory of `square-evolve` on `crates/candidate/src/strategy.rs`, covering **both accepted improvements and rejected hypotheses**. Starting from the `Gen 0` baseline, **21 evolutionary steps (`Gen 1` through `Gen 21`, 22 candidate versions in total)** were evaluated: 10 mutations were accepted (yielding 11 milestone versions archived in [`../archive/generations/`](../archive/generations/)), and 11 mutations failed to beat the active champion and were rolled back. Throughout the entire process, `crates/verifier/src/lib.rs` remained unmodified and zero external Rust crates were used.

---

## Summary of Archived Milestone Versions

| Milestone | Archived Snapshot | Key Algorithmic Mechanism | Primary Benchmark Target | Key Result | Status |
| :--- | :---: | :--- | :--- | :--- | :--- |
| **Gen 0** | [`gen_00_strategy.rs`](../archive/generations/gen_00_strategy.rs) | Baseline 1D Simulated Annealing (`x`, `y`, or `θ` single-square moves, `O(N²)` energy) | `N = 11` (3 s, 2 seeds) | Mean `L = 3.945501` (`seed 42`: `4.000466`) | Baseline |
| **Gen 5** | [`gen_05_strategy.rs`](../archive/generations/gen_05_strategy.rs) | Gauss-Seidel Position-Based Dynamics (PBD) on exact SAT normals/torques + binary-search box squeeze | `N = 11` (3 s, 2 seeds) | Mean `L = 3.924074` (`seed 42`: `3.888240`) | Accepted |
| **Gen 6** | [`gen_06_strategy.rs`](../archive/generations/gen_06_strategy.rs) | Two-stage fast screening strictly below `best_L` before deep compression | `N = 11` (3 s, 3 seeds) | Mean `L = 3.888659` (all 3 seeds `< 3.893`) | Accepted |
| **Gen 9** | [`gen_09_strategy.rs`](../archive/generations/gen_09_strategy.rs) | Exact AABB early rejection + 4th-order Taylor rotation update + periodic trig resync | `N = 11` (3 s, 3 seeds) | Mean `L = 3.887473` (`+32%` sweep throughput) | Accepted |
| **Gen 10** | [`gen_10_strategy.rs`](../archive/generations/gen_10_strategy.rs) | Dedicated final 15% adiabatic SOR polishing (`ω: 1.05 → 0.60`, zero-jitter down to `1e-7`) | `N = 11` (3 s, 3 seeds) | Mean `L = 3.887473` (`3.886746` best seed) | Accepted |
| **Gen 12** | [`gen_12_strategy.rs`](../archive/generations/gen_12_strategy.rs) | Decoupled multi-core search (`std::thread::scope`) with independent per-thread thresholds | `N = 11` (3 s, 3 seeds) | Mean `L = 3.887473` (`1.79M sweeps/s`, `×1.91`) | Accepted |
| **Gen 13** | [`gen_13_strategy.rs`](../archive/generations/gen_13_strategy.rs) | Lubachevsky-Stillinger gentle box ramp + multi-domain orientation seeding + ramped wall torque | `N = 11` (3 s, 3 seeds) | Mean `L = 3.883705` (reaches `3.877084` on `seed 2026`) | Accepted |
| **Gen 17** | [`gen_17_strategy.rs`](../archive/generations/gen_17_strategy.rs) | `O(N)` diffusion schedule scaling + zero-allocation 1D X-sorted Sweep-and-Prune (`n >= 16`) | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: `+2.4844% → +1.6180%` (`4.689207` on `N = 17`) | Accepted |
| **Gen 18** | [`gen_18_strategy.rs`](../archive/generations/gen_18_strategy.rs) | Parametric structural seeding (Göbel diagonal staircases + sheared band, partial frames + cavities, D₄) | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: `+1.6180% → +0.6545%` (`5.707505` on `N = 27`) | Accepted |
| **Gen 19** | [`gen_19_strategy.rs`](../archive/generations/gen_19_strategy.rs) | Soft-core growth Lubachevsky-Stillinger (`s: 0.80 → 1.00`, soft-to-hard impulse cap) + chord weighting | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: `+0.6545% → +0.3988%` (`5.965328` on `N = 29`) | Accepted |
| **Gen 21** | [`gen_21_strategy.rs`](../archive/generations/gen_21_strategy.rs) | Stress-guided Ruin-and-Recreate basin-hopping + Phase-2 coupled continuous L-BFGS (`3N + 1` variables) | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: `+0.3970%` (`5.707107` on `N = 27` at 30 s) | Active Solver |

---

## Phase I — Milestone-Guided Evolution on `N = 11` (`Gen 0` → `Gen 16`, Gemini 4 Neon)

### `Gen 0` → `Gen 5`: From Simulated Annealing to Exact SAT Position-Based Dynamics
* **Gen 0 (Baseline):** Single-coordinate simulated annealing (`x`, `y`, or `θ` perturbations with SplitMix64 PRNG and linear overlap penalty). Reached `2.707647` on `N = 5` (2 s), but stalled near the integer grid `L ≈ 4.0005` on `N = 11` (`seed 42`), averaging `3.945501` at `277k iter/s`.
* **Gen 1 (Rejected — Rollback to Gen 0):** Incremental `O(N)` delta-energy evaluation with cached `(cos, sin, h)` and bounding-circle early exit (`d² >= 2.0`). Throughput increased by `17.6×` to `4.88M iter/s`, yet both seeds on `N = 11` stalled at `4.000290`. *Observation:* 1D single-square random walks do not cooperatively shear a dense multi-square packing out of the axis-aligned `L = 4.0` basin, regardless of raw iteration count.
* **Gen 2 (Rejected — Rollback to Gen 0):** Multi-start simulated annealing (6 restarts with compact random positions and free angles in `[0, π/2)`). Averaged `3.969005`. *Observation:* Short SA cooling schedules either freeze residual overlaps or expand back to `L = 4.0` before resolving multi-body contacts.
* **Gen 3 (Rejected — Rollback to Gen 0):** Fixed-box `[0, L_target]²` formulation minimizing quadratic wall + pairwise `SAT²` energy with adaptive box shrinking (`mean L = 4.002004`).
* **Gen 4 (Rejected — Rollback to Gen 0):** Analytical SAT + wall force/torque relaxation using the Fast Inertial Relaxation Engine (FIRE) + binary-search box compression (`mean L = 4.006043` at `1.34M steps/s`). *Observation:* Quadratic penalty forces `F ∝ pen` vanish linearly as `pen → 0`, stalling around `pen ~ 1e-5` (above `verifier::TOLERANCE = 1e-9`) and shrinking `dt` at non-smooth SAT axis switches.
* **Gen 5 (Accepted):** Replaced force integration with **Gauss-Seidel Position-Based Dynamics (PBD)** projecting exact normal + rotational Lagrange updates (`Δq ∝ -ω · pen`) on the active SAT separating axis and box walls, paired with multi-start basin-hopping and binary-search compression down to `1e-6`. Because PBD step size is directly proportional to penetration depth, overlaps decay geometrically below `1e-9` within a few hundred sweeps. `N = 11` (`seed 42`) improved to `3.888240`, lowering the 2-seed mean to `3.924074`.

### `Gen 6` → `Gen 10`: Screening Efficiency, Hot-Loop Acceleration & Adiabatic Polishing (3-Seed Protocol)
To reduce single-seed variance, evaluation expanded to **3 seeds** (`42, 1337, 2026` at `3000 ms` each), where Gen 5 averaged `3.949367` (`3.888240 / 3.959861 / 4.000000`).

* **Gen 6 (Accepted):** **Two-stage fast screening.** Added an 80-sweep dilute untangling pass followed by strict screening at `best_L - 0.0015`, spending deep binary-search compression only on configurations that beat `best_L`. All 3 seeds converged to the `7 axis-aligned + 4 tilted` basin: `3.892083 / 3.886747 / 3.887147` (`mean = 3.888659`).
* **Gen 7 (Rejected — Rollback to Gen 6):** Periodic neighbor-pair list (`r² < 2.35`, rebuilt every 16 sweeps). Throughput increased to `968k sweeps/s`, but stale 16-sweep pair lists missed fast-moving contacts during untangling on small *N*, regressing the 3-seed mean to `3.909562`.
* **Gen 8 (Rejected — Rollback to Gen 6):** Top-6 elite pool with 2-square center swaps and jammed-cluster kicks (`mean = 3.902649`; `2.707123` on `N = 5`). Hard-core swaps inside a tight box frequently jammed without soft relaxation.
* **Gen 9 (Accepted):** **Exact lossless PBD hot-loop acceleration.** Added exact AABB early rejection (`|dx| >= h_a + h_b`, `|dy| >= h_a + h_b`) and 4th-order Taylor incremental rotation (`rotate_fast` for `|dθ| < 0.025` with exact `sin_cos` resync every 32 sweeps). Zero missed contacts; throughput rose by `+32%` (`936k sweeps/s`) and 3-seed mean improved to `3.887473`.
* **Gen 10 (Accepted):** **Dedicated final adiabatic polishing (last 15% of budget).** Added `relax_pbd_polish` using Successive Over-Relaxation (`ω: 1.05 → 0.82 → 0.60`) without premature stagnation bailout down to step `1e-7`. Improved all 3 seeds (`3.888526 / 3.886746 / 3.887147`). Exploratory test on `N = 17` (15 s): `L = 4.746914`.

### `Gen 11` → `Gen 16`: Crossing the `2 + 4√2/3 ≈ 3.885618` Topological Barrier on `N = 11`
Inspection of Gen 10's coordinates showed why all 3 seeds plateaued around `3.8867`: every run settled into the symmetric **7 axis-aligned + 2×2 tilted (`~48°`)** motif, whose analytical minimum is `2 + 4√2/3 ≈ 3.88561808`. Reaching the best-known `N = 11` packing (`3.87708359`) requires transitioning to the asymmetric **6 axis-aligned + 5 tilted (`~40.2° / 49.8°`)** topology.

* **Gen 11 (Rejected — Rollback to Gen 10):** Multi-threaded `std::thread::scope` search sharing a single global atomic `best_L` screening threshold. On `seed 2026`, it reached the `3.87708361` (`6 + 5`) topology for the first time, but sharing the tight atomic bound prematurely pruned sibling threads on `seed 42` and `seed 1337` (`mean = 3.891038`).
* **Gen 12 (Accepted):** **Decoupled multi-core parallelism.** Removed cross-thread screening interference so each worker thread maintains its own `local_best_side` threshold independently before parallel Phase-2 polishing. Throughput rose to `1.79M sweeps/s` (`mean = 3.887473`).
* **Gen 13 (Accepted — Phase I Champion):** **Lubachevsky-Stillinger continuous gentle box deflation + multi-domain orientation seeding.** Replaced abrupt box drops with a 260-sweep continuous contraction ramp while ramping wall rotational torque from `0.25 → 1.0` (preventing walls from flattening tilted domains before they interlock) and sampling bimodal/clustered coherent tilt domains.
  * **Result on `N = 11`:** `3.887012 / 3.887018 / 3.877084` (`mean = 3.883705`), crossing the `3.885618` barrier on the 3-seed average and reaching `3.877084` on `seed 2026`.
  * **Result on `N = 17` (15 s):** improved from `4.746914` to `4.707141`.
* **Gen 14 (Rejected — Rollback to Gen 13):** Hard-core remove-and-reinsert void moves and rigid subgroup rotations (`mean = 3.894425`).
* **Gen 15 (Rejected — Rollback to Gen 13):** Rotated micro-lattice crystal nucleation before LS deflation. Reached `3.877084` on 2 out of 3 seeds (`seed 42` and `seed 2026`), but `3.897527` on `seed 1337` yielded `mean = 3.883898` (`+0.000193` above Gen 13).
* **Gen 16 (Rejected — Rollback to Gen 13):** Static 50/50 thread split between Gen 13 and Gen 15 (`mean = 3.901145`).

---

## Phase II — Scaling Beyond High-Density Jamming on `N = 17..40` (`Gen 17` → `Gen 21`, Gemini 4 Carbon)

### Diagnostic on Larger *N* (`density > 80%`)
Benchmarking Gen 13 on `N ∈ {17, 27, 28, 29}` (15 s, `seed 42`) against reference bounds (`4.67553009` [Bidwell, 1998], `5.70710678`, `5.82444500`, `5.93383400`; see [squaremath.org](https://squaremath.org/)) identified two bottlenecks (`baseline mean_gap = +2.4844%`):
1. **Symmetry trap on `N = 17` (`4.707141`):** convergence into the `12 + 5` symmetric motif at `4 + √2/2 ≈ 4.707107`.
2. **Random Close Packing (RCP) jamming on `N = 27, 28, 29` (`6.000000` at 15 s):** best-known packings for `N = 27..29` reach packing fractions of `81.5%–82.9%`, above the `~76%` jamming density of disordered hard squares. Fixed `N = 11` sweep schedules terminated before pressure waves diffused across 6-square chains (`O(N)` diffusion scaling), and head-on axis-aligned columns of 6 squares experienced zero rotational torque near `L ≈ 5.999`.

### `Gen 17` → `Gen 21` Trajectory (Selection Metric: `mean_gap` across `N ∈ {17, 27, 28, 29}` at 15 s + `N = 5, 11` Non-Regression)

* **Gen 17 (Accepted — `mean_gap: +2.4844% → +1.6180%`):**
  * **Mechanism:** `O(N)` diffusion-scaled ramp/settling/SOR schedules + **zero-allocation 1D X-sorted Sweep-and-Prune (`SpatialAccel`)** for `n >= 16` (insertion-sorting nearly-sorted X coordinates in `O(N)` and pruning distant pairs, with exact `√2` cutoff verification) + sub-grid buckling target (`cols - 0.035`).
  * **Result:** Crossed below `4.7071` on `N = 17` (`seed 42`) to `4.689207` (`+0.2925%` above Bidwell's `4.67553009` bound) and lowered `N = 27` from `6.000000` to `5.824104` (`+22%` sweep throughput).

* **Gen 18 (Accepted — `mean_gap: +1.6180% → +0.6545%`):**
  * **Mechanism:** **General parametric structural domain generators** (no lookup tables for specific *N*, randomized across all 8 dihedral symmetries D₄):
    1. Opposite right-triangle corner staircases of random depths `(k1, k2)` leaving an anti-diagonal channel for a `1..3`-row tilted/sheared crystal band (generalizing Göbel packings).
    2. Partial axis-aligned wall frames + single or dual tilted interior sub-lattices.
    3. `m × m` grid with a contiguous vacancy cluster and coherent boundary shear.
  * **Result:** Lowered `N = 27` to `5.707505` (`+0.007%` above `5 + √2/2` in 15 s) and `N = 28` below `6.0` to `5.871872`. On 2 vCPUs, dedicating one worker thread to structural seeding reduced stochastic escape frequency on `N = 17` (`seed 42` returned to `~4.7071`), trading `N = 17` variance for substantial gains on `N = 27..40`.

* **Gen 19 (Accepted — `mean_gap: +0.6545% → +0.3988%`):**
  * **Mechanism:** **Soft-core Lubachevsky-Stillinger particle growth (`s: 0.80 → 1.00`)** with a quadratic soft-to-hard impulse cap (`max_disp: 0.025 → 10.0`) and elevated early rotational alignment (`w_rot: 3.4 → 2.5`), allowing corners to pass T-junctions during assembly before solidifying at unit side `s = 1.0`, paired with box-chord-weighted row counts in diagonal bands and sub-grid drops (`0.015 / 0.030 / 0.048`).
  * **Result:** Crossed below `6.000000` on `N = 29` (`5.965328`, `+0.5308%`) and improved `N = 28` to `5.845944` (`+0.3691%`).

* **Gen 20 (Rejected — Rollback to Gen 19; `mean_gap = +0.4937%`):**
  * **Mechanism:** Coupled continuous **L-BFGS optimizer** on all `3N + 1` variables `(xᵢ, yᵢ, θᵢ, L)` using a smooth (`C∞`) conservative Log-Mean-Exp SAT penalty, invoked inside Phase-1 exploration as well as Phase-2 polish.
  * **Result:** Lowered `N = 28` to `5.833238` (`+0.1510%`) via collective crystal rotations, but calling L-BFGS inside the Phase-1 inner loop reduced global restart count on `N = 29` (`6.000000` in 15 s). *Observation:* Phase-1 global topological search benefits from remaining lightweight, while coupled quasi-Newton optimization is best reserved for Phase-2 polishing.

* **Gen 21 (Accepted — Active Solver; `mean_gap = +0.3970%` at 15 s):**
  * **Mechanism:** Combined **Stress-Guided Ruin-and-Recreate Basin-Hopping** in Phase 1 (probing contact stress at `best_L - 0.018` once below the grid barrier to apply coherent tilted-domain shear + boundary recruitment, stress-hotspot crystal healing, or stressed-square void teleportation followed by soft-core re-growth) with **Phase-2 Coupled Multi-Stage L-BFGS (`3N + 1` variables) + Adiabatic PBD Projection**.
  * **Result:** Lowest aggregate gap (`mean_gap = +0.3970%` at 15 s). On 30-second runs, `N = 27` converged to `5.70710684` (within `6e-8` of `5 + √2/2 = 5.70710678...`), `N = 19` reached `4.88570571` (`+0.0018%` above `3 + 4√2/3`), and across `N = 30..40` all 12 runs on `N = 37..40` packed below `L = 7.0` (`N = 30` at `6.00000001`, `N = 38` at `6.70731946` [`+0.0032%`], `N = 39` at `6.82473907` [`+0.2058%`], and `N = 40` at `6.84666725` [`+0.2671%`]).
