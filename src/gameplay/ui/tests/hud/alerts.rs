use super::*;
use crate::gameplay::read_model::diagnostics::{
    BlockedJobReasonSummary, BlockedJobSummary, ReadyMealAccessBlocker,
    derive_settlement_alerts_with_catalog,
};

fn alert_test_food_diagnostics() -> FoodDiagnostics {
    FoodDiagnostics {
        season: Season::Spring,
        next_season: Season::Summer,
        formatted_date: "Day 3 of Spring, Year 1".to_string(),
        ready_target: 4,
        stable_target: 0,
        convertible_owned: 0,
        convertible_meal_value: 0,
        stable_meal_value_target: 0,
        fresh_owned: 0,
        fetchable_ready_owned: 0,
        total_ready_owned: 0,
        fresh_target: 4,
        preserved_owned: 0,
        fetchable_stable_ready_owned: 0,
        preserved_target: 0,
        emergency_owned: 0,
        practical_stable_convertible_owned: 0,
        practical_stable_convertible_meal_value: 0,
        ready_coverage_days_tenths: 0,
        survival_coverage_days_tenths: 0,
        recent_spoilage_loss: 0,
        winter_readiness: WinterReadiness::NotTracking,
        relying_on_fresh_in_winter: false,
        only_emergency_food_remaining: false,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: None,
    }
}

#[test]
fn settlement_alert_derivation_flags_only_current_problems() {
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 0,
            used_public_storage: 5,
            blocked_construction_sites: 1,
            idle_workers: 2,
            settlement_deaths: 1,
        },
        None,
        None,
    );

    assert_eq!(alerts.len(), 5);
    assert_eq!(alerts[0].kind, SettlementAlertKind::NoReadyFood);
    assert_eq!(alerts[1].kind, SettlementAlertKind::NoStorageCapacity);
    assert_eq!(alerts[2].kind, SettlementAlertKind::BlockedConstruction);
    assert_eq!(alerts[3].kind, SettlementAlertKind::IdleWorkers);
    assert_eq!(alerts[4].kind, SettlementAlertKind::SettlementDeaths);
}

#[test]
fn healthy_settlement_alert_derivation_is_empty() {
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 8,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        None,
        None,
    );

    assert!(alerts.is_empty());
}

#[test]
fn winter_reserve_alert_appears_when_preserved_food_is_low() {
    let food = FoodDiagnostics {
        season: Season::Autumn,
        next_season: Season::Winter,
        formatted_date: "Day 29 of Autumn, Year 1".to_string(),
        ready_target: 2,
        stable_target: 6,
        convertible_owned: 0,
        convertible_meal_value: 0,
        stable_meal_value_target: 0,
        fresh_owned: 2,
        fetchable_ready_owned: 2,
        total_ready_owned: 2,
        fresh_target: 2,
        preserved_owned: 1,
        fetchable_stable_ready_owned: 1,
        preserved_target: 6,
        emergency_owned: 0,
        practical_stable_convertible_owned: 0,
        practical_stable_convertible_meal_value: 0,
        ready_coverage_days_tenths: 15,
        survival_coverage_days_tenths: 15,
        recent_spoilage_loss: 0,
        winter_readiness: WinterReadiness::Low,
        relying_on_fresh_in_winter: false,
        only_emergency_food_remaining: false,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: None,
    };
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 8,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
    );

    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, SettlementAlertKind::WinterReserveLow);
}

#[test]
fn winter_reserve_alert_calls_out_emergency_only_food() {
    let food = FoodDiagnostics {
        season: Season::Winter,
        next_season: Season::Spring,
        formatted_date: "Day 10 of Winter, Year 1".to_string(),
        ready_target: 2,
        stable_target: 6,
        convertible_owned: 0,
        convertible_meal_value: 0,
        stable_meal_value_target: 0,
        fresh_owned: 0,
        fetchable_ready_owned: 0,
        total_ready_owned: 0,
        fresh_target: 2,
        preserved_owned: 0,
        fetchable_stable_ready_owned: 0,
        preserved_target: 6,
        emergency_owned: 6,
        practical_stable_convertible_owned: 0,
        practical_stable_convertible_meal_value: 0,
        ready_coverage_days_tenths: 0,
        survival_coverage_days_tenths: 30,
        recent_spoilage_loss: 0,
        winter_readiness: WinterReadiness::Low,
        relying_on_fresh_in_winter: false,
        only_emergency_food_remaining: true,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: None,
    };
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 6,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
    );

    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, SettlementAlertKind::WinterReserveLow);
    assert_eq!(
        alerts[0].message,
        "Winter stores low; only emergency food remains"
    );
}

#[test]
fn no_food_alert_calls_out_convertible_grain_needing_cooking() {
    let resource_catalog = test_resource_catalog();
    let food = FoodDiagnostics {
        convertible_owned: 6,
        convertible_meal_value: 6,
        emergency_owned: 6,
        practical_stable_convertible_owned: 6,
        practical_stable_convertible_meal_value: 6,
        survival_coverage_days_tenths: 12,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: Some(FoodBlocker::Conversion(FoodConversionBlocker {
            source_resource: test_id("barley_grain"),
            next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            kind: FoodConversionBlockerKind::MissingWorkstation,
        })),
        ..alert_test_food_diagnostics()
    };
    let alerts = derive_settlement_alerts_with_catalog(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
        Some(&resource_catalog),
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::NoReadyFood);
    assert_eq!(
        alerts[0].message,
        "No ready food; grain needs a food workstation"
    );
}

#[test]
fn no_food_alert_uses_no_food_prefix_when_no_meals_or_conversion_exist() {
    let food = FoodDiagnostics {
        blocker: Some(FoodBlocker::NoKnownFoodSources),
        ..alert_test_food_diagnostics()
    };
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::NoReadyFood);
    assert_eq!(alerts[0].message, "No food; no known food providers");
}

#[test]
fn no_food_alert_calls_out_stranded_output_as_no_fetchable_ready_food() {
    let food = FoodDiagnostics {
        total_ready_owned: 2,
        stranded_output_ready_owned: 2,
        blocker: Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: 2,
            pending_ready_to_unload_owned: 0,
            storage: None,
        })),
        ..alert_test_food_diagnostics()
    };
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::NoReadyFood);
    assert_eq!(
        alerts[0].message,
        "No fetchable ready food; haul ready meals from workstation output"
    );
}

#[test]
fn no_food_alert_calls_out_pending_ready_food_as_no_fetchable_ready_food() {
    let food = FoodDiagnostics {
        total_ready_owned: 2,
        pending_ready_to_unload_owned: 2,
        blocker: Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: 0,
            pending_ready_to_unload_owned: 2,
            storage: None,
        })),
        ..alert_test_food_diagnostics()
    };
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::NoReadyFood);
    assert_eq!(
        alerts[0].message,
        "No fetchable ready food; unload ready meals from workbenches"
    );
}

#[test]
fn no_food_alert_calls_out_storage_full_output_as_no_fetchable_ready_food() {
    let food = FoodDiagnostics {
        total_ready_owned: 2,
        stranded_output_ready_owned: 2,
        blocker: Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: 2,
            pending_ready_to_unload_owned: 0,
            storage: Some(StorageConstraint::PublicStorageFull),
        })),
        ..alert_test_food_diagnostics()
    };
    let alerts = derive_settlement_alerts_with_catalog(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
        None,
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::NoReadyFood);
    assert_eq!(
        alerts[0].message,
        "No fetchable ready food; storage full blocks ready meals in workstation output"
    );
}

#[test]
fn no_food_alert_calls_out_seed_reserve_protection() {
    let resource_catalog = test_resource_catalog();
    let food = FoodDiagnostics {
        season: Season::Spring,
        next_season: Season::Summer,
        formatted_date: "Day 3 of Spring, Year 1".to_string(),
        ready_target: 4,
        stable_target: 0,
        convertible_owned: 4,
        convertible_meal_value: 4,
        stable_meal_value_target: 0,
        fresh_owned: 0,
        fetchable_ready_owned: 0,
        total_ready_owned: 0,
        fresh_target: 4,
        preserved_owned: 0,
        fetchable_stable_ready_owned: 0,
        preserved_target: 0,
        emergency_owned: 4,
        practical_stable_convertible_owned: 4,
        practical_stable_convertible_meal_value: 4,
        ready_coverage_days_tenths: 0,
        survival_coverage_days_tenths: 8,
        recent_spoilage_loss: 0,
        winter_readiness: WinterReadiness::NotTracking,
        relying_on_fresh_in_winter: false,
        only_emergency_food_remaining: false,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: Some(FoodBlocker::Conversion(FoodConversionBlocker {
            source_resource: test_id("barley_grain"),
            next_recipe: None,
            kind: FoodConversionBlockerKind::ProtectedSeedStock,
        })),
    };
    let alerts = derive_settlement_alerts_with_catalog(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
        Some(&resource_catalog),
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::NoReadyFood);
    assert_eq!(alerts[0].message, "No ready food; seed reserve protected");
}

#[test]
fn winter_reserve_alert_calls_out_fresh_only_food_in_winter() {
    let food = FoodDiagnostics {
        season: Season::Winter,
        next_season: Season::Spring,
        formatted_date: "Day 10 of Winter, Year 1".to_string(),
        ready_target: 4,
        stable_target: 6,
        convertible_owned: 0,
        convertible_meal_value: 0,
        stable_meal_value_target: 0,
        fresh_owned: 4,
        fetchable_ready_owned: 4,
        total_ready_owned: 4,
        fresh_target: 4,
        preserved_owned: 0,
        fetchable_stable_ready_owned: 0,
        preserved_target: 6,
        emergency_owned: 0,
        practical_stable_convertible_owned: 0,
        practical_stable_convertible_meal_value: 0,
        ready_coverage_days_tenths: 10,
        survival_coverage_days_tenths: 10,
        recent_spoilage_loss: 0,
        winter_readiness: WinterReadiness::Low,
        relying_on_fresh_in_winter: true,
        only_emergency_food_remaining: false,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: None,
    };
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 4,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::WinterReserveLow);
    assert_eq!(alerts[0].message, "Winter stores low; living on fresh food");
}

#[test]
fn winter_reserve_alert_calls_out_blocked_stable_food_potential() {
    let resource_catalog = test_resource_catalog();
    let food = FoodDiagnostics {
        season: Season::Autumn,
        next_season: Season::Winter,
        formatted_date: "Day 28 of Autumn, Year 1".to_string(),
        ready_target: 4,
        stable_target: 6,
        convertible_owned: 6,
        convertible_meal_value: 6,
        stable_meal_value_target: 0,
        fresh_owned: 2,
        fetchable_ready_owned: 2,
        total_ready_owned: 2,
        fresh_target: 4,
        preserved_owned: 0,
        fetchable_stable_ready_owned: 0,
        preserved_target: 6,
        emergency_owned: 6,
        practical_stable_convertible_owned: 6,
        practical_stable_convertible_meal_value: 6,
        ready_coverage_days_tenths: 8,
        survival_coverage_days_tenths: 14,
        recent_spoilage_loss: 0,
        winter_readiness: WinterReadiness::Low,
        relying_on_fresh_in_winter: false,
        only_emergency_food_remaining: false,
        stranded_output_ready_owned: 0,
        pending_ready_to_unload_owned: 0,
        blocker: Some(FoodBlocker::Conversion(FoodConversionBlocker {
            source_resource: test_id("barley_grain"),
            next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            kind: FoodConversionBlockerKind::InactiveWorkstation,
        })),
    };
    let alerts = derive_settlement_alerts_with_catalog(
        SettlementAlertContext {
            fetchable_food: 2,
            storage_capacity: 80,
            used_public_storage: 12,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
        Some(&resource_catalog),
    );

    assert_eq!(alerts[0].kind, SettlementAlertKind::WinterReserveLow);
    assert_eq!(
        alerts[0].message,
        "Winter stores low; grain processing is blocked"
    );
}

#[test]
fn no_ready_food_alert_calls_out_storage_blocked_ready_meals() {
    let food = FoodDiagnostics {
        season: Season::Summer,
        next_season: Season::Autumn,
        formatted_date: "Day 10 of Summer, Year 1".to_string(),
        ready_target: 2,
        stable_target: 4,
        convertible_owned: 0,
        convertible_meal_value: 0,
        stable_meal_value_target: 0,
        fresh_owned: 0,
        fetchable_ready_owned: 0,
        total_ready_owned: 2,
        fresh_target: 2,
        preserved_owned: 0,
        fetchable_stable_ready_owned: 0,
        preserved_target: 4,
        emergency_owned: 0,
        practical_stable_convertible_owned: 0,
        practical_stable_convertible_meal_value: 0,
        ready_coverage_days_tenths: 0,
        survival_coverage_days_tenths: 0,
        recent_spoilage_loss: 0,
        winter_readiness: WinterReadiness::Low,
        relying_on_fresh_in_winter: false,
        only_emergency_food_remaining: false,
        stranded_output_ready_owned: 2,
        pending_ready_to_unload_owned: 0,
        blocker: Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: 2,
            pending_ready_to_unload_owned: 0,
            storage: Some(StorageConstraint::PublicStorageFull),
        })),
    };
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 0,
            storage_capacity: 10,
            used_public_storage: 10,
            blocked_construction_sites: 0,
            idle_workers: 0,
            settlement_deaths: 0,
        },
        Some(&food),
        None,
    );

    assert_eq!(
        alerts[0].message,
        "No fetchable ready food; storage full blocks ready meals in workstation output"
    );
}

#[test]
fn public_storage_state_classifies_missing_full_and_available_storage() {
    let mut missing_fixture = UiHudFixture::new();
    assert_eq!(
        missing_fixture.public_storage_state(),
        PublicStorageState::Missing
    );

    let mut full_fixture = UiHudFixture::new();
    let full_settlement = full_fixture.settlement();
    let mut full_inventory = crate::gameplay::economy::Inventory::default();
    add_inventory_resource(&mut full_inventory, test_id("sticks"), 3);
    full_fixture.world_mut().spawn((
        crate::gameplay::settlement::BelongsToSettlement(full_settlement),
        full_inventory,
        crate::gameplay::economy::StorageAccess::Public,
        crate::gameplay::construction::components::PublicStorageCapacity(3),
    ));
    assert_eq!(
        full_fixture.public_storage_state(),
        PublicStorageState::Full
    );

    let mut available_fixture = UiHudFixture::new();
    let available_settlement = available_fixture.settlement();
    let mut available_inventory = crate::gameplay::economy::Inventory::default();
    add_inventory_resource(&mut available_inventory, test_id("sticks"), 3);
    available_fixture.world_mut().spawn((
        crate::gameplay::settlement::BelongsToSettlement(available_settlement),
        available_inventory,
        crate::gameplay::economy::StorageAccess::Public,
        crate::gameplay::construction::components::PublicStorageCapacity(4),
    ));
    assert_eq!(
        available_fixture.public_storage_state(),
        PublicStorageState::Available
    );
}

#[test]
fn no_storage_capacity_alert_ignores_capacityless_public_stash_inventory_once_real_storage_exists()
{
    let mut fixture = UiHudFixture::new();
    let settlement = fixture.settlement();
    let mut stash_inventory = crate::gameplay::economy::Inventory::default();
    add_inventory_resource(&mut stash_inventory, test_id("sticks"), 3);
    fixture.public_stash_with_inventory(GridPosition::new(1, 1), stash_inventory);
    fixture.world_mut().spawn((
        crate::gameplay::settlement::BelongsToSettlement(settlement),
        crate::gameplay::economy::Inventory::default(),
        crate::gameplay::economy::StorageAccess::Public,
        crate::gameplay::construction::components::PublicStorageCapacity(4),
    ));

    let context = collect_alert_context(fixture.world_mut(), settlement);
    let alerts = derive_settlement_alerts(context, None, None);

    assert!(
        !alerts
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoStorageCapacity)
    );
}

#[test]
fn idle_worker_alert_mentions_the_top_blocker_reason_when_work_is_stalled() {
    let alerts = derive_settlement_alerts(
        SettlementAlertContext {
            fetchable_food: 8,
            storage_capacity: 20,
            used_public_storage: 2,
            blocked_construction_sites: 0,
            idle_workers: 2,
            settlement_deaths: 0,
        },
        None,
        Some(&BlockedJobSummary {
            total: 3,
            families: vec![],
            top_reasons: vec![BlockedJobReasonSummary {
                blocker: JobBlocker::MissingTool {
                    tool: test_id("stone_axe"),
                },
                label: "Missing Stone Axe".to_string(),
                count: 2,
            }],
        }),
    );

    assert!(alerts.iter().any(|alert| {
        alert.kind == SettlementAlertKind::IdleWorkers
            && alert.message == "2 idle workers; top blocker: Missing Stone Axe"
    }));
}

#[test]
fn food_diagnostics_expose_typed_blockers_before_formatting() {
    let mut storage_blocked_fixture = UiHudFixture::new();
    storage_blocked_fixture.with_navigation(UVec2::new(8, 8));
    storage_blocked_fixture.citizen("Aster", GridPosition::new(1, 1));
    assert_eq!(
        fixture_food_diagnostics(&mut storage_blocked_fixture)
            .unwrap()
            .blocker,
        Some(FoodBlocker::Storage(StorageConstraint::NoPublicStorage))
    );

    let mut regrowing_fixture = UiHudFixture::new();
    regrowing_fixture.with_navigation(UVec2::new(8, 8));
    regrowing_fixture.citizen("Aster", GridPosition::new(1, 1));
    regrowing_fixture.public_stash(GridPosition::new(1, 1));
    let node = regrowing_fixture.berry_bush(GridPosition::new(3, 3), 0);
    let regrowing_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        regrowing_fixture.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(node),
    )
    .expect("fixture berry bush should have a primary facet");
    regrowing_fixture
        .world_mut()
        .entity_mut(regrowing_facet)
        .insert(ResourceNodeRenewal::new(
            6,
            2,
            GameTimeDuration::from_hours(24),
        ));
    assert_eq!(
        fixture_food_diagnostics(&mut regrowing_fixture)
            .unwrap()
            .blocker,
        Some(FoodBlocker::Blocked(
            crate::gameplay::world::ResourceNodeBlocker::Regrowing,
        ))
    );

    let mut winter_fixture = UiHudFixture::new();
    winter_fixture
        .with_navigation(UVec2::new(8, 8))
        .season(Season::Winter, 40);
    winter_fixture.citizen("Aster", GridPosition::new(1, 1));
    winter_fixture.public_stash(GridPosition::new(1, 1));
    let winter_node = winter_fixture.berry_bush(GridPosition::new(3, 3), 0);
    let winter_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        winter_fixture.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(winter_node),
    )
    .expect("fixture berry bush should have a primary facet");
    winter_fixture
        .world_mut()
        .entity_mut(winter_facet)
        .insert(SeasonalNodeState::new(
            SeasonalNodeStatus::Dormant,
            Some(Season::Spring),
        ));
    assert_eq!(
        fixture_food_diagnostics(&mut winter_fixture)
            .unwrap()
            .blocker,
        Some(FoodBlocker::Blocked(
            crate::gameplay::world::ResourceNodeBlocker::OutOfSeason,
        ))
    );

    let mut protected_seed_fixture = UiHudFixture::new();
    protected_seed_fixture
        .with_navigation(UVec2::new(8, 8))
        .season(Season::Spring, 0);
    protected_seed_fixture.citizen("Aster", GridPosition::new(1, 1));
    protected_seed_fixture.public_stash(GridPosition::new(1, 1));
    protected_seed_fixture.stock(test_id("barley_grain"), 2, 2);
    let protected_seed_settlement = protected_seed_fixture.settlement();
    spawn_barley_field(
        protected_seed_fixture.world_mut(),
        protected_seed_settlement,
    );
    assert_eq!(
        fixture_food_diagnostics(&mut protected_seed_fixture)
            .unwrap()
            .blocker,
        Some(FoodBlocker::Conversion(FoodConversionBlocker {
            source_resource: test_id("barley_grain"),
            next_recipe: None,
            kind: FoodConversionBlockerKind::ProtectedSeedStock,
        }))
    );
}

#[test]
fn alert_context_counts_only_actual_construction_sites() {
    let mut world = World::new();
    let mut graph = OwnershipGraphBuilder::new(&mut world, SettlementId::new(1), "Player");
    let settlement = graph.settlement();
    graph.citizen("Citizen");
    graph.building();
    graph.stash();
    let site = graph.site();
    world.entity_mut(site).insert(ConstructionState::Planned);

    let context = collect_alert_context(&mut world, settlement);

    assert_eq!(context.blocked_construction_sites, 1);
}

#[test]
fn no_food_alert_context_counts_only_immediate_edible_public_stock() {
    // Direct-edible alerts should ignore convertible grain and emergency-only sheaves while still
    // recognizing ready meals such as porridge.
    let mut grain_fixture = UiHudFixture::new();
    grain_fixture.stable_raw_food_stock(test_id("barley_grain"), 6, 6);
    let grain_context = grain_fixture.alert_context();
    assert_eq!(grain_context.fetchable_food, 0);
    assert!(
        derive_settlement_alerts(grain_context, None, None)
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood)
    );

    let mut sheaf_fixture = UiHudFixture::new();
    sheaf_fixture.emergency_food_stock(test_id("barley_sheaf"), 6, 6);
    let sheaf_context = sheaf_fixture.alert_context();
    assert_eq!(sheaf_context.fetchable_food, 0);
    assert!(
        derive_settlement_alerts(sheaf_context, None, None)
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood)
    );

    let mut dried_fixture = UiHudFixture::new();
    dried_fixture.ready_food_stock(test_id("dried_fish"), 4, 4);
    let dried_context = dried_fixture.alert_context();
    assert_eq!(dried_context.fetchable_food, 4);
    assert!(
        !derive_settlement_alerts(dried_context, None, None)
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood)
    );

    let mut porridge_fixture = UiHudFixture::new();
    porridge_fixture.ready_food_stock(test_id("barley_porridge"), 4, 4);
    let porridge_context = porridge_fixture.alert_context();
    assert_eq!(porridge_context.fetchable_food, 4);
    assert!(
        !derive_settlement_alerts(porridge_context, None, None)
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood)
    );

    let mut mixed_fixture = UiHudFixture::new();
    mixed_fixture
        .stable_raw_food_stock(test_id("barley_grain"), 6, 6)
        .ready_food_stock(test_id("barley_porridge"), 4, 4);
    let mixed_context = mixed_fixture.alert_context();
    assert_eq!(mixed_context.fetchable_food, 4);
    assert!(
        !derive_settlement_alerts(mixed_context, None, None)
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood)
    );
}

fn spawn_barley_field(world: &mut World, settlement: Entity) {
    let footprint = crate::gameplay::farming::FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
    world.spawn((
        crate::gameplay::farming::CultivatedField,
        crate::gameplay::farming::FieldCrop(CropId::from_authored_key("barley")),
        footprint.clone(),
        crate::gameplay::farming::FieldCellStates::from_footprint(&footprint, Season::Spring),
        crate::gameplay::farming::FieldLifecycleStage::Prepared,
        crate::gameplay::farming::FieldSeasonalWorkState::new(Season::Spring),
        crate::gameplay::farming::FieldHarvestState::default(),
        crate::gameplay::settlement::BelongsToSettlement(settlement),
    ));
}
