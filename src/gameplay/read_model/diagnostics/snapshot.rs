use super::*;
use crate::gameplay::catalog::vanilla_ids::reservation_purposes;
use crate::gameplay::economy::{
    Reservation, ReservationKind, ReservationState, ReservesTarget, ResourceReservation,
};
use crate::gameplay::farming::{
    CropCatalog, CropWorkKind, CultivatedField, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::jobs::{
    DirtySettlementJobFamilies, FieldWorkCell, FieldWorkPlanningRow, JobsPlanningSnapshot,
    SeedDemandChainContext, SeedDemandFieldRow, build_food_demand_snapshot,
    build_seed_demand_snapshot,
};
use crate::gameplay::world::{HarvestSourceFacetsState, WorldExplorationState};

#[derive(SystemParam)]
pub struct SettlementDiagnosticsQueries<'w, 's> {
    simulation_time: Option<Res<'w, Time<Virtual>>>,
    game_time: Option<Res<'w, GameTime>>,
    exploration: Option<Res<'w, WorldExplorationState>>,
    economy_policy: Res<'w, EconomyPolicy>,
    resource_catalog: Res<'w, ResourceCatalog>,
    presentation_catalog: Res<'w, ResourcePresentationCatalog>,
    recipe_catalog: Res<'w, RecipeCatalog>,
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
    planning: Option<Res<'w, JobsPlanningSnapshot>>,
    dirty_job_families: Option<Res<'w, DirtySettlementJobFamilies>>,
    unlock_states: Query<'w, 's, &'static SettlementUnlockState>,
    storage_summaries: Query<'w, 's, &'static SettlementStorageSummary>,
    resource_targets: Query<'w, 's, &'static SettlementResourceTargets>,
    reservation_members: Query<'w, 's, &'static SettlementReservationMembers>,
    reservations: Query<
        'w,
        's,
        (
            &'static ReservesTarget,
            &'static Reservation,
            &'static ReservationState,
        ),
        With<ResourceReservation>,
    >,
    reservation_targets: Query<'w, 's, &'static StorageAccess>,
    labor_priorities: Query<'w, 's, &'static SettlementLaborPriorities>,
    growth_statuses: Query<'w, 's, &'static PopulationGrowthStatus>,
    build_queues: Query<'w, 's, &'static SettlementBuildQueue>,
    fields: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static FieldCrop,
            &'static FieldFootprint,
            &'static FieldLifecycleStage,
            &'static FieldSeasonalWorkState,
            &'static FieldHarvestState,
        ),
        With<CultivatedField>,
    >,
    citizens: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static LifeState,
            &'static CitizenLifeStage,
            &'static LivingSex,
        ),
        With<Citizen>,
    >,
    jobs: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static JobKind,
            &'static JobLifecycle,
            Option<&'static JobBlockedBy>,
        ),
        With<crate::gameplay::settlement::SettlementJob>,
    >,
    field_work_jobs: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static JobKind,
            &'static JobLifecycle,
            &'static JobSource,
            Option<&'static FieldWorkStep>,
            Option<&'static FieldWorkCell>,
        ),
        With<crate::gameplay::settlement::SettlementJob>,
    >,
    economy: EconomyDiagnosticsSnapshotQueries<'w, 's>,
    alerts: SettlementAlertQueries<'w, 's>,
}

impl SettlementDiagnosticsQueries<'_, '_> {
    pub fn unlock_state_for(&self, entity: Entity) -> Option<SettlementUnlockState> {
        self.unlock_states.get(entity).ok().cloned()
    }

    pub fn simulation_speed(&self) -> SimulationSpeedDiagnostics {
        simulation_speed_diagnostics(self.simulation_time.as_deref())
    }
}

pub fn collect_settlement_diagnostics_snapshot(
    queries: &SettlementDiagnosticsQueries,
    settlement: Option<Entity>,
) -> SettlementDiagnosticsSnapshot {
    let harvest_sources = queries.economy.recipes.economy.collect_harvest_sources();
    collect_settlement_diagnostics_snapshot_with_harvest_sources(
        queries,
        settlement,
        harvest_sources.as_slice(),
    )
}

pub fn collect_settlement_diagnostics_snapshot_with_harvest_sources(
    queries: &SettlementDiagnosticsQueries,
    settlement: Option<Entity>,
    harvest_sources: &[HarvestSourceFacetsState],
) -> SettlementDiagnosticsSnapshot {
    let simulation_speed = simulation_speed_diagnostics(queries.simulation_time.as_deref());

    let Some(settlement) = settlement else {
        return SettlementDiagnosticsSnapshot {
            settlement: None,
            population: SettlementPopulationCounts::default(),
            growth_status: None,
            simulation_speed,
            unlock_count: None,
            stock: Vec::new(),
            exploration: None,
            alert_context: None,
            alerts: Vec::new(),
            economy: None,
            farming: None,
            pending_jobs: 0,
            job_flow: SettlementJobFlowCounts::default(),
            blocked_jobs: BlockedJobSummary::default(),
            queued_builds: 0,
            labor_priorities: None,
            recommended_unlock: None,
            unlocked_building_count: 0,
        };
    };

    let population = collect_population_counts(queries, settlement);
    let unlock_state = queries.unlock_states.get(settlement).ok();
    let unlock_count = unlock_state.map(|state| state.iter().count());
    let recommended_unlock =
        unlock_state
            .and_then(recommended_unlock_definition)
            .map(|definition| {
                recommended_unlock_summary(
                    &queries.recipe_catalog,
                    queries.construction_catalog.as_deref(),
                    definition,
                )
            });
    let stock = settlement_stock_entries(
        queries.storage_summaries.get(settlement).ok(),
        &queries.resource_catalog,
        &queries.presentation_catalog,
    );
    let exploration = collect_exploration_progress(queries.exploration.as_deref());
    let alert_context = collect_alert_context(&queries.alerts, settlement);
    let economy =
        collect_settlement_economy_diagnostics(&queries.economy, settlement, harvest_sources);
    let food = economy.as_ref().and_then(|economy| match &economy.food {
        SettlementFoodCoverageView::Coverage(food) => Some(food),
        SettlementFoodCoverageView::Unavailable => None,
    });
    let farming = collect_settlement_farming_diagnostics(queries, settlement, population.total);
    let labor_priorities = sorted_labor_priorities(queries.labor_priorities.get(settlement).ok());
    let unlocked_building_count = queries
        .construction_catalog
        .as_deref()
        .map_or(0, |catalog| {
            unlock_state.map_or(0, |state| unlocked_buildings(catalog, state).count())
        });
    let pending_jobs = pending_job_count(queries, settlement);
    let job_flow = settlement_job_flow_counts(queries, settlement);
    let blocked_jobs = blocked_job_summary(queries, settlement, &queries.resource_catalog);
    let alerts = derive_settlement_alerts_with_catalog(
        alert_context,
        food,
        Some(&blocked_jobs),
        Some(&queries.resource_catalog),
    );

    SettlementDiagnosticsSnapshot {
        settlement: Some(settlement),
        population,
        growth_status: queries.growth_statuses.get(settlement).ok().copied(),
        simulation_speed,
        unlock_count,
        stock,
        exploration,
        alert_context: Some(alert_context),
        alerts,
        economy,
        farming,
        pending_jobs,
        job_flow,
        blocked_jobs,
        queued_builds: queued_build_count(queries.build_queues.get(settlement).ok()),
        labor_priorities,
        recommended_unlock,
        unlocked_building_count,
    }
}

fn collect_exploration_progress(
    exploration: Option<&WorldExplorationState>,
) -> Option<ExplorationProgressView> {
    let exploration = exploration?;
    let total_cells = exploration.total_cell_count();
    (total_cells > 0).then_some(ExplorationProgressView {
        discovered_cells: exploration.discovered_cell_count(),
        total_cells,
        visible_cells: exploration.visible_cell_count(),
    })
}

pub fn refresh_settlement_diagnostics_for_game_time_change(
    queries: &SettlementDiagnosticsQueries,
    snapshot: &mut SettlementDiagnosticsSnapshot,
    settlement: Option<Entity>,
    harvest_sources: &[HarvestSourceFacetsState],
) {
    let simulation_speed = simulation_speed_diagnostics(queries.simulation_time.as_deref());
    if snapshot.simulation_speed != simulation_speed {
        snapshot.simulation_speed = simulation_speed;
    }

    let Some(settlement) = settlement else {
        if snapshot.settlement.is_some() {
            snapshot.settlement = None;
        }
        if snapshot.alert_context.is_some() {
            snapshot.alert_context = None;
        }
        if !snapshot.alerts.is_empty() {
            snapshot.alerts.clear();
        }
        if snapshot.economy.is_some() {
            snapshot.economy = None;
        }
        if snapshot.farming.is_some() {
            snapshot.farming = None;
        }
        return;
    };

    if snapshot.settlement != Some(settlement) {
        snapshot.settlement = Some(settlement);
    }

    if let Some(economy) = snapshot.economy.as_mut() {
        let next_food =
            collect_settlement_food_diagnostics(&queries.economy, settlement, harvest_sources)
                .map_or(
                    SettlementFoodCoverageView::Unavailable,
                    SettlementFoodCoverageView::Coverage,
                );
        if economy.food != next_food {
            economy.food = next_food;
        }
    }

    let next_farming =
        collect_settlement_farming_diagnostics(queries, settlement, snapshot.population.total);
    if snapshot.farming != next_farming {
        snapshot.farming = next_farming;
    }

    let Some(alert_context) = snapshot.alert_context else {
        if !snapshot.alerts.is_empty() {
            snapshot.alerts.clear();
        }
        return;
    };
    let food = snapshot
        .economy
        .as_ref()
        .and_then(|economy| match &economy.food {
            SettlementFoodCoverageView::Coverage(food) => Some(food),
            SettlementFoodCoverageView::Unavailable => None,
        });
    let next_alerts = derive_settlement_alerts_with_catalog(
        alert_context,
        food,
        Some(&snapshot.blocked_jobs),
        Some(&queries.resource_catalog),
    );
    if snapshot.alerts != next_alerts {
        snapshot.alerts = next_alerts;
    }
}

pub fn collect_unlock_payload_view(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: Option<&crate::gameplay::construction::prelude::ConstructionCatalog>,
    definition: &UnlockDefinition,
) -> UnlockPayloadView {
    UnlockPayloadView {
        buildings: definition
            .buildings
            .iter()
            .map(|building| {
                let building = BuildingContentId::from(building.clone());
                construction_catalog
                    .and_then(|catalog| catalog.definition(&building))
                    .map_or_else(
                        || format!("missing building content `{}`", building.as_ref()),
                        |definition| definition.compact_label.to_string(),
                    )
            })
            .collect(),
        recipes: unlock_recipe_payload_labels(recipe_catalog, unlock_from_definition(definition)),
    }
}

fn unlock_recipe_payload_labels(recipe_catalog: &RecipeCatalog, unlock: Unlock) -> Vec<String> {
    recipes_for_unlock(recipe_catalog, unlock)
        .map(|recipe| unlock_recipe_payload_label(recipe_catalog, recipe))
        .collect()
}

fn unlock_recipe_payload_label(
    recipe_catalog: &RecipeCatalog,
    recipe: crate::gameplay::crafting::RecipeId,
) -> String {
    let label = crate::gameplay::crafting::recipe_compact_label(recipe_catalog, recipe);
    let Some(definition) = recipe_definition(recipe_catalog, recipe) else {
        return label.to_string();
    };

    match (
        definition.supports_execution_context(RecipeExecutionContext::Portable),
        definition.supports_execution_context(RecipeExecutionContext::Workstation),
    ) {
        (true, true) => format!("{label} (Hand + Hut)"),
        (true, false) => format!("{label} (Hand)"),
        _ => label.to_string(),
    }
}

pub fn collect_recipe_unlock_requirement(
    recipe_catalog: &RecipeCatalog,
    unlock_state: &SettlementUnlockState,
    recipe: crate::gameplay::crafting::RecipeId,
) -> Option<String> {
    let required_unlock = unlock_for_recipe(recipe_catalog, recipe)?;
    if is_recipe_unlocked(recipe_catalog, unlock_state, recipe) {
        return None;
    }

    if let Some(missing_prerequisite) =
        first_missing_unlock_prerequisite(unlock_state, &required_unlock)
    {
        return Some(format!(
            "unlock {} first",
            unlock_compact_label(missing_prerequisite)
        ));
    }

    Some(format!("unlock {}", unlock_compact_label(required_unlock)))
}

pub fn recommended_unlock_definition(
    unlock_state: &SettlementUnlockState,
) -> Option<&'static UnlockDefinition> {
    all_unlock_definitions().find(|definition| {
        let unlock = unlock_from_definition(definition);
        !unlock_state.is_unlocked(&unlock) && unlock_prerequisites_met(unlock_state, &unlock)
    })
}

fn simulation_speed_diagnostics(time: Option<&Time<Virtual>>) -> SimulationSpeedDiagnostics {
    time.map_or(
        SimulationSpeedDiagnostics {
            paused: false,
            relative_speed: 1.0,
        },
        |time| SimulationSpeedDiagnostics {
            paused: time.is_paused(),
            relative_speed: time.relative_speed(),
        },
    )
}

fn recommended_unlock_summary(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: Option<&crate::gameplay::construction::prelude::ConstructionCatalog>,
    definition: &UnlockDefinition,
) -> RecommendedUnlockSummary {
    RecommendedUnlockSummary {
        key: unlock_from_definition(definition),
        payload: collect_unlock_payload_view(recipe_catalog, construction_catalog, definition),
    }
}

fn settlement_stock_entries(
    summary: Option<&SettlementStorageSummary>,
    resource_catalog: &ResourceCatalog,
    presentation_catalog: &ResourcePresentationCatalog,
) -> Vec<SettlementStockEntry> {
    summary.map_or_else(Vec::new, |summary| {
        let preferred_order = presentation_catalog
            .stock_summary_resources()
            .enumerate()
            .map(|(index, resource)| (resource, index))
            .collect::<HashMap<_, _>>();
        let mut entries = summary
            .iter()
            .filter_map(|(resource, totals)| {
                ((totals.total_owned > 0) || (totals.fetchable_public > 0)).then_some(
                    SettlementStockEntry {
                        resource,
                        owned: totals.total_owned,
                        fetchable_public: totals.fetchable_public,
                    },
                )
            })
            .collect::<Vec<_>>();
        entries.sort_by(|left, right| {
            let left_order = preferred_order.get(&left.resource).copied();
            let right_order = preferred_order.get(&right.resource).copied();

            left_order
                .is_none()
                .cmp(&right_order.is_none())
                .then_with(|| left_order.cmp(&right_order))
                .then_with(|| {
                    resource_catalog
                        .summary_label(left.resource)
                        .cmp(resource_catalog.summary_label(right.resource))
                })
                .then_with(|| left.resource.cmp(&right.resource))
        });
        entries
    })
}

fn sorted_labor_priorities(
    priorities: Option<&SettlementLaborPriorities>,
) -> Option<Vec<(WorkCategory, i32)>> {
    priorities.map(|priorities| {
        let mut priority_entries = priorities.iter().collect::<Vec<_>>();
        priority_entries.sort_by_key(|(category, priority)| (*priority, *category));
        priority_entries
    })
}

fn collect_settlement_farming_diagnostics(
    queries: &SettlementDiagnosticsQueries,
    settlement: Entity,
    living_population: u32,
) -> Option<SettlementFarmingDiagnostics> {
    let crop_catalog = queries.crop_catalog.as_deref()?;
    let storage_summary = queries.storage_summaries.get(settlement).ok()?;
    let resource_targets = queries.resource_targets.get(settlement).ok()?;
    let current_season = queries
        .game_time
        .as_deref()
        .copied()
        .unwrap_or_default()
        .season();

    let mut active_fields = 0_u32;
    let mut harvest_ready_fields = 0_u32;
    let mut crop_mix = Vec::<SettlementFarmingCropEntry>::new();
    let mut stage_counts = Vec::<SettlementFieldStageEntry>::new();
    let mut next_work = Vec::<SettlementFieldWorkEntry>::new();
    let mut seed_fields = Vec::<SeedDemandFieldRow>::new();

    for (belongs_to, crop, footprint, stage, work_state, _harvest_state) in queries.fields.iter() {
        if belongs_to.settlement() != settlement {
            continue;
        }

        active_fields = active_fields.saturating_add(1);
        if stage.is_harvestable() {
            harvest_ready_fields = harvest_ready_fields.saturating_add(1);
        }

        if let Some(entry) = crop_mix.iter_mut().find(|entry| entry.crop == crop.0) {
            entry.field_count = entry.field_count.saturating_add(1);
        } else {
            crop_mix.push(SettlementFarmingCropEntry {
                crop: crop.0,
                label: crop_catalog.try_definition(crop.0).map_or_else(
                    || "Unknown Crop".to_string(),
                    |definition| definition.label.to_string(),
                ),
                field_count: 1,
            });
        }

        if let Some(entry) = stage_counts.iter_mut().find(|entry| entry.stage == *stage) {
            entry.field_count = entry.field_count.saturating_add(1);
        } else {
            stage_counts.push(SettlementFieldStageEntry {
                stage: *stage,
                field_count: 1,
            });
        }

        if let Some(step) = next_pending_field_step(*stage, work_state) {
            if let Some(entry) = next_work.iter_mut().find(|entry| entry.step == step) {
                entry.field_count = entry.field_count.saturating_add(1);
            } else {
                next_work.push(SettlementFieldWorkEntry {
                    step,
                    field_count: 1,
                });
            }
        }

        seed_fields.push(SeedDemandFieldRow {
            crop: crop.0,
            area: footprint.area(),
            lifecycle_stage: *stage,
        });
    }

    crop_mix.sort_by(|left, right| {
        left.label
            .cmp(&right.label)
            .then_with(|| left.crop.cmp(&right.crop))
    });
    stage_counts.sort_by_key(|entry| field_stage_sort_key(entry.stage));
    next_work.sort_by_key(|entry| field_work_sort_key(entry.step));

    let food_demand = build_food_demand_snapshot(
        storage_summary,
        resource_targets,
        living_population,
        &queries.economy_policy,
        &queries.resource_catalog,
        &queries.presentation_catalog,
        &queries.recipe_catalog,
    );
    let public_amounts = storage_summary
        .fetchable_public_amounts()
        .into_iter()
        .collect();
    let seed_reserved = collect_settlement_seed_reservations(queries, settlement);
    let seed_snapshot = build_seed_demand_snapshot(
        seed_fields.as_slice(),
        current_season,
        &public_amounts,
        &seed_reserved,
        crop_catalog,
        SeedDemandChainContext {
            summary: storage_summary,
            food_demand: &food_demand,
            recipe_catalog: &queries.recipe_catalog,
        },
    );
    let mut seed_demand = seed_snapshot
        .resource_demands()
        .map(|(resource, demand)| SettlementSeedDemandEntry {
            resource,
            required_amount: demand.required_amount,
            public_amount: demand.public_amount,
            food_protected_amount: demand.food_protected_amount,
            reserved_amount: demand.reserved_amount,
            outstanding_amount: demand.outstanding_amount,
        })
        .collect::<Vec<_>>();
    seed_demand.sort_by(|left, right| {
        queries
            .resource_catalog
            .summary_label(left.resource)
            .cmp(queries.resource_catalog.summary_label(right.resource))
            .then_with(|| left.resource.cmp(&right.resource))
    });
    let field_work_planning =
        collect_settlement_field_work_planning_diagnostics(queries, settlement);

    Some(SettlementFarmingDiagnostics {
        active_fields,
        harvest_ready_fields,
        crop_mix,
        stage_counts,
        next_work,
        seed_demand,
        field_work_planning,
    })
}

fn collect_settlement_field_work_planning_diagnostics(
    queries: &SettlementDiagnosticsQueries,
    settlement: Entity,
) -> SettlementFieldWorkPlanningDiagnostics {
    let Some(snapshot) = queries
        .planning
        .as_deref()
        .and_then(|planning| planning.settlements.get(&settlement))
        .map(|snapshot| &snapshot.field_work)
    else {
        return SettlementFieldWorkPlanningDiagnostics {
            source_cell_count: 0,
            actionable_rows: 0,
            blocked_rows: 0,
            dirty: false,
            live_job_match: true,
        };
    };

    let actionable_rows = snapshot
        .rows
        .iter()
        .filter(|row| row.next_step.is_some() && field_work_planning_row_is_actionable(row))
        .count();
    let blocked_rows = snapshot
        .rows
        .iter()
        .filter(|row| row.next_step.is_some() && !field_work_planning_row_is_actionable(row))
        .count();

    SettlementFieldWorkPlanningDiagnostics {
        source_cell_count: snapshot.source_cell_count,
        actionable_rows,
        blocked_rows,
        dirty: queries
            .dirty_job_families
            .as_deref()
            .is_some_and(|dirty| dirty.is_field_work_dirty(settlement)),
        live_job_match: settlement_field_work_live_jobs_match_snapshot(
            queries, settlement, snapshot,
        ),
    }
}

fn field_work_planning_row_is_actionable(row: &FieldWorkPlanningRow) -> bool {
    let Some(step) = row.next_step else {
        return false;
    };

    if step == FieldWorkStep::Sowing && row.seed_public_amount < row.seed_required {
        return false;
    }
    if row.required_tool.is_some() && row.required_tool_public_amount.unwrap_or_default() == 0 {
        return false;
    }
    if step == FieldWorkStep::Harvesting && row.harvest_storage_available_capacity == 0 {
        return false;
    }

    true
}

fn settlement_field_work_live_jobs_match_snapshot(
    queries: &SettlementDiagnosticsQueries,
    settlement: Entity,
    snapshot: &crate::gameplay::jobs::SettlementFieldWorkSnapshot,
) -> bool {
    let desired = snapshot
        .rows
        .iter()
        .filter_map(|row| {
            row.next_step.map(|step| {
                (
                    row.field,
                    row.target_cell.coords().x,
                    row.target_cell.coords().y,
                    field_work_step_key(step),
                )
            })
        })
        .collect::<BTreeSet<_>>();

    let mut live = BTreeSet::new();
    for (belongs_to, kind, lifecycle, source, step, cell) in queries.field_work_jobs.iter() {
        if belongs_to.settlement() != settlement
            || *kind != JobKind::FieldWork
            || lifecycle.is_terminal()
        {
            continue;
        }

        let JobEndpoint::Entity(field) = source.0 else {
            return false;
        };
        let (Some(step), Some(cell)) = (step.copied(), cell.copied()) else {
            return false;
        };
        live.insert((
            field,
            cell.grid_position().coords().x,
            cell.grid_position().coords().y,
            field_work_step_key(step),
        ));
    }

    desired == live
}

fn field_work_step_key(step: FieldWorkStep) -> u8 {
    match step {
        FieldWorkStep::Plowing => 0,
        FieldWorkStep::Sowing => 1,
        FieldWorkStep::Tending => 2,
        FieldWorkStep::Harvesting => 3,
    }
}

fn collect_settlement_seed_reservations(
    queries: &SettlementDiagnosticsQueries,
    settlement: Entity,
) -> BTreeMap<ResourceId, u32> {
    let Ok(members) = queries.reservation_members.get(settlement) else {
        return BTreeMap::new();
    };

    let mut seed_reserved = BTreeMap::new();
    for reservation_entity in members.iter() {
        let Ok((target, reservation, state)) = queries.reservations.get(reservation_entity) else {
            continue;
        };
        if !state.is_active()
            || reservation.kind != ReservationKind::Source
            || reservation.purpose != reservation_purposes::SEED_SOURCE
        {
            continue;
        }
        let Ok(access) = queries.reservation_targets.get(target.target()) else {
            continue;
        };
        if *access != StorageAccess::Public {
            continue;
        }

        seed_reserved
            .entry(reservation.resource)
            .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
            .or_insert(reservation.amount);
    }

    seed_reserved
}

fn next_pending_field_step(
    stage: FieldLifecycleStage,
    work_state: &FieldSeasonalWorkState,
) -> Option<FieldWorkStep> {
    let kind = match stage {
        FieldLifecycleStage::Fallow => Some(CropWorkKind::Plowing),
        FieldLifecycleStage::Prepared => Some(CropWorkKind::Sowing),
        FieldLifecycleStage::Sown | FieldLifecycleStage::Growing => Some(CropWorkKind::Tending),
        FieldLifecycleStage::Harvestable => Some(CropWorkKind::Harvesting),
        FieldLifecycleStage::Harvested => None,
    }?;
    if work_state.is_step_complete(kind) {
        return None;
    }

    Some(match kind {
        CropWorkKind::Plowing => FieldWorkStep::Plowing,
        CropWorkKind::Sowing => FieldWorkStep::Sowing,
        CropWorkKind::Tending => FieldWorkStep::Tending,
        CropWorkKind::Harvesting => FieldWorkStep::Harvesting,
        CropWorkKind::Inactive => return None,
    })
}

const fn field_stage_sort_key(stage: FieldLifecycleStage) -> u8 {
    match stage {
        FieldLifecycleStage::Fallow => 0,
        FieldLifecycleStage::Prepared => 1,
        FieldLifecycleStage::Sown => 2,
        FieldLifecycleStage::Growing => 3,
        FieldLifecycleStage::Harvestable => 4,
        FieldLifecycleStage::Harvested => 5,
    }
}

const fn field_work_sort_key(step: FieldWorkStep) -> u8 {
    match step {
        FieldWorkStep::Plowing => 0,
        FieldWorkStep::Sowing => 1,
        FieldWorkStep::Tending => 2,
        FieldWorkStep::Harvesting => 3,
    }
}

fn collect_population_counts(
    queries: &SettlementDiagnosticsQueries,
    settlement: Entity,
) -> SettlementPopulationCounts {
    let mut counts = SettlementPopulationCounts::default();
    for (belongs_to, life_state, life_stage, sex) in queries.citizens.iter() {
        if belongs_to.settlement() != settlement || *life_state != LifeState::Alive {
            continue;
        }

        counts.total = counts.total.saturating_add(1);
        match life_stage {
            CitizenLifeStage::Adult => {
                counts.adults = counts.adults.saturating_add(1);
                match sex {
                    LivingSex::Male => counts.adult_males = counts.adult_males.saturating_add(1),
                    LivingSex::Female => {
                        counts.adult_females = counts.adult_females.saturating_add(1)
                    }
                }
            }
            CitizenLifeStage::Child => {
                counts.children = counts.children.saturating_add(1);
                match sex {
                    LivingSex::Male => counts.child_males = counts.child_males.saturating_add(1),
                    LivingSex::Female => {
                        counts.child_females = counts.child_females.saturating_add(1)
                    }
                }
            }
        }
    }

    counts
}

fn pending_job_count(queries: &SettlementDiagnosticsQueries, settlement: Entity) -> usize {
    queries
        .jobs
        .iter()
        .filter(|(belongs_to, _kind, lifecycle, _blocked_by)| {
            belongs_to.settlement() == settlement && !lifecycle.is_terminal()
        })
        .count()
}

fn settlement_job_flow_counts(
    queries: &SettlementDiagnosticsQueries,
    settlement: Entity,
) -> SettlementJobFlowCounts {
    let mut counts = SettlementJobFlowCounts::default();
    for (belongs_to, _kind, lifecycle, _blocked_by) in queries.jobs.iter() {
        if belongs_to.settlement() != settlement || lifecycle.is_terminal() {
            continue;
        }

        match lifecycle {
            JobLifecycle::Blocked => counts.blocked += 1,
            _ => counts.actionable += 1,
        }
    }
    counts
}

fn blocked_job_summary(
    queries: &SettlementDiagnosticsQueries,
    settlement: Entity,
    resource_catalog: &ResourceCatalog,
) -> BlockedJobSummary {
    let mut families: Vec<(JobKind, usize)> = Vec::new();
    let mut reasons: Vec<(JobBlocker, usize)> = Vec::new();
    let mut total = 0;

    for (belongs_to, kind, lifecycle, blocked_by) in queries.jobs.iter() {
        if belongs_to.settlement() != settlement || *lifecycle != JobLifecycle::Blocked {
            continue;
        }

        total += 1;
        if let Some((_, count)) = families.iter_mut().find(|(existing, _)| existing == kind) {
            *count += 1;
        } else {
            families.push((*kind, 1));
        }

        let Some(blocker) = blocked_by.copied().map(JobBlockedBy::blocker) else {
            continue;
        };
        if let Some((_, count)) = reasons
            .iter_mut()
            .find(|(existing, _)| *existing == blocker)
        {
            *count += 1;
        } else {
            reasons.push((blocker, 1));
        }
    }

    families.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| left.0.diagnostic_label().cmp(right.0.diagnostic_label()))
    });
    reasons.sort_by(|left, right| {
        right.1.cmp(&left.1).then_with(|| {
            diagnostic_job_blocker_label(left.0, resource_catalog)
                .cmp(&diagnostic_job_blocker_label(right.0, resource_catalog))
        })
    });

    BlockedJobSummary {
        total,
        families: families
            .into_iter()
            .map(|(kind, count)| BlockedJobFamilySummary {
                kind,
                label: kind.diagnostic_label().to_string(),
                count,
            })
            .collect(),
        top_reasons: reasons
            .into_iter()
            .take(3)
            .map(|(blocker, count)| BlockedJobReasonSummary {
                blocker,
                label: diagnostic_job_blocker_label(blocker, resource_catalog),
                count,
            })
            .collect(),
    }
}

fn queued_build_count(queue: Option<&SettlementBuildQueue>) -> usize {
    queue.map_or(0, |queue| queue.iter().count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::{ActiveTimedPrimitive, RestWork};
    use crate::gameplay::catalog::economy_policy::{
        EconomyPolicyAsset, ResourceTaxonomyPolicyAsset, ResourceTaxonomyRequirementAsset,
        ResourceTaxonomySemanticGroupAsset,
    };
    use crate::gameplay::construction::components::{
        RestQuality, RestSpotDefinition, RestSpotDefinitions,
    };
    use crate::gameplay::economy::test_support::{
        ResourceCatalogAsset, ResourceDefinitionAsset, ResourcePresentationAsset,
        TestNodeCatalogAssetBuilder,
    };
    use crate::gameplay::ui::testing::UiHudFixture;
    use {HUNTING, PRIMITIVE_CRAFTING, apply_unlock};

    fn minimal_economy_policy(resource_catalog: &ResourceCatalog) -> EconomyPolicy {
        let node_catalog =
            NodeCatalog::from_asset(TestNodeCatalogAssetBuilder::new().build(), resource_catalog)
                .expect("test node catalog should load");

        EconomyPolicy::from_asset(
            EconomyPolicyAsset {
                required_resource_selectors: vec![],
                resource_selectors: vec![],
                production_support_activities: vec![],
                node_presentation_families: vec![],
                spoilage_loss_categories: vec![],
                food_consumption:
                    crate::gameplay::catalog::economy_policy::FoodConsumptionPolicyAsset::default(),
                resource_taxonomy: ResourceTaxonomyPolicyAsset {
                    semantic_groups: vec![
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("direct_consumability"),
                            semantics: vec![
                                String::from("fresh_edible"),
                                String::from("preserved_edible"),
                                String::from("last_resort_edible"),
                            ],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("consumption_preference"),
                            semantics: vec![
                                String::from("fresh_edible"),
                                String::from("preserved_edible"),
                                String::from("last_resort_edible"),
                            ],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("food_source_role"),
                            semantics: vec![
                                String::from("renewable_food"),
                                String::from("finite_food"),
                            ],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("recipe_input_role"),
                            semantics: vec![String::from("raw_ingredient")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("storage_stability"),
                            semantics: vec![String::from("preserved_edible")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("convertible_food_potential"),
                            semantics: vec![String::from("raw_ingredient")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("material_source"),
                            semantics: vec![String::from("harvest_material")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("world_harvest_role"),
                            semantics: vec![
                                String::from("renewable_food"),
                                String::from("finite_food"),
                                String::from("harvest_material"),
                            ],
                        },
                    ],
                    exclusive_semantic_groups: vec![
                        String::from("consumption_preference"),
                        String::from("world_harvest_role"),
                    ],
                    required_group_combinations: vec![ResourceTaxonomyRequirementAsset {
                        when_group: String::from("food_source_role"),
                        require_any_of_groups: vec![
                            String::from("direct_consumability"),
                            String::from("convertible_food_potential"),
                        ],
                    }],
                },
            },
            resource_catalog,
            &node_catalog,
        )
        .expect("test economy policy should load")
    }

    fn recipe(authored_id: &str) -> crate::gameplay::crafting::RecipeId {
        crate::gameplay::crafting::test_recipe_id(authored_id)
    }

    #[test]
    fn snapshot_defaults_when_settlement_is_unavailable() {
        let mut world = World::new();
        world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let snapshot = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            &mut world,
            None,
        );

        assert!(snapshot.settlement.is_none());
        assert!(snapshot.alerts.is_empty());
        assert!(snapshot.stock.is_empty());
        assert!(snapshot.economy.is_none());
        assert_eq!(snapshot.pending_jobs, 0);
        assert_eq!(snapshot.job_flow, SettlementJobFlowCounts::default());
        assert_eq!(snapshot.blocked_jobs, BlockedJobSummary::default());
        assert_eq!(snapshot.queued_builds, 0);
    }

    #[test]
    fn snapshot_collects_unlock_and_stock_state_from_gameplay_entities() {
        let mut fixture = UiHudFixture::new();
        fixture.unlock(PRIMITIVE_CRAFTING);
        fixture.stock(test_id("sticks"), 7, 5);

        let settlement = fixture.settlement();
        let snapshot = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );

        assert_eq!(snapshot.settlement, Some(settlement));
        assert_eq!(snapshot.unlock_count, Some(1));
        assert!(snapshot.recommended_unlock.is_some());
        assert!(
            snapshot
                .stock
                .iter()
                .any(|entry| entry.resource == test_id("sticks")
                    && entry.owned == 7
                    && entry.fetchable_public == 5)
        );
        assert!(snapshot.alert_context.is_some());
    }

    #[test]
    fn snapshot_surfaces_exploration_progress_and_ignores_debug_visibility_toggles() {
        let mut fixture = UiHudFixture::new();
        fixture.with_navigation(UVec2::new(8, 8));
        let settlement = fixture.settlement();
        let reveal_center = GridPosition::new(2, 3);
        fixture.citizen("Scout", reveal_center);
        {
            let world = fixture.world_mut();
            let mut exploration = WorldExplorationState::default();
            exploration.initialize_map(UVec2::new(8, 8));
            world.insert_resource(exploration);
        }

        let before = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );
        assert_eq!(
            before.exploration,
            Some(ExplorationProgressView {
                discovered_cells: 0,
                total_cells: 64,
                visible_cells: 0,
            })
        );

        fixture
            .world_mut()
            .resource_mut::<WorldExplorationState>()
            .rebuild_visible_from_reveals([(reveal_center, 0)]);
        let revealed = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );
        assert_eq!(
            revealed.exploration,
            Some(ExplorationProgressView {
                discovered_cells: 1,
                total_cells: 64,
                visible_cells: 1,
            })
        );

        fixture
            .world_mut()
            .insert_resource(crate::gameplay::world::ExplorationPresentationMode::DebugFullVision);
        let debug_visible = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );
        assert_eq!(debug_visible.exploration, revealed.exploration);
    }

    #[test]
    fn snapshot_surfaces_settlement_sleep_debt_metrics() {
        let mut fixture = UiHudFixture::new();
        let settlement = fixture.settlement();
        let hut = fixture
            .world_mut()
            .spawn((
                BuildingBundle::new(
                    settlement,
                    crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
                ),
                GridPosition::new(2, 2),
                ShelterCapacity {
                    occupant_capacity: 3,
                    household_capacity: 1,
                },
                RestQuality { multiplier: 1.2 },
                RestSpotDefinitions::new([
                    RestSpotDefinition {
                        quality_multiplier: 1.4,
                    },
                    RestSpotDefinition {
                        quality_multiplier: 1.1,
                    },
                ]),
            ))
            .id();
        let sleeper = fixture.citizen("Ari", GridPosition::new(2, 2));
        let tired = fixture.citizen("Bea", GridPosition::new(3, 2));
        let rested = fixture.citizen("Cai", GridPosition::new(4, 2));

        fixture
            .world_mut()
            .get_mut::<Needs>(sleeper)
            .expect("sleeper should have needs")
            .get_mut(need_ids::REST)
            .current = 85.0;
        fixture
            .world_mut()
            .get_mut::<Needs>(tired)
            .expect("tired citizen should have needs")
            .get_mut(need_ids::REST)
            .current = 65.0;
        fixture
            .world_mut()
            .get_mut::<Needs>(rested)
            .expect("rested citizen should have needs")
            .get_mut(need_ids::REST)
            .current = 15.0;
        fixture.world_mut().entity_mut(sleeper).insert((
            InsideBuilding(hut),
            ActiveTimedPrimitive {
                activity: Box::new(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 5.0,
                    recovery_per_hour: 10.0,
                    duration: GameTimeDuration::from_hours_f32(1.0),
                }),
                timer: GameTimer::new(GameTimeDuration::from_hours_f32(1.0)),
            },
        ));

        let snapshot = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );
        let sleep = snapshot
            .economy
            .expect("economy diagnostics should be present")
            .sleep
            .expect("sleep diagnostics should be present");

        assert_eq!(
            sleep,
            SettlementSleepDebtDiagnostics {
                average_rest_tenths: 550,
                exhausted_citizens: 1,
                total_citizens: 3,
                active_sleepers: 1,
                sheltered_sleepers: 1,
                sleep_slot_capacity: 3,
                bed_capacity: Some(2),
                slot_shortage: 0,
                best_shelter_quality_tenths: Some(14),
            }
        );
    }

    #[test]
    fn snapshot_separates_actionable_jobs_from_blocked_work_and_top_reasons() {
        let mut fixture = UiHudFixture::new();
        let settlement = fixture.settlement();
        let stone_axe = test_id("stone_axe");

        fixture.world_mut().spawn((
            SettlementJobBundle::new("blocked harvest a", settlement),
            JobKind::Harvest,
            JobLifecycle::Blocked,
            JobBlockedBy(JobBlocker::MissingTool { tool: stone_axe }),
        ));
        fixture.world_mut().spawn((
            SettlementJobBundle::new("blocked harvest b", settlement),
            JobKind::Harvest,
            JobLifecycle::Blocked,
            JobBlockedBy(JobBlocker::MissingTool { tool: stone_axe }),
        ));
        fixture.world_mut().spawn((
            SettlementJobBundle::new("blocked storage haul", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Blocked,
            JobBlockedBy(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }),
        ));
        fixture.world_mut().spawn((
            SettlementJobBundle::new("open construction", settlement),
            JobKind::ConstructionWork,
            JobLifecycle::Open,
        ));

        let snapshot = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );

        assert_eq!(snapshot.pending_jobs, 4);
        assert_eq!(
            snapshot.job_flow,
            SettlementJobFlowCounts {
                actionable: 1,
                blocked: 3,
            }
        );
        assert_eq!(snapshot.blocked_jobs.total, 3);
        assert_eq!(snapshot.blocked_jobs.families.len(), 2);
        assert_eq!(snapshot.blocked_jobs.families[0].kind, JobKind::Harvest);
        assert_eq!(snapshot.blocked_jobs.families[0].count, 2);
        assert_eq!(
            snapshot.blocked_jobs.families[1].kind,
            JobKind::HaulToPublicStorage
        );
        assert_eq!(snapshot.blocked_jobs.families[1].count, 1);
        assert_eq!(snapshot.blocked_jobs.top_reasons.len(), 2);
        assert_eq!(
            snapshot.blocked_jobs.top_reasons[0].blocker,
            JobBlocker::MissingTool { tool: stone_axe }
        );
        assert_eq!(snapshot.blocked_jobs.top_reasons[0].count, 2);
        assert!(
            snapshot.blocked_jobs.top_reasons[0]
                .label
                .starts_with("Missing "),
            "expected a missing-tool label, got {:?}",
            snapshot.blocked_jobs.top_reasons[0].label
        );
        assert_eq!(
            snapshot.blocked_jobs.top_reasons[1].blocker,
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        );
        assert_eq!(
            snapshot.blocked_jobs.top_reasons[1].label,
            "Destination full"
        );
    }

    #[test]
    fn snapshot_labels_cultivation_tool_blockers_with_the_selected_tool_name() {
        let mut fixture = UiHudFixture::new();
        let settlement = fixture.settlement();
        let primitive_spud = test_id("primitive_spud");

        fixture.world_mut().spawn((
            SettlementJobBundle::new("blocked field work", settlement),
            JobKind::Harvest,
            JobLifecycle::Blocked,
            JobBlockedBy(JobBlocker::MissingTool {
                tool: primitive_spud,
            }),
        ));

        let snapshot = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );

        assert_eq!(snapshot.blocked_jobs.top_reasons.len(), 1);
        assert_eq!(
            snapshot.blocked_jobs.top_reasons[0].blocker,
            JobBlocker::MissingTool {
                tool: primitive_spud,
            }
        );
        assert_eq!(snapshot.blocked_jobs.top_reasons[0].label, "Missing Spuds");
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
            crop: crate::gameplay::farming::CropId::from_authored_key("barley"),
            crop_label: "Barley".into(),
            field_label: "Barley Field".into(),
            target_cell,
            area: 1,
            footprint: crate::gameplay::farming::FieldFootprint::rectangle(GridRect::new(
                2, 2, 2, 2,
            )),
            lifecycle_stage: crate::gameplay::farming::FieldLifecycleStage::Prepared,
            seasonal_work: crate::gameplay::farming::FieldSeasonalWorkState::new(Season::Spring),
            harvest_state: crate::gameplay::farming::FieldHarvestState::default(),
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
                    FieldWorkCell::new(cell),
                    JobBlockedBy(JobBlocker::SourceDepleted {
                        source: JobEndpoint::AnyPublicStorage,
                    }),
                ));
                job
            })
            .collect()
    }

    #[test]
    fn snapshot_reports_field_work_planning_counts_dirty_state_and_live_job_mismatch() {
        let mut fixture = UiHudFixture::new();
        fixture
            .season(Season::Spring, 0)
            .stock(test_id("primitive_spud"), 1, 1);
        let settlement = fixture.settlement();
        let footprint =
            crate::gameplay::farming::FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
        let mut field_cells =
            crate::gameplay::farming::FieldCellStates::from_footprint(&footprint, Season::Spring);
        for cell in field_cells.iter_mut() {
            *cell.lifecycle_stage_mut() = crate::gameplay::farming::FieldLifecycleStage::Prepared;
        }
        let field = fixture
            .world_mut()
            .spawn((
                Name::new("North Barley Field"),
                crate::gameplay::farming::CultivatedField,
                crate::gameplay::farming::FieldCrop(
                    crate::gameplay::farming::CropId::from_authored_key("barley"),
                ),
                footprint.clone(),
                field_cells,
                crate::gameplay::farming::FieldLifecycleStage::Prepared,
                crate::gameplay::farming::FieldSeasonalWorkState::new(Season::Spring),
                crate::gameplay::farming::FieldHarvestState::default(),
                BelongsToSettlement(settlement),
            ))
            .id();
        let jobs = install_missing_seed_field_work_planning(&mut fixture, field);

        let initial =
            crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
                fixture.world_mut(),
                Some(settlement),
            );
        let planning = initial
            .farming
            .expect("field diagnostics should be available")
            .field_work_planning;
        assert_eq!(planning.source_cell_count, 4);
        assert_eq!(planning.actionable_rows, 0);
        assert_eq!(planning.blocked_rows, 4);
        assert!(!planning.dirty);
        assert!(planning.live_job_match);

        let job = jobs[0];
        fixture
            .world_mut()
            .entity_mut(job)
            .insert(FieldWorkCell::new(GridPosition::new(9, 9)));
        fixture
            .world_mut()
            .resource_mut::<crate::gameplay::jobs::DirtySettlementJobFamilies>()
            .mark_field_work_dirty(settlement);

        let mismatched = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );
        let planning = mismatched
            .farming
            .expect("field diagnostics should stay available")
            .field_work_planning;
        assert_eq!(planning.source_cell_count, 4);
        assert_eq!(planning.actionable_rows, 0);
        assert_eq!(planning.blocked_rows, 4);
        assert!(planning.dirty);
        assert!(!planning.live_job_match);
    }

    #[test]
    fn snapshot_includes_cooked_fish_when_present_in_settlement_stock() {
        let mut fixture = UiHudFixture::new();
        let settlement = fixture.settlement();
        let cooked_fish = test_id("cooked_fish");
        fixture.stock(cooked_fish, 1, 1);

        let snapshot = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            fixture.world_mut(),
            Some(settlement),
        );

        assert!(snapshot.stock.iter().any(|entry| {
            entry.resource == cooked_fish && entry.owned == 1 && entry.fetchable_public == 1
        }));
    }

    #[test]
    fn snapshot_stock_rows_show_all_nonzero_resources() {
        fn resource(
            id: &str,
            label: &str,
            family: ResourceFamily,
            _tags: Vec<()>,
            ui: ResourceUiPresentation,
        ) -> ResourceDefinitionAsset {
            ResourceDefinitionAsset {
                id: id.to_string(),
                label: label.to_string(),
                compact_label: None,
                summary_label: None,
                family,
                concepts: Vec::new(),
                semantics: Vec::new(),
                spoilage: None,
                consumption: Default::default(),
                ui: ui.into(),
                presentation: ResourcePresentationAsset::default(),
            }
        }

        let catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource(
                    "berries",
                    "Berries",
                    ResourceFamily::from_authored_key("food"),
                    vec![(), ()],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "apples",
                    "Apples",
                    ResourceFamily::from_authored_key("food"),
                    vec![(), ()],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "raw_fish",
                    "Raw Fish",
                    ResourceFamily::from_authored_key("food"),
                    vec![(), ()],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "raw_meat",
                    "Raw Meat",
                    ResourceFamily::from_authored_key("food"),
                    vec![(), ()],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "sticks",
                    "Sticks",
                    ResourceFamily::from_authored_key("material"),
                    vec![()],
                    ResourceUiPresentation {
                        stock_summary_order: Some(1),
                        ..default()
                    },
                ),
                resource(
                    "barley_sheaf",
                    "Barley Sheaf",
                    ResourceFamily::from_authored_key("food"),
                    vec![()],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "stone",
                    "Stone",
                    ResourceFamily::from_authored_key("material"),
                    vec![()],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "wood_logs",
                    "Wood Logs",
                    ResourceFamily::from_authored_key("material"),
                    vec![()],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "wooden_harpoon",
                    "Wooden Harpoon",
                    ResourceFamily::from_authored_key("tool"),
                    vec![],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "primitive_knife",
                    "Primitive Knife",
                    ResourceFamily::from_authored_key("tool"),
                    vec![],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "stone_axe",
                    "Stone Axe",
                    ResourceFamily::from_authored_key("tool"),
                    vec![],
                    ResourceUiPresentation::default(),
                ),
                resource(
                    "clay",
                    "Clay",
                    ResourceFamily::from_authored_key("material"),
                    vec![],
                    ResourceUiPresentation {
                        stock_summary_order: Some(0),
                        ..default()
                    },
                ),
                resource(
                    "reed",
                    "Reed",
                    ResourceFamily::from_authored_key("material"),
                    vec![],
                    ResourceUiPresentation::default(),
                ),
            ],
        })
        .expect("test catalog should load");

        let clay = catalog.resolve("clay").unwrap();
        let stone = catalog.resolve("stone").unwrap();
        let sticks = catalog.resolve("sticks").unwrap();
        let reed = catalog.resolve("reed").unwrap();

        let mut world = World::new();
        world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let node_catalog =
            NodeCatalog::load_from_assets(&catalog).expect("node catalog should load");
        let economy_policy = minimal_economy_policy(&catalog);
        world.insert_resource(catalog);
        world.insert_resource(node_catalog);
        world.insert_resource(economy_policy);
        world.insert_resource(crate::gameplay::economy::HarvestAccessRuleRegistry::default());
        world.insert_resource(crate::gameplay::crafting::test_recipe_catalog());
        let presentation_catalog =
            ResourcePresentationCatalog::from_resource_catalog(world.resource::<ResourceCatalog>());
        world.insert_resource(presentation_catalog);

        let settlement = world
            .spawn((
                SettlementStorageSummary::default(),
                SettlementUnlockState::default(),
                SettlementLaborPriorities::default(),
                PopulationGrowthStatus::default(),
                SettlementBuildQueue::default(),
            ))
            .id();
        let mut storage = world
            .get_mut::<SettlementStorageSummary>(settlement)
            .expect("storage summary should exist");
        storage.set(
            sticks,
            ResourceSummary {
                total_owned: 4,
                fetchable_public: 1,
                reserved_or_committed: 0,
            },
        );
        storage.set(
            clay,
            ResourceSummary {
                total_owned: 7,
                fetchable_public: 3,
                reserved_or_committed: 0,
            },
        );
        storage.set(
            reed,
            ResourceSummary {
                total_owned: 9,
                fetchable_public: 9,
                reserved_or_committed: 0,
            },
        );
        storage.set(
            stone,
            ResourceSummary {
                total_owned: 0,
                fetchable_public: 0,
                reserved_or_committed: 0,
            },
        );

        let snapshot = crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            &mut world,
            Some(settlement),
        );

        assert_eq!(
            snapshot
                .stock
                .iter()
                .map(|entry| entry.resource)
                .collect::<Vec<_>>(),
            vec![clay, sticks, reed]
        );
        assert!(snapshot.stock.iter().all(|entry| entry.resource != stone));
    }

    #[test]
    fn recipe_unlock_requirement_tracks_loaded_recipe_unlocks() {
        let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();
        let unlocks = SettlementUnlockState::default();

        assert_eq!(
            collect_recipe_unlock_requirement(&recipe_catalog, &unlocks, recipe("cook_fish")),
            Some("unlock Food Prep".to_string())
        );
        assert_eq!(
            collect_recipe_unlock_requirement(
                &recipe_catalog,
                &unlocks,
                recipe("craft_wooden_spear"),
            ),
            Some("unlock Crafting first".to_string())
        );
    }

    #[test]
    fn recipe_unlock_requirement_updates_as_prerequisites_and_unlocks_change() {
        let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();
        let mut unlocks = SettlementUnlockState::default();

        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert_eq!(
            collect_recipe_unlock_requirement(
                &recipe_catalog,
                &unlocks,
                recipe("craft_wooden_spear"),
            ),
            Some("unlock Hunting".to_string())
        );

        assert!(apply_unlock(&mut unlocks, HUNTING));
        assert_eq!(
            collect_recipe_unlock_requirement(
                &recipe_catalog,
                &unlocks,
                recipe("craft_wooden_spear"),
            ),
            None
        );
    }

    #[test]
    fn unlock_payload_view_surfaces_missing_building_content_explicitly() {
        let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();
        let definition = unlock_definition(BASIC_SHELTER);

        let payload = collect_unlock_payload_view(&recipe_catalog, None, definition);

        assert_eq!(
            payload.buildings,
            vec![String::from("missing building content `tent`")]
        );
    }
}
