use super::*;

pub use super::delivery::{destination_request, source_request};
pub use super::tool::{
    ToolTransitPlan, harvest_source_requests, hunt_source_requests,
    infer_missing_required_policy_tool_blocker, plan_harvest_tool_transit,
    plan_required_policy_tool_transit,
};

#[cfg(test)]
use super::delivery::public_storage_destination_requests;
#[cfg(test)]
use super::tool::{
    PlannedHarvestToolUse, PlannedToolReturn, PlannedToolTransit, plan_harvest_tool_use,
    plan_required_policy_tool_use, plan_required_public_tool_transit,
};

#[cfg(test)]
pub fn load_job_plan_context(
    jobs: &JobQueries,
    spatial: &SpatialQueries,
    citizen: Entity,
    job: Entity,
) -> Result<JobPlanContext, ActivityFailureReason> {
    jobs.load_job_plan_context(spatial, citizen, job)
}

pub const fn resolve_endpoint_entity(endpoint: JobEndpoint) -> Option<Entity> {
    match endpoint {
        JobEndpoint::Entity(entity) => Some(entity),
        JobEndpoint::AnyPublicStorage | JobEndpoint::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::planning::builders::ActivitySequenceBuilder;
    use crate::gameplay::economy::HarvestToolProfile;
    use crate::gameplay::settlement::{
        CitizenBundle, ResourceId, SettlementBundle, SettlementId, SettlementJobBundle,
    };
    use crate::prelude::{JobBlocker, JobBlockerWakeups, test_id};

    type MutableWorld = World;

    fn with_planning<T>(world: &mut World, f: impl FnOnce(&PlanningParams) -> T) -> T {
        world.init_resource::<WorkSessionCapPolicy>();
        if !world.contains_resource::<JobBehaviorRegistry>()
            || !world.contains_resource::<CitizenNeedBehaviorRegistry>()
            || !world.contains_resource::<FaunaNeedBehaviorRegistry>()
        {
            let mut app = App::new();
            app.init_resource::<JobBehaviorRegistry>();
            app.init_resource::<CitizenNeedBehaviorRegistry>();
            app.init_resource::<FaunaNeedBehaviorRegistry>();
            crate::gameplay::ai::planning::register_job_behaviors(&mut app);
            crate::gameplay::ai::planning::register_citizen_need_behaviors(&mut app);
            crate::gameplay::ai::planning::register_fauna_need_behaviors(&mut app);
            if !world.contains_resource::<JobBehaviorRegistry>() {
                let registry = app
                    .world_mut()
                    .remove_resource::<JobBehaviorRegistry>()
                    .unwrap();
                world.insert_resource(registry);
            }
            if !world.contains_resource::<CitizenNeedBehaviorRegistry>() {
                let registry = app
                    .world_mut()
                    .remove_resource::<CitizenNeedBehaviorRegistry>()
                    .unwrap();
                world.insert_resource(registry);
            }
            if !world.contains_resource::<FaunaNeedBehaviorRegistry>() {
                let registry = app
                    .world_mut()
                    .remove_resource::<FaunaNeedBehaviorRegistry>()
                    .unwrap();
                world.insert_resource(registry);
            }
        }
        if !world.contains_resource::<NeedCatalog>() {
            let mut catalog = NeedCatalog::default();
            catalog.register_defaults();
            world.insert_resource(catalog);
        }
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
        world.init_resource::<WildlifeSpeciesRegistry>();
        let mut system_state = bevy::ecs::system::SystemState::<PlanningParams>::new(world);
        let planning = system_state.get(world);
        f(&planning)
    }

    fn job_context(
        citizen: Entity,
        settlement: Entity,
        worker_position: GridPosition,
    ) -> JobPlanContext {
        JobPlanContext {
            job: Entity::from_raw_u32(99).unwrap(),
            citizen,
            settlement,
            kind: JobKind::Harvest,
            behavior_key: JobKind::Harvest.behavior_key(),
            source: JobSource(JobEndpoint::None),
            destination: JobDestination(JobEndpoint::AnyPublicStorage),
            resource_amount: None,
            work_amount: None,
            recipe: None,
            recipe_execution_context: None,
            recipe_execution_phase: None,
            harvest_delivery_sink: None,
            slot_index: None,
            field_work_step: None,
            field_work_cell: None,
            worker_position: Some(worker_position),
        }
    }

    fn spawn_public_storage(
        world: &mut MutableWorld,
        settlement: Entity,
        position: GridPosition,
        capacity: u32,
        resource: Option<(ResourceId, u32)>,
    ) -> Entity {
        let mut inventory = Inventory::default();
        if let Some((resource, amount)) = resource {
            inventory.add_at_time(
                resource,
                amount,
                crate::gameplay::world::GameTime::default(),
                &crate::gameplay::world::GameTimeConfig::default(),
            );
        }

        world
            .spawn((
                Name::new("Storage"),
                BelongsToSettlement(settlement),
                position,
                inventory,
                StorageAccess::Public,
                PublicStorageCapacity(capacity),
            ))
            .id()
    }

    #[test]
    fn activity_sequence_builder_keeps_pickup_then_delivery_order() {
        let source = Entity::from_raw_u32(1).unwrap();
        let destination = Entity::from_raw_u32(2).unwrap();

        let mut seq = ActivitySequenceBuilder::new();
        seq.move_to(source)
            .pickup_inventory(source, test_id("sticks"), 2)
            .move_to(destination)
            .deposit_to_public_storage(destination, test_id("sticks"), 2);

        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(source)),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source,
                    resource: test_id("sticks"),
                    amount: 2,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(destination)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination,
                    resource: test_id("sticks"),
                    amount: 2,
                }),
            ]
        );
    }

    #[test]
    fn harvest_source_requests_add_tool_pickup_reservation_when_needed() {
        let source = Entity::from_raw_u32(1).unwrap();
        let tool_source = Entity::from_raw_u32(2).unwrap();

        let requests = harvest_source_requests(
            source,
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            &PlannedToolTransit {
                tool_use: Some(PlannedHarvestToolUse {
                    resource: test_id("wooden_harpoon"),
                    pickup_source: Some(tool_source),
                }),
                tool_return: None,
            },
        );

        assert_eq!(
            requests,
            vec![
                source_request(
                    source,
                    test_id("sticks"),
                    3,
                    reservation_purposes::HARVEST_SOURCE
                ),
                source_request(
                    tool_source,
                    test_id("wooden_harpoon"),
                    1,
                    reservation_purposes::TOOL_SOURCE,
                ),
            ]
        );
    }

    #[test]
    fn hunt_source_requests_skip_tool_pickup_when_worker_already_has_tool() {
        let target = Entity::from_raw_u32(1).unwrap();

        let requests = hunt_source_requests(
            target,
            test_id("raw_meat"),
            &PlannedToolTransit {
                tool_use: Some(PlannedHarvestToolUse {
                    resource: test_id("wooden_spear"),
                    pickup_source: None,
                }),
                tool_return: None,
            },
        );

        assert_eq!(
            requests,
            vec![source_request(
                target,
                test_id("raw_meat"),
                1,
                reservation_purposes::HUNT_TARGET,
            )]
        );
    }

    #[test]
    fn build_job_activity_plan_rejects_invalid_claims_before_job_family_dispatch() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let other_citizen = world
            .spawn((
                CitizenBundle::new("Dane", settlement),
                GridPosition::new(1, 0),
            ))
            .id();
        let job = world
            .spawn((
                SettlementJobBundle::new("Harvest", settlement),
                JobKind::Harvest,
                JobLifecycle::Claimed,
                JobSource(JobEndpoint::None),
                JobDestination(JobEndpoint::AnyPublicStorage),
                ClaimedByWorker(other_citizen),
            ))
            .id();

        let result = with_planning(&mut world, |planning| {
            super::super::build_job_activity_plan(planning, citizen, job)
        });

        assert_eq!(result, Err(ActivityFailureReason::InvalidJob));
    }

    #[test]
    fn plan_harvest_tool_use_reuses_a_carried_tool_before_public_storage() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(2), "Fishers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("wooden_harpoon"), 1);
                    inventory
                },
            ))
            .id();
        let source = world
            .spawn((
                HarvestWorkProfile::new(crate::gameplay::world::GameTimeDuration::from_hours_f32(
                    1.875,
                ))
                .with_tool(HarvestToolProfile::new(
                    test_id("wooden_harpoon"),
                    false,
                    crate::gameplay::world::GameTimeDuration::from_hours_f32(0.75),
                )),
                GridPosition::new(2, 0),
            ))
            .id();
        let _stash = spawn_public_storage(
            &mut world,
            settlement,
            GridPosition::new(1, 0),
            4,
            Some((test_id("wooden_harpoon"), 1)),
        );

        let tool_use = with_planning(&mut world, |planning| {
            plan_harvest_tool_use(
                &planning.inventory,
                &planning.harvest,
                &planning.reservations,
                job_context(citizen, settlement, GridPosition::new(0, 0)),
                source,
            )
        })
        .unwrap();

        assert_eq!(
            tool_use,
            Some(PlannedHarvestToolUse {
                resource: test_id("wooden_harpoon"),
                pickup_source: None,
            })
        );
    }

    #[test]
    fn plan_harvest_tool_use_distinguishes_optional_and_required_public_tools() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(3), "Fishers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let optional_source = world
            .spawn(
                HarvestWorkProfile::new(crate::gameplay::world::GameTimeDuration::from_hours_f32(
                    1.875,
                ))
                .with_tool(HarvestToolProfile::new(
                    test_id("wooden_harpoon"),
                    false,
                    crate::gameplay::world::GameTimeDuration::from_hours_f32(0.75),
                )),
            )
            .id();
        let required_source = world
            .spawn(
                HarvestWorkProfile::new(crate::gameplay::world::GameTimeDuration::from_hours_f32(
                    1.875,
                ))
                .with_tool(HarvestToolProfile::new(
                    test_id("wooden_harpoon"),
                    true,
                    crate::gameplay::world::GameTimeDuration::from_hours_f32(0.75),
                )),
            )
            .id();
        let context = job_context(citizen, settlement, GridPosition::new(0, 0));

        assert_eq!(
            with_planning(&mut world, |planning| {
                plan_harvest_tool_use(
                    &planning.inventory,
                    &planning.harvest,
                    &planning.reservations,
                    context,
                    optional_source,
                )
            }),
            Ok(None)
        );
        assert_eq!(
            with_planning(&mut world, |planning| {
                plan_harvest_tool_use(
                    &planning.inventory,
                    &planning.harvest,
                    &planning.reservations,
                    context,
                    required_source,
                )
            }),
            Err(ActivityFailureReason::MissingResource)
        );
    }

    #[test]
    fn plan_harvest_tool_transit_reuses_shared_public_storage_for_return_capacity() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(4), "Fishers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let stash = spawn_public_storage(
            &mut world,
            settlement,
            GridPosition::new(1, 0),
            4,
            Some((test_id("wooden_harpoon"), 1)),
        );
        let source = world
            .spawn(
                HarvestWorkProfile::new(crate::gameplay::world::GameTimeDuration::from_hours_f32(
                    1.875,
                ))
                .with_tool(HarvestToolProfile::new(
                    test_id("wooden_harpoon"),
                    true,
                    crate::gameplay::world::GameTimeDuration::from_hours_f32(0.75),
                )),
            )
            .id();

        let transit = with_planning(&mut world, |planning| {
            plan_harvest_tool_transit(
                &planning.inventory,
                &planning.harvest,
                &planning.reservations,
                job_context(citizen, settlement, GridPosition::new(0, 0)),
                source,
                stash,
                DeliveryTargetClass::PublicStorage,
            )
        })
        .unwrap();

        assert_eq!(
            transit.source_requests(),
            vec![source_request(
                stash,
                test_id("wooden_harpoon"),
                1,
                reservation_purposes::TOOL_SOURCE,
            )]
        );
        assert!(transit.destination_requests().is_empty());

        let mut seq = ActivitySequenceBuilder::new();
        transit.prepend_pickup(&mut seq);
        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source: stash,
                    resource: test_id("wooden_harpoon"),
                    amount: 1,
                }),
            ]
        );

        let mut seq = ActivitySequenceBuilder::new();
        seq.move_to(stash);
        transit.append_return(&mut seq, Some(stash));
        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: stash,
                    resource: test_id("wooden_harpoon"),
                    amount: 1,
                }),
            ]
        );
    }

    #[test]
    fn plan_harvest_tool_transit_uses_separate_storage_return_when_delivery_is_not_storage() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(5), "Fishers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let stash = spawn_public_storage(
            &mut world,
            settlement,
            GridPosition::new(1, 0),
            4,
            Some((test_id("wooden_harpoon"), 1)),
        );
        let source = world
            .spawn(
                HarvestWorkProfile::new(crate::gameplay::world::GameTimeDuration::from_hours_f32(
                    1.875,
                ))
                .with_tool(HarvestToolProfile::new(
                    test_id("wooden_harpoon"),
                    true,
                    crate::gameplay::world::GameTimeDuration::from_hours_f32(0.75),
                )),
            )
            .id();
        let construction_site = world.spawn(GridPosition::new(2, 0)).id();

        let transit = with_planning(&mut world, |planning| {
            plan_harvest_tool_transit(
                &planning.inventory,
                &planning.harvest,
                &planning.reservations,
                job_context(citizen, settlement, GridPosition::new(0, 0)),
                source,
                construction_site,
                DeliveryTargetClass::ConstructionSite,
            )
        })
        .unwrap();

        assert!(transit.destination_requests().is_empty());

        let mut seq = ActivitySequenceBuilder::new();
        seq.move_to(construction_site);
        transit.append_return(&mut seq, Some(construction_site));
        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(construction_site)),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: stash,
                    resource: test_id("wooden_harpoon"),
                    amount: 1,
                }),
            ]
        );
    }

    #[test]
    fn plan_required_public_tool_transit_reserves_capacity_when_returning_to_other_storage() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(6), "Hunters"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let stash = spawn_public_storage(
            &mut world,
            settlement,
            GridPosition::new(1, 0),
            4,
            Some((test_id("wooden_spear"), 1)),
        );
        let return_storage =
            spawn_public_storage(&mut world, settlement, GridPosition::new(2, 0), 4, None);

        let transit = with_planning(&mut world, |planning| {
            plan_required_public_tool_transit(
                &planning.inventory,
                &planning.reservations,
                job_context(citizen, settlement, GridPosition::new(0, 0)),
                test_id("wooden_spear"),
                return_storage,
            )
        })
        .unwrap();

        assert_eq!(
            transit.source_requests(),
            vec![source_request(
                stash,
                test_id("wooden_spear"),
                1,
                reservation_purposes::TOOL_SOURCE,
            )]
        );
        assert_eq!(
            transit.destination_requests(),
            with_planning(&mut world, |planning| {
                public_storage_destination_requests(
                    &planning.inventory,
                    return_storage,
                    test_id("wooden_spear"),
                    1,
                )
            })
        );

        let mut seq = ActivitySequenceBuilder::new();
        transit.append_return(&mut seq, Some(return_storage));
        assert_eq!(
            seq.steps(),
            vec![ActivityPrimitive::instant(DepositToPublicStorage {
                destination: return_storage,
                resource: test_id("wooden_spear"),
                amount: 1,
            })]
        );
    }

    #[test]
    fn plan_required_policy_tool_use_prefers_a_carried_cultivation_tool() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(7), "Farmers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("primitive_spud"), 1);
                    inventory
                },
            ))
            .id();

        let tool_use = with_planning(&mut world, |planning| {
            plan_required_policy_tool_use(
                &planning.inventory,
                &planning.reservations,
                planning.economy_policy.as_deref().unwrap(),
                crate::gameplay::catalog::economy_policy_selectors::CULTIVATION_TOOL,
                job_context(citizen, settlement, GridPosition::new(0, 0)),
            )
        })
        .unwrap();

        assert_eq!(
            tool_use,
            PlannedHarvestToolUse {
                resource: test_id("primitive_spud"),
                pickup_source: None,
            }
        );
    }

    #[test]
    fn plan_required_policy_tool_use_uses_public_storage_for_cultivation_tool() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(8), "Farmers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let stash = spawn_public_storage(
            &mut world,
            settlement,
            GridPosition::new(1, 0),
            4,
            Some((test_id("primitive_spud"), 1)),
        );

        let tool_use = with_planning(&mut world, |planning| {
            plan_required_policy_tool_use(
                &planning.inventory,
                &planning.reservations,
                planning.economy_policy.as_deref().unwrap(),
                crate::gameplay::catalog::economy_policy_selectors::CULTIVATION_TOOL,
                job_context(citizen, settlement, GridPosition::new(0, 0)),
            )
        })
        .unwrap();

        assert_eq!(
            tool_use,
            PlannedHarvestToolUse {
                resource: test_id("primitive_spud"),
                pickup_source: Some(stash),
            }
        );
    }

    #[test]
    fn plan_required_policy_tool_use_reports_missing_resource_when_selector_tool_is_unavailable() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(9), "Farmers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();

        assert_eq!(
            with_planning(&mut world, |planning| {
                plan_required_policy_tool_use(
                    &planning.inventory,
                    &planning.reservations,
                    planning.economy_policy.as_deref().unwrap(),
                    crate::gameplay::catalog::economy_policy_selectors::CULTIVATION_TOOL,
                    job_context(citizen, settlement, GridPosition::new(0, 0)),
                )
            }),
            Err(ActivityFailureReason::MissingResource)
        );
    }

    #[test]
    fn cultivation_tool_blockers_use_the_selected_tool_and_wake_on_matching_storage_changes() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(10), "Farmers"))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Cora", settlement),
                GridPosition::new(0, 0),
            ))
            .id();

        let blocker = with_planning(&mut world, |planning| {
            infer_missing_required_policy_tool_blocker(
                &planning.inventory,
                &planning.reservations,
                planning.economy_policy.as_deref().unwrap(),
                crate::gameplay::catalog::economy_policy_selectors::CULTIVATION_TOOL,
                job_context(citizen, settlement, GridPosition::new(0, 0)),
            )
        });

        assert_eq!(
            blocker,
            Some(JobBlocker::MissingTool {
                tool: test_id("primitive_spud"),
            })
        );

        let wakeups = JobBlockerWakeups::for_blocker(blocker.unwrap());
        assert!(wakeups.matches_storage_change(None));
        assert!(wakeups.matches_storage_change(Some(test_id("primitive_spud"))));
        assert!(!wakeups.matches_storage_change(Some(test_id("stone"))));
    }

    // ToolTransitPlan builder-integrated method tests

    #[test]
    fn tool_transit_plan_prepend_pickup_adds_move_and_pickup_when_tool_source_exists() {
        let tool_source = Entity::from_raw_u32(1).unwrap();
        let transit = ToolTransitPlan {
            tool_use: Some(PlannedHarvestToolUse {
                resource: test_id("wooden_harpoon"),
                pickup_source: Some(tool_source),
            }),
            tool_return: None,
        };

        let mut seq = ActivitySequenceBuilder::new();
        transit.prepend_pickup(&mut seq);

        assert_eq!(seq.len(), 2);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(tool_source))
        );
        assert_eq!(
            seq.steps()[1],
            ActivityPrimitive::instant(PickUpFromInventory {
                source: tool_source,
                resource: test_id("wooden_harpoon"),
                amount: 1,
            })
        );
    }

    #[test]
    fn tool_transit_plan_prepend_pickup_is_noop_when_no_tool_needed() {
        let transit = ToolTransitPlan {
            tool_use: None,
            tool_return: None,
        };

        let mut seq = ActivitySequenceBuilder::new();
        transit.prepend_pickup(&mut seq);

        assert!(seq.is_empty());
    }

    #[test]
    fn tool_transit_plan_prepend_pickup_is_noop_when_worker_already_has_tool() {
        let transit = ToolTransitPlan {
            tool_use: Some(PlannedHarvestToolUse {
                resource: test_id("wooden_harpoon"),
                pickup_source: None,
            }),
            tool_return: None,
        };

        let mut seq = ActivitySequenceBuilder::new();
        transit.prepend_pickup(&mut seq);

        assert!(seq.is_empty());
    }

    #[test]
    fn tool_transit_plan_append_return_skips_move_when_same_location() {
        let return_storage = Entity::from_raw_u32(2).unwrap();
        let transit = ToolTransitPlan {
            tool_use: Some(PlannedHarvestToolUse {
                resource: test_id("wooden_harpoon"),
                pickup_source: Some(Entity::from_raw_u32(1).unwrap()),
            }),
            tool_return: Some(PlannedToolReturn {
                destination: return_storage,
                resource: test_id("wooden_harpoon"),
                reservation_requests: vec![],
            }),
        };

        let mut seq = ActivitySequenceBuilder::new();
        transit.append_return(&mut seq, Some(return_storage));

        assert_eq!(seq.len(), 1);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::instant(DepositToPublicStorage {
                destination: return_storage,
                resource: test_id("wooden_harpoon"),
                amount: 1,
            })
        );
    }

    #[test]
    fn tool_transit_plan_append_return_adds_move_and_deposit_when_different_location() {
        let return_storage = Entity::from_raw_u32(2).unwrap();
        let current_location = Entity::from_raw_u32(3).unwrap();
        let transit = ToolTransitPlan {
            tool_use: Some(PlannedHarvestToolUse {
                resource: test_id("wooden_harpoon"),
                pickup_source: Some(Entity::from_raw_u32(1).unwrap()),
            }),
            tool_return: Some(PlannedToolReturn {
                destination: return_storage,
                resource: test_id("wooden_harpoon"),
                reservation_requests: vec![],
            }),
        };

        let mut seq = ActivitySequenceBuilder::new();
        transit.append_return(&mut seq, Some(current_location));

        assert_eq!(seq.len(), 2);
        assert_eq!(
            seq.steps()[0],
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(return_storage))
        );
        assert_eq!(
            seq.steps()[1],
            ActivityPrimitive::instant(DepositToPublicStorage {
                destination: return_storage,
                resource: test_id("wooden_harpoon"),
                amount: 1,
            })
        );
    }

    #[test]
    fn tool_transit_plan_append_return_is_noop_when_no_return_needed() {
        let transit = ToolTransitPlan {
            tool_use: None,
            tool_return: None,
        };

        let mut seq = ActivitySequenceBuilder::new();
        transit.append_return(&mut seq, Some(Entity::from_raw_u32(1).unwrap()));

        assert!(seq.is_empty());
    }
}
