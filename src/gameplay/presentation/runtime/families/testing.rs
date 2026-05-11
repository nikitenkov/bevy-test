use super::actors::{
    CitizenEntityQueries, WildlifeEntityQueries, citizen_visual_spec, wildlife_visual_spec,
};
use super::stashes::{StarterStashEntityQueries, starter_stash_visual_spec};
use super::structures::{
    BuildingEntityQueries, ConstructionSiteEntityQueries, building_visual_spec,
    construction_site_visual_spec,
};
use crate::gameplay::presentation::placeholder::{
    PlaceholderAssets, PlaceholderVisualSpec, configs::PlaceholderConfigs,
};
use crate::gameplay::world::WildlifeSpeciesRegistry;
use crate::prelude::*;

pub fn citizen_visual_spec_from_world(
    world: &mut World,
    entity: Entity,
) -> Option<PlaceholderVisualSpec> {
    let mut system_state = SystemState::<CitizenEntityQueries>::new(world);
    let queries = system_state.get(world);
    let assets = world.resource::<PlaceholderAssets>().clone();
    let configs = world.resource::<PlaceholderConfigs>().clone();
    citizen_visual_spec(&queries, entity, &assets, &configs)
}

pub fn wildlife_visual_spec_from_world(
    world: &mut World,
    entity: Entity,
) -> Option<PlaceholderVisualSpec> {
    let mut system_state = SystemState::<WildlifeEntityQueries>::new(world);
    let queries = system_state.get(world);
    let assets = world.resource::<PlaceholderAssets>().clone();
    let configs = world.resource::<PlaceholderConfigs>().clone();
    let wildlife_registry = world.resource::<WildlifeSpeciesRegistry>().clone();
    wildlife_visual_spec(&queries, entity, &wildlife_registry, &assets, &configs)
}

pub fn building_visual_spec_from_world(
    world: &mut World,
    entity: Entity,
) -> Option<PlaceholderVisualSpec> {
    let mut system_state = SystemState::<BuildingEntityQueries>::new(world);
    let queries = system_state.get(world);
    let assets = world.resource::<PlaceholderAssets>().clone();
    let configs = world.resource::<PlaceholderConfigs>().clone();
    building_visual_spec(&queries, entity, &assets, &configs)
}

pub fn construction_site_visual_spec_from_world(
    world: &mut World,
    entity: Entity,
) -> Option<PlaceholderVisualSpec> {
    let mut system_state = SystemState::<ConstructionSiteEntityQueries>::new(world);
    let queries = system_state.get(world);
    let assets = world.resource::<PlaceholderAssets>().clone();
    let configs = world.resource::<PlaceholderConfigs>().clone();
    construction_site_visual_spec(&queries, &[], entity, &assets, &configs)
}

pub fn starter_stash_visual_spec_from_world(
    world: &mut World,
    entity: Entity,
) -> Option<PlaceholderVisualSpec> {
    let mut system_state = SystemState::<StarterStashEntityQueries>::new(world);
    let queries = system_state.get(world);
    let assets = world.resource::<PlaceholderAssets>().clone();
    starter_stash_visual_spec(&queries, entity, &assets)
}
