mod strategy;

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::time::Instant;

use verifier::{bounding_box, export_svg, sat_penetration, verify, Square};

/// Minimum pairwise separating gap required on the 15-decimal serialized coordinates
/// so every valid `result.json` passes independent 60-digit Decimal SAT verification
/// (`tol = 1e-12`) with `overlap_count == 0` and `max_penetration == 0.0`.
const MIN_SERIALIZED_MARGIN: f64 = 1e-11;

/// Target pairwise separating gap used when computing the minimal deterministic
/// homothetic expansion factor (`homothetic_clearance`).
const TARGET_SERIALIZED_MARGIN: f64 = 2.5e-11;

struct CliArgs {
    n: usize,
    budget_ms: u64,
    seed: u64,
    out: PathBuf,
}

fn print_usage() {
    eprintln!(
        "Usage: candidate --n <usize> --budget-ms <u64> --seed <u64> --out <dir>"
    );
}

fn parse_args_from<I>(mut args: I) -> Result<CliArgs, String>
where
    I: Iterator<Item = String>,
{
    let mut n: Option<usize> = None;
    let mut budget_ms: Option<u64> = None;
    let mut seed: Option<u64> = None;
    let mut out: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        let (flag, inline_val) = match arg.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (arg, None),
        };

        let mut next_val = |name: &str| -> Result<String, String> {
            match inline_val.clone() {
                Some(v) => Ok(v),
                None => args
                    .next()
                    .ok_or_else(|| format!("missing value for {name}")),
            }
        };

        match flag.as_str() {
            "--n" => {
                let raw = next_val("--n")?;
                n = Some(raw.parse::<usize>().map_err(|_| format!("invalid --n: {raw}"))?);
            }
            "--budget-ms" => {
                let raw = next_val("--budget-ms")?;
                budget_ms = Some(
                    raw.parse::<u64>()
                        .map_err(|_| format!("invalid --budget-ms: {raw}"))?,
                );
            }
            "--seed" => {
                let raw = next_val("--seed")?;
                seed = Some(
                    raw.parse::<u64>()
                        .map_err(|_| format!("invalid --seed: {raw}"))?,
                );
            }
            "--out" => {
                let raw = next_val("--out")?;
                out = Some(PathBuf::from(raw));
            }
            "-h" | "--help" => {
                print_usage();
                process::exit(0);
            }
            other => {
                return Err(format!("unknown argument: {other}"));
            }
        }
    }

    Ok(CliArgs {
        n: n.ok_or_else(|| "missing required argument --n".to_string())?,
        budget_ms: budget_ms.ok_or_else(|| "missing required argument --budget-ms".to_string())?,
        seed: seed.ok_or_else(|| "missing required argument --seed".to_string())?,
        out: out.ok_or_else(|| "missing required argument --out".to_string())?,
    })
}

fn parse_args() -> Result<CliArgs, String> {
    parse_args_from(env::args().skip(1))
}

/// Formats a finite `f64` with 15 decimal places for JSON output (normalizing `-0.0` to `0.0`).
fn json_f64(value: f64) -> String {
    if value.is_finite() {
        let normalized = if value == 0.0 { 0.0 } else { value };
        format!("{normalized:.15}")
    } else {
        "null".to_string()
    }
}

/// Formats the deterministic `homothetic_clearance` factor as compact JSON scientific notation.
fn json_scientific_f64(value: f64) -> String {
    if !value.is_finite() {
        "null".to_string()
    } else if value == 0.0 {
        "0.0".to_string()
    } else {
        format!("{value:.6e}")
    }
}

/// Round-trips `value` through its exact 15-decimal JSON representation so subsequent
/// SAT checks operate on the exact decimal values written to `result.json`.
#[inline]
fn quantize_json_f64(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let normalized = if value == 0.0 { 0.0 } else { value };
    let formatted = format!("{normalized:.15}");
    let parsed = formatted.parse::<f64>().unwrap_or(normalized);
    if parsed == 0.0 { 0.0 } else { parsed }
}

/// Computes the exact signed SAT overlap across the 4 candidate edge normals of two unit squares:
/// - `> 0.0`: penetration depth (identical to [`verifier::sat_penetration`] when overlapping).
/// - `== 0.0`: exact boundary contact.
/// - `< 0.0`: negative of the strict separating gap along the best separating axis.
fn signed_sat_penetration(a: &Square, b: &Square) -> f64 {
    if !a.is_finite() || !b.is_finite() {
        return f64::INFINITY;
    }

    let (sa, ca) = a.theta.sin_cos();
    let (sb, cb) = b.theta.sin_cos();

    let a1 = (ca, sa);
    let a2 = (-sa, ca);
    let b1 = (cb, sb);
    let b2 = (-sb, cb);

    let dx = b.x - a.x;
    let dy = b.y - a.y;

    let mut min_overlap = f64::INFINITY;
    for (nx, ny) in [a1, a2, b1, b2] {
        let ra = 0.5 * ((a1.0 * nx + a1.1 * ny).abs() + (a2.0 * nx + a2.1 * ny).abs());
        let rb = 0.5 * ((b1.0 * nx + b1.1 * ny).abs() + (b2.0 * nx + b2.1 * ny).abs());
        let dist = (dx * nx + dy * ny).abs();
        let overlap = ra + rb - dist;
        if overlap < min_overlap {
            min_overlap = overlap;
        }
    }

    min_overlap
}

fn max_signed_pairwise_penetration(squares: &[Square]) -> f64 {
    let mut worst = f64::NEG_INFINITY;
    for i in 0..squares.len() {
        for j in (i + 1)..squares.len() {
            let signed_pen = signed_sat_penetration(&squares[i], &squares[j]);
            if signed_pen > worst {
                worst = signed_pen;
            }
        }
    }
    worst
}

fn max_raw_pairwise_penetration(squares: &[Square]) -> f64 {
    let mut max_pen = 0.0_f64;
    for i in 0..squares.len() {
        for j in (i + 1)..squares.len() {
            let pen = sat_penetration(&squares[i], &squares[j]);
            if pen > max_pen {
                max_pen = pen;
            }
        }
    }
    max_pen
}

/// Quantizes a valid packing to 15 decimal places and, when pairwise contact residuals are
/// within `verifier::TOLERANCE` (`1e-9`) or have `< 1e-11` separating margin after rounding,
/// applies the minimal deterministic homothetic center expansion `(1 + eps)` so the serialized
/// coordinates in `result.json` have strict zero SAT overlap in 60-digit verification.
///
/// Configurations rejected by `verifier::verify` (or with wrong square count) are never masked
/// and are returned without expansion (`homothetic_clearance == 0.0`).
fn prepare_serialized_squares(raw_squares: &[Square], expected_n: usize) -> (Vec<Square>, f64) {
    if raw_squares.len() != expected_n {
        return (raw_squares.to_vec(), 0.0);
    }

    let raw_check = verify(raw_squares);
    if !raw_check.valid {
        return (raw_squares.to_vec(), 0.0);
    }

    let quantized_angles: Vec<f64> = raw_squares
        .iter()
        .map(|sq| quantize_json_f64(sq.theta))
        .collect();

    let mut quantized: Vec<Square> = raw_squares
        .iter()
        .zip(quantized_angles.iter())
        .map(|(sq, &qt)| Square::new(quantize_json_f64(sq.x), quantize_json_f64(sq.y), qt))
        .collect();

    if expected_n <= 1 {
        return (quantized, 0.0);
    }

    let worst_initial = max_signed_pairwise_penetration(&quantized);
    if worst_initial <= -MIN_SERIALIZED_MARGIN {
        return (quantized, 0.0);
    }

    let (origin_x, origin_y) = match bounding_box(raw_squares) {
        Some((min_x, _max_x, min_y, _max_y)) => (min_x, min_y),
        None => (0.0, 0.0),
    };

    // For any valid unit-square pair (`overlap <= 1e-9`), projected half-extents satisfy
    // `ra + rb >= 1.0`, so `dist >= 1.0 - 1e-9`. Scaling center offsets by `1 + eps`
    // increases `dist` by at least `~eps` along every separating axis.
    let mut eps = ((worst_initial + TARGET_SERIALIZED_MARGIN) / 0.999_999).max(TARGET_SERIALIZED_MARGIN);

    for _ in 0..8 {
        for (i, sq) in raw_squares.iter().enumerate() {
            let sx = origin_x + (1.0 + eps) * (sq.x - origin_x);
            let sy = origin_y + (1.0 + eps) * (sq.y - origin_y);
            quantized[i] = Square::new(
                quantize_json_f64(sx),
                quantize_json_f64(sy),
                quantized_angles[i],
            );
        }

        let worst = max_signed_pairwise_penetration(&quantized);
        if worst <= -MIN_SERIALIZED_MARGIN {
            return (quantized, eps);
        }

        let delta = ((worst + TARGET_SERIALIZED_MARGIN).max(MIN_SERIALIZED_MARGIN)) / 0.999_999;
        eps += delta;
    }

    (quantized, eps)
}

#[allow(clippy::too_many_arguments)]
fn format_summary_json(
    args: &CliArgs,
    side_length: f64,
    valid: bool,
    overlap_count: usize,
    max_penetration: f64,
    homothetic_clearance: f64,
    iterations: u64,
    elapsed_ms: f64,
    squares: Option<&[Square]>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"n\": {},", args.n);
    let _ = writeln!(out, "  \"seed\": {},", args.seed);
    let _ = writeln!(out, "  \"budget_ms\": {},", args.budget_ms);
    let _ = writeln!(out, "  \"side_length\": {},", json_f64(side_length));
    let _ = writeln!(out, "  \"valid\": {valid},");
    let _ = writeln!(out, "  \"overlap_count\": {overlap_count},");
    let _ = writeln!(out, "  \"max_penetration\": {},", json_f64(max_penetration));
    let _ = writeln!(
        out,
        "  \"homothetic_clearance\": {},",
        json_scientific_f64(homothetic_clearance)
    );
    let _ = writeln!(out, "  \"iterations\": {iterations},");

    if let Some(sq_list) = squares {
        let _ = writeln!(out, "  \"elapsed_ms\": {:.3},", elapsed_ms);
        let _ = writeln!(out, "  \"squares\": [");
        for (i, sq) in sq_list.iter().enumerate() {
            let comma = if i + 1 < sq_list.len() { "," } else { "" };
            let _ = writeln!(
                out,
                "    {{\"x\": {}, \"y\": {}, \"theta\": {}}}{comma}",
                json_f64(sq.x),
                json_f64(sq.y),
                json_f64(sq.theta)
            );
        }
        let _ = writeln!(out, "  ]");
    } else {
        let _ = writeln!(out, "  \"elapsed_ms\": {:.3}", elapsed_ms);
    }

    let _ = write!(out, "}}");
    out
}

fn main() {
    let args = match parse_args() {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("Error: {err}");
            print_usage();
            process::exit(2);
        }
    };

    let start = Instant::now();
    let raw_squares = strategy::solve(args.n, args.budget_ms, args.seed);
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let iterations = strategy::last_iterations();

    let (squares, homothetic_clearance) = prepare_serialized_squares(&raw_squares, args.n);

    let mut result = verify(&squares);
    if squares.len() != args.n {
        result.valid = false;
    }
    let reported_max_pen = if result.valid {
        max_raw_pairwise_penetration(&squares)
    } else {
        result.max_penetration
    };

    if let Err(err) = fs::create_dir_all(&args.out) {
        eprintln!("Failed to create output directory {:?}: {err}", args.out);
        process::exit(1);
    }

    let svg_path = args.out.join("best.svg");
    if let Err(err) = export_svg(&squares, result.side_length, &svg_path) {
        eprintln!("Failed to write SVG {:?}: {err}", svg_path);
        process::exit(1);
    }

    let full_json = format_summary_json(
        &args,
        result.side_length,
        result.valid,
        result.overlap_count,
        reported_max_pen,
        homothetic_clearance,
        iterations,
        elapsed_ms,
        Some(&squares),
    );
    let json_path = args.out.join("result.json");
    if let Err(err) = fs::write(&json_path, format!("{full_json}\n")) {
        eprintln!("Failed to write JSON {:?}: {err}", json_path);
        process::exit(1);
    }

    let stdout_json = format_summary_json(
        &args,
        result.side_length,
        result.valid,
        result.overlap_count,
        reported_max_pen,
        homothetic_clearance,
        iterations,
        elapsed_ms,
        None,
    );
    println!("{stdout_json}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_4};

    #[test]
    fn cli_parser_handles_standard_and_inline_flags() {
        let args = vec![
            "--n".to_string(),
            "11".to_string(),
            "--budget-ms=1500".to_string(),
            "--seed".to_string(),
            "42".to_string(),
            "--out=/tmp/out_dir".to_string(),
        ];
        let parsed = parse_args_from(args.into_iter()).expect("CLI args should parse");
        assert_eq!(parsed.n, 11);
        assert_eq!(parsed.budget_ms, 1500);
        assert_eq!(parsed.seed, 42);
        assert_eq!(parsed.out, PathBuf::from("/tmp/out_dir"));
    }

    #[test]
    fn short_run_produces_valid_and_serialized_safe_packing() {
        let raw = strategy::solve(5, 250, 42);
        assert_eq!(raw.len(), 5);
        let raw_check = verify(&raw);
        assert!(raw_check.valid, "Short N=5 run must be valid: {raw_check:?}");
        assert!(
            raw_check.side_length < 2.80,
            "Short N=5 run should pack tightly (< 2.80), got {}",
            raw_check.side_length
        );

        let (prepared, clearance) = prepare_serialized_squares(&raw, 5);
        let post_check = verify(&prepared);
        assert!(post_check.valid);
        assert!(clearance >= 0.0 && clearance < 1e-8);
        assert_eq!(
            max_raw_pairwise_penetration(&prepared),
            0.0,
            "Serialized squares must have exact 0.0 SAT penetration"
        );
        assert!(
            max_signed_pairwise_penetration(&prepared) <= -MIN_SERIALIZED_MARGIN,
            "Serialized squares must maintain >= 1e-11 separating gap"
        );
    }

    #[test]
    fn post_serialization_clearance_eliminates_sub_nanometer_contact_overlap() {
        // Construct optimal N=5 shrunk by 6e-10: valid under `verifier::TOLERANCE` (1e-9),
        // but overlapping by ~6e-10 > 1e-12 before post-serialization clearance.
        let l = 2.0 + FRAC_1_SQRT_2 - 6e-10;
        let tight = vec![
            Square::new(0.5, 0.5, 0.0),
            Square::new(l - 0.5, 0.5, 0.0),
            Square::new(0.5, l - 0.5, 0.0),
            Square::new(l - 0.5, l - 0.5, 0.0),
            Square::new(l * 0.5, l * 0.5, FRAC_PI_4),
        ];

        let raw_res = verify(&tight);
        assert!(raw_res.valid, "6e-10 penetration is valid at 1e-9 referee tolerance");
        assert!(
            max_raw_pairwise_penetration(&tight) > 1e-10,
            "Fixture must start with genuine sub-1e-9 overlap"
        );

        let (certified, clearance) = prepare_serialized_squares(&tight, 5);
        assert!(
            clearance > 1e-10 && clearance < 5e-9,
            "Expected minimal clearance ~6e-10..2e-9, got {clearance:e}"
        );

        // Round-trip every coordinate through its exact 15-decimal JSON string token.
        let reloaded: Vec<Square> = certified
            .iter()
            .map(|sq| {
                Square::new(
                    json_f64(sq.x).parse::<f64>().unwrap(),
                    json_f64(sq.y).parse::<f64>().unwrap(),
                    json_f64(sq.theta).parse::<f64>().unwrap(),
                )
            })
            .collect();

        assert_eq!(max_raw_pairwise_penetration(&reloaded), 0.0);
        assert!(max_signed_pairwise_penetration(&reloaded) <= -MIN_SERIALIZED_MARGIN);

        // Determinism: calling `prepare_serialized_squares` twice yields bit-identical output.
        let (certified_again, clearance_again) = prepare_serialized_squares(&tight, 5);
        assert_eq!(certified, certified_again);
        assert_eq!(clearance.to_bits(), clearance_again.to_bits());
    }

    #[test]
    fn post_serialization_clearance_never_masks_invalid_overlaps() {
        // Overlap of 1e-5 exceeds `verifier::TOLERANCE` (1e-9) and must stay invalid.
        let invalid = vec![
            Square::new(0.5, 0.5, 0.0),
            Square::new(1.5 - 1e-5, 0.5, 0.0),
        ];
        assert!(!verify(&invalid).valid);

        let (prepared, clearance) = prepare_serialized_squares(&invalid, 2);
        assert_eq!(clearance, 0.0);
        assert!(!verify(&prepared).valid);
    }

    #[test]
    fn well_separated_squares_require_zero_clearance() {
        let separated = vec![
            Square::new(0.5, 0.5, 0.0),
            Square::new(1.6, 0.5, 0.0),
        ];
        let (prepared, clearance) = prepare_serialized_squares(&separated, 2);
        assert_eq!(clearance, 0.0);
        assert_eq!(max_raw_pairwise_penetration(&prepared), 0.0);
    }
}
