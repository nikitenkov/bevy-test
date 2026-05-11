use crate::gameplay::ui::prelude::*;

use super::ids::ManagementPanelId;

#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagementPanelState {
    active_panel: Option<ManagementPanelId>,
}

impl ManagementPanelState {
    #[cfg(test)]
    pub fn with_active_panel(panel_id: impl Into<ManagementPanelId>) -> Self {
        Self {
            active_panel: Some(panel_id.into()),
        }
    }

    pub fn active_panel(&self) -> Option<&str> {
        self.active_panel.as_ref().map(AsRef::as_ref)
    }

    pub fn active_panel_id(&self) -> Option<&ManagementPanelId> {
        self.active_panel.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.active_panel.is_some()
    }

    pub fn toggle(&mut self, requested: impl Into<ManagementPanelId>) {
        let requested = requested.into();
        if self.active_panel.as_ref() == Some(&requested) {
            self.active_panel = None;
        } else {
            self.active_panel = Some(requested);
        }
    }

    pub fn close(&mut self) {
        self.active_panel = None;
    }
}
