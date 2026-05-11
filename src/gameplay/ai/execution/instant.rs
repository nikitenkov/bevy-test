use super::*;
use crate::gameplay::ai::{
    ExecuteActivity, WorkerReservationReleaseRuntimeRequest, finish_activity_execution,
};
use crate::gameplay::construction::ConstructionRuntimeIssues;
use crate::gameplay::construction::components::Enterable;
use crate::gameplay::economy::{
    add_worker_inventory_stacks_cmd, clear_worker_carry_state_cmd, stack_amount,
    take_worker_inventory,
};
use crate::gameplay::testing::performance::AppPerformanceCollector;
use crate::gameplay::world::GridPosition;

#[derive(SystemParam)]
struct SpatialParams<'w, 's> {
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    entities: Query<'w, 's, SpatialEntityQuery>,
    enterables: Query<'w, 's, (), (With<Enterable>, Without<ConstructionRuntimeIssues>)>,
    inside_buildings: Query<'w, 's, &'static InsideBuilding>,
}

#[derive(SystemParam)]
struct CombatParams<'w, 's> {
    health: Query<'w, 's, &'static mut Health>,
    life_states: Query<'w, 's, &'static LifeState>,
    wildlife: Query<'w, 's, (), With<Wildlife>>,
    fauna_species: Query<'w, 's, &'static WildlifeSpeciesId>,
    maturity_stages: Query<'w, 's, &'static LivingMaturityStage>,
    wildlife_registry: Res<'w, WildlifeSpeciesRegistry>,
}

#[derive(SystemParam)]
struct HuntAftermathParams<'w, 's> {
    targets: Query<'w, 's, (Option<&'static Inventory>, Has<InsideBuilding>)>,
}

pub fn execute_instant_activity_primitives(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    agents: Query<(Entity, &CurrentActivityPlan, Option<&ClaimedSleepSlot>), With<LivingAgent>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "execute_instant_activity_primitives",
    );
    let pending_steps: Vec<_> = agents
        .iter()
        .filter_map(|(agent, plan, claim)| match plan.current() {
            Some(ActivityPrimitive::Instant(step))
                if !step.as_any().is::<EnterBuilding>()
                    || plan.has_required_sleep_slot_claim(claim) =>
            {
                Some((agent, step.as_ref()))
            }
            _ => None,
        })
        .collect();
    if pending_steps.is_empty() {
        return;
    }

    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "pending_instant_primitives_total",
        pending_steps.len() as u64,
    );

    for (agent, step) in pending_steps {
        step.execute(agent, &mut commands);
    }
}

pub fn register_instant_observers(app: &mut App) {
    app.add_observer(observe_hunt)
        .add_observer(observe_consume_carried_resource)
        .add_observer(observe_drink)
        .add_observer(observe_forage)
        .add_observer(observe_enter_building)
        .add_observer(observe_exit_building);
}

fn observe_hunt(
    trigger: On<ExecuteActivity<HuntTarget>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<WorkerReservationReleaseRuntimeRequest>,
    spatial: SpatialParams,
    mut combat: CombatParams,
    aftermath: HuntAftermathParams,
) {
    let event = &trigger.activity;
    let result = match spatial.navigation.single() {
        Ok(navigation) => execute_hunt_primitive(
            &mut commands,
            &mut release_requests,
            trigger.agent,
            event.target,
            spatial
                .construction_catalog
                .as_deref()
                .expect("instant activity execution requires the construction catalog"),
            navigation,
            &spatial.entities,
            &combat.wildlife,
            &combat.fauna_species,
            &combat.maturity_stages,
            &combat.life_states,
            &combat.wildlife_registry,
            &mut combat.health,
            &aftermath.targets,
        ),
        Err(_) => Err(ActivityFailureReason::InvalidSource),
    };
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn observe_consume_carried_resource(
    trigger: On<ExecuteActivity<ConsumeCarriedResource>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut citizen_inventories: Query<&mut Inventory, With<Citizen>>,
    mut needs_q: Query<&mut Needs>,
    resource_catalog: Res<ResourceCatalog>,
    resource_taxonomy_queries: Res<ResourceTaxonomyQueryService>,
) {
    let event = &trigger.activity;
    let result = execute_consume_carried_resource_primitive(
        &mut commands,
        trigger.agent,
        &mut citizen_inventories,
        &mut needs_q,
        &resource_catalog,
        &resource_taxonomy_queries,
        event.resource,
        event.amount,
        event.need,
        event.relief,
    );
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn observe_drink(
    trigger: On<ExecuteActivity<Drink>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut needs_q: Query<&mut Needs>,
) {
    let event = &trigger.activity;
    let result = if let Ok(mut needs) = needs_q.get_mut(trigger.agent) {
        execute_need_relief_primitive(&mut needs, event.need, event.relief);
        Ok(())
    } else {
        Ok(())
    };
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn observe_forage(
    trigger: On<ExecuteActivity<Forage>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut needs_q: Query<&mut Needs>,
) {
    let event = &trigger.activity;
    let result = if let Ok(mut needs) = needs_q.get_mut(trigger.agent) {
        execute_need_relief_primitive(&mut needs, event.need, event.relief);
        Ok(())
    } else {
        Ok(())
    };
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn observe_enter_building(
    trigger: On<ExecuteActivity<EnterBuilding>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    spatial: SpatialParams,
) {
    let event = &trigger.activity;
    let result = execute_enter_building_primitive(
        &mut commands,
        trigger.agent,
        event.building,
        &spatial.enterables,
        &spatial.inside_buildings,
    );
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn observe_exit_building(
    trigger: On<ExecuteActivity<ExitBuilding>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    spatial: SpatialParams,
) {
    let event = &trigger.activity;
    let result = match spatial.navigation.single() {
        Ok(navigation) => execute_exit_building_primitive(
            &mut commands,
            trigger.agent,
            event.building,
            spatial
                .construction_catalog
                .as_deref()
                .expect("instant activity execution requires the construction catalog"),
            navigation,
            &spatial.inside_buildings,
            &spatial.entities,
        ),
        Err(_) => Err(ActivityFailureReason::InvalidSource),
    };
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

// ---------------------------------------------------------------------------
// Simple need-relief primitives
// ---------------------------------------------------------------------------

fn execute_need_relief_primitive(needs: &mut Needs, need: NeedId, relief: f32) {
    needs.get_mut(need).relieve(relief);
}

// ---------------------------------------------------------------------------
// Consume carried resource
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn execute_consume_carried_resource_primitive(
    commands: &mut Commands,
    worker: Entity,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
    needs_q: &mut Query<&mut Needs>,
    resource_catalog: &ResourceCatalog,
    resource_taxonomy_queries: &ResourceTaxonomyQueryService,
    resource: ResourceId,
    amount: u32,
    need: NeedId,
    relief: f32,
) -> Result<(), ActivityFailureReason> {
    let consumed = {
        let mut inv = citizen_inventories.get_mut(worker).ok();
        take_worker_inventory(inv.as_deref_mut(), resource, amount)
    };
    if stack_amount(&consumed) == 0 {
        return Err(ActivityFailureReason::MissingResource);
    }
    if !resource_taxonomy_queries.is_consumable_food(resource_catalog, resource) {
        let mut inv = citizen_inventories.get_mut(worker).ok();
        add_worker_inventory_stacks_cmd(commands, worker, inv.as_deref_mut(), resource, consumed);
        return Err(ActivityFailureReason::InvalidSource);
    }

    if let Ok(mut needs) = needs_q.get_mut(worker) {
        needs.get_mut(need).relieve(relief);
    }
    let inv = citizen_inventories.get(worker).ok();
    clear_worker_carry_state_cmd(commands, worker, inv);
    Ok(())
}

// ---------------------------------------------------------------------------
// Hunt
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn execute_hunt_primitive(
    commands: &mut Commands,
    release_requests: &mut MessageWriter<WorkerReservationReleaseRuntimeRequest>,
    worker: Entity,
    target: Entity,
    construction_catalog: &ConstructionCatalog,
    navigation: &NavigationGrid,
    spatial_entities: &Query<SpatialEntityQuery>,
    wildlife_q: &Query<(), With<Wildlife>>,
    fauna_species_q: &Query<&WildlifeSpeciesId>,
    maturity_stages: &Query<&LivingMaturityStage>,
    life_states: &Query<&LifeState>,
    wildlife_registry: &WildlifeSpeciesRegistry,
    health_q: &mut Query<&mut Health>,
    aftermath_q: &Query<(Option<&Inventory>, Has<InsideBuilding>)>,
) -> Result<(), ActivityFailureReason> {
    if !hunt_target_is_valid_typed(
        target,
        wildlife_q,
        fauna_species_q,
        maturity_stages,
        life_states,
        wildlife_registry,
    ) {
        return Err(ActivityFailureReason::InvalidSource);
    }

    let worker_spatial = spatial_entities
        .get(worker)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    let worker_cell = crate::gameplay::ai::planning::world_cell_from_components(
        navigation,
        worker_spatial.physical_position.copied(),
        worker_spatial.grid_position.copied(),
    )
    .ok_or(ActivityFailureReason::InvalidSource)?;

    let target_rect =
        entity_grid_rect_from_queries(target, navigation, construction_catalog, spatial_entities)
            .ok_or(ActivityFailureReason::InvalidSource)?;

    let interaction_cells = navigation.interaction_cells(target_rect);
    if !interaction_cells.contains(&worker_cell) {
        return Err(ActivityFailureReason::InvalidDestination);
    }

    if let Ok(mut health) = health_q.get_mut(target) {
        health.current = 0.0;
    }
    let (inventory, is_inside) = aftermath_q
        .get(target)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;

    crate::gameplay::ai::recovery::mark_agent_dead(
        commands,
        target,
        death_reason_ids::DAMAGE,
        inventory,
        is_inside,
    );
    release_requests.write(WorkerReservationReleaseRuntimeRequest::new(
        worker,
        ReservationKind::Source,
        target,
        &[reservation_purposes::HUNT_TARGET],
        None,
    ));
    Ok(())
}

fn hunt_target_is_valid_typed(
    target: Entity,
    wildlife_q: &Query<(), With<Wildlife>>,
    fauna_species_q: &Query<&WildlifeSpeciesId>,
    maturity_stages: &Query<&LivingMaturityStage>,
    life_states: &Query<&LifeState>,
    wildlife_registry: &WildlifeSpeciesRegistry,
) -> bool {
    wildlife_q.contains(target)
        && fauna_species_q.get(target).ok().is_some_and(|species| {
            wildlife_registry
                .is_huntable_at_stage(*species, maturity_stages.get(target).ok().copied())
        })
        && life_states
            .get(target)
            .ok()
            .is_some_and(|ls| *ls == LifeState::Alive)
}

#[cfg(test)]
fn mark_living_agent_dead_immediately(world: &mut World, entity: Entity, reason: DeathReasonId) {
    let inventory = world.get::<Inventory>(entity).cloned();
    let clear_inside_building = world.get::<InsideBuilding>(entity).is_some();
    let mut state = bevy::ecs::system::SystemState::<Commands>::new(world);
    let mut commands = state.get_mut(world);
    crate::gameplay::ai::recovery::mark_agent_dead(
        &mut commands,
        entity,
        reason,
        inventory.as_ref(),
        clear_inside_building,
    );
    state.apply(world);
}

// ---------------------------------------------------------------------------
// Enter / exit building
// ---------------------------------------------------------------------------

pub fn execute_enter_building_primitive(
    commands: &mut Commands,
    agent: Entity,
    building: Entity,
    enterables: &Query<(), (With<Enterable>, Without<ConstructionRuntimeIssues>)>,
    inside_buildings: &Query<&InsideBuilding>,
) -> Result<(), ActivityFailureReason> {
    if !enterables.contains(building) {
        return Err(ActivityFailureReason::InvalidDestination);
    }

    if let Ok(inside) = inside_buildings.get(agent)
        && inside.building() == building
    {
        return Ok(());
    }

    commands.entity(agent).insert(InsideBuilding(building));
    Ok(())
}

pub fn execute_exit_building_primitive(
    commands: &mut Commands,
    agent: Entity,
    building: Entity,
    construction_catalog: &ConstructionCatalog,
    navigation: &NavigationGrid,
    inside_buildings: &Query<&InsideBuilding>,
    spatial_entities: &Query<SpatialEntityQuery>,
) -> Result<(), ActivityFailureReason> {
    let Ok(inside) = inside_buildings.get(agent) else {
        return Ok(());
    };
    if inside.building() != building {
        return Ok(());
    }

    let building_rect =
        entity_grid_rect_from_queries(building, navigation, construction_catalog, spatial_entities)
            .ok_or(ActivityFailureReason::InvalidDestination)?;

    let exit_cell = navigation
        .interaction_cells(building_rect)
        .into_iter()
        .next()
        .ok_or(ActivityFailureReason::InvalidDestination)?;

    let world_position = navigation.cell_center(exit_cell);

    commands.entity(agent).remove::<InsideBuilding>().insert((
        GridPosition::new(exit_cell.0.x, exit_cell.0.y),
        PhysicalPosition(world_position),
        PreviousPhysicalPosition(world_position),
    ));

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::recovery::on_replace_current_intention;
    use crate::gameplay::ai::{ActivityPlanOwner, CurrentActivityPlan, MoveToTarget};
    use crate::gameplay::world::GridPosition;
    use crate::prelude::*;

    #[test]
    fn immediate_death_uses_shared_activity_reset_and_carry_recovery() {
        let mut app = App::new();
        app.add_plugins(crate::gameplay::economy::EconomyRuntimeRequestsPlugin);
        app.world_mut().add_observer(on_replace_current_intention);

        let target = app.world_mut().spawn((GridPosition::new(3, 1),)).id();
        let building = app.world_mut().spawn_empty().id();
        let prey = app
            .world_mut()
            .spawn((
                CurrentIntention::Roam,
                CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
                MoveToTarget::new(GridRect::new(3, 1, 1, 1)),
                ActiveTimedPrimitive {
                    activity: Box::new(HuntWork {
                        target,
                        duration: crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                            2,
                            &crate::gameplay::world::GameTimeConfig::default(),
                        ),
                    }),
                    timer: crate::gameplay::world::GameTimer::new(
                        crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                            2,
                            &crate::gameplay::world::GameTimeConfig::default(),
                        ),
                    ),
                },
                InsideBuilding(building),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_at_time(
                        test_id("raw_meat"),
                        1,
                        crate::gameplay::world::GameTime::default(),
                        &crate::gameplay::world::GameTimeConfig::default(),
                    );
                    inventory
                },
                StorageAccess::InTransit,
                SuppressPublicStorageHaulJobs,
            ))
            .id();

        mark_living_agent_dead_immediately(app.world_mut(), prey, death_reason_ids::DAMAGE);
        app.world_mut().flush();
        // Process the queued carry state request in the FixedUpdate economy phase.
        app.world_mut().run_schedule(FixedUpdate);

        let prey_ref = app.world().entity(prey);
        assert_eq!(prey_ref.get::<LifeState>(), Some(&LifeState::Dead));
        assert_eq!(
            prey_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert!(!prey_ref.contains::<CurrentActivityPlan>());
        assert!(!prey_ref.contains::<MoveToTarget>());
        assert!(!prey_ref.contains::<ActiveTimedPrimitive>());
        assert!(!prey_ref.contains::<InsideBuilding>());
        assert_eq!(
            prey_ref.get::<StorageAccess>(),
            Some(&StorageAccess::InTransit)
        );
        assert!(prey_ref.contains::<NeedsPublicStorageHauling>());
        assert!(!prey_ref.contains::<SuppressPublicStorageHaulJobs>());
    }
}
