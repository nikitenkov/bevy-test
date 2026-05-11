use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

use gatherers2::gameplay::presentation::harness::{
    HarnessGoldenArtifactExpectation, HarnessManifest, HarnessScene,
    HarnessSceneManifestExpectation, VisualHarnessCli, build_headless_visual_harness_app,
    harness_scene_manifest_expectation, visual_harness_golden_expectations,
    visual_harness_semantic_review_scenes,
};

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;

struct RenderedScene {
    output: PathBuf,
    manifest: PathBuf,
}

#[derive(Debug)]
struct ValidationCli {
    artifacts_dir: Option<PathBuf>,
    render_scene: Option<HarnessScene>,
    output_path: Option<PathBuf>,
    manifest_path: Option<PathBuf>,
    print_golden_fingerprints: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), String> {
    let cli = parse_args(env::args_os())?;
    if cli.print_golden_fingerprints {
        return print_golden_fingerprint_report();
    }
    if cli.render_scene.is_some() {
        return render_scene_in_child_process(&cli);
    }

    cli.artifacts_dir
        .map_or_else(render_and_validate, |artifacts_dir| {
            validate_existing_artifacts(&artifacts_dir);
            Ok(())
        })
}

fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<ValidationCli, String> {
    let mut args = args.into_iter();
    let _program = args.next();
    let mut cli = ValidationCli {
        artifacts_dir: None,
        render_scene: None,
        output_path: None,
        manifest_path: None,
        print_golden_fingerprints: false,
    };

    while let Some(flag) = args.next() {
        match flag.to_string_lossy().as_ref() {
            "--artifacts-dir" => {
                let Some(path) = args.next() else {
                    return Err(String::from("missing value for --artifacts-dir"));
                };
                cli.artifacts_dir = Some(PathBuf::from(path));
            }
            "--render-scene" => {
                let Some(scene) = args.next() else {
                    return Err(String::from("missing value for --render-scene"));
                };
                let raw = scene.to_string_lossy();
                cli.render_scene = Some(raw.parse::<HarnessScene>().map_err(|_| {
                    format!("unknown harness scene `{raw}` passed to --render-scene")
                })?);
            }
            "--output" => {
                let Some(path) = args.next() else {
                    return Err(String::from("missing value for --output"));
                };
                cli.output_path = Some(PathBuf::from(path));
            }
            "--manifest" => {
                let Some(path) = args.next() else {
                    return Err(String::from("missing value for --manifest"));
                };
                cli.manifest_path = Some(PathBuf::from(path));
            }
            "--print-golden-fingerprints" => {
                cli.print_golden_fingerprints = true;
            }
            unknown => {
                return Err(format!(
                    "unknown argument `{unknown}`; expected --artifacts-dir <dir>, --render-scene <scene> --output <path> --manifest <path>, or --print-golden-fingerprints"
                ));
            }
        }
    }

    Ok(cli)
}

fn render_and_validate() -> Result<(), String> {
    let temp_dir = unique_temp_dir();
    let result = render_and_validate_into(&temp_dir);
    let _ = fs::remove_dir_all(&temp_dir);
    result
}

fn render_and_validate_into(temp_dir: &Path) -> Result<(), String> {
    for scene in visual_harness_semantic_review_scenes() {
        let expectation = harness_scene_manifest_expectation(*scene);
        let rendered = render_scene(temp_dir, *scene)?;
        assert_scene_outputs(&expectation, &rendered);
    }

    for expectation in visual_harness_golden_expectations() {
        let rendered = render_scene(temp_dir, expectation.scene)?;
        assert_png_golden(expectation, &rendered);
    }

    Ok(())
}

fn unique_temp_dir() -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = env::temp_dir().join(format!(
        "gatherers-visual-harness-validate-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn validate_existing_artifacts(artifacts_dir: &Path) {
    for scene in visual_harness_semantic_review_scenes() {
        let expectation = harness_scene_manifest_expectation(*scene);
        let rendered = rendered_scene_paths(artifacts_dir, *scene);
        assert_scene_outputs(&expectation, &rendered);
    }

    for expectation in visual_harness_golden_expectations() {
        let rendered = rendered_scene_paths(artifacts_dir, expectation.scene);
        assert_png_golden(expectation, &rendered);
    }
}

fn print_golden_fingerprint_report() -> Result<(), String> {
    let temp_dir = unique_temp_dir();
    let result = (|| {
        for expectation in visual_harness_golden_expectations() {
            let rendered = render_scene(&temp_dir, expectation.scene)?;
            let (hash, size) = png_fingerprint(&rendered.output);
            println!("{} hash={} size={}", expectation.scene.id(), hash, size);
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&temp_dir);
    result
}

fn render_scene(temp_dir: &Path, scene: HarnessScene) -> Result<RenderedScene, String> {
    let scene_id = scene.id();
    let output = temp_dir.join(format!("{scene_id}.png"));
    let manifest = temp_dir.join(format!("{scene_id}.json"));
    let status = Command::new(env::current_exe().unwrap())
        .arg("--render-scene")
        .arg(&scene_id)
        .arg("--output")
        .arg(&output)
        .arg("--manifest")
        .arg(&manifest)
        .status()
        .map_err(|error| format!("failed to start render child for scene `{scene_id}`: {error}"))?;
    if !status.success() {
        return Err(format!(
            "visual_harness_validate render child exited with status {status} while rendering scene `{scene_id}`"
        ));
    }

    Ok(RenderedScene { output, manifest })
}
fn render_scene_in_child_process(cli: &ValidationCli) -> Result<(), String> {
    let scene = cli
        .render_scene
        .ok_or_else(|| String::from("missing --render-scene for child render mode"))?;
    let output = cli
        .output_path
        .clone()
        .ok_or_else(|| String::from("missing --output for child render mode"))?;
    let manifest = cli
        .manifest_path
        .clone()
        .ok_or_else(|| String::from("missing --manifest for child render mode"))?;

    let mut app = build_headless_visual_harness_app(VisualHarnessCli {
        scene: Some(scene),
        camera: None,
        output_path: Some(output),
        manifest_path: Some(manifest),
        capture_delay_frames: None,
        list_scenes: false,
    })?;
    app.run();
    Ok(())
}

fn rendered_scene_paths(artifacts_dir: &Path, scene: HarnessScene) -> RenderedScene {
    let scene_id = scene.id();
    RenderedScene {
        output: artifacts_dir.join(format!("{scene_id}.png")),
        manifest: artifacts_dir.join(format!("{scene_id}.json")),
    }
}

fn png_fingerprint(path: &Path) -> (u64, u64) {
    let bytes = fs::read(path).unwrap();
    let hash = bytes.iter().fold(FNV1A_OFFSET_BASIS, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV1A_PRIME)
    });
    (hash, u64::try_from(bytes.len()).unwrap())
}

fn assert_scene_outputs(expectation: &HarnessSceneManifestExpectation, rendered: &RenderedScene) {
    let output = &rendered.output;
    let manifest = &rendered.manifest;
    assert!(
        output.is_file(),
        "expected PNG output for {}",
        expectation.scene_id
    );
    assert!(
        manifest.is_file(),
        "expected manifest output for {}",
        expectation.scene_id
    );

    let png_bytes = fs::read(output).unwrap();
    assert!(
        png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "PNG header was invalid for {}",
        expectation.scene_id
    );

    assert_manifest_contents(expectation, output, manifest);
}

fn assert_png_golden(expectation: &HarnessGoldenArtifactExpectation, rendered: &RenderedScene) {
    let actual = png_fingerprint(&rendered.output);
    assert_eq!(
        actual,
        (expectation.golden_hash, expectation.golden_size),
        "PNG golden changed for {}.\nexpected: hash={} size={}\nactual: hash={} size={}\nReview a fresh PNG with `cargo run --bin visual_harness -- --scene {} --output /tmp/{}.png` and, if the change is intentional, use `cargo run -q --bin visual_harness_validate -- --print-golden-fingerprints` to print replacement tuples.",
        expectation.scene.id(),
        expectation.golden_hash,
        expectation.golden_size,
        actual.0,
        actual.1,
        expectation.scene.id(),
        expectation.scene.id(),
    );
}

fn assert_manifest_contents(
    expectation: &HarnessSceneManifestExpectation,
    output: &Path,
    manifest: &Path,
) {
    let manifest_contents = fs::read_to_string(manifest).unwrap();
    let parsed: HarnessManifest = serde_json::from_str(&manifest_contents).unwrap();
    let actual_object_pairs = parsed
        .objects
        .iter()
        .map(|object| (object.label.to_string(), object.kind.to_string()))
        .collect::<Vec<_>>();
    let actual_ui_contract_pairs = parsed
        .ui_contracts
        .iter()
        .map(|contract| (contract.label.to_string(), contract.kind.to_string()))
        .collect::<Vec<_>>();

    assert_eq!(parsed.scene_id, expectation.scene_id);
    assert_eq!(
        parsed.scene_label, expectation.scene_label,
        "manifest scene label drifted for {}:\n{manifest_contents}",
        expectation.scene_id
    );
    assert_eq!(
        parsed.scene_description, expectation.scene_description,
        "manifest scene description drifted for {}:\n{manifest_contents}",
        expectation.scene_id
    );
    assert_eq!(parsed.camera_preset, expectation.camera_preset);
    assert_eq!(
        parsed.capture_delay_frames, expectation.capture_delay_frames,
        "manifest capture delay drifted for {}:\n{manifest_contents}",
        expectation.scene_id
    );
    assert_eq!(parsed.object_count, expectation.object_count);
    assert_eq!(
        parsed.object_count,
        parsed.objects.len(),
        "manifest object count drifted for {}:\n{manifest_contents}",
        expectation.scene_id
    );
    assert_eq!(
        parsed.ui_contract_count, expectation.ui_contract_count,
        "manifest UI contract count drifted for {}:\n{manifest_contents}",
        expectation.scene_id
    );
    assert_eq!(
        parsed.ui_contract_count,
        parsed.ui_contracts.len(),
        "manifest UI contract count/entries mismatch for {}:\n{manifest_contents}",
        expectation.scene_id
    );
    assert_eq!(parsed.output_path, output);
    assert!((parsed.focus[0] - expectation.focus[0]).abs() < 0.000_1);
    assert!((parsed.focus[1] - expectation.focus[1]).abs() < 0.000_1);
    assert!((parsed.scene_extent - expectation.scene_extent).abs() < 0.000_1);
    assert!((parsed.stage_size - expectation.stage_size).abs() < 0.000_1);
    assert_eq!(
        actual_object_pairs, expectation.object_pairs,
        "manifest object labels/kinds drifted for {}:\n{manifest_contents}",
        expectation.scene_id
    );
    assert_eq!(
        actual_ui_contract_pairs, expectation.ui_contract_pairs,
        "manifest UI contract labels/kinds drifted for {}:\n{manifest_contents}",
        expectation.scene_id
    );
}

#[cfg(test)]
mod tests {
    use std::any::Any;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;
    use gatherers2::gameplay::presentation::harness::preview_harness_manifest;

    const FIXTURE_PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1a\nfixture";

    fn panic_message(payload: Box<dyn Any + Send>) -> String {
        match payload.downcast::<String>() {
            Ok(message) => *message,
            Err(payload) => match payload.downcast::<&'static str>() {
                Ok(message) => (*message).to_string(),
                Err(_) => String::from("<non-string panic>"),
            },
        }
    }

    fn write_fixture_png(path: &Path) {
        fs::write(path, FIXTURE_PNG_BYTES).unwrap();
    }

    fn preview_fixture_manifest(
        scene: HarnessScene,
        output: &Path,
        manifest_path: &Path,
    ) -> HarnessManifest {
        preview_harness_manifest(VisualHarnessCli {
            scene: Some(scene),
            camera: None,
            output_path: Some(output.to_path_buf()),
            manifest_path: Some(manifest_path.to_path_buf()),
            capture_delay_frames: None,
            list_scenes: false,
        })
        .unwrap()
    }

    fn write_fixture_artifacts(
        scene: HarnessScene,
    ) -> (
        PathBuf,
        RenderedScene,
        HarnessSceneManifestExpectation,
        HarnessManifest,
    ) {
        let temp_dir = unique_temp_dir();
        let rendered = rendered_scene_paths(&temp_dir, scene);
        let manifest = preview_fixture_manifest(scene, &rendered.output, &rendered.manifest);
        let expectation = harness_scene_manifest_expectation(scene);

        write_fixture_png(&rendered.output);
        fs::write(
            &rendered.manifest,
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        (temp_dir, rendered, expectation, manifest)
    }

    #[test]
    fn parse_args_supports_existing_artifact_validation() {
        let cli = parse_args([
            OsString::from("visual_harness_validate"),
            OsString::from("--artifacts-dir"),
            OsString::from("/tmp/artifacts"),
        ])
        .unwrap();

        assert_eq!(cli.artifacts_dir, Some(PathBuf::from("/tmp/artifacts")));
        assert_eq!(cli.render_scene, None);
        assert_eq!(cli.output_path, None);
        assert_eq!(cli.manifest_path, None);
        assert!(!cli.print_golden_fingerprints);
    }

    #[test]
    fn parse_args_supports_child_render_mode() {
        let cli = parse_args([
            OsString::from("visual_harness_validate"),
            OsString::from("--render-scene"),
            OsString::from("campfire"),
            OsString::from("--output"),
            OsString::from("/tmp/campfire.png"),
            OsString::from("--manifest"),
            OsString::from("/tmp/campfire.json"),
        ])
        .unwrap();

        assert_eq!(cli.artifacts_dir, None);
        assert_eq!(
            cli.render_scene,
            Some(HarnessScene::parse("campfire").unwrap())
        );
        assert_eq!(cli.output_path, Some(PathBuf::from("/tmp/campfire.png")));
        assert_eq!(cli.manifest_path, Some(PathBuf::from("/tmp/campfire.json")));
        assert!(!cli.print_golden_fingerprints);
    }

    #[test]
    fn parse_args_supports_printing_golden_fingerprints() {
        let cli = parse_args([
            OsString::from("visual_harness_validate"),
            OsString::from("--print-golden-fingerprints"),
        ])
        .unwrap();

        assert_eq!(cli.artifacts_dir, None);
        assert_eq!(cli.render_scene, None);
        assert_eq!(cli.output_path, None);
        assert_eq!(cli.manifest_path, None);
        assert!(cli.print_golden_fingerprints);
    }

    #[test]
    fn parse_args_rejects_unknown_flags() {
        let error = parse_args([
            OsString::from("visual_harness_validate"),
            OsString::from("--unknown"),
        ])
        .unwrap_err();

        assert!(error.contains("unknown argument"));
    }

    #[test]
    fn assert_scene_outputs_accepts_preview_manifest_with_ui_contracts() {
        let (temp_dir, rendered, expectation, _) =
            write_fixture_artifacts(HarnessScene::invalid_build_preview());

        assert_scene_outputs(&expectation, &rendered);

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn assert_manifest_contents_rejects_ui_contract_count_drift() {
        let (temp_dir, rendered, expectation, mut manifest) =
            write_fixture_artifacts(HarnessScene::active_build_preview());
        manifest.ui_contract_count -= 1;
        fs::write(
            &rendered.manifest,
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let panic = catch_unwind(AssertUnwindSafe(|| {
            assert_manifest_contents(&expectation, &rendered.output, &rendered.manifest);
        }))
        .unwrap_err();
        let message = panic_message(panic);

        assert!(message.contains("manifest UI contract count drifted"));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn assert_manifest_contents_rejects_reordered_object_pairs() {
        let (temp_dir, rendered, expectation, mut manifest) =
            write_fixture_artifacts(HarnessScene::selected_campfire_site());
        manifest.objects.reverse();
        fs::write(
            &rendered.manifest,
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let panic = catch_unwind(AssertUnwindSafe(|| {
            assert_manifest_contents(&expectation, &rendered.output, &rendered.manifest);
        }))
        .unwrap_err();
        let message = panic_message(panic);

        assert!(message.contains("manifest object labels/kinds drifted"));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn assert_scene_outputs_rejects_invalid_png_headers() {
        let (temp_dir, rendered, expectation, _) =
            write_fixture_artifacts(HarnessScene::storage_pressure_camp());
        fs::write(&rendered.output, b"not-a-png").unwrap();

        let panic = catch_unwind(AssertUnwindSafe(|| {
            assert_scene_outputs(&expectation, &rendered);
        }))
        .unwrap_err();
        let message = panic_message(panic);

        assert!(message.contains("PNG header was invalid"));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn assert_png_golden_failure_message_recommends_refresh_workflow() {
        let temp_dir = unique_temp_dir();
        let expectation = visual_harness_golden_expectations()[0];
        let rendered = RenderedScene {
            output: temp_dir.join("golden-mismatch.png"),
            manifest: temp_dir.join("unused.json"),
        };
        write_fixture_png(&rendered.output);

        let panic = catch_unwind(AssertUnwindSafe(|| {
            assert_png_golden(&expectation, &rendered);
        }))
        .unwrap_err();
        let message = panic_message(panic);

        assert!(message.contains("--print-golden-fingerprints"));
        assert!(message.contains("cargo run --bin visual_harness -- --scene"));

        let _ = fs::remove_dir_all(temp_dir);
    }
}
