use super::*;
use crate::gameplay::presentation::placeholder::{
    PlaceholderConfigs, initialize_placeholder_assets,
};
use crate::gameplay::presentation::runtime::invalidation::{
    PresentationRemovalDirty, register_presentation_invalidation_observers_for_test,
};
use crate::prelude::{assert_cleanup_ownership_invariants, enable_strict_ecs_error_handler};

pub fn setup_selection_test_resources(world: &mut World) {
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    world.insert_resource(Assets::<Mesh>::default());
    world.insert_resource(Assets::<StandardMaterial>::default());
    world.insert_resource(UiState::default());
    world.insert_resource(PresentationDirty::default());
    world.insert_resource(PresentationRemovalDirty::default());
    world.insert_resource(SelectionPresentationState::default());
    world.insert_resource(
        crate::gameplay::presentation::runtime::dirty::SelectionExplorationPresentationTracker::default(),
    );
    world.insert_resource(State::new(BuildPlacementState::Inactive));
    world.insert_resource(State::new(FieldDesignationState::Inactive));
    world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::Normal);
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(8, 8));
    exploration.set_cell_discovered(GridPosition::new(1, 1));
    world.insert_resource(exploration);
    let placeholder_configs = {
        let construction_catalog =
            world.resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
        PlaceholderConfigs::load_from_assets(construction_catalog)
            .expect("selection tests should load validated placeholder configs")
    };
    world.insert_resource(placeholder_configs);
    register_presentation_invalidation_observers_for_test(world);

    let mut system_state = SystemState::<(
        Commands,
        ResMut<Assets<Mesh>>,
        ResMut<Assets<StandardMaterial>>,
        Res<PlaceholderConfigs>,
        Option<Res<PlaceholderAssets>>,
    )>::new(world);
    {
        let (commands, meshes, materials, configs, existing) = system_state.get_mut(world);
        initialize_placeholder_assets(
            commands,
            Some(meshes),
            Some(materials),
            None,
            Some(configs),
            existing,
        );
    }
    system_state.apply(world);
}

pub fn selection_test_world() -> World {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());
    setup_selection_test_resources(&mut world);

    world
}

pub fn selection_test_app() -> App {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    enable_strict_ecs_error_handler(&mut app);
    setup_selection_test_resources(app.world_mut());
    app.add_systems(Update, sync_selection_pick_volumes);

    app
}

pub fn selection_dirty_test_app() -> App {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    setup_selection_test_resources(app.world_mut());
    app.add_systems(
        Update,
        (
            ensure_helper_visuals,
            refresh_selection_presentation_dirty,
            sync_selection_pick_volumes.run_if(should_sync_selection_pick_volumes),
            sync_selection_marker.run_if(should_sync_selection_marker),
        )
            .chain(),
    );

    app
}

pub fn run_selection_cleanup_step(app: &mut App) {
    app.update();
    assert_cleanup_ownership_invariants(app.world_mut());
}

pub fn selection_marker_entity(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<SelectionMarker>>()
        .single(world)
        .unwrap()
}

pub fn build_preview_entity(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<BuildPreviewMarker>>()
        .single(world)
        .unwrap()
}
