use super::*;
use crate::gameplay::economy::test_support::{
    berry_bush as test_berry_bush, install_mixed_yield_forest_tree_test_catalog,
    test_harvest_access_requirement, test_node_presentation_family,
};

fn mixed_yield_forest_tree_facets() -> [crate::gameplay::world::HarvestFacetSeed; 2] {
    [
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("apples"), 6),
            access: test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(ResourceNodeRenewal::new(
                6,
                2,
                crate::gameplay::world::GameTimeDuration::from_hours(48),
            )),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                6,
                2,
                crate::gameplay::world::GameTimeDuration::from_hours(48),
            )),
            seasonal_profile: Some(test_berry_bush()),
            seasonal_state: Some(crate::gameplay::economy::SeasonalNodeState::new(
                crate::gameplay::economy::SeasonalNodeStatus::Reduced,
                Some(Season::Spring),
            )),
            annual_restock: None,
            harvest_work: Some(HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(
                1.125,
            ))),
        },
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 4),
            access: test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(ResourceNodeRenewal::new(
                4,
                1,
                crate::gameplay::world::GameTimeDuration::from_hours(96),
            )),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                4,
                1,
                crate::gameplay::world::GameTimeDuration::from_hours(96),
            )),
            seasonal_profile: Some(crate::gameplay::economy::test_support::timber_tree_recovery()),
            seasonal_state: Some(crate::gameplay::economy::SeasonalNodeState::new(
                crate::gameplay::economy::SeasonalNodeStatus::Reduced,
                Some(Season::Spring),
            )),
            annual_restock: None,
            harvest_work: None,
        },
    ]
}

#[test]
fn resource_node_inspection_reports_kind_and_regrow_status() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let node = world
        .query::<(Entity, &ResourceNodeKind)>()
        .iter(world)
        .find_map(|(entity, kind)| (*kind == node_kinds::BERRY_BUSH).then_some(entity))
        .unwrap();

    let facet =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resolver.harvest_source_primary_facet_entity(node)
        })
        .expect("bootstrapped berry bush should have a primary facet");
    world
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("berries"), 0));

    let view = with_inspection_projection_queries(world, |queries| {
        collect_resource_node_inspection_view(queries, node)
    });
    assert_eq!(view.kind, node_kinds::BERRY_BUSH);
    assert_eq!(
        view.facets[0].harvest_status,
        ResourceNodeHarvestStatusView::Blocked(
            crate::gameplay::world::ResourceNodeBlocker::Regrowing,
        )
    );
    assert_eq!(view.facets[0].regrow_amount, Some(2));
    // Berry bush regrow interval is 48 hours = 2 days
    assert_eq!(
        view.facets[0].regrow_interval_display,
        Some("2 days".to_string())
    );
    assert!(view.facets[0].next_regrow_display.is_some());

    let (title, body) = build_resource_node_inspection(world, node);
    assert!(title.contains("Berry Bush"));
    assert!(body.contains("Kind: Berry Bush"));
    assert!(body.contains("Status: regrowing"));
    assert!(body.contains("Seasonality: reduced"));
    assert!(body.contains("Next Regrow:"));
}

#[test]
fn resource_node_inspection_reports_occupied_status() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(4, 4));
    for (name, position) in [
        ("Aster", GridPosition::new(0, 1)),
        ("Bryn", GridPosition::new(1, 0)),
        ("Cora", GridPosition::new(1, 1)),
    ] {
        fixture.citizen(name, position);
    }
    let node = fixture.stick_scrub(GridPosition::new(0, 0), 8);

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_resource_node_inspection_view(queries, node)
    });
    assert_eq!(view.kind, node_kinds::STICK_SCRUB);
    assert_eq!(
        view.facets[0].harvest_status,
        ResourceNodeHarvestStatusView::Blocked(
            crate::gameplay::world::ResourceNodeBlocker::Occupied,
        )
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Kind: Stick Scrub"));
    assert!(body.contains("Status: interaction cells occupied"));
    assert!(body.contains("Harvestable: no"));
}

#[test]
fn fishing_node_inspection_reports_optional_harpoon_boost_and_access() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    fixture.stock(test_id("wooden_harpoon"), 1, 1);
    let node = fixture.fishing_spot(GridPosition::new(3, 3), 4);
    fixture.world_mut().entity_mut(node).insert(
        HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.875)).with_tool(
            HarvestToolProfile::new(
                test_id("wooden_harpoon"),
                false,
                GameTimeDuration::from_hours_f32(0.75),
            ),
        ),
    );

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_resource_node_inspection_view(queries, node)
    });
    assert_eq!(
        view.facets[0].harvest_work,
        Some(HarvestWorkView {
            base_work_duration: GameTimeDuration::from_hours_f32(1.875),
            tool_support: ResourceNodeToolSupportView::Tool {
                resource: test_id("wooden_harpoon"),
                mode: HarvestToolModeView::Optional,
                boosted_duration: GameTimeDuration::from_hours_f32(0.75),
                access: ToolAccessView::Public(1),
            },
        })
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Kind: Fishing Spot"));
    assert!(body.contains("Work: 1.875 hours"));
    assert!(body.contains("Tool Boost: Wooden Harpoon (optional, 0.75 hours)"));
    assert!(body.contains("Tool Access: 1 public"));
}

#[test]
fn berry_bush_inspection_reports_optional_knife_boost_and_access() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    fixture.stock(test_id("primitive_knife"), 1, 1);
    let node = fixture.berry_bush(GridPosition::new(3, 3), 4);
    fixture.world_mut().entity_mut(node).insert(
        HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.125)).with_tool(
            HarvestToolProfile::new(
                test_id("primitive_knife"),
                false,
                GameTimeDuration::from_hours_f32(0.5625),
            ),
        ),
    );

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_resource_node_inspection_view(queries, node)
    });
    assert_eq!(
        view.facets[0].harvest_work,
        Some(HarvestWorkView {
            base_work_duration: GameTimeDuration::from_hours_f32(1.125),
            tool_support: ResourceNodeToolSupportView::Tool {
                resource: test_id("primitive_knife"),
                mode: HarvestToolModeView::Optional,
                boosted_duration: GameTimeDuration::from_hours_f32(0.5625),
                access: ToolAccessView::Public(1),
            },
        })
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Kind: Berry Bush"));
    assert!(body.contains("Work: 1.125 hours"));
    assert!(body.contains("Tool Boost: Primitive Knife (optional, 0.5625 hours)"));
    assert!(body.contains("Tool Access: 1 public"));
}

#[test]
fn wild_barley_patch_inspection_reads_barley_stock_from_fixture_helper() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    let node = fixture.wild_barley_patch(GridPosition::new(3, 3), 4);

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_resource_node_inspection_view(queries, node)
    });
    assert_eq!(view.kind, node_kinds::WILD_BARLEY_PATCH);
    assert_eq!(view.facets.len(), 1);
    assert_eq!(
        view.facets[0].stock,
        ResourceNodeStock::new(test_id("barley_sheaf"), 4)
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Kind: Wild Barley Patch"));
    assert!(body.contains("Remaining: 4"));
}

#[test]
fn selected_resource_node_inspection_renders_resource_chips_for_facet_and_tool_rows() {
    let berries = test_id("berries");
    let primitive_knife = test_id("primitive_knife");
    let mut app = bootstrapped_gameplay_app();
    let (node, node_position) = {
        let world = app.world_mut();
        world
            .query::<(Entity, &ResourceNodeKind, &GridPosition)>()
            .iter(world)
            .find_map(|(entity, kind, position)| {
                (*kind == node_kinds::BERRY_BUSH).then_some((entity, *position))
            })
            .unwrap()
    };

    {
        let world = app.world_mut();
        world.entity_mut(node).insert(
            HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.125)).with_tool(
                HarvestToolProfile::new(
                    primitive_knife,
                    false,
                    GameTimeDuration::from_hours_f32(0.5625),
                ),
            ),
        );
        world
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(node_position);
        world.resource_mut::<UiState>().selected_entity = Some(node);
    }

    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert!(
        inspection_panel_texts(world)
            .iter()
            .any(|text| text == "Kind: Berry Bush")
    );
    let rendered_resources = inspection_panel_chip_resources(world);
    assert!(rendered_resources.contains(&berries));
    assert!(rendered_resources.contains(&primitive_knife));
}

#[test]
fn selected_resource_node_inspection_marks_debug_only_discovery_without_discovering_the_node() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(8, 8));
    let node_position = GridPosition::new(3, 3);
    let node = fixture.berry_bush(node_position, 4);
    {
        let world = fixture.world_mut();
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 8));
        world.insert_resource(exploration);
        world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::DebugFullVision);
    }

    let view = selected_fixture_inspection(&mut fixture, node, selected_resource_node_inspection);
    assert_eq!(
        view.exploration,
        ResourceNodeExplorationViewState::DebugVisibleUndiscovered
    );
    assert!(
        !fixture
            .world()
            .resource::<crate::gameplay::world::WorldExplorationState>()
            .is_cell_discovered(node_position)
    );

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, node, build_resource_node_inspection);
    assert!(body.contains("Discovery: debug only (undiscovered)"));
}

#[test]
fn resource_node_inspection_formats_whole_hour_harvest_durations_consistently() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    let node = fixture.resource_node_with_facets(
        GridPosition::new(3, 3),
        node_kinds::BERRY_BUSH,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("berries"), 4),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: Some(HarvestWorkProfile::new(GameTimeDuration::from_hours(1))),
        }],
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Work: 1 hour"));
}

#[test]
fn carcass_inspection_reports_species_and_remaining_yield() {
    let mut world = World::new();
    world.spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(6, 6), 1).build(),
    ));
    let node = world
        .spawn((
            Name::new("Fresh Pig Carcass"),
            ResourceNode,
            Carcass,
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            GridPosition::new(2, 3),
            node_kinds::WILD_PIG_CARCASS,
        ))
        .id();
    let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
        &mut world,
        node,
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("raw_meat"), 12),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );

    let view = with_inspection_projection_queries(&mut world, |queries| {
        collect_resource_node_inspection_view(queries, node)
    });
    assert_eq!(
        view.presentation_family,
        test_node_presentation_family("wild_pig_carcass")
    );
    assert_eq!(
        view.species,
        Some(WildlifeSpeciesView::Known {
            id: WildlifeSpeciesId::from_authored_key("wild_pig"),
            label: "Wild Pig".to_string(),
        })
    );
    assert_eq!(view.facets[0].stock.remaining(), 12);

    let (title, body) = build_resource_node_inspection(&mut world, node);
    assert_eq!(title, "Fresh Pig Carcass");
    assert!(body.contains("Kind: Wild Pig Carcass"));
    assert!(body.contains("Species: Wild Pig"));
    assert!(body.contains("Remaining: 12"));
}

#[test]
fn selected_resource_node_inspection_returns_typed_tool_access_before_formatting() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    fixture.stock(test_id("primitive_knife"), 1, 1);
    let node = fixture.berry_bush(GridPosition::new(3, 3), 4);
    fixture.select_entity(node);
    fixture.world_mut().entity_mut(node).insert(
        HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.125)).with_tool(
            HarvestToolProfile::new(
                test_id("primitive_knife"),
                false,
                GameTimeDuration::from_hours_f32(0.5625),
            ),
        ),
    );

    let view = selected_resource_node_inspection(&mut fixture);
    assert_eq!(view.kind, node_kinds::BERRY_BUSH);
    assert_eq!(
        view.facets[0].harvest_status,
        ResourceNodeHarvestStatusView::Ready
    );
    assert_eq!(
        view.facets[0].harvest_work,
        Some(HarvestWorkView {
            base_work_duration: GameTimeDuration::from_hours_f32(1.125),
            tool_support: ResourceNodeToolSupportView::Tool {
                resource: test_id("primitive_knife"),
                mode: HarvestToolModeView::Optional,
                boosted_duration: GameTimeDuration::from_hours_f32(0.5625),
                access: ToolAccessView::Public(1),
            },
        })
    );
}

#[test]
fn resource_node_inspection_surfaces_multiple_harvest_facets_from_one_root() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    let node = fixture.resource_node_with_facets(
        GridPosition::new(2, 2),
        node_kinds::APPLE_TREE,
        &[
            crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("apples"), 6),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(ResourceNodeRenewal::new(
                    6,
                    2,
                    crate::gameplay::world::GameTimeDuration::from_hours(48),
                )),
                authored_renewal_profile: None,
                seasonal_profile: Some(test_berry_bush()),
                seasonal_state: Some(crate::gameplay::economy::SeasonalNodeState::new(
                    crate::gameplay::economy::SeasonalNodeStatus::Reduced,
                    Some(Season::Spring),
                )),
                annual_restock: None,
                harvest_work: Some(HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(
                    1.125,
                ))),
            },
            crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 5),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(ResourceNodeRenewal::new(
                    4,
                    1,
                    crate::gameplay::world::GameTimeDuration::from_hours(96),
                )),
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        ],
    );
    fixture.select_entity(node);

    let view = selected_resource_node_inspection(&mut fixture);
    assert_eq!(view.kind, node_kinds::APPLE_TREE);
    assert_eq!(
        view.facets
            .iter()
            .map(|facet| facet.stock.resource())
            .collect::<Vec<_>>(),
        vec![test_id("apples"), test_id("sticks")]
    );
    assert_eq!(
        view.facets[0]
            .harvest_work
            .map(|work| work.base_work_duration),
        Some(GameTimeDuration::from_hours_f32(1.125))
    );
    assert_eq!(
        view.facets[0].seasonal_status,
        Some(crate::gameplay::ui::inspection::ResourceNodeSeasonalStatusView::Reduced)
    );
    assert_eq!(view.facets[0].regrow_amount, Some(2));
    // 48 hours = 2 days
    assert_eq!(
        view.facets[0].regrow_interval_display,
        Some("2 days".to_string())
    );
    assert_eq!(view.facets[1].max_ready, Some(4));
    assert_eq!(view.facets[1].regrow_amount, Some(1));
    // 96 hours = 4 days
    assert_eq!(
        view.facets[1].regrow_interval_display,
        Some("4 days".to_string())
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Harvest Facets: 2"));
    assert!(body.contains("Kind: Apple Tree"));
    assert!(body.contains("Facet 1: Apples"));
    assert!(body.contains("Facet 2: Sticks"));
    assert!(body.contains("Regrowth: +2 up to 6 every 2 days"));
    assert!(body.contains("Regrowth: +1 up to 4 every 4 days"));
}

#[test]
fn forest_lifecycle_mixed_yield_tree_inspection_stays_root_oriented() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    let kind = install_mixed_yield_forest_tree_test_catalog(fixture.world_mut());
    let node = crate::gameplay::world::runtime::spawn_resource_node(
        fixture.world_mut(),
        GridPosition::new(2, 2),
        kind,
        &mixed_yield_forest_tree_facets(),
        Season::Winter,
        None,
        Some(WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(
            168,
        ))),
    );
    fixture.select_entity(node);

    assert_eq!(
        fixture
            .world()
            .get::<crate::gameplay::world::ForestLifecycleStage>(node),
        Some(&crate::gameplay::world::ForestLifecycleStage::Mature)
    );

    let view = selected_resource_node_inspection(&mut fixture);
    assert_eq!(view.kind, kind);
    assert_eq!(view.facets.len(), 2);
    assert_eq!(
        view.facets
            .iter()
            .map(|facet| facet.stock.resource())
            .collect::<Vec<_>>(),
        vec![test_id("apples"), test_id("sticks")]
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Kind: Mixed Yield Forest Tree"));
    assert!(body.contains("Harvest Facets: 2"));
    assert!(body.contains("Facet 1: Apples"));
    assert!(body.contains("Facet 2: Sticks"));
}

#[test]
fn resource_node_inspection_surfaces_unavailable_next_active_season() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    let node = fixture.resource_node_with_facets(
        GridPosition::new(2, 2),
        node_kinds::BERRY_BUSH,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("berries"), 0),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(ResourceNodeRenewal::new(
                6,
                2,
                crate::gameplay::world::GameTimeDuration::from_hours(24),
            )),
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: Some(crate::gameplay::economy::SeasonalNodeState::new(
                crate::gameplay::economy::SeasonalNodeStatus::Dormant,
                None,
            )),
            annual_restock: None,
            harvest_work: None,
        }],
    );
    fixture.select_entity(node);

    let view = selected_resource_node_inspection(&mut fixture);
    assert_eq!(
        view.facets[0].seasonal_status,
        Some(
            crate::gameplay::ui::inspection::ResourceNodeSeasonalStatusView::Dormant {
                next_active_season:
                    crate::gameplay::ui::inspection::NextActiveSeasonView::Unavailable,
            }
        )
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Seasonality: dormant (next active season unavailable)"));
}

#[test]
fn timber_tree_inspection_reports_stone_axe_as_required_tool_with_access() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(6, 6));
    fixture.stock(test_id("stone_axe"), 1, 1);
    let node = fixture.resource_node_with_facets(
        GridPosition::new(3, 3),
        node_kinds::TIMBER_TREE,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("wood_logs"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: Some(
                HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(2.5)).with_tool(
                    HarvestToolProfile::new(
                        test_id("stone_axe"),
                        true,
                        GameTimeDuration::from_hours_f32(2.5),
                    ),
                ),
            ),
        }],
    );

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_resource_node_inspection_view(queries, node)
    });
    assert_eq!(
        view.facets[0].harvest_work,
        Some(HarvestWorkView {
            base_work_duration: GameTimeDuration::from_hours_f32(2.5),
            tool_support: ResourceNodeToolSupportView::Tool {
                resource: test_id("stone_axe"),
                mode: HarvestToolModeView::Required,
                boosted_duration: GameTimeDuration::from_hours_f32(2.5),
                access: ToolAccessView::Public(1),
            },
        })
    );

    let (_title, body) = build_resource_node_inspection(fixture.world_mut(), node);
    assert!(body.contains("Kind: Timber Tree"));
    assert!(body.contains("Work: 2.5 hours"));
    assert!(body.contains("Stone Axe (required"));
    assert!(body.contains("Tool Access: 1 public"));
}
