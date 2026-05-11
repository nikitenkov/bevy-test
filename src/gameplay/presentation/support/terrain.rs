use bevy::asset::RenderAssetUsages;
use bevy::color::LinearRgba;
use bevy::mesh::Indices;

use bevy::render::render_resource::PrimitiveTopology;

use super::shared::{i32_to_f32, u32_to_f32};
use crate::gameplay::world::{
    ExplorationPresentationMode, GridPosition, TerrainRegistry, TerrainSurfaceDescriptor,
    TerrainSurfaceKind, WorldExplorationRead,
};
use crate::prelude::*;

const TERRAIN_SURFACE_APRON_SHELF_CELLS: f32 = 6.0;
const TERRAIN_SURFACE_APRON_DEPTH: f32 = 18.0;
const TERRAIN_SURFACE_APRON_CONTOUR_DEPTH: f32 = 2.4;
const TERRAIN_SURFACE_NORMAL_SAMPLE_STEP: f32 = 0.5;

pub const TERRAIN_SURFACE_APRON_CELLS: i32 = 36;

pub fn terrain_surface_mesh(
    surface: &TerrainSurfaceDescriptor,
    terrain_registry: &TerrainRegistry,
) -> Mesh {
    terrain_surface_mesh_with_exploration(
        surface,
        terrain_registry,
        WorldExplorationRead::legacy_full_visibility_for_tests(surface.dimensions()),
        ExplorationPresentationMode::Normal,
    )
}

pub fn terrain_surface_mesh_with_exploration(
    surface: &TerrainSurfaceDescriptor,
    terrain_registry: &TerrainRegistry,
    exploration: WorldExplorationRead<'_>,
    mode: ExplorationPresentationMode,
) -> Mesh {
    let mut mesh = terrain_surface_topology(surface);
    terrain_surface_coloring(surface, terrain_registry, exploration, mode, &mut mesh);
    mesh
}

pub fn terrain_surface_topology(surface: &TerrainSurfaceDescriptor) -> Mesh {
    let dimensions = surface.dimensions();
    let min_x = -TERRAIN_SURFACE_APRON_CELLS;
    let min_y = -TERRAIN_SURFACE_APRON_CELLS;
    let max_x = i32::try_from(dimensions.x).unwrap_or_default() + TERRAIN_SURFACE_APRON_CELLS;
    let max_y = i32::try_from(dimensions.y).unwrap_or_default() + TERRAIN_SURFACE_APRON_CELLS;
    let quad_count = usize::try_from(max_x.saturating_sub(min_x))
        .unwrap_or_default()
        .saturating_mul(usize::try_from(max_y.saturating_sub(min_y)).unwrap_or_default());
    let mut positions = Vec::with_capacity(quad_count.saturating_mul(4));
    let mut normals = Vec::with_capacity(quad_count.saturating_mul(4));
    let mut indices = Vec::with_capacity(quad_count.saturating_mul(6));

    for y in min_y..max_y {
        for x in min_x..max_x {
            let base = u32::try_from(positions.len()).unwrap_or_default();
            let cell_origin = Vec2::new(i32_to_f32(x), i32_to_f32(y));
            let quad_vertices = [
                cell_origin,
                cell_origin + Vec2::new(1.0, 0.0),
                cell_origin + Vec2::new(1.0, 1.0),
                cell_origin + Vec2::new(0.0, 1.0),
            ];
            positions.extend(
                quad_vertices
                    .iter()
                    .copied()
                    .map(|vertex| terrain_surface_vertex_position(surface, vertex)),
            );
            normals.extend(
                quad_vertices
                    .iter()
                    .copied()
                    .map(|vertex| terrain_surface_vertex_normal(surface, vertex)),
            );
            indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

pub fn terrain_surface_coloring(
    surface: &TerrainSurfaceDescriptor,
    terrain_registry: &TerrainRegistry,
    exploration: WorldExplorationRead<'_>,
    mode: ExplorationPresentationMode,
    mesh: &mut Mesh,
) {
    let dimensions = surface.dimensions();
    let min_x = -TERRAIN_SURFACE_APRON_CELLS;
    let min_y = -TERRAIN_SURFACE_APRON_CELLS;
    let max_x = i32::try_from(dimensions.x).unwrap_or_default() + TERRAIN_SURFACE_APRON_CELLS;
    let max_y = i32::try_from(dimensions.y).unwrap_or_default() + TERRAIN_SURFACE_APRON_CELLS;
    let quad_count = usize::try_from(max_x.saturating_sub(min_x))
        .unwrap_or_default()
        .saturating_mul(usize::try_from(max_y.saturating_sub(min_y)).unwrap_or_default());
    let mut colors = Vec::with_capacity(quad_count.saturating_mul(4));

    for y in min_y..max_y {
        for x in min_x..max_x {
            let cell = IVec2::new(x, y);
            colors.extend_from_slice(&terrain_surface_quad_vertex_colors(
                surface,
                terrain_registry,
                exploration,
                mode,
                cell,
            ));
        }
    }

    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
}

pub fn terrain_surface_color(
    kind: TerrainSurfaceKind,
    terrain_registry: &TerrainRegistry,
) -> [f32; 4] {
    match kind {
        TerrainSurfaceKind::Ground => linear_color(Color::srgb(0.22, 0.25, 0.23)),
        TerrainSurfaceKind::StarterClearing => linear_color(Color::srgb(0.26, 0.28, 0.24)),
        TerrainSurfaceKind::Feature(kind) => {
            linear_srgb_color(terrain_registry.surface(kind).top_color_srgb())
        }
    }
}

fn terrain_surface_quad_vertex_colors(
    surface: &TerrainSurfaceDescriptor,
    terrain_registry: &TerrainRegistry,
    exploration: WorldExplorationRead<'_>,
    mode: ExplorationPresentationMode,
    cell: IVec2,
) -> [[f32; 4]; 4] {
    let inside_map = cell.x >= 0
        && cell.y >= 0
        && u32::try_from(cell.x)
            .ok()
            .is_some_and(|x| x < surface.dimensions().x)
        && u32::try_from(cell.y)
            .ok()
            .is_some_and(|y| y < surface.dimensions().y);

    if inside_map {
        let position = GridPosition(cell);
        let kind = surface
            .kind_at(GridPosition(cell))
            .unwrap_or(TerrainSurfaceKind::Ground);
        let color = if exploration.is_cell_discovered(position) {
            terrain_surface_color(kind, terrain_registry)
        } else {
            terrain_surface_undiscovered_color(kind, terrain_registry, mode)
        };
        return [color; 4];
    }

    let cell_origin = Vec2::new(i32_to_f32(cell.x), i32_to_f32(cell.y));
    [
        terrain_surface_apron_vertex_color(surface, terrain_registry, cell_origin),
        terrain_surface_apron_vertex_color(
            surface,
            terrain_registry,
            cell_origin + Vec2::new(1.0, 0.0),
        ),
        terrain_surface_apron_vertex_color(
            surface,
            terrain_registry,
            cell_origin + Vec2::new(1.0, 1.0),
        ),
        terrain_surface_apron_vertex_color(
            surface,
            terrain_registry,
            cell_origin + Vec2::new(0.0, 1.0),
        ),
    ]
}

fn terrain_surface_undiscovered_color(
    kind: TerrainSurfaceKind,
    terrain_registry: &TerrainRegistry,
    mode: ExplorationPresentationMode,
) -> [f32; 4] {
    let base = terrain_surface_color(kind, terrain_registry);
    match mode {
        ExplorationPresentationMode::Normal => {
            terrain_surface_color_lerp(base, linear_color(Color::srgb(0.02, 0.03, 0.04)), 0.94)
        }
        ExplorationPresentationMode::DebugFullVision => terrain_surface_color_lerp(
            base,
            linear_color(Color::srgba(0.48, 0.56, 0.66, 0.34)),
            0.62,
        ),
    }
}

fn terrain_surface_apron_vertex_color(
    surface: &TerrainSurfaceDescriptor,
    terrain_registry: &TerrainRegistry,
    vertex: Vec2,
) -> [f32; 4] {
    let distance = terrain_surface_apron_distance(surface, vertex);
    let sample = terrain_surface_clamped_sample_vertex(surface, vertex);
    let sampled_kind = surface
        .kind_at(GridPosition::new(
            floor_to_grid_coordinate(sample.x),
            floor_to_grid_coordinate(sample.y),
        ))
        .unwrap_or(TerrainSurfaceKind::Ground);
    let lowland = terrain_surface_color_lerp(
        terrain_surface_color(sampled_kind, terrain_registry),
        terrain_surface_apron_lowland_color(sampled_kind, terrain_registry),
        smoothstep01((distance / i32_to_f32(TERRAIN_SURFACE_APRON_CELLS)).clamp(0.0, 1.0)),
    );
    terrain_surface_color_lerp(
        lowland,
        terrain_surface_horizon_color(),
        terrain_surface_apron_progress(distance),
    )
}

fn terrain_surface_vertex_position(surface: &TerrainSurfaceDescriptor, vertex: Vec2) -> [f32; 3] {
    [
        vertex.x,
        terrain_surface_vertex_height(surface, vertex),
        vertex.y,
    ]
}

fn terrain_surface_vertex_normal(surface: &TerrainSurfaceDescriptor, vertex: Vec2) -> [f32; 3] {
    let step = TERRAIN_SURFACE_NORMAL_SAMPLE_STEP;
    let slope_x = terrain_surface_vertex_height(surface, vertex + Vec2::X * step)
        - terrain_surface_vertex_height(surface, vertex - Vec2::X * step);
    let slope_y = terrain_surface_vertex_height(surface, vertex + Vec2::Y * step)
        - terrain_surface_vertex_height(surface, vertex - Vec2::Y * step);
    let normal = Vec3::new(-slope_x, step * 2.0, -slope_y).normalize_or_zero();
    [normal.x, normal.y, normal.z]
}

fn terrain_surface_vertex_height(surface: &TerrainSurfaceDescriptor, vertex: Vec2) -> f32 {
    let distance = terrain_surface_apron_distance(surface, vertex);
    if distance <= f32::EPSILON {
        return 0.0;
    }

    let apron_progress = terrain_surface_apron_progress(distance);
    let contour_depth = terrain_surface_apron_contour(vertex) * apron_progress;
    -TERRAIN_SURFACE_APRON_DEPTH.mul_add(
        apron_progress,
        TERRAIN_SURFACE_APRON_CONTOUR_DEPTH * contour_depth,
    )
}

fn terrain_surface_apron_distance(surface: &TerrainSurfaceDescriptor, vertex: Vec2) -> f32 {
    terrain_surface_apron_outside_offset(surface, vertex).length()
}

fn terrain_surface_apron_outside_offset(surface: &TerrainSurfaceDescriptor, vertex: Vec2) -> Vec2 {
    let dimensions = surface.dimensions();
    let max = Vec2::new(u32_to_f32(dimensions.x), u32_to_f32(dimensions.y));
    vertex - vertex.clamp(Vec2::ZERO, max)
}

fn terrain_surface_clamped_sample_vertex(surface: &TerrainSurfaceDescriptor, vertex: Vec2) -> Vec2 {
    let dimensions = surface.dimensions();
    let max = Vec2::new(u32_to_f32(dimensions.x), u32_to_f32(dimensions.y));
    let clamped = vertex.clamp(Vec2::ZERO, max);
    Vec2::new(
        clamped.x.clamp(0.0, (max.x - 0.001).max(0.0)),
        clamped.y.clamp(0.0, (max.y - 0.001).max(0.0)),
    )
}

fn terrain_surface_apron_progress(distance: f32) -> f32 {
    let falloff_distance =
        (i32_to_f32(TERRAIN_SURFACE_APRON_CELLS) - TERRAIN_SURFACE_APRON_SHELF_CELLS).max(1.0);
    smoothstep01(
        ((distance - TERRAIN_SURFACE_APRON_SHELF_CELLS) / falloff_distance).clamp(0.0, 1.0),
    )
}

fn terrain_surface_apron_contour(vertex: Vec2) -> f32 {
    let large_wave = (vertex.x * 0.11)
        .sin()
        .mul_add(0.32, (vertex.y * 0.09).cos() * 0.18);
    let diagonal_wave = vertex.x.mul_add(0.07, vertex.y * 0.13).sin() * 0.24;
    (0.52 + large_wave + diagonal_wave).clamp(0.0, 1.0)
}

fn terrain_surface_apron_lowland_color(
    kind: TerrainSurfaceKind,
    terrain_registry: &TerrainRegistry,
) -> [f32; 4] {
    match kind {
        TerrainSurfaceKind::Ground => linear_color(Color::srgb(0.17, 0.19, 0.17)),
        TerrainSurfaceKind::StarterClearing => linear_color(Color::srgb(0.19, 0.20, 0.18)),
        TerrainSurfaceKind::Feature(kind) => {
            linear_srgb_color(terrain_registry.surface(kind).lowland_color_srgb())
        }
    }
}

fn terrain_surface_horizon_color() -> [f32; 4] {
    linear_color(Color::srgb(0.08, 0.10, 0.14))
}

fn terrain_surface_color_lerp(from: [f32; 4], to: [f32; 4], t: f32) -> [f32; 4] {
    [
        (to[0] - from[0]).mul_add(t, from[0]),
        (to[1] - from[1]).mul_add(t, from[1]),
        (to[2] - from[2]).mul_add(t, from[2]),
        (to[3] - from[3]).mul_add(t, from[3]),
    ]
}

fn linear_color(color: Color) -> [f32; 4] {
    LinearRgba::from(color).to_f32_array()
}

fn linear_srgb_color(color: [f32; 3]) -> [f32; 4] {
    linear_color(Color::srgb(color[0], color[1], color[2]))
}

fn smoothstep01(value: f32) -> f32 {
    value * value * 2.0f32.mul_add(-value, 3.0)
}

// Terrain surface sampling is clamped to the authored map rectangle before flooring, so this
// conversion stays within the small grid-coordinate ranges used by the handcrafted map.
#[allow(clippy::cast_possible_truncation)]
#[allow(clippy::missing_const_for_fn)]
fn floor_to_grid_coordinate(value: f32) -> i32 {
    value.floor() as i32
}
