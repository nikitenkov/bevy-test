// Intentionally import the shared jobs feature vocabulary from the parent module.

use super::*;
use std::cmp::Reverse;
use std::collections::hash_map::Entry;

mod candidates;

mod demand;

use self::candidates::{
    HarvestNodeDemandInput, HuntPreyCandidateInput, group_harvest_node_demands,
    hunt_prey_candidates_from_inputs,
};
use self::demand::{
    HarvestDemandPlan, HarvestProviderPoolDemand,
    derive_harvest_resource_demands_with_public_capacity,
};
use crate::gameplay::jobs::demand::FoodProcurementBucket;
use crate::gameplay::jobs::harvest_actionability::{
    evaluate_harvest_source_actionability, resolve_harvest_delivery_actionability,
    resolve_harvest_delivery_actionability_for_sink,
};
use crate::gameplay::world::ForestLifecycleStage;

type ChangedHarvestNodeQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<ResourceNode>,
        Or<(
            Added<ResourceNode>,
            Changed<GridPosition>,
            Changed<ResourceNodeKind>,
            Changed<HarvestFacets>,
            Added<ForestLifecycleStage>,
            Changed<ForestLifecycleStage>,
        )>,
    ),
>;

type ChangedHarvestFacetQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<HarvestFacet>,
        Or<(
            Added<HarvestFacet>,
            Added<HarvestAccessRequirement>,
            Added<ResourceNodeRenewal>,
            Added<SeasonalNodeState>,
            Changed<HarvestFacetOf>,
            Changed<ResourceNodeStock>,
            Changed<HarvestAccessRequirement>,
            Changed<ResourceNodeRenewal>,
            Changed<SeasonalNodeState>,
        )>,
    ),
>;

type ChangedWildlifeQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Wildlife>,
        Or<(
            Added<Wildlife>,
            Changed<PhysicalPosition>,
            Changed<GridPosition>,
            Changed<LifeState>,
            Changed<WildlifeSpeciesId>,
            Changed<LivingMaturityStage>,
        )>,
    ),
>;

fn query_has_changes<T: bevy::ecs::query::QueryFilter>(query: &Query<Entity, T>) -> bool {
    !query.is_empty()
}

#[derive(Debug, Default)]
pub struct GatheringExplorationRevisionTracker {
    last_seen_discovered_revision: u64,
    last_seen_visible_revision: u64,
}

#[allow(clippy::too_many_arguments)]
pub fn mark_dirty_gathering_demand_from_world_changes(
    planning: Res<JobsPlanningSnapshot>,
    mut dirty_jobs: ResMut<DirtySettlementJobFamilies>,
    exploration: Option<Res<crate::gameplay::world::WorldExplorationState>>,
    mut exploration_revisions: Local<GatheringExplorationRevisionTracker>,
    blocked_jobs: BlockedPlannerManagedJobWakeupQuery<'_, '_>,
    changed_nodes: ChangedHarvestNodeQuery,
    changed_facets: ChangedHarvestFacetQuery,
    facet_owners: Query<&HarvestFacetOf>,
    changed_wildlife: ChangedWildlifeQuery,
    changed_navigation: Query<Entity, (With<WorldMap>, Changed<NavigationGrid>)>,
    mut removed_nodes: RemovedComponents<ResourceNode>,
    mut removed_facets: RemovedComponents<HarvestFacet>,
    mut removed_wildlife: RemovedComponents<Wildlife>,
    mut removed_access_requirements: RemovedComponents<HarvestAccessRequirement>,
    mut removed_renewal: RemovedComponents<ResourceNodeRenewal>,
    mut removed_seasonal_state: RemovedComponents<SeasonalNodeState>,
) {
    let changed_node_entities = changed_nodes.iter().collect::<BTreeSet<_>>();
    let changed_facet_sources = changed_facets
        .iter()
        .filter_map(|facet| facet_owners.get(facet).ok().map(|owner| owner.owner()))
        .collect::<BTreeSet<_>>();
    let removed_node_entities = removed_nodes.read().collect::<BTreeSet<_>>();
    let removed_nodes = !removed_node_entities.is_empty();
    let removed_facets = removed_facets.read().count() > 0;
    let removed_wildlife = removed_wildlife.read().count() > 0;
    let removed_access_requirements = removed_access_requirements.read().count() > 0;
    let removed_renewal = removed_renewal.read().count() > 0;
    let removed_seasonal_state = removed_seasonal_state.read().count() > 0;
    let navigation_changed = !changed_navigation.is_empty();
    let discovered_revision_changed = exploration.as_deref().is_some_and(|exploration| {
        exploration.discovered_revision() != exploration_revisions.last_seen_discovered_revision
    });
    let visible_revision_changed = exploration.as_deref().is_some_and(|exploration| {
        exploration.visible_revision() != exploration_revisions.last_seen_visible_revision
    });
    if let Some(exploration) = exploration.as_deref() {
        exploration_revisions.last_seen_discovered_revision = exploration.discovered_revision();
        exploration_revisions.last_seen_visible_revision = exploration.visible_revision();
    }
    let harvest_inputs_changed = !changed_node_entities.is_empty()
        || !changed_facet_sources.is_empty()
        || navigation_changed
        || discovered_revision_changed
        || removed_nodes
        || removed_facets
        || removed_access_requirements
        || removed_renewal
        || removed_seasonal_state;
    let hunt_inputs_changed = query_has_changes(&changed_wildlife)
        || navigation_changed
        || visible_revision_changed
        || removed_wildlife;

    if !harvest_inputs_changed && !hunt_inputs_changed {
        return;
    }

    let mut changed_harvest_sources = changed_node_entities;
    changed_harvest_sources.extend(changed_facet_sources);
    changed_harvest_sources.extend(removed_node_entities);
    if !changed_harvest_sources.is_empty() {
        extend_dirty_families_for_woken_blocked_jobs(&blocked_jobs, &mut dirty_jobs, |wakeups| {
            changed_harvest_sources
                .iter()
                .copied()
                .any(|entity| wakeups.matches_entity_change(entity))
        });
    }

    let settlements = planning.settlements.keys().copied().collect::<Vec<_>>();
    if harvest_inputs_changed {
        dirty_jobs.extend(
            JobsPlanningDirtyFamily::Harvest,
            settlements.iter().copied(),
        );
    }
    if hunt_inputs_changed {
        dirty_jobs.extend(JobsPlanningDirtyFamily::Hunt, settlements);
    }
}

#[cfg(test)]
fn plan_harvest_jobs_for_settlement(
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    nodes_by_resource: &BTreeMap<ResourceId, Vec<NodeDemand>>,
    economy_policy: &EconomyPolicy,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &ResourceTaxonomyQueryService,
) -> HashMap<HarvestJobIdentity, DesiredHarvestJob> {
    let sink_aware_demands = derive_harvest_resource_demands_with_public_capacity(
        planning.summary,
        planning.resource_targets,
        planning.food_demand,
        planning.outstanding_construction,
        planning.has_public_storage,
        planning.public_available_capacity,
        economy_policy,
        resource_catalog,
        taxonomy_queries,
    );
    plan_harvest_jobs_for_demands(
        planning,
        labor_priority,
        &sink_aware_demands,
        nodes_by_resource,
    )
}

fn plan_harvest_jobs_for_demands(
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    harvest_demands: &HarvestDemandPlan<'_>,
    nodes_by_resource: &BTreeMap<ResourceId, Vec<NodeDemand>>,
) -> HashMap<HarvestJobIdentity, DesiredHarvestJob> {
    let mut desired_jobs = HashMap::new();
    plan_exact_harvest_jobs(
        planning,
        labor_priority,
        harvest_demands,
        nodes_by_resource,
        &mut desired_jobs,
    );
    plan_provider_pool_harvest_jobs(
        planning,
        labor_priority,
        harvest_demands,
        nodes_by_resource,
        &mut desired_jobs,
    );

    desired_jobs
}

fn plan_exact_harvest_jobs(
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    harvest_demands: &HarvestDemandPlan<'_>,
    nodes_by_resource: &BTreeMap<ResourceId, Vec<NodeDemand>>,
    desired_jobs: &mut HashMap<HarvestJobIdentity, DesiredHarvestJob>,
) {
    let mut exact_resources = BTreeSet::new();
    harvest_demands.extend_exact_resources(&mut exact_resources);
    for resource in exact_resources {
        let Some(node_list) = nodes_by_resource.get(&resource) else {
            continue;
        };

        for demand in harvest_demands.exact_demands_for_resource(resource) {
            let priority_deficit = harvest_demands.exact_priority_for_demand(*demand);
            let urgency = exact_harvest_urgency(demand.sink);
            let mut remaining_deficit = demand.amount;
            for node in node_list {
                if remaining_deficit == 0 {
                    break;
                }

                let actionability = evaluate_harvest_node_actionability(planning, node);
                let available_amount =
                    node.remaining
                        .saturating_sub(already_allocated_harvest_amount(
                            desired_jobs,
                            planning.settlement,
                            node.entity,
                            resource,
                        ));
                if available_amount == 0 {
                    if matches!(actionability, JobActionability::Blocked(_)) {
                        let desired = DesiredHarvestJob {
                            core: DesiredJobCore::new(
                                planning.settlement,
                                labor_priority,
                                priority_deficit,
                            ),
                            source: node.entity,
                            source_position: node.source_position,
                            source_name: node.name.clone(),
                            resource,
                            delivery_sink: demand.sink,
                            amount: 0,
                            urgency,
                            actionability,
                        };
                        desired_jobs.entry(desired.identity()).or_insert(desired);
                    }
                    continue;
                }

                let amount = remaining_deficit.min(available_amount);
                let desired = DesiredHarvestJob {
                    core: DesiredJobCore::new(
                        planning.settlement,
                        labor_priority,
                        priority_deficit,
                    ),
                    source: node.entity,
                    source_position: node.source_position,
                    source_name: node.name.clone(),
                    resource,
                    delivery_sink: demand.sink,
                    amount,
                    urgency,
                    actionability,
                };
                desired_jobs.insert(desired.identity(), desired);
                remaining_deficit -= amount;
            }
        }
    }
}

fn exact_harvest_urgency(sink: ResourceSink) -> JobUrgency {
    match sink {
        ResourceSink::PublicStock => JobUrgency::Reserve,
        ResourceSink::Construction { .. }
        | ResourceSink::WorkstationInput { .. }
        | ResourceSink::WorkbenchInput { .. } => JobUrgency::Normal,
    }
}

fn already_allocated_harvest_amount(
    desired_jobs: &HashMap<HarvestJobIdentity, DesiredHarvestJob>,
    settlement: Entity,
    source: Entity,
    resource: ResourceId,
) -> u32 {
    desired_jobs
        .values()
        .filter(|desired| {
            desired.core.settlement == settlement
                && desired.source == source
                && desired.resource == resource
        })
        .map(|desired| desired.amount)
        .sum()
}

fn plan_provider_pool_harvest_jobs(
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    harvest_demands: &HarvestDemandPlan<'_>,
    nodes_by_resource: &BTreeMap<ResourceId, Vec<NodeDemand>>,
    desired_jobs: &mut HashMap<HarvestJobIdentity, DesiredHarvestJob>,
) {
    for demand in harvest_demands.provider_pool_demands() {
        let labor_priority = provider_pool_harvest_labor_priority(labor_priority, demand.bucket);
        let urgency = provider_pool_harvest_urgency(demand.bucket);
        if demand.providers.len() == 1 {
            let Some(resource) = demand.providers.iter().next() else {
                continue;
            };
            plan_single_provider_pool_harvest_jobs(
                planning,
                labor_priority,
                resource,
                demand.amount,
                urgency,
                nodes_by_resource,
                desired_jobs,
            );
            continue;
        }

        let candidates =
            provider_pool_harvest_candidates(planning, demand, nodes_by_resource, desired_jobs);
        let mut remaining_deficit = demand.amount;
        for candidate in candidates
            .iter()
            .filter(|candidate| candidate.actionability == JobActionability::Actionable)
        {
            if remaining_deficit == 0 {
                break;
            }

            let amount = remaining_deficit.min(candidate.available_amount);
            insert_or_extend_provider_pool_harvest_job(
                desired_jobs,
                planning,
                labor_priority,
                candidate,
                amount,
                urgency,
                demand.amount,
            );
            remaining_deficit -= amount;
        }

        if remaining_deficit == 0 {
            continue;
        }

        let Some(candidate) = candidates
            .iter()
            .find(|candidate| candidate.actionability != JobActionability::Actionable)
        else {
            continue;
        };

        let amount = remaining_deficit.min(candidate.visible_amount());
        insert_or_extend_provider_pool_harvest_job(
            desired_jobs,
            planning,
            labor_priority,
            candidate,
            amount,
            urgency,
            demand.amount,
        );
    }
}

fn provider_pool_harvest_labor_priority(labor_priority: i32, bucket: FoodProcurementBucket) -> i32 {
    match bucket {
        FoodProcurementBucket::DirectEdibleHarvest => labor_priority,
        FoodProcurementBucket::RenewableCropSurvival
        | FoodProcurementBucket::RenewableStableRaw
        | FoodProcurementBucket::FiniteStableRaw => labor_priority,
    }
}

fn provider_pool_harvest_urgency(bucket: FoodProcurementBucket) -> JobUrgency {
    match bucket {
        FoodProcurementBucket::DirectEdibleHarvest => JobUrgency::ImmediateFoodAccess,
        FoodProcurementBucket::RenewableCropSurvival => JobUrgency::Reserve,
        FoodProcurementBucket::RenewableStableRaw | FoodProcurementBucket::FiniteStableRaw => {
            JobUrgency::Normal
        }
    }
}

fn plan_single_provider_pool_harvest_jobs(
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    resource: ResourceId,
    demand_amount: u32,
    urgency: JobUrgency,
    nodes_by_resource: &BTreeMap<ResourceId, Vec<NodeDemand>>,
    desired_jobs: &mut HashMap<HarvestJobIdentity, DesiredHarvestJob>,
) {
    let Some(node_list) = nodes_by_resource.get(&resource) else {
        return;
    };

    let mut remaining_deficit = demand_amount;
    for node in node_list {
        if remaining_deficit == 0 {
            break;
        }

        let already_allocated = already_allocated_harvest_amount(
            desired_jobs,
            planning.settlement,
            node.entity,
            resource,
        );
        let available_amount = node.remaining.saturating_sub(already_allocated);
        if available_amount == 0 {
            continue;
        }

        let amount = remaining_deficit.min(available_amount);
        let candidate = HarvestProviderCandidate {
            resource,
            provider_order: 0,
            node,
            available_amount,
            actionability: evaluate_harvest_node_actionability(planning, node),
        };
        insert_or_extend_provider_pool_harvest_job(
            desired_jobs,
            planning,
            labor_priority,
            &candidate,
            amount,
            urgency,
            demand_amount,
        );
        remaining_deficit -= amount;
    }
}

struct HarvestProviderCandidate<'a> {
    resource: ResourceId,
    provider_order: usize,
    node: &'a NodeDemand,
    available_amount: u32,
    actionability: JobActionability,
}

impl HarvestProviderCandidate<'_> {
    fn visible_amount(&self) -> u32 {
        self.available_amount.max(1)
    }
}

fn provider_pool_harvest_candidates<'a>(
    planning: &SettlementPlanningInput<'_>,
    demand: &HarvestProviderPoolDemand<'_>,
    nodes_by_resource: &'a BTreeMap<ResourceId, Vec<NodeDemand>>,
    desired_jobs: &HashMap<HarvestJobIdentity, DesiredHarvestJob>,
) -> Vec<HarvestProviderCandidate<'a>> {
    let mut candidates = Vec::new();
    for (provider_order, resource) in demand.providers.iter().enumerate() {
        let Some(node_list) = nodes_by_resource.get(&resource) else {
            continue;
        };

        for node in node_list {
            let already_allocated = already_allocated_harvest_amount(
                desired_jobs,
                planning.settlement,
                node.entity,
                resource,
            );
            let available_amount = node.remaining.saturating_sub(already_allocated);
            let actionability = evaluate_harvest_node_actionability(planning, node);
            if available_amount == 0
                && (actionability == JobActionability::Actionable || already_allocated > 0)
            {
                continue;
            }

            candidates.push(HarvestProviderCandidate {
                resource,
                provider_order,
                node,
                available_amount,
                actionability,
            });
        }
    }

    candidates.sort_by_key(|candidate| {
        (
            harvest_actionability_rank(candidate.actionability),
            planning
                .position
                .map_or(u32::MAX / 2, |settlement_position| {
                    candidate
                        .node
                        .source_position
                        .manhattan_distance(settlement_position)
                }),
            Reverse(candidate.available_amount),
            candidate.provider_order,
            candidate.resource.raw(),
            candidate.node.entity.index(),
        )
    });

    candidates
}

fn harvest_actionability_rank(actionability: JobActionability) -> u8 {
    match actionability {
        JobActionability::Actionable => 0,
        JobActionability::Blocked(_) => 1,
    }
}

fn insert_or_extend_provider_pool_harvest_job(
    desired_jobs: &mut HashMap<HarvestJobIdentity, DesiredHarvestJob>,
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    candidate: &HarvestProviderCandidate<'_>,
    amount: u32,
    urgency: JobUrgency,
    priority_deficit: u32,
) {
    let identity = HarvestJobIdentity {
        settlement: planning.settlement,
        source: candidate.node.entity,
        resource: candidate.resource,
        delivery_sink: ResourceSink::PublicStock,
    };

    match desired_jobs.entry(identity) {
        Entry::Occupied(mut entry) => {
            let desired = entry.get_mut();
            desired.amount = desired.amount.saturating_add(amount);
            desired.core.priority_deficit = desired
                .core
                .priority_deficit
                .saturating_add(priority_deficit);
        }
        Entry::Vacant(entry) => {
            entry.insert(DesiredHarvestJob {
                core: DesiredJobCore::new(planning.settlement, labor_priority, priority_deficit),
                source: candidate.node.entity,
                source_position: candidate.node.source_position,
                source_name: candidate.node.name.clone(),
                resource: candidate.resource,
                delivery_sink: ResourceSink::PublicStock,
                amount,
                urgency,
                actionability: candidate.actionability,
            });
        }
    }
}

fn evaluate_harvest_node_actionability(
    planning: &SettlementPlanningInput<'_>,
    node: &NodeDemand,
) -> JobActionability {
    evaluate_harvest_source_actionability(node.source_blocker, node.required_tool, |tool| {
        planning
            .public_amounts
            .get(&tool)
            .copied()
            .unwrap_or_default()
            > 0
    })
}

#[allow(clippy::too_many_arguments)]
fn refine_harvest_delivery_actionability(
    desired: &mut DesiredHarvestJob,
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
) {
    if desired.actionability != JobActionability::Actionable {
        return;
    }

    match resolve_harvest_delivery_actionability_for_sink(
        inventory,
        construction,
        reservations,
        spatial,
        desired.core.settlement,
        Some(desired.source_position),
        desired.resource,
        desired.amount,
        desired.delivery_sink,
    ) {
        Ok(target) => {
            desired.amount = target.amount;
        }
        Err(blocker) => {
            desired.actionability = JobActionability::Blocked(blocker);
        }
    }
}

fn map_harvest_source_blocker(source: Entity, blocker: ResourceNodeBlocker) -> JobBlocker {
    match blocker {
        ResourceNodeBlocker::Depleted => JobBlocker::SourceDepleted {
            source: JobEndpoint::Entity(source),
        },
        ResourceNodeBlocker::Regrowing | ResourceNodeBlocker::OutOfSeason => {
            JobBlocker::SourceRegrowing {
                source: JobEndpoint::Entity(source),
            }
        }
        ResourceNodeBlocker::NoReachableApproach
        | ResourceNodeBlocker::NoReachableBank
        | ResourceNodeBlocker::Occupied => JobBlocker::RouteUnavailable {
            source: JobEndpoint::Entity(source),
            destination: JobEndpoint::AnyPublicStorage,
        },
    }
}

// SystemParam types wrap complex Bevy queries; their internal complexity is
// inherent to the ECS pattern and not a code smell worth linting against.
#[derive(SystemParam)]

pub struct HarvestNodeQueries<'w, 's> {
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    nodes: Query<
        'w,
        's,
        (
            Entity,
            &'static GridPosition,
            &'static ResourceNodeKind,
            Option<&'static HarvestFacets>,
            Option<&'static ForestLifecycleStage>,
            Option<&'static Name>,
        ),
        With<ResourceNode>,
    >,
    facets: Query<
        'w,
        's,
        (
            Entity,
            &'static HarvestFacetOf,
            &'static ResourceNodeStock,
            Option<&'static HarvestWorkProfile>,
            Option<&'static HarvestAccessRequirement>,
            Option<&'static ResourceNodeRenewal>,
            Option<&'static SeasonalNodeState>,
        ),
        With<HarvestFacet>,
    >,
}

#[derive(SystemParam)]
pub struct GatheringJobCatalogs<'w> {
    access_rules: Res<'w, HarvestAccessRuleRegistry>,
    node_catalog: Res<'w, NodeCatalog>,
    recipe_catalog: Option<Res<'w, RecipeCatalog>>,
    resource_catalog: Res<'w, ResourceCatalog>,
    economy_policy: Res<'w, EconomyPolicy>,
    taxonomy_queries: Res<'w, ResourceTaxonomyQueryService>,
    wildlife_registry: Res<'w, WildlifeSpeciesRegistry>,
}

impl GatheringJobCatalogs<'_> {
    fn owned_recipe_catalog(
        &self,
        perf_collector: Option<&PerformanceCollector>,
        metric_group: &str,
    ) -> RecipeCatalog {
        clone_or_load_recipe_catalog(
            self.recipe_catalog.as_deref(),
            &self.resource_catalog,
            perf_collector,
            metric_group,
            "gathering sync should be able to load the recipe catalog",
        )
    }
}

impl HarvestNodeQueries<'_, '_> {
    fn exploration_read(
        &self,
        navigation: &NavigationGrid,
    ) -> crate::gameplay::world::WorldExplorationRead<'_> {
        if let Some(exploration) = self.exploration.as_deref() {
            return crate::gameplay::world::WorldExplorationRead::from_state(exploration);
        }

        crate::gameplay::world::WorldExplorationRead::legacy_full_visibility_for_tests(
            navigation.dimensions(),
        )
    }

    pub fn collect_demands_for_resources(
        &self,
        navigation: &NavigationGrid,
        access_rules: &HarvestAccessRuleRegistry,
        node_catalog: &NodeCatalog,
        demanded_resources: &BTreeSet<ResourceId>,
    ) -> BTreeMap<ResourceId, Vec<NodeDemand>> {
        collect_harvest_node_demands(
            &self.nodes,
            &self.facets,
            self.exploration_read(navigation),
            navigation,
            access_rules,
            node_catalog,
            demanded_resources,
        )
    }
}

fn entity_grid_position(
    navigation: &NavigationGrid,
    physical_position: Option<&PhysicalPosition>,
    grid_position: Option<&GridPosition>,
) -> Option<GridPosition> {
    physical_position
        .and_then(|position| navigation.world_to_cell(position.0))
        .or_else(|| grid_position.copied())
}

fn hunt_visibility_read<'a>(
    navigation: &'a NavigationGrid,
    exploration: Option<&'a crate::gameplay::world::WorldExplorationState>,
) -> crate::gameplay::world::WorldExplorationRead<'a> {
    exploration.map_or_else(
        || {
            crate::gameplay::world::WorldExplorationRead::legacy_full_visibility_for_tests(
                navigation.dimensions(),
            )
        },
        crate::gameplay::world::WorldExplorationRead::from_state,
    )
}

fn collect_hunt_prey_candidates(
    wildlife: &Query<
        (
            Entity,
            Option<&PhysicalPosition>,
            Option<&GridPosition>,
            &LifeState,
            &WildlifeSpeciesId,
            Option<&LivingMaturityStage>,
            Option<&Name>,
        ),
        With<Wildlife>,
    >,
    navigation: &NavigationGrid,
    exploration: Option<&crate::gameplay::world::WorldExplorationState>,
    wildlife_registry: &WildlifeSpeciesRegistry,
) -> Vec<HuntPreyCandidate> {
    let exploration = hunt_visibility_read(navigation, exploration);
    hunt_prey_candidates_from_inputs(wildlife.iter().map(
        |(entity, physical_position, grid_position, life_state, species, maturity_stage, name)| {
            let position = entity_grid_position(navigation, physical_position, grid_position);
            let has_interaction_cells = position.is_some_and(|position| {
                !navigation
                    .interaction_cells(GridRect::new(position.0.x, position.0.y, 1, 1))
                    .is_empty()
            });
            let visible =
                position.is_some_and(|position| exploration.dynamic_entity_is_visible(position));

            HuntPreyCandidateInput {
                entity,
                name: display_name(name, || format!("Wildlife {}", entity.index())),
                position,
                life_state: *life_state,
                huntable: visible
                    && wildlife_registry.is_huntable_at_stage(*species, maturity_stage.copied()),
                source_blocker: (!has_interaction_cells).then_some(JobBlocker::RouteUnavailable {
                    source: JobEndpoint::Entity(entity),
                    destination: JobEndpoint::AnyPublicStorage,
                }),
            }
        },
    ))
}

fn collect_harvest_node_demands(
    nodes: &Query<
        (
            Entity,
            &GridPosition,
            &ResourceNodeKind,
            Option<&HarvestFacets>,
            Option<&ForestLifecycleStage>,
            Option<&Name>,
        ),
        With<ResourceNode>,
    >,
    facets: &Query<
        (
            Entity,
            &HarvestFacetOf,
            &ResourceNodeStock,
            Option<&HarvestWorkProfile>,
            Option<&HarvestAccessRequirement>,
            Option<&ResourceNodeRenewal>,
            Option<&SeasonalNodeState>,
        ),
        With<HarvestFacet>,
    >,
    exploration: crate::gameplay::world::WorldExplorationRead<'_>,
    navigation: &NavigationGrid,
    access_rules: &HarvestAccessRuleRegistry,
    node_catalog: &NodeCatalog,
    demanded_resources: &BTreeSet<ResourceId>,
) -> BTreeMap<ResourceId, Vec<NodeDemand>> {
    let mut inputs = Vec::new();

    for (entity, position, kind, root_facets, stage, name) in nodes.iter() {
        if !exploration.static_source_is_known(*position) {
            continue;
        }
        if stage.is_some_and(|stage| !stage.is_harvestable()) {
            continue;
        }
        let Some(root_facets) = root_facets.filter(|root_facets| !root_facets.is_empty()) else {
            debug_assert!(
                false,
                "resource node {} is missing harvest facets before harvest job generation",
                entity.index()
            );
            continue;
        };

        for facet_entity in root_facets.iter() {
            let Ok((
                facet_entity,
                owner,
                facet_stock,
                harvest_work,
                facet_access,
                facet_renewal,
                facet_seasonal_state,
            )) = facets.get(facet_entity)
            else {
                continue;
            };
            debug_assert_eq!(owner.owner(), entity);

            let source = HarvestSourceFacetState::new(
                facet_entity,
                *facet_stock,
                facet_access
                    .copied()
                    .unwrap_or(HarvestAccessRequirementId::from_authored_key(
                        "adjacent_walkable",
                    )),
                facet_renewal.copied(),
                facet_seasonal_state.copied(),
                None,
            );
            if !demanded_resources.is_empty() && !demanded_resources.contains(&source.resource()) {
                continue;
            }
            inputs.push(HarvestNodeDemandInput {
                entity: source.entity(),
                source_position: *position,
                name: name.map_or_else(|| node_catalog.display_label(*kind), ToString::to_string),
                resource: source.resource(),
                remaining: source.remaining(),
                required_tool: harvest_work
                    .and_then(|harvest_work| harvest_work.tool)
                    .filter(|tool| tool.required)
                    .map(|tool| tool.resource),
                source_blocker: source
                    .blocker_with_access_rules(access_rules, navigation, *position)
                    .map(|blocker| map_harvest_source_blocker(source.entity(), blocker)),
            });
        }
    }

    group_harvest_node_demands(inputs)
}

fn plan_hunt_jobs_for_settlement(
    settlement: Entity,
    planning: &SettlementPlanningInput<'_>,
    hunting_tool: ResourceId,
    hunt_yield: ResourceId,
    finite_raw_food_demand: u32,
    prey_candidates: &[HuntPreyCandidate],
    mut resolve_delivery: impl FnMut(&HuntPreyCandidate) -> Result<(), JobBlocker>,
) -> HashMap<HuntJobIdentity, DesiredHuntJob> {
    let mut desired_jobs = HashMap::new();

    if !planning.unlock_state.is_unlocked(HUNTING) {
        return desired_jobs;
    }

    if planning.living_workers == 0 || finite_raw_food_demand == 0 {
        return desired_jobs;
    }

    let mut available_spears = planning
        .summary
        .get(hunting_tool)
        .map_or(0, |resource_summary| resource_summary.fetchable_public);
    let job_limit = usize::try_from(planning.living_workers).unwrap_or_default();
    if job_limit == 0 {
        return desired_jobs;
    }

    let labor_priority = planning.labor_priority_for(WorkCategory::Gathering);
    let mut settlement_prey = prey_candidates.to_vec();
    settlement_prey.sort_by_key(|candidate| {
        (
            planning
                .position
                .map_or(u32::MAX / 2, |settlement_position| {
                    candidate.position.manhattan_distance(settlement_position)
                }),
            candidate.entity.index(),
        )
    });

    for prey in settlement_prey.into_iter().take(job_limit) {
        let mut actionability =
            evaluate_harvest_source_actionability(prey.source_blocker, Some(hunting_tool), |_| {
                available_spears > 0
            });
        if actionability == JobActionability::Actionable {
            match resolve_delivery(&prey) {
                Ok(()) => {
                    available_spears = available_spears.saturating_sub(1);
                }
                Err(blocker) => {
                    actionability = JobActionability::Blocked(blocker);
                }
            }
        }
        let desired = DesiredHuntJob {
            core: DesiredJobCore::new(settlement, labor_priority, finite_raw_food_demand),
            prey: prey.entity,
            prey_name: prey.name,
            resource: hunt_yield,
            work_amount: HUNT_WORK_TICKS,
            actionability,
        };
        desired_jobs.insert(desired.identity(), desired);
    }

    desired_jobs
}

// SystemParam types are designed to be passed by value in Bevy; this is the
// idiomatic pattern for grouping query parameters, not a consumption issue.
#[allow(clippy::too_many_arguments)]
pub fn sync_harvest_jobs(
    mut commands: Commands,
    node_queries: HarvestNodeQueries,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    inventory: InventoryQueries,
    construction_queries: ConstructionQueries,
    reservations: ReservationQueries,
    spatial: SpatialQueries,
    construction_catalog: Res<ConstructionCatalog>,
    catalogs: GatheringJobCatalogs,
    navigation: Query<&NavigationGrid, With<WorldMap>>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut harvest_jobs: NonTransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::Harvest);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(perf_collector, JOBS_HARVEST_SYNC_GROUP, "sync_harvest_jobs");

    let owned_recipe_catalog =
        catalogs.owned_recipe_catalog(perf_collector, JOBS_HARVEST_SYNC_GROUP);
    let Ok(navigation) = navigation.single() else {
        return;
    };
    let mut settlement_demands = Vec::new();
    let mut demanded_resources = BTreeSet::new();
    let mut direct_food_headroom_settlements = BTreeSet::new();
    for (_settlement, settlement_plan) in planning
        .iter_settlements(&construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        if settlement_plan.food_demand.direct_edible_target > 0
            && settlement_plan.has_public_storage
        {
            direct_food_headroom_settlements.insert(settlement_plan.settlement);
        }
        let harvest_demands = derive_harvest_resource_demands_with_public_capacity(
            settlement_plan.summary,
            settlement_plan.resource_targets,
            settlement_plan.food_demand,
            settlement_plan.outstanding_construction,
            settlement_plan.has_public_storage,
            settlement_plan.public_available_capacity,
            &catalogs.economy_policy,
            &catalogs.resource_catalog,
            &catalogs.taxonomy_queries,
        );
        let labor_priority = settlement_plan.labor_priority_for(WorkCategory::Gathering);
        harvest_demands.extend_resources(&mut demanded_resources);
        settlement_demands.push((settlement_plan, labor_priority, harvest_demands));
    }
    let nodes_by_resource = if demanded_resources.is_empty() {
        BTreeMap::new()
    } else {
        node_queries.collect_demands_for_resources(
            navigation,
            &catalogs.access_rules,
            &catalogs.node_catalog,
            &demanded_resources,
        )
    };

    let mut desired_jobs = HashMap::<HarvestJobIdentity, DesiredHarvestJob>::new();
    for (settlement_plan, labor_priority, harvest_demands) in settlement_demands {
        let mut settlement_jobs = plan_harvest_jobs_for_demands(
            &settlement_plan,
            labor_priority,
            &harvest_demands,
            &nodes_by_resource,
        );
        for desired in settlement_jobs.values_mut() {
            refine_harvest_delivery_actionability(
                desired,
                &inventory,
                &construction_queries,
                &reservations,
                &spatial,
            );
        }
        desired_jobs.extend(settlement_jobs);
    }
    record_job_sync_run(
        perf_collector,
        JOBS_HARVEST_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );
    cancel_undesired_public_stock_reserve_harvest_claims(
        &mut commands,
        &mut harvest_jobs,
        &desired_jobs,
        &direct_food_headroom_settlements,
    );

    reconcile::sync_non_transfer_job_family_for_settlements::<HarvestJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_HARVEST_SYNC_GROUP,
        &mut harvest_jobs,
        desired_jobs,
        dirty_settlements,
        true,
        &catalogs.resource_catalog,
        &catalogs.node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

fn cancel_undesired_public_stock_reserve_harvest_claims(
    commands: &mut Commands,
    harvest_jobs: &mut NonTransferJobQuery<'_, '_>,
    desired_jobs: &HashMap<HarvestJobIdentity, DesiredHarvestJob>,
    direct_food_headroom_settlements: &BTreeSet<Entity>,
) {
    // Claimed reserve harvests can otherwise keep filling public storage after food headroom caps
    // remove them from the desired set; provider-pool food harvests are not reserve urgency.
    if direct_food_headroom_settlements.is_empty() {
        return;
    }

    for mut job in harvest_jobs.iter_mut() {
        if *job.kind != JobKind::Harvest
            || *job.lifecycle != JobLifecycle::Claimed
            || job.claimed_by.is_none()
            || job.priority_inputs.urgency != JobUrgency::Reserve
            || !direct_food_headroom_settlements.contains(&job.belongs_to.settlement())
        {
            continue;
        }

        let payload = job.payload.as_ref();
        let sink = payload
            .harvest_delivery_sink
            .map(|delivery_sink| delivery_sink.0)
            .unwrap_or(ResourceSink::PublicStock);
        if sink != ResourceSink::PublicStock {
            continue;
        }

        let key = HarvestJobFamily::extract_key(job.belongs_to.settlement(), &job.source, payload);
        if key.is_none_or(|key| !desired_jobs.contains_key(&key)) {
            cancel_job(commands, job.entity, &mut job.lifecycle);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn sync_hunt_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    inventory: InventoryQueries,
    construction: ConstructionQueries,
    reservations: ReservationQueries,
    spatial: SpatialQueries,
    construction_catalog: Res<ConstructionCatalog>,
    catalogs: GatheringJobCatalogs,
    exploration: Option<Res<crate::gameplay::world::WorldExplorationState>>,
    wildlife: Query<
        (
            Entity,
            Option<&PhysicalPosition>,
            Option<&GridPosition>,
            &LifeState,
            &WildlifeSpeciesId,
            Option<&LivingMaturityStage>,
            Option<&Name>,
        ),
        With<Wildlife>,
    >,
    navigation: Query<&NavigationGrid, With<WorldMap>>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut hunt_jobs: NonTransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::Hunt);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(perf_collector, JOBS_HUNT_SYNC_GROUP, "sync_hunt_jobs");

    let owned_recipe_catalog = catalogs.owned_recipe_catalog(perf_collector, JOBS_HUNT_SYNC_GROUP);
    let Ok(navigation) = navigation.single() else {
        return;
    };
    let hunting_tool = catalogs
        .economy_policy
        .expect_resource(economy_policy_selectors::HUNTING_TOOL);
    let hunt_yield = catalogs
        .economy_policy
        .expect_resource(economy_policy_selectors::FINITE_RAW_FOOD);

    let prey_candidates = collect_hunt_prey_candidates(
        &wildlife,
        navigation,
        exploration.as_deref(),
        &catalogs.wildlife_registry,
    );
    let mut desired_jobs = HashMap::<HuntJobIdentity, DesiredHuntJob>::new();

    for (settlement, settlement_plan) in planning
        .iter_settlements(&construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        if !settlement_plan.unlock_state.is_unlocked(HUNTING) {
            continue;
        }

        if settlement_plan.living_workers == 0 {
            continue;
        }

        let finite_raw_food_demand = settlement_plan
            .food_demand
            .finite_raw_stable_reserve_demand();
        if finite_raw_food_demand == 0 {
            continue;
        }

        desired_jobs.extend(plan_hunt_jobs_for_settlement(
            settlement,
            &settlement_plan,
            hunting_tool,
            hunt_yield,
            finite_raw_food_demand,
            &prey_candidates,
            |prey| {
                resolve_harvest_delivery_actionability(
                    &inventory,
                    &construction,
                    &reservations,
                    &spatial,
                    settlement,
                    Some(prey.position),
                    hunt_yield,
                    1,
                )
                .map(|_| ())
            },
        ));
    }
    record_job_sync_run(
        perf_collector,
        JOBS_HUNT_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );

    reconcile::sync_non_transfer_job_family_for_settlements::<HuntJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_HUNT_SYNC_GROUP,
        &mut hunt_jobs,
        desired_jobs,
        dirty_settlements,
        true,
        &catalogs.resource_catalog,
        &catalogs.node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

#[cfg(test)]
mod tests {
    use super::demand::derive_harvest_resource_demands;
    use super::*;
    use crate::gameplay::catalog::ResourceTaxonomyQueryService;
    use crate::gameplay::catalog::economy_policy::{
        EconomyPolicyAsset, EconomyResourceSelectorAsset, EconomyResourceSelectorQueryAsset,
        FoodConsumptionPolicyAsset, load_economy_policy_asset_from_assets,
    };
    use crate::gameplay::economy::test_support::test_node_kind;
    use crate::gameplay::economy::test_support::{
        ResourceCatalogAsset, ResourceDefinitionAssetTestExt, TestNodeCatalogAssetBuilder,
        resource_asset,
    };
    use crate::gameplay::economy::{
        AuthoredRenewalSpec, NodeCatalog, ResourceFamily, ResourceNodeRenewal, ResourceNodeStock,
        SeasonalNodeState, SeasonalNodeStatus, test_id,
    };
    use crate::gameplay::jobs::workstations::planner::TestSettlementPlanningInputBuilder;
    use crate::gameplay::jobs::{JobHarvestDeliverySink, demand::ResourceSink};
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::world::{GameTimeDuration, HarvestFacetSeed, ResourceNodeRootBundle};

    fn multi_fresh_provider_harvest_policy()
    -> (ResourceCatalog, EconomyPolicy, ResourceTaxonomyQueryService) {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "berries",
                    "Berries",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"])
                .with_semantics(&["fresh_edible", "renewable_food"]),
                resource_asset(
                    "apples",
                    "Apples",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"])
                .with_semantics(&["fresh_edible", "renewable_food"]),
            ],
        })
        .expect("custom resource catalog should compile");
        let node_catalog = NodeCatalog::from_asset(
            TestNodeCatalogAssetBuilder::new().build(),
            &resource_catalog,
        )
        .expect("empty custom node catalog should compile");
        let authored_policy = load_economy_policy_asset_from_assets()
            .expect("tests should load authored economy policy metadata");
        let economy_policy = EconomyPolicy::from_asset(
            EconomyPolicyAsset {
                required_resource_selectors: vec![String::from("fresh_harvest_food")],
                resource_selectors: vec![EconomyResourceSelectorAsset {
                    id: String::from("fresh_harvest_food"),
                    query: EconomyResourceSelectorQueryAsset::AllConceptProviders(String::from(
                        "fresh_harvest_food",
                    )),
                }],
                production_support_activities: vec![],
                node_presentation_families: vec![],
                spoilage_loss_categories: vec![],
                food_consumption: FoodConsumptionPolicyAsset::default(),
                resource_taxonomy: authored_policy.resource_taxonomy,
            },
            &resource_catalog,
            &node_catalog,
        )
        .expect("custom economy policy should compile");
        let taxonomy_queries = ResourceTaxonomyQueryService::from_policy(&economy_policy);

        (resource_catalog, economy_policy, taxonomy_queries)
    }

    fn derive_test_harvest_demands<'a>(
        planning: &SettlementPlanningInput<'_>,
        economy_policy: &'a EconomyPolicy,
        resource_catalog: &ResourceCatalog,
        taxonomy_queries: &ResourceTaxonomyQueryService,
    ) -> HarvestDemandPlan<'a> {
        derive_harvest_resource_demands_with_public_capacity(
            planning.summary,
            planning.resource_targets,
            planning.food_demand,
            planning.outstanding_construction,
            planning.has_public_storage,
            planning.public_available_capacity,
            economy_policy,
            resource_catalog,
            taxonomy_queries,
        )
    }

    fn sorted_harvest_job_summary(
        jobs: &HashMap<HarvestJobIdentity, DesiredHarvestJob>,
    ) -> Vec<(u64, u32, u32, u32)> {
        let mut summary = jobs
            .values()
            .map(|job| {
                (
                    job.resource.raw(),
                    job.source.index().index(),
                    job.amount,
                    job.core.priority_deficit,
                )
            })
            .collect::<Vec<_>>();
        summary.sort();
        summary
    }

    #[test]
    fn derive_test_harvest_demands_applies_public_capacity_from_planning_input() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let settlement = Entity::from_raw_u32(190).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 12);
        targets.set(test_id("stone"), 8);
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_public_available_capacity(16);

        let planning = builder.build();
        let demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let public_stock_exact_amount = [test_id("sticks"), test_id("stone")]
            .into_iter()
            .flat_map(|resource| demands.get(resource))
            .filter(|demand| demand.sink == ResourceSink::PublicStock)
            .map(|demand| demand.amount)
            .sum::<u32>();

        assert_eq!(public_stock_exact_amount, 16);
    }

    fn hunting_unlocks() -> crate::gameplay::settlement::SettlementUnlockState {
        let mut unlocks = crate::gameplay::settlement::SettlementUnlockState::default();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert!(apply_unlock(&mut unlocks, HUNTING));
        unlocks
    }

    fn summary_with_public_spears(amount: u32) -> SettlementStorageSummary {
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("wooden_spear"),
            ResourceSummary {
                total_owned: amount,
                fetchable_public: amount,
                ..ResourceSummary::default()
            },
        );
        summary
    }

    fn hunt_prey_candidate(entity_index: u32) -> HuntPreyCandidate {
        HuntPreyCandidate {
            entity: Entity::from_raw_u32(entity_index).unwrap(),
            name: format!("Prey {entity_index}"),
            position: GridPosition::new(2, 0),
            source_blocker: None,
        }
    }

    #[test]
    fn hunt_planning_uses_finite_raw_pressure_when_survival_is_covered() {
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.fresh_owned = 6;
        food_demand.fresh_target = 6;
        food_demand.survival_owned = 6;
        food_demand.survival_target = 6;
        food_demand.survival_deficit = 0;
        food_demand.stable_ready_owned = 0;
        food_demand.stable_reserve_target = 2;
        food_demand.stable_reserve_deficit = 2;
        food_demand.preserved_owned = 0;
        food_demand.preserved_target = 2;
        food_demand.preserved_deficit = 2;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary_with_public_spears(1))
            .with_food_demand(food_demand)
            .with_unlock_state(hunting_unlocks())
            .with_living_workers(1);
        let planning = builder.build();
        let prey = hunt_prey_candidate(200);
        let jobs = plan_hunt_jobs_for_settlement(
            settlement,
            &planning,
            test_id("wooden_spear"),
            test_id("raw_meat"),
            planning.food_demand.finite_raw_stable_reserve_demand(),
            &[prey.clone()],
            |_| Ok(()),
        );

        assert_eq!(jobs.len(), 1);
        let job = jobs
            .get(&HuntJobIdentity {
                settlement,
                prey: prey.entity,
            })
            .unwrap();
        assert_eq!(job.core.priority_deficit, 2);
        assert_eq!(job.resource, test_id("raw_meat"));
        assert_eq!(job.actionability, JobActionability::Actionable);
    }

    #[test]
    fn hunt_planning_uses_adjusted_finite_raw_pressure() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let recipe_catalog = test_recipe_catalog();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut summary = summary_with_public_spears(1);
        summary.set(
            test_id("raw_fish"),
            ResourceSummary {
                total_owned: 5,
                ..ResourceSummary::default()
            },
        );
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand)
            .with_unlock_state(hunting_unlocks())
            .with_living_workers(1);
        let planning = builder.build();
        let prey = hunt_prey_candidate(201);
        let jobs = plan_hunt_jobs_for_settlement(
            settlement,
            &planning,
            test_id("wooden_spear"),
            test_id("raw_meat"),
            planning.food_demand.finite_raw_stable_reserve_demand(),
            &[prey.clone()],
            |_| Ok(()),
        );

        assert_eq!(jobs.len(), 1);
        let job = jobs
            .get(&HuntJobIdentity {
                settlement,
                prey: prey.entity,
            })
            .unwrap();
        assert_eq!(job.core.priority_deficit, 1);
    }

    #[test]
    fn hunt_planning_skips_when_owned_processing_fully_covers_finite_raw_pressure() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let recipe_catalog = test_recipe_catalog();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut summary = summary_with_public_spears(1);
        summary.set(
            test_id("raw_fish"),
            ResourceSummary {
                total_owned: 6,
                ..ResourceSummary::default()
            },
        );
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand)
            .with_unlock_state(hunting_unlocks())
            .with_living_workers(1);
        let planning = builder.build();
        let jobs = plan_hunt_jobs_for_settlement(
            settlement,
            &planning,
            test_id("wooden_spear"),
            test_id("raw_meat"),
            planning.food_demand.finite_raw_stable_reserve_demand(),
            &[hunt_prey_candidate(202)],
            |_| Ok(()),
        );

        assert!(jobs.is_empty());
    }

    #[test]
    fn hunt_planning_ignores_prey_when_finite_raw_pressure_is_zero() {
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.fresh_deficit = 3;
        food_demand.survival_deficit = 3;
        food_demand.preserved_deficit = 0;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary_with_public_spears(1))
            .with_food_demand(food_demand)
            .with_unlock_state(hunting_unlocks())
            .with_living_workers(1);
        let planning = builder.build();
        let jobs = plan_hunt_jobs_for_settlement(
            settlement,
            &planning,
            test_id("wooden_spear"),
            test_id("raw_meat"),
            planning.food_demand.finite_raw_stable_reserve_demand(),
            &[hunt_prey_candidate(200)],
            |_| Ok(()),
        );

        assert!(jobs.is_empty());
    }

    #[test]
    fn harvest_planning_keeps_direct_edible_pressure_ahead_of_adjusted_raw_food_pressure() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let recipe_catalog = test_recipe_catalog();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("raw_fish"),
            ResourceSummary {
                total_owned: 5,
                ..ResourceSummary::default()
            },
        );
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [
            (
                test_id("berries"),
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(300).unwrap(),
                    source_position: GridPosition::new(1, 0),
                    name: "Berry Bush".into(),
                    remaining: 10,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
            (
                test_id("raw_fish"),
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(301).unwrap(),
                    source_position: GridPosition::new(2, 0),
                    name: "Fishing Spot".into(),
                    remaining: 10,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
            (
                test_id("raw_meat"),
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(302).unwrap(),
                    source_position: GridPosition::new(3, 0),
                    name: "Game Trail".into(),
                    remaining: 10,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
        ]
        .into_iter()
        .collect();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let jobs = plan_harvest_jobs_for_settlement(
            &planning,
            1,
            &nodes_by_resource,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        let berries_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(300).unwrap(),
                resource: test_id("berries"),
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        let fish_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(301).unwrap(),
                resource: test_id("raw_fish"),
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        let meat_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(302).unwrap(),
                resource: test_id("raw_meat"),
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();

        assert_eq!(berries_job.core.priority_deficit, 4);
        assert_eq!(fish_job.core.priority_deficit, 1);
        assert_eq!(meat_job.core.priority_deficit, 1);
        assert_eq!(berries_job.core.labor_priority, 1);
        assert_eq!(fish_job.core.labor_priority, 1);
        assert_eq!(meat_job.core.labor_priority, 1);
        assert_eq!(berries_job.urgency, JobUrgency::ImmediateFoodAccess);
        assert_eq!(fish_job.urgency, JobUrgency::Normal);
        assert_eq!(meat_job.urgency, JobUrgency::Normal);
        assert_eq!(
            provider_pool_harvest_labor_priority(1, FoodProcurementBucket::DirectEdibleHarvest),
            1
        );
        assert_eq!(
            provider_pool_harvest_urgency(FoodProcurementBucket::RenewableCropSurvival),
            JobUrgency::Reserve
        );
    }

    fn collect_harvest_demands_from_world(
        world: &mut World,
        navigation: &NavigationGrid,
    ) -> BTreeMap<ResourceId, Vec<NodeDemand>> {
        let mut system_state = SystemState::<(
            Query<
                (
                    Entity,
                    &GridPosition,
                    &ResourceNodeKind,
                    Option<&HarvestFacets>,
                    Option<&ForestLifecycleStage>,
                    Option<&Name>,
                ),
                With<ResourceNode>,
            >,
            Query<
                (
                    Entity,
                    &HarvestFacetOf,
                    &ResourceNodeStock,
                    Option<&HarvestWorkProfile>,
                    Option<&HarvestAccessRequirement>,
                    Option<&ResourceNodeRenewal>,
                    Option<&SeasonalNodeState>,
                ),
                With<HarvestFacet>,
            >,
            Option<Res<crate::gameplay::world::WorldExplorationState>>,
        )>::new(world);
        let (nodes, facets, exploration) = system_state.get(world);
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("gathering tests should load the resource catalog");
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)
            .expect("gathering tests should load the node catalog");
        collect_harvest_node_demands(
            &nodes,
            &facets,
            exploration.as_deref().map_or_else(
                || {
                    crate::gameplay::world::WorldExplorationRead::legacy_full_visibility_for_tests(
                        navigation.dimensions(),
                    )
                },
                crate::gameplay::world::WorldExplorationRead::from_state,
            ),
            navigation,
            &HarvestAccessRuleRegistry::default(),
            &node_catalog,
            &BTreeSet::new(),
        )
    }

    fn collect_hunt_prey_from_world(
        world: &mut World,
        navigation: &NavigationGrid,
    ) -> Vec<HuntPreyCandidate> {
        let mut system_state = SystemState::<
            Query<
                (
                    Entity,
                    Option<&PhysicalPosition>,
                    Option<&GridPosition>,
                    &LifeState,
                    &WildlifeSpeciesId,
                    Option<&LivingMaturityStage>,
                    Option<&Name>,
                ),
                With<Wildlife>,
            >,
        >::new(world);
        let wildlife = system_state.get(world);
        collect_hunt_prey_candidates(
            &wildlife,
            navigation,
            world.get_resource::<crate::gameplay::world::WorldExplorationState>(),
            &WildlifeSpeciesRegistry::shared(),
        )
    }

    #[test]
    fn harvest_node_demands_ignore_stale_root_cache_when_facets_exist() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        let root = world
            .spawn((
                Name::new("Starter Apple Tree"),
                ResourceNodeRootBundle::new(GridPosition::new(3, 3), test_node_kind("apple_tree")),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("apples"), 6),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(ResourceNodeRenewal::new(
                    6,
                    2,
                    GameTimeDuration::from_hours(48),
                )),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    6,
                    2,
                    GameTimeDuration::from_hours(48),
                )),
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 4),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(ResourceNodeRenewal::new(
                    4,
                    1,
                    GameTimeDuration::from_hours(96),
                )),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    4,
                    1,
                    GameTimeDuration::from_hours(96),
                )),
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );

        world.entity_mut(root).insert((
            ResourceNodeStock::new(test_id("berries"), 0),
            crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank"),
            ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(24)),
            SeasonalNodeState::new(
                SeasonalNodeStatus::Dormant,
                Some(crate::gameplay::world::Season::Spring),
            ),
        ));

        let demands = collect_harvest_demands_from_world(&mut world, &navigation);

        assert_eq!(
            demands
                .get(&test_id("apples"))
                .expect("apple facet should still contribute demand")
                .iter()
                .map(|node| node.remaining)
                .collect::<Vec<_>>(),
            vec![6]
        );
        assert_eq!(
            demands
                .get(&test_id("sticks"))
                .expect("stick facet should still contribute demand")
                .iter()
                .map(|node| node.remaining)
                .collect::<Vec<_>>(),
            vec![4]
        );
        assert!(
            !demands.contains_key(&test_id("berries")),
            "stale root cache should not leak a fake berry demand"
        );
    }

    #[test]
    fn harvest_node_demands_include_distant_resource_nodes_and_fishing_spots() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(64, 64), 1).build();
        let nearby_tree = world
            .spawn((
                Name::new("Starter Apple Tree"),
                ResourceNodeRootBundle::new(GridPosition::new(2, 2), test_node_kind("apple_tree")),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            nearby_tree,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("apples"), 6),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        let distant_fishing_spot = world
            .spawn((
                Name::new("Distant Fishing Spot"),
                ResourceNodeRootBundle::new(
                    GridPosition::new(55, 55),
                    test_node_kind("fishing_spot"),
                ),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            distant_fishing_spot,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("raw_fish"), 5),
                access: crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank"),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );

        let demands = collect_harvest_demands_from_world(&mut world, &navigation);

        assert_eq!(
            demands
                .get(&test_id("apples"))
                .expect("nearby tree should contribute harvest demand")
                .iter()
                .map(|node| (node.name.as_str(), node.source_position))
                .collect::<Vec<_>>(),
            vec![("Starter Apple Tree", GridPosition::new(2, 2))]
        );
        assert_eq!(
            demands
                .get(&test_id("raw_fish"))
                .expect("fishing spot should flow through the same harvest demand collector")
                .iter()
                .map(|node| (node.name.as_str(), node.source_position))
                .collect::<Vec<_>>(),
            vec![("Distant Fishing Spot", GridPosition::new(55, 55))]
        );
    }

    #[test]
    fn harvest_node_demands_filter_undiscovered_root_nodes() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(16, 16), 1).build();
        world.spawn((WorldMap, navigation.clone()));
        let discovered_tree = world
            .spawn((
                Name::new("Known Tree"),
                ResourceNodeRootBundle::new(GridPosition::new(2, 2), test_node_kind("apple_tree")),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            discovered_tree,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("apples"), 3),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        let hidden_tree = world
            .spawn((
                Name::new("Hidden Tree"),
                ResourceNodeRootBundle::new(
                    GridPosition::new(10, 10),
                    test_node_kind("apple_tree"),
                ),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            hidden_tree,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("apples"), 7),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            &mut world,
            [GridPosition::new(2, 2)],
        );

        let demands = collect_harvest_demands_from_world(&mut world, &navigation);

        assert_eq!(
            demands
                .get(&test_id("apples"))
                .expect("discovered tree should contribute demand")
                .iter()
                .map(|node| (node.name.as_str(), node.remaining, node.source_position))
                .collect::<Vec<_>>(),
            vec![("Known Tree", 3, GridPosition::new(2, 2))]
        );
    }

    #[test]
    fn hunt_prey_candidates_include_visible_huntable_wildlife_with_interaction_cells() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(64, 64), 1).build();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(64, 64));
        exploration.reveal_radius(GridPosition::new(2, 2), 0);
        exploration.reveal_radius(GridPosition::new(55, 55), 0);
        world.insert_resource(exploration);
        world.spawn((
            Name::new("Nearby Deer"),
            Wildlife,
            GridPosition::new(2, 2),
            PhysicalPosition(Vec2::new(2.5, 2.5)),
            LifeState::Alive,
            deer,
            LivingMaturityStage::Adult,
        ));
        world.spawn((
            Name::new("Distant Deer"),
            Wildlife,
            GridPosition::new(55, 55),
            PhysicalPosition(Vec2::new(55.5, 55.5)),
            LifeState::Alive,
            deer,
            LivingMaturityStage::Adult,
        ));

        let prey = collect_hunt_prey_from_world(&mut world, &navigation);

        assert_eq!(
            prey.iter()
                .map(|candidate| (candidate.name.as_str(), candidate.position))
                .collect::<Vec<_>>(),
            vec![
                ("Nearby Deer", GridPosition::new(2, 2)),
                ("Distant Deer", GridPosition::new(55, 55)),
            ]
        );
        assert!(
            prey.iter()
                .all(|candidate| candidate.source_blocker.is_none())
        );
    }

    #[test]
    fn hunt_prey_candidates_filter_unseen_wildlife_by_current_visibility() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(16, 16), 1).build();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(16, 16));
        exploration.reveal_radius(GridPosition::new(2, 2), 0);
        world.insert_resource(exploration);
        world.spawn((
            Name::new("Visible Deer"),
            Wildlife,
            GridPosition::new(2, 2),
            PhysicalPosition(Vec2::new(2.5, 2.5)),
            LifeState::Alive,
            deer,
            LivingMaturityStage::Adult,
        ));
        world.spawn((
            Name::new("Hidden Deer"),
            Wildlife,
            GridPosition::new(10, 10),
            PhysicalPosition(Vec2::new(10.5, 10.5)),
            LifeState::Alive,
            deer,
            LivingMaturityStage::Adult,
        ));

        let prey = collect_hunt_prey_from_world(&mut world, &navigation);

        assert_eq!(
            prey.iter()
                .map(|candidate| (candidate.name.as_str(), candidate.position))
                .collect::<Vec<_>>(),
            vec![("Visible Deer", GridPosition::new(2, 2))]
        );
    }

    #[test]
    fn harvest_node_demands_can_be_filtered_to_demanded_resources() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        let root = world
            .spawn((
                Name::new("Starter Apple Tree"),
                ResourceNodeRootBundle::new(GridPosition::new(3, 3), test_node_kind("apple_tree")),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("apples"), 6),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 4),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        let mut system_state = SystemState::<(
            Query<
                (
                    Entity,
                    &GridPosition,
                    &ResourceNodeKind,
                    Option<&HarvestFacets>,
                    Option<&ForestLifecycleStage>,
                    Option<&Name>,
                ),
                With<ResourceNode>,
            >,
            Query<
                (
                    Entity,
                    &HarvestFacetOf,
                    &ResourceNodeStock,
                    Option<&HarvestWorkProfile>,
                    Option<&HarvestAccessRequirement>,
                    Option<&ResourceNodeRenewal>,
                    Option<&SeasonalNodeState>,
                ),
                With<HarvestFacet>,
            >,
        )>::new(&mut world);
        let (nodes, facets) = system_state.get(&world);
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();

        let demands = collect_harvest_node_demands(
            &nodes,
            &facets,
            crate::gameplay::world::WorldExplorationRead::legacy_full_visibility_for_tests(
                navigation.dimensions(),
            ),
            &navigation,
            &HarvestAccessRuleRegistry::default(),
            &node_catalog,
            &BTreeSet::from([test_id("sticks")]),
        );

        assert!(demands.contains_key(&test_id("sticks")));
        assert!(!demands.contains_key(&test_id("apples")));
    }

    #[test]
    fn plan_harvest_jobs_splits_demand_across_multiple_nodes() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 0,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 10);
        targets.set_reserve_days(0);

        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            test_id("sticks"),
            vec![
                NodeDemand {
                    entity: Entity::from_raw_u32(100).unwrap(),
                    source_position: GridPosition::new(10, 0),
                    name: "Node A".into(),
                    remaining: 4,
                    required_tool: None,
                    source_blocker: None,
                },
                NodeDemand {
                    entity: Entity::from_raw_u32(101).unwrap(),
                    source_position: GridPosition::new(11, 0),
                    name: "Node B".into(),
                    remaining: 6,
                    required_tool: None,
                    source_blocker: None,
                },
            ],
        )]
        .into_iter()
        .collect();

        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let jobs = plan_harvest_jobs_for_settlement(
            &planning,
            1,
            &nodes_by_resource,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(jobs.len(), 2);
        let job_a = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(100).unwrap(),
                resource: test_id("sticks"),
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        let job_b = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(101).unwrap(),
                resource: test_id("sticks"),
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        assert_eq!(job_a.amount, 4);
        assert_eq!(job_b.amount, 6);
    }

    #[test]
    fn plan_harvest_jobs_skips_resources_with_no_available_nodes() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("stone"),
            ResourceSummary {
                total_owned: 0,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("stone"), 10);
        targets.set_reserve_days(0);

        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = BTreeMap::new();
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let jobs = plan_harvest_jobs_for_settlement(
            &planning,
            1,
            &nodes_by_resource,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert!(jobs.is_empty());
    }

    #[test]
    fn plan_harvest_jobs_considers_every_plural_provider_pool_resource() {
        let (resource_catalog, economy_policy, taxonomy_queries) =
            multi_fresh_provider_harvest_policy();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 4;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_harvest_resource_demands(
            planning.summary,
            planning.resource_targets,
            planning.food_demand,
            planning.outstanding_construction,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let mut demanded_resources = BTreeSet::new();
        harvest_demands.extend_resources(&mut demanded_resources);

        assert_eq!(demanded_resources, BTreeSet::from([berries, apples]));
        assert_eq!(harvest_demands.provider_pool_demands().len(), 1);
        assert_eq!(
            harvest_demands.provider_pool_demands()[0]
                .providers
                .iter()
                .collect::<Vec<_>>(),
            vec![berries, apples]
        );

        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            apples,
            vec![NodeDemand {
                entity: Entity::from_raw_u32(300).unwrap(),
                source_position: GridPosition::new(3, 0),
                name: "Apple Tree".into(),
                remaining: 6,
                required_tool: None,
                source_blocker: None,
            }],
        )]
        .into_iter()
        .collect();
        let jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        assert_eq!(jobs.len(), 1);
        let job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(300).unwrap(),
                resource: apples,
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        assert_eq!(job.amount, 4);
        assert_eq!(job.core.priority_deficit, 4);
    }

    #[test]
    fn authored_fresh_provider_pool_plans_apple_jobs_and_scores_against_berries() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let berries = test_id("berries");
        let apples = test_id("apples");
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 4;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(harvest_demands.provider_pool_demands().len(), 1);
        assert_eq!(
            harvest_demands.provider_pool_demands()[0]
                .providers
                .iter()
                .collect::<Vec<_>>(),
            vec![berries, apples]
        );

        let apple_only_nodes: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            apples,
            vec![NodeDemand {
                entity: Entity::from_raw_u32(300).unwrap(),
                source_position: GridPosition::new(3, 0),
                name: "Apple Tree".into(),
                remaining: 6,
                required_tool: None,
                source_blocker: None,
            }],
        )]
        .into_iter()
        .collect();
        let apple_only_jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &apple_only_nodes);
        assert_eq!(
            sorted_harvest_job_summary(&apple_only_jobs),
            vec![(apples.raw(), 300, 4, 4)]
        );

        let mixed_nodes: BTreeMap<ResourceId, Vec<NodeDemand>> = [
            (
                berries,
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(100).unwrap(),
                    source_position: GridPosition::new(10, 0),
                    name: "Berry Bush".into(),
                    remaining: 6,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
            (
                apples,
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(300).unwrap(),
                    source_position: GridPosition::new(3, 0),
                    name: "Apple Tree".into(),
                    remaining: 6,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
        ]
        .into_iter()
        .collect();
        let mixed_jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &mixed_nodes);
        assert_eq!(
            sorted_harvest_job_summary(&mixed_jobs),
            vec![(apples.raw(), 300, 4, 4)]
        );
    }

    #[test]
    fn provider_pool_harvest_allocates_conceptual_deficit_once_to_nearest_provider() {
        let (resource_catalog, economy_policy, taxonomy_queries) =
            multi_fresh_provider_harvest_policy();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 4;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [
            (
                berries,
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(100).unwrap(),
                    source_position: GridPosition::new(12, 0),
                    name: "Far Berry Bush".into(),
                    remaining: 6,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
            (
                apples,
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(300).unwrap(),
                    source_position: GridPosition::new(3, 0),
                    name: "Near Apple Tree".into(),
                    remaining: 6,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
        ]
        .into_iter()
        .collect();
        let jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        assert_eq!(jobs.values().map(|job| job.amount).sum::<u32>(), 4);
        assert_eq!(jobs.len(), 1);
        let apple_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(300).unwrap(),
                resource: apples,
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        assert_eq!(apple_job.amount, 4);
        assert_eq!(apple_job.core.priority_deficit, 4);
    }

    #[test]
    fn provider_pool_harvest_prefers_actionable_provider_over_blocked_lower_entity() {
        let (resource_catalog, economy_policy, taxonomy_queries) =
            multi_fresh_provider_harvest_policy();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 4;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let blocked_berry = Entity::from_raw_u32(100).unwrap();
        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [
            (
                berries,
                vec![NodeDemand {
                    entity: blocked_berry,
                    source_position: GridPosition::new(1, 0),
                    name: "Dormant Berry Bush".into(),
                    remaining: 6,
                    required_tool: None,
                    source_blocker: Some(JobBlocker::SourceRegrowing {
                        source: JobEndpoint::Entity(blocked_berry),
                    }),
                }],
            ),
            (
                apples,
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(300).unwrap(),
                    source_position: GridPosition::new(20, 0),
                    name: "Ready Apple Tree".into(),
                    remaining: 6,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
        ]
        .into_iter()
        .collect();
        let jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        assert_eq!(jobs.len(), 1);
        let apple_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(300).unwrap(),
                resource: apples,
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        assert_eq!(apple_job.amount, 4);
        assert_eq!(apple_job.actionability, JobActionability::Actionable);
        assert!(!jobs.contains_key(&HarvestJobIdentity {
            settlement,
            source: blocked_berry,
            resource: berries,
            delivery_sink: ResourceSink::PublicStock,
        }));
    }

    #[test]
    fn provider_pool_harvest_bounds_blocked_jobs_and_replans_when_source_is_actionable() {
        let (resource_catalog, economy_policy, taxonomy_queries) =
            multi_fresh_provider_harvest_policy();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 4;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let blocked_node = |entity_index, x| {
            let entity = Entity::from_raw_u32(entity_index).unwrap();
            NodeDemand {
                entity,
                source_position: GridPosition::new(x, 0),
                name: format!("Blocked {entity_index}"),
                remaining: 6,
                required_tool: None,
                source_blocker: Some(JobBlocker::RouteUnavailable {
                    source: JobEndpoint::Entity(entity),
                    destination: JobEndpoint::AnyPublicStorage,
                }),
            }
        };
        let mut nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [
            (
                berries,
                (0..12)
                    .map(|offset| blocked_node(100 + offset, 10 + offset as i32))
                    .collect(),
            ),
            (
                apples,
                (0..12)
                    .map(|offset| blocked_node(300 + offset, 30 + offset as i32))
                    .collect(),
            ),
        ]
        .into_iter()
        .collect();

        let blocked_jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);
        let repeated_blocked_jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);
        assert_eq!(blocked_jobs.len(), 1);
        assert_eq!(
            sorted_harvest_job_summary(&blocked_jobs),
            sorted_harvest_job_summary(&repeated_blocked_jobs)
        );
        let blocked_job = blocked_jobs.values().next().unwrap();
        assert_eq!(blocked_job.resource, berries);
        assert_eq!(blocked_job.source, Entity::from_raw_u32(100).unwrap());
        assert!(matches!(
            blocked_job.actionability,
            JobActionability::Blocked(JobBlocker::RouteUnavailable { .. })
        ));

        nodes_by_resource.get_mut(&apples).unwrap()[0].source_blocker = None;
        nodes_by_resource.get_mut(&apples).unwrap()[0].source_position = GridPosition::new(1, 0);
        let actionable_jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        assert_eq!(actionable_jobs.len(), 1);
        let apple_job = actionable_jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(300).unwrap(),
                resource: apples,
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        assert_eq!(apple_job.amount, 4);
        assert_eq!(apple_job.actionability, JobActionability::Actionable);
    }

    #[test]
    fn provider_pool_harvest_uses_one_blocked_job_for_unfilled_remainder() {
        let (resource_catalog, economy_policy, taxonomy_queries) =
            multi_fresh_provider_harvest_policy();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 8;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let blocked_berry = Entity::from_raw_u32(100).unwrap();
        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [
            (
                apples,
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(300).unwrap(),
                    source_position: GridPosition::new(1, 0),
                    name: "Apple Tree".into(),
                    remaining: 4,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
            (
                berries,
                vec![
                    NodeDemand {
                        entity: blocked_berry,
                        source_position: GridPosition::new(2, 0),
                        name: "Blocked Berry A".into(),
                        remaining: 6,
                        required_tool: None,
                        source_blocker: Some(JobBlocker::RouteUnavailable {
                            source: JobEndpoint::Entity(blocked_berry),
                            destination: JobEndpoint::AnyPublicStorage,
                        }),
                    },
                    NodeDemand {
                        entity: Entity::from_raw_u32(101).unwrap(),
                        source_position: GridPosition::new(3, 0),
                        name: "Blocked Berry B".into(),
                        remaining: 6,
                        required_tool: None,
                        source_blocker: Some(JobBlocker::RouteUnavailable {
                            source: JobEndpoint::Entity(Entity::from_raw_u32(101).unwrap()),
                            destination: JobEndpoint::AnyPublicStorage,
                        }),
                    },
                ],
            ),
        ]
        .into_iter()
        .collect();

        let jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        assert_eq!(jobs.len(), 2);
        let apple_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(300).unwrap(),
                resource: apples,
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        assert_eq!(apple_job.amount, 4);
        assert_eq!(apple_job.actionability, JobActionability::Actionable);
        let berry_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: blocked_berry,
                resource: berries,
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        assert_eq!(berry_job.amount, 4);
        assert!(matches!(
            berry_job.actionability,
            JobActionability::Blocked(JobBlocker::RouteUnavailable { .. })
        ));
    }

    #[test]
    fn provider_pool_harvest_candidate_ties_are_stable() {
        let (resource_catalog, economy_policy, taxonomy_queries) =
            multi_fresh_provider_harvest_policy();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 5;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_position(GridPosition::new(0, 0))
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [
            (
                berries,
                vec![
                    NodeDemand {
                        entity: Entity::from_raw_u32(302).unwrap(),
                        source_position: GridPosition::new(5, 0),
                        name: "Berry Bush C".into(),
                        remaining: 3,
                        required_tool: None,
                        source_blocker: None,
                    },
                    NodeDemand {
                        entity: Entity::from_raw_u32(101).unwrap(),
                        source_position: GridPosition::new(5, 0),
                        name: "Berry Bush A".into(),
                        remaining: 3,
                        required_tool: None,
                        source_blocker: None,
                    },
                ],
            ),
            (
                apples,
                vec![NodeDemand {
                    entity: Entity::from_raw_u32(201).unwrap(),
                    source_position: GridPosition::new(5, 0),
                    name: "Apple Tree".into(),
                    remaining: 3,
                    required_tool: None,
                    source_blocker: None,
                }],
            ),
        ]
        .into_iter()
        .collect();
        let first_jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);
        let second_jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        let expected = vec![(berries.raw(), 101, 3, 5), (berries.raw(), 302, 2, 5)];
        assert_eq!(sorted_harvest_job_summary(&first_jobs), expected);
        assert_eq!(
            sorted_harvest_job_summary(&first_jobs),
            sorted_harvest_job_summary(&second_jobs)
        );
        assert!(!first_jobs.contains_key(&HarvestJobIdentity {
            settlement,
            source: Entity::from_raw_u32(201).unwrap(),
            resource: apples,
            delivery_sink: ResourceSink::PublicStock,
        }));
    }

    #[test]
    fn singleton_provider_pool_harvest_keeps_single_resource_allocation_stable() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let raw_fish = test_id("raw_fish");
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.stable_reserve_deficit = 4;
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            raw_fish,
            vec![
                NodeDemand {
                    entity: Entity::from_raw_u32(100).unwrap(),
                    source_position: GridPosition::new(10, 0),
                    name: "Fishing Spot A".into(),
                    remaining: 2,
                    required_tool: None,
                    source_blocker: None,
                },
                NodeDemand {
                    entity: Entity::from_raw_u32(101).unwrap(),
                    source_position: GridPosition::new(11, 0),
                    name: "Fishing Spot B".into(),
                    remaining: 5,
                    required_tool: None,
                    source_blocker: None,
                },
            ],
        )]
        .into_iter()
        .collect();
        let jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        assert_eq!(
            sorted_harvest_job_summary(&jobs),
            vec![(raw_fish.raw(), 100, 2, 4), (raw_fish.raw(), 101, 2, 4)]
        );
    }

    #[test]
    fn plan_harvest_jobs_caps_at_node_remaining_when_less_than_deficit() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("stone"),
            ResourceSummary {
                total_owned: 0,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("stone"), 100);
        targets.set_reserve_days(0);

        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            test_id("stone"),
            vec![NodeDemand {
                entity: Entity::from_raw_u32(200).unwrap(),
                source_position: GridPosition::new(20, 0),
                name: "Small Node".into(),
                remaining: 5,
                required_tool: None,
                source_blocker: None,
            }],
        )]
        .into_iter()
        .collect();
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand);
        let planning = builder.build();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let jobs = plan_harvest_jobs_for_settlement(
            &planning,
            1,
            &nodes_by_resource,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(jobs.len(), 1);
        let job = jobs.values().next().unwrap();
        assert_eq!(job.amount, 5);
        assert_eq!(job.core.priority_deficit, 100);
    }

    #[test]
    fn plan_harvest_jobs_uses_sink_aware_demands_from_construction() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let site_a = Entity::from_raw_u32(50).unwrap();
        let site_b = Entity::from_raw_u32(51).unwrap();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 3,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 5);
        targets.set_reserve_days(0);

        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            test_id("sticks"),
            vec![NodeDemand {
                entity: Entity::from_raw_u32(100).unwrap(),
                source_position: GridPosition::new(30, 0),
                name: "Scrub".into(),
                remaining: 20,
                required_tool: None,
                source_blocker: None,
            }],
        )]
        .into_iter()
        .collect();

        let construction_demands = vec![
            (site_a, test_id("sticks"), 8),
            (site_b, test_id("sticks"), 7),
        ];
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand)
            .with_outstanding_construction(construction_demands);
        let planning = builder.build();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let jobs = plan_harvest_jobs_for_settlement(
            &planning,
            1,
            &nodes_by_resource,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(jobs.len(), 3);
        let public_stock_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(100).unwrap(),
                resource: test_id("sticks"),
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        let site_a_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(100).unwrap(),
                resource: test_id("sticks"),
                delivery_sink: ResourceSink::Construction { site: site_a },
            })
            .unwrap();
        let site_b_job = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: Entity::from_raw_u32(100).unwrap(),
                resource: test_id("sticks"),
                delivery_sink: ResourceSink::Construction { site: site_b },
            })
            .unwrap();
        assert_eq!(public_stock_job.amount, 2);
        assert_eq!(site_a_job.amount, 8);
        assert_eq!(site_b_job.amount, 7);
        assert_eq!(public_stock_job.core.priority_deficit, 2);
        assert_eq!(site_a_job.core.priority_deficit, 0);
        assert_eq!(site_b_job.core.priority_deficit, 0);
        assert_eq!(public_stock_job.urgency, JobUrgency::Reserve);
        assert_eq!(site_a_job.urgency, JobUrgency::Normal);
        assert_eq!(site_b_job.urgency, JobUrgency::Normal);
    }

    #[test]
    fn plan_harvest_jobs_keep_public_stock_and_construction_sinks_separate() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let site = Entity::from_raw_u32(50).unwrap();
        let node = Entity::from_raw_u32(100).unwrap();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 3,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 5);
        targets.set_reserve_days(0);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand)
            .with_outstanding_construction(vec![(site, test_id("sticks"), 4)]);
        let planning = builder.build();
        let harvest_demands = derive_test_harvest_demands(
            &planning,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            test_id("sticks"),
            vec![NodeDemand {
                entity: node,
                source_position: GridPosition::new(10, 0),
                name: "Scrub".into(),
                remaining: 12,
                required_tool: None,
                source_blocker: None,
            }],
        )]
        .into_iter()
        .collect();

        let sticks_demands = harvest_demands.get(test_id("sticks"));
        assert!(
            sticks_demands
                .iter()
                .any(|demand| matches!(demand.sink, ResourceSink::PublicStock)),
            "characterization should keep the public-stock part of the demand visible before planning"
        );
        assert!(
            sticks_demands
                .iter()
                .any(|demand| matches!(demand.sink, ResourceSink::Construction { site: demand_site } if demand_site == site)),
            "characterization should keep the construction requester visible before planning"
        );

        let jobs =
            plan_harvest_jobs_for_demands(&planning, 1, &harvest_demands, &nodes_by_resource);

        assert_eq!(jobs.len(), 2);
        let public_stock = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: node,
                resource: test_id("sticks"),
                delivery_sink: ResourceSink::PublicStock,
            })
            .unwrap();
        let construction = jobs
            .get(&HarvestJobIdentity {
                settlement,
                source: node,
                resource: test_id("sticks"),
                delivery_sink: ResourceSink::Construction { site },
            })
            .unwrap();
        assert_eq!(public_stock.amount, 2);
        assert_eq!(construction.amount, 4);
        let spec = HarvestJobFamily::non_transfer_spec(construction);
        assert_eq!(
            spec.destination,
            JobEndpoint::AnyPublicStorage,
            "open harvest jobs keep the legacy generic destination surface"
        );
        let payload = HarvestJobFamily::desired_payload(construction);
        assert_eq!(
            payload.harvest_delivery_sink,
            Some(JobHarvestDeliverySink(ResourceSink::Construction { site })),
            "construction-scoped harvest demand should keep its sink identity in payload"
        );
    }

    #[test]
    fn plan_harvest_jobs_blocks_nodes_with_missing_required_public_tools() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("wood_logs"), 4);
        targets.set_reserve_days(0);

        let nodes_by_resource: BTreeMap<ResourceId, Vec<NodeDemand>> = [(
            test_id("wood_logs"),
            vec![NodeDemand {
                entity: Entity::from_raw_u32(100).unwrap(),
                source_position: GridPosition::new(40, 0),
                name: "Timber Tree".into(),
                remaining: 8,
                required_tool: Some(test_id("stone_axe")),
                source_blocker: None,
            }],
        )]
        .into_iter()
        .collect();
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );

        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary.clone())
            .with_resource_targets(targets.clone())
            .with_food_demand(food_demand.clone());
        let planning_without_tool = builder.build();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let jobs_without_tool = plan_harvest_jobs_for_settlement(
            &planning_without_tool,
            1,
            &nodes_by_resource,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        assert_eq!(jobs_without_tool.len(), 1);
        assert_eq!(
            jobs_without_tool.values().next().unwrap().actionability,
            JobActionability::Blocked(JobBlocker::MissingTool {
                tool: test_id("stone_axe"),
            })
        );

        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder
            .with_summary(summary)
            .with_resource_targets(targets)
            .with_food_demand(food_demand)
            .with_public_amounts(BTreeMap::from([(test_id("stone_axe"), 1)]));
        let planning_with_tool = builder.build();
        let jobs_with_tool = plan_harvest_jobs_for_settlement(
            &planning_with_tool,
            1,
            &nodes_by_resource,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );
        assert_eq!(jobs_with_tool.len(), 1);
        assert_eq!(
            jobs_with_tool.values().next().unwrap().actionability,
            JobActionability::Actionable
        );
        assert_eq!(
            jobs_with_tool.values().next().unwrap().amount,
            4,
            "the harvest job should appear once the required tool becomes publicly fetchable"
        );
    }
}
