// Keep the shared AI test vocabulary local to the AI test family.

use super::support::*;
use crate::prelude::GameTimeDuration;

#[test]
fn living_agent_requires_shared_simulation_components() {
    let mut world = World::new();
    let entity = world.spawn(LivingAgent).id();

    let entity_ref = world.entity(entity);

    assert!(entity_ref.contains::<Damageable>());
    assert_eq!(entity_ref.get::<LifeState>(), Some(&LifeState::Alive));
    assert_eq!(
        entity_ref.get::<LivingMaturityStage>(),
        Some(&LivingMaturityStage::Adult)
    );
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 100.0,
            max: 100.0,
        })
    );
    assert_eq!(entity_ref.get::<Needs>(), Some(&Needs::default()));
    assert_eq!(
        entity_ref.get::<MovementIntent>(),
        Some(&MovementIntent {
            destination: None,
            desired_speed: 0.0,
        })
    );
    assert_eq!(
        entity_ref.get::<PhysicalPosition>(),
        Some(&PhysicalPosition(Vec2::ZERO))
    );
    assert_eq!(
        entity_ref.get::<PreviousPhysicalPosition>(),
        Some(&PreviousPhysicalPosition(Vec2::ZERO))
    );
    assert_eq!(
        entity_ref.get::<NavigationLocomotion>(),
        Some(&NavigationLocomotion { speed: 2.5 })
    );
}

#[test]
fn fauna_agent_reuses_living_agent_foundation() {
    let mut world = World::new();
    let entity = world.spawn(FaunaAgent).id();

    let entity_ref = world.entity(entity);

    assert!(entity_ref.contains::<LivingAgent>());
    assert!(entity_ref.contains::<Damageable>());
    assert!(entity_ref.contains::<Health>());
    assert!(entity_ref.contains::<Needs>());
    assert!(entity_ref.contains::<MovementIntent>());
    assert_eq!(
        entity_ref.get::<LivingMaturityStage>(),
        Some(&LivingMaturityStage::Adult)
    );
}

#[test]
fn living_maturation_timer_uses_caller_provided_game_duration() {
    let timer = LivingMaturationTimer::new(GameTimeDuration::from_hours(72))
        .with_elapsed(GameTimeDuration::from_hours(12));

    assert_eq!(timer.required(), GameTimeDuration::from_hours(72));
    assert_eq!(timer.accumulated(), GameTimeDuration::from_hours(12));

    let mut world = World::new();
    let fauna = world.spawn((FaunaAgent, timer)).id();
    assert_eq!(world.get::<LivingMaturationTimer>(fauna), Some(&timer));
}

#[test]
fn default_need_catalog_descriptors_preserve_vanilla_stats() {
    let catalog = default_need_catalog();
    assert_eq!(
        catalog.definition(need_ids::HUNGER).unwrap().stats,
        NeedStats::new(100.0, 80.0, 0.375, 1.5)
    );
    assert_eq!(
        catalog.definition(need_ids::THIRST).unwrap().stats,
        NeedStats::new(100.0, 80.0, 0.125, 1.25)
    );
    assert_eq!(
        catalog.definition(need_ids::REST).unwrap().stats,
        NeedStats::new(100.0, 80.0, 0.1875, 0.75)
    );

    let needs = Needs::default();
    for need in [need_ids::HUNGER, need_ids::THIRST, need_ids::REST] {
        let definition = catalog.definition(need).unwrap();
        let state = needs.get(need);
        assert_eq!(state.max, definition.stats.max);
        assert_eq!(
            state.critical_threshold,
            definition.stats.critical_threshold
        );
    }

    for need in [need_ids::HUNGER, need_ids::THIRST, need_ids::REST] {
        assert_eq!(catalog.relief_amount(need), Some(70.0));
    }
    assert!(
        catalog
            .planning_metadata(need_ids::HUNGER)
            .unwrap()
            .refresh_dependencies
            .public_storage_summary
    );
    assert!(
        !catalog
            .planning_metadata(need_ids::THIRST)
            .unwrap()
            .refresh_dependencies
            .public_storage_summary
    );
    assert!(
        !catalog
            .planning_metadata(need_ids::REST)
            .unwrap()
            .refresh_dependencies
            .public_storage_summary
    );
}

#[test]
fn need_profile_descriptors_preserve_vanilla_citizen_and_fauna_stats() {
    let citizen = NeedProfiles::default().get(species_ids::CITIZEN).clone();
    assert_eq!(
        citizen.get(need_ids::HUNGER).unwrap(),
        PerNeedProfile::new(100.0, 80.0, 0.375, 1.5)
    );
    assert_eq!(
        citizen.get(need_ids::THIRST).unwrap(),
        PerNeedProfile::new(100.0, 80.0, 0.0, 0.0)
    );
    assert_eq!(
        citizen.get(need_ids::REST).unwrap(),
        PerNeedProfile::new(100.0, 80.0, 0.1875, 0.75)
    );

    let fauna_profile = NeedProfiles::default().get(species_ids::DEER).clone();
    assert_eq!(
        fauna_profile.get(need_ids::HUNGER).unwrap(),
        PerNeedProfile::new(100.0, 80.0, 0.375, 1.5)
    );
    assert_eq!(
        fauna_profile.get(need_ids::THIRST).unwrap(),
        PerNeedProfile::new(100.0, 80.0, 0.125, 1.25)
    );
    assert_eq!(
        fauna_profile.get(need_ids::REST).unwrap(),
        PerNeedProfile::new(100.0, 80.0, 0.1875, 0.75)
    );
}

#[test]
fn need_profile_allows_custom_critical_thresholds() {
    let low_threshold = 50.0;
    let high_threshold = 90.0;

    let mut needs = Needs::from_entries([
        (need_ids::HUNGER, NeedState::new(100.0, low_threshold)),
        (need_ids::THIRST, NeedState::new(100.0, high_threshold)),
        (need_ids::REST, NeedState::new(100.0, 80.0)),
    ]);

    needs.get_mut(need_ids::HUNGER).current = 60.0;
    needs.get_mut(need_ids::THIRST).current = 60.0;
    needs.get_mut(need_ids::REST).current = 60.0;

    assert!(
        needs.get(need_ids::HUNGER).is_critical(),
        "hunger at 60 should be critical with threshold 50"
    );
    assert!(
        !needs.get(need_ids::THIRST).is_critical(),
        "thirst at 60 should not be critical with threshold 90"
    );
    assert!(
        !needs.get(need_ids::REST).is_critical(),
        "rest at 60 should not be critical with threshold 80"
    );

    needs.get_mut(need_ids::REST).current = 85.0;
    assert!(
        needs.get(need_ids::REST).is_critical(),
        "rest at 85 should be critical with threshold 80"
    );

    let needs = Needs::from_entries([
        (need_ids::HUNGER, NeedState::new(100.0, 80.0)),
        (need_ids::THIRST, NeedState::new(100.0, 80.0)),
        (need_ids::REST, NeedState::new(100.0, 80.0)),
    ]);
    let policy = NeedControlPolicy::from_entries([
        (need_ids::HUNGER, NeedControlRule::SatisfyWhenCritical),
        (need_ids::THIRST, NeedControlRule::SatisfyWhenCritical),
        (need_ids::REST, NeedControlRule::SatisfyWhenCritical),
    ]);
    assert_eq!(
        policy.select_critical_need(&needs),
        None,
        "no need should be critical when all are below threshold"
    );

    let mut needs = needs;
    needs.get_mut(need_ids::HUNGER).current = 85.0;
    assert_eq!(
        policy.select_critical_need(&needs),
        Some(need_ids::HUNGER),
        "hunger should be most critical when at 85 with 80 threshold"
    );
}

#[test]
fn need_profiles_resource_provides_species_specific_values() {
    let mut profiles = NeedProfiles::default();
    register_default_need_profiles(&mut profiles, WildlifeSpeciesRegistry::shared());

    let citizen_profile = profiles.get(species_ids::CITIZEN);
    assert_eq!(
        citizen_profile
            .get(need_ids::HUNGER)
            .unwrap()
            .critical_threshold,
        80.0
    );
    assert_eq!(
        citizen_profile.get(need_ids::HUNGER).unwrap().gain_per_hour,
        0.375
    );

    let deer_profile = profiles.get(species_ids::DEER);
    assert_eq!(
        deer_profile
            .get(need_ids::HUNGER)
            .unwrap()
            .critical_threshold,
        80.0
    );

    let wild_pig_profile = profiles.get(species_ids::WILD_PIG);
    assert_eq!(
        wild_pig_profile
            .get(need_ids::HUNGER)
            .unwrap()
            .critical_threshold,
        80.0
    );

    let custom_identity = species_ids::DEER;
    assert_eq!(
        profiles.get(custom_identity),
        profiles.get(species_ids::DEER)
    );
}

#[test]
fn need_control_policy_selects_eligible_critical_need_by_priority() {
    let needs = Needs::from_entries([
        (need_ids::HUNGER, NeedState::new(100.0, 80.0)),
        (need_ids::THIRST, NeedState::new(100.0, 80.0)),
        (need_ids::REST, NeedState::new(100.0, 80.0)),
    ])
    .with_current(need_ids::HUNGER, 85.0)
    .with_current(need_ids::THIRST, 95.0)
    .with_current(need_ids::REST, 90.0);
    let policy = NeedControlPolicy::from_entries([
        (need_ids::HUNGER, NeedControlRule::SatisfyWhenCritical),
        (need_ids::THIRST, NeedControlRule::Ignore),
        (need_ids::REST, NeedControlRule::SatisfyWhenCritical),
    ]);

    assert_eq!(policy.priority(), NeedPriorityMode::HighestCurrentValue);
    assert_eq!(policy.select_critical_need(&needs), Some(need_ids::REST));
}

#[test]
fn default_need_control_policies_preserve_citizen_and_fauna_selection() {
    let mut policies = NeedControlPolicies::default();
    register_default_need_control_policies(&mut policies, WildlifeSpeciesRegistry::shared());

    let needs = Needs::from_entries([
        (need_ids::HUNGER, NeedState::new(100.0, 80.0)),
        (need_ids::THIRST, NeedState::new(100.0, 80.0)),
        (need_ids::REST, NeedState::new(100.0, 80.0)),
    ])
    .with_current(need_ids::HUNGER, 85.0)
    .with_current(need_ids::THIRST, 95.0)
    .with_current(need_ids::REST, 90.0);

    let citizen_policy = policies.get(species_ids::CITIZEN);
    assert_eq!(
        citizen_policy.rule_for(need_ids::THIRST),
        NeedControlRule::Ignore
    );
    assert_eq!(
        citizen_policy.select_critical_need(&needs),
        Some(need_ids::REST)
    );

    let deer_policy = policies.get(species_ids::DEER);
    assert_eq!(
        deer_policy.rule_for(need_ids::THIRST),
        NeedControlRule::SatisfyWhenCritical
    );
    assert_eq!(
        deer_policy.select_critical_need(&needs),
        Some(need_ids::THIRST)
    );
}

#[test]
fn citizen_bundle_assigns_citizen_ai_profile_identity() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Home"))
        .id();

    let citizen = world.spawn(CitizenBundle::new("Aster", settlement)).id();

    assert_eq!(
        world.entity(citizen).get::<AiProfileIdentity>(),
        Some(&AiProfileIdentity::citizen())
    );
}

#[test]
fn ai_profile_identity_preserves_wildlife_need_profile_mapping() {
    let species = WildlifeSpeciesId::from_authored_key("wild_pig");
    let identity = AiProfileIdentity::from_wildlife_species(species);

    assert_eq!(
        identity.need_profile(),
        SpeciesId::from_wildlife_species(species)
    );
}

#[test]
fn wildlife_species_sync_assigns_explicit_ai_profile_identity() {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((crate::gameplay::settlement::SettlementPlugin, AiPlugin))
        .build();
    let species = WildlifeSpeciesId::from_authored_key("wild_pig");
    let wildlife = app.world_mut().spawn((Wildlife, species)).id();

    app.update();

    assert_eq!(
        app.world().entity(wildlife).get::<AiProfileIdentity>(),
        Some(&AiProfileIdentity::from_wildlife_species(species))
    );
}
