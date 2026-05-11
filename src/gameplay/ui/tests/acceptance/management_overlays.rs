use super::*;

fn active_job_labor_priorities(world: &mut World, category: WorkCategory) -> Vec<i32> {
    world
        .query::<(&JobLifecycle, &JobPriorityInputs)>()
        .iter(world)
        .filter_map(|(lifecycle, priority_inputs)| {
            (!matches!(
                *lifecycle,
                JobLifecycle::Completed | JobLifecycle::Cancelled
            ) && priority_inputs.work_category == category)
                .then_some(priority_inputs.labor_priority)
        })
        .collect()
}

fn adjustment_value_text(world: &mut World, target: ManagementAdjustmentTarget) -> String {
    world
        .query::<(&ManagementAdjustmentValueText, &Text)>()
        .iter(world)
        .find_map(|(marker, text)| (marker.0 == target).then(|| text.0.clone()))
        .expect("expected an adjustment value text widget for the requested target")
}

#[test]
fn player_can_open_and_close_a_management_overlay_through_ui_controls() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);
    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        Some(MANAGEMENT_PANEL_TARGETS)
    );

    let close_button = hud::management_overlay_close_button_entity(app.world_mut());
    UiInteractionDriver::new(&mut app).click_ui_target(close_button);

    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        None
    );
    let overlay_count = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ManagementOverlayRoot>>()
            .iter(world)
            .count()
    };
    assert_eq!(overlay_count, 0);
}

#[test]
fn priority_adjustments_refresh_active_job_priorities_and_ui_frame_projection() {
    let mut app = bootstrapped_gameplay_app();
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    run_update_step_with_runtime_invariants(&mut app);

    let settlement = player_settlement_in_world(app.world_mut())
        .expect("bootstrapped gameplay app should have a player settlement");
    let baseline_job_priorities =
        active_job_labor_priorities(app.world_mut(), WorkCategory::Gathering);
    assert!(
        !baseline_job_priorities.is_empty(),
        "guided opening should expose active gathering jobs"
    );
    assert!(
        baseline_job_priorities
            .iter()
            .all(|priority| *priority == 1),
        "expected default gathering job priority inputs before adjustment: {baseline_job_priorities:?}"
    );

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_PRIORITIES);
    let adjust_button =
        hud::priority_adjust_button_entity(app.world_mut(), WorkCategory::Gathering, 1);
    UiInteractionDriver::new(&mut app).click_ui_target(adjust_button);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    assert_eq!(
        app.world()
            .get::<SettlementLaborPriorities>(settlement)
            .unwrap()
            .get(WorkCategory::Gathering),
        Some(2)
    );

    let diagnostics = collect_settlement_diagnostics_snapshot(app.world_mut(), Some(settlement));
    let gathering_priority = diagnostics.labor_priorities.as_ref().and_then(|entries| {
        entries
            .iter()
            .find(|(category, _)| *category == WorkCategory::Gathering)
            .map(|(_, priority)| *priority)
    });
    assert_eq!(gathering_priority, Some(2));

    let (priority_value, priority_summary) = {
        let frame = app.world().resource::<UiFrameReadModel>();
        (
            frame
                .hud
                .management
                .priority_value_text(WorkCategory::Gathering),
            frame.hud.text.priority_summary.clone(),
        )
    };
    assert_eq!(priority_value, "2");
    assert!(
        priority_summary.starts_with("Lead: Gathering 2."),
        "expected refreshed priority summary after management click, got: {priority_summary}"
    );

    let updated_job_priorities =
        active_job_labor_priorities(app.world_mut(), WorkCategory::Gathering);
    assert!(
        !updated_job_priorities.is_empty(),
        "gathering jobs should still be active after the priority update"
    );
    assert!(
        updated_job_priorities.iter().all(|priority| *priority == 2),
        "expected gathering jobs to inherit the refreshed management priority, got: {updated_job_priorities:?}"
    );
}

#[test]
fn forestry_priority_adjustments_refresh_ui_frame_projection() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let settlement = player_settlement_in_world(app.world_mut())
        .expect("bootstrapped gameplay app should have a player settlement");

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_PRIORITIES);
    let adjust_button =
        hud::priority_adjust_button_entity(app.world_mut(), WorkCategory::Forestry, 1);
    UiInteractionDriver::new(&mut app).click_ui_target(adjust_button);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    assert_eq!(
        app.world()
            .get::<SettlementLaborPriorities>(settlement)
            .unwrap()
            .get(WorkCategory::Forestry),
        Some(2)
    );
    assert_eq!(
        app.world()
            .resource::<UiFrameReadModel>()
            .hud
            .management
            .priority_value_text(WorkCategory::Forestry),
        "2"
    );
}

#[test]
fn farming_priority_adjustments_refresh_ui_frame_projection() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let settlement = player_settlement_in_world(app.world_mut())
        .expect("bootstrapped gameplay app should have a player settlement");

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_PRIORITIES);
    let adjust_button =
        hud::priority_adjust_button_entity(app.world_mut(), WorkCategory::Farming, 1);
    UiInteractionDriver::new(&mut app).click_ui_target(adjust_button);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    assert_eq!(
        app.world()
            .get::<SettlementLaborPriorities>(settlement)
            .unwrap()
            .get(WorkCategory::Farming),
        Some(2)
    );

    let (priority_value, priority_summary) = {
        let frame = app.world().resource::<UiFrameReadModel>();
        (
            frame
                .hud
                .management
                .priority_value_text(WorkCategory::Farming),
            frame.hud.text.priority_summary.clone(),
        )
    };
    assert_eq!(priority_value, "2");
    assert!(
        priority_summary.starts_with("Lead: Farming 2."),
        "expected refreshed farming priority summary after management click, got: {priority_summary}"
    );
}

#[test]
fn birth_reserve_adjustments_clamp_at_zero_and_refresh_ui_frame_projection() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);

    let settlement = player_settlement_in_world(app.world_mut())
        .expect("bootstrapped gameplay app should have a player settlement");
    let (initial_birth_reserve_days, initial_reserve_days) = {
        let targets = app
            .world()
            .get::<SettlementResourceTargets>(settlement)
            .unwrap();
        (targets.birth_reserve_days(), targets.reserve_days())
    };
    assert!(
        initial_birth_reserve_days > 0,
        "target overlay clamp scenario needs a non-zero starting birth reserve"
    );

    for _ in 0..(initial_birth_reserve_days + 2) {
        let adjust_button = hud::birth_reserve_days_adjust_button_entity(app.world_mut(), -1);
        UiInteractionDriver::new(&mut app).click_ui_target(adjust_button);
        run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
        run_update_step_with_runtime_invariants(&mut app);
    }

    let targets = app
        .world()
        .get::<SettlementResourceTargets>(settlement)
        .unwrap();
    assert_eq!(targets.birth_reserve_days(), 0);
    assert_eq!(targets.reserve_days(), initial_reserve_days);

    let (birth_reserve_value, reserve_days_value) = {
        let frame = app.world().resource::<UiFrameReadModel>();
        (
            frame.hud.management.birth_reserve_days_value_text(),
            frame.hud.management.reserve_days_value_text(),
        )
    };
    assert_eq!(birth_reserve_value, "0");
    assert_eq!(reserve_days_value, initial_reserve_days.to_string());
}

#[test]
fn target_adjustment_value_widgets_refresh_in_place_after_runtime_changes() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);

    let birth_before = adjustment_value_text(
        app.world_mut(),
        ManagementAdjustmentTarget::BirthReserveDays,
    );
    let sticks_before = adjustment_value_text(
        app.world_mut(),
        ManagementAdjustmentTarget::ResourceTarget(test_id("sticks")),
    );

    let birth_button = hud::birth_reserve_days_adjust_button_entity(app.world_mut(), 1);
    let sticks_button =
        hud::resource_target_adjust_button_entity(app.world_mut(), test_id("sticks"), 1);
    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .click_ui_target(birth_button)
        .click_ui_target(sticks_button);
    drop(driver);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let birth_after = adjustment_value_text(
        app.world_mut(),
        ManagementAdjustmentTarget::BirthReserveDays,
    );
    let sticks_after = adjustment_value_text(
        app.world_mut(),
        ManagementAdjustmentTarget::ResourceTarget(test_id("sticks")),
    );
    let frame = app.world().resource::<UiFrameReadModel>();

    assert_ne!(birth_after, birth_before);
    assert_ne!(sticks_after, sticks_before);
    assert_eq!(
        birth_after,
        frame.hud.management.birth_reserve_days_value_text()
    );
    assert_eq!(
        sticks_after,
        frame
            .hud
            .management
            .resource_target_value_text(test_id("sticks"))
    );
}

#[test]
fn target_overlay_resource_rows_render_shared_chips_with_catalog_fallback_text() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let expected_resources = world
        .resource::<ResourcePresentationCatalog>()
        .target_resources()
        .collect::<Vec<_>>();
    let harpoon = test_id("wooden_harpoon");
    let expected_harpoon_text = {
        let resource_catalog = world.resource::<crate::gameplay::economy::ResourceCatalog>();
        let icons = world.resource::<crate::gameplay::ui::ResourceIconRegistry>();

        if icons.resolve(harpoon, resource_catalog).is_placeholder() {
            crate::gameplay::ui::ResourceTextFallbackPolicy::CompactLabel
                .text(harpoon, resource_catalog)
                .to_string()
        } else {
            String::new()
        }
    };

    for resource in expected_resources {
        assert_eq!(
            hud::resource_target_adjustment_row_chip_resources(world, resource),
            vec![resource]
        );
    }
    assert_eq!(
        hud::resource_target_adjustment_row_chip_text(world, harpoon),
        expected_harpoon_text
    );
}

#[test]
fn target_overlay_summary_renders_shared_chips_for_resource_rows() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let expected_resources = match collect_target_summary_view(
        &world.resource::<UiFrameReadModel>().diagnostics,
    ) {
        SettlementTargetSummaryView::Economy(economy) => {
            let mut resources = Vec::new();
            if let crate::gameplay::read_model::diagnostics::SettlementSourceMixView::Entries(
                entries,
            ) = economy.source_mix
            {
                for (resource, status) in entries {
                    resources.push(resource);
                    for kind in status.kind_entries {
                        resources.extend(kind.shared_resources);
                    }
                }
            }
            if let SettlementShortagesView::Entries(shortages) = economy.shortages {
                if let Some(top_shortage) = shortages.first() {
                    resources.push(top_shortage.shortage.resource);
                }
                for shortage in shortages {
                    resources.push(shortage.shortage.resource);
                    if let crate::gameplay::read_model::diagnostics::SettlementResourceStatusView::Recipe(
                        RecipeSupportStatus::MissingInput { resource, .. },
                    ) = shortage.status
                    {
                        resources.push(resource);
                    }
                }
            }
            resources
        }
        _ => Vec::new(),
    };

    assert!(!expected_resources.is_empty());

    assert_eq!(
        hud::target_summary_document_chip_resources(world),
        expected_resources
    );
}

#[test]
fn build_panel_action_cards_render_material_cost_chips_instead_of_embedding_costs_in_state_text() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let sticks = test_id("sticks");
    let storage_hut = building_kind("storage_hut");

    // The action card state text must NOT contain material costs
    let build_action_id =
        crate::gameplay::management_actions::management_build_action_id(storage_hut.clone());
    let binding = world
        .resource::<UiFrameReadModel>()
        .hud
        .management
        .action(&build_action_id)
        .cloned()
        .expect("storage_hut build action should be in the management frame");
    assert!(
        !binding.text.contains("Sticks") && !binding.text.contains("sticks"),
        "build card state text should not embed material costs; got: {:?}",
        binding.text
    );

    // The build card should have a chip with the sticks resource
    let chip_resources = hud::build_action_material_chip_resources(world, storage_hut.clone());
    assert!(
        chip_resources.contains(&sticks),
        "storage_hut build card should have a sticks material chip"
    );

    // The chip text shows amount with fallback label when icon is placeholder
    let chip_text = hud::build_action_material_chip_text(world, storage_hut, sticks);
    let resource_catalog = world.resource::<crate::gameplay::economy::ResourceCatalog>();
    let icons = world.resource::<crate::gameplay::ui::ResourceIconRegistry>();
    let expected_text = if icons.resolve(sticks, resource_catalog).is_placeholder() {
        format!(
            "24 {}",
            crate::gameplay::ui::ResourceTextFallbackPolicy::CompactLabel
                .text(sticks, resource_catalog)
        )
    } else {
        "24".to_string()
    };
    assert_eq!(chip_text, expected_text);
}
