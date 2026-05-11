use crate::gameplay::catalog::{
    EconomyPolicy, ResourceTaxonomyQueryService, load_resource_taxonomy_query_service_from_assets,
};
use crate::gameplay::construction::{BuildingPromoted, ConstructionSitePlaced};
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::world::GameTimeDuration;
use crate::gameplay::world::bootstrap::ScenarioProgressionSet;
use crate::prelude::*;

mod bundles;

mod citizens;

mod domain;

mod growth;

mod macros;

mod names;

mod resources;

pub mod testing;

pub use self::bundles::*;
pub use self::citizens::{
    BelongsToHousehold, ChildMaturation, Citizen, CitizenCapabilities, CitizenFamily,
    CitizenLifeStage, CitizenSex, Household, HouseholdCouple, HouseholdGrowthState,
    HouseholdMembers, HouseholdResidence, IndependenceRetryTimer, IndependenceTimer,
    PartnerSeekingTimer, ResidentHouseholds, SettlementJob, StarterStash,
};
pub(crate) use self::domain::{
    dissolve_household_couple, establish_household_couple, establish_independent_household,
    spawn_household_child,
};
pub use self::growth::{
    HouseholdGrowthEvaluationContext, HouseholdResidenceUsage, PopulationGrowthBlocker,
    PopulationGrowthStatus, PopulationGrowthStatusCollector, SettlementGrowthQueries,
    SettlementGrowthRuntimeRequest, SettlementGrowthRuntimeRequestSet, SettlementPopulationCounts,
    process_settlement_growth_runtime_requests, settlement_population_counts_in_world,
    sync_household_bed_assignments,
};
use self::growth::{
    advance_child_maturation, advance_household_growth, advance_independence,
    advance_partner_seeking, handle_partner_death, process_household_fission,
    process_partner_formation, start_independence_retry_timers, start_independence_timers,
    start_partner_seeking,
};
pub(crate) use self::macros::impl_entity_collection;
pub use self::names::deterministic_citizen_name;
pub use self::resources::*;
pub use crate::gameplay::construction::prelude::{Building, BuildingPlaceholder, ConstructionSite};
pub use crate::gameplay::economy::{
    ResourceId, ResourceSummary, SettlementSpoilageLossCategoryId, SettlementSpoilageLossTracker,
    SettlementStorageSummary,
};

pub struct SettlementPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettlementLifecycleSet {
    CoupleMaintenance,
    Births,
    Maturation,
    IndependenceRetry,
    IndependenceStart,
    IndependenceAdvance,
    HouseholdFission,
    PartnerSeekingStart,
    PartnerSeekingAdvance,
    PartnerFormation,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettlementDirtyFlagSet {
    PlanningInputs,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SettlementIntegrationSet {
    ConstructionQueue,
}

impl Plugin for SettlementPlugin {
    fn build(&self, app: &mut App) {
        ensure_growth_catalog_resources(app);
        app.add_message::<SettlementGrowthRuntimeRequest>()
            .add_message::<ConstructionSitePlaced>()
            .add_message::<BuildingPromoted>()
            .init_resource::<SettlementSimulationDirtyFlags>()
            .init_resource::<JobsPlanningInputDirtySettlements>()
            .init_resource::<PendingJobsPlanningInputDirtySettlements>()
            .configure_sets(
                FixedUpdate,
                (
                    SettlementLifecycleSet::CoupleMaintenance,
                    SettlementGrowthRuntimeRequestSet::AfterCoupleMaintenance,
                    SettlementLifecycleSet::Births,
                    SettlementGrowthRuntimeRequestSet::AfterBirths,
                    SettlementLifecycleSet::Maturation,
                    SettlementGrowthRuntimeRequestSet::AfterMaturation,
                    SettlementLifecycleSet::IndependenceRetry,
                    SettlementLifecycleSet::IndependenceStart,
                    SettlementLifecycleSet::IndependenceAdvance,
                    SettlementLifecycleSet::HouseholdFission,
                    SettlementGrowthRuntimeRequestSet::AfterHouseholdFission,
                    SettlementLifecycleSet::PartnerSeekingStart,
                    SettlementLifecycleSet::PartnerSeekingAdvance,
                    SettlementLifecycleSet::PartnerFormation,
                    SettlementGrowthRuntimeRequestSet::AfterPartnerFormation,
                )
                    .chain()
                    .in_set(GameplaySimulationSet::Settlement),
            )
            .configure_sets(
                FixedUpdate,
                SettlementDirtyFlagSet::PlanningInputs
                    .after(SettlementIntegrationSet::ConstructionQueue)
                    .after(GameplaySimulationSet::Ai),
            )
            .configure_sets(
                FixedUpdate,
                SettlementIntegrationSet::ConstructionQueue
                    .after(ScenarioProgressionSet::Runtime)
                    .in_set(GameplaySimulationSet::Settlement),
            )
            .add_systems(
                FixedUpdate,
                handle_partner_death.in_set(SettlementLifecycleSet::CoupleMaintenance),
            )
            .add_systems(
                FixedUpdate,
                advance_household_growth.in_set(SettlementLifecycleSet::Births),
            )
            .add_systems(
                FixedUpdate,
                advance_child_maturation.in_set(SettlementLifecycleSet::Maturation),
            )
            .add_systems(
                FixedUpdate,
                start_independence_retry_timers.in_set(SettlementLifecycleSet::IndependenceRetry),
            )
            .add_systems(
                FixedUpdate,
                start_independence_timers.in_set(SettlementLifecycleSet::IndependenceStart),
            )
            .add_systems(
                FixedUpdate,
                advance_independence.in_set(SettlementLifecycleSet::IndependenceAdvance),
            )
            .add_systems(
                FixedUpdate,
                process_household_fission.in_set(SettlementLifecycleSet::HouseholdFission),
            )
            .add_systems(
                FixedUpdate,
                start_partner_seeking.in_set(SettlementLifecycleSet::PartnerSeekingStart),
            )
            .add_systems(
                FixedUpdate,
                advance_partner_seeking.in_set(SettlementLifecycleSet::PartnerSeekingAdvance),
            )
            .add_systems(
                FixedUpdate,
                process_partner_formation.in_set(SettlementLifecycleSet::PartnerFormation),
            )
            .add_systems(
                FixedUpdate,
                (process_settlement_growth_runtime_requests, ApplyDeferred)
                    .chain()
                    .in_set(SettlementGrowthRuntimeRequestSet::AfterCoupleMaintenance),
            )
            .add_systems(
                FixedUpdate,
                (process_settlement_growth_runtime_requests, ApplyDeferred)
                    .chain()
                    .in_set(SettlementGrowthRuntimeRequestSet::AfterBirths),
            )
            .add_systems(
                FixedUpdate,
                (process_settlement_growth_runtime_requests, ApplyDeferred)
                    .chain()
                    .in_set(SettlementGrowthRuntimeRequestSet::AfterMaturation),
            )
            .add_systems(
                FixedUpdate,
                (process_settlement_growth_runtime_requests, ApplyDeferred)
                    .chain()
                    .in_set(SettlementGrowthRuntimeRequestSet::AfterHouseholdFission),
            )
            .add_systems(
                FixedUpdate,
                (process_settlement_growth_runtime_requests, ApplyDeferred)
                    .chain()
                    .in_set(SettlementGrowthRuntimeRequestSet::AfterPartnerFormation),
            )
            .add_systems(
                FixedUpdate,
                sync_household_bed_assignments
                    .after(SettlementGrowthRuntimeRequestSet::AfterPartnerFormation)
                    .in_set(GameplaySimulationSet::Settlement),
            )
            .add_observer(resources::on_citizen_removed_mark_jobs_planning_inputs_dirty)
            .add_observer(resources::on_construction_site_removed_mark_jobs_planning_inputs_dirty)
            .add_observer(
                resources::on_workstation_capacity_removed_mark_jobs_planning_inputs_dirty,
            )
            .add_observer(resources::on_cultivated_field_removed_mark_jobs_planning_inputs_dirty)
            .add_observer(
                resources::on_public_storage_capacity_removed_mark_jobs_planning_inputs_dirty,
            )
            .add_systems(
                FixedUpdate,
                (
                    resources::queue_placed_construction_sites,
                    resources::remove_promoted_sites_from_build_queues,
                )
                    .chain()
                    .in_set(SettlementIntegrationSet::ConstructionQueue),
            )
            .add_systems(
                FixedUpdate,
                resources::mark_dirty_jobs_planning_inputs_from_simulation_changes
                    .in_set(SettlementDirtyFlagSet::PlanningInputs),
            );
    }
}

fn ensure_growth_catalog_resources(app: &mut App) {
    let world = app.world_mut();
    if !world.contains_resource::<ResourceCatalog>() {
        let resource_catalog = ResourceCatalog::load_from_assets()
            .unwrap_or_else(|error| panic!("failed to load settlement resource catalog: {error}"));
        world.insert_resource(resource_catalog);
    }

    if world.contains_resource::<ResourceTaxonomyQueryService>() {
        return;
    }

    if let Some(policy) = world.get_resource::<EconomyPolicy>() {
        world.insert_resource(ResourceTaxonomyQueryService::from_policy(policy));
        return;
    }

    let query_service =
        load_resource_taxonomy_query_service_from_assets().unwrap_or_else(|error| {
            panic!("failed to load settlement resource taxonomy queries: {error}")
        });
    world.insert_resource(query_service);
}

pub const DEFAULT_BIRTH_INTERVAL: GameTimeDuration = GameTimeDuration::from_hours(720);
pub const DEFAULT_CHILD_MATURATION_DURATION: GameTimeDuration = GameTimeDuration::from_hours(1080);
pub const DEFAULT_INDEPENDENCE_DELAY: GameTimeDuration = GameTimeDuration::from_hours(168);
pub const DEFAULT_INDEPENDENCE_RETRY_DELAY: GameTimeDuration = GameTimeDuration::from_hours(4);
pub const DEFAULT_PARTNER_SEEKING_DELAY: GameTimeDuration = GameTimeDuration::from_hours(240);

#[cfg(test)]
mod tests;
