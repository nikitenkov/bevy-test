use super::super::catalog::{
    AuthoredBuildingCapabilityAsset, BuildingCapability, BuildingCapabilityId,
    BuildingCapabilityView,
};
use super::super::*;

mod carryover;
mod contract;
mod declarative;
mod errors;
mod materialization_state;
mod payloads;
mod public_storage;
mod registry;
mod validation;
mod workstation;

pub use self::carryover::ConstructionSitePromotionCarryover;
pub use self::contract::{
    AuthoredCapabilityParseContext, BuildingCapabilityHandler, BuildingDefinitionMaterialization,
};
pub use self::declarative::{
    ENTERABLE_CAPABILITY_ID, REST_QUALITY_CAPABILITY_ID, REST_SPOTS_CAPABILITY_ID,
    SHELTER_CAPABILITY_ID, enterable_capability_id, rest_quality_capability_id,
    rest_spots_capability_id, shelter_capability_id,
};
pub use self::errors::{ConstructionCapabilityRuntimeError, ConstructionRuntimeError};
pub use self::public_storage::{PUBLIC_STORAGE_CAPABILITY_ID, public_storage_capability_id};
pub use self::registry::{
    BuildingCapabilityRegistry, register_builtin_building_capability_handlers,
    register_builtin_capability_builders,
};
pub use self::workstation::{WORKSTATION_CAPABILITY_ID, workstation_capability_id};

use self::validation::{AuthoredField, required_authored_capability_payload};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_registry_registers_all_builtin_capability_ids() {
        let registry = BuildingCapabilityRegistry::with_builtin_handlers();

        assert_eq!(
            registry.registered_capability_ids(),
            &[
                shelter_capability_id().into_id(),
                public_storage_capability_id().into_id(),
                workstation_capability_id().into_id(),
                enterable_capability_id(),
                rest_quality_capability_id().into_id(),
                rest_spots_capability_id().into_id(),
            ]
        );
    }

    #[test]
    fn promotion_carryover_payloads_are_owned_by_capability_id() {
        let mut carryover = ConstructionSitePromotionCarryover::default();
        let inventory = Inventory::default();
        let buffers = WorkstationBuffers::default();
        let capabilities = super::super::catalog::BuildingCapabilities::new(vec![
            BuildingCapability::with_runtime_payload(public_storage_capability_id().into_id(), ()),
            BuildingCapability::with_runtime_payload(workstation_capability_id().into_id(), ()),
        ]);
        let public_storage = capabilities
            .capability(&public_storage_capability_id().into_id())
            .expect("public storage capability should exist");
        let workstation = capabilities
            .capability(&workstation_capability_id().into_id())
            .expect("workstation capability should exist");

        carryover
            .insert_payload(public_storage, inventory.clone())
            .expect("public storage payload should insert");
        carryover
            .insert_payload(workstation, buffers.clone())
            .expect("workstation payload should insert");

        assert_eq!(
            carryover.payload::<Inventory>(public_storage),
            Some(&inventory)
        );
        assert_eq!(
            carryover.payload::<WorkstationBuffers>(workstation),
            Some(&buffers)
        );
        assert_eq!(
            carryover.take_payload::<Inventory>(public_storage),
            Ok(Some(inventory))
        );
        assert_eq!(
            carryover.take_payload::<WorkstationBuffers>(workstation),
            Ok(Some(buffers))
        );
        assert!(carryover.is_empty());
    }

    #[test]
    fn promotion_carryover_reports_unexpected_payload_types() {
        let mut carryover = ConstructionSitePromotionCarryover::default();
        let capabilities = super::super::catalog::BuildingCapabilities::new(vec![
            BuildingCapability::with_runtime_payload(public_storage_capability_id().into_id(), ()),
        ]);
        let public_storage = capabilities
            .capability(&public_storage_capability_id().into_id())
            .expect("public storage capability should exist");

        carryover
            .insert_payload(public_storage, Inventory::default())
            .expect("payload should insert");

        let error = carryover
            .take_payload::<WorkstationBuffers>(public_storage)
            .expect_err("taking the wrong payload type should fail");

        assert_eq!(
            error,
            ConstructionCapabilityRuntimeError::UnexpectedPromotionCarryoverType {
                capability_id: BuildingCapabilityId::from("public_storage"),
                expected_type: std::any::type_name::<WorkstationBuffers>(),
                actual_type: std::any::type_name::<Inventory>(),
            }
        );
    }
}
