#!/usr/bin/env python3
"""Main evolutionary loop orchestrator for `square-evolve`."""

from __future__ import annotations

import argparse
import datetime as dt
import html
import json
import random
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

# Support both `python3 orchestrator/evolve.py` and `python3 -m orchestrator.evolve`.
_SCRIPT_DIR = Path(__file__).resolve().parent
if str(_SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(_SCRIPT_DIR))

from evaluator import (  # noqa: E402
    BENCHMARK_SEEDS,
    SMOKE_N,
    EvalResult,
    build_candidate,
    evaluate_candidate,
)
from llm_client import (  # noqa: E402
    DEFAULT_MODEL,
    LLMClient,
    extract_idea_summary,
    extract_rust_code,
)
from prompts import build_mutation_prompt, build_repair_prompt  # noqa: E402


ARCHIVE_SIZE = 5
CHAMPION_SELECT_PROB = 0.70


@dataclass
class ArchiveEntry:
    generation: int
    score: float
    smoke_score: float | None
    bench_seeds: dict[int, float | None]
    iterations_per_sec: float
    idea: str
    code: str
    svg_path: str | None

    def to_prompt_dict(self) -> dict[str, Any]:
        return {
            "generation": self.generation,
            "score": self.score,
            "smoke_score": self.smoke_score,
            "iterations_per_sec": self.iterations_per_sec,
            "idea": self.idea,
        }


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Evolutionary orchestrator for square-evolve (LLM mutation + immutable Rust referee)."
    )
    parser.add_argument(
        "--generations",
        type=int,
        default=10,
        help="Number of generations to evolve after Gen 0 baseline (default: 10).",
    )
    parser.add_argument(
        "--n",
        type=int,
        default=11,
        help="Number of unit squares for the main benchmark (default: 11).",
    )
    parser.add_argument(
        "--budget-ms",
        type=int,
        default=3000,
        help="Time budget per benchmark seed in milliseconds (default: 3000).",
    )
    parser.add_argument(
        "--mock",
        action="store_true",
        help=(
            "Offline smoke-test mode without API calls: applies local test mutations "
            "and restores the original `strategy.rs` on exit."
        ),
    )
    parser.add_argument(
        "--model",
        type=str,
        default=DEFAULT_MODEL,
        help=(
            f"Gemini model name (overrides GEMINI_MODEL env var; "
            f"active default: {DEFAULT_MODEL})."
        ),
    )
    parser.add_argument(
        "--seed",
        type=int,
        default=42,
        help="Random seed for parent selection and --mock mode (default: 42).",
    )
    return parser.parse_args(argv)


def _select_parent(archive: list[ArchiveEntry], rng: random.Random) -> ArchiveEntry:
    """70% champion, 30% another member from the top-5 archive for diversity."""
    if len(archive) == 1 or rng.random() < CHAMPION_SELECT_PROB:
        return archive[0]
    return rng.choice(archive[1:])


def _insert_archive(archive: list[ArchiveEntry], entry: ArchiveEntry) -> list[ArchiveEntry]:
    updated = archive + [entry]
    updated.sort(key=lambda item: item.score)
    return updated[:ARCHIVE_SIZE]


def _bench_seed_map(eval_result: EvalResult) -> dict[int, float | None]:
    return {b.seed: b.side_length for b in eval_result.benchmarks}


def _append_history(history_path: Path, record: dict[str, Any]) -> None:
    with history_path.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(record, ensure_ascii=False) + "\n")


def _build_evolution_chart_svg(history: list[dict[str, Any]]) -> str:
    """Generates a self-contained inline SVG plot of L across generations."""
    width, height = 760, 280
    pad_l, pad_r, pad_t, pad_b = 64, 28, 24, 42
    plot_w = width - pad_l - pad_r
    plot_h = height - pad_t - pad_b

    valid_points = [
        (int(h["generation"]), float(h["score"]))
        for h in history
        if h.get("valid") and h.get("score") is not None
    ]

    if not valid_points:
        return (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" class="chart">'
            f'<rect width="100%" height="100%" fill="#ffffff" rx="8"/>'
            f'<text x="{width/2}" y="{height/2}" text-anchor="middle" fill="#64748b" font-size="14">'
            f'No valid generation recorded</text></svg>'
        )

    max_gen = max(int(h["generation"]) for h in history)
    max_gen_span = max(max_gen, 1)

    scores = [s for _, s in valid_points]
    y_min_raw = min(scores)
    y_max_raw = max(scores)
    span = y_max_raw - y_min_raw
    margin = max(span * 0.15, 0.02)
    y_min = y_min_raw - margin
    y_max = y_max_raw + margin

    def sx(gen: int) -> float:
        return pad_l + (gen / max_gen_span) * plot_w

    def sy(val: float) -> float:
        return pad_t + (1.0 - (val - y_min) / (y_max - y_min)) * plot_h

    # Grid lines (5 horizontal ticks)
    grid_parts: list[str] = []
    for i in range(5):
        frac = i / 4.0
        val = y_min + frac * (y_max - y_min)
        y = sy(val)
        grid_parts.append(
            f'<line x1="{pad_l}" y1="{y:.1f}" x2="{width - pad_r}" y2="{y:.1f}" '
            f'stroke="#e2e8f0" stroke-width="1"/>'
        )
        grid_parts.append(
            f'<text x="{pad_l - 8}" y="{y + 4:.1f}" text-anchor="end" '
            f'font-size="11" fill="#475569" font-family="monospace">{val:.4f}</text>'
        )

    # X-axis ticks
    x_ticks: list[str] = []
    for gen in range(0, max_gen + 1):
        x = sx(gen)
        x_ticks.append(
            f'<text x="{x:.1f}" y="{height - 14}" text-anchor="middle" '
            f'font-size="11" fill="#475569" font-family="monospace">G{gen}</text>'
        )

    # Valid scores polyline
    score_poly = " ".join(f"{sx(g):.1f},{sy(s):.1f}" for g, s in valid_points)

    # Best-so-far step curve
    best_points: list[tuple[int, float]] = []
    running_best = float("inf")
    for g, s in valid_points:
        if s < running_best:
            running_best = s
        best_points.append((g, running_best))
    best_poly = " ".join(f"{sx(g):.1f},{sy(s):.1f}" for g, s in best_points)

    dots = "\n".join(
        f'<circle cx="{sx(g):.1f}" cy="{sy(s):.1f}" r="4.5" fill="#3b82f6" stroke="#ffffff" stroke-width="1.5">'
        f'<title>Gen {g}: L = {s:.6f}</title></circle>'
        for g, s in valid_points
    )

    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" class="chart">
  <rect width="100%" height="100%" fill="#ffffff" rx="8"/>
  {"".join(grid_parts)}
  <line x1="{pad_l}" y1="{pad_t}" x2="{pad_l}" y2="{height - pad_b}" stroke="#94a3b8" stroke-width="1.5"/>
  <line x1="{pad_l}" y1="{height - pad_b}" x2="{width - pad_r}" y2="{height - pad_b}" stroke="#94a3b8" stroke-width="1.5"/>
  {"".join(x_ticks)}
  <polyline fill="none" stroke="#93c5fd" stroke-width="2" points="{score_poly}"/>
  <polyline fill="none" stroke="#10b981" stroke-width="2.5" stroke-dasharray="6,3" points="{best_poly}"/>
  {dots}
  <text x="{pad_l + 8}" y="{pad_t + 14}" font-size="11" fill="#10b981" font-weight="600">— Cumulative Best L</text>
  <text x="{pad_l + 155}" y="{pad_t + 14}" font-size="11" fill="#3b82f6" font-weight="600">● Per-Generation L</text>
</svg>"""


def _read_inline_svg(svg_path: str | None) -> str:
    if not svg_path:
        return '<div class="svg-empty">SVG not available</div>'
    path = Path(svg_path)
    if not path.exists():
        return '<div class="svg-empty">SVG file not found</div>'
    content = path.read_text(encoding="utf-8")
    # Strip XML declaration so SVG embeds cleanly inside HTML5.
    if content.startswith("<?xml"):
        _, _, content = content.partition("?>")
    return content.strip()


def write_report_html(
    *,
    run_dir: Path,
    run_id: str,
    mode_label: str,
    bench_n: int,
    budget_ms: int,
    history: list[dict[str, Any]],
    baseline: ArchiveEntry,
    champion: ArchiveEntry,
) -> Path:
    """Generates a self-contained HTML report with evolution chart and Gen 0 vs Best SVG comparison."""
    chart_svg = _build_evolution_chart_svg(history)
    gen0_svg = _read_inline_svg(baseline.svg_path)
    best_svg = _read_inline_svg(champion.svg_path)

    delta = baseline.score - champion.score
    pct = (delta / baseline.score * 100.0) if baseline.score > 0 else 0.0
    valid_count = sum(1 for h in history if h.get("valid"))

    rows_html: list[str] = []
    for h in history:
        status = h.get("status", "unknown")
        badge_cls = "badge-ok" if h.get("valid") else "badge-fail"
        smoke_s = f"{h['smoke_score']:.6f}" if h.get("smoke_score") is not None else "—"
        score_s = f"{h['score']:.6f}" if h.get("score") is not None else "—"
        seeds = h.get("bench_seeds") or {}
        v42 = seeds.get("42", seeds.get(42))
        v1337 = seeds.get("1337", seeds.get(1337))
        s42 = f"{v42:.6f}" if v42 is not None else "—"
        s1337 = f"{v1337:.6f}" if v1337 is not None else "—"
        ips = f"{h.get('iterations_per_sec', 0.0):,.0f}"
        parent = "—" if h.get("parent_gen") is None else f"Gen {h['parent_gen']}"
        repaired = "Yes" if h.get("repaired") else "No"
        idea = html.escape(str(h.get("idea") or ""))
        rows_html.append(
            f"<tr>"
            f"<td><strong>Gen {h['generation']}</strong></td>"
            f"<td>{parent}</td>"
            f'<td><span class="badge {badge_cls}">{html.escape(status)}</span></td>'
            f"<td class=\"num\">{smoke_s}</td>"
            f"<td class=\"num\"><strong>{score_s}</strong></td>"
            f"<td class=\"num\">{s42}</td>"
            f"<td class=\"num\">{s1337}</td>"
            f"<td class=\"num\">{ips}</td>"
            f"<td>{repaired}</td>"
            f"<td class=\"idea\">{idea}</td>"
            f"</tr>"
        )

    report = f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>Square Evolve — Report {html.escape(run_id)}</title>
  <style>
    :root {{
      --bg: #f8fafc;
      --card: #ffffff;
      --border: #e2e8f0;
      --text: #0f172a;
      --muted: #475569;
      --ok: #10b981;
      --fail: #ef4444;
    }}
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0;
      padding: 24px;
      font-family: ui-sans-serif, system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
      background: var(--bg);
      color: var(--text);
    }}
    .container {{ max-width: 1180px; margin: 0 auto; }}
    h1 {{ margin: 0 0 6px; font-size: 24px; }}
    .subtitle {{ color: var(--muted); margin: 0 0 20px; font-size: 14px; }}
    .kpis {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
      gap: 12px;
      margin-bottom: 20px;
    }}
    .kpi {{
      background: var(--card);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 14px 16px;
    }}
    .kpi-label {{ font-size: 12px; color: var(--muted); text-transform: uppercase; letter-spacing: 0.04em; }}
    .kpi-value {{ font-size: 22px; font-weight: 700; margin-top: 4px; font-family: ui-monospace, monospace; }}
    .card {{
      background: var(--card);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 18px;
      margin-bottom: 20px;
    }}
    .card h2 {{ margin: 0 0 12px; font-size: 17px; }}
    .chart {{ width: 100%; height: auto; display: block; }}
    .compare {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
      gap: 18px;
    }}
    .svg-box {{
      border: 1px solid var(--border);
      border-radius: 8px;
      padding: 12px;
      background: #f8fafc;
    }}
    .svg-box h3 {{ margin: 0 0 8px; font-size: 15px; }}
    .svg-box svg {{ width: 100%; height: auto; display: block; }}
    .svg-empty {{ padding: 48px 16px; text-align: center; color: var(--muted); }}
    table {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
    th, td {{ padding: 8px 10px; border-bottom: 1px solid var(--border); text-align: left; vertical-align: top; }}
    th {{ background: #f1f5f9; font-weight: 600; }}
    td.num {{ font-family: ui-monospace, monospace; white-space: nowrap; }}
    td.idea {{ max-width: 360px; color: var(--muted); }}
    .badge {{
      display: inline-block;
      padding: 2px 8px;
      border-radius: 999px;
      font-size: 11px;
      font-weight: 600;
    }}
    .badge-ok {{ background: #d1fae5; color: #065f46; }}
    .badge-fail {{ background: #fee2e2; color: #991b1b; }}
  </style>
</head>
<body>
  <div class="container">
    <h1>Square Evolve — Evolution Report</h1>
    <p class="subtitle">Run <strong>{html.escape(run_id)}</strong> · Mode: <strong>{html.escape(mode_label)}</strong> · Benchmark: N = {bench_n}, budget = {budget_ms} ms (seeds 42 &amp; 1337)</p>

    <div class="kpis">
      <div class="kpi">
        <div class="kpi-label">Gen 0 (Baseline)</div>
        <div class="kpi-value">{baseline.score:.6f}</div>
      </div>
      <div class="kpi">
        <div class="kpi-label">Best L (Gen {champion.generation})</div>
        <div class="kpi-value">{champion.score:.6f}</div>
      </div>
      <div class="kpi">
        <div class="kpi-label">Improvement (ΔL)</div>
        <div class="kpi-value">{delta:+.6f} ({pct:+.2f}%)</div>
      </div>
      <div class="kpi">
        <div class="kpi-label">Valid Generations</div>
        <div class="kpi-value">{valid_count} / {len(history)}</div>
      </div>
    </div>

    <div class="card">
      <h2>Score L Trajectory (N = {bench_n})</h2>
      {chart_svg}
    </div>

    <div class="card">
      <h2>Visual Comparison: Gen 0 vs Best Generation (Gen {champion.generation})</h2>
      <div class="compare">
        <div class="svg-box">
          <h3>Gen 0 — Baseline (mean L = {baseline.score:.6f})</h3>
          {gen0_svg}
        </div>
        <div class="svg-box">
          <h3>Gen {champion.generation} — Best (mean L = {champion.score:.6f})</h3>
          {best_svg}
        </div>
      </div>
    </div>

    <div class="card">
      <h2>Generation Log</h2>
      <table>
        <thead>
          <tr>
            <th>Gen</th>
            <th>Parent</th>
            <th>Status</th>
            <th>N={SMOKE_N} Smoke</th>
            <th>N={bench_n} Mean L</th>
            <th>Seed 42</th>
            <th>Seed 1337</th>
            <th>Iter/s</th>
            <th>Repaired</th>
            <th>Hypothesis</th>
          </tr>
        </thead>
        <tbody>
          {"".join(rows_html)}
        </tbody>
      </table>
    </div>
  </div>
</body>
</html>
"""
    report_path = run_dir / "report.html"
    report_path.write_text(report, encoding="utf-8")
    return report_path


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    workspace_root = _SCRIPT_DIR.parent
    strategy_path = workspace_root / "crates" / "candidate" / "src" / "strategy.rs"

    if not strategy_path.exists():
        print(f"Error: file not found: {strategy_path}", file=sys.stderr)
        return 1

    timestamp = dt.datetime.now().strftime("%Y%m%d_%H%M%S")
    suffix = "_mock" if args.mock else ""
    run_id = f"{timestamp}_n{args.n}{suffix}"
    run_dir = workspace_root / "evolution_runs" / run_id
    run_dir.mkdir(parents=True, exist_ok=True)
    history_path = run_dir / "history.jsonl"

    mode_label = "mock (offline)" if args.mock else f"Gemini ({args.model})"
    print(f"=== Square Evolve | run_id={run_id} | mode={mode_label} | N={args.n} | budget={args.budget_ms}ms ===")

    client = LLMClient(model=args.model, mock=args.mock, mock_seed=args.seed)
    rng = random.Random(args.seed)

    initial_code = strategy_path.read_text(encoding="utf-8")
    champion_code = initial_code

    # --- Generation 0 (Baseline) ---
    gen0_dir = run_dir / "gen_0"
    gen0_dir.mkdir(parents=True, exist_ok=True)
    (gen0_dir / "strategy.rs").write_text(initial_code, encoding="utf-8")

    print("\n[Gen 0] Compiling and evaluating baseline...")
    gen0_eval = evaluate_candidate(
        workspace_root=workspace_root,
        gen_dir=gen0_dir,
        n=args.n,
        budget_ms=args.budget_ms,
        seeds=BENCHMARK_SEEDS,
    )

    if not gen0_eval.valid or gen0_eval.score is None:
        print(
            f"[Gen 0] ERROR: baseline evaluation failed (status={gen0_eval.status}).\n{gen0_eval.build_stderr}",
            file=sys.stderr,
        )
        return 1

    baseline_idea = extract_idea_summary(initial_code)
    if baseline_idea == "Baseline / no description":
        baseline_idea = "Generation 0: initial baseline strategy."

    baseline_entry = ArchiveEntry(
        generation=0,
        score=gen0_eval.score,
        smoke_score=gen0_eval.smoke.side_length if gen0_eval.smoke else None,
        bench_seeds=_bench_seed_map(gen0_eval),
        iterations_per_sec=gen0_eval.iterations_per_sec,
        idea=baseline_idea,
        code=initial_code,
        svg_path=gen0_eval.best_svg,
    )
    archive: list[ArchiveEntry] = [baseline_entry]
    champion_code = baseline_entry.code

    history: list[dict[str, Any]] = []
    gen0_record = {
        "generation": 0,
        "parent_gen": None,
        "valid": True,
        "status": gen0_eval.status,
        "score": gen0_eval.score,
        "smoke_score": baseline_entry.smoke_score,
        "bench_seeds": {str(k): v for k, v in baseline_entry.bench_seeds.items()},
        "iterations_per_sec": round(gen0_eval.iterations_per_sec, 2),
        "repaired": False,
        "idea": baseline_entry.idea,
        "best_svg": baseline_entry.svg_path,
    }
    history.append(gen0_record)
    _append_history(history_path, gen0_record)

    print(
        f"[Gen 0] OK | N={SMOKE_N} smoke L={baseline_entry.smoke_score:.6f} | "
        f"N={args.n} mean L={baseline_entry.score:.6f} | {baseline_entry.iterations_per_sec:,.0f} iter/s"
    )

    # --- Evolutionary Loop ---
    try:
        for gen in range(1, args.generations + 1):
            gen_dir = run_dir / f"gen_{gen}"
            gen_dir.mkdir(parents=True, exist_ok=True)

            parent = _select_parent(archive, rng)
            print(f"\n[Gen {gen}/{args.generations}] Parent=Gen {parent.generation} (L={parent.score:.6f})")

            mutation_prompt = build_mutation_prompt(
                parent_code=parent.code,
                parent_gen=parent.generation,
                parent_n5_score=parent.smoke_score,
                parent_bench_n=args.n,
                parent_bench_score=parent.score,
                parent_bench_seeds=parent.bench_seeds,
                parent_iters_per_sec=parent.iterations_per_sec,
                top_archive=[entry.to_prompt_dict() for entry in archive[:3]],
                generation=gen,
            )

            try:
                raw_response = client.generate(mutation_prompt, parent_code=parent.code)
            except Exception as exc:  # noqa: BLE001
                print(f"[Gen {gen}] LLM error: {exc}")
                strategy_path.write_text(champion_code, encoding="utf-8")
                record = {
                    "generation": gen,
                    "parent_gen": parent.generation,
                    "valid": False,
                    "status": "llm_error",
                    "score": None,
                    "smoke_score": None,
                    "bench_seeds": {},
                    "iterations_per_sec": 0.0,
                    "repaired": False,
                    "idea": f"LLM error: {exc}",
                    "best_svg": None,
                }
                history.append(record)
                _append_history(history_path, record)
                continue

            proposed_code = extract_rust_code(raw_response)
            if not proposed_code:
                print(f"[Gen {gen}] No ```rust ... ``` block found in LLM response. Restoring champion.")
                strategy_path.write_text(champion_code, encoding="utf-8")
                record = {
                    "generation": gen,
                    "parent_gen": parent.generation,
                    "valid": False,
                    "status": "parse_failed",
                    "score": None,
                    "smoke_score": None,
                    "bench_seeds": {},
                    "iterations_per_sec": 0.0,
                    "repaired": False,
                    "idea": "LLM response missing rust code block",
                    "best_svg": None,
                }
                history.append(record)
                _append_history(history_path, record)
                continue

            # Write mutant and compile
            strategy_path.write_text(proposed_code, encoding="utf-8")
            (gen_dir / "strategy.rs").write_text(proposed_code, encoding="utf-8")

            build_res = build_candidate(workspace_root)
            repaired = False

            # One automatic repair attempt on compiler error
            if not build_res.success:
                print(f"[Gen {gen}] Build failed; attempting rustc auto-repair (1/1)...")
                (gen_dir / "strategy_failed.rs").write_text(proposed_code, encoding="utf-8")
                (gen_dir / "build_error.txt").write_text(build_res.stderr + "\n", encoding="utf-8")

                repair_prompt = build_repair_prompt(
                    failed_code=proposed_code,
                    compiler_error=build_res.stderr,
                )
                try:
                    repair_response = client.generate(repair_prompt, parent_code=parent.code)
                    repaired_code = extract_rust_code(repair_response)
                except Exception as exc:  # noqa: BLE001
                    print(f"[Gen {gen}] LLM error during repair: {exc}")
                    repaired_code = None

                if repaired_code:
                    repaired = True
                    proposed_code = repaired_code
                    strategy_path.write_text(proposed_code, encoding="utf-8")
                    (gen_dir / "strategy.rs").write_text(proposed_code, encoding="utf-8")
                    build_res = build_candidate(workspace_root)

            idea = extract_idea_summary(proposed_code)
            eval_res = evaluate_candidate(
                workspace_root=workspace_root,
                gen_dir=gen_dir,
                n=args.n,
                budget_ms=args.budget_ms,
                seeds=BENCHMARK_SEEDS,
                build_result=build_res,
            )

            smoke_score = eval_res.smoke.side_length if eval_res.smoke else None
            bench_seeds = _bench_seed_map(eval_res)

            if eval_res.valid and eval_res.score is not None:
                entry = ArchiveEntry(
                    generation=gen,
                    score=eval_res.score,
                    smoke_score=smoke_score,
                    bench_seeds=bench_seeds,
                    iterations_per_sec=eval_res.iterations_per_sec,
                    idea=idea,
                    code=proposed_code,
                    svg_path=eval_res.best_svg,
                )
                prev_best = archive[0].score
                archive = _insert_archive(archive, entry)
                champion_code = archive[0].code
                tag = "NEW BEST" if eval_res.score < prev_best else "valid"
                print(
                    f"[Gen {gen}] {tag} | N={SMOKE_N} smoke L={smoke_score:.6f} | "
                    f"N={args.n} mean L={eval_res.score:.6f} | {eval_res.iterations_per_sec:,.0f} iter/s | {idea}"
                )
            else:
                print(
                    f"[Gen {gen}] REJECTED ({eval_res.status}) -> restoring best valid strategy.rs "
                    f"(Gen {archive[0].generation})."
                )
                strategy_path.write_text(champion_code, encoding="utf-8")

            record = {
                "generation": gen,
                "parent_gen": parent.generation,
                "valid": eval_res.valid,
                "status": eval_res.status,
                "score": eval_res.score,
                "smoke_score": smoke_score,
                "bench_seeds": {str(k): v for k, v in bench_seeds.items()},
                "iterations_per_sec": round(eval_res.iterations_per_sec, 2),
                "repaired": repaired,
                "idea": idea,
                "best_svg": eval_res.best_svg,
            }
            history.append(record)
            _append_history(history_path, record)

            # Refresh HTML report incrementally
            write_report_html(
                run_dir=run_dir,
                run_id=run_id,
                mode_label=mode_label,
                bench_n=args.n,
                budget_ms=args.budget_ms,
                history=history,
                baseline=baseline_entry,
                champion=archive[0],
            )
    finally:
        (run_dir / "champion_strategy.rs").write_text(champion_code, encoding="utf-8")
        if args.mock:
            # In offline `--mock` test mode, always restore the original tracked `strategy.rs`
            # (and recompile if modified) so `git status` and `target/release/candidate` stay clean.
            if strategy_path.read_text(encoding="utf-8") != initial_code:
                strategy_path.write_text(initial_code, encoding="utf-8")
                build_candidate(workspace_root)
        else:
            # In live LLM evolution mode, leave `strategy.rs` on the best valid strategy found.
            strategy_path.write_text(champion_code, encoding="utf-8")

    report_path = write_report_html(
        run_dir=run_dir,
        run_id=run_id,
        mode_label=mode_label,
        bench_n=args.n,
        budget_ms=args.budget_ms,
        history=history,
        baseline=baseline_entry,
        champion=archive[0],
    )

    print("\n=== Campaign Summary ===")
    print(f"Baseline (Gen 0) : L = {baseline_entry.score:.6f}")
    print(f"Champion (Gen {archive[0].generation}) : L = {archive[0].score:.6f}")
    print(f"History JSONL    : {history_path}")
    print(f"HTML Report      : {report_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
