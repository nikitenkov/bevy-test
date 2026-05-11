use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

use gatherers2::gameplay::presentation::harness::{
    HarnessScene, VisualHarnessCli, preview_harness_manifest, resolve_visual_harness_artifacts,
};
use gatherers2::prelude::*;

fn unique_temp_dir() -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = env::temp_dir().join(format!(
        "gatherers-visual-harness-smoke-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn visual_harness_manifest_preview_covers_every_declared_scene_without_rendering() {
    let temp_dir = unique_temp_dir();

    for scene in HarnessScene::iter() {
        let output = temp_dir.join(format!("{}.png", scene.id()));
        let cli = VisualHarnessCli {
            scene: Some(scene),
            camera: None,
            output_path: Some(output.clone()),
            manifest_path: None,
            capture_delay_frames: None,
            list_scenes: false,
        };
        let manifest = preview_harness_manifest(cli.clone()).unwrap();
        let (_, manifest_path) = resolve_visual_harness_artifacts(&cli).unwrap();

        assert_eq!(manifest.scene_id, scene.id());
        assert_eq!(manifest.scene_id.parse::<HarnessScene>().unwrap(), scene);
        assert!(!manifest.scene_label.is_empty());
        assert!(!manifest.scene_description.is_empty());
        assert_eq!(manifest.output_path, output);
        assert_eq!(manifest_path, output.with_extension("json"));
        assert_eq!(manifest.object_count, manifest.objects.len());
        assert_eq!(manifest.ui_contract_count, manifest.ui_contracts.len());
        assert!(
            manifest.object_count > 0,
            "{} should declare objects",
            scene.id()
        );
        assert!(
            manifest.scene_extent > 0.0,
            "{} should have extent",
            scene.id()
        );
        assert!(
            manifest.stage_size > 0.0,
            "{} should have stage size",
            scene.id()
        );
        assert!(
            manifest.stage_size >= manifest.scene_extent,
            "{} should not shrink the stage below its scene extent",
            scene.id()
        );
        assert!(
            manifest
                .objects
                .iter()
                .all(|object| !object.label.is_empty() && !object.kind.is_empty()),
            "{} should expose stable object labels and kinds",
            scene.id()
        );
        let object_labels = manifest
            .objects
            .iter()
            .map(|object| object.label.as_str())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            object_labels.len(),
            manifest.objects.len(),
            "{} should keep object labels unique within a scene",
            scene.id()
        );
        assert!(
            manifest
                .ui_contracts
                .iter()
                .all(|contract| !contract.label.is_empty() && !contract.kind.is_empty()),
            "{} should expose stable UI contract labels and kinds",
            scene.id()
        );
        let ui_contract_labels = manifest
            .ui_contracts
            .iter()
            .map(|contract| contract.label.as_str())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            ui_contract_labels.len(),
            manifest.ui_contracts.len(),
            "{} should keep UI contract labels unique within a scene",
            scene.id()
        );
        assert!(manifest.capture_delay_frames > 0);
    }

    let _ = fs::remove_dir_all(temp_dir);
}
