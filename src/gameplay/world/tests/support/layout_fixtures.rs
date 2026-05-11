use super::layout::{
    ConstructionSiteExpectation, FarDistanceGroupExpectation, PlayerPopulationExpectation,
    ResourceRoleLayoutExpectation, ScenarioResourceLayoutExpectation, SettlementStorageExpectation,
    StarterCampExpectation, StarterStashResourceExpectation,
};
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::StorageAccess;
use crate::gameplay::jobs::JobKind;
use crate::gameplay::world::GridPosition;
use crate::prelude::node_roles;

pub mod guided_opening {
    use super::*;

    const STARTER_HUTS: [GridPosition; 1] = [GridPosition::new(52, 40)];
    const STARTER_STASH_CONTENTS: [StarterStashResourceExpectation; 4] = [
        StarterStashResourceExpectation {
            resource: "dried_fish",
            amount: 8,
        },
        StarterStashResourceExpectation {
            resource: "dried_meat",
            amount: 4,
        },
        StarterStashResourceExpectation {
            resource: "sticks",
            amount: 12,
        },
        StarterStashResourceExpectation {
            resource: "wood_logs",
            amount: 8,
        },
    ];
    const STORAGE_SUMMARIES: [SettlementStorageExpectation; 1] = [SettlementStorageExpectation {
        resource: "dried_meat",
        total_owned: 4,
        fetchable_public: 4,
        reserved_or_committed: 0,
    }];
    const CONSTRUCTION_SITES: [ConstructionSiteExpectation; 1] = [ConstructionSiteExpectation {
        target: "campfire",
        state: ConstructionState::Planned,
        position: GridPosition::new(56, 42),
    }];
    const MINIMUM_OPEN_JOBS: [(JobKind, usize); 2] =
        [(JobKind::Harvest, 4), (JobKind::HaulToConstruction, 1)];
    pub const TIMBER_TREE_TOTAL_STOCK: u32 = 222;
    pub const TIMBER_TREE_POSITIONS: [GridPosition; 57] = [
        GridPosition::new(27, 11),
        GridPosition::new(30, 11),
        GridPosition::new(24, 12),
        GridPosition::new(24, 14),
        GridPosition::new(32, 14),
        GridPosition::new(24, 17),
        GridPosition::new(27, 18),
        GridPosition::new(28, 18),
        GridPosition::new(30, 18),
        GridPosition::new(102, 23),
        GridPosition::new(105, 23),
        GridPosition::new(99, 24),
        GridPosition::new(99, 27),
        GridPosition::new(107, 27),
        GridPosition::new(99, 30),
        GridPosition::new(102, 31),
        GridPosition::new(103, 31),
        GridPosition::new(105, 31),
        GridPosition::new(67, 40),
        GridPosition::new(70, 40),
        GridPosition::new(71, 40),
        GridPosition::new(72, 40),
        GridPosition::new(73, 40),
        GridPosition::new(75, 40),
        GridPosition::new(76, 43),
        GridPosition::new(67, 43),
        GridPosition::new(67, 45),
        GridPosition::new(70, 46),
        GridPosition::new(72, 46),
        GridPosition::new(75, 46),
        GridPosition::new(66, 50),
        GridPosition::new(69, 50),
        GridPosition::new(72, 50),
        GridPosition::new(66, 53),
        GridPosition::new(74, 53),
        GridPosition::new(70, 54),
        GridPosition::new(11, 57),
        GridPosition::new(14, 57),
        GridPosition::new(8, 58),
        GridPosition::new(8, 60),
        GridPosition::new(15, 60),
        GridPosition::new(15, 61),
        GridPosition::new(75, 62),
        GridPosition::new(77, 62),
        GridPosition::new(8, 63),
        GridPosition::new(15, 63),
        GridPosition::new(72, 63),
        GridPosition::new(11, 64),
        GridPosition::new(81, 64),
        GridPosition::new(72, 66),
        GridPosition::new(81, 66),
        GridPosition::new(81, 67),
        GridPosition::new(72, 69),
        GridPosition::new(75, 70),
        GridPosition::new(76, 70),
        GridPosition::new(77, 70),
        GridPosition::new(80, 70),
    ];
    const RESOURCE_ROLES: [ResourceRoleLayoutExpectation; 7] = [
        ResourceRoleLayoutExpectation {
            label: "renewable material",
            role: node_roles::RENEWABLE_MATERIAL_SOURCE,
            count: 6,
            nearest_at_most: Some(8),
            far_threshold: Some(12),
            far_exact: Some(5),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "timber",
            role: node_roles::TIMBER_SOURCE,
            count: 58,
            nearest_at_most: None,
            far_threshold: Some(12),
            far_exact: Some(57),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "orchard",
            role: node_roles::ORCHARD_SOURCE,
            count: 1,
            nearest_at_most: Some(8),
            far_threshold: Some(12),
            far_exact: Some(0),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "berry",
            role: node_roles::BERRY_SOURCE,
            count: 7,
            nearest_at_most: Some(8),
            far_threshold: Some(12),
            far_exact: Some(6),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "fishing",
            role: node_roles::FISHING_SOURCE,
            count: 6,
            nearest_at_most: Some(10),
            far_threshold: Some(12),
            far_exact: Some(5),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "stone",
            role: node_roles::STONE_SOURCE,
            count: 4,
            nearest_at_most: None,
            far_threshold: None,
            far_exact: None,
            far_at_least: None,
            all_at_least: Some(20),
            require_distance_spread: true,
        },
        ResourceRoleLayoutExpectation {
            label: "grain",
            role: node_roles::GRAIN_SOURCE,
            count: 7,
            nearest_at_most: Some(10),
            far_threshold: Some(12),
            far_exact: Some(6),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
    ];
    const IGNORED_ROLES: [crate::gameplay::economy::ResourceNodeRole; 2] =
        [node_roles::LOOSE_PILE, node_roles::CARCASS_SOURCE];
    const FAR_GROUPS: [FarDistanceGroupExpectation; 0] = [];

    pub const PLAYER_POPULATION: PlayerPopulationExpectation = PlayerPopulationExpectation {
        adult_citizens: 4,
        households: 1,
        household_size: 4,
    };

    pub const STARTER_CAMP: StarterCampExpectation = StarterCampExpectation {
        starter_huts: &STARTER_HUTS,
        stash_access: StorageAccess::Public,
        stash_position: GridPosition::new(55, 41),
        stash_contents: &STARTER_STASH_CONTENTS,
        storage_summaries: &STORAGE_SUMMARIES,
        construction_sites: &CONSTRUCTION_SITES,
        minimum_open_jobs: &MINIMUM_OPEN_JOBS,
    };

    pub const RESOURCE_LAYOUT: ScenarioResourceLayoutExpectation =
        ScenarioResourceLayoutExpectation {
            scenario_label: "guided opening",
            camp_center: GridPosition::new(54, 42),
            roles: &RESOURCE_ROLES,
            ignored_roles: &IGNORED_ROLES,
            far_groups: &FAR_GROUPS,
        };
}

pub mod sandbox {
    use super::*;

    pub const TIMBER_TREE_TOTAL_STOCK: u32 = 60;
    pub const TIMBER_TREE_POSITIONS: [GridPosition; 24] = [
        GridPosition::new(24, 4),
        GridPosition::new(27, 4),
        GridPosition::new(28, 4),
        GridPosition::new(30, 4),
        GridPosition::new(31, 4),
        GridPosition::new(33, 4),
        GridPosition::new(24, 7),
        GridPosition::new(35, 7),
        GridPosition::new(24, 9),
        GridPosition::new(27, 10),
        GridPosition::new(30, 10),
        GridPosition::new(33, 10),
        GridPosition::new(33, 20),
        GridPosition::new(35, 20),
        GridPosition::new(36, 20),
        GridPosition::new(38, 20),
        GridPosition::new(30, 21),
        GridPosition::new(30, 23),
        GridPosition::new(39, 24),
        GridPosition::new(30, 26),
        GridPosition::new(33, 27),
        GridPosition::new(34, 27),
        GridPosition::new(35, 27),
        GridPosition::new(38, 27),
    ];
    const RESOURCE_ROLES: [ResourceRoleLayoutExpectation; 8] = [
        ResourceRoleLayoutExpectation {
            label: "renewable material",
            role: node_roles::RENEWABLE_MATERIAL_SOURCE,
            count: 3,
            nearest_at_most: None,
            far_threshold: Some(12),
            far_exact: None,
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "timber",
            role: node_roles::TIMBER_SOURCE,
            count: 27,
            nearest_at_most: None,
            far_threshold: Some(12),
            far_exact: Some(27),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "woodcutting",
            role: node_roles::WOODCUTTING_SOURCE,
            count: 24,
            nearest_at_most: None,
            far_threshold: Some(12),
            far_exact: Some(24),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "orchard",
            role: node_roles::ORCHARD_SOURCE,
            count: 1,
            nearest_at_most: None,
            far_threshold: Some(12),
            far_exact: None,
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "berry",
            role: node_roles::BERRY_SOURCE,
            count: 2,
            nearest_at_most: None,
            far_threshold: Some(12),
            far_exact: None,
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "fishing",
            role: node_roles::FISHING_SOURCE,
            count: 3,
            nearest_at_most: None,
            far_threshold: Some(12),
            far_exact: None,
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "stone",
            role: node_roles::STONE_SOURCE,
            count: 2,
            nearest_at_most: None,
            far_threshold: Some(14),
            far_exact: None,
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
        ResourceRoleLayoutExpectation {
            label: "grain",
            role: node_roles::GRAIN_SOURCE,
            count: 2,
            nearest_at_most: Some(10),
            far_threshold: Some(12),
            far_exact: Some(1),
            far_at_least: None,
            all_at_least: None,
            require_distance_spread: false,
        },
    ];
    const IGNORED_ROLES: [crate::gameplay::economy::ResourceNodeRole; 2] =
        [node_roles::LOOSE_PILE, node_roles::CARCASS_SOURCE];
    const FAR_FOOD_ROLES: [crate::gameplay::economy::ResourceNodeRole; 3] = [
        node_roles::ORCHARD_SOURCE,
        node_roles::BERRY_SOURCE,
        node_roles::FISHING_SOURCE,
    ];
    const FAR_MATERIAL_ROLES: [crate::gameplay::economy::ResourceNodeRole; 4] = [
        node_roles::RENEWABLE_MATERIAL_SOURCE,
        node_roles::TIMBER_SOURCE,
        node_roles::STONE_SOURCE,
        node_roles::GRAIN_SOURCE,
    ];
    const FAR_GROUPS: [FarDistanceGroupExpectation; 2] = [
        FarDistanceGroupExpectation {
            label: "food",
            roles: &FAR_FOOD_ROLES,
            minimum_count: 3,
        },
        FarDistanceGroupExpectation {
            label: "material",
            roles: &FAR_MATERIAL_ROLES,
            minimum_count: 5,
        },
    ];

    pub const RESOURCE_LAYOUT: ScenarioResourceLayoutExpectation =
        ScenarioResourceLayoutExpectation {
            scenario_label: "sandbox",
            camp_center: GridPosition::new(16, 14),
            roles: &RESOURCE_ROLES,
            ignored_roles: &IGNORED_ROLES,
            far_groups: &FAR_GROUPS,
        };
}
