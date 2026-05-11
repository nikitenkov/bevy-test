use crate::gameplay::ui::prelude::*;

use super::ids::ManagementPanelId;
use super::widget_schema::{
    ManagementActionDescriptor, ManagementActionId, ManagementPanelDefinition,
};

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ManagementPanelRegistry {
    panel_order: Vec<ManagementPanelId>,
    panels: HashMap<ManagementPanelId, ManagementPanelDefinition>,
    actions_by_id: HashMap<ManagementActionId, ManagementActionDescriptor>,
}

impl ManagementPanelRegistry {
    pub fn new(
        panels: Vec<ManagementPanelDefinition>,
        actions_by_id: HashMap<ManagementActionId, ManagementActionDescriptor>,
    ) -> Self {
        let panel_order = panels.iter().map(|panel| panel.id.clone()).collect();
        let panels = panels
            .into_iter()
            .map(|panel| (panel.id.clone(), panel))
            .collect();
        Self {
            panel_order,
            panels,
            actions_by_id,
        }
    }

    pub fn panels(&self) -> Vec<&ManagementPanelDefinition> {
        self.panel_order
            .iter()
            .filter_map(|id| self.panels.get(id))
            .collect()
    }

    pub fn panel(&self, panel_id: impl AsRef<str>) -> Option<&ManagementPanelDefinition> {
        self.panels.get(panel_id.as_ref())
    }

    #[cfg(test)]
    pub fn action(&self, action_id: &ManagementActionId) -> Option<&ManagementActionDescriptor> {
        self.actions_by_id.get(action_id)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn management_panel_registry_indexes_authored_actions_by_stable_id() {
        let registry =
            crate::gameplay::ui::authored_data::test_ui_authored_data().management_panels;

        for panel in registry.panels() {
            let surface_catalog =
                crate::gameplay::ui::authored_data::test_ui_authored_data().ui_surfaces;
            let surface = surface_catalog
                .surface(&panel.surface_id)
                .expect("every authored management panel should resolve a compiled surface");
            for widget in surface.widgets() {
                if let Some(catalog) = widget.action_catalog() {
                    for action in &catalog.actions {
                        assert_eq!(registry.action(&action.id), Some(action));
                    }
                }
            }
        }
    }
}
