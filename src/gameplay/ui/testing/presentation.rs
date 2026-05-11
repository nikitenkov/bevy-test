pub use crate::gameplay::presentation::placeholder::{
    BuildingPlaceholderVisualRequest, CitizenPlaceholderVisualRequest, PlaceholderAssets,
    PlaceholderVisualResolver, ResourceNodePlaceholderVisualRequest, ResourceNodeVisualSummary,
    WildlifePlaceholderVisualRequest, building_visual_transform,
    construction_site_visual_transform, placeholder_visual_spec, resource_node_visual_transform,
    starter_stash_visual_transform,
};
pub use crate::gameplay::presentation::runtime::{
    BuildPreviewMarker, GroundVisual, LandmarkVisualPiece, SelectionMarker,
    WorldSelectionPickVolume, WorldSelectionPriority, terrain_surface_descriptor_from_world,
};
pub use crate::gameplay::presentation::support::{
    TERRAIN_SURFACE_APRON_CELLS, terrain_surface_color, terrain_surface_mesh,
    terrain_surface_mesh_with_exploration,
};
pub use crate::gameplay::world::{
    TerrainKind, TerrainRegistry, TerrainSurfaceDescriptor, TerrainSurfaceKind,
};
