use super::*;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::world::bootstrap::opening_frame_focus_points;
use crate::gameplay::world::{
    SelectedStartVariantDiagnostics, TerrainFixture, TerrainKind, TerrainRegistry,
};

#[derive(Debug, Clone, PartialEq)]
pub struct OpeningCameraTargets {
    pub points_of_interest: Vec<Vec2>,
    pub starter_clearing: Option<GridRect>,
    pub map_dimensions: Option<MapDimensions>,
}

#[derive(SystemParam)]
pub struct OpeningCameraTargetSource<'w, 's> {
    pub construction_catalog: Res<'w, ConstructionCatalog>,
    pub start_variant_diagnostics: Option<Res<'w, SelectedStartVariantDiagnostics>>,
    pub terrain_registry: Option<Res<'w, TerrainRegistry>>,
    pub map_dimensions: Option<Single<'w, 's, &'static MapDimensions, With<WorldMap>>>,
    pub starter_clearing: Option<Single<'w, 's, &'static GridRect, With<StarterClearing>>>,
    pub settlement_positions: Query<'w, 's, &'static GridPosition>,
    pub terrain_features:
        Query<'w, 's, (&'static TerrainKind, &'static GridRect), With<TerrainFixture>>,
    pub buildings: Query<'w, 's, (&'static Building, &'static GridPosition), With<Building>>,
    pub sites:
        Query<'w, 's, (&'static ConstructionTarget, &'static GridPosition), With<ConstructionSite>>,
    pub starter_stashes: Query<'w, 's, &'static GridPosition, With<StarterStash>>,
    pub resource_nodes: Query<'w, 's, &'static GridPosition, With<ResourceNode>>,
}

#[derive(SystemParam)]
pub struct CameraRuntimeView<'w, 's> {
    pub windows: Option<Single<'w, 's, &'static Window, With<PrimaryWindow>>>,
    pub map_dimensions: Option<Single<'w, 's, &'static MapDimensions, With<WorldMap>>>,
}

pub fn opening_camera_targets(
    frame: &UiFrameReadModel,
    camera_world: OpeningCameraTargetSource<'_, '_>,
) -> OpeningCameraTargets {
    let terrain_registry = camera_world
        .terrain_registry
        .as_deref()
        .unwrap_or_else(|| TerrainRegistry::shared());
    let map_dimensions = camera_world.map_dimensions.map(|map| *map.into_inner());
    let starter_clearing = camera_world
        .starter_clearing
        .map(|clearing| *clearing.into_inner());
    let settlement_position = frame
        .active_settlement
        .map(|context| context.entity())
        .and_then(|entity| camera_world.settlement_positions.get(entity).ok().copied());
    let mut points_of_interest = opening_view_points(
        &camera_world.construction_catalog,
        settlement_position,
        &camera_world.buildings,
        &camera_world.sites,
        &camera_world.starter_stashes,
        &camera_world.resource_nodes,
    );
    let mut used_procedural_frame = false;
    if let Some(procedural_points) =
        procedural_opening_view_points(camera_world.start_variant_diagnostics.as_deref())
    {
        points_of_interest.extend(procedural_points);
        used_procedural_frame = true;
    }
    let terrain_features = camera_world
        .terrain_features
        .iter()
        .map(|(kind, rect)| (*kind, *rect))
        .collect::<Vec<_>>();
    if !used_procedural_frame
        && let Some(river_point) =
            opening_river_view_point(starter_clearing, &terrain_features, terrain_registry)
    {
        points_of_interest.push(river_point);
    }

    OpeningCameraTargets {
        points_of_interest,
        starter_clearing,
        map_dimensions,
    }
}

pub fn opening_view_points(
    construction_catalog: &ConstructionCatalog,
    settlement_position: Option<GridPosition>,
    buildings: &Query<(&Building, &GridPosition), With<Building>>,
    sites: &Query<(&ConstructionTarget, &GridPosition), With<ConstructionSite>>,
    starter_stashes: &Query<&GridPosition, With<StarterStash>>,
    resource_nodes: &Query<&GridPosition, With<ResourceNode>>,
) -> Vec<Vec2> {
    let mut points = Vec::new();

    for (building, position) in buildings.iter() {
        points.push(footprint_center(
            construction_catalog,
            building.content_id(),
            *position,
        ));
    }

    for (target, position) in sites.iter() {
        points.push(footprint_center(construction_catalog, &target.0, *position));
    }

    for position in starter_stashes.iter() {
        points.push(grid_cell_center(*position));
    }

    if let Some(settlement_position) = settlement_position
        && let Some(position) = resource_nodes
            .iter()
            .min_by_key(|position| position.manhattan_distance(settlement_position))
    {
        points.push(grid_cell_center(*position));
    }

    points
}

pub fn procedural_opening_view_points(
    start_variant_diagnostics: Option<&SelectedStartVariantDiagnostics>,
) -> Option<Vec<Vec2>> {
    let opening_frame = start_variant_diagnostics?
        .generation_provenance
        .as_ref()?
        .resolved_details
        .opening_frame
        .as_ref()?;
    let mut points = opening_frame_focus_points(opening_frame).collect::<Vec<_>>();
    points.sort_unstable_by(|left, right| {
        left.y.total_cmp(&right.y).then(left.x.total_cmp(&right.x))
    });
    points.dedup();
    Some(points)
}

pub fn opening_river_view_point(
    starter_clearing: Option<GridRect>,
    terrain_features: &[(TerrainKind, GridRect)],
    terrain_registry: &TerrainRegistry,
) -> Option<Vec2> {
    let clearing = starter_clearing?;
    let clearing_center = rect_center(clearing);

    terrain_features
        .iter()
        .filter(|(kind, _rect)| terrain_registry.is_water(*kind))
        .filter_map(|(_kind, rect)| {
            let gap_distance = rect_gap_distance(clearing, *rect);
            let point = nearest_rect_point(*rect, clearing_center);
            (gap_distance <= 10.0).then_some((point, point.distance(clearing_center)))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(point, _distance)| point)
}

pub fn point_bounds(points: &[Vec2]) -> Option<(Vec2, Vec2)> {
    let first = *points.first()?;
    let mut min = first;
    let mut max = first;

    for point in &points[1..] {
        min = min.min(*point);
        max = max.max(*point);
    }

    Some((min, max))
}

pub fn rect_center(rect: GridRect) -> Vec2 {
    Vec2::new(
        i32_to_f32(rect.min.x) + u32_to_f32(rect.size.x) / 2.0,
        i32_to_f32(rect.min.y) + u32_to_f32(rect.size.y) / 2.0,
    )
}

pub fn rect_corner_points(rect: GridRect) -> [Vec2; 4] {
    let max = rect.max_exclusive();
    [
        grid_cell_center(GridPosition::new(rect.min.x, rect.min.y)),
        grid_cell_center(GridPosition::new(max.x - 1, rect.min.y)),
        grid_cell_center(GridPosition::new(rect.min.x, max.y - 1)),
        grid_cell_center(GridPosition::new(max.x - 1, max.y - 1)),
    ]
}

fn nearest_rect_point(rect: GridRect, target: Vec2) -> Vec2 {
    let max = rect.max_exclusive();

    Vec2::new(
        target
            .x
            .clamp(i32_to_f32(rect.min.x) + 0.5, i32_to_f32(max.x) - 0.5),
        target
            .y
            .clamp(i32_to_f32(rect.min.y) + 0.5, i32_to_f32(max.y) - 0.5),
    )
}

fn rect_gap_distance(left: GridRect, right: GridRect) -> f32 {
    let left_max = left.max_exclusive();
    let right_max = right.max_exclusive();
    let gap_x = if left_max.x <= right.min.x {
        right.min.x - left_max.x
    } else if right_max.x <= left.min.x {
        left.min.x - right_max.x
    } else {
        0
    };
    let gap_y = if left_max.y <= right.min.y {
        right.min.y - left_max.y
    } else if right_max.y <= left.min.y {
        left.min.y - right_max.y
    } else {
        0
    };

    Vec2::new(i32_to_f32(gap_x), i32_to_f32(gap_y)).length()
}

pub fn grid_cell_center(position: GridPosition) -> Vec2 {
    grid_to_vec2(position)
}

#[allow(clippy::cast_precision_loss)]
pub const fn i32_to_f32(value: i32) -> f32 {
    value as f32
}
