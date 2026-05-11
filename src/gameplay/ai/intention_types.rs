use super::ClaimedSleepSlot;
use super::activity_primitives::{
    ActivityFailureReason, ActivityPrimitive, EnterBuilding, MovementPrimitive, NeedId, RestWork,
    need_ids,
};
use crate::gameplay::jobs;
use crate::prelude::*;
use serde::{Deserialize, Serialize};
use strum::IntoStaticStr;

pub const MAX_ACTIVITY_PLAN_OWNER_JOBS: usize = 16;

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    IntoStaticStr,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum CurrentIntention {
    #[default]
    Idle,
    Roam,
    AvoidDanger,
    SatisfyNeed(NeedId),
    ExecuteSettlementJob(Entity),
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum PlanRefreshState {
    #[default]
    Clear,
    Required,
}

impl PlanRefreshState {
    pub const fn is_required(self) -> bool {
        matches!(self, Self::Required)
    }

    pub fn mark_required(&mut self) {
        *self = Self::Required;
    }

    pub fn clear(&mut self) {
        *self = Self::Clear;
    }
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct CurrentActivityPlan {
    owner: ActivityPlanOwner,
    steps: Vec<ActivityPrimitive>,
    next_step: usize,
    completed_jobs: Vec<Entity>,
    reservations: Vec<Entity>,
}

impl CurrentActivityPlan {
    pub fn new(owner: ActivityPlanOwner, steps: Vec<ActivityPrimitive>) -> Self {
        Self {
            owner,
            steps,
            next_step: 0,
            completed_jobs: Vec::new(),
            reservations: Vec::new(),
        }
    }

    pub fn with_reservations(mut self, reservations: Vec<Entity>) -> Self {
        self.reservations = reservations;
        self
    }

    pub fn owner(&self) -> ActivityPlanOwner {
        self.owner.clone()
    }

    pub const fn owner_ref(&self) -> &ActivityPlanOwner {
        &self.owner
    }

    pub fn job(&self) -> Option<Entity> {
        self.owner.primary_job()
    }

    pub fn owned_jobs(&self) -> ActivityPlanOwnerJobs<'_> {
        self.owner.owned_jobs()
    }

    pub fn owns_job(&self, job: Entity) -> bool {
        self.owner.contains_job(job)
    }

    pub fn need(&self) -> Option<NeedId> {
        self.owner.need()
    }

    pub fn current(&self) -> Option<&ActivityPrimitive> {
        self.steps.get(self.next_step)
    }

    pub fn next_step_index(&self) -> usize {
        self.next_step
    }

    pub fn completed_jobs(&self) -> &[Entity] {
        &self.completed_jobs
    }

    pub fn is_job_completed(&self, job: Entity) -> bool {
        self.completed_jobs.contains(&job)
    }

    pub fn mark_job_completed(&mut self, job: Entity) -> bool {
        if !self.owns_job(job) || self.is_job_completed(job) {
            return false;
        }
        self.completed_jobs.push(job);
        true
    }

    /// Returns the total number of steps in the plan.
    pub fn step_count(&self) -> usize {
        self.steps.len()
    }

    /// Returns a read-only slice of all steps in the plan.
    pub fn steps(&self) -> &[ActivityPrimitive] {
        &self.steps
    }

    pub fn reservations(&self) -> &[Entity] {
        &self.reservations
    }

    pub fn remove_reservations(&mut self, released: &[Entity]) {
        self.reservations
            .retain(|reservation| !released.contains(reservation));
    }

    pub fn advance(&mut self) -> bool {
        self.next_step = self.next_step.saturating_add(1);
        self.next_step >= self.steps.len()
    }

    pub fn rest_shelter_target(&self) -> Option<Entity> {
        if self.need() != Some(need_ids::REST) {
            return None;
        }

        let mut shelter = None;
        for step in &self.steps {
            if let ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(target)) = step {
                shelter = Some(*target);
            }
            if let Some(enter) = step.as_instant::<EnterBuilding>() {
                shelter = Some(enter.building);
            }
            if step.as_timed::<RestWork>().is_some() {
                return shelter;
            }
        }

        None
    }

    pub fn has_required_sleep_slot_claim(&self, claim: Option<&ClaimedSleepSlot>) -> bool {
        self.rest_shelter_target()
            .is_none_or(|shelter| claim.is_some_and(|claim| claim.shelter() == shelter))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityPlanOwnerSessionError {
    Empty,
    DuplicateJob(Entity),
    TooManyJobs { count: usize, max: usize },
}

impl std::fmt::Display for ActivityPlanOwnerSessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "job sessions must contain at least one job"),
            Self::DuplicateJob(job) => {
                write!(f, "job sessions cannot contain duplicate job {:?}", job)
            }
            Self::TooManyJobs { count, max } => {
                write!(f, "job sessions cannot contain {count} jobs; max is {max}")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityPlanOwnerSession {
    jobs: Vec<Entity>,
}

impl ActivityPlanOwnerSession {
    pub fn try_new<I>(jobs: I) -> Result<Self, ActivityPlanOwnerSessionError>
    where
        I: IntoIterator<Item = Entity>,
    {
        let jobs = jobs.into_iter().collect::<Vec<_>>();
        if jobs.is_empty() {
            return Err(ActivityPlanOwnerSessionError::Empty);
        }
        if jobs.len() > MAX_ACTIVITY_PLAN_OWNER_JOBS {
            return Err(ActivityPlanOwnerSessionError::TooManyJobs {
                count: jobs.len(),
                max: MAX_ACTIVITY_PLAN_OWNER_JOBS,
            });
        }

        let mut seen = HashSet::with_capacity(jobs.len());
        for job in &jobs {
            if !seen.insert(*job) {
                return Err(ActivityPlanOwnerSessionError::DuplicateJob(*job));
            }
        }

        Ok(Self { jobs })
    }

    pub fn primary_job(&self) -> Entity {
        self.jobs[0]
    }

    pub fn contains(&self, job: Entity) -> bool {
        self.jobs.contains(&job)
    }

    pub fn iter(&self) -> std::iter::Copied<std::slice::Iter<'_, Entity>> {
        self.jobs.iter().copied()
    }

    pub fn jobs(&self) -> &[Entity] {
        &self.jobs
    }
}

pub enum ActivityPlanOwnerJobs<'a> {
    None(std::iter::Empty<Entity>),
    Single(std::iter::Once<Entity>),
    Session(std::iter::Copied<std::slice::Iter<'a, Entity>>),
}

impl Iterator for ActivityPlanOwnerJobs<'_> {
    type Item = Entity;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::None(iter) => iter.next(),
            Self::Single(iter) => iter.next(),
            Self::Session(iter) => iter.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::None(iter) => iter.size_hint(),
            Self::Single(iter) => iter.size_hint(),
            Self::Session(iter) => iter.size_hint(),
        }
    }
}

impl ExactSizeIterator for ActivityPlanOwnerJobs<'_> {}

#[derive(Debug, Clone, PartialEq, Eq, IntoStaticStr)]
pub enum ActivityPlanOwner {
    Job(Entity),
    JobSession(ActivityPlanOwnerSession),
    Need(NeedId),
    AvoidDanger,
    Roam,
}

impl ActivityPlanOwner {
    pub fn session<I>(jobs: I) -> Self
    where
        I: IntoIterator<Item = Entity>,
    {
        Self::try_session(jobs).unwrap_or_else(|error| {
            panic!("invalid multi-job activity owner: {error}");
        })
    }

    pub fn try_session<I>(jobs: I) -> Result<Self, ActivityPlanOwnerSessionError>
    where
        I: IntoIterator<Item = Entity>,
    {
        let session = ActivityPlanOwnerSession::try_new(jobs)?;
        if session.jobs().len() == 1 {
            return Ok(Self::Job(session.primary_job()));
        }
        Ok(Self::JobSession(session))
    }

    pub fn primary_job(&self) -> Option<Entity> {
        match self {
            Self::Job(job) => Some(*job),
            Self::JobSession(session) => Some(session.primary_job()),
            Self::Need(_) | Self::AvoidDanger | Self::Roam => None,
        }
    }

    pub fn contains_job(&self, job: Entity) -> bool {
        match self {
            Self::Job(owner) => *owner == job,
            Self::JobSession(session) => session.contains(job),
            Self::Need(_) | Self::AvoidDanger | Self::Roam => false,
        }
    }

    pub fn owned_jobs(&self) -> ActivityPlanOwnerJobs<'_> {
        match self {
            Self::Job(job) => ActivityPlanOwnerJobs::Single(std::iter::once(*job)),
            Self::JobSession(session) => ActivityPlanOwnerJobs::Session(session.iter()),
            Self::Need(_) | Self::AvoidDanger | Self::Roam => {
                ActivityPlanOwnerJobs::None(std::iter::empty())
            }
        }
    }

    pub fn need(&self) -> Option<NeedId> {
        match self {
            Self::Need(need) => Some(*need),
            Self::Job(_) | Self::JobSession(_) | Self::AvoidDanger | Self::Roam => None,
        }
    }
}

#[derive(Component, Debug)]
pub struct ActiveTimedPrimitive {
    pub activity: Box<dyn crate::gameplay::ai::activity_primitives::TimedActivity>,
    pub timer: GameTimer,
}

impl Clone for ActiveTimedPrimitive {
    fn clone(&self) -> Self {
        Self {
            activity: self.activity.clone(),
            timer: self.timer,
        }
    }
}

impl PartialEq for ActiveTimedPrimitive {
    fn eq(&self, other: &Self) -> bool {
        self.activity.eq_activity(other.activity.as_ref()) && self.timer == other.timer
    }
}

#[derive(EntityEvent, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityStepCompleted {
    pub entity: Entity,
    pub completed_job: Option<Entity>,
}

#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanAbandonment {
    pub agent: Entity,
    pub reason: ActivityFailureReason,
    pub lifecycle: jobs::JobLifecycle,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_entity(raw: u32) -> Entity {
        Entity::from_raw_u32(raw).unwrap()
    }

    #[test]
    fn multi_job_owner_accessors_preserve_primary_job_and_membership() {
        let first_job = test_entity(1);
        let second_job = test_entity(2);
        let owner = ActivityPlanOwner::session([first_job, second_job]);
        let plan = CurrentActivityPlan::new(owner.clone(), Vec::new());

        assert_eq!(owner.primary_job(), Some(first_job));
        assert!(owner.contains_job(first_job));
        assert!(owner.contains_job(second_job));
        assert_eq!(
            owner.owned_jobs().collect::<Vec<_>>(),
            vec![first_job, second_job]
        );
        assert_eq!(plan.owner(), owner);
        assert_eq!(plan.job(), Some(first_job));
        assert_eq!(
            plan.owned_jobs().collect::<Vec<_>>(),
            vec![first_job, second_job]
        );
        assert!(plan.owns_job(second_job));
    }

    #[test]
    fn session_owner_with_one_job_uses_single_job_variant() {
        let job = test_entity(7);

        assert_eq!(
            ActivityPlanOwner::session([job]),
            ActivityPlanOwner::Job(job)
        );
    }

    #[test]
    fn multi_job_owner_validation_rejects_invalid_job_lists() {
        let first_job = test_entity(11);
        let duplicate = ActivityPlanOwner::try_session([first_job, first_job]);
        assert_eq!(
            duplicate,
            Err(ActivityPlanOwnerSessionError::DuplicateJob(first_job))
        );
        assert_eq!(
            ActivityPlanOwner::try_session(Vec::new()),
            Err(ActivityPlanOwnerSessionError::Empty)
        );

        let too_many = (0..=MAX_ACTIVITY_PLAN_OWNER_JOBS)
            .map(|index| test_entity(index as u32 + 20))
            .collect::<Vec<_>>();
        assert_eq!(
            ActivityPlanOwner::try_session(too_many),
            Err(ActivityPlanOwnerSessionError::TooManyJobs {
                count: MAX_ACTIVITY_PLAN_OWNER_JOBS + 1,
                max: MAX_ACTIVITY_PLAN_OWNER_JOBS,
            })
        );
    }

    #[test]
    fn plan_tracks_completed_owned_jobs_without_duplicates() {
        let first_job = test_entity(31);
        let second_job = test_entity(32);
        let outsider = test_entity(33);
        let mut plan = CurrentActivityPlan::new(
            ActivityPlanOwner::session([first_job, second_job]),
            Vec::new(),
        );

        assert!(plan.mark_job_completed(first_job));
        assert!(!plan.mark_job_completed(first_job));
        assert!(!plan.mark_job_completed(outsider));
        assert!(plan.is_job_completed(first_job));
        assert!(!plan.is_job_completed(second_job));
        assert_eq!(plan.completed_jobs(), &[first_job]);
    }
}
