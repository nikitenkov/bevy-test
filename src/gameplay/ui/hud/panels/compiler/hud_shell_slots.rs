use strum::IntoEnumIterator;

use super::super::super::*;
use super::super::assets::{HUD_CHROME_ASSET_PATH, UiSurfaceDefinition};
use super::super::errors::ManagementPanelRegistryLoadError;

pub(super) fn compile_hud_shell_slot_catalog(
    shell_slots: &[HudShellSlotAsset],
    surfaces: &[UiSurfaceDefinition],
) -> Result<HudShellSlotCatalog, ManagementPanelRegistryLoadError> {
    let surface_ids = surfaces
        .iter()
        .map(|surface| surface.surface_id.as_str())
        .collect::<HashSet<_>>();
    let mut assignments = HashMap::with_capacity(shell_slots.len());
    let mut assigned_surfaces =
        HashMap::<UiSurfaceId, HudShellSlotId>::with_capacity(shell_slots.len());

    for slot in shell_slots {
        if !surface_ids.contains(slot.surface_id.as_str()) {
            return Err(ManagementPanelRegistryLoadError::UnknownSurfaceId {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                owner: format!("hud shell slot `{}`", slot.slot).into_boxed_str(),
                surface_id: slot.surface_id.clone().into_boxed_str(),
            });
        }

        if assignments
            .insert(slot.slot, UiSurfaceId::from(slot.surface_id.as_str()))
            .is_some()
        {
            return Err(ManagementPanelRegistryLoadError::DuplicateHudShellSlot {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                slot: slot.slot.to_string().into_boxed_str(),
            });
        }

        let surface_id = UiSurfaceId::from(slot.surface_id.as_str());
        if let Some(first_slot) = assigned_surfaces.insert(surface_id.clone(), slot.slot) {
            return Err(
                ManagementPanelRegistryLoadError::DuplicateHudShellSurfaceAssignment {
                    asset_path: HUD_CHROME_ASSET_PATH.into(),
                    surface_id: surface_id.as_str().into(),
                    first_slot: first_slot.to_string().into_boxed_str(),
                    duplicate_slot: slot.slot.to_string().into_boxed_str(),
                },
            );
        }
    }

    for required_slot in HudShellSlotId::iter() {
        if !assignments.contains_key(&required_slot) {
            return Err(ManagementPanelRegistryLoadError::MissingHudShellSlot {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                slot: required_slot.to_string().into_boxed_str(),
            });
        }
    }

    Ok(HudShellSlotCatalog::new(assignments))
}
