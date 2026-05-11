use super::*;

#[test]
fn settlement_storage_context_scoped_mutation_only_visits_selected_settlement() {
    let mut app = storage_integration_app();

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Beta"))
        .id();
    let alpha_storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(alpha),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();
    let beta_storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(beta),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();

    run_storage_integration_step(&mut app);

    let sticks = test_id("sticks");
    let mut system_state = SystemState::<SettlementStorageContext>::new(app.world_mut());
    let mut visited = 0;
    {
        let mut storage = system_state.get_mut(app.world_mut());
        storage.for_each_inventory_mut(alpha, |mut entry| {
            visited += 1;
            entry.inventory.add_stable(sticks, 3);
        });
    }
    system_state.apply(app.world_mut());

    assert_eq!(visited, 1);
    assert_eq!(
        app.world()
            .get::<Inventory>(alpha_storage)
            .unwrap()
            .amount(sticks),
        3
    );
    assert_eq!(
        app.world()
            .get::<Inventory>(beta_storage)
            .unwrap()
            .amount(sticks),
        0
    );
}
