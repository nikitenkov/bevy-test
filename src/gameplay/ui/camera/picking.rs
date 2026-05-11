use bevy::picking::pointer::PointerMap;

use super::*;
use crate::gameplay::presentation::runtime::WorldSelectionPickTarget;
use crate::gameplay::presentation::support::GroundPickProjectionQueries;

pub fn pick_entity_at_pointer_mesh_hit(
    pointer_map: Option<&PointerMap>,
    pointer_interactions: &Query<&PointerInteraction>,
    selection_targets: &Query<&WorldSelectionPickTarget>,
) -> Option<Entity> {
    let pointer_map = pointer_map?;
    let mouse_pointer = pointer_map.get_entity(PointerId::Mouse)?;
    let interaction = pointer_interactions.get(mouse_pointer).ok()?;
    pick_entity_from_mesh_hits(
        selection_targets,
        interaction.iter().map(|(entity, hit)| (*entity, hit.depth)),
    )
}

pub fn pick_entity_from_mesh_hits(
    selection_targets: &Query<&WorldSelectionPickTarget>,
    hits: impl IntoIterator<Item = (Entity, f32)>,
) -> Option<Entity> {
    let mut best: Option<(u8, f32, Entity)> = None;

    for (entity, depth) in hits {
        let Ok(selection_target) = selection_targets.get(entity) else {
            continue;
        };
        best = Some(best_selection(
            best,
            (
                selection_target.priority.rank(),
                depth,
                selection_target.target,
            ),
        ));
    }

    best.map(|(_, _, entity)| entity)
}

pub fn pick_entity_at_ground_position(
    projection: &GroundPickProjectionQueries,
    navigation: &NavigationGrid,
    point: Vec2,
) -> Option<Entity> {
    let cell = navigation.world_to_cell(point);
    let mut best: Option<(u8, f32, Entity)> = None;

    for candidate in projection.collect_candidates() {
        if let Some(distance) = candidate.geometry.distance_if_hit(point, cell) {
            best = Some(best_selection(
                best,
                (candidate.priority, distance, candidate.entity),
            ));
        }
    }

    best.map(|(_, _, entity)| entity)
}

fn best_selection(
    current: Option<(u8, f32, Entity)>,
    candidate: (u8, f32, Entity),
) -> (u8, f32, Entity) {
    match current {
        None => candidate,
        Some(existing) if (candidate.0, candidate.1) < (existing.0, existing.1) => candidate,
        Some(existing) => existing,
    }
}

#[cfg(test)]
#[path = "../tests/camera/picking.rs"]
mod tests;
