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
        idea = (entry.get("idea") or "Baseline / sans description").replace("\n", " ")
        archive_lines.append(
            f"  {rank}. Gen {entry['generation']}: "
            f"L(N={parent_bench_n})={_fmt_score(entry.get('score'))}, "
            f"L(N=5)={_fmt_score(entry.get('smoke_score'))}, "
            f"iter/s={entry.get('iterations_per_sec', 0.0):,.0f} — {idea}"
        )
    archive_block = "\n".join(archive_lines) if archive_lines else "  (archive vide)"

    return f"""Tu es un chercheur en optimisation combinatoire et géométrique en Rust.
Ton objectif est de faire évoluer le fichier `crates/candidate/src/strategy.rs` pour résoudre le problème du **Square Packing** : placer `N` carrés de côté `1.0` (chacun défini par son centre `(x, y)` et son angle `theta` en radians) sans chevauchement dans le plus petit carré englobant (aligné sur les axes) de côté `L`.

Un arbitre fixe (`verifier`) vérifie l'absence de chevauchement par SAT exact avec une tolérance numérique de `1e-9` et calcule le côté exact `L`.

## Contexte de la génération {generation}

### Parent sélectionné : Génération {parent_gen}
- Score filtre 1 (N=5, 500 ms, seed 42) : L = {_fmt_score(parent_n5_score)}
- Score benchmark principal (N={parent_bench_n}, moyenne sur 2 seeds) : L = {_fmt_score(parent_bench_score)} ({seed_lines})
- Vitesse mesurée : {parent_iters_per_sec:,.0f} itérations/seconde

### Top 3 des meilleures stratégies de l'historique (archive)
{archive_block}

## Code complet du parent (`crates/candidate/src/strategy.rs`)

```rust
{parent_code.rstrip()}
```

## Ta mission

Propose **une seule idée algorithmique claire et ciblée** pour améliorer le score `L` sur N={parent_bench_n} (tout en restant rapide et valide sur N=5).
Exemples de pistes possibles (choisis-en UNE seule) :
- Évaluation incrémentale O(N) d'un déplacement de carré au lieu de O(N²).
- Mouvements combinés (translation + rotation, glissement vers le centre, échange de deux carrés, alignement sur les bords/coins).
- Recuit simulé avec réchauffages (restarts / reheating) ou calendrier adaptatif de pénalité de chevauchement.
- Phase de polissage local (descente de coordonnées / compression douce de la boîte englobante).
- Initialisation plus compacte ou multi-départs dans le budget temps imparti.

## Contraintes STRICTES (obligatoires)
1. **AUCUNE crate externe** : utilise uniquement `std` et le crate local `verifier` (`verifier::Square`, et éventuellement les fonctions déjà présentes dans `verifier` comme `sat_penetration`, `bounding_square_side`, `TOLERANCE`).
2. **Signature exacte obligatoire** : conserve exactement `pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square>` (et conserve `pub fn last_iterations() -> u64` utilisé par `main.rs` pour mesurer les itérations/seconde).
3. Respecte strictement `time_budget_ms` pour ne jamais dépasser le budget temps, et garantis un résultat valide (zéro chevauchement > `1e-9`, exactement `n` carrés à coordonnées finies).
4. **En-tête obligatoire** : résume ton idée algorithmique en **exactement 2 lignes de commentaire (`// ...`) tout en haut du fichier**.
5. **Format de sortie** : renvoie le fichier `strategy.rs` **complet et compilable** dans un unique bloc ```rust ... ```.
"""


def build_repair_prompt(*, failed_code: str, compiler_error: str) -> str:
    """Builds the auto-correction prompt when `cargo build --release -p candidate` fails."""
    # Keep compiler output bounded if extremely verbose.
    trimmed_err = compiler_error.strip()
    if len(trimmed_err) > 4000:
        trimmed_err = trimmed_err[:4000] + "\n... (erreur tronquée)"

    return f"""La compilation Rust (`cargo build --release -p candidate`) a échoué sur le fichier `crates/candidate/src/strategy.rs` ci-dessous.

## Erreur `rustc`
```text
{trimmed_err}
```

## Code proposé en échec
```rust
{failed_code.rstrip()}
```

## Instructions de réparation
- Corrige uniquement les erreurs de compilation en conservant l'idée algorithmique et les 2 lignes de commentaire en haut du fichier.
- Rappels stricts :
  - Aucune crate externe (uniquement `std` et `verifier::Square` / helpers de `verifier`).
  - Conserver exactement `pub fn solve(n: usize, time_budget_ms: u64, seed: u64) -> Vec<Square>` et `pub fn last_iterations() -> u64`.
- Renvoie le fichier `strategy.rs` complet et corrigé dans un unique bloc ```rust ... ```.
"""
