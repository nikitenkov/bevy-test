use crate::gameplay::settlement::{
    HouseholdResidenceUsage, PopulationGrowthStatus, PopulationGrowthStatusCollector,
    SettlementGrowthQueries, SettlementPopulationCounts,
};
use crate::prelude::*;

pub fn settlement_population_counts(
    world: &mut World,
    settlement: Entity,
) -> SettlementPopulationCounts {
    crate::gameplay::settlement::settlement_population_counts_in_world(world, settlement)
}

pub fn living_household_member_count(world: &mut World, household: Entity) -> u32 {
    let mut state = SystemState::<SettlementGrowthQueries>::new(world);
    let queries = state.get(world);
    queries.living_household_member_count(household)
}

pub fn citizen_household_residence(world: &World, citizen: Entity) -> Option<Entity> {
    let household = world.get::<BelongsToHousehold>(citizen)?.household();
    world
        .get::<HouseholdResidence>(household)
        .map(|residence| residence.residence())
}

pub fn household_residence_usage(
    world: &mut World,
    household: Entity,
) -> Option<HouseholdResidenceUsage> {
    let mut state = SystemState::<SettlementGrowthQueries>::new(world);
    let queries = state.get(world);
    queries.household_residence_usage(household)
}

pub fn derive_population_growth_status(
    world: &mut World,
    settlement: Entity,
    catalog: &ResourceCatalog,
) -> PopulationGrowthStatus {
    let mut state = SystemState::<PopulationGrowthStatusCollector>::new(world);
    let collector = state.get(world);
    collector.population_growth_status(settlement, catalog)
}
