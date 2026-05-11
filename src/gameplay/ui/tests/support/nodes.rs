use super::*;

pub fn ui_node_bounds(world: &mut World, entity: Entity) -> HudBounds {
    let mut query = world.query::<(&ComputedNode, &bevy::ui::UiGlobalTransform)>();
    let (computed_node, transform) = query.get(world, entity).unwrap();
    let logical_center =
        transform.to_scale_angle_translation().2 * computed_node.inverse_scale_factor();
    let logical_half_size = computed_node.size() * computed_node.inverse_scale_factor() * 0.5;

    HudBounds::new(
        logical_center - logical_half_size,
        logical_center + logical_half_size,
    )
}
