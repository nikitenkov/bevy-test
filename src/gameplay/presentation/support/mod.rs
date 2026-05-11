mod selection;
mod shared;
mod terrain;

pub use selection::{
    BUILDING_INTERACTION_METADATA, CITIZEN_INTERACTION_METADATA,
    CONSTRUCTION_SITE_INTERACTION_METADATA, FIELD_INTERACTION_METADATA, GroundPickCandidate,
    GroundPickGeometry, GroundPickProjectionQueries, InspectableEntity,
    InspectableExplorationState, JOB_INTERACTION_METADATA, JobRecipeSnapshot, JobSnapshot,
    PickVolumeSizing, PresentationInteractionMetadata, RESOURCE_NODE_INTERACTION_METADATA,
    ResourceNodeExplorationViewState, STARTER_STASH_INTERACTION_METADATA,
    WILDLIFE_INTERACTION_METADATA, WildlifeExplorationViewState, exploration_presentation_mode,
    footprint_center, is_blocked_construction_site, resource_node_exploration_view_state,
    wildlife_exploration_view_state, wildlife_interaction_metadata,
};
pub use selection::{
    InspectableQueries, JobReadModelQueries, PresentationSpatialQueries, selected_marker_transform,
};
#[cfg(test)]
pub use selection::{
    classify_inspectable_entity, collect_job_snapshots, resolve_job_marker_position,
};
pub use shared::{grid_to_vec2, u32_to_f32};
#[cfg(test)]
pub use terrain::{TERRAIN_SURFACE_APRON_CELLS, terrain_surface_color};
pub use terrain::{terrain_surface_mesh, terrain_surface_mesh_with_exploration};
