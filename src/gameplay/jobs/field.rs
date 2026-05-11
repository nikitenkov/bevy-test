// Intentionally import the shared jobs feature vocabulary from the parent module.

use super::*;

fn desired_field_work_jobs(
    planning: &JobsPlanningSnapshot,
    construction_catalog: &ConstructionCatalog,
    field_footprints: &Query<&FieldFootprint, With<CultivatedField>>,
    navigation: Option<&NavigationGrid>,
    game_time_config: &GameTimeConfig,
    dirty_settlements: &BTreeSet<Entity>,
) -> HashMap<FieldWorkJobIdentity, DesiredFieldWorkJob> {
    let mut desired_jobs = HashMap::<FieldWorkJobIdentity, DesiredFieldWorkJob>::new();

    for (_settlement, settlement_plan) in planning
        .iter_settlements(construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        let labor_priority = settlement_plan.labor_priority_for(WorkCategory::Farming);
        desired_jobs.extend(plan_field_work_jobs_for_settlement(
            &settlement_plan,
            labor_priority,
            game_time_config,
            |row| field_work_actionability(row, field_footprints, navigation),
        ));
    }

    desired_jobs
}

fn plan_field_work_jobs_for_settlement(
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    game_time_config: &GameTimeConfig,
    actionability: impl Fn(&FieldWorkPlanningRow) -> JobActionability,
) -> HashMap<FieldWorkJobIdentity, DesiredFieldWorkJob> {
    let field_work_rows = desired_field_work_rows(planning.field_work.rows.iter());
    let total_field_work_jobs = u32::try_from(field_work_rows.len()).unwrap_or(u32::MAX);

    field_work_rows
        .iter()
        .map(|row| {
            let step = row
                .next_step
                .expect("desired field work rows must have a work step");
            let desired = DesiredFieldWorkJob {
                core: DesiredJobCore::new(
                    planning.settlement,
                    labor_priority,
                    total_field_work_jobs,
                ),
                field: row.field,
                field_name: row.field_label.to_string(),
                target_cell: row.target_cell,
                step,
                resource_amount: field_work_resource_amount(row),
                work_amount: field_work_amount(row, game_time_config),
                actionability: actionability(row),
            };
            (desired.identity(), desired)
        })
        .collect()
}

fn desired_field_work_rows<'a>(
    rows: impl Iterator<Item = &'a FieldWorkPlanningRow>,
) -> Vec<FieldWorkPlanningRow> {
    let mut seed_available_by_resource = BTreeMap::<ResourceId, u32>::new();
    let mut blocked_sowing_fields = BTreeSet::<Entity>::new();
    let mut actionable_sowing_fields = BTreeSet::<Entity>::new();
    let mut actionable_rows = Vec::new();

    for row in rows {
        let Some(step) = row.next_step else {
            continue;
        };

        let include_row = match step {
            FieldWorkStep::Plowing => true,
            FieldWorkStep::Sowing => {
                let available = seed_available_by_resource
                    .entry(row.seed_resource)
                    .or_insert(
                        row.seed_public_amount
                            .saturating_sub(row.seed_reserved_amount),
                    );
                if *available >= row.seed_required {
                    *available = available.saturating_sub(row.seed_required);
                    actionable_sowing_fields.insert(row.field);
                    true
                } else if row.seed_reserved_amount > 0
                    && row.seed_reserved_amount >= row.seed_public_amount
                {
                    false
                } else if !actionable_sowing_fields.contains(&row.field) {
                    blocked_sowing_fields.insert(row.field)
                } else {
                    false
                }
            }
            FieldWorkStep::Tending => true,
            FieldWorkStep::Harvesting => row.harvest_state.remaining_units() > 0,
        };

        if !include_row {
            continue;
        }

        actionable_rows.push(row.clone());
    }

    actionable_rows
}

pub fn desired_field_work_job_count(snapshot: &SettlementFieldWorkSnapshot) -> usize {
    desired_field_work_rows(snapshot.rows.iter()).len()
}

fn field_work_resource_amount(row: &FieldWorkPlanningRow) -> Option<JobResourceAmount> {
    match row.next_step {
        Some(FieldWorkStep::Sowing) if row.seed_required > 0 => Some(JobResourceAmount {
            resource: row.seed_resource,
            amount: row.seed_required,
        }),
        Some(FieldWorkStep::Harvesting) if row.harvest_state.remaining_units() > 0 => {
            Some(JobResourceAmount {
                resource: row.harvest_resource,
                amount: u32::from(row.harvest_state.remaining_units()),
            })
        }
        _ => None,
    }
}

fn field_work_amount(row: &FieldWorkPlanningRow, game_time_config: &GameTimeConfig) -> u16 {
    row.work_duration
        .map(|duration| duration.to_fixed_steps(game_time_config))
        .filter(|amount| *amount > 0)
        .unwrap_or(1)
}

fn field_work_actionability(
    row: &FieldWorkPlanningRow,
    field_footprints: &Query<&FieldFootprint, With<CultivatedField>>,
    navigation: Option<&NavigationGrid>,
) -> JobActionability {
    let route_is_available = navigation.and_then(|navigation| {
        field_footprints.get(row.field).ok().map(|footprint| {
            field_target_has_reachable_interaction_cell(row.target_cell, footprint, navigation)
        })
    });

    field_work_actionability_for_route(row, route_is_available)
}

fn field_work_actionability_for_route(
    row: &FieldWorkPlanningRow,
    route_is_available: Option<bool>,
) -> JobActionability {
    if let Some(tool) = row.required_tool
        && row.required_tool_public_amount.unwrap_or_default() == 0
    {
        return JobActionability::Blocked(JobBlocker::MissingTool { tool });
    }

    if row.next_step == Some(FieldWorkStep::Sowing)
        && row
            .seed_public_amount
            .saturating_sub(row.seed_reserved_amount)
            < row.seed_required
    {
        if row.seed_food_protected_amount > 0 {
            return JobActionability::Blocked(JobBlocker::SourceProtectedForFood {
                source: JobEndpoint::AnyPublicStorage,
                resource: row.seed_resource,
            });
        }

        return JobActionability::Blocked(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        });
    }

    if row.next_step == Some(FieldWorkStep::Harvesting)
        && row.harvest_storage_available_capacity < u32::from(row.harvest_state.remaining_units())
    {
        return JobActionability::Blocked(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        });
    }

    if route_is_available == Some(false) {
        return JobActionability::Blocked(JobBlocker::RouteUnavailable {
            source: JobEndpoint::Entity(row.field),
            destination: JobEndpoint::None,
        });
    }

    JobActionability::Actionable
}

fn field_target_has_reachable_interaction_cell(
    target_cell: GridPosition,
    footprint: &FieldFootprint,
    navigation: &NavigationGrid,
) -> bool {
    footprint
        .interaction_area_for_cell(target_cell)
        .is_some_and(|area| area.iter_cells().any(|cell| navigation.is_walkable(cell)))
}

fn active_held_reservation_amount(
    held_reservations: Option<&HeldReservations>,
    reservations: &Query<(&Reservation, &ReservationState), With<ResourceReservation>>,
    purpose: ReservationPurposeId,
    resource: Option<ResourceId>,
) -> u32 {
    let Some(held_reservations) = held_reservations else {
        return 0;
    };

    held_reservations
        .iter()
        .filter_map(|reservation_entity| {
            reservations
                .get(reservation_entity)
                .ok()
                .filter(|(reservation, state)| {
                    state.is_active()
                        && reservation.purpose == purpose
                        && resource.is_none_or(|resource| reservation.resource == resource)
                })
                .map(|(reservation, _)| reservation.amount)
        })
        .sum()
}

fn claimed_field_work_job_is_still_supported(
    worker: Entity,
    step: FieldWorkStep,
    resource_amount: Option<JobResourceAmount>,
    blocker: Option<JobBlocker>,
    workers: &Query<(Option<&Inventory>, Option<&HeldReservations>), With<Citizen>>,
    reservations: &Query<(&Reservation, &ReservationState), With<ResourceReservation>>,
) -> bool {
    let Ok((inventory, held_reservations)) = workers.get(worker) else {
        return false;
    };

    match blocker {
        Some(JobBlocker::MissingTool { tool }) => {
            inventory.is_some_and(|inventory| inventory.amount(tool) > 0)
                || active_held_reservation_amount(
                    held_reservations,
                    reservations,
                    reservation_purposes::TOOL_SOURCE,
                    Some(tool),
                ) > 0
        }
        Some(JobBlocker::SourceDepleted { .. })
        | Some(JobBlocker::SourceProtectedForFood { .. }) => {
            let Some(resource_amount) = resource_amount else {
                return false;
            };

            inventory.is_some_and(|inventory| {
                inventory.amount(resource_amount.resource) >= resource_amount.amount
            }) || active_held_reservation_amount(
                held_reservations,
                reservations,
                reservation_purposes::SEED_SOURCE,
                Some(resource_amount.resource),
            ) >= resource_amount.amount
        }
        Some(JobBlocker::DestinationFull { .. }) => {
            let Some(resource_amount) = resource_amount else {
                return false;
            };

            active_held_reservation_amount(
                held_reservations,
                reservations,
                reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                None,
            ) >= resource_amount.amount
        }
        Some(
            JobBlocker::RouteUnavailable { .. }
            | JobBlocker::SourceRegrowing { .. }
            | JobBlocker::ConstructionSiteInvalid { .. }
            | JobBlocker::WorkstationInvalid { .. },
        ) => false,
        None => match step {
            FieldWorkStep::Sowing => {
                let Some(resource_amount) = resource_amount else {
                    return false;
                };

                inventory.is_some_and(|inventory| {
                    inventory.amount(resource_amount.resource) >= resource_amount.amount
                }) || active_held_reservation_amount(
                    held_reservations,
                    reservations,
                    reservation_purposes::SEED_SOURCE,
                    Some(resource_amount.resource),
                ) >= resource_amount.amount
            }
            FieldWorkStep::Harvesting => {
                let Some(resource_amount) = resource_amount else {
                    return false;
                };

                active_held_reservation_amount(
                    held_reservations,
                    reservations,
                    reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                    None,
                ) >= resource_amount.amount
            }
            FieldWorkStep::Plowing | FieldWorkStep::Tending => false,
        },
    }
}

fn release_unsupported_claimed_field_work_jobs(
    commands: &mut Commands,
    field_jobs: &mut NonTransferJobQuery<'_, '_>,
    desired_jobs: &HashMap<FieldWorkJobIdentity, DesiredFieldWorkJob>,
    dirty_settlements: &BTreeSet<Entity>,
    workers: &Query<(Option<&Inventory>, Option<&HeldReservations>), With<Citizen>>,
    reservations: &Query<(&Reservation, &ReservationState), With<ResourceReservation>>,
) {
    for mut job in field_jobs.iter_mut() {
        if *job.kind != JobKind::FieldWork
            || *job.lifecycle != JobLifecycle::Claimed
            || !dirty_settlements.contains(&job.belongs_to.settlement())
        {
            continue;
        }

        let settlement = job.belongs_to.settlement();
        let field = match job.source.0 {
            JobEndpoint::Entity(field) => field,
            _ => {
                cancel_job(commands, job.entity, &mut job.lifecycle);
                continue;
            }
        };
        let Some(cell) = job.payload.field_work_cell.as_deref().copied() else {
            cancel_job(commands, job.entity, &mut job.lifecycle);
            continue;
        };
        let Some(step) = job.payload.field_work_step.as_deref().copied() else {
            cancel_job(commands, job.entity, &mut job.lifecycle);
            continue;
        };

        let resource_amount = job.payload.resource_amount.as_deref().copied();
        let identity = FieldWorkJobIdentity {
            settlement,
            field,
            cell,
            step,
        };
        let desired = desired_jobs.get(&identity);
        let blocker = desired.and_then(|desired| desired.actionability.blocker());
        let desired_resource_amount = desired.and_then(|desired| desired.resource_amount);
        if normalize_released_claim_lifecycle(&mut job.lifecycle, job.claimed_by) {
            match desired.map(|desired| desired.actionability) {
                Some(JobActionability::Actionable) => {
                    let _ = release_job_claim(
                        commands,
                        job.entity,
                        &mut job.lifecycle,
                        JobLifecycle::Open,
                        None,
                    );
                }
                Some(JobActionability::Blocked(blocker)) => {
                    let _ = release_job_claim(
                        commands,
                        job.entity,
                        &mut job.lifecycle,
                        JobLifecycle::Blocked,
                        Some(blocker),
                    );
                }
                None => cancel_job(commands, job.entity, &mut job.lifecycle),
            }
            continue;
        }
        let Some(claimed_by) = job.claimed_by else {
            continue;
        };

        let preserve_claim = match desired {
            Some(desired) if desired.actionability == JobActionability::Actionable => true,
            _ => claimed_field_work_job_is_still_supported(
                claimed_by.worker(),
                step,
                desired_resource_amount.or(resource_amount),
                blocker,
                workers,
                reservations,
            ),
        };

        if preserve_claim {
            continue;
        }

        if desired.is_some() {
            let _ = release_job_claim(
                commands,
                job.entity,
                &mut job.lifecycle,
                JobLifecycle::Blocked,
                blocker,
            );
        } else {
            cancel_job(commands, job.entity, &mut job.lifecycle);
        }
    }
}

fn desired_field_work_job_identities(
    settlement: Entity,
    snapshot: &SettlementFieldWorkSnapshot,
) -> BTreeSet<FieldWorkJobIdentity> {
    snapshot
        .rows
        .iter()
        .filter_map(|row| {
            row.next_step.map(|step| FieldWorkJobIdentity {
                settlement,
                field: row.field,
                cell: FieldWorkCell::new(row.target_cell),
                step,
            })
        })
        .collect()
}

pub fn mark_dirty_field_work_settlements_from_live_job_divergence(
    planning: Res<JobsPlanningSnapshot>,
    mut dirty_jobs: ResMut<DirtySettlementJobFamilies>,
    field_jobs: Query<
        (
            &BelongsToSettlement,
            &JobKind,
            &JobLifecycle,
            &JobSource,
            Option<&FieldWorkStep>,
            Option<&FieldWorkCell>,
        ),
        With<SettlementJob>,
    >,
) {
    let already_dirty = dirty_jobs
        .settlements(JobsPlanningDirtyFamily::FieldWork)
        .clone();
    let mut desired_counts = BTreeMap::<Entity, usize>::new();
    let mut desired_identities = BTreeMap::<Entity, BTreeSet<FieldWorkJobIdentity>>::new();
    for (settlement, snapshot) in &planning.settlements {
        let identities = desired_field_work_job_identities(*settlement, &snapshot.field_work);
        if !identities.is_empty() {
            desired_counts.insert(*settlement, identities.len());
            desired_identities.insert(*settlement, identities);
        }
    }

    let mut live_counts = BTreeMap::<Entity, usize>::new();
    let mut live_identities = BTreeMap::<Entity, BTreeSet<FieldWorkJobIdentity>>::new();
    let mut malformed_live_jobs = BTreeSet::<Entity>::new();
    for (belongs_to, kind, lifecycle, source, step, cell) in field_jobs.iter() {
        if *kind != JobKind::FieldWork || lifecycle.is_terminal() {
            continue;
        }

        let settlement = belongs_to.settlement();
        if already_dirty.contains(&settlement) {
            continue;
        }

        *live_counts.entry(settlement).or_default() += 1;
        let JobEndpoint::Entity(field) = source.0 else {
            malformed_live_jobs.insert(settlement);
            continue;
        };
        let (Some(step), Some(cell)) = (step.copied(), cell.copied()) else {
            malformed_live_jobs.insert(settlement);
            continue;
        };
        live_identities
            .entry(settlement)
            .or_default()
            .insert(FieldWorkJobIdentity {
                settlement,
                field,
                cell,
                step,
            });
    }

    let settlements = desired_counts
        .keys()
        .chain(live_counts.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    for settlement in settlements {
        if already_dirty.contains(&settlement) {
            continue;
        }

        let desired_count = desired_counts.get(&settlement).copied().unwrap_or_default();
        let live_count = live_counts.get(&settlement).copied().unwrap_or_default();
        let desired = desired_identities.get(&settlement);
        let live = live_identities.get(&settlement);
        if malformed_live_jobs.contains(&settlement)
            || desired_count != live_count
            || desired != live
        {
            dirty_jobs
                .settlements_mut(JobsPlanningDirtyFamily::FieldWork)
                .insert(settlement);
        }
    }
}

pub fn cancel_stale_field_work_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    mut field_jobs: NonTransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::FieldWork);
    if dirty_settlements.is_empty() {
        return;
    }

    let mut expected_jobs = BTreeSet::<FieldWorkJobIdentity>::new();
    for settlement in dirty_settlements.iter().copied() {
        if let Some(snapshot) = planning.settlements.get(&settlement) {
            expected_jobs.extend(desired_field_work_job_identities(
                settlement,
                &snapshot.field_work,
            ));
        }
    }

    for mut job in field_jobs.iter_mut() {
        if *job.kind != JobKind::FieldWork
            || !dirty_settlements.contains(&job.belongs_to.settlement())
            || job.lifecycle.is_terminal()
        {
            continue;
        }

        let settlement = job.belongs_to.settlement();
        let field = match job.source.0 {
            JobEndpoint::Entity(field) => field,
            _ => {
                cancel_job(&mut commands, job.entity, &mut job.lifecycle);
                continue;
            }
        };

        let Some(cell) = job.payload.field_work_cell.as_deref().copied() else {
            cancel_job(&mut commands, job.entity, &mut job.lifecycle);
            continue;
        };
        let Some(step) = job.payload.field_work_step.as_deref().copied() else {
            cancel_job(&mut commands, job.entity, &mut job.lifecycle);
            continue;
        };

        let identity = FieldWorkJobIdentity {
            settlement,
            field,
            cell,
            step,
        };
        if !expected_jobs.contains(&identity) {
            cancel_job(&mut commands, job.entity, &mut job.lifecycle);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn sync_field_work_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    field_footprints: Query<&FieldFootprint, With<CultivatedField>>,
    navigation: Query<&NavigationGrid, With<WorldMap>>,
    workers: Query<(Option<&Inventory>, Option<&HeldReservations>), With<Citizen>>,
    reservations: Query<(&Reservation, &ReservationState), With<ResourceReservation>>,
    game_time_config: Res<GameTimeConfig>,
    construction_catalog: Res<ConstructionCatalog>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    node_catalog: Res<NodeCatalog>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut field_jobs: NonTransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::FieldWork);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_FIELD_WORK_SYNC_GROUP,
        "sync_field_work_jobs",
    );

    let owned_recipe_catalog = clone_or_load_recipe_catalog(
        recipe_catalog.as_deref(),
        &resource_catalog,
        perf_collector,
        JOBS_FIELD_WORK_SYNC_GROUP,
        "field work sync should be able to load the recipe catalog",
    );
    let desired_jobs = desired_field_work_jobs(
        &planning,
        &construction_catalog,
        &field_footprints,
        navigation.single().ok(),
        &game_time_config,
        dirty_settlements,
    );
    release_unsupported_claimed_field_work_jobs(
        &mut commands,
        &mut field_jobs,
        &desired_jobs,
        dirty_settlements,
        &workers,
        &reservations,
    );
    record_job_sync_run(
        perf_collector,
        JOBS_FIELD_WORK_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );
    reconcile::sync_non_transfer_job_family_for_settlements::<FieldWorkJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_FIELD_WORK_SYNC_GROUP,
        &mut field_jobs,
        desired_jobs,
        dirty_settlements,
        true,
        &resource_catalog,
        &node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::jobs::workstations::planner::TestSettlementPlanningInputBuilder;

    fn entity(index: u32) -> Entity {
        Entity::from_raw_u32(index).expect("valid test entity")
    }

    fn plowing_row(
        field: Entity,
        field_label: &str,
        tool_amount: Option<u32>,
    ) -> FieldWorkPlanningRow {
        let primitive_spud = test_id("primitive_spud");
        FieldWorkPlanningRow {
            field,
            crop: CropId::from_authored_key("barley"),
            crop_label: "Barley".into(),
            field_label: field_label.into(),
            target_cell: GridPosition::new(0, 0),
            area: 1,
            footprint: FieldFootprint::from_cells([
                GridPosition::new(0, 0),
                GridPosition::new(1, 0),
                GridPosition::new(0, 1),
                GridPosition::new(1, 1),
            ]),
            lifecycle_stage: FieldLifecycleStage::Fallow,
            seasonal_work: FieldSeasonalWorkState::new(Season::Spring),
            harvest_state: FieldHarvestState::default(),
            seed_resource: test_id("barley_grain"),
            seed_per_cell: 1,
            seed_required: 0,
            seed_public_amount: 0,
            seed_food_protected_amount: 0,
            seed_reserved_amount: 0,
            harvest_resource: test_id("barley_sheaf"),
            harvest_storage_available_capacity: 0,
            yield_per_cell: 6,
            next_step: Some(FieldWorkStep::Plowing),
            work_duration: Some(GameTimeDuration::from_hours_f32(0.5)),
            required_tool: Some(primitive_spud),
            required_tool_public_amount: tool_amount,
        }
    }

    fn sowing_row(
        field: Entity,
        field_label: &str,
        seed_public_amount: u32,
        seed_reserved_amount: u32,
        tool_amount: Option<u32>,
    ) -> FieldWorkPlanningRow {
        let mut row = plowing_row(field, field_label, tool_amount);
        row.lifecycle_stage = FieldLifecycleStage::Prepared;
        row.next_step = Some(FieldWorkStep::Sowing);
        row.seed_required = 1;
        row.seed_public_amount = seed_public_amount;
        row.seed_reserved_amount = seed_reserved_amount;
        row.work_duration = Some(GameTimeDuration::from_hours_f32(0.75));
        row
    }

    fn harvest_row(
        field: Entity,
        field_label: &str,
        storage_capacity: u32,
        tool_amount: Option<u32>,
    ) -> FieldWorkPlanningRow {
        let mut row = plowing_row(field, field_label, tool_amount);
        row.lifecycle_stage = FieldLifecycleStage::Harvestable;
        row.seasonal_work = FieldSeasonalWorkState::new(Season::Autumn);
        row.area = 1;
        row.harvest_state = FieldHarvestState {
            expected_units: 18,
            harvested_units: 0,
        };
        row.harvest_storage_available_capacity = storage_capacity;
        row.next_step = Some(FieldWorkStep::Harvesting);
        row.work_duration = Some(GameTimeDuration::from_hours_f32(1.0));
        row
    }

    fn tending_row(
        field: Entity,
        field_label: &str,
        tool_amount: Option<u32>,
    ) -> FieldWorkPlanningRow {
        let mut row = plowing_row(field, field_label, tool_amount);
        row.lifecycle_stage = FieldLifecycleStage::Growing;
        row.seasonal_work = FieldSeasonalWorkState::new(Season::Summer);
        row.next_step = Some(FieldWorkStep::Tending);
        row.work_duration = Some(GameTimeDuration::from_hours_f32(0.5));
        row
    }

    fn field_work_snapshot(rows: Vec<FieldWorkPlanningRow>) -> SettlementFieldWorkSnapshot {
        SettlementFieldWorkSnapshot {
            current_season: rows
                .first()
                .map(|row| row.seasonal_work.season())
                .unwrap_or(Season::Spring),
            has_public_storage: true,
            source_cell_count: rows.len(),
            rows,
        }
    }

    fn sowing_rows(
        field: Entity,
        field_label: &str,
        cell_count: usize,
        seed_public_amount: u32,
        seed_reserved_amount: u32,
        tool_amount: Option<u32>,
    ) -> Vec<FieldWorkPlanningRow> {
        (0..cell_count)
            .map(|index| {
                let mut row = sowing_row(
                    field,
                    field_label,
                    seed_public_amount,
                    seed_reserved_amount,
                    tool_amount,
                );
                row.target_cell = GridPosition::new(i32::try_from(index).unwrap_or(i32::MAX), 0);
                row.area = 1;
                row.seed_required = 1;
                row
            })
            .collect()
    }

    fn plan_rows(
        rows: Vec<FieldWorkPlanningRow>,
        route_is_available: Option<bool>,
    ) -> HashMap<FieldWorkJobIdentity, DesiredFieldWorkJob> {
        let settlement = entity(1);
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder.with_field_work(field_work_snapshot(rows));
        let planning = builder.build();
        plan_field_work_jobs_for_settlement(&planning, 7, &GameTimeConfig::default(), |row| {
            field_work_actionability_for_route(row, route_is_available)
        })
    }

    #[test]
    fn spring_fallow_fields_create_plowing_jobs() {
        let field = entity(11);
        let cell = GridPosition::new(0, 0);

        let jobs = plan_rows(vec![plowing_row(field, "North Field", Some(1))], None);
        let desired = jobs
            .get(&FieldWorkJobIdentity {
                settlement: entity(1),
                field,
                cell: FieldWorkCell::new(cell),
                step: FieldWorkStep::Plowing,
            })
            .expect("eligible field should create a plowing job");

        assert_eq!(desired.core.labor_priority, 7);
        assert_eq!(desired.core.priority_deficit, 1);
        assert_eq!(desired.field_name, "North Field");
        assert_eq!(desired.step, FieldWorkStep::Plowing);
        assert_eq!(desired.work_amount, 8);
        assert_eq!(desired.actionability, JobActionability::Actionable);
        let spec = FieldWorkJobFamily::non_transfer_spec(desired);
        assert_eq!(spec.source, JobEndpoint::Entity(field));
        assert_eq!(spec.destination, JobEndpoint::None);
        assert_eq!(spec.labor_priority, 7);
        let payload = FieldWorkJobFamily::desired_payload(desired);
        assert_eq!(payload.work_amount, Some(JobWorkAmount(8)));
        assert_eq!(payload.field_work_step, Some(FieldWorkStep::Plowing));
    }

    #[test]
    fn field_work_job_amount_uses_target_cell_duration_not_field_area() {
        let field = entity(10);
        let cell = GridPosition::new(0, 0);
        let mut row = plowing_row(field, "North Field", Some(1));
        row.area = 24;

        let jobs = plan_rows(vec![row], None);
        let desired = jobs
            .get(&FieldWorkJobIdentity {
                settlement: entity(1),
                field,
                cell: FieldWorkCell::new(cell),
                step: FieldWorkStep::Plowing,
            })
            .expect("larger eligible field should create a plowing job");

        assert_eq!(desired.work_amount, 8);
    }

    #[test]
    fn out_of_season_fields_do_not_create_field_work_jobs() {
        let out_of_season = entity(11);
        let mut winter_row = plowing_row(out_of_season, "Winter Field", Some(1));
        winter_row.next_step = None;
        winter_row.seasonal_work = FieldSeasonalWorkState::new(Season::Winter);

        let jobs = plan_rows(vec![winter_row], None);

        assert!(jobs.is_empty());
    }

    #[test]
    fn desired_field_work_job_count_skips_seed_satisfied_sowing_rows() {
        let snapshot = field_work_snapshot(vec![
            sowing_row(entity(11), "Reserved Field", 4, 4, Some(1)),
            sowing_row(entity(12), "Open Field", 0, 0, Some(1)),
            tending_row(entity(13), "Summer Field", Some(1)),
        ]);

        assert_eq!(desired_field_work_job_count(&snapshot), 2);
    }

    #[test]
    fn prepared_fields_create_sowing_jobs_when_seed_is_available() {
        let field = entity(11);
        let cell = GridPosition::new(0, 0);

        let jobs = plan_rows(vec![sowing_row(field, "North Field", 4, 0, Some(1))], None);
        let desired = jobs
            .get(&FieldWorkJobIdentity {
                settlement: entity(1),
                field,
                cell: FieldWorkCell::new(cell),
                step: FieldWorkStep::Sowing,
            })
            .expect("eligible prepared field should create a sowing job");

        assert_eq!(desired.core.labor_priority, 7);
        assert_eq!(desired.core.priority_deficit, 1);
        assert_eq!(desired.step, FieldWorkStep::Sowing);
        assert_eq!(desired.work_amount, 12);
        assert_eq!(desired.actionability, JobActionability::Actionable);
        assert_eq!(
            desired.resource_amount,
            Some(JobResourceAmount {
                resource: test_id("barley_grain"),
                amount: 1,
            })
        );
        let payload = FieldWorkJobFamily::desired_payload(desired);
        assert_eq!(payload.field_work_step, Some(FieldWorkStep::Sowing));
        assert_eq!(
            payload.resource_amount,
            Some(JobResourceAmount {
                resource: test_id("barley_grain"),
                amount: 1,
            })
        );
    }

    #[test]
    fn missing_seed_blocks_sowing_jobs_until_public_grain_arrives() {
        let field = entity(11);

        let jobs = plan_rows(vec![sowing_row(field, "North Field", 0, 0, Some(1))], None);
        let desired = jobs
            .values()
            .next()
            .expect("blocked sowing job should still exist");

        assert_eq!(
            desired.actionability,
            JobActionability::Blocked(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            })
        );
        assert_eq!(
            JobBlockerWakeups::for_blocker(desired.actionability.blocker().unwrap()),
            JobBlockerWakeups::for_blocker(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            })
        );
    }

    #[test]
    fn food_protected_seed_blocks_sowing_with_explanatory_blocker() {
        let field = entity(11);
        let mut row = sowing_row(field, "North Field", 0, 0, Some(1));
        row.seed_food_protected_amount = 4;

        let jobs = plan_rows(vec![row], None);
        let desired = jobs
            .values()
            .next()
            .expect("food-protected seed should still surface a blocked sowing job");
        let expected = JobBlocker::SourceProtectedForFood {
            source: JobEndpoint::AnyPublicStorage,
            resource: test_id("barley_grain"),
        };

        assert_eq!(desired.actionability, JobActionability::Blocked(expected));
        assert_eq!(
            JobBlockerWakeups::for_blocker(desired.actionability.blocker().unwrap()),
            JobBlockerWakeups::for_blocker(expected)
        );
    }

    #[test]
    fn seed_already_reserved_for_sowing_suppresses_duplicate_sowing_jobs() {
        let field = entity(11);

        let jobs = plan_rows(vec![sowing_row(field, "North Field", 4, 4, Some(1))], None);

        assert!(jobs.is_empty());
    }

    #[test]
    fn sowing_rows_only_keep_cells_covered_by_public_seed() {
        let snapshot =
            field_work_snapshot(sowing_rows(entity(11), "North Field", 24, 5, 0, Some(1)));
        let actionable = desired_field_work_rows(snapshot.rows.iter());

        assert_eq!(actionable.len(), 5);
        assert!(actionable.iter().all(|row| row.area == 1));
        assert!(actionable.iter().all(|row| row.seed_required == 1));
    }

    #[test]
    fn seed_reservations_reduce_actionable_sowing_cells() {
        let snapshot =
            field_work_snapshot(sowing_rows(entity(11), "North Field", 24, 5, 2, Some(1)));
        let actionable = desired_field_work_rows(snapshot.rows.iter());

        assert_eq!(actionable.len(), 3);
        assert!(actionable.iter().all(|row| row.area == 1));
        assert!(actionable.iter().all(|row| row.seed_required == 1));
    }

    #[test]
    fn two_by_two_fields_create_four_plowing_jobs() {
        let field = entity(11);
        let rows = (0..2)
            .flat_map(|y| (0..2).map(move |x| GridPosition::new(x, y)))
            .map(|target_cell| {
                let mut row = plowing_row(field, "North Field", Some(1));
                row.target_cell = target_cell;
                row
            })
            .collect();

        let jobs = plan_rows(rows, None);
        let mut target_cells = jobs.values().map(|job| job.target_cell).collect::<Vec<_>>();
        target_cells.sort_by_key(|cell| (cell.0.y, cell.0.x));

        assert_eq!(jobs.len(), 4);
        assert_eq!(
            target_cells,
            vec![
                GridPosition::new(0, 0),
                GridPosition::new(1, 0),
                GridPosition::new(0, 1),
                GridPosition::new(1, 1),
            ]
        );
        assert!(jobs.values().all(|job| job.work_amount == 8));
    }

    #[test]
    fn completed_cells_do_not_create_field_jobs() {
        let field = entity(11);
        let mut completed = plowing_row(field, "North Field", Some(1));
        completed.target_cell = GridPosition::new(0, 0);
        completed.next_step = None;

        let mut pending = plowing_row(field, "North Field", Some(1));
        pending.target_cell = GridPosition::new(1, 0);

        let jobs = plan_rows(vec![completed, pending], None);

        assert_eq!(jobs.len(), 1);
        assert!(jobs.contains_key(&FieldWorkJobIdentity {
            settlement: entity(1),
            field,
            cell: FieldWorkCell::new(GridPosition::new(1, 0)),
            step: FieldWorkStep::Plowing,
        }));
    }

    #[test]
    fn summer_growing_fields_create_tending_jobs() {
        let field = entity(11);
        let cell = GridPosition::new(0, 0);

        let jobs = plan_rows(vec![tending_row(field, "North Field", Some(1))], None);
        let desired = jobs
            .get(&FieldWorkJobIdentity {
                settlement: entity(1),
                field,
                cell: FieldWorkCell::new(cell),
                step: FieldWorkStep::Tending,
            })
            .expect("eligible growing field should create a tending job");

        assert_eq!(desired.core.labor_priority, 7);
        assert_eq!(desired.core.priority_deficit, 1);
        assert_eq!(desired.step, FieldWorkStep::Tending);
        assert_eq!(desired.resource_amount, None);
        assert_eq!(desired.work_amount, 8);
        assert_eq!(desired.actionability, JobActionability::Actionable);
        let spec = FieldWorkJobFamily::non_transfer_spec(desired);
        assert_eq!(spec.source, JobEndpoint::Entity(field));
        assert_eq!(spec.destination, JobEndpoint::None);
        assert_eq!(spec.labor_priority, 7);
        let payload = FieldWorkJobFamily::desired_payload(desired);
        assert_eq!(payload.field_work_step, Some(FieldWorkStep::Tending));
        assert_eq!(payload.resource_amount, None);
    }

    #[test]
    fn completed_tending_rows_do_not_regenerate_tending_jobs() {
        let field = entity(11);
        let mut row = tending_row(field, "North Field", Some(1));
        row.seasonal_work.begin_step(CropWorkKind::Tending);
        row.seasonal_work.complete_active_step();
        row.next_step = None;

        let jobs = plan_rows(vec![row], None);

        assert!(jobs.is_empty());
    }

    #[test]
    fn autumn_harvestable_fields_create_harvest_jobs_with_yield_payload() {
        let field = entity(11);
        let cell = GridPosition::new(0, 0);

        let jobs = plan_rows(vec![harvest_row(field, "North Field", 18, Some(1))], None);
        let desired = jobs
            .get(&FieldWorkJobIdentity {
                settlement: entity(1),
                field,
                cell: FieldWorkCell::new(cell),
                step: FieldWorkStep::Harvesting,
            })
            .expect("eligible harvestable field should create a harvest job");

        assert_eq!(desired.core.labor_priority, 7);
        assert_eq!(desired.core.priority_deficit, 1);
        assert_eq!(desired.step, FieldWorkStep::Harvesting);
        assert_eq!(desired.work_amount, 16);
        assert_eq!(desired.actionability, JobActionability::Actionable);
        assert_eq!(
            desired.resource_amount,
            Some(JobResourceAmount {
                resource: test_id("barley_sheaf"),
                amount: 18,
            })
        );
        let payload = FieldWorkJobFamily::desired_payload(desired);
        assert_eq!(payload.field_work_step, Some(FieldWorkStep::Harvesting));
        assert_eq!(payload.resource_amount, desired.resource_amount);
    }

    #[test]
    fn harvest_rows_stay_per_cell_and_capacity_blocks_only_the_overflowing_cell() {
        let field = entity(11);
        let mut first = harvest_row(field, "North Field", 4, Some(1));
        first.target_cell = GridPosition::new(0, 0);
        first.harvest_state.expected_units = 5;

        let mut second = harvest_row(field, "North Field", 4, Some(1));
        second.target_cell = GridPosition::new(1, 0);
        second.harvest_state.expected_units = 4;

        let jobs = plan_rows(vec![first, second], None);

        assert_eq!(jobs.len(), 2);
        assert_eq!(
            jobs.get(&FieldWorkJobIdentity {
                settlement: entity(1),
                field,
                cell: FieldWorkCell::new(GridPosition::new(0, 0)),
                step: FieldWorkStep::Harvesting,
            })
            .expect("first harvest cell should remain a distinct job")
            .actionability,
            JobActionability::Blocked(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            })
        );
        assert_eq!(
            jobs.get(&FieldWorkJobIdentity {
                settlement: entity(1),
                field,
                cell: FieldWorkCell::new(GridPosition::new(1, 0)),
                step: FieldWorkStep::Harvesting,
            })
            .expect("second harvest cell should remain a distinct job")
            .actionability,
            JobActionability::Actionable
        );
    }

    #[test]
    fn harvest_jobs_block_when_public_storage_capacity_is_full() {
        let field = entity(11);

        let jobs = plan_rows(vec![harvest_row(field, "North Field", 17, Some(1))], None);
        let desired = jobs
            .values()
            .next()
            .expect("blocked harvest job should still exist");

        assert_eq!(
            desired.actionability,
            JobActionability::Blocked(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            })
        );
    }

    #[test]
    fn harvested_or_wrong_season_fields_do_not_create_harvest_jobs() {
        let harvested = entity(11);
        let winter = entity(12);
        let mut already_harvested = harvest_row(harvested, "Done Field", 18, Some(1));
        already_harvested.harvest_state.harvested_units =
            already_harvested.harvest_state.expected_units;
        let mut winter_row = harvest_row(winter, "Winter Field", 18, Some(1));
        winter_row.seasonal_work = FieldSeasonalWorkState::new(Season::Winter);
        winter_row.next_step = None;

        let jobs = plan_rows(vec![already_harvested, winter_row], None);

        assert!(jobs.is_empty());
    }

    #[test]
    fn missing_required_spud_blocks_plowing_jobs() {
        let field = entity(11);

        let jobs = plan_rows(vec![plowing_row(field, "North Field", Some(0))], None);
        let desired = jobs
            .values()
            .next()
            .expect("blocked job should still exist");

        assert_eq!(
            desired.actionability,
            JobActionability::Blocked(JobBlocker::MissingTool {
                tool: test_id("primitive_spud"),
            })
        );
    }

    #[test]
    fn available_required_spud_and_reachable_field_make_plowing_actionable() {
        let field = entity(11);

        let jobs = plan_rows(vec![plowing_row(field, "North Field", Some(1))], Some(true));
        let desired = jobs.values().next().expect("actionable job should exist");

        assert_eq!(desired.actionability, JobActionability::Actionable);
    }

    #[test]
    fn unreachable_field_blocks_plowing_jobs_with_route_blocker() {
        let field = entity(11);

        let jobs = plan_rows(
            vec![plowing_row(field, "North Field", Some(1))],
            Some(false),
        );
        let desired = jobs
            .values()
            .next()
            .expect("blocked job should still exist");

        assert_eq!(
            desired.actionability,
            JobActionability::Blocked(JobBlocker::RouteUnavailable {
                source: JobEndpoint::Entity(field),
                destination: JobEndpoint::None,
            })
        );
    }

    #[test]
    fn route_actionability_is_evaluated_per_target_cell() {
        let mut world = World::new();
        let field = world
            .spawn((
                CultivatedField,
                FieldFootprint::from_cells([
                    GridPosition::new(4, 1),
                    GridPosition::new(5, 1),
                    GridPosition::new(4, 2),
                    GridPosition::new(5, 2),
                ]),
            ))
            .id();
        let navigation = NavigationGridBuilder::new(UVec2::new(10, 10), 1)
            .building_cells(&[GridPosition::new(4, 1)])
            .build();
        let mut query_state: SystemState<Query<&FieldFootprint, With<CultivatedField>>> =
            SystemState::new(&mut world);
        let query = query_state.get(&world);

        let mut blocked_row = plowing_row(field, "North Field", Some(1));
        blocked_row.target_cell = GridPosition::new(4, 1);
        blocked_row.footprint = FieldFootprint::from_cells([
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
            GridPosition::new(4, 2),
            GridPosition::new(5, 2),
        ]);

        let mut reachable_row = blocked_row.clone();
        reachable_row.target_cell = GridPosition::new(5, 2);

        assert_eq!(
            field_work_actionability(&blocked_row, &query, Some(&navigation)),
            JobActionability::Blocked(JobBlocker::RouteUnavailable {
                source: JobEndpoint::Entity(field),
                destination: JobEndpoint::None,
            })
        );
        assert_eq!(
            field_work_actionability(&reachable_row, &query, Some(&navigation)),
            JobActionability::Actionable
        );
    }

    #[test]
    fn plowing_jobs_are_ordered_by_field_identity() {
        let later = entity(12);
        let earlier = entity(11);

        let jobs = plan_rows(
            vec![
                plowing_row(later, "Later Field", Some(1)),
                plowing_row(earlier, "Earlier Field", Some(1)),
            ],
            None,
        );
        let mut ordered_jobs = jobs.into_values().collect::<Vec<_>>();
        ordered_jobs.sort();

        assert_eq!(
            ordered_jobs.iter().map(|job| job.field).collect::<Vec<_>>(),
            vec![earlier, later]
        );
    }
}
