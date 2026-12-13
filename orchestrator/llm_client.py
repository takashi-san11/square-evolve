"""Minimal standard-library LLM client (Gemini REST API + deterministic --mock mode)."""

from __future__ import annotations

import json
import os
import random
import re
import urllib.error
import urllib.request


FALLBACK_MODEL = "gemini-2.5-flash"
DEFAULT_MODEL = os.environ.get("GEMINI_MODEL", "").strip() or FALLBACK_MODEL
GEMINI_ENDPOINT_TEMPLATE = (
    "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
)

_RUST_FENCE_RE = re.compile(r"```(?:rust|rs)\s*\n(.*?)```", re.DOTALL | re.IGNORECASE)
_ANY_FENCE_RE = re.compile(r"```\s*\n(.*?)```", re.DOTALL)


def extract_rust_code(response_text: str) -> str | None:
    """Extracts the Rust source code from a ```rust ... ``` fenced block."""
    match = _RUST_FENCE_RE.search(response_text)
    if match:
        return match.group(1).strip() + "\n"
    match = _ANY_FENCE_RE.search(response_text)
    if match:
        return match.group(1).strip() + "\n"
    return None


def extract_idea_summary(rust_code: str) -> str:
    """Extracts up to the first 2 leading comment lines from `strategy.rs`."""
    lines: list[str] = []
    for raw in rust_code.splitlines():
        stripped = raw.strip()
        if not stripped:
            if lines:
                break
            continue
        if stripped.startswith("//"):
            text = stripped.lstrip("/").strip()
            if text:
                lines.append(text)
            if len(lines) >= 2:
                break
        else:
            break
    return " ".join(lines) if lines else "Baseline / sans description"


class LLMClient:
    """Minimal Gemini API client using only Python stdlib, with an offline mock mode.

    Model selection precedence:
      1. Explicit `model` argument (e.g. CLI `--model`).
      2. `GEMINI_MODEL` environment variable.
      3. `FALLBACK_MODEL` (`gemini-2.5-flash`).
    """

    def __init__(
        self,
        *,
        model: str | None = None,
        mock: bool = False,
        api_key: str | None = None,
        mock_seed: int = 42,
        timeout_s: int = 120,
    ) -> None:
        resolved_model = (
            (model.strip() if model else "")
            or os.environ.get("GEMINI_MODEL", "").strip()
            or FALLBACK_MODEL
        )
        self.model = resolved_model
        self.mock = mock
        self.timeout_s = timeout_s
        self._mock_rng = random.Random(mock_seed)
        self._mock_step = 0

        if not self.mock:
            self.api_key = api_key or os.environ.get("GEMINI_API_KEY", "").strip()
            if not self.api_key:
                raise RuntimeError(
                    "GEMINI_API_KEY environment variable is not set. "
                    "Export GEMINI_API_KEY (and optionally GEMINI_MODEL) or run with --mock."
                )
        else:
            self.api_key = ""

    def generate(self, prompt: str, *, parent_code: str | None = None) -> str:
        """Calls Gemini (or applies a mock mutation) and returns raw text containing ```rust ... ```."""
        if self.mock:
            if parent_code is None:
                # Fallback: extract parent code from the prompt if not passed directly.
                extracted = extract_rust_code(prompt)
                parent_code = extracted or ""
            return self._mock_mutate(parent_code)

        return self._call_gemini(prompt)

    def _call_gemini(self, prompt: str) -> str:
        url = GEMINI_ENDPOINT_TEMPLATE.format(model=self.model)
        payload = {
            "contents": [
                {
                    "role": "user",
                    "parts": [{"text": prompt}],
                }
            ],
            "generationConfig": {
                "temperature": 0.7,
            },
        }
        body = json.dumps(payload).encode("utf-8")
        req = urllib.request.Request(
            url,
            data=body,
            headers={
                "Content-Type": "application/json",
                "x-goog-api-key": self.api_key,
            },
            method="POST",
        )

        try:
            with urllib.request.urlopen(req, timeout=self.timeout_s) as resp:
                raw = resp.read().decode("utf-8")
        except urllib.error.HTTPError as exc:
            err_body = exc.read().decode("utf-8", errors="replace")
            raise RuntimeError(f"Gemini API HTTP {exc.code}: {err_body}") from exc
        except urllib.error.URLError as exc:
            raise RuntimeError(f"Gemini API network error: {exc.reason}") from exc

        data = json.loads(raw)
        candidates = data.get("candidates") or []
        if not candidates:
            raise RuntimeError(f"Gemini API returned no candidates: {raw[:500]}")

        parts = candidates[0].get("content", {}).get("parts") or []
        text = "".join(part.get("text", "") for part in parts if isinstance(part, dict))
        if not text.strip():
            raise RuntimeError(f"Gemini API returned empty text: {raw[:500]}")
        return text

    def _mock_mutate(self, parent_code: str) -> str:
        """Applies a small, syntactically valid parameter mutation on `strategy.rs`."""
        self._mock_step += 1

        # Candidate numeric constants present in Gen 0 `strategy.rs`
        targets = [
            ("t_start", r"(let\s+t_start\s*=\s*)([0-9]+(?:\.[0-9]+)?(?:e[+-]?[0-9]+)?)(_f64;)", 0.12, 0.90),
            ("t_end", r"(let\s+t_end\s*=\s*)([0-9]+(?:\.[0-9]+)?(?:e[+-]?[0-9]+)?)(_f64;)", 1e-5, 2e-3),
            ("penalty_weight", r"(let\s+penalty_weight\s*=\s*)([0-9]+(?:\.[0-9]+)?)(;)", 10.0, 60.0),
            ("spacing", r"(let\s+spacing\s*=\s*)([0-9]+(?:\.[0-9]+)?)(;)", 1.05, 1.35),
        ]

        name, pattern, lo, hi = targets[(self._mock_step - 1) % len(targets)]
        factor = self._mock_rng.uniform(0.78, 1.28)
        if abs(factor - 1.0) < 0.05:
            factor = 1.15

        # Strip any previous 2-line mock header comments so the top stays clean.
        code_lines = parent_code.splitlines()
        if code_lines and code_lines[0].startswith("// Mock "):
            while code_lines and code_lines[0].strip().startswith("//"):
                code_lines.pop(0)
        cleaned_code = "\n".join(code_lines).lstrip("\n")

        old_val_str = "?"
        new_val_str = "?"

        def _replace(match: re.Match[str]) -> str:
            nonlocal old_val_str, new_val_str
            prefix, num_str, suffix = match.group(1), match.group(2), match.group(3)
            old_val = float(num_str)
            new_val = max(lo, min(hi, old_val * factor))
            old_val_str = num_str
            new_val_str = f"{new_val:.6g}"
            # Ensure float literal always contains a decimal point or exponent for Rust f64.
            if "." not in new_val_str and "e" not in new_val_str and "E" not in new_val_str:
                new_val_str += ".0"
            return f"{prefix}{new_val_str}{suffix}"

        mutated, count = re.subn(pattern, _replace, cleaned_code, count=1)
        if count == 0:
            # Safe fallback if constant name changed: tweak nothing structurally, just update comment.
            mutated = cleaned_code
            header = (
                f"// Mock mutation #{self._mock_step}: exploration de paramètres sans modification de structure.\n"
                f"// Maintient la stratégie du parent intacte pour valider la boucle évolutive.\n"
            )
        else:
            header = (
                f"// Mock mutation #{self._mock_step}: ajustement de `{name}` ({old_val_str} -> {new_val_str}).\n"
                f"// Teste l'impact du refroidissement / pénalité sur la convergence du recuit simulé.\n"
            )

        return f"```rust\n{header}{mutated.rstrip()}\n```\n"
