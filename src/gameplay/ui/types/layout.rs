use serde::Deserialize;
use strum::{Display, EnumIter};

use super::management::UiSurfaceId;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, EnumIter, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum HudShellSlotId {
    Summary,
    Season,
    Time,
    SummaryFooter,
    ManagementLauncher,
    Inspection,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HudShellSlotAsset {
    pub slot: HudShellSlotId,
    pub surface_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HudShellSlotCatalog {
    assignments: HashMap<HudShellSlotId, UiSurfaceId>,
}

impl HudShellSlotCatalog {
    pub fn new(assignments: HashMap<HudShellSlotId, UiSurfaceId>) -> Self {
        Self { assignments }
    }

    pub fn surface_id(&self, slot: HudShellSlotId) -> Option<&UiSurfaceId> {
        self.assignments.get(&slot)
    }
}
