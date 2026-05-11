use super::*;

fn text_for_binding(world: &mut World, binding: &str) -> String {
    world
        .query::<(&UiTextBinding, &Text)>()
        .iter(world)
        .find_map(|(text_binding, text)| {
            (text_binding.id.as_ref() == binding).then(|| text.0.clone())
        })
        .expect("expected a text widget for the requested binding")
}

fn generation_section_body(app: &mut App) -> String {
    let view =
        crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world(app.world_mut());
    view.panel
        .document
        .sections
        .iter()
        .find(|section| section.title.as_deref() == Some("Generation"))
        .expect("procedural starts should expose generation metadata in inspection")
        .rows
        .iter()
        .map(|row| row.compat_text())
        .collect::<Vec<_>>()
        .join("\n")
}

fn pending_timber_recovery_fixture() -> UiInspectionFixture {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(8, 8));
    fixture
        .world_mut()
        .spawn(crate::gameplay::world::PendingWholeNodeRespawn::new(
            GridPosition::new(4, 4),
            crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE,
            GameTime::new(1, Season::Autumn, 8, 0),
            crate::gameplay::world::WholeNodeRespawnTemplate::new(
                crate::gameplay::economy::WholeNodeRespawnPolicy::new(
                    crate::gameplay::world::GameTimeDuration::from_hours(168),
                ),
                [crate::gameplay::world::HarvestFacetSeed {
                    stock: ResourceNodeStock::new(test_id("wood_logs"), 2),
                    access: crate::gameplay::economy::test_harvest_access_requirement(
                        "adjacent_walkable",
                    ),
                    renewal: None,
                    authored_renewal_profile: None,
                    seasonal_profile: None,
                    seasonal_state: None,
                    annual_restock: None,
                    harvest_work: None,
                }],
            ),
            None,
            None,
        ));
    fixture
}

fn pending_timber_recovery_with_salvage_fixture() -> UiInspectionFixture {
    let mut fixture = pending_timber_recovery_fixture();
    fixture.resource_node_with_facets(
        GridPosition::new(2, 4),
        crate::gameplay::catalog::vanilla_ids::node_kinds::FALLEN_TIMBER,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("wood_logs"), 2),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    fixture.resource_node_with_facets(
        GridPosition::new(2, 5),
        crate::gameplay::catalog::vanilla_ids::node_kinds::STICK_SCRUB,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 4),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    fixture
}

fn forestry_overview_fixture() -> UiInspectionFixture {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    fixture.with_navigation(UVec2::new(8, 8));
    fixture
        .world_mut()
        .get_mut::<SettlementLaborPriorities>(settlement)
        .expect("fixture settlement should have labor priorities")
        .set(WorkCategory::Forestry, 3);
    let sapling = fixture.resource_node_with_facets(
        GridPosition::new(4, 4),
        crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("wood_logs"), 0),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    fixture.world_mut().entity_mut(sapling).insert((
        crate::gameplay::world::ForestLifecycleStage::Sapling,
        Name::new("Timber Sapling"),
    ));
    fixture
        .world_mut()
        .spawn(crate::gameplay::world::PendingWholeNodeRespawn::new(
            GridPosition::new(4, 4),
            crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE,
            GameTime::new(1, Season::Autumn, 8, 0),
            crate::gameplay::world::WholeNodeRespawnTemplate::new(
                crate::gameplay::economy::WholeNodeRespawnPolicy::new(
                    crate::gameplay::world::GameTimeDuration::from_hours(168),
                ),
                [crate::gameplay::world::HarvestFacetSeed {
                    stock: ResourceNodeStock::new(test_id("wood_logs"), 2),
                    access: crate::gameplay::economy::test_harvest_access_requirement(
                        "adjacent_walkable",
                    ),
                    renewal: None,
                    authored_renewal_profile: None,
                    seasonal_profile: None,
                    seasonal_state: None,
                    annual_restock: None,
                    harvest_work: None,
                }],
            ),
            Some(sapling),
            Some(crate::gameplay::world::ForestLifecycleStage::Mature),
        ));
    let citizen = fixture.citizen("Willow", GridPosition::new(1, 1));
    let job = fixture.job("Tend timber sapling", JobKind::ForestryWork);
    fixture.world_mut().entity_mut(job).insert((
        JobLifecycle::Claimed,
        ClaimedByWorker(citizen),
        JobPriorityInputs::new(WorkCategory::Forestry, 3, 1),
    ));
    fixture
}

#[test]
fn inspection_panel_uses_smaller_idle_dimensions() {
    let theme = default_ui_theme();
    let idle = inspection_panel_dimensions(&theme, InspectionPanelChrome::Idle);
    let selected = inspection_panel_dimensions(&theme, InspectionPanelChrome::Selected);

    assert_eq!(
        idle,
        (theme.inspection.idle.width, theme.inspection.idle.height)
    );
    assert_eq!(
        selected,
        (
            theme.inspection.selected.width,
            theme.inspection.selected.height
        )
    );
    assert!(idle.0 < selected.0);
    assert!(idle.1 < selected.1);
}

#[test]
fn idle_inspection_panel_uses_compact_prompt_copy() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);
    let (title, body) = build_inspection_text(world, &diagnostics);

    assert_eq!(title, "Inspect");
    assert!(body.starts_with("Growth: "));
    assert_eq!(body.lines().count(), 10);
    assert!(body.contains("Growth: "));
    assert!(body.contains("Next: "));
    assert!(body.contains("Home: "));
    assert!(!body.contains("Date: "));
    assert!(body.contains("Winter reserve: "));
    assert!(body.contains("Food: "));
    assert!(body.contains("Food blocker: "));
    assert!(body.contains("Sleep debt: "));
    assert!(body.contains("Sleep capacity: "));
    assert!(body.contains("Forestry: "));
    assert!(!body.contains("Source mix: "));
    assert!(body.contains("Missing: "));
}

#[test]
fn inspection_hud_view_carries_the_sectioned_document_surface() {
    let mut app = bootstrapped_gameplay_app();

    let view =
        crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world(app.world_mut());

    assert_eq!(view.panel.document.title, "Inspect");
    assert_eq!(
        view.panel
            .document
            .sections
            .first()
            .and_then(|section| section.title.as_deref()),
        Some("Overview")
    );
    assert!(
        view.panel
            .document
            .sections
            .iter()
            .any(|section| !section.rows.is_empty())
    );
}

#[test]
fn idle_inspection_panel_reports_pending_timber_recovery_without_a_live_tree() {
    let mut fixture = pending_timber_recovery_fixture();

    let view = crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world(
        fixture.world_mut(),
    );
    let economy_section = view
        .panel
        .document
        .sections
        .iter()
        .find(|section| section.title.as_deref() == Some("Economy"))
        .expect("overview should keep an economy section when timber recovery is pending");
    let timber_row = economy_section
        .rows
        .iter()
        .find(|row| row.label.as_deref() == Some("Timber recovery"))
        .expect("economy section should surface pending timber recovery");

    assert!(matches!(
        timber_row
            .spans
            .first()
            .and_then(|span| span.tokens.first()),
        Some(crate::gameplay::read_model::inspection::InspectionToken::Resource(token))
            if token.resource == test_id("wood_logs")
    ));
    assert!(timber_row.compat_text().contains("2 from 1 tree"));
    assert!(timber_row.compat_text().contains("Day 8 of Autumn"));
    let mut resource_nodes = fixture
        .world_mut()
        .query_filtered::<Entity, With<crate::gameplay::world::ResourceNode>>();
    assert!(
        resource_nodes.iter(fixture.world()).next().is_none(),
        "pending recovery should not fabricate a live resource node"
    );
}

#[test]
fn idle_inspection_panel_mentions_live_ground_salvage_for_pending_timber_recovery() {
    let mut fixture = pending_timber_recovery_with_salvage_fixture();

    let view = crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world(
        fixture.world_mut(),
    );
    let economy_section = view
        .panel
        .document
        .sections
        .iter()
        .find(|section| section.title.as_deref() == Some("Economy"))
        .expect("overview should keep an economy section when timber recovery is pending");
    let timber_row = economy_section
        .rows
        .iter()
        .find(|row| row.label.as_deref() == Some("Timber recovery"))
        .expect("economy section should surface pending timber recovery");

    assert!(
        timber_row
            .compat_text()
            .contains("2 salvage sources remain live")
    );
}

#[test]
fn idle_inspection_panel_surfaces_forestry_management_status() {
    let mut fixture = forestry_overview_fixture();

    let view = crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world(
        fixture.world_mut(),
    );
    let economy_section = view
        .panel
        .document
        .sections
        .iter()
        .find(|section| section.title.as_deref() == Some("Economy"))
        .expect("overview should keep an economy section when forestry work is live");
    let forestry_row = economy_section
        .rows
        .iter()
        .find(|row| row.compat_text().starts_with("Forestry:"))
        .expect("economy section should surface forestry status");

    assert!(forestry_row.compat_text().contains("priority 3"));
    assert!(
        forestry_row
            .compat_text()
            .contains("1 sapling need tending")
    );
    assert!(
        forestry_row
            .compat_text()
            .contains("1 jobs live, 1 claimed")
    );
}

#[test]
fn procedural_overview_includes_generation_section() {
    let mut app =
        crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_procedural_preset(
            crate::gameplay::world::preset_ids::BOUNDED_V1,
            Some(0),
        );

    let body = generation_section_body(&mut app);
    assert!(body.contains("Start: Bounded start (v1) (seed 0)"));
    assert!(body.contains("World source: World grammar"));
    assert!(body.contains("World: Rich bounded landscape (v1)"));
    assert!(body.contains("Geography: Balanced bounded river"));
    assert!(body.contains("Water: bounded river reach"));
    assert!(body.contains("Landmarks:"));
    assert!(body.contains("Fallback: requested seed resolved on the first attempt"));
    assert!(body.contains("Regions:"));
    assert!(body.contains("Corridors:"));
    assert!(body.contains("Settlements:"));
    assert!(body.contains("World landmarks:"));
    assert!(body.contains("Wildlife:"));
}

#[test]
fn procedural_overview_world_identity_copy_changes_with_shipped_profiles() {
    let mut bounded =
        crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_procedural_preset(
            crate::gameplay::world::preset_ids::BOUNDED_V1,
            Some(0),
        );
    let mut forager =
        crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_procedural_preset(
            crate::gameplay::world::preset_ids::FORAGER_SHORE_V1,
            Some(7),
        );
    let mut ridge =
        crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_procedural_preset(
            crate::gameplay::world::preset_ids::RIDGE_PUSH_V1,
            Some(22),
        );

    let bounded_body = generation_section_body(&mut bounded);
    let forager_body = generation_section_body(&mut forager);
    let ridge_body = generation_section_body(&mut ridge);

    assert!(bounded_body.contains("Balanced bounded river"));
    assert!(forager_body.contains("Water-led shoreline shelf"));
    assert!(ridge_body.contains("Highland pass with longer-haul approach lanes"));
    assert_ne!(bounded_body, forager_body);
    assert_ne!(bounded_body, ridge_body);
    assert_ne!(forager_body, ridge_body);
}

#[test]
fn settlement_overview_view_exposes_typed_attention_and_shortages() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);

    let view = with_inspection_projection_queries(world, |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });

    assert!(matches!(
        view.attention,
        SettlementOverviewAttentionView::Alert(_)
    ));
    assert_eq!(view.population.total, 4);
    assert!(matches!(
        view.growth,
        SettlementGrowthInspectionView::Blocked { .. }
            | SettlementGrowthInspectionView::Progressing { .. }
            | SettlementGrowthInspectionView::NoEligibleCouple
    ));
    assert!(matches!(
        view.next_step,
        SettlementOverviewNextStepView::Unlock(_)
            | SettlementOverviewNextStepView::UnlockStorage
            | SettlementOverviewNextStepView::InspectCampOrPlaceNextStructure
    ));
    let economy = expect_overview_economy(view.economy);
    assert!(matches!(
        economy.food,
        SettlementFoodCoverageView::Coverage(_)
    ));
    assert!(matches!(
        economy.shortages,
        SettlementShortagesView::Entries(_)
    ));
}

#[test]
fn idle_inspection_panel_renders_chips_for_overview_resource_rows() {
    let mut app = bootstrapped_gameplay_app();

    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let expected_resources =
        crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world(world)
            .panel
            .document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("Economy"))
            .into_iter()
            .flat_map(|section| section.rows.iter())
            .filter(|row| matches!(row.label.as_deref(), Some("Source mix") | Some("Missing")))
            .flat_map(|row| row.spans.iter())
            .flat_map(|span| span.tokens.iter())
            .filter_map(|token| match token {
                crate::gameplay::read_model::inspection::InspectionToken::Resource(token) => {
                    Some(token.resource)
                }
                _ => None,
            })
            .collect::<Vec<_>>();

    assert!(!expected_resources.is_empty());

    let rendered_resources = inspection_panel_chip_resources(world);
    for resource in expected_resources {
        assert!(rendered_resources.contains(&resource));
    }
}

#[test]
fn settlement_overview_reports_population_split_and_housing_blocker() {
    let mut app = gameplay_test_app();
    let (settlement, home, household, parent_a, parent_b, child) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(84), "Village");
        let settlement = graph.settlement();
        let home = graph.building();
        let household = graph.household();
        let parent_a = graph.citizen("Aster");
        let parent_b = graph.citizen("Bram");
        let child = graph.citizen("Mina");
        (settlement, home, household, parent_a, parent_b, child)
    };

    {
        let world = app.world_mut();
        world.entity_mut(home).insert((
            crate::gameplay::construction::prelude::Building::from(building_kind("hut")),
            GridPosition::new(3, 3),
        ));
        world.flush();
        world.entity_mut(home).insert(ShelterCapacity {
            occupant_capacity: 2,
            household_capacity: 1,
        });
        world.entity_mut(household).insert(HouseholdResidence(home));
        wire_household_couple(world, household, parent_a, parent_b);
        world.entity_mut(child).insert((
            CitizenLifeStage::Child,
            CitizenCapabilities::for_life_stage(CitizenLifeStage::Child),
            crate::gameplay::settlement::ChildMaturation::default(),
        ));
        wire_household_child(world, household, child, [parent_a, parent_b]);
        world
            .entity_mut(settlement)
            .insert(PopulationGrowthStatus::Blocked {
                household,
                blocker: PopulationGrowthBlocker::Housing,
            });
    };

    let diagnostics = collect_settlement_diagnostics_snapshot(app.world_mut(), Some(settlement));
    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });

    assert_eq!(view.population.total, 3);
    assert_eq!(view.population.adults, 2);
    assert_eq!(view.population.children, 1);
    assert_eq!(
        view.growth,
        SettlementGrowthInspectionView::Blocked {
            household: HouseholdInspectionView::Household,
            blocker: PopulationGrowthBlocker::Housing,
            residence: ResidenceInspectionView::Residence {
                name: "Hut".to_string(),
                occupant_usage: Some((3, 2)),
                household_usage: Some((1, 1)),
            },
        }
    );

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });
    let body = format_test_settlement_overview_body(app.world_mut(), &view);
    assert!(body.contains("Growth: Household blocked by housing."));
    assert!(body.contains("Home: Hut. Occupants 3/2. Households 1/1."));
}

#[test]
fn settlement_overview_shows_food_blocker_when_food_insufficient() {
    use crate::gameplay::settlement::{HouseholdCouple, HouseholdGrowthState};

    let mut app = gameplay_test_app();
    let (settlement, home, household, parent_a, parent_b) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(90), "Hungry");
        let settlement = graph.settlement();
        let home = graph.building();
        let household = graph.household();
        let parent_a = graph.citizen("Hungry1");
        let parent_b = graph.citizen("Hungry2");
        (settlement, home, household, parent_a, parent_b)
    };

    {
        let world = app.world_mut();
        // Create a hut with plenty of capacity (no housing blocker)
        world.entity_mut(home).insert((
            crate::gameplay::construction::prelude::Building::from(building_kind("hut")),
            GridPosition::new(3, 3),
        ));
        world.flush();
        world.entity_mut(home).insert(ShelterCapacity {
            occupant_capacity: 10,
            household_capacity: 2,
        });
        world.entity_mut(household).insert(HouseholdResidence(home));
        wire_household_couple(world, household, parent_a, parent_b);
        world.entity_mut(household).insert(
            HouseholdGrowthState::default().with_couple(HouseholdCouple::new(parent_a, parent_b)),
        );
        // Food-blocked growth status
        world
            .entity_mut(settlement)
            .insert(PopulationGrowthStatus::Blocked {
                household,
                blocker: PopulationGrowthBlocker::Food,
            });
    }

    let diagnostics = collect_settlement_diagnostics_snapshot(app.world_mut(), Some(settlement));
    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });

    assert_eq!(
        view.growth,
        SettlementGrowthInspectionView::Blocked {
            household: HouseholdInspectionView::Household,
            blocker: PopulationGrowthBlocker::Food,
            residence: ResidenceInspectionView::Residence {
                name: "Hut".to_string(),
                occupant_usage: Some((2, 10)),
                household_usage: Some((1, 2)),
            },
        }
    );

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });
    let body = format_test_settlement_overview_body(app.world_mut(), &view);
    assert!(
        body.contains("Growth: Household blocked by food."),
        "Should show food blocker, got: {}",
        body
    );
    // Should still show residence info
    assert!(
        body.contains("Home: Hut."),
        "Should show residence info even for food blocker, got: {}",
        body
    );
}

#[test]
fn settlement_overview_shows_progressing_growth_with_elapsed_time() {
    use crate::gameplay::settlement::{HouseholdCouple, HouseholdGrowthState};
    use crate::gameplay::world::GameTimeDuration;

    let mut app = gameplay_test_app();
    let (settlement, home, household, parent_a, parent_b) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(91), "Growers");
        let settlement = graph.settlement();
        let home = graph.building();
        let household = graph.household();
        let parent_a = graph.citizen("Dad");
        let parent_b = graph.citizen("Mom");
        (settlement, home, household, parent_a, parent_b)
    };

    {
        let world = app.world_mut();
        // Hut with plenty of capacity and food available (through test app defaults)
        world.entity_mut(home).insert((
            crate::gameplay::construction::prelude::Building::from(building_kind("hut")),
            GridPosition::new(3, 3),
        ));
        world.flush();
        world.entity_mut(home).insert(ShelterCapacity {
            occupant_capacity: 10,
            household_capacity: 2,
        });
        world.entity_mut(household).insert(HouseholdResidence(home));
        wire_household_couple(world, household, parent_a, parent_b);
        world.entity_mut(household).insert(
            HouseholdGrowthState::default()
                .with_couple(HouseholdCouple::new(parent_a, parent_b))
                // 90 real seconds = 360 game hours (at 0.25 sec/game_hour); halfway to 720h birth interval
                .with_elapsed(GameTimeDuration::from_hours(360)),
        );
        // Progressing growth status: 360 game hours progress, 720 game hours required
        // (converts to 90s / 180s real time for display)
        world
            .entity_mut(settlement)
            .insert(PopulationGrowthStatus::Progressing {
                household,
                progress: GameTimeDuration::from_hours(360),
                required: GameTimeDuration::from_hours(720),
            });
    }

    let diagnostics = collect_settlement_diagnostics_snapshot(app.world_mut(), Some(settlement));
    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });
    let body = format_test_settlement_overview_body(app.world_mut(), &view);
    assert!(
        body.contains("Growth: Household progressing"),
        "Should show progressing growth, got: {}",
        body
    );
    assert!(
        body.contains("15 days"),
        "Should show progress in days, got: {}",
        body
    );
    assert!(
        body.contains("Home: Hut."),
        "Should show residence for progressing growth, got: {}",
        body
    );
}

#[test]
fn selected_inspection_panel_expands_and_stays_scrollable() {
    let mut app = bootstrapped_gameplay_app();
    let hut = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Building)>()
            .iter(world)
            .find_map(|(entity, building)| {
                (*building.content_id() == building_content_id("hut")).then_some(entity)
            })
            .unwrap()
    };
    app.world_mut().resource_mut::<UiState>().selected_entity = Some(hut);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let node = world
        .query_filtered::<&Node, With<InspectionPanelRoot>>()
        .single(world)
        .unwrap();
    let theme = world.resource::<UiTheme>().clone();

    assert_eq!(node.width, px(theme.inspection.selected.width));
    assert_eq!(node.height, px(theme.inspection.selected.height));
    assert_eq!(node.overflow.y, bevy::ui::OverflowAxis::Scroll);
}

#[test]
fn inspection_panel_chrome_and_bound_texts_track_selection_transitions() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let theme = app.world().resource::<UiTheme>().clone();
    let idle = inspection_panel_dimensions(&theme, InspectionPanelChrome::Idle);
    let selected = inspection_panel_dimensions(&theme, InspectionPanelChrome::Selected);
    let hut = {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &Building), With<Building>>()
            .iter(world)
            .find_map(|(entity, building)| {
                (building.content_id() == &building_content_id("hut")).then_some(entity)
            })
            .expect("bootstrapped gameplay app should expose a hut")
    };

    {
        let world = app.world_mut();
        let node = world
            .query_filtered::<&Node, With<InspectionPanelRoot>>()
            .single(world)
            .unwrap();
        assert_eq!(node.width, px(idle.0));
        assert_eq!(node.height, px(idle.1));
        assert_eq!(node.overflow.y, bevy::ui::OverflowAxis::Scroll);
        assert_eq!(text_for_binding(world, UI_TEXT_INSPECTION_TITLE), "Inspect");
        assert!(
            inspection_panel_texts(world)
                .iter()
                .any(|text| text.starts_with("Growth: "))
        );
    }

    app.world_mut().resource_mut::<UiState>().selected_entity = Some(hut);
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    {
        let world = app.world_mut();
        let node = world
            .query_filtered::<&Node, With<InspectionPanelRoot>>()
            .single(world)
            .unwrap();
        assert_eq!(node.width, px(selected.0));
        assert_eq!(node.height, px(selected.1));
        assert_eq!(text_for_binding(world, UI_TEXT_INSPECTION_TITLE), "Hut");
        assert!(
            inspection_panel_texts(world)
                .iter()
                .any(|text| text.contains("Storage"))
        );
    }

    app.world_mut().resource_mut::<UiState>().selected_entity = None;
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    {
        let world = app.world_mut();
        let node = world
            .query_filtered::<&Node, With<InspectionPanelRoot>>()
            .single(world)
            .unwrap();
        assert_eq!(node.width, px(idle.0));
        assert_eq!(node.height, px(idle.1));
        assert_eq!(node.overflow.y, bevy::ui::OverflowAxis::Scroll);
        assert_eq!(text_for_binding(world, UI_TEXT_INSPECTION_TITLE), "Inspect");
        assert!(
            inspection_panel_texts(world)
                .iter()
                .any(|text| text.starts_with("Growth: "))
        );
    }
}

#[test]
fn inspection_panel_renders_job_payload_chip_beside_plain_text_rows() {
    let mut app = bootstrapped_gameplay_app();
    let sticks = test_id("sticks");
    let job = {
        let world = app.world_mut();
        let settlement = player_settlement_in_world(world)
            .expect("bootstrapped gameplay app should have a settlement");
        world
            .spawn((
                SettlementJobBundle::new("Deliver sticks", settlement),
                JobKind::HaulToConstruction,
                JobLifecycle::Open,
                JobSource(JobEndpoint::AnyPublicStorage),
                JobDestination(JobEndpoint::AnyPublicStorage),
                JobResourceAmount {
                    resource: sticks,
                    amount: 3,
                },
                JobPriorityInputs::new(JobKind::HaulToConstruction.work_category(), 1, 3),
            ))
            .id()
    };

    app.world_mut().resource_mut::<UiState>().selected_entity = Some(job);
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let expected_chip_text = {
        let icons = world.resource::<crate::gameplay::ui::ResourceIconRegistry>();
        let resource_catalog = world.resource::<crate::gameplay::economy::ResourceCatalog>();
        if icons.resolve(sticks, &resource_catalog).is_placeholder() {
            "3 Sticks".to_string()
        } else {
            "3".to_string()
        }
    };

    assert_eq!(
        text_for_binding(world, UI_TEXT_INSPECTION_TITLE),
        "Deliver sticks"
    );
    assert!(
        inspection_panel_texts(world)
            .iter()
            .any(|text| text == "Kind: Supply Construction")
    );
    assert!(
        inspection_panel_texts(world)
            .iter()
            .any(|text| text == "Assigned Worker: none")
    );
    assert_eq!(inspection_panel_chip_resources(world), vec![sticks]);
    assert_eq!(
        inspection_panel_chip_text(world, sticks),
        expected_chip_text
    );
}
