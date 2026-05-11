use serde::{Deserialize, Serialize};
use strum::IntoStaticStr;

use super::macros::impl_entity_collection;
use crate::gameplay::world::{GameTimeDuration, GameTimer};
use crate::prelude::*;

pub use crate::gameplay::ai::LivingMaturationTimer as ChildMaturation;
pub use crate::gameplay::ai::LivingSex as CitizenSex;

macro_rules! game_timer_component {
    ($name:ident) => {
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
        pub struct $name(GameTimer);

        impl $name {
            pub fn new(required: GameTimeDuration) -> Self {
                Self(GameTimer::new(required))
            }

            pub fn with_elapsed(self, elapsed: GameTimeDuration) -> Self {
                Self(self.0.with_elapsed(elapsed))
            }
        }
    };
}

game_timer_component!(IndependenceTimer);
game_timer_component!(PartnerSeekingTimer);
game_timer_component!(IndependenceRetryTimer);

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
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum CitizenLifeStage {
    Child,
    #[default]
    Adult,
}

impl CitizenLifeStage {
    pub const fn maturity_stage(self) -> LivingMaturityStage {
        match self {
            Self::Child => LivingMaturityStage::Juvenile,
            Self::Adult => LivingMaturityStage::Adult,
        }
    }
}

impl From<CitizenLifeStage> for LivingMaturityStage {
    fn from(value: CitizenLifeStage) -> Self {
        value.maturity_stage()
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
#[require(
    crate::gameplay::ai::LivingAgent,
    crate::gameplay::ai::AiProfileIdentity = crate::gameplay::ai::AiProfileIdentity::citizen(),
    crate::gameplay::ai::LivingMaturityStage,
    crate::gameplay::ai::PlanRefreshState,
    CitizenLifeStage,
    CitizenSex,
    CitizenCapabilities,
    CitizenFamily,
    crate::gameplay::presentation::runtime::animation::WalkerPresentation,
    crate::gameplay::presentation::runtime::animation::CitizenAnimationContext
)]
pub struct Citizen;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct CitizenCapabilities {
    pub can_claim_jobs: bool,
    pub can_haul_resources: bool,
    pub can_build: bool,
    pub can_execute_recipes: bool,
}

impl Default for CitizenCapabilities {
    fn default() -> Self {
        Self::for_life_stage(CitizenLifeStage::Adult)
    }
}

impl CitizenCapabilities {
    pub const fn for_life_stage(life_stage: CitizenLifeStage) -> Self {
        match life_stage {
            CitizenLifeStage::Child => Self {
                can_claim_jobs: false,
                can_haul_resources: false,
                can_build: false,
                can_execute_recipes: false,
            },
            CitizenLifeStage::Adult => Self {
                can_claim_jobs: true,
                can_haul_resources: true,
                can_build: true,
                can_execute_recipes: true,
            },
        }
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct CitizenFamily {
    partner: Option<Entity>,
    parents: [Option<Entity>; 2],
}

impl CitizenFamily {
    pub const fn partner(self) -> Option<Entity> {
        self.partner
    }

    pub const fn set_partner(&mut self, partner: Option<Entity>) {
        self.partner = partner;
    }

    pub const fn parent_slots(self) -> [Option<Entity>; 2] {
        self.parents
    }

    pub const fn set_parents(&mut self, parents: [Option<Entity>; 2]) {
        self.parents = parents;
    }

    pub fn parents(self) -> impl Iterator<Item = Entity> {
        self.parents.into_iter().flatten()
    }

    pub fn dependent_count(self) -> usize {
        self.parents().count()
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = HouseholdMembers)]
pub struct BelongsToHousehold(pub Entity);

impl BelongsToHousehold {
    pub const fn household(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = BelongsToHousehold)]
pub struct HouseholdMembers(Vec<Entity>);

impl_entity_collection!(HouseholdMembers, 0);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = ResidentHouseholds)]
pub struct HouseholdResidence(pub Entity);

impl HouseholdResidence {
    pub const fn residence(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = HouseholdResidence)]
pub struct ResidentHouseholds(Vec<Entity>);

impl_entity_collection!(ResidentHouseholds, 0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub struct HouseholdCouple {
    pub first_parent: Entity,
    pub second_parent: Entity,
}

impl HouseholdCouple {
    pub const fn new(first_parent: Entity, second_parent: Entity) -> Self {
        Self {
            first_parent,
            second_parent,
        }
    }

    pub const fn parents(self) -> [Entity; 2] {
        [self.first_parent, self.second_parent]
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct HouseholdGrowthState {
    couple: Option<HouseholdCouple>,
    birth_progress: GameTimeDuration,
    birth_interval: GameTimeDuration,
}

impl Default for HouseholdGrowthState {
    fn default() -> Self {
        Self {
            couple: None,
            birth_progress: GameTimeDuration::from_hours(0),
            birth_interval: super::DEFAULT_BIRTH_INTERVAL,
        }
    }
}

impl HouseholdGrowthState {
    pub const fn couple(self) -> Option<HouseholdCouple> {
        self.couple
    }

    pub const fn set_couple(&mut self, couple: Option<HouseholdCouple>) {
        self.couple = couple;
    }

    pub const fn birth_progress(self) -> GameTimeDuration {
        self.birth_progress
    }

    pub const fn birth_interval(self) -> GameTimeDuration {
        self.birth_interval
    }

    pub const fn set_birth_interval(&mut self, birth_interval: GameTimeDuration) {
        self.birth_interval = birth_interval;
    }

    pub const fn with_birth_interval(mut self, birth_interval: GameTimeDuration) -> Self {
        self.birth_interval = birth_interval;
        self
    }

    pub const fn with_couple(mut self, couple: HouseholdCouple) -> Self {
        self.couple = Some(couple);
        self
    }

    pub const fn with_elapsed(mut self, elapsed: GameTimeDuration) -> Self {
        self.birth_progress = elapsed;
        self
    }

    pub const fn reset_progress(&mut self) {
        self.birth_progress = GameTimeDuration::from_hours(0);
    }

    pub fn advance_progress(&mut self, delta: GameTimeDuration) {
        self.birth_progress = self
            .birth_progress
            .saturating_add(delta)
            .min(self.birth_interval);
    }

    pub fn ready_for_birth(self) -> bool {
        self.birth_progress >= self.birth_interval
    }
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(HouseholdGrowthState)]
pub struct Household;

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct SettlementJob;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(crate::gameplay::economy::DepletableStorage)]
pub struct StarterStash;
