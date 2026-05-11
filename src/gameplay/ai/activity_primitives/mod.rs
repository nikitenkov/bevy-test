use crate::prelude::*;
use serde::{Deserialize, Serialize};
use strum::IntoStaticStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr)]
pub enum MovementFailureReason {
    InvalidStart,
    DestinationInvalid,
    NoReachableApproach,
    ReplanLimitReached,
    Stuck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr)]
pub enum ActivityFailureReason {
    InvalidJob,
    InvalidSource,
    InvalidDestination,
    NoUsablePublicStorage,
    MissingResource,
    UnsupportedRecipe,
    Navigation(MovementFailureReason),
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect, Serialize, Deserialize,
)]
pub struct NeedId(pub u64);

impl NeedId {
    pub const fn from_authored_key(key: &str) -> Self {
        Self(stable_need_key_hash(key))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

const fn stable_need_key_hash(key: &str) -> u64 {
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

pub mod need_ids {
    use super::NeedId;

    pub const HUNGER: NeedId = NeedId::from_authored_key("hunger");
    pub const THIRST: NeedId = NeedId::from_authored_key("thirst");
    pub const REST: NeedId = NeedId::from_authored_key("rest");
}

#[derive(Debug, Clone, Copy, PartialEq, IntoStaticStr)]
pub enum MovementPrimitive {
    MoveToEntity(Entity),
    MoveToArea(GridRect),
}

pub trait TimedActivity: Send + Sync + std::fmt::Debug + 'static {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor;
    fn duration(&self) -> GameTimeDuration;
    fn tick(&self, _agent: Entity) {}
    fn clone_box(&self) -> Box<dyn TimedActivity>;
    fn as_any(&self) -> &dyn std::any::Any;
    fn eq_activity(&self, other: &dyn TimedActivity) -> bool;
}

impl Clone for Box<dyn TimedActivity> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl PartialEq for Box<dyn TimedActivity> {
    fn eq(&self, other: &Self) -> bool {
        self.eq_activity(&**other)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HarvestWork {
    pub source: Entity,
    pub resource: ResourceId,
    pub amount: u32,
    pub using_tool: bool,
    pub duration: GameTimeDuration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HuntWork {
    pub target: Entity,
    pub duration: GameTimeDuration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionWork {
    pub site: Entity,
    pub amount: u16,
    pub duration: GameTimeDuration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ForestryWork {
    pub sapling: Entity,
    pub duration: GameTimeDuration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldWorkActivity {
    pub field: Entity,
    pub target_cell: GridPosition,
    pub step: FieldWorkStep,
    pub duration: GameTimeDuration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldWorkSeed {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldWorkOutput {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConsumeCarriedResourceWork {
    pub resource: ResourceId,
    pub amount: u32,
    pub duration: GameTimeDuration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestWork {
    pub need: NeedId,
    pub target_exhaustion: f32,
    pub recovery_per_hour: f32,
    pub duration: GameTimeDuration,
}

macro_rules! impl_timed_activity_boilerplate {
    ($type:ty) => {
        fn duration(&self) -> GameTimeDuration {
            self.duration
        }
        fn clone_box(&self) -> Box<dyn TimedActivity> {
            Box::new(self.clone())
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn eq_activity(&self, other: &dyn TimedActivity) -> bool {
            other.as_any().downcast_ref::<Self>().is_some_and(|o| {
                // We compare identity fields; duration is ignored for identity matching.
                let mut this = self.clone();
                let mut that = o.clone();
                this.duration = GameTimeDuration::from_hours(0);
                that.duration = GameTimeDuration::from_hours(0);
                this == that
            })
        }
    };
}

impl TimedActivity for HarvestWork {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::HarvestWork {
            source: self.source,
            using_tool: self.using_tool,
            remaining_duration: self.duration,
        }
    }
    impl_timed_activity_boilerplate!(HarvestWork);
}

impl TimedActivity for HuntWork {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::HuntWork {
            target: self.target,
            remaining_duration: self.duration,
        }
    }
    impl_timed_activity_boilerplate!(HuntWork);
}

impl TimedActivity for ConstructionWork {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ConstructionWork {
            site: self.site,
            amount: self.amount,
        }
    }
    impl_timed_activity_boilerplate!(ConstructionWork);
}

impl TimedActivity for ForestryWork {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ForestryWork {
            sapling: self.sapling,
        }
    }
    impl_timed_activity_boilerplate!(ForestryWork);
}

impl TimedActivity for FieldWorkActivity {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::FieldWork {
            field: self.field,
            step: self.step,
            target_cell: self.target_cell,
            remaining_duration: self.duration,
        }
    }
    impl_timed_activity_boilerplate!(FieldWorkActivity);
}

impl TimedActivity for ConsumeCarriedResourceWork {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ConsumeCarriedResourceWork {
            resource: self.resource,
            amount: self.amount,
            remaining_duration: self.duration,
        }
    }
    impl_timed_activity_boilerplate!(ConsumeCarriedResourceWork);
}

impl TimedActivity for RestWork {
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::RestWork {
            remaining_duration: self.duration,
        }
    }
    impl_timed_activity_boilerplate!(RestWork);
}

#[derive(Event, Debug, Clone)]
pub struct ExecuteActivity<T> {
    pub agent: Entity,
    pub activity: T,
}

pub trait InstantActivity: Send + Sync + std::fmt::Debug + 'static {
    fn execute(&self, agent: Entity, commands: &mut Commands);
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor;
    fn clone_box(&self) -> Box<dyn InstantActivity>;
    fn as_any(&self) -> &dyn std::any::Any;
    fn eq_activity(&self, other: &dyn InstantActivity) -> bool;
}

impl Clone for Box<dyn InstantActivity> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl PartialEq for Box<dyn InstantActivity> {
    fn eq(&self, other: &Self) -> bool {
        self.eq_activity(&**other)
    }
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct HarvestFromNode {
    pub source: Entity,
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct PickUpFromInventory {
    pub source: Entity,
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct PickUpFromWorkstationOutput {
    pub workstation: Entity,
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct DepositToPublicStorage {
    pub destination: Entity,
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct DepositToConstruction {
    pub site: Entity,
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct DepositToWorkstationInput {
    pub workstation: Entity,
    pub input_target: Entity,
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct HuntTarget {
    pub target: Entity,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct ApplyConstructionWork {
    pub site: Entity,
    pub amount: u16,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct ApplyForestryWork {
    pub sapling: Entity,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct ApplyFieldWork {
    pub field: Entity,
    pub target_cell: GridPosition,
    pub step: FieldWorkStep,
    pub completed_job: Option<Entity>,
    pub seed: Option<FieldWorkSeed>,
    pub output: Option<FieldWorkOutput>,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct PerformRecipeWork {
    pub workstation: Entity,
    pub workbench: Entity,
    pub recipe: RecipeId,
    pub amount: u16,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct StartUnattendedRecipeProcess {
    pub workstation: Entity,
    pub workbench: Entity,
    pub recipe: RecipeId,
    pub amount: u16,
    pub completed_job: Option<Entity>,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct UnloadUnattendedRecipeOutput {
    pub workstation: Entity,
    pub workbench: Entity,
    pub recipe: RecipeId,
    pub expected_output_amount: u32,
    pub completed_job: Option<Entity>,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct PerformPortableRecipeWork {
    pub recipe: RecipeId,
    pub amount: u16,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct ConsumeCarriedResource {
    pub resource: ResourceId,
    pub amount: u32,
    pub need: NeedId,
    pub relief: f32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct Drink {
    pub need: NeedId,
    pub relief: f32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct Forage {
    pub need: NeedId,
    pub relief: f32,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct EnterBuilding {
    pub building: Entity,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub struct ExitBuilding {
    pub building: Entity,
}

macro_rules! impl_instant_activity_boilerplate {
    ($type:ty) => {
        fn clone_box(&self) -> Box<dyn InstantActivity> {
            Box::new(self.clone())
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn eq_activity(&self, other: &dyn InstantActivity) -> bool {
            other
                .as_any()
                .downcast_ref::<Self>()
                .is_some_and(|o| self == o)
        }
    };
}

impl InstantActivity for HarvestFromNode {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Harvest {
            source: self.source,
            resource: self.resource,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(HarvestFromNode);
}

impl InstantActivity for PickUpFromInventory {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::PickUp {
            source: self.source,
            resource: self.resource,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(PickUpFromInventory);
}

impl InstantActivity for PickUpFromWorkstationOutput {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Collect {
            workstation: self.workstation,
            resource: self.resource,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(PickUpFromWorkstationOutput);
}

impl InstantActivity for DepositToPublicStorage {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Store {
            destination: self.destination,
            resource: self.resource,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(DepositToPublicStorage);
}

impl InstantActivity for DepositToConstruction {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Deliver {
            site: self.site,
            resource: self.resource,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(DepositToConstruction);
}

impl InstantActivity for DepositToWorkstationInput {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Feed {
            workstation: self.workstation,
            input_target: self.input_target,
            resource: self.resource,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(DepositToWorkstationInput);
}

impl InstantActivity for HuntTarget {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Strike {
            target: self.target,
        }
    }
    impl_instant_activity_boilerplate!(HuntTarget);
}

impl InstantActivity for ApplyConstructionWork {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ConstructionWork {
            site: self.site,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(ApplyConstructionWork);
}

impl InstantActivity for ApplyForestryWork {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ForestryWork {
            sapling: self.sapling,
        }
    }
    impl_instant_activity_boilerplate!(ApplyForestryWork);
}

impl InstantActivity for ApplyFieldWork {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ApplyFieldWork {
            field: self.field,
            step: self.step,
            target_cell: self.target_cell,
        }
    }
    impl_instant_activity_boilerplate!(ApplyFieldWork);
}

impl InstantActivity for PerformRecipeWork {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::RecipeWork {
            workstation: self.workstation,
            workbench: self.workbench,
            recipe: self.recipe,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(PerformRecipeWork);
}

impl InstantActivity for StartUnattendedRecipeProcess {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::StartUnattendedRecipeProcess {
            workstation: self.workstation,
            workbench: self.workbench,
            recipe: self.recipe,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(StartUnattendedRecipeProcess);
}

impl InstantActivity for UnloadUnattendedRecipeOutput {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::UnloadUnattendedRecipeOutput {
            workstation: self.workstation,
            workbench: self.workbench,
            recipe: self.recipe,
            expected_output_amount: self.expected_output_amount,
        }
    }
    impl_instant_activity_boilerplate!(UnloadUnattendedRecipeOutput);
}

impl InstantActivity for PerformPortableRecipeWork {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::PortableRecipeWork {
            recipe: self.recipe,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(PerformPortableRecipeWork);
}

impl InstantActivity for ConsumeCarriedResource {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ConsumeCarriedResource {
            resource: self.resource,
            amount: self.amount,
        }
    }
    impl_instant_activity_boilerplate!(ConsumeCarriedResource);
}

impl InstantActivity for Drink {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Drink
    }
    impl_instant_activity_boilerplate!(Drink);
}

impl InstantActivity for Forage {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::Forage
    }
    impl_instant_activity_boilerplate!(Forage);
}

impl InstantActivity for EnterBuilding {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::EnterBuilding {
            building: self.building,
        }
    }
    impl_instant_activity_boilerplate!(EnterBuilding);
}

impl InstantActivity for ExitBuilding {
    fn execute(&self, agent: Entity, commands: &mut Commands) {
        commands.trigger(ExecuteActivity {
            agent,
            activity: self.clone(),
        });
    }
    fn presentation_descriptor(
        &self,
    ) -> crate::gameplay::read_model::activity::ActivityPresentationDescriptor {
        crate::gameplay::read_model::activity::ActivityPresentationDescriptor::ExitBuilding {
            building: self.building,
        }
    }
    impl_instant_activity_boilerplate!(ExitBuilding);
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActivityPrimitive {
    Movement(MovementPrimitive),
    Timed(Box<dyn TimedActivity>),
    Instant(Box<dyn InstantActivity>),
}

impl ActivityPrimitive {
    pub fn timed<T: TimedActivity>(activity: T) -> Self {
        Self::Timed(Box::new(activity))
    }

    pub fn instant<T: InstantActivity>(activity: T) -> Self {
        Self::Instant(Box::new(activity))
    }

    pub fn is_timed<T: 'static>(&self) -> bool {
        match self {
            Self::Timed(t) => t.as_any().is::<T>(),
            _ => false,
        }
    }

    pub fn as_timed<T: 'static>(&self) -> Option<&T> {
        match self {
            Self::Timed(t) => t.as_any().downcast_ref::<T>(),
            _ => None,
        }
    }

    pub fn is_instant<T: 'static>(&self) -> bool {
        match self {
            Self::Instant(i) => i.as_any().is::<T>(),
            _ => false,
        }
    }

    pub fn as_instant<T: 'static>(&self) -> Option<&T> {
        match self {
            Self::Instant(i) => i.as_any().downcast_ref::<T>(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_steps_duration(steps: u16) -> GameTimeDuration {
        GameTimeDuration::from_fixed_steps(steps, &GameTimeConfig::default())
    }

    #[test]
    fn timed_rest_work_identity_ignores_duration() {
        let short = ActivityPrimitive::timed(RestWork {
            need: need_ids::REST,
            target_exhaustion: 0.0,
            recovery_per_hour: 12.5,
            duration: fixed_steps_duration(4),
        });
        let long = ActivityPrimitive::timed(RestWork {
            need: need_ids::REST,
            target_exhaustion: 0.0,
            recovery_per_hour: 12.5,
            duration: fixed_steps_duration(16),
        });

        assert_eq!(short, long);
    }

    #[test]
    fn timed_rest_work_round_trips_through_activity_primitive() {
        let activity = ActivityPrimitive::timed(RestWork {
            need: need_ids::REST,
            target_exhaustion: 0.0,
            recovery_per_hour: 9.0,
            duration: fixed_steps_duration(8),
        });

        let rest = activity
            .as_timed::<RestWork>()
            .expect("timed activity should expose RestWork");
        assert_eq!(rest.need, need_ids::REST);
        assert_eq!(rest.target_exhaustion, 0.0);
        assert_eq!(rest.recovery_per_hour, 9.0);
        assert_eq!(rest.duration, fixed_steps_duration(8));
    }
}
