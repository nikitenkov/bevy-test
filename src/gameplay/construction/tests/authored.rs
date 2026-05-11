use std::str::FromStr;

use super::super::catalog::{
    AuthoredBuildingCapabilityAsset, AuthoredBuildingSemanticsAsset,
    AuthoredConstructionDefinitionAsset, AuthoredConstructionRuntimeAsset, AuthoredFootprintAsset,
    AuthoredMaterialCostAsset, AuthoredVisualScaleAsset, BuildingLandmarkRoleId,
    BuildingPlaceholderFamilyId,
};
use super::*;
use crate::gameplay::crafting::test_recipe_catalog;
use crate::gameplay::economy::test_resource_catalog;

pub struct AuthoredConstructionDefinitionBuilder {
    definition: AuthoredConstructionDefinitionAsset,
}

impl AuthoredConstructionDefinitionBuilder {
    pub fn new(id: &str, label: &str) -> Self {
        Self {
            definition: AuthoredConstructionDefinitionAsset {
                id: id.to_string(),
                label: label.to_string(),
                compact_label: label.to_string(),
                footprint: AuthoredFootprintAsset { x: 2, y: 2 },
                visual_scale: AuthoredVisualScaleAsset {
                    x: 2.2,
                    y: 2.0,
                    z: 2.2,
                },
                max_health: 110,
                construction: AuthoredConstructionRuntimeAsset {
                    required_work: 75,
                    active_builder_limit: 2,
                    work_fixed_steps_per_unit: 2,
                },
                unlock: None,
                semantics: AuthoredBuildingSemanticsAsset::default(),
                capabilities: Vec::new(),
                material_costs: Vec::new(),
            },
        }
    }

    pub fn with_capability(mut self, capability: AuthoredBuildingCapabilityAsset) -> Self {
        self.definition.capabilities.push(capability);
        self
    }

    pub fn with_enterable(self) -> Self {
        self.with_capability(authored_capability("enterable"))
    }

    pub fn with_workstation_routes(self, routes: &[&str]) -> Self {
        self.with_capability(authored_workstation_capability(routes))
    }

    pub fn with_workstation_routes_and_workbench_slots(
        self,
        routes: &[&str],
        workbench_slots: u8,
    ) -> Self {
        self.with_capability(authored_workstation_capability_with_workbench_slots(
            routes,
            workbench_slots,
        ))
    }

    pub fn with_rest_spots(self, spot_qualities: &[f32]) -> Self {
        let spots = spot_qualities
            .iter()
            .map(|quality_multiplier| format!("(quality_multiplier: {quality_multiplier})"))
            .collect::<Vec<_>>()
            .join(", ");
        self.with_capability(authored_capability_with_payload(
            "rest_spots",
            &format!("(spots: [{spots}])"),
        ))
    }

    pub fn with_material_cost(mut self, resource: &str, amount: u32) -> Self {
        self.definition
            .material_costs
            .push(AuthoredMaterialCostAsset {
                resource: resource.to_string(),
                amount,
            });
        self
    }

    pub fn with_landmark_role(mut self, role: &str) -> Self {
        self.definition
            .semantics
            .landmark_roles
            .push(BuildingLandmarkRoleId::from(role));
        self
    }

    pub fn with_placeholder_family(mut self, family: &str) -> Self {
        self.definition.semantics.placeholder_family =
            Some(BuildingPlaceholderFamilyId::from(family));
        self
    }

    pub fn build(self) -> AuthoredConstructionDefinitionAsset {
        self.definition
    }
}

pub fn authored_capability(id: &str) -> AuthoredBuildingCapabilityAsset {
    AuthoredBuildingCapabilityAsset {
        id: id.to_string(),
        payload: None,
    }
}

pub fn authored_capability_with_payload(
    id: &str,
    payload: &str,
) -> AuthoredBuildingCapabilityAsset {
    AuthoredBuildingCapabilityAsset {
        id: id.to_string(),
        payload: Some(
            ron::value::Value::from_str(payload)
                .expect("test capability payload should parse as a ron::value::Value"),
        ),
    }
}

pub fn authored_workstation_capability(routes: &[&str]) -> AuthoredBuildingCapabilityAsset {
    let allowed_routes = routes
        .iter()
        .map(|route| format!("\"{route}\""))
        .collect::<Vec<_>>()
        .join(", ");

    authored_capability_with_payload(
        "workstation",
        &format!(
            "(worker_slots: 1, input_buffer_capacity: 6, output_buffer_capacity: 4, allowed_routes: [{allowed_routes}])"
        ),
    )
}

pub fn authored_workstation_capability_with_workbench_slots(
    routes: &[&str],
    workbench_slots: u8,
) -> AuthoredBuildingCapabilityAsset {
    let allowed_routes = routes
        .iter()
        .map(|route| format!("\"{route}\""))
        .collect::<Vec<_>>()
        .join(", ");

    authored_capability_with_payload(
        "workstation",
        &format!(
            "(worker_slots: 1, workbench_slots: {workbench_slots}, input_buffer_capacity: 6, output_buffer_capacity: 4, allowed_routes: [{allowed_routes}])"
        ),
    )
}

pub fn authored_workstation_capability_with_station_stock_targets(
    routes: &[&str],
    station_stock_targets: &[(&str, u32)],
) -> AuthoredBuildingCapabilityAsset {
    let allowed_routes = routes
        .iter()
        .map(|route| format!("\"{route}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let station_stock_targets = station_stock_targets
        .iter()
        .map(|(resource, amount)| format!("(resource: \"{resource}\", amount: {amount})"))
        .collect::<Vec<_>>()
        .join(", ");

    authored_capability_with_payload(
        "workstation",
        &format!(
            "(worker_slots: 1, input_buffer_capacity: 6, output_buffer_capacity: 4, allowed_routes: [{allowed_routes}], station_stock_targets: [{station_stock_targets}])"
        ),
    )
}

pub fn authored_asset_fixture() -> ConstructionCatalogAsset {
    load_construction_catalog_asset_from_assets()
        .expect("tests should load the authored construction asset fixture")
}

pub fn authored_test_construction_catalog(
    buildings: impl IntoIterator<Item = AuthoredConstructionDefinitionAsset>,
) -> ConstructionCatalog {
    let mut asset = authored_asset_fixture();
    asset.buildings_mut().extend(buildings);
    ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &test_recipe_catalog(),
    )
    .expect("test-authored construction data should load into a catalog")
}

pub fn insert_authored_test_construction_catalog(
    world: &mut World,
    buildings: impl IntoIterator<Item = AuthoredConstructionDefinitionAsset>,
) {
    super::harness::insert_construction_catalog_resource(
        world,
        authored_test_construction_catalog(buildings),
    );
}

pub fn authored_content_only_building(id: &str) -> AuthoredConstructionDefinitionAsset {
    AuthoredConstructionDefinitionBuilder::new(id, "Kiln")
        .with_placeholder_family(id)
        .with_enterable()
        .with_workstation_routes(&["primitive_crafting"])
        .with_material_cost("sticks", 22)
        .build()
}
