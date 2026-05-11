use strum::IntoEnumIterator;

use super::super::*;
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, WorkstationWorkbenchLifecycle, WorkstationWorkbenchSnapshot,
};
use crate::prelude::*;

fn food_preparation_unlocks() -> SettlementUnlockState {
    let mut unlocks = SettlementUnlockState::default();
    assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION,));
    unlocks
}

fn grain_preparation_unlocks() -> SettlementUnlockState {
    let mut unlocks = food_preparation_unlocks();
    assert!(apply_unlock(&mut unlocks, GRAIN_PREPARATION,));
    unlocks
}

fn inventory_with(entries: &[(ResourceId, u32)]) -> Inventory {
    let mut inventory = Inventory::default();
    for (resource, amount) in entries {
        inventory.add_stable(*resource, *amount);
    }
    inventory
}

fn workstation_food_snapshot(
    output_entries: &[(ResourceId, u32)],
    ready_to_unload_entries: &[(u8, &[(ResourceId, u32)])],
) -> FoodAvailabilityWorkstationSnapshot {
    FoodAvailabilityWorkstationSnapshot {
        buffers: WorkstationBuffers::new(Inventory::default(), inventory_with(output_entries)),
        reserved_output: BTreeMap::new(),
        workbenches: ready_to_unload_entries
            .iter()
            .map(|(slot, entries)| WorkstationWorkbenchSnapshot {
                entity: Entity::from_bits(u64::from(*slot) + 1),
                slot: *slot,
                lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: None,
                inventory: inventory_with(entries),
                unattended_process: None,
            })
            .collect(),
    }
}
#[test]
fn catalog_driven_defaults_match_authored_resource_target_metadata() {
    let catalog = test_resource_catalog();
    assert_eq!(
        catalog.tracked_target_roster().collect::<Vec<_>>(),
        vec![
            (test_id("sticks"), 40),
            (test_id("stone"), 16),
            (test_id("wood_logs"), 0),
            (test_id("barley_sheaf"), 4),
            (test_id("barley_grain"), 0),
            (test_id("wooden_harpoon"), 2),
            (test_id("primitive_knife"), 0),
            (test_id("wooden_spear"), 0),
            (test_id("stone_axe"), 0),
            (test_id("primitive_spud"), 0),
        ]
    );
}

#[test]
fn from_catalog_populates_tracked_targets_with_authored_defaults() {
    let catalog = test_resource_catalog();
    let targets = SettlementResourceTargets::from_catalog(&catalog);

    assert_eq!(targets.reserve_days(), DEFAULT_SETTLEMENT_RESERVE_DAYS);
    for (resource, amount) in catalog.tracked_target_roster() {
        assert_eq!(targets.get(resource), Some(amount));
    }
}

#[test]
fn dormant_outpost_zeroes_catalog_tracked_targets_and_reserves() {
    let catalog = test_resource_catalog();
    let targets = SettlementResourceTargets::dormant_outpost(&catalog);

    assert_eq!(targets.reserve_days(), 0);
    assert_eq!(targets.birth_reserve_days(), 0);
    for (resource, _amount) in catalog.tracked_target_roster() {
        assert_eq!(targets.get(resource), Some(0));
    }
}

#[test]
fn work_categories_iterate_in_priority_order_and_preserve_labels() {
    let categories: Vec<_> = WorkCategory::iter().collect();
    let labels: Vec<_> = categories.iter().map(|category| category.label()).collect();

    assert_eq!(
        categories,
        vec![
            WorkCategory::Gathering,
            WorkCategory::Hauling,
            WorkCategory::Construction,
            WorkCategory::Farming,
            WorkCategory::Processing,
            WorkCategory::Forestry,
        ]
    );
    assert_eq!(
        labels,
        vec![
            "Gathering",
            "Hauling",
            "Construction",
            "Farming",
            "Processing",
            "Forestry"
        ]
    );
}

#[test]
fn settlement_resource_shortages_sort_missing_targets_by_largest_gap() {
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("sticks"),
        ResourceSummary {
            total_owned: 8,
            fetchable_public: 8,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("wooden_harpoon"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 3,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("wooden_spear"),
        ResourceSummary {
            total_owned: 1,
            fetchable_public: 1,
            reserved_or_committed: 0,
        },
    );

    let shortages = settlement_resource_shortages(
        &SettlementResourceTargets::from_catalog(&test_resource_catalog()),
        &storage,
    );

    assert_eq!(
        shortages,
        vec![
            SettlementResourceShortage {
                resource: test_id("sticks"),
                owned: 8,
                target: 40,
                deficit: 32,
            },
            SettlementResourceShortage {
                resource: test_id("stone"),
                owned: 0,
                target: 16,
                deficit: 16,
            },
            SettlementResourceShortage {
                resource: test_id("barley_sheaf"),
                owned: 0,
                target: 4,
                deficit: 4,
            },
        ]
    );
}

#[test]
fn food_reserve_plan_derives_fresh_and_preserved_targets_from_reserve_days() {
    let mut targets = SettlementResourceTargets::default();
    targets.set_reserve_days(5);

    assert_eq!(
        derive_food_reserve_plan(&targets, 4),
        FoodReservePlan {
            reserve_days: 5,
            fresh_buffer_days_target: 2,
            preserved_reserve_days_target: 3,
            fresh_edible_target: 8,
            preserved_edible_target: 12,
            total_edible_target: 20,
            fresh_meal_value_target: 80,
            preserved_meal_value_target: 120,
            total_meal_value_target: 200,
        }
    );
}

#[test]
fn barley_sheaf_counts_as_emergency_food_while_barley_grain_is_not_a_food_reserve() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("barley_sheaf"),
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("barley_grain"),
        ResourceSummary {
            total_owned: 6,
            fetchable_public: 6,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("raw_fish"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 3,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("stone"),
        ResourceSummary {
            total_owned: 7,
            fetchable_public: 7,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("dried_fish"),
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 2,
            reserved_or_committed: 0,
        },
    );

    let inventory = owned_food_preference_inventory(&storage, &catalog);

    assert_eq!(
        food_preference_bucket(&catalog, test_id("barley_sheaf")),
        Some(FoodPreferenceBucket::Emergency)
    );
    assert_eq!(
        food_preference_bucket(&catalog, test_id("barley_grain")),
        None
    );
    assert_eq!(inventory.emergency_owned, 4);
    assert_eq!(inventory.preserved_owned, 2);
    assert_eq!(inventory.non_emergency_owned(), 2);
    assert_eq!(inventory.survival_owned(), 6);
}

#[test]
fn food_security_snapshot_matches_current_direct_and_emergency_food_accounting() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("berries"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 3,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("barley_porridge"),
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 2,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("dried_fish"),
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("barley_sheaf"),
        ResourceSummary {
            total_owned: 5,
            fetchable_public: 5,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("barley_grain"),
        ResourceSummary {
            total_owned: 6,
            fetchable_public: 6,
            reserved_or_committed: 0,
        },
    );

    let snapshot = owned_food_security_snapshot(
        &storage,
        &catalog,
        FoodSecurityProjectionContext {
            living_population: 2,
            recipe_catalog: Some(&recipe_catalog),
            ..Default::default()
        },
    );

    assert_eq!(snapshot.direct_edible_owned, 9);
    assert_eq!(
        snapshot.direct_edible_meal_value,
        catalog
            .food_meal_value_for_amount(test_id("berries"), 3)
            .unwrap()
            .saturating_add(
                catalog
                    .food_meal_value_for_amount(test_id("barley_porridge"), 2)
                    .unwrap()
            )
            .saturating_add(
                catalog
                    .food_meal_value_for_amount(test_id("dried_fish"), 4)
                    .unwrap()
            )
    );
    assert_eq!(snapshot.stable_ready_owned, 4);
    assert_eq!(
        snapshot.stable_ready_meal_value,
        catalog
            .food_meal_value_for_amount(test_id("dried_fish"), 4)
            .unwrap()
    );
    assert_eq!(snapshot.stable_convertible_owned, 11);
    assert_eq!(snapshot.stable_convertible_meal_value, 110);
    assert_eq!(snapshot.practical_stable_convertible_owned, 11);
    assert_eq!(snapshot.practical_stable_convertible_meal_value, 110);
    assert_eq!(snapshot.emergency_owned, 5);
    assert_eq!(
        snapshot.emergency_meal_value,
        catalog
            .food_meal_value_for_amount(test_id("barley_sheaf"), 5)
            .unwrap()
    );
    assert_eq!(snapshot.protected_dual_use_amount, 0);
    assert_eq!(
        snapshot.convertible_potential,
        vec![
            FoodSecurityConvertiblePotential {
                source_resource: test_id("barley_grain"),
                target_resource: test_id("barley_porridge"),
                expected_meal_value: 60,
                source_units_used: 6,
                next_recipe: crate::gameplay::crafting::COOK_BARLEY_PORRIDGE,
                practical: true,
            },
            FoodSecurityConvertiblePotential {
                source_resource: test_id("barley_sheaf"),
                target_resource: test_id("barley_porridge"),
                expected_meal_value: 50,
                source_units_used: 5,
                next_recipe: crate::gameplay::crafting::THRESH_BARLEY_SHEAVES,
                practical: true,
            },
        ]
    );
    assert!(snapshot.convertible_blockers.is_empty());
    assert!(snapshot.blockers.is_empty());
    assert_eq!(
        snapshot.ready_coverage_days_tenths(),
        snapshot.ready_meal_value_owned() / 2
    );
    assert_eq!(
        snapshot.survival_coverage_days_tenths(),
        snapshot.survival_meal_value_owned() / 2
    );
}

#[test]
fn food_security_snapshot_subtracts_protected_seed_from_stable_convertible_food() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let barley_grain = test_id("barley_grain");
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_grain,
        ResourceSummary {
            total_owned: 10,
            fetchable_public: 8,
            reserved_or_committed: 2,
        },
    );
    let protected = BTreeMap::from([(barley_grain, 4)]);

    let snapshot = owned_food_security_snapshot(
        &storage,
        &catalog,
        FoodSecurityProjectionContext {
            recipe_catalog: Some(&recipe_catalog),
            protected_dual_use_amounts: Some(&protected),
            ..Default::default()
        },
    );

    assert_eq!(snapshot.stable_convertible_owned, 6);
    assert_eq!(snapshot.stable_convertible_meal_value, 60);
    assert_eq!(snapshot.practical_stable_convertible_owned, 6);
    assert_eq!(snapshot.practical_stable_convertible_meal_value, 60);
    assert_eq!(snapshot.protected_dual_use_amount, 4);
    assert_eq!(
        snapshot.convertible_potential,
        vec![FoodSecurityConvertiblePotential {
            source_resource: barley_grain,
            target_resource: test_id("barley_porridge"),
            expected_meal_value: 60,
            source_units_used: 6,
            next_recipe: crate::gameplay::crafting::COOK_BARLEY_PORRIDGE,
            practical: true,
        }]
    );
}

#[test]
fn food_security_snapshot_chooses_a_deterministic_raw_fish_conversion_plan() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let raw_fish = test_id("raw_fish");
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        raw_fish,
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 3,
            reserved_or_committed: 0,
        },
    );

    let snapshot = owned_food_security_snapshot(
        &storage,
        &catalog,
        FoodSecurityProjectionContext {
            recipe_catalog: Some(&recipe_catalog),
            ..Default::default()
        },
    );

    assert_eq!(snapshot.stable_convertible_owned, 0);
    assert_eq!(snapshot.stable_convertible_meal_value, 0);
    assert_eq!(snapshot.practical_stable_convertible_owned, 0);
    assert_eq!(snapshot.practical_stable_convertible_meal_value, 0);
    assert_eq!(
        snapshot.convertible_potential,
        vec![FoodSecurityConvertiblePotential {
            source_resource: raw_fish,
            target_resource: test_id("dried_fish"),
            expected_meal_value: 30,
            source_units_used: 3,
            next_recipe: crate::gameplay::crafting::DRY_FISH,
            practical: true,
        }]
    );
    assert!(snapshot.convertible_blockers.is_empty());
    assert!(snapshot.blockers.is_empty());
}

#[test]
fn food_security_snapshot_reports_convertible_blockers_when_a_chain_is_missing() {
    let catalog = test_resource_catalog();
    let recipe_catalog = crate::gameplay::crafting::RecipeCatalog::from_asset(
        crate::gameplay::crafting::RecipeCatalogAsset { recipes: vec![] },
        &catalog,
    )
    .unwrap();
    let barley_grain = test_id("barley_grain");
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_grain,
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 2,
            reserved_or_committed: 0,
        },
    );

    let snapshot = owned_food_security_snapshot(
        &storage,
        &catalog,
        FoodSecurityProjectionContext {
            recipe_catalog: Some(&recipe_catalog),
            ..Default::default()
        },
    );

    assert!(snapshot.convertible_potential.is_empty());
    assert_eq!(
        snapshot.convertible_blockers,
        vec![FoodSecurityConvertibleBlocker {
            source_resource: barley_grain,
            next_recipe: None,
            blocker: FoodSecurityConvertibleBlockerKind::MissingRecipeChain,
        }]
    );
    assert_eq!(
        snapshot.blockers,
        vec![FoodSecurityBlocker::MissingRecipeChain]
    );
}

#[test]
fn food_security_snapshot_marks_locked_grain_cooking_as_theoretical_only() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let barley_grain = test_id("barley_grain");
    let food_unlocks = food_preparation_unlocks();
    let built_workstations = [BuildingContentId::from("campfire")];
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_grain,
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );

    let snapshot = owned_food_security_snapshot(
        &storage,
        &catalog,
        FoodSecurityProjectionContext {
            recipe_catalog: Some(&recipe_catalog),
            unlock_state: Some(&food_unlocks),
            construction_catalog: Some(&construction_catalog),
            built_workstations: Some(&built_workstations),
            ..Default::default()
        },
    );

    assert_eq!(snapshot.stable_convertible_owned, 4);
    assert_eq!(snapshot.stable_convertible_meal_value, 40);
    assert_eq!(snapshot.practical_stable_convertible_owned, 0);
    assert_eq!(snapshot.practical_stable_convertible_meal_value, 0);
    assert_eq!(snapshot.convertible_potential.len(), 1);
    assert!(!snapshot.convertible_potential[0].practical);
    assert_eq!(
        snapshot.convertible_blockers,
        vec![FoodSecurityConvertibleBlocker {
            source_resource: barley_grain,
            next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            blocker: FoodSecurityConvertibleBlockerKind::LockedRecipe,
        }]
    );
}

#[test]
fn food_security_snapshot_treats_portable_threshing_as_practical_before_campfire_blocker() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let barley_sheaf = test_id("barley_sheaf");
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_sheaf,
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );

    let grain_unlocks = grain_preparation_unlocks();
    let no_workstations: [BuildingContentId; 0] = [];
    let snapshot = owned_food_security_snapshot(
        &storage,
        &catalog,
        FoodSecurityProjectionContext {
            recipe_catalog: Some(&recipe_catalog),
            unlock_state: Some(&grain_unlocks),
            construction_catalog: Some(&construction_catalog),
            built_workstations: Some(&no_workstations),
            ..Default::default()
        },
    );

    assert_eq!(snapshot.stable_convertible_owned, 4);
    assert_eq!(snapshot.stable_convertible_meal_value, 40);
    assert_eq!(snapshot.practical_stable_convertible_owned, 0);
    assert_eq!(snapshot.practical_stable_convertible_meal_value, 0);
    assert_eq!(snapshot.convertible_potential.len(), 1);
    assert!(!snapshot.convertible_potential[0].practical);
    assert_eq!(
        snapshot.convertible_blockers,
        vec![FoodSecurityConvertibleBlocker {
            source_resource: barley_sheaf,
            next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            blocker: FoodSecurityConvertibleBlockerKind::MissingWorkstation,
        }]
    );
}

#[test]
fn food_security_snapshot_counts_barley_chain_as_practical_when_campfire_is_built() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let barley_sheaf = test_id("barley_sheaf");
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_sheaf,
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );

    let grain_unlocks = grain_preparation_unlocks();
    let built_workstations = [BuildingContentId::from("campfire")];
    let snapshot = owned_food_security_snapshot(
        &storage,
        &catalog,
        FoodSecurityProjectionContext {
            recipe_catalog: Some(&recipe_catalog),
            unlock_state: Some(&grain_unlocks),
            construction_catalog: Some(&construction_catalog),
            built_workstations: Some(&built_workstations),
            ..Default::default()
        },
    );

    assert_eq!(snapshot.stable_convertible_owned, 4);
    assert_eq!(snapshot.stable_convertible_meal_value, 40);
    assert_eq!(snapshot.practical_stable_convertible_owned, 4);
    assert_eq!(snapshot.practical_stable_convertible_meal_value, 40);
    assert_eq!(snapshot.convertible_potential.len(), 1);
    assert!(snapshot.convertible_potential[0].practical);
    assert!(snapshot.convertible_blockers.is_empty());
}

#[test]
fn food_availability_projection_counts_public_ready_and_emergency_food() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("berries"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 3,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("dried_fish"),
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 2,
            reserved_or_committed: 0,
        },
    );
    storage.set(
        test_id("barley_sheaf"),
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            food_security: FoodSecurityProjectionContext {
                recipe_catalog: Some(&recipe_catalog),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert_eq!(projection.fetchable_ready_owned, 5);
    assert_eq!(projection.total_owned_ready_owned, 5);
    assert_eq!(projection.fetchable_stable_ready_owned, 2);
    assert_eq!(projection.stranded_output_ready_owned, 0);
    assert_eq!(projection.pending_ready_to_unload_owned, 0);
    assert_eq!(projection.emergency_owned, 4);
}

#[test]
fn food_availability_projection_counts_stranded_output_ready_meals() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("dried_fish"),
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 0,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            workstations: &[workstation_food_snapshot(
                &[(test_id("dried_fish"), 2)],
                &[],
            )],
            ..Default::default()
        },
    );

    assert_eq!(projection.fetchable_ready_owned, 0);
    assert_eq!(projection.stranded_output_ready_owned, 2);
    assert_eq!(projection.total_owned_ready_owned, 2);
    assert_eq!(projection.stranded_stable_ready_owned, 2);
}

#[test]
fn food_availability_projection_counts_pending_ready_to_unload_meals() {
    let catalog = test_resource_catalog();

    let projection = food_availability_projection(
        &SettlementStorageSummary::default(),
        &catalog,
        FoodAvailabilityProjectionContext {
            workstations: &[workstation_food_snapshot(
                &[],
                &[(0, &[(test_id("dried_fish"), 1)])],
            )],
            ..Default::default()
        },
    );

    assert_eq!(projection.fetchable_ready_owned, 0);
    assert_eq!(projection.total_owned_ready_owned, 0);
    assert_eq!(projection.stranded_output_ready_owned, 0);
    assert_eq!(projection.pending_ready_to_unload_owned, 1);
    assert_eq!(
        projection.pending_ready_to_unload_meal_value,
        catalog
            .food_meal_value_for_amount(test_id("dried_fish"), 1)
            .unwrap()
    );
}

#[test]
fn food_availability_projection_ignores_non_ready_to_unload_workbench_food() {
    let catalog = test_resource_catalog();
    let workstation = FoodAvailabilityWorkstationSnapshot {
        buffers: WorkstationBuffers::default(),
        reserved_output: BTreeMap::new(),
        workbenches: vec![
            WorkstationWorkbenchSnapshot {
                entity: Entity::from_bits(200),
                slot: 0,
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: None,
                inventory: inventory_with(&[(test_id("dried_fish"), 1)]),
                unattended_process: None,
            },
            WorkstationWorkbenchSnapshot {
                entity: Entity::from_bits(201),
                slot: 1,
                lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
                assignment: None,
                inventory: inventory_with(&[(test_id("cooked_fish"), 1)]),
                unattended_process: None,
            },
        ],
    };

    let projection = food_availability_projection(
        &SettlementStorageSummary::default(),
        &catalog,
        FoodAvailabilityProjectionContext {
            workstations: &[workstation],
            ..Default::default()
        },
    );

    assert_eq!(projection.pending_ready_to_unload_owned, 0);
    assert_eq!(projection.pending_ready_to_unload_meal_value, 0);
    assert_eq!(projection.stranded_output_ready_owned, 0);
    assert_eq!(projection.total_owned_ready_owned, 0);
}

#[test]
fn food_availability_projection_preserves_convertible_raw_fish_potential_without_ready_meals() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("raw_fish"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 3,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            food_security: FoodSecurityProjectionContext {
                recipe_catalog: Some(&recipe_catalog),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert_eq!(projection.fetchable_ready_owned, 0);
    assert_eq!(projection.total_owned_ready_owned, 0);
    assert_eq!(projection.practical_stable_convertible_owned, 0);
    assert_eq!(
        projection.convertible_potential,
        vec![FoodSecurityConvertiblePotential {
            source_resource: test_id("raw_fish"),
            target_resource: test_id("dried_fish"),
            expected_meal_value: 30,
            source_units_used: 3,
            next_recipe: crate::gameplay::crafting::DRY_FISH,
            practical: true,
        }]
    );
}

#[test]
fn food_availability_projection_splits_mixed_public_and_output_meals() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("cooked_fish"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 1,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            workstations: &[workstation_food_snapshot(
                &[(test_id("cooked_fish"), 2)],
                &[],
            )],
            ..Default::default()
        },
    );

    assert_eq!(projection.fetchable_ready_owned, 1);
    assert_eq!(projection.stranded_output_ready_owned, 2);
    assert_eq!(projection.total_owned_ready_owned, 3);
}

#[test]
fn food_availability_projection_tracks_protected_dual_use_stock() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let barley_grain = test_id("barley_grain");
    let protected = BTreeMap::from([(barley_grain, 4)]);
    let built_workstations = [BuildingContentId::from("campfire")];
    let unlocks = grain_preparation_unlocks();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_grain,
        ResourceSummary {
            total_owned: 10,
            fetchable_public: 8,
            reserved_or_committed: 2,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            food_security: FoodSecurityProjectionContext {
                recipe_catalog: Some(&recipe_catalog),
                protected_dual_use_amounts: Some(&protected),
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert_eq!(projection.protected_dual_use_amount, 4);
    assert_eq!(projection.practical_stable_convertible_owned, 6);
    assert_eq!(projection.practical_stable_convertible_meal_value, 60);
}

#[test]
fn food_availability_projection_reports_convertible_blockers_when_a_chain_is_missing() {
    let catalog = test_resource_catalog();
    let recipe_catalog = crate::gameplay::crafting::RecipeCatalog::from_asset(
        crate::gameplay::crafting::RecipeCatalogAsset { recipes: vec![] },
        &catalog,
    )
    .unwrap();
    let barley_grain = test_id("barley_grain");
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_grain,
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 2,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            food_security: FoodSecurityProjectionContext {
                recipe_catalog: Some(&recipe_catalog),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert!(projection.convertible_potential.is_empty());
    assert_eq!(
        projection.convertible_blockers,
        vec![FoodSecurityConvertibleBlocker {
            source_resource: barley_grain,
            next_recipe: None,
            blocker: FoodSecurityConvertibleBlockerKind::MissingRecipeChain,
        }]
    );
}

#[test]
fn food_availability_projection_marks_locked_grain_cooking_as_theoretical_only() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let barley_grain = test_id("barley_grain");
    let food_unlocks = food_preparation_unlocks();
    let built_workstations = [BuildingContentId::from("campfire")];
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_grain,
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            food_security: FoodSecurityProjectionContext {
                recipe_catalog: Some(&recipe_catalog),
                unlock_state: Some(&food_unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert_eq!(projection.practical_stable_convertible_owned, 0);
    assert_eq!(projection.practical_stable_convertible_meal_value, 0);
    assert_eq!(projection.convertible_potential.len(), 1);
    assert!(!projection.convertible_potential[0].practical);
    assert_eq!(
        projection.convertible_blockers,
        vec![FoodSecurityConvertibleBlocker {
            source_resource: barley_grain,
            next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            blocker: FoodSecurityConvertibleBlockerKind::LockedRecipe,
        }]
    );
}

#[test]
fn food_availability_projection_marks_missing_workstation_route_as_theoretical_only() {
    let catalog = test_resource_catalog();
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&catalog).unwrap();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let barley_sheaf = test_id("barley_sheaf");
    let grain_unlocks = grain_preparation_unlocks();
    let no_workstations: [BuildingContentId; 0] = [];
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        barley_sheaf,
        ResourceSummary {
            total_owned: 4,
            fetchable_public: 4,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            food_security: FoodSecurityProjectionContext {
                recipe_catalog: Some(&recipe_catalog),
                unlock_state: Some(&grain_unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&no_workstations),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert_eq!(projection.practical_stable_convertible_owned, 0);
    assert_eq!(projection.practical_stable_convertible_meal_value, 0);
    assert_eq!(projection.convertible_potential.len(), 1);
    assert!(!projection.convertible_potential[0].practical);
    assert_eq!(
        projection.convertible_blockers,
        vec![FoodSecurityConvertibleBlocker {
            source_resource: barley_sheaf,
            next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            blocker: FoodSecurityConvertibleBlockerKind::MissingWorkstation,
        }]
    );
}

#[test]
fn food_availability_projection_excludes_public_raw_fish_from_fetchable_ready_meals() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("raw_fish"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 3,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext::default(),
    );

    assert_eq!(projection.fetchable_ready_owned, 0);
    assert_eq!(projection.fetchable_stable_ready_owned, 0);
}

#[test]
fn food_availability_projection_uses_fetchable_public_amount_after_public_reservations() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("cooked_fish"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 1,
            reserved_or_committed: 2,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext::default(),
    );

    assert_eq!(projection.fetchable_ready_owned, 1);
    assert_eq!(projection.total_owned_ready_owned, 3);
}

#[test]
fn food_availability_projection_excludes_restricted_ready_food_from_fetchable_ready_meals() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("dried_fish"),
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 0,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext::default(),
    );

    assert_eq!(projection.fetchable_ready_owned, 0);
    assert_eq!(projection.fetchable_stable_ready_owned, 0);
    assert_eq!(projection.total_owned_ready_owned, 2);
}

#[test]
fn food_availability_projection_ignores_raw_fish_in_workstation_output() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("raw_fish"),
        ResourceSummary {
            total_owned: 2,
            fetchable_public: 0,
            reserved_or_committed: 0,
        },
    );

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            workstations: &[workstation_food_snapshot(&[(test_id("raw_fish"), 2)], &[])],
            ..Default::default()
        },
    );

    assert_eq!(projection.stranded_output_ready_owned, 0);
    assert_eq!(projection.stranded_stable_ready_owned, 0);
    assert_eq!(projection.total_owned_ready_owned, 0);
}

#[test]
fn food_availability_projection_subtracts_reserved_workstation_output_meals() {
    let catalog = test_resource_catalog();
    let mut storage = SettlementStorageSummary::default();
    storage.set(
        test_id("cooked_fish"),
        ResourceSummary {
            total_owned: 3,
            fetchable_public: 0,
            reserved_or_committed: 0,
        },
    );
    let mut workstation = workstation_food_snapshot(&[(test_id("cooked_fish"), 3)], &[]);
    workstation
        .reserved_output
        .insert(test_id("cooked_fish"), 2);

    let projection = food_availability_projection(
        &storage,
        &catalog,
        FoodAvailabilityProjectionContext {
            workstations: &[workstation],
            ..Default::default()
        },
    );

    assert_eq!(projection.stranded_output_ready_owned, 1);
    assert_eq!(projection.total_owned_ready_owned, 3);
}

#[test]
fn food_availability_projection_ignores_station_stock_and_non_unload_workbench_food() {
    let catalog = test_resource_catalog();
    let workstation = FoodAvailabilityWorkstationSnapshot {
        buffers: WorkstationBuffers::new(
            inventory_with(&[(test_id("dried_fish"), 2)]),
            Inventory::default(),
        ),
        reserved_output: BTreeMap::new(),
        workbenches: vec![WorkstationWorkbenchSnapshot {
            entity: Entity::from_bits(99),
            slot: 0,
            lifecycle: WorkstationWorkbenchLifecycle::Ready,
            assignment: None,
            inventory: inventory_with(&[(test_id("cooked_fish"), 1)]),
            unattended_process: None,
        }],
    };

    let projection = food_availability_projection(
        &SettlementStorageSummary::default(),
        &catalog,
        FoodAvailabilityProjectionContext {
            workstations: &[workstation],
            ..Default::default()
        },
    );

    assert_eq!(projection.stranded_output_ready_owned, 0);
    assert_eq!(projection.pending_ready_to_unload_owned, 0);
}
