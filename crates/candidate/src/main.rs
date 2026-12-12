mod strategy;

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::time::Instant;

use verifier::{export_svg, verify, Square};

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

fn parse_args() -> Result<CliArgs, String> {
    let mut n: Option<usize> = None;
    let mut budget_ms: Option<u64> = None;
    let mut seed: Option<u64> = None;
    let mut out: Option<PathBuf> = None;

    let mut args = env::args().skip(1);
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

fn json_f64(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.12}")
    } else {
        "null".to_string()
    }
}

fn format_summary_json(
    args: &CliArgs,
    side_length: f64,
    valid: bool,
    overlap_count: usize,
    max_penetration: f64,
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
    let squares = strategy::solve(args.n, args.budget_ms, args.seed);
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let iterations = strategy::last_iterations();

    let mut result = verify(&squares);
    if squares.len() != args.n {
        result.valid = false;
    }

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
        result.max_penetration,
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
        result.max_penetration,
        iterations,
        elapsed_ms,
        None,
    );
    println!("{stdout_json}");
}
