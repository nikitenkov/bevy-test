use crate::gameplay::economy;
use crate::gameplay::world::runtime::spawn_resource_node;
use crate::gameplay::world::{
    BelongsToHerd, Carcass, CarcassDrop, FreshCarcassDanger, GridPosition, HarvestFacetSeed,
    NavigationGrid, Wildlife, WildlifeSpeciesId, WildlifeSpeciesRegistry, WorldMap,
    WorldSeasonState,
};
use crate::gameplay::{GameplaySimulationSet, ai};
use crate::prelude::*;

pub struct WildlifeLifecyclePlugin;

impl Plugin for WildlifeLifecyclePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_wildlife_death_recorded).add_systems(
            FixedUpdate,
            cleanup_inactive_herd_memberships_system.after(GameplaySimulationSet::Ai),
        );
    }
}

fn cleanup_inactive_herd_memberships_system(
    mut commands: Commands,
    members: Query<
        (Entity, Has<Wildlife>, Has<Carcass>, Option<&ai::LifeState>),
        With<BelongsToHerd>,
    >,
) {
    for (entity, wildlife, carcass, life_state) in &members {
        if !super::is_active_herd_member(wildlife, carcass, life_state) {
            commands.entity(entity).try_remove::<BelongsToHerd>();
        }
    }
}

fn carcass_facet_seed(drop: CarcassDrop, node_catalog: &economy::NodeCatalog) -> HarvestFacetSeed {
    let definition = drop.kind().definition(node_catalog);
    let carcass_role = node_catalog
        .resolve_role("carcass_source")
        .expect("carcass nodes should resolve the authored carcass role");
    debug_assert!(definition.has_role(carcass_role));
    let resource = definition
        .primary_fixed_resource()
        .expect("carcass nodes should expose a fixed primary resource");
    let carcass_facet = definition
        .facet_definition_for_resource(resource)
        .expect("carcass nodes should declare a harvest facet for their fixed resource");

    HarvestFacetSeed {
        stock: economy::ResourceNodeStock::new(resource, drop.yield_amount()),
        access: carcass_facet.access(),
        renewal: None,
        authored_renewal_profile: None,
        seasonal_profile: None,
        seasonal_state: None,
        annual_restock: None,
        harvest_work: carcass_facet.harvest_work(),
    }
}

fn spawn_carcass_entity(
    world: &mut World,
    carcass_drop: CarcassDrop,
    grid_position: GridPosition,
    name: Option<Name>,
    parent: Option<Entity>,
) -> Entity {
    let node_catalog = world.resource::<economy::NodeCatalog>().clone();
    let facet_seed = carcass_facet_seed(carcass_drop, &node_catalog);

    let season = world
        .get_resource::<WorldSeasonState>()
        .copied()
        .unwrap_or_default()
        .current();
    let carcass_entity = spawn_resource_node(
        world,
        grid_position,
        carcass_drop.kind(),
        std::slice::from_ref(&facet_seed),
        season,
        parent,
        None,
    );
    let mut carcass = world.entity_mut(carcass_entity);
    carcass.insert((Carcass, FreshCarcassDanger::default()));
    if let Some(name) = name {
        carcass.insert(name);
    }

    carcass_entity
}

fn on_wildlife_death_recorded(
    trigger: On<Add, ai::DeathRecord>,
    mut commands: Commands,
    wildlife: Query<&ai::DeathRecord, With<Wildlife>>,
) {
    let Ok(death_record) = wildlife.get(trigger.entity) else {
        return;
    };
    if death_record.reason != ai::death_reason_ids::DAMAGE {
        return;
    }

    let entity = trigger.entity;
    commands.queue(move |world: &mut World| {
        let _ = convert_wildlife_entity_to_carcass(world, entity);
    });
}

fn carcass_drop_for_wildlife_entity(world: &World, entity: Entity) -> Option<CarcassDrop> {
    if let Some(species) = world.get::<WildlifeSpeciesId>(entity).copied() {
        let maturity_stage = world.get::<LivingMaturityStage>(entity).copied();
        return world.get_resource::<WildlifeSpeciesRegistry>().map_or_else(
            || CarcassDrop::for_species_stage(species, maturity_stage),
            |registry| CarcassDrop::for_species_stage_in(registry, species, maturity_stage),
        );
    }

    world.get::<CarcassDrop>(entity).copied()
}

pub fn convert_wildlife_entity_to_carcass(world: &mut World, entity: Entity) -> Option<Entity> {
    world.get::<Wildlife>(entity)?;
    let death_record = world.get::<ai::DeathRecord>(entity).copied()?;
    if death_record.reason != ai::death_reason_ids::DAMAGE {
        return None;
    }
    let Some(carcass_drop) = carcass_drop_for_wildlife_entity(world, entity) else {
        world.entity_mut(entity).despawn();
        return None;
    };
    let name = world.get::<Name>(entity).cloned();
    let parent = world.get::<ChildOf>(entity).map(ChildOf::parent);

    let grid_position = {
        let current_grid = world.get::<GridPosition>(entity).copied();
        let physical = world.get::<ai::PhysicalPosition>(entity).copied();
        let map_cell = physical.and_then(|physical| {
            let mut query = world.query_filtered::<&NavigationGrid, With<WorldMap>>();
            let navigation = query.single(world).ok()?;
            navigation.world_to_cell(physical.0)
        });
        map_cell.or(current_grid)
    };

    let grid_position = grid_position?;

    world.entity_mut(entity).despawn();

    Some(spawn_carcass_entity(
        world,
        carcass_drop,
        grid_position,
        name,
        parent,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::catalog::vanilla_ids::node_kinds;
    use crate::gameplay::economy::{NodeCatalog, ResourceCatalog};
    use crate::gameplay::world::NavigationGrid;
    use crate::gameplay::world::runtime::HarvestFacet;
    use crate::gameplay::world::wildlife::FaunaPregnancy;

    fn test_node_catalog() -> NodeCatalog {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        NodeCatalog::load_from_assets(&resource_catalog).unwrap()
    }

    fn sorted_component_names(world: &World, entity: Entity) -> Vec<String> {
        let mut names: Vec<String> = world
            .entity(entity)
            .archetype()
            .components()
            .iter()
            .map(|id| world.components().get_info(*id).unwrap().name().to_string())
            .collect();
        names.sort();
        names
    }

    fn assert_carcass_strips_living_components(world: &World, entity: Entity) {
        let carcass = world.entity(entity);
        assert!(!carcass.contains::<Wildlife>());
        assert!(!carcass.contains::<LivingAgent>());
        assert!(!carcass.contains::<FaunaAgent>());
        assert!(!carcass.contains::<LifeState>());
        assert!(!carcass.contains::<LivingMaturityStage>());
        assert!(!carcass.contains::<LivingMaturationTimer>());
        assert!(!carcass.contains::<FaunaPregnancy>());
        assert!(!carcass.contains::<BelongsToHerd>());
    }

    fn test_wildlife_registry(asset: &str, node_catalog: &NodeCatalog) -> WildlifeSpeciesRegistry {
        let asset: super::super::WildlifeSpeciesCatalogAsset = ron::from_str(asset).unwrap();
        WildlifeSpeciesRegistry::from_asset(asset, node_catalog).unwrap()
    }

    #[test]
    fn carcass_spawning_paths_produce_identical_components() {
        let mut observer_app = App::new();
        observer_app.insert_resource(test_node_catalog());
        observer_app.add_observer(on_wildlife_death_recorded);

        // Required because the observer queries NavigationGrid, even if empty
        observer_app
            .world_mut()
            .spawn((NavigationGrid::new(UVec2::new(10, 10), 10), WorldMap));

        let observer_herd = observer_app
            .world_mut()
            .spawn(FaunaHerd::new(
                "deer:test_herd",
                WildlifeSpeciesId::from_authored_key("deer"),
                GridRect::new(0, 0, 4, 4),
                GridRect::new(0, 3, 4, 1),
                FaunaHerdCapacity::new(2, 4),
            ))
            .id();
        let observer_father = observer_app.world_mut().spawn_empty().id();

        let trigger_entity = observer_app
            .world_mut()
            .spawn((
                Name::new("Deer"),
                Wildlife,
                WildlifeSpeciesId::from_authored_key("deer"),
                GridPosition::new(1, 1),
                CarcassDrop::new(10, node_kinds::DEER_CARCASS),
                BelongsToHerd::new(observer_herd),
            ))
            .id();
        observer_app.world_mut().entity_mut(trigger_entity).insert((
            LivingMaturityStage::Adult,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(1)),
            FaunaPregnancy::new(
                WildlifeSpeciesId::from_authored_key("deer"),
                observer_herd,
                trigger_entity,
                observer_father,
                19,
                vec![LivingSex::Female],
            ),
        ));

        // Trigger observer path by inserting the component
        observer_app
            .world_mut()
            .entity_mut(trigger_entity)
            .insert(ai::DeathRecord {
                reason: ai::death_reason_ids::DAMAGE,
            });
        observer_app.update(); // Flush commands twice (one for trigger, one for command queue)
        observer_app.update();

        let mut seam_world = World::new();
        seam_world.insert_resource(test_node_catalog());
        let seam_herd = seam_world
            .spawn(FaunaHerd::new(
                "deer:test_herd",
                WildlifeSpeciesId::from_authored_key("deer"),
                GridRect::new(0, 0, 4, 4),
                GridRect::new(0, 3, 4, 1),
                FaunaHerdCapacity::new(2, 4),
            ))
            .id();
        let seam_father = seam_world.spawn_empty().id();
        let seam_entity = seam_world
            .spawn((
                Name::new("Deer"),
                Wildlife,
                WildlifeSpeciesId::from_authored_key("deer"),
                GridPosition::new(1, 1),
                CarcassDrop::new(10, node_kinds::DEER_CARCASS),
                BelongsToHerd::new(seam_herd),
                ai::DeathRecord {
                    reason: ai::death_reason_ids::DAMAGE,
                },
            ))
            .id();
        seam_world.entity_mut(seam_entity).insert((
            LivingMaturityStage::Adult,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(1)),
            FaunaPregnancy::new(
                WildlifeSpeciesId::from_authored_key("deer"),
                seam_herd,
                seam_entity,
                seam_father,
                19,
                vec![LivingSex::Female],
            ),
        ));

        // Trigger seam path
        let new_seam_entity =
            convert_wildlife_entity_to_carcass(&mut seam_world, seam_entity).unwrap();

        // Find the newly spawned carcass entity in observer app
        let mut query = observer_app
            .world_mut()
            .query_filtered::<Entity, With<Carcass>>();
        let new_observer_entity = query.single(observer_app.world()).unwrap();

        let observer_components = sorted_component_names(observer_app.world(), new_observer_entity);
        let seam_components = sorted_component_names(&seam_world, new_seam_entity);

        let observer_herd_members = observer_app
            .world()
            .get::<FaunaHerdMembers>(observer_herd)
            .map(FaunaHerdMembers::len)
            .unwrap_or_default();
        let seam_herd_members = seam_world
            .get::<FaunaHerdMembers>(seam_herd)
            .map(FaunaHerdMembers::len)
            .unwrap_or_default();

        assert_eq!(observer_herd_members, 0);
        assert_eq!(seam_herd_members, 0);
        assert!(
            observer_app
                .world()
                .get::<BelongsToHerd>(new_observer_entity)
                .is_none()
        );
        assert!(seam_world.get::<BelongsToHerd>(new_seam_entity).is_none());
        assert_carcass_strips_living_components(observer_app.world(), new_observer_entity);
        assert_carcass_strips_living_components(&seam_world, new_seam_entity);

        assert_eq!(
            observer_components.len(),
            seam_components.len(),
            "Component counts must match between observer and seam carcass paths"
        );
        assert_eq!(
            observer_components, seam_components,
            "Component types must match between observer and seam carcass paths"
        );

        // Also compare the facet entities
        let mut observer_facet_query = observer_app
            .world_mut()
            .query_filtered::<Entity, With<HarvestFacet>>();
        let observer_facet_entity = observer_facet_query.single(observer_app.world()).unwrap();
        let observer_facet_components =
            sorted_component_names(observer_app.world(), observer_facet_entity);

        let mut seam_facet_query = seam_world.query_filtered::<Entity, With<HarvestFacet>>();
        let seam_facet_entity = seam_facet_query.single(&seam_world).unwrap();
        let seam_facet_components = sorted_component_names(&seam_world, seam_facet_entity);

        assert_eq!(
            observer_facet_components.len(),
            seam_facet_components.len(),
            "Facet component counts must match"
        );
        assert_eq!(
            observer_facet_components, seam_facet_components,
            "Facet component types must match"
        );
    }

    #[test]
    fn non_huntable_juvenile_damage_does_not_spawn_adult_carcass_yield() {
        let mut world = World::new();
        world.insert_resource(test_node_catalog());
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let juvenile = world
            .spawn((
                Name::new("Juvenile deer"),
                Wildlife,
                deer,
                LivingMaturityStage::Juvenile,
                GridPosition::new(1, 1),
                CarcassDrop::for_species(deer).unwrap(),
                ai::DeathRecord {
                    reason: ai::death_reason_ids::DAMAGE,
                },
            ))
            .id();

        let carcass = convert_wildlife_entity_to_carcass(&mut world, juvenile);

        assert!(carcass.is_none());
        assert!(world.get_entity(juvenile).is_err());
        assert_eq!(
            world
                .query_filtered::<Entity, With<Carcass>>()
                .iter(&world)
                .count(),
            0
        );
    }

    #[test]
    fn authored_juvenile_hunt_policy_scales_carcass_yield() {
        let node_catalog = test_node_catalog();
        let registry = test_wildlife_registry(
            r#"
            WildlifeSpeciesCatalogAsset(
                species: [
                    WildlifeSpeciesAsset(
                        id: "stage_test_deer",
                        label: "Stage Test Deer",
                        visual_family: "wildlife:deer",
                        ecology: (
                            prey_role: Herbivore,
                            predator_diet: None,
                        ),
                        hunt: Some(WildlifeHuntAsset(
                            carcass_node: "deer_carcass",
                            yield_amount: 8,
                        )),
                        reproduction: Some(WildlifeReproductionAsset(
                            enabled: true,
                            gestation_duration: (hours: 120.0),
                            birth_cooldown: (hours: 240.0),
                            juvenile_maturation_duration: (hours: 720.0),
                            litter_size: WildlifeLitterSizeAsset(min: 1, max: 2),
                            sex_ratio: WildlifeSexRatioAsset(male_weight: 1, female_weight: 1),
                            juvenile_movement_multiplier: 0.75,
                            juvenile_scale_multiplier: 0.65,
                            stage_hunt_policy: WildlifeStageHuntPolicyAsset(
                                juvenile: WildlifeStageHuntAsset(
                                    huntable: true,
                                    yield_multiplier: 0.5,
                                ),
                                adult: WildlifeStageHuntAsset(
                                    huntable: true,
                                    yield_multiplier: 1.0,
                                ),
                            ),
                            capacity_hints: WildlifeCarryingCapacityAsset(
                                target_population: 8,
                                max_population: 12,
                            ),
                        )),
                    ),
                ],
            )
            "#,
            &node_catalog,
        );
        let species = registry.resolve("stage_test_deer").unwrap();
        let mut world = World::new();
        world.insert_resource(node_catalog);
        world.insert_resource(registry);
        let juvenile = world
            .spawn((
                Name::new("Huntable juvenile"),
                Wildlife,
                species,
                LivingMaturityStage::Juvenile,
                GridPosition::new(1, 1),
                ai::DeathRecord {
                    reason: ai::death_reason_ids::DAMAGE,
                },
            ))
            .id();

        let carcass = convert_wildlife_entity_to_carcass(&mut world, juvenile)
            .expect("authored juvenile policy should create a carcass");

        assert_eq!(
            world.entity(carcass).get::<ResourceNodeKind>(),
            Some(&node_kinds::DEER_CARCASS)
        );
        let stock = *world
            .query_filtered::<&ResourceNodeStock, With<HarvestFacet>>()
            .single(&world)
            .unwrap();
        assert_eq!(stock, ResourceNodeStock::new(test_id("raw_meat"), 4));
        assert_carcass_strips_living_components(&world, carcass);
    }
}
