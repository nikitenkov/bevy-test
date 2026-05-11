use super::*;
use crate::gameplay::read_model::testing::with_entity_naming_queries;

#[test]
fn naming_prefers_shared_labels_before_fallback_entity_ids() {
    let mut world = World::new();
    let named = world.spawn(Name::new("Build Hut")).id();
    let stash = world.spawn(StarterStash).id();
    let public_storage = world.spawn(StorageAccess::Public).id();
    let node = world.spawn(node_kinds::BERRY_BUSH).id();
    let unnamed = world.spawn_empty().id();

    with_entity_naming_queries(&mut world, |queries| {
        assert_eq!(queries.entity_name(named), "Build Hut");
        assert_eq!(queries.entity_name(stash), "Starter Stash");
        assert_eq!(queries.entity_name(public_storage), "Public Storage");
        assert_eq!(queries.entity_name(node), "Berry Bush");
        assert_eq!(
            queries.entity_name(unnamed),
            format!("Entity {}", unnamed.index())
        );
    });
}

#[test]
fn naming_uses_harvest_facet_owner_name_when_present() {
    let mut world = World::new();
    let owner = world.spawn(Name::new("Oak Tree")).id();
    let facet = world.spawn((HarvestFacet, HarvestFacetOf(owner))).id();

    with_entity_naming_queries(&mut world, |queries| {
        assert_eq!(queries.entity_name(facet), "Oak Tree");
    });
}

#[test]
fn naming_formats_fauna_as_species_and_sex_without_individual_names() {
    let mut world = World::new();
    world.init_resource::<WildlifeSpeciesRegistry>();
    let species = WildlifeSpeciesId::from_authored_key("deer");
    let male = world.spawn((species, LivingSex::Male)).id();
    let female = world.spawn((species, LivingSex::Female)).id();
    let sexless = world.spawn(species).id();

    with_entity_naming_queries(&mut world, |queries| {
        assert_eq!(queries.entity_name(male), "Deer (Male)");
        assert_eq!(queries.entity_name(female), "Deer (Female)");
        assert_eq!(queries.entity_name(sexless), "Deer (Male)");
    });
}
