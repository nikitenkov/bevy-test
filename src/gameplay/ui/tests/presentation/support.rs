// Keep the presentation-test harness vocabulary local to the presentation family.
pub use super::super::support::*;

pub fn mesh_quad_color(
    colors: &[[f32; 4]],
    dimensions: UVec2,
    cell_x: i32,
    cell_y: i32,
) -> [f32; 4] {
    let mesh_width = usize::try_from(
        i32::try_from(dimensions.x).unwrap_or_default() + TERRAIN_SURFACE_APRON_CELLS * 2,
    )
    .unwrap_or_default();
    let index = usize::try_from(cell_y + TERRAIN_SURFACE_APRON_CELLS)
        .unwrap_or_default()
        .saturating_mul(mesh_width)
        .saturating_add(usize::try_from(cell_x + TERRAIN_SURFACE_APRON_CELLS).unwrap_or_default())
        .saturating_mul(4);
    colors[index]
}

pub fn mesh_quad_heights(
    positions: &[[f32; 3]],
    dimensions: UVec2,
    cell_x: i32,
    cell_y: i32,
) -> [f32; 4] {
    let mesh_width = usize::try_from(
        i32::try_from(dimensions.x).unwrap_or_default() + TERRAIN_SURFACE_APRON_CELLS * 2,
    )
    .unwrap_or_default();
    let index = usize::try_from(cell_y + TERRAIN_SURFACE_APRON_CELLS)
        .unwrap_or_default()
        .saturating_mul(mesh_width)
        .saturating_add(usize::try_from(cell_x + TERRAIN_SURFACE_APRON_CELLS).unwrap_or_default())
        .saturating_mul(4);
    [
        positions[index][1],
        positions[index + 1][1],
        positions[index + 2][1],
        positions[index + 3][1],
    ]
}

pub fn assert_quad_height_range_eq(heights: [f32; 4], min: f32, max: f32) {
    for height in heights {
        assert!(height >= min - f32::EPSILON);
        assert!(height <= max + f32::EPSILON);
    }
}

pub fn assert_color_eq(actual: [f32; 4], expected: [f32; 4]) {
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert!((actual - expected).abs() < f32::EPSILON);
    }
}

pub fn startup_projection_targets(world: &mut World) -> Vec<(&'static str, Vec3)> {
    let construction_catalog = world
        .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
        .clone();
    let hut: (&str, Vec3) = world
        .query::<(&Building, &GridPosition)>()
        .iter(world)
        .find_map(|(building, position)| {
            (*building.content_id() == building_content_id("hut")).then_some((
                "starter hut",
                vec2_to_world_point(
                    footprint_center(&construction_catalog, building.content_id(), *position),
                    0.55,
                ),
            ))
        })
        .unwrap();
    let campfire = world
        .query_filtered::<(&ConstructionTarget, &GridPosition), With<ConstructionSite>>()
        .iter(world)
        .find_map(|(target, position)| {
            (*target == ConstructionTarget(building_content_id("campfire"))).then_some((
                "campfire foundation",
                vec2_to_world_point(
                    footprint_center(&construction_catalog, &target.0, *position),
                    0.12,
                ),
            ))
        })
        .unwrap();
    let stash = world
        .query_filtered::<&GridPosition, With<StarterStash>>()
        .iter(world)
        .next()
        .map(|position| {
            (
                "starter stash",
                vec2_to_world_point(grid_cell_center(*position), 0.18),
            )
        })
        .unwrap();
    let nearby_resource = {
        let settlement_position = player_settlement_position_in_world(world).unwrap();
        world
            .query_filtered::<&GridPosition, With<ResourceNode>>()
            .iter(world)
            .min_by_key(|position| position.manhattan_distance(settlement_position))
            .map(|position| {
                (
                    "nearby resource",
                    vec2_to_world_point(grid_cell_center(*position), 0.42),
                )
            })
            .unwrap()
    };

    vec![hut, campfire, stash, nearby_resource]
}

pub fn landmark_visual_piece_labels(world: &mut World, parent: Entity) -> Vec<String> {
    let mut query = world.query::<(&LandmarkVisualPiece, &Name)>();
    let mut pieces = query
        .iter(world)
        .filter_map(|(piece, name)| {
            (piece.owner == parent).then_some((piece.slot, name.to_string()))
        })
        .collect::<Vec<_>>();
    pieces.sort_by_key(|(slot, _)| *slot);
    pieces.into_iter().map(|(_, name)| name).collect()
}

pub fn landmark_visual_piece_transforms(
    world: &mut World,
    parent: Entity,
) -> Vec<(String, Transform)> {
    let mut query = world.query::<(Entity, &LandmarkVisualPiece, &Name)>();
    let mut pieces = query
        .iter(world)
        .filter_map(|(entity, piece, name)| {
            (piece.owner == parent).then_some((
                piece.slot,
                name.to_string(),
                entity_world_transform(world, entity),
            ))
        })
        .collect::<Vec<_>>();
    pieces.sort_by_key(|(slot, _, _)| *slot);
    pieces
        .into_iter()
        .map(|(_, name, transform)| (name, transform))
        .collect()
}

pub fn entity_world_transform(world: &World, entity: Entity) -> Transform {
    let mut chain = Vec::new();
    let mut current = Some(entity);

    while let Some(entity) = current {
        let entity_ref = world.entity(entity);
        chain.push(
            entity_ref
                .get::<Transform>()
                .copied()
                .unwrap_or(Transform::IDENTITY),
        );
        current = entity_ref.get::<ChildOf>().map(ChildOf::parent);
    }

    chain
        .into_iter()
        .rev()
        .fold(Transform::IDENTITY, |world_transform, local| {
            world_transform.mul_transform(local)
        })
}

pub fn assert_landmark_visual_piece_labels(world: &mut World, parent: Entity, expected: &[&str]) {
    assert_eq!(
        landmark_visual_piece_labels(world, parent),
        expected
            .iter()
            .map(|label| (*label).to_string())
            .collect::<Vec<_>>()
    );
}

pub fn assert_bootstrapped_landmark_piece_labels(
    world: &mut World,
    hut: Entity,
    stash: Entity,
    campfire_site: Entity,
    nearby_resource: Entity,
    citizen: Entity,
) {
    assert_landmark_visual_piece_labels(
        world,
        hut,
        &[
            "Building Body",
            "Building GroundContact",
            "Building Roof",
            "Building RoofRidge",
            "Building Threshold",
            "Building DoorFrameLeft",
            "Building DoorFrameRight",
            "Building DoorLintel",
            "Building Door",
            "Building Chimney",
        ],
    );
    assert_landmark_visual_piece_labels(
        world,
        stash,
        &[
            "StarterStash Crate",
            "StarterStash GroundContact",
            "StarterStash Lid",
            "StarterStash LidLip",
            "StarterStash FrontBand",
            "StarterStash LeftRunner",
            "StarterStash RightRunner",
            "StarterStash TopBand",
            "StarterStash LeftHandle",
            "StarterStash RightHandle",
            "StarterStash LeftBinding",
            "StarterStash RightBinding",
            "StarterStash ClaspPlate",
            "StarterStash Clasp",
        ],
    );
    assert_landmark_visual_piece_labels(
        world,
        campfire_site,
        &[
            "ConstructionSite Footing",
            "ConstructionSite NorthStone",
            "ConstructionSite SouthStone",
            "ConstructionSite WestStone",
            "ConstructionSite EastStone",
            "ConstructionSite LogNorthEast",
            "ConstructionSite LogSouthWest",
            "ConstructionSite AshBed",
            "ConstructionSite Ember",
        ],
    );
    assert_landmark_visual_piece_labels(
        world,
        nearby_resource,
        &[
            "ResourceNode Scrub",
            "ResourceNode GroundContact",
            "ResourceNode RootClump",
            "ResourceNode BranchNorth",
            "ResourceNode BranchSouth",
            "ResourceNode BranchEast",
            "ResourceNode TwigNorth",
            "ResourceNode TwigSouth",
            "ResourceNode LeafNorth",
            "ResourceNode LeafSouth",
        ],
    );
    assert_eq!(
        landmark_visual_piece_labels(world, citizen),
        expected_citizen_visual_spec(world, citizen)
            .pieces
            .iter()
            .map(|piece| format!("Citizen {}", piece.label))
            .collect::<Vec<_>>()
    );
}

pub fn expected_citizen_visual_spec(
    world: &World,
    citizen: Entity,
) -> crate::gameplay::presentation::placeholder::PlaceholderVisualSpec {
    let life_state = *world.get::<LifeState>(citizen).unwrap();
    let world_position = world
        .get::<PhysicalPosition>(citizen)
        .map(|position| position.0)
        .or_else(|| {
            world
                .get::<GridPosition>(citizen)
                .map(|position| grid_to_vec2(*position))
        })
        .unwrap();
    let configs =
        world.resource::<crate::gameplay::presentation::placeholder::PlaceholderConfigs>();
    let construction_catalog =
        world.resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
    let assets = world.resource::<PlaceholderAssets>().clone();
    let resolver = PlaceholderVisualResolver::new(
        construction_catalog,
        &assets,
        configs,
        world.resource::<crate::gameplay::economy::ResourceCatalog>(),
        world.resource::<crate::gameplay::economy::NodeCatalog>(),
        world.resource::<crate::gameplay::catalog::ResourceNodePresentationRegistry>(),
        world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>(),
    );
    placeholder_visual_spec(
        &CitizenPlaceholderVisualRequest {
            world_position,
            life_state,
            pose_id: world
                .get::<crate::gameplay::presentation::runtime::animation::CitizenAnimationState>(citizen)
                .map(|animation_state| {
                    crate::gameplay::presentation::placeholder::dominant_citizen_pose_id(
                        animation_state.carry_blend,
                        animation_state.work_blend,
                        configs,
                    )
                })
                .or_else(||
                    Some(
                        crate::gameplay::presentation::placeholder::citizen_pose_id(
                            configs,
                            world
                                .get::<crate::gameplay::ai::CurrentIntention>(citizen)
                                .copied()
                                .unwrap_or_default(),
                            world
                                .get::<crate::gameplay::ai::CurrentActivityPlan>(citizen)
                                .and_then(crate::gameplay::ai::CurrentActivityPlan::current),
                            world
                                .get::<Inventory>(citizen)
                                .is_some_and(|inventory| !inventory.is_empty()),
                        )
                    )
                ),
            motion: world
                .get::<crate::gameplay::presentation::runtime::animation::WalkerAnimationState>(citizen)
                .copied()
                .zip(
                    world
                        .get::<crate::gameplay::presentation::runtime::animation::CitizenAnimationState>(citizen)
                        .copied(),
                )
                .map_or_else(
                    crate::gameplay::presentation::placeholder::CitizenVisualMotion::default,
                    |(walker, citizen)| {
                        crate::gameplay::presentation::runtime::animation::citizen_visual_motion_from_animation_states(
                            walker, citizen,
                        )
                    },
                ),
        },
        &resolver,
    )
    .unwrap()
}

pub fn assert_citizen_visual_matches_shared_spec(world: &mut World, citizen: Entity) {
    let expected = expected_citizen_visual_spec(world, citizen);
    let body_mesh = world.entity(citizen).get::<Mesh3d>().unwrap().0.clone();
    let body_transform = *world.entity(citizen).get::<Transform>().unwrap();

    assert_eq!(body_mesh, expected.mesh);
    assert_eq!(body_transform, expected.transform);
    assert_eq!(
        landmark_visual_piece_transforms(world, citizen),
        expected
            .pieces
            .iter()
            .map(|piece| {
                (
                    format!("Citizen {}", piece.label),
                    piece.resolved_transform(expected.transform),
                )
            })
            .collect::<Vec<_>>()
    );
}

pub fn expected_wildlife_visual_spec(
    world: &World,
    wildlife: Entity,
) -> crate::gameplay::presentation::placeholder::PlaceholderVisualSpec {
    let species = *world.get::<WildlifeSpeciesId>(wildlife).unwrap();
    let life_state = *world.get::<LifeState>(wildlife).unwrap();
    let world_position = world
        .get::<PhysicalPosition>(wildlife)
        .map(|position| position.0)
        .or_else(|| {
            world
                .get::<GridPosition>(wildlife)
                .map(|position| grid_to_vec2(*position))
        })
        .unwrap();
    let configs =
        world.resource::<crate::gameplay::presentation::placeholder::PlaceholderConfigs>();
    let construction_catalog =
        world.resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
    let assets = world.resource::<PlaceholderAssets>().clone();
    let resolver = PlaceholderVisualResolver::new(
        construction_catalog,
        &assets,
        configs,
        world.resource::<crate::gameplay::economy::ResourceCatalog>(),
        world.resource::<crate::gameplay::economy::NodeCatalog>(),
        world.resource::<crate::gameplay::catalog::ResourceNodePresentationRegistry>(),
        world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>(),
    );
    placeholder_visual_spec(
        &WildlifePlaceholderVisualRequest {
            world_position,
            species,
            life_state,
            maturity_stage: world
                .get::<crate::gameplay::ai::LivingMaturityStage>(wildlife)
                .copied()
                .unwrap_or(crate::gameplay::ai::LivingMaturityStage::Adult),
            motion: world
                .get::<crate::gameplay::presentation::runtime::animation::WalkerAnimationState>(wildlife)
                .copied()
                .map_or_else(
                    crate::gameplay::presentation::placeholder::WalkerVisualMotion::default,
                    crate::gameplay::presentation::runtime::animation::walker_visual_motion_from_animation_state,
                ),
        },
        &resolver,
    )
    .unwrap()
}

pub fn assert_wildlife_visual_matches_shared_spec(world: &mut World, wildlife: Entity) {
    let expected = expected_wildlife_visual_spec(world, wildlife);
    let body_mesh = world.entity(wildlife).get::<Mesh3d>().unwrap().0.clone();
    let body_transform = *world.entity(wildlife).get::<Transform>().unwrap();

    assert_eq!(body_mesh, expected.mesh);
    assert_eq!(body_transform, expected.transform);
    assert_eq!(
        landmark_visual_piece_transforms(world, wildlife),
        expected
            .pieces
            .iter()
            .map(|piece| {
                (
                    format!("Wildlife {}", piece.label),
                    piece.resolved_transform(expected.transform),
                )
            })
            .collect::<Vec<_>>()
    );
}

pub fn expected_resource_node_visual_spec(
    world: &mut World,
    resource_node: Entity,
) -> crate::gameplay::presentation::placeholder::PlaceholderVisualSpec {
    let kind = *world
        .get::<crate::gameplay::economy::ResourceNodeKind>(resource_node)
        .expect("resource node visuals require a node kind");
    let summary = world
        .get::<crate::gameplay::world::HarvestFacets>(resource_node)
        .and_then(|facets| {
            ResourceNodeVisualSummary::try_from_stocks(
                kind,
                facets.iter().filter_map(|facet| {
                    world
                        .get::<crate::gameplay::economy::ResourceNodeStock>(facet)
                        .copied()
                }),
            )
        })
        .or_else(|| {
            let forest_stage = world
                .get::<crate::gameplay::world::ForestLifecycleStage>(resource_node)
                .copied()?;
            if !matches!(
                forest_stage,
                crate::gameplay::world::ForestLifecycleStage::Stump
                    | crate::gameplay::world::ForestLifecycleStage::Sapling
            ) {
                return None;
            }
            let resource = kind
                .definition(world.resource::<crate::gameplay::economy::NodeCatalog>())
                .primary_fixed_resource()?;
            Some(
                ResourceNodeVisualSummary::single(
                    kind,
                    crate::gameplay::economy::ResourceNodeStock::new(resource, 0),
                )
                .with_forest_stage(forest_stage),
            )
        })
        .expect("resource nodes should resolve a placeholder summary");
    let configs =
        world.resource::<crate::gameplay::presentation::placeholder::PlaceholderConfigs>();
    let construction_catalog =
        world.resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
    let assets = world.resource::<PlaceholderAssets>().clone();
    let resolver = PlaceholderVisualResolver::new(
        construction_catalog,
        &assets,
        configs,
        world.resource::<crate::gameplay::economy::ResourceCatalog>(),
        world.resource::<crate::gameplay::economy::NodeCatalog>(),
        world.resource::<crate::gameplay::catalog::ResourceNodePresentationRegistry>(),
        world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>(),
    );
    placeholder_visual_spec(
        &ResourceNodePlaceholderVisualRequest {
            position: *world.get::<GridPosition>(resource_node).unwrap(),
            summary,
        },
        &resolver,
    )
    .unwrap()
}

pub fn assert_resource_node_visual_matches_shared_spec(world: &mut World, resource_node: Entity) {
    let expected = expected_resource_node_visual_spec(world, resource_node);
    let persistent_pieces = expected
        .pieces
        .iter()
        .filter(|piece| piece.label != "Marker")
        .collect::<Vec<_>>();
    let transform = *world.entity(resource_node).get::<Transform>().unwrap();

    assert_eq!(transform, expected.transform);
    assert_eq!(
        landmark_visual_piece_labels(world, resource_node),
        std::iter::once(format!("ResourceNode {}", expected.root_label))
            .chain(
                persistent_pieces
                    .iter()
                    .map(|piece| format!("ResourceNode {}", piece.label))
            )
            .collect::<Vec<_>>()
    );
    assert_eq!(
        landmark_visual_piece_transforms(world, resource_node),
        std::iter::once((
            format!("ResourceNode {}", expected.root_label),
            expected.transform,
        ))
        .chain(persistent_pieces.iter().map(|piece| {
            (
                format!("ResourceNode {}", piece.label),
                piece.resolved_transform(expected.transform),
            )
        }))
        .collect::<Vec<_>>()
    );
}

pub struct VisualGameplayFixture {
    app: App,
}

impl VisualGameplayFixture {
    pub fn new() -> Self {
        Self {
            app: bootstrapped_visual_gameplay_app(),
        }
    }

    pub fn with_authored_start(scenario_id: &str) -> Self {
        Self {
            app: bootstrapped_visual_gameplay_app_with_authored_start(scenario_id),
        }
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub fn run_update_step(&mut self) -> &mut Self {
        run_update_step_with_runtime_invariants(&mut self.app);
        self
    }

    pub fn sync_presentation(&mut self) -> &mut Self {
        crate::gameplay::presentation::runtime::run_all_presentation_sync(self.app.world_mut());
        self
    }

    pub fn first_citizen(&mut self) -> Entity {
        let world = self.app.world_mut();
        world
            .query_filtered::<Entity, With<Citizen>>()
            .iter(world)
            .next()
            .expect("bootstrapped visual gameplay should include a citizen")
    }

    pub fn starter_hut(&mut self) -> Entity {
        let world = self.app.world_mut();
        world
            .query::<(Entity, &Building)>()
            .iter(world)
            .find_map(|(entity, building)| {
                (*building.content_id() == building_content_id("hut")).then_some(entity)
            })
            .expect("bootstrapped visual gameplay should include a hut")
    }

    pub fn starter_stash(&mut self) -> Entity {
        let world = self.app.world_mut();
        world
            .query_filtered::<Entity, With<StarterStash>>()
            .single(world)
            .expect("bootstrapped visual gameplay should include a starter stash")
    }

    pub fn campfire_site(&mut self) -> Entity {
        let world = self.app.world_mut();
        world
            .query_filtered::<(Entity, &ConstructionTarget), With<ConstructionSite>>()
            .iter(world)
            .find_map(|(entity, target)| {
                (*target == ConstructionTarget(building_content_id("campfire"))).then_some(entity)
            })
            .expect("bootstrapped visual gameplay should include a campfire site")
    }

    pub fn nearest_opening_resource(&mut self) -> Entity {
        let world = self.app.world_mut();
        let settlement_position =
            player_settlement_position_in_world(world).expect("player settlement should exist");
        world
            .query_filtered::<(Entity, &GridPosition), With<ResourceNode>>()
            .iter(world)
            .min_by_key(|(_entity, position)| position.manhattan_distance(settlement_position))
            .map(|(entity, _position)| entity)
            .expect("bootstrapped visual gameplay should include a nearby resource node")
    }

    pub fn wildlife_of_species(&mut self, species_id: WildlifeSpeciesId) -> Entity {
        let world = self.app.world_mut();
        world
            .query_filtered::<(Entity, &WildlifeSpeciesId), With<Wildlife>>()
            .iter(world)
            .find_map(|(entity, species)| (*species == species_id).then_some(entity))
            .expect("bootstrapped visual gameplay should include requested wildlife species")
    }
}

fn initialize_bootstrapped_visual_gameplay_app(app: &mut App) {
    enable_strict_ecs_error_handler(app);
    app.world_mut().insert_resource(Assets::<Mesh>::default());
    app.world_mut()
        .insert_resource(Assets::<StandardMaterial>::default());
    let placeholder_configs = {
        let construction_catalog = app.world().resource::<ConstructionCatalog>();
        crate::gameplay::presentation::placeholder::PlaceholderConfigs::load_from_assets(
            construction_catalog,
        )
        .expect("bootstrapped visual app should load validated placeholder configs")
    };
    app.world_mut().insert_resource(placeholder_configs);
    {
        let mut system_state = bevy::ecs::system::SystemState::<(
            Commands,
            Res<crate::gameplay::presentation::placeholder::PlaceholderConfigs>,
            Option<Res<PlaceholderAssets>>,
        )>::new(app.world_mut());
        let (commands, configs, assets) = system_state.get_mut(app.world_mut());
        crate::gameplay::presentation::placeholder::initialize_placeholder_assets(
            commands,
            None,
            None,
            None,
            Some(configs),
            assets,
        );
        system_state.apply(app.world_mut());
    }
    crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(app.world_mut());
    let frame = crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world(
        app.world_mut(),
    );
    app.world_mut().insert_resource(frame);
    // The first update lets scenario/bootstrap systems populate the world-facing read model;
    // the second lets presentation consume the refreshed frame resources.
    run_update_step_with_runtime_invariants(app);
    run_update_step_with_runtime_invariants(app);
}

pub fn bootstrapped_visual_gameplay_app() -> App {
    let mut app = bootstrapped_gameplay_app();
    initialize_bootstrapped_visual_gameplay_app(&mut app);
    app
}

pub fn bootstrapped_visual_gameplay_app_with_authored_start(scenario_id: &str) -> App {
    let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_id);
    initialize_bootstrapped_visual_gameplay_app(&mut app);
    app
}

pub fn top_bar_center(world: &mut World) -> Vec2 {
    let theme = authored_ui_theme(world);
    let camera_tuning = default_ui_camera_tuning();
    test_geometry(
        &theme,
        &camera_tuning,
        primary_window_size(world),
        None,
        None,
        None,
    )
    .top_bar
    .center()
}

pub fn management_launcher_center(world: &mut World) -> Vec2 {
    let theme = authored_ui_theme(world);
    let camera_tuning = default_ui_camera_tuning();
    test_geometry(
        &theme,
        &camera_tuning,
        primary_window_size(world),
        None,
        None,
        None,
    )
    .management_launcher
    .center()
}

pub fn inspection_panel_center(world: &mut World, chrome: InspectionPanelChrome) -> Vec2 {
    let theme = authored_ui_theme(world);
    let camera_tuning = default_ui_camera_tuning();
    test_geometry(
        &theme,
        &camera_tuning,
        primary_window_size(world),
        Some(chrome),
        None,
        None,
    )
    .inspection_panel
    .center()
}

pub fn point_left_of_bounds(bounds: HudBounds, offset: f32, y_fraction: f32) -> Vec2 {
    Vec2::new(
        bounds.min.x - offset,
        bounds.point(Vec2::new(0.0, y_fraction)).y,
    )
}

pub fn point_below_bounds(bounds: HudBounds, offset: f32, x_fraction: f32) -> Vec2 {
    Vec2::new(
        bounds.point(Vec2::new(x_fraction, 1.0)).x,
        bounds.max.y + offset,
    )
}

pub fn world_point_to_window_position(world: &mut World, point: Vec3) -> Option<Vec2> {
    let theme = authored_ui_theme(world);
    let window_size = primary_window_size(world);
    let viewport_size = play_viewport_logical_size(window_size, &theme);
    let camera_entity = world
        .query_filtered::<Entity, With<WorldCamera>>()
        .single(world)
        .ok()?;
    let mut camera = world.get::<Camera>(camera_entity)?.clone();
    let mut projection = world.get::<Projection>(camera_entity)?.clone();
    let camera_transform = GlobalTransform::from(*world.get::<Transform>(camera_entity)?);

    camera.viewport = Some(Viewport {
        physical_position: UVec2::ZERO,
        physical_size: viewport_size.as_uvec2(),
        ..default()
    });
    camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
        physical_size: viewport_size.as_uvec2(),
        scale_factor: 1.0,
    });
    projection.update(viewport_size.x, viewport_size.y);
    camera.computed.clip_from_view = projection.get_clip_from_view();

    camera
        .world_to_viewport(&camera_transform, point)
        .ok()
        .map(viewport_position_to_window)
}

pub fn startup_projected_positions(world: &mut World) -> Vec<(&'static str, Vec2)> {
    let theme = authored_ui_theme(world);
    let points = startup_projection_targets(world);
    points
        .into_iter()
        .filter_map(|(label, point)| {
            world_point_to_window_position(world, point)
                .map(|position| (label, position - play_viewport_logical_origin(&theme)))
        })
        .collect()
}

pub fn viewport_position_to_window(position: Vec2) -> Vec2 {
    play_viewport_logical_origin(&default_ui_theme()) + position
}

pub fn startup_window_projected_positions(world: &mut World) -> Vec<(&'static str, Vec2)> {
    startup_projected_positions(world)
        .into_iter()
        .map(|(label, position)| (label, viewport_position_to_window(position)))
        .collect()
}

pub fn startup_window_position(world: &mut World, label: &'static str) -> Vec2 {
    startup_window_projected_positions(world)
        .into_iter()
        .find_map(|(candidate, position)| (candidate == label).then_some(position))
        .unwrap()
}

pub fn find_buildable_window_position(
    world: &mut World,
    building: crate::gameplay::construction::prelude::BuildingContentId,
) -> Vec2 {
    ensure_player_building_unlocked(world, &building);
    let construction_catalog = world
        .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
        .clone();
    let (dimensions, cell_size) = {
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap();
        (navigation.dimensions(), navigation.cell_size())
    };
    let chrome = inspection_panel_chrome(world.resource::<UiState>().selected_entity);
    let management_panel = world.resource::<ManagementPanelState>().clone();
    let management_panels = authored_management_panel_registry(world);
    let theme = authored_ui_theme(world);
    let window_size = primary_window_size(world);
    let mut window = Window::default();
    window.resolution.set(window_size.x, window_size.y);

    let is_in_bounds = |anchor: GridPosition| {
        anchor.0.x >= 0
            && anchor.0.y >= 0
            && u32::try_from(anchor.0.x).is_ok_and(|x| x < dimensions.x)
            && u32::try_from(anchor.0.y).is_ok_and(|y| y < dimensions.y)
    };
    let try_anchor = |world: &mut World, anchor: GridPosition| {
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap();
        if validate_building_placement(
            navigation,
            building_footprint(&construction_catalog, &building, anchor, cell_size),
        )
        .is_err()
        {
            return None;
        }

        let cursor_position = world_point_to_window_position(
            world,
            vec2_to_world_point(
                footprint_center(&construction_catalog, building.clone(), anchor),
                0.25,
            ),
        )?;
        if cursor_over_ui_chrome(
            &window,
            cursor_position,
            chrome,
            &management_panel,
            &management_panels,
            &theme,
        ) {
            return None;
        }

        set_primary_window_cursor_position(world, cursor_position);
        prepare_world_camera_for_cursor_rays(world);
        world
            .run_system_once(crate::gameplay::ui::camera::update_build_preview_state)
            .unwrap();
        world
            .resource::<UiState>()
            .build_preview_hover
            .is_valid_anchor()
            .then_some(cursor_position)
    };

    let nearby_candidate = player_settlement_position_in_world(world).and_then(|origin| {
        const SEARCH_RADIUS: i32 = 8;

        std::iter::once(origin)
            .chain((1..=SEARCH_RADIUS).flat_map(|radius| {
                (-radius..=radius).flat_map(move |dy| {
                    (-radius..=radius).filter_map(move |dx| {
                        (dx.abs() == radius || dy.abs() == radius)
                            .then_some(GridPosition(origin.0 + IVec2::new(dx, dy)))
                    })
                })
            }))
            .filter(|anchor| is_in_bounds(*anchor))
            .find_map(|anchor| try_anchor(world, anchor))
    });

    nearby_candidate.unwrap_or_else(|| {
        (0..dimensions.y)
            .flat_map(|y| {
                (0..dimensions.x).map(move |x| {
                    GridPosition::new(i32::try_from(x).unwrap(), i32::try_from(y).unwrap())
                })
            })
            .find_map(|anchor| try_anchor(world, anchor))
            .expect("expected a projected buildable position in the world viewport")
    })
}

pub fn vec2_to_world_point(position: Vec2, height: f32) -> Vec3 {
    Vec3::new(position.x, height, position.y)
}
