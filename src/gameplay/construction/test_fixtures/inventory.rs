use super::super::{
    BuildingContentId, ConstructionMaterialRequirements, Inventory, MaterialCost, ResourceId,
    test_construction_catalog,
};
use crate::prelude::*;

fn building_materials(content_id: impl Into<BuildingContentId>) -> Vec<MaterialCost> {
    let content_id = content_id.into();
    test_construction_catalog()
        .material_requirements_for_id(&content_id)
        .unwrap_or_default()
        .costs()
        .to_vec()
}

pub fn building_requirements(
    content_id: impl Into<BuildingContentId>,
) -> ConstructionMaterialRequirements {
    ConstructionMaterialRequirements::new(building_materials(content_id))
}

pub fn inventory_with(resources: &[(ResourceId, u32)]) -> Inventory {
    let mut inventory = Inventory::default();
    for (kind, amount) in resources {
        inventory.add_at_time(
            *kind,
            *amount,
            GameTime::default(),
            &GameTimeConfig::default(),
        );
    }
    inventory
}

pub fn building_inventory_supplied(content_id: impl Into<BuildingContentId>) -> Inventory {
    let resources = building_materials(content_id)
        .into_iter()
        .map(|cost| (cost.resource, cost.amount))
        .collect::<Vec<_>>();
    inventory_with(&resources)
}
