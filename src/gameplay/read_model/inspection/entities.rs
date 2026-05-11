use super::descriptions::{
    activity_view, entity_name, intention_view, job_endpoint_view, resource_node_tool_access_view,
    worker_assignment_view,
};
use super::format_game_time_duration;
use super::model::{
    BuildingInspectionView, ChildMaturationView, CitizenActivityView, CitizenInspectionView,
    ConstructionMaterialProgressView, ConstructionSiteBlockerView, ConstructionSiteInspectionView,
    CultivatedFieldInspectionView, FieldCellProgressView, FieldFootprintInspectionView,
    FieldSeasonStatusView, FieldToolRequirementView, FieldWorkBlockerView, FieldWorkInspectionView,
    FieldWorkPlanningSummaryView, FieldWorkSessionSummaryView, FieldWorkStatusView,
    HarvestToolModeView, HarvestWorkView, HouseholdGrowthView, HouseholdInspectionView,
    JobEndpointView, JobInspectionView, NamedEntityView, NextActiveSeasonView,
    PlannedFieldCellInspectionView, RelatedJobView, ResourceAmountView,
    ResourceNodeFacetInspectionView, ResourceNodeHarvestStatusView, ResourceNodeInspectionView,
    ResourceNodeSeasonalStatusView, ResourceNodeToolSupportView, RestCrowdingInspectionView,
    RestInspectionView, RestPlanAvailabilityView, RestQualityInspectionView, RestQualitySourceView,
    RestTargetInspectionView, StarterStashInspectionView, StorageView, ToolAccessView,
    WildlifeInspectionView, WildlifeSpeciesView, WorkerAssignmentView,
    WorkstationInputProgressView, WorkstationPassiveProgressView,
    WorkstationWorkbenchInspectionView,
};
use super::queries::InspectionProjectionQueries;
use crate::gameplay::ai::RestWork;
use crate::gameplay::construction::runtime::capabilities::shelter_capability_id;
use crate::gameplay::farming::{
    CropDefinition, CropWorkKind, FieldCellStates, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState, next_field_work_step,
    project_field_aggregate_from_cells,
};
use crate::gameplay::presentation::support::JobSnapshot;
use crate::gameplay::presentation::support::is_blocked_construction_site;
use crate::gameplay::world::{HarvestSourceFacetState, HarvestSourceFacetsState};
use crate::prelude::*;

pub fn collect_citizen_inspection_view(
    queries: &InspectionProjectionQueries,
    citizen: Entity,
) -> CitizenInspectionView {
    let name = entity_name(queries, citizen);
    let household = queries
        .belongs_to_household
        .get(citizen)
        .map_or(HouseholdInspectionView::None, |_| {
            HouseholdInspectionView::Household
        });
    let life_stage = queries
        .citizen_life_stage
        .get(citizen)
        .copied()
        .unwrap_or(CitizenLifeStage::Adult);
    let sex = queries.sex.get(citizen).copied().unwrap_or(LivingSex::Male);
    let family = queries
        .citizen_family
        .get(citizen)
        .copied()
        .unwrap_or_default();
    let survival_state = queries.life_state.get(citizen).copied().unwrap_or_default();
    let health = queries.health.get(citizen).copied().unwrap_or_default();
    let needs = queries.needs.get(citizen).cloned().unwrap_or_default();
    let intention = queries.intention.get(citizen).copied().unwrap_or_default();
    let claimed_jobs = queries
        .claimed_jobs
        .get(citizen)
        .map(|jobs| {
            jobs.iter()
                .map(|job| NamedEntityView {
                    name: entity_name(queries, job),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let carried = queries.inventory.get(citizen).cloned().unwrap_or_default();
    let activity = queries
        .activity_plan
        .get(citizen)
        .ok()
        .and_then(|plan| citizen_activity_view(queries, plan, &carried));
    let rest = collect_rest_inspection_view(
        queries,
        citizen,
        intention,
        queries.activity_plan.get(citizen).ok(),
    );
    let partner = family.partner().map(|partner| NamedEntityView {
        name: entity_name(queries, partner),
    });
    let parents = family
        .parents()
        .map(|parent| NamedEntityView {
            name: entity_name(queries, parent),
        })
        .collect::<Vec<_>>();
    let mut dependents = queries
        .citizen_family_members
        .iter()
        .filter_map(
            |(dependent, dependent_family, dependent_stage, dependent_survival_state)| {
                (dependent != citizen
                    && *dependent_stage == CitizenLifeStage::Child
                    && *dependent_survival_state == LifeState::Alive
                    && dependent_family.parent_slots().contains(&Some(citizen)))
                .then_some(NamedEntityView {
                    name: entity_name(queries, dependent),
                })
            },
        )
        .collect::<Vec<_>>();
    dependents.sort_by(|left, right| left.name.cmp(&right.name));

    let maturation = if life_stage == CitizenLifeStage::Child {
        queries
            .child_maturation
            .get(citizen)
            .ok()
            .copied()
            .map(|m| ChildMaturationView {
                progress_display: format_game_time_duration(&m.accumulated()),
                required_display: format_game_time_duration(&m.required()),
            })
    } else {
        None
    };

    CitizenInspectionView {
        name,
        household,
        life_stage,
        sex,
        partner,
        parents,
        dependents,
        life_state: survival_state,
        health,
        intention: intention_view(queries, intention),
        activity,
        rest,
        claimed_jobs,
        needs,
        carried,
        maturation,
    }
}

fn collect_rest_inspection_view(
    queries: &InspectionProjectionQueries,
    citizen: Entity,
    intention: CurrentIntention,
    plan: Option<&CurrentActivityPlan>,
) -> Option<RestInspectionView> {
    if intention != CurrentIntention::SatisfyNeed(need_ids::REST)
        && plan.is_none_or(|plan| plan.need() != Some(need_ids::REST))
    {
        return None;
    }

    let settlement = queries
        .belongs_to_settlement
        .get(citizen)
        .ok()
        .map(|belongs_to| belongs_to.settlement());
    let residence = queries
        .belongs_to_household
        .get(citizen)
        .ok()
        .and_then(|belongs_to| {
            queries
                .household_residence
                .get(belongs_to.household())
                .ok()
                .map(|residence| residence.residence())
        });
    let invalid_residence = residence.is_some_and(|residence| {
        settlement.is_none()
            || queries
                .belongs_to_settlement
                .get(residence)
                .ok()
                .is_none_or(|belongs_to| Some(belongs_to.settlement()) != settlement)
            || queries.shelter_capacity.get(residence).is_err()
    });
    let policy = queries.rest_recovery_policy();

    if let Some(target_entity) = plan.and_then(rest_target_entity_from_plan) {
        let is_residence = residence == Some(target_entity)
            && settlement.is_some_and(|settlement| {
                queries
                    .belongs_to_settlement
                    .get(target_entity)
                    .ok()
                    .is_some_and(|belongs_to| belongs_to.settlement() == settlement)
            });
        let target = if is_residence {
            RestTargetInspectionView::Residence {
                name: entity_name(queries, target_entity),
            }
        } else {
            RestTargetInspectionView::Shelter {
                name: entity_name(queries, target_entity),
            }
        };
        let claimed_rest_spot_quality = queries
            .claimed_sleep_slot
            .get(citizen)
            .ok()
            .copied()
            .filter(|claim| claim.shelter() == target_entity)
            .and_then(|claim| claim.rest_spot_slot())
            .and_then(|slot| {
                queries
                    .shelter_rest_spot_quality(target_entity, slot)
                    .map(|quality| (slot, quality))
            });
        let authored_quality = queries.shelter_rest_quality(target_entity);
        let (source, source_multiplier) = if let Some((_slot, quality)) = claimed_rest_spot_quality
        {
            (RestQualitySourceView::RestSpot, quality)
        } else if let Some(authored_quality) = authored_quality {
            (
                RestQualitySourceView::AuthoredShelter,
                authored_quality.multiplier,
            )
        } else {
            (
                RestQualitySourceView::FallbackShelter,
                policy.shelter_quality_fallback,
            )
        };
        let sleep_slot_capacity = queries
            .shelter_sleep_slot_capacity(target_entity)
            .unwrap_or(1)
            .max(1);
        let occupied_sleep_slots = queries
            .claimed_sleep_slots(target_entity)
            .unwrap_or_default()
            .max(1)
            .min(sleep_slot_capacity);
        let crowding_multiplier = policy.shelter_crowding_multiplier(occupied_sleep_slots);
        let effective_multiplier = if is_residence {
            source_multiplier * policy.residence_multiplier
        } else {
            source_multiplier
        } * crowding_multiplier;

        return Some(RestInspectionView {
            target,
            quality: Some(RestQualityInspectionView {
                source,
                source_multiplier,
                effective_multiplier,
                residence_bonus: is_residence,
                crowding: (crowding_multiplier < 1.0).then_some(RestCrowdingInspectionView {
                    occupied_sleep_slots,
                    sleep_slot_capacity,
                    crowding_multiplier,
                }),
            }),
        });
    }

    if plan.is_some_and(rest_plan_is_in_place) {
        return Some(RestInspectionView {
            target: RestTargetInspectionView::InPlace,
            quality: Some(RestQualityInspectionView {
                source: RestQualitySourceView::InPlaceBaseline,
                source_multiplier: policy.rest_in_place_quality,
                effective_multiplier: policy.rest_in_place_quality,
                residence_bonus: false,
                crowding: None,
            }),
        });
    }

    if settlement.is_none() {
        return Some(RestInspectionView {
            target: RestTargetInspectionView::Unavailable {
                reason: RestPlanAvailabilityView::MissingSettlement,
            },
            quality: None,
        });
    }

    if invalid_residence {
        return Some(RestInspectionView {
            target: RestTargetInspectionView::Unavailable {
                reason: RestPlanAvailabilityView::InvalidResidence,
            },
            quality: None,
        });
    }

    None
}

fn rest_target_entity_from_plan(plan: &CurrentActivityPlan) -> Option<Entity> {
    plan.steps().iter().find_map(|step| match step {
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(target)) => Some(*target),
        ActivityPrimitive::Instant(instant) => instant
            .as_any()
            .downcast_ref::<EnterBuilding>()
            .map(|enter| enter.building),
        _ => None,
    })
}

fn rest_plan_is_in_place(plan: &CurrentActivityPlan) -> bool {
    plan.need() == Some(need_ids::REST)
        && plan
            .steps()
            .iter()
            .all(|step| step.as_timed::<RestWork>().is_some())
}

fn citizen_activity_view(
    queries: &InspectionProjectionQueries,
    plan: &CurrentActivityPlan,
    carried: &Inventory,
) -> Option<CitizenActivityView> {
    field_work_session_activity_view(queries, plan, carried).or_else(|| {
        plan.current()
            .map(|activity| activity_view(queries, activity))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FieldWorkSessionProjection {
    field: Entity,
    step: FieldWorkStep,
    summary: FieldWorkSessionSummaryView,
}

fn field_work_session_activity_view(
    queries: &InspectionProjectionQueries,
    plan: &CurrentActivityPlan,
    carried: &Inventory,
) -> Option<CitizenActivityView> {
    let projection = project_field_work_session(queries, plan, carried)?;
    Some(CitizenActivityView::FieldWorkSession {
        field_name: entity_name(queries, projection.field),
        step: projection.step,
        session: projection.summary,
    })
}

fn project_field_work_session(
    queries: &InspectionProjectionQueries,
    plan: &CurrentActivityPlan,
    carried: &Inventory,
) -> Option<FieldWorkSessionProjection> {
    let ActivityPlanOwner::JobSession(session) = plan.owner_ref() else {
        return None;
    };

    let jobs = session
        .jobs()
        .iter()
        .copied()
        .map(|job| {
            queries
                .snapshot_for_job(job)
                .map(|snapshot| (job, snapshot))
        })
        .collect::<Option<Vec<_>>>()?;
    if jobs.len() < 2 {
        return None;
    }

    let (_, first_job) = jobs.first()?;
    if first_job.kind != JobKind::FieldWork {
        return None;
    }

    let step = first_job.field_work_step?;
    let field = field_entity_from_job(queries, first_job)?;
    if jobs.iter().any(|(_, job)| {
        job.kind != JobKind::FieldWork
            || job.field_work_step != Some(step)
            || job.field_work_cell.is_none()
            || field_entity_from_job(queries, job) != Some(field)
    }) {
        return None;
    }

    let current_target_cell = jobs
        .iter()
        .find(|(job, _)| !plan.is_job_completed(*job))
        .and_then(|(_, job)| job.field_work_cell)
        .or_else(|| jobs.last().and_then(|(_, job)| job.field_work_cell))?;

    Some(FieldWorkSessionProjection {
        field,
        step,
        summary: FieldWorkSessionSummaryView {
            total_cells: jobs.len(),
            completed_cells: jobs
                .iter()
                .filter(|(job, _)| plan.is_job_completed(*job))
                .count(),
            current_target_cell,
            carried_payload: session_carried_payload(&jobs, carried),
        },
    })
}

fn field_entity_from_job(
    queries: &InspectionProjectionQueries,
    snapshot: &JobSnapshot,
) -> Option<Entity> {
    [snapshot.source, snapshot.destination]
        .into_iter()
        .find_map(|endpoint| match endpoint {
            JobEndpoint::Entity(entity) if queries.fields.get(entity).is_ok() => Some(entity),
            _ => None,
        })
}

fn session_carried_payload(
    jobs: &[(Entity, JobSnapshot)],
    carried: &Inventory,
) -> Option<ResourceAmountView> {
    let resource = jobs
        .iter()
        .filter_map(|(_, job)| job.resource_amount)
        .map(|amount| amount.resource)
        .try_fold(
            None,
            |current: Option<ResourceId>, resource| match current {
                None => Some(Some(resource)),
                Some(existing) if existing == resource => Some(Some(resource)),
                Some(_) => None,
            },
        )??;
    let amount = carried.amount(resource);
    (amount > 0).then_some(ResourceAmountView { resource, amount })
}

pub fn collect_cultivated_field_inspection_view(
    queries: &InspectionProjectionQueries,
    field: Entity,
) -> Option<CultivatedFieldInspectionView> {
    let (crop, footprint, field_cells, _stage, _work_state, _harvest_state) =
        queries.fields.get(field).ok()?;
    let crop_definition = queries
        .crop_catalog()
        .and_then(|catalog| catalog.try_definition(crop.0));
    let crop_label = crop_definition.map_or_else(
        || "Field Crop".to_string(),
        |definition| definition.label.to_string(),
    );
    let field_label = crop_definition.map_or_else(
        || "Cultivated Field".to_string(),
        |definition| definition.field_label.to_string(),
    );
    let current_season = queries.game_time().season();
    let related_job_snapshots = field_related_job_snapshots(queries, field);
    let related_jobs = related_job_snapshots
        .iter()
        .map(|job| RelatedJobView {
            kind: job.kind,
            lifecycle: job.lifecycle,
            blocker: job.blocker,
            field_work_cell: job.field_work_cell,
        })
        .collect::<Vec<_>>();

    let field_projection = FieldInspectionProjection::from_cells(field_cells, current_season);
    let settlement = queries
        .belongs_to_settlement
        .get(field)
        .ok()
        .map(|belongs_to| belongs_to.settlement());

    let runtime = FieldInspectionRuntime {
        work_state: field_projection.work_state.clone(),
        harvest_state: field_projection.harvest_state,
        next_pending_work: field_projection.next_pending_work,
        cell_progress: field_projection.cell_progress.clone(),
        current_season,
        related_jobs: &related_job_snapshots,
    };

    let next_work = field_next_work_view(queries, crop_definition, &runtime);
    let planned_cells = settlement
        .and_then(|settlement| queries.jobs_planning_for_settlement(settlement))
        .map(|snapshot| {
            collect_planned_field_cells(queries, field, snapshot, &related_job_snapshots)
        })
        .unwrap_or_default();
    let planning = settlement
        .and_then(|settlement| {
            queries
                .jobs_planning_for_settlement(settlement)
                .map(|snapshot| (settlement, snapshot))
        })
        .map(|(settlement, snapshot)| FieldWorkPlanningSummaryView {
            snapshot_rows: planned_cells.len(),
            actionable_rows: planned_cells
                .iter()
                .filter(|cell| matches!(cell.status, FieldWorkStatusView::Ready))
                .count(),
            blocked_rows: planned_cells
                .iter()
                .filter(|cell| matches!(cell.status, FieldWorkStatusView::Blocked(_)))
                .count(),
            settlement_dirty: queries.is_settlement_field_work_dirty(settlement),
            live_job_match: field_live_jobs_match_snapshot(field, snapshot, &related_job_snapshots),
        });
    let season_status = field_season_status(
        crop_definition,
        field_projection.next_pending_work,
        current_season,
    );
    let seed_requirement = crop_definition.and_then(|definition| {
        (next_work.step == Some(FieldWorkStep::Sowing)
            && field_projection.cell_progress.remaining_sowable_cells() > 0)
            .then_some(ResourceAmountView {
                resource: definition.seed_resource,
                amount: field_projection
                    .cell_progress
                    .remaining_sowable_cells()
                    .saturating_mul(u32::from(definition.seed_per_cell)),
            })
    });
    let seed_public_amount = seed_requirement.map(|requirement| {
        queries
            .public_resource_amount(requirement.resource)
            .unwrap_or_default()
    });
    let required_tool = crop_definition
        .and_then(|definition| {
            field_projection
                .next_pending_work
                .and_then(|kind| definition.work_step(kind))
        })
        .and_then(|work| work.required_tool)
        .map(|resource| FieldToolRequirementView {
            resource,
            access: resource_node_tool_access_view(queries, resource),
        });
    let expected_harvest = crop_definition.map(|definition| ResourceAmountView {
        resource: definition.harvest_resource,
        amount: expected_field_harvest_units(definition, footprint, field_projection.harvest_state),
    });

    Some(CultivatedFieldInspectionView {
        name: entity_name(queries, field),
        crop_label,
        field_label,
        stage: field_projection.stage,
        season: current_season,
        season_status,
        footprint: FieldFootprintInspectionView {
            area: footprint.area(),
            bounds: footprint.bounds(),
        },
        area: footprint.area(),
        next_work,
        cell_progress: field_projection.cell_progress,
        seed_requirement,
        seed_public_amount,
        required_tool,
        expected_harvest,
        planning,
        planned_cells,
        completed_steps: field_projection.completed_steps,
        expected_units: field_projection.harvest_state.expected_units,
        harvested_units: field_projection.harvest_state.harvested_units,
        related_jobs,
    })
}

struct FieldInspectionProjection {
    stage: FieldLifecycleStage,
    work_state: FieldSeasonalWorkState,
    harvest_state: FieldHarvestState,
    next_pending_work: Option<CropWorkKind>,
    completed_steps: Vec<CropWorkKind>,
    cell_progress: FieldCellProgressView,
}

impl FieldInspectionProjection {
    fn from_cells(field_cells: &FieldCellStates, current_season: Season) -> Self {
        let projection = project_field_aggregate_from_cells(field_cells, current_season);
        let completed_steps = projection.completed_steps();
        Self {
            stage: projection.stage,
            work_state: projection.work_state,
            harvest_state: projection.harvest_state,
            next_pending_work: projection.next_pending_work,
            completed_steps,
            cell_progress: field_cell_progress_from_cells(field_cells),
        }
    }
}

fn field_cell_progress_from_cells(field_cells: &FieldCellStates) -> FieldCellProgressView {
    let mut progress = FieldCellProgressView {
        fallow_cells: 0,
        prepared_cells: 0,
        sown_cells: 0,
        growing_cells: 0,
        harvestable_cells: 0,
        harvested_cells: 0,
        plowing_cells: 0,
        sowing_cells: 0,
        tending_cells: 0,
        harvesting_cells: 0,
    };

    for cell in field_cells.iter() {
        match cell.lifecycle_stage() {
            FieldLifecycleStage::Fallow => progress.fallow_cells += 1,
            FieldLifecycleStage::Prepared => progress.prepared_cells += 1,
            FieldLifecycleStage::Sown => progress.sown_cells += 1,
            FieldLifecycleStage::Growing => progress.growing_cells += 1,
            FieldLifecycleStage::Harvestable => progress.harvestable_cells += 1,
            FieldLifecycleStage::Harvested => progress.harvested_cells += 1,
        }

        match cell.seasonal_work_state().active_step() {
            Some(CropWorkKind::Plowing) => progress.plowing_cells += 1,
            Some(CropWorkKind::Sowing) => progress.sowing_cells += 1,
            Some(CropWorkKind::Tending) => progress.tending_cells += 1,
            Some(CropWorkKind::Harvesting) => progress.harvesting_cells += 1,
            Some(CropWorkKind::Inactive) | None => {}
        }
    }

    progress
}

fn field_related_job_snapshots(
    queries: &InspectionProjectionQueries,
    field: Entity,
) -> Vec<JobSnapshot> {
    queries
        .job_snapshots()
        .iter()
        .copied()
        .filter(|job| {
            !job.lifecycle.is_terminal()
                && job.kind == JobKind::FieldWork
                && (job.source == JobEndpoint::Entity(field)
                    || job.destination == JobEndpoint::Entity(field))
        })
        .collect()
}

fn collect_planned_field_cells(
    queries: &InspectionProjectionQueries,
    field: Entity,
    snapshot: &crate::gameplay::jobs::SettlementJobsPlanningSnapshot,
    related_job_snapshots: &[JobSnapshot],
) -> Vec<PlannedFieldCellInspectionView> {
    let mut planned_cells = snapshot
        .field_work
        .rows
        .iter()
        .filter(|row| row.field == field)
        .filter_map(|row| {
            let step = row.next_step?;
            let live_job =
                matching_field_work_job(field, step, row.target_cell, related_job_snapshots);
            Some(PlannedFieldCellInspectionView {
                target_cell: row.target_cell,
                step,
                status: field_work_row_status_view(queries, row, live_job),
                live_job: live_job.map(field_related_job_view),
            })
        })
        .collect::<Vec<_>>();
    planned_cells.sort_by_key(|cell| {
        (
            cell.target_cell.coords().y,
            cell.target_cell.coords().x,
            field_work_step_sort_key(cell.step),
        )
    });
    planned_cells
}

fn field_live_jobs_match_snapshot(
    field: Entity,
    snapshot: &crate::gameplay::jobs::SettlementJobsPlanningSnapshot,
    related_job_snapshots: &[JobSnapshot],
) -> bool {
    let expected = snapshot
        .field_work
        .rows
        .iter()
        .filter(|row| row.field == field)
        .filter_map(|row| {
            row.next_step.map(|step| {
                (
                    row.target_cell.coords().x,
                    row.target_cell.coords().y,
                    field_work_step_sort_key(step),
                )
            })
        })
        .collect::<BTreeSet<_>>();
    let live = related_job_snapshots
        .iter()
        .filter(|job| job.source == JobEndpoint::Entity(field) && !job.lifecycle.is_terminal())
        .filter_map(|job| {
            Some((
                job.field_work_cell?.coords().x,
                job.field_work_cell?.coords().y,
                field_work_step_sort_key(job.field_work_step?),
            ))
        })
        .collect::<BTreeSet<_>>();

    expected == live
}

fn matching_field_work_job(
    field: Entity,
    step: FieldWorkStep,
    target_cell: GridPosition,
    related_job_snapshots: &[JobSnapshot],
) -> Option<JobSnapshot> {
    related_job_snapshots.iter().copied().find(|job| {
        !job.lifecycle.is_terminal()
            && job.source == JobEndpoint::Entity(field)
            && job.field_work_step == Some(step)
            && job.field_work_cell == Some(target_cell)
    })
}

fn field_related_job_view(job: JobSnapshot) -> RelatedJobView {
    RelatedJobView {
        kind: job.kind,
        lifecycle: job.lifecycle,
        blocker: job.blocker,
        field_work_cell: job.field_work_cell,
    }
}

fn field_work_row_status_view(
    queries: &InspectionProjectionQueries,
    row: &crate::gameplay::jobs::FieldWorkPlanningRow,
    live_job: Option<JobSnapshot>,
) -> FieldWorkStatusView {
    let Some(step) = row.next_step else {
        return FieldWorkStatusView::NoPendingWork;
    };

    if let Some(job) = live_job
        && let Some(blocker) = job.blocker
    {
        return FieldWorkStatusView::Blocked(field_work_row_blocker_from_job(
            queries, row, job, blocker,
        ));
    }
    if step == FieldWorkStep::Sowing && row.seed_public_amount < row.seed_required {
        return FieldWorkStatusView::Blocked(seed_supply_blocker_view(
            queries,
            row.seed_resource,
            row.seed_required,
            row.seed_public_amount,
        ));
    }
    if let Some(tool) = row.required_tool
        && row.required_tool_public_amount.unwrap_or_default() == 0
    {
        return FieldWorkStatusView::Blocked(FieldWorkBlockerView::MissingTool {
            resource: tool,
            access: resource_node_tool_access_view(queries, tool),
        });
    }
    if step == FieldWorkStep::Harvesting && row.harvest_storage_available_capacity == 0 {
        return FieldWorkStatusView::Blocked(FieldWorkBlockerView::StorageFull {
            resource: Some(row.harvest_resource),
        });
    }

    FieldWorkStatusView::Ready
}

fn field_work_row_blocker_from_job(
    queries: &InspectionProjectionQueries,
    row: &crate::gameplay::jobs::FieldWorkPlanningRow,
    job: JobSnapshot,
    blocker: JobBlocker,
) -> FieldWorkBlockerView {
    match blocker {
        JobBlocker::MissingTool { tool } => FieldWorkBlockerView::MissingTool {
            resource: tool,
            access: resource_node_tool_access_view(queries, tool),
        },
        JobBlocker::RouteUnavailable { .. } => FieldWorkBlockerView::RouteUnavailable,
        JobBlocker::DestinationFull { .. } => FieldWorkBlockerView::StorageFull {
            resource: job.resource_amount.map(|amount| amount.resource),
        },
        JobBlocker::SourceDepleted { .. } => seed_supply_blocker_view(
            queries,
            row.seed_resource,
            row.seed_required,
            row.seed_public_amount,
        ),
        JobBlocker::SourceProtectedForFood { resource, .. } => {
            FieldWorkBlockerView::SeedProtectedForFood { resource }
        }
        other => FieldWorkBlockerView::Job(other),
    }
}

fn field_work_step_sort_key(step: FieldWorkStep) -> u8 {
    match step {
        FieldWorkStep::Plowing => 0,
        FieldWorkStep::Sowing => 1,
        FieldWorkStep::Tending => 2,
        FieldWorkStep::Harvesting => 3,
    }
}

struct FieldInspectionRuntime<'a> {
    work_state: FieldSeasonalWorkState,
    harvest_state: FieldHarvestState,
    next_pending_work: Option<CropWorkKind>,
    cell_progress: FieldCellProgressView,
    current_season: Season,
    related_jobs: &'a [JobSnapshot],
}

fn field_next_work_view(
    queries: &InspectionProjectionQueries,
    crop: Option<&CropDefinition>,
    runtime: &FieldInspectionRuntime,
) -> FieldWorkInspectionView {
    let next_kind = runtime.next_pending_work;
    let step = next_kind.and_then(field_work_step_for_crop_work_kind);

    let status = match (crop, next_kind) {
        (None, Some(_)) => FieldWorkStatusView::UnknownCrop,
        (_, None) => FieldWorkStatusView::NoPendingWork,
        (Some(definition), Some(kind)) => field_work_status(queries, definition, kind, runtime),
    };

    FieldWorkInspectionView { step, status }
}

fn field_work_status(
    queries: &InspectionProjectionQueries,
    crop: &CropDefinition,
    kind: CropWorkKind,
    runtime: &FieldInspectionRuntime,
) -> FieldWorkStatusView {
    if let Some(blocker) = runtime.related_jobs.iter().find_map(|job| {
        job.blocker
            .map(|blocker| field_work_blocker_from_job(queries, crop, job, blocker))
    }) {
        return FieldWorkStatusView::Blocked(blocker);
    }

    if next_field_work_step(
        field_stage_for_work_kind(kind),
        &runtime.work_state,
        crop,
        runtime.current_season,
    )
    .is_none()
    {
        let seasons = work_seasons(crop, kind);
        if !seasons.contains(&runtime.current_season) {
            return FieldWorkStatusView::Blocked(FieldWorkBlockerView::Season { seasons });
        }
    }

    if kind == CropWorkKind::Sowing {
        let required = runtime
            .cell_progress
            .remaining_sowable_cells()
            .saturating_mul(u32::from(crop.seed_per_cell));
        let public = queries
            .public_resource_amount(crop.seed_resource)
            .unwrap_or_default();
        if public < required {
            return FieldWorkStatusView::Blocked(seed_supply_blocker_view(
                queries,
                crop.seed_resource,
                required,
                public,
            ));
        }
    }

    if kind == CropWorkKind::Harvesting && runtime.harvest_state.remaining_units() == 0 {
        return FieldWorkStatusView::NoPendingWork;
    }

    if let Some(tool) = crop.work_step(kind).and_then(|work| work.required_tool) {
        let access = resource_node_tool_access_view(queries, tool);
        if !matches!(access, ToolAccessView::Public(count) if count > 0) {
            return FieldWorkStatusView::Blocked(FieldWorkBlockerView::MissingTool {
                resource: tool,
                access,
            });
        }
    }

    FieldWorkStatusView::Ready
}

fn field_work_blocker_from_job(
    queries: &InspectionProjectionQueries,
    crop: &CropDefinition,
    job: &JobSnapshot,
    blocker: JobBlocker,
) -> FieldWorkBlockerView {
    match blocker {
        JobBlocker::MissingTool { tool } => FieldWorkBlockerView::MissingTool {
            resource: tool,
            access: resource_node_tool_access_view(queries, tool),
        },
        JobBlocker::RouteUnavailable { .. } => FieldWorkBlockerView::RouteUnavailable,
        JobBlocker::DestinationFull { .. } => FieldWorkBlockerView::StorageFull {
            resource: job.resource_amount.map(|amount| amount.resource),
        },
        JobBlocker::SourceDepleted { .. } => {
            let resource = job
                .resource_amount
                .map_or(crop.seed_resource, |amount| amount.resource);
            let required = job.resource_amount.map_or(0, |amount| amount.amount);
            let public = queries.public_resource_amount(resource).unwrap_or_default();
            seed_supply_blocker_view(queries, resource, required, public)
        }
        JobBlocker::SourceProtectedForFood { resource, .. } => {
            FieldWorkBlockerView::SeedProtectedForFood { resource }
        }
        other => FieldWorkBlockerView::Job(other),
    }
}

fn seed_supply_blocker_view(
    queries: &InspectionProjectionQueries,
    resource: ResourceId,
    required: u32,
    public: u32,
) -> FieldWorkBlockerView {
    if public == 0 {
        let seed_reserved = queries
            .seed_reserved_resource_amount(resource)
            .unwrap_or_default();
        if seed_reserved > 0 {
            return FieldWorkBlockerView::SeedProtectedForSeed {
                resource,
                reserved: seed_reserved,
            };
        }
        let reserved_elsewhere = queries
            .reserved_elsewhere_resource_amount(resource)
            .unwrap_or_default();
        if reserved_elsewhere > 0 {
            return FieldWorkBlockerView::SeedReservedElsewhere {
                resource,
                required,
                reserved: reserved_elsewhere,
            };
        }
    }

    FieldWorkBlockerView::MissingSeed {
        resource,
        required,
        public,
    }
}

fn field_season_status(
    crop: Option<&CropDefinition>,
    next_kind: Option<CropWorkKind>,
    current_season: Season,
) -> FieldSeasonStatusView {
    let Some(kind) = next_kind else {
        return FieldSeasonStatusView::NoPendingWork;
    };
    let Some(crop) = crop else {
        return FieldSeasonStatusView::UnknownCrop;
    };

    let seasons = work_seasons(crop, kind);
    if seasons.contains(&current_season) {
        FieldSeasonStatusView::Active { seasons }
    } else {
        FieldSeasonStatusView::Waiting { seasons }
    }
}

fn field_stage_for_work_kind(kind: CropWorkKind) -> FieldLifecycleStage {
    match kind {
        CropWorkKind::Plowing => FieldLifecycleStage::Fallow,
        CropWorkKind::Sowing => FieldLifecycleStage::Prepared,
        CropWorkKind::Tending => FieldLifecycleStage::Growing,
        CropWorkKind::Harvesting => FieldLifecycleStage::Harvestable,
        CropWorkKind::Inactive => FieldLifecycleStage::Harvested,
    }
}

fn field_work_step_for_crop_work_kind(kind: CropWorkKind) -> Option<FieldWorkStep> {
    match kind {
        CropWorkKind::Plowing => Some(FieldWorkStep::Plowing),
        CropWorkKind::Sowing => Some(FieldWorkStep::Sowing),
        CropWorkKind::Tending => Some(FieldWorkStep::Tending),
        CropWorkKind::Harvesting => Some(FieldWorkStep::Harvesting),
        CropWorkKind::Inactive => None,
    }
}

fn work_seasons(crop: &CropDefinition, kind: CropWorkKind) -> Vec<Season> {
    crop.work_step(kind)
        .map(|work| work.seasons.to_vec())
        .unwrap_or_default()
}

fn expected_field_harvest_units(
    crop: &CropDefinition,
    footprint: &FieldFootprint,
    harvest_state: FieldHarvestState,
) -> u32 {
    if harvest_state.expected_units > 0 {
        u32::from(harvest_state.expected_units)
    } else {
        footprint
            .area()
            .saturating_mul(u32::from(crop.yield_per_cell))
    }
}

pub fn collect_wildlife_inspection_view(
    queries: &InspectionProjectionQueries,
    wildlife: Entity,
) -> WildlifeInspectionView {
    let name = entity_name(queries, wildlife);
    let species = queries.fauna_species.get(wildlife).copied().map_or(
        WildlifeSpeciesView::Unavailable,
        |species| WildlifeSpeciesView::Known {
            id: species,
            label: queries.wildlife_registry.label(species).to_string(),
        },
    );
    let sex = queries
        .sex
        .get(wildlife)
        .copied()
        .unwrap_or(LivingSex::Male);
    let life_state = queries
        .life_state
        .get(wildlife)
        .copied()
        .unwrap_or_default();
    let health = queries.health.get(wildlife).copied().unwrap_or_default();
    let needs = queries.needs.get(wildlife).cloned().unwrap_or_default();
    let intention = queries.intention.get(wildlife).copied().unwrap_or_default();
    let activity = queries
        .activity_plan
        .get(wildlife)
        .ok()
        .and_then(CurrentActivityPlan::current);

    WildlifeInspectionView {
        name,
        species,
        exploration: queries.wildlife_exploration_state(wildlife),
        sex,
        life_state,
        health,
        intention: intention_view(queries, intention),
        activity: activity
            .as_ref()
            .map(|activity| activity_view(queries, activity)),
        needs,
    }
}

pub fn try_collect_site_inspection_view(
    queries: &InspectionProjectionQueries,
    site: Entity,
) -> Option<ConstructionSiteInspectionView> {
    let name = entity_name(queries, site);
    let context = queries.collect_structure_view_context(site)?;
    let shared = context.shared();
    let site_context = context.construction_site()?;
    let target = shared.content_id.clone();
    let state = site_context.state;
    let material_progress = site_context
        .material_progress
        .iter()
        .map(|progress| ConstructionMaterialProgressView {
            resource: progress.resource,
            delivered: progress.delivered,
            required: progress.required,
        })
        .collect::<Vec<_>>();
    let delivered_inventory = site_context.delivered.clone();
    let completed_work = site_context.completed_work;
    let total_work = site_context.total_work;
    let remaining_work = site_context.remaining_work;
    let outstanding = site_context
        .outstanding
        .iter()
        .map(|missing| ResourceAmountView {
            resource: missing.resource,
            amount: missing.amount,
        })
        .collect::<Vec<_>>();
    let blocker = if is_blocked_construction_site(
        site,
        queries
            .belongs_to_settlement
            .get(site)
            .map_or(site, |value| value.settlement()),
        state,
        queries.job_snapshots(),
    ) {
        ConstructionSiteBlockerView::NoActiveJobs
    } else {
        ConstructionSiteBlockerView::None
    };

    Some(ConstructionSiteInspectionView {
        name,
        target,
        state,
        completed_work,
        total_work,
        material_progress,
        delivered: delivered_inventory,
        remaining_work,
        outstanding,
        blocker,
    })
}

pub fn try_collect_building_inspection_view(
    queries: &InspectionProjectionQueries,
    building: Entity,
) -> Option<BuildingInspectionView> {
    let name = entity_name(queries, building);
    let context = queries.collect_structure_view_context(building)?;
    let shared = context.shared();
    let building_context = context.building()?;
    let kind = shared.content_id.clone();
    let storage = building_context
        .storage
        .as_ref()
        .map(|storage| StorageView {
            access: storage.access,
            capacity: storage.capacity,
            stored: storage.stored.clone(),
        });
    let shelter = shared
        .definition
        .try_capability(&shelter_capability_id())
        .map(|shelter| {
            shelter.copied().map(|shelter| ShelterCapacity {
                occupant_capacity: shelter.occupant_capacity,
                household_capacity: shelter.household_capacity,
            })
        })
        .unwrap_or_else(|error| {
            warn!(
                    target: "construction",
                ?building,
                kind = %kind,
                "failed to read shelter capability for inspection view: {error}"
            );
            None
        });
    let (assigned_household, occupant_usage, household_usage, household_growth) = shelter.map_or(
        (HouseholdInspectionView::None, None, None, None),
        |shelter| {
            let assigned_households = queries
                .resident_households
                .get(building)
                .map(|households| households.iter().collect::<Vec<_>>())
                .unwrap_or_default();
            let occupant_count = assigned_households
                .iter()
                .copied()
                .map(|household| queries.living_household_member_count(household))
                .sum::<u32>();
            let assigned_household = match assigned_households.as_slice() {
                [] => HouseholdInspectionView::None,
                [_household] => HouseholdInspectionView::Household,
                _households => HouseholdInspectionView::Household,
            };

            let growth = match assigned_households.as_slice() {
                [household] => queries
                    .household_growth_state
                    .get(*household)
                    .ok()
                    .map(|growth| HouseholdGrowthView {
                        has_couple: growth.couple().is_some(),
                        birth_progress_display: format_game_time_duration(&growth.birth_progress()),
                        birth_interval_display: format_game_time_duration(&growth.birth_interval()),
                    }),
                _ => None,
            };

            (
                assigned_household,
                Some((occupant_count, u32::from(shelter.occupant_capacity))),
                Some((
                    u32::try_from(assigned_households.len()).unwrap_or(u32::MAX),
                    u32::from(shelter.household_capacity),
                )),
                growth,
            )
        },
    );
    let workstation = building_context
        .workstation
        .as_ref()
        .map(|workstation| workstation.capacity);
    let active_workers = building_context
        .workstation
        .as_ref()
        .map(|workstation| workstation.active_workers)
        .unwrap_or_default();
    let station_stock = building_context
        .workstation
        .as_ref()
        .map(|workstation| workstation.station_stock.clone())
        .unwrap_or_default();
    let output_buffer = building_context
        .workstation
        .as_ref()
        .map(|workstation| workstation.output_buffer.clone())
        .unwrap_or_default();
    let workbenches = collect_workbench_inspection_views(queries, building);
    let related_jobs = queries
        .job_snapshots()
        .iter()
        .copied()
        .filter(|job| {
            !job.lifecycle.is_terminal()
                && (job.source == JobEndpoint::Entity(building)
                    || job.destination == JobEndpoint::Entity(building))
        })
        .map(|job| RelatedJobView {
            kind: job.kind,
            lifecycle: job.lifecycle,
            blocker: job.blocker,
            field_work_cell: job.field_work_cell,
        })
        .collect::<Vec<_>>();

    Some(BuildingInspectionView {
        name,
        kind,
        storage,
        shelter,
        assigned_household,
        occupant_usage,
        household_usage,
        workstation,
        active_workers,
        station_stock,
        output_buffer,
        workbenches,
        related_jobs,
        household_growth,
    })
}

fn collect_workbench_inspection_views(
    queries: &InspectionProjectionQueries,
    workstation: Entity,
) -> Vec<WorkstationWorkbenchInspectionView> {
    let mut remaining_ready_to_unload_capacity = queries
        .collect_structure_view_context(workstation)
        .and_then(|context| {
            context.building().and_then(|building| {
                building.workstation.as_ref().map(|workstation| {
                    (
                        workstation.capacity.output_buffer_capacity,
                        workstation.output_buffer.total_amount(),
                    )
                })
            })
        })
        .map_or(0, |(capacity, occupied)| capacity.saturating_sub(occupied));

    queries
        .workstation_workbenches
        .snapshots(workstation)
        .unwrap_or_default()
        .into_iter()
        .filter(|workbench| {
            workbench.assignment.is_some()
                || !workbench.inventory.is_empty()
                || !workbench.lifecycle.is_unassigned()
        })
        .map(|workbench| {
            let recipe_label = workbench.assignment.map(|assignment| {
                crate::gameplay::crafting::recipe_label(queries.recipe_catalog(), assignment.recipe)
                    .to_string()
            });
            let input_progress = workbench
                .assignment
                .filter(|_| {
                    workbench.lifecycle.is_awaiting_inputs()
                        || workbench.lifecycle.is_ready_for_attended_execution()
                })
                .map(|assignment| {
                    queries
                        .recipe_catalog()
                        .definition(assignment.recipe)
                        .inputs
                        .iter()
                        .map(|input| WorkstationInputProgressView {
                            resource: input.resource,
                            delivered: workbench.inventory.amount(input.resource),
                            required: input.amount,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let passive_progress = workbench.unattended_process.as_ref().and_then(|process| {
                workbench.lifecycle.is_passive_processing().then_some(
                    WorkstationPassiveProgressView {
                        elapsed: process.timer.accumulated(),
                        required: process.timer.required(),
                    },
                )
            });
            let completed_outputs = collect_completed_workbench_outputs(&workbench);
            let unattended_output_blocked = if workbench.lifecycle.is_ready_to_unload() {
                let required_capacity = completed_outputs
                    .iter()
                    .map(|output| output.amount)
                    .sum::<u32>();
                if required_capacity > remaining_ready_to_unload_capacity {
                    required_capacity > 0
                } else {
                    remaining_ready_to_unload_capacity =
                        remaining_ready_to_unload_capacity.saturating_sub(required_capacity);
                    false
                }
            } else {
                false
            };
            let attended_output_blocked = workbench.assignment.is_some_and(|assignment| {
                queries.job_snapshots().iter().any(|job| {
                    job.kind == JobKind::RecipeExecution
                        && job.lifecycle == JobLifecycle::Blocked
                        && job.source == JobEndpoint::Entity(workbench.entity)
                        && job.recipe
                            == Some(crate::gameplay::presentation::support::JobRecipeSnapshot {
                                recipe: assignment.recipe,
                                execution_context: RecipeExecutionContext::Workstation,
                                phase: crate::gameplay::jobs::RecipeExecutionPhase::Attended,
                            })
                        && job.blocker
                            == Some(JobBlocker::WorkstationInvalid {
                                workstation,
                                reason: WorkstationJobBlocker::OutputBlocked,
                            })
                })
            });

            WorkstationWorkbenchInspectionView {
                slot: workbench.slot,
                lifecycle: workbench.lifecycle,
                recipe_label,
                input_progress,
                passive_progress,
                completed_outputs,
                output_blocked: attended_output_blocked || unattended_output_blocked,
            }
        })
        .collect()
}

fn collect_completed_workbench_outputs(
    workbench: &crate::gameplay::construction::workstation::WorkstationWorkbenchSnapshot,
) -> Vec<ResourceAmountView> {
    if !workbench.lifecycle.is_ready_to_unload() {
        return Vec::new();
    }
    if !workbench.inventory.is_empty() {
        return workbench
            .inventory
            .iter()
            .map(|(resource, amount)| ResourceAmountView { resource, amount })
            .collect();
    }
    workbench
        .unattended_process
        .as_ref()
        .map(|process| {
            process
                .expected_outputs()
                .iter()
                .map(|output| ResourceAmountView {
                    resource: output.resource,
                    amount: output.amount,
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn collect_starter_stash_inspection_view(
    queries: &InspectionProjectionQueries,
    stash: Entity,
) -> StarterStashInspectionView {
    let stored = queries.inventory.get(stash).cloned().unwrap_or_default();
    let access = queries
        .storage_access
        .get(stash)
        .copied()
        .unwrap_or(StorageAccess::Restricted);
    let capacity = stored.total_amount();

    StarterStashInspectionView {
        name: entity_name(queries, stash),
        storage: StorageView {
            access,
            capacity,
            stored,
        },
    }
}

fn resource_node_harvest_status(
    queries: &InspectionProjectionQueries,
    facet: HarvestSourceFacetState,
    position: GridPosition,
    navigation: Option<&NavigationGrid>,
    occupied_cells: Option<&HashSet<GridPosition>>,
) -> ResourceNodeHarvestStatusView {
    navigation
        .zip(occupied_cells)
        .and_then(|(navigation, occupied_cells)| {
            facet.diagnostic_blocker_with_access_rules(
                queries.harvest_access_rules(),
                navigation,
                occupied_cells,
                position,
            )
        })
        .map_or(
            ResourceNodeHarvestStatusView::Ready,
            ResourceNodeHarvestStatusView::Blocked,
        )
}

fn resource_node_harvest_work_view(
    queries: &InspectionProjectionQueries,
    work_profile: HarvestWorkProfile,
) -> HarvestWorkView {
    HarvestWorkView {
        base_work_duration: work_profile.base_work_duration,
        tool_support: work_profile
            .tool
            .map_or(ResourceNodeToolSupportView::None, |tool| {
                ResourceNodeToolSupportView::Tool {
                    resource: tool.resource,
                    mode: if tool.required {
                        HarvestToolModeView::Required
                    } else {
                        HarvestToolModeView::Optional
                    },
                    boosted_duration: tool.work_duration_with_tool,
                    access: resource_node_tool_access_view(queries, tool.resource),
                }
            }),
    }
}

fn resource_node_seasonal_status_view(
    seasonal_state: SeasonalNodeState,
) -> ResourceNodeSeasonalStatusView {
    match seasonal_state.status() {
        SeasonalNodeStatus::Peak => ResourceNodeSeasonalStatusView::Peak,
        SeasonalNodeStatus::Reduced => ResourceNodeSeasonalStatusView::Reduced,
        SeasonalNodeStatus::Dormant => ResourceNodeSeasonalStatusView::Dormant {
            next_active_season: seasonal_state.next_active_season().map_or(
                NextActiveSeasonView::Unavailable,
                NextActiveSeasonView::Known,
            ),
        },
    }
}

fn resource_node_next_regrow_display(
    renewal: ResourceNodeRenewal,
    remaining: u32,
    current_time: crate::gameplay::world::GameTime,
) -> Option<String> {
    renewal
        .is_regrowing(remaining)
        .then(|| renewal.game_time_until_next_regrow(current_time))
        .flatten()
        .map(|duration| format_game_time_duration(&duration))
}

fn collect_resource_node_facet_views(
    queries: &InspectionProjectionQueries,
    source: Option<&HarvestSourceFacetsState>,
) -> Vec<ResourceNodeFacetInspectionView> {
    let Some(source) = source else {
        return Vec::new();
    };

    let current_game_time = queries.game_time();
    let navigation = queries.navigation();
    let occupied_cells = navigation.map(|navigation| queries.occupied_navigation_cells(navigation));

    source
        .facets()
        .iter()
        .copied()
        .map(|facet| {
            let stock = facet.stock();
            let renewal = facet.renewal();

            ResourceNodeFacetInspectionView {
                stock,
                access: facet.access(),
                harvest_work: facet
                    .harvest_work()
                    .map(|work_profile| resource_node_harvest_work_view(queries, work_profile)),
                harvest_status: resource_node_harvest_status(
                    queries,
                    facet,
                    source.position(),
                    navigation,
                    occupied_cells.as_ref(),
                ),
                seasonal_status: facet
                    .seasonal_state()
                    .map(resource_node_seasonal_status_view),
                max_ready: renewal.map(ResourceNodeRenewal::max_ready),
                regrow_amount: renewal.map(ResourceNodeRenewal::regrow_amount),
                regrow_interval_display: renewal
                    .map(|renewal| format_game_time_duration(&renewal.regrow_interval())),
                next_regrow_display: renewal.and_then(|renewal| {
                    resource_node_next_regrow_display(renewal, stock.remaining(), current_game_time)
                }),
            }
        })
        .collect()
}

pub fn collect_resource_node_inspection_view(
    queries: &InspectionProjectionQueries,
    node: Entity,
) -> ResourceNodeInspectionView {
    let name = entity_name(queries, node);
    let species = queries
        .fauna_species
        .get(node)
        .ok()
        .copied()
        .map(|species| WildlifeSpeciesView::Known {
            id: species,
            label: queries.wildlife_registry.label(species).to_string(),
        });
    let source = queries
        .harvest_source_resolver
        .harvest_source_facets_state(node);
    let kind = source.as_ref().map_or_else(
        || {
            queries
                .resource_node_kind
                .get(node)
                .copied()
                .unwrap_or_default()
        },
        HarvestSourceFacetsState::kind,
    );
    let definition = kind.definition(queries.node_catalog());
    let related_jobs = queries
        .job_snapshots()
        .iter()
        .copied()
        .filter(|job| match job.kind {
            JobKind::Harvest => matches!(
                job.source,
                JobEndpoint::Entity(source)
                    if queries
                        .harvest_source_resolver
                        .harvest_source_root(source)
                        .unwrap_or(source)
                        == node
            ),
            JobKind::ForestryWork => {
                matches!(job.source, JobEndpoint::Entity(source) if source == node)
            }
            _ => false,
        })
        .collect::<Vec<_>>();

    ResourceNodeInspectionView {
        name,
        title: queries.resource_node_title_view(definition.presentation_family()),
        presentation_family: definition.presentation_family(),
        species,
        exploration: queries.resource_node_exploration_state(node),
        kind,
        kind_label: definition.label().to_string(),
        facets: collect_resource_node_facet_views(queries, source.as_ref()),
        open_jobs: related_jobs
            .iter()
            .filter(|job| job.lifecycle == JobLifecycle::Open)
            .count(),
        claimed_jobs: related_jobs
            .iter()
            .filter(|job| job.lifecycle == JobLifecycle::Claimed)
            .count(),
    }
}

pub fn collect_job_inspection_view(
    queries: &InspectionProjectionQueries,
    job: Entity,
) -> JobInspectionView {
    let snapshot = queries.snapshot_for_job(job);

    let Some(snapshot) = snapshot else {
        return JobInspectionView {
            name: entity_name(queries, job),
            kind: JobKind::Harvest,
            lifecycle: JobLifecycle::Cancelled,
            source: JobEndpointView::None,
            destination: JobEndpointView::None,
            assigned_worker: WorkerAssignmentView::Unassigned,
            blocker: None,
            resource_amount: None,
            work_amount: None,
            field_work_step: None,
            field_work_cell: None,
            recipe: None,
        };
    };

    JobInspectionView {
        name: entity_name(queries, job),
        kind: snapshot.kind,
        lifecycle: snapshot.lifecycle,
        source: job_endpoint_view(queries, snapshot.source),
        destination: job_endpoint_view(queries, snapshot.destination),
        assigned_worker: worker_assignment_view(
            snapshot
                .claimed_by
                .map(|worker| entity_name(queries, worker)),
        ),
        blocker: snapshot.blocker,
        resource_amount: snapshot.resource_amount,
        work_amount: snapshot.work_amount,
        field_work_step: snapshot.field_work_step,
        field_work_cell: snapshot.field_work_cell,
        recipe: snapshot.recipe,
    }
}
