use super::support::bootstrap::{
    ScenarioSettlementControlKind, bootstrapped_gameplay_app, bootstrapped_settlement_snapshots,
};
use super::support::layout::{
    assert_player_population, assert_scenario_resource_layout, assert_starter_camp,
};
use super::support::layout_fixtures::guided_opening;
use super::support::runtime::{run_fixed_step_with_runtime_invariants, run_update_step};
use crate::gameplay::ai::{
    DeathRecord, FaunaAgent, LivingAgent, LivingMaturityStage, LivingSex, PhysicalPosition,
    death_reason_ids,
};
use crate::gameplay::economy::{
    HarvestAccessRequirement, Inventory, ResourceNodeKind, ResourceNodeStock, StorageAccess,
};
use crate::gameplay::settlement::{
    BelongsToSettlement, Citizen, CitizenCapabilities, CitizenLifeStage, HouseholdMembers,
    ResourceSummary, Settlement, SettlementId, SettlementStorageSummary,
};
use crate::gameplay::testing::scenarios::manifest::authored_scenario_manifest_for_world_state;
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{
    BelongsToHerd, Carcass, CarcassDrop, FaunaHabitat, FaunaHerd, FaunaHerdMembers,
    FaunaWaterAccess, FreshCarcassDanger, GridPosition, GridRect, HarvestFacetOf, HarvestFacets,
    MapDimensions, NavigationBlocker, NavigationGrid, NeutralOwnership, ResourceNode,
    SettlementSpawnSlot, SpawnRegion, SpawnRegionKind, SpawnRegionRegistry, SpawnRegionSlotPolicy,
    StarterClearing, TerrainCell, TerrainFixture, TerrainRegistry, Wildlife, WildlifeSpeciesId,
    WorldMap,
};
use crate::prelude::*;

#[test]
fn world_plugin_bootstraps_the_handcrafted_mvp_map() {
    let mut app = bootstrapped_gameplay_app();
    run_fixed_step_with_runtime_invariants(&mut app);
    let world = app.world_mut();
    let terrain_registry = TerrainRegistry::shared();
    let mut map_query = world.query::<(&WorldMap, &MapDimensions, &NavigationGrid)>();
    let maps: Vec<_> = map_query.iter(world).collect();

    assert_eq!(maps.len(), 1);

    let (_map, dimensions, navigation) = maps[0];

    assert_eq!(dimensions.cells, UVec2::new(126, 89));
    assert_eq!(dimensions.cell_size, 1);
    assert!(navigation.is_walkable(GridPosition::new(54, 42)));
    assert_eq!(
        navigation.get(GridPosition::new(46, 40)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.water()
        )))
    );
    assert_eq!(
        navigation.get(GridPosition::new(12, 13)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.marsh()
        )))
    );
    assert_eq!(
        navigation.get(GridPosition::new(92, 13)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.lake()
        )))
    );
    assert_eq!(
        navigation.get(GridPosition::new(22, 68)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.pond()
        )))
    );
    assert_eq!(
        navigation.get(GridPosition::new(0, 5)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.boundary()
        )))
    );
    assert_eq!(
        navigation.get(GridPosition::new(69, 42)),
        Some(TerrainCell::Walkable)
    );
    assert_eq!(
        navigation.get(GridPosition::new(70, 40)),
        Some(TerrainCell::Blocked(NavigationBlocker::ResourceNode))
    );
    assert_eq!(
        navigation.get(GridPosition::new(78, 46)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.ridge()
        )))
    );
    assert_eq!(
        navigation.get(GridPosition::new(52, 40)),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );
    assert_eq!(
        navigation.get(GridPosition::new(56, 42)),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
}

#[test]
fn neutral_world_markers_apply_neutral_ownership() {
    let mut world = World::new();
    let node = world.spawn(ResourceNode).id();
    let fixture = world.spawn(TerrainFixture).id();
    let region = world.spawn(SpawnRegion).id();
    let clearing = world.spawn(StarterClearing).id();

    for entity in [node, fixture, region, clearing] {
        assert!(world.entity(entity).contains::<NeutralOwnership>());
    }
}

#[test]
fn wildlife_stays_neutral_while_reusing_living_agent_components() {
    let mut world = World::new();
    let wildlife = world.spawn(Wildlife).id();
    let entity_ref = world.entity(wildlife);

    assert!(entity_ref.contains::<NeutralOwnership>());
    assert!(entity_ref.contains::<FaunaAgent>());
    assert!(entity_ref.contains::<LivingAgent>());
    assert_eq!(
        entity_ref.get::<LivingMaturityStage>(),
        Some(&LivingMaturityStage::Adult)
    );
}

#[test]
fn damage_killed_wildlife_converts_into_species_specific_carcass_nodes() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(crate::gameplay::economy::EconomyPlugin);
    app.add_plugins(crate::gameplay::world::wildlife::WildlifeLifecyclePlugin);
    let navigation = NavigationGrid::new(UVec2::new(8, 6), 1);
    let map = app.world_mut().spawn((WorldMap, navigation)).id();
    let deer = WildlifeSpeciesId::from_authored_key("deer");

    let wildlife = app
        .world_mut()
        .spawn((
            Name::new("Fallen Deer"),
            ChildOf(map),
            Wildlife,
            deer,
            CarcassDrop::for_species(deer).unwrap(),
            GridPosition::new(2, 3),
            PhysicalPosition(Vec2::new(2.5, 3.5)),
            DeathRecord {
                reason: death_reason_ids::DAMAGE,
            },
        ))
        .id();

    run_update_step(&mut app);

    assert!(app.world().get_entity(wildlife).is_err());

    let deer_carcass = crate::gameplay::economy::test_support::test_node_kind("deer_carcass");
    let carcass = app
        .world_mut()
        .query_filtered::<Entity, With<Carcass>>()
        .single(app.world_mut())
        .unwrap();
    let entity = app.world().entity(carcass);
    assert!(entity.contains::<Carcass>());
    assert_eq!(
        entity.get::<FreshCarcassDanger>(),
        Some(&FreshCarcassDanger::default())
    );
    assert!(entity.contains::<ResourceNode>());
    assert_eq!(entity.get::<ResourceNodeKind>(), Some(&deer_carcass));
    assert_eq!(entity.get::<ResourceNodeStock>(), None);
    assert_eq!(entity.get::<GridPosition>(), Some(&GridPosition::new(2, 3)));
    assert_eq!(entity.get::<Name>().map(Name::as_str), Some("Fallen Deer"));
    assert_eq!(entity.get::<ChildOf>().map(ChildOf::parent), Some(map));
    let facets = entity
        .get::<HarvestFacets>()
        .expect("converted carcass should own a primary harvest facet");
    assert_eq!(facets.len(), 1);
    let facet = facets
        .first()
        .expect("converted carcass should have one facet");
    let facet_entity = app.world().entity(facet);
    assert_eq!(
        facet_entity.get::<HarvestFacetOf>(),
        Some(&HarvestFacetOf(carcass))
    );
    assert_eq!(
        facet_entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("raw_meat"), 10))
    );
}

#[test]
fn bootstrapped_resource_nodes_spawn_authored_harvest_facets() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let authored_manifest =
        authored_scenario_manifest_for_world_state(world, scenario_ids::GUIDED_OPENING);
    let resource_nodes = world
        .query_filtered::<(
            Entity,
            &ResourceNodeKind,
            &GridPosition,
            &HarvestFacets,
        ), With<ResourceNode>>()
        .iter(world)
        .map(|(entity, kind, position, facets)| {
            (entity, *kind, *position, facets.iter().collect::<Vec<_>>())
        })
        .collect::<Vec<_>>();

    assert!(!resource_nodes.is_empty());

    for (entity, kind, position, facet_entities) in resource_nodes {
        let expected = authored_manifest
            .resource_nodes
            .iter()
            .find(|node| node.kind == kind && node.position == position)
            .unwrap_or_else(|| panic!("missing authored resource node {kind:?} at {position:?}"));
        assert!(
            world.entity(entity).get::<ResourceNodeStock>().is_none(),
            "resource node {entity:?} should not mirror stock on the root anymore"
        );
        assert!(
            world
                .entity(entity)
                .get::<HarvestAccessRequirement>()
                .is_none(),
            "resource node {entity:?} should not mirror harvest access on the root anymore"
        );
        assert_eq!(
            facet_entities.len(),
            expected.facets.len(),
            "resource node {entity:?} should spawn the authored facet count"
        );

        let mut actual_facets = facet_entities
            .iter()
            .map(|facet| {
                let facet_entity = world.entity(*facet);
                assert_eq!(
                    facet_entity.get::<HarvestFacetOf>(),
                    Some(&HarvestFacetOf(entity))
                );
                (
                    facet_entity
                        .get::<ResourceNodeStock>()
                        .copied()
                        .expect("resource node facet should expose stock"),
                    facet_entity
                        .get::<HarvestAccessRequirement>()
                        .copied()
                        .expect("resource node facet should expose access"),
                )
            })
            .collect::<Vec<_>>();
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        actual_facets.sort_unstable_by_key(|facet| resource_catalog.key(facet.0.resource()));
        let mut expected_facets = expected
            .facets
            .iter()
            .map(|facet| {
                (
                    ResourceNodeStock::new(facet.resource, facet.amount),
                    facet.access,
                )
            })
            .collect::<Vec<_>>();
        expected_facets.sort_unstable_by_key(|facet| resource_catalog.key(facet.0.resource()));

        assert_eq!(actual_facets, expected_facets);
    }
}

#[test]
fn world_bootstrap_spawns_neutral_wildlife_inside_authored_habitats() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let mut wildlife_query = world.query_filtered::<(
        &WildlifeSpeciesId,
        &FaunaHabitat,
        &FaunaWaterAccess,
        &GridPosition,
        &LivingSex,
        &LivingMaturityStage,
        Has<NeutralOwnership>,
        Has<BelongsToSettlement>,
        Has<FaunaAgent>,
        Has<LivingAgent>,
    ), With<Wildlife>>();

    let wildlife: Vec<_> = wildlife_query
        .iter(world)
        .map(
            |(
                species,
                habitat,
                water_access,
                position,
                sex,
                maturity_stage,
                neutral,
                belongs_to_settlement,
                fauna,
                living_agent,
            )| {
                (
                    *species,
                    *habitat,
                    *water_access,
                    *position,
                    *sex,
                    *maturity_stage,
                    neutral,
                    belongs_to_settlement,
                    fauna,
                    living_agent,
                )
            },
        )
        .collect();
    assert_eq!(wildlife.len(), 12);

    let deer = WildlifeSpeciesId::from_authored_key("deer");
    let wild_pig = WildlifeSpeciesId::from_authored_key("wild_pig");
    let deer_sexes = wildlife
        .iter()
        .filter_map(|(species, _, _, _, sex, ..)| (*species == deer).then_some(*sex))
        .collect::<Vec<_>>();
    let pig_sexes = wildlife
        .iter()
        .filter_map(|(species, _, _, _, sex, ..)| (*species == wild_pig).then_some(*sex))
        .collect::<Vec<_>>();
    assert_eq!(deer_sexes.len(), 6);
    assert_eq!(pig_sexes.len(), 6);
    assert!(deer_sexes.contains(&LivingSex::Male));
    assert!(deer_sexes.contains(&LivingSex::Female));
    assert!(pig_sexes.contains(&LivingSex::Male));
    assert!(pig_sexes.contains(&LivingSex::Female));

    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();

    for (
        _species,
        habitat,
        water_access,
        position,
        _sex,
        maturity_stage,
        neutral,
        belongs_to_settlement,
        fauna,
        living_agent,
    ) in wildlife
    {
        assert!(habitat.0.contains(position));
        assert_eq!(maturity_stage, LivingMaturityStage::Adult);
        assert!(neutral);
        assert!(!belongs_to_settlement);
        assert!(fauna);
        assert!(living_agent);
        assert!(
            navigation
                .resolve_interaction_path(position, water_access.0)
                .is_some(),
            "wildlife at {:?} could not reach authored water target {:?}",
            position,
            water_access.0
        );
    }
}

#[test]
fn bootstrapped_wildlife_entities_include_carcass_drop_data() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let wildlife = world
        .query_filtered::<(&WildlifeSpeciesId, &CarcassDrop), With<Wildlife>>()
        .iter(world)
        .map(|(species, carcass_drop)| (*species, *carcass_drop))
        .collect::<Vec<_>>();

    assert!(!wildlife.is_empty());
    for (species, carcass_drop) in wildlife {
        assert_eq!(carcass_drop, CarcassDrop::for_species(species).unwrap());
    }
}

#[test]
fn world_bootstrap_creates_herds_and_assigns_wildlife_membership() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let mut herd_query = world.query::<(Entity, &FaunaHerd, &FaunaHerdMembers)>();
    let herd_snapshots = herd_query
        .iter(world)
        .map(|(entity, herd, members)| {
            (
                entity,
                herd.key().to_string(),
                herd.species(),
                herd.habitat(),
                members.iter().collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();

    assert!(!herd_snapshots.is_empty());

    let mut unique_herds = BTreeSet::new();
    for (_, key, species, habitat, members) in &herd_snapshots {
        assert!(!members.is_empty());
        assert!(unique_herds.insert((
            key.clone(),
            species.raw(),
            habitat.min.x,
            habitat.min.y,
            habitat.size.x,
            habitat.size.y,
        )));
    }

    let mut wildlife_query = world.query_filtered::<
        (Entity, &WildlifeSpeciesId, &FaunaHabitat, &BelongsToHerd),
        With<Wildlife>,
    >();
    let wildlife = wildlife_query
        .iter(world)
        .map(|(entity, species, habitat, belongs_to)| {
            (entity, *species, habitat.0, belongs_to.herd())
        })
        .collect::<Vec<_>>();

    assert!(!wildlife.is_empty());

    let total_members = herd_snapshots
        .iter()
        .map(|(_, _, _, _, members)| members.len())
        .sum::<usize>();
    assert_eq!(total_members, wildlife.len());

    for (wildlife_entity, species, habitat, herd_entity) in wildlife {
        let (_, _, herd_species, herd_habitat, herd_members) = herd_snapshots
            .iter()
            .find(|(entity, ..)| *entity == herd_entity)
            .unwrap_or_else(|| panic!("wildlife {:?} belongs to missing herd", wildlife_entity));

        assert_eq!(*herd_species, species);
        assert_eq!(*herd_habitat, habitat);
        assert!(herd_members.contains(&wildlife_entity));
    }
}

#[test]
fn world_bootstrap_spawns_seeded_settlement_and_starter_camp() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let settlements = bootstrapped_settlement_snapshots(world);

    assert_eq!(settlements.len(), 2);

    let settlement = settlements
        .into_iter()
        .find(|snapshot| snapshot.control == ScenarioSettlementControlKind::PlayerControlled)
        .unwrap();

    assert_eq!(settlement.id, SettlementId::new(1));
    assert_eq!(settlement.position, GridPosition::new(54, 42));
    let outpost = bootstrapped_settlement_snapshots(world)
        .into_iter()
        .find(|snapshot| snapshot.control == ScenarioSettlementControlKind::AiControlled)
        .unwrap();
    assert_eq!(outpost.id, SettlementId::new(2));
    assert_eq!(outpost.position, GridPosition::new(76, 35));

    let clearing = *world
        .query_filtered::<&GridRect, With<StarterClearing>>()
        .single(world)
        .unwrap();
    assert_eq!(clearing, GridRect::new(49, 37, 15, 10));
    assert_player_population(world, settlement.entity, &guided_opening::PLAYER_POPULATION);
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(world);
    assert_starter_camp(world, settlement.entity, &guided_opening::STARTER_CAMP);

    assert!(world.entity(settlement.entity).contains::<Settlement>());
}

#[test]
fn bootstrapped_citizens_preserve_authored_sex_as_shared_living_component() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let citizen_sexes = world
        .query_filtered::<(&Name, &LivingSex), With<Citizen>>()
        .iter(world)
        .map(|(name, sex)| (name.as_str().to_owned(), *sex))
        .collect::<std::collections::BTreeMap<_, _>>();

    assert_eq!(citizen_sexes.get("Edda"), Some(&LivingSex::Female));
    assert_eq!(citizen_sexes.get("Finn"), Some(&LivingSex::Male));
}

#[test]
fn northern_outpost_bootstraps_with_ai_population_and_public_storage() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let outpost = bootstrapped_settlement_snapshots(world)
        .into_iter()
        .find(|snapshot| {
            snapshot.id == SettlementId::new(2)
                && snapshot.control == ScenarioSettlementControlKind::AiControlled
        })
        .unwrap();

    assert_eq!(outpost.position, GridPosition::new(76, 35));

    let outpost_citizens = world
        .query::<(
            &CitizenLifeStage,
            &CitizenCapabilities,
            &BelongsToSettlement,
        )>()
        .iter(world)
        .filter(|(_life_stage, _capabilities, belongs_to)| {
            belongs_to.settlement() == outpost.entity
        })
        .collect::<Vec<_>>();
    assert_eq!(outpost_citizens.len(), 2);
    assert!(
        outpost_citizens
            .iter()
            .all(|(life_stage, capabilities, _belongs_to)| {
                **life_stage == CitizenLifeStage::Adult
                    && **capabilities == CitizenCapabilities::default()
            })
    );

    let outpost_households = world
        .query::<(&HouseholdMembers, &BelongsToSettlement)>()
        .iter(world)
        .filter(|(_members, belongs_to)| belongs_to.settlement() == outpost.entity)
        .collect::<Vec<_>>();
    assert_eq!(outpost_households.len(), 1);
    assert_eq!(outpost_households[0].0.len(), 2);

    let outpost_storage = world
        .query::<(
            &Inventory,
            &StorageAccess,
            &GridPosition,
            &BelongsToSettlement,
        )>()
        .iter(world)
        .find_map(|(inventory, access, position, belongs_to)| {
            (belongs_to.settlement() == outpost.entity).then_some((
                inventory.amount(test_id("dried_fish")),
                *access,
                *position,
            ))
        })
        .unwrap();
    assert_eq!(
        outpost_storage,
        (24, StorageAccess::Public, GridPosition::new(77, 35))
    );

    let summary = world
        .get::<SettlementStorageSummary>(outpost.entity)
        .unwrap();
    assert_eq!(
        summary.get(test_id("dried_fish")),
        Some(&ResourceSummary {
            total_owned: 24,
            fetchable_public: 24,
            reserved_or_committed: 0,
        })
    );

    let targets = world
        .get::<crate::gameplay::settlement::SettlementResourceTargets>(outpost.entity)
        .unwrap();
    assert_eq!(
        targets,
        &crate::gameplay::settlement::SettlementResourceTargets::dormant_outpost(
            &crate::prelude::test_resource_catalog(),
        )
    );
}

#[test]
fn starter_clearing_stays_free_of_terrain_blockers() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let clearing = *world
        .query_filtered::<&GridRect, With<StarterClearing>>()
        .single(world)
        .unwrap();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();

    for y in clearing.min.y..clearing.max_exclusive().y {
        for x in clearing.min.x..clearing.max_exclusive().x {
            let cell = navigation.get(GridPosition::new(x, y)).unwrap();
            assert!(
                matches!(
                    cell,
                    TerrainCell::Walkable
                        | TerrainCell::Blocked(
                            NavigationBlocker::Building | NavigationBlocker::ConstructionSite
                        )
                ),
                "starter clearing cell ({x}, {y}) should stay free of terrain blockers but was {cell:?}"
            );
        }
    }
}

#[test]
fn world_bootstrap_positions_resources_and_spawn_regions() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let registry = SpawnRegionRegistry::shared();
    let settlement_ids = world
        .query::<&SettlementId>()
        .iter(world)
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(settlement_ids.len(), 2);
    assert!(settlement_ids.contains(&SettlementId::new(1)));
    assert!(settlement_ids.contains(&SettlementId::new(2)));
    assert_scenario_resource_layout(world, &guided_opening::RESOURCE_LAYOUT);

    let mut region_query =
        world.query::<(&SpawnRegionKind, &GridRect, Option<&SettlementSpawnSlot>)>();
    let mut settlement_slots = Vec::new();
    let mut wildlife_regions = 0;

    for (kind, _area, maybe_slot) in region_query.iter(world) {
        let descriptor = registry.definition(*kind);
        if descriptor.has_spawn_tag("settlement") {
            assert_eq!(descriptor.slot_policy(), SpawnRegionSlotPolicy::Required);
            settlement_slots.push(*maybe_slot.unwrap());
        }
        if descriptor.has_spawn_tag("wildlife") {
            wildlife_regions += 1;
        }
    }

    settlement_slots.sort_by_key(|slot| slot.0);
    assert_eq!(
        settlement_slots,
        vec![SettlementSpawnSlot(0), SettlementSpawnSlot(1)]
    );
    assert_eq!(wildlife_regions, 6);
}
