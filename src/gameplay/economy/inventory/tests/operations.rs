use super::*;

#[test]
fn inventory_adds_and_removes_resources_without_going_negative() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();

    inventory.add_stable(fixture.kindling_bundle, 5);
    inventory.add_stable(fixture.kindling_bundle, 3);

    assert_eq!(inventory.amount(fixture.kindling_bundle), 8);
    assert_eq!(inventory.remove(fixture.kindling_bundle, 3), 3);
    assert_eq!(inventory.amount(fixture.kindling_bundle), 5);
    assert_eq!(inventory.remove(fixture.kindling_bundle, 50), 5);
    assert_eq!(inventory.amount(fixture.kindling_bundle), 0);
}

#[test]
fn inventory_can_transfer_all_contents_without_losing_counts() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();
    inventory.add_stable(fixture.kindling_bundle, 4);
    inventory.add_stable(fixture.river_stone, 2);

    let taken = inventory.take_all();

    assert!(inventory.is_empty());
    assert_eq!(taken.amount(fixture.kindling_bundle), 4);
    assert_eq!(taken.amount(fixture.river_stone), 2);
}

#[test]
fn inventory_iterates_resources_in_resource_id_order() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();
    let sticks = fixture.kindling_bundle;
    let stone = fixture.river_stone;

    inventory.add_stable(stone, 2);
    inventory.add_stable(sticks, 4);

    let resources: Vec<_> = inventory.iter().collect();
    let expected = if sticks <= stone {
        vec![(sticks, 4), (stone, 2)]
    } else {
        vec![(stone, 2), (sticks, 4)]
    };

    assert_eq!(resources, expected);
}

#[test]
fn add_at_time_applies_current_season_spoilage_multiplier() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();
    let summer_time = GameTime::new(1, Season::Summer, 1, 0);

    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.fresh_meat,
        1,
        summer_time,
        &test_config(),
    );

    assert_eq!(
        inventory.soonest_spoilage(fixture.fresh_meat),
        Some(summer_time.advance_by_duration(GameTimeDuration::from_hours_f32(160.0)))
    );
}

#[test]
fn add_uses_catalog_to_attach_spoilage_for_perishable_runtime_inventory() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();

    inventory.add(
        fixture.fresh_fish,
        1,
        base_time(),
        &test_config(),
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    );

    assert_eq!(inventory.amount(fixture.fresh_fish), 1);
    assert_eq!(
        inventory.soonest_spoilage(fixture.fresh_fish),
        Some(spoilage_time(240.0))
    );
}

#[test]
fn add_keeps_non_perishable_runtime_inventory_stable() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();

    inventory.add(
        fixture.kindling_bundle,
        3,
        base_time(),
        &test_config(),
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    );

    assert_eq!(inventory.amount(fixture.kindling_bundle), 3);
    assert_eq!(inventory.soonest_spoilage(fixture.kindling_bundle), None);
}

#[test]
fn add_stable_inserts_without_spoilage_metadata_even_for_perishable_resources() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();

    inventory.add_stable(fixture.fresh_fish, 1);

    assert_eq!(inventory.amount(fixture.fresh_fish), 1);
    assert_eq!(inventory.soonest_spoilage(fixture.fresh_fish), None);
}

#[test]
fn inventory_take_prefers_soonest_spoilage_before_stable_stacks_after_interleaved_adds() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();
    let config = test_config();

    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.fresh_meat,
        2,
        base_time(),
        &config,
    );
    inventory.add_stable(fixture.fresh_meat, 3);
    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.fresh_meat,
        4,
        base_time().advance_by_duration(GameTimeDuration::from_hours(12)),
        &config,
    );

    let taken = inventory.take(fixture.fresh_meat, 7);

    assert_eq!(
        taken,
        vec![
            InventoryStack::with_spoilage_time(2, Some(spoilage_time(240.0))),
            InventoryStack::with_spoilage_time(4, Some(spoilage_time(252.0))),
            InventoryStack::with_spoilage_time(1, None),
        ]
    );
    assert_eq!(inventory.amount(fixture.fresh_meat), 2);
    assert_eq!(inventory.soonest_spoilage(fixture.fresh_meat), None);
}

#[test]
fn hunger_food_preference_key_prefers_fresh_food_before_preserved_food() {
    let fixture = inventory_fixture();
    let economy_policy = crate::gameplay::catalog::test_economy_policy();
    let mut inventory = Inventory::default();

    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.fresh_meat,
        1,
        base_time(),
        &test_config(),
    );
    inventory.add_stable(fixture.cured_meat, 1);

    let selected = [fixture.cured_meat, fixture.fresh_meat]
        .into_iter()
        .min_by_key(|resource| {
            hunger_food_preference_key_from_policy(
                Some(&economy_policy),
                fixture.context.resource_catalog(),
                &inventory,
                *resource,
            )
        });

    assert_eq!(selected, Some(fixture.fresh_meat));
}

#[test]
fn hunger_food_preference_key_prefers_preserved_food_before_last_resort_food() {
    let fixture = inventory_fixture();
    let economy_policy = crate::gameplay::catalog::test_economy_policy();
    let mut inventory = Inventory::default();

    inventory.add_stable(fixture.cured_meat, 1);
    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.barley_sheaf,
        1,
        base_time(),
        &test_config(),
    );

    let selected = [fixture.barley_sheaf, fixture.cured_meat]
        .into_iter()
        .min_by_key(|resource| {
            hunger_food_preference_key_from_policy(
                Some(&economy_policy),
                fixture.context.resource_catalog(),
                &inventory,
                *resource,
            )
        });

    assert_eq!(selected, Some(fixture.cured_meat));
}

#[test]
fn hunger_food_preference_key_selects_last_resort_food_when_it_is_the_only_option() {
    let fixture = inventory_fixture();
    let economy_policy = crate::gameplay::catalog::test_economy_policy();
    let mut inventory = Inventory::default();

    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.barley_sheaf,
        1,
        base_time(),
        &test_config(),
    );

    let selected = [fixture.barley_sheaf].into_iter().min_by_key(|resource| {
        hunger_food_preference_key_from_policy(
            Some(&economy_policy),
            fixture.context.resource_catalog(),
            &inventory,
            *resource,
        )
    });

    assert_eq!(selected, Some(fixture.barley_sheaf));
}

#[test]
fn hunger_food_preference_key_uses_resource_id_to_break_exact_ties_deterministically() {
    let fixture = inventory_fixture();
    let economy_policy = crate::gameplay::catalog::test_economy_policy();
    let mut inventory = Inventory::default();

    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.fresh_meat,
        1,
        base_time(),
        &test_config(),
    );
    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.fresh_fish,
        1,
        base_time(),
        &test_config(),
    );

    let selected = [fixture.fresh_fish, fixture.fresh_meat]
        .into_iter()
        .min_by_key(|resource| {
            hunger_food_preference_key_from_policy(
                Some(&economy_policy),
                fixture.context.resource_catalog(),
                &inventory,
                *resource,
            )
        });

    assert_eq!(selected, Some(fixture.fresh_fish.min(fixture.fresh_meat)));
}
