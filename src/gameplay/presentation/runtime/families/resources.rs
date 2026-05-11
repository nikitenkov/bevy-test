use super::*;
use crate::gameplay::catalog::ResourceNodePresentationRegistry;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog, ResourceNodeKind, ResourceNodeStock};
use crate::gameplay::presentation::placeholder::{
    PlaceholderAssets, PlaceholderVisualSpec, configs::PlaceholderConfigs,
    resource_node_placeholder_visual_spec,
};
use crate::gameplay::presentation::support::RESOURCE_NODE_INTERACTION_METADATA;
use crate::gameplay::world::{
    ForestLifecycleStage, HarvestFacet, HarvestFacets, NavigationGrid, ResourceNode, WorldMap,
};

pub const RESOURCE_NODE_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::RESOURCE_NODE_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "ResourceNode",
            selection_priority: RESOURCE_NODE_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_resource_node_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits()
                    | FamilyVisualResourceDependencies::CONFIGS.bits()
                    | FamilyVisualResourceDependencies::RESOURCE_CATALOG.bits()
                    | FamilyVisualResourceDependencies::NODE_CATALOG.bits()
                    | FamilyVisualResourceDependencies::PRESENTATION_REGISTRY.bits()
                    | FamilyVisualResourceDependencies::EXPLORATION_REVISIONS.bits()
                    | FamilyVisualResourceDependencies::EXPLORATION_DEBUG_VIEW.bits(),
            ),
            dependent_lanes: PresentationDirty::empty(),
        },
    },
    add_to_app: register_resource_node_visual_family,
    #[cfg(test)]
    add_to_schedule: register_resource_node_visual_family_schedule,
};

#[derive(SystemParam)]
pub struct ResourceEntityQueries<'w, 's> {
    configs: Res<'w, PlaceholderConfigs>,
    resource_catalog: Res<'w, ResourceCatalog>,
    node_catalog: Res<'w, NodeCatalog>,
    presentation_registry: Res<'w, ResourceNodePresentationRegistry>,
    #[cfg_attr(not(test), allow(dead_code))]
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    exploration_mode: Option<Res<'w, crate::gameplay::world::ExplorationPresentationMode>>,
    #[cfg_attr(not(test), allow(dead_code))]
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    resource_nodes: Query<
        'w,
        's,
        (
            &'static GridPosition,
            &'static ResourceNodeKind,
            Option<&'static HarvestFacets>,
            Option<&'static ForestLifecycleStage>,
        ),
    >,
    harvest_facets: Query<'w, 's, &'static ResourceNodeStock, With<HarvestFacet>>,
}

impl ResourceEntityQueries<'_, '_> {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn exploration_read(&self) -> Option<crate::gameplay::world::WorldExplorationRead<'_>> {
        if let Some(exploration) = self.exploration.as_deref() {
            return Some(crate::gameplay::world::WorldExplorationRead::from_state(
                exploration,
            ));
        }

        self.navigation.single().ok().map(|navigation| {
            crate::gameplay::world::WorldExplorationRead::legacy_full_visibility_for_tests(
                navigation.dimensions(),
            )
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn resource_node_is_known(&self, entity: Entity) -> bool {
        let Some(exploration) = self.exploration_read() else {
            return false;
        };
        self.resource_nodes
            .get(entity)
            .ok()
            .is_some_and(|(position, _, _, _)| exploration.static_source_is_known(*position))
    }

    pub fn exploration_presentation_mode(
        &self,
    ) -> crate::gameplay::world::ExplorationPresentationMode {
        self.exploration_mode
            .as_deref()
            .copied()
            .unwrap_or_default()
    }
}

fn register_resource_node_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_resource_node_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_resource_node_visual_family_schedule(
    schedule: &mut Schedule,
    family: FamilyVisualDefinition,
) {
    schedule.add_systems(
        sync_resource_node_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

fn sync_resource_node_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    resource_nodes: Query<Entity, With<ResourceNode>>,
    queries: ResourceEntityQueries,
) {
    sync_landmark_family_visuals(
        &mut commands,
        &pieces_query,
        &resource_nodes,
        &queries,
        RESOURCE_NODE_VISUAL_FAMILY.definition.runtime,
        pick_volume_target_from_metadata(RESOURCE_NODE_INTERACTION_METADATA),
        |queries, entity| resource_node_visual_spec(queries, entity, &assets),
    );
}

pub fn resource_node_visual_spec(
    queries: &ResourceEntityQueries,
    entity: Entity,
    assets: &PlaceholderAssets,
) -> Option<PlaceholderVisualSpec> {
    let exploration = queries.exploration_read();
    let mode = queries.exploration_presentation_mode();
    queries
        .resource_nodes
        .extract_descriptor(entity, |(position, kind, facets, forest_stage)| {
            let is_known = exploration
                .is_some_and(|exploration| exploration.static_source_is_known(*position));
            if exploration.is_some()
                && !is_known
                && matches!(
                    mode,
                    crate::gameplay::world::ExplorationPresentationMode::Normal
                )
            {
                return None;
            }
            let summary = resource_node_visual_summary(queries, *kind, facets, forest_stage)?;
            let mut spec = resource_node_placeholder_visual_spec(
                *position,
                &summary,
                assets,
                &queries.configs,
                &queries.resource_catalog,
                &queries.node_catalog,
                &queries.presentation_registry,
            )?;
            if exploration.is_some()
                && !is_known
                && matches!(
                    mode,
                    crate::gameplay::world::ExplorationPresentationMode::DebugFullVision
                )
            {
                super::apply_debug_ghost_material(&mut spec, assets.debug_ghost_material.clone());
            }
            Some(spec)
        })
}

fn resource_node_visual_summary(
    queries: &ResourceEntityQueries,
    kind: ResourceNodeKind,
    facets: Option<&HarvestFacets>,
    forest_stage: Option<&ForestLifecycleStage>,
) -> Option<ResourceNodeVisualSummary> {
    if let Some(summary) = facets.and_then(|facets| {
        ResourceNodeVisualSummary::try_from_stocks(
            kind,
            facets
                .iter()
                .filter_map(|facet| queries.harvest_facets.get(facet).ok().copied()),
        )
    }) {
        return Some(summary);
    }

    let forest_stage = forest_stage.copied()?;
    if !matches!(
        forest_stage,
        ForestLifecycleStage::Stump | ForestLifecycleStage::Sapling
    ) {
        return None;
    }

    let primary_resource = kind
        .definition(&queries.node_catalog)
        .primary_fixed_resource()?;
    Some(
        ResourceNodeVisualSummary::single(kind, ResourceNodeStock::new(primary_resource, 0))
            .with_forest_stage(forest_stage),
    )
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::catalog::vanilla_ids::node_kinds;
    use crate::gameplay::presentation::placeholder::placeholder_test_world;
    use crate::gameplay::world::{ExplorationPresentationMode, WorldExplorationState};

    #[test]
    fn resource_node_known_helper_matches_static_discovery() {
        let mut world = placeholder_test_world(false);
        let node = world
            .spawn((
                ResourceNode,
                GridPosition::new(3, 2),
                node_kinds::TIMBER_TREE,
                ForestLifecycleStage::Sapling,
            ))
            .id();
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 8));
        world.insert_resource(exploration);
        let mut state = SystemState::<ResourceEntityQueries>::new(&mut world);
        let queries = state.get(&world);

        assert!(!queries.resource_node_is_known(node));

        drop(queries);
        world
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .reveal_radius(GridPosition::new(3, 2), 0);
        let queries = state.get(&world);
        assert!(queries.resource_node_is_known(node));
    }

    #[test]
    fn undiscovered_resource_nodes_have_no_visual_spec_in_normal_mode() {
        let mut world = placeholder_test_world(false);
        let node = world
            .spawn((
                ResourceNode,
                GridPosition::new(3, 2),
                node_kinds::TIMBER_TREE,
                ForestLifecycleStage::Sapling,
            ))
            .id();
        let mut exploration = WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 8));
        world.insert_resource(exploration);
        world.insert_resource(ExplorationPresentationMode::Normal);
        let mut state =
            SystemState::<(ResourceEntityQueries, Res<PlaceholderAssets>)>::new(&mut world);
        let initial_discovered_revision = world
            .resource::<WorldExplorationState>()
            .discovered_revision();

        let (queries, assets) = state.get(&world);
        assert!(!queries.resource_node_is_known(node));
        assert!(resource_node_visual_spec(&queries, node, &assets).is_none());
        assert_eq!(
            world
                .resource::<WorldExplorationState>()
                .discovered_revision(),
            initial_discovered_revision
        );
    }

    #[test]
    fn discovered_resource_nodes_keep_their_authored_visuals() {
        let mut world = placeholder_test_world(false);
        let node = world
            .spawn((
                ResourceNode,
                GridPosition::new(3, 2),
                node_kinds::TIMBER_TREE,
                ForestLifecycleStage::Sapling,
            ))
            .id();
        let mut exploration = WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 8));
        exploration.reveal_radius(GridPosition::new(3, 2), 0);
        world.insert_resource(exploration);
        world.insert_resource(ExplorationPresentationMode::Normal);
        let mut state =
            SystemState::<(ResourceEntityQueries, Res<PlaceholderAssets>)>::new(&mut world);

        let (queries, assets) = state.get(&world);
        let spec = resource_node_visual_spec(&queries, node, &assets)
            .expect("discovered node should keep its normal visual spec");
        assert!(queries.resource_node_is_known(node));
        assert_ne!(spec.material, assets.debug_ghost_material);
    }

    #[test]
    fn undiscovered_resource_nodes_use_debug_ghost_material_in_debug_full_vision() {
        let mut world = placeholder_test_world(false);
        let node = world
            .spawn((
                ResourceNode,
                GridPosition::new(3, 2),
                node_kinds::TIMBER_TREE,
                ForestLifecycleStage::Sapling,
            ))
            .id();
        let mut exploration = WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 8));
        world.insert_resource(exploration);
        world.insert_resource(ExplorationPresentationMode::DebugFullVision);
        let mut state =
            SystemState::<(ResourceEntityQueries, Res<PlaceholderAssets>)>::new(&mut world);
        let initial_discovered_revision = world
            .resource::<WorldExplorationState>()
            .discovered_revision();

        let (queries, assets) = state.get(&world);
        assert_eq!(
            queries.exploration_presentation_mode(),
            ExplorationPresentationMode::DebugFullVision
        );
        assert!(!queries.resource_node_is_known(node));
        let spec = resource_node_visual_spec(&queries, node, &assets)
            .expect("debug full vision should keep an undiscovered node ghosted");
        assert_eq!(spec.material, assets.debug_ghost_material);
        assert!(
            spec.pieces
                .iter()
                .all(|piece| piece.material == assets.debug_ghost_material)
        );
        assert_eq!(
            world
                .resource::<WorldExplorationState>()
                .discovered_revision(),
            initial_discovered_revision
        );
    }
}
