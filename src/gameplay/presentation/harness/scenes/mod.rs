mod expectations;
mod families;
mod shared;
mod single;

pub use self::expectations::{
    HarnessGoldenArtifactExpectation, HarnessSceneManifestExpectation,
    harness_scene_manifest_expectation, visual_harness_golden_expectations,
    visual_harness_semantic_review_scenes,
};
pub use self::families::{fixed_scene_definition, fixed_scene_definitions};
pub use self::shared::HarnessSceneSpec;
pub use self::single::{
    RoutineSceneDefinition, building_scene_definition, citizen_scene_definition,
    construction_site_scene_definition, parse_routine_scene, resource_node_scene_definition,
    routine_scene_definitions, starter_stash_scene_definition,
};
use super::HarnessScene;

pub fn harness_scene_spec(scene: HarnessScene) -> Result<HarnessSceneSpec, String> {
    if let Some(spec) = single::single_scene_spec(scene)? {
        return Ok(spec);
    }
    if let Some(spec) = families::fixed_scene_spec(scene)? {
        return Ok(spec);
    }
    Err(format!("missing harness scene spec for `{}`", scene.id()))
}

#[cfg(test)]
pub fn harness_scene_object_kinds(scene: HarnessScene) -> Vec<String> {
    harness_scene_spec(scene)
        .expect("test scenes should resolve harness scene specs")
        .objects
        .iter()
        .map(|object| object.kind.clone())
        .collect()
}
