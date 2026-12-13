#!/usr/bin/env python3
"""Unit tests (positive and adversarial/negative) for the 60-digit Decimal SAT verifier."""

from __future__ import annotations

from decimal import Decimal
import io
import json
import math
from pathlib import Path
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

_VERIFY_DIR = Path(__file__).resolve().parent
if str(_VERIFY_DIR) not in sys.path:
    sys.path.insert(0, str(_VERIFY_DIR))

from verify_certificates import main as verifier_main, verify_certificate_file  # noqa: E402


def _make_optimal_n5_payload(*, shrink_l: float = -2e-11) -> dict[str, object]:
    """Builds an N = 5 configuration near L = 2 + sqrt(2)/2.

    - `shrink_l < 0` adds clearance (`passed == True`).
    - `shrink_l > 0` forces the 4 corner squares to penetrate the central 45-degree square.
    """
    l_val = 2.0 + math.sqrt(0.5) - shrink_l
    theta_45 = math.pi / 4.0
    squares = [
        {"x": round(0.5, 15), "y": round(0.5, 15), "theta": 0.0},
        {"x": round(l_val - 0.5, 15), "y": round(0.5, 15), "theta": 0.0},
        {"x": round(0.5, 15), "y": round(l_val - 0.5, 15), "theta": 0.0},
        {"x": round(l_val - 0.5, 15), "y": round(l_val - 0.5, 15), "theta": 0.0},
        {"x": round(0.5 * l_val, 15), "y": round(0.5 * l_val, 15), "theta": round(theta_45, 15)},
    ]
    return {
        "n": 5,
        "seed": 42,
        "budget_ms": 500,
        "side_length": round(l_val, 15),
        "valid": True,
        "overlap_count": 0,
        "max_penetration": 0.0,
        "homothetic_clearance": 0.0,
        "iterations": 1000,
        "elapsed_ms": 10.0,
        "squares": squares,
    }


class VerifierAdversarialTests(unittest.TestCase):
    def _write_json(self, tmp_dir: str, payload: dict[str, object]) -> Path:
        path = Path(tmp_dir) / "result.json"
        path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
        return path

    def test_accepts_valid_cleared_n5_certificate(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cert = self._write_json(tmp, _make_optimal_n5_payload(shrink_l=-2e-11))
            res = verify_certificate_file(cert)
            self.assertTrue(res["passed"], msg=str(res))
            self.assertEqual(res["overlap_pairs"], 0)
            self.assertEqual(res["max_penetration"], Decimal(0))

            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = verifier_main(["--file", str(cert)])
            self.assertEqual(rc, 0)

    def test_rejects_picometer_overlap_above_1e12_tolerance(self) -> None:
        # Shrinking L by 5e-12 creates ~3.5e-12 SAT penetration (> 1e-12 strict tolerance,
        # even though < 1e-9 Rust referee tolerance).
        with tempfile.TemporaryDirectory() as tmp:
            cert = self._write_json(tmp, _make_optimal_n5_payload(shrink_l=5e-12))
            res = verify_certificate_file(cert)
            self.assertFalse(res["passed"])
            self.assertGreater(int(res["overlap_pairs"]), 0)
            self.assertGreater(Decimal(str(res["max_penetration"])), Decimal("1e-12"))

            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = verifier_main(["--file", str(cert)])
            self.assertEqual(rc, 1)

    def test_rejects_falsified_reported_side_length(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            payload = _make_optimal_n5_payload(shrink_l=-2e-11)
            payload["side_length"] = float(payload["side_length"]) - 5e-9
            cert = self._write_json(tmp, payload)
            res = verify_certificate_file(cert)
            self.assertFalse(res["passed"])
            self.assertIn("|ΔL|", str(res["reason"]))

    def test_rejects_square_count_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            payload = _make_optimal_n5_payload(shrink_l=-2e-11)
            payload["squares"] = list(payload["squares"])[:-1]  # type: ignore[arg-type]
            cert = self._write_json(tmp, payload)
            res = verify_certificate_file(cert)
            self.assertFalse(res["passed"])
            self.assertIn("len(squares)=4 != n=5", str(res["reason"]))

    def test_rejects_certificate_marked_invalid_or_with_nonzero_overlaps(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            payload = _make_optimal_n5_payload(shrink_l=-2e-11)
            payload["valid"] = False
            cert = self._write_json(tmp, payload)
            res = verify_certificate_file(cert)
            self.assertFalse(res["passed"])

    def test_cli_returns_nonzero_on_missing_file(self) -> None:
        err_buf = io.StringIO()
        with redirect_stderr(err_buf):
            rc = verifier_main(["--file", "/tmp/nonexistent_square_evolve_cert_12345.json"])
        self.assertEqual(rc, 1)


if __name__ == "__main__":
    unittest.main()
