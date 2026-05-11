use std::hash::BuildHasher;

use crate::gameplay::{economy, settlement};
use crate::prelude::*;

use super::super::map::{GridPosition, NavigationGrid};
use super::blockers::{
    ResourceNodeBlocker, ResourceNodeBlockerOptions, ResourceNodeHarvestAccessState,
    aggregate_harvest_facet_blockers, resource_node_blocker,
};
use super::exploration::WorldExplorationRead;
use super::resource_nodes::{HarvestFacet, HarvestFacetOf, HarvestFacets, ResourceNode};

type HarvestSourceRootQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static GridPosition,
        Option<&'static economy::ResourceNodeKind>,
        Option<&'static HarvestFacets>,
    ),
    With<ResourceNode>,
>;

type HarvestFacetStateQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static economy::ResourceNodeStock,
        Option<&'static economy::HarvestAccessRequirement>,
        Option<&'static economy::ResourceNodeRenewal>,
        Option<&'static economy::SeasonalNodeState>,
        Option<&'static economy::HarvestWorkProfile>,
    ),
    With<HarvestFacet>,
>;

#[derive(SystemParam)]
pub struct HarvestSourceResolver<'w, 's> {
    navigation: Query<'w, 's, &'static NavigationGrid, With<super::super::WorldMap>>,
    exploration: Option<Res<'w, super::exploration::WorldExplorationState>>,
    resource_nodes: HarvestSourceRootQuery<'w, 's>,
    facet_owners: Query<'w, 's, &'static HarvestFacetOf, With<HarvestFacet>>,
    facets: HarvestFacetStateQuery<'w, 's>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HarvestSourceFacetState {
    entity: Entity,
    stock: economy::ResourceNodeStock,
    access: economy::HarvestAccessRequirement,
    renewal: Option<economy::ResourceNodeRenewal>,
    seasonal_state: Option<economy::SeasonalNodeState>,
    harvest_work: Option<economy::HarvestWorkProfile>,
}

trait HarvestSourceBlockerView {
    fn visit_blocker_facets(&self, visit: &mut dyn FnMut(HarvestSourceFacetState));

    fn blocker_at(
        &self,
        navigation: &NavigationGrid,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        self.blocker_with_access_rules_at(
            &economy::HarvestAccessRuleRegistry::default(),
            navigation,
            position,
        )
    }

    fn blocker_with_access_rules_at(
        &self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        let mut blockers = Vec::new();
        self.visit_blocker_facets(&mut |facet| {
            blockers.push(resource_node_blocker(
                navigation,
                facet.accessibility_state(position),
                ResourceNodeBlockerOptions::new().with_access_rules(access_rules),
            ));
        });
        aggregate_harvest_facet_blockers(blockers)
    }

    fn diagnostic_blocker_at<S: BuildHasher>(
        &self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        self.diagnostic_blocker_with_access_rules_at(
            &economy::HarvestAccessRuleRegistry::default(),
            navigation,
            occupied_cells,
            position,
        )
    }

    fn diagnostic_blocker_with_access_rules_at<S: BuildHasher>(
        &self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        let mut blockers = Vec::new();
        self.visit_blocker_facets(&mut |facet| {
            blockers.push(resource_node_blocker(
                navigation,
                facet.accessibility_state(position),
                ResourceNodeBlockerOptions::diagnostics(occupied_cells)
                    .with_access_rules(access_rules),
            ));
        });
        aggregate_harvest_facet_blockers(blockers)
    }
}

impl HarvestSourceFacetState {
    pub const fn new(
        entity: Entity,
        stock: economy::ResourceNodeStock,
        access: economy::HarvestAccessRequirement,
        renewal: Option<economy::ResourceNodeRenewal>,
        seasonal_state: Option<economy::SeasonalNodeState>,
        harvest_work: Option<economy::HarvestWorkProfile>,
    ) -> Self {
        Self {
            entity,
            stock,
            access,
            renewal,
            seasonal_state,
            harvest_work,
        }
    }

    pub const fn entity(self) -> Entity {
        self.entity
    }

    pub const fn stock(self) -> economy::ResourceNodeStock {
        self.stock
    }

    pub fn resource(self) -> settlement::ResourceId {
        self.stock.resource()
    }

    pub const fn remaining(self) -> u32 {
        self.stock.remaining()
    }

    pub const fn access(self) -> economy::HarvestAccessRequirement {
        self.access
    }

    pub const fn renewal(self) -> Option<economy::ResourceNodeRenewal> {
        self.renewal
    }

    pub const fn seasonal_state(self) -> Option<economy::SeasonalNodeState> {
        self.seasonal_state
    }

    pub const fn harvest_work(self) -> Option<economy::HarvestWorkProfile> {
        self.harvest_work
    }

    pub fn matches_resource(self, resource: settlement::ResourceId) -> bool {
        self.stock.is_resource(resource)
    }

    fn accessibility_state(self, position: GridPosition) -> ResourceNodeHarvestAccessState {
        ResourceNodeHarvestAccessState::new(
            position,
            self.stock,
            self.access,
            self.renewal,
            self.seasonal_state,
        )
    }

    pub fn blocker(
        self,
        navigation: &NavigationGrid,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::blocker_at(&self, navigation, position)
    }

    pub fn blocker_with_access_rules(
        self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::blocker_with_access_rules_at(
            &self,
            access_rules,
            navigation,
            position,
        )
    }

    pub fn diagnostic_blocker<S: BuildHasher>(
        self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::diagnostic_blocker_at(
            &self,
            navigation,
            occupied_cells,
            position,
        )
    }

    pub fn diagnostic_blocker_with_access_rules<S: BuildHasher>(
        self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
        position: GridPosition,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::diagnostic_blocker_with_access_rules_at(
            &self,
            access_rules,
            navigation,
            occupied_cells,
            position,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HarvestSourceState {
    root: Entity,
    kind: economy::ResourceNodeKind,
    position: GridPosition,
    primary_facet: HarvestSourceFacetState,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HarvestSourceFacetsState {
    root: Entity,
    kind: economy::ResourceNodeKind,
    position: GridPosition,
    facets: Vec<HarvestSourceFacetState>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HarvestSourceResourceState {
    root: Entity,
    kind: economy::ResourceNodeKind,
    position: GridPosition,
    resource: settlement::ResourceId,
    facets: Vec<HarvestSourceFacetState>,
}

impl HarvestSourceBlockerView for HarvestSourceFacetState {
    fn visit_blocker_facets(&self, visit: &mut dyn FnMut(HarvestSourceFacetState)) {
        visit(*self);
    }
}

impl HarvestSourceState {
    pub const fn new(
        root: Entity,
        kind: economy::ResourceNodeKind,
        position: GridPosition,
        primary_facet: HarvestSourceFacetState,
    ) -> Self {
        Self {
            root,
            kind,
            position,
            primary_facet,
        }
    }

    pub const fn root(self) -> Entity {
        self.root
    }

    pub const fn kind(self) -> economy::ResourceNodeKind {
        self.kind
    }

    pub const fn position(self) -> GridPosition {
        self.position
    }

    pub const fn primary_facet(self) -> HarvestSourceFacetState {
        self.primary_facet
    }

    pub const fn primary_facet_entity(self) -> Entity {
        self.primary_facet.entity()
    }

    pub fn resource(self) -> settlement::ResourceId {
        self.primary_facet.resource()
    }

    pub const fn remaining(self) -> u32 {
        self.primary_facet.remaining()
    }

    pub const fn stock(self) -> economy::ResourceNodeStock {
        self.primary_facet.stock()
    }

    pub const fn access(self) -> economy::HarvestAccessRequirement {
        self.primary_facet.access()
    }

    pub const fn renewal(self) -> Option<economy::ResourceNodeRenewal> {
        self.primary_facet.renewal()
    }

    pub const fn seasonal_state(self) -> Option<economy::SeasonalNodeState> {
        self.primary_facet.seasonal_state()
    }

    pub const fn harvest_work(self) -> Option<economy::HarvestWorkProfile> {
        self.primary_facet.harvest_work()
    }

    pub fn matches_resource(self, resource: settlement::ResourceId) -> bool {
        self.primary_facet.matches_resource(resource)
    }

    pub fn label(self, name: Option<&Name>, node_catalog: &economy::NodeCatalog) -> String {
        name.map_or_else(
            || node_catalog.display_label(self.kind),
            ToString::to_string,
        )
    }

    pub fn is_known(self, exploration: WorldExplorationRead<'_>) -> bool {
        exploration.static_source_is_known(self.position)
    }

    pub fn blocker(self, navigation: &NavigationGrid) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::blocker_at(&self, navigation, self.position)
    }

    pub fn blocker_with_access_rules(
        self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::blocker_with_access_rules_at(
            &self,
            access_rules,
            navigation,
            self.position,
        )
    }

    pub fn diagnostic_blocker<S: BuildHasher>(
        self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::diagnostic_blocker_at(
            &self,
            navigation,
            occupied_cells,
            self.position,
        )
    }

    pub fn diagnostic_blocker_with_access_rules<S: BuildHasher>(
        self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::diagnostic_blocker_with_access_rules_at(
            &self,
            access_rules,
            navigation,
            occupied_cells,
            self.position,
        )
    }
}

impl HarvestSourceBlockerView for HarvestSourceState {
    fn visit_blocker_facets(&self, visit: &mut dyn FnMut(HarvestSourceFacetState)) {
        visit(self.primary_facet);
    }
}

impl HarvestSourceFacetsState {
    pub const fn new(
        root: Entity,
        kind: economy::ResourceNodeKind,
        position: GridPosition,
        facets: Vec<HarvestSourceFacetState>,
    ) -> Self {
        Self {
            root,
            kind,
            position,
            facets,
        }
    }

    pub const fn root(&self) -> Entity {
        self.root
    }

    pub const fn kind(&self) -> economy::ResourceNodeKind {
        self.kind
    }

    pub const fn position(&self) -> GridPosition {
        self.position
    }

    pub fn facets(&self) -> &[HarvestSourceFacetState] {
        &self.facets
    }

    pub fn label(&self, name: Option<&Name>, node_catalog: &economy::NodeCatalog) -> String {
        name.map_or_else(
            || node_catalog.display_label(self.kind),
            ToString::to_string,
        )
    }

    pub fn is_known(&self, exploration: WorldExplorationRead<'_>) -> bool {
        exploration.static_source_is_known(self.position)
    }

    pub fn primary_facet(&self) -> Option<HarvestSourceFacetState> {
        self.facets.first().copied()
    }

    pub fn matches_resource(&self, resource: settlement::ResourceId) -> bool {
        self.facets
            .iter()
            .any(|facet| facet.matches_resource(resource))
    }

    pub fn resources(&self) -> Vec<settlement::ResourceId> {
        let mut resources = BTreeSet::new();
        for facet in &self.facets {
            resources.insert(facet.resource());
        }
        resources.into_iter().collect()
    }

    pub fn resource_state(
        &self,
        resource: settlement::ResourceId,
    ) -> Option<HarvestSourceResourceState> {
        let facets = self
            .facets
            .iter()
            .copied()
            .filter(|facet| facet.matches_resource(resource))
            .collect::<Vec<_>>();
        if facets.is_empty() {
            return None;
        }

        Some(HarvestSourceResourceState::new(
            self.root,
            self.kind,
            self.position,
            resource,
            facets,
        ))
    }
}

impl HarvestSourceResourceState {
    pub const fn new(
        root: Entity,
        kind: economy::ResourceNodeKind,
        position: GridPosition,
        resource: settlement::ResourceId,
        facets: Vec<HarvestSourceFacetState>,
    ) -> Self {
        Self {
            root,
            kind,
            position,
            resource,
            facets,
        }
    }

    pub const fn root(&self) -> Entity {
        self.root
    }

    pub const fn kind(&self) -> economy::ResourceNodeKind {
        self.kind
    }

    pub const fn position(&self) -> GridPosition {
        self.position
    }

    pub const fn resource(&self) -> settlement::ResourceId {
        self.resource
    }

    pub fn facets(&self) -> &[HarvestSourceFacetState] {
        &self.facets
    }

    pub fn is_known(&self, exploration: WorldExplorationRead<'_>) -> bool {
        exploration.static_source_is_known(self.position)
    }

    pub fn total_remaining(&self) -> u32 {
        self.facets
            .iter()
            .fold(0, |total, facet| total.saturating_add(facet.remaining()))
    }

    pub fn blocker(&self, navigation: &NavigationGrid) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::blocker_at(self, navigation, self.position)
    }

    pub fn blocker_with_access_rules(
        &self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::blocker_with_access_rules_at(
            self,
            access_rules,
            navigation,
            self.position,
        )
    }

    pub fn diagnostic_blocker<S: BuildHasher>(
        &self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::diagnostic_blocker_at(
            self,
            navigation,
            occupied_cells,
            self.position,
        )
    }

    pub fn diagnostic_blocker_with_access_rules<S: BuildHasher>(
        &self,
        access_rules: &economy::HarvestAccessRuleRegistry,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition, S>,
    ) -> Option<ResourceNodeBlocker> {
        <Self as HarvestSourceBlockerView>::diagnostic_blocker_with_access_rules_at(
            self,
            access_rules,
            navigation,
            occupied_cells,
            self.position,
        )
    }
}

impl HarvestSourceBlockerView for HarvestSourceResourceState {
    fn visit_blocker_facets(&self, visit: &mut dyn FnMut(HarvestSourceFacetState)) {
        for &facet in &self.facets {
            visit(facet);
        }
    }
}

impl HarvestSourceResolver<'_, '_> {
    pub fn exploration_read(&self) -> Option<WorldExplorationRead<'_>> {
        if let Some(exploration) = self.exploration.as_deref() {
            return Some(WorldExplorationRead::from_state(exploration));
        }

        self.navigation.single().ok().map(|navigation| {
            WorldExplorationRead::legacy_full_visibility_for_tests(navigation.dimensions())
        })
    }

    pub fn harvest_source_is_known(&self, entity: Entity) -> bool {
        let Some(exploration) = self.exploration_read() else {
            return false;
        };
        self.harvest_source_facets_state(entity)
            .is_some_and(|source| source.is_known(exploration))
    }

    pub fn resource_node_primary_harvest_facet(&self, root: Entity) -> Option<Entity> {
        self.resource_nodes
            .get(root)
            .ok()
            .and_then(|(_, _, facets)| facets.and_then(HarvestFacets::first))
    }

    pub fn harvest_source_root(&self, entity: Entity) -> Option<Entity> {
        if let Ok(owner) = self.facet_owners.get(entity) {
            return Some(owner.owner());
        }

        self.resource_nodes.get(entity).ok().map(|_| entity)
    }

    #[cfg(test)]
    pub fn harvest_source_primary_facet_entity(&self, entity: Entity) -> Option<Entity> {
        if self.facets.get(entity).is_ok() {
            return Some(entity);
        }

        let root = self.harvest_source_root(entity)?;
        self.resource_node_primary_harvest_facet(root)
    }

    pub fn harvest_source_facets_state(&self, entity: Entity) -> Option<HarvestSourceFacetsState> {
        let root = self.harvest_source_root(entity)?;
        let (position, kind, facets) = self.resource_nodes.get(root).ok()?;
        let facets = facets?
            .iter()
            .filter_map(|facet| self.harvest_facet_state(facet))
            .collect::<Vec<_>>();
        if facets.is_empty() {
            return None;
        }

        Some(HarvestSourceFacetsState::new(
            root,
            kind.copied().unwrap_or_default(),
            *position,
            facets,
        ))
    }

    pub fn harvest_source_state_for_resource(
        &self,
        entity: Entity,
        resource: settlement::ResourceId,
    ) -> Option<HarvestSourceState> {
        let root = self.harvest_source_root(entity)?;
        let (position, kind, _) = self.resource_nodes.get(root).ok()?;
        let facet = self.harvest_source_facet_entity_for_resource(entity, resource)?;
        let facet_state = self.harvest_facet_state(facet)?;

        Some(HarvestSourceState::new(
            root,
            kind.copied().unwrap_or_default(),
            *position,
            facet_state,
        ))
    }

    fn harvest_source_facet_entity_for_resource(
        &self,
        entity: Entity,
        resource: settlement::ResourceId,
    ) -> Option<Entity> {
        if let Ok((stock, _, _, _, _)) = self.facets.get(entity) {
            return stock.is_resource(resource).then_some(entity);
        }

        let root = self.harvest_source_root(entity)?;
        let (_, _, facets) = self.resource_nodes.get(root).ok()?;
        facets?.iter().find(|facet| {
            self.facets
                .get(*facet)
                .ok()
                .is_some_and(|(stock, _, _, _, _)| stock.is_resource(resource))
        })
    }

    fn harvest_facet_state(&self, facet: Entity) -> Option<HarvestSourceFacetState> {
        let (stock, access, renewal, seasonal_state, harvest_work) = self.facets.get(facet).ok()?;
        Some(HarvestSourceFacetState::new(
            facet,
            *stock,
            access
                .copied()
                .unwrap_or(economy::HarvestAccessRequirementId::from_authored_key(
                    "adjacent_walkable",
                )),
            renewal.copied(),
            seasonal_state.copied(),
            harvest_work.copied(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::world::resource_node_interaction_cells;

    fn raw_fish() -> settlement::ResourceId {
        economy::test_id("raw_fish")
    }

    fn harvest_facet(entity: u32, remaining: u32) -> HarvestSourceFacetState {
        HarvestSourceFacetState::new(
            Entity::from_raw_u32(entity).unwrap(),
            economy::ResourceNodeStock::new(raw_fish(), remaining),
            economy::test_harvest_access_requirement("adjacent_walkable"),
            None,
            None,
            None,
        )
    }

    #[test]
    fn single_facet_sources_share_the_same_blocker_wrappers() {
        let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1).build();
        let position = GridPosition::new(2, 2);
        let facet = harvest_facet(1, 0);
        let source = HarvestSourceState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            facet,
        );
        let resource = HarvestSourceResourceState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            raw_fish(),
            vec![facet],
        );

        assert_eq!(
            facet.blocker(&navigation, position),
            Some(ResourceNodeBlocker::Depleted)
        );
        assert_eq!(
            source.blocker(&navigation),
            facet.blocker(&navigation, position)
        );
        assert_eq!(
            resource.blocker(&navigation),
            facet.blocker(&navigation, position)
        );
    }

    #[test]
    fn diagnostic_blocker_wrappers_stay_aligned_across_harvest_source_states() {
        let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1).build();
        let position = GridPosition::new(2, 2);
        let occupied_cells = resource_node_interaction_cells(&navigation, position)
            .into_iter()
            .collect::<HashSet<_>>();
        let facet = harvest_facet(1, 2);
        let source = HarvestSourceState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            facet,
        );
        let resource = HarvestSourceResourceState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            raw_fish(),
            vec![facet],
        );

        assert_eq!(
            facet.diagnostic_blocker(&navigation, &occupied_cells, position),
            Some(ResourceNodeBlocker::Occupied)
        );
        assert_eq!(
            source.diagnostic_blocker(&navigation, &occupied_cells),
            facet.diagnostic_blocker(&navigation, &occupied_cells, position)
        );
        assert_eq!(
            resource.diagnostic_blocker(&navigation, &occupied_cells),
            facet.diagnostic_blocker(&navigation, &occupied_cells, position)
        );
    }

    #[test]
    fn multi_facet_resource_states_keep_aggregate_blocker_behavior() {
        let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1).build();
        let position = GridPosition::new(2, 2);
        let resource = HarvestSourceResourceState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            raw_fish(),
            vec![harvest_facet(1, 0), harvest_facet(2, 2)],
        );

        assert_eq!(resource.blocker(&navigation), None);
    }

    #[test]
    fn static_source_known_helpers_stay_aligned_across_harvest_source_views() {
        let position = GridPosition::new(2, 2);
        let facet = harvest_facet(1, 2);
        let source = HarvestSourceState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            facet,
        );
        let facets = HarvestSourceFacetsState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            vec![facet],
        );
        let resource = HarvestSourceResourceState::new(
            Entity::from_raw_u32(10).unwrap(),
            economy::ResourceNodeKind::default(),
            position,
            raw_fish(),
            vec![facet],
        );
        let mut exploration = super::super::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(5, 5));

        let read = WorldExplorationRead::from_state(&exploration);
        assert!(!source.is_known(read));
        assert!(!facets.is_known(read));
        assert!(!resource.is_known(read));

        exploration.reveal_radius(position, 0);
        let read = WorldExplorationRead::from_state(&exploration);
        assert!(source.is_known(read));
        assert!(facets.is_known(read));
        assert!(resource.is_known(read));
    }
}
