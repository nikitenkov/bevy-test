use super::*;

#[test]
fn worker_reservation_release_runtime_request_releases_only_matching_reservations() {
    let (mut app, settlement, worker, target) = setup_reservation_release_runtime_case();
    let matching = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    let other_target = app
        .world_mut()
        .spawn((Name::new("Other Prey"), BelongsToSettlement(settlement)))
        .id();
    let unmatched_target = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(other_target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    let unmatched_resource = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(target),
            Reservation {
                resource: test_id("sticks"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    app.world_mut()
        .resource_mut::<Messages<WorkerReservationReleaseRuntimeRequest>>()
        .write(WorkerReservationReleaseRuntimeRequest::new(
            worker,
            ReservationKind::Source,
            target,
            &[purpose("hunt_target")],
            Some(test_id("raw_fish")),
        ));

    app.world_mut().run_schedule(FixedUpdate);

    assert!(reservation_released(app.world(), matching));
    assert!(reservation_active(app.world(), unmatched_target));
    assert!(reservation_active(app.world(), unmatched_resource));
}

#[derive(Resource, Default)]
struct MovePhaseReservationSnapshot {
    matching_still_present: bool,
}

#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
struct DeferredWorkerReservationReleaseTrigger {
    worker: Entity,
    target: Entity,
}

fn observe_deferred_worker_reservation_release(
    trigger: On<DeferredWorkerReservationReleaseTrigger>,
    mut commands: Commands,
    mut requests: MessageWriter<WorkerReservationReleaseRuntimeRequest>,
) {
    requests.write(WorkerReservationReleaseRuntimeRequest::new(
        trigger.worker,
        ReservationKind::Source,
        trigger.target,
        &[purpose("hunt_target")],
        Some(test_id("raw_fish")),
    ));
    commands.queue(|_: &mut World| {});
}

#[test]
fn worker_reservation_release_runtime_request_emitted_by_deferred_trigger_runs_before_move() {
    let (mut app, settlement, worker, target) = setup_reservation_release_runtime_case();
    let matching = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    app.insert_resource(MovePhaseReservationSnapshot::default());
    app.add_observer(observe_deferred_worker_reservation_release);
    app.add_systems(
        FixedUpdate,
        (move |mut commands: Commands, mut emitted: Local<bool>| {
            if *emitted {
                return;
            }
            commands.trigger(DeferredWorkerReservationReleaseTrigger { worker, target });
            *emitted = true;
        })
        .in_set(AiFixedSet::Plan),
    );
    app.add_systems(
        FixedUpdate,
        (move |reservations: Query<&ReservationState, With<ResourceReservation>>,
               mut snapshot: ResMut<MovePhaseReservationSnapshot>| {
            snapshot.matching_still_present = reservations
                .get(matching)
                .is_ok_and(|state| state.is_active());
        })
        .in_set(AiFixedSet::Move),
    );

    app.world_mut().run_schedule(FixedUpdate);

    assert!(
        !app.world()
            .resource::<MovePhaseReservationSnapshot>()
            .matching_still_present
    );
    assert!(reservation_released(app.world(), matching));
}

#[test]
fn worker_reservation_release_runtime_request_prunes_current_activity_plan_reservations() {
    let (mut app, settlement, worker, target) = setup_reservation_release_runtime_case();
    let matching = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    let other_target = app
        .world_mut()
        .spawn((Name::new("Other Prey"), BelongsToSettlement(settlement)))
        .id();
    let untouched = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(other_target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    app.world_mut().entity_mut(worker).insert(
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new())
            .with_reservations(vec![matching, untouched]),
    );
    app.world_mut()
        .resource_mut::<Messages<WorkerReservationReleaseRuntimeRequest>>()
        .write(WorkerReservationReleaseRuntimeRequest::new(
            worker,
            ReservationKind::Source,
            target,
            &[purpose("hunt_target")],
            Some(test_id("raw_fish")),
        ));

    app.world_mut().run_schedule(FixedUpdate);

    assert!(reservation_released(app.world(), matching));
    assert!(reservation_active(app.world(), untouched));
    assert_eq!(
        app.world()
            .entity(worker)
            .get::<CurrentActivityPlan>()
            .unwrap()
            .reservations(),
        &[untouched]
    );
}

#[test]
fn worker_reservation_release_runtime_request_releases_explicit_reservation_ids() {
    let (mut app, settlement, worker, target) = setup_reservation_release_runtime_case();
    let matching = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    let other_target = app
        .world_mut()
        .spawn((Name::new("Other Prey"), BelongsToSettlement(settlement)))
        .id();
    let untouched = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(other_target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    app.world_mut()
        .resource_mut::<Messages<WorkerReservationReleaseRuntimeRequest>>()
        .write(WorkerReservationReleaseRuntimeRequest::from_reservations(
            &[matching],
        ));

    app.world_mut().run_schedule(FixedUpdate);

    assert!(reservation_released(app.world(), matching));
    assert!(reservation_active(app.world(), untouched));
}

#[test]
fn worker_reservation_release_runtime_request_prunes_plan_for_explicit_reservation_ids() {
    let (mut app, settlement, worker, target) = setup_reservation_release_runtime_case();
    let matching = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    let other_target = app
        .world_mut()
        .spawn((Name::new("Other Prey"), BelongsToSettlement(settlement)))
        .id();
    let untouched = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(other_target),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("hunt_target"),
            },
        ))
        .id();
    app.world_mut().entity_mut(worker).insert(
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new())
            .with_reservations(vec![matching, untouched]),
    );
    app.world_mut()
        .resource_mut::<Messages<WorkerReservationReleaseRuntimeRequest>>()
        .write(WorkerReservationReleaseRuntimeRequest::from_reservations(
            &[matching],
        ));

    app.world_mut().run_schedule(FixedUpdate);

    assert!(reservation_released(app.world(), matching));
    assert!(reservation_active(app.world(), untouched));
    assert_eq!(
        app.world()
            .entity(worker)
            .get::<CurrentActivityPlan>()
            .unwrap()
            .reservations(),
        &[untouched]
    );
}
