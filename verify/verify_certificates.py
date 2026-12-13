#!/usr/bin/env python3
"""Independent 60-digit Decimal SAT verifier for Square Packing certificates.

Uses only the Python standard library (`argparse`, `decimal`, `json`, `math`, `pathlib`, `sys`).
Parses the serialized decimal coordinates from `result.json` directly into `Decimal` objects,
recomputes the enclosing axis-aligned bounding square side `L`, and checks all N*(N-1)/2
pairs via exact 4-axis Separating Axis Theorem (SAT) in 60-digit Decimal arithmetic
with strict overlap tolerance `1e-12`.
"""

from __future__ import annotations

import argparse
from decimal import Decimal, InvalidOperation, getcontext
import json
import math
from pathlib import Path
import sys

# Configure 60 significant digits of Decimal precision for trigonometric & SAT evaluation.
getcontext().prec = 60

STRICT_SAT_TOLERANCE = Decimal("1e-12")
SIDE_MATCH_TOLERANCE = Decimal("1e-9")
HALF = Decimal("0.5")


def _atan_inv_int(inv_x: int) -> Decimal:
    """Computes arctan(1 / inv_x) to 60 significant digits via Taylor series."""
    x = Decimal(inv_x)
    x2 = x * x
    term = Decimal(1) / x
    total = term
    k = 1
    eps = Decimal("1e-58")
    while True:
        term = -term / x2
        contrib = term / Decimal(2 * k + 1)
        total += contrib
        if abs(contrib) < eps:
            break
        k += 1
    return total


# Machin's formula: pi = 16 * arctan(1/5) - 4 * arctan(1/239)
PI_DEC = Decimal(16) * _atan_inv_int(5) - Decimal(4) * _atan_inv_int(239)
TAU_DEC = Decimal(2) * PI_DEC


def sin_cos_decimal(theta_dec: Decimal) -> tuple[Decimal, Decimal]:
    """Computes (sin(theta), cos(theta)) in 60-digit Decimal arithmetic."""
    th = theta_dec % TAU_DEC
    if th > PI_DEC:
        th -= TAU_DEC
    elif th < -PI_DEC:
        th += TAU_DEC

    th2 = th * th
    eps = Decimal("1e-58")

    # Cosine power series
    c_term = Decimal(1)
    cos_val = c_term
    k = 1
    while True:
        c_term = -c_term * th2 / Decimal((2 * k - 1) * (2 * k))
        cos_val += c_term
        if abs(c_term) < eps:
            break
        k += 1

    # Sine power series
    s_term = th
    sin_val = s_term
    k = 1
    while True:
        s_term = -s_term * th2 / Decimal((2 * k) * (2 * k + 1))
        sin_val += s_term
        if abs(s_term) < eps:
            break
        k += 1

    return sin_val, cos_val


def _parse_finite_decimal(raw_val: object, field_name: str) -> Decimal:
    if isinstance(raw_val, bool) or raw_val is None:
        raise ValueError(f"non-numeric value for {field_name}: {raw_val!r}")
    if isinstance(raw_val, Decimal):
        if not raw_val.is_finite():
            raise ValueError(f"non-finite decimal for {field_name}: {raw_val!r}")
        return raw_val
    if isinstance(raw_val, (int, float)) and not math.isfinite(float(raw_val)):
        raise ValueError(f"non-finite float for {field_name}: {raw_val!r}")
    try:
        dec = Decimal(str(raw_val))
    except InvalidOperation as exc:
        raise ValueError(f"invalid decimal for {field_name}: {raw_val!r}") from exc
    if not dec.is_finite():
        raise ValueError(f"non-finite decimal for {field_name}: {raw_val!r}")
    return dec


def verify_certificate_file(
    cert_path: Path,
    sat_tol: Decimal = STRICT_SAT_TOLERANCE,
    side_tol: Decimal = SIDE_MATCH_TOLERANCE,
) -> dict[str, object]:
    """Verifies a single `result.json` certificate in 60-digit Decimal arithmetic."""
    payload = json.loads(cert_path.read_text(encoding="utf-8"), parse_float=Decimal)

    label = cert_path.parent.name if cert_path.parent.name else cert_path.name
    n = int(payload["n"])
    reported_valid = payload.get("valid")
    reported_overlaps = payload.get("overlap_count")
    reported_side = _parse_finite_decimal(payload.get("side_length"), "side_length")
    raw_squares = payload.get("squares")

    if not isinstance(raw_squares, list):
        raise ValueError("missing or invalid `squares` array")
    if len(raw_squares) != n:
        return {
            "name": label,
            "n": n,
            "reported_side": reported_side,
            "recomputed_side": Decimal("NaN"),
            "side_diff": Decimal("NaN"),
            "max_penetration": Decimal("NaN"),
            "overlap_pairs": -1,
            "pairs_tested": 0,
            "passed": False,
            "reason": f"len(squares)={len(raw_squares)} != n={n}",
        }

    min_x = Decimal("Infinity")
    max_x = Decimal("-Infinity")
    min_y = Decimal("Infinity")
    max_y = Decimal("-Infinity")

    # Each entry: (x, y, axis1=(cos, sin), axis2=(-sin, cos))
    oriented_squares: list[
        tuple[Decimal, Decimal, tuple[Decimal, Decimal], tuple[Decimal, Decimal]]
    ] = []

    for idx, sq in enumerate(raw_squares):
        if not isinstance(sq, dict):
            raise ValueError(f"square[{idx}] is not an object")
        x = _parse_finite_decimal(sq.get("x"), f"squares[{idx}].x")
        y = _parse_finite_decimal(sq.get("y"), f"squares[{idx}].y")
        theta = _parse_finite_decimal(sq.get("theta"), f"squares[{idx}].theta")

        sin_t, cos_t = sin_cos_decimal(theta)
        ux, uy = HALF * cos_t, HALF * sin_t
        vx, vy = -HALF * sin_t, HALF * cos_t

        corners = (
            (x - ux - vx, y - uy - vy),
            (x + ux - vx, y + uy - vy),
            (x + ux + vx, y + uy + vy),
            (x - ux + vx, y - uy + vy),
        )
        for cx, cy in corners:
            if cx < min_x:
                min_x = cx
            if cx > max_x:
                max_x = cx
            if cy < min_y:
                min_y = cy
            if cy > max_y:
                max_y = cy

        oriented_squares.append((x, y, (cos_t, sin_t), (-sin_t, cos_t)))

    recomputed_side = max(max_x - min_x, max_y - min_y) if n > 0 else Decimal(0)
    side_diff = abs(recomputed_side - reported_side)

    max_pen = Decimal(0)
    overlap_pairs = 0
    pairs_tested = n * (n - 1) // 2

    for i in range(n):
        xi, yi, a1, a2 = oriented_squares[i]
        for j in range(i + 1, n):
            xj, yj, b1, b2 = oriented_squares[j]
            dx = xj - xi
            dy = yj - yi

            min_axis_overlap = Decimal("Infinity")
            separated = False

            for nx, ny in (a1, a2, b1, b2):
                ra = HALF * (abs(a1[0] * nx + a1[1] * ny) + abs(a2[0] * nx + a2[1] * ny))
                rb = HALF * (abs(b1[0] * nx + b1[1] * ny) + abs(b2[0] * nx + b2[1] * ny))
                dist = abs(dx * nx + dy * ny)
                ov = ra + rb - dist
                if ov <= Decimal(0):
                    separated = True
                    break
                if ov < min_axis_overlap:
                    min_axis_overlap = ov

            pen = Decimal(0) if separated else min_axis_overlap
            if pen > max_pen:
                max_pen = pen
            if pen > sat_tol:
                overlap_pairs += 1

    reasons: list[str] = []
    if reported_valid is not True:
        reasons.append(f"reported valid={reported_valid!r}")
    if reported_overlaps != 0:
        reasons.append(f"reported overlap_count={reported_overlaps!r}")
    if overlap_pairs != 0:
        reasons.append(f"{overlap_pairs} pair(s) exceed SAT tol {sat_tol:.0e}")
    if side_diff > side_tol:
        reasons.append(f"|ΔL|={side_diff:.2e} > {side_tol:.0e}")

    return {
        "name": label,
        "n": n,
        "reported_side": reported_side,
        "recomputed_side": recomputed_side,
        "side_diff": side_diff,
        "max_penetration": max_pen,
        "overlap_pairs": overlap_pairs,
        "pairs_tested": pairs_tested,
        "passed": len(reasons) == 0,
        "reason": "; ".join(reasons) if reasons else "OK",
    }


def _discover_certificates(root: Path) -> list[Path]:
    if root.is_file():
        return [root]
    certs = sorted(root.glob("*/result.json"))
    if not certs and (root / "result.json").exists():
        certs = [root / "result.json"]

    def _sort_key(path: Path) -> tuple[int, str]:
        stem = path.parent.name
        digits = "".join(ch for ch in stem if ch.isdigit())
        return (int(digits) if digits else 10**9, stem)

    return sorted(certs, key=_sort_key)


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Verify serialized Square Packing `result.json` certificates "
            "in 60-digit Decimal SAT arithmetic (strict SAT tolerance 1e-12)."
        )
    )
    parser.add_argument(
        "--file",
        "-f",
        dest="files",
        action="append",
        type=Path,
        help="Path to a specific `result.json` file to verify (can be repeated).",
    )
    parser.add_argument(
        "target",
        nargs="?",
        type=Path,
        default=None,
        help="Optional directory or file to verify (defaults to `artifacts/certificates/`).",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = _build_parser()
    parsed = parser.parse_args(argv)
    repo_root = Path(__file__).resolve().parent.parent

    if parsed.files:
        cert_files: list[Path] = []
        for fpath in parsed.files:
            if not fpath.is_file():
                print(f"ERROR: Certificate file not found: {fpath}", file=sys.stderr)
                return 1
            cert_files.append(fpath)
    else:
        target_dir = parsed.target if parsed.target is not None else (repo_root / "artifacts" / "certificates")
        cert_files = _discover_certificates(target_dir)
        if not cert_files:
            print(
                f"ERROR: No certificate `result.json` files found under {target_dir}",
                file=sys.stderr,
            )
            return 1

    name_w = max(8, max(len(p.parent.name or p.name) for p in cert_files))

    print(
        f"Independent 60-Digit Decimal SAT Verifier "
        f"(SAT tol = {STRICT_SAT_TOLERANCE:.0e}, |ΔL| tol = {SIDE_MATCH_TOLERANCE:.0e})"
    )
    header = (
        f"{'Cert':<{name_w}} {'N':>3}  {'Reported L':>18}  {'60-Digit Recomputed L':>22}  "
        f"{'|ΔL|':>10}  {'Max SAT Pen.':>12}  {'Pairs':>5}  {'Status'}"
    )
    sep = "-" * len(header)
    print(sep)
    print(header)
    print(sep)

    all_passed = True
    passed_count = 0

    for cert_path in cert_files:
        label = cert_path.parent.name or cert_path.name
        try:
            res = verify_certificate_file(cert_path)
        except Exception as exc:  # noqa: BLE001
            all_passed = False
            print(f"{label:<{name_w}} {'?':>3}  ERROR: {exc}")
            continue

        passed = bool(res["passed"])
        if passed:
            passed_count += 1
        else:
            all_passed = False

        status = "PASS" if passed else f"FAIL ({res['reason']})"
        rep_l = f"{res['reported_side']:.15f}"
        rec_l = f"{res['recomputed_side']:.16f}"
        dl = "0.00e+00" if res["side_diff"] == 0 else f"{res['side_diff']:.2e}"
        mp = "0.00e+00" if res["max_penetration"] == 0 else f"{res['max_penetration']:.2e}"
        print(
            f"{str(res['name']):<{name_w}} {int(res['n']):>3}  {rep_l:>18}  {rec_l:>22}  "
            f"{dl:>10}  {mp:>12}  {int(res['pairs_tested']):>5}  {status}"
        )

    print(sep)
    print(f"Summary: {passed_count}/{len(cert_files)} certificate(s) certified.")
    return 0 if all_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
