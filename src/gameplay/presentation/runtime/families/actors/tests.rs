use bevy::ecs::system::RunSystemOnce;

use super::super::testing::{citizen_visual_spec_from_world, wildlife_visual_spec_from_world};
use super::*;
use crate::gameplay::ai::LifeState;
use crate::gameplay::presentation::placeholder::{
    CitizenPoseId, CitizenVisualMotion, PlaceholderConfigs, citizen_root_transform,
    placeholder_test_world, wildlife_visual_transform,
};
use crate::gameplay::world::{ExplorationPresentationMode, WorldExplorationState};
use crate::prelude::{WildlifeSpeciesId, wildlife_visual_families};

#[test]
fn citizen_visual_spec_defaults_to_idle_presentation_without_optional_state() {
    let mut world = placeholder_test_world(false);
    let citizen = world
        .spawn((PhysicalPosition(Vec2::new(4.5, 6.5)), LifeState::Alive))
        .id();

    let spec = citizen_visual_spec_from_world(&mut world, citizen).expect("citizen spec");

    assert_eq!(
        spec.transform,
        citizen_root_transform(
            Vec2::new(4.5, 6.5),
            LifeState::Alive,
            Some(&CitizenPoseId::from("idle")),
            CitizenVisualMotion::default(),
            world.resource::<PlaceholderConfigs>(),
        )
    );
}

#[test]
fn citizen_visual_spec_is_suppressed_when_entity_is_inside_a_building() {
    let mut world = placeholder_test_world(false);
    let building = world.spawn_empty().id();
    let citizen = world
        .spawn((
            PhysicalPosition(Vec2::new(4.5, 6.5)),
            LifeState::Alive,
            InsideBuilding(building),
        ))
        .id();

    let spec = citizen_visual_spec_from_world(&mut world, citizen);

    assert!(spec.is_none());
}

#[test]
fn wildlife_visual_spec_uses_species_life_state_and_default_motion() {
    let mut world = placeholder_test_world(false);
    let wildlife = world
        .spawn((
            PhysicalPosition(Vec2::new(7.5, 2.5)),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Dead,
        ))
        .id();

    let spec = wildlife_visual_spec_from_world(&mut world, wildlife).expect("wildlife spec");
    let profile = world
        .resource::<PlaceholderConfigs>()
        .wildlife_presentation_profile(wildlife_visual_families::WILD_PIG)
        .unwrap();

    assert_eq!(
        spec.transform,
        wildlife_visual_transform(
            Vec2::new(7.5, 2.5),
            profile,
            LifeState::Dead,
            WalkerVisualMotion::default(),
        )
    );
}

#[test]
fn wildlife_visual_family_sync_reads_pick_volume_from_authored_profile() {
    let mut world = placeholder_test_world(false);
    let wildlife = world
        .spawn((
            Wildlife,
            PhysicalPosition(Vec2::new(7.5, 2.5)),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Alive,
        ))
        .id();

    world
        .run_system_once(sync_wildlife_visuals)
        .expect("sync_wildlife_visuals");

    let profile = world
        .resource::<PlaceholderConfigs>()
        .wildlife_presentation_profile(wildlife_visual_families::WILD_PIG)
        .unwrap();

    assert_eq!(
        world.get::<PickVolumeTarget>(wildlife),
        Some(&PickVolumeTarget {
            elevation: profile.pick_volume_elevation,
            padding: profile.pick_volume_padding,
            priority: WILDLIFE_VISUAL_FAMILY.definition.runtime.selection_priority,
        })
    );
}

#[test]
fn wildlife_visual_spec_hides_unseen_entities_in_normal_mode() {
    let mut world = placeholder_test_world(false);
    let wildlife = world
        .spawn((
            Wildlife,
            GridPosition::new(7, 2),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Alive,
        ))
        .id();
    let mut exploration = WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(12, 12));
    world.insert_resource(exploration);
    world.insert_resource(ExplorationPresentationMode::Normal);
    let initial_visible_revision = world.resource::<WorldExplorationState>().visible_revision();

    let spec = wildlife_visual_spec_from_world(&mut world, wildlife);

    assert!(spec.is_none());
    assert_eq!(
        world.resource::<WorldExplorationState>().visible_revision(),
        initial_visible_revision
    );
}

#[test]
fn wildlife_visual_spec_keeps_visible_entities_in_normal_mode() {
    let mut world = placeholder_test_world(false);
    let wildlife = world
        .spawn((
            Wildlife,
            GridPosition::new(7, 2),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Alive,
        ))
        .id();
    let mut exploration = WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(12, 12));
    exploration.set_cell_visible(GridPosition::new(7, 2));
    world.insert_resource(exploration);
    world.insert_resource(ExplorationPresentationMode::Normal);

    let spec = wildlife_visual_spec_from_world(&mut world, wildlife);

    assert!(spec.is_some());
}

#[test]
fn wildlife_visual_spec_ghosts_unseen_entities_in_debug_full_vision() {
    let mut world = placeholder_test_world(false);
    let wildlife = world
        .spawn((
            Wildlife,
            GridPosition::new(7, 2),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Alive,
        ))
        .id();
    let mut exploration = WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(12, 12));
    world.insert_resource(exploration);
    world.insert_resource(ExplorationPresentationMode::DebugFullVision);
    let ghost_material = world
        .resource::<PlaceholderAssets>()
        .debug_ghost_material
        .clone();

    let spec = wildlife_visual_spec_from_world(&mut world, wildlife)
        .expect("debug full vision should keep unseen wildlife as ghosted visuals");

    assert_eq!(spec.material, ghost_material);
    assert!(
        spec.pieces
            .iter()
            .all(|piece| piece.material == ghost_material)
    );
}

#[test]
fn wildlife_visual_spec_stays_suppressed_for_inside_building_entities_in_debug_mode() {
    let mut world = placeholder_test_world(false);
    let building = world.spawn_empty().id();
    let wildlife = world
        .spawn((
            GridPosition::new(7, 2),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Alive,
            InsideBuilding(building),
        ))
        .id();
    let mut exploration = WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(12, 12));
    world.insert_resource(exploration);
    world.insert_resource(ExplorationPresentationMode::DebugFullVision);

    let spec = wildlife_visual_spec_from_world(&mut world, wildlife);

    assert!(spec.is_none());
}
