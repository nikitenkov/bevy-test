#[cfg(test)]
use super::lifecycle::{
    AiReservationRuntimeSet, process_worker_reservation_release_runtime_requests,
};
use super::*;
use crate::gameplay::ai::{
    ActivityFailureReason, ActivityPlanOwner, AiFixedSet, CurrentActivityPlan, LifeState,
};
use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::gameplay::construction::components::{PublicStorageCapacity, WorkstationCapacity};
use crate::gameplay::construction::prelude::ConstructionTarget;
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
    WorkstationWorkbenchState,
};
use crate::gameplay::construction::{
    install_workstation_buffer_entities, install_workstation_storage_entities,
    test_construction_catalog, workstation_buffer_entities,
};
use crate::gameplay::economy::{
    HeldByReservationOwner, HeldReservations, Inventory, Reservation, ReservationKind,
    ReservationPurposeId, ReservationState, ReservesTarget, ResourceNodeStock, ResourceReservation,
    StorageAccess, TargetedByReservations,
};
use crate::gameplay::settlement::{
    BelongsToSettlement, Citizen, ConstructionSiteBundle, ResourceId, SettlementBundle,
    SettlementId,
};
use crate::gameplay::testing::performance::PerformanceCollector;
use crate::gameplay::world::{CarcassDrop, GridPosition, Wildlife, WildlifeSpeciesId};
use crate::gameplay::{GameplaySimulationSet, configure_gameplay_schedule};
use crate::prelude::*;

fn ensure_reservation_validation_rules(world: &mut World) {
    if !world.contains_resource::<ReservationValidationRuleRegistry>() {
        world.insert_resource(ReservationValidationRuleRegistry::vanilla());
    }
}

fn setup_storage_case(capacity: u32) -> (World, Entity, Entity, Entity) {
    let mut world = World::new();
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
    ensure_reservation_validation_rules(&mut world);
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
        .id();
    let owner = world
        .spawn((Name::new("Owner"), Citizen, BelongsToSettlement(settlement)))
        .id();
    let storage = world
        .spawn((
            Name::new("Storage"),
            BelongsToSettlement(settlement),
            StorageAccess::Public,
            Inventory::default(),
            PublicStorageCapacity(capacity),
        ))
        .id();

    (world, settlement, owner, storage)
}

fn setup_storage_selection_case(capacity: u32) -> (World, Entity, Entity, Entity, Entity) {
    let (mut world, settlement, owner, near_storage) = setup_storage_case(capacity);
    world
        .entity_mut(near_storage)
        .insert(GridPosition::new(1, 0));
    let far_storage = world
        .spawn((
            Name::new("Far Storage"),
            BelongsToSettlement(settlement),
            StorageAccess::Public,
            Inventory::default(),
            PublicStorageCapacity(capacity),
            GridPosition::new(6, 0),
        ))
        .id();

    (world, settlement, owner, near_storage, far_storage)
}

fn setup_reservation_target_case() -> (World, Entity, Entity, Entity) {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
        .id();
    let owner = world
        .spawn((Name::new("Owner"), Citizen, BelongsToSettlement(settlement)))
        .id();
    let target = world
        .spawn((Name::new("Target"), BelongsToSettlement(settlement)))
        .id();

    (world, settlement, owner, target)
}

fn setup_construction_case() -> (World, Entity, Entity, Entity) {
    let mut world = World::new();
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
    world.insert_resource(
        crate::gameplay::construction::runtime::BuildingCapabilityRegistry::with_builtin_handlers(),
    );
    crate::gameplay::construction::runtime::register_site_materialization_observer_for_test(
        &mut world,
    );

    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let owner = world
        .spawn((
            Name::new("Builder"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let site = world
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(
                crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            ),
            Inventory::default(),
        ))
        .id();

    world.flush();
    (world, settlement, owner, site)
}

fn setup_workstation_case(
    input_capacity: u32,
    output_capacity: u32,
) -> (World, Entity, Entity, Entity) {
    let mut world = World::new();
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
    ensure_reservation_validation_rules(&mut world);
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
        .id();
    let owner = world
        .spawn((
            Name::new("Crafter"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let workstation = world
        .spawn((
            Name::new("Workstation"),
            BelongsToSettlement(settlement),
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: input_capacity,
                output_buffer_capacity: output_capacity,
            },
        ))
        .id();
    install_workstation_buffer_entities(
        &mut world,
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
    );

    (world, settlement, owner, workstation)
}

fn setup_assigned_workbench_case(
    input_capacity: u32,
    output_capacity: u32,
    lifecycle: WorkstationWorkbenchLifecycle,
    inventory_entries: &[(ResourceId, u32)],
) -> (World, Entity, Entity, Entity, Entity) {
    let (mut world, settlement, owner, workstation) =
        setup_workstation_case(input_capacity, output_capacity);
    world
        .get_mut::<WorkstationCapacity>(workstation)
        .unwrap()
        .workbench_slots = 1;
    let mut inventory = Inventory::default();
    for (resource, amount) in inventory_entries {
        inventory.add_stable(*resource, *amount);
    }
    let state = WorkstationWorkbenchState {
        lifecycle,
        assignment: Some(WorkstationWorkbenchAssignment {
            recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
        }),
        inventory,
        unattended_process: None,
    };
    setup_workbench_state_case(world, settlement, owner, workstation, state)
}

fn setup_workbench_state_case(
    mut world: World,
    settlement: Entity,
    owner: Entity,
    workstation: Entity,
    state: WorkstationWorkbenchState,
) -> (World, Entity, Entity, Entity, Entity) {
    let (_, workbenches) = install_workstation_storage_entities(
        &mut world,
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
        vec![state],
    );
    let workbench = workbenches.as_slice()[0];
    (world, settlement, owner, workstation, workbench)
}

fn setup_workstation_query_case(
    input_capacity: u32,
    output_capacity: u32,
) -> (World, Entity, Entity, Entity) {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
        .id();
    let owner = world
        .spawn((
            Name::new("Crafter"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let workstation = world
        .spawn((
            Name::new("Workstation"),
            BelongsToSettlement(settlement),
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: input_capacity,
                output_buffer_capacity: output_capacity,
            },
        ))
        .id();
    install_workstation_buffer_entities(
        &mut world,
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
    );

    (world, settlement, owner, workstation)
}

fn workstation_station_stock_inventory_mut(
    world: &mut World,
    workstation: Entity,
) -> Mut<'_, Inventory> {
    let input = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .input();
    world.get_mut::<Inventory>(input).unwrap()
}

fn workstation_output_inventory_mut(world: &mut World, workstation: Entity) -> Mut<'_, Inventory> {
    let output = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .output();
    world.get_mut::<Inventory>(output).unwrap()
}

#[derive(Clone, Copy)]
struct ReservationSpawnSpec {
    resource: ResourceId,
    amount: u32,
    kind: ReservationKind,
    purpose: ReservationPurposeId,
}

fn spawn_reservation(
    world: &mut World,
    settlement: Entity,
    owner: Entity,
    target: Entity,
    spec: ReservationSpawnSpec,
) {
    if spec.amount == 0 {
        return;
    }

    world.spawn((
        Name::new(format!("{:?} {:?}", spec.purpose, spec.resource)),
        ResourceReservation,
        ReservationState::Active,
        BelongsToSettlement(settlement),
        HeldByReservationOwner(owner),
        ReservesTarget(target),
        Reservation {
            resource: spec.resource,
            amount: spec.amount,
            kind: spec.kind,
            purpose: spec.purpose,
        },
    ));
}

fn purpose(key: &str) -> ReservationPurposeId {
    test_reservation_purpose(key)
}

fn reservation_request(
    target: Entity,
    resource: ResourceId,
    amount: u32,
    kind: ReservationKind,
    purpose_key: &str,
) -> ReservationRequest {
    ReservationRequest {
        target,
        resource,
        amount,
        kind,
        purpose: purpose(purpose_key),
    }
}

fn reservation_entity_count(world: &mut World) -> usize {
    world
        .query_filtered::<&ReservationState, With<ResourceReservation>>()
        .iter(world)
        .filter(|state| state.is_active())
        .count()
}

fn reservation_released(world: &World, reservation: Entity) -> bool {
    !world.entities().contains(reservation)
        || world
            .get::<ReservationState>(reservation)
            .is_some_and(|state| !state.is_active())
}

fn reservation_active(world: &World, reservation: Entity) -> bool {
    world
        .get::<ReservationState>(reservation)
        .is_some_and(|state| state.is_active())
}

fn reservation_perf_counter(collector: &PerformanceCollector, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "AiReservations")
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn reservation_perf_timing_count(collector: &PerformanceCollector, timing: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "AiReservations")
        .and_then(|metric_group| metric_group.timings.get(timing).map(|timing| timing.count))
        .unwrap_or_default()
}

fn setup_reservation_release_runtime_case() -> (App, Entity, Entity, Entity) {
    let mut app = App::new();
    enable_strict_ecs_error_handler(&mut app);
    configure_gameplay_schedule(&mut app);
    app.add_message::<WorkerReservationReleaseRuntimeRequest>()
        .configure_sets(
            FixedUpdate,
            (
                AiFixedSet::Decide,
                AiFixedSet::Plan,
                AiFixedSet::Move,
                AiFixedSet::Recover,
            )
                .chain()
                .in_set(GameplaySimulationSet::Ai),
        )
        .configure_sets(
            FixedUpdate,
            AiReservationRuntimeSet::ReleaseRequests
                .after(AiFixedSet::Plan)
                .before(AiFixedSet::Move)
                .in_set(GameplaySimulationSet::Ai),
        )
        .add_systems(
            FixedUpdate,
            (
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
            )
                .chain()
                .in_set(AiReservationRuntimeSet::ReleaseRequests),
        );

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Hunters"))
        .id();
    let worker = app
        .world_mut()
        .spawn((
            Name::new("Hunter"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let target = app
        .world_mut()
        .spawn((Name::new("Prey"), BelongsToSettlement(settlement)))
        .id();

    (app, settlement, worker, target)
}

fn owner_holds(world: &World, owner: Entity, reservation: Entity) -> bool {
    world
        .get::<HeldReservations>(owner)
        .is_some_and(|held| held.contains(reservation))
}

fn target_tracks(world: &World, target: Entity, reservation: Entity) -> bool {
    world
        .get::<TargetedByReservations>(target)
        .is_some_and(|tracked| tracked.iter().any(|candidate| candidate == reservation))
}

mod materialization;
mod release_runtime;
mod sweeps;
