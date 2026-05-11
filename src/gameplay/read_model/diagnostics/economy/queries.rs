#[cfg(test)]
// Intentionally import the diagnostics family vocabulary from the parent module.
use crate::gameplay::economy::ForestWoodLifecycleLayer;
use crate::gameplay::read_model::diagnostics::*;
use crate::gameplay::world::{
    ForestLifecycleStage, HarvestSourceFacetsState, HarvestSourceResolver, NavigationGrid,
    PendingWholeNodeRespawn, WorldExplorationRead, WorldExplorationState, WorldMap,
    dominant_resource_node_blocker,
};

#[derive(SystemParam)]
pub struct EconomyDiagnosticsQueries<'w, 's> {
    access_rules: Res<'w, HarvestAccessRuleRegistry>,
    economy_policy: Res<'w, EconomyPolicy>,
    resource_catalog: Res<'w, ResourceCatalog>,
    presentation_catalog: Res<'w, ResourcePresentationCatalog>,
    node_catalog: Res<'w, NodeCatalog>,
    wildlife_registry: Res<'w, WildlifeSpeciesRegistry>,
    labor_priorities: Query<'w, 's, &'static SettlementLaborPriorities>,
    citizens: Query<'w, 's, (&'static BelongsToSettlement, &'static LifeState), With<Citizen>>,
    public_storages: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static Inventory,
            &'static StorageAccess,
            Option<&'static PublicStorageCapacity>,
        ),
    >,
    storage_summaries: Query<'w, 's, &'static SettlementStorageSummary>,
    resource_nodes: Query<
        'w,
        's,
        (
            &'static ResourceNodeKind,
            Option<&'static ForestLifecycleStage>,
        ),
        With<ResourceNode>,
    >,
    resource_node_stages: Query<'w, 's, &'static ForestLifecycleStage, With<ResourceNode>>,
    pending_whole_node_respawns: Query<'w, 's, &'static PendingWholeNodeRespawn>,
    wildlife: Query<
        'w,
        's,
        (
            &'static WildlifeSpeciesId,
            &'static LifeState,
            Option<&'static LivingMaturityStage>,
        ),
        With<Wildlife>,
    >,
    occupied_navigation: Query<
        'w,
        's,
        (
            &'static LifeState,
            Option<&'static PhysicalPosition>,
            Option<&'static GridPosition>,
        ),
    >,
    resource_node_roots: Query<'w, 's, Entity, With<ResourceNode>>,
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    exploration: Option<Res<'w, WorldExplorationState>>,
    harvest_source_resolver: HarvestSourceResolver<'w, 's>,
    buildings: Query<'w, 's, (&'static BelongsToSettlement, &'static Building), With<Building>>,
    construction_sites: Query<
        'w,
        's,
        (&'static BelongsToSettlement, &'static ConstructionTarget),
        With<ConstructionSite>,
    >,
    jobs: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static JobKind,
            &'static JobLifecycle,
            Option<&'static JobBlockedBy>,
            Option<&'static JobRecipe>,
            Option<&'static JobRecipeExecutionContext>,
        ),
        With<crate::gameplay::settlement::SettlementJob>,
    >,
}

impl EconomyDiagnosticsQueries<'_, '_> {
    pub fn exploration_read(&self) -> Option<WorldExplorationRead<'_>> {
        if let Some(exploration) = self.exploration.as_deref() {
            return Some(WorldExplorationRead::from_state(exploration));
        }

        self.navigation.single().ok().map(|navigation| {
            WorldExplorationRead::legacy_full_visibility_for_tests(navigation.dimensions())
        })
    }

    pub fn resource_catalog(&self) -> &ResourceCatalog {
        &self.resource_catalog
    }

    pub fn node_catalog(&self) -> &NodeCatalog {
        &self.node_catalog
    }

    pub fn count_living_population(&self, settlement: Entity) -> u32 {
        u32::try_from(
            self.citizens
                .iter()
                .filter(|(belongs_to, life_state)| {
                    belongs_to.settlement() == settlement && **life_state == LifeState::Alive
                })
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn collect_public_storage_state(&self, settlement: Entity) -> PublicStorageState {
        let mut found_public_storage = false;
        let mut has_capacity = false;
        for (belongs_to, inventory, access, capacity) in self.public_storages.iter() {
            if belongs_to.settlement() != settlement || *access != StorageAccess::Public {
                continue;
            }

            found_public_storage = true;
            let capacity = capacity.map_or(u32::MAX, |capacity| capacity.0);
            if inventory.total_amount() < capacity {
                has_capacity = true;
            }
        }

        if !found_public_storage {
            PublicStorageState::Missing
        } else if has_capacity {
            PublicStorageState::Available
        } else {
            PublicStorageState::Full
        }
    }

    pub fn fetchable_public_resource_amount(
        &self,
        settlement: Entity,
        resource: ResourceId,
    ) -> u32 {
        self.storage_summaries
            .get(settlement)
            .ok()
            .and_then(|summary| summary.get(resource))
            .map_or(0, |summary| summary.fetchable_public)
    }

    pub fn resource_node_count_by_kind(&self, kind: ResourceNodeKind) -> u32 {
        u32::try_from(
            self.resource_nodes
                .iter()
                .filter(|(current, stage)| {
                    **current == kind && stage.is_none_or(|stage| stage.is_harvestable())
                })
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn resource_node_count_by_role(&self, role: ResourceNodeRole) -> u32 {
        u32::try_from(
            self.resource_nodes
                .iter()
                .filter(|(kind, stage)| {
                    stage.is_none_or(|stage| stage.is_harvestable())
                        && self.node_catalog.definition(**kind).has_role(role)
                })
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn collect_pending_timber_recovery(&self) -> Option<PendingTimberRecoveryView> {
        let wood_logs = self.resource_catalog.resolve("wood_logs").ok()?;
        let mut tree_count = 0_u32;
        let mut wood_yield = 0_u32;
        let mut next_recovery = None;
        let mut recovering_families = HashSet::new();

        for pending in self.pending_whole_node_respawns.iter() {
            let Some(definition) = self.node_catalog.try_definition(pending.kind()) else {
                continue;
            };
            let Some(membership) = definition.forest_wood_lifecycle() else {
                continue;
            };
            if membership.layer() != ForestWoodLifecycleLayer::LivingTree {
                continue;
            }
            if !pending
                .respawn_template()
                .facet_templates()
                .iter()
                .any(|facet| facet.stock.is_resource(wood_logs))
            {
                continue;
            }

            tree_count = tree_count.saturating_add(1);
            recovering_families.insert(membership.family_id().to_owned());
            wood_yield = wood_yield.saturating_add(
                pending
                    .respawn_template()
                    .facet_templates()
                    .iter()
                    .filter(|facet| facet.stock.is_resource(wood_logs))
                    .map(|facet| facet.stock.remaining())
                    .sum::<u32>(),
            );

            // Compute the harvest-ready time, not the next intermediate transition time.
            // If this pending targets Sapling (stump→sapling phase), the tree won't be
            // harvestable until an additional `sapling_duration` after its due_time.
            let harvest_ready_time =
                if pending.respawn_forest_stage() == Some(ForestLifecycleStage::Sapling) {
                    let sapling_duration = self
                        .node_catalog
                        .try_definition(pending.kind())
                        .and_then(|def| def.forest_lifecycle_policy())
                        .map(|policy| policy.sapling_duration())
                        .unwrap_or_default();
                    pending.due_time().advance_by_duration(sapling_duration)
                } else {
                    pending.due_time()
                };

            next_recovery = Some(
                next_recovery.map_or(harvest_ready_time, |current: GameTime| {
                    current.min(harvest_ready_time)
                }),
            );
        }

        next_recovery.map(|next_recovery| PendingTimberRecoveryView {
            tree_count,
            wood_yield,
            salvage_source_count: u32::try_from(
                self.resource_nodes
                    .iter()
                    .filter(|(kind, _)| {
                        self.node_catalog
                            .try_definition(**kind)
                            .and_then(|definition| definition.forest_wood_lifecycle())
                            .is_some_and(|membership| {
                                membership.is_low_tech_salvage()
                                    && recovering_families.contains(membership.family_id())
                            })
                    })
                    .count(),
            )
            .unwrap_or(u32::MAX),
            next_recovery,
        })
    }

    pub fn collect_forestry_management(
        &self,
        settlement: Entity,
    ) -> Option<ForestryManagementView> {
        let priorities = self.labor_priorities.get(settlement).ok()?;
        let priority = priorities.get(WorkCategory::Forestry).unwrap_or(1);
        let tendable_saplings = u32::try_from(
            self.pending_whole_node_respawns
                .iter()
                .filter(|pending| {
                    pending.respawn_forest_stage() == Some(ForestLifecycleStage::Mature)
                        && pending.predecessor_entity().is_some_and(|sapling| {
                            self.resource_node_stages.get(sapling).ok()
                                == Some(&ForestLifecycleStage::Sapling)
                        })
                })
                .count(),
        )
        .unwrap_or(u32::MAX);

        let mut live_jobs = 0_u32;
        let mut claimed_jobs = 0_u32;
        for (belongs_to, kind, lifecycle, _, _, _) in self.jobs.iter() {
            if belongs_to.settlement() != settlement
                || *kind != JobKind::ForestryWork
                || lifecycle.is_terminal()
            {
                continue;
            }
            live_jobs = live_jobs.saturating_add(1);
            if *lifecycle == JobLifecycle::Claimed {
                claimed_jobs = claimed_jobs.saturating_add(1);
            }
        }

        Some(ForestryManagementView {
            priority,
            tendable_saplings,
            live_jobs,
            claimed_jobs,
        })
    }

    pub fn huntable_fauna_count(&self) -> u32 {
        u32::try_from(
            self.wildlife
                .iter()
                .filter(|(species, life_state, maturity_stage)| {
                    **life_state == LifeState::Alive
                        && self
                            .wildlife_registry
                            .is_huntable_at_stage(**species, maturity_stage.copied())
                })
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn collect_occupied_navigation_cells(
        &self,
        navigation: &NavigationGrid,
    ) -> HashSet<GridPosition> {
        let mut occupied = HashSet::new();
        for (life_state, physical_position, grid_position) in self.occupied_navigation.iter() {
            if *life_state != LifeState::Alive {
                continue;
            }

            let cell = grid_position.copied().or_else(|| {
                physical_position.and_then(|position| navigation.world_to_cell(position.0))
            });
            if let Some(cell) = cell {
                occupied.insert(cell);
            }
        }

        occupied
    }

    #[cfg(test)]
    pub fn collect_resource_source_status(
        &self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
        resource: ResourceId,
    ) -> ResourceSourceStatus {
        let sources = self.collect_harvest_sources();
        self.collect_resource_source_status_from_sources(
            sources.as_slice(),
            navigation,
            occupied_cells,
            resource,
        )
    }

    pub fn collect_food_source_status(
        &self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
    ) -> FoodSourceStatus {
        let sources = self.collect_harvest_sources();
        self.collect_food_source_status_from_sources(sources.as_slice(), navigation, occupied_cells)
    }

    pub fn collect_source_mix(
        &self,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
    ) -> Vec<(ResourceId, ResourceSourceStatus)> {
        let sources = self.collect_harvest_sources();
        self.collect_source_mix_from_sources(sources.as_slice(), navigation, occupied_cells)
    }

    pub fn collect_harvest_sources(&self) -> Vec<HarvestSourceFacetsState> {
        let Some(exploration) = self.exploration_read() else {
            return Vec::new();
        };
        self.resource_node_roots
            .iter()
            .filter_map(|root| {
                self.harvest_source_resolver
                    .harvest_source_facets_state(root)
                    .filter(|source| source.is_known(exploration))
            })
            .collect()
    }

    pub fn collect_known_harvest_sources(&self) -> Vec<HarvestSourceFacetsState> {
        self.collect_harvest_sources()
    }

    #[cfg(test)]
    pub fn collect_resource_source_status_from_sources(
        &self,
        sources: &[HarvestSourceFacetsState],
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
        resource: ResourceId,
    ) -> ResourceSourceStatus {
        collect_resource_source_status_from_sources(
            sources,
            &self.access_rules,
            navigation,
            occupied_cells,
            resource,
            &self.node_catalog,
        )
    }

    pub fn collect_food_source_status_from_sources(
        &self,
        sources: &[HarvestSourceFacetsState],
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
    ) -> FoodSourceStatus {
        collect_food_source_status_from_sources(
            sources,
            &self.access_rules,
            navigation,
            occupied_cells,
            &self.economy_policy,
        )
    }

    pub fn collect_source_mix_from_sources(
        &self,
        sources: &[HarvestSourceFacetsState],
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
    ) -> Vec<(ResourceId, ResourceSourceStatus)> {
        self.presentation_catalog
            .source_mix_resources()
            .filter_map(|resource| {
                let status = collect_resource_source_status_from_sources(
                    sources,
                    &self.access_rules,
                    navigation,
                    occupied_cells,
                    resource,
                    &self.node_catalog,
                );
                (status.source_count > 0).then_some((resource, status))
            })
            .collect()
    }

    pub fn settlement_structure_availability(
        &self,
        settlement: Entity,
        building: crate::gameplay::construction::prelude::BuildingContentId,
    ) -> StructureAvailability {
        let built = self.buildings.iter().any(|(belongs_to, built)| {
            belongs_to.settlement() == settlement && built.content_id() == &building
        });
        let site = self.construction_sites.iter().any(|(belongs_to, target)| {
            belongs_to.settlement() == settlement && *target == ConstructionTarget(building.clone())
        });

        if built {
            StructureAvailability::Built
        } else if site {
            StructureAvailability::SiteOnly
        } else {
            StructureAvailability::Missing
        }
    }

    pub fn active_recipe_execution_status(
        &self,
        settlement: Entity,
        recipe: crate::gameplay::crafting::RecipeId,
    ) -> Option<(RecipeExecutionContext, Option<JobBlocker>)> {
        self.jobs.iter().find_map(
            |(belongs_to, kind, lifecycle, blocked_by, job_recipe, execution_context)| {
                (belongs_to.settlement() == settlement
                    && *kind == JobKind::RecipeExecution
                    && !lifecycle.is_terminal()
                    && job_recipe.is_some_and(|job_recipe| *job_recipe == JobRecipe(recipe)))
                .then_some((
                    execution_context
                        .map_or(RecipeExecutionContext::Workstation, |execution_context| {
                            execution_context.0
                        }),
                    blocked_by.copied().map(JobBlockedBy::blocker),
                ))
            },
        )
    }

    pub fn settlement_built_building_kinds(&self, settlement: Entity) -> Vec<BuildingContentId> {
        self.buildings
            .iter()
            .filter_map(|(belongs_to, building)| {
                (belongs_to.settlement() == settlement).then_some(building.content_id().clone())
            })
            .collect()
    }
}

#[cfg(test)]
pub fn with_economy_diagnostics_queries<T>(
    world: &mut World,
    read: impl for<'w, 's> FnOnce(EconomyDiagnosticsQueries<'w, 's>) -> T,
) -> T {
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
    let mut system_state = SystemState::<EconomyDiagnosticsQueries>::new(world);
    let queries = system_state.get(world);
    read(queries)
}

fn collect_resource_source_status_from_sources(
    sources: &[HarvestSourceFacetsState],
    access_rules: &HarvestAccessRuleRegistry,
    navigation: &NavigationGrid,
    occupied_cells: &HashSet<GridPosition>,
    resource: ResourceId,
    node_catalog: &NodeCatalog,
) -> ResourceSourceStatus {
    let mut kinds = BTreeMap::<String, ResourceSourceKindStatus>::new();
    let mut status = ResourceSourceStatus {
        source_count: 0,
        ready_sources: 0,
        blockers: Vec::new(),
        kind_entries: Vec::new(),
    };
    for source in sources {
        let Some(resource_state) = source.resource_state(resource) else {
            continue;
        };

        status.source_count += 1;
        let kind_label = resource_state.kind().label(node_catalog).to_string();
        let kind_entry =
            kinds
                .entry(kind_label.clone())
                .or_insert_with(|| ResourceSourceKindStatus {
                    kind_label,
                    source_count: 0,
                    ready_sources: 0,
                    shared_root_count: 0,
                    shared_resources: Vec::new(),
                });
        kind_entry.source_count += 1;
        merge_shared_root_resources(
            kind_entry,
            shared_root_resources(source, resource).as_slice(),
        );
        let blocker = resource_state.diagnostic_blocker_with_access_rules(
            access_rules,
            navigation,
            occupied_cells,
        );
        if let Some(blocker) = blocker {
            status.blockers.push(blocker);
        } else {
            status.ready_sources += 1;
            kind_entry.ready_sources += 1;
        }
    }

    status.kind_entries = kinds.into_values().collect();
    status
}

fn collect_food_source_status_from_sources(
    sources: &[HarvestSourceFacetsState],
    access_rules: &HarvestAccessRuleRegistry,
    navigation: &NavigationGrid,
    occupied_cells: &HashSet<GridPosition>,
    economy_policy: &EconomyPolicy,
) -> FoodSourceStatus {
    let food_provider_resources = food_procurement_provider_resources(economy_policy);
    let mut food_nodes = 0;
    let mut ready_sources = 0;
    let mut blockers = Vec::new();
    for source in sources {
        if !source
            .facets()
            .iter()
            .any(|facet| food_provider_resources.contains(&facet.resource()))
        {
            continue;
        }

        food_nodes += 1;
        if let Some(blocker) = food_source_diagnostic_blocker(
            source,
            access_rules,
            navigation,
            occupied_cells,
            &food_provider_resources,
        ) {
            blockers.push(blocker);
        } else {
            ready_sources += 1;
        }
    }

    FoodSourceStatus {
        food_nodes,
        ready_sources,
        blockers,
    }
}

fn food_source_diagnostic_blocker<S: std::hash::BuildHasher>(
    source: &HarvestSourceFacetsState,
    access_rules: &HarvestAccessRuleRegistry,
    navigation: &NavigationGrid,
    occupied_cells: &HashSet<GridPosition, S>,
    food_provider_resources: &HashSet<ResourceId>,
) -> Option<ResourceNodeBlocker> {
    let mut blockers = Vec::new();
    for facet in source
        .facets()
        .iter()
        .copied()
        .filter(|facet| food_provider_resources.contains(&facet.resource()))
    {
        match facet.diagnostic_blocker_with_access_rules(
            access_rules,
            navigation,
            occupied_cells,
            source.position(),
        ) {
            None => return None,
            Some(blocker) => blockers.push(blocker),
        }
    }

    dominant_resource_node_blocker(&blockers)
}

fn food_procurement_provider_resources(economy_policy: &EconomyPolicy) -> HashSet<ResourceId> {
    [
        economy_policy_selectors::FRESH_HARVEST_FOOD,
        economy_policy_selectors::RENEWABLE_RAW_FOOD,
        economy_policy_selectors::FINITE_RAW_FOOD,
    ]
    .into_iter()
    .flat_map(|selector| economy_policy.expect_resource_providers(selector).iter())
    .collect()
}

fn shared_root_resources(
    source: &HarvestSourceFacetsState,
    resource: ResourceId,
) -> Vec<ResourceId> {
    let mut shared = source
        .facets()
        .iter()
        .filter_map(|facet| (facet.resource() != resource).then_some(facet.resource()))
        .collect::<Vec<_>>();
    shared.sort_unstable_by_key(|resource| resource.raw());
    shared.dedup();
    shared
}

fn merge_shared_root_resources(
    kind_entry: &mut ResourceSourceKindStatus,
    shared_resources: &[ResourceId],
) {
    if shared_resources.is_empty() {
        return;
    }

    kind_entry.shared_root_count += 1;
    for resource in shared_resources {
        if !kind_entry.shared_resources.contains(resource) {
            kind_entry.shared_resources.push(*resource);
        }
    }
    kind_entry
        .shared_resources
        .sort_unstable_by_key(|resource| resource.raw());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::catalog::vanilla_ids::node_kinds;
    use crate::gameplay::economy::{
        AuthoredRenewalSpec, ResourceNodeRenewal, ResourceNodeStock, SeasonalNodeState,
        SeasonalNodeStatus,
    };
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::world::{
        GameTimeDuration, HarvestFacetSeed, ResourceNodeRootBundle, WorldMap,
    };

    fn collect_test_resource_source_status(
        world: &mut World,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
        resource: ResourceId,
    ) -> ResourceSourceStatus {
        with_economy_diagnostics_queries(world, |queries| {
            queries.collect_resource_source_status(navigation, occupied_cells, resource)
        })
    }

    fn collect_test_food_source_status(
        world: &mut World,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
    ) -> FoodSourceStatus {
        with_economy_diagnostics_queries(world, |queries| {
            queries.collect_food_source_status(navigation, occupied_cells)
        })
    }

    fn collect_test_source_mix(
        world: &mut World,
        navigation: &NavigationGrid,
        occupied_cells: &HashSet<GridPosition>,
    ) -> Vec<(ResourceId, ResourceSourceStatus)> {
        with_economy_diagnostics_queries(world, |queries| {
            queries.collect_source_mix_from_sources(
                queries.collect_harvest_sources().as_slice(),
                navigation,
                occupied_cells,
            )
        })
    }

    #[test]
    fn resource_node_counts_ignore_non_harvestable_forest_stages() {
        let mut world = World::new();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(6, 6), 1).build(),
        ));
        world.spawn((
            ResourceNodeRootBundle::new(GridPosition::new(2, 2), node_kinds::TIMBER_TREE),
            ForestLifecycleStage::Mature,
        ));
        world.spawn((
            ResourceNodeRootBundle::new(GridPosition::new(3, 3), node_kinds::TIMBER_TREE),
            ForestLifecycleStage::Stump,
        ));

        let woodcutting_source_count = with_economy_diagnostics_queries(&mut world, |queries| {
            queries.resource_node_count_by_role(ResourceNodeRole::from_authored_key(
                "woodcutting_source",
            ))
        });

        assert_eq!(woodcutting_source_count, 1);
    }

    #[test]
    fn resource_source_status_counts_one_root_ready_when_any_matching_facet_is_ready() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(6, 6), 1).build(),
        ));
        let root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 2),
                node_kinds::LOOSE_PILE,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 0),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(ResourceNodeRenewal::new(
                    6,
                    2,
                    GameTimeDuration::from_hours(24),
                )),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    6,
                    2,
                    GameTimeDuration::from_hours(24),
                )),
                seasonal_profile: None,
                seasonal_state: Some(SeasonalNodeState::new(
                    SeasonalNodeStatus::Dormant,
                    Some(Season::Spring),
                )),
                annual_restock: None,
                harvest_work: None,
            },
        );
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 3),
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

        let status = collect_test_resource_source_status(
            &mut world,
            &navigation,
            &HashSet::new(),
            test_id("berries"),
        );

        assert_eq!(status.source_count, 1);
        assert_eq!(status.ready_sources, 1);
        assert!(status.blockers.is_empty());
        assert_eq!(
            status.kind_entries,
            vec![ResourceSourceKindStatus {
                kind_label: String::from("Loose Pile"),
                source_count: 1,
                ready_sources: 1,
                shared_root_count: 0,
                shared_resources: Vec::new(),
            }]
        );
    }

    #[test]
    fn harvest_sources_filter_undiscovered_roots() {
        let mut world = World::new();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let known_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 1),
                node_kinds::STICK_SCRUB,
            ),))
            .id();
        let hidden_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(6, 1),
                node_kinds::STICK_SCRUB,
            ),))
            .id();
        for root in [known_root, hidden_root] {
            let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
                &mut world,
                root,
                HarvestFacetSeed {
                    stock: ResourceNodeStock::new(test_id("sticks"), 1),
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
        }
        let mut exploration = WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 4));
        exploration.reveal_radius(GridPosition::new(2, 1), 0);
        world.insert_resource(exploration);

        let sources = with_economy_diagnostics_queries(&mut world, |queries| {
            queries.collect_harvest_sources()
        });

        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].position(), GridPosition::new(2, 1));
    }

    #[test]
    fn source_diagnostics_update_after_discovery_without_mutating_nodes() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 4), 1).build();
        world.spawn((WorldMap, navigation.clone()));

        let berry_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 1),
                node_kinds::BERRY_BUSH,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            berry_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 4),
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
        let apple_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(6, 1),
                node_kinds::APPLE_TREE,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            apple_root,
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
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            &mut world,
            [GridPosition::new(2, 1)],
        );

        let initial_sources = with_economy_diagnostics_queries(&mut world, |queries| {
            queries.collect_harvest_sources()
        });
        let initial_food_sources =
            collect_test_food_source_status(&mut world, &navigation, &HashSet::new());
        let initial_source_mix = collect_test_source_mix(&mut world, &navigation, &HashSet::new());

        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            &mut world,
            [GridPosition::new(2, 1), GridPosition::new(6, 1)],
        );

        let discovered_sources = with_economy_diagnostics_queries(&mut world, |queries| {
            queries.collect_harvest_sources()
        });
        let discovered_food_sources =
            collect_test_food_source_status(&mut world, &navigation, &HashSet::new());
        let discovered_source_mix =
            collect_test_source_mix(&mut world, &navigation, &HashSet::new());

        assert_eq!(initial_sources.len(), 1);
        assert_eq!(initial_food_sources.food_nodes, 1);
        assert_eq!(
            initial_source_mix
                .into_iter()
                .map(|(resource, status)| (resource, status.source_count))
                .collect::<Vec<_>>(),
            vec![(test_id("berries"), 1)]
        );

        assert_eq!(discovered_sources.len(), 2);
        assert_eq!(discovered_food_sources.food_nodes, 2);
        assert_eq!(
            discovered_source_mix
                .into_iter()
                .map(|(resource, status)| (resource, status.source_count))
                .collect::<Vec<_>>(),
            vec![(test_id("berries"), 1), (test_id("apples"), 1)]
        );
    }

    #[test]
    fn food_source_status_aggregates_blockers_per_root_across_food_facets() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(6, 6), 1).build(),
        ));
        let root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 2),
                node_kinds::LOOSE_PILE,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 0),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(ResourceNodeRenewal::new(
                    6,
                    2,
                    GameTimeDuration::from_hours(24),
                )),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    6,
                    2,
                    GameTimeDuration::from_hours(24),
                )),
                seasonal_profile: None,
                seasonal_state: Some(SeasonalNodeState::new(
                    SeasonalNodeStatus::Dormant,
                    Some(Season::Spring),
                )),
                annual_restock: None,
                harvest_work: None,
            },
        );
        let fish_renewal = ResourceNodeRenewal::new(4, 1, GameTimeDuration::from_hours(16));
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("raw_fish"), 0),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(fish_renewal),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    fish_renewal.max_ready(),
                    fish_renewal.regrow_amount(),
                    fish_renewal.regrow_interval(),
                )),
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );

        let status = collect_test_food_source_status(&mut world, &navigation, &HashSet::new());

        assert_eq!(
            status,
            FoodSourceStatus {
                food_nodes: 1,
                ready_sources: 0,
                blockers: vec![ResourceNodeBlocker::OutOfSeason],
            }
        );
    }

    #[test]
    fn food_source_status_counts_normal_provider_pools_without_emergency_barley() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 8), 1).build();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 8), 1).build(),
        ));

        let berry_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 2),
                node_kinds::BERRY_BUSH,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            berry_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 4),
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

        let apple_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(4, 2),
                node_kinds::APPLE_TREE,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            apple_root,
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

        let barley_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(6, 2),
                node_kinds::WILD_BARLEY_PATCH,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            barley_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("barley_sheaf"), 8),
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

        let status = collect_test_food_source_status(&mut world, &navigation, &HashSet::new());

        assert_eq!(
            status,
            FoodSourceStatus {
                food_nodes: 2,
                ready_sources: 2,
                blockers: Vec::new(),
            }
        );
    }

    #[test]
    fn source_mix_keeps_authored_emergency_rows_while_showing_apples() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 8), 1).build();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 8), 1).build(),
        ));

        let berry_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 2),
                node_kinds::BERRY_BUSH,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            berry_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 4),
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

        let apple_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(4, 2),
                node_kinds::APPLE_TREE,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            apple_root,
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

        let barley_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(6, 2),
                node_kinds::WILD_BARLEY_PATCH,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            barley_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("barley_sheaf"), 8),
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

        let source_mix = collect_test_source_mix(&mut world, &navigation, &HashSet::new());

        assert_eq!(
            source_mix
                .into_iter()
                .map(|(resource, status)| (resource, status.source_count, status.ready_sources))
                .collect::<Vec<_>>(),
            vec![
                (test_id("berries"), 1, 1),
                (test_id("apples"), 1, 1),
                (test_id("barley_sheaf"), 1, 1),
            ]
        );
    }

    #[test]
    fn resource_source_status_ignores_stale_root_cache_on_multi_facet_roots() {
        let mut world = World::new();
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(6, 6), 1).build(),
        ));
        let root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 2),
                node_kinds::APPLE_TREE,
            ),))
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

        let apple_status = collect_test_resource_source_status(
            &mut world,
            &navigation,
            &HashSet::new(),
            test_id("apples"),
        );
        let stick_status = collect_test_resource_source_status(
            &mut world,
            &navigation,
            &HashSet::new(),
            test_id("sticks"),
        );
        let berry_status = collect_test_resource_source_status(
            &mut world,
            &navigation,
            &HashSet::new(),
            test_id("berries"),
        );

        assert_eq!(apple_status.source_count, 1);
        assert_eq!(apple_status.ready_sources, 1);
        assert!(apple_status.blockers.is_empty());
        assert_eq!(
            apple_status.kind_entries,
            vec![ResourceSourceKindStatus {
                kind_label: String::from("Apple Tree"),
                source_count: 1,
                ready_sources: 1,
                shared_root_count: 1,
                shared_resources: vec![test_id("sticks")],
            }]
        );

        assert_eq!(stick_status.source_count, 1);
        assert_eq!(stick_status.ready_sources, 1);
        assert!(stick_status.blockers.is_empty());
        assert_eq!(
            stick_status.kind_entries,
            vec![ResourceSourceKindStatus {
                kind_label: String::from("Apple Tree"),
                source_count: 1,
                ready_sources: 1,
                shared_root_count: 1,
                shared_resources: vec![test_id("apples")],
            }]
        );

        assert_eq!(berry_status.source_count, 0);
        assert_eq!(berry_status.ready_sources, 0);
        assert!(berry_status.blockers.is_empty());
    }
}
