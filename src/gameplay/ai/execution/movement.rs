use super::*;
use crate::gameplay::testing::performance::AppPerformanceCollector;
use crate::gameplay::world::GridPosition;
use crate::prelude::ConstructionCatalog;

pub fn start_activity_movements(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    construction_catalog: Option<Res<ConstructionCatalog>>,
    navigation: Query<&NavigationGrid, With<WorldMap>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    agents: Query<
        (
            Entity,
            &CurrentActivityPlan,
            Option<&ClaimedSleepSlot>,
            Has<MoveToTarget>,
            Option<&InsideBuilding>,
        ),
        With<LivingAgent>,
    >,
    spatial_entities: Query<SpatialEntityQuery>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "start_activity_movements",
    );
    let Ok(navigation) = navigation.single() else {
        return;
    };
    let Some(construction_catalog) = construction_catalog.as_deref() else {
        return;
    };

    let pending_moves: Vec<_> = agents
        .iter()
        .filter_map(|(agent, plan, claim, has_move_target, inside)| {
            if has_move_target {
                return None;
            }
            let step = plan.current()?;
            if let ActivityPrimitive::Movement(movement) = step {
                let (target_entity, area, enter_walkable_cells) = match movement {
                    MovementPrimitive::MoveToEntity(entity) => (Some(*entity), None, false),
                    MovementPrimitive::MoveToArea(area) => (None, Some(*area), true),
                };
                if plan.rest_shelter_target() == target_entity
                    && !plan.has_required_sleep_slot_claim(claim)
                {
                    return None;
                }
                Some((
                    agent,
                    inside.map(|inside| inside.building()),
                    target_entity,
                    area,
                    enter_walkable_cells,
                ))
            } else {
                None
            }
        })
        .collect();
    let pending_moves_total = pending_moves.len() as u64;
    let mut exit_building_total = 0;
    let mut invalid_destinations_total = 0;

    for (agent, inside_building, target_entity, area, enter_walkable_cells) in pending_moves {
        if let Some(building) = inside_building
            && let Some(building_rect) = entity_grid_rect_from_queries(
                building,
                navigation,
                construction_catalog,
                &spatial_entities,
            )
        {
            let interaction_cells = navigation.interaction_cells(building_rect);
            if let Some(exit_cell) = interaction_cells.into_iter().next() {
                let world_position = navigation.cell_center(exit_cell);
                commands.entity(agent).remove::<InsideBuilding>().insert((
                    GridPosition::new(exit_cell.0.x, exit_cell.0.y),
                    PhysicalPosition(world_position),
                    PreviousPhysicalPosition(world_position),
                ));
                exit_building_total += 1;
            }
        }

        let destination = target_entity
            .and_then(|target| {
                entity_grid_rect_from_queries(
                    target,
                    navigation,
                    construction_catalog,
                    &spatial_entities,
                )
            })
            .or(area);
        let Some(destination) = destination else {
            invalid_destinations_total += 1;
            abandonment.write(PlanAbandonment {
                agent,
                reason: ActivityFailureReason::InvalidDestination,
                lifecycle: JobLifecycle::Blocked,
            });
            continue;
        };

        let move_target = if enter_walkable_cells {
            MoveToTarget::for_area(destination)
        } else {
            MoveToTarget::new(destination)
        };
        commands.entity(agent).insert(move_target);
    }

    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "pending_movement_starts_total",
        pending_moves_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "implicit_building_exits_total",
        exit_building_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "invalid_movement_destinations_total",
        invalid_destinations_total,
    );
}

pub fn consume_navigation_activity_results(
    mut commands: Commands,
    mut completions: MessageReader<MovementPrimitiveCompleted>,
    mut plans: Query<&mut CurrentActivityPlan, With<LivingAgent>>,
    job_lifecycles: Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    for completion in completions.read() {
        let Ok(mut plan) = plans.get_mut(completion.agent) else {
            continue;
        };
        if !matches!(plan.current(), Some(&ActivityPrimitive::Movement(_))) {
            continue;
        }

        super::super::recovery::advance_plan_or_finish(
            &mut commands,
            completion.agent,
            &mut plan,
            None,
            &job_lifecycles,
            &claimed_jobs,
        );
    }
}
