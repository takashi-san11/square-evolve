"""Compilation and cascade evaluation harness for the `candidate` Rust crate."""

from __future__ import annotations

import json
import shutil
import subprocess
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any


SMOKE_N = 5
SMOKE_BUDGET_MS = 500
SMOKE_SEED = 42
SMOKE_MAX_SIDE = 3.0
BENCHMARK_SEEDS = (42, 1337)


@dataclass
class BuildResult:
    success: bool
    stderr: str
    elapsed_s: float


@dataclass
class RunMetrics:
    n: int
    seed: int
    budget_ms: int
    valid: bool
    side_length: float | None
    overlap_count: int | None
    max_penetration: float | None
    iterations: int
    elapsed_ms: float
    out_dir: str
    error: str | None = None

    @property
    def iterations_per_sec(self) -> float:
        if self.elapsed_ms <= 0:
            return 0.0
        return self.iterations / (self.elapsed_ms / 1000.0)


@dataclass
class EvalResult:
    valid: bool
    status: str  # "ok", "build_failed", "smoke_failed", "benchmark_invalid"
    score: float | None  # Mean side_length over benchmark seeds if all valid
    smoke: RunMetrics | None = None
    benchmarks: list[RunMetrics] = field(default_factory=list)
    iterations_per_sec: float = 0.0
    best_seed: int | None = None
    best_svg: str | None = None
    build_stderr: str = ""
    build_elapsed_s: float = 0.0

    def to_dict(self) -> dict[str, Any]:
        return {
            "valid": self.valid,
            "status": self.status,
            "score": self.score,
            "iterations_per_sec": round(self.iterations_per_sec, 2),
            "best_seed": self.best_seed,
            "best_svg": self.best_svg,
            "build_elapsed_s": round(self.build_elapsed_s, 3),
            "build_stderr": self.build_stderr,
            "smoke": asdict(self.smoke) if self.smoke else None,
            "benchmarks": [asdict(b) for b in self.benchmarks],
        }


def build_candidate(workspace_root: Path, timeout_s: int = 120) -> BuildResult:
    """Compiles only the `candidate` crate in release mode and captures stderr."""
    start = time.monotonic()
    try:
        proc = subprocess.run(
            ["cargo", "build", "--release", "-p", "candidate"],
            cwd=str(workspace_root),
            capture_output=True,
            text=True,
            timeout=timeout_s,
            check=False,
        )
        elapsed = time.monotonic() - start
        return BuildResult(
            success=(proc.returncode == 0),
            stderr=proc.stderr.strip(),
            elapsed_s=elapsed,
        )
    except subprocess.TimeoutExpired as exc:
        elapsed = time.monotonic() - start
        stderr_tail = exc.stderr.decode("utf-8", errors="replace") if isinstance(exc.stderr, bytes) else (exc.stderr or "")
        return BuildResult(
            success=False,
            stderr=f"cargo build timed out after {timeout_s}s\n{stderr_tail}".strip(),
            elapsed_s=elapsed,
        )


def _run_candidate_once(
    binary_path: Path,
    workspace_root: Path,
    n: int,
    budget_ms: int,
    seed: int,
    out_dir: Path,
) -> RunMetrics:
    out_dir.mkdir(parents=True, exist_ok=True)
    timeout_s = max(10.0, (budget_ms / 1000.0) * 4.0 + 5.0)

    cmd = [
        str(binary_path),
        "--n",
        str(n),
        "--budget-ms",
        str(budget_ms),
        "--seed",
        str(seed),
        "--out",
        str(out_dir),
    ]

    try:
        proc = subprocess.run(
            cmd,
            cwd=str(workspace_root),
            capture_output=True,
            text=True,
            timeout=timeout_s,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return RunMetrics(
            n=n,
            seed=seed,
            budget_ms=budget_ms,
            valid=False,
            side_length=None,
            overlap_count=None,
            max_penetration=None,
            iterations=0,
            elapsed_ms=timeout_s * 1000.0,
            out_dir=str(out_dir),
            error=f"candidate execution timed out after {timeout_s:.1f}s",
        )

    if proc.returncode != 0:
        return RunMetrics(
            n=n,
            seed=seed,
            budget_ms=budget_ms,
            valid=False,
            side_length=None,
            overlap_count=None,
            max_penetration=None,
            iterations=0,
            elapsed_ms=0.0,
            out_dir=str(out_dir),
            error=f"candidate exited with code {proc.returncode}: {proc.stderr.strip()}",
        )

    try:
        payload = json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        return RunMetrics(
            n=n,
            seed=seed,
            budget_ms=budget_ms,
            valid=False,
            side_length=None,
            overlap_count=None,
            max_penetration=None,
            iterations=0,
            elapsed_ms=0.0,
            out_dir=str(out_dir),
            error=f"failed to parse JSON stdout: {exc}",
        )

    side = payload.get("side_length")
    return RunMetrics(
        n=int(payload.get("n", n)),
        seed=int(payload.get("seed", seed)),
        budget_ms=int(payload.get("budget_ms", budget_ms)),
        valid=bool(payload.get("valid", False)),
        side_length=float(side) if side is not None else None,
        overlap_count=payload.get("overlap_count"),
        max_penetration=payload.get("max_penetration"),
        iterations=int(payload.get("iterations", 0)),
        elapsed_ms=float(payload.get("elapsed_ms", 0.0)),
        out_dir=str(out_dir),
    )


def evaluate_candidate(
    workspace_root: Path,
    gen_dir: Path,
    n: int = 11,
    budget_ms: int = 3000,
    seeds: tuple[int, ...] = BENCHMARK_SEEDS,
    build_result: BuildResult | None = None,
) -> EvalResult:
    """Runs the cascade evaluation on the compiled `target/release/candidate` binary.

    Filter 1 (smoke test): --n 5 --budget-ms 500 --seed 42. Reject immediately if
    invalid or side_length > 3.0.
    Filter 2 (benchmark): --n <n> --budget-ms <budget_ms> on seeds (42, 1337).
    Score is the mean side_length across all benchmark seeds iff all are valid.
    """
    gen_dir.mkdir(parents=True, exist_ok=True)

    if build_result is None:
        build_result = build_candidate(workspace_root)

    if not build_result.success:
        result = EvalResult(
            valid=False,
            status="build_failed",
            score=None,
            build_stderr=build_result.stderr,
            build_elapsed_s=build_result.elapsed_s,
        )
        _save_gen_artifacts(gen_dir, result)
        return result

    binary_path = workspace_root / "target" / "release" / "candidate"

    # Filter 1: Smoke test on N=5
    smoke_dir = gen_dir / f"smoke_n{SMOKE_N}_seed{SMOKE_SEED}"
    smoke = _run_candidate_once(
        binary_path=binary_path,
        workspace_root=workspace_root,
        n=SMOKE_N,
        budget_ms=SMOKE_BUDGET_MS,
        seed=SMOKE_SEED,
        out_dir=smoke_dir,
    )

    smoke_passed = (
        smoke.valid
        and smoke.side_length is not None
        and smoke.side_length <= SMOKE_MAX_SIDE
    )
    if not smoke_passed:
        smoke_svg = smoke_dir / "best.svg"
        copied_svg = _copy_best_svg(smoke_svg, gen_dir / "best.svg")
        result = EvalResult(
            valid=False,
            status="smoke_failed",
            score=None,
            smoke=smoke,
            benchmarks=[],
            iterations_per_sec=smoke.iterations_per_sec,
            best_svg=copied_svg,
            build_stderr=build_result.stderr,
            build_elapsed_s=build_result.elapsed_s,
        )
        _save_gen_artifacts(gen_dir, result)
        return result

    # Filter 2: Main benchmark across seeds
    benchmarks: list[RunMetrics] = []
    for seed in seeds:
        seed_dir = gen_dir / f"bench_n{n}_seed{seed}"
        metrics = _run_candidate_once(
            binary_path=binary_path,
            workspace_root=workspace_root,
            n=n,
            budget_ms=budget_ms,
            seed=seed,
            out_dir=seed_dir,
        )
        benchmarks.append(metrics)

    all_valid = all(b.valid and b.side_length is not None for b in benchmarks)
    mean_ips = (
        sum(b.iterations_per_sec for b in benchmarks) / len(benchmarks)
        if benchmarks
        else smoke.iterations_per_sec
    )

    best_bench: RunMetrics | None = None
    valid_benchmarks = [b for b in benchmarks if b.valid and b.side_length is not None]
    if valid_benchmarks:
        best_bench = min(valid_benchmarks, key=lambda b: b.side_length or float("inf"))
    elif benchmarks:
        best_bench = benchmarks[0]

    copied_svg = None
    best_seed = None
    if best_bench is not None:
        best_seed = best_bench.seed
        copied_svg = _copy_best_svg(Path(best_bench.out_dir) / "best.svg", gen_dir / "best.svg")

    if all_valid and benchmarks:
        mean_score = sum(b.side_length for b in benchmarks if b.side_length is not None) / len(benchmarks)
        result = EvalResult(
            valid=True,
            status="ok",
            score=mean_score,
            smoke=smoke,
            benchmarks=benchmarks,
            iterations_per_sec=mean_ips,
            best_seed=best_seed,
            best_svg=copied_svg,
            build_stderr=build_result.stderr,
            build_elapsed_s=build_result.elapsed_s,
        )
    else:
        result = EvalResult(
            valid=False,
            status="benchmark_invalid",
            score=None,
            smoke=smoke,
            benchmarks=benchmarks,
            iterations_per_sec=mean_ips,
            best_seed=best_seed,
            best_svg=copied_svg,
            build_stderr=build_result.stderr,
            build_elapsed_s=build_result.elapsed_s,
        )

    _save_gen_artifacts(gen_dir, result)
    return result


def _copy_best_svg(src: Path, dst: Path) -> str | None:
    if src.exists():
        shutil.copy2(src, dst)
        return str(dst)
    return None


def _save_gen_artifacts(gen_dir: Path, result: EvalResult) -> None:
    result_path = gen_dir / "result.json"
    result_path.write_text(json.dumps(result.to_dict(), indent=2) + "\n", encoding="utf-8")
