use super::super::prelude::*;
use super::super::queries::{FieldQueries, JobBehaviorQueries};
use super::{
    CitizenCtx, DirtyCitizenDecisionInputs, DirtyOpenJobCandidateSettlements, JobClaimStateQuery,
    JobCtx, JobDecisionQuery,
};
use crate::gameplay::crafting::RecipeCatalog;
use crate::gameplay::economy::{mark_worker_carry_recovery_cmd, mark_worker_carrying};
use crate::prelude::FieldWorkStep;

pub struct RecoveryIntentionContext<'a, 'w, 's> {
    pub jobs: &'a JobDecisionQuery<'w, 's>,
    pub recipe_catalog: Option<&'a RecipeCatalog>,
    pub pending_claims: &'a mut PendingJobClaims,
    pub behavior_queries: &'a JobBehaviorQueries<'w, 's>,
    pub field_queries: &'a FieldQueries<'w, 's>,
}

pub struct CitizenDecisionDirtyState<'a> {
    pub inputs: &'a DirtyCitizenDecisionInputs,
    pub open_job_settlements: &'a DirtyOpenJobCandidateSettlements,
}

pub fn citizen_requires_decision(
    citizen: Entity,
    life_state: LifeState,
    current_intention: CurrentIntention,
    settlement: Entity,
    has_current_plan: bool,
    plan_refresh_state: Option<&PlanRefreshState>,
    dirty_state: CitizenDecisionDirtyState<'_>,
) -> bool {
    if life_state != LifeState::Alive {
        return true;
    }
    if dirty_state.inputs.contains(citizen) {
        return true;
    }
    if has_current_plan {
        return false;
    }
    if current_intention == CurrentIntention::Idle {
        return dirty_state.open_job_settlements.contains(settlement);
    }
    plan_refresh_state.is_none_or(|state| !state.is_required())
}

pub fn find_claimed_recovery_job(
    citizen: &CitizenCtx,
    job_claims: &JobClaimStateQuery,
) -> Option<Entity> {
    citizen.claimed_jobs.iter().copied().find(|claimed_job| {
        job_claims
            .get(*claimed_job)
            .ok()
            .is_some_and(|(kind, lifecycle, source, claimed_by)| {
                kind == Some(&JobKind::HaulToPublicStorage)
                    && lifecycle == Some(&JobLifecycle::Claimed)
                    && source.is_some_and(|source| source.0 == JobEndpoint::Entity(citizen.citizen))
                    && claimed_by.is_some_and(|claim| claim.worker() == citizen.citizen)
            })
    })
}

pub fn find_claimed_job(citizen: &CitizenCtx, job_claims: &JobClaimStateQuery) -> Option<Entity> {
    citizen.claimed_jobs.iter().copied().find(|claimed_job| {
        job_claims
            .get(*claimed_job)
            .ok()
            .is_some_and(|(_, lifecycle, _, claimed_by)| {
                lifecycle == Some(&JobLifecycle::Claimed)
                    && claimed_by.is_some_and(|claim| claim.worker() == citizen.citizen)
            })
    })
}

pub fn handle_critical_need_intention(
    commands: &mut Commands,
    citizen: &CitizenCtx,
    claimed_job: Option<Entity>,
    jobs: &JobDecisionQuery,
    need_control_policy: &NeedControlPolicy,
) -> Option<NeedId> {
    let selected_critical_need = need_control_policy.select_critical_need(&citizen.needs);
    if citizen.has_current_plan
        && citizen.current_intention == CurrentIntention::SatisfyNeed(need_ids::REST)
        && selected_critical_need.is_none()
    {
        return Some(need_ids::REST);
    }
    let need_kind = selected_critical_need?;

    let intention_already_matches =
        citizen.current_intention == CurrentIntention::SatisfyNeed(need_kind);

    if let Some(job_entity) = claimed_job
        && let Ok(row) = jobs.get(job_entity)
    {
        let candidate = JobCtx::from_row(row);
        let mut lifecycle = candidate.lifecycle;
        let _ = release_job_claim(
            commands,
            job_entity,
            &mut lifecycle,
            JobLifecycle::Suspended,
            None,
        );
    }

    {
        let mut citizen_commands = commands.entity(citizen.citizen);
        if !intention_already_matches {
            citizen_commands.insert(CurrentIntention::SatisfyNeed(need_kind));
        } else if claimed_job.is_some() {
            citizen_commands.try_remove::<CurrentActivityPlan>();
        }
    }
    if claimed_job.is_some() && !citizen.carried_inventory.is_empty() {
        mark_worker_carry_recovery_cmd(commands, citizen.citizen, Some(&citizen.carried_inventory));
    }
    Some(need_kind)
}

pub fn handle_pre_critical_rest_intention(
    commands: &mut Commands,
    citizen: &CitizenCtx,
    need_catalog: &NeedCatalog,
) -> bool {
    let rest = *citizen.needs.get(need_ids::REST);
    if !need_catalog
        .pre_critical_rest_policy()
        .should_seek_rest(rest)
    {
        return false;
    }

    if citizen.current_intention != CurrentIntention::SatisfyNeed(need_ids::REST) {
        commands
            .entity(citizen.citizen)
            .insert(CurrentIntention::SatisfyNeed(need_ids::REST));
    }
    true
}

pub fn handle_scheduled_sleep_intention(
    commands: &mut Commands,
    citizen: &CitizenCtx,
    game_time: GameTime,
    rest_rhythm_policy: DailyRestRhythmPolicy,
) -> bool {
    let rest = *citizen.needs.get(need_ids::REST);
    if !rest_rhythm_policy.should_seek_scheduled_sleep(game_time, rest) {
        return false;
    }

    if citizen.current_intention != CurrentIntention::SatisfyNeed(need_ids::REST) {
        commands
            .entity(citizen.citizen)
            .insert(CurrentIntention::SatisfyNeed(need_ids::REST));
    }
    true
}

pub fn handle_public_storage_recovery_intention(
    commands: &mut Commands,
    citizen: &CitizenCtx,
    claimed_recovery_job: Option<Entity>,
    claimed_job: Option<Entity>,
    recovery: &mut RecoveryIntentionContext<'_, '_, '_>,
) -> bool {
    if !citizen.needs_public_storage_hauling || citizen.carried_inventory.is_empty() {
        return false;
    }

    if let Some(job) = claimed_job.filter(|job| {
        portable_recipe_job_uses_carried_inputs(
            citizen,
            recovery.jobs,
            *job,
            recovery.recipe_catalog,
        )
    }) {
        mark_worker_carrying(commands, citizen.citizen);
        if citizen.current_intention != CurrentIntention::ExecuteSettlementJob(job) {
            commands
                .entity(citizen.citizen)
                .insert(CurrentIntention::ExecuteSettlementJob(job));
        }
        return true;
    }

    if let Some(job) = claimed_job.filter(|job| {
        field_work_job_uses_carried_seed(citizen, recovery.jobs, *job, recovery.field_queries)
    }) {
        mark_worker_carrying(commands, citizen.citizen);
        if citizen.current_intention != CurrentIntention::ExecuteSettlementJob(job) {
            commands
                .entity(citizen.citizen)
                .insert(CurrentIntention::ExecuteSettlementJob(job));
        }
        return true;
    }

    if let Some(job) = find_open_portable_recipe_job_with_carried_inputs(
        citizen,
        recovery.jobs,
        recovery.recipe_catalog,
        recovery.pending_claims,
        recovery.behavior_queries,
    ) && claim_job_for_citizen(
        commands,
        recovery.pending_claims,
        citizen.citizen,
        job,
        recovery.jobs,
    ) {
        mark_worker_carrying(commands, citizen.citizen);
        return true;
    }

    if let Some(job) = find_open_field_work_job_with_carried_seed(
        citizen,
        recovery.jobs,
        recovery.pending_claims,
        recovery.behavior_queries,
        recovery.field_queries,
    ) && claim_job_for_citizen(
        commands,
        recovery.pending_claims,
        citizen.citizen,
        job,
        recovery.jobs,
    ) {
        mark_worker_carrying(commands, citizen.citizen);
        return true;
    }

    if citizen.suppress_public_storage_haul_jobs {
        return false;
    }

    if let Some(job) = claimed_recovery_job {
        if citizen.current_intention != CurrentIntention::ExecuteSettlementJob(job) {
            commands
                .entity(citizen.citizen)
                .insert(CurrentIntention::ExecuteSettlementJob(job));
        }
        return true;
    }

    if let Some(job) = find_open_recovery_job(
        citizen,
        recovery.jobs,
        recovery.pending_claims,
        recovery.behavior_queries,
    ) && claim_job_for_citizen(
        commands,
        recovery.pending_claims,
        citizen.citizen,
        job,
        recovery.jobs,
    ) {
        return true;
    }

    false
}

fn find_open_recovery_job(
    citizen: &CitizenCtx,
    jobs: &JobDecisionQuery,
    pending_claims: &PendingJobClaims,
    behavior_queries: &JobBehaviorQueries,
) -> Option<Entity> {
    jobs.iter()
        .map(|row| JobCtx::from_row(row))
        .find(|job: &JobCtx| {
            job.is_open_unclaimed()
                && job.settlement == citizen.settlement
                && job.is_recovery_job_for(citizen.citizen)
                && !pending_claims.is_reserved_by_other(citizen.citizen, job.job)
                && behavior_queries.can_perform(citizen.capabilities, job.behavior_key)
        })
        .map(|job| job.job)
}

fn find_open_portable_recipe_job_with_carried_inputs(
    citizen: &CitizenCtx,
    jobs: &JobDecisionQuery,
    recipe_catalog: Option<&RecipeCatalog>,
    pending_claims: &PendingJobClaims,
    behavior_queries: &JobBehaviorQueries,
) -> Option<Entity> {
    jobs.iter()
        .map(|row| JobCtx::from_row(row))
        .find(|job: &JobCtx| {
            job.is_open_unclaimed()
                && job.settlement == citizen.settlement
                && !pending_claims.is_reserved_by_other(citizen.citizen, job.job)
                && behavior_queries.can_perform(citizen.capabilities, job.behavior_key)
                && portable_recipe_job_matches_carried_inputs(citizen, job, recipe_catalog)
        })
        .map(|job| job.job)
}

fn portable_recipe_job_uses_carried_inputs(
    citizen: &CitizenCtx,
    jobs: &JobDecisionQuery,
    job: Entity,
    recipe_catalog: Option<&RecipeCatalog>,
) -> bool {
    if let Ok(row) = jobs.get(job) {
        portable_recipe_job_matches_carried_inputs(citizen, &JobCtx::from_row(row), recipe_catalog)
    } else {
        false
    }
}

fn portable_recipe_job_matches_carried_inputs(
    citizen: &CitizenCtx,
    job: &JobCtx,
    recipe_catalog: Option<&RecipeCatalog>,
) -> bool {
    if job.kind != JobKind::RecipeExecution
        || job.execution_context != crafting::RecipeExecutionContext::Portable
        || !job.is_available_to(citizen.citizen)
    {
        return false;
    }
    let Some(recipe) = job.recipe else {
        return false;
    };
    let Some(recipe_catalog) = recipe_catalog else {
        return false;
    };
    let Some(definition) = recipe_definition(recipe_catalog, recipe) else {
        return false;
    };
    inventory_satisfies_recipe_inputs(&citizen.carried_inventory, definition)
}

fn field_work_job_uses_carried_seed(
    citizen: &CitizenCtx,
    jobs: &JobDecisionQuery,
    job: Entity,
    field_queries: &FieldQueries<'_, '_>,
) -> bool {
    if let Ok(row) = jobs.get(job) {
        field_work_job_matches_carried_seed(citizen, &JobCtx::from_row(row), field_queries)
    } else {
        false
    }
}

fn find_open_field_work_job_with_carried_seed(
    citizen: &CitizenCtx,
    jobs: &JobDecisionQuery,
    pending_claims: &PendingJobClaims,
    behavior_queries: &JobBehaviorQueries<'_, '_>,
    field_queries: &FieldQueries<'_, '_>,
) -> Option<Entity> {
    jobs.iter()
        .map(JobCtx::from_row)
        .filter(|job| {
            job.is_open_unclaimed()
                && job.settlement == citizen.settlement
                && !pending_claims.is_reserved_by_other(citizen.citizen, job.job)
                && behavior_queries.can_perform(citizen.capabilities, job.behavior_key)
                && field_work_job_matches_carried_seed(citizen, job, field_queries)
        })
        .min_by(|left, right| {
            compatible_field_work_job_distance(left, citizen.anchor)
                .total_cmp(&compatible_field_work_job_distance(right, citizen.anchor))
                .then_with(|| left.job.index().cmp(&right.job.index()))
        })
        .map(|job| job.job)
}

fn field_work_job_matches_carried_seed(
    citizen: &CitizenCtx,
    job: &JobCtx,
    field_queries: &FieldQueries<'_, '_>,
) -> bool {
    if job.kind != JobKind::FieldWork
        || job.field_work_step != Some(FieldWorkStep::Sowing)
        || !job.is_available_to(citizen.citizen)
    {
        return false;
    }

    let JobEndpoint::Entity(field) = job.source.0 else {
        return false;
    };
    let Some(seed) = job.resource_amount else {
        return false;
    };
    let Some(target_cell) = job.field_work_cell else {
        return false;
    };
    if citizen.carried_inventory.amount(seed.resource) < seed.amount
        || field_queries
            .interaction_area(field, target_cell.grid_position())
            .is_none()
    {
        return false;
    }

    let Some(required_tool) = field_queries.required_tool(field, FieldWorkStep::Sowing) else {
        return false;
    };

    inventory_matches_sowing_inputs_only(&citizen.carried_inventory, seed.resource, required_tool)
}

fn inventory_matches_sowing_inputs_only(
    inventory: &Inventory,
    seed_resource: ResourceId,
    required_tool: Option<ResourceId>,
) -> bool {
    inventory
        .iter()
        .all(|(resource, _)| resource == seed_resource || Some(resource) == required_tool)
}

fn compatible_field_work_job_distance(job: &JobCtx, citizen_anchor: Vec2) -> f32 {
    let Some(target_cell) = job.field_work_cell else {
        return f32::INFINITY;
    };
    let target = target_cell.grid_position();
    let coords = target.coords();
    let target_anchor = Vec2::new(coords.x as f32 + 0.5, coords.y as f32 + 0.5);
    citizen_anchor.distance_squared(target_anchor)
}

fn inventory_satisfies_recipe_inputs(
    inventory: &Inventory,
    recipe: &crate::gameplay::crafting::RecipeDefinition,
) -> bool {
    recipe
        .inputs
        .iter()
        .all(|input| inventory.amount(input.resource) >= input.amount)
}

pub fn handle_existing_claimed_job(
    commands: &mut Commands,
    citizen: &CitizenCtx,
    claimed_job: Option<Entity>,
    pending_claims: &mut PendingJobClaims,
) -> bool {
    let Some(job) = claimed_job else {
        return false;
    };

    if !pending_claims.reserve_job(citizen.citizen, job) {
        return false;
    }
    if citizen.current_intention != CurrentIntention::ExecuteSettlementJob(job) {
        commands
            .entity(citizen.citizen)
            .insert(CurrentIntention::ExecuteSettlementJob(job));
    }
    true
}

pub fn claim_job_for_citizen(
    commands: &mut Commands,
    pending_claims: &mut PendingJobClaims,
    citizen: Entity,
    job_entity: Entity,
    jobs: &JobDecisionQuery,
) -> bool {
    claim_jobs_for_citizen(commands, pending_claims, citizen, [job_entity], jobs)
}

pub fn claim_jobs_for_citizen<I>(
    commands: &mut Commands,
    pending_claims: &mut PendingJobClaims,
    citizen: Entity,
    job_entities: I,
    jobs: &JobDecisionQuery,
) -> bool
where
    I: IntoIterator<Item = Entity>,
{
    let Some(validated_claims) =
        validate_claimable_jobs_for_citizen(citizen, job_entities, pending_claims, jobs)
    else {
        return false;
    };
    let primary_job = validated_claims[0].0;
    if !pending_claims.reserve_jobs(citizen, validated_claims.iter().map(|(job, _)| *job)) {
        return false;
    }
    for (job_entity, mut lifecycle) in validated_claims {
        let claimed = claim_job_with_worker(commands, job_entity, &mut lifecycle, citizen);
        debug_assert!(claimed, "validated claim should transition to claimed");
    }
    commands
        .entity(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(primary_job));
    true
}

fn validate_claimable_jobs_for_citizen<I>(
    citizen: Entity,
    job_entities: I,
    pending_claims: &PendingJobClaims,
    jobs: &JobDecisionQuery,
) -> Option<Vec<(Entity, JobLifecycle)>>
where
    I: IntoIterator<Item = Entity>,
{
    let mut seen = HashSet::new();
    let unique_jobs = job_entities
        .into_iter()
        .filter(|job| seen.insert(*job))
        .collect::<Vec<_>>();
    if unique_jobs.is_empty() {
        return None;
    }

    let mut validated = Vec::with_capacity(unique_jobs.len());
    for job_entity in unique_jobs {
        if pending_claims.is_reserved_by_other(citizen, job_entity) {
            return None;
        }
        let row = jobs.get(job_entity).ok()?;
        let candidate = JobCtx::from_row(row);
        if !candidate.is_available_to(citizen) {
            return None;
        }
        if candidate.claimed_by.is_some_and(|worker| worker != citizen) {
            return None;
        }
        candidate.lifecycle.transition(JobLifecycle::Claimed).ok()?;
        validated.push((job_entity, candidate.lifecycle));
    }
    Some(validated)
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::prelude::*;

    #[test]
    fn portable_recipe_matching_uses_loaded_catalog_inputs() {
        let settlement = Entity::from_raw_u32(1).unwrap();
        let citizen = Entity::from_raw_u32(2).unwrap();
        let mut carried_inventory = Inventory::default();
        carried_inventory.add_stable(test_id("sticks"), 2);

        let citizen = CitizenCtx {
            citizen,
            ai_profile_identity: AiProfileIdentity::citizen(),
            settlement,
            capabilities: CitizenCapabilities::default(),
            needs: Needs::default(),
            needs_public_storage_hauling: false,
            suppress_public_storage_haul_jobs: false,
            carried_inventory,
            anchor: Vec2::ZERO,
            claimed_jobs: Vec::new(),
            has_current_plan: false,
            current_intention: CurrentIntention::Idle,
        };
        let job = JobCtx {
            job: Entity::from_raw_u32(3).unwrap(),
            settlement,
            kind: JobKind::RecipeExecution,
            behavior_key: JobKind::RecipeExecution.behavior_key(),
            lifecycle: JobLifecycle::Open,
            source: JobSource(JobEndpoint::AnyPublicStorage),
            _destination: JobDestination(JobEndpoint::AnyPublicStorage),
            _priority_inputs: JobPriorityInputs::new(
                JobKind::RecipeExecution.work_category(),
                1,
                1,
            ),
            resource_amount: None,
            field_work_step: None,
            field_work_cell: None,
            recipe: Some(crafting::CRAFT_WOODEN_HARPOON),
            execution_context: crafting::RecipeExecutionContext::Portable,
            assigned_worker: None,
            blocked_by: None,
            claimed_by: None,
        };
        let recipe_catalog = crafting::test_recipe_catalog();

        assert!(portable_recipe_job_matches_carried_inputs(
            &citizen,
            &job,
            Some(&recipe_catalog),
        ));
    }

    #[test]
    fn claim_jobs_for_citizen_claims_every_session_member_atomically() {
        let mut world = World::new();
        world.init_resource::<PendingJobClaims>();
        let settlement = world.spawn_empty().id();
        let citizen = world.spawn_empty().id();
        let field = world.spawn_empty().id();
        let first_job = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow north",
            GridPosition::new(1, 0),
            JobLifecycle::Open,
        );
        let second_job = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow east",
            GridPosition::new(2, 0),
            JobLifecycle::Open,
        );

        let claimed = world
            .run_system_once(
                move |mut commands: Commands,
                      mut pending_claims: ResMut<PendingJobClaims>,
                      jobs: JobDecisionQuery| {
                    claim_jobs_for_citizen(
                        &mut commands,
                        &mut pending_claims,
                        citizen,
                        [first_job, second_job],
                        &jobs,
                    )
                },
            )
            .unwrap();

        assert!(claimed);
        assert_eq!(
            world.entity(citizen).get::<CurrentIntention>(),
            Some(&CurrentIntention::ExecuteSettlementJob(first_job))
        );
        assert_eq!(
            world.entity(first_job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(citizen))
        );
        assert_eq!(
            world.entity(second_job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(citizen))
        );
        let claimed_jobs = world
            .entity(citizen)
            .get::<ClaimedSettlementJobs>()
            .unwrap();
        assert!(claimed_jobs.contains(first_job));
        assert!(claimed_jobs.contains(second_job));
        assert_eq!(claimed_jobs.iter().count(), 2);
        assert_eq!(world.resource::<PendingJobClaims>().len(), 2);
    }

    #[test]
    fn claim_jobs_for_citizen_rejects_overlapping_sessions_in_the_same_frame() {
        let mut world = World::new();
        world.init_resource::<PendingJobClaims>();
        let settlement = world.spawn_empty().id();
        let worker_a = world.spawn_empty().id();
        let worker_b = world.spawn_empty().id();
        let field = world.spawn_empty().id();
        let first_job = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow west",
            GridPosition::new(1, 0),
            JobLifecycle::Open,
        );
        let shared_job = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow center",
            GridPosition::new(2, 0),
            JobLifecycle::Open,
        );
        let third_job = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow east",
            GridPosition::new(3, 0),
            JobLifecycle::Open,
        );

        let (first_claim, second_claim, pending_total) = world
            .run_system_once(
                move |mut commands: Commands,
                      mut pending_claims: ResMut<PendingJobClaims>,
                      jobs: JobDecisionQuery| {
                    let first_claim = claim_jobs_for_citizen(
                        &mut commands,
                        &mut pending_claims,
                        worker_a,
                        [first_job, shared_job],
                        &jobs,
                    );
                    let second_claim = claim_jobs_for_citizen(
                        &mut commands,
                        &mut pending_claims,
                        worker_b,
                        [shared_job, third_job],
                        &jobs,
                    );
                    (first_claim, second_claim, pending_claims.len())
                },
            )
            .unwrap();

        assert!(first_claim);
        assert!(!second_claim);
        assert_eq!(pending_total, 2);
        assert_eq!(
            world.entity(first_job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(worker_a))
        );
        assert_eq!(
            world.entity(shared_job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(worker_a))
        );
        assert!(world.entity(third_job).get::<ClaimedByWorker>().is_none());
        assert_eq!(world.resource::<PendingJobClaims>().len(), 2);
    }

    #[test]
    fn claim_jobs_for_citizen_leaves_no_partial_state_when_any_job_cannot_transition() {
        let mut world = World::new();
        world.init_resource::<PendingJobClaims>();
        let settlement = world.spawn_empty().id();
        let citizen = world.spawn_empty().id();
        let field = world.spawn_empty().id();
        let valid_job = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow west",
            GridPosition::new(1, 0),
            JobLifecycle::Open,
        );
        let blocked_job = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Blocked plow",
            GridPosition::new(2, 0),
            JobLifecycle::Blocked,
        );

        let claimed = world
            .run_system_once(
                move |mut commands: Commands,
                      mut pending_claims: ResMut<PendingJobClaims>,
                      jobs: JobDecisionQuery| {
                    claim_jobs_for_citizen(
                        &mut commands,
                        &mut pending_claims,
                        citizen,
                        [valid_job, blocked_job],
                        &jobs,
                    )
                },
            )
            .unwrap();

        assert!(!claimed);
        assert!(world.entity(valid_job).get::<ClaimedByWorker>().is_none());
        assert!(world.entity(blocked_job).get::<ClaimedByWorker>().is_none());
        assert!(world.entity(citizen).get::<CurrentIntention>().is_none());
        assert_eq!(world.resource::<PendingJobClaims>().len(), 0);
    }

    #[test]
    fn recovery_intention_claims_open_sowing_job_when_carried_seed_matches() {
        let barley_grain = test_id("barley_grain");
        let mut world = World::new();
        world.init_resource::<PendingJobClaims>();
        insert_test_job_behavior_registry(&mut world);

        let settlement = world.spawn_empty().id();
        let citizen = world.spawn_empty().id();
        let field = world
            .spawn((
                crate::gameplay::farming::CultivatedField,
                crate::gameplay::farming::FieldCrop(
                    crate::gameplay::farming::CropId::from_authored_key("barley"),
                ),
                crate::gameplay::farming::FieldFootprint::rectangle(GridRect::new(2, 0, 1, 1)),
            ))
            .id();
        let sowing_job = spawn_sowing_job(
            &mut world,
            settlement,
            field,
            "Sow barley",
            GridPosition::new(2, 0),
            barley_grain,
            JobLifecycle::Open,
        );

        let mut carried_inventory = Inventory::default();
        carried_inventory.add_stable(barley_grain, 1);
        let citizen_ctx = CitizenCtx {
            citizen,
            ai_profile_identity: AiProfileIdentity::citizen(),
            settlement,
            capabilities: CitizenCapabilities::default(),
            needs: Needs::default(),
            needs_public_storage_hauling: true,
            suppress_public_storage_haul_jobs: false,
            carried_inventory,
            anchor: Vec2::ZERO,
            claimed_jobs: Vec::new(),
            has_current_plan: false,
            current_intention: CurrentIntention::Idle,
        };

        let handled = world
            .run_system_once(
                move |mut commands: Commands,
                      jobs: JobDecisionQuery,
                      behavior_queries: JobBehaviorQueries,
                      field_queries: FieldQueries,
                      mut pending_claims: ResMut<PendingJobClaims>| {
                    handle_public_storage_recovery_intention(
                        &mut commands,
                        &citizen_ctx,
                        None,
                        None,
                        &mut RecoveryIntentionContext {
                            jobs: &jobs,
                            recipe_catalog: None,
                            pending_claims: &mut pending_claims,
                            behavior_queries: &behavior_queries,
                            field_queries: &field_queries,
                        },
                    )
                },
            )
            .unwrap();

        assert!(handled);
        assert_eq!(
            world.entity(citizen).get::<CurrentIntention>(),
            Some(&CurrentIntention::ExecuteSettlementJob(sowing_job))
        );
        assert_eq!(
            world.entity(sowing_job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(citizen))
        );
    }

    #[test]
    fn recovery_intention_keeps_public_storage_recovery_for_unrelated_carried_resources() {
        let barley_grain = test_id("barley_grain");
        let sticks = test_id("sticks");
        let mut world = World::new();
        world.init_resource::<PendingJobClaims>();
        insert_test_job_behavior_registry(&mut world);

        let settlement = world.spawn_empty().id();
        let citizen = world.spawn_empty().id();
        let field = world
            .spawn((
                crate::gameplay::farming::CultivatedField,
                crate::gameplay::farming::FieldCrop(
                    crate::gameplay::farming::CropId::from_authored_key("barley"),
                ),
                crate::gameplay::farming::FieldFootprint::rectangle(GridRect::new(2, 0, 1, 1)),
            ))
            .id();
        let sowing_job = spawn_sowing_job(
            &mut world,
            settlement,
            field,
            "Sow barley",
            GridPosition::new(2, 0),
            barley_grain,
            JobLifecycle::Open,
        );
        let recovery_job =
            spawn_recovery_job(&mut world, settlement, citizen, JobLifecycle::Claimed);
        world
            .entity_mut(recovery_job)
            .insert(ClaimedByWorker(citizen));

        let mut carried_inventory = Inventory::default();
        carried_inventory.add_stable(sticks, 1);
        let citizen_ctx = CitizenCtx {
            citizen,
            ai_profile_identity: AiProfileIdentity::citizen(),
            settlement,
            capabilities: CitizenCapabilities::default(),
            needs: Needs::default(),
            needs_public_storage_hauling: true,
            suppress_public_storage_haul_jobs: false,
            carried_inventory,
            anchor: Vec2::ZERO,
            claimed_jobs: vec![recovery_job, sowing_job],
            has_current_plan: false,
            current_intention: CurrentIntention::Idle,
        };

        let handled = world
            .run_system_once(
                move |mut commands: Commands,
                      jobs: JobDecisionQuery,
                      behavior_queries: JobBehaviorQueries,
                      field_queries: FieldQueries,
                      mut pending_claims: ResMut<PendingJobClaims>| {
                    handle_public_storage_recovery_intention(
                        &mut commands,
                        &citizen_ctx,
                        Some(recovery_job),
                        Some(sowing_job),
                        &mut RecoveryIntentionContext {
                            jobs: &jobs,
                            recipe_catalog: None,
                            pending_claims: &mut pending_claims,
                            behavior_queries: &behavior_queries,
                            field_queries: &field_queries,
                        },
                    )
                },
            )
            .unwrap();

        assert!(handled);
        assert_eq!(
            world.entity(citizen).get::<CurrentIntention>(),
            Some(&CurrentIntention::ExecuteSettlementJob(recovery_job))
        );
        assert!(world.entity(sowing_job).get::<ClaimedByWorker>().is_none());
    }

    fn insert_test_job_behavior_registry(world: &mut World) {
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);

        if world.contains_resource::<JobBehaviorRegistry>() {
            return;
        }

        let mut app = App::new();
        app.init_resource::<JobBehaviorRegistry>();
        crate::gameplay::ai::planning::register_job_behaviors(&mut app);
        let registry = app
            .world_mut()
            .remove_resource::<JobBehaviorRegistry>()
            .expect("job behavior registry should be initialized");
        world.insert_resource(registry);
    }

    fn spawn_field_work_job(
        world: &mut World,
        settlement: Entity,
        field: Entity,
        name: &str,
        cell: GridPosition,
        lifecycle: JobLifecycle,
    ) -> Entity {
        world
            .spawn((
                crate::gameplay::settlement::SettlementJobBundle::new(name, settlement),
                JobKind::FieldWork,
                lifecycle,
                JobSource(JobEndpoint::Entity(field)),
                JobDestination(JobEndpoint::None),
                JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
                crate::prelude::FieldWorkStep::Plowing,
                FieldWorkCell::new(cell),
                JobWorkAmount(6),
            ))
            .id()
    }

    fn spawn_sowing_job(
        world: &mut World,
        settlement: Entity,
        field: Entity,
        name: &str,
        cell: GridPosition,
        resource: ResourceId,
        lifecycle: JobLifecycle,
    ) -> Entity {
        world
            .spawn((
                crate::gameplay::settlement::SettlementJobBundle::new(name, settlement),
                JobKind::FieldWork,
                lifecycle,
                JobSource(JobEndpoint::Entity(field)),
                JobDestination(JobEndpoint::None),
                JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
                crate::prelude::FieldWorkStep::Sowing,
                FieldWorkCell::new(cell),
                JobResourceAmount {
                    resource,
                    amount: 1,
                },
                JobWorkAmount(6),
            ))
            .id()
    }

    fn spawn_recovery_job(
        world: &mut World,
        settlement: Entity,
        citizen: Entity,
        lifecycle: JobLifecycle,
    ) -> Entity {
        world
            .spawn((
                crate::gameplay::settlement::SettlementJobBundle::new("Recover carry", settlement),
                JobKind::HaulToPublicStorage,
                lifecycle,
                JobSource(JobEndpoint::Entity(citizen)),
                JobDestination(JobEndpoint::AnyPublicStorage),
                JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ))
            .id()
    }
}
