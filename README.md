# `square-evolve` — Evolutionary Algorithm Discovery for Square Packing in a Square

[![CI](https://github.com/takashi-san11/square-evolve/actions/workflows/ci.yml/badge.svg)](https://github.com/takashi-san11/square-evolve/actions/workflows/ci.yml)
![Rust: Zero External Crates](https://img.shields.io/badge/rust-std%20only%20(zero%20deps)-dea584?logo=rust)
![Verification: 60-Digit Decimal SAT](https://img.shields.io/badge/verification-60--digit%20Decimal%20SAT-10b981)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

`square-evolve` is an open, reproducible experimental testbed for **AI-assisted evolutionary algorithm discovery**, pairing a **zero-dependency Rust solver** with an **immutable geometric referee** and an **independent 60-digit Decimal verifier** on the classic **Square Packing in a Square** problem:

> *Pack $N$ unit squares (side length $1$) without overlap inside the smallest possible axis-aligned enclosing square of side length $L$.*

> **Scope & Positioning:** **No new world records are claimed.** All packings reported here match or approach established mathematical bounds (see [*The Squares Project*](https://kingpin.info/squares/)). This repository focuses on **software and mathematical rigor, strict referee/candidate separation, zero-dependency reproducibility, independent 60-digit certificate verification, and full experimental transparency** (including failed mutations and solver limitations).

---

## Visual Progression: From Generation 0 to Generation 21

Starting from a deliberately minimal 1D Simulated Annealing baseline (**Gen 0**, stuck near the trivial `L ≈ 4.00` grid on `N = 11`), iterative algorithm evolution discovered exact SAT Position-Based Dynamics (**Gen 5**), lossless AABB + Taylor-4 acceleration with adiabatic SOR polishing (**Gen 10**), multi-core Lubachevsky-Stillinger domain assembly (**Gen 13**, breaking the $2 + \frac{4\sqrt{2}}{3} \approx 3.885618$ barrier to reach `3.877084`), $O(N)$ diffusion scaling with Sweep-and-Prune (**Gen 17**, breaking `4 + √2/2` on `N = 17`), and soft-core growth + stress-guided Ruin-and-Recreate + coupled $3N+1$ L-BFGS polishing (**Gen 21**):

<table>
  <tr>
    <td align="center" width="33%">
      <img src="artifacts/evolution/gen0_n11.svg" alt="Gen 0 N=11" width="100%"/><br/>
      <sub><b>Gen 0 Baseline (N = 11)</b><br/>1D Simulated Annealing — jammed at <code>L = 4.00046564</code></sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/evolution/gen5_n11.svg" alt="Gen 5 N=11" width="100%"/><br/>
      <sub><b>Gen 5 (N = 11)</b><br/>Gauss-Seidel SAT PBD — <code>7 + 4</code> motif at <code>L = 3.88823954</code></sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/evolution/gen10_n11.svg" alt="Gen 10 N=11" width="100%"/><br/>
      <sub><b>Gen 10 (N = 11)</b><br/>AABB + Taylor-4 + Adiabatic SOR — <code>L = 3.88674604</code></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="artifacts/evolution/gen13_n11.svg" alt="Gen 13 N=11" width="100%"/><br/>
      <sub><b>Gen 13 (N = 11)</b><br/>LS Gentle Ramp + Multi-Domain — optimal <code>6 + 5</code> motif at <code>L = 3.87708359</code></sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/evolution/gen17_n17.svg" alt="Gen 17 N=17" width="100%"/><br/>
      <sub><b>Gen 17 (N = 17)</b><br/>Adaptive Diffusion + Sweep-and-Prune — asymmetric <code>L = 4.68920661</code></sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/evolution/gen21_n27.svg" alt="Gen 21 N=27" width="100%"/><br/>
      <sub><b>Gen 21 (N = 27)</b><br/>Soft-Core + Staircase Seeding + Coupled L-BFGS — <code>L = 5.70710684</code></sub>
    </td>
  </tr>
</table>

---

## Gallery of Notable Certified Packings (`N = 11` to `N = 40`)

<table>
  <tr>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n11/best.svg" alt="Certified N=11" width="100%"/><br/>
      <sub><b>N = 11</b> — <code>L = 3.877083620944</code><br/>6 axis-aligned + 5 tilted (<code>49.8°</code>)</sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n19/best.svg" alt="Certified N=19" width="100%"/><br/>
      <sub><b>N = 19</b> — <code>L = 4.885705705514</code><br/><code>+0.0018%</code> from <code>3 + 4√2/3</code></sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n27/best.svg" alt="Certified N=27" width="100%"/><br/>
      <sub><b>N = 27</b> — <code>L = 5.707106840713</code><br/>Göbel <code>10 + 7 + 10</code> diagonal band (<code>82.90%</code> density)</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n38/best.svg" alt="Certified N=38" width="100%"/><br/>
      <sub><b>N = 38</b> — <code>L = 6.707319457803</code><br/><code>+0.0032%</code> from <code>6 + √2/2</code> (<code>84.47%</code> density)</sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n39/best.svg" alt="Certified N=39" width="100%"/><br/>
      <sub><b>N = 39</b> — <code>L = 6.824739070250</code><br/>4-angle fanned arch, <code>+0.2058%</code> gap</sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n40/best.svg" alt="Certified N=40" width="100%"/><br/>
      <sub><b>N = 40</b> — <code>L = 6.846667253941</code><br/><code>24 + 16</code> crystal partition (<code>85.33%</code> density)</sub>
    </td>
  </tr>
</table>

---

## Certified Benchmark Results (`N = 5` to `N = 40`)

Every row below is read directly from [`artifacts/certificates/n<N>/result.json`](artifacts/certificates/) and independently certified by [`verify/verify_certificates.py`](verify/verify_certificates.py) in **60-digit `Decimal` arithmetic** with **zero pairwise overlap (`max_penetration = 0.00e+00 <= 1e-12`)** and **`|ΔL| <= 5.00e-13`**. Reference bounds correspond to *The Squares Project* (late 2026).

| `N` | Certified `L` (`result.json`) | Reference Bound | Absolute Gap (`ΔL`) | Relative Gap | Packing Density (`N / L²`) | Provenance (2 vCPUs) | Certificate |
| :-: | :---: | :---: | :---: | :---: | :---: | :--- | :---: |
| **5** | `2.707113982258` | `2.70710678` ($2 + \frac{\sqrt{2}}{2}$) | `+0.00000720` | `+0.0003%` | `68.23%` | Gen 21 (`seed 1337`, 3 s) | [`n5`](artifacts/certificates/n5/) |
| **11** | `3.877083620944` | `3.87708359` | `+0.00000003` | `+0.0000%` | `73.18%` | Gen 21 (`seed 42`, 10 s) | [`n11`](artifacts/certificates/n11/) |
| **17** | `4.689206615878` | `4.67559960` | `+0.01360702` | `+0.2910%` | `77.31%` | Gen 17 (`seed 42`, 15 s)\* | [`n17`](artifacts/certificates/n17/) |
| **19** | `4.885705705514` | `4.88561808` ($3 + \frac{4\sqrt{2}}{3}$) | `+0.00008762` | `+0.0018%` | `79.60%` | Gen 21 (`seed 42`, 30 s) | [`n19`](artifacts/certificates/n19/) |
| **27** | `5.707106840713` | `5.70710678` ($5 + \frac{\sqrt{2}}{2}$) | `+0.00000006` | `+0.0000%` | `82.90%` | Gen 21 (`seed 42`, 30 s) | [`n27`](artifacts/certificates/n27/) |
| **28** | `5.846225551470` | `5.82444500` | `+0.02178055` | `+0.3740%` | `81.92%` | Gen 21 (`seed 42`, 30 s) | [`n28`](artifacts/certificates/n28/) |
| **29** | `5.965130391781` | `5.93383400` | `+0.03129639` | `+0.5274%` | `81.50%` | Gen 21 (`seed 42`, 30 s) | [`n29`](artifacts/certificates/n29/) |
| **30** | `6.000000006088` | `6.00000000` | `+0.00000001` | `+0.0000%` | `83.33%` | Gen 21 (`seed 42`, 30 s) | [`n30`](artifacts/certificates/n30/) |
| **37** | `6.634134013346` | `6.59861960` | `+0.03551441` | `+0.5382%` | `84.07%` | Gen 21 (`seed 42`, 30 s) | [`n37`](artifacts/certificates/n37/) |
| **38** | `6.707319457803` | `6.70710678` ($6 + \frac{\sqrt{2}}{2}$) | `+0.00021268` | `+0.0032%` | `84.47%` | Gen 21 (`seed 42`, 30 s) | [`n38`](artifacts/certificates/n38/) |
| **39** | `6.824739070250` | `6.81072208` | `+0.01401699` | `+0.2058%` | `83.73%` | Gen 21 (`seed 1337`, 30 s) | [`n39`](artifacts/certificates/n39/) |
| **40** | `6.846667253941` | `6.82842712` ($4 + 2\sqrt{2}$) | `+0.01824013` | `+0.2671%` | `85.33%` | Gen 21 (`seed 2026`, 30 s) | [`n40`](artifacts/certificates/n40/) |

<sub>\*On `N = 17` (`seed 42`), Gen 17 reached `4.68920662` in 15 s (breaking the symmetric $4 + \sqrt{2}/2 \approx 4.707107$ trap), whereas Gen 21 settles at `4.70711841` on `seed 42` — see <a href="#observed-limitations--failure-modes">Observed Limitations & Failure Modes</a>. Because the Rust referee stops relaxation once SAT penetration drops below `verifier::TOLERANCE = 1e-9`, exported certificates record a transparent `~9e-10` homothetic center clearance (`homothetic_clearance` field in `result.json`, shifting `L` by `< 7e-9`) so that every published coordinate set satisfies **exact zero overlap (`0.00e+00 <= 1e-12`)** after 12-decimal JSON serialization.</sub>

---

## Repository Architecture

```text
square-evolve/
├── Cargo.toml                  # Zero-dependency Rust workspace (`verifier` + `candidate`)
├── crates/
│   ├── verifier/               # IMMUTABLE REFEREE: exact 4-axis SAT (`1e-9`), exact AABB `L`, SVG export
│   │   └── src/lib.rs
│   └── candidate/              # EVOLVABLE SOLVER: CLI harness + single-file search strategy
│       └── src/
│           ├── main.rs         # CLI (`--n --budget-ms --seed --out`), referee check, JSON + SVG writer
│           └── strategy.rs     # Active Champion (Gen 21): PBD + Soft-Core LS + Ruin&Recreate + L-BFGS
├── orchestrator/               # Autonomous Python stdlib evolutionary loop (`urllib.request`, zero pip deps)
│   ├── evolve.py               # Archive-based parent selection (70/30), rollback, JSONL + HTML report
│   ├── evaluator.py            # `cargo build --release -p candidate` + 2-stage cascade benchmark
│   ├── llm_client.py           # Gemini REST client (`GEMINI_API_KEY`) + deterministic `--mock` mode
│   └── prompts.py              # Single-hypothesis mutation prompt + `rustc` auto-repair prompt
├── verify/
│   └── verify_certificates.py  # Independent 60-digit Python `decimal` SAT & bounding-box certifier (`1e-12`)
├── artifacts/
│   ├── evolution/              # Milestone SVGs (`Gen 0` → `Gen 21`)
│   └── certificates/           # 12 certified solutions (`n5` .. `n40`, `result.json` + `best.svg`)
└── docs/
    └── EVOLUTION_LOG.md        # Complete Gen 0 → Gen 21 research log (accepted & rejected ideas)
```

---

## Methodology & Transparency

### 1. Strict Referee / Candidate Separation
Following an AlphaEvolve-style evaluation contract, the **referee** (`crates/verifier/src/lib.rs`) is fixed from day zero and never touched during evolution. Only `crates/candidate/src/strategy.rs` (exposing `pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square>`) is allowed to evolve, using **only the Rust standard library (`std`)** with zero external crates and zero hardcoded lookup tables for specific values of $N$.

### 2. Two-Stage Milestone-Guided Evolutionary Trajectory
The active Gen 21 solver in `crates/candidate/src/strategy.rs` was produced through **21 documented generations** (see [`docs/EVOLUTION_LOG.md`](docs/EVOLUTION_LOG.md) for every accepted and rolled-back mutation) across two milestone-guided research phases:

* **Phase I (`Gen 0 → Gen 16`, with Gemini 4 Neon) — Escaping `L = 4.0` and Breaking `3.885618` on `N = 11`:**
  * *From Simulated Annealing to Exact SAT PBD (`Gen 0 → Gen 5`):* Replaced $O(N^2)$ random-walk annealing and vanishing-gradient quadratic penalty forces (FIRE) with **Gauss-Seidel Position-Based Dynamics** projecting analytical translations and torques directly onto Separating Axis Theorem normals and box walls.
  * *Screening, Lossless Hot-Loop & Parallel LS (`Gen 6 → Gen 16`):* Introduced strict two-stage screening, exact AABB early rejection, 4th-order Taylor small-angle updates, decoupled `std::thread::scope` multi-core workers, and **Lubachevsky-Stillinger gentle box compression** with multi-domain orientation seeding and ramped wall rotational torque — breaking the `7 + 4` topological ceiling ($2 + \frac{4\sqrt{2}}{3} \approx 3.885618$) to reach `3.877084` on `N = 11`.
* **Phase II (`Gen 17 → Gen 21`, with Gemini 4 Carbon) — Scaling Past High-Density Glass Jamming (`N = 17..40`):**
  * *$O(N)$ Diffusion Scaling & Zero-Allocation Sweep-and-Prune (`Gen 17`):* Scaled PBD/SOR relaxation schedules with $N$ so pressure waves cross 6–7 square chains before stagnation checks, and added an $O(N)$ insertion-sorted X Sweep-and-Prune pair accelerator for `n >= 16`.
  * *Parametric Structural Domain Decomposition (`Gen 18`):* Added general $N$-parametric crystal generators (opposite Göbel corner staircases + anti-diagonal sheared bands, partial wall frames + single/dual tilted cavities, and vacancy-cluster sheared grids randomized over $D_4$ box symmetries) to bypass Random Close Packing glass jamming above `80%` density.
  * *Soft-Core Growth, Ruin-and-Recreate & Coupled $3N+1$ L-BFGS (`Gen 19 → Gen 21`):* Added soft-core square growth (`s: 0.80 → 1.00`) during initial assembly, stress-guided Ruin-and-Recreate macro-moves (tilted-band collective shear + boundary recruitment, stress-hotspot crystal healing, void teleportation), and a Phase-2 **coupled continuous L-BFGS optimizer** on all $3N + 1$ variables $(x_i, y_i, \theta_i, L)$ using a $C^\infty$ conservative Log-Mean-Exp smooth SAT penalty followed by exact PBD projection.

### 3. Standalone Autonomous Evolutionary Orchestrator
In addition to the milestone-evolved Gen 21 solver, [`orchestrator/evolve.py`](orchestrator/evolve.py) provides a self-contained, zero-`pip`-dependency Python loop that mutates `strategy.rs` via the Gemini REST API (`GEMINI_API_KEY`), auto-repairs `rustc` compiler errors (1 retry), runs a 2-stage cascade filter (`N = 5` smoke test + multi-seed benchmark), maintains a top-5 diversity archive (70% champion / 30% archive parent selection) with automatic rollback on regression, and emits `history.jsonl` + an interactive `report.html` dashboard.

---

## Observed Limitations & Failure Modes

1. **The $4 + \frac{\sqrt{2}}{2} \approx 4.707107$ Symmetric Attractor on `N = 17`:**
   On `N = 17` (best-known bound `4.675600`), 12 corner-staircase squares + 5 diagonal $45^\circ$ squares form a deep, wide attractor at $L = 4.707107$. Gen 17's purely stochastic multi-domain worker escaped this trap on `seed 42` (`L = 4.689207`), whereas Gen 21's structural/soft-core portfolio balance — tuned to prevent glassy jamming on `N = 27..40` — settles into `4.707118` on `seed 42` in 30 s. Escaping `4.7071` reliably on `N = 17` requires multi-angle non-$45^\circ$ shear moves with longer taboo memory against the `12 + 5` motif.
2. **Two-Corner vs. Four-Corner Staircase Topology on `N = 40`:**
   The best-known packing for `N = 40` ($L = 4 + 2\sqrt{2} \approx 6.82842712$) places **four** symmetric $3+2+1 = 6$ staircases in all 4 corners ($24$ axis-aligned squares) around a central $4 \times 4$ rotated crystal ($16$ squares at $45^\circ$). Remarkably, Gen 21 spontaneously discovers the **exact `24 axis-aligned + 16 tilted` partition** (`L = 6.84666725`, `+0.2671%`), but because `init_diagonal_staircases_and_band` seeds staircases in *two* opposite corners rather than *four* corners, one corner square remains dislocated (`78.4°`), tilting the 15-square crystal to `55.3°`. Extending the parametric generator from 2-corner to 4-corner staircases is a direct next step.
3. **Compute Budget Constraints:**
   All experiments and certificates in this repository were produced on a modest **2-vCPU VM (Intel Xeon @ 2.30 GHz)** with **3 s to 30 s wall-clock budgets** per seed, compared to multi-core hour/day runs typically used in dedicated computational geometry record searches.

---

## Quickstart & Reproducibility

### Prerequisites
* **Rust** stable toolchain (`cargo`, `rustc` ≥ 1.75)
* **Python** ≥ 3.10 (standard library only — zero `pip` packages required)

### 1. Certify All 12 Published Packings (60-Digit Independent Verifier)
```bash
python3 verify/verify_certificates.py
```

### 2. Run Unit Tests & Build the Release Solver
```bash
cargo test --workspace
cargo build --release -p candidate
```

### 3. Run the Gen 21 Solver on Any `N`
```bash
# Pack N = 11 unit squares in 3 seconds (hits L ≈ 3.8771)
./target/release/candidate --n 11 --budget-ms 3000 --seed 2026 --out /tmp/pack_n11

# Pack N = 27 unit squares in 30 seconds (hits L ≈ 5.707107 = 5 + sqrt(2)/2)
./target/release/candidate --n 27 --budget-ms 30000 --seed 42 --out /tmp/pack_n27
```
Each run prints a JSON summary to `stdout` and writes `best.svg` and `result.json` to `--out`.

### 4. Run the Autonomous Evolutionary Orchestrator
```bash
# Offline end-to-end test (--mock mode, no API key required)
python3 orchestrator/evolve.py --generations 3 --mock --n 11 --budget-ms 1000

# Live LLM evolution via Gemini REST API
export GEMINI_API_KEY="your_api_key_here"
python3 orchestrator/evolve.py --generations 10 --n 11 --budget-ms 3000 --model gemini-2.5-flash
```

---

## Citation & License

Released under the [MIT License](LICENSE) (`Copyright (c) 2026 takashi-san11`). Citation metadata is provided in [`CITATION.cff`](CITATION.cff).
