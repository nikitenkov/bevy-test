use crate::gameplay::economy::{
    LoosePileVisualKind, ProductionSupportActivity, ReservationPurposeId, ResourceConcept,
    ResourceNodeKind, ResourceNodePresentationFamily, ResourceNodeRole, ResourceSemanticId,
    SettlementSpoilageLossCategoryId,
};

pub mod resource_semantics {
    use super::ResourceSemanticId;

    pub const RENEWABLE_FOOD: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("renewable_food");
    pub const FINITE_FOOD: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("finite_food");
    pub const HARVEST_MATERIAL: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("harvest_material");
    pub const RAW_INGREDIENT: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("raw_ingredient");
    pub const FRESH_EDIBLE: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("fresh_edible");
    pub const PRESERVED_EDIBLE: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("preserved_edible");
    pub const LAST_RESORT_EDIBLE: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("last_resort_edible");
    pub const STABLE_FOOD_STORE: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("stable_food_store");
    pub const CONVERTIBLE_FOOD_POTENTIAL: ResourceSemanticId =
        ResourceSemanticId::from_authored_key("convertible_food_potential");
}

pub mod resource_taxonomy_groups {
    use crate::gameplay::economy::ResourceSemanticGroupId;

    pub const DIRECT_CONSUMABILITY: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("direct_consumability");
    pub const CONSUMPTION_PREFERENCE: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("consumption_preference");
    pub const CONSUMABLE_FOOD: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("consumable_food");
    pub const FOOD_SOURCE_ROLE: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("food_source_role");
    pub const FOOD_SOURCE: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("food_source");
    pub const RECIPE_INPUT_ROLE: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("recipe_input_role");
    pub const STORAGE_STABILITY: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("storage_stability");
    pub const CONVERTIBLE_FOOD_POTENTIAL: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("convertible_food_potential");
    pub const WORLD_HARVEST_ROLE: ResourceSemanticGroupId =
        ResourceSemanticGroupId::from_authored_key("world_harvest_role");
}

pub mod spoilage_loss_categories {
    use super::SettlementSpoilageLossCategoryId;

    pub const FOOD: SettlementSpoilageLossCategoryId =
        SettlementSpoilageLossCategoryId::from_authored_key("food");
}

pub mod resource_concepts {
    use super::ResourceConcept;

    pub const FRESH_HARVEST_FOOD: ResourceConcept =
        ResourceConcept::from_authored_key("fresh_harvest_food");
    pub const RENEWABLE_RAW_FOOD: ResourceConcept =
        ResourceConcept::from_authored_key("renewable_raw_food");
    pub const FINITE_RAW_FOOD: ResourceConcept =
        ResourceConcept::from_authored_key("finite_raw_food");
    pub const FISHING_TOOL: ResourceConcept = ResourceConcept::from_authored_key("fishing_tool");
    pub const HUNTING_TOOL: ResourceConcept = ResourceConcept::from_authored_key("hunting_tool");
    pub const CULTIVATION_TOOL: ResourceConcept =
        ResourceConcept::from_authored_key("cultivation_tool");
}

pub mod reservation_purposes {
    use super::ReservationPurposeId;

    pub const HARVEST_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("harvest_source");
    pub const HUNT_TARGET: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("hunt_target");
    pub const FOOD_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("food_source");
    pub const SEED_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("seed_source");
    pub const PUBLIC_STORAGE_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("public_storage_source");
    pub const TOOL_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("tool_source");
    pub const PUBLIC_STORAGE_CAPACITY: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("public_storage_capacity");
    pub const CONSTRUCTION_DEMAND: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("construction_demand");
    pub const WORKSTATION_INPUT_DEMAND: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("workstation_input_demand");
    pub const WORKBENCH_INPUT_DEMAND: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("workbench_input_demand");
    pub const RECIPE_INPUT_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("recipe_input_source");
    pub const WORKBENCH_INPUT_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("workbench_input_source");
    pub const COMPLETED_WORKBENCH_OUTPUT_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("completed_workbench_output_source");
    pub const RECIPE_OUTPUT_CAPACITY: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("recipe_output_capacity");
    pub const WORK_ORDER_OUTPUT_CAPACITY: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("work_order_output_capacity");
    pub const WORKBENCH_UNLOAD_OUTPUT_CAPACITY: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("workbench_unload_output_capacity");
    pub const WORKSTATION_OUTPUT_SOURCE: ReservationPurposeId =
        ReservationPurposeId::from_authored_key("workstation_output_source");
}

pub mod production_support_activities {
    use super::ProductionSupportActivity;

    pub const FISHING: ProductionSupportActivity =
        ProductionSupportActivity::from_authored_key("fishing");
    pub const BERRY_GATHERING: ProductionSupportActivity =
        ProductionSupportActivity::from_authored_key("berry_gathering");
    pub const HUNTING: ProductionSupportActivity =
        ProductionSupportActivity::from_authored_key("hunting");
    pub const WOODCUTTING: ProductionSupportActivity =
        ProductionSupportActivity::from_authored_key("woodcutting");
}

pub mod loose_pile_visuals {
    use super::LoosePileVisualKind;

    pub const FOOD: LoosePileVisualKind = LoosePileVisualKind::from_authored_key("food");
    pub const MATERIAL: LoosePileVisualKind = LoosePileVisualKind::from_authored_key("material");
    pub const STONE: LoosePileVisualKind = LoosePileVisualKind::from_authored_key("stone");
    pub const TOOL: LoosePileVisualKind = LoosePileVisualKind::from_authored_key("tool");
    pub const WOOD_LOGS: LoosePileVisualKind = LoosePileVisualKind::from_authored_key("wood_logs");
}

pub mod node_roles {
    use super::ResourceNodeRole;

    pub const LOOSE_PILE: ResourceNodeRole = ResourceNodeRole::from_authored_key("loose_pile");
    pub const ORCHARD_SOURCE: ResourceNodeRole =
        ResourceNodeRole::from_authored_key("orchard_source");
    pub const BERRY_SOURCE: ResourceNodeRole = ResourceNodeRole::from_authored_key("berry_source");
    pub const GRAIN_SOURCE: ResourceNodeRole = ResourceNodeRole::from_authored_key("grain_source");
    pub const FISHING_SOURCE: ResourceNodeRole =
        ResourceNodeRole::from_authored_key("fishing_source");
    pub const RENEWABLE_MATERIAL_SOURCE: ResourceNodeRole =
        ResourceNodeRole::from_authored_key("renewable_material_source");
    pub const TIMBER_SOURCE: ResourceNodeRole =
        ResourceNodeRole::from_authored_key("timber_source");
    pub const WOODCUTTING_SOURCE: ResourceNodeRole =
        ResourceNodeRole::from_authored_key("woodcutting_source");
    pub const STONE_SOURCE: ResourceNodeRole = ResourceNodeRole::from_authored_key("stone_source");
    pub const CARCASS_SOURCE: ResourceNodeRole =
        ResourceNodeRole::from_authored_key("carcass_source");
}

pub mod node_kinds {
    use super::ResourceNodeKind;

    pub const LOOSE_PILE: ResourceNodeKind = ResourceNodeKind::from_authored_key("loose_pile");
    pub const APPLE_TREE: ResourceNodeKind = ResourceNodeKind::from_authored_key("apple_tree");
    pub const BERRY_BUSH: ResourceNodeKind = ResourceNodeKind::from_authored_key("berry_bush");
    pub const WILD_BARLEY_PATCH: ResourceNodeKind =
        ResourceNodeKind::from_authored_key("wild_barley_patch");
    pub const FISHING_SPOT: ResourceNodeKind = ResourceNodeKind::from_authored_key("fishing_spot");
    pub const STICK_SCRUB: ResourceNodeKind = ResourceNodeKind::from_authored_key("stick_scrub");
    pub const FALLEN_TIMBER: ResourceNodeKind =
        ResourceNodeKind::from_authored_key("fallen_timber");
    pub const TIMBER_TREE: ResourceNodeKind = ResourceNodeKind::from_authored_key("timber_tree");
    pub const STONE_OUTCROP_HARVEST: ResourceNodeKind =
        ResourceNodeKind::from_authored_key("stone_outcrop_harvest");
    pub const DEER_CARCASS: ResourceNodeKind = ResourceNodeKind::from_authored_key("deer_carcass");
    pub const WILD_PIG_CARCASS: ResourceNodeKind =
        ResourceNodeKind::from_authored_key("wild_pig_carcass");
}

pub mod node_presentation_families {
    use super::ResourceNodePresentationFamily;

    pub const LOOSE_PILE: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("loose_pile");
    pub const APPLE_TREE: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("apple_tree");
    pub const BERRY_BUSH: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("berry_bush");
    pub const WILD_BARLEY_PATCH: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("wild_barley_patch");
    pub const FISHING_SPOT: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("fishing_spot");
    pub const STICK_SCRUB: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("stick_scrub");
    pub const FALLEN_TIMBER: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("fallen_timber");
    pub const TIMBER_TREE: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("timber_tree");
    pub const STONE_OUTCROP: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("stone_outcrop");
    pub const DEER_CARCASS: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("deer_carcass");
    pub const WILD_PIG_CARCASS: ResourceNodePresentationFamily =
        ResourceNodePresentationFamily::from_authored_key("wild_pig_carcass");
}
