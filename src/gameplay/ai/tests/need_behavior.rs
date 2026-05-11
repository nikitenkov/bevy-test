use super::support::*;
use crate::gameplay::ai::queries::{
    CitizenNeedBehaviorRegistry, FaunaNeedBehaviorRegistry, citizen_need_behavior,
    fauna_need_behavior,
};

fn test_registry() -> CitizenNeedBehaviorRegistry {
    let mut app = App::new();
    app.init_resource::<CitizenNeedBehaviorRegistry>();
    crate::gameplay::ai::planning::register_citizen_need_behaviors(&mut app);
    app.world_mut()
        .remove_resource::<CitizenNeedBehaviorRegistry>()
        .unwrap()
}

fn test_fauna_registry() -> FaunaNeedBehaviorRegistry {
    let mut app = App::new();
    app.init_resource::<FaunaNeedBehaviorRegistry>();
    crate::gameplay::ai::planning::register_fauna_need_behaviors(&mut app);
    app.world_mut()
        .remove_resource::<FaunaNeedBehaviorRegistry>()
        .unwrap()
}

fn vanilla_citizen_need_planners() -> [(NeedId, &'static str); 3] {
    [
        (need_ids::HUNGER, "HungerPlanner"),
        (need_ids::THIRST, "ThirstPlanner"),
        (need_ids::REST, "RestPlanner"),
    ]
}

fn vanilla_fauna_need_planners() -> [(NeedId, &'static str); 3] {
    [
        (need_ids::HUNGER, "FaunaHungerPlanner"),
        (need_ids::THIRST, "FaunaThirstPlanner"),
        (need_ids::REST, "FaunaRestPlanner"),
    ]
}

#[test]
fn register_citizen_need_behaviors_wires_vanilla_planners() {
    let registry = test_registry();

    assert_eq!(
        registry.behaviors.len(),
        vanilla_citizen_need_planners().len(),
        "register_citizen_need_behaviors should register each vanilla citizen need exactly once"
    );
    for (need, expected_planner) in vanilla_citizen_need_planners() {
        let spec = citizen_need_behavior(&registry, need)
            .unwrap_or_else(|| panic!("missing citizen need behavior for {need:?}"));
        assert_eq!(format!("{:?}", spec.planner), expected_planner);
    }
}

#[test]
fn missing_citizen_need_behavior_is_reported_as_absent() {
    let registry = test_registry();
    let unregistered_need = NeedId::from_authored_key("unregistered_need");

    assert!(citizen_need_behavior(&registry, unregistered_need).is_none());
}

#[test]
fn register_fauna_need_behaviors_wires_vanilla_planners() {
    let registry = test_fauna_registry();

    assert_eq!(
        registry.behaviors.len(),
        vanilla_fauna_need_planners().len(),
        "register_fauna_need_behaviors should register each vanilla fauna need exactly once"
    );
    for (need, expected_planner) in vanilla_fauna_need_planners() {
        let spec = fauna_need_behavior(&registry, need)
            .unwrap_or_else(|| panic!("missing fauna need behavior for {need:?}"));
        assert_eq!(format!("{:?}", spec.planner), expected_planner);
    }
}

#[test]
fn missing_fauna_need_behavior_is_reported_as_absent() {
    let registry = test_fauna_registry();
    let unregistered_need = NeedId::from_authored_key("unregistered_fauna_need");

    assert!(fauna_need_behavior(&registry, unregistered_need).is_none());
}
