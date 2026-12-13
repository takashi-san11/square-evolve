# `square-evolve` — Evolutionary Algorithm Discovery for Square Packing in a Square

[![CI](https://github.com/takashi-san11/square-evolve/actions/workflows/ci.yml/badge.svg)](https://github.com/takashi-san11/square-evolve/actions/workflows/ci.yml)
![Rust: Zero External Crates](https://img.shields.io/badge/rust-std%20only%20(zero%20deps)-dea584?logo=rust)
![Verification: 60-Digit Decimal SAT Check](https://img.shields.io/badge/verification-60--digit%20Decimal%20SAT%20check-10b981)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

`square-evolve` is an open, reproducible experimental testbed for **AI-assisted evolutionary algorithm discovery**, pairing a **zero-dependency Rust solver** with an **immutable geometric referee** and an **independent Python `decimal` verifier** on the classic **Square Packing in a Square** problem:

> Pack *N* unit squares (side length 1) without overlap inside the smallest possible axis-aligned enclosing square of side length *L*.

> **Scope & Positioning:** **No new world records are claimed.** All packings reported here match or approach established mathematical bounds (see [squaremath.org](https://squaremath.org/)). This repository focuses on **engineering and geometric rigor, strict referee/candidate separation, zero-dependency reproducibility, independent 60-digit `Decimal` verification of serialized coordinates, and experimental transparency** (including archived milestone snapshots, rolled-back mutations, and observed failure modes).

---

## Visual Progression: From `Gen 0` to `Gen 21`

Starting from a minimal 1D Simulated Annealing baseline (**Gen 0**, stalled near the `L ≈ 4.00` integer grid on `N = 11`), **21 evolutionary steps (`Gen 1` through `Gen 21`, 22 versions evaluated in total)** progressed through exact SAT Position-Based Dynamics (**Gen 5**), lossless AABB + Taylor-4 acceleration with adiabatic SOR polishing (**Gen 10**), multi-core Lubachevsky-Stillinger domain assembly (**Gen 13**, crossing the `2 + 4√2/3 ≈ 3.885618` barrier to `3.877084`), `O(N)` diffusion scaling with Sweep-and-Prune (**Gen 17**, crossing `4 + √2/2` on `N = 17` to `4.689207`), and soft-core growth + stress-guided Ruin-and-Recreate + coupled `3N + 1` L-BFGS polishing (**Gen 21**):

<table>
  <tr>
    <td align="center" width="33%">
      <img src="artifacts/evolution/gen0_n11.svg" alt="Gen 0 N=11" width="100%"/><br/>
      <sub><b>Gen 0 Baseline (N = 11)</b><br/>1D Simulated Annealing — stalled at <code>L = 4.00046564</code></sub>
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
      <sub><b>Gen 13 (N = 11)</b><br/>LS Gentle Ramp + Multi-Domain — <code>6 + 5</code> motif at <code>L = 3.87708359</code></sub>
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
      <sub><b>N = 11</b> — <code>L = 3.877083620954857</code><br/>6 axis-aligned + 5 tilted (<code>49.8°</code>)</sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n19/best.svg" alt="Certified N=19" width="100%"/><br/>
      <sub><b>N = 19</b> — <code>L = 4.885705705532891</code><br/><code>+0.0018%</code> above <code>3 + 4√2/3</code></sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n27/best.svg" alt="Certified N=27" width="100%"/><br/>
      <sub><b>N = 27</b> — <code>L = 5.707106840737519</code><br/>Göbel <code>10 + 7 + 10</code> diagonal band (<code>82.90%</code> density)</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n38/best.svg" alt="Certified N=38" width="100%"/><br/>
      <sub><b>N = 38</b> — <code>L = 6.707319457830415</code><br/><code>+0.0032%</code> above <code>6 + √2/2</code> (<code>84.47%</code> density)</sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n39/best.svg" alt="Certified N=39" width="100%"/><br/>
      <sub><b>N = 39</b> — <code>L = 6.824752365427045</code><br/>4-angle fanned arch, <code>+0.2060%</code> gap</sub>
    </td>
    <td align="center" width="33%">
      <img src="artifacts/certificates/n40/best.svg" alt="Certified N=40" width="100%"/><br/>
      <sub><b>N = 40</b> — <code>L = 6.846667253968117</code><br/><code>24 + 16</code> crystal partition (<code>85.33%</code> density)</sub>
    </td>
  </tr>
</table>

---

## Certified Benchmark Results (`N = 5` to `N = 40`)

Every row below is emitted directly by the active **Gen 21** solver (`crates/candidate/src/strategy.rs`), matches [`artifacts/certificates/n<N>/result.json`](artifacts/certificates/) verbatim (uniform 15-decimal JSON schema), and is verified by [`verify/verify_certificates.py`](verify/verify_certificates.py), which **evaluates the serialized 15-decimal JSON coordinates in 60-digit `Decimal` arithmetic** with **zero pairwise overlap (`max_penetration = 0.00e+00 <= 1e-12`)** and **`|ΔL| <= 1.00e-15`**. Reference bounds are taken from [squaremath.org](https://squaremath.org/) and the published square-packing literature.

| `N` | Certified `L` (`result.json`) | Reference Bound | Absolute Gap (`ΔL`) | Relative Gap | Packing Density (`N / L²`) | Provenance (2 vCPUs) | Certificate |
| :-: | :---: | :---: | :---: | :---: | :---: | :--- | :---: |
| **5** | `2.707113982266433` | `2.70710678` (`2 + √2/2`) | `+0.00000720` | `+0.0003%` | `68.23%` | Gen 21 (`seed 1337`, 3 s) | [`n5`](artifacts/certificates/n5/) |
| **11** | `3.877083620954857` | `3.87708359` | `+0.00000003` | `+0.0000%` | `73.18%` | Gen 21 (`seed 42`, 10 s) | [`n11`](artifacts/certificates/n11/) |
| **17** | `4.707118417211238` | `4.67553009` (Bidwell, 1998) | `+0.03158833` | `+0.6756%` | `76.73%` | Gen 21 (`seed 42`, 30 s)\* | [`n17`](artifacts/certificates/n17/) |
| **19** | `4.885705705532891` | `4.88561808` (`3 + 4√2/3`) | `+0.00008763` | `+0.0018%` | `79.60%` | Gen 21 (`seed 42`, 30 s) | [`n19`](artifacts/certificates/n19/) |
| **27** | `5.707106840737519` | `5.70710678` (`5 + √2/2`) | `+0.00000006` | `+0.0000%` | `82.90%` | Gen 21 (`seed 42`, 30 s) | [`n27`](artifacts/certificates/n27/) |
| **28** | `5.846225551498515` | `5.82444500` | `+0.02178055` | `+0.3740%` | `81.92%` | Gen 21 (`seed 42`, 30 s) | [`n28`](artifacts/certificates/n28/) |
| **29** | `5.965130391804832` | `5.93383400` | `+0.03129639` | `+0.5274%` | `81.50%` | Gen 21 (`seed 42`, 30 s) | [`n29`](artifacts/certificates/n29/) |
| **30** | `6.000000006111096` | `6.00000000` | `+0.00000001` | `+0.0000%` | `83.33%` | Gen 21 (`seed 42`, 30 s) | [`n30`](artifacts/certificates/n30/) |
| **37** | `6.634176419069812` | `6.59861960` | `+0.03555682` | `+0.5389%` | `84.07%` | Gen 21 (`seed 42`, 30 s) | [`n37`](artifacts/certificates/n37/) |
| **38** | `6.707319457830415` | `6.70710678` (`6 + √2/2`) | `+0.00021268` | `+0.0032%` | `84.47%` | Gen 21 (`seed 42`, 30 s) | [`n38`](artifacts/certificates/n38/) |
| **39** | `6.824752365427045` | `6.81072208` | `+0.01403029` | `+0.2060%` | `83.73%` | Gen 21 (`seed 1337`, 30 s) | [`n39`](artifacts/certificates/n39/) |
| **40** | `6.846667253968117` | `6.82842712` (`4 + 2√2`) | `+0.01824013` | `+0.2671%` | `85.33%` | Gen 21 (`seed 2026`, 30 s) | [`n40`](artifacts/certificates/n40/) |

<sub>\*On `N = 17`, all 12 certificates in `artifacts/certificates/` are emitted by the active **Gen 21** solver (`L = 4.707118417211238` on `seed 42`, `4.707113227606926` on `seed 99`), which settles in the symmetric `4 + √2/2 ≈ 4.707107` motif on 2 vCPUs. The earlier archived milestone <a href="archive/generations/gen_17_strategy.rs"><code>archive/generations/gen_17_strategy.rs</code></a> reached <code>L = 4.68920662</code> (<code>+0.2925%</code> above Bidwell's <code>4.67553009</code> bound; `seed 42`, 15 s, shown in <code>artifacts/evolution/gen17_n17.svg</code>) — see <a href="#observed-limitations--failure-modes">Observed Limitations &amp; Failure Modes</a>.<br/>
<b>Post-serialization clearance:</b> Because the Rust referee stops relaxation once in-memory `f64` SAT penetration drops below `verifier::TOLERANCE = 1e-9`, `crates/candidate/src/main.rs` rounds `(x, y, theta)` to 15 decimal places before writing `result.json` and, when any pair has `< 1e-11` separating margin, applies a deterministic minimal homothetic center expansion (`homothetic_clearance`, typically `~6.7e-10..1.0e-9`, shifting `L` by `< 7e-9`) so that every `result.json` emitted by `candidate` passes 60-digit `Decimal` verification with `overlap_count == 0` and `max_penetration == 0.0`. Configurations that fail `verifier::verify` (`penetration > 1e-9`) are never expanded or masked.</sub>

---

## Repository Architecture

```text
square-evolve/
├── Cargo.toml                  # Zero-dependency Rust workspace (`verifier` + `candidate`, v1.0.0)
├── crates/
│   ├── verifier/               # IMMUTABLE REFEREE: exact 4-axis SAT (`1e-9`), exact AABB `L`, SVG export
│   │   └── src/lib.rs
│   └── candidate/              # EVOLVABLE SOLVER: CLI harness + single-file search strategy
│       └── src/
│           ├── main.rs         # CLI, 15-decimal quantization + deterministic clearance, JSON + SVG writer
│           └── strategy.rs     # Active Solver (Gen 21): PBD + Soft-Core LS + Ruin&Recreate + L-BFGS
├── archive/
│   └── generations/            # Verbatim historical `strategy.rs` snapshots (11 accepted milestones, Gen 0..21)
├── orchestrator/               # Autonomous Python stdlib evolutionary loop (`urllib.request`, zero pip deps)
│   ├── evolve.py               # Archive-based parent selection (70/30), rollback, JSONL + HTML report
│   ├── evaluator.py            # `cargo build --release -p candidate` + 2-stage cascade benchmark
│   ├── llm_client.py           # Gemini REST client (`GEMINI_API_KEY`, `GEMINI_MODEL`) + `--mock` mode
│   └── prompts.py              # Single-hypothesis mutation prompt + `rustc` auto-repair prompt
├── verify/
│   ├── verify_certificates.py  # Independent Python `decimal` verifier (60-digit SAT on serialized JSON, `--file`)
│   └── test_verifier.py        # Positive & adversarial negative unit tests for the 60-digit verifier
├── artifacts/
│   ├── evolution/              # Milestone SVGs (`Gen 0` → `Gen 21`)
│   └── certificates/           # 12 certified Gen 21 solutions (`n5` .. `n40`, `result.json` + `best.svg`)
└── docs/
    └── EVOLUTION_LOG.md        # Complete Gen 0 → Gen 21 research log (22 evaluated versions)
```

---

## Methodology & Transparency

### 1. Strict Referee / Candidate Separation
Following an immutable-evaluator contract, the **referee** (`crates/verifier/src/lib.rs`) is fixed from day zero and never modified during evolution. Only `crates/candidate/src/strategy.rs` (exposing `pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square>`) evolves, using **only the Rust standard library (`std`)** with zero external crates and zero lookup tables for specific values of *N*.

### 2. Two-Phase Milestone-Guided Evolutionary Trajectory
Starting from the **Gen 0** baseline, the solver underwent **21 evolutionary steps (`Gen 1` through `Gen 21`, 22 candidate versions evaluated in total)**: 10 mutations beat the reigning benchmark and were retained (all 11 milestone `strategy.rs` snapshots, including `Gen 0`, are archived in [`archive/generations/`](archive/generations/)), while 11 mutations regressed or stalled and were rolled back (see [`docs/EVOLUTION_LOG.md`](docs/EVOLUTION_LOG.md)):

* **Phase I (`Gen 0 → Gen 16`, with Gemini 4 Neon) — Escaping `L = 4.0` and Crossing `3.885618` on `N = 11`:**
  * *From Simulated Annealing to Exact SAT PBD (`Gen 0 → Gen 5`):* Replaced `O(N²)` random-walk annealing and vanishing-gradient quadratic penalty forces (FIRE) with **Gauss-Seidel Position-Based Dynamics** projecting analytical translations and torques directly onto Separating Axis Theorem normals and box walls.
  * *Screening, Lossless Hot-Loop & Parallel LS (`Gen 6 → Gen 16`):* Added two-stage screening, exact AABB early rejection, 4th-order Taylor small-angle updates, decoupled `std::thread::scope` multi-core workers, and **Lubachevsky-Stillinger gentle box compression** with multi-domain orientation seeding and ramped wall rotational torque — crossing the `7 + 4` topological ceiling (`2 + 4√2/3 ≈ 3.885618`) to `3.877084` on `N = 11`.
* **Phase II (`Gen 17 → Gen 21`, with Gemini 4 Carbon) — Scaling Past High-Density Jamming (`N = 17..40`):**
  * *`O(N)` Diffusion Scaling & Zero-Allocation Sweep-and-Prune (`Gen 17`):* Scaled PBD/SOR relaxation schedules with *N* so pressure waves cross 6–7 square chains before stagnation checks, and added an `O(N)` insertion-sorted X Sweep-and-Prune pair accelerator for `n >= 16`.
  * *Parametric Structural Domain Decomposition (`Gen 18`):* Added general *N*-parametric crystal generators (opposite Göbel corner staircases + anti-diagonal sheared bands, partial wall frames + single/dual tilted cavities, and vacancy-cluster sheared grids randomized over D₄ box symmetries) to reduce Random Close Packing jamming above `80%` density.
  * *Soft-Core Growth, Ruin-and-Recreate & Coupled `3N + 1` L-BFGS (`Gen 19 → Gen 21`):* Added soft-core square growth (`s: 0.80 → 1.00`) during initial assembly, stress-guided Ruin-and-Recreate macro-moves (tilted-band collective shear + boundary recruitment, stress-hotspot crystal healing, void teleportation), and a Phase-2 **coupled continuous L-BFGS optimizer** on all `3N + 1` variables `(xᵢ, yᵢ, θᵢ, L)` using a smooth (`C∞`) conservative Log-Mean-Exp SAT penalty followed by exact PBD projection.

### 3. Standalone Autonomous Evolutionary Orchestrator
In addition to the milestone-guided trajectory above, [`orchestrator/evolve.py`](orchestrator/evolve.py) provides a self-contained, zero-`pip`-dependency Python loop that mutates `strategy.rs` via the Gemini REST API (`GEMINI_API_KEY`, configurable via `--model` or `GEMINI_MODEL`), auto-repairs `rustc` compiler errors (1 retry), runs a 2-stage cascade filter (`N = 5` smoke test + multi-seed benchmark), maintains a top-5 diversity archive (70% champion / 30% archive parent selection) with automatic rollback on regression, and writes `history.jsonl` + an HTML report.

---

## Observed Limitations & Failure Modes

1. **The `4 + √2/2 ≈ 4.707107` Symmetric Attractor on `N = 17`:**
   On `N = 17` (reference bound `4.67553009`, Bidwell 1998), 12 corner-staircase squares + 5 diagonal 45° squares form a wide local attractor at `L = 4.707107`. Archived [`gen_17_strategy.rs`](archive/generations/gen_17_strategy.rs), whose workers both ran purely stochastic multi-domain restarts, escaped this motif on `seed 42` (`L = 4.689207`, `+0.2925%` gap). In **Gen 21**, dedicating half of a 2-vCPU budget to structural staircase/frame seeding (`tid & 1 == 1`) — introduced to prevent `L = 6.0 / 7.0` grid jamming on `N = 27..40` — reduces stochastic escape trials on `N = 17`, so 30-second runs on 2 vCPUs settle at `4.707113–4.707118` (`+0.6756%`). Escaping `4.7071` consistently on `N = 17` without regressing on `N >= 27` requires non-45° collective shear moves and explicit taboo penalties against the `12 + 5` motif.
2. **Two-Corner vs. Four-Corner Staircase Topology on `N = 40`:**
   The best-known packing for `N = 40` (`L = 4 + 2√2 ≈ 6.82842712`) places **four** symmetric `3 + 2 + 1 = 6` staircases in all 4 corners (24 axis-aligned squares) around a central 4 × 4 rotated crystal (16 squares at 45°). Gen 21 finds the `24 axis-aligned + 16 tilted` partition (`L = 6.84666725`, `+0.2671%`), but because `init_diagonal_staircases_and_band` seeds staircases in *two* opposite corners rather than *four* corners, one corner square remains dislocated (`78.4°`), tilting the 15-square crystal to `55.3°`. Extending the parametric generator from 2-corner to 4-corner staircases is a natural next step.
3. **Compute Budget Constraints:**
   All experiments and certificates in this repository were produced on a **2-vCPU VM (Intel Xeon @ 2.30 GHz)** with **3 s to 30 s wall-clock budgets** per seed, rather than multi-core hour- or day-long searches.

---

## Quickstart & Reproducibility

### Prerequisites
* **Rust** stable toolchain (`cargo`, `rustc` ≥ 1.75)
* **Python** ≥ 3.10 (standard library only — zero `pip` packages required)

### 1. Verify All 12 Published Certificates & Run Verifier Unit Tests
```bash
python3 verify/verify_certificates.py
python3 -m unittest discover -s verify -p "test_*.py" -v
```

### 2. Lint, Run Workspace Unit Tests & Build the Release Solver
```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p candidate
```

### 3. Run the Solver & Immediately Certify the Fresh Output
```bash
# Pack N = 17 unit squares in 5 seconds and verify the fresh result.json at 1e-12 SAT tolerance
./target/release/candidate --n 17 --budget-ms 5000 --seed 42 --out /tmp/pack_n17
python3 verify/verify_certificates.py --file /tmp/pack_n17/result.json

# Pack N = 27 unit squares in 30 seconds (reaches L ≈ 5.707107 = 5 + √2/2) and certify
./target/release/candidate --n 27 --budget-ms 30000 --seed 42 --out /tmp/pack_n27
python3 verify/verify_certificates.py --file /tmp/pack_n27/result.json
```
Each run prints a JSON summary to `stdout`, writes `best.svg` and 15-decimal `result.json` (with deterministic `homothetic_clearance`) to `--out`, and can be verified directly via `python3 verify/verify_certificates.py --file <path/to/result.json>`.

### 4. Run the Autonomous Evolutionary Orchestrator
```bash
# Offline end-to-end test (--mock mode, no API key required)
python3 orchestrator/evolve.py --generations 3 --mock --n 11 --budget-ms 1000

# Live LLM evolution via Gemini REST API (model via GEMINI_MODEL or --model; default: gemini-2.5-flash)
export GEMINI_API_KEY="your_api_key_here"
export GEMINI_MODEL="gemini-2.5-flash"
python3 orchestrator/evolve.py --generations 10 --n 11 --budget-ms 3000
```

---

## Citation & License

Released under the [MIT License](LICENSE) (`Copyright (c) 2026 takashi-san11`). Citation metadata is provided in [`CITATION.cff`](CITATION.cff).
