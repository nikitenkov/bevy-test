use std::fmt::Write;

use super::model::*;
use super::{SettlementEconomyRowOptions, build_settlement_economy_rows};
use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::presentation::support::{
    ResourceNodeExplorationViewState, WildlifeExplorationViewState,
};
use crate::gameplay::read_model::diagnostics::diagnostic_job_blocker_label;
use crate::gameplay::read_model::hud::compact_unlock_label;
use crate::gameplay::ui::ResourceTextFallbackPolicy;
use crate::prelude::*;

pub fn build_inspection_document(
    view: &InspectionContentView,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
    access_rules: &HarvestAccessRuleRegistry,
    recipe_catalog: &RecipeCatalog,
) -> InspectionDocument {
    match view {
        InspectionContentView::NoSettlement => InspectionDocument::single_section(
            "Inspection",
            vec!["No settlement state is available.".to_string()],
        ),
        InspectionContentView::SettlementOverview(view) => {
            build_settlement_overview_document(view, resource_catalog, construction_catalog)
        }
        InspectionContentView::Citizen(view) => {
            build_citizen_document(view, resource_catalog, recipe_catalog)
        }
        InspectionContentView::Wildlife(view) => {
            build_wildlife_document(view, resource_catalog, recipe_catalog)
        }
        InspectionContentView::ConstructionSite(view) => {
            build_site_document(view, resource_catalog, construction_catalog)
        }
        InspectionContentView::Building(view) => {
            build_building_document(view, resource_catalog, construction_catalog)
        }
        InspectionContentView::StarterStash(view) => {
            build_starter_stash_document(view, resource_catalog)
        }
        InspectionContentView::ResourceNode(view) => {
            build_resource_node_document(view, resource_catalog, access_rules)
        }
        InspectionContentView::CultivatedField(view) => {
            build_cultivated_field_document(view, resource_catalog)
        }
        InspectionContentView::Job(view) => {
            build_job_document(view, resource_catalog, recipe_catalog)
        }
        InspectionContentView::MissingInspectableData => InspectionDocument::single_section(
            "Inspection",
            vec!["The selected entity no longer has inspectable gameplay data.".to_string()],
        ),
    }
}

fn build_cultivated_field_document(
    view: &CultivatedFieldInspectionView,
    resource_catalog: &ResourceCatalog,
) -> InspectionDocument {
    let completed = if view.completed_steps.is_empty() {
        "none".to_string()
    } else {
        view.completed_steps
            .iter()
            .map(|step| Into::<&'static str>::into(*step))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let summary_rows = vec![
        InspectionRow::labeled_text("Crop", view.crop_label.clone()),
        InspectionRow::labeled_text("Field Type", view.field_label.clone()),
        InspectionRow::labeled_text("Stage", Into::<&'static str>::into(view.stage)),
        InspectionRow::labeled_text("Season", view.season.display_name()),
        InspectionRow::labeled_text("Season Status", describe_field_season_status(view)),
        InspectionRow::labeled_text("Footprint", describe_field_footprint(view.footprint)),
        InspectionRow::labeled_text("Cell Progress", describe_field_cell_progress(view)),
    ];

    let mut work_rows = vec![
        InspectionRow::labeled_text("Next Work", describe_field_next_work(&view.next_work)),
        InspectionRow::labeled_text(
            "Work Status",
            describe_field_work_status(&view.next_work.status, resource_catalog),
        ),
        InspectionRow::labeled_text("Active Cells", describe_active_field_cells(view)),
        InspectionRow::labeled_text("Completed Work", completed),
        InspectionRow::labeled_text("Related Jobs", describe_related_jobs(&view.related_jobs)),
    ];
    if let Some(seed_requirement) = view.seed_requirement {
        work_rows.push(InspectionRow::labeled_text(
            "Sowable Cells",
            format!(
                "{} / {}",
                view.cell_progress.remaining_sowable_cells(),
                view.area
            ),
        ));
        work_rows.push(resource_amount_row(
            "Seed Needed",
            seed_requirement.amount.to_string(),
            seed_requirement.resource,
            resource_catalog,
        ));
        if let Some(public_amount) = view.seed_public_amount {
            work_rows.push(resource_amount_row(
                "Seed Public",
                public_amount.to_string(),
                seed_requirement.resource,
                resource_catalog,
            ));
        }
    }
    if let Some(tool) = view.required_tool {
        work_rows.push(resource_row(
            "Required Tool",
            tool.resource,
            ResourceTextFallbackPolicy::Label,
            resource_catalog,
        ));
        work_rows.push(InspectionRow::labeled_text(
            "Tool Access",
            describe_tool_access(tool.access),
        ));
    }

    let mut planning_rows = Vec::new();
    if let Some(planning) = view.planning {
        planning_rows.push(InspectionRow::labeled_text(
            "Snapshot Rows",
            format!(
                "{} total; {} ready, {} blocked",
                planning.snapshot_rows, planning.actionable_rows, planning.blocked_rows
            ),
        ));
        planning_rows.push(InspectionRow::labeled_text(
            "Settlement Dirty",
            bool_label(planning.settlement_dirty),
        ));
        planning_rows.push(InspectionRow::labeled_text(
            "Live Jobs Match",
            bool_label(planning.live_job_match),
        ));
    }
    for cell in &view.planned_cells {
        planning_rows.push(InspectionRow::text(describe_planned_field_cell(
            cell,
            resource_catalog,
        )));
    }

    let mut harvest_rows = Vec::new();
    if let Some(expected_harvest) = view.expected_harvest {
        harvest_rows.push(resource_amount_row(
            "Expected Output",
            expected_harvest.amount.to_string(),
            expected_harvest.resource,
            resource_catalog,
        ));
    }
    harvest_rows.push(InspectionRow::labeled_text(
        "Harvest Progress",
        format!("{} / {}", view.harvested_units, view.expected_units),
    ));

    let mut sections = vec![InspectionSection::new(Some("Summary"), summary_rows)];
    sections.push(InspectionSection::new(Some("Work"), work_rows));
    if !planning_rows.is_empty() {
        sections.push(InspectionSection::new(Some("Planning"), planning_rows));
    }
    sections.push(InspectionSection::new(Some("Harvest"), harvest_rows));

    InspectionDocument::new(view.name.clone(), sections)
}

fn build_settlement_overview_document(
    view: &SettlementOverviewInspectionView,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> InspectionDocument {
    let mut overview_rows = vec![
        format!("Growth: {}.", describe_growth(&view.growth)),
        format!(
            "Next: {}.",
            format_overview_next_step(view.next_step.clone())
        ),
    ];
    if let Some(blocked_work) = &view.blocked_work {
        overview_rows.push(format!("Blocked work: {blocked_work}."));
    }
    if let Some(home_line) = describe_growth_residence(&view.growth) {
        overview_rows.push(home_line);
    }

    let mut sections = vec![InspectionSection::new(Some("Overview"), overview_rows)];
    if let SettlementOverviewEconomyView::Economy(economy) = &view.economy {
        let economy_rows = build_settlement_economy_rows(
            economy,
            resource_catalog,
            construction_catalog,
            SettlementEconomyRowOptions::INSPECTION_OVERVIEW,
        );
        if !economy_rows.is_empty() {
            sections.push(InspectionSection::new(Some("Economy"), economy_rows));
        }
    }
    if !view.generation_rows.is_empty() {
        sections.push(InspectionSection::new(
            Some("Generation"),
            view.generation_rows.clone(),
        ));
    }

    InspectionDocument::new("Inspect", sections)
}

fn build_citizen_document(
    view: &CitizenInspectionView,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> InspectionDocument {
    let mut identity_rows = vec![
        format!(
            "Life Stage: {}",
            Into::<&'static str>::into(view.life_stage)
        ),
        format!("Sex: {}", Into::<&'static str>::into(view.sex)),
        format!(
            "Partner: {}",
            view.partner
                .as_ref()
                .map_or_else(|| "none".to_string(), |partner| partner.name.clone())
        ),
        format!("Parents: {}", describe_named_entities(&view.parents)),
        format!("Dependents: {}", describe_named_entities(&view.dependents)),
        format!(
            "Life State: {}",
            Into::<&'static str>::into(view.life_state)
        ),
    ];
    if let Some(ref maturation) = view.maturation {
        identity_rows.push(format!(
            "Maturation: {} / {}",
            maturation.progress_display, maturation.required_display
        ));
    }

    let activity = view.activity.as_ref().map_or_else(
        || "none".to_string(),
        |activity| describe_activity(activity, resource_catalog, recipe_catalog),
    );
    let mut status_rows: Vec<InspectionRow> = vec![
        format!("Intention: {}", describe_intention(&view.intention)).into(),
        format!("Activity: {activity}").into(),
    ];
    status_rows.extend(field_work_session_rows(
        view.activity.as_ref(),
        resource_catalog,
    ));
    if let Some(rest) = &view.rest {
        status_rows.push(format!("Rest Target: {}", describe_rest_target(rest)).into());
        if let Some(quality) = rest.quality {
            status_rows.push(format!("Rest Quality: {}", describe_rest_quality(quality)).into());
        }
    }
    status_rows.extend([
        format!(
            "Claimed Jobs: {}",
            describe_named_entities(&view.claimed_jobs)
        )
        .into(),
        format!("Health: {:.0}/{:.0}", view.health.current, view.health.max).into(),
        format!(
            "Needs: hunger {:.0}/{:.0}, rest {:.0}/{:.0}",
            view.needs.get(need_ids::HUNGER).current,
            view.needs.get(need_ids::HUNGER).max,
            view.needs.get(need_ids::REST).current,
            view.needs.get(need_ids::REST).max
        )
        .into(),
        inventory_row("Carried", &view.carried, resource_catalog),
    ]);

    InspectionDocument::new(
        view.name.clone(),
        vec![
            InspectionSection::new(Some("Identity"), identity_rows),
            InspectionSection::new(Some("State"), status_rows),
        ],
    )
}

fn build_wildlife_document(
    view: &WildlifeInspectionView,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> InspectionDocument {
    InspectionDocument::new(
        view.name.clone(),
        vec![InspectionSection::new(
            Some("State"),
            vec![
                format!(
                    "Visibility: {}",
                    describe_wildlife_exploration(view.exploration)
                ),
                format!(
                    "Life State: {}",
                    Into::<&'static str>::into(view.life_state)
                ),
                format!("Health: {:.0}/{:.0}", view.health.current, view.health.max),
                format!("Intention: {}", describe_intention(&view.intention)),
                format!(
                    "Activity: {}",
                    view.activity.as_ref().map_or_else(
                        || "none".to_string(),
                        |activity| describe_activity(activity, resource_catalog, recipe_catalog)
                    )
                ),
                format!(
                    "Needs: hunger {:.0}/{:.0}, rest {:.0}/{:.0}, thirst {:.0}/{:.0}",
                    view.needs.get(need_ids::HUNGER).current,
                    view.needs.get(need_ids::HUNGER).max,
                    view.needs.get(need_ids::REST).current,
                    view.needs.get(need_ids::REST).max,
                    view.needs.get(need_ids::THIRST).current,
                    view.needs.get(need_ids::THIRST).max,
                ),
            ],
        )],
    )
}

fn build_site_document(
    view: &ConstructionSiteInspectionView,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> InspectionDocument {
    let mut progress_rows: Vec<InspectionRow> = vec![
        format!(
            "Target: {}",
            construction_catalog.definition(&view.target).map_or_else(
                || view.target.to_string(),
                |definition| definition.label.to_string()
            )
        )
        .into(),
        format!("State: {}", view.state).into(),
        format!("Work Progress: {}/{}", view.completed_work, view.total_work).into(),
        material_progress_row(
            "Material Progress",
            &view.material_progress,
            resource_catalog,
        ),
        inventory_row("Delivered Materials", &view.delivered, resource_catalog),
        format!("Remaining Work: {}", view.remaining_work).into(),
        resource_amounts_row("Missing Materials", &view.outstanding, resource_catalog),
    ];
    if let Some(blocker) = describe_site_blocker(view.blocker) {
        progress_rows.push(format!("Blocker: {blocker}").into());
    }

    InspectionDocument::new(
        view.name.clone(),
        vec![InspectionSection::new(Some("Progress"), progress_rows)],
    )
}

fn build_building_document(
    view: &BuildingInspectionView,
    resource_catalog: &ResourceCatalog,
    _construction_catalog: &ConstructionCatalog,
) -> InspectionDocument {
    let mut summary_rows = Vec::new();
    if let Some(shelter) = view.shelter {
        summary_rows.push(format!(
            "Shelter: {} occupants, {} household",
            shelter.occupant_capacity, shelter.household_capacity
        ));
    }
    if let Some((used, capacity)) = view.occupant_usage {
        summary_rows.push(format!("Occupants: {used}/{capacity}"));
    }
    if let Some((used, capacity)) = view.household_usage {
        summary_rows.push(format!("Households: {used}/{capacity}"));
    }
    if let Some(growth) = &view.household_growth {
        if growth.has_couple {
            if growth.birth_progress_display == "0 hours" {
                summary_rows.push("Birth Progress: waiting for resources".to_string());
            } else {
                summary_rows.push(format!(
                    "Birth Progress: {} / {}",
                    growth.birth_progress_display, growth.birth_interval_display
                ));
            }
        } else {
            summary_rows.push("Birth Progress: no eligible couple".to_string());
        }
    }

    let mut sections = vec![InspectionSection::new(Some("Summary"), summary_rows)];
    if let Some(storage) = &view.storage {
        sections.push(InspectionSection::new(
            Some("Storage"),
            storage_rows(storage, resource_catalog),
        ));
    }

    let mut work_rows: Vec<InspectionRow> = Vec::new();
    if let Some(workstation) = view.workstation {
        work_rows.push(
            format!(
                "Workstation: {}/{} workers",
                view.active_workers.0, workstation.worker_slots
            )
            .into(),
        );
        work_rows.push(inventory_row(
            "Station Stock",
            &view.station_stock,
            resource_catalog,
        ));
        work_rows.push(inventory_row(
            "Output Buffer",
            &view.output_buffer,
            resource_catalog,
        ));
        let ready_output_food =
            immediate_edible_inventory_amounts(&view.output_buffer, resource_catalog);
        if !ready_output_food.is_empty() {
            work_rows.push(resource_amounts_row(
                "Ready Food in Output",
                &ready_output_food,
                resource_catalog,
            ));
            if let Some(status) = describe_workstation_output_food_status(&view.related_jobs) {
                work_rows.push(InspectionRow::labeled_text("Ready Food Status", status));
            }
        }
    }
    work_rows.push(format!("Active Jobs: {}", describe_related_jobs(&view.related_jobs)).into());
    sections.push(InspectionSection::new(Some("Work"), work_rows));
    if !view.workbenches.is_empty() {
        sections.push(InspectionSection::new(
            Some("Workbenches"),
            workbench_rows(view, resource_catalog),
        ));
    }

    InspectionDocument::new(view.name.clone(), sections)
}

fn workbench_rows(
    view: &BuildingInspectionView,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionRow> {
    let mut rows = Vec::new();
    for workbench in &view.workbenches {
        let title = workbench.recipe_label.as_ref().map_or_else(
            || workbench.lifecycle.to_string(),
            |recipe| format!("{recipe} ({})", workbench.lifecycle),
        );
        rows.push(InspectionRow::labeled_text(
            format!("Bench {}", workbench.slot + 1),
            title,
        ));
        if !workbench.input_progress.is_empty() {
            rows.push(InspectionRow::labeled_text(
                format!("Bench {} Inputs", workbench.slot + 1),
                describe_workbench_input_progress(&workbench.input_progress, resource_catalog),
            ));
        }
        if let Some(progress) = workbench.passive_progress {
            rows.push(InspectionRow::labeled_text(
                format!("Bench {} Progress", workbench.slot + 1),
                describe_workbench_passive_progress(progress),
            ));
        }
        if !workbench.completed_outputs.is_empty() {
            rows.push(resource_amounts_row(
                format!("Bench {} Outputs", workbench.slot + 1),
                &workbench.completed_outputs,
                resource_catalog,
            ));
        }
        let ready_food =
            immediate_edible_resource_amounts(&workbench.completed_outputs, resource_catalog);
        if !ready_food.is_empty() {
            rows.push(resource_amounts_row(
                format!("Bench {} Ready Food", workbench.slot + 1),
                &ready_food,
                resource_catalog,
            ));
        }
        if workbench.output_blocked {
            rows.push(InspectionRow::labeled_text(
                format!("Bench {} Status", workbench.slot + 1),
                describe_workbench_output_status(workbench, !ready_food.is_empty()),
            ));
        }
    }
    rows
}

fn immediate_edible_inventory_amounts(
    inventory: &Inventory,
    resource_catalog: &ResourceCatalog,
) -> Vec<ResourceAmountView> {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    inventory
        .iter()
        .filter_map(|(resource, amount)| {
            taxonomy_queries
                .is_immediate_edible_food(resource_catalog, resource)
                .then_some(ResourceAmountView { resource, amount })
        })
        .collect()
}

fn immediate_edible_resource_amounts(
    amounts: &[ResourceAmountView],
    resource_catalog: &ResourceCatalog,
) -> Vec<ResourceAmountView> {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    amounts
        .iter()
        .copied()
        .filter(|entry| taxonomy_queries.is_immediate_edible_food(resource_catalog, entry.resource))
        .collect()
}

fn describe_workstation_output_food_status(
    related_jobs: &[RelatedJobView],
) -> Option<&'static str> {
    if related_jobs.iter().any(|job| {
        job.kind == JobKind::HaulWorkstationOutputToStorage
            && job.lifecycle == JobLifecycle::Blocked
            && matches!(job.blocker, Some(JobBlocker::DestinationFull { .. }))
    }) {
        return Some("haul blocked by public storage");
    }
    if related_jobs.iter().any(|job| {
        job.kind == JobKind::HaulWorkstationOutputToStorage
            && job.lifecycle == JobLifecycle::Blocked
            && matches!(job.blocker, Some(JobBlocker::RouteUnavailable { .. }))
    }) {
        return Some("haul blocked by routing");
    }
    None
}

fn describe_workbench_output_status(
    workbench: &WorkstationWorkbenchInspectionView,
    has_ready_food: bool,
) -> &'static str {
    match (workbench.lifecycle, has_ready_food) {
        (crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload, true) => {
            "ready food unload blocked by full output buffer"
        }
        (crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload, false) => {
            "unload blocked by full output buffer"
        }
        _ => "output blocked",
    }
}

fn describe_workbench_input_progress(
    progress: &[WorkstationInputProgressView],
    resource_catalog: &ResourceCatalog,
) -> String {
    progress
        .iter()
        .map(|entry| {
            format!(
                "{}/{} {}",
                entry.delivered,
                entry.required,
                resource_catalog.summary_label(entry.resource)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn describe_workbench_passive_progress(progress: WorkstationPassiveProgressView) -> String {
    format!(
        "{} / {} complete, {} remaining",
        super::format_game_time_duration(&progress.elapsed),
        super::format_game_time_duration(&progress.required),
        super::format_game_time_duration(&progress.remaining())
    )
}

fn build_starter_stash_document(
    view: &StarterStashInspectionView,
    resource_catalog: &ResourceCatalog,
) -> InspectionDocument {
    let title = view.name.clone();

    InspectionDocument::new(
        title,
        vec![InspectionSection::new(
            Some("Storage"),
            storage_rows(&view.storage, resource_catalog),
        )],
    )
}

fn build_resource_node_document(
    view: &ResourceNodeInspectionView,
    resource_catalog: &ResourceCatalog,
    access_rules: &HarvestAccessRuleRegistry,
) -> InspectionDocument {
    let mut sections = vec![InspectionSection::new(Some("Summary"), {
        let mut rows = vec![
            format!("Kind: {}", view.kind_label),
            format!(
                "Discovery: {}",
                describe_resource_node_exploration(view.exploration)
            ),
        ];
        if let Some(species) = &view.species {
            let label = match species {
                WildlifeSpeciesView::Known { label, .. } => label.clone(),
                WildlifeSpeciesView::Unavailable => "unavailable".to_string(),
            };
            rows.push(format!("Species: {label}"));
        }
        if view.facets.len() > 1 {
            rows.push(format!("Harvest Facets: {}", view.facets.len()));
        }
        rows.push(format!("Open Jobs: {}", view.open_jobs));
        rows.push(format!("Claimed Jobs: {}", view.claimed_jobs));
        rows
    })];

    for (index, facet) in view.facets.iter().enumerate() {
        let title = None::<String>;
        let mut rows: Vec<InspectionRow> = Vec::new();
        let resource_label = if view.facets.len() > 1 {
            format!("Facet {}", index + 1)
        } else {
            "Resource".to_string()
        };
        rows.push(resource_row(
            resource_label,
            facet.stock.resource(),
            ResourceTextFallbackPolicy::Label,
            resource_catalog,
        ));
        if let Some(max_ready) = facet.max_ready {
            rows.push(format!("Ready: {}/{}", facet.stock.remaining(), max_ready).into());
        } else {
            rows.push(format!("Remaining: {}", facet.stock.remaining()).into());
        }
        rows.push(format!("Access: {}", access_rules.label(facet.access)).into());
        if let Some(work_profile) = facet.harvest_work {
            rows.push(
                format!(
                    "Work: {}",
                    format_authored_harvest_duration(work_profile.base_work_duration)
                )
                .into(),
            );
            if let ResourceNodeToolSupportView::Tool {
                resource,
                mode,
                boosted_duration,
                access,
            } = work_profile.tool_support
            {
                let tool_mode = match mode {
                    HarvestToolModeView::Optional => "optional",
                    HarvestToolModeView::Required => "required",
                };
                rows.push(InspectionRow::new(
                    Some("Tool Boost"),
                    [
                        resource_spans(
                            resource,
                            ResourceTextFallbackPolicy::Label,
                            resource_catalog,
                        ),
                        vec![InspectionSpan::text(format!(
                            " ({tool_mode}, {})",
                            format_authored_harvest_duration(boosted_duration),
                        ))],
                    ]
                    .concat(),
                ));
                rows.push(format!("Tool Access: {}", describe_tool_access(access)).into());
            }
        }
        if let (Some(max_ready), Some(regrow_amount), Some(ref regrow_interval_display)) = (
            facet.max_ready,
            facet.regrow_amount,
            facet.regrow_interval_display.as_ref(),
        ) {
            rows.push(
                format!(
                    "Regrowth: +{regrow_amount} up to {max_ready} every {regrow_interval_display}"
                )
                .into(),
            );
        }
        rows.push(
            format!(
                "Status: {}",
                match facet.harvest_status {
                    ResourceNodeHarvestStatusView::Ready => "ready",
                    ResourceNodeHarvestStatusView::Blocked(blocker) => blocker.into(),
                }
            )
            .into(),
        );
        if let Some(seasonal_status) = facet.seasonal_status {
            rows.push(
                format!(
                    "Seasonality: {}",
                    describe_resource_node_seasonal_status(seasonal_status)
                )
                .into(),
            );
        }
        if let Some(ref next_regrow_display) = facet.next_regrow_display {
            rows.push(format!("Next Regrow: in {next_regrow_display}").into());
        }
        rows.push(
            format!(
                "Harvestable: {}",
                describe_harvestable(facet.harvest_status)
            )
            .into(),
        );
        sections.push(InspectionSection::new(title, rows));
    }

    InspectionDocument::new(view.name.clone(), sections)
}

fn build_job_document(
    view: &JobInspectionView,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> InspectionDocument {
    let mut rows: Vec<InspectionRow> = vec![
        format!("Kind: {}", describe_job_kind(view.kind)).into(),
        format!("State: {}", Into::<&'static str>::into(view.lifecycle)).into(),
        format!("Source: {}", describe_job_endpoint(&view.source)).into(),
        format!("Destination: {}", describe_job_endpoint(&view.destination)).into(),
        format!(
            "Assigned Worker: {}",
            describe_worker_assignment(&view.assigned_worker)
        )
        .into(),
    ];
    if let Some(resource_amount) = view.resource_amount {
        rows.push(resource_amount_row(
            "Payload",
            resource_amount.amount.to_string(),
            resource_amount.resource,
            resource_catalog,
        ));
    }
    if let Some(work_amount) = view.work_amount {
        rows.push(format!("Work: {work_amount}").into());
    }
    if let Some(step) = view.field_work_step {
        rows.push(format!("Field Step: {}", describe_field_work_step(step)).into());
    }
    if let Some(cell) = view.field_work_cell {
        rows.push(format!("Field Cell: {}", describe_grid_position(cell)).into());
    }
    if let Some(recipe) = view.recipe {
        rows.push(
            format!(
                "Execution: {}",
                Into::<&'static str>::into(recipe.execution_context)
            )
            .into(),
        );
        rows.push(format!("Recipe: {}", describe_recipe(recipe_catalog, recipe.recipe)).into());
    }
    if matches!(
        view.lifecycle,
        JobLifecycle::Blocked | JobLifecycle::Suspended
    ) {
        rows.push(
            format!(
                "Blocker: {}",
                describe_job_blocker(
                    view.lifecycle,
                    view.blocker,
                    view.recipe,
                    resource_catalog,
                    recipe_catalog,
                )
            )
            .into(),
        );
    }

    InspectionDocument::new(
        view.name.clone(),
        vec![InspectionSection::new(Some("Summary"), rows)],
    )
}

fn describe_need(kind: NeedId) -> String {
    if kind == need_ids::HUNGER {
        "hunger".to_string()
    } else if kind == need_ids::THIRST {
        "thirst".to_string()
    } else if kind == need_ids::REST {
        "rest".to_string()
    } else {
        format!("unknown need {:#x}", kind.raw())
    }
}

fn describe_household(view: &HouseholdInspectionView) -> String {
    match view {
        HouseholdInspectionView::None => "No household".to_string(),
        HouseholdInspectionView::Household => "Household".to_string(),
    }
}

fn describe_growth(view: &SettlementGrowthInspectionView) -> String {
    match view {
        SettlementGrowthInspectionView::NoEligibleCouple => "no eligible couple".to_string(),
        SettlementGrowthInspectionView::Blocked {
            household, blocker, ..
        } => format!(
            "{} blocked by {}",
            describe_household(household),
            describe_growth_blocker(*blocker)
        ),
        SettlementGrowthInspectionView::Progressing {
            household,
            progress_display,
            required_display,
            ..
        } => format!(
            "{} progressing {}/{}",
            describe_household(household),
            progress_display,
            required_display
        ),
    }
}

fn describe_growth_residence(view: &SettlementGrowthInspectionView) -> Option<String> {
    let residence = match view {
        SettlementGrowthInspectionView::NoEligibleCouple => return None,
        SettlementGrowthInspectionView::Blocked { residence, .. }
        | SettlementGrowthInspectionView::Progressing { residence, .. } => residence,
    };

    match residence {
        ResidenceInspectionView::None => Some("Home: no assigned shelter.".to_string()),
        ResidenceInspectionView::Residence {
            name,
            occupant_usage,
            household_usage,
        } => {
            let mut line = format!("Home: {name}");
            if let Some((used, capacity)) = occupant_usage {
                let _ = write!(line, ". Occupants {used}/{capacity}");
            }
            if let Some((used, capacity)) = household_usage {
                let _ = write!(line, ". Households {used}/{capacity}");
            }
            line.push('.');
            Some(line)
        }
    }
}

const fn describe_growth_blocker(blocker: PopulationGrowthBlocker) -> &'static str {
    match blocker {
        PopulationGrowthBlocker::Housing => "housing",
        PopulationGrowthBlocker::Food => "food",
    }
}

fn describe_intention(view: &CitizenIntentionView) -> String {
    match view {
        CitizenIntentionView::Idle => "Idle".to_string(),
        CitizenIntentionView::Roam => "Roam".to_string(),
        CitizenIntentionView::AvoidDanger => "Avoid danger".to_string(),
        CitizenIntentionView::SatisfyNeed(need) => format!("Satisfy {}", describe_need(*need)),
        CitizenIntentionView::ExecuteSettlementJob { job_name } => job_name.clone(),
    }
}

fn describe_resource_node_seasonal_status(view: ResourceNodeSeasonalStatusView) -> String {
    match view {
        ResourceNodeSeasonalStatusView::Peak => "active".to_string(),
        ResourceNodeSeasonalStatusView::Reduced => "reduced".to_string(),
        ResourceNodeSeasonalStatusView::Dormant { next_active_season } => {
            match next_active_season {
                NextActiveSeasonView::Known(next_active_season) => format!(
                    "dormant until {}",
                    Into::<&'static str>::into(next_active_season).to_lowercase()
                ),
                NextActiveSeasonView::Unavailable => {
                    "dormant (next active season unavailable)".to_string()
                }
            }
        }
    }
}

fn describe_activity(
    view: &CitizenActivityView,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> String {
    match view {
        CitizenActivityView::MoveToEntity { target_name } => format!("Move to {target_name}"),
        CitizenActivityView::MoveToArea { center_x, center_y } => {
            format!("Move near ({center_x}, {center_y})")
        }
        CitizenActivityView::Harvest {
            source_name,
            resource,
            amount,
        } => format!(
            "Harvest {amount} {} from {source_name}",
            resource_catalog.display_label(*resource)
        ),
        CitizenActivityView::PickUp {
            source_name,
            resource,
            amount,
        } => format!(
            "Pick up {amount} {} from {source_name}",
            resource_catalog.display_label(*resource)
        ),
        CitizenActivityView::Collect {
            workstation_name,
            resource,
            amount,
        } => format!(
            "Collect {amount} {} from {workstation_name}",
            resource_catalog.display_label(*resource)
        ),
        CitizenActivityView::Store {
            destination_name,
            resource,
            amount,
        } => format!(
            "Store {amount} {} at {destination_name}",
            resource_catalog.display_label(*resource)
        ),
        CitizenActivityView::Deliver {
            site_name,
            resource,
            amount,
        } => format!(
            "Deliver {amount} {} to {site_name}",
            resource_catalog.display_label(*resource)
        ),
        CitizenActivityView::Feed {
            workstation_name,
            direct_to_workbench,
            resource,
            amount,
        } => {
            let resource_label = resource_catalog.display_label(*resource);
            if *direct_to_workbench {
                format!("Load {amount} {resource_label} to workbench at {workstation_name}")
            } else {
                format!("Restock {amount} {resource_label} at {workstation_name}")
            }
        }
        CitizenActivityView::HarvestWork {
            source_name,
            using_tool,
            remaining_duration,
        } => {
            let tool_text = if *using_tool { " with tool" } else { "" };
            let duration = format_activity_remaining_duration(*remaining_duration);
            format!("Harvest work at {source_name}{tool_text} ({duration} remaining)")
        }
        CitizenActivityView::HuntWork {
            target_name,
            remaining_duration,
        } => {
            let duration = format_activity_remaining_duration(*remaining_duration);
            format!("Hunt {target_name} ({duration} remaining)")
        }
        CitizenActivityView::Strike { target_name } => format!("Strike {target_name}"),
        CitizenActivityView::ConstructionWork { site_name, amount } => {
            format!("Build {site_name} ({amount} work)")
        }
        CitizenActivityView::ForestryWork { sapling_name } => {
            format!("Tend {sapling_name}")
        }
        CitizenActivityView::FieldWorkSession {
            field_name,
            step,
            session,
        } => {
            let cell_suffix = if session.total_cells == 1 { "" } else { "s" };
            format!(
                "{} {field_name} ({} cell{cell_suffix})",
                step.diagnostic_label(),
                session.total_cells,
            )
        }
        CitizenActivityView::FieldWork {
            field_name,
            step,
            target_cell,
            remaining_duration,
        } => {
            let duration = format_activity_remaining_duration(*remaining_duration);
            format!(
                "{} {field_name} at {} ({duration} remaining)",
                step.diagnostic_label(),
                describe_grid_position(*target_cell)
            )
        }
        CitizenActivityView::ApplyFieldWork {
            field_name,
            step,
            target_cell,
        } => {
            format!(
                "{} {field_name} at {}",
                step.diagnostic_label(),
                describe_grid_position(*target_cell)
            )
        }
        CitizenActivityView::RecipeWork {
            workstation_name,
            on_workbench,
            recipe,
            amount,
        } => {
            let recipe_label = recipe_catalog.label(*recipe);
            if *on_workbench {
                format!("Run {recipe_label} on workbench at {workstation_name} ({amount} work)")
            } else {
                format!("Run {recipe_label} at {workstation_name} ({amount} work)")
            }
        }
        CitizenActivityView::StartUnattendedRecipeProcess {
            workstation_name,
            on_workbench,
            recipe,
            amount,
        } => {
            let recipe_label = recipe_catalog.label(*recipe);
            if *on_workbench {
                format!(
                    "Start unattended {recipe_label} on workbench at {workstation_name} ({amount} work)"
                )
            } else {
                format!("Start unattended {recipe_label} at {workstation_name} ({amount} work)")
            }
        }
        CitizenActivityView::UnloadUnattendedRecipeOutput {
            workstation_name,
            on_workbench,
            recipe,
            expected_output_amount,
        } => {
            let recipe_label = recipe_catalog.label(*recipe);
            if *on_workbench {
                format!(
                    "Unload completed {recipe_label} from workbench at {workstation_name} ({expected_output_amount} output)"
                )
            } else {
                format!(
                    "Unload completed {recipe_label} at {workstation_name} ({expected_output_amount} output)"
                )
            }
        }
        CitizenActivityView::PortableRecipeWork { recipe, amount } => {
            format!(
                "Handcraft {} ({amount} work)",
                recipe_catalog.label(*recipe)
            )
        }
        CitizenActivityView::ConsumeCarriedResourceWork {
            resource,
            amount,
            remaining_duration,
        } => {
            let duration = format_activity_remaining_duration(*remaining_duration);
            let verb = if resource_catalog
                .has_semantic(*resource, resource_semantics::LAST_RESORT_EDIBLE)
            {
                "Chew"
            } else {
                "Consume"
            };
            format!(
                "{verb} {amount} {} ({duration} remaining)",
                resource_catalog.display_label(*resource)
            )
        }
        CitizenActivityView::ConsumeCarriedResource { resource, amount } => {
            let verb = if resource_catalog
                .has_semantic(*resource, resource_semantics::LAST_RESORT_EDIBLE)
            {
                "Eat"
            } else {
                "Consume"
            };
            format!(
                "{verb} {amount} {}",
                resource_catalog.display_label(*resource)
            )
        }
        CitizenActivityView::Drink => "Drink".to_string(),
        CitizenActivityView::Forage => "Forage".to_string(),
        CitizenActivityView::Rest { remaining_duration } => remaining_duration
            .map(|remaining_duration| {
                format!(
                    "Resting ({} remaining)",
                    format_activity_remaining_duration(remaining_duration)
                )
            })
            .unwrap_or_else(|| "Resting".to_string()),
        CitizenActivityView::EnterBuilding => "Entering building".to_string(),
        CitizenActivityView::ExitBuilding => "Exiting building".to_string(),
    }
}

fn describe_rest_target(view: &RestInspectionView) -> String {
    match &view.target {
        RestTargetInspectionView::Residence { name } => format!("Residence ({name})"),
        RestTargetInspectionView::Shelter { name } => format!("Shelter ({name})"),
        RestTargetInspectionView::InPlace => "Current position".to_string(),
        RestTargetInspectionView::Unavailable { reason } => match reason {
            RestPlanAvailabilityView::MissingSettlement => {
                "Unavailable (no settlement)".to_string()
            }
            RestPlanAvailabilityView::InvalidResidence => {
                "Unavailable (invalid residence)".to_string()
            }
        },
    }
}

fn describe_rest_quality(view: RestQualityInspectionView) -> String {
    let source = match view.source {
        RestQualitySourceView::InPlaceBaseline => "In-place baseline",
        RestQualitySourceView::RestSpot => "Rest spot",
        RestQualitySourceView::AuthoredShelter => "Authored shelter",
        RestQualitySourceView::FallbackShelter => "Shelter fallback",
    };
    if !view.residence_bonus && view.crowding.is_none() {
        format!("{source} {:.2}x", view.effective_multiplier)
    } else {
        let mut notes = Vec::new();
        if view.residence_bonus {
            notes.push("residence bonus".to_string());
        }
        if let Some(crowding) = view.crowding {
            notes.push(format!(
                "crowded {}/{}, {:.2}x crowding",
                crowding.occupied_sleep_slots,
                crowding.sleep_slot_capacity,
                crowding.crowding_multiplier
            ));
        }
        format!(
            "{source} {:.2}x -> {:.2}x effective ({})",
            view.source_multiplier,
            view.effective_multiplier,
            notes.join(", ")
        )
    }
}

fn format_activity_remaining_duration(duration: GameTimeDuration) -> String {
    if duration.as_hours() > 0 {
        return super::format_game_time_duration(&duration);
    }

    format!("{} min", duration.as_minutes_ceil().max(1))
}

fn format_authored_harvest_duration(duration: GameTimeDuration) -> String {
    duration.format_hours_with_unit()
}

fn describe_named_entities(entities: &[NamedEntityView]) -> String {
    if entities.is_empty() {
        "none".to_string()
    } else {
        entities
            .iter()
            .map(|entity| entity.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn field_work_session_rows(
    activity: Option<&CitizenActivityView>,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionRow> {
    let Some(CitizenActivityView::FieldWorkSession { session, .. }) = activity else {
        return Vec::new();
    };

    let mut rows = vec![
        format!(
            "Session: {} cells, {} complete",
            session.total_cells, session.completed_cells
        )
        .into(),
        format!(
            "Current Target: {}",
            describe_grid_position(session.current_target_cell)
        )
        .into(),
    ];
    if let Some(payload) = session.carried_payload {
        rows.push(resource_amount_row(
            "Session Cargo",
            payload.amount.to_string(),
            payload.resource,
            resource_catalog,
        ));
    }
    rows
}

fn describe_related_jobs(jobs: &[RelatedJobView]) -> String {
    if jobs.is_empty() {
        "none".to_string()
    } else {
        jobs.iter()
            .map(|job| {
                let mut label = format!(
                    "{} ({})",
                    describe_job_kind(job.kind),
                    Into::<&'static str>::into(job.lifecycle)
                );
                if let Some(cell) = job.field_work_cell {
                    let _ = write!(label, " at {}", describe_grid_position(cell));
                }
                label
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn describe_grid_position(position: GridPosition) -> String {
    format!("({}, {})", position.0.x, position.0.y)
}

fn describe_field_footprint(footprint: FieldFootprintInspectionView) -> String {
    match footprint.bounds {
        Some(bounds) => format!(
            "{} cells ({}x{} at {}, {})",
            footprint.area, bounds.size.x, bounds.size.y, bounds.min.x, bounds.min.y
        ),
        None => format!("{} cells", footprint.area),
    }
}

fn describe_field_cell_progress(view: &CultivatedFieldInspectionView) -> String {
    let mut parts = Vec::new();
    push_count_label(&mut parts, view.cell_progress.fallow_cells, "fallow");
    push_count_label(&mut parts, view.cell_progress.prepared_cells, "plowed");
    push_count_label(&mut parts, view.cell_progress.sown_cells, "sown");
    push_count_label(&mut parts, view.cell_progress.growing_cells, "growing");
    push_count_label(
        &mut parts,
        view.cell_progress.harvestable_cells,
        "harvest-ready",
    );
    push_count_label(&mut parts, view.cell_progress.harvested_cells, "harvested");

    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(", ")
    }
}

fn describe_active_field_cells(view: &CultivatedFieldInspectionView) -> String {
    let mut parts = Vec::new();
    push_count_label(&mut parts, view.cell_progress.plowing_cells, "plowing");
    push_count_label(&mut parts, view.cell_progress.sowing_cells, "sowing");
    push_count_label(&mut parts, view.cell_progress.tending_cells, "tending");
    push_count_label(
        &mut parts,
        view.cell_progress.harvesting_cells,
        "harvesting",
    );

    if parts.is_empty() {
        "none active".to_string()
    } else {
        parts.join(", ")
    }
}

fn push_count_label(parts: &mut Vec<String>, count: u32, label: &str) {
    if count > 0 {
        parts.push(format!("{count} {label}"));
    }
}

fn describe_field_season_status(view: &CultivatedFieldInspectionView) -> String {
    match &view.season_status {
        FieldSeasonStatusView::Active { seasons } => {
            format!("active ({})", describe_season_list(seasons))
        }
        FieldSeasonStatusView::Waiting { seasons } => {
            format!("waiting for {}", describe_season_list(seasons))
        }
        FieldSeasonStatusView::NoPendingWork => "no pending seasonal work".to_string(),
        FieldSeasonStatusView::UnknownCrop => "crop tuning unavailable".to_string(),
    }
}

fn describe_field_next_work(view: &FieldWorkInspectionView) -> String {
    view.step.map_or_else(
        || "none".to_string(),
        |step| Into::<&'static str>::into(step).to_string(),
    )
}

fn describe_field_work_status(
    status: &FieldWorkStatusView,
    resource_catalog: &ResourceCatalog,
) -> String {
    match status {
        FieldWorkStatusView::Ready => "ready".to_string(),
        FieldWorkStatusView::NoPendingWork => "no pending seasonal work".to_string(),
        FieldWorkStatusView::UnknownCrop => "crop tuning unavailable".to_string(),
        FieldWorkStatusView::Blocked(blocker) => {
            describe_field_work_blocker(blocker, resource_catalog)
        }
    }
}

fn describe_planned_field_cell(
    cell: &PlannedFieldCellInspectionView,
    resource_catalog: &ResourceCatalog,
) -> String {
    let live_job = cell.live_job.map_or_else(
        || "no live job".to_string(),
        |job| {
            let lifecycle = Into::<&'static str>::into(job.lifecycle);
            job.blocker.map_or_else(
                || format!("live job {lifecycle}"),
                |blocker| {
                    format!(
                        "live job {lifecycle}; blocker {}",
                        diagnostic_job_blocker_label(blocker, resource_catalog)
                    )
                },
            )
        },
    );
    format!(
        "Cell {}, {}: {} ({}, {})",
        cell.target_cell.coords().x,
        cell.target_cell.coords().y,
        Into::<&'static str>::into(cell.step),
        describe_field_work_status(&cell.status, resource_catalog),
        live_job
    )
}

fn bool_label(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn describe_field_work_blocker(
    blocker: &FieldWorkBlockerView,
    resource_catalog: &ResourceCatalog,
) -> String {
    match blocker {
        FieldWorkBlockerView::Season { seasons } => {
            format!(
                "blocked by season; waiting for {}",
                describe_season_list(seasons)
            )
        }
        FieldWorkBlockerView::MissingSeed {
            resource,
            required,
            public,
        } => format!(
            "blocked by seed supply; need {required} {}, {public} public",
            resource_catalog.label(*resource)
        ),
        FieldWorkBlockerView::SeedProtectedForFood { resource } => format!(
            "blocked by seed supply; {} is protected for food",
            resource_catalog.label(*resource)
        ),
        FieldWorkBlockerView::SeedProtectedForSeed { resource, reserved } => format!(
            "blocked by seed supply; {} seed reserve protected ({reserved} reserved)",
            resource_catalog.label(*resource)
        ),
        FieldWorkBlockerView::SeedReservedElsewhere {
            resource,
            required,
            reserved,
        } => format!(
            "blocked by seed supply; need {required} {}, {reserved} reserved elsewhere",
            resource_catalog.label(*resource)
        ),
        FieldWorkBlockerView::MissingTool { resource, access } => format!(
            "blocked by tool access; {} ({})",
            resource_catalog.label(*resource),
            describe_tool_access(*access)
        ),
        FieldWorkBlockerView::RouteUnavailable => "blocked by route".to_string(),
        FieldWorkBlockerView::StorageFull { resource } => resource.map_or_else(
            || "blocked by storage capacity".to_string(),
            |resource| {
                format!(
                    "blocked by storage capacity for {}",
                    resource_catalog.label(resource)
                )
            },
        ),
        FieldWorkBlockerView::Job(blocker) => {
            diagnostic_job_blocker_label(*blocker, resource_catalog)
        }
    }
}

fn describe_season_list(seasons: &[Season]) -> String {
    if seasons.is_empty() {
        "no authored season".to_string()
    } else {
        seasons
            .iter()
            .map(|season| season.display_name())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn describe_tool_access(view: ToolAccessView) -> String {
    match view {
        ToolAccessView::PlayerSettlementUnavailable => "player settlement unavailable".to_string(),
        ToolAccessView::NoneInPublicStorage => "none in public storage".to_string(),
        ToolAccessView::Public(count) => format!("{count} public"),
    }
}

const fn describe_storage_access(access: StorageAccess) -> &'static str {
    match access {
        StorageAccess::Public => "public",
        StorageAccess::Restricted => "restricted",
        StorageAccess::InTransit => "in transit",
        StorageAccess::CommittedDestination => "committed destination",
    }
}

fn storage_rows(storage: &StorageView, resource_catalog: &ResourceCatalog) -> Vec<InspectionRow> {
    let (used, capacity) = storage.usage();
    vec![
        InspectionRow::labeled_text("Storage", format!("{used}/{capacity}")),
        InspectionRow::labeled_text("Access", describe_storage_access(storage.access)),
        inventory_row("Stored", &storage.stored, resource_catalog),
    ]
}

const fn describe_site_blocker(view: ConstructionSiteBlockerView) -> Option<&'static str> {
    match view {
        ConstructionSiteBlockerView::None => None,
        ConstructionSiteBlockerView::NoActiveJobs => {
            Some("no active supply or work jobs are progressing this site")
        }
    }
}

const fn describe_harvestable(view: ResourceNodeHarvestStatusView) -> &'static str {
    match view {
        ResourceNodeHarvestStatusView::Ready => "yes",
        ResourceNodeHarvestStatusView::Blocked(_) => "no",
    }
}

const fn describe_wildlife_exploration(view: WildlifeExplorationViewState) -> &'static str {
    match view {
        WildlifeExplorationViewState::Visible => "currently visible",
        WildlifeExplorationViewState::DebugVisibleHidden => "debug only (currently unseen)",
    }
}

const fn describe_resource_node_exploration(
    view: ResourceNodeExplorationViewState,
) -> &'static str {
    match view {
        ResourceNodeExplorationViewState::Discovered => "discovered",
        ResourceNodeExplorationViewState::DebugVisibleUndiscovered => "debug only (undiscovered)",
    }
}

const fn describe_job_kind(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Harvest => "Harvest",
        JobKind::Hunt => "Hunt",
        JobKind::ForestryWork => "Forestry Work",
        JobKind::FieldWork => "Field Work",
        JobKind::HaulToPublicStorage => "Return To Storage",
        JobKind::HaulToConstruction => "Supply Construction",
        JobKind::ConstructionWork => "Construction Work",
        JobKind::HaulToWorkstationInput => "Supply Workstation",
        JobKind::RecipeExecution => "Recipe Work",
        JobKind::HaulWorkstationOutputToStorage => "Store Workstation Output",
    }
}

const fn describe_field_work_step(step: FieldWorkStep) -> &'static str {
    match step {
        FieldWorkStep::Plowing => "Plowing",
        FieldWorkStep::Sowing => "Sowing",
        FieldWorkStep::Tending => "Tending",
        FieldWorkStep::Harvesting => "Harvesting",
    }
}

fn describe_job_blocker(
    lifecycle: JobLifecycle,
    blocker: Option<JobBlocker>,
    recipe: Option<crate::gameplay::presentation::support::JobRecipeSnapshot>,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> String {
    match lifecycle {
        JobLifecycle::Blocked => blocker
            .and_then(|blocker| {
                recipe.and_then(|recipe| {
                    describe_recipe_job_blocker(blocker, recipe, resource_catalog, recipe_catalog)
                })
            })
            .or_else(|| {
                blocker.map(|blocker| diagnostic_job_blocker_label(blocker, resource_catalog))
            })
            .unwrap_or_else(|| "the worker lost a valid route or target".to_string()),
        JobLifecycle::Suspended => {
            "the worker was interrupted by a higher-priority need".to_string()
        }
        _ => "no blocker".to_string(),
    }
}

fn describe_recipe_job_blocker(
    blocker: JobBlocker,
    recipe: crate::gameplay::presentation::support::JobRecipeSnapshot,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> Option<String> {
    let definition = recipe_definition(recipe_catalog, recipe.recipe)?;
    let recipe_label = describe_recipe(recipe_catalog, recipe.recipe);

    match blocker {
        JobBlocker::SourceDepleted { .. } | JobBlocker::SourceProtectedForFood { .. } => {
            definition.inputs.first().map(|input| {
                format!(
                    "missing {} for {recipe_label}",
                    resource_catalog.display_label(input.resource)
                )
            })
        }
        JobBlocker::WorkstationInvalid {
            reason: WorkstationJobBlocker::MissingWorkbenchInputs,
            ..
        } => definition.inputs.first().map(|input| {
            format!(
                "workbench waiting for {} for {recipe_label}",
                resource_catalog.display_label(input.resource)
            )
        }),
        JobBlocker::DestinationFull { .. }
        | JobBlocker::WorkstationInvalid {
            reason: WorkstationJobBlocker::OutputBlocked,
            ..
        } => definition.outputs.first().map(|output| {
            format!(
                "{} output blocked for {recipe_label}",
                resource_catalog.display_label(output.resource)
            )
        }),
        JobBlocker::RouteUnavailable { .. } => {
            Some(format!("route unavailable for {recipe_label}"))
        }
        JobBlocker::WorkstationInvalid {
            reason: WorkstationJobBlocker::NoReadyWorkbench,
            ..
        } => Some(format!("{recipe_label} has no ready workbench")),
        JobBlocker::WorkstationInvalid {
            reason: WorkstationJobBlocker::NoExecutionSlots,
            ..
        } => Some(format!("{recipe_label} has no free execution slot")),
        JobBlocker::WorkstationInvalid {
            reason: WorkstationJobBlocker::InvalidState,
            ..
        } => Some(format!("{recipe_label} has no usable execution slot")),
        _ => None,
    }
}

fn describe_job_endpoint(view: &JobEndpointView) -> String {
    match view {
        JobEndpointView::None => "none".to_string(),
        JobEndpointView::Entity(name) => name.clone(),
        JobEndpointView::AnyPublicStorage => "any public storage".to_string(),
    }
}

fn describe_worker_assignment(view: &WorkerAssignmentView) -> String {
    match view {
        WorkerAssignmentView::Unassigned => "none".to_string(),
        WorkerAssignmentView::Assigned(name) => name.clone(),
    }
}

fn describe_recipe(
    recipe_catalog: &RecipeCatalog,
    recipe: crate::gameplay::crafting::RecipeId,
) -> String {
    recipe_catalog.label(recipe).to_string()
}

fn resource_amount_row(
    label: impl Into<String>,
    quantity: impl Into<String>,
    resource: ResourceId,
    resource_catalog: &ResourceCatalog,
) -> InspectionRow {
    InspectionRow::new(
        Some(label),
        quantity_resource_spans(
            quantity,
            resource,
            ResourceTextFallbackPolicy::Label,
            resource_catalog,
        ),
    )
}

fn inventory_row(
    label: impl Into<String>,
    inventory: &Inventory,
    resource_catalog: &ResourceCatalog,
) -> InspectionRow {
    InspectionRow::new(
        Some(label),
        list_row_spans(
            inventory
                .iter()
                .map(|(resource, amount)| {
                    quantity_resource_spans(
                        amount.to_string(),
                        resource,
                        ResourceTextFallbackPolicy::Label,
                        resource_catalog,
                    )
                })
                .collect(),
            "none",
        ),
    )
}

fn material_progress_row(
    label: impl Into<String>,
    progress: &[ConstructionMaterialProgressView],
    resource_catalog: &ResourceCatalog,
) -> InspectionRow {
    InspectionRow::new(
        Some(label),
        list_row_spans(
            progress
                .iter()
                .map(|entry| {
                    [
                        resource_spans(
                            entry.resource,
                            ResourceTextFallbackPolicy::Label,
                            resource_catalog,
                        ),
                        vec![InspectionSpan::text(format!(
                            " {}/{}",
                            entry.delivered, entry.required
                        ))],
                    ]
                    .concat()
                })
                .collect(),
            "none",
        ),
    )
}

fn resource_amounts_row(
    label: impl Into<String>,
    amounts: &[ResourceAmountView],
    resource_catalog: &ResourceCatalog,
) -> InspectionRow {
    InspectionRow::new(
        Some(label),
        list_row_spans(
            amounts
                .iter()
                .map(|entry| {
                    quantity_resource_spans(
                        entry.amount.to_string(),
                        entry.resource,
                        ResourceTextFallbackPolicy::Label,
                        resource_catalog,
                    )
                })
                .collect(),
            "none",
        ),
    )
}

fn resource_row(
    label: impl Into<String>,
    resource: ResourceId,
    fallback_policy: ResourceTextFallbackPolicy,
    resource_catalog: &ResourceCatalog,
) -> InspectionRow {
    InspectionRow::new(
        Some(label),
        resource_spans(resource, fallback_policy, resource_catalog),
    )
}

fn list_row_spans(entries: Vec<Vec<InspectionSpan>>, empty_text: &str) -> Vec<InspectionSpan> {
    if entries.is_empty() {
        vec![InspectionSpan::text(empty_text)]
    } else {
        join_span_groups(entries, ", ")
    }
}

fn join_span_groups(entries: Vec<Vec<InspectionSpan>>, separator: &str) -> Vec<InspectionSpan> {
    let mut spans = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        if index > 0 {
            spans.push(InspectionSpan::text(separator));
        }
        spans.extend(entry);
    }
    spans
}

fn quantity_resource_spans(
    quantity: impl Into<String>,
    resource: ResourceId,
    fallback_policy: ResourceTextFallbackPolicy,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionSpan> {
    [
        vec![InspectionSpan::quantity(quantity)],
        vec![InspectionSpan::text(" ")],
        resource_spans(resource, fallback_policy, resource_catalog),
    ]
    .concat()
}

fn resource_spans(
    resource: ResourceId,
    fallback_policy: ResourceTextFallbackPolicy,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionSpan> {
    vec![InspectionSpan::resource(
        resource,
        fallback_policy,
        fallback_policy.text(resource, resource_catalog),
    )]
}

fn format_overview_next_step(view: SettlementOverviewNextStepView) -> String {
    match view {
        SettlementOverviewNextStepView::WaitingForSettlementState => {
            "Waiting for settlement state".to_string()
        }
        SettlementOverviewNextStepView::Unlock(unlock) => {
            format!("Unlock {}", compact_unlock_label(unlock))
        }
        SettlementOverviewNextStepView::UnlockStorage => "Unlock Storage".to_string(),
        SettlementOverviewNextStepView::PlaceBuildingOrRaiseTarget => {
            "Place a building or raise a target".to_string()
        }
        SettlementOverviewNextStepView::InspectActiveSiteIfProgressStalls => {
            "Inspect the active site if progress stalls".to_string()
        }
        SettlementOverviewNextStepView::InspectCampOrPlaceNextStructure => {
            "Inspect camp or place the next structure".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::crafting::test_recipe_catalog;
    use crate::gameplay::read_model::diagnostics::{
        FoodDiagnostics, RecipeSupportStatus, ResourceSourceAvailability,
        ResourceSourceAvailabilityView, ResourceSourceKindStatus, ResourceSourceStatus,
        SettlementEconomyDiagnostics, SettlementFoodCoverageView, SettlementResourceDiagnostic,
        SettlementResourceStatusView, SettlementShortagesView, SettlementSleepDebtDiagnostics,
        SettlementSourceMixView, WinterReadiness,
    };
    use crate::gameplay::read_model::inspection::InspectionToken;
    use crate::gameplay::read_model::inspection::{
        HarvestWorkView, ResourceNodeInspectionTitleView, ResourceNodeInspectionView,
        ResourceNodeToolSupportView, SettlementGrowthInspectionView, SettlementOverviewEconomyView,
        SettlementOverviewInspectionView, SettlementOverviewNextStepView,
        StarterStashInspectionView, StorageView, ToolAccessView,
    };
    use crate::prelude::SettlementResourceShortage;

    #[test]
    fn job_payload_row_preserves_resource_identity_before_formatting() {
        let document = build_job_document(
            &JobInspectionView {
                name: "Haul berries".to_string(),
                kind: JobKind::HaulToPublicStorage,
                lifecycle: JobLifecycle::Open,
                source: JobEndpointView::Entity("Berry Bush".to_string()),
                destination: JobEndpointView::AnyPublicStorage,
                assigned_worker: WorkerAssignmentView::Unassigned,
                blocker: None,
                resource_amount: Some(crate::gameplay::jobs::JobResourceAmount {
                    resource: test_id("berries"),
                    amount: 3,
                }),
                work_amount: None,
                field_work_step: None,
                field_work_cell: None,
                recipe: None,
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let payload_row = document.sections[0]
            .rows
            .iter()
            .find(|row| row.label.as_deref() == Some("Payload"))
            .expect("job payload row should be present");
        assert_eq!(payload_row.compat_text(), "Payload: 3 Berries");
        assert_eq!(
            payload_row.spans[2].tokens,
            vec![InspectionToken::resource(
                test_id("berries"),
                ResourceTextFallbackPolicy::Label,
                "Berries",
            )]
        );
    }

    #[test]
    fn job_document_displays_field_work_step() {
        let document = build_job_document(
            &JobInspectionView {
                name: "Plowing North Field".to_string(),
                kind: JobKind::FieldWork,
                lifecycle: JobLifecycle::Open,
                source: JobEndpointView::Entity("North Field".to_string()),
                destination: JobEndpointView::None,
                assigned_worker: WorkerAssignmentView::Unassigned,
                blocker: None,
                resource_amount: None,
                work_amount: Some(7),
                field_work_step: Some(FieldWorkStep::Plowing),
                field_work_cell: Some(GridPosition::new(3, 4)),
                recipe: None,
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let summary = &document.sections[0].rows;
        assert!(
            summary
                .iter()
                .any(|row| row.compat_text() == "Kind: Field Work")
        );
        assert!(
            summary
                .iter()
                .any(|row| row.compat_text() == "Field Step: Plowing")
        );
        assert!(
            summary
                .iter()
                .any(|row| row.compat_text() == "Field Cell: (3, 4)")
        );
    }

    #[test]
    fn describe_activity_displays_field_work_target_cell() {
        let activity = describe_activity(
            &CitizenActivityView::ApplyFieldWork {
                field_name: "North Field".to_string(),
                step: FieldWorkStep::Sowing,
                target_cell: GridPosition::new(3, 4),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        assert_eq!(activity, "Sowing North Field at (3, 4)");
    }

    #[test]
    fn describe_activity_keeps_single_field_work_label_unchanged() {
        let activity = describe_activity(
            &CitizenActivityView::FieldWork {
                field_name: "North Field".to_string(),
                step: FieldWorkStep::Sowing,
                target_cell: GridPosition::new(3, 4),
                remaining_duration: GameTimeDuration::from_hours(2),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        assert_eq!(activity, "Sowing North Field at (3, 4) (2 hours remaining)");
    }

    #[test]
    fn describe_activity_displays_timed_rest_duration() {
        let activity = describe_activity(
            &CitizenActivityView::Rest {
                remaining_duration: Some(GameTimeDuration::from_hours_f32(2.5)),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        assert_eq!(activity, "Resting (2 hours remaining)");
    }

    #[test]
    fn citizen_activity_rows_describe_multi_cell_field_sessions_aggregately() {
        let document = build_citizen_document(
            &CitizenInspectionView {
                name: "Aster".to_string(),
                life_stage: CitizenLifeStage::Adult,
                sex: LivingSex::Female,
                partner: None,
                parents: Vec::new(),
                dependents: Vec::new(),
                life_state: LifeState::Alive,
                maturation: None,
                household: HouseholdInspectionView::None,
                intention: CitizenIntentionView::ExecuteSettlementJob {
                    job_name: "Sow (2, 2)".to_string(),
                },
                activity: Some(CitizenActivityView::FieldWorkSession {
                    field_name: "North Field".to_string(),
                    step: FieldWorkStep::Sowing,
                    session: FieldWorkSessionSummaryView {
                        total_cells: 3,
                        completed_cells: 1,
                        current_target_cell: GridPosition::new(3, 2),
                        carried_payload: Some(ResourceAmountView {
                            resource: test_id("barley_grain"),
                            amount: 3,
                        }),
                    },
                }),
                rest: None,
                claimed_jobs: Vec::new(),
                health: Health::default(),
                needs: Needs::default(),
                carried: Inventory::default(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let state_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("State"))
            .expect("state section should be present");
        let row_texts = state_section
            .rows
            .iter()
            .map(InspectionRow::compat_text)
            .collect::<Vec<_>>();

        assert!(row_texts.contains(&"Activity: Sowing North Field (3 cells)".to_string()));
        assert!(row_texts.contains(&"Session: 3 cells, 1 complete".to_string()));
        assert!(row_texts.contains(&"Current Target: (3, 2)".to_string()));
        assert!(row_texts.contains(&"Session Cargo: 3 Barley Grain".to_string()));
    }

    #[test]
    fn settlement_overview_resource_rows_preserve_identity_before_formatting() {
        let sticks = test_id("sticks");
        let stone = test_id("stone");
        let wooden_harpoon = test_id("wooden_harpoon");
        let document = build_settlement_overview_document(
            &SettlementOverviewInspectionView {
                attention: SettlementOverviewAttentionView::Stable,
                population: SettlementPopulationCounts {
                    total: 2,
                    adults: 2,
                    children: 0,
                    ..Default::default()
                },
                growth: SettlementGrowthInspectionView::NoEligibleCouple,
                blocked_work: None,
                next_step: SettlementOverviewNextStepView::UnlockStorage,
                economy: SettlementOverviewEconomyView::Economy(SettlementEconomyDiagnostics {
                    food: SettlementFoodCoverageView::Unavailable,
                    sleep: None,
                    source_mix: SettlementSourceMixView::Entries(vec![(
                        sticks,
                        ResourceSourceStatus {
                            source_count: 2,
                            ready_sources: 1,
                            blockers: Vec::new(),
                            kind_entries: vec![ResourceSourceKindStatus {
                                kind_label: "Scrub".to_string(),
                                source_count: 2,
                                ready_sources: 1,
                                shared_root_count: 1,
                                shared_resources: vec![stone],
                            }],
                        },
                    )]),
                    forestry: None,
                    pending_timber_recovery: None,
                    shortages: SettlementShortagesView::Entries(vec![
                        SettlementResourceDiagnostic {
                            shortage: SettlementResourceShortage {
                                resource: wooden_harpoon,
                                owned: 0,
                                target: 2,
                                deficit: 2,
                            },
                            status: SettlementResourceStatusView::Recipe(
                                RecipeSupportStatus::MissingInput {
                                    resource: sticks,
                                    availability: ResourceSourceAvailabilityView {
                                        resource: sticks,
                                        availability:
                                            ResourceSourceAvailability::ReadySourcesAvailable,
                                    },
                                },
                            ),
                        },
                    ]),
                }),
                generation_rows: Vec::new(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &crate::gameplay::construction::test_construction_catalog(),
        );

        let economy_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("Economy"))
            .expect("economy section should be present");
        let source_mix_row = economy_section
            .rows
            .iter()
            .find(|row| row.label.as_deref() == Some("Source mix"))
            .expect("source mix row should be present");
        let missing_row = economy_section
            .rows
            .iter()
            .find(|row| row.label.as_deref() == Some("Missing"))
            .expect("missing row should be present");

        assert_eq!(
            source_mix_row.compat_text(),
            "Source mix: Sticks 1/2 ready (Scrub 1/2, 1/2 share Stone)"
        );
        assert_eq!(
            collect_row_resource_tokens(source_mix_row),
            vec![sticks, stone]
        );
        assert_eq!(
            missing_row.compat_text(),
            "Missing: Harpoons 0/2 -> needs Sticks"
        );
        assert_eq!(
            collect_row_resource_tokens(missing_row),
            vec![wooden_harpoon, sticks]
        );
    }

    #[test]
    fn settlement_overview_rows_surface_emergency_food_status() {
        let document = build_settlement_overview_document(
            &SettlementOverviewInspectionView {
                attention: SettlementOverviewAttentionView::Stable,
                population: SettlementPopulationCounts {
                    total: 2,
                    adults: 2,
                    children: 0,
                    ..Default::default()
                },
                growth: SettlementGrowthInspectionView::NoEligibleCouple,
                blocked_work: None,
                next_step: SettlementOverviewNextStepView::UnlockStorage,
                economy: SettlementOverviewEconomyView::Economy(SettlementEconomyDiagnostics {
                    food: SettlementFoodCoverageView::Coverage(FoodDiagnostics {
                        season: Season::Winter,
                        next_season: Season::Spring,
                        formatted_date: "Day 10 of Winter, Year 1".to_string(),
                        ready_target: 4,
                        stable_target: 2,
                        convertible_owned: 6,
                        convertible_meal_value: 6,
                        stable_meal_value_target: 20,
                        fresh_owned: 0,
                        fetchable_ready_owned: 0,
                        total_ready_owned: 0,
                        fresh_target: 4,
                        preserved_owned: 0,
                        fetchable_stable_ready_owned: 0,
                        preserved_target: 2,
                        emergency_owned: 6,
                        practical_stable_convertible_owned: 6,
                        practical_stable_convertible_meal_value: 6,
                        ready_coverage_days_tenths: 0,
                        survival_coverage_days_tenths: 30,
                        recent_spoilage_loss: 0,
                        winter_readiness: WinterReadiness::Low,
                        relying_on_fresh_in_winter: false,
                        only_emergency_food_remaining: true,
                        stranded_output_ready_owned: 0,
                        pending_ready_to_unload_owned: 0,
                        blocker: None,
                    }),
                    sleep: None,
                    source_mix: SettlementSourceMixView::Empty,
                    forestry: None,
                    pending_timber_recovery: None,
                    shortages: SettlementShortagesView::Met,
                }),
                generation_rows: Vec::new(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &crate::gameplay::construction::test_construction_catalog(),
        );

        let economy_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("Economy"))
            .expect("economy section should be present");

        assert!(
            economy_section
                .rows
                .iter()
                .any(|row| row.compat_text() == "Winter reserve: low; emergency food only.")
        );
        assert!(economy_section.rows.iter().any(|row| {
            row.compat_text()
                == "Food: 0.0 days. Ready 0/4. Stable 0/2. Potential 6. Emergency 6. Survival 3.0 days."
        }));
    }

    #[test]
    fn settlement_overview_rows_surface_sleep_debt_metrics() {
        let document = build_settlement_overview_document(
            &SettlementOverviewInspectionView {
                attention: SettlementOverviewAttentionView::Stable,
                population: SettlementPopulationCounts {
                    total: 3,
                    adults: 3,
                    children: 0,
                    ..Default::default()
                },
                growth: SettlementGrowthInspectionView::NoEligibleCouple,
                blocked_work: None,
                next_step: SettlementOverviewNextStepView::UnlockStorage,
                economy: SettlementOverviewEconomyView::Economy(SettlementEconomyDiagnostics {
                    food: SettlementFoodCoverageView::Unavailable,
                    sleep: Some(SettlementSleepDebtDiagnostics {
                        average_rest_tenths: 553,
                        exhausted_citizens: 1,
                        total_citizens: 3,
                        active_sleepers: 1,
                        sheltered_sleepers: 1,
                        sleep_slot_capacity: 4,
                        bed_capacity: Some(2),
                        slot_shortage: 0,
                        best_shelter_quality_tenths: Some(14),
                    }),
                    source_mix: SettlementSourceMixView::Empty,
                    forestry: None,
                    pending_timber_recovery: None,
                    shortages: SettlementShortagesView::Met,
                }),
                generation_rows: Vec::new(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &crate::gameplay::construction::test_construction_catalog(),
        );

        let economy_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("Economy"))
            .expect("economy section should be present");
        let economy_text = economy_section
            .rows
            .iter()
            .map(InspectionRow::compat_text)
            .collect::<Vec<_>>()
            .join(" ");

        assert!(economy_text.contains("Sleep debt: avg rest 55.3, exhausted 1/3, sleeping 1."));
        assert!(
            economy_text
                .contains("Sleep capacity: 1/4 slots used, 2 beds, covered, best quality 1.4x.")
        );
    }

    #[test]
    fn storage_rows_preserve_inventory_resource_tokens_before_formatting() {
        let sticks = test_id("sticks");
        let stone = test_id("stone");
        let mut stored = Inventory::default();
        stored.add_stable(sticks, 6);
        stored.add_stable(stone, 3);
        let document = build_starter_stash_document(
            &StarterStashInspectionView {
                name: "Starter Stash".to_string(),
                storage: StorageView {
                    access: StorageAccess::Public,
                    capacity: 20,
                    stored,
                },
            },
            &crate::gameplay::economy::test_resource_catalog(),
        );

        let stored_row = document.sections[0]
            .rows
            .iter()
            .find(|row| row.label.as_deref() == Some("Stored"))
            .expect("stored row should be present");

        assert_eq!(stored_row.compat_text(), "Stored: 6 Sticks, 3 Stone");
        assert_eq!(collect_row_resource_tokens(stored_row), vec![sticks, stone]);
    }

    #[test]
    fn resource_node_rows_preserve_facet_and_tool_resource_tokens_before_formatting() {
        let berries = test_id("berries");
        let wooden_harpoon = test_id("wooden_harpoon");
        let document = build_resource_node_document(
            &ResourceNodeInspectionView {
                name: "Fishing Spot".to_string(),
                title: ResourceNodeInspectionTitleView::ResourceNode,
                presentation_family:
                    crate::gameplay::economy::test_support::test_node_presentation_family(
                        "fishing_spot",
                    ),
                species: None,
                exploration: ResourceNodeExplorationViewState::Discovered,
                kind: node_kinds::FISHING_SPOT,
                kind_label: "Fishing Spot".to_string(),
                facets: vec![ResourceNodeFacetInspectionView {
                    stock: crate::gameplay::economy::ResourceNodeStock::new(berries, 4),
                    access: crate::gameplay::economy::test_harvest_access_requirement(
                        "adjacent_walkable",
                    ),
                    harvest_work: Some(HarvestWorkView {
                        base_work_duration: GameTimeDuration::from_hours_f32(1.875),
                        tool_support: ResourceNodeToolSupportView::Tool {
                            resource: wooden_harpoon,
                            mode: HarvestToolModeView::Optional,
                            boosted_duration: GameTimeDuration::from_hours_f32(0.75),
                            access: ToolAccessView::Public(1),
                        },
                    }),
                    harvest_status: ResourceNodeHarvestStatusView::Ready,
                    seasonal_status: None,
                    max_ready: Some(6),
                    regrow_amount: None,
                    regrow_interval_display: None,
                    next_regrow_display: None,
                }],
                open_jobs: 0,
                claimed_jobs: 0,
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &HarvestAccessRuleRegistry::default(),
        );

        let facet_section = document
            .sections
            .iter()
            .find(|section| {
                section
                    .rows
                    .iter()
                    .any(|row| row.label.as_deref() == Some("Resource"))
            })
            .expect("facet section should be present");
        let resource_row = facet_section
            .rows
            .iter()
            .find(|row| row.label.as_deref() == Some("Resource"))
            .expect("resource row should be present");
        let tool_boost_row = facet_section
            .rows
            .iter()
            .find(|row| row.label.as_deref() == Some("Tool Boost"))
            .expect("tool boost row should be present");

        assert_eq!(resource_row.compat_text(), "Resource: Berries");
        assert_eq!(collect_row_resource_tokens(resource_row), vec![berries]);
        assert_eq!(
            tool_boost_row.compat_text(),
            "Tool Boost: Wooden Harpoon (optional, 0.75 hours)"
        );
        assert_eq!(
            collect_row_resource_tokens(tool_boost_row),
            vec![wooden_harpoon]
        );
    }

    #[test]
    fn citizen_activity_rows_describe_timed_consume_work_with_duration() {
        let document = build_citizen_document(
            &CitizenInspectionView {
                name: "Aster".to_string(),
                life_stage: CitizenLifeStage::Adult,
                sex: LivingSex::Female,
                partner: None,
                parents: Vec::new(),
                dependents: Vec::new(),
                life_state: LifeState::Alive,
                maturation: None,
                household: HouseholdInspectionView::None,
                intention: CitizenIntentionView::SatisfyNeed(need_ids::HUNGER),
                activity: Some(CitizenActivityView::ConsumeCarriedResourceWork {
                    resource: test_id("barley_sheaf"),
                    amount: 1,
                    remaining_duration: GameTimeDuration::from_hours_f32(2.5),
                }),
                rest: None,
                claimed_jobs: Vec::new(),
                health: Health::default(),
                needs: Needs::default(),
                carried: Inventory::default(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let state_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("State"))
            .expect("state section should be present");
        let activity_row = state_section
            .rows
            .iter()
            .find(|row| row.compat_text().starts_with("Activity: "))
            .expect("activity row should be present");

        assert_eq!(
            activity_row.compat_text(),
            "Activity: Chew 1 Barley Sheaf (2 hours remaining)"
        );
    }

    #[test]
    fn citizen_activity_rows_describe_barley_consumption_as_eating() {
        let document = build_citizen_document(
            &CitizenInspectionView {
                name: "Aster".to_string(),
                life_stage: CitizenLifeStage::Adult,
                sex: LivingSex::Female,
                partner: None,
                parents: Vec::new(),
                dependents: Vec::new(),
                life_state: LifeState::Alive,
                maturation: None,
                household: HouseholdInspectionView::None,
                intention: CitizenIntentionView::SatisfyNeed(need_ids::HUNGER),
                activity: Some(CitizenActivityView::ConsumeCarriedResource {
                    resource: test_id("barley_sheaf"),
                    amount: 1,
                }),
                rest: None,
                claimed_jobs: Vec::new(),
                health: Health::default(),
                needs: Needs::default(),
                carried: Inventory::default(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let state_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("State"))
            .expect("state section should be present");
        let activity_row = state_section
            .rows
            .iter()
            .find(|row| row.compat_text().starts_with("Activity: "))
            .expect("activity row should be present");

        assert_eq!(activity_row.compat_text(), "Activity: Eat 1 Barley Sheaf");
    }

    #[test]
    fn citizen_activity_rows_describe_rest_target_and_quality() {
        let document = build_citizen_document(
            &CitizenInspectionView {
                name: "Aster".to_string(),
                life_stage: CitizenLifeStage::Adult,
                sex: LivingSex::Female,
                partner: None,
                parents: Vec::new(),
                dependents: Vec::new(),
                life_state: LifeState::Alive,
                maturation: None,
                household: HouseholdInspectionView::None,
                intention: CitizenIntentionView::SatisfyNeed(need_ids::REST),
                activity: Some(CitizenActivityView::Rest {
                    remaining_duration: Some(GameTimeDuration::from_hours(6)),
                }),
                rest: Some(RestInspectionView {
                    target: RestTargetInspectionView::Residence {
                        name: "Hut".to_string(),
                    },
                    quality: Some(RestQualityInspectionView {
                        source: RestQualitySourceView::AuthoredShelter,
                        source_multiplier: 1.10,
                        effective_multiplier: 1.265,
                        residence_bonus: true,
                        crowding: None,
                    }),
                }),
                claimed_jobs: Vec::new(),
                health: Health::default(),
                needs: Needs::default(),
                carried: Inventory::default(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let state_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("State"))
            .expect("state section should be present");
        let row_texts = state_section
            .rows
            .iter()
            .map(InspectionRow::compat_text)
            .collect::<Vec<_>>();

        assert!(row_texts.contains(&"Rest Target: Residence (Hut)".to_string()));
        assert!(
            row_texts.contains(
                &"Rest Quality: Authored shelter 1.10x -> 1.26x effective (residence bonus)"
                    .to_string()
            )
        );
    }

    #[test]
    fn citizen_activity_rows_describe_crowded_rest_quality() {
        let document = build_citizen_document(
            &CitizenInspectionView {
                name: "Aster".to_string(),
                life_stage: CitizenLifeStage::Adult,
                sex: LivingSex::Female,
                partner: None,
                parents: Vec::new(),
                dependents: Vec::new(),
                life_state: LifeState::Alive,
                maturation: None,
                household: HouseholdInspectionView::None,
                intention: CitizenIntentionView::SatisfyNeed(need_ids::REST),
                activity: Some(CitizenActivityView::Rest {
                    remaining_duration: Some(GameTimeDuration::from_hours(6)),
                }),
                rest: Some(RestInspectionView {
                    target: RestTargetInspectionView::Shelter {
                        name: "Tent".to_string(),
                    },
                    quality: Some(RestQualityInspectionView {
                        source: RestQualitySourceView::AuthoredShelter,
                        source_multiplier: 1.10,
                        effective_multiplier: 0.94,
                        residence_bonus: false,
                        crowding: Some(RestCrowdingInspectionView {
                            occupied_sleep_slots: 2,
                            sleep_slot_capacity: 3,
                            crowding_multiplier: 0.85,
                        }),
                    }),
                }),
                claimed_jobs: Vec::new(),
                health: Health::default(),
                needs: Needs::default(),
                carried: Inventory::default(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let state_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("State"))
            .expect("state section should be present");
        let row_texts = state_section
            .rows
            .iter()
            .map(InspectionRow::compat_text)
            .collect::<Vec<_>>();

        assert!(row_texts.contains(&"Rest Target: Shelter (Tent)".to_string()));
        assert!(row_texts.contains(
            &"Rest Quality: Authored shelter 1.10x -> 0.94x effective (crowded 2/3, 0.85x crowding)"
                .to_string()
        ));
    }

    #[test]
    fn citizen_activity_rows_describe_unavailable_rest_without_quality() {
        let document = build_citizen_document(
            &CitizenInspectionView {
                name: "Aster".to_string(),
                life_stage: CitizenLifeStage::Adult,
                sex: LivingSex::Female,
                partner: None,
                parents: Vec::new(),
                dependents: Vec::new(),
                life_state: LifeState::Alive,
                maturation: None,
                household: HouseholdInspectionView::None,
                intention: CitizenIntentionView::SatisfyNeed(need_ids::REST),
                activity: None,
                rest: Some(RestInspectionView {
                    target: RestTargetInspectionView::Unavailable {
                        reason: RestPlanAvailabilityView::MissingSettlement,
                    },
                    quality: None,
                }),
                claimed_jobs: Vec::new(),
                health: Health::default(),
                needs: Needs::default(),
                carried: Inventory::default(),
            },
            &crate::gameplay::economy::test_resource_catalog(),
            &test_recipe_catalog(),
        );

        let state_section = document
            .sections
            .iter()
            .find(|section| section.title.as_deref() == Some("State"))
            .expect("state section should be present");
        let row_texts = state_section
            .rows
            .iter()
            .map(InspectionRow::compat_text)
            .collect::<Vec<_>>();

        assert!(row_texts.contains(&"Rest Target: Unavailable (no settlement)".to_string()));
        assert!(
            !row_texts
                .iter()
                .any(|row| row.starts_with("Rest Quality: "))
        );
    }

    fn collect_row_resource_tokens(row: &InspectionRow) -> Vec<ResourceId> {
        row.spans
            .iter()
            .flat_map(|span| span.tokens.iter())
            .filter_map(|token| match token {
                InspectionToken::Resource(token) => Some(token.resource),
                _ => None,
            })
            .collect()
    }
}
