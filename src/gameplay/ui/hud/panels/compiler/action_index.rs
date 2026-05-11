use super::super::super::*;
use super::super::assets::MANAGEMENT_PANEL_ASSET_PATH;
use super::super::errors::ManagementPanelRegistryLoadError;

pub(super) fn record_management_surface_action_ids(
    panel_id: &str,
    widgets: &[ManagementPanelWidgetDescriptor],
    all_action_ids: &mut HashSet<ManagementActionId>,
    actions_by_id: &mut HashMap<ManagementActionId, ManagementActionDescriptor>,
) -> Result<(), ManagementPanelRegistryLoadError> {
    for widget in widgets {
        if let Some(catalog) = widget.action_catalog() {
            for action in &catalog.actions {
                if !all_action_ids.insert(action.id.clone()) {
                    return Err(ManagementPanelRegistryLoadError::DuplicateActionId {
                        asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                        panel_id: panel_id.into(),
                        action_id: action.id.as_str().into(),
                    });
                }
                actions_by_id
                    .entry(action.id.clone())
                    .or_insert_with(|| action.clone());
            }
        }

        record_management_surface_action_ids(
            panel_id,
            widget.children(),
            all_action_ids,
            actions_by_id,
        )?;
    }
    Ok(())
}

pub fn resolve_management_action_descriptors(
    asset_path: &str,
    panel_id: &str,
    widget_id: &str,
    action_kind_id: &str,
    action_ids: Vec<String>,
    management_actions: &ManagementActionRegistry,
    family_id: &str,
) -> Result<Vec<ManagementActionDescriptor>, ManagementPanelRegistryLoadError> {
    if !management_actions.supports_kind(action_kind_id) {
        return Err(ManagementPanelRegistryLoadError::UnknownActionKind {
            asset_path: asset_path.into(),
            surface_id: panel_id.to_string().into_boxed_str(),
            widget: widget_id.to_string().into_boxed_str(),
            action_kind: action_kind_id.to_string().into_boxed_str(),
        });
    }

    if action_ids.is_empty() {
        return Ok(management_actions
            .actions_for_kind(action_kind_id)
            .cloned()
            .collect());
    }

    let mut seen_ids = HashSet::with_capacity(action_ids.len());
    let mut actions = Vec::with_capacity(action_ids.len());

    for action_id in action_ids {
        if !seen_ids.insert(action_id.clone()) {
            return Err(ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: asset_path.into(),
                surface_id: panel_id.to_string().into_boxed_str(),
                family: family_id.to_string().into_boxed_str(),
                widget: widget_id.to_string().into_boxed_str(),
                message: format!("duplicate action `{action_id}`").into_boxed_str(),
            });
        }

        let Some(action) = management_actions
            .action_for_kind_and_target(action_kind_id, &action_id)
            .cloned()
        else {
            return Err(ManagementPanelRegistryLoadError::InvalidActionDescriptor {
                asset_path: asset_path.into(),
                surface_id: panel_id.to_string().into_boxed_str(),
                widget: widget_id.to_string().into_boxed_str(),
                action_kind: action_kind_id.to_string().into_boxed_str(),
                action_id: action_id.into_boxed_str(),
            });
        };

        actions.push(action);
    }

    Ok(actions)
}
