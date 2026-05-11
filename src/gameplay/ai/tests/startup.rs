use std::panic::{AssertUnwindSafe, catch_unwind};

use super::support::*;
use crate::gameplay::ai::{
    AiPlugin, CitizenNeedBehaviorRegistry, JobBehaviorRegistry, LivingAgent,
    ReservationValidationRuleRegistry,
};
use crate::gameplay::economy::{
    ReservationKind, ReservationPurposeDescriptor, ReservationPurposeId,
    ReservationPurposeRegistry, ReservationValidationRuleId,
};
use crate::prelude::{JobKind, need_ids};

fn ai_startup_test_app(configure: impl FnOnce(&mut App)) -> App {
    ScheduledAppBuilder::new()
        .configure_app(configure)
        .with_plugins((crate::gameplay::settlement::SettlementPlugin, AiPlugin))
        .build()
}

fn panic_message(result: std::thread::Result<()>) -> String {
    let payload = result.expect_err("expected the operation to panic");
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        return (*message).to_string();
    }
    panic!("panic payload should be a string");
}

#[test]
fn ai_plugin_initializes_validation_rules_for_every_authored_purpose() {
    let mut app = ai_startup_test_app(|_| {});

    app.update();

    let registry = app.world().resource::<ReservationValidationRuleRegistry>();
    for descriptor in ReservationPurposeRegistry::vanilla().all() {
        assert!(
            registry.contains(descriptor.validation_rule),
            "missing validation rule for reservation purpose `{}`",
            descriptor.key
        );
    }
}

#[test]
fn ai_plugin_preserves_a_preseeded_validation_rule_registry() {
    let custom_rule = ReservationValidationRuleId::from_authored_key("custom_test_rule");
    let mut app = ai_startup_test_app(|app| {
        let mut registry = ReservationValidationRuleRegistry::default();
        registry.register_inventory_rule("custom_test_rule", |_queries, _request| true);
        app.insert_resource(registry);
    });

    app.update();

    let registry = app.world().resource::<ReservationValidationRuleRegistry>();
    assert!(registry.contains(custom_rule));
    assert!(
        !registry.contains(ReservationValidationRuleId::from_authored_key(
            "harvest_source"
        )),
        "the plugin should not overwrite a caller-provided validation registry"
    );
}

#[test]
fn ai_plugin_reports_unknown_reservation_validation_rules_at_startup() {
    let mut app = ai_startup_test_app(|app| {
        app.insert_resource(
            ReservationPurposeRegistry::from_descriptors([ReservationPurposeDescriptor {
                id: ReservationPurposeId::from_authored_key("broken"),
                key: "broken".to_string(),
                trace_label: "Broken".to_string(),
                kind: ReservationKind::Source,
                validation_rule: ReservationValidationRuleId::from_authored_key("missing_rule"),
            }])
            .expect("test purpose registry should build"),
        );
    });

    let message = panic_message(catch_unwind(AssertUnwindSafe(|| {
        app.update();
    })));

    assert!(message.contains("reservation purpose `broken` references unknown validation rule"));
}

#[test]
fn ai_plugin_reports_living_agents_missing_profile_identity_at_startup() {
    let mut app = ai_startup_test_app(|app| {
        app.world_mut()
            .spawn((Name::new("Unwired agent"), LivingAgent));
    });

    let message = panic_message(catch_unwind(AssertUnwindSafe(|| {
        app.update();
    })));

    assert!(message.contains("AI profile identity validation failed"));
    assert!(message.contains("Unwired agent"));
    assert!(message.contains("missing AiProfileIdentity"));
}

#[test]
fn ai_plugin_reports_missing_job_behavior_registration_at_startup() {
    let mut app = ai_startup_test_app(|_| {});
    let harvest_behavior_key = JobKind::Harvest.behavior_key();
    {
        let mut registry = app.world_mut().resource_mut::<JobBehaviorRegistry>();
        registry.behaviors.remove(&JobKind::Harvest);
        registry.behavior_keys.remove(&harvest_behavior_key);
        registry.kind_behavior_keys.remove(&JobKind::Harvest);
    }

    let message = panic_message(catch_unwind(AssertUnwindSafe(|| {
        app.update();
    })));

    assert!(message.contains("AI behavior validation failed"));
    assert!(message.contains("job kind Harvest is missing AI behavior registration"));
}

#[test]
fn ai_plugin_reports_missing_citizen_need_behavior_at_startup() {
    let mut app = ai_startup_test_app(|_| {});
    app.world_mut()
        .resource_mut::<CitizenNeedBehaviorRegistry>()
        .behaviors
        .remove(&need_ids::HUNGER);

    let message = panic_message(catch_unwind(AssertUnwindSafe(|| {
        app.update();
    })));

    assert!(message.contains("AI behavior validation failed"));
    assert!(message.contains("citizen AI need behavior is missing for `hunger`"));
}
