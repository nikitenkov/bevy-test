use bevy::ecs::system::{RunSystemOnce, SystemState};

use super::super::testing::apply_pending_carry_state_request;
use super::*;
use crate::gameplay::crafting::CraftingPlugin;
use crate::gameplay::economy::{
    EconomyPlugin, HeldByReservationOwner, HeldReservations, Reservation, ReservationKind,
    ReservationState, ReservesTarget, ResourceReservation,
};
use crate::gameplay::farming::{
    CultivatedField, FieldCellStates, FieldFootprint, FieldLifecycleStage,
    project_field_aggregate_from_cells,
};
use crate::gameplay::settlement::{BelongsToSettlement, SettlementBundle, SettlementId};
use crate::gameplay::testing::harness::ScheduledAppBuilder;
use crate::gameplay::testing::runtime::run_update_step;
use crate::gameplay::world::Season;
use crate::prelude::{
    CitizenBundle, FieldWorkStep, JobBlockedBy, JobBlocker, JobBlockerWakeups, SettlementJobBundle,
    enable_strict_ecs_error_handler, test_id,
};

fn barley_inventory(amount: u32) -> Inventory {
    let mut inventory = Inventory::default();
    inventory.add_at_time(
        test_id("barley_sheaf"),
        amount,
        crate::gameplay::world::GameTime::default(),
        &crate::gameplay::world::GameTimeConfig::default(),
    );
    inventory
}

fn chew_duration(steps: u16) -> crate::gameplay::world::GameTimeDuration {
    crate::gameplay::world::GameTimeDuration::from_fixed_steps(
        steps,
        &crate::gameplay::world::GameTimeConfig::default(),
    )
}

fn active_chew_primitive(steps: u16) -> ActiveTimedPrimitive {
    let duration = chew_duration(steps);
    ActiveTimedPrimitive {
        activity: Box::new(ConsumeCarriedResourceWork {
            resource: test_id("barley_sheaf"),
            amount: 1,
            duration,
        }),
        timer: crate::gameplay::world::GameTimer::new(duration),
    }
}

fn spawn_field_with_cells(
    world: &mut World,
    settlement: Entity,
    season: Season,
    cells: &[GridPosition],
    configure: impl FnOnce(&mut FieldCellStates),
) -> Entity {
    let footprint = FieldFootprint::from_cells(cells.iter().copied());
    let mut field_cells = FieldCellStates::from_footprint(&footprint, season);
    configure(&mut field_cells);
    let projection = project_field_aggregate_from_cells(&field_cells, season);

    world
        .spawn((
            CultivatedField,
            BelongsToSettlement(settlement),
            projection.stage,
            projection.work_state,
            projection.harvest_state,
            field_cells,
        ))
        .id()
}

fn spawn_prepared_field(world: &mut World, settlement: Entity, cells: &[GridPosition]) -> Entity {
    spawn_field_with_cells(world, settlement, Season::Spring, cells, |field_cells| {
        for cell in field_cells.iter_mut() {
            *cell.lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        }
    })
}

fn spawn_field_work_job(
    world: &mut World,
    settlement: Entity,
    citizen: Entity,
    field: Entity,
    name: &str,
    step: FieldWorkStep,
    cell: GridPosition,
    lifecycle: JobLifecycle,
    resource_amount: Option<JobResourceAmount>,
) -> Entity {
    let mut entity = world.spawn((
        SettlementJobBundle::new(name, settlement),
        JobKind::FieldWork,
        lifecycle,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobWorkAmount(16),
        step,
        FieldWorkCell::new(cell),
    ));
    if lifecycle == JobLifecycle::Claimed {
        entity.insert(ClaimedByWorker(citizen));
    }
    if let Some(resource_amount) = resource_amount {
        entity.insert(resource_amount);
    }
    entity.id()
}

fn build_progressed_plan(
    owner: ActivityPlanOwner,
    steps: Vec<ActivityPrimitive>,
    completed_jobs: &[Entity],
    advanced_steps: usize,
) -> CurrentActivityPlan {
    let mut plan = CurrentActivityPlan::new(owner, steps);
    for job in completed_jobs {
        assert!(plan.mark_job_completed(*job));
    }
    for _ in 0..advanced_steps {
        let _ = plan.advance();
    }
    plan
}

fn spawn_claimed_job_plan(
    world: &mut World,
    citizen: Entity,
    steps: Vec<ActivityPrimitive>,
    reservations: Vec<Entity>,
) -> (Entity, CurrentActivityPlan) {
    let job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let plan = CurrentActivityPlan::new(ActivityPlanOwner::Job(job), steps)
        .with_reservations(reservations);
    world
        .entity_mut(citizen)
        .insert((CurrentIntention::ExecuteSettlementJob(job), plan.clone()));
    (job, plan)
}

fn spawn_worker_reservation(
    world: &mut World,
    worker: Entity,
    target: Entity,
    resource: ResourceId,
    kind: ReservationKind,
    purpose: crate::gameplay::economy::ReservationPurposeId,
) -> Entity {
    world
        .spawn((
            ResourceReservation,
            ReservationState::Active,
            HeldByReservationOwner(worker),
            ReservesTarget(target),
            Reservation {
                resource,
                amount: 1,
                kind,
                purpose,
            },
        ))
        .id()
}

fn abandon_plan_for_test(world: &mut World, citizen: Entity, plan: &CurrentActivityPlan) {
    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) = system_state.get_mut(world);
    abandon_current_activity_plan(
        &mut commands,
        citizen,
        plan,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(world);
}

#[test]
fn death_path_marks_carried_worker_for_storage_recovery() {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    enable_strict_ecs_error_handler(&mut app);
    app.add_plugins(crate::gameplay::economy::EconomyRuntimeRequestsPlugin);
    app.add_observer(on_replace_current_intention)
        .add_systems(Update, mark_dead_living_agents);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Recovery"))
        .id();

    let mut needs = Needs::default();
    needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            Citizen,
            BelongsToSettlement(settlement),
            Health {
                current: 0.0,
                max: 100.0,
            },
            needs,
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
                    3,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
        ))
        .id();

    run_update_step(&mut app);
    app.world_mut().run_schedule(FixedUpdate);

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(citizen_ref.get::<LifeState>(), Some(&LifeState::Dead));
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());
}

#[test]
fn invalid_plan_reset_marks_carried_worker_for_storage_recovery() {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    enable_strict_ecs_error_handler(&mut app);
    app.add_plugins(crate::gameplay::economy::EconomyRuntimeRequestsPlugin);
    app.add_observer(on_replace_current_intention)
        .add_systems(Update, super::super::planning::clear_invalid_activity_plans);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Recovery"))
        .id();

    let intended_job = app.world_mut().spawn_empty().id();
    let stale_plan_job = app.world_mut().spawn_empty().id();
    let citizen = app
        .world_mut()
        .spawn((
            Citizen,
            BelongsToSettlement(settlement),
            CurrentIntention::ExecuteSettlementJob(intended_job),
            CurrentActivityPlan::new(ActivityPlanOwner::Job(stale_plan_job), vec![]),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();

    run_update_step(&mut app);
    app.world_mut().run_schedule(FixedUpdate);

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());
}

#[test]
fn abandoning_a_claimed_job_marks_carried_worker_for_storage_recovery() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let job = world.spawn((SettlementJob, JobLifecycle::Claimed)).id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentIntention::ExecuteSettlementJob(job),
            CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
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
    world.entity_mut(job).insert(ClaimedByWorker(citizen));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_claimed_job(
        &mut commands,
        citizen,
        job,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());

    let job_ref = world.entity(job);
    assert_eq!(job_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Blocked));
    assert!(!job_ref.contains::<ClaimedByWorker>());
}

#[test]
fn workbench_lifecycle_abandoning_claimed_input_delivery_keeps_carried_inputs_recoverable() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let workbench = world.spawn_empty().id();
    let job = world
        .spawn((
            SettlementJob,
            JobKind::HaulToWorkstationInput,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::Entity(workbench)),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 1,
            },
        ))
        .id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentIntention::ExecuteSettlementJob(job),
            CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 1);
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
            CarryRecoveryTarget {
                resource: test_id("sticks"),
                input_target: workbench,
            },
        ))
        .id();
    world.entity_mut(job).insert(ClaimedByWorker(citizen));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_claimed_job(
        &mut commands,
        citizen,
        job,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert_eq!(
        citizen_ref
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        1
    );
    assert_eq!(
        citizen_ref.get::<CarryRecoveryTarget>(),
        Some(&CarryRecoveryTarget {
            resource: test_id("sticks"),
            input_target: workbench,
        })
    );

    let job_ref = world.entity(job);
    assert_eq!(job_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Blocked));
    assert!(!job_ref.contains::<ClaimedByWorker>());
}

#[test]
fn death_path_preserves_station_stock_recovery_target_for_carried_inputs() {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    enable_strict_ecs_error_handler(&mut app);
    app.add_plugins(crate::gameplay::economy::EconomyRuntimeRequestsPlugin);
    app.add_observer(on_replace_current_intention)
        .add_systems(Update, mark_dead_living_agents);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(101), "Recovery"))
        .id();
    let workstation = app.world_mut().spawn_empty().id();

    let mut needs = Needs::default();
    needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            Citizen,
            BelongsToSettlement(settlement),
            Health {
                current: 0.0,
                max: 100.0,
            },
            needs,
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("sticks"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
            CarryRecoveryTarget {
                resource: test_id("sticks"),
                input_target: workstation,
            },
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
        ))
        .id();

    run_update_step(&mut app);
    app.world_mut().run_schedule(FixedUpdate);

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(citizen_ref.get::<LifeState>(), Some(&LifeState::Dead));
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert_eq!(
        citizen_ref.get::<CarryRecoveryTarget>(),
        Some(&CarryRecoveryTarget {
            resource: test_id("sticks"),
            input_target: workstation,
        })
    );
}

#[test]
fn death_removes_inside_building_relationship() {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    app.add_plugins(crate::gameplay::economy::EconomyRuntimeRequestsPlugin);
    app.add_systems(Update, mark_dead_living_agents);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(10), "DeathInside"))
        .id();
    let building = app
        .world_mut()
        .spawn((
            crate::gameplay::construction::prelude::Building::from(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            ),
            BelongsToSettlement(settlement),
            Inventory::default(),
            crate::gameplay::economy::authored_storage_access(
                crate::gameplay::economy::storage_access_role_ids::PUBLIC_STORAGE,
            ),
            crate::gameplay::construction::components::Enterable,
            Health::default(),
        ))
        .id();

    let mut needs = Needs::default();
    needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            Citizen,
            BelongsToSettlement(settlement),
            Health {
                current: 0.0,
                max: 100.0,
            },
            needs,
            InsideBuilding(building),
        ))
        .id();

    run_update_step(&mut app);

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(citizen_ref.get::<LifeState>(), Some(&LifeState::Dead));
    assert!(!citizen_ref.contains::<InsideBuilding>());
}

#[test]
fn abandon_activity_plan_removes_inside_building() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(12), "Abandon"))
        .id();
    let building = world
        .spawn((
            crate::gameplay::construction::prelude::Building::from(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            ),
            Health::default(),
        ))
        .id();
    let citizen = world
        .spawn((
            Citizen,
            BelongsToSettlement(settlement),
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
            InsideBuilding(building),
            Inventory::default(),
        ))
        .id();

    let mut system_state = SystemState::<Commands>::new(&mut world);
    let mut commands = system_state.get_mut(&mut world);
    reset_agent_activity(&mut commands, citizen, true);
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert!(!citizen_ref.contains::<InsideBuilding>());
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn activity_reset_preserves_inside_building_when_requested() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let building = world.spawn_empty().id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
            ActiveTimedPrimitive {
                activity: Box::new(HuntWork {
                    target: building,
                    duration: crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        3,
                        &crate::gameplay::world::GameTimeConfig::default(),
                    ),
                }),
                timer: crate::gameplay::world::GameTimer::new(
                    crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        3,
                        &crate::gameplay::world::GameTimeConfig::default(),
                    ),
                ),
            },
            InsideBuilding(building),
        ))
        .id();

    let mut system_state = SystemState::<Commands>::new(&mut world);
    let mut commands = system_state.get_mut(&mut world);
    reset_agent_activity(&mut commands, citizen, false);
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
    assert_eq!(
        citizen_ref.get::<InsideBuilding>(),
        Some(&InsideBuilding(building))
    );
}

#[test]
fn activity_reset_can_clear_inside_building() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let building = world.spawn_empty().id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
            ActiveTimedPrimitive {
                activity: Box::new(HuntWork {
                    target: building,
                    duration: crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        3,
                        &crate::gameplay::world::GameTimeConfig::default(),
                    ),
                }),
                timer: crate::gameplay::world::GameTimer::new(
                    crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        3,
                        &crate::gameplay::world::GameTimeConfig::default(),
                    ),
                ),
            },
            InsideBuilding(building),
        ))
        .id();

    let mut system_state = SystemState::<Commands>::new(&mut world);
    let mut commands = system_state.get_mut(&mut world);
    reset_agent_activity(&mut commands, citizen, true);
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
    assert!(!citizen_ref.contains::<InsideBuilding>());
}

#[test]
fn finish_activity_plan_completes_job_and_clears_recovery_suppression() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let building = world.spawn_empty().id();
    let job = world.spawn((SettlementJob, JobLifecycle::Claimed)).id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentIntention::ExecuteSettlementJob(job),
            CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]),
            ActiveTimedPrimitive {
                activity: Box::new(HuntWork {
                    target: building,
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
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    world.entity_mut(job).insert(ClaimedByWorker(citizen));

    let mut system_state = SystemState::<(
        Commands,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let plan = world
        .get::<CurrentActivityPlan>(citizen)
        .expect("citizen should keep a plan")
        .clone();
    let (mut commands, lifecycles, claimed_jobs) = system_state.get_mut(&mut world);
    finish_activity_plan(&mut commands, citizen, &plan, &lifecycles, &claimed_jobs);
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
    assert!(!citizen_ref.contains::<InsideBuilding>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());

    let job_ref = world.entity(job);
    assert_eq!(
        job_ref.get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert!(!job_ref.contains::<ClaimedByWorker>());
}

#[test]
fn finish_activity_plan_completes_all_owned_session_jobs() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let building = world.spawn_empty().id();
    let citizen = world
        .spawn((
            Citizen,
            ActiveTimedPrimitive {
                activity: Box::new(HuntWork {
                    target: building,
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
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let first_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    world
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(first_job));
    world.entity_mut(citizen).insert(CurrentActivityPlan::new(
        ActivityPlanOwner::session([first_job, second_job]),
        vec![],
    ));

    let mut system_state = SystemState::<(
        Commands,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let plan = world
        .get::<CurrentActivityPlan>(citizen)
        .expect("citizen should keep a session plan")
        .clone();
    let (mut commands, lifecycles, claimed_jobs) = system_state.get_mut(&mut world);
    finish_activity_plan(&mut commands, citizen, &plan, &lifecycles, &claimed_jobs);
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
    assert!(!citizen_ref.contains::<InsideBuilding>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());

    for job in [first_job, second_job] {
        let job_ref = world.entity(job);
        assert_eq!(
            job_ref.get::<JobLifecycle>(),
            Some(&JobLifecycle::Completed)
        );
        assert!(!job_ref.contains::<ClaimedByWorker>());
    }
}

#[test]
fn finish_activity_plan_only_completes_remaining_owned_jobs() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let building = world.spawn_empty().id();
    let citizen = world
        .spawn((
            Citizen,
            ActiveTimedPrimitive {
                activity: Box::new(HuntWork {
                    target: building,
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
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let first_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let mut plan =
        CurrentActivityPlan::new(ActivityPlanOwner::session([first_job, second_job]), vec![]);
    assert!(plan.mark_job_completed(first_job));
    world
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(first_job));
    world.entity_mut(citizen).insert(plan.clone());

    let mut system_state = SystemState::<(
        Commands,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, lifecycles, claimed_jobs) = system_state.get_mut(&mut world);
    finish_activity_plan(&mut commands, citizen, &plan, &lifecycles, &claimed_jobs);
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    assert_eq!(
        world.entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert!(world.entity(first_job).get::<ClaimedByWorker>().is_none());
    assert_eq!(
        world.entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert!(world.entity(second_job).get::<ClaimedByWorker>().is_none());
}

#[test]
fn abandon_plan_reopens_job_and_marks_carry_recovery() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let job = world.spawn((SettlementJob, JobLifecycle::Claimed)).id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentIntention::ExecuteSettlementJob(job),
            CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    world.entity_mut(job).insert(ClaimedByWorker(citizen));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_plan(
        &mut commands,
        citizen,
        ActivityPlanOwner::Job(job),
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());

    let job_ref = world.entity(job);
    assert_eq!(job_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Blocked));
    assert!(!job_ref.contains::<ClaimedByWorker>());
}

#[test]
fn abandon_plan_reopens_all_owned_session_jobs_and_marks_carry_recovery() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let citizen = world
        .spawn((
            Citizen,
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let first_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let owner = ActivityPlanOwner::session([first_job, second_job]);
    world
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(first_job));
    world
        .entity_mut(citizen)
        .insert(CurrentActivityPlan::new(owner.clone(), vec![]));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_plan(
        &mut commands,
        citizen,
        owner,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());

    for job in [first_job, second_job] {
        let job_ref = world.entity(job);
        assert_eq!(job_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Blocked));
        assert!(!job_ref.contains::<ClaimedByWorker>());
    }
}

#[test]
fn abandon_field_tool_session_marks_carried_tool_for_public_storage_recovery() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let citizen = world
        .spawn((
            Citizen,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("primitive_spud"), 1);
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let first_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let owner = ActivityPlanOwner::session([first_job, second_job]);
    world
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(first_job));
    world
        .entity_mut(citizen)
        .insert(CurrentActivityPlan::new(owner.clone(), vec![]));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_plan(
        &mut commands,
        citizen,
        owner,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref
            .get::<Inventory>()
            .expect("abandoned tool should still be carried until recovery runs")
            .amount(test_id("primitive_spud")),
        1
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());

    for job in [first_job, second_job] {
        let job_ref = world.entity(job);
        assert_eq!(job_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Blocked));
        assert!(!job_ref.contains::<ClaimedByWorker>());
    }
}

#[test]
fn abandon_plan_leaves_completed_owned_session_jobs_untouched() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let citizen = world
        .spawn((
            Citizen,
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let first_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let owner = ActivityPlanOwner::session([first_job, second_job]);
    let mut plan = CurrentActivityPlan::new(owner.clone(), vec![]);
    assert!(plan.mark_job_completed(first_job));
    world
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(first_job));
    world.entity_mut(citizen).insert(plan);

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_plan(
        &mut commands,
        citizen,
        owner,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    assert_eq!(
        world.entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert!(world.entity(first_job).get::<ClaimedByWorker>().is_none());
    assert_eq!(
        world.entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert!(world.entity(second_job).get::<ClaimedByWorker>().is_none());
}

#[test]
fn abandon_current_activity_plan_releases_session_reservations_immediately() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world
        .spawn((Citizen, Inventory::default(), StorageAccess::InTransit))
        .id();
    let first_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let target = world.spawn_empty().id();
    let reservation = world
        .spawn((
            ResourceReservation,
            ReservationState::Active,
            HeldByReservationOwner(citizen),
            ReservesTarget(target),
            Reservation {
                resource: test_id("barley_grain"),
                amount: 2,
                kind: ReservationKind::Source,
                purpose: crate::gameplay::economy::test_reservation_purpose(
                    "public_storage_source",
                ),
            },
        ))
        .id();
    let plan =
        CurrentActivityPlan::new(ActivityPlanOwner::session([first_job, second_job]), vec![])
            .with_reservations(vec![reservation]);
    world.entity_mut(citizen).insert((
        CurrentIntention::ExecuteSettlementJob(first_job),
        plan.clone(),
    ));
    assert!(
        world
            .get::<HeldReservations>(citizen)
            .is_some_and(|held| held.contains(reservation))
    );

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_current_activity_plan(
        &mut commands,
        citizen,
        &plan,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);

    assert!(!world.entity(citizen).contains::<CurrentActivityPlan>());
    assert!(
        world
            .get::<ReservationState>(reservation)
            .is_none_or(|state| !state.is_active())
    );
    assert!(
        world
            .get::<HeldReservations>(citizen)
            .is_none_or(|held| !held.contains(reservation))
    );
}

#[test]
fn unattended_start_abandonment_releases_inputs_and_keeps_ready_bench_retryable() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let workstation = world.spawn_empty().id();
    let workbench = world
        .spawn((
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ))
        .id();
    let reservation = spawn_worker_reservation(
        &mut world,
        citizen,
        workbench,
        test_id("raw_fish"),
        ReservationKind::Source,
        crate::gameplay::ai::reservation_purposes::WORKBENCH_INPUT_SOURCE,
    );
    let (_job, plan) = spawn_claimed_job_plan(
        &mut world,
        citizen,
        vec![ActivityPrimitive::instant(StartUnattendedRecipeProcess {
            workstation,
            workbench,
            recipe: crate::gameplay::crafting::DRY_FISH,
            amount: 15,
            completed_job: None,
        })],
        vec![reservation],
    );

    abandon_plan_for_test(&mut world, citizen, &plan);

    let workbench_ref = world.entity(workbench);
    assert_eq!(
        workbench_ref
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle>(),
        Some(&crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready)
    );
    assert_eq!(
        workbench_ref
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment>(),
        Some(
            &crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        )
    );
    assert_eq!(
        workbench_ref
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("raw_fish")),
        1
    );
    assert!(
        world
            .get::<ReservationState>(reservation)
            .is_none_or(|state| !state.is_active())
    );
}

#[test]
fn abandoning_after_unattended_start_keeps_passive_processing_running() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let workstation = world.spawn_empty().id();
    let workbench = world
        .spawn((
            Inventory::default(),
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
            crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                crate::gameplay::crafting::DRY_FISH,
                GameTimeDuration::from_hours(12),
                vec![ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ))
        .id();
    let job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let plan = build_progressed_plan(
        ActivityPlanOwner::Job(job),
        vec![
            ActivityPrimitive::instant(StartUnattendedRecipeProcess {
                workstation,
                workbench,
                recipe: crate::gameplay::crafting::DRY_FISH,
                amount: 15,
                completed_job: None,
            }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(workstation)),
        ],
        &[],
        1,
    );
    world
        .entity_mut(citizen)
        .insert((CurrentIntention::ExecuteSettlementJob(job), plan.clone()));

    abandon_plan_for_test(&mut world, citizen, &plan);

    let workbench_ref = world.entity(workbench);
    assert_eq!(
        workbench_ref
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle>(),
        Some(
            &crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing,
        )
    );
    assert!(
        workbench_ref
            .get::<crate::gameplay::construction::workstation::UnattendedRecipeProcess>()
            .is_some()
    );
}

#[test]
fn unattended_unload_abandonment_releases_reservations_and_keeps_slot_retryable() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let workstation = world.spawn_empty().id();
    let workbench = world
        .spawn((
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ))
        .id();
    let source_reservation = spawn_worker_reservation(
        &mut world,
        citizen,
        workbench,
        test_id("dried_fish"),
        ReservationKind::Source,
        crate::gameplay::ai::reservation_purposes::COMPLETED_WORKBENCH_OUTPUT_SOURCE,
    );
    let capacity_reservation = spawn_worker_reservation(
        &mut world,
        citizen,
        workstation,
        test_id("dried_fish"),
        ReservationKind::Destination,
        crate::gameplay::ai::reservation_purposes::WORKBENCH_UNLOAD_OUTPUT_CAPACITY,
    );
    let (_job, plan) = spawn_claimed_job_plan(
        &mut world,
        citizen,
        vec![ActivityPrimitive::instant(UnloadUnattendedRecipeOutput {
            workstation,
            workbench,
            recipe: crate::gameplay::crafting::DRY_FISH,
            expected_output_amount: 1,
            completed_job: None,
        })],
        vec![source_reservation, capacity_reservation],
    );

    abandon_plan_for_test(&mut world, citizen, &plan);

    let workbench_ref = world.entity(workbench);
    assert_eq!(
        workbench_ref
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle>(),
        Some(
            &crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
        )
    );
    assert_eq!(
        workbench_ref
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("dried_fish")),
        1
    );
    for reservation in [source_reservation, capacity_reservation] {
        assert!(
            world
                .get::<ReservationState>(reservation)
                .is_none_or(|state| !state.is_active())
        );
    }
}

#[test]
fn abandoning_after_unattended_unload_keeps_completed_outputs_in_buffer() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let input_buffer = world.spawn(Inventory::default()).id();
    let output_buffer = world
        .spawn({
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("dried_fish"), 1);
            inventory
        })
        .id();
    let workstation = world
        .spawn(
            crate::gameplay::construction::workstation::WorkstationBufferEntities::new(
                input_buffer,
                output_buffer,
            ),
        )
        .id();
    let workbench = world
        .spawn((
            Inventory::default(),
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Unassigned,
        ))
        .id();
    let job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let plan = build_progressed_plan(
        ActivityPlanOwner::Job(job),
        vec![
            ActivityPrimitive::instant(UnloadUnattendedRecipeOutput {
                workstation,
                workbench,
                recipe: crate::gameplay::crafting::DRY_FISH,
                expected_output_amount: 1,
                completed_job: None,
            }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(workstation)),
        ],
        &[],
        1,
    );
    world
        .entity_mut(citizen)
        .insert((CurrentIntention::ExecuteSettlementJob(job), plan.clone()));

    abandon_plan_for_test(&mut world, citizen, &plan);

    assert_eq!(
        world
            .entity(workbench)
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle>(),
        Some(
            &crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Unassigned
        )
    );
    assert_eq!(
        world
            .entity(output_buffer)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("dried_fish")),
        1
    );
}

#[test]
fn session_preemption_suspends_remaining_jobs_and_keeps_completed_jobs_completed() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let first_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let third_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let plan = build_progressed_plan(
        ActivityPlanOwner::session([first_job, second_job, third_job]),
        vec![
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(1, 1),
                step: FieldWorkStep::Plowing,
                completed_job: Some(first_job),
                seed: None,
                output: None,
            }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(2, 1, 1, 1))),
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(2, 1),
                step: FieldWorkStep::Plowing,
                completed_job: Some(second_job),
                seed: None,
                output: None,
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(3, 1),
                step: FieldWorkStep::Plowing,
                completed_job: Some(third_job),
                seed: None,
                output: None,
            }),
        ],
        &[first_job],
        1,
    );
    world.entity_mut(citizen).insert((
        CurrentIntention::ExecuteSettlementJob(first_job),
        plan.clone(),
    ));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_current_activity_plan(
        &mut commands,
        citizen,
        &plan,
        JobLifecycle::Suspended,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);

    assert_eq!(
        world.entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert_eq!(
        world.entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Suspended)
    );
    assert_eq!(
        world.entity(third_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Suspended)
    );
}

#[test]
fn movement_failure_blocks_current_session_job_and_reopens_future_jobs() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let first_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let third_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let plan = build_progressed_plan(
        ActivityPlanOwner::session([first_job, second_job, third_job]),
        vec![
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(1, 1),
                step: FieldWorkStep::Plowing,
                completed_job: Some(first_job),
                seed: None,
                output: None,
            }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(2, 1, 1, 1))),
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(2, 1),
                step: FieldWorkStep::Plowing,
                completed_job: Some(second_job),
                seed: None,
                output: None,
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(3, 1),
                step: FieldWorkStep::Plowing,
                completed_job: Some(third_job),
                seed: None,
                output: None,
            }),
        ],
        &[first_job],
        1,
    );
    world.entity_mut(citizen).insert((
        CurrentIntention::ExecuteSettlementJob(first_job),
        plan.clone(),
    ));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_current_activity_plan(
        &mut commands,
        citizen,
        &plan,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    world
        .run_system_once(reopen_suspended_jobs_without_claimants)
        .expect("suspended untouched jobs should reopen");

    assert_eq!(
        world.entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert_eq!(
        world.entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        world.entity(third_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(world.entity(second_job).get::<ClaimedByWorker>().is_none());
    assert!(world.entity(third_job).get::<ClaimedByWorker>().is_none());
}

#[test]
fn field_state_invalidation_blocks_current_session_job_and_reopens_future_jobs() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let first_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let second_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let third_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let plan = build_progressed_plan(
        ActivityPlanOwner::session([first_job, second_job, third_job]),
        vec![
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(1, 1),
                step: FieldWorkStep::Sowing,
                completed_job: Some(first_job),
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(2, 1),
                step: FieldWorkStep::Sowing,
                completed_job: Some(second_job),
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field: Entity::PLACEHOLDER,
                target_cell: GridPosition::new(3, 1),
                step: FieldWorkStep::Sowing,
                completed_job: Some(third_job),
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            }),
        ],
        &[first_job],
        1,
    );
    world.entity_mut(citizen).insert((
        CurrentIntention::ExecuteSettlementJob(first_job),
        plan.clone(),
    ));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_current_activity_plan(
        &mut commands,
        citizen,
        &plan,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    world
        .run_system_once(reopen_suspended_jobs_without_claimants)
        .expect("suspended untouched jobs should reopen");

    assert_eq!(
        world.entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert_eq!(
        world.entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        world.entity(third_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn seed_pickup_failure_blocks_current_sowing_job_with_source_blocker_and_reopens_future_jobs() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(16), "Seed Failure"))
        .id();
    let citizen = world.spawn((Citizen, Inventory::default())).id();
    let storage = world.spawn_empty().id();
    let first_cell = GridPosition::new(2, 1);
    let second_cell = GridPosition::new(3, 1);
    let field = spawn_prepared_field(&mut world, settlement, &[first_cell, second_cell]);
    let first_job = spawn_field_work_job(
        &mut world,
        settlement,
        citizen,
        field,
        "Sow first",
        FieldWorkStep::Sowing,
        first_cell,
        JobLifecycle::Claimed,
        Some(JobResourceAmount {
            resource: test_id("barley_grain"),
            amount: 1,
        }),
    );
    let second_job = spawn_field_work_job(
        &mut world,
        settlement,
        citizen,
        field,
        "Sow second",
        FieldWorkStep::Sowing,
        second_cell,
        JobLifecycle::Claimed,
        Some(JobResourceAmount {
            resource: test_id("barley_grain"),
            amount: 1,
        }),
    );
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::session([first_job, second_job]),
        vec![
            ActivityPrimitive::instant(PickUpFromInventory {
                source: storage,
                resource: test_id("barley_grain"),
                amount: 2,
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field,
                target_cell: first_cell,
                step: FieldWorkStep::Sowing,
                completed_job: Some(first_job),
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field,
                target_cell: second_cell,
                step: FieldWorkStep::Sowing,
                completed_job: Some(second_job),
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            }),
        ],
    );
    world.entity_mut(citizen).insert((
        CurrentIntention::ExecuteSettlementJob(first_job),
        plan.clone(),
    ));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_plan_with_blocker(
        &mut commands,
        citizen,
        plan.owner(),
        Some(&plan),
        JobLifecycle::Blocked,
        Some(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        }),
        true,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    world
        .run_system_once(reopen_suspended_jobs_without_claimants)
        .expect("suspended untouched jobs should reopen");

    let first_job_ref = world.entity(first_job);
    assert_eq!(
        first_job_ref.get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        first_job_ref.get::<JobBlockedBy>(),
        Some(&JobBlockedBy(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        }))
    );
    let second_job_ref = world.entity(second_job);
    assert_eq!(
        second_job_ref.get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(second_job_ref.get::<ClaimedByWorker>().is_none());
}

#[test]
fn harvest_deposit_failure_keeps_completed_jobs_completed_and_marks_carry_recovery() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let citizen = world
        .spawn((
            Citizen,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("barley_sheaf"), 8);
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let first_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let second_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let field = world.spawn_empty().id();
    let storage = world.spawn_empty().id();
    let plan = build_progressed_plan(
        ActivityPlanOwner::session([first_job, second_job]),
        vec![
            ActivityPrimitive::instant(ApplyFieldWork {
                field,
                target_cell: GridPosition::new(1, 1),
                step: FieldWorkStep::Harvesting,
                completed_job: Some(first_job),
                seed: None,
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 4,
                }),
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field,
                target_cell: GridPosition::new(2, 1),
                step: FieldWorkStep::Harvesting,
                completed_job: Some(second_job),
                seed: None,
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 4,
                }),
            }),
            ActivityPrimitive::instant(DepositToPublicStorage {
                destination: storage,
                resource: test_id("barley_sheaf"),
                amount: 8,
            }),
        ],
        &[first_job, second_job],
        2,
    );
    world.entity_mut(citizen).insert((
        CurrentIntention::ExecuteSettlementJob(first_job),
        plan.clone(),
    ));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_current_activity_plan(
        &mut commands,
        citizen,
        &plan,
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    assert_eq!(
        world.entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert_eq!(
        world.entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref
            .get::<Inventory>()
            .expect("harvest output should stay carried for recovery")
            .amount(test_id("barley_sheaf")),
        8
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
}

#[test]
fn worker_death_releases_session_reservations_and_suspends_remaining_jobs() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);

    let mut needs = Needs::default();
    needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
    let citizen = world
        .spawn((
            LivingAgent,
            Citizen,
            LifeState::Alive,
            Health {
                current: 0.0,
                max: 100.0,
            },
            needs,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("barley_grain"), 2);
                inventory
            },
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let completed_job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let remaining_job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let target = world.spawn_empty().id();
    let reservation = world
        .spawn((
            ResourceReservation,
            ReservationState::Active,
            HeldByReservationOwner(citizen),
            ReservesTarget(target),
            Reservation {
                resource: test_id("barley_grain"),
                amount: 2,
                kind: ReservationKind::Source,
                purpose: crate::gameplay::economy::test_reservation_purpose(
                    "public_storage_source",
                ),
            },
        ))
        .id();
    let plan = build_progressed_plan(
        ActivityPlanOwner::session([completed_job, remaining_job]),
        vec![ActivityPrimitive::instant(ApplyFieldWork {
            field: Entity::PLACEHOLDER,
            target_cell: GridPosition::new(1, 1),
            step: FieldWorkStep::Sowing,
            completed_job: Some(completed_job),
            seed: Some(FieldWorkSeed {
                resource: test_id("barley_grain"),
                amount: 1,
            }),
            output: None,
        })],
        &[completed_job],
        0,
    )
    .with_reservations(vec![reservation]);
    world
        .entity_mut(citizen)
        .insert((CurrentIntention::ExecuteSettlementJob(completed_job), plan));

    world
        .run_system_once(mark_dead_living_agents)
        .expect("death marking should run");
    world
        .run_system_once(recover_jobs_from_unavailable_workers)
        .expect("job recovery should run");
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(citizen_ref.get::<LifeState>(), Some(&LifeState::Dead));
    assert!(
        world
            .get::<ReservationState>(reservation)
            .is_none_or(|state| !state.is_active())
    );
    assert_eq!(
        world.entity(remaining_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Suspended)
    );
    assert_eq!(
        world.entity(completed_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn abandon_need_plan_during_chewing_keeps_barley_recoverable() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let citizen = world
        .spawn((
            Citizen,
            CurrentIntention::SatisfyNeed(need_ids::HUNGER),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::HUNGER),
                vec![ActivityPrimitive::timed(ConsumeCarriedResourceWork {
                    resource: test_id("barley_sheaf"),
                    amount: 1,
                    duration: chew_duration(3),
                })],
            ),
            active_chew_primitive(3),
            Needs::default().with_current(need_ids::HUNGER, 50.0),
            barley_inventory(1),
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_plan(
        &mut commands,
        citizen,
        ActivityPlanOwner::Need(need_ids::HUNGER),
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
    assert_eq!(
        citizen_ref
            .get::<Inventory>()
            .expect("carried barley should remain recoverable")
            .amount(test_id("barley_sheaf")),
        1
    );
    assert_eq!(
        citizen_ref
            .get::<Needs>()
            .expect("needs should still be present")
            .get(need_ids::HUNGER)
            .current,
        50.0
    );
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());
}

#[test]
fn replacing_active_rest_intention_preserves_partial_relief_and_clears_rest_state() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let building = world.spawn_empty().id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentIntention::SatisfyNeed(need_ids::REST),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::REST),
                vec![ActivityPrimitive::timed(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 0.0,
                    recovery_per_hour: 12.0,
                    duration: crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        4,
                        &crate::gameplay::world::GameTimeConfig::default(),
                    ),
                })],
            ),
            ActiveTimedPrimitive {
                activity: Box::new(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 0.0,
                    recovery_per_hour: 12.0,
                    duration: crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        4,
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
            Needs::default().with_current(need_ids::REST, 35.0),
            InsideBuilding(building),
            MoveToTarget::default(),
        ))
        .id();

    world.entity_mut(citizen).insert(CurrentIntention::Roam);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref
            .get::<Needs>()
            .expect("needs should remain present")
            .get(need_ids::REST)
            .current,
        35.0
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Roam)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
    assert!(!citizen_ref.contains::<MoveToTarget>());
    assert!(!citizen_ref.contains::<InsideBuilding>());
}

#[test]
fn death_during_chewing_preserves_single_carried_barley_stack() {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    enable_strict_ecs_error_handler(&mut app);
    app.add_plugins(crate::gameplay::economy::EconomyRuntimeRequestsPlugin);
    app.add_observer(on_replace_current_intention)
        .add_systems(Update, mark_dead_living_agents);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(15), "ChewingDeath"))
        .id();

    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            Citizen,
            BelongsToSettlement(settlement),
            Health {
                current: 0.0,
                max: 100.0,
            },
            Needs::default().with_current(need_ids::HUNGER, 50.0),
            CurrentIntention::SatisfyNeed(need_ids::HUNGER),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::HUNGER),
                vec![ActivityPrimitive::timed(ConsumeCarriedResourceWork {
                    resource: test_id("barley_sheaf"),
                    amount: 1,
                    duration: chew_duration(4),
                })],
            ),
            active_chew_primitive(4),
            barley_inventory(1),
            StorageAccess::InTransit,
            SuppressPublicStorageHaulJobs,
        ))
        .id();

    run_update_step(&mut app);
    app.world_mut().run_schedule(FixedUpdate);

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(citizen_ref.get::<LifeState>(), Some(&LifeState::Dead));
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
    assert_eq!(
        citizen_ref
            .get::<Inventory>()
            .expect("death should not delete carried barley")
            .amount(test_id("barley_sheaf")),
        1
    );
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!citizen_ref.contains::<SuppressPublicStorageHaulJobs>());
}

#[test]
fn abandon_plan_keeps_terminal_job_lifecycle_unchanged() {
    let mut world = World::new();
    world.add_observer(on_replace_current_intention);
    let job = world.spawn((SettlementJob, JobLifecycle::Completed)).id();
    let citizen = world
        .spawn((
            Citizen,
            CurrentIntention::ExecuteSettlementJob(job),
            CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]),
            Inventory::default(),
        ))
        .id();
    world.entity_mut(job).insert(ClaimedByWorker(citizen));

    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (mut commands, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    abandon_plan(
        &mut commands,
        citizen,
        ActivityPlanOwner::Job(job),
        JobLifecycle::Blocked,
        &inventories,
        &job_lifecycles,
        &claimed_jobs,
    );
    system_state.apply(&mut world);

    let job_ref = world.entity(job);
    assert_eq!(
        job_ref.get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert!(!job_ref.contains::<ClaimedByWorker>());
}

#[test]
fn recovery_ejects_agent_from_destroyed_building() {
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::world::{GridPosition, WorldMap};

    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());

    let navigation = NavigationGridBuilder::new(UVec2::new(10, 10), 1).build();
    world.spawn((WorldMap, navigation));

    let building_position = GridPosition::new(5, 5);
    let building = world
        .spawn((
            crate::gameplay::construction::prelude::Building::from(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            ),
            building_position,
            Health {
                current: 0.0,
                max: 100.0,
            },
        ))
        .id();

    let citizen = world
        .spawn((
            LivingAgent,
            Citizen,
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
            InsideBuilding(building),
        ))
        .id();

    let mut system_state = SystemState::<(
        Commands,
        Query<(Entity, &InsideBuilding, Option<&CurrentActivityPlan>)>,
        Query<&Health>,
        SpatialQueries,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(&mut world);
    let (commands, agents, building_healths, spatial, inventories, job_lifecycles, claimed_jobs) =
        system_state.get_mut(&mut world);
    recover_agents_in_invalid_buildings(
        commands,
        agents,
        building_healths,
        spatial,
        inventories,
        job_lifecycles,
        claimed_jobs,
    );
    system_state.apply(&mut world);
    apply_pending_carry_state_request(&mut world, citizen);

    let citizen_ref = world.entity(citizen);
    assert!(!citizen_ref.contains::<InsideBuilding>());
    assert!(citizen_ref.contains::<GridPosition>());
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn recovery_ejects_agent_from_despawned_building() {
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::world::{GridPosition, WorldMap};

    let mut world = World::new();
    let navigation = NavigationGridBuilder::new(UVec2::new(10, 10), 1).build();
    world.spawn((WorldMap, navigation));

    let building_position = GridPosition::new(5, 5);
    let building = world
        .spawn((
            crate::gameplay::construction::prelude::Building::from(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            ),
            building_position,
        ))
        .id();

    let citizen = world
        .spawn((
            LivingAgent,
            Citizen,
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
            InsideBuilding(building),
        ))
        .id();

    world.despawn(building);

    let citizen_ref = world.entity(citizen);
    assert!(!citizen_ref.contains::<InsideBuilding>());
}

#[test]
fn unavailable_worker_job_recovery_does_not_mutate_dead_worker_carry_state() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(13), "Recovery"))
        .id();
    let citizen = world
        .spawn((
            Citizen,
            BelongsToSettlement(settlement),
            LifeState::Dead,
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    let mut system_state = SystemState::<(
        Commands,
        Query<&LifeState, With<Citizen>>,
        Query<(Entity, &ClaimedByWorker, &JobLifecycle), With<SettlementJob>>,
    )>::new(&mut world);
    let (commands, workers, jobs) = system_state.get_mut(&mut world);
    recover_jobs_from_unavailable_workers(None, commands, workers, jobs);
    system_state.apply(&mut world);

    let citizen_ref = world.entity(citizen);
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(
        citizen_ref.contains::<SuppressPublicStorageHaulJobs>(),
        "job recovery should not take over dead-worker carry cleanup"
    );
    assert!(
        !citizen_ref.contains::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>(),
        "job recovery should leave carry state changes to the death path"
    );

    let job_ref = world.entity(job);
    assert_eq!(
        job_ref.get::<JobLifecycle>(),
        Some(&JobLifecycle::Suspended)
    );
    assert!(!job_ref.contains::<ClaimedByWorker>());
}

#[test]
fn plan_abandonment_blocks_carry_recovery_jobs_with_blockers_and_reopens_them_on_storage_change() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            crate::gameplay::jobs::JobsPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            CraftingPlugin,
            AiPlugin,
        ))
        .configure_app(|app| {
            crate::gameplay::testing::runtime::install_spatial_index_test_runtime(app);
            app.add_plugins((
                crate::gameplay::world::wildlife::WildlifeLifecyclePlugin,
                crate::gameplay::world::runtime::WorldRuntimePlugin,
            ));
        })
        .with_navigation(navigation)
        .build();
    enable_strict_ecs_error_handler(&mut app);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(14),
            "RecoveryWakeups",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Carrier", settlement),
            GridPosition::new(0, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
        ))
        .id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Return sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();
    app.world_mut().entity_mut(citizen).insert((
        CurrentIntention::ExecuteSettlementJob(job),
        CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]),
    ));

    run_update_step(&mut app);
    let mut system_state = SystemState::<(
        Commands,
        Query<&Inventory, With<Citizen>>,
        Query<&JobLifecycle, With<SettlementJob>>,
        Query<&ClaimedByWorker, With<SettlementJob>>,
    )>::new(app.world_mut());
    {
        let (mut commands, inventories, job_lifecycles, claimed_jobs) =
            system_state.get_mut(app.world_mut());
        abandon_plan_with_blocker(
            &mut commands,
            citizen,
            ActivityPlanOwner::Job(job),
            None,
            JobLifecycle::Blocked,
            Some(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }),
            true,
            &inventories,
            &job_lifecycles,
            &claimed_jobs,
        );
    }
    system_state.apply(app.world_mut());
    apply_pending_carry_state_request(app.world_mut(), citizen);

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());

    let job_ref = app.world().entity(job);
    assert_eq!(job_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Blocked));
    assert!(!job_ref.contains::<ClaimedByWorker>());
    assert_eq!(
        job_ref.get::<JobBlockedBy>(),
        Some(&JobBlockedBy(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        }))
    );
    assert_eq!(
        job_ref.get::<JobBlockerWakeups>(),
        Some(&JobBlockerWakeups::for_blocker(
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        ))
    );

    app.world_mut().spawn((
        Name::new("New Storage"),
        BelongsToSettlement(settlement),
        GridPosition::new(4, 1),
        Inventory::default(),
        StorageAccess::Public,
        PublicStorageCapacity(10),
    ));

    run_update_step(&mut app);
    app.world_mut().run_schedule(FixedUpdate);

    let reopened = app.world().entity(job);
    assert_eq!(reopened.get::<JobLifecycle>(), Some(&JobLifecycle::Open));
    assert!(!reopened.contains::<JobBlockedBy>());
    assert!(!reopened.contains::<JobBlockerWakeups>());
}
