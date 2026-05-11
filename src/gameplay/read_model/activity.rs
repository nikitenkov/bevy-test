use crate::gameplay::ai::{ActivityPrimitive, MovementPrimitive};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityPresentationDescriptor {
    MoveToEntity {
        target: Entity,
    },
    MoveToArea {
        area: GridRect,
    },
    Harvest {
        source: Entity,
        resource: ResourceId,
        amount: u32,
    },
    PickUp {
        source: Entity,
        resource: ResourceId,
        amount: u32,
    },
    Collect {
        workstation: Entity,
        resource: ResourceId,
        amount: u32,
    },
    Store {
        destination: Entity,
        resource: ResourceId,
        amount: u32,
    },
    Deliver {
        site: Entity,
        resource: ResourceId,
        amount: u32,
    },
    Feed {
        workstation: Entity,
        input_target: Entity,
        resource: ResourceId,
        amount: u32,
    },
    HarvestWork {
        source: Entity,
        using_tool: bool,
        remaining_duration: GameTimeDuration,
    },
    HuntWork {
        target: Entity,
        remaining_duration: GameTimeDuration,
    },
    Strike {
        target: Entity,
    },
    ConstructionWork {
        site: Entity,
        amount: u16,
    },
    ForestryWork {
        sapling: Entity,
    },
    FieldWork {
        field: Entity,
        step: FieldWorkStep,
        target_cell: GridPosition,
        remaining_duration: GameTimeDuration,
    },
    ApplyFieldWork {
        field: Entity,
        step: FieldWorkStep,
        target_cell: GridPosition,
    },
    RecipeWork {
        workstation: Entity,
        workbench: Entity,
        recipe: RecipeId,
        amount: u16,
    },
    StartUnattendedRecipeProcess {
        workstation: Entity,
        workbench: Entity,
        recipe: RecipeId,
        amount: u16,
    },
    UnloadUnattendedRecipeOutput {
        workstation: Entity,
        workbench: Entity,
        recipe: RecipeId,
        expected_output_amount: u32,
    },
    PortableRecipeWork {
        recipe: RecipeId,
        amount: u16,
    },
    RestWork {
        remaining_duration: GameTimeDuration,
    },
    ConsumeCarriedResourceWork {
        resource: ResourceId,
        amount: u32,
        remaining_duration: GameTimeDuration,
    },
    ConsumeCarriedResource {
        resource: ResourceId,
        amount: u32,
    },
    Drink,
    Forage,
    EnterBuilding {
        building: Entity,
    },
    ExitBuilding {
        building: Entity,
    },
}

pub fn describe_activity(activity: &ActivityPrimitive) -> ActivityPresentationDescriptor {
    match activity {
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(target)) => {
            ActivityPresentationDescriptor::MoveToEntity { target: *target }
        }
        ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(area)) => {
            ActivityPresentationDescriptor::MoveToArea { area: *area }
        }
        ActivityPrimitive::Timed(activity) => activity.presentation_descriptor(),
        ActivityPrimitive::Instant(activity) => activity.presentation_descriptor(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::{
        ApplyConstructionWork, ApplyFieldWork, ApplyForestryWork, ConstructionWork,
        ConsumeCarriedResource, ConsumeCarriedResourceWork, DepositToConstruction,
        DepositToPublicStorage, DepositToWorkstationInput, Drink, EnterBuilding, ExitBuilding,
        FieldWorkActivity, Forage, ForestryWork, HarvestFromNode, HarvestWork, HuntTarget,
        HuntWork, PerformPortableRecipeWork, PerformRecipeWork, PickUpFromInventory,
        PickUpFromWorkstationOutput, RestWork, StartUnattendedRecipeProcess,
        UnloadUnattendedRecipeOutput, need_ids,
    };

    fn fixed_steps_duration(steps: u16) -> GameTimeDuration {
        GameTimeDuration::from_fixed_steps(steps, &GameTimeConfig::default())
    }

    fn test_entities() -> (Entity, Entity, Entity, Entity, Entity) {
        let mut world = World::new();
        let source = world.spawn_empty().id();
        let workstation = world.spawn_empty().id();
        let site = world.spawn_empty().id();
        let target = world.spawn_empty().id();
        let building = world.spawn_empty().id();
        (source, workstation, site, target, building)
    }

    #[test]
    fn describe_activity_maps_movement_and_timed_variants() {
        let (source, workstation, site, target, _building) = test_entities();

        assert_eq!(
            describe_activity(&ActivityPrimitive::Movement(
                MovementPrimitive::MoveToEntity(source,)
            )),
            ActivityPresentationDescriptor::MoveToEntity { target: source }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(
                GridRect::new(2, 4, 5, 3),
            ))),
            ActivityPresentationDescriptor::MoveToArea {
                area: GridRect::new(2, 4, 5, 3),
            }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::timed(HarvestWork {
                source,
                resource: test_id("berries"),
                amount: 2,
                using_tool: true,
                duration: fixed_steps_duration(9),
            })),
            ActivityPresentationDescriptor::HarvestWork {
                source,
                using_tool: true,
                remaining_duration: fixed_steps_duration(9),
            }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::timed(HuntWork {
                target,
                duration: fixed_steps_duration(12),
            })),
            ActivityPresentationDescriptor::HuntWork {
                target,
                remaining_duration: fixed_steps_duration(12),
            }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::timed(ConstructionWork {
                site,
                amount: 14,
                duration: fixed_steps_duration(28),
            })),
            ActivityPresentationDescriptor::ConstructionWork { site, amount: 14 }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::timed(ForestryWork {
                sapling: source,
                duration: fixed_steps_duration(6),
            })),
            ActivityPresentationDescriptor::ForestryWork { sapling: source }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::timed(FieldWorkActivity {
                field: source,
                target_cell: GridPosition::new(3, 4),
                step: FieldWorkStep::Sowing,
                duration: fixed_steps_duration(9),
            })),
            ActivityPresentationDescriptor::FieldWork {
                field: source,
                step: FieldWorkStep::Sowing,
                target_cell: GridPosition::new(3, 4),
                remaining_duration: fixed_steps_duration(9),
            }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::timed(ConsumeCarriedResourceWork {
                resource: test_id("barley_sheaf"),
                amount: 1,
                duration: fixed_steps_duration(20),
            })),
            ActivityPresentationDescriptor::ConsumeCarriedResourceWork {
                resource: test_id("barley_sheaf"),
                amount: 1,
                remaining_duration: fixed_steps_duration(20),
            }
        );
        assert_eq!(
            describe_activity(&ActivityPrimitive::timed(RestWork {
                need: need_ids::REST,
                target_exhaustion: 0.0,
                recovery_per_hour: 12.0,
                duration: fixed_steps_duration(18),
            })),
            ActivityPresentationDescriptor::RestWork {
                remaining_duration: fixed_steps_duration(18),
            }
        );
        assert_ne!(
            describe_activity(&ActivityPrimitive::instant(PerformRecipeWork {
                workstation,
                workbench: workstation,
                recipe: CRAFT_WOODEN_HARPOON,
                amount: 60,
            })),
            ActivityPresentationDescriptor::ConstructionWork { site, amount: 14 }
        );
    }

    #[test]
    fn describe_activity_maps_all_current_instant_activity_variants() {
        let (source, workstation, site, target, building) = test_entities();

        let cases = [
            (
                ActivityPrimitive::instant(HarvestFromNode {
                    source,
                    resource: test_id("berries"),
                    amount: 4,
                }),
                ActivityPresentationDescriptor::Harvest {
                    source,
                    resource: test_id("berries"),
                    amount: 4,
                },
            ),
            (
                ActivityPrimitive::instant(PickUpFromInventory {
                    source,
                    resource: test_id("sticks"),
                    amount: 3,
                }),
                ActivityPresentationDescriptor::PickUp {
                    source,
                    resource: test_id("sticks"),
                    amount: 3,
                },
            ),
            (
                ActivityPrimitive::instant(PickUpFromWorkstationOutput {
                    workstation,
                    resource: test_id("wooden_harpoon"),
                    amount: 1,
                }),
                ActivityPresentationDescriptor::Collect {
                    workstation,
                    resource: test_id("wooden_harpoon"),
                    amount: 1,
                },
            ),
            (
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: workstation,
                    resource: test_id("sticks"),
                    amount: 6,
                }),
                ActivityPresentationDescriptor::Store {
                    destination: workstation,
                    resource: test_id("sticks"),
                    amount: 6,
                },
            ),
            (
                ActivityPrimitive::instant(DepositToConstruction {
                    site,
                    resource: test_id("stone"),
                    amount: 8,
                }),
                ActivityPresentationDescriptor::Deliver {
                    site,
                    resource: test_id("stone"),
                    amount: 8,
                },
            ),
            (
                ActivityPrimitive::instant(DepositToWorkstationInput {
                    workstation,
                    input_target: workstation,
                    resource: test_id("sticks"),
                    amount: 2,
                }),
                ActivityPresentationDescriptor::Feed {
                    workstation,
                    input_target: workstation,
                    resource: test_id("sticks"),
                    amount: 2,
                },
            ),
            (
                ActivityPrimitive::instant(HuntTarget { target }),
                ActivityPresentationDescriptor::Strike { target },
            ),
            (
                ActivityPrimitive::instant(ApplyConstructionWork { site, amount: 14 }),
                ActivityPresentationDescriptor::ConstructionWork { site, amount: 14 },
            ),
            (
                ActivityPrimitive::instant(ApplyForestryWork { sapling: source }),
                ActivityPresentationDescriptor::ForestryWork { sapling: source },
            ),
            (
                ActivityPrimitive::instant(ApplyFieldWork {
                    field: source,
                    target_cell: GridPosition::new(3, 4),
                    step: FieldWorkStep::Sowing,
                    completed_job: None,
                    seed: None,
                    output: None,
                }),
                ActivityPresentationDescriptor::ApplyFieldWork {
                    field: source,
                    step: FieldWorkStep::Sowing,
                    target_cell: GridPosition::new(3, 4),
                },
            ),
            (
                ActivityPrimitive::instant(PerformRecipeWork {
                    workstation,
                    workbench: workstation,
                    recipe: CRAFT_WOODEN_HARPOON,
                    amount: 60,
                }),
                ActivityPresentationDescriptor::RecipeWork {
                    workstation,
                    workbench: workstation,
                    recipe: CRAFT_WOODEN_HARPOON,
                    amount: 60,
                },
            ),
            (
                ActivityPrimitive::instant(StartUnattendedRecipeProcess {
                    workstation,
                    workbench: target,
                    recipe: CRAFT_WOODEN_HARPOON,
                    amount: 60,
                    completed_job: None,
                }),
                ActivityPresentationDescriptor::StartUnattendedRecipeProcess {
                    workstation,
                    workbench: target,
                    recipe: CRAFT_WOODEN_HARPOON,
                    amount: 60,
                },
            ),
            (
                ActivityPrimitive::instant(UnloadUnattendedRecipeOutput {
                    workstation,
                    workbench: target,
                    recipe: CRAFT_WOODEN_HARPOON,
                    expected_output_amount: 3,
                    completed_job: None,
                }),
                ActivityPresentationDescriptor::UnloadUnattendedRecipeOutput {
                    workstation,
                    workbench: target,
                    recipe: CRAFT_WOODEN_HARPOON,
                    expected_output_amount: 3,
                },
            ),
            (
                ActivityPrimitive::instant(PerformPortableRecipeWork {
                    recipe: CRAFT_PRIMITIVE_KNIFE,
                    amount: 30,
                }),
                ActivityPresentationDescriptor::PortableRecipeWork {
                    recipe: CRAFT_PRIMITIVE_KNIFE,
                    amount: 30,
                },
            ),
            (
                ActivityPrimitive::instant(ConsumeCarriedResource {
                    resource: test_id("berries"),
                    amount: 1,
                    need: need_ids::HUNGER,
                    relief: 24.0,
                }),
                ActivityPresentationDescriptor::ConsumeCarriedResource {
                    resource: test_id("berries"),
                    amount: 1,
                },
            ),
            (
                ActivityPrimitive::instant(Drink {
                    need: need_ids::THIRST,
                    relief: 32.0,
                }),
                ActivityPresentationDescriptor::Drink,
            ),
            (
                ActivityPrimitive::instant(Forage {
                    need: need_ids::HUNGER,
                    relief: 18.0,
                }),
                ActivityPresentationDescriptor::Forage,
            ),
            (
                ActivityPrimitive::instant(EnterBuilding { building }),
                ActivityPresentationDescriptor::EnterBuilding { building },
            ),
            (
                ActivityPrimitive::instant(ExitBuilding { building }),
                ActivityPresentationDescriptor::ExitBuilding { building },
            ),
        ];

        for (activity, expected) in cases {
            assert_eq!(describe_activity(&activity), expected);
        }
    }
}
