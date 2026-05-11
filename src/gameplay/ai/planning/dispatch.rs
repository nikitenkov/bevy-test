use super::prelude::*;

/// A state change to apply atomically when a [`DeferredActivityPlan`] materializes.
///
/// `DeferredPlanMutation` carries changes that must be applied together with the plan's
/// reservations, ensuring a creature's roam state advances only after the plan is committed.
/// Use `.with_mutation()` on [`DeferredActivityPlan`] to attach mutations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeferredPlanMutation {
    ClaimSettlementJobs {
        jobs: Vec<Entity>,
    },
    SetCarryRecoveryTarget {
        worker: Entity,
        resource: ResourceId,
        input_target: Entity,
    },
    AdvanceFaunaRoamState {
        fauna: Entity,
        next_anchor_index: u8,
        anchor_count: u8,
    },
}

/// An activity plan that supports deferred materialization.
///
/// `DeferredActivityPlan` supports two materialization paths:
///
/// 1. **Immediate**: The plan is ready to apply without any additional setup.
///    Use [`DeferredActivityPlan::ready`] when the plan has no reservations and no
///    state mutations. This is appropriate for simple plans like resting or moving
///    to a location.
///
/// 2. **Deferred with side effects**: The plan carries reservations and/or mutations
///    that must be applied atomically when the plan is committed. Use `.with_reservations()`
///    to attach pending resource reservations and `.with_mutation()` to attach state
///    changes (such as advancing a fauna's roam state). All side effects are applied
///    during dispatch before the plan is returned.
#[derive(Debug, Clone, PartialEq)]
pub struct DeferredActivityPlan {
    plan: CurrentActivityPlan,
    reservations: Option<PendingReservationBatch>,
    mutations: Vec<DeferredPlanMutation>,
}

impl DeferredActivityPlan {
    /// Creates a plan that is ready for immediate materialization.
    ///
    /// No reservations or mutations are attached. Use this for simple plans that
    /// don't need resource claims or state updates on commit.
    pub fn ready(plan: CurrentActivityPlan) -> Self {
        Self {
            plan,
            reservations: None,
            mutations: Vec::new(),
        }
    }

    /// Attaches a batch of resource reservations to be committed atomically during dispatch.
    pub fn with_reservations(mut self, reservations: PendingReservationBatch) -> Self {
        self.reservations = Some(reservations);
        self
    }

    /// Attaches a state mutation to be applied atomically during dispatch.
    pub fn with_mutation(mut self, mutation: DeferredPlanMutation) -> Self {
        self.mutations.push(mutation);
        self
    }

    pub const fn has_reservations(&self) -> bool {
        self.reservations.is_some()
    }

    pub fn into_runtime_parts(self) -> DeferredActivityPlanParts {
        DeferredActivityPlanParts {
            plan: self.plan,
            reservations: self.reservations,
            mutations: self.mutations,
        }
    }

    #[cfg(test)]
    pub fn owner(&self) -> ActivityPlanOwner {
        self.plan.owner()
    }

    #[cfg(test)]
    pub fn current(&self) -> Option<ActivityPrimitive> {
        self.plan.current().cloned()
    }

    #[cfg(test)]
    pub fn steps(&self) -> &[ActivityPrimitive] {
        self.plan.steps()
    }

    #[cfg(test)]
    pub fn reservations(&self) -> &[Entity] {
        self.plan.reservations()
    }
}

pub struct DeferredActivityPlanParts {
    pub plan: CurrentActivityPlan,
    pub reservations: Option<PendingReservationBatch>,
    pub mutations: Vec<DeferredPlanMutation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityPlanInsertOutcome {
    #[default]
    None,
    ClearNeedsPublicStorageHauling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityPlanFailureOutcome {
    #[default]
    None,
    AbandonClaimedJob {
        job: Entity,
        blocker: Option<jobs::JobBlocker>,
        lifecycle: JobLifecycle,
        suppress_public_storage_haul: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityPlanDispatchOutcome {
    result: Result<DeferredActivityPlan, ActivityFailureReason>,
    insert_outcome: ActivityPlanInsertOutcome,
    failure_outcome: ActivityPlanFailureOutcome,
    /// Settlement entity precomputed at planning time, used by the batch dispatch to skip the
    /// per-plan `world.get::<BelongsToSettlement>` lookup at command-application time.
    /// Defaults to [`Entity::PLACEHOLDER`] for plans without reservations or when the planner
    /// does not supply a settlement.
    precomputed_settlement: Entity,
}

impl ActivityPlanDispatchOutcome {
    pub fn success(plan: DeferredActivityPlan) -> Self {
        Self::from(Ok(plan))
    }

    pub fn failure(reason: ActivityFailureReason) -> Self {
        Self::from(Err(reason))
    }

    pub fn with_insert_outcome(mut self, outcome: ActivityPlanInsertOutcome) -> Self {
        self.insert_outcome = outcome;
        self
    }

    pub fn with_failure_outcome(mut self, outcome: ActivityPlanFailureOutcome) -> Self {
        self.failure_outcome = outcome;
        self
    }

    /// Attaches a settlement entity precomputed at planning time.
    ///
    /// When supplied, the batch dispatch skips the per-plan
    /// `world.get::<BelongsToSettlement>` lookup during command application and uses this
    /// planning-time snapshot directly.
    pub fn with_settlement(mut self, settlement: Entity) -> Self {
        self.precomputed_settlement = settlement;
        self
    }

    pub fn into_runtime_parts(self) -> ActivityPlanDispatchRuntimeParts {
        ActivityPlanDispatchRuntimeParts {
            result: self.result,
            insert_outcome: self.insert_outcome,
            failure_outcome: self.failure_outcome,
            precomputed_settlement: self.precomputed_settlement,
        }
    }
}

impl From<Result<DeferredActivityPlan, ActivityFailureReason>> for ActivityPlanDispatchOutcome {
    fn from(result: Result<DeferredActivityPlan, ActivityFailureReason>) -> Self {
        Self {
            result,
            insert_outcome: ActivityPlanInsertOutcome::None,
            failure_outcome: ActivityPlanFailureOutcome::None,
            precomputed_settlement: Entity::PLACEHOLDER,
        }
    }
}

pub struct ActivityPlanDispatchRuntimeParts {
    pub result: Result<DeferredActivityPlan, ActivityFailureReason>,
    pub insert_outcome: ActivityPlanInsertOutcome,
    pub failure_outcome: ActivityPlanFailureOutcome,
    pub precomputed_settlement: Entity,
}
