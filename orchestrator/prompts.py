"""Prompt builders for strategy mutation and rustc auto-repair."""

from __future__ import annotations

from typing import Any


def _fmt_score(value: float | None) -> str:
    if value is None:
        return "N/A"
    return f"{value:.6f}"


def build_mutation_prompt(
    *,
    parent_code: str,
    parent_gen: int,
    parent_n5_score: float | None,
    parent_bench_n: int,
    parent_bench_score: float | None,
    parent_bench_seeds: dict[int, float | None],
    parent_iters_per_sec: float,
    top_archive: list[dict[str, Any]],
    generation: int,
) -> str:
    """Builds the mutation prompt for generating the next candidate `strategy.rs`."""
    seed_lines = ", ".join(
        f"seed {seed}: L={_fmt_score(score)}" for seed, score in sorted(parent_bench_seeds.items())
    )

    archive_lines = []
    for rank, entry in enumerate(top_archive[:3], start=1):
        idea = (entry.get("idea") or "Baseline / no description").replace("\n", " ")
        archive_lines.append(
            f"  {rank}. Gen {entry['generation']}: "
            f"L(N={parent_bench_n})={_fmt_score(entry.get('score'))}, "
            f"L(N=5)={_fmt_score(entry.get('smoke_score'))}, "
            f"iter/s={entry.get('iterations_per_sec', 0.0):,.0f} — {idea}"
        )
    archive_block = "\n".join(archive_lines) if archive_lines else "  (empty archive)"

    return f"""You are a computational geometry and combinatorial optimization researcher writing high-performance Rust.
Your goal is to evolve `crates/candidate/src/strategy.rs` for the **Square Packing in a Square** problem: pack `N` unit squares of side `1.0` (each defined by center `(x, y)` and angle `theta` in radians) without overlap inside the smallest possible axis-aligned enclosing square of side `L`.

An immutable referee (`verifier`) checks pairwise non-overlap via exact 4-axis SAT with numerical tolerance `1e-9` and computes the exact enclosing square side `L`.

## Context for Generation {generation}

### Selected Parent: Generation {parent_gen}
- Stage-1 smoke filter (N=5, 500 ms, seed 42): L = {_fmt_score(parent_n5_score)}
- Stage-2 main benchmark (N={parent_bench_n}, mean over 2 seeds): L = {_fmt_score(parent_bench_score)} ({seed_lines})
- Measured throughput: {parent_iters_per_sec:,.0f} iterations/second

### Top 3 Strategies in Archive
{archive_block}

## Full Parent Source (`crates/candidate/src/strategy.rs`)

```rust
{parent_code.rstrip()}
```

## Task

Propose **one clear, focused algorithmic improvement** to lower `L` on N={parent_bench_n} (while remaining fast and valid on N=5).
Examples of candidate directions (pick ONE coherent hypothesis):
- Incremental O(N) evaluation or spatial pruning instead of O(N^2) all-pairs checks.
- Cooperative multi-square moves (coupled translation + rotation, Position-Based Dynamics on SAT normals, pair swaps, collective band shear, or wall alignment).
- Multi-start basin-hopping, Lubachevsky-Stillinger gentle box compression, or soft-core growth schedules.
- Dedicated final continuous polishing (SOR over-relaxation or smooth penalty gradient / L-BFGS refinement).
- Parametric structural initializations (corner staircases, tilted interior lattices, dihedral symmetries).

## STRICT Requirements
1. **ZERO external crates**: use only Rust `std` and the local `verifier` crate (`verifier::Square`, plus optional helpers from `verifier` such as `sat_penetration`, `bounding_square_side`, `TOLERANCE`).
2. **Exact public signatures**: preserve `pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square>` and `pub fn last_iterations() -> u64`.
3. Respect `time_budget_ms` strictly in wall-clock time, keep thread seeds deterministic from `seed`, and always return a valid configuration (zero overlap > `1e-9`, exactly `n` finite squares).
4. **Mandatory header**: summarize your algorithmic hypothesis in **exactly 2 comment lines (`// ...`) at the very top of the file**.
5. **Output format**: return the **complete, compilable** `strategy.rs` file inside a single ```rust ... ``` code block.
"""


def build_repair_prompt(*, failed_code: str, compiler_error: str) -> str:
    """Builds the auto-correction prompt when `cargo build --release -p candidate` fails."""
    trimmed_err = compiler_error.strip()
    if len(trimmed_err) > 4000:
        trimmed_err = trimmed_err[:4000] + "\n... (error output truncated)"

    return f"""Rust compilation (`cargo build --release -p candidate`) failed on the proposed `crates/candidate/src/strategy.rs` below.

## `rustc` Compiler Error
```text
{trimmed_err}
```

## Failed Candidate Source
```rust
{failed_code.rstrip()}
```

## Repair Instructions
- Fix only the compilation errors while preserving the proposed algorithmic idea and the 2-line leading comment header.
- Strict reminders:
  - Zero external crates (only `std` and `verifier::Square` / `verifier` helpers).
  - Keep the exact signatures `pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square>` and `pub fn last_iterations() -> u64`.
- Return the complete, repaired `strategy.rs` file inside a single ```rust ... ``` code block.
"""
