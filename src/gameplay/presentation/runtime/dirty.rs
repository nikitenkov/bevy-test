use crate::gameplay::world::{ExplorationPresentationMode, WorldExplorationState};
use crate::prelude::*;

bitflags::bitflags! {
    /// Shared invalidation lanes for presentation runtime sync.
    ///
    /// Keep lanes close to the systems they gate: each lane maps to one concrete sync concern so
    /// `run_if` helpers stay readable at the call site.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct PresentationDirty: u32 {
        const WALKER_ANIMATION          = 1 << 0;
        const CITIZEN_ANIMATION         = 1 << 1;
        const CITIZEN_PRESENTATION      = 1 << 2;
        const CITIZEN_VISUALS           = 1 << 3;
        const WILDLIFE_VISUALS          = 1 << 4;
        const BUILDING_VISUALS          = 1 << 5;
        const CONSTRUCTION_SITE_VISUALS = 1 << 6;
        const STARTER_STASH_VISUALS     = 1 << 7;
        const RESOURCE_NODE_VISUALS     = 1 << 8;
        const JOB_VISUALS               = 1 << 9;
        const FIELD_VISUALS             = 1 << 10;
        const SELECTION_PICK_VOLUMES    = 1 << 11;
        const SELECTION_MARKER          = 1 << 12;
        const BUILD_PREVIEW_VISIBILITY  = 1 << 13;
        const BUILD_PREVIEW_VISUAL      = 1 << 14;
        const FIELD_PREVIEW_VISIBILITY  = 1 << 15;
        const FIELD_PREVIEW_VISUAL      = 1 << 16;
        const TERRAIN_SURFACE           = 1 << 17;
        const TERRAIN_FEATURES          = 1 << 18;
    }
}

impl Resource for PresentationDirty {}

impl PresentationDirty {
    pub fn seeded() -> Self {
        Self::all()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExplorationPresentationSnapshot {
    discovered_revision: u64,
    visible_revision: u64,
    mode: ExplorationPresentationMode,
}

impl Default for ExplorationPresentationSnapshot {
    fn default() -> Self {
        Self {
            discovered_revision: 0,
            visible_revision: 0,
            mode: ExplorationPresentationMode::Normal,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ExplorationPresentationChanges {
    pub revisions_changed: bool,
    pub mode_changed: bool,
}

impl ExplorationPresentationChanges {
    pub const fn any(self) -> bool {
        self.revisions_changed || self.mode_changed
    }
}

fn capture_exploration_presentation_changes(
    snapshot: &mut Option<ExplorationPresentationSnapshot>,
    exploration: Option<&WorldExplorationState>,
    mode: Option<&ExplorationPresentationMode>,
) -> ExplorationPresentationChanges {
    let next = ExplorationPresentationSnapshot {
        discovered_revision: exploration.map_or(0, WorldExplorationState::discovered_revision),
        visible_revision: exploration.map_or(0, WorldExplorationState::visible_revision),
        mode: mode.copied().unwrap_or_default(),
    };
    let changes = snapshot.map_or_else(ExplorationPresentationChanges::default, |current| {
        ExplorationPresentationChanges {
            revisions_changed: current.discovered_revision != next.discovered_revision
                || current.visible_revision != next.visible_revision,
            mode_changed: current.mode != next.mode,
        }
    });
    *snapshot = Some(next);
    changes
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TerrainExplorationPresentationTracker(Option<ExplorationPresentationSnapshot>);

impl TerrainExplorationPresentationTracker {
    pub fn capture(
        &mut self,
        exploration: Option<&WorldExplorationState>,
        mode: Option<&ExplorationPresentationMode>,
    ) -> ExplorationPresentationChanges {
        capture_exploration_presentation_changes(&mut self.0, exploration, mode)
    }
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FamilyExplorationPresentationTracker(Option<ExplorationPresentationSnapshot>);

impl FamilyExplorationPresentationTracker {
    pub fn capture(
        &mut self,
        exploration: Option<&WorldExplorationState>,
        mode: Option<&ExplorationPresentationMode>,
    ) -> ExplorationPresentationChanges {
        capture_exploration_presentation_changes(&mut self.0, exploration, mode)
    }
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SelectionExplorationPresentationTracker(Option<ExplorationPresentationSnapshot>);

impl SelectionExplorationPresentationTracker {
    pub fn capture(
        &mut self,
        exploration: Option<&WorldExplorationState>,
        mode: Option<&ExplorationPresentationMode>,
    ) -> ExplorationPresentationChanges {
        capture_exploration_presentation_changes(&mut self.0, exploration, mode)
    }
}

pub fn reset_presentation_dirty(mut dirty: ResMut<PresentationDirty>) {
    let next = if dirty.is_added() {
        PresentationDirty::seeded()
    } else {
        PresentationDirty::default()
    };
    dirty.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_dirty_contains_all_lanes() {
        let seeded = PresentationDirty::seeded();
        assert!(seeded.contains(PresentationDirty::WALKER_ANIMATION));
        assert!(seeded.contains(PresentationDirty::CITIZEN_ANIMATION));
        assert!(seeded.contains(PresentationDirty::CITIZEN_PRESENTATION));
        assert!(seeded.contains(PresentationDirty::CITIZEN_VISUALS));
        assert!(seeded.contains(PresentationDirty::WILDLIFE_VISUALS));
        assert!(seeded.contains(PresentationDirty::BUILDING_VISUALS));
        assert!(seeded.contains(PresentationDirty::CONSTRUCTION_SITE_VISUALS));
        assert!(seeded.contains(PresentationDirty::STARTER_STASH_VISUALS));
        assert!(seeded.contains(PresentationDirty::RESOURCE_NODE_VISUALS));
        assert!(seeded.contains(PresentationDirty::JOB_VISUALS));
        assert!(seeded.contains(PresentationDirty::FIELD_VISUALS));
        assert!(seeded.contains(PresentationDirty::SELECTION_PICK_VOLUMES));
        assert!(seeded.contains(PresentationDirty::SELECTION_MARKER));
        assert!(seeded.contains(PresentationDirty::BUILD_PREVIEW_VISIBILITY));
        assert!(seeded.contains(PresentationDirty::BUILD_PREVIEW_VISUAL));
        assert!(seeded.contains(PresentationDirty::FIELD_PREVIEW_VISIBILITY));
        assert!(seeded.contains(PresentationDirty::FIELD_PREVIEW_VISUAL));
        assert!(seeded.contains(PresentationDirty::TERRAIN_SURFACE));
        assert!(seeded.contains(PresentationDirty::TERRAIN_FEATURES));
    }
}
