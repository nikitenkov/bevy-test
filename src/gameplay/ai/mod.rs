use bevy::app::PostStartup;
use strum::IntoEnumIterator;

use crate::gameplay::testing::performance::{PerfTimingScope, PerformanceCollector};

mod activity_primitives;
mod core_types;
mod execution;
mod field_work_sessions;
mod intention_types;
mod intentions;
mod lifecycle;
mod navigation;
mod navigation_types;
mod needs_types;
mod planning;
mod prelude;
pub mod queries;
mod recovery;
mod reservations;
mod rest_rhythm;
mod session_caps;
#[cfg(test)]
mod testing;

pub use self::core_types::*;
pub use self::intention_types::*;
#[cfg(test)]
pub use self::intentions::{
    OpenJobIdleFallbackDiagnostics, SettlementOpenJobStageDiagnostics,
    collect_open_job_stage_diagnostics,
};
pub use self::navigation_types::*;
pub use self::needs_types::*;
pub use self::rest_rhythm::*;
pub use self::session_caps::*;
pub use crate::gameplay::catalog::vanilla_ids::reservation_purposes;
#[cfg(test)]
use navigation::advance_navigation_route;
pub use planning::{
    ActivityPlanDispatchOutcome, ActivityPlanFailureOutcome, ActivityPlanInsertOutcome,
    DeferredActivityPlan, DeferredPlanMutation, queue_activity_plan_dispatch,
};
pub use queries::{citizen_anchor, job_distance_cost, reserved_as_hunt_target};
pub use reservations::{
    AiPlanningRuntimeContext, AiReservationRuntimePlugin, DeliveryRequestPublicStoragePolicy,
    DeliveryRequestReason, DeliveryRequestSink, DeliveryRequestSinkPolicy, DeliveryTargetRequest,
    INVENTORY_SOURCE_RESERVATION_PURPOSES, PendingReservationBatch, ReservationRequest,
    ReservationValidationRuleRegistry, ResolvedDeliveryTarget,
    WorkerReservationReleaseRuntimeRequest, materialize_pending_batch_with_context,
    process_worker_reservation_release_runtime_requests, release_reservations,
};

use self::lifecycle::{
    advance_living_agent_needs, age_fresh_carcass_danger_markers,
    apply_critical_need_health_pressure, initialize_living_agent_positions,
    refresh_fauna_danger_memory, validate_living_agent_profile_identities,
};
// Re-export activity primitives from their dedicated module.
pub use self::activity_primitives::need_ids;
pub use self::activity_primitives::{
    ActivityFailureReason, ActivityPrimitive, ApplyConstructionWork, ApplyFieldWork,
    ApplyForestryWork, ConstructionWork, ConsumeCarriedResource, ConsumeCarriedResourceWork,
    DepositToConstruction, DepositToPublicStorage, DepositToWorkstationInput, Drink, EnterBuilding,
    ExecuteActivity, ExitBuilding, FieldWorkActivity, FieldWorkOutput, FieldWorkSeed, Forage,
    ForestryWork, HarvestFromNode, HarvestWork, HuntTarget, HuntWork, InstantActivity,
    MovementFailureReason, MovementPrimitive, NeedId, PerformPortableRecipeWork, PerformRecipeWork,
    PickUpFromInventory, PickUpFromWorkstationOutput, RestWork, StartUnattendedRecipeProcess,
    TimedActivity, UnloadUnattendedRecipeOutput,
};
use crate::gameplay::ai::queries::{
    CitizenNeedBehaviorRegistry, FaunaNeedBehaviorRegistry, JobBehaviorRegistry, JobBehaviorSpec,
    NeedBehaviorSpec,
};
use crate::gameplay::{
    GameplayFrameSet, GameplaySimulationSet, construction, crafting, economy, jobs, settlement,
    world,
};
use crate::prelude::*;

const AI_RECOVERY_METRIC_GROUP: &str = "AiRecovery";
const AI_INTENTIONS_METRIC_GROUP: &str = "AiIntentions";
const AI_PLANNING_CLEANUP_METRIC_GROUP: &str = "AiPlanningCleanup";
const AI_PLANNING_METRIC_GROUP: &str = "AiPlanning";
const AI_RESERVATIONS_METRIC_GROUP: &str = "AiReservations";
const AI_EXECUTION_METRIC_GROUP: &str = "AiExecution";

fn record_ai_perf_counter(
    perf_collector: Option<&PerformanceCollector>,
    group: &str,
    counter: &str,
    amount: u64,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(group, counter, amount);
    }
}

fn increment_ai_perf_counter(
    perf_collector: Option<&PerformanceCollector>,
    group: &str,
    counter: &str,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.increment_counter(group, counter);
    }
}

fn ai_perf_scope(
    perf_collector: Option<&PerformanceCollector>,
    group: &str,
    name: &str,
) -> PerfTimingScope {
    PerfTimingScope::start_with_collector(perf_collector, group, name)
}

pub trait JobBehaviorAppExt {
    fn register_job_behavior(&mut self, kind: jobs::JobKind, spec: JobBehaviorSpec) -> &mut Self;
    fn register_job_behavior_with_key(
        &mut self,
        kind: jobs::JobKind,
        behavior_key: jobs::JobBehaviorKey,
        spec: JobBehaviorSpec,
    ) -> &mut Self;
    fn register_job_behavior_key(
        &mut self,
        behavior_key: jobs::JobBehaviorKey,
        spec: JobBehaviorSpec,
    ) -> &mut Self;
}

pub trait CitizenNeedBehaviorAppExt {
    fn register_citizen_need_behavior(&mut self, need: NeedId, spec: NeedBehaviorSpec)
    -> &mut Self;
}

pub trait FaunaNeedBehaviorAppExt {
    fn register_fauna_need_behavior(&mut self, need: NeedId, spec: NeedBehaviorSpec) -> &mut Self;
}

impl JobBehaviorAppExt for App {
    fn register_job_behavior(&mut self, kind: jobs::JobKind, spec: JobBehaviorSpec) -> &mut Self {
        self.register_job_behavior_with_key(kind, kind.behavior_key(), spec)
    }

    fn register_job_behavior_with_key(
        &mut self,
        kind: jobs::JobKind,
        behavior_key: jobs::JobBehaviorKey,
        spec: JobBehaviorSpec,
    ) -> &mut Self {
        self.world_mut()
            .resource_mut::<JobBehaviorRegistry>()
            .register_kind_behavior(kind, behavior_key, spec);
        self
    }

    fn register_job_behavior_key(
        &mut self,
        behavior_key: jobs::JobBehaviorKey,
        spec: JobBehaviorSpec,
    ) -> &mut Self {
        self.world_mut()
            .resource_mut::<JobBehaviorRegistry>()
            .register_key_behavior(behavior_key, spec);
        self
    }
}

impl CitizenNeedBehaviorAppExt for App {
    fn register_citizen_need_behavior(
        &mut self,
        need: NeedId,
        spec: NeedBehaviorSpec,
    ) -> &mut Self {
        self.world_mut()
            .resource_mut::<CitizenNeedBehaviorRegistry>()
            .behaviors
            .insert(need, spec);
        self
    }
}

impl FaunaNeedBehaviorAppExt for App {
    fn register_fauna_need_behavior(&mut self, need: NeedId, spec: NeedBehaviorSpec) -> &mut Self {
        self.world_mut()
            .resource_mut::<FaunaNeedBehaviorRegistry>()
            .behaviors
            .insert(need, spec);
        self
    }
}

fn setup_need_profiles(
    mut catalog: ResMut<NeedCatalog>,
    mut profiles: ResMut<NeedProfiles>,
    mut policies: ResMut<NeedControlPolicies>,
    wildlife_registry: Res<world::WildlifeSpeciesRegistry>,
) {
    catalog.register_defaults();
    register_default_need_profiles(&mut profiles, &wildlife_registry);
    register_default_need_control_policies(&mut policies, &wildlife_registry);
}

fn validate_reservation_purpose_rules(
    purpose_registry: Option<Res<economy::ReservationPurposeRegistry>>,
    rule_registry: Res<ReservationValidationRuleRegistry>,
) {
    let Some(purpose_registry) = purpose_registry else {
        return;
    };
    for descriptor in purpose_registry.all() {
        if !rule_registry.contains(descriptor.validation_rule) {
            panic!(
                "reservation purpose `{}` references unknown validation rule {}",
                descriptor.key, descriptor.validation_rule,
            );
        }
    }
}

fn validate_ai_behavior_registries(
    need_catalog: Res<NeedCatalog>,
    profiles: Res<NeedProfiles>,
    policies: Res<NeedControlPolicies>,
    job_behaviors: Res<JobBehaviorRegistry>,
    citizen_need_behaviors: Res<CitizenNeedBehaviorRegistry>,
    fauna_need_behaviors: Res<FaunaNeedBehaviorRegistry>,
) {
    let mut violations = Vec::new();

    for kind in jobs::JobKind::iter() {
        if job_behaviors.behavior_for_kind(kind).is_none() {
            violations.push(format!(
                "job kind {:?} is missing AI behavior registration for key {:?}",
                kind,
                job_behaviors.key_for_kind(kind),
            ));
        }
    }

    for (identity, profile) in &profiles.0 {
        let policy = policies.get(*identity);
        for (need, _) in profile.iter() {
            if policy.rule_for(need) != NeedControlRule::SatisfyWhenCritical {
                continue;
            }

            let behavior_present = if *identity == species_ids::CITIZEN {
                citizen_need_behaviors.behaviors.contains_key(&need)
            } else {
                fauna_need_behaviors.behaviors.contains_key(&need)
            };
            if behavior_present {
                continue;
            }

            let owner = if *identity == species_ids::CITIZEN {
                "citizen".to_string()
            } else {
                format!("fauna profile {:#x}", identity.raw())
            };
            violations.push(format!(
                "{} AI need behavior is missing for `{}`",
                owner,
                need_catalog.display_key(need),
            ));
        }
    }

    if !violations.is_empty() {
        panic!("AI behavior validation failed:\n{}", violations.join("\n"));
    }
}

fn sync_wildlife_ai_profile_identities(
    mut commands: Commands,
    wildlife: Query<
        (
            Entity,
            &world::WildlifeSpeciesId,
            Option<&AiProfileIdentity>,
        ),
        With<world::Wildlife>,
    >,
) {
    for (entity, species, current_identity) in &wildlife {
        let expected_identity = AiProfileIdentity::from_wildlife_species(*species);
        if current_identity.is_none_or(|identity| *identity != expected_identity) {
            commands.entity(entity).insert(expected_identity);
        }
    }
}

pub struct AiPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiFixedSet {
    Decide,
    Plan,
    Move,
    Recover,
}

impl Plugin for AiPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<ReservationValidationRuleRegistry>()
        {
            app.world_mut()
                .insert_resource(ReservationValidationRuleRegistry::vanilla());
        }

        app.add_message::<MovementPrimitiveCompleted>()
            .add_message::<PlanAbandonment>()
            .add_observer(on_activity_step_completed)
            .add_observer(recovery::on_replace_current_intention)
            .init_resource::<AiMovementConfig>()
            .init_resource::<NeedCatalog>()
            .init_resource::<NeedProfiles>()
            .init_resource::<NeedControlPolicies>()
            .init_resource::<DailyRestRhythmPolicy>()
            .init_resource::<WorkSessionCapPolicy>()
            .init_resource::<ShelterSleepOccupancy>()
            .init_resource::<ShelterSleepSlotClaims>()
            .init_resource::<ShelterRestSpotClaims>()
            .init_resource::<PendingJobClaims>()
            .init_resource::<intentions::OrderedCitizenIntentionBatch>()
            .init_resource::<intentions::DirtyCitizenDecisionInputs>()
            .init_resource::<intentions::DirtyOpenJobCandidateSettlements>()
            .init_resource::<intentions::SettlementOpenJobCandidateIndex>()
            .init_resource::<JobBehaviorRegistry>()
            .init_resource::<CitizenNeedBehaviorRegistry>()
            .init_resource::<FaunaNeedBehaviorRegistry>();

        app.add_systems(
            Startup,
            (
                setup_need_profiles,
                validate_reservation_purpose_rules,
                validate_ai_behavior_registries,
            )
                .chain(),
        );
        app.add_systems(
            PostStartup,
            (
                sync_wildlife_ai_profile_identities,
                ApplyDeferred,
                validate_living_agent_profile_identities,
            )
                .chain(),
        );

        planning::register_job_behaviors(app);
        planning::register_citizen_need_behaviors(app);
        planning::register_fauna_need_behaviors(app);

        app.configure_sets(
            FixedUpdate,
            (
                AiFixedSet::Decide,
                AiFixedSet::Plan,
                AiFixedSet::Move,
                AiFixedSet::Recover,
            )
                .chain()
                .in_set(GameplaySimulationSet::Ai),
        )
        .add_systems(
            Update,
            initialize_living_agent_positions.in_set(GameplayFrameSet::SettlementProjection),
        )
        .add_systems(
            FixedUpdate,
            (
                (
                    (
                        sync_wildlife_ai_profile_identities,
                        ApplyDeferred,
                        validate_living_agent_profile_identities,
                        advance_living_agent_needs,
                        apply_critical_need_health_pressure,
                        recovery::mark_dead_living_agents,
                        age_fresh_carcass_danger_markers,
                        refresh_fauna_danger_memory,
                        planning::cleanup_invalid_reservations,
                        ApplyDeferred,
                        reservations::process_worker_reservation_release_runtime_requests,
                        ApplyDeferred,
                        planning::clear_invalid_activity_plans,
                    )
                        .chain(),
                    (
                        recovery::recover_jobs_from_unavailable_workers,
                        recovery::reopen_suspended_jobs_without_claimants,
                        intentions::clear_pending_job_claims,
                        intentions::refresh_dirty_citizen_decision_inputs,
                        intentions::refresh_open_job_candidate_index,
                        intentions::update_fauna_intentions,
                        intentions::begin_citizen_intention_pipeline,
                        intentions::evaluate_citizen_recovery_intentions,
                        intentions::evaluate_citizen_need_intentions,
                        intentions::evaluate_citizen_claimed_job_intentions,
                        intentions::evaluate_citizen_open_job_intentions,
                    )
                        .chain(),
                )
                    .chain()
                    .in_set(AiFixedSet::Decide),
                (
                    ApplyDeferred,
                    planning::release_stale_worker_reservations,
                    reservations::process_worker_reservation_release_runtime_requests,
                    ApplyDeferred,
                    execution::cleanup_stale_sleep_slot_claims,
                    execution::claim_sleep_slots_for_rest_plans,
                    execution::sync_sleep_slot_claims,
                    execution::sync_rest_spot_claims,
                    planning::mark_citizens_requiring_plan_refresh,
                    planning::plan_fauna_activity_plans,
                    planning::plan_citizen_activity_plans,
                    execution::start_activity_movements,
                    execution::sync_active_sleepers,
                    execution::start_timed_activity_primitives,
                    execution::advance_timed_activity_primitives,
                    ApplyDeferred,
                    execution::execute_instant_activity_primitives,
                    ApplyDeferred,
                    planning::cleanup_invalid_reservations,
                )
                    .chain()
                    .in_set(AiFixedSet::Plan),
                (
                    navigation::plan_navigation_actions,
                    navigation::advance_living_agent_routes,
                )
                    .chain()
                    .in_set(AiFixedSet::Move),
                (
                    navigation::finalize_navigation_actions,
                    execution::consume_navigation_activity_results,
                    recovery::consume_plan_abandonment_results,
                    recovery::interrupt_sleeping_citizens_on_damage,
                    ApplyDeferred,
                    recovery::resolve_pending_building_egress,
                    navigation::settle_stationary_living_agent_positions,
                    recovery::recover_agents_in_invalid_buildings,
                    ApplyDeferred,
                    execution::cleanup_stale_sleep_slot_claims,
                    execution::sync_sleep_slot_claims,
                    execution::sync_rest_spot_claims,
                    execution::sync_active_sleepers,
                    ApplyDeferred,
                )
                    .chain()
                    .in_set(AiFixedSet::Recover),
            ),
        );
        app.add_plugins(reservations::AiReservationRuntimePlugin);
        execution::instant::register_instant_observers(app);
    }
}

pub fn finish_activity_execution(
    commands: &mut Commands,
    abandonment: &mut MessageWriter<PlanAbandonment>,
    agent: Entity,
    result: Result<(), ActivityFailureReason>,
) {
    finish_activity_execution_with_completed_job(commands, abandonment, agent, result, None);
}

pub fn finish_activity_execution_with_completed_job(
    commands: &mut Commands,
    abandonment: &mut MessageWriter<PlanAbandonment>,
    agent: Entity,
    result: Result<(), ActivityFailureReason>,
    completed_job: Option<Entity>,
) {
    match result {
        Ok(()) => commands.trigger(ActivityStepCompleted {
            entity: agent,
            completed_job,
        }),
        Err(reason) => {
            abandonment.write(PlanAbandonment {
                agent,
                reason,
                lifecycle: jobs::JobLifecycle::Blocked,
            });
        }
    }
}

fn on_activity_step_completed(
    event: On<ActivityStepCompleted>,
    mut commands: Commands,
    mut plans: Query<&mut CurrentActivityPlan, With<LivingAgent>>,
    job_lifecycles: Query<&jobs::JobLifecycle, With<settlement::SettlementJob>>,
    claimed_jobs: Query<&jobs::ClaimedByWorker, With<settlement::SettlementJob>>,
) {
    let agent = event.entity;
    let Ok(mut plan) = plans.get_mut(agent) else {
        return;
    };

    if matches!(plan.current(), Some(&ActivityPrimitive::Movement(_))) {
        return;
    }

    recovery::advance_plan_or_finish(
        &mut commands,
        agent,
        &mut plan,
        event.completed_job,
        &job_lifecycles,
        &claimed_jobs,
    );
}

#[cfg(test)]
mod tests;
