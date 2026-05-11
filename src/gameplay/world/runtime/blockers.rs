use std::hash::BuildHasher;

use strum::{Display, IntoStaticStr};

use crate::gameplay::economy;
use crate::prelude::*;

use super::super::map::{GridPosition, GridRect, NavigationGrid};

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr, Display)]
pub enum ResourceNodeBlocker {
    #[strum(serialize = "depleted")]
    Depleted,
    #[strum(serialize = "regrowing")]
    Regrowing,
    #[strum(serialize = "out of season")]
    OutOfSeason,
    #[strum(serialize = "no reachable approach")]
    NoReachableApproach,
    #[strum(serialize = "no reachable bank")]
    NoReachableBank,
    #[strum(serialize = "interaction cells occupied")]
    Occupied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestAccessibilityAnalysis {
    access_blocker: Option<ResourceNodeBlocker>,
    availability_blocker: Option<ResourceNodeBlocker>,
    interaction_cells_occupied: Option<bool>,
}

impl HarvestAccessibilityAnalysis {
    pub const fn runtime_blocker(self) -> Option<ResourceNodeBlocker> {
        match self.access_blocker {
            Some(blocker) => Some(blocker),
            None => self.availability_blocker,
        }
    }

    pub const fn diagnostic_blocker(self) -> Option<ResourceNodeBlocker> {
        match self.runtime_blocker() {
            Some(blocker) => Some(blocker),
            None if matches!(self.interaction_cells_occupied, Some(true)) => {
                Some(ResourceNodeBlocker::Occupied)
            }
            None => None,
        }
    }
}

pub const fn resource_node_blocker_priority(blocker: ResourceNodeBlocker) -> u8 {
    match blocker {
        ResourceNodeBlocker::Occupied => 5,
        ResourceNodeBlocker::NoReachableBank => 4,
        ResourceNodeBlocker::NoReachableApproach => 3,
        ResourceNodeBlocker::OutOfSeason => 2,
        ResourceNodeBlocker::Regrowing => 1,
        ResourceNodeBlocker::Depleted => 0,
    }
}

pub fn dominant_resource_node_blocker(
    blockers: &[ResourceNodeBlocker],
) -> Option<ResourceNodeBlocker> {
    // Single pass: tally each variant's count into a fixed array indexed by
    // its priority value (0 = Depleted … 5 = Occupied).
    let mut tally = [0usize; 6];
    for &blocker in blockers {
        tally[resource_node_blocker_priority(blocker) as usize] += 1;
    }

    // All variants with a non-zero count are candidates. Among them, pick the
    // one whose (count, priority) pair is greatest — matching the previous
    // tie-breaking semantics.
    const ALL: [ResourceNodeBlocker; 6] = [
        ResourceNodeBlocker::Depleted,
        ResourceNodeBlocker::Regrowing,
        ResourceNodeBlocker::OutOfSeason,
        ResourceNodeBlocker::NoReachableApproach,
        ResourceNodeBlocker::NoReachableBank,
        ResourceNodeBlocker::Occupied,
    ];
    ALL.into_iter()
        .enumerate()
        .filter(|(priority, _)| tally[*priority] > 0)
        .max_by_key(|(priority, _)| (tally[*priority], *priority))
        .map(|(_, blocker)| blocker)
}

pub fn aggregate_harvest_facet_blockers(
    blockers: impl IntoIterator<Item = Option<ResourceNodeBlocker>>,
) -> Option<ResourceNodeBlocker> {
    let mut collected_blockers = Vec::new();
    for blocker in blockers {
        let blocker = blocker?;
        collected_blockers.push(blocker);
    }
    dominant_resource_node_blocker(&collected_blockers)
}

pub fn resource_node_interaction_cells(
    navigation: &NavigationGrid,
    position: GridPosition,
) -> Vec<GridPosition> {
    let coords = position.coords();
    navigation.interaction_cells(GridRect::new(coords.x, coords.y, 1, 1))
}

fn unreachable_harvest_access_blocker(
    access_rules: &economy::HarvestAccessRuleRegistry,
    navigation: &NavigationGrid,
    position: GridPosition,
    access: economy::HarvestAccessRequirement,
) -> Option<ResourceNodeBlocker> {
    (!access_rules.can_reach(access, navigation, position))
        .then_some(access_rules.unreachable_blocker(access))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceNodeHarvestAccessState {
    position: GridPosition,
    stock: economy::ResourceNodeStock,
    access: economy::HarvestAccessRequirement,
    renewal: Option<economy::ResourceNodeRenewal>,
    seasonal_state: Option<economy::SeasonalNodeState>,
}

impl ResourceNodeHarvestAccessState {
    pub const fn new(
        position: GridPosition,
        stock: economy::ResourceNodeStock,
        access: economy::HarvestAccessRequirement,
        renewal: Option<economy::ResourceNodeRenewal>,
        seasonal_state: Option<economy::SeasonalNodeState>,
    ) -> Self {
        Self {
            position,
            stock,
            access,
            renewal,
            seasonal_state,
        }
    }

    fn interaction_cells_occupied<S: BuildHasher>(
        self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
    ) -> bool {
        let coords = self.position.coords();
        let interaction = navigation.interaction_fringe(GridRect::new(coords.x, coords.y, 1, 1));
        interaction.all_occupied(occupied_cells)
    }
}

#[derive(Clone, Copy)]
pub struct ResourceNodeBlockerOptions<'a, S: BuildHasher = std::collections::hash_map::RandomState>
{
    access_rules: Option<&'a economy::HarvestAccessRuleRegistry>,
    occupied_cells: Option<&'a HashSet<GridPosition, S>>,
}

impl<'a> ResourceNodeBlockerOptions<'a> {
    pub const fn new() -> Self {
        Self {
            access_rules: None,
            occupied_cells: None,
        }
    }
}

impl<'a> Default for ResourceNodeBlockerOptions<'a> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, S: BuildHasher> ResourceNodeBlockerOptions<'a, S> {
    pub const fn diagnostics(occupied_cells: &'a HashSet<GridPosition, S>) -> Self {
        Self {
            access_rules: None,
            occupied_cells: Some(occupied_cells),
        }
    }

    pub const fn with_access_rules(
        mut self,
        access_rules: &'a economy::HarvestAccessRuleRegistry,
    ) -> Self {
        self.access_rules = Some(access_rules);
        self
    }
}

fn availability_blocker(state: ResourceNodeHarvestAccessState) -> Option<ResourceNodeBlocker> {
    if !state.stock.is_depleted() {
        return None;
    }

    if state
        .seasonal_state
        .is_some_and(|season| season.status() == economy::SeasonalNodeStatus::Dormant)
    {
        return Some(ResourceNodeBlocker::OutOfSeason);
    }

    state
        .renewal
        .filter(|renewal| renewal.is_regrowing(state.stock.remaining()))
        .map_or(Some(ResourceNodeBlocker::Depleted), |_| {
            Some(ResourceNodeBlocker::Regrowing)
        })
}

pub fn analyze_resource_node_accessibility_with_access_rules(
    access_rules: &economy::HarvestAccessRuleRegistry,
    navigation: &NavigationGrid,
    state: ResourceNodeHarvestAccessState,
    interaction_cells_occupied: Option<bool>,
) -> HarvestAccessibilityAnalysis {
    HarvestAccessibilityAnalysis {
        access_blocker: unreachable_harvest_access_blocker(
            access_rules,
            navigation,
            state.position,
            state.access,
        ),
        availability_blocker: availability_blocker(state),
        interaction_cells_occupied,
    }
}

pub fn resource_node_blocker<S: BuildHasher>(
    navigation: &NavigationGrid,
    state: ResourceNodeHarvestAccessState,
    options: ResourceNodeBlockerOptions<'_, S>,
) -> Option<ResourceNodeBlocker> {
    let default_access_rules = economy::HarvestAccessRuleRegistry::default();
    let analysis = analyze_resource_node_accessibility_with_access_rules(
        options.access_rules.unwrap_or(&default_access_rules),
        navigation,
        state,
        options
            .occupied_cells
            .map(|occupied_cells| state.interaction_cells_occupied(navigation, occupied_cells)),
    );

    if options.occupied_cells.is_some() {
        analysis.diagnostic_blocker()
    } else {
        analysis.runtime_blocker()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::world::{WildlifeSpeciesId, WildlifeSpeciesRegistry};

    fn raw_fish() -> crate::gameplay::settlement::ResourceId {
        test_id("raw_fish")
    }

    fn blocked_navigation_around(position: GridPosition) -> NavigationGrid {
        let coords = position.coords();
        let mut blocked_cells = Vec::new();
        for y in -1..=1 {
            for x in -1..=1 {
                if x == 0 && y == 0 {
                    continue;
                }
                blocked_cells.push(GridPosition::new(coords.x + x, coords.y + y));
            }
        }
        NavigationGridBuilder::new(UVec2::new(5, 5), 1)
            .building_cells(&blocked_cells)
            .build()
    }

    #[test]
    fn wildlife_and_blocker_labels_remain_stable() {
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let fauna_labels = [
            (WildlifeSpeciesId::from_authored_key("wild_pig"), "Wild Pig"),
            (WildlifeSpeciesId::from_authored_key("deer"), "Deer"),
        ];
        for (species, expected) in fauna_labels {
            assert_eq!(wildlife_registry.label(species), expected);
        }

        let blocker_labels = [
            (ResourceNodeBlocker::Depleted, "depleted"),
            (ResourceNodeBlocker::Regrowing, "regrowing"),
            (ResourceNodeBlocker::OutOfSeason, "out of season"),
            (
                ResourceNodeBlocker::NoReachableApproach,
                "no reachable approach",
            ),
            (ResourceNodeBlocker::NoReachableBank, "no reachable bank"),
            (ResourceNodeBlocker::Occupied, "interaction cells occupied"),
        ];
        for (blocker, expected) in blocker_labels {
            assert_eq!(Into::<&'static str>::into(blocker), expected);
        }
    }

    #[test]
    fn dominant_resource_node_blocker_selects_most_frequent_and_breaks_ties_by_priority() {
        // Empty slice → no dominant blocker.
        assert_eq!(dominant_resource_node_blocker(&[]), None);

        // Single entry → that entry wins.
        assert_eq!(
            dominant_resource_node_blocker(&[ResourceNodeBlocker::Regrowing]),
            Some(ResourceNodeBlocker::Regrowing),
        );

        // Clear majority → most frequent wins regardless of priority.
        assert_eq!(
            dominant_resource_node_blocker(&[
                ResourceNodeBlocker::Depleted,
                ResourceNodeBlocker::Depleted,
                ResourceNodeBlocker::Occupied,
            ]),
            Some(ResourceNodeBlocker::Depleted),
        );

        // Tie in count → higher-priority variant wins.
        // Depleted (priority 0) vs Occupied (priority 5): Occupied should win.
        assert_eq!(
            dominant_resource_node_blocker(&[
                ResourceNodeBlocker::Depleted,
                ResourceNodeBlocker::Occupied,
            ]),
            Some(ResourceNodeBlocker::Occupied),
        );
    }

    #[test]
    fn accessibility_analysis_only_projects_occupied_when_diagnostics_opt_in() {
        let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1).build();
        let state = ResourceNodeHarvestAccessState::new(
            GridPosition::new(2, 2),
            economy::ResourceNodeStock::new(raw_fish(), 2),
            economy::test_harvest_access_requirement("adjacent_walkable"),
            None,
            None,
        );

        let runtime = analyze_resource_node_accessibility_with_access_rules(
            &economy::HarvestAccessRuleRegistry::default(),
            &navigation,
            state,
            None,
        );
        assert_eq!(runtime.access_blocker, None);
        assert_eq!(runtime.availability_blocker, None);
        assert_eq!(runtime.interaction_cells_occupied, None);
        assert_eq!(runtime.runtime_blocker(), None);
        assert_eq!(runtime.diagnostic_blocker(), None);

        let diagnostics = analyze_resource_node_accessibility_with_access_rules(
            &economy::HarvestAccessRuleRegistry::default(),
            &navigation,
            state,
            Some(true),
        );
        assert_eq!(diagnostics.access_blocker, None);
        assert_eq!(diagnostics.availability_blocker, None);
        assert_eq!(diagnostics.interaction_cells_occupied, Some(true));
        assert_eq!(diagnostics.runtime_blocker(), None);
        assert_eq!(
            diagnostics.diagnostic_blocker(),
            Some(ResourceNodeBlocker::Occupied)
        );
    }

    #[test]
    fn diagnostic_blocker_matches_runtime_blocker_when_no_cells_are_occupied() {
        let position = GridPosition::new(2, 2);
        let accessible_navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1).build();
        let blocked_navigation = blocked_navigation_around(position);
        let occupied_cells = HashSet::<GridPosition>::new();
        let regrowing = Some(economy::ResourceNodeRenewal::new(
            4,
            1,
            crate::gameplay::world::GameTimeDuration::from_hours(12),
        ));

        for (navigation, stock, access, renewal, seasonal_state) in [
            (
                &accessible_navigation,
                economy::ResourceNodeStock::new(raw_fish(), 3),
                economy::test_harvest_access_requirement("adjacent_walkable"),
                None,
                None,
            ),
            (
                &accessible_navigation,
                economy::ResourceNodeStock::new(raw_fish(), 0),
                economy::test_harvest_access_requirement("adjacent_walkable"),
                None,
                None,
            ),
            (
                &accessible_navigation,
                economy::ResourceNodeStock::new(raw_fish(), 0),
                economy::test_harvest_access_requirement("adjacent_walkable"),
                regrowing,
                None,
            ),
            (
                &accessible_navigation,
                economy::ResourceNodeStock::new(raw_fish(), 0),
                economy::test_harvest_access_requirement("adjacent_walkable"),
                regrowing,
                Some(economy::SeasonalNodeState::new(
                    economy::SeasonalNodeStatus::Dormant,
                    Some(crate::gameplay::world::Season::Spring),
                )),
            ),
            (
                &blocked_navigation,
                economy::ResourceNodeStock::new(raw_fish(), 2),
                economy::test_harvest_access_requirement("adjacent_walkable"),
                None,
                None,
            ),
            (
                &blocked_navigation,
                economy::ResourceNodeStock::new(raw_fish(), 2),
                economy::test_harvest_access_requirement("shoreline_bank"),
                None,
                None,
            ),
        ] {
            assert_eq!(
                resource_node_blocker(
                    navigation,
                    ResourceNodeHarvestAccessState::new(
                        position,
                        stock,
                        access,
                        renewal,
                        seasonal_state,
                    ),
                    ResourceNodeBlockerOptions::diagnostics(&occupied_cells),
                ),
                resource_node_blocker(
                    navigation,
                    ResourceNodeHarvestAccessState::new(
                        position,
                        stock,
                        access,
                        renewal,
                        seasonal_state,
                    ),
                    ResourceNodeBlockerOptions::new(),
                ),
                "blocker drifted for access={access:?} stock={stock:?} renewal={renewal:?} seasonal_state={seasonal_state:?}"
            );
        }
    }

    #[test]
    fn diagnostic_blocker_reports_occupied_when_every_interaction_cell_is_taken() {
        let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1).build();
        let position = GridPosition::new(2, 2);
        let occupied_cells = resource_node_interaction_cells(&navigation, position)
            .into_iter()
            .collect::<HashSet<_>>();

        assert_eq!(
            resource_node_blocker(
                &navigation,
                ResourceNodeHarvestAccessState::new(
                    position,
                    economy::ResourceNodeStock::new(raw_fish(), 2),
                    economy::test_harvest_access_requirement("adjacent_walkable"),
                    None,
                    None,
                ),
                ResourceNodeBlockerOptions::diagnostics(&occupied_cells),
            ),
            Some(ResourceNodeBlocker::Occupied)
        );
        assert_eq!(
            resource_node_blocker(
                &navigation,
                ResourceNodeHarvestAccessState::new(
                    position,
                    economy::ResourceNodeStock::new(raw_fish(), 2),
                    economy::test_harvest_access_requirement("adjacent_walkable"),
                    None,
                    None,
                ),
                ResourceNodeBlockerOptions::new(),
            ),
            None
        );
    }
}
