// Keep the shared UI test vocabulary local to the UI HUD family.
pub use super::super::support::*;

pub fn launcher_button_entity(world: &mut World, panel: &str) -> Entity {
    world
        .query::<(Entity, &ManagementLauncherButton)>()
        .iter(world)
        .find_map(|(entity, button)| (button.0 == panel).then_some(entity))
        .unwrap()
}

pub fn click_launcher_button(app: &mut App, panel: &str) {
    let entity = launcher_button_entity(app.world_mut(), panel);
    UiInteractionDriver::new(app).click_ui_target(entity);
}

pub fn build_action_button_entity(
    world: &mut World,
    building: crate::gameplay::construction::prelude::BuildingContentId,
) -> Entity {
    let action_id = management_build_action_id(building);

    world
        .query::<(Entity, &ManagementActionButton)>()
        .iter(world)
        .find_map(|(entity, button)| (button.0 == action_id).then_some(entity))
        .unwrap()
}

pub fn field_action_button_entity(world: &mut World, crop_key: &str) -> Entity {
    let action_id = management_field_designation_action_id(crop_key);

    world
        .query::<(Entity, &ManagementActionButton)>()
        .iter(world)
        .find_map(|(entity, button)| (button.0 == action_id).then_some(entity))
        .unwrap()
}

pub fn unlock_action_button_entity(world: &mut World, unlock: impl Into<Unlock>) -> Entity {
    let unlock = unlock.into();
    let action_id = management_unlock_action_id(unlock);

    world
        .query::<(Entity, &ManagementActionButton)>()
        .iter(world)
        .find_map(|(entity, button)| (button.0 == action_id).then_some(entity))
        .unwrap()
}

pub fn action_card_button_state(world: &mut World, entity: Entity) -> (String, Color) {
    let (children, background) = world
        .query::<(&Children, &BackgroundColor)>()
        .get(world, entity)
        .unwrap();
    let text = children
        .iter()
        .find_map(|child| {
            world
                .get::<ActionCardButtonText>(child)
                .and_then(|_| world.get::<Text>(child).map(|text| text.0.clone()))
        })
        .unwrap();

    (text, background.0)
}

pub fn expect_settlement_summary(
    view: SettlementSummaryView,
) -> (
    SettlementPopulationCounts,
    SimulationSpeedDiagnostics,
    SettlementUnlockCountView,
) {
    match view {
        SettlementSummaryView::Settlement {
            population,
            simulation_speed,
            unlock_count,
        } => (population, simulation_speed, unlock_count),
        other @ SettlementSummaryView::NoSettlement => {
            panic!("expected typed summary view, got {other:?}")
        }
    }
}

pub fn expect_settlement_stock(view: SettlementStockSummaryView) -> Vec<SettlementStockEntry> {
    match view {
        SettlementStockSummaryView::Settlement { stock } => stock,
        other @ SettlementStockSummaryView::NoSettlement => {
            panic!("expected typed stock view, got {other:?}")
        }
    }
}

pub fn expect_target_summary_economy(
    view: SettlementTargetSummaryView,
) -> SettlementEconomyDiagnostics {
    match view {
        SettlementTargetSummaryView::Economy(economy) => economy,
        other => panic!("expected typed economy view, got {other:?}"),
    }
}

pub fn fixture_food_diagnostics(
    fixture: &mut UiHudFixture,
) -> Option<crate::gameplay::read_model::diagnostics::FoodDiagnostics> {
    let settlement = fixture.settlement();
    let world = fixture.world_mut();
    ensure_ui_test_bootstrap(world);
    let mut system_state = SystemState::<
        crate::gameplay::read_model::diagnostics::EconomyDiagnosticsSnapshotQueries,
    >::new(world);
    let queries = system_state.get(world);
    collect_food_diagnostics(&queries, settlement)
}

pub fn text_for_binding(world: &mut World, binding: &str) -> String {
    world
        .query::<(&UiTextBinding, &Text)>()
        .iter(world)
        .find_map(|(text_binding, text)| {
            (text_binding.id.as_ref() == binding).then(|| text.0.clone())
        })
        .unwrap()
}

pub fn has_text_binding_widget(world: &mut World, binding: &str) -> bool {
    world
        .query::<&UiTextBinding>()
        .iter(world)
        .any(|text_binding| text_binding.id.as_ref() == binding)
}

pub fn visible_summary_stock_chip_resources(world: &mut World) -> Vec<ResourceId> {
    let strip_entity = world
        .query::<(Entity, &HudResourceChipStrip)>()
        .iter(world)
        .find_map(|(entity, strip)| {
            (strip.kind == ManagementResourceChipCollectionKind::StockSummary).then_some(entity)
        })
        .unwrap();
    resource_chip_resources_for_parent(world, strip_entity)
}

pub fn summary_stock_chip_text(world: &mut World, resource: ResourceId) -> String {
    let strip_entity = world
        .query::<(Entity, &HudResourceChipStrip)>()
        .iter(world)
        .find_map(|(entity, strip)| {
            (strip.kind == ManagementResourceChipCollectionKind::StockSummary).then_some(entity)
        })
        .unwrap();
    resource_chip_text_for_parent(world, strip_entity, resource)
}

fn resource_target_adjustment_row_entity(world: &mut World, resource: ResourceId) -> Entity {
    let value_text = world
        .query::<(Entity, &ManagementAdjustmentValueText)>()
        .iter(world)
        .find_map(|(entity, marker)| {
            (marker.0 == ManagementAdjustmentTarget::ResourceTarget(resource)).then_some(entity)
        })
        .unwrap();
    let controls = world.get::<ChildOf>(value_text).unwrap().parent();

    world.get::<ChildOf>(controls).unwrap().parent()
}

pub fn resource_target_adjustment_row_chip_resources(
    world: &mut World,
    resource: ResourceId,
) -> Vec<ResourceId> {
    let row = resource_target_adjustment_row_entity(world, resource);
    resource_chip_resources_for_parent(world, row)
}

pub fn resource_target_adjustment_row_chip_text(world: &mut World, resource: ResourceId) -> String {
    let row = resource_target_adjustment_row_entity(world, resource);
    resource_chip_text_for_parent(world, row, resource)
}

pub fn assert_active_management_panel(world: &World, expected: Option<&str>) {
    assert_eq!(
        world.resource::<ManagementPanelState>().active_panel(),
        expected,
    );
}

pub fn priority_adjust_button_entity(
    world: &mut World,
    category: WorkCategory,
    delta: i32,
) -> Entity {
    world
        .query::<(Entity, &ManagementAdjustmentButton)>()
        .iter(world)
        .find_map(|(entity, button)| {
            (button.target == ManagementAdjustmentTarget::Priority(category)
                && button.delta == delta)
                .then_some(entity)
        })
        .unwrap()
}

pub fn reserve_days_adjust_button_entity(world: &mut World, delta: i32) -> Entity {
    world
        .query::<(Entity, &ManagementAdjustmentButton)>()
        .iter(world)
        .find_map(|(entity, button)| {
            (button.target == ManagementAdjustmentTarget::ReserveDays && button.delta == delta)
                .then_some(entity)
        })
        .unwrap()
}

pub fn birth_reserve_days_adjust_button_entity(world: &mut World, delta: i32) -> Entity {
    world
        .query::<(Entity, &ManagementAdjustmentButton)>()
        .iter(world)
        .find_map(|(entity, button)| {
            (button.target == ManagementAdjustmentTarget::BirthReserveDays && button.delta == delta)
                .then_some(entity)
        })
        .unwrap()
}

pub fn resource_target_adjust_button_entity(
    world: &mut World,
    resource: ResourceId,
    delta: i32,
) -> Entity {
    world
        .query::<(Entity, &ManagementAdjustmentButton)>()
        .iter(world)
        .find_map(|(entity, button)| {
            (button.target == ManagementAdjustmentTarget::ResourceTarget(resource)
                && button.delta == delta)
                .then_some(entity)
        })
        .unwrap()
}

pub fn management_overlay_close_button_entity(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<ManagementOverlayCloseButton>>()
        .single(world)
        .unwrap()
}

pub fn management_overlay_host_entity(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<ManagementOverlayHost>>()
        .single(world)
        .unwrap()
}

pub fn management_overlay_scrollable_column_entity(world: &mut World) -> Entity {
    fn is_management_overlay_descendant(world: &World, mut entity: Entity) -> bool {
        while let Some(parent) = world.get::<ChildOf>(entity) {
            let next = parent.parent();
            if world.get::<ManagementOverlayRoot>(next).is_some() {
                return true;
            }
            entity = next;
        }
        false
    }

    world
        .query_filtered::<Entity, With<ScrollableHudColumn>>()
        .iter(world)
        .find(|entity| is_management_overlay_descendant(world, *entity))
        .unwrap()
}

fn resource_chip_resources_for_parent(world: &World, parent: Entity) -> Vec<ResourceId> {
    let mut resources = Vec::new();
    collect_visible_resource_chips(world, parent, &mut resources);
    resources
}

pub fn target_summary_document_root(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<crate::gameplay::ui::hud::TargetSummaryDocumentWidgetRoot>>()
        .single(world)
        .unwrap()
}

pub fn target_summary_document_chip_resources(world: &mut World) -> Vec<ResourceId> {
    let root = target_summary_document_root(world);
    resource_chip_resources_for_parent(world, root)
}

pub fn build_action_material_chip_resources(
    world: &mut World,
    building: crate::gameplay::construction::prelude::BuildingContentId,
) -> Vec<ResourceId> {
    let button = build_action_button_entity(world, building);
    resource_chip_resources_for_parent(world, button)
}

pub fn build_action_material_chip_text(
    world: &mut World,
    building: crate::gameplay::construction::prelude::BuildingContentId,
    resource: ResourceId,
) -> String {
    let button = build_action_button_entity(world, building);
    resource_chip_text_for_parent(world, button, resource)
}

fn collect_visible_resource_chips(world: &World, entity: Entity, resources: &mut Vec<ResourceId>) {
    let Some(children) = world.get::<Children>(entity) else {
        return;
    };

    for child in children.iter() {
        if let (Some(chip), Some(node)) = (
            world.get::<HudResourceChip>(child),
            world.get::<Node>(child),
        ) && node.display != Display::None
        {
            resources.push(chip.resource);
        }
        collect_visible_resource_chips(world, child, resources);
    }
}

fn resource_chip_text_for_parent(world: &World, parent: Entity, resource: ResourceId) -> String {
    let chip_entity =
        find_visible_resource_chip_entity(world, parent, resource).expect("expected resource chip");
    let children = world.get::<Children>(chip_entity).unwrap();

    children
        .iter()
        .find_map(|child| {
            world
                .get::<HudResourceChipText>(child)
                .and_then(|_| world.get::<Text>(child).map(|text| text.0.clone()))
        })
        .unwrap()
}

fn find_visible_resource_chip_entity(
    world: &World,
    entity: Entity,
    resource: ResourceId,
) -> Option<Entity> {
    let children = world.get::<Children>(entity)?;

    for child in children.iter() {
        if let (Some(chip), Some(node)) = (
            world.get::<HudResourceChip>(child),
            world.get::<Node>(child),
        ) && chip.resource == resource
            && node.display != Display::None
        {
            return Some(child);
        }
        if let Some(found) = find_visible_resource_chip_entity(world, child, resource) {
            return Some(found);
        }
    }

    None
}
