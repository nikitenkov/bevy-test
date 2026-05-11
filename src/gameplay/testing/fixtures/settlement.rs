use crate::gameplay::ai::LifeState;
use crate::gameplay::construction::components::PublicStorageCapacity;
use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionTarget};
use crate::gameplay::economy::{
    HarvestAccessRequirement, Inventory, NodeCatalog, ResourceNodeFacetDefinition,
    ResourceNodeKind, ResourceNodeStock, StorageAccess, WholeNodeRespawnPolicy,
};
use crate::gameplay::settlement::{
    BelongsToSettlement, BuildingBundle, CitizenBundle, ConstructionSiteBundle,
    PlayerControlledSettlement, SettlementBundle, SettlementId, SettlementJobBundle,
    StarterStashBundle,
};
use crate::gameplay::world::{
    CarcassDrop, GridPosition, HarvestFacetSeed, Season, Wildlife, WildlifeSpeciesId,
    WildlifeSpeciesRegistry, WorldSeasonState,
};
use crate::prelude::*;

#[cfg(test)]
use crate::gameplay::catalog::vanilla_ids::node_kinds;

pub struct SettlementFixtureBuilder<'w> {
    world: &'w mut World,
    settlement: Entity,
}

impl<'w> SettlementFixtureBuilder<'w> {
    pub fn new(world: &'w mut World, settlement_id: SettlementId, name: &str) -> Self {
        let settlement = world.spawn(SettlementBundle::new(settlement_id, name)).id();
        Self { world, settlement }
    }

    pub const fn existing(world: &'w mut World, settlement: Entity) -> Self {
        Self { world, settlement }
    }

    pub const fn settlement(&self) -> Entity {
        self.settlement
    }

    pub fn player_controlled(&mut self) -> &mut Self {
        self.world
            .entity_mut(self.settlement)
            .insert(PlayerControlledSettlement);
        self
    }

    pub fn citizen(&mut self, name: &str, position: GridPosition) -> Entity {
        self.world
            .spawn((CitizenBundle::new(name, self.settlement), position))
            .id()
    }

    pub fn stash(
        &mut self,
        position: GridPosition,
        inventory: Inventory,
        access: StorageAccess,
        capacity: Option<u32>,
    ) -> Entity {
        let entity = self
            .world
            .spawn((
                StarterStashBundle::new(self.settlement),
                position,
                inventory,
                access,
            ))
            .id();
        if let Some(capacity) = capacity {
            self.world
                .entity_mut(entity)
                .insert(PublicStorageCapacity(capacity));
        }
        entity
    }

    pub fn public_storage(&mut self, position: GridPosition, capacity: u32) -> Entity {
        self.world
            .spawn((
                Name::new("Public Storage"),
                BelongsToSettlement(self.settlement),
                position,
                Inventory::default(),
                StorageAccess::Public,
                PublicStorageCapacity(capacity),
            ))
            .id()
    }

    pub fn building(
        &mut self,
        content_id: impl Into<BuildingContentId>,
        position: GridPosition,
    ) -> Entity {
        self.world
            .spawn((BuildingBundle::new(self.settlement, content_id), position))
            .id()
    }

    pub fn construction_site(
        &mut self,
        content_id: impl Into<BuildingContentId>,
        position: GridPosition,
    ) -> Entity {
        self.world
            .spawn((
                ConstructionSiteBundle::new(self.settlement),
                position,
                ConstructionTarget(content_id.into()),
            ))
            .id()
    }

    pub fn resource_node(
        &mut self,
        position: GridPosition,
        kind: ResourceNodeKind,
        access: HarvestAccessRequirement,
        stock: ResourceNodeStock,
    ) -> Entity {
        self.resource_node_with_facets(
            position,
            kind,
            &[HarvestFacetSeed {
                stock,
                access,
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            }],
        )
    }

    pub fn resource_node_with_facets(
        &mut self,
        position: GridPosition,
        kind: ResourceNodeKind,
        facets: &[HarvestFacetSeed],
    ) -> Entity {
        self.resource_node_with_facets_and_respawn(position, kind, facets, None)
    }

    pub fn resource_node_with_facets_and_respawn(
        &mut self,
        position: GridPosition,
        kind: ResourceNodeKind,
        facets: &[HarvestFacetSeed],
        whole_node_respawn: Option<WholeNodeRespawnPolicy>,
    ) -> Entity {
        crate::gameplay::catalog::install_gameplay_catalogs(self.world).expect(
            "settlement fixtures should install gameplay catalogs through the shared bootstrap",
        );
        let node_catalog = self.world.resource::<NodeCatalog>().clone();
        let definition = kind.definition(&node_catalog);
        assert!(
            !facets.is_empty(),
            "resource node fixtures should declare at least one harvest facet"
        );
        for facet in facets {
            assert!(
                definition.accepts_access_requirement(facet.access),
                "{} fixtures should use one of {:?} accesses, got {:?}",
                kind.label(&node_catalog),
                definition
                    .facets()
                    .map(ResourceNodeFacetDefinition::access)
                    .collect::<Vec<_>>(),
                facet.access
            );
            assert!(
                definition.accepts_stock(facet.stock),
                "{} fixtures should use one of {:?}, got {:?}",
                kind.label(&node_catalog),
                definition
                    .facets()
                    .filter_map(ResourceNodeFacetDefinition::resource_key)
                    .collect::<Vec<_>>(),
                facet.stock.resource()
            );
        }

        let season = self
            .world
            .get_resource::<WorldSeasonState>()
            .copied()
            .unwrap_or_else(|| WorldSeasonState::new(Season::Autumn))
            .current();
        crate::gameplay::world::runtime::spawn_resource_node(
            self.world,
            position,
            kind,
            facets,
            season,
            None,
            whole_node_respawn,
        )
    }

    pub fn authored_resource_node(
        &mut self,
        position: GridPosition,
        node_id: &str,
        remaining: u32,
    ) -> Entity {
        crate::gameplay::catalog::install_gameplay_catalogs(self.world).expect(
            "settlement fixtures should install gameplay catalogs through the shared bootstrap",
        );
        let node_catalog = self.world.resource::<NodeCatalog>();
        let kind = node_catalog.resolve(node_id).unwrap_or_else(|error| {
            panic!("authored fixture node `{node_id}` should resolve: {error}")
        });
        let definition = kind.definition(node_catalog);
        let authored_facets = definition.facet_definitions();
        assert_eq!(
            authored_facets.len(),
            1,
            "authored resource node fixtures require a single-facet node kind"
        );
        let authored_facet = authored_facets[0];
        let primary_resource = authored_facet
            .resource_key()
            .expect("authored resource node fixtures require a fixed stock resource");
        let renewal: Option<crate::gameplay::economy::ResourceNodeRenewal> = authored_facet
            .renewal_spec()
            .map(|spec| spec.build(remaining));
        let seasonal_profile: Option<crate::gameplay::economy::SeasonalNodeProfile> =
            authored_facet.seasonal_profile();
        let annual_restock: Option<crate::gameplay::economy::AnnualRestockState> = authored_facet
            .annual_restock_spec()
            .map(|spec| crate::gameplay::economy::AnnualRestockState::new(spec, remaining));
        self.resource_node_with_facets_and_respawn(
            position,
            kind,
            &[HarvestFacetSeed {
                stock: ResourceNodeStock::new(primary_resource, remaining),
                access: authored_facet.access(),
                renewal,
                authored_renewal_profile: renewal.map(|renewal| {
                    crate::gameplay::economy::AuthoredRenewalSpec::new(
                        renewal.max_ready(),
                        renewal.regrow_amount(),
                        renewal.regrow_interval(),
                    )
                }),
                seasonal_profile,
                seasonal_state: None,
                annual_restock,
                harvest_work: authored_facet.harvest_work(),
            }],
            definition.whole_node_respawn_policy(),
        )
    }

    pub fn wild_barley_patch(&mut self, position: GridPosition, remaining: u32) -> Entity {
        self.authored_resource_node(position, "wild_barley_patch", remaining)
    }

    pub fn wildlife(&mut self, species: WildlifeSpeciesId, position: GridPosition) -> Entity {
        self.world.init_resource::<WildlifeSpeciesRegistry>();
        let hunt_profile = self
            .world
            .resource::<WildlifeSpeciesRegistry>()
            .hunt_profile(species)
            .expect("fixture wildlife should use a registered huntable species");
        self.world
            .spawn((
                Wildlife,
                species,
                CarcassDrop::new(hunt_profile.yield_amount(), hunt_profile.carcass_kind()),
                LifeState::Alive,
                position,
            ))
            .id()
    }

    pub fn job(&mut self, name: &str, components: impl Bundle) -> Entity {
        self.world
            .spawn((SettlementJobBundle::new(name, self.settlement), components))
            .id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::{
        AnnualRestockState, HarvestAccessRequirement, ResourceNodeStock,
    };
    use crate::gameplay::settlement::PlayerControlledSettlement;
    use crate::gameplay::world::{HarvestFacetOf, HarvestFacets, WholeNodeRespawnTemplate};
    use crate::prelude::*;

    #[test]
    fn settlement_fixture_builder_spawns_public_storage_and_owned_entities() {
        let mut world = World::new();
        let (settlement, citizen, stash) = {
            let mut fixture =
                SettlementFixtureBuilder::new(&mut world, SettlementId::new(9), "Gamma");
            fixture.player_controlled();
            let settlement = fixture.settlement();
            let citizen = fixture.citizen("Nia", GridPosition::new(1, 2));
            let stash = fixture.stash(
                GridPosition::new(2, 2),
                Inventory::default(),
                StorageAccess::Public,
                Some(16),
            );
            (settlement, citizen, stash)
        };

        assert!(
            world
                .entity(settlement)
                .contains::<PlayerControlledSettlement>()
        );
        assert_eq!(
            world.entity(citizen).get::<BelongsToSettlement>(),
            Some(&BelongsToSettlement(settlement))
        );
        assert_eq!(
            world.entity(stash).get::<StorageAccess>(),
            Some(&StorageAccess::Public)
        );
        assert_eq!(
            world.entity(stash).get::<PublicStorageCapacity>(),
            Some(&PublicStorageCapacity(16))
        );
    }

    #[test]
    fn settlement_fixture_builder_spawns_resource_nodes_with_primary_harvest_facets() {
        let mut world = World::new();
        let node = {
            let mut fixture =
                SettlementFixtureBuilder::new(&mut world, SettlementId::new(12), "Harvest");
            fixture.resource_node(
                GridPosition::new(3, 4),
                node_kinds::STICK_SCRUB,
                crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
                ResourceNodeStock::new(test_id("sticks"), 5),
            )
        };

        let entity = world.entity(node);
        let facets = entity
            .get::<HarvestFacets>()
            .expect("fixture resource node should own a primary harvest facet");
        assert_eq!(facets.len(), 1);
        assert!(entity.get::<ResourceNodeStock>().is_none());
        assert!(entity.get::<HarvestAccessRequirement>().is_none());
        let facet = facets
            .first()
            .expect("fixture resource node should have one facet");
        let facet_entity = world.entity(facet);
        assert_eq!(
            facet_entity.get::<HarvestFacetOf>(),
            Some(&HarvestFacetOf(node))
        );
        assert_eq!(
            facet_entity.get::<ResourceNodeStock>(),
            Some(&ResourceNodeStock::new(test_id("sticks"), 5))
        );
        assert_eq!(
            facet_entity.get::<HarvestAccessRequirement>(),
            Some(&crate::gameplay::economy::test_harvest_access_requirement(
                "adjacent_walkable"
            ))
        );
    }

    #[test]
    fn settlement_fixture_builder_spawns_explicit_multi_facet_resource_nodes() {
        let mut world = World::new();
        let node = {
            let mut fixture =
                SettlementFixtureBuilder::new(&mut world, SettlementId::new(13), "Orchard");
            fixture.resource_node_with_facets(
                GridPosition::new(5, 6),
                node_kinds::APPLE_TREE,
                &[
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
                ],
            )
        };

        let entity = world.entity(node);
        let facets = entity
            .get::<HarvestFacets>()
            .expect("fixture resource node should own harvest facets");
        assert_eq!(facets.len(), 2);

        let mut facet_stocks = facets
            .iter()
            .map(|facet| {
                let facet_entity = world.entity(facet);
                assert_eq!(
                    facet_entity.get::<HarvestFacetOf>(),
                    Some(&HarvestFacetOf(node))
                );
                *facet_entity
                    .get::<ResourceNodeStock>()
                    .expect("facet should keep stock")
            })
            .collect::<Vec<_>>();
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        facet_stocks.sort_unstable_by_key(|stock| resource_catalog.key(stock.resource()));

        assert_eq!(
            facet_stocks,
            vec![
                ResourceNodeStock::new(test_id("apples"), 6),
                ResourceNodeStock::new(test_id("sticks"), 4)
            ]
        );
    }

    #[test]
    fn settlement_fixture_builder_spawns_authored_respawnable_resource_nodes() {
        let mut world = World::new();
        world.insert_resource(WorldSeasonState::new(Season::Autumn));

        let node = {
            let mut fixture =
                SettlementFixtureBuilder::new(&mut world, SettlementId::new(14), "Forest");
            fixture.authored_resource_node(GridPosition::new(7, 8), "timber_tree", 5)
        };

        let entity = world.entity(node);
        let respawn_template = entity
            .get::<WholeNodeRespawnTemplate>()
            .expect("timber tree fixtures should preserve their respawn template");
        assert_eq!(
            respawn_template.policy(),
            crate::gameplay::economy::WholeNodeRespawnPolicy::new(
                crate::gameplay::world::GameTimeDuration::from_hours(168),
            )
        );
        assert_eq!(respawn_template.facet_templates().len(), 1);
        assert_eq!(
            respawn_template.facet_templates()[0].stock,
            ResourceNodeStock::new(test_id("wood_logs"), 5)
        );
    }

    #[test]
    fn settlement_fixture_builder_spawns_authored_barley_patches_with_live_harvest_facets() {
        let mut world = World::new();
        world.insert_resource(WorldSeasonState::new(Season::Autumn));

        let node = {
            let mut fixture =
                SettlementFixtureBuilder::new(&mut world, SettlementId::new(15), "Fields");
            fixture.wild_barley_patch(GridPosition::new(7, 8), 6)
        };

        let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
            &mut world,
            |resolver| resolver.harvest_source_state_for_resource(node, test_id("barley_sheaf")),
        )
        .expect("barley patch fixtures should expose a barley-sheaf harvest facet");

        assert_eq!(
            source.primary_facet().stock(),
            ResourceNodeStock::new(test_id("barley_sheaf"), 6)
        );
        assert!(source.primary_facet().renewal().is_none());
        assert!(
            world
                .entity(source.primary_facet().entity())
                .contains::<AnnualRestockState>()
        );
    }
}
