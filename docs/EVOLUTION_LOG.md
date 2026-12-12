# Evolutionary Research Log (Gen 0 → Gen 21)

This document records the complete algorithmic trajectory of `square-evolve` on `crates/candidate/src/strategy.rs`, including **both accepted breakthroughs and rejected hypotheses**. Throughout all 22 generations (`Gen 0` through `Gen 21`), `crates/verifier/src/lib.rs` remained strictly immutable and zero external Rust crates were used.

---

## Summary of Milestone Champions

| Milestone | Key Algorithmic Mechanism | Primary Benchmark Target | Key Result | Status |
| :--- | :--- | :--- | :--- | :--- |
| **Gen 0** | Baseline 1D Simulated Annealing (`x`, `y`, or `θ` single-square moves, $O(N^2)$ energy) | `N = 11` (3 s, 2 seeds) | Mean `L = 3.945501` (`seed 42`: `4.000466`) | Baseline |
| **Gen 5** | Gauss-Seidel Position-Based Dynamics (PBD) on exact SAT normals/torques + binary-search box squeeze | `N = 11` (3 s, 2 seeds) | Mean `L = 3.924074` (`seed 42`: `3.888240`) | Accepted |
| **Gen 6** | Two-stage fast screening strictly below `best_L` before deep compression | `N = 11` (3 s, 3 seeds) | Mean `L = 3.888659` (all 3 seeds `< 3.893`) | Accepted |
| **Gen 9** | Exact AABB early rejection + 4th-order Taylor rotation update + periodic trig resync | `N = 11` (3 s, 3 seeds) | Mean `L = 3.887473` (`+32%` sweep throughput) | Accepted |
| **Gen 10** | Dedicated final 15% adiabatic SOR polishing (`ω: 1.05 → 0.60`, zero-jitter down to `1e-7`) | `N = 11` (3 s, 3 seeds) | Mean `L = 3.887473` (`3.886746` best seed) | Accepted |
| **Gen 12** | Decoupled multi-core search (`std::thread::scope`) with independent per-thread thresholds | `N = 11` (3 s, 3 seeds) | Mean `L = 3.887473` (`1.79M sweeps/s`, `×1.91`) | Accepted |
| **Gen 13** | Lubachevsky-Stillinger gentle box ramp + multi-domain orientation seeding + ramped wall torque | `N = 11` (3 s, 3 seeds) | Mean `L = 3.883705` (**hits `3.877084`** on `seed 2026`) | Accepted |
| **Gen 17** | $O(N)$ diffusion schedule scaling + zero-allocation 1D X-sorted Sweep-and-Prune (`n >= 16`) | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: `+2.4840% → +1.6176%` (**`4.689207` on `N=17`**) | Accepted |
| **Gen 18** | Parametric structural seeding (Göbel diagonal staircases + sheared band, partial frames + cavities, $D_4$) | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: `+1.6176% → +0.6541%` (`5.707505` on `N=27`) | Accepted |
| **Gen 19** | True soft-core growth Lubachevsky-Stillinger (`s: 0.80 → 1.00`, soft-to-hard impulse cap) + chord weighting | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: `+0.6541% → +0.3984%` (breaks `6.0` on `N=29`) | Accepted |
| **Gen 21** | Stress-guided Ruin-and-Recreate basin-hopping + Phase-2 coupled continuous L-BFGS (`3n + 1` variables) | `N ∈ {17, 27, 28, 29}` (15 s) | `mean_gap`: **`+0.3966%`** (`5.707107` on `N=27` at 30 s) | **Final Champion** |

---

## Phase I — Milestone-Guided Evolution on `N = 11` (Gen 0 → Gen 16, Gemini 4 Neon)

### Gen 0 → Gen 5: Escaping Simulated Annealing via Exact SAT Position-Based Dynamics
* **Gen 0 (Baseline):** Single-coordinate simulated annealing (`x`, `y`, or `θ` perturbations with SplitMix64 PRNG and linear overlap penalty). Reached `2.707647` on `N = 5` (2 s), but jammed near the trivial integer grid `L ≈ 4.0005` on `N = 11` (`seed 42`), averaging `3.945501` at `277k iter/s`.
* **Gen 1 (Rejected — Rollback to Gen 0):** Incremental $O(N)$ delta-energy evaluation with cached `(cos, sin, h)` and bounding-circle early exit (`d² >= 2.0`). Throughput surged **17.6×** to `4.88M iter/s`, yet both seeds on `N = 11` froze at `4.000290`. *Lesson:* 1D single-square random walks cannot cooperatively shear a dense multi-square packing out of the axis-aligned `L = 4.0` attractor, regardless of raw iteration count.
* **Gen 2 (Rejected — Rollback to Gen 0):** Multi-start simulated annealing (6 restarts with compact random positions and free angles in `[0, π/2)`). Averaged `3.969005`. *Lesson:* Short SA cooling schedules freeze overlaps or expand back to `L = 4.0` before resolving multi-body jams.
* **Gen 3 (Rejected — Rollback to Gen 0):** Fixed-box `[0, L_target]²` formulation minimizing quadratic wall + pairwise SAT² energy with adaptive box shrinking (`mean L = 4.002004`).
* **Gen 4 (Rejected — Rollback to Gen 0):** Analytical SAT + wall force/torque relaxation using the Fast Inertial Relaxation Engine (FIRE) + binary-search box compression (`mean L = 4.006043` at `1.34M steps/s`). *Lesson:* Quadratic penalty forces $F \propto \text{pen}$ vanish linearly as $\text{pen} \to 0$, stalling around $\text{pen} \sim 10^{-5}$ (above `verifier::TOLERANCE = 1e-9`) and collapsing `dt` at non-smooth SAT axis switches.
* **Gen 5 (Accepted — New Champion):** Replaced force integration with **Gauss-Seidel Position-Based Dynamics (PBD)** projecting exact normal + rotational Lagrange updates ($\Delta \mathbf{q} \propto -\omega \cdot \text{pen}$) on the active SAT separating axis and box walls, paired with multi-start basin-hopping and binary-search compression down to `1e-6`. Because PBD step size is proportional to $\text{pen}$ directly, overlaps decay **exponentially** to `< 1e-9` in a few hundred sweeps. `N = 11` (`seed 42`) dropped to **`3.888240`**, improving the 2-seed mean to **`3.924074`**.

### Gen 6 → Gen 10: Screening Efficiency, Hot-Loop Acceleration & Adiabatic Polishing (3-Seed Protocol)
To eliminate single-seed luck, evaluation expanded to **3 seeds** (`42, 1337, 2026` at `3000 ms` each), where Gen 5 averaged `3.949367` (`3.888240 / 3.959861 / 4.000000`).

* **Gen 6 (Accepted):** **Two-stage fast screening.** Added an 80-sweep dilute untangling pass followed by strict screening at `best_L - 0.0015`, spending deep binary-search compression *only* on topologies that genuinely beat `best_L`. All 3 seeds converged to the `7 axis-aligned + 4 tilted` basin: **`3.892083 / 3.886747 / 3.887147` (`mean = 3.888659`)**.
* **Gen 7 (Rejected — Rollback to Gen 6):** Periodic neighbor-pair list (`r² < 2.35`, rebuilt every 16 sweeps). Throughput rose to `968k sweeps/s`, but stale 16-sweep pair lists missed fast-moving contacts during untangling on small `N`, regressing the 3-seed mean to `3.909562`.
* **Gen 8 (Rejected — Rollback to Gen 6):** Top-6 elite pool with 2-square center swaps and jammed-cluster kicks (`mean = 3.902649`; hit `2.707123` on `N = 5`). Hard-core swaps inside a tight box frequently jammed without soft relaxation.
* **Gen 9 (Accepted):** **Exact lossless PBD hot-loop acceleration.** Added exact AABB early rejection (`|dx| >= h_a + h_b`, `|dy| >= h_a + h_b`) and 4th-order Taylor Incremental rotation (`rotate_fast` for `|dθ| < 0.025` with exact `sin_cos` resync every 32 sweeps). Zero missed contacts; throughput rose **+32%** (`936k sweeps/s`) and 3-seed mean improved to **`3.887473`**.
* **Gen 10 (Accepted):** **Dedicated final adiabatic polishing (last 15% of budget).** Added `relax_pbd_polish` using Successive Over-Relaxation (`ω: 1.05 → 0.82 → 0.60`) without premature stagnation bailout down to step `1e-7`. Improved all 3 seeds (`3.888526 / 3.886746 / 3.887147`). Exploratory test on `N = 17` (15 s): `L = 4.746914`.

### Gen 11 → Gen 16: Breaking the `2 + 4√2/3 ≈ 3.885618` Topological Barrier on `N = 11`
Inspection of Gen 10's coordinates revealed why all 3 seeds plateaued around `3.8867`: every run locked into the symmetric **7 axis-aligned + 2×2 tilted (`~48°`)** motif, whose exact analytical minimum is $2 + \frac{4\sqrt{2}}{3} \approx 3.88561808$. Reaching the best-known `N = 11` packing (`3.87708359`) requires switching to the asymmetric **6 axis-aligned + 5 tilted (`~40.2° / 49.8°`)** topology.

* **Gen 11 (Rejected — Rollback to Gen 10):** Multi-threaded `std::thread::scope` search sharing a single global atomic `best_L` screening threshold. On `seed 2026`, **it discovered the exact `3.87708361` (`6 + 5`) topology for the first time!** However, sharing the tight atomic bound prematurely choked sibling threads on `seed 42` and `seed 1337` (`mean = 3.891038`).
* **Gen 12 (Accepted):** **Decoupled multi-core parallelism.** Removed cross-thread screening interference so each worker thread anneals its own `local_best_side` threshold independently before parallel Phase-2 polishing. Throughput nearly doubled to **`1.79M sweeps/s`** (`mean = 3.887473`).
* **Gen 13 (Accepted — Phase I Champion):** **Lubachevsky-Stillinger continuous gentle box deflation + multi-domain orientation seeding.** Replaced abrupt box drops with a 260-sweep continuous contraction ramp while ramping wall rotational torque from `0.25 → 1.0` (so walls do not prematurely flatten tilted domains before they interlock) and sampling bimodal/clustered coherent tilt domains.
  * **Result on `N = 11`:** **`3.887012 / 3.887018 / 3.877084` (`mean = 3.883705`)** — breaking the `3.885618` topological ceiling on the 3-seed average and matching `3.87708359` on `seed 2026`.
  * **Result on `N = 17` (15 s):** improved from `4.746914` to **`4.707141`**.
* **Gen 14 (Rejected — Rollback to Gen 13):** Hard-core remove-and-reinsert void moves and rigid subgroup rotations (`mean = 3.894425`).
* **Gen 15 (Rejected — Rollback to Gen 13):** Rotated micro-lattice crystal nucleation before LS deflation. Hit **`3.877084` on 2 out of 3 seeds** (`seed 42` and `seed 2026`!), but `3.897527` on `seed 1337` yielded `mean = 3.883898` (`+0.000193` behind Gen 13).
* **Gen 16 (Rejected — Rollback to Gen 13):** Static 50/50 thread split between Gen 13 and Gen 15 (`mean = 3.901145`).

---

## Phase II — Scaling Beyond Glassy Jamming on `N = 17..40` (Gen 17 → Gen 21, Gemini 4 Carbon)

### Diagnostic on Larger `N` (`φ > 80%`)
Benchmarking Gen 13 on `N ∈ {17, 27, 28, 29}` (15 s, `seed 42`) exposed two physical bottlenecks (`baseline mean_gap = +2.4840%`):
1. **Symmetry trap on `N = 17` (`4.707141`):** trapping in $4 + \frac{\sqrt{2}}{2} \approx 4.707107$.
2. **Random Close Packing (RCP) glass wall on `N = 27, 28, 29` (`6.000000` at 15 s):** optimal packings for `N = 27..29` reach packing fractions **82.4%–82.9%**, well above the ~76% jamming density of disordered hard squares. Fixed `N = 11` sweep schedules aborted before pressure waves could diffuse across 6-square chains ($O(N)$ diffusion scaling), and head-on axis-aligned columns of 6 squares experienced zero rotational torque at `L ≈ 5.999`.

### Gen 17 → Gen 21 Trajectory (Selection Metric: `mean_gap` across `N ∈ {17, 27, 28, 29}` at 15 s + `N=5, 11` Non-Regression)

* **Gen 17 (Accepted — `mean_gap: +2.4840% → +1.6176%`):**
  * **Idea:** $O(N)$ diffusion-scaled ramp/settling/SOR schedules + **zero-allocation 1D X-sorted Sweep-and-Prune (`SpatialAccel`)** for `n >= 16` (insertion-sorting nearly-sorted X coordinates in $O(N)$ and pruning distant pairs, plus exact $\sqrt{2}$ cutoff verification) + sub-grid buckling target (`cols - 0.035`).
  * **Outcome:** **Broke the `4.7071` barrier on `N = 17` down to `4.689207` (`+0.291%` gap!)** and dropped `N = 27` from `6.000000` to `5.824104` (`+22%` sweep throughput).

* **Gen 18 (Accepted — `mean_gap: +1.6176% → +0.6541%`):**
  * **Idea:** **General parametric structural domain generators** (zero hardcoding for any `N`, randomized across all 8 dihedral symmetries $D_4$):
    1. Opposite right-triangle corner staircases of random depths `(k1, k2)` leaving an open anti-diagonal channel for a `1..3`-row tilted/sheared crystal band (generalizing Göbel packings).
    2. Partial axis-aligned wall frames + single or dual tilted interior sub-lattices.
    3. `m × m` grid with a contiguous vacancy cluster and coherent boundary shear.
  * **Outcome:** `N = 27` plunged to **`5.707505`** (`+0.007%` from $5 + \sqrt{2}/2$ in 15 s!) and `N = 28` broke below `6.0` to **`5.871872`**.

* **Gen 19 (Accepted — `mean_gap: +0.6541% → +0.3984%`):**
  * **Idea:** **True soft-core Lubachevsky-Stillinger particle growth (`s: 0.80 → 1.00`)** with a quadratic soft-to-hard impulse cap (`max_disp: 0.025 → 10.0`) and elevated early rotational alignment (`w_rot: 3.4 → 2.5`), allowing corners to glide past T-junctions during assembly before solidifying at exact unit side `s = 1.0`, paired with box-chord-weighted row counts in diagonal bands and feasible sub-grid drops (`0.015 / 0.030 / 0.048`).
  * **Outcome:** **Shattered the `6.000000` barrier on `N = 29` (`5.965328`, `+0.531%`)** and improved `N = 28` to **`5.845944`** (`+0.369%`).

* **Gen 20 (Rejected — Rollback to Gen 19; `mean_gap = +0.4933%`):**
  * **Idea:** Coupled continuous **L-BFGS optimizer** on all `3n + 1` variables `(x_i, y_i, θ_i, L)` using a $C^\infty$ conservative Log-Mean-Exp smooth SAT penalty, invoked *inside* Phase-1 exploration as well as Phase-2 polish.
  * **Outcome:** Drove `N = 28` down to an impressive **`5.833238` (`+0.151%`)** by unlocking collective crystal rotations, **but** calling L-BFGS inside the Phase-1 inner loop reduced global restart throughput on `N = 29` (`6.000000` in 15 s). *Lesson:* Keep Phase-1 global topological exploration 100% lightweight, and reserve coupled quasi-Newton optimization strictly for Phase-2 polishing!

* **Gen 21 (Accepted — Final Champion; `mean_gap = +0.3966%` at 15 s, `+0.3155%` across 5 sizes at 30 s):**
  * **Idea:** Combined **Stress-Guided Ruin-and-Recreate Basin-Hopping** in Phase 1 (probing contact stress at `best_L - 0.018` once below the grid barrier to apply coherent tilted-domain shear + boundary recruitment, stress-hotspot crystal healing, or stressed-square void teleportation followed by soft-core re-growth) with **Phase-2 Coupled Multi-Stage L-BFGS (`3n + 1` variables) + Adiabatic PBD Projection**.
  * **Outcome:** Best overall score (`mean_gap = +0.3966%` at 15 s). On the 30-second comparative benchmark, `N = 27` converged to **`5.70710684`** (matching $5 + \sqrt{2}/2 = 5.70710678\dots$ to 7 decimal places), `N = 19` reached **`4.88570570`** (`+0.0018%` from `3 + 4√2/3`), and in the `N = 30..40` open campaign **12/12 runs on `N = 37..40` broke below `L = 7.0`** (`N = 30` matched `6.00000001`, `N = 38` reached `6.70731946` at `+0.0032%`, `N = 39` reached `6.82473907` at `+0.2058%`, and `N = 40` reached `6.84666725` at `+0.2671%`).
