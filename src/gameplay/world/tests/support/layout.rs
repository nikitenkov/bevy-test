use super::bootstrap::{
    ScenarioResourceAmountSnapshot, ScenarioStarterStashSnapshot, starter_stash_snapshot,
};
use super::snapshots::{building_positions, construction_sites, open_job_count, resource_nodes};
use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionState, ConstructionTarget,
};
use crate::gameplay::economy::{ResourceNodeRole, StorageAccess, test_id, test_support};
use crate::gameplay::jobs::JobKind;
use crate::gameplay::settlement::{
    BelongsToHousehold, BelongsToSettlement, Citizen, CitizenCapabilities, CitizenLifeStage,
    Household, HouseholdMembers, ResourceSummary, SettlementStorageSummary,
};
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

#[derive(Debug, Clone, Copy)]
pub struct PlayerPopulationExpectation {
    pub adult_citizens: usize,
    pub households: usize,
    pub household_size: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct StarterStashResourceExpectation {
    pub resource: &'static str,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct SettlementStorageExpectation {
    pub resource: &'static str,
    pub total_owned: u32,
    pub fetchable_public: u32,
    pub reserved_or_committed: u32,
}

#[derive(Debug, Clone)]
pub struct ConstructionSiteExpectation {
    pub target: &'static str,
    pub state: ConstructionState,
    pub position: GridPosition,
}

#[derive(Debug, Clone)]
pub struct StarterCampExpectation {
    pub starter_huts: &'static [GridPosition],
    pub stash_access: StorageAccess,
    pub stash_position: GridPosition,
    pub stash_contents: &'static [StarterStashResourceExpectation],
    pub storage_summaries: &'static [SettlementStorageExpectation],
    pub construction_sites: &'static [ConstructionSiteExpectation],
    pub minimum_open_jobs: &'static [(JobKind, usize)],
}

#[derive(Debug, Clone, Copy)]
pub struct ResourceRoleLayoutExpectation {
    pub label: &'static str,
    pub role: ResourceNodeRole,
    pub count: usize,
    pub nearest_at_most: Option<u32>,
    pub far_threshold: Option<u32>,
    pub far_exact: Option<usize>,
    pub far_at_least: Option<usize>,
    pub all_at_least: Option<u32>,
    pub require_distance_spread: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct FarDistanceGroupExpectation {
    pub label: &'static str,
    pub roles: &'static [ResourceNodeRole],
    pub minimum_count: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct ScenarioResourceLayoutExpectation {
    pub scenario_label: &'static str,
    pub camp_center: GridPosition,
    pub roles: &'static [ResourceRoleLayoutExpectation],
    pub ignored_roles: &'static [ResourceNodeRole],
    pub far_groups: &'static [FarDistanceGroupExpectation],
}

pub fn assert_player_population(
    world: &mut World,
    settlement_entity: Entity,
    expectation: &PlayerPopulationExpectation,
) {
    let mut citizen_query = world.query::<(
        &Citizen,
        &CitizenLifeStage,
        &CitizenCapabilities,
        &BelongsToHousehold,
        &BelongsToSettlement,
    )>();
    let citizens: Vec<_> = citizen_query
        .iter(world)
        .filter(
            |(_citizen, _life_stage, _capabilities, _household, belongs_to)| {
                belongs_to.settlement() == settlement_entity
            },
        )
        .collect();
    assert_eq!(citizens.len(), expectation.adult_citizens);
    assert!(citizens.iter().all(
        |(_citizen, life_stage, capabilities, _household, _belongs_to)| {
            **life_stage == CitizenLifeStage::Adult
                && **capabilities == CitizenCapabilities::default()
        }
    ));

    let mut household_query =
        world.query::<(&Household, &HouseholdMembers, &BelongsToSettlement)>();
    let households: Vec<_> = household_query
        .iter(world)
        .filter(|(_household, _members, belongs_to)| belongs_to.settlement() == settlement_entity)
        .collect();
    assert_eq!(households.len(), expectation.households);
    assert!(
        households
            .iter()
            .all(|(_household, members, _belongs_to)| members.len() == expectation.household_size)
    );
}

pub fn assert_starter_camp(
    world: &mut World,
    settlement_entity: Entity,
    expectation: &StarterCampExpectation,
) {
    let starter_huts = building_positions(
        world,
        crate::gameplay::world::tests::support::building_kind("hut"),
    );
    assert_eq!(starter_huts, expectation.starter_huts);

    let stash = starter_stash_snapshot(world);
    assert_eq!(
        stash,
        ScenarioStarterStashSnapshot {
            access: expectation.stash_access,
            position: expectation.stash_position,
            contents: expectation
                .stash_contents
                .iter()
                .map(|item| ScenarioResourceAmountSnapshot {
                    resource: item.resource.to_string(),
                    amount: item.amount,
                })
                .collect(),
        }
    );

    let summary = world
        .get::<SettlementStorageSummary>(settlement_entity)
        .unwrap();
    for storage in expectation.storage_summaries {
        assert_eq!(
            summary.get(test_id(storage.resource)),
            Some(&ResourceSummary {
                total_owned: storage.total_owned,
                fetchable_public: storage.fetchable_public,
                reserved_or_committed: storage.reserved_or_committed,
            })
        );
    }

    let sites = construction_sites(world);
    assert_eq!(sites.len(), expectation.construction_sites.len());
    for site in expectation.construction_sites {
        assert!(
            sites.contains(&site.clone().as_snapshot()),
            "missing expected starter camp construction site at {:?}",
            site.position
        );
    }

    for (job_kind, minimum) in expectation.minimum_open_jobs {
        assert!(open_job_count(world, *job_kind) >= *minimum);
    }
}

pub fn assert_scenario_resource_layout(
    world: &mut World,
    expectation: &ScenarioResourceLayoutExpectation,
) {
    let node_catalog = test_support::test_node_catalog();
    let mut observed = expectation
        .roles
        .iter()
        .map(ObservedRoleLayout::new)
        .collect::<Vec<_>>();

    for snapshot in resource_nodes(world) {
        let distance = snapshot
            .position
            .manhattan_distance(expectation.camp_center);
        let definition = snapshot.kind.definition(&node_catalog);
        let mut matched_role = false;
        for role in &mut observed {
            if definition.has_role(role.expectation.role) {
                role.observe(distance);
                matched_role = true;
            }
        }
        if matched_role {
            continue;
        }
        if expectation
            .ignored_roles
            .iter()
            .any(|role| definition.has_role(*role))
        {
            continue;
        }
        panic!(
            "unexpected {} layout node kind index {}",
            expectation.scenario_label,
            snapshot.kind.raw()
        );
    }

    for role in &observed {
        role.assert(expectation.scenario_label);
    }

    for group in expectation.far_groups {
        let far_count = observed
            .iter()
            .filter(|role| group.roles.contains(&role.expectation.role))
            .map(|role| role.far_count)
            .sum::<usize>();
        assert!(
            far_count >= group.minimum_count,
            "{} should keep at least {} far {} sources, found {}",
            expectation.scenario_label,
            group.minimum_count,
            group.label,
            far_count
        );
    }
}

#[derive(Debug)]
struct ObservedRoleLayout<'a> {
    expectation: &'a ResourceRoleLayoutExpectation,
    count: usize,
    nearest_distance: Option<u32>,
    farthest_distance: Option<u32>,
    far_count: usize,
}

impl<'a> ObservedRoleLayout<'a> {
    const fn new(expectation: &'a ResourceRoleLayoutExpectation) -> Self {
        Self {
            expectation,
            count: 0,
            nearest_distance: None,
            farthest_distance: None,
            far_count: 0,
        }
    }

    fn observe(&mut self, distance: u32) {
        self.count += 1;
        self.nearest_distance = Some(
            self.nearest_distance
                .map_or(distance, |current| current.min(distance)),
        );
        self.farthest_distance = Some(
            self.farthest_distance
                .map_or(distance, |current| current.max(distance)),
        );
        if self
            .expectation
            .far_threshold
            .is_some_and(|threshold| distance >= threshold)
        {
            self.far_count += 1;
        }
    }

    fn assert(&self, scenario_label: &str) {
        assert_eq!(
            self.count, self.expectation.count,
            "{} should seed {} {} nodes",
            scenario_label, self.expectation.count, self.expectation.label
        );
        if let Some(maximum) = self.expectation.nearest_at_most {
            assert!(
                self.nearest_distance
                    .is_some_and(|distance| distance <= maximum),
                "{} should keep a {} node within {} cells of the camp, found {:?}",
                scenario_label,
                self.expectation.label,
                maximum,
                self.nearest_distance
            );
        }
        if let Some(minimum) = self.expectation.all_at_least {
            assert!(
                self.nearest_distance
                    .is_some_and(|distance| distance >= minimum),
                "{} should keep every {} node at least {} cells from the camp, found {:?}",
                scenario_label,
                self.expectation.label,
                minimum,
                self.nearest_distance
            );
        }
        if let Some(expected_far_count) = self.expectation.far_exact {
            assert_eq!(
                self.far_count, expected_far_count,
                "{} should keep exactly {} far {} nodes",
                scenario_label, expected_far_count, self.expectation.label
            );
        }
        if let Some(minimum_far_count) = self.expectation.far_at_least {
            assert!(
                self.far_count >= minimum_far_count,
                "{} should keep at least {} far {} nodes, found {}",
                scenario_label,
                minimum_far_count,
                self.expectation.label,
                self.far_count
            );
        }
        if self.expectation.require_distance_spread {
            assert!(
                self.farthest_distance
                    .zip(self.nearest_distance)
                    .is_some_and(|(farthest, nearest)| farthest > nearest),
                "{} should keep varied {} distances, found nearest {:?} and farthest {:?}",
                scenario_label,
                self.expectation.label,
                self.nearest_distance,
                self.farthest_distance
            );
        }
    }
}

impl ConstructionSiteExpectation {
    fn as_snapshot(self) -> super::snapshots::ConstructionSiteSnapshot {
        super::snapshots::ConstructionSiteSnapshot {
            target: ConstructionTarget(BuildingContentId::from(self.target)),
            state: self.state,
            position: self.position,
        }
    }
}
