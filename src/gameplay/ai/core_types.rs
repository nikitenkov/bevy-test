use crate::gameplay::{threats, world};
use crate::prelude::*;
use serde::{Deserialize, Serialize};
use strum::{Display, EnumIter, IntoStaticStr};

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(
    threats::Damageable,
    threats::Health,
    LifeState,
    super::needs_types::Needs,
    super::intention_types::CurrentIntention,
    super::navigation_types::MovementIntent,
    super::navigation_types::PhysicalPosition,
    super::navigation_types::PreviousPhysicalPosition,
    super::navigation_types::NavigationLocomotion,
    LivingMaturityStage
)]
pub struct LivingAgent;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(LivingAgent)]
pub struct FaunaAgent;

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Reflect,
    Serialize,
    Deserialize,
    IntoStaticStr,
    Display,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum LivingSex {
    #[default]
    Male,
    Female,
}

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Reflect,
    Serialize,
    Deserialize,
    IntoStaticStr,
    Display,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum LivingMaturityStage {
    Juvenile,
    #[default]
    Adult,
}

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Deref,
    DerefMut,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct LivingMaturationTimer(GameTimer);

impl LivingMaturationTimer {
    pub fn new(required: GameTimeDuration) -> Self {
        Self(GameTimer::new(required))
    }

    pub fn with_elapsed(self, elapsed: GameTimeDuration) -> Self {
        Self(self.0.with_elapsed(elapsed))
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, IntoStaticStr, Display, EnumIter,
)]
pub enum LifeState {
    #[default]
    Alive,
    Dead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
pub struct SpeciesId(pub u64);

impl SpeciesId {
    pub const fn from_authored_key(key: &str) -> Self {
        Self(stable_ai_key_hash(key))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    pub const fn from_wildlife_species(species: world::WildlifeSpeciesId) -> Self {
        Self(species.raw())
    }
}

pub mod species_ids {
    use super::SpeciesId;

    pub const CITIZEN: SpeciesId = SpeciesId::from_authored_key("citizen");
    pub const DEER: SpeciesId = SpeciesId::from_authored_key("deer");
    pub const WILD_PIG: SpeciesId = SpeciesId::from_authored_key("wild_pig");
    pub const WOLF: SpeciesId = SpeciesId::from_authored_key("wolf");
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
#[reflect(Component)]
pub struct AiProfileIdentity {
    need_profile: SpeciesId,
}

impl AiProfileIdentity {
    pub const fn from_need_profile(need_profile: SpeciesId) -> Self {
        Self { need_profile }
    }

    pub const fn citizen() -> Self {
        Self::from_need_profile(species_ids::CITIZEN)
    }

    pub const fn from_wildlife_species(species: world::WildlifeSpeciesId) -> Self {
        Self::from_need_profile(SpeciesId::from_wildlife_species(species))
    }

    pub const fn need_profile(self) -> SpeciesId {
        self.need_profile
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathRecord {
    pub reason: DeathReasonId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
pub struct DeathReasonId(pub u64);

impl DeathReasonId {
    pub const fn from_authored_key(key: &str) -> Self {
        Self(stable_ai_key_hash(key))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

pub mod death_reason_ids {
    use super::DeathReasonId;

    pub const STARVATION: DeathReasonId = DeathReasonId::from_authored_key("starvation");
    pub const DEHYDRATION: DeathReasonId = DeathReasonId::from_authored_key("dehydration");
    pub const EXHAUSTION: DeathReasonId = DeathReasonId::from_authored_key("exhaustion");
    pub const DAMAGE: DeathReasonId = DeathReasonId::from_authored_key("damage");
}

const fn stable_ai_key_hash(key: &str) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    let mut hash = FNV_OFFSET_BASIS;
    let bytes = key.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    hash
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = BuildingOccupants)]
pub struct InsideBuilding(pub Entity);

impl InsideBuilding {
    pub const fn building(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimedSleepSlot {
    shelter: Entity,
    rest_spot_slot: Option<u8>,
}

impl ClaimedSleepSlot {
    pub const fn new(shelter: Entity) -> Self {
        Self {
            shelter,
            rest_spot_slot: None,
        }
    }

    pub const fn shelter(self) -> Entity {
        self.shelter
    }

    pub const fn with_rest_spot_slot(mut self, slot: u8) -> Self {
        self.rest_spot_slot = Some(slot);
        self
    }

    pub const fn rest_spot_slot(self) -> Option<u8> {
        self.rest_spot_slot
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignedRestSpot {
    shelter: Entity,
    slot: u8,
}

impl AssignedRestSpot {
    pub const fn new(shelter: Entity, slot: u8) -> Self {
        Self { shelter, slot }
    }

    pub const fn shelter(self) -> Entity {
        self.shelter
    }

    pub const fn slot(self) -> u8 {
        self.slot
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = InsideBuilding)]
pub struct BuildingOccupants(Vec<Entity>);

impl BuildingOccupants {
    pub fn contains(&self, entity: Entity) -> bool {
        self.0.contains(&entity)
    }

    pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.0.iter().copied()
    }

    pub const fn len(&self) -> usize {
        self.0.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct ShelterSleepOccupancy(HashMap<Entity, u8>);

impl ShelterSleepOccupancy {
    pub fn replace(&mut self, occupancy: HashMap<Entity, u8>) {
        self.0 = occupancy;
    }

    pub fn active_sleepers(&self, shelter: Entity) -> u8 {
        self.0.get(&shelter).copied().unwrap_or_default()
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct ShelterSleepSlotClaims(HashMap<Entity, BTreeSet<Entity>>);

impl ShelterSleepSlotClaims {
    pub fn replace(&mut self, claims: HashMap<Entity, BTreeSet<Entity>>) {
        self.0 = claims;
    }

    pub fn claimed_slots(&self, shelter: Entity) -> u8 {
        self.0
            .get(&shelter)
            .map(|claimants| claimants.len().min(u8::MAX as usize) as u8)
            .unwrap_or_default()
    }

    pub fn claimants(&self, shelter: Entity) -> Option<&BTreeSet<Entity>> {
        self.0.get(&shelter)
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct ShelterRestSpotClaims(HashMap<Entity, BTreeSet<u8>>);

impl ShelterRestSpotClaims {
    pub fn replace(&mut self, claims: HashMap<Entity, BTreeSet<u8>>) {
        self.0 = claims;
    }

    pub fn is_claimed(&self, shelter: Entity, slot: u8) -> bool {
        self.0
            .get(&shelter)
            .is_some_and(|claimed_slots| claimed_slots.contains(&slot))
    }

    pub fn claimed_slots(&self, shelter: Entity) -> Option<&BTreeSet<u8>> {
        self.0.get(&shelter)
    }
}

/// Tracks jobs that have been selected by an AI agent in the current frame but do not yet
/// have a committed `ClaimedByWorker` component. This prevents multiple agents from
/// selecting the same open job if the decision system is split or parallelized. One
/// worker may reserve multiple jobs in the same frame as a pending work session.
#[derive(Resource, Default, Debug, Clone)]
pub struct PendingJobClaims {
    jobs_by_worker: HashMap<Entity, BTreeSet<Entity>>,
    workers_by_job: HashMap<Entity, Entity>,
}

impl PendingJobClaims {
    pub fn clear(&mut self) {
        self.jobs_by_worker.clear();
        self.workers_by_job.clear();
    }

    pub fn len(&self) -> usize {
        self.workers_by_job.len()
    }

    pub fn is_empty(&self) -> bool {
        self.workers_by_job.is_empty()
    }

    pub fn reserve_job(&mut self, worker: Entity, job: Entity) -> bool {
        self.reserve_jobs(worker, [job])
    }

    pub fn reserve_jobs<I>(&mut self, worker: Entity, jobs: I) -> bool
    where
        I: IntoIterator<Item = Entity>,
    {
        let jobs = jobs.into_iter().collect::<BTreeSet<_>>();
        if jobs
            .iter()
            .any(|job| self.is_reserved_by_other(worker, *job))
        {
            return false;
        }

        let worker_jobs = self.jobs_by_worker.entry(worker).or_default();
        for job in jobs {
            worker_jobs.insert(job);
            self.workers_by_job.insert(job, worker);
        }
        true
    }

    pub fn unreserve_jobs<I>(&mut self, worker: Entity, jobs: I)
    where
        I: IntoIterator<Item = Entity>,
    {
        let jobs = jobs.into_iter().collect::<Vec<_>>();
        for job in &jobs {
            if self.workers_by_job.get(job).copied() == Some(worker) {
                self.workers_by_job.remove(job);
            }
        }

        if let Some(worker_jobs) = self.jobs_by_worker.get_mut(&worker) {
            for job in &jobs {
                worker_jobs.remove(job);
            }
            if worker_jobs.is_empty() {
                self.jobs_by_worker.remove(&worker);
            }
        }
    }

    pub fn is_reserved_by_other(&self, worker: Entity, job: Entity) -> bool {
        self.workers_by_job
            .get(&job)
            .is_some_and(|owner| *owner != worker)
    }

    pub fn reserved_jobs_for(&self, worker: Entity) -> Option<&BTreeSet<Entity>> {
        self.jobs_by_worker.get(&worker)
    }
}

#[cfg(test)]
mod pending_job_claim_tests {
    use super::*;

    #[test]
    fn pending_job_claims_allow_a_worker_to_extend_their_session() {
        let worker = Entity::from_raw_u32(1).unwrap();
        let job_a = Entity::from_raw_u32(2).unwrap();
        let job_b = Entity::from_raw_u32(3).unwrap();
        let mut pending_claims = PendingJobClaims::default();

        assert!(pending_claims.reserve_job(worker, job_a));
        assert!(pending_claims.reserve_jobs(worker, [job_a, job_b]));
        let reserved_jobs = pending_claims.reserved_jobs_for(worker).unwrap();
        assert_eq!(reserved_jobs.len(), 2);
        assert!(reserved_jobs.contains(&job_a));
        assert!(reserved_jobs.contains(&job_b));
        assert_eq!(pending_claims.len(), 2);
    }

    #[test]
    fn pending_job_claims_reject_overlaps_without_partial_extension() {
        let worker_a = Entity::from_raw_u32(1).unwrap();
        let worker_b = Entity::from_raw_u32(2).unwrap();
        let job_a = Entity::from_raw_u32(3).unwrap();
        let shared_job = Entity::from_raw_u32(4).unwrap();
        let worker_b_job = Entity::from_raw_u32(5).unwrap();
        let mut pending_claims = PendingJobClaims::default();

        assert!(pending_claims.reserve_jobs(worker_a, [job_a, shared_job]));
        assert!(!pending_claims.reserve_jobs(worker_b, [shared_job, worker_b_job]));
        let reserved_jobs = pending_claims.reserved_jobs_for(worker_a).unwrap();
        assert_eq!(reserved_jobs.len(), 2);
        assert!(reserved_jobs.contains(&job_a));
        assert!(reserved_jobs.contains(&shared_job));
        assert!(pending_claims.reserved_jobs_for(worker_b).is_none());
        assert_eq!(pending_claims.len(), 2);
    }
}
