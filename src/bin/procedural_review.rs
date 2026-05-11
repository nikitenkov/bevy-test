use std::process::ExitCode;

use gatherers2::gameplay::world::bootstrap::{
    procedural_generation_review_diff_with_start_policies,
    procedural_generation_review_seed_matrix_with_start_policies,
    procedural_generation_review_snapshot_with_start_policy,
};
use gatherers2::prelude::*;
use serde::Serialize;

enum ReviewCommand {
    Snapshot {
        preset: String,
        seed: u64,
        start_policy: Option<String>,
        output: Option<PathBuf>,
    },
    Diff {
        left_preset: String,
        left_seed: u64,
        left_start_policy: Option<String>,
        right_preset: String,
        right_seed: u64,
        right_start_policy: Option<String>,
        output: Option<PathBuf>,
    },
    Matrix {
        preset: String,
        seeds: Vec<u64>,
        start_policies: Vec<String>,
        output: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let command = match parse_args(std::env::args()) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(1);
        }
    };

    match command {
        ReviewCommand::Snapshot {
            preset,
            seed,
            start_policy,
            output,
        } => match procedural_generation_review_snapshot_with_start_policy(
            &preset,
            seed,
            start_policy.as_deref(),
        ) {
            Ok(snapshot) => emit_review_artifact(&snapshot, output),
            Err(error) => {
                eprintln!("failed to build procedural review snapshot: {error}");
                ExitCode::from(1)
            }
        },
        ReviewCommand::Diff {
            left_preset,
            left_seed,
            left_start_policy,
            right_preset,
            right_seed,
            right_start_policy,
            output,
        } => match procedural_generation_review_diff_with_start_policies(
            &left_preset,
            left_seed,
            left_start_policy.as_deref(),
            &right_preset,
            right_seed,
            right_start_policy.as_deref(),
        ) {
            Ok(diff) => emit_review_artifact(&diff, output),
            Err(error) => {
                eprintln!("failed to build procedural review diff: {error}");
                ExitCode::from(1)
            }
        },
        ReviewCommand::Matrix {
            preset,
            seeds,
            start_policies,
            output,
        } => match procedural_generation_review_seed_matrix_with_start_policies(
            &preset,
            &seeds,
            &start_policies,
        ) {
            Ok(matrix) => emit_review_artifact(&matrix, output),
            Err(error) => {
                eprintln!("failed to build procedural review seed matrix: {error}");
                ExitCode::from(1)
            }
        },
    }
}

fn emit_review_artifact<T>(artifact: &T, output: Option<PathBuf>) -> ExitCode
where
    T: Serialize,
{
    let json = match serde_json::to_string_pretty(artifact) {
        Ok(json) => json,
        Err(error) => {
            eprintln!("failed to serialize procedural review artifact: {error}");
            return ExitCode::from(1);
        }
    };

    if let Some(output) = output {
        if let Some(parent) = output.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            eprintln!("failed to create {}: {error}", parent.display());
            return ExitCode::from(1);
        }
        if let Err(error) = std::fs::write(&output, json) {
            eprintln!("failed to write {}: {error}", output.display());
            return ExitCode::from(1);
        }
        println!("{}", output.display());
        return ExitCode::SUCCESS;
    }

    println!("{json}");
    ExitCode::SUCCESS
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<ReviewCommand, String> {
    let mut args = args.into_iter();
    let _binary = args.next();
    let Some(command) = args.next() else {
        return Err(usage());
    };

    match command.as_str() {
        "snapshot" => parse_snapshot_args(args),
        "diff" => parse_diff_args(args),
        "matrix" => parse_matrix_args(args),
        "--help" | "-h" => Err(usage()),
        _ => Err(format!("unknown command `{command}`\n\n{}", usage())),
    }
}

fn parse_snapshot_args(args: impl IntoIterator<Item = String>) -> Result<ReviewCommand, String> {
    let mut preset = None;
    let mut seed = None;
    let mut start_policy = None;
    let mut output = None;
    let mut args = args.into_iter();

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--preset" => preset = Some(next_value(&mut args, "--preset")?),
            "--seed" => {
                let value = next_value(&mut args, "--seed")?;
                seed = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| format!("invalid `--seed` value `{value}`"))?,
                );
            }
            "--start-policy" => start_policy = Some(next_value(&mut args, "--start-policy")?),
            "--output" => output = Some(PathBuf::from(next_value(&mut args, "--output")?)),
            "--help" | "-h" => return Err(usage()),
            _ => return Err(format!("unknown argument `{argument}`\n\n{}", usage())),
        }
    }

    Ok(ReviewCommand::Snapshot {
        preset: preset.ok_or_else(usage)?,
        seed: seed.ok_or_else(usage)?,
        start_policy,
        output,
    })
}

fn parse_diff_args(args: impl IntoIterator<Item = String>) -> Result<ReviewCommand, String> {
    let mut left_preset = None;
    let mut left_seed = None;
    let mut left_start_policy = None;
    let mut right_preset = None;
    let mut right_seed = None;
    let mut right_start_policy = None;
    let mut output = None;
    let mut args = args.into_iter();

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--left-preset" => left_preset = Some(next_value(&mut args, "--left-preset")?),
            "--left-seed" => {
                let value = next_value(&mut args, "--left-seed")?;
                left_seed = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| format!("invalid `--left-seed` value `{value}`"))?,
                );
            }
            "--left-start-policy" => {
                left_start_policy = Some(next_value(&mut args, "--left-start-policy")?)
            }
            "--right-preset" => right_preset = Some(next_value(&mut args, "--right-preset")?),
            "--right-seed" => {
                let value = next_value(&mut args, "--right-seed")?;
                right_seed = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| format!("invalid `--right-seed` value `{value}`"))?,
                );
            }
            "--right-start-policy" => {
                right_start_policy = Some(next_value(&mut args, "--right-start-policy")?)
            }
            "--output" => output = Some(PathBuf::from(next_value(&mut args, "--output")?)),
            "--help" | "-h" => return Err(usage()),
            _ => return Err(format!("unknown argument `{argument}`\n\n{}", usage())),
        }
    }

    Ok(ReviewCommand::Diff {
        left_preset: left_preset.ok_or_else(usage)?,
        left_seed: left_seed.ok_or_else(usage)?,
        left_start_policy,
        right_preset: right_preset.ok_or_else(usage)?,
        right_seed: right_seed.ok_or_else(usage)?,
        right_start_policy,
        output,
    })
}

fn parse_matrix_args(args: impl IntoIterator<Item = String>) -> Result<ReviewCommand, String> {
    let mut preset = None;
    let mut seeds = Vec::new();
    let mut start_policies = Vec::new();
    let mut output = None;
    let mut args = args.into_iter();

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--preset" => preset = Some(next_value(&mut args, "--preset")?),
            "--seed" => {
                let value = next_value(&mut args, "--seed")?;
                seeds.push(
                    value
                        .parse::<u64>()
                        .map_err(|_| format!("invalid `--seed` value `{value}`"))?,
                );
            }
            "--start-policy" => start_policies.push(next_value(&mut args, "--start-policy")?),
            "--output" => output = Some(PathBuf::from(next_value(&mut args, "--output")?)),
            "--help" | "-h" => return Err(usage()),
            _ => return Err(format!("unknown argument `{argument}`\n\n{}", usage())),
        }
    }

    if seeds.len() < 2 {
        return Err(format!(
            "expected at least two `--seed` values for `matrix`\n\n{}",
            usage()
        ));
    }

    Ok(ReviewCommand::Matrix {
        preset: preset.ok_or_else(usage)?,
        seeds,
        start_policies,
        output,
    })
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("expected a value after `{flag}`"))
}

fn usage() -> String {
    String::from(
        "usage:\n  cargo run --bin procedural_review -- snapshot --preset <id> --seed <seed> [--start-policy <id>] [--output <path>]\n  cargo run --bin procedural_review -- diff --left-preset <id> --left-seed <seed> [--left-start-policy <id>] --right-preset <id> --right-seed <seed> [--right-start-policy <id>] [--output <path>]\n  cargo run --bin procedural_review -- matrix --preset <id> --seed <seed> --seed <seed> [--seed <seed> ...] [--start-policy <id> ...] [--output <path>]",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_args_parse_required_fields() {
        let parsed = parse_args([
            String::from("procedural_review"),
            String::from("snapshot"),
            String::from("--preset"),
            String::from("bounded_v1"),
            String::from("--seed"),
            String::from("42"),
        ])
        .expect("snapshot args should parse");

        assert!(matches!(
            parsed,
            ReviewCommand::Snapshot { preset, seed, output: None, .. }
                if preset == "bounded_v1" && seed == 42
        ));
    }

    #[test]
    fn diff_args_parse_required_fields() {
        let parsed = parse_args([
            String::from("procedural_review"),
            String::from("diff"),
            String::from("--left-preset"),
            String::from("bounded_v1"),
            String::from("--left-seed"),
            String::from("42"),
            String::from("--right-preset"),
            String::from("ridge_push_v1"),
            String::from("--right-seed"),
            String::from("19"),
        ])
        .expect("diff args should parse");

        assert!(matches!(
            parsed,
            ReviewCommand::Diff {
                left_preset,
                left_seed,
                right_preset,
                right_seed,
                output: None,
                ..
            } if left_preset == "bounded_v1"
                && left_seed == 42
                && right_preset == "ridge_push_v1"
                && right_seed == 19
        ));
    }

    #[test]
    fn matrix_args_parse_repeated_seed_flags() {
        let parsed = parse_args([
            String::from("procedural_review"),
            String::from("matrix"),
            String::from("--preset"),
            String::from("bounded_v1"),
            String::from("--seed"),
            String::from("0"),
            String::from("--seed"),
            String::from("42"),
            String::from("--seed"),
            String::from("256"),
        ])
        .expect("matrix args should parse");

        assert!(matches!(
            parsed,
            ReviewCommand::Matrix { preset, seeds, output: None, .. }
                if preset == "bounded_v1" && seeds == vec![0, 42, 256]
        ));
    }
}
