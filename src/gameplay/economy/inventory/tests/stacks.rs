use super::*;

#[test]
fn resource_stacks_merge_same_spoilage_deadlines() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(spoilage_time(24.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(24.0)),
    ));

    assert_eq!(stacks.amount(), 15);
    assert_eq!(
        stacks.iter().collect::<Vec<_>>(),
        vec![&InventoryStack::with_spoilage_time(
            15,
            Some(spoilage_time(24.0))
        )]
    );
}

#[test]
fn resource_stacks_keep_different_spoilage_deadlines_separate() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(spoilage_time(48.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(24.0)),
    ));

    assert_eq!(stacks.amount(), 15);
    let collected: Vec<_> = stacks.iter().collect();
    assert_eq!(collected.len(), 2);
    assert_eq!(collected[0].spoilage_time, Some(spoilage_time(24.0)));
    assert_eq!(collected[1].spoilage_time, Some(spoilage_time(48.0)));
}

#[test]
fn resource_stacks_fefo_ordering_stable_items_last() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(5, None));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        3,
        Some(spoilage_time(12.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        7,
        Some(spoilage_time(48.0)),
    ));

    let collected: Vec<_> = stacks.iter().map(|s| s.spoilage_time).collect();
    assert_eq!(
        collected,
        vec![Some(spoilage_time(12.0)), Some(spoilage_time(48.0)), None]
    );
}

#[test]
fn resource_stacks_soonest_spoilage_returns_earliest_deadline() {
    let mut stacks = ResourceStacks::default();

    assert_eq!(stacks.soonest_spoilage(), None);

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(spoilage_time(48.0)),
    ));
    assert_eq!(stacks.soonest_spoilage(), Some(spoilage_time(48.0)));

    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(12.0)),
    ));
    assert_eq!(stacks.soonest_spoilage(), Some(spoilage_time(12.0)));

    stacks.add_stack(InventoryStack::with_spoilage_time(
        3,
        Some(spoilage_time(24.0)),
    ));
    assert_eq!(stacks.soonest_spoilage(), Some(spoilage_time(12.0)));
}

#[test]
fn resource_stacks_soonest_spoilage_ignores_stable() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(10, None));
    assert_eq!(stacks.soonest_spoilage(), None);

    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(24.0)),
    ));
    assert_eq!(stacks.soonest_spoilage(), Some(spoilage_time(24.0)));
}

#[test]
fn resource_stacks_take_respects_fefo_order() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(spoilage_time(48.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(12.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        3,
        Some(spoilage_time(24.0)),
    ));

    let taken = stacks.take(6);

    assert_eq!(taken.len(), 2);
    assert_eq!(taken[0].amount, 5);
    assert_eq!(taken[0].spoilage_time, Some(spoilage_time(12.0)));
    assert_eq!(taken[1].amount, 1);
    assert_eq!(taken[1].spoilage_time, Some(spoilage_time(24.0)));

    assert_eq!(stacks.amount(), 12);
    let remaining: Vec<_> = stacks.iter().map(|s| (s.amount, s.spoilage_time)).collect();
    assert_eq!(
        remaining,
        vec![
            (2, Some(spoilage_time(24.0))),
            (10, Some(spoilage_time(48.0)))
        ]
    );
}

#[test]
fn resource_stacks_take_returns_empty_when_empty() {
    let mut stacks = ResourceStacks::default();

    let taken = stacks.take(5);

    assert!(taken.is_empty());
    assert!(stacks.is_empty());
}

#[test]
fn resource_stacks_add_stacks_multiple() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stacks([
        InventoryStack::with_spoilage_time(5, Some(spoilage_time(24.0))),
        InventoryStack::with_spoilage_time(3, Some(spoilage_time(24.0))),
        InventoryStack::with_spoilage_time(7, Some(spoilage_time(48.0))),
    ]);

    assert_eq!(stacks.amount(), 15);
    let collected: Vec<_> = stacks.iter().collect();
    assert_eq!(collected.len(), 2);
    assert_eq!(collected[0].amount, 8);
    assert_eq!(collected[0].spoilage_time, Some(spoilage_time(24.0)));
}

#[test]
fn resource_stacks_skips_zero_amount_adds() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(
        0,
        Some(spoilage_time(24.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(24.0)),
    ));

    assert_eq!(stacks.amount(), 5);
    assert_eq!(stacks.iter().count(), 1);
}

#[test]
fn resource_stacks_remove_spoiled_tracks_due_stacks() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(spoilage_time(24.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(48.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(3, None));

    let spoiled = stacks.remove_spoiled(spoilage_time(24.0));

    assert_eq!(spoiled, 10);
    assert_eq!(stacks.amount(), 8);
}

#[test]
fn resource_stacks_do_not_remove_spoilage_before_deadline() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(
        10,
        Some(spoilage_time(24.0)),
    ));

    let spoiled = stacks.remove_spoiled(spoilage_time(12.0));

    assert_eq!(spoiled, 0);
    assert_eq!(stacks.soonest_spoilage(), Some(spoilage_time(24.0)));
    assert_eq!(stacks.iter().next().unwrap().amount, 10);
}

#[test]
fn resource_stacks_is_empty_when_no_stacks() {
    let mut stacks = ResourceStacks::default();

    assert!(stacks.is_empty());

    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(24.0)),
    ));
    assert!(!stacks.is_empty());

    stacks.take(5);
    assert!(stacks.is_empty());
}

#[test]
fn resource_stacks_mutations_preserve_fefo_order() {
    let mut stacks = ResourceStacks::default();

    stacks.add_stack(InventoryStack::with_spoilage_time(4, None));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        6,
        Some(spoilage_time(48.0)),
    ));
    stacks.add_stack(InventoryStack::with_spoilage_time(
        5,
        Some(spoilage_time(12.0)),
    ));

    let taken = stacks.take(3);
    assert_eq!(
        taken,
        vec![InventoryStack::with_spoilage_time(
            3,
            Some(spoilage_time(12.0))
        )]
    );

    assert_eq!(stacks.remove(1), 1);

    stacks.add_stack(InventoryStack::with_spoilage_time(
        2,
        Some(spoilage_time(24.0)),
    ));

    assert_eq!(
        stacks
            .iter()
            .map(|stack| stack.spoilage_time)
            .collect::<Vec<_>>(),
        vec![
            Some(spoilage_time(12.0)),
            Some(spoilage_time(24.0)),
            Some(spoilage_time(48.0)),
            None,
        ]
    );
}
