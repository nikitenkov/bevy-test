use super::super::inspection::{
    format_test_settlement_overview_body, with_inspection_projection_queries,
};
use super::*;
use crate::gameplay::farming::{
    CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::read_model::diagnostics::{BlockedJobReasonSummary, BlockedJobSummary};
use crate::gameplay::settlement::BelongsToSettlement;

fn forestry_management_fixture() -> UiHudFixture {
    let mut fixture = UiHudFixture::new();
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
use crate::gameplay::world::{GameTime, GameTimeConfig, Season};

fn test_config() -> GameTimeConfig {
    GameTimeConfig {
        seconds_per_game_hour: 1.0,
    }
}

fn season_icon_path(world: &mut World) -> std::path::PathBuf {
    let image = world
        .query_filtered::<&ImageNode, With<HudSeasonIcon>>()
        .single(world)
        .unwrap();
    let asset_server = world.resource::<AssetServer>();
    asset_server
        .get_path(image.image.id())
        .expect("season icon should resolve to an authored asset path")
        .path()
        .to_path_buf()
}

fn food_diagnostics_fixture() -> crate::gameplay::read_model::diagnostics::FoodDiagnostics {
    crate::gameplay::read_model::diagnostics::FoodDiagnostics {
        season: Season::Spring,
        next_season: Season::Summer,
        formatted_date: "Day 3 of Spring, Year 1".to_string(),
        ready_target: 4,
        stable_target: 2,
        convertible_owned: 4,
        convertible_meal_value: 4,
        stable_meal_value_target: 2,
        fresh_owned: 2,
        fetchable_ready_owned: 2,
        total_ready_owned: 2,
        fresh_target: 4,
        preserved_owned: 0,
        fetchable_stable_ready_owned: 0,
        preserved_target: 2,
        emergency_owned: 6,
        practical_stable_convertible_owned: 4,
        practical_stable_convertible_meal_value: 4,
        ready_coverage_days_tenths: 10,
        survival_coverage_days_tenths: 25,
        recent_spoilage_loss: 0,
        winter_readiness: crate::gameplay::read_model::diagnostics::WinterReadiness::Low,
        relying_on_fresh_in_winter: false,
        only_emergency_food_remaining: false,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: None,
    }
}

#[test]
fn bootstrapped_summary_text_stays_compact_for_the_top_bar() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);
    let text = build_summary_text(&diagnostics);
    let meta = build_summary_meta_text(&diagnostics);

    assert!(text.contains("villagers"));
    assert!(text.contains("Men:"));
    assert!(text.contains("Girls:"));
    assert!(!text.contains("unlocks"));
    assert!(!text.contains("x"));
    assert!(meta.starts_with("Stock (owned/fetchable):"));
    assert!(meta.contains("Food: Ready "));
    assert!(meta.contains("Sticks"));
    assert!(meta.contains("Dried Fish"));
    assert!(meta.contains("fetchable"));
}

#[test]
fn stock_summary_meta_shows_present_resources_and_hides_zero_zero_rows() {
    let mut fixture = UiHudFixture::new();
    let settlement = fixture.settlement();
    fixture.stock(test_id("wood_logs"), 4, 4);
    fixture.stock(test_id("raw_fish"), 0, 0);

    let diagnostics =
        collect_settlement_diagnostics_snapshot(fixture.world_mut(), Some(settlement));
    let meta = build_summary_meta_text(&diagnostics);

    assert!(meta.contains("Wood Logs 4/4"));
    assert!(!meta.contains("Raw Fish 0/0"));
}

#[test]
fn stock_summary_meta_distinguishes_barley_sheaves_grain_and_porridge() {
    let mut fixture = UiHudFixture::new();
    let settlement = fixture.settlement();
    fixture.stock(test_id("barley_sheaf"), 4, 4);
    fixture.stock(test_id("barley_grain"), 2, 2);
    fixture.stock(test_id("barley_porridge"), 1, 1);

    let diagnostics =
        collect_settlement_diagnostics_snapshot(fixture.world_mut(), Some(settlement));
    let meta = build_summary_meta_text(&diagnostics);

    assert!(meta.contains("Barley Sheaf 4/4"));
    assert!(meta.contains("Barley Grain 2/2"));
    assert!(meta.contains("Barley Porridge 1/1"));
}

#[test]
fn stock_summary_meta_reports_food_security_without_requiring_raw_food_chips() {
    let meta = crate::gameplay::read_model::hud::format_summary_meta_text(
        &crate::gameplay::read_model::diagnostics::SettlementStockSummaryView::Settlement {
            stock: vec![
                crate::gameplay::read_model::diagnostics::SettlementStockEntry {
                    resource: test_id("barley_sheaf"),
                    owned: 6,
                    fetchable_public: 6,
                },
                crate::gameplay::read_model::diagnostics::SettlementStockEntry {
                    resource: test_id("barley_grain"),
                    owned: 4,
                    fetchable_public: 4,
                },
                crate::gameplay::read_model::diagnostics::SettlementStockEntry {
                    resource: test_id("barley_porridge"),
                    owned: 2,
                    fetchable_public: 2,
                },
            ],
        },
        &crate::gameplay::economy::test_resource_catalog(),
        Some(
            &crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView::Coverage(
                food_diagnostics_fixture(),
            ),
        ),
        None,
    );

    assert!(meta.contains("Food: Ready "));
    assert!(meta.contains("Stable "));
    assert!(meta.contains("Potential 4"));
    assert!(meta.contains("Emergency 6"));
    assert!(meta.contains("Barley Sheaf 6/6"));
    assert!(meta.contains("Barley Grain 4/4"));
    assert!(meta.contains("Barley Porridge 2/2"));
}

#[test]
fn stock_summary_meta_reports_output_food_separately_from_storage_ready_food() {
    let mut food = food_diagnostics_fixture();
    food.fresh_owned = 0;
    food.fetchable_ready_owned = 0;
    food.total_ready_owned = 2;
    food.convertible_owned = 0;
    food.convertible_meal_value = 0;
    food.practical_stable_convertible_owned = 0;
    food.practical_stable_convertible_meal_value = 0;
    food.emergency_owned = 0;
    food.ready_coverage_days_tenths = 0;
    food.survival_coverage_days_tenths = 0;
    food.stranded_output_ready_owned = 2;

    let meta = crate::gameplay::read_model::hud::format_summary_meta_text(
        &crate::gameplay::read_model::diagnostics::SettlementStockSummaryView::Settlement {
            stock: Vec::new(),
        },
        &crate::gameplay::economy::test_resource_catalog(),
        Some(&crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView::Coverage(food)),
        None,
    );

    assert!(meta.contains("Food: Ready 0/4; Stable 0/2; Output 2"));
}

#[test]
fn stock_summary_meta_reports_storage_blocked_pending_food_compactly() {
    let mut food = food_diagnostics_fixture();
    food.fresh_owned = 0;
    food.fetchable_ready_owned = 0;
    food.total_ready_owned = 2;
    food.convertible_owned = 0;
    food.convertible_meal_value = 0;
    food.practical_stable_convertible_owned = 0;
    food.practical_stable_convertible_meal_value = 0;
    food.emergency_owned = 0;
    food.ready_coverage_days_tenths = 0;
    food.survival_coverage_days_tenths = 0;
    food.pending_ready_to_unload_owned = 2;
    food.blocker = Some(
        crate::gameplay::read_model::diagnostics::FoodBlocker::ReadyMealsBlocked(
            crate::gameplay::read_model::diagnostics::ReadyMealAccessBlocker {
                stranded_output_owned: 0,
                pending_ready_to_unload_owned: 2,
                storage: Some(
                    crate::gameplay::read_model::diagnostics::StorageConstraint::PublicStorageFull,
                ),
            },
        ),
    );

    let meta = crate::gameplay::read_model::hud::format_summary_meta_text(
        &crate::gameplay::read_model::diagnostics::SettlementStockSummaryView::Settlement {
            stock: Vec::new(),
        },
        &crate::gameplay::economy::test_resource_catalog(),
        Some(&crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView::Coverage(food)),
        None,
    );

    assert!(meta.contains(
        "Food: Ready 0/4; Stable 0/2; Pending 2; Next storage full blocks unloading ready meals"
    ));
}

#[test]
fn stock_summary_meta_reports_food_processing_guidance() {
    let mut food = food_diagnostics_fixture();
    food.fresh_owned = 0;
    food.fetchable_ready_owned = 0;
    food.total_ready_owned = 0;
    food.emergency_owned = 0;
    food.ready_coverage_days_tenths = 0;
    food.survival_coverage_days_tenths = 0;
    food.blocker = Some(crate::gameplay::read_model::diagnostics::FoodBlocker::Conversion(
        crate::gameplay::read_model::diagnostics::FoodConversionBlocker {
            source_resource: test_id("barley_grain"),
            next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            kind: crate::gameplay::read_model::diagnostics::FoodConversionBlockerKind::ProcessingReady,
        },
    ));

    let meta = crate::gameplay::read_model::hud::format_summary_meta_text(
        &crate::gameplay::read_model::diagnostics::SettlementStockSummaryView::Settlement {
            stock: Vec::new(),
        },
        &crate::gameplay::economy::test_resource_catalog(),
        Some(&crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView::Coverage(food)),
        None,
    );

    assert!(
        meta.contains(
            "Food: Ready 0/4; Stable 0/2; Potential 4; Next Barley Grain ready for food processing"
        ),
        "{meta}"
    );
}

#[test]
fn stock_summary_meta_reports_raw_only_potential_without_ready_food() {
    let mut food = food_diagnostics_fixture();
    food.fresh_owned = 0;
    food.fetchable_ready_owned = 0;
    food.total_ready_owned = 0;
    food.emergency_owned = 0;
    food.ready_coverage_days_tenths = 0;
    food.survival_coverage_days_tenths = 0;

    let meta = crate::gameplay::read_model::hud::format_summary_meta_text(
        &crate::gameplay::read_model::diagnostics::SettlementStockSummaryView::Settlement {
            stock: Vec::new(),
        },
        &crate::gameplay::economy::test_resource_catalog(),
        Some(&crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView::Coverage(food)),
        None,
    );

    assert!(meta.contains("Food: Ready 0/4; Stable 0/2; Potential 4"));
    assert!(!meta.contains("Output "));
    assert!(!meta.contains("Pending "));
}

#[test]
fn stock_summary_meta_reports_compact_exploration_progress_without_hidden_locations() {
    let meta = crate::gameplay::read_model::hud::format_summary_meta_text(
        &crate::gameplay::read_model::diagnostics::SettlementStockSummaryView::Settlement {
            stock: Vec::new(),
        },
        &crate::gameplay::economy::test_resource_catalog(),
        None,
        Some(
            &crate::gameplay::read_model::diagnostics::ExplorationProgressView {
                discovered_cells: 12,
                total_cells: 64,
                visible_cells: 3,
            },
        ),
    );

    assert!(meta.contains("Explore: 12/64 discovered; Visible 3"));
    assert!(!meta.contains("(3, 4)"));
    assert!(!meta.contains("Berry Bush"));
}

#[test]
fn bootstrapped_settlement_overview_body_stays_brief() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world).unwrap();
    let diagnostics = collect_settlement_diagnostics_snapshot(world, Some(settlement));
    let overview_view = with_inspection_projection_queries(world, |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });
    let overview = format_test_settlement_overview_body(world, &overview_view);

    assert_eq!(overview.lines().count(), 10);
    assert!(overview.starts_with("Growth: "));
    assert!(overview.contains("Growth: "));
    assert!(overview.contains("Next: "));
    assert!(overview.contains("Home: "));
    assert!(!overview.contains("Date: "));
    assert!(overview.contains("Winter reserve: "));
    assert!(overview.contains("Food: "));
    assert!(overview.contains("Food blocker: "));
    assert!(overview.contains("Sleep debt: "));
    assert!(overview.contains("Sleep capacity: "));
    assert!(overview.contains("Forestry: "));
    assert!(!overview.contains("Source mix: "));
    assert!(overview.contains("Missing: "));
}

#[test]
fn compact_hud_copy_avoids_missing_glyph_separators() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);
    let summary = build_summary_text(&diagnostics);
    let meta = build_summary_meta_text(&diagnostics);
    let warning = format_warning_banner_text(&build_warning_banner_view(&diagnostics));
    let overview_view = with_inspection_projection_queries(world, |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });
    let overview = format_test_settlement_overview_body(world, &overview_view);
    let unlock_state = world
        .get::<SettlementUnlockState>(settlement.unwrap())
        .unwrap();
    let recipe_catalog = world
        .resource::<crate::gameplay::crafting::RecipeCatalog>()
        .clone();
    let construction_catalog = world.resource::<ConstructionCatalog>().clone();
    let recommended_unlock = recommended_unlock_definition(unlock_state).unwrap();
    let unlock_copy = {
        let view = crate::gameplay::ui::diagnostics::collect_unlock_card_view(
            &recipe_catalog,
            Some(&construction_catalog),
            recommended_unlock,
            UnlockCardPosture::Recommended,
        );
        crate::gameplay::ui::diagnostics::formatting::format_unlock_card_text(&view)
    };
    let build_copy = build_card_summary(building_kind("hut"), BuildCardState::Ready);

    for text in [summary, meta, warning, overview, unlock_copy, build_copy] as [String; 6] {
        assert!(!text.contains('•'));
    }
}

#[test]
fn settlement_overview_mentions_blocked_work_summary_when_present() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world).unwrap();
    let mut diagnostics = collect_settlement_diagnostics_snapshot(world, Some(settlement));
    diagnostics.blocked_jobs = BlockedJobSummary {
        total: 2,
        families: vec![],
        top_reasons: vec![BlockedJobReasonSummary {
            blocker: JobBlocker::RouteUnavailable {
                source: JobEndpoint::AnyPublicStorage,
                destination: JobEndpoint::AnyPublicStorage,
            },
            label: "Route unavailable".to_string(),
            count: 2,
        }],
    };
    let overview_view = with_inspection_projection_queries(world, |queries| {
        collect_settlement_overview_view(queries, &diagnostics)
    });
    let overview = format_test_settlement_overview_body(world, &overview_view);

    assert!(overview.contains("Blocked work: 2 blocked; top blocker Route unavailable."));
}

#[test]
fn bootstrapped_warning_text_stays_on_one_line() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);
    let warning = build_warning_banner_view(&diagnostics);
    let warning_text = format_warning_banner_text(&warning);

    assert!(matches!(warning, WarningBannerView::Warnings { .. }));
    assert!(!warning_text.contains('\n'));
}

#[test]
fn bootstrapped_settlement_diagnostics_snapshot_exposes_typed_stock_and_alerts() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);

    assert_eq!(diagnostics.unlock_count, Some(0));
    assert!(diagnostics.growth_status.is_some());
    assert!(
        diagnostics
            .stock
            .iter()
            .any(|entry| entry.resource == test_id("sticks") && entry.owned > 0)
    );
    assert!(
        !diagnostics.alerts.is_empty(),
        "bootstrapped settlement should have at least one alert"
    );
    assert!(diagnostics.economy.is_some());
}

#[test]
fn bootstrapped_panel_views_expose_typed_summary_and_target_sections() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);

    let summary = collect_summary_view(&diagnostics);
    let stock = collect_stock_summary_view(&diagnostics);
    let targets = collect_target_summary_view(&diagnostics);

    let (population, _simulation_speed, unlock_count) = expect_settlement_summary(summary);
    assert_eq!(population, diagnostics.population);
    assert_eq!(unlock_count, SettlementUnlockCountView::Count(0));

    let stock = expect_settlement_stock(stock);
    assert!(
        stock
            .iter()
            .any(|entry| entry.resource == test_id("sticks"))
    );

    let economy = expect_target_summary_economy(targets);
    assert!(matches!(
        economy.shortages,
        SettlementShortagesView::Entries(_)
    ));
    assert!(matches!(
        economy.food,
        SettlementFoodCoverageView::Coverage(_)
    ));
    assert_eq!(economy.forestry.map(|view| view.priority), Some(1));
    assert!(economy.pending_timber_recovery.is_none());
}

#[test]
fn diagnostics_snapshot_reports_pending_timber_recovery_separately_from_live_sources() {
    let mut fixture = UiHudFixture::new();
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

    let settlement = fixture.settlement();
    let diagnostics =
        collect_settlement_diagnostics_snapshot(fixture.world_mut(), Some(settlement));
    let economy = diagnostics
        .economy
        .expect("fixture settlement should expose economy diagnostics");
    let pending = economy
        .pending_timber_recovery
        .expect("pending timber should surface in economy diagnostics");

    assert_eq!(pending.tree_count, 1);
    assert_eq!(pending.wood_yield, 2);
    assert_eq!(
        pending.next_recovery,
        GameTime::new(1, Season::Autumn, 8, 0)
    );
    assert!(matches!(
        economy.source_mix,
        crate::gameplay::read_model::diagnostics::SettlementSourceMixView::Empty
            | crate::gameplay::read_model::diagnostics::SettlementSourceMixView::Unavailable
    ));
}

#[test]
fn diagnostics_snapshot_reports_forestry_management_status() {
    let mut fixture = forestry_management_fixture();
    let settlement = fixture.settlement();

    let diagnostics =
        collect_settlement_diagnostics_snapshot(fixture.world_mut(), Some(settlement));
    let economy = diagnostics
        .economy
        .expect("fixture settlement should expose economy diagnostics");
    let forestry = economy
        .forestry
        .expect("forestry status should surface in economy diagnostics");

    assert_eq!(forestry.priority, 3);
    assert_eq!(forestry.tendable_saplings, 1);
    assert_eq!(forestry.live_jobs, 1);
    assert_eq!(forestry.claimed_jobs, 1);
}

#[test]
fn ui_frame_and_inspection_resources_expose_typed_sections_before_formatting() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();

    let frame = collect_ui_frame_read_model(world);
    world.insert_resource(frame.clone());
    let inspection = collect_inspection_hud_view(world);
    let cached_inspection = world.resource::<InspectionHudView>().clone();
    let summary = collect_summary_view(&frame.diagnostics);
    let stock = collect_stock_summary_view(&frame.diagnostics);
    let warning = build_warning_banner_view(&frame.diagnostics);
    let management = &frame.hud.management;

    assert_eq!(
        frame.active_settlement.map(|context| context.entity()),
        frame.diagnostics.settlement
    );
    assert!(matches!(&summary, SettlementSummaryView::Settlement { .. }));
    assert!(matches!(
        &stock,
        SettlementStockSummaryView::Settlement { stock } if !stock.is_empty()
    ));
    assert!(matches!(&warning, WarningBannerView::Warnings { .. }));
    assert_eq!(frame.game_time.season(), Season::Autumn);
    assert_eq!(frame.game_time.season().next(), Season::Winter);
    assert!((frame.game_time.season_progress() - 0.0).abs() < f32::EPSILON);
    assert!(matches!(
        &management.unlock_status,
        SettlementUnlockStatusView::Recommended(_)
    ));
    assert!(matches!(
        &management.target_summary,
        SettlementTargetSummaryView::Economy(_)
    ));
    assert!(matches!(
        &inspection.panel.chrome,
        InspectionPanelChrome::Idle
    ));
    assert_eq!(inspection.panel.document.title, "Inspect");
    assert_eq!(
        inspection
            .panel
            .document
            .sections
            .first()
            .and_then(|section| section.title.as_deref()),
        Some("Overview")
    );
    assert_eq!(cached_inspection, inspection);
}

#[test]
fn summary_warning_banner_uses_chip_sizing() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let mut query = world.query_filtered::<&Node, With<WarningBanner>>();
    let node = query.single(world).unwrap();

    assert_eq!(node.width, Val::Auto);
    assert_eq!(node.max_width, percent(100));
    assert_eq!(node.align_self, AlignSelf::FlexStart);
}

#[test]
fn season_panel_reports_current() {
    let mut app = bootstrapped_gameplay_app();
    let config = test_config();

    // Set GameTime to Winter, mid-season
    app.world_mut()
        .insert_resource(GameTime::new(1, Season::Winter, 15, 12));
    app.world_mut().insert_resource(config);

    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert_eq!(
        world.resource::<UiFrameReadModel>().hud.text.season_current,
        "Day 15 of Winter, Year 1"
    );
    assert_eq!(
        season_icon_path(world),
        std::path::PathBuf::from("icons/seasons/winter.png")
    );
    assert!(!has_text_binding_widget(world, UI_TEXT_SEASON_CURRENT));
}

#[test]
fn season_panel_loads_current_season_icon() {
    let mut app = bootstrapped_gameplay_app();
    let config = test_config();

    app.world_mut()
        .insert_resource(GameTime::new(1, Season::Winter, 15, 12));
    app.world_mut().insert_resource(config);

    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert_eq!(
        season_icon_path(world),
        std::path::PathBuf::from("icons/seasons/winter.png")
    );
}

#[test]
fn season_panel_reports_current_simulation_speed() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert_eq!(text_for_binding(world, UI_TEXT_SIMULATION_SPEED), "1x");

    world.resource_mut::<Time<Virtual>>().pause();
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert_eq!(text_for_binding(world, UI_TEXT_SIMULATION_SPEED), "||");
}

#[test]
fn season_panel_progress_fill_tracks_fraction_complete() {
    let mut app = bootstrapped_gameplay_app();
    let config = test_config();

    // Set GameTime to Summer, 75% through the season
    // Day 23 of 30 = ~76.7% through season
    app.world_mut()
        .insert_resource(GameTime::new(1, Season::Summer, 23, 12));
    app.world_mut().insert_resource(config);

    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let fill = world
        .query_filtered::<&Node, With<SeasonProgressFill>>()
        .single(world)
        .unwrap();

    // Progress should be around 75% (day 22.5 of 30)
    assert!(
        matches!(fill.width, Val::Percent(width) if (width - 75.0).abs() < 5.0),
        "{fill:?}"
    );
}

#[test]
fn grouped_text_bindings_refresh_all_hud_text_sections() {
    let mut app = bootstrapped_gameplay_app();
    let config = test_config();

    app.world_mut()
        .insert_resource(GameTime::new(3, Season::Spring, 4, 8));
    app.world_mut().insert_resource(config);
    run_update_step_with_runtime_invariants(&mut app);

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let summary = text_for_binding(world, UI_TEXT_SUMMARY);
    let summary_meta = world
        .resource::<UiFrameReadModel>()
        .hud
        .text
        .summary_meta
        .clone();
    let tech_title = text_for_binding(world, MANAGEMENT_TEXT_TECH_TITLE);
    let warning = text_for_binding(world, UI_TEXT_WARNING);
    let season = world
        .resource::<UiFrameReadModel>()
        .hud
        .text
        .season_current
        .clone();
    let speed = text_for_binding(world, UI_TEXT_SIMULATION_SPEED);
    let unlock_status = text_for_binding(world, MANAGEMENT_TEXT_UNLOCK_STATUS);

    assert!(summary.contains("villagers"));
    assert!(!summary.contains("unlocks"));
    assert!(summary_meta.starts_with("Stock (owned/fetchable):"));
    assert!(tech_title.starts_with("Tech "));
    assert!(tech_title.contains("/10"));
    assert!(!warning.is_empty());
    assert_eq!(season, "Day 4 of Spring, Year 3");
    assert_eq!(speed, "1x");
    assert!(unlock_status.contains("First unlock:") || unlock_status.contains("live"));
    assert_eq!(
        season_icon_path(world),
        std::path::PathBuf::from("icons/seasons/spring.png")
    );
    assert!(!has_text_binding_widget(world, UI_TEXT_SEASON_CURRENT));
}

#[test]
fn field_summary_binding_reports_stage_seed_and_harvest_outlook() {
    let mut fixture = UiHudFixture::new();
    fixture.season(Season::Spring, 0);
    fixture.stock(test_id("barley_grain"), 1, 1);
    let settlement = fixture.settlement();
    spawn_barley_field(
        fixture.world_mut(),
        settlement,
        FieldLifecycleStage::Prepared,
        Season::Spring,
    );
    spawn_barley_field(
        fixture.world_mut(),
        settlement,
        FieldLifecycleStage::Harvestable,
        Season::Spring,
    );

    let frame = fixture.frame_read_model();
    let farming = frame
        .diagnostics
        .farming
        .expect("field diagnostics should surface farming data");

    assert_eq!(farming.active_fields, 2);
    assert_eq!(farming.harvest_ready_fields, 1);
    assert_eq!(farming.crop_mix.len(), 1);
    assert_eq!(farming.crop_mix[0].label, "Barley");
    assert_eq!(farming.crop_mix[0].field_count, 2);
    assert!(
        farming
            .stage_counts
            .iter()
            .any(|entry| entry.stage == FieldLifecycleStage::Prepared && entry.field_count == 1)
    );
    assert!(
        farming
            .stage_counts
            .iter()
            .any(|entry| entry.stage == FieldLifecycleStage::Harvestable && entry.field_count == 1)
    );

    let field_summary = frame.hud.text.field_summary;
    assert!(field_summary.contains("Fields: 2 active, 1 harvest-ready."));
    assert!(field_summary.contains("Crops: Barley x2"));
    assert!(field_summary.contains("Stages: 1 Prepared, 1 Harvestable"));
    assert!(field_summary.contains("Next: 1 Sowing, 1 Harvesting"));
    assert!(field_summary.contains("Seeds: Barley Grain 3 short (1 public, 0 food-held)"));
}

#[test]
fn field_summary_binding_reports_field_work_planning_drift() {
    let mut fixture = UiHudFixture::new();
    fixture
        .season(Season::Spring, 0)
        .stock(test_id("primitive_spud"), 1, 1);
    let settlement = fixture.settlement();
    let field = spawn_barley_field(
        fixture.world_mut(),
        settlement,
        FieldLifecycleStage::Prepared,
        Season::Spring,
    );
    let jobs = install_missing_seed_field_work_planning(&mut fixture, field);

    let initial = fixture.frame_read_model();
    assert!(
        initial
            .hud
            .text
            .field_summary
            .contains("Planning: 4 source cells, 0 ready, 4 blocked, clean, live jobs aligned")
    );

    let job = jobs[0];
    fixture
        .world_mut()
        .entity_mut(job)
        .insert(crate::gameplay::jobs::FieldWorkCell::new(
            GridPosition::new(9, 9),
        ));
    fixture
        .world_mut()
        .resource_mut::<crate::gameplay::jobs::DirtySettlementJobFamilies>()
        .mark_field_work_dirty(settlement);

    let mismatched = fixture.frame_read_model();
    assert!(
        mismatched
            .hud
            .text
            .field_summary
            .contains("Planning: 4 source cells, 0 ready, 4 blocked, dirty, live jobs drifted")
    );
}

fn missing_seed_planning_cells() -> [GridPosition; 4] {
    [
        GridPosition::new(2, 2),
        GridPosition::new(3, 2),
        GridPosition::new(2, 3),
        GridPosition::new(3, 3),
    ]
}

fn missing_seed_field_work_row(
    field: Entity,
    target_cell: GridPosition,
) -> crate::gameplay::jobs::FieldWorkPlanningRow {
    crate::gameplay::jobs::FieldWorkPlanningRow {
        field,
        crop: CropId::from_authored_key("barley"),
        crop_label: "Barley".into(),
        field_label: "Barley Field".into(),
        target_cell,
        area: 1,
        footprint: FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2)),
        lifecycle_stage: FieldLifecycleStage::Prepared,
        seasonal_work: FieldSeasonalWorkState::new(Season::Spring),
        harvest_state: FieldHarvestState::default(),
        seed_resource: test_id("barley_grain"),
        seed_per_cell: 1,
        seed_required: 1,
        seed_public_amount: 0,
        seed_food_protected_amount: 0,
        seed_reserved_amount: 0,
        harvest_resource: test_id("barley_sheaf"),
        harvest_storage_available_capacity: 0,
        yield_per_cell: 6,
        next_step: Some(FieldWorkStep::Sowing),
        work_duration: Some(GameTimeDuration::from_hours_f32(0.5)),
        required_tool: Some(test_id("primitive_spud")),
        required_tool_public_amount: Some(1),
    }
}

fn install_missing_seed_field_work_planning(
    fixture: &mut UiHudFixture,
    field: Entity,
) -> Vec<Entity> {
    let settlement = fixture.settlement();
    let (summary, resource_targets, labor_priorities, unlock_state) = {
        let world = fixture.world();
        let settlement_entity = world.entity(settlement);
        (
            settlement_entity
                .get::<SettlementStorageSummary>()
                .expect("fixture settlement should have storage summary")
                .clone(),
            settlement_entity
                .get::<SettlementResourceTargets>()
                .expect("fixture settlement should have resource targets")
                .clone(),
            settlement_entity
                .get::<SettlementLaborPriorities>()
                .expect("fixture settlement should have labor priorities")
                .clone(),
            settlement_entity
                .get::<SettlementUnlockState>()
                .expect("fixture settlement should have unlock state")
                .clone(),
        )
    };
    let mut snapshot = crate::gameplay::jobs::SettlementJobsPlanningSnapshot::empty(
        None,
        summary,
        resource_targets,
        labor_priorities,
        unlock_state,
    );
    snapshot.has_public_storage = true;
    snapshot.field_work = crate::gameplay::jobs::SettlementFieldWorkSnapshot {
        current_season: Season::Spring,
        has_public_storage: true,
        source_cell_count: missing_seed_planning_cells().len(),
        rows: missing_seed_planning_cells()
            .into_iter()
            .map(|cell| missing_seed_field_work_row(field, cell))
            .collect(),
    };
    fixture.install_jobs_planning_snapshot(snapshot);

    missing_seed_planning_cells()
        .into_iter()
        .map(|cell| {
            let job = fixture.job("Field Work", JobKind::FieldWork);
            fixture.world_mut().entity_mut(job).insert((
                JobLifecycle::Blocked,
                JobSource(JobEndpoint::Entity(field)),
                JobDestination(JobEndpoint::None),
                JobWorkAmount(12),
                JobResourceAmount {
                    resource: test_id("barley_grain"),
                    amount: 1,
                },
                FieldWorkStep::Sowing,
                crate::gameplay::jobs::FieldWorkCell::new(cell),
                JobBlockedBy(JobBlocker::SourceDepleted {
                    source: JobEndpoint::AnyPublicStorage,
                }),
            ));
            job
        })
        .collect()
}

fn spawn_barley_field(
    world: &mut World,
    settlement: Entity,
    stage: FieldLifecycleStage,
    season: Season,
) -> Entity {
    let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
    world
        .spawn((
            Name::new("Summary Barley Field"),
            CultivatedField,
            FieldCrop(CropId::from_authored_key("barley")),
            footprint.clone(),
            FieldCellStates::from_footprint(&footprint, season),
            stage,
            FieldSeasonalWorkState::new(season),
            FieldHarvestState::default(),
            BelongsToSettlement(settlement),
        ))
        .id()
}

#[test]
fn summary_panel_uses_structured_resource_chips_in_stock_order() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let expected = expect_settlement_stock(collect_stock_summary_view(
        &world.resource::<UiFrameReadModel>().diagnostics,
    ))
    .into_iter()
    .map(|entry| entry.resource)
    .collect::<Vec<_>>();

    assert_eq!(visible_summary_stock_chip_resources(world), expected);
    assert!(!has_text_binding_widget(world, UI_TEXT_SUMMARY_META));
}

#[test]
fn summary_panel_omits_labels_for_high_value_resources_with_bespoke_icons() {
    let mut app = bootstrapped_gameplay_app();
    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    app.world_mut()
        .get_mut::<crate::gameplay::settlement::SettlementStorageSummary>(settlement)
        .unwrap()
        .set(
            test_id("raw_fish"),
            crate::gameplay::settlement::ResourceSummary {
                total_owned: 2,
                fetchable_public: 3,
                reserved_or_committed: 0,
            },
        );
    app.world_mut()
        .get_mut::<crate::gameplay::settlement::SettlementStorageSummary>(settlement)
        .unwrap()
        .set(
            test_id("sticks"),
            crate::gameplay::settlement::ResourceSummary {
                total_owned: 4,
                fetchable_public: 4,
                reserved_or_committed: 0,
            },
        );
    app.world_mut()
        .get_mut::<crate::gameplay::settlement::SettlementStorageSummary>(settlement)
        .unwrap()
        .set(
            test_id("wooden_harpoon"),
            crate::gameplay::settlement::ResourceSummary {
                total_owned: 1,
                fetchable_public: 1,
                reserved_or_committed: 0,
            },
        );

    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert_eq!(summary_stock_chip_text(world, test_id("raw_fish")), "2/3");
    assert_eq!(summary_stock_chip_text(world, test_id("sticks")), "4/4");
    assert_eq!(
        summary_stock_chip_text(world, test_id("wooden_harpoon")),
        "1/1"
    );
}

#[test]
fn summary_panel_keeps_placeholder_resources_visible_with_fallback_labels() {
    let mut app = bootstrapped_gameplay_app();
    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    let apples = test_id("apples");
    app.world_mut()
        .get_mut::<crate::gameplay::settlement::SettlementStorageSummary>(settlement)
        .unwrap()
        .set(
            apples,
            crate::gameplay::settlement::ResourceSummary {
                total_owned: 6,
                fetchable_public: 7,
                reserved_or_committed: 0,
            },
        );

    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert!(
        visible_summary_stock_chip_resources(world).contains(&apples),
        "placeholder resources should stay visible in the shared stock summary"
    );
    assert_eq!(summary_stock_chip_text(world, apples), "Apples 6/7");
}
