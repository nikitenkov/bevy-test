// Intentionally import the presentation runtime vocabulary from the facade module.

mod build_preview;
mod dirty;
mod helper_visuals;
mod pick_volumes;
mod selection_marker;

#[cfg(test)]
mod test_support;

pub use build_preview::{
    build_preview_visibility_dirty, build_preview_visual_dirty, field_preview_visibility_dirty,
    field_preview_visual_dirty, hide_build_preview_visual, hide_field_preview_visual,
    sync_build_preview_visual, sync_field_preview_visual,
};
pub use dirty::{
    SelectionPresentationState, refresh_selection_presentation_dirty, should_sync_selection_marker,
    should_sync_selection_pick_volumes,
};
pub use helper_visuals::ensure_helper_visuals;
pub use pick_volumes::{PickVolumeTarget, sync_selection_pick_volumes};
pub use selection_marker::sync_selection_marker;

use super::dirty::PresentationDirty;
use super::invalidation::PresentationRemovalDirty;
use super::*;
use crate::gameplay::ai::PhysicalPosition;
use crate::gameplay::construction::components::PublicStorageCapacity;
use crate::gameplay::economy::StorageAccess;
use crate::gameplay::farming::CultivatedField;
use crate::gameplay::jobs::{
    ClaimedByWorker, JobDestination, JobKind, JobLifecycle, JobRecipe, JobRecipeExecutionContext,
    JobResourceAmount, JobSource, JobWorkAmount,
};
use crate::gameplay::presentation::support::{
    InspectableEntity, InspectableQueries, JobReadModelQueries, PresentationSpatialQueries,
    selected_marker_transform,
};
use crate::gameplay::read_model::StructureViewQueries;
use crate::gameplay::settlement::BelongsToSettlement;
use crate::gameplay::world::WildlifeSpeciesId;
use crate::prelude::{BuildingPlaceholder, ConstructionCatalog};
