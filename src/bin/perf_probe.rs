use std::process::ExitCode;

use gatherers2::gameplay::testing::performance::{
    PerfProbeOutcome, parse_perf_probe_cli, print_available_perf_workloads, run_perf_probe,
};

fn main() -> ExitCode {
    let cli = match parse_perf_probe_cli(std::env::args_os()) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(1);
        }
    };

    if cli.list_workloads {
        print_available_perf_workloads();
        return ExitCode::SUCCESS;
    }

    match run_perf_probe(&cli) {
        Ok(PerfProbeOutcome::ArtifactWritten(path)) => {
            println!("{}", path.display());
            ExitCode::SUCCESS
        }
        Ok(PerfProbeOutcome::Comparison { summary, passed }) => {
            println!("{summary}");
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}
