use super::*;
use crate::gameplay::testing::perturbation::GameplayPerturbationHarness;

fn place_building_through_ui(app: &mut App, building: BuildingContentId) -> GridPosition {
    hud::click_launcher_button(app, MANAGEMENT_PANEL_BUILD);
    let button = hud::build_action_button_entity(app.world_mut(), building.clone());
    UiInteractionDriver::new(app).click_ui_target(button);

    let build_cursor = presentation::find_buildable_window_position(app.world_mut(), building);
    let mut driver = UiInteractionDriver::new(app);
    driver
        .set_cursor_position(build_cursor)
        .run_world_hover_pass();
    let anchor = driver
        .world()
        .resource::<UiState>()
        .build_preview_hover
        .anchor()
        .expect("hovering a buildable location should resolve an anchor");

    driver.press_primary_mouse_button().run_world_click_pass();
    drop(driver);
    run_fixed_steps(app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(app);
    anchor
}

fn building_entity_at_anchor(
    app: &mut App,
    kind: BuildingContentId,
    anchor: GridPosition,
) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &GridPosition, &Building)>()
        .iter(world)
        .find(|(_, position, building)| **position == anchor && *building.content_id() == kind)
        .map(|(entity, _, _)| entity)
        .expect("expected a building at the requested anchor")
}

fn public_storage_resource_amount(app: &mut App, settlement: Entity, resource: ResourceId) -> u32 {
    let world = app.world_mut();
    world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::economy::Inventory,
            &crate::gameplay::economy::StorageAccess,
        )>()
        .iter(world)
        .filter(|(belongs_to, _, access)| {
            belongs_to.settlement() == settlement
                && **access == crate::gameplay::economy::StorageAccess::Public
        })
        .map(|(_, inventory, _)| inventory.amount(resource))
        .sum()
}

#[test]
fn guided_progression_builds_the_seeded_campfire() {
    let mut fixture = GuidedAutonomyFixture::progression();
    let probe = run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    );

    probe.expect_campfire_completed();

    let anchor = {
        let world = fixture.app.world_mut();
        world
            .query::<(&GridPosition, &Building)>()
            .iter(world)
            .find(|(_, building)| *building.content_id() == building_content_id("campfire"))
            .map(|(pos, _)| *pos)
            .expect("seeded campfire should exist")
    };
    let _campfire = building_entity_at_anchor(&mut fixture.app, building_kind("campfire"), anchor);
}

#[test]
fn guided_progression_completes_prepare_food_recipe() {
    let mut fixture = GuidedAutonomyFixture::progression();
    let probe = run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    );

    probe.expect_ready_food_stocked();
}

#[test]
fn guided_opening_starts_with_ready_meals_and_no_stocked_grain_chain_food() {
    let mut fixture = GuidedAutonomyFixture::opening();
    run_update_step_with_runtime_invariants(&mut fixture.app);

    let snapshot = crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
        fixture.app.world_mut(),
    );
    assert_eq!(
        public_storage_resource_amount(&mut fixture.app, fixture.settlement, test_id("dried_fish")),
        8
    );
    assert_eq!(
        public_storage_resource_amount(&mut fixture.app, fixture.settlement, test_id("dried_meat")),
        4
    );
    assert_eq!(
        public_storage_resource_amount(
            &mut fixture.app,
            fixture.settlement,
            test_id("barley_sheaf"),
        ),
        0
    );
    assert_eq!(
        public_storage_resource_amount(
            &mut fixture.app,
            fixture.settlement,
            test_id("barley_grain"),
        ),
        0
    );
    assert_eq!(
        public_storage_resource_amount(
            &mut fixture.app,
            fixture.settlement,
            test_id("barley_porridge"),
        ),
        0
    );
    assert!(
        snapshot
            .frame
            .diagnostics
            .alert_context
            .is_some_and(|context| context.fetchable_food > 0),
        "guided opening should start with fetchable ready food instead of blocked potential only: {snapshot:?}"
    );
    assert!(
        !snapshot
            .frame
            .diagnostics
            .alerts
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood),
        "guided opening should not start in a no-edible-food state: {snapshot:?}"
    );
}

#[test]
fn guided_progression_food_restock_refreshes_stock_summary_and_clears_alerts() {
    let mut fixture = GuidedAutonomyFixture::progression();
    run_update_step_with_runtime_invariants(&mut fixture.app);

    let before = crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
        fixture.app.world_mut(),
    );
    let InspectionContentView::SettlementOverview(before_overview) = &before.inspection_content
    else {
        panic!("guided progression should start from the settlement overview");
    };
    assert!(
        before
            .frame
            .diagnostics
            .alerts
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood)
    );
    assert!(matches!(
        &before_overview.attention,
        SettlementOverviewAttentionView::Alert(alert)
            if alert.kind == SettlementAlertKind::NoReadyFood
    ));
    assert!(
        before
            .frame
            .diagnostics
            .alert_context
            .is_some_and(|context| context.fetchable_food == 0),
        "cleared guided progression setup should begin without fetchable food: {before:?}"
    );

    run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    )
    .expect_ready_food_stocked();

    let after = crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
        fixture.app.world_mut(),
    );
    let InspectionContentView::SettlementOverview(after_overview) = &after.inspection_content
    else {
        panic!("guided progression should settle back onto the settlement overview");
    };
    assert!(
        !after
            .frame
            .diagnostics
            .alerts
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood),
        "guided progression should clear the no-food alert after cooking restocks edible food: {after:?}"
    );
    assert!(
        !matches!(
            &after_overview.attention,
            SettlementOverviewAttentionView::Alert(alert)
                if alert.kind == SettlementAlertKind::NoReadyFood
        ),
        "settlement overview attention should clear the no-food warning after restock: {after:?}"
    );
    assert!(
        after
            .frame
            .diagnostics
            .alert_context
            .is_some_and(|context| context.fetchable_food > 0),
        "guided progression should surface edible food through the refreshed alert context after restock: {after:?}"
    );
}

#[test]
fn guided_opening_perturbation_harness_surfaces_food_stockout_in_ui_snapshots() {
    let mut harness = GameplayPerturbationHarness::guided_opening()
        .with_setup(crate::gameplay::testing::autonomy::configure_guided_autonomy_scenario);

    harness
        .mutate_player_named(
            "clear settlement food stock",
            crate::gameplay::testing::autonomy::clear_settlement_food_stock,
        )
        .advance_seconds(1);

    let snapshot = harness.assert_player_read_model_consistent();

    assert_eq!(
        snapshot.alert_context.map(|context| context.fetchable_food),
        Some(0)
    );
    assert!(
        snapshot
            .alerts
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood),
        "guided opening should surface a no-food alert after a scripted stockout: {snapshot:?}"
    );
    assert!(
        snapshot.jobs.iter().any(|job| job.kind == JobKind::Harvest),
        "guided opening should keep harvest jobs visible after a scripted stockout: {snapshot:?}"
    );
    assert!(
        snapshot
            .trace
            .iter()
            .any(|entry| entry.contains("clear settlement food stock")),
        "shared perturbation harness should record the scripted stockout: {snapshot:?}"
    );
}

#[test]
fn guided_opening_perturbation_harness_explains_blocked_missing_tool_work() {
    let mut harness = GameplayPerturbationHarness::guided_opening()
        .with_setup(crate::gameplay::testing::autonomy::configure_guided_autonomy_scenario);

    harness.mutate_player_named("inject missing-tool harvest blocker", |app, settlement| {
        let blocker = crate::gameplay::jobs::JobBlocker::MissingTool {
            tool: test_id("stone_axe"),
        };
        app.world_mut().spawn((
            crate::gameplay::settlement::SettlementJobBundle::new(
                "Blocked timber harvest",
                settlement,
            ),
            JobKind::Harvest,
            crate::gameplay::jobs::JobLifecycle::Blocked,
            crate::gameplay::jobs::JobBlockedBy(blocker),
            crate::gameplay::jobs::JobBlockerWakeups::for_blocker(blocker),
        ));
    });

    let snapshot = harness.assert_player_read_model_consistent();
    let read_model_snapshot =
        crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
            harness.world_mut(),
        );
    let InspectionContentView::SettlementOverview(overview) =
        &read_model_snapshot.inspection_content
    else {
        panic!("guided opening should stay on the settlement overview");
    };

    assert!(
        snapshot.read_model.diagnostics.blocked_jobs.total > 0,
        "guided opening should report blocked work after the missing-tool perturbation: {snapshot:?}"
    );
    assert_eq!(
        snapshot
            .read_model
            .diagnostics
            .blocked_jobs
            .top_reasons
            .first()
            .map(|reason| reason.label.as_str()),
        Some("Missing Axes")
    );
    assert!(
        overview
            .blocked_work
            .as_deref()
            .is_some_and(|blocked_work| blocked_work.contains("Missing")),
        "settlement overview should explain the missing-tool blocker: {read_model_snapshot:?}"
    );
    assert!(
        snapshot
            .trace
            .iter()
            .any(|entry| entry.contains("inject missing-tool harvest blocker")),
        "shared perturbation harness should record the missing-tool blocker injection: {snapshot:?}"
    );
}

#[test]
fn guided_progression_keeps_follow_up_build_placement_usable() {
    let mut fixture = GuidedAutonomyFixture::progression();
    run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    )
    .expect_ready_food_stocked();
    queue_follow_up_storage_hut(&mut fixture.app, fixture.settlement);

    let diagnostics = collect_build_placement_snapshot(
        fixture.app.world_mut(),
        fixture.settlement,
        building_kind("storage_hut"),
        FOLLOW_UP_STORAGE_HUT_ANCHOR,
    );
    assert!(
        diagnostics.site == ScenarioBuildSitePresence::Present,
        "follow-up storage hut site was not queued: {diagnostics:?}"
    );
    assert!(
        diagnostics.build_queue == ScenarioBuildQueueState::ContainsBuilding,
        "follow-up storage hut missing from build queue: {diagnostics:?}"
    );
}

#[test]
fn runtime_placed_storage_hut_queues_and_spawns_a_site_in_guided_opening() {
    let mut fixture = GuidedAutonomyFixture::opening();
    queue_follow_up_storage_hut(&mut fixture.app, fixture.settlement);

    let diagnostics = collect_build_placement_snapshot(
        fixture.app.world_mut(),
        fixture.settlement,
        building_kind("storage_hut"),
        FOLLOW_UP_STORAGE_HUT_ANCHOR,
    );
    assert!(
        diagnostics.site == ScenarioBuildSitePresence::Present,
        "follow-up storage hut site was not queued in guided opening: {diagnostics:?}"
    );
    assert!(
        diagnostics.build_queue == ScenarioBuildQueueState::ContainsBuilding,
        "follow-up storage hut missing from build queue in guided opening: {diagnostics:?}"
    );
}

#[test]
fn runtime_placed_storage_hut_completes_after_opening_progression() {
    let mut fixture = GuidedAutonomyFixture::progression();
    run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    )
    .expect_ready_food_stocked();
    seed_follow_up_build_food_buffer(&mut fixture.app);
    queue_follow_up_storage_hut(&mut fixture.app, fixture.settlement);

    assert_runtime_placed_building_completes_with_spec(
        &mut fixture.app,
        fixture.settlement,
        follow_up_storage_hut_completion_spec(),
    );
    seed_public_storage_resource(&mut fixture.app, test_id("cooked_fish"), 32);

    assert_storage_hut_usable_by_ai(
        &mut fixture.app,
        fixture.settlement,
        FOLLOW_UP_STORAGE_HUT_ANCHOR,
    );
}

#[test]
fn guided_progression_unlock_build_completion_refreshes_hud_and_inspection_views() {
    let mut fixture = GuidedAutonomyFixture::progression();
    run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    )
    .expect_ready_food_stocked();
    seed_follow_up_build_food_buffer(&mut fixture.app);

    let before_unlock =
        crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
            fixture.app.world_mut(),
        );
    assert_eq!(
        before_unlock
            .frame
            .hud
            .management
            .action(&management_build_action_id(building_kind("crafters_hut"),))
            .expect("guided progression should expose the crafter hut build card")
            .tone,
        crate::gameplay::read_model::hud::HudActionTone::Disabled
    );

    hud::click_launcher_button(&mut fixture.app, MANAGEMENT_PANEL_TECH);
    let unlock_button =
        hud::unlock_action_button_entity(fixture.app.world_mut(), PRIMITIVE_CRAFTING);
    UiInteractionDriver::new(&mut fixture.app).click_ui_target(unlock_button);
    run_fixed_steps(&mut fixture.app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut fixture.app);

    let after_unlock = crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
        fixture.app.world_mut(),
    );
    assert_eq!(
        after_unlock.frame.diagnostics.unlock_count,
        Some(
            before_unlock
                .frame
                .diagnostics
                .unlock_count
                .expect("guided progression should expose unlock counts")
                + 1
        )
    );
    assert_ne!(
        after_unlock
            .frame
            .hud
            .management
            .action(&management_build_action_id(building_kind("crafters_hut"),))
            .expect("primitive crafting should refresh the crafter hut card")
            .tone,
        crate::gameplay::read_model::hud::HudActionTone::Disabled
    );

    let anchor = place_building_through_ui(&mut fixture.app, building_kind("crafters_hut"));
    assert_runtime_placed_building_completes_with_spec(
        &mut fixture.app,
        fixture.settlement,
        ScenarioBuildCompletionSpec::new(
            building_kind("crafters_hut"),
            anchor,
            test_id("sticks"),
            GuidedProbeWindow::FollowUpStorageCompletionBudget.steps(),
            "crafter's hut missing after guided progression unlock/build inspection journey",
        ),
    );

    let building =
        building_entity_at_anchor(&mut fixture.app, building_kind("crafters_hut"), anchor);
    crate::gameplay::read_model::testing::select_read_model_entity(
        fixture.app.world_mut(),
        Some(building),
    );
    let after_completion =
        crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
            fixture.app.world_mut(),
        );

    let structure = after_completion
        .selected_structure
        .as_ref()
        .expect("completed crafter's hut should project a selected structure");
    assert_eq!(structure.kind(), &building_kind("crafters_hut"));
    assert!(
        structure
            .building()
            .expect("selected structure should be a building after promotion")
            .workstation
            .is_some()
    );

    let InspectionContentView::Building(building_view) = &after_completion.inspection_content
    else {
        panic!("selecting the completed crafter's hut should surface building inspection content");
    };
    assert_eq!(building_view.kind, building_kind("crafters_hut"));
    assert!(building_view.workstation.is_some());
}

#[test]
fn guided_progression_targeted_hidden_resource_surfaces_recipe_work_in_diagnostics() {
    let wooden_harpoon = test_id("wooden_harpoon");
    let mut fixture = GuidedAutonomyFixture::progression();
    run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    )
    .expect_ready_food_stocked();
    seed_follow_up_build_food_buffer(&mut fixture.app);
    seed_public_storage_resource(&mut fixture.app, test_id("cooked_fish"), 32);

    hud::click_launcher_button(&mut fixture.app, MANAGEMENT_PANEL_TECH);
    let unlock_button =
        hud::unlock_action_button_entity(fixture.app.world_mut(), PRIMITIVE_CRAFTING);
    UiInteractionDriver::new(&mut fixture.app).click_ui_target(unlock_button);
    run_fixed_steps(&mut fixture.app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut fixture.app);

    let before = crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world(
        fixture.app.world_mut(),
    );
    assert!(
        !before.hud.text.summary_meta.contains("Harpoons"),
        "guided progression should hide harpoons until the settlement actually has some stock: {before:?}"
    );

    hud::click_launcher_button(&mut fixture.app, MANAGEMENT_PANEL_TARGETS);
    let harpoon_target_button =
        hud::resource_target_adjust_button_entity(fixture.app.world_mut(), wooden_harpoon, 1);
    UiInteractionDriver::new(&mut fixture.app).click_ui_target(harpoon_target_button);
    run_fixed_steps(&mut fixture.app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut fixture.app);

    let after = crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world(
        fixture.app.world_mut(),
    );
    assert_eq!(
        after
            .hud
            .management
            .resource_target_value_text(wooden_harpoon),
        "1"
    );
    let shortages = match &after
        .diagnostics
        .economy
        .as_ref()
        .expect("guided progression should expose economy diagnostics")
        .shortages
    {
        crate::gameplay::read_model::diagnostics::SettlementShortagesView::Met => &[],
        crate::gameplay::read_model::diagnostics::SettlementShortagesView::Entries(entries) => {
            entries.as_slice()
        }
    };
    assert!(
        shortages.iter().any(|entry| {
            entry.shortage.resource == wooden_harpoon && entry.shortage.deficit > 0
        }),
        "targeted harpoons should surface as an active recipe shortage in diagnostics: {after:?}"
    );
}

#[test]
fn guided_progression_unlocks_hunting_places_a_crafters_hut_and_crafts_a_wooden_spear() {
    let mut fixture = GuidedAutonomyFixture::progression();
    run_guided_progression_scenario(
        &mut fixture,
        GuidedProgressionScenarioSpec::economy_functional(),
    )
    .expect_ready_food_stocked();
    seed_follow_up_build_food_buffer(&mut fixture.app);

    hud::click_launcher_button(&mut fixture.app, MANAGEMENT_PANEL_TECH);
    let unlock_button =
        hud::unlock_action_button_entity(fixture.app.world_mut(), PRIMITIVE_CRAFTING);
    UiInteractionDriver::new(&mut fixture.app).click_ui_target(unlock_button);
    run_fixed_steps(&mut fixture.app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut fixture.app);

    assert!(
        fixture
            .app
            .world()
            .get::<SettlementUnlockState>(fixture.settlement)
            .unwrap()
            .is_unlocked(PRIMITIVE_CRAFTING)
    );

    let anchor = place_building_through_ui(&mut fixture.app, building_kind("crafters_hut"));

    let diagnostics = collect_build_placement_snapshot(
        fixture.app.world_mut(),
        fixture.settlement,
        building_kind("crafters_hut"),
        anchor,
    );
    assert!(
        diagnostics.site == ScenarioBuildSitePresence::Present,
        "crafter's hut site was not queued after unlock/build journey: {diagnostics:?}"
    );
    assert!(
        diagnostics.build_queue == ScenarioBuildQueueState::ContainsBuilding,
        "crafter's hut missing from build queue after unlock/build journey: {diagnostics:?}"
    );

    assert_runtime_placed_building_completes_with_spec(
        &mut fixture.app,
        fixture.settlement,
        ScenarioBuildCompletionSpec::new(
            building_kind("crafters_hut"),
            anchor,
            test_id("sticks"),
            GuidedProbeWindow::FollowUpStorageCompletionBudget.steps(),
            "crafter's hut missing after guided progression unlock/build flow",
        ),
    );

    hud::click_launcher_button(&mut fixture.app, MANAGEMENT_PANEL_TECH);
    let hunting_button = hud::unlock_action_button_entity(fixture.app.world_mut(), HUNTING);
    UiInteractionDriver::new(&mut fixture.app).click_ui_target(hunting_button);
    run_fixed_steps(&mut fixture.app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut fixture.app);

    assert!(
        fixture
            .app
            .world()
            .get::<SettlementUnlockState>(fixture.settlement)
            .unwrap()
            .is_unlocked(HUNTING)
    );

    hud::click_launcher_button(&mut fixture.app, MANAGEMENT_PANEL_TARGETS);
    let wooden_spear_target_button = hud::resource_target_adjust_button_entity(
        fixture.app.world_mut(),
        test_id("wooden_spear"),
        1,
    );
    UiInteractionDriver::new(&mut fixture.app).click_ui_target(wooden_spear_target_button);
    run_fixed_steps(&mut fixture.app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut fixture.app);
    seed_follow_up_build_food_buffer(&mut fixture.app);
    let completed_spear_job = assert_crafters_hut_crafts_workstation_recipe(
        &mut fixture.app,
        fixture.settlement,
        anchor,
        CRAFT_WOODEN_SPEAR,
        test_id("wooden_spear"),
        &[(test_id("sticks"), 3), (test_id("stone"), 1)],
    );

    let support_status = settlement_production_support_status(
        &mut fixture.app,
        fixture.settlement,
        test_id("wooden_spear"),
    );
    assert!(matches!(
        support_status,
        Some(RecipeSupportStatus::OutputReady(_))
    ));

    let (_job_title, job_body) =
        inspection::build_job_inspection(fixture.app.world_mut(), completed_spear_job);
    assert!(job_body.contains("Execution: Workstation"));
    assert!(job_body.contains("Recipe: Wooden Spear"));

    let snapshot = crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
        fixture.app.world_mut(),
    );
    assert_eq!(
        snapshot
            .frame
            .hud
            .management
            .resource_target_value_text(test_id("wooden_spear")),
        "1"
    );
}

#[test]
fn required_owned_target_for_fetchable_budget_accounts_for_committed_sticks() {
    assert_eq!(
        required_owned_target_for_fetchable_budget(
            ResourceSummary {
                total_owned: 24,
                fetchable_public: 20,
                reserved_or_committed: 4,
            },
            24,
        ),
        28
    );
    assert_eq!(
        required_owned_target_for_fetchable_budget(
            ResourceSummary {
                total_owned: 24,
                fetchable_public: 24,
                reserved_or_committed: 0,
            },
            24,
        ),
        24
    );
}
