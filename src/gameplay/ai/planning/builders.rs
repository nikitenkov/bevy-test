// Builder types for assembling activity plans with reservations and primitive sequences.

use super::*;
use crate::gameplay::ai::queries::{HungerFoodSourceKind, ResolvedHungerFoodSource};
use crate::gameplay::ai::{ApplyFieldWork, ConsumeCarriedResourceWork, FieldWorkActivity};
use crate::gameplay::jobs::FieldWorkStep;
use crate::prelude::GameTimeDuration;

/// Collects source and destination reservation requests for deferred
/// materialization.
#[derive(Debug, Default)]
pub struct PlannedReservations {
    sources: Vec<ReservationRequest>,
    destinations: Vec<ReservationRequest>,
}

impl PlannedReservations {
    /// Creates an empty `PlannedReservations`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a source reservation request.
    pub fn add_source(&mut self, request: ReservationRequest) {
        self.sources.push(request);
    }

    /// Adds a destination reservation request.
    pub fn add_destination(&mut self, request: ReservationRequest) {
        self.destinations.push(request);
    }

    /// Finalizes the collected requests into a pending reservation batch.
    pub fn build(
        self,
        source_failure: ActivityFailureReason,
        destination_failure: ActivityFailureReason,
    ) -> PendingReservationBatch {
        PendingReservationBatch::new(
            self.sources,
            source_failure,
            self.destinations,
            destination_failure,
        )
    }

    /// Returns true if no reservations have been added.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.destinations.is_empty()
    }

    /// Returns the number of source reservations.
    #[cfg(test)]
    pub fn source_count(&self) -> usize {
        self.sources.len()
    }
}

/// Builds an ordered sequence of `ActivityPrimitive` steps through semantic
/// helpers instead of raw pushing.
///
/// The internal vector is private; use the `build` methods to produce the
/// final `CurrentActivityPlan`.
#[derive(Debug, Default)]
pub struct ActivitySequenceBuilder {
    steps: Vec<ActivityPrimitive>,
}

impl ActivitySequenceBuilder {
    /// Creates an empty `ActivitySequenceBuilder`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a `MoveToEntity` primitive.
    pub fn move_to(&mut self, entity: Entity) -> &mut Self {
        self.steps.push(ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(entity),
        ));
        self
    }

    pub fn move_to_area(&mut self, area: crate::gameplay::world::GridRect) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(
                area,
            )));
        self
    }

    /// Appends a `PickUpFromInventory` primitive.
    pub fn pickup_inventory(
        &mut self,
        source: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(PickUpFromInventory {
                source,
                resource,
                amount,
            }));
        self
    }

    /// Appends a `ConsumeCarriedResource` primitive.
    pub fn consume_carried(
        &mut self,
        resource: settlement::ResourceId,
        amount: u32,
        need: NeedId,
        relief: f32,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(ConsumeCarriedResource {
                resource,
                amount,
                need,
                relief,
            }));
        self
    }

    /// Appends a timed `ConsumeCarriedResourceWork` primitive.
    pub fn consume_carried_work(
        &mut self,
        resource: settlement::ResourceId,
        amount: u32,
        duration: GameTimeDuration,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::timed(ConsumeCarriedResourceWork {
                resource,
                amount,
                duration,
            }));
        self
    }

    /// Appends a timed `RestWork` primitive.
    pub fn rest_work(
        &mut self,
        target_exhaustion: f32,
        recovery_per_hour: f32,
        duration: GameTimeDuration,
    ) -> &mut Self {
        self.steps.push(ActivityPrimitive::timed(RestWork {
            need: need_ids::REST,
            target_exhaustion,
            recovery_per_hour,
            duration,
        }));
        self
    }

    /// Appends an `EnterBuilding` primitive.
    pub fn enter_building(&mut self, building: Entity) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(EnterBuilding { building }));
        self
    }

    /// Appends an `ExitBuilding` primitive.
    pub fn exit_building(&mut self, building: Entity) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(ExitBuilding { building }));
        self
    }

    /// Appends a `DepositToConstruction` primitive.
    pub fn deposit_to_construction(
        &mut self,
        site: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(DepositToConstruction {
                site,
                resource,
                amount,
            }));
        self
    }

    /// Appends a `DepositToWorkstationInput` primitive.
    pub fn deposit_to_workstation_input(
        &mut self,
        workstation: Entity,
        input_target: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(DepositToWorkstationInput {
                workstation,
                input_target,
                resource,
                amount,
            }));
        self
    }

    /// Appends a `DepositToPublicStorage` primitive.
    pub fn deposit_to_public_storage(
        &mut self,
        destination: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(DepositToPublicStorage {
                destination,
                resource,
                amount,
            }));
        self
    }

    /// Appends a `PickUpFromWorkstationOutput` primitive.
    pub fn pickup_workstation_output(
        &mut self,
        workstation: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(PickUpFromWorkstationOutput {
                workstation,
                resource,
                amount,
            }));
        self
    }

    pub fn pickup_hunger_food_source(
        &mut self,
        food_source: &ResolvedHungerFoodSource,
    ) -> &mut Self {
        match food_source.kind {
            HungerFoodSourceKind::PublicStorage => {
                self.pickup_inventory(food_source.source, food_source.resource, food_source.amount)
            }
            HungerFoodSourceKind::WorkstationOutput => self.pickup_workstation_output(
                food_source.source,
                food_source.resource,
                food_source.amount,
            ),
        }
    }

    /// Appends a deposit primitive (generic for any deposit type).
    pub fn deposit(&mut self, primitive: ActivityPrimitive) -> &mut Self {
        self.steps.push(primitive);
        self
    }

    /// Appends a `PerformHarvestWork` primitive.
    pub fn perform_harvest_work(
        &mut self,
        source: Entity,
        resource: settlement::ResourceId,
        amount: u32,
        using_tool: bool,
        duration: GameTimeDuration,
    ) -> &mut Self {
        self.steps.push(ActivityPrimitive::timed(HarvestWork {
            source,
            resource,
            amount,
            using_tool,
            duration,
        }));
        self
    }

    /// Appends a `HarvestFromNode` primitive.
    pub fn harvest_from_node(
        &mut self,
        source: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> &mut Self {
        self.steps.push(ActivityPrimitive::instant(HarvestFromNode {
            source,
            resource,
            amount,
        }));
        self
    }

    /// Appends a `PerformHuntWork` primitive.
    pub fn perform_hunt_work(&mut self, target: Entity, duration: GameTimeDuration) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::timed(HuntWork { target, duration }));
        self
    }

    /// Appends a `ConstructionWork` primitive.
    pub fn perform_construction_work(
        &mut self,
        site: Entity,
        amount: u16,
        duration: GameTimeDuration,
    ) -> &mut Self {
        self.steps.push(ActivityPrimitive::timed(ConstructionWork {
            site,
            amount,
            duration,
        }));
        self
    }

    /// Appends an `ApplyConstructionWork` primitive.
    pub fn apply_construction_work(&mut self, site: Entity, amount: u16) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(ApplyConstructionWork {
                site,
                amount,
            }));
        self
    }

    /// Appends a `ForestryWork` primitive.
    pub fn perform_forestry_work(
        &mut self,
        sapling: Entity,
        duration: GameTimeDuration,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::timed(ForestryWork { sapling, duration }));
        self
    }

    pub fn perform_field_work(
        &mut self,
        field: Entity,
        target_cell: GridPosition,
        step: FieldWorkStep,
        duration: GameTimeDuration,
    ) -> &mut Self {
        self.steps.push(ActivityPrimitive::timed(FieldWorkActivity {
            field,
            target_cell,
            step,
            duration,
        }));
        self
    }

    /// Appends an `ApplyForestryWork` primitive.
    pub fn apply_forestry_work(&mut self, sapling: Entity) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(ApplyForestryWork { sapling }));
        self
    }

    pub fn apply_field_work_with_completion(
        &mut self,
        field: Entity,
        target_cell: GridPosition,
        step: FieldWorkStep,
        completed_job: Option<Entity>,
        seed: Option<crate::gameplay::ai::FieldWorkSeed>,
    ) -> &mut Self {
        self.steps.push(ActivityPrimitive::instant(ApplyFieldWork {
            field,
            target_cell,
            step,
            completed_job,
            seed,
            output: None,
        }));
        self
    }

    pub fn apply_field_work_output_with_completion(
        &mut self,
        field: Entity,
        target_cell: GridPosition,
        step: FieldWorkStep,
        completed_job: Option<Entity>,
        output: crate::gameplay::ai::FieldWorkOutput,
    ) -> &mut Self {
        self.steps.push(ActivityPrimitive::instant(ApplyFieldWork {
            field,
            target_cell,
            step,
            completed_job,
            seed: None,
            output: Some(output),
        }));
        self
    }

    /// Appends a `HuntTarget` primitive.
    pub fn hunt_target(&mut self, target: Entity) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(HuntTarget { target }));
        self
    }

    /// Appends a `PerformPortableRecipeWork` primitive.
    pub fn perform_portable_recipe_work(
        &mut self,
        recipe: crate::gameplay::crafting::RecipeId,
        amount: u16,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(PerformPortableRecipeWork {
                recipe,
                amount,
            }));
        self
    }

    /// Appends a `StartUnattendedRecipeProcess` primitive.
    pub fn start_unattended_recipe_process(
        &mut self,
        workstation: Entity,
        workbench: Entity,
        recipe: crate::gameplay::crafting::RecipeId,
        amount: u16,
        completed_job: Option<Entity>,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(StartUnattendedRecipeProcess {
                workstation,
                workbench,
                recipe,
                amount,
                completed_job,
            }));
        self
    }

    /// Appends an `UnloadUnattendedRecipeOutput` primitive.
    pub fn unload_unattended_recipe_output(
        &mut self,
        workstation: Entity,
        workbench: Entity,
        recipe: crate::gameplay::crafting::RecipeId,
        expected_output_amount: u32,
        completed_job: Option<Entity>,
    ) -> &mut Self {
        self.steps
            .push(ActivityPrimitive::instant(UnloadUnattendedRecipeOutput {
                workstation,
                workbench,
                recipe,
                expected_output_amount,
                completed_job,
            }));
        self
    }

    /// Wraps an activity with optional building enter/exit steps.
    ///
    /// If the building has `Enterable`, emits:
    /// - MoveToEntity(building)
    /// - EnterBuilding(building)
    /// - activity
    /// - ExitBuilding(building)
    ///
    /// Otherwise, emits:
    /// - MoveToEntity(building)
    /// - activity
    pub fn wrap_with_optional_building(
        &mut self,
        is_enterable: bool,
        building: Entity,
        activity: ActivityPrimitive,
    ) -> &mut Self {
        self.move_to(building);
        if is_enterable {
            self.enter_building(building);
            self.steps.push(activity);
            self.exit_building(building);
        } else {
            self.steps.push(activity);
        }
        self
    }

    /// Consumes the builder and returns a deferred activity plan.
    pub fn build(self, owner: ActivityPlanOwner) -> DeferredActivityPlan {
        DeferredActivityPlan::ready(CurrentActivityPlan::new(owner, self.steps))
    }

    /// Consumes the builder and returns a deferred activity plan with reservations.
    pub fn build_with_reservations(
        self,
        owner: ActivityPlanOwner,
        reservations: PendingReservationBatch,
    ) -> DeferredActivityPlan {
        DeferredActivityPlan::ready(CurrentActivityPlan::new(owner, self.steps))
            .with_reservations(reservations)
    }

    /// Returns the current number of steps.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Returns true if no steps have been added.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Returns the collected steps (for testing).
    #[cfg(test)]
    pub fn steps(&self) -> &[ActivityPrimitive] {
        &self.steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn planned_reservations_starts_empty() {
        let reservations = PlannedReservations::new();
        assert!(reservations.is_empty());
        assert_eq!(reservations.source_count(), 0);
    }

    #[test]
    fn planned_reservations_accumulates_sources() {
        let mut reservations = PlannedReservations::new();

        reservations.add_source(ReservationRequest {
            target: Entity::from_bits(1),
            resource: test_id("sticks"),
            amount: 5,
            kind: ReservationKind::Source,
            purpose: reservation_purposes::PUBLIC_STORAGE_SOURCE,
        });

        assert!(!reservations.is_empty());
        assert_eq!(reservations.source_count(), 1);
    }

    #[test]
    fn activity_sequence_builder_starts_empty() {
        let seq = ActivitySequenceBuilder::new();
        assert!(seq.is_empty());
        assert_eq!(seq.len(), 0);
    }

    #[test]
    fn activity_sequence_builder_move_to() {
        let mut seq = ActivitySequenceBuilder::new();
        let entity = Entity::from_bits(1);

        seq.move_to(entity);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(entity))
        );
    }

    #[test]
    fn activity_sequence_builder_pickup_inventory() {
        let mut seq = ActivitySequenceBuilder::new();
        let source = Entity::from_bits(1);

        seq.pickup_inventory(source, test_id("sticks"), 5);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::instant(PickUpFromInventory {
                source,
                resource: test_id("sticks"),
                amount: 5,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_pickup_public_hunger_food_source() {
        let mut seq = ActivitySequenceBuilder::new();
        let source = ResolvedHungerFoodSource::public_storage(
            Entity::from_bits(1),
            test_id("cooked_fish"),
            1,
        );

        seq.pickup_hunger_food_source(&source);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::instant(PickUpFromInventory {
                source: source.source,
                resource: test_id("cooked_fish"),
                amount: 1,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_pickup_workstation_hunger_food_source() {
        let mut seq = ActivitySequenceBuilder::new();
        let source = ResolvedHungerFoodSource::workstation_output(
            Entity::from_bits(2),
            test_id("dried_fish"),
            1,
        );

        seq.pickup_hunger_food_source(&source);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::instant(PickUpFromWorkstationOutput {
                workstation: source.source,
                resource: test_id("dried_fish"),
                amount: 1,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_consume_carried() {
        let mut seq = ActivitySequenceBuilder::new();

        seq.consume_carried(test_id("cooked_fish"), 1, need_ids::HUNGER, 70.0);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::instant(ConsumeCarriedResource {
                resource: test_id("cooked_fish"),
                amount: 1,
                need: need_ids::HUNGER,
                relief: 70.0,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_start_unattended_recipe_process() {
        let mut seq = ActivitySequenceBuilder::new();
        let workstation = Entity::from_bits(1);
        let workbench = Entity::from_bits(2);

        seq.start_unattended_recipe_process(workstation, workbench, CRAFT_WOODEN_HARPOON, 60, None);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::instant(StartUnattendedRecipeProcess {
                workstation,
                workbench,
                recipe: CRAFT_WOODEN_HARPOON,
                amount: 60,
                completed_job: None,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_unload_unattended_recipe_output() {
        let mut seq = ActivitySequenceBuilder::new();
        let workstation = Entity::from_bits(1);
        let workbench = Entity::from_bits(2);

        seq.unload_unattended_recipe_output(workstation, workbench, CRAFT_WOODEN_HARPOON, 3, None);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::instant(UnloadUnattendedRecipeOutput {
                workstation,
                workbench,
                recipe: CRAFT_WOODEN_HARPOON,
                expected_output_amount: 3,
                completed_job: None,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_rest_work() {
        let mut seq = ActivitySequenceBuilder::new();
        let duration = GameTimeDuration::from_hours(2);

        seq.rest_work(0.0, 12.0, duration);

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0].as_timed::<RestWork>(),
            Some(&RestWork {
                need: need_ids::REST,
                target_exhaustion: 0.0,
                recovery_per_hour: 12.0,
                duration,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_wrap_with_optional_building_enterable() {
        let building = Entity::from_bits(1);
        let duration = GameTimeDuration::from_hours(2);

        let mut seq = ActivitySequenceBuilder::new();
        seq.wrap_with_optional_building(
            true,
            building,
            ActivityPrimitive::timed(RestWork {
                need: need_ids::REST,
                target_exhaustion: 0.0,
                recovery_per_hour: 12.0,
                duration,
            }),
        );

        assert_eq!(seq.len(), 4);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(building))
        );
        assert_eq!(
            seq.steps()[1],
            ActivityPrimitive::instant(EnterBuilding { building })
        );
        assert_eq!(
            seq.steps()[2].as_timed::<RestWork>(),
            Some(&RestWork {
                need: need_ids::REST,
                target_exhaustion: 0.0,
                recovery_per_hour: 12.0,
                duration,
            })
        );
        assert_eq!(
            seq.steps()[3],
            ActivityPrimitive::instant(ExitBuilding { building })
        );
    }

    #[test]
    fn activity_sequence_builder_wrap_with_optional_building_non_enterable() {
        let building = Entity::from_bits(1);
        let duration = GameTimeDuration::from_hours(2);

        let mut seq = ActivitySequenceBuilder::new();
        seq.wrap_with_optional_building(
            false,
            building,
            ActivityPrimitive::timed(RestWork {
                need: need_ids::REST,
                target_exhaustion: 0.0,
                recovery_per_hour: 12.0,
                duration,
            }),
        );

        assert_eq!(seq.len(), 2);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(building))
        );
        assert_eq!(
            seq.steps()[1].as_timed::<RestWork>(),
            Some(&RestWork {
                need: need_ids::REST,
                target_exhaustion: 0.0,
                recovery_per_hour: 12.0,
                duration,
            })
        );
    }

    #[test]
    fn activity_sequence_builder_build_produces_plan() {
        let mut seq = ActivitySequenceBuilder::new();
        let entity = Entity::from_bits(1);

        seq.move_to(entity)
            .rest_work(0.0, 12.0, GameTimeDuration::from_hours(2));

        let plan = seq.build(ActivityPlanOwner::Need(need_ids::REST));
        let mut world = World::new();
        let plan = plan.materialize(&mut world, Entity::PLACEHOLDER).unwrap();

        assert_eq!(plan.owner(), ActivityPlanOwner::Need(need_ids::REST));
        assert_eq!(plan.step_count(), 2);
    }

    #[test]
    fn activity_sequence_builder_build_with_reservations() {
        let mut seq = ActivitySequenceBuilder::new();
        let entity = Entity::from_bits(1);

        seq.move_to(entity);

        let plan = seq.build_with_reservations(
            ActivityPlanOwner::Need(need_ids::HUNGER),
            PlannedReservations::new().build(
                ActivityFailureReason::MissingResource,
                ActivityFailureReason::InvalidDestination,
            ),
        );

        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let agent = world.spawn(BelongsToSettlement(settlement)).id();
        assert_eq!(
            plan.materialize(&mut world, agent).unwrap().owner(),
            ActivityPlanOwner::Need(need_ids::HUNGER)
        );
    }
}
