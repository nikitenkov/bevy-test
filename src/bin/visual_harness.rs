use std::process::ExitCode;

use gatherers2::gameplay::presentation::harness::{
    build_visual_harness_app, list_harness_scenes, parse_visual_harness_args,
    resolve_visual_harness_artifacts,
};

fn main() -> ExitCode {
    let cli = match parse_visual_harness_args(std::env::args()) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(1);
        }
    };

    if cli.list_scenes {
        match list_harness_scenes() {
            Ok(scenes) => {
                for scene in scenes {
                    println!("{} - {}", scene.scene.id(), scene.description);
                }
                return ExitCode::SUCCESS;
            }
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(1);
            }
        }
    }

    let (output_path, manifest_path) = match resolve_visual_harness_artifacts(&cli) {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(1);
        }
    };
    println!("output_png: {}", output_path.display());
    println!("output_manifest: {}", manifest_path.display());

    match build_visual_harness_app(cli) {
        Ok(mut app) => {
            app.run();
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}
