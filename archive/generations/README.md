# Archived Milestone Snapshots (`strategy.rs`)

This directory contains verbatim historical snapshots of `crates/candidate/src/strategy.rs` recovered from the original experimental runs (`Gen 0` through `Gen 21`).

## Provenance & Scope

During the 21 evolutionary steps (`Gen 1` to `Gen 21` starting from the `Gen 0` baseline, i.e. 22 candidate versions evaluated in total), mutations that failed to improve upon the reigning champion on the selection benchmark were immediately rolled back in place (`Gen 1–4`, `Gen 7–8`, `Gen 11`, `Gen 14–16`, and `Gen 20`). Consequently, only the **11 accepted milestone versions** (`Gen 0` baseline + 10 accepted improvements) were persisted on disk and are archived here without reconstruction or modification:

| Snapshot File | Generation | Lines | Key Mechanism | Primary Milestone Outcome |
| :--- | :---: | ---: | :--- | :--- |
| [`gen_00_strategy.rs`](gen_00_strategy.rs) | `Gen 0` | 164 | Baseline 1D Simulated Annealing (`x`, `y`, or `θ` single-square moves) | Baseline (`L ≈ 4.0005` on `N = 11`, `seed 42`) |
| [`gen_05_strategy.rs`](gen_05_strategy.rs) | `Gen 5` | 469 | Gauss-Seidel SAT Position-Based Dynamics (PBD) + binary-search box squeeze | Escapes `L = 4.0` on `N = 11` (`3.888240` on `seed 42`) |
| [`gen_06_strategy.rs`](gen_06_strategy.rs) | `Gen 6` | 466 | Two-stage fast screening below `best_L` before deep compression | 3-seed `N = 11` mean `3.888659` |
| [`gen_09_strategy.rs`](gen_09_strategy.rs) | `Gen 9` | 493 | Exact AABB early rejection + 4th-order Taylor rotation update | `+32%` sweep throughput; mean `3.887473` |
| [`gen_10_strategy.rs`](gen_10_strategy.rs) | `Gen 10` | 602 | Dedicated final 15% adiabatic SOR polishing (`ω: 1.05 → 0.60`) | Best seed `3.886746` on `N = 11` |
| [`gen_12_strategy.rs`](gen_12_strategy.rs) | `Gen 12` | 689 | Decoupled multi-core search (`std::thread::scope`) | `1.79M sweeps/s` on 2 vCPUs |
| [`gen_13_strategy.rs`](gen_13_strategy.rs) | `Gen 13` | 780 | Lubachevsky-Stillinger gentle box ramp + multi-domain tilt seeding | Reaches `3.877084` on `N = 11` (`seed 2026`, 3 s) |
| [`gen_17_strategy.rs`](gen_17_strategy.rs) | `Gen 17` | 980 | `O(N)` diffusion scaling + zero-allocation 1D X Sweep-and-Prune (`n >= 16`) | Reaches `4.689207` on `N = 17` (`seed 42`, 15 s) |
| [`gen_18_strategy.rs`](gen_18_strategy.rs) | `Gen 18` | 1340 | Parametric structural domain generators (corner staircases, frames, D₄) | Reaches `5.707505` on `N = 27` (`seed 42`, 15 s) |
| [`gen_19_strategy.rs`](gen_19_strategy.rs) | `Gen 19` | 1511 | Soft-core square growth (`s: 0.80 → 1.00`) + chord-weighted bands | Breaks below `6.0` on `N = 29` (`5.965328` at 15 s) |
| [`gen_21_strategy.rs`](gen_21_strategy.rs) | `Gen 21` | 2256 | Stress-guided Ruin-and-Recreate + Phase-2 coupled `3N + 1` L-BFGS | Raw Gen 21 snapshot (`crates/candidate/src/strategy.rs` adds unit tests & lint annotations) |

See [`../../docs/EVOLUTION_LOG.md`](../../docs/EVOLUTION_LOG.md) for the chronological log of all 22 evaluated versions (including the 11 rolled-back experiments).

## Recompiling Any Archived Milestone

Every file in this folder implements the exact same public signature `pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square>` (plus `pub fn last_iterations() -> u64`) with zero external dependencies. To compile and test any historical snapshot (for example `Gen 17` on `N = 17`):

```bash
# Temporarily swap in an archived strategy (e.g. Gen 17)
cp archive/generations/gen_17_strategy.rs crates/candidate/src/strategy.rs
cargo build --release -p candidate
./target/release/candidate --n 17 --budget-ms 15000 --seed 42 --out /tmp/repro_gen17_n17
python3 verify/verify_certificates.py --file /tmp/repro_gen17_n17/result.json

# Restore the active Gen 21 solver afterwards
git checkout -- crates/candidate/src/strategy.rs
```
