use super::support::*;

#[test]
fn terrain_surface_mesh_extends_past_the_playable_bounds() {
    let terrain_registry = TerrainRegistry::shared();
    let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
        MapDimensions::new(32, 24, 1),
        Some(GridRect::new(7, 8, 11, 8)),
        &[],
        terrain_registry,
    );
    let mesh = terrain_surface_mesh(&descriptor, terrain_registry);
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("terrain surface mesh should contain positions");
    };

    let min = positions
        .iter()
        .fold(Vec3::splat(f32::INFINITY), |min, [x, y, z]| {
            min.min(Vec3::new(*x, *y, *z))
        });
    let max = positions
        .iter()
        .fold(Vec3::splat(f32::NEG_INFINITY), |max, [x, y, z]| {
            max.max(Vec3::new(*x, *y, *z))
        });

    assert_scalar_eq(min.x, -36.0);
    assert_scalar_eq(min.z, -36.0);
    assert_scalar_eq(max.x, 68.0);
    assert_scalar_eq(max.z, 60.0);
    assert!(min.y < -18.0);
    assert_scalar_eq(max.y, 0.0);
}

#[test]
fn terrain_surface_mesh_keeps_the_playable_area_flat_but_drops_the_outer_apron() {
    let terrain_registry = TerrainRegistry::shared();
    let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
        MapDimensions::new(8, 6, 1),
        Some(GridRect::new(2, 2, 2, 2)),
        &[],
        terrain_registry,
    );
    let mesh = terrain_surface_mesh(&descriptor, terrain_registry);
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("terrain surface mesh should contain positions");
    };

    assert_quad_height_range_eq(
        mesh_quad_heights(positions, descriptor.dimensions(), 2, 2),
        0.0,
        0.0,
    );

    let far_apron = mesh_quad_heights(positions, descriptor.dimensions(), -30, -30);
    assert!(far_apron.iter().all(|height| *height < -12.0));

    let near_apron = mesh_quad_heights(positions, descriptor.dimensions(), -2, 2);
    assert!(near_apron.iter().all(|height| height.abs() < f32::EPSILON));
}

#[test]
fn terrain_surface_mesh_colors_cells_from_the_unified_surface_descriptor() {
    let terrain_registry = TerrainRegistry::shared();
    let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
        MapDimensions::new(4, 4, 1),
        Some(GridRect::new(1, 1, 2, 2)),
        &[(terrain_registry.water(), GridRect::new(3, 0, 1, 1))],
        terrain_registry,
    );
    let mesh = terrain_surface_mesh(&descriptor, terrain_registry);
    let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("terrain surface mesh should contain vertex colors");
    };

    assert_color_eq(
        mesh_quad_color(colors, descriptor.dimensions(), 0, 0),
        terrain_surface_color(TerrainSurfaceKind::Ground, terrain_registry),
    );
    assert_color_eq(
        mesh_quad_color(colors, descriptor.dimensions(), 1, 1),
        terrain_surface_color(TerrainSurfaceKind::StarterClearing, terrain_registry),
    );
    assert_color_eq(
        mesh_quad_color(colors, descriptor.dimensions(), 3, 0),
        terrain_surface_color(
            TerrainSurfaceKind::Feature(terrain_registry.water()),
            terrain_registry,
        ),
    );
}

#[test]
fn terrain_surface_mesh_obscures_undiscovered_cells_in_normal_mode() {
    let terrain_registry = TerrainRegistry::shared();
    let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
        MapDimensions::new(4, 4, 1),
        Some(GridRect::new(1, 1, 2, 2)),
        &[(terrain_registry.water(), GridRect::new(3, 0, 1, 1))],
        terrain_registry,
    );
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(descriptor.dimensions());
    exploration.set_cell_discovered(GridPosition::new(1, 1));
    let mesh = terrain_surface_mesh_with_exploration(
        &descriptor,
        terrain_registry,
        WorldExplorationRead::from_state(&exploration),
        ExplorationPresentationMode::Normal,
    );
    let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("terrain surface mesh should contain vertex colors");
    };

    assert_color_eq(
        mesh_quad_color(&colors, descriptor.dimensions(), 1, 1),
        terrain_surface_color(TerrainSurfaceKind::StarterClearing, terrain_registry),
    );
    let undiscovered = mesh_quad_color(&colors, descriptor.dimensions(), 0, 0);
    let discovered = terrain_surface_color(TerrainSurfaceKind::Ground, terrain_registry);
    assert!(undiscovered[0] < discovered[0]);
    assert!(undiscovered[1] < discovered[1]);
    assert!(undiscovered[2] < discovered[2]);
    assert_scalar_eq(undiscovered[3], 1.0);
}

#[test]
fn terrain_surface_mesh_ghosts_undiscovered_cells_in_debug_full_vision() {
    let terrain_registry = TerrainRegistry::shared();
    let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
        MapDimensions::new(4, 4, 1),
        None,
        &[(terrain_registry.water(), GridRect::new(2, 1, 1, 1))],
        terrain_registry,
    );
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(descriptor.dimensions());
    exploration.set_cell_discovered(GridPosition::new(0, 0));
    let mesh = terrain_surface_mesh_with_exploration(
        &descriptor,
        terrain_registry,
        WorldExplorationRead::from_state(&exploration),
        ExplorationPresentationMode::DebugFullVision,
    );
    let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("terrain surface mesh should contain vertex colors");
    };

    let undiscovered = mesh_quad_color(&colors, descriptor.dimensions(), 2, 1);
    let visible = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.water()),
        terrain_registry,
    );
    assert!(undiscovered[3] < 1.0);
    assert!(undiscovered[0] > 0.0);
    assert!(undiscovered != visible);
}

#[test]
fn terrain_surface_mesh_keeps_edge_biome_color_hints_outside_the_map() {
    let terrain_registry = TerrainRegistry::shared();
    let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
        MapDimensions::new(4, 4, 1),
        Some(GridRect::new(1, 1, 2, 2)),
        &[(terrain_registry.water(), GridRect::new(3, 0, 1, 1))],
        terrain_registry,
    );
    let mesh = terrain_surface_mesh(&descriptor, terrain_registry);
    let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("terrain surface mesh should contain vertex colors");
    };

    let outside_ground = mesh_quad_color(colors, descriptor.dimensions(), -4, 1);
    let outside_water = mesh_quad_color(colors, descriptor.dimensions(), 4, 0);

    assert!(outside_ground[1] > outside_ground[2]);
    assert!(outside_water[2] > outside_water[1]);
    let delta = outside_ground
        .into_iter()
        .zip(outside_water)
        .map(|(ground, water)| (ground - water).abs())
        .fold(0.0, f32::max);
    assert!(delta > 0.01);
}

#[test]
fn terrain_surface_mesh_distinguishes_marsh_pond_and_lake_colors() {
    let terrain_registry = TerrainRegistry::shared();

    let marsh = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.marsh()),
        terrain_registry,
    );
    let pond = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.pond()),
        terrain_registry,
    );
    let lake = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.lake()),
        terrain_registry,
    );

    assert_ne!(marsh, pond);
    assert_ne!(marsh, lake);
    assert_ne!(pond, lake);
}

#[test]
fn terrain_surface_mesh_distinguishes_highland_and_boundary_colors() {
    let terrain_registry = TerrainRegistry::shared();

    let ridge = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.ridge()),
        terrain_registry,
    );
    let shelf = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.shelf()),
        terrain_registry,
    );
    let pass = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.pass()),
        terrain_registry,
    );
    let boundary_bluff = terrain_surface_color(
        TerrainSurfaceKind::Feature(terrain_registry.boundary_bluff()),
        terrain_registry,
    );

    assert_ne!(ridge, shelf);
    assert_ne!(ridge, pass);
    assert_ne!(ridge, boundary_bluff);
    assert_ne!(shelf, pass);
    assert_ne!(shelf, boundary_bluff);
    assert_ne!(pass, boundary_bluff);
}

#[test]
fn bootstrapped_world_surface_descriptor_classifies_authored_regions_coherently() {
    let terrain_registry = TerrainRegistry::shared();
    let mut app = bootstrapped_gameplay_app();
    let descriptor = terrain_surface_descriptor_from_world(app.world_mut()).unwrap();

    assert_eq!(descriptor.dimensions(), UVec2::new(126, 89));
    assert_eq!(
        descriptor.starter_clearing(),
        Some(GridRect::new(49, 37, 15, 10))
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(54, 42)),
        Some(TerrainSurfaceKind::StarterClearing)
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(46, 40)),
        Some(TerrainSurfaceKind::Feature(terrain_registry.water()))
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(69, 42)),
        Some(TerrainSurfaceKind::Feature(terrain_registry.dense_forest()))
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(12, 13)),
        Some(TerrainSurfaceKind::Feature(terrain_registry.marsh()))
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(92, 13)),
        Some(TerrainSurfaceKind::Feature(terrain_registry.lake()))
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(22, 68)),
        Some(TerrainSurfaceKind::Feature(terrain_registry.pond()))
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(78, 46)),
        Some(TerrainSurfaceKind::Feature(terrain_registry.ridge()))
    );
    assert_eq!(
        descriptor.kind_at(GridPosition::new(110, 12)),
        Some(TerrainSurfaceKind::Feature(terrain_registry.shelf()))
    );
}
