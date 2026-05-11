use super::*;

pub const UI_RUNTIME_FIXED_TIMESTEP: Duration =
    crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP;

pub fn ensure_player_building_unlocked(
    world: &mut World,
    building: &crate::gameplay::construction::prelude::BuildingContentId,
) {
    let settlement = player_settlement_in_world(world)
        .expect("UI test world should expose a player-controlled settlement");
    let unlock = world
        .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
        .definition(building)
        .and_then(|definition| definition.unlock.clone())
        .expect("UI test building should resolve to an unlockable construction definition");
    let mut unlocks = world
        .get_mut::<crate::gameplay::settlement::SettlementUnlockState>(settlement)
        .expect("player-controlled settlement should expose unlock state");
    let _ = apply_unlock(&mut unlocks, unlock);
}

pub fn collect_alert_context(world: &mut World, settlement: Entity) -> SettlementAlertContext {
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
    let mut system_state = SystemState::<SettlementAlertQueries>::new(world);
    let queries = system_state.get(world);
    crate::gameplay::read_model::diagnostics::collect_alert_context(&queries, settlement)
}

pub fn add_inventory_resource(inventory: &mut Inventory, resource: ResourceId, amount: u32) {
    inventory.add_at_time(
        resource,
        amount,
        crate::gameplay::world::GameTime::default(),
        &crate::gameplay::world::GameTimeConfig::default(),
    );
}

pub fn run_update_step_with_runtime_invariants(app: &mut App) {
    GameplayStepDriver::new(app).run_update();
}

pub fn building_content_id(id: &str) -> BuildingContentId {
    BuildingContentId::from(id)
}

pub fn building_kind(id: &str) -> BuildingContentId {
    building_content_id(id)
}
