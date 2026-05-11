use super::super::*;
use crate::gameplay::farming::{
    CropCatalog, CropWorkKind, FieldCellStates, FieldCrop, next_pending_field_cell_work_kind,
};

#[derive(SystemParam)]
pub struct FieldQueries<'w, 's> {
    footprints: Query<'w, 's, &'static crate::gameplay::farming::FieldFootprint>,
    cell_states: Query<'w, 's, &'static FieldCellStates>,
    crops: Query<'w, 's, &'static FieldCrop>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
}

impl<'w, 's> FieldQueries<'w, 's> {
    pub fn movement_area(&self, field: Entity) -> Option<world::GridRect> {
        self.footprints.get(field).ok()?.bounds()
    }

    pub fn interaction_area(
        &self,
        field: Entity,
        target_cell: world::GridPosition,
    ) -> Option<world::GridRect> {
        let footprint = self.footprints.get(field).ok()?;
        if self
            .cell_states
            .get(field)
            .is_ok_and(|cells| !cells.contains(target_cell))
        {
            return None;
        }

        footprint.interaction_area_for_cell(target_cell)
    }

    pub fn required_tool(
        &self,
        field: Entity,
        step: jobs::FieldWorkStep,
    ) -> Option<Option<settlement::ResourceId>> {
        let crop = self.crops.get(field).ok()?;
        let work_kind = crop_work_kind_for_field_step(step);
        Some(
            self.crop_catalog
                .as_deref()?
                .definition(crop.0)
                .work_step(work_kind)?
                .required_tool,
        )
    }

    pub fn cell_matches_work_step(
        &self,
        field: Entity,
        target_cell: world::GridPosition,
        step: jobs::FieldWorkStep,
    ) -> Option<bool> {
        let cell = self.cell_states.get(field).ok()?.get(target_cell)?;
        Some(matches!(
            (next_pending_field_cell_work_kind(cell), step),
            (Some(CropWorkKind::Plowing), jobs::FieldWorkStep::Plowing)
                | (Some(CropWorkKind::Sowing), jobs::FieldWorkStep::Sowing)
                | (Some(CropWorkKind::Tending), jobs::FieldWorkStep::Tending)
                | (
                    Some(CropWorkKind::Harvesting),
                    jobs::FieldWorkStep::Harvesting
                )
        ))
    }
}

fn crop_work_kind_for_field_step(step: jobs::FieldWorkStep) -> CropWorkKind {
    match step {
        jobs::FieldWorkStep::Plowing => CropWorkKind::Plowing,
        jobs::FieldWorkStep::Sowing => CropWorkKind::Sowing,
        jobs::FieldWorkStep::Tending => CropWorkKind::Tending,
        jobs::FieldWorkStep::Harvesting => CropWorkKind::Harvesting,
    }
}
