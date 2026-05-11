#[cfg(test)]
use strum::EnumIter;

use super::super::{HarnessCameraPreset, HarnessScene};
use super::shared::{
    HarnessSceneSpec, SceneFrame, building_kinds, citizen_object, default_building_object,
    default_construction_site_object, resource_node_object, scene_frame, scene_spec,
    starter_stash_object,
};
use crate::gameplay::ai::LifeState;
use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionCatalog, ConstructionTarget,
};
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::presentation::placeholder::CitizenPoseId;
use crate::gameplay::settlement::ResourceId;
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineSceneDefinition {
    pub id: Box<str>,
    pub label: Box<str>,
    pub description: Box<str>,
    kind: RoutineSceneKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RoutineSceneKind {
    Citizen(LifeState),
    StarterStash,
    Building(BuildingContentId),
    ConstructionSite(BuildingContentId),
    ResourceNode(ResourceId),
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, EnumIter)]
enum RoutineSceneFamily {
    Citizen,
    StarterStash,
    Building,
    ConstructionSite,
    ResourceNode,
}

static ROUTINE_SCENES: LazyLock<Result<Box<[RoutineSceneDefinition]>, String>> =
    LazyLock::new(build_routine_scene_definitions);

pub fn single_scene_spec(scene: HarnessScene) -> Result<Option<HarnessSceneSpec>, String> {
    let Some(routine) = scene.routine_definition() else {
        return Ok(None);
    };

    Ok(Some(match &routine.kind {
        RoutineSceneKind::Citizen(life_state) => single_citizen_scene(
            scene,
            *life_state,
            CitizenPoseId::from("idle"),
            scene_frame(HarnessCameraPreset::Product, Vec2::ZERO, 1.5, 5.0),
        )?,
        RoutineSceneKind::StarterStash => single_starter_stash_scene(scene)?,
        RoutineSceneKind::Building(kind) => {
            single_building_scene(scene, kind.clone(), building_frame(kind)?)?
        }
        RoutineSceneKind::ConstructionSite(kind) => single_site_scene(
            scene,
            ConstructionTarget(kind.clone()),
            false,
            site_frame(kind)?,
        )?,
        RoutineSceneKind::ResourceNode(kind) => {
            single_resource_scene(scene, *kind, resource_frame(*kind))?
        }
    }))
}

pub fn routine_scene_definitions()
-> Result<std::slice::Iter<'static, RoutineSceneDefinition>, String> {
    ROUTINE_SCENES
        .as_ref()
        .map(|scenes| scenes.iter())
        .map_err(Clone::clone)
}

pub fn parse_routine_scene(value: &str) -> Result<Option<&'static RoutineSceneDefinition>, String> {
    Ok(routine_scene_definitions()?.find(|scene| scene.id.as_ref() == value))
}

pub fn citizen_scene_definition(life_state: LifeState) -> &'static RoutineSceneDefinition {
    routine_scene_definition(|scene| scene.kind == RoutineSceneKind::Citizen(life_state))
}

pub fn starter_stash_scene_definition() -> &'static RoutineSceneDefinition {
    routine_scene_definition(|scene| scene.kind == RoutineSceneKind::StarterStash)
}

pub fn building_scene_definition(kind: BuildingContentId) -> &'static RoutineSceneDefinition {
    routine_scene_definition(|scene| scene.kind == RoutineSceneKind::Building(kind.clone()))
}

pub fn construction_site_scene_definition(
    kind: BuildingContentId,
) -> &'static RoutineSceneDefinition {
    routine_scene_definition(|scene| scene.kind == RoutineSceneKind::ConstructionSite(kind.clone()))
}

pub fn resource_node_scene_definition(kind: ResourceId) -> &'static RoutineSceneDefinition {
    routine_scene_definition(|scene| scene.kind == RoutineSceneKind::ResourceNode(kind))
}

fn build_routine_scene_definitions() -> Result<Box<[RoutineSceneDefinition]>, String> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        format!("failed to load gameplay catalogs for harness scene initialization: {error}")
    })?;
    let catalog = catalogs.resource_catalog;
    let construction_catalog = catalogs.construction_catalog;
    let building_kinds = building_kinds()?;

    let mut scenes = vec![
        RoutineSceneDefinition::citizen(LifeState::Alive),
        RoutineSceneDefinition::citizen(LifeState::Dead),
        RoutineSceneDefinition::starter_stash(),
    ];
    for kind in &building_kinds {
        scenes.push(RoutineSceneDefinition::building(
            kind.clone(),
            &construction_catalog,
        )?);
    }
    for kind in building_kinds {
        scenes.push(RoutineSceneDefinition::construction_site(
            kind,
            &construction_catalog,
        )?);
    }
    scenes.extend(
        catalog
            .iter()
            .map(|kind| RoutineSceneDefinition::resource_node(kind, &catalog)),
    );
    Ok(scenes.into_boxed_slice())
}

fn routine_scene_definition(
    mut predicate: impl FnMut(&RoutineSceneDefinition) -> bool,
) -> &'static RoutineSceneDefinition {
    routine_scene_definitions()
        .expect("test harness should load routine scene definitions")
        .find(|scene| predicate(scene))
        .expect("routine harness scene should exist for every generated preview")
}

impl RoutineSceneKind {
    #[cfg(test)]
    fn family(&self) -> RoutineSceneFamily {
        match self {
            Self::Citizen(_) => RoutineSceneFamily::Citizen,
            Self::StarterStash => RoutineSceneFamily::StarterStash,
            Self::Building(_) => RoutineSceneFamily::Building,
            Self::ConstructionSite(_) => RoutineSceneFamily::ConstructionSite,
            Self::ResourceNode(_) => RoutineSceneFamily::ResourceNode,
        }
    }
}

impl RoutineSceneDefinition {
    fn citizen(life_state: LifeState) -> Self {
        match life_state {
            LifeState::Alive => Self {
                id: "citizen_alive".into(),
                label: "Citizen marker".into(),
                description: "Single alive citizen placeholder on a neutral review stage.".into(),
                kind: RoutineSceneKind::Citizen(life_state),
            },
            LifeState::Dead => Self {
                id: "citizen_dead".into(),
                label: "Dead citizen marker".into(),
                description:
                    "Single dead citizen placeholder to review silhouette and death-state material separation."
                        .into(),
                kind: RoutineSceneKind::Citizen(life_state),
            },
        }
    }

    fn starter_stash() -> Self {
        Self {
            id: "starter_stash".into(),
            label: "Starter stash".into(),
            description: "Single starter stash placeholder for lid and clasp readability.".into(),
            kind: RoutineSceneKind::StarterStash,
        }
    }

    fn building(
        kind: BuildingContentId,
        construction_catalog: &ConstructionCatalog,
    ) -> Result<Self, String> {
        let label = construction_catalog
            .definition(&kind)
            .ok_or_else(|| {
                format!("missing construction catalog entry for `{kind}` while building harness scene registry")
            })?
            .label
            .as_ref();
        Ok(Self {
            id: kind.as_str().into(),
            label: format!("{label} building").into_boxed_str(),
            description: format!("Single completed {label} placeholder for visual review.")
                .into_boxed_str(),
            kind: RoutineSceneKind::Building(kind),
        })
    }

    fn construction_site(
        kind: BuildingContentId,
        construction_catalog: &ConstructionCatalog,
    ) -> Result<Self, String> {
        let label = construction_catalog
            .definition(&kind)
            .ok_or_else(|| {
                format!(
                    "missing construction catalog entry for `{kind}` while building harness construction-site registry"
                )
            })?
            .label
            .as_ref();
        Ok(Self {
            id: format!("{}_site", kind.as_str()).into_boxed_str(),
            label: format!("{label} site").into_boxed_str(),
            description: format!(
                "Single {label} construction-site placeholder for staging review."
            )
            .into_boxed_str(),
            kind: RoutineSceneKind::ConstructionSite(kind),
        })
    }

    fn resource_node(kind: ResourceId, catalog: &ResourceCatalog) -> Self {
        Self {
            id: resource_scene_id(kind, catalog).into_boxed_str(),
            label: resource_scene_label(kind, catalog).into_boxed_str(),
            description: format!(
                "Single {} resource node placeholder for visual review.",
                catalog.key(kind).replace('_', " ")
            )
            .into_boxed_str(),
            kind: RoutineSceneKind::ResourceNode(kind),
        }
    }
}

fn resource_scene_id(kind: ResourceId, catalog: &ResourceCatalog) -> String {
    let key = catalog.key(kind);
    if key == "berries" {
        "raw_food_node".to_string()
    } else {
        format!("{key}_node")
    }
}

fn resource_scene_label(kind: ResourceId, catalog: &ResourceCatalog) -> String {
    let key = catalog.key(kind);
    if key == "berries" {
        "Raw food node".to_string()
    } else {
        format!("{} node", key.replace('_', " "))
    }
}

fn building_frame(kind: &BuildingContentId) -> Result<SceneFrame, String> {
    let footprint = load_gameplay_catalogs_from_assets()
        .map_err(|error| format!("failed to load gameplay catalogs for harness building frame: {error}"))?
        .construction_catalog
        .definition(kind)
        .ok_or_else(|| format!("missing construction catalog entry for `{kind}` while framing harness building scene"))?
        .footprint;
    Ok(if footprint.x == 1 && footprint.y == 1 {
        scene_frame(
            HarnessCameraPreset::Turntable,
            Vec2::new(0.5, 0.5),
            1.8,
            5.0,
        )
    } else {
        scene_frame(HarnessCameraPreset::Turntable, Vec2::ZERO, 2.5, 7.0)
    })
}

fn site_frame(kind: &BuildingContentId) -> Result<SceneFrame, String> {
    let footprint = load_gameplay_catalogs_from_assets()
        .map_err(|error| {
            format!("failed to load gameplay catalogs for harness site frame: {error}")
        })?
        .construction_catalog
        .definition(kind)
        .ok_or_else(|| {
            format!(
                "missing construction catalog entry for `{kind}` while framing harness site scene"
            )
        })?
        .footprint;
    Ok(if footprint.x == 1 && footprint.y == 1 {
        scene_frame(
            HarnessCameraPreset::Turntable,
            Vec2::new(0.5, 0.5),
            1.9,
            5.5,
        )
    } else {
        scene_frame(HarnessCameraPreset::Turntable, Vec2::ZERO, 2.5, 7.0)
    })
}

fn resource_frame(_kind: ResourceId) -> SceneFrame {
    // Routine resource nodes are mostly 1x1
    scene_frame(HarnessCameraPreset::Product, Vec2::new(0.5, 0.5), 1.8, 5.2)
}

fn single_starter_stash_scene(scene: HarnessScene) -> Result<HarnessSceneSpec, String> {
    scene_spec(
        scene,
        scene_frame(HarnessCameraPreset::Product, Vec2::new(0.5, 0.5), 2.1, 6.0),
        vec![starter_stash_object(
            "Starter Stash",
            GridPosition::new(0, 0),
        )?],
    )
}

fn single_citizen_scene(
    scene: HarnessScene,
    life_state: LifeState,
    pose_id: CitizenPoseId,
    frame: SceneFrame,
) -> Result<HarnessSceneSpec, String> {
    let label = scene.try_label()?;
    scene_spec(
        scene,
        frame,
        vec![citizen_object(label, Vec2::ZERO, life_state, pose_id)?],
    )
}

fn single_resource_scene(
    scene: HarnessScene,
    resource: ResourceId,
    frame: SceneFrame,
) -> Result<HarnessSceneSpec, String> {
    let remaining = match resource {
        resource if resource == ResourceId::from_authored_key("sticks") => 64,
        resource if resource == ResourceId::from_authored_key("wood_logs") => 28,
        resource if resource == ResourceId::from_authored_key("berries") => 24,
        resource if resource == ResourceId::from_authored_key("stone") => 52,
        _ => 32,
    };
    let label = scene.try_label()?;
    scene_spec(
        scene,
        frame,
        vec![resource_node_object(
            label,
            GridPosition::new(0, 0),
            resource,
            remaining,
        )?],
    )
}

fn single_building_scene(
    scene: HarnessScene,
    kind: BuildingContentId,
    frame: SceneFrame,
) -> Result<HarnessSceneSpec, String> {
    scene_spec(
        scene,
        frame,
        vec![default_building_object(scene.try_label()?, kind)?],
    )
}

fn single_site_scene(
    scene: HarnessScene,
    target: ConstructionTarget,
    blocked: bool,
    frame: SceneFrame,
) -> Result<HarnessSceneSpec, String> {
    scene_spec(
        scene,
        frame,
        vec![default_construction_site_object(
            scene.try_label()?,
            target,
            blocked,
        )?],
    )
}

#[cfg(test)]
mod tests {

    use strum::IntoEnumIterator;

    use super::*;

    #[test]
    fn routine_scene_registry_covers_every_generated_single_scene() {
        let ids = routine_scene_definitions()
            .expect("test harness should load routine scene definitions")
            .map(|scene| scene.id.as_ref())
            .collect::<Vec<_>>();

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
            ]
        );
    }

    #[test]
    fn routine_scene_registry_covers_every_kind_family() {
        let covered_families = routine_scene_definitions()
            .expect("test harness should load routine scene definitions")
            .map(|scene| scene.kind.family())
            .collect::<BTreeSet<_>>();
        let expected_families = RoutineSceneFamily::iter().collect::<BTreeSet<_>>();

        assert_eq!(covered_families, expected_families);
    }
}
