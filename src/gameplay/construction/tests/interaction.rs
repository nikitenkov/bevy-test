use bevy::ecs::system::{RunSystemOnce, SystemState};

use super::super::interaction::process_place_building_requests;
use super::super::placement::{
    BuildingPlacementPolicyError, BuildingPlacementValidationError, PlacementFailureReason,
    RuntimeBuildingPlacement, RuntimeBuildingPlacementError, build_runtime_building_placement_plan,
    prepare_regular_runtime_building_placement,
};
use super::*;

#[test]
fn placement_preview_queries_report_valid_and_blocked_anchors() {
    let valid_anchor = GridPosition::new(1, 1);
    let blocked_anchor = GridPosition::new(4, 3);
    let campfire_id = BuildingContentId::from("campfire");
    let construction_catalog = test_construction_catalog();
    let mut navigation = NavigationGridBuilder::new(UVec2::new(12, 12), 1).build();
    let blocked_footprint = navigation.rasterize_footprint(building_footprint(
        &construction_catalog,
        &campfire_id,
        blocked_anchor,
        navigation.cell_size(),
    ));
    navigation.apply_dynamic_footprint(&blocked_footprint, DynamicBlocker::ConstructionSite);
    let valid_world_point = navigation.cell_center(valid_anchor);
    let blocked_world_point = navigation.cell_center(blocked_anchor);
    let planning_navigation = navigation.clone();
    let mut unlocks = SettlementUnlockState::default();
    unlocks.unlock(
        construction_catalog
            .definition(&campfire_id)
            .and_then(|definition| definition.unlock.clone())
            .unwrap(),
    );

    let mut world = World::new();
    world.insert_resource(test_construction_catalog());
    world.spawn((WorldMap, navigation));
    let settlement = world.spawn(unlocks).id();

    let mut system_state = SystemState::<BuildingPlacementPreviewQueries>::new(&mut world);
    let queries = system_state.get(&world);

    let valid_anchor_preview =
        queries.preview_at_anchor(settlement, campfire_id.clone(), valid_anchor);
    let valid_preview =
        queries.preview_at_world_point(settlement, campfire_id.clone(), valid_world_point);
    let blocked_preview =
        queries.preview_at_world_point(settlement, campfire_id.clone(), blocked_world_point);
    let settlement_unlocks = world.get::<SettlementUnlockState>(settlement).unwrap();
    let valid_placement = prepare_regular_runtime_building_placement(
        &test_construction_catalog(),
        settlement_unlocks,
        &planning_navigation,
        RuntimeBuildingPlacement {
            settlement,
            building: campfire_id.clone(),
            anchor: valid_anchor,
        },
    )
    .unwrap();
    let valid_plan =
        build_runtime_building_placement_plan(&planning_navigation, valid_placement, &[]);

    assert!(matches!(
        valid_preview,
        BuildingPlacementPreview::Anchored {
            anchor,
            validation: Ok(_),
        } if anchor == valid_anchor
    ));
    assert!(matches!(
        blocked_preview,
        BuildingPlacementPreview::Anchored {
            anchor,
            validation: Err(_),
        } if anchor == blocked_anchor
    ));
    assert_eq!(
        valid_anchor_preview,
        BuildingPlacementPreview::Anchored {
            anchor: valid_anchor,
            validation: Ok(valid_plan.placement),
        }
    );
}

#[test]
fn placement_preview_queries_reject_locked_and_unknown_buildings() {
    let anchor = GridPosition::new(1, 1);
    let campfire_id = BuildingContentId::from("campfire");
    let mut world = World::new();
    world.insert_resource(test_construction_catalog());
    world.spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(12, 12), 1).build(),
    ));
    let settlement = world.spawn(SettlementUnlockState::default()).id();

    let mut system_state = SystemState::<BuildingPlacementPreviewQueries>::new(&mut world);
    let queries = system_state.get(&world);

    assert_eq!(
        queries.preview_at_anchor(settlement, campfire_id.clone(), anchor),
        BuildingPlacementPreview::Anchored {
            anchor,
            validation: Err(BuildingPlacementValidationError::Policy(
                BuildingPlacementPolicyError::LockedForSettlement,
            )),
        }
    );
    assert_eq!(
        queries.preview_at_anchor(
            settlement,
            BuildingContentId::from("bogus_building"),
            anchor
        ),
        BuildingPlacementPreview::Anchored {
            anchor,
            validation: Err(BuildingPlacementValidationError::Content(
                ConstructionContentError::UnknownBuilding {
                    content_id: BuildingContentId::from("bogus_building"),
                },
            )),
        }
    );
}

#[test]
fn place_building_requests_emit_queued_site_messages() {
    let anchor = GridPosition::new(5, 4);
    let campfire_id = BuildingContentId::from("campfire");
    let construction_catalog = test_construction_catalog();
    let mut unlocks = SettlementUnlockState::default();
    unlocks.unlock(
        construction_catalog
            .definition(&campfire_id)
            .and_then(|definition| definition.unlock.clone())
            .unwrap(),
    );
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<PlaceBuildingRequest>()
        .add_message::<BuildingPlacementOutcome>();
    app.world_mut().insert_resource(construction_catalog);
    app.world_mut().spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(12, 12), 1).build(),
    ));
    let settlement = app
        .world_mut()
        .spawn((SettlementBuildQueue::default(), unlocks))
        .id();
    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building: campfire_id.clone(),
        anchor,
    });

    app.world_mut()
        .run_system_once(process_place_building_requests)
        .unwrap();

    let outcomes = drain_messages::<BuildingPlacementOutcome>(&mut app);
    assert_eq!(outcomes.len(), 1);

    let site = match &outcomes[0] {
        BuildingPlacementOutcome::Queued { request, site } => {
            assert_eq!(
                request,
                &PlaceBuildingRequest {
                    settlement,
                    building: campfire_id.clone(),
                    anchor,
                }
            );
            *site
        }
        BuildingPlacementOutcome::Rejected { error, .. } => {
            panic!("expected queued placement, got {error:?}");
        }
    };
    let world = app.world_mut();
    assert_eq!(world.get::<GridPosition>(site), Some(&anchor));
    assert_eq!(
        world.get::<ConstructionTarget>(site),
        Some(&ConstructionTarget(campfire_id))
    );

    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(anchor),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
}

#[test]
fn rejected_place_building_requests_emit_explicit_outcomes() {
    let anchor = GridPosition::new(5, 4);
    let campfire_id = BuildingContentId::from("campfire");
    let construction_catalog = test_construction_catalog();
    let mut navigation = NavigationGridBuilder::new(UVec2::new(12, 12), 1).build();
    let blocked_footprint = navigation.rasterize_footprint(building_footprint(
        &construction_catalog,
        &campfire_id,
        anchor,
        navigation.cell_size(),
    ));
    navigation.apply_dynamic_footprint(&blocked_footprint, DynamicBlocker::ConstructionSite);
    let mut unlocks = SettlementUnlockState::default();
    unlocks.unlock(
        construction_catalog
            .definition(&campfire_id)
            .and_then(|definition| definition.unlock.clone())
            .unwrap(),
    );

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<PlaceBuildingRequest>()
        .add_message::<BuildingPlacementOutcome>();
    app.world_mut().insert_resource(construction_catalog);
    app.world_mut().spawn((WorldMap, navigation));
    let settlement = app
        .world_mut()
        .spawn((SettlementBuildQueue::default(), unlocks))
        .id();
    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building: campfire_id.clone(),
        anchor,
    });

    app.world_mut()
        .run_system_once(process_place_building_requests)
        .unwrap();

    let outcomes = drain_messages::<BuildingPlacementOutcome>(&mut app);
    assert_eq!(
        outcomes,
        vec![BuildingPlacementOutcome::Rejected {
            request: PlaceBuildingRequest {
                settlement,
                building: campfire_id,
                anchor,
            },
            error: RuntimeBuildingPlacementError::InvalidPlacement(
                BuildingPlacementValidationError::Geometry(
                    PlacementFailureReason::BlockedByConstructionSite,
                ),
            ),
        }]
    );
}

#[test]
fn locked_and_unknown_place_building_requests_emit_rejected_outcomes() {
    let anchor = GridPosition::new(5, 4);
    let campfire_id = BuildingContentId::from("campfire");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<PlaceBuildingRequest>()
        .add_message::<BuildingPlacementOutcome>();
    app.world_mut().insert_resource(test_construction_catalog());
    app.world_mut().spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(12, 12), 1).build(),
    ));
    let settlement = app
        .world_mut()
        .spawn((
            SettlementBuildQueue::default(),
            SettlementUnlockState::default(),
        ))
        .id();
    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building: campfire_id.clone(),
        anchor,
    });
    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building: BuildingContentId::from("bogus_building"),
        anchor,
    });

    app.world_mut()
        .run_system_once(process_place_building_requests)
        .unwrap();

    let outcomes = drain_messages::<BuildingPlacementOutcome>(&mut app);
    assert_eq!(
        outcomes,
        vec![
            BuildingPlacementOutcome::Rejected {
                request: PlaceBuildingRequest {
                    settlement,
                    building: campfire_id,
                    anchor,
                },
                error: RuntimeBuildingPlacementError::InvalidPlacement(
                    BuildingPlacementValidationError::Policy(
                        BuildingPlacementPolicyError::LockedForSettlement,
                    ),
                ),
            },
            BuildingPlacementOutcome::Rejected {
                request: PlaceBuildingRequest {
                    settlement,
                    building: BuildingContentId::from("bogus_building"),
                    anchor,
                },
                error: RuntimeBuildingPlacementError::InvalidPlacement(
                    BuildingPlacementValidationError::Content(
                        ConstructionContentError::UnknownBuilding {
                            content_id: BuildingContentId::from("bogus_building"),
                        },
                    ),
                ),
            },
        ]
    );
}
