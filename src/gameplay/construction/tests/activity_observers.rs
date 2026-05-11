use bevy::ecs::message::Messages;

use super::super::{BuildingPromoted, ConstructionPlugin, ConstructionStateChanged};
use super::test_fixtures::drain_messages;
use super::*;
use crate::gameplay::ai::ExecuteActivity;
use crate::gameplay::jobs::JobLifecycle;
use crate::gameplay::testing::harness::ScheduledAppBuilder;
use crate::gameplay::testing::runtime::{TestAppBuilder, run_fixed_steps, run_update_steps};

#[derive(Resource, Default, Debug, PartialEq, Eq)]
struct ObserverMessageTrace(Vec<&'static str>);

fn observer_runtime_app() -> App {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins(ConstructionPlugin)
        .build();
    app.add_message::<PlanAbandonment>()
        .init_resource::<ObserverMessageTrace>()
        .add_systems(
            FixedUpdate,
            record_state_transitions.after(GameplaySimulationSet::Construction),
        )
        .add_systems(
            FixedUpdate,
            record_promotions.after(record_state_transitions),
        );
    app
}

fn record_state_transitions(
    mut trace: ResMut<ObserverMessageTrace>,
    mut messages: MessageReader<ConstructionStateChanged>,
) {
    for message in messages.read() {
        trace.0.push(message.current.into());
    }
}

fn record_promotions(
    mut trace: ResMut<ObserverMessageTrace>,
    mut messages: MessageReader<BuildingPromoted>,
) {
    for _ in messages.read() {
        trace.0.push("promoted");
    }
}

fn drain_plan_abandonments(app: &mut App) -> Vec<PlanAbandonment> {
    app.world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .drain()
        .collect()
}

fn setup_worker_and_site(
    app: &mut App,
) -> (Entity, Entity, Entity, ConstructionMaterialRequirements) {
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Builder", settlement),
            Inventory::default(),
        ))
        .id();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(BuildingContentId::from("campfire")),
        ))
        .id();

    run_update_steps(app, 1);

    let requirements = app
        .world()
        .get::<ConstructionMaterialRequirements>(site)
        .cloned()
        .expect("construction site should materialize requirements");
    app.world_mut()
        .resource_mut::<ObserverMessageTrace>()
        .0
        .clear();
    let _ = drain_messages::<ConstructionStateChanged>(app);
    let _ = drain_messages::<BuildingPromoted>(app);
    let _ = drain_plan_abandonments(app);

    (settlement, worker, site, requirements)
}

fn deliver_all_materials(
    app: &mut App,
    worker: Entity,
    site: Entity,
    requirements: &ConstructionMaterialRequirements,
) {
    {
        let mut inventory = app
            .world_mut()
            .get_mut::<Inventory>(worker)
            .expect("worker should expose inventory");
        for cost in requirements.iter() {
            inventory.add_stable(cost.resource, cost.amount);
        }
    }

    for cost in requirements.iter() {
        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: DepositToConstruction {
                site,
                resource: cost.resource,
                amount: cost.amount,
            },
        });
    }

    run_fixed_steps(app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
}

#[test]
fn deposit_activity_observer_supplies_sites_through_real_execution_path() {
    let mut app = observer_runtime_app();
    let (_settlement, worker, site, requirements) = setup_worker_and_site(&mut app);

    deliver_all_materials(&mut app, worker, site, &requirements);

    assert!(drain_plan_abandonments(&mut app).is_empty());
    assert_eq!(
        app.world().resource::<ObserverMessageTrace>().0,
        vec!["supplied"]
    );

    let state_messages = drain_messages::<ConstructionStateChanged>(&mut app);
    assert_eq!(state_messages.len(), 1);
    assert_eq!(state_messages[0].entity, site);
    assert_eq!(state_messages[0].previous, ConstructionState::Planned);
    assert_eq!(state_messages[0].current, ConstructionState::Supplied);
    assert!(
        drain_messages::<BuildingPromoted>(&mut app).is_empty(),
        "supplying a site should not promote it"
    );

    let worker_inventory = app.world().get::<Inventory>(worker).unwrap();
    assert_eq!(worker_inventory.total_amount(), 0);
    let site_inventory = app.world().get::<Inventory>(site).unwrap();
    for cost in requirements.iter() {
        assert_eq!(site_inventory.amount(cost.resource), cost.amount);
    }
    assert_eq!(
        app.world().get::<ConstructionState>(site),
        Some(&ConstructionState::Supplied)
    );
}

#[test]
fn deposit_activity_observer_rejects_unneeded_material_without_mutating_site_state() {
    let mut app = observer_runtime_app();
    let (_settlement, worker, site, _requirements) = setup_worker_and_site(&mut app);
    app.world_mut()
        .get_mut::<Inventory>(worker)
        .expect("worker should expose inventory")
        .add_stable(wood_logs(), 5);

    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: DepositToConstruction {
            site,
            resource: wood_logs(),
            amount: 5,
        },
    });
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert_eq!(
        drain_plan_abandonments(&mut app),
        vec![PlanAbandonment {
            agent: worker,
            reason: ActivityFailureReason::InvalidDestination,
            lifecycle: JobLifecycle::Blocked,
        }]
    );
    assert!(
        app.world().resource::<ObserverMessageTrace>().0.is_empty(),
        "failed deposits should not emit construction lifecycle messages"
    );
    assert!(
        drain_messages::<ConstructionStateChanged>(&mut app).is_empty(),
        "failed deposits should not change site state"
    );
    assert!(
        drain_messages::<BuildingPromoted>(&mut app).is_empty(),
        "failed deposits should not promote the site"
    );
    assert_eq!(
        app.world()
            .get::<Inventory>(worker)
            .expect("worker should keep its inventory")
            .amount(wood_logs()),
        5
    );
    assert_eq!(
        app.world()
            .get::<Inventory>(site)
            .expect("site should keep its inventory")
            .amount(wood_logs()),
        0
    );
    assert_eq!(
        app.world().get::<ConstructionState>(site),
        Some(&ConstructionState::Planned)
    );
}

#[test]
fn work_activity_observer_rejects_unsupplied_sites_without_mutating_progress() {
    let mut app = observer_runtime_app();
    let (_settlement, worker, site, _requirements) = setup_worker_and_site(&mut app);
    let remaining_work_before = *app
        .world()
        .get::<RemainingConstructionWork>(site)
        .expect("site should expose remaining work");

    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: ApplyConstructionWork { site, amount: 5 },
    });
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert_eq!(
        drain_plan_abandonments(&mut app),
        vec![PlanAbandonment {
            agent: worker,
            reason: ActivityFailureReason::InvalidDestination,
            lifecycle: JobLifecycle::Blocked,
        }]
    );
    assert!(
        app.world().resource::<ObserverMessageTrace>().0.is_empty(),
        "failed work should not emit construction lifecycle messages"
    );
    assert!(
        drain_messages::<ConstructionStateChanged>(&mut app).is_empty(),
        "failed work should not change site state"
    );
    assert!(
        drain_messages::<BuildingPromoted>(&mut app).is_empty(),
        "failed work should not promote the site"
    );
    assert_eq!(
        app.world().get::<RemainingConstructionWork>(site),
        Some(&remaining_work_before)
    );
    assert_eq!(
        app.world().get::<ConstructionState>(site),
        Some(&ConstructionState::Planned)
    );
}

#[test]
fn work_activity_observer_emits_completed_then_promoted_only_once() {
    let mut app = observer_runtime_app();
    let (_settlement, worker, site, requirements) = setup_worker_and_site(&mut app);

    deliver_all_materials(&mut app, worker, site, &requirements);
    app.world_mut()
        .resource_mut::<ObserverMessageTrace>()
        .0
        .clear();
    let _ = drain_messages::<ConstructionStateChanged>(&mut app);
    let _ = drain_messages::<BuildingPromoted>(&mut app);

    let remaining_work = app
        .world()
        .get::<RemainingConstructionWork>(site)
        .copied()
        .expect("site should expose remaining work")
        .0;
    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: ApplyConstructionWork {
            site,
            amount: remaining_work,
        },
    });
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(drain_plan_abandonments(&mut app).is_empty());
    assert_eq!(
        app.world().resource::<ObserverMessageTrace>().0,
        vec!["completed", "promoted"]
    );

    let state_messages = drain_messages::<ConstructionStateChanged>(&mut app);
    assert_eq!(state_messages.len(), 1);
    assert_eq!(state_messages[0].entity, site);
    assert_eq!(state_messages[0].previous, ConstructionState::Supplied);
    assert_eq!(state_messages[0].current, ConstructionState::Completed);

    let promoted_messages = drain_messages::<BuildingPromoted>(&mut app);
    assert_eq!(promoted_messages.len(), 1);
    assert_eq!(promoted_messages[0].entity, site);
    assert_eq!(
        promoted_messages[0].building,
        BuildingContentId::from("campfire")
    );

    app.world_mut()
        .resource_mut::<ObserverMessageTrace>()
        .0
        .clear();
    run_fixed_steps(&mut app, 2, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(
        app.world().resource::<ObserverMessageTrace>().0.is_empty(),
        "completed sites should not re-emit lifecycle traces on later updates"
    );
    assert!(
        drain_messages::<ConstructionStateChanged>(&mut app).is_empty(),
        "completed sites should not re-emit transition messages"
    );
    assert!(
        drain_messages::<BuildingPromoted>(&mut app).is_empty(),
        "completed sites should not re-emit promotion messages"
    );
}
