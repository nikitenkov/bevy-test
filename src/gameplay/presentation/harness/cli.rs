use std::path::{Path, PathBuf};

use strum::IntoEnumIterator;

use super::scenes::harness_scene_spec;
use super::{
    HarnessCameraPreset, HarnessScene, HarnessSceneListing, VisualHarnessCli, VisualHarnessConfig,
};

/// Parse CLI arguments for the placeholder visual harness.
pub fn parse_visual_harness_args(
    args: impl IntoIterator<Item = String>,
) -> Result<VisualHarnessCli, String> {
    let mut cli = VisualHarnessCli {
        scene: None,
        camera: None,
        output_path: None,
        manifest_path: None,
        capture_delay_frames: None,
        list_scenes: false,
    };

    let mut args = args.into_iter();
    let _binary_name = args.next();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--scene" => {
                let value = next_arg_value(&mut args, "--scene")?;
                cli.scene = Some(
                    HarnessScene::parse(&value).map_err(|_| format!("unknown scene `{value}`"))?,
                );
            }
            "--camera" => {
                let value = next_arg_value(&mut args, "--camera")?;
                cli.camera = Some(
                    HarnessCameraPreset::parse(&value)
                        .map_err(|_| format!("unknown camera preset `{value}`"))?,
                );
            }
            "--output" => {
                cli.output_path = Some(PathBuf::from(next_arg_value(&mut args, "--output")?));
            }
            "--manifest" => {
                cli.manifest_path = Some(PathBuf::from(next_arg_value(&mut args, "--manifest")?));
            }
            "--delay-frames" => {
                let value = next_arg_value(&mut args, "--delay-frames")?;
                cli.capture_delay_frames = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| format!("invalid `--delay-frames` value `{value}`"))?,
                );
            }
            "--list-scenes" => {
                cli.list_scenes = true;
            }
            "--help" | "-h" => {
                return Err(visual_harness_usage());
            }
            unknown => {
                return Err(format!(
                    "unknown argument `{unknown}`\n\n{}",
                    visual_harness_usage()
                ));
            }
        }
    }

    if cli.list_scenes {
        return Ok(cli);
    }

    if cli.scene.is_none() || cli.output_path.is_none() {
        return Err(visual_harness_usage());
    }

    Ok(cli)
}

pub fn list_harness_scenes() -> Result<Vec<HarnessSceneListing>, String> {
    Ok(HarnessScene::try_iter()?
        .into_iter()
        .map(|scene| HarnessSceneListing {
            scene,
            description: scene.try_description().unwrap_or_else(|error| error),
        })
        .collect::<Vec<_>>())
}

/// Resolve the output artifacts the visual harness will emit for the provided CLI configuration.
pub fn resolve_visual_harness_artifacts(
    cli: &VisualHarnessCli,
) -> Result<(PathBuf, PathBuf), String> {
    let resolved = resolve_visual_harness_config(cli.clone())?;
    Ok((resolved.output_path, resolved.manifest_path))
}

pub fn resolve_visual_harness_config(cli: VisualHarnessCli) -> Result<VisualHarnessConfig, String> {
    let scene = cli
        .scene
        .ok_or_else(|| "missing harness scene".to_string())?;
    let scene_spec = harness_scene_spec(scene)?;
    let camera = cli.camera.unwrap_or(scene_spec.default_camera);
    let output_path = cli
        .output_path
        .ok_or_else(|| "missing harness output path".to_string())?;
    let manifest_path = cli
        .manifest_path
        .unwrap_or_else(|| default_manifest_path(&output_path));
    let capture_delay_frames = cli
        .capture_delay_frames
        .unwrap_or_else(|| camera.default_capture_delay_frames());

    Ok(VisualHarnessConfig {
        scene,
        camera,
        output_path,
        manifest_path,
        capture_delay_frames,
    })
}

fn next_arg_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("expected a value after `{flag}`"))
}

fn default_manifest_path(output_path: &Path) -> PathBuf {
    let mut manifest_path = output_path.to_path_buf();
    manifest_path.set_extension("json");
    manifest_path
}

fn visual_harness_usage() -> String {
    let mut usage = String::from(
        "usage: cargo run --bin visual_harness -- --scene <scene-id> --output </tmp/file.png> [--camera <preset>] [--manifest </tmp/file.json>] [--delay-frames <frames>] [--list-scenes]",
    );
    usage.push_str("\n\nscene ids:");
    match list_harness_scenes() {
        Ok(scenes) => {
            for scene in scenes {
                usage.push_str("\n  ");
                usage.push_str(&scene.scene.id());
                usage.push_str(" - ");
                usage.push_str(&scene.description);
            }
        }
        Err(error) => {
            usage.push_str("\n  <failed to load harness scenes: ");
            usage.push_str(&error);
            usage.push('>');
        }
    }
    usage.push_str("\n\ncamera presets:");
    for preset in HarnessCameraPreset::iter() {
        usage.push_str("\n  ");
        usage.push_str(preset.id());
        usage.push_str(" - ");
        usage.push_str(preset.description());
    }
    usage
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_visual_harness_args_supports_scene_camera_and_output() {
        let cli = parse_visual_harness_args([
            "visual_harness".to_string(),
            "--scene".to_string(),
            "hut".to_string(),
            "--camera".to_string(),
            "turntable".to_string(),
            "--output".to_string(),
            "/tmp/hut.png".to_string(),
        ])
        .unwrap();

        assert_eq!(cli.scene, Some(HarnessScene::parse("hut").unwrap()));
        assert_eq!(cli.camera, Some(HarnessCameraPreset::Turntable));
        assert_eq!(cli.output_path, Some(PathBuf::from("/tmp/hut.png")));
    }

    #[test]
    fn parse_visual_harness_args_requires_scene_and_output_unless_listing() {
        let error = parse_visual_harness_args(["visual_harness".to_string()]).unwrap_err();
        assert!(error.contains("usage:"));

        let listing =
            parse_visual_harness_args(["visual_harness".to_string(), "--list-scenes".to_string()])
                .unwrap();
        assert!(listing.list_scenes);
    }

    #[test]
    fn resolve_visual_harness_config_defaults_manifest_and_delay_from_camera() {
        use crate::gameplay::ai::LifeState;

        let cli = VisualHarnessCli {
            scene: Some(HarnessScene::citizen(LifeState::Alive)),
            camera: Some(HarnessCameraPreset::Turntable),
            output_path: Some(PathBuf::from("/tmp/citizen.png")),
            manifest_path: None,
            capture_delay_frames: None,
            list_scenes: false,
        };
        let config = resolve_visual_harness_config(cli).unwrap();

        assert_eq!(config.manifest_path, PathBuf::from("/tmp/citizen.json"));
        assert_eq!(config.capture_delay_frames, 24);
    }

    #[test]
    fn resolve_visual_harness_artifacts_matches_resolved_output_and_manifest_paths() {
        let cli = VisualHarnessCli {
            scene: Some(HarnessScene::starter_camp_composition()),
            camera: None,
            output_path: Some(PathBuf::from("/tmp/starter-camp.png")),
            manifest_path: Some(PathBuf::from("/tmp/starter-camp-sidecar.json")),
            capture_delay_frames: None,
            list_scenes: false,
        };

        let (output_path, manifest_path) = resolve_visual_harness_artifacts(&cli).unwrap();

        assert_eq!(output_path, PathBuf::from("/tmp/starter-camp.png"));
        assert_eq!(
            manifest_path,
            PathBuf::from("/tmp/starter-camp-sidecar.json")
        );
    }

    #[test]
    fn list_harness_scenes_exposes_stable_scene_ids_in_review_order() {
        let ids: Vec<_> = list_harness_scenes()
            .expect("test harness should list authored scenes")
            .into_iter()
            .map(|listing| listing.scene.id())
            .collect();

        assert_eq!(
            ids,
            vec![
                "citizen_alive",
                "citizen_dead",
                "starter_stash",
                "tent",
                "hut",
                "storage_hut",
                "campfire",
                "drying_rack",
                "crafters_hut",
                "tent_site",
                "hut_site",
                "storage_hut_site",
                "campfire_site",
                "drying_rack_site",
                "crafters_hut_site",
                "raw_food_node",
                "apples_node",
                "raw_fish_node",
                "raw_meat_node",
                "cooked_fish_node",
                "cooked_meat_node",
                "barley_grain_node",
                "barley_porridge_node",
                "dried_fish_node",
                "dried_meat_node",
                "sticks_node",
                "wood_logs_node",
                "barley_sheaf_node",
                "stone_node",
                "wooden_harpoon_node",
                "primitive_knife_node",
                "wooden_spear_node",
                "stone_axe_node",
                "primitive_spud_node",
                "citizen_hut_scale",
                "citizen_group_lineup",
                "citizen_locomotion_lineup",
                "wildlife_locomotion_lineup",
                "building_roster_comparison",
                "resource_node_comparison",
                "resource_node_roster",
                "cultivated_field_placeholders",
                "starter_camp_composition",
                "human_camp_readability",
                "human_activity_crowd",
                "human_crowd_overlap",
                "active_build_preview",
                "invalid_build_preview",
                "selected_storage_hut",
                "selected_crafters_hut",
                "selected_campfire_site",
                "storage_pressure_camp",
                "winter_pressure_camp",
                "exploration_fog_normal",
                "exploration_fog_debug",
            ]
        );
    }
}
