use super::*;

#[test]
fn rescaled_remaining_spoilage_duration_returns_zero_for_zero_windows() {
    let fixture = inventory_fixture();
    let spoilage_clock = SpoilageClock::new(
        base_time(),
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    );

    assert_eq!(
        spoilage_clock.rescale_duration(
            GameTimeDuration::from_hours(0),
            1.0,
            0.5,
            GameTimeDuration::from_hours(0),
        ),
        GameTimeDuration::from_hours(0)
    );
}

#[test]
fn rescaled_remaining_spoilage_duration_clamps_exact_tick_boundaries_to_zero() {
    let fixture = inventory_fixture();
    let spoilage_clock = SpoilageClock::new(
        base_time(),
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    );

    assert_eq!(
        spoilage_clock.rescale_duration(
            GameTimeDuration::from_hours(3),
            1.0,
            0.5,
            GameTimeDuration::from_hours(6),
        ),
        GameTimeDuration::from_hours(0)
    );
}

#[test]
fn rescaled_remaining_spoilage_duration_handles_multiplier_changes_in_both_directions() {
    let fixture = inventory_fixture();
    let spoilage_clock = SpoilageClock::new(
        base_time(),
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    );

    assert_eq!(
        spoilage_clock.rescale_duration(
            GameTimeDuration::from_hours(24),
            1.0,
            0.5,
            GameTimeDuration::from_hours(0),
        ),
        GameTimeDuration::from_hours(48)
    );
    assert_eq!(
        spoilage_clock.rescale_duration(
            GameTimeDuration::from_hours(24),
            0.5,
            1.0,
            GameTimeDuration::from_hours(0),
        ),
        GameTimeDuration::from_hours(12)
    );
}

#[test]
fn resource_stacks_rescale_spoilage_deadlines_across_seasons() {
    let mut stacks = ResourceStacks::default();
    let fixture = inventory_fixture();
    let current_time = base_time().advance_by_duration(GameTimeDuration::from_hours(12));
    let spoilage_clock = SpoilageClock::new(
        current_time,
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    );

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(spoilage_time(48.0)),
    ));
    let spoiled =
        stacks.rescale_spoilage_times(spoilage_clock, 1.0, 0.5, GameTimeDuration::from_hours(0));

    assert_eq!(spoiled, 0);
    assert_eq!(
        stacks.soonest_spoilage(),
        Some(current_time.advance_by_duration(GameTimeDuration::from_hours(72)))
    );
}

#[test]
fn resource_stacks_rescale_discards_already_spoiled_stacks() {
    let mut stacks = ResourceStacks::default();
    let fixture = inventory_fixture();
    let current_time = base_time().advance_by_duration(GameTimeDuration::from_hours(12));
    let spoilage_clock = SpoilageClock::new(
        current_time,
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    );

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(base_time().advance_by_duration(GameTimeDuration::from_hours(6))),
    ));

    let spoiled =
        stacks.rescale_spoilage_times(spoilage_clock, 1.0, 0.5, GameTimeDuration::from_hours(0));

    assert_eq!(spoiled, 10);
    assert!(stacks.is_empty());
    assert_eq!(stacks.soonest_spoilage(), None);
}

#[test]
fn perishable_inventory_stacks_spoil_without_touching_stable_food() {
    let fixture = inventory_fixture();
    let mut inventory = Inventory::default();
    fixture.context.add_inventory_at_time(
        &mut inventory,
        fixture.fresh_meat,
        2,
        base_time(),
        &test_config(),
    );
    inventory.add_stable(fixture.cured_meat, 3);

    let spoiled = inventory
        .remove_spoiled_by_resource(spoilage_time(240.0))
        .into_values()
        .sum::<u32>();

    assert_eq!(spoiled, 2);
    assert_eq!(inventory.amount(fixture.fresh_meat), 0);
    assert_eq!(inventory.amount(fixture.cured_meat), 3);
}

#[test]
fn compute_spoilage_deadline_returns_none_for_stable_resources() {
    let fixture = inventory_fixture();
    let deadline = SpoilageClock::new(
        base_time(),
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    )
    .deadline_for(fixture.kindling_bundle);

    assert_eq!(deadline, None);
}

#[test]
fn compute_spoilage_deadline_returns_adjusted_deadline_for_perishable_resources() {
    let fixture = inventory_fixture();
    let deadline = SpoilageClock::new(
        base_time(),
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    )
    .deadline_for(fixture.fresh_fish);

    assert_eq!(deadline, Some(spoilage_time(240.0)));
}

#[test]
fn compute_spoilage_deadline_applies_seasonal_multiplier() {
    let fixture = inventory_fixture();
    let summer_time = GameTime::new(1, Season::Summer, 1, 0);

    let deadline = SpoilageClock::new(
        summer_time,
        fixture.context.resource_catalog(),
        fixture.context.tuning(),
    )
    .deadline_for(fixture.fresh_meat);

    assert_eq!(
        deadline,
        Some(summer_time.advance_by_duration(GameTimeDuration::from_hours_f32(160.0)))
    );
}
