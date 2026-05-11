use crate::gameplay::ai::queries::SpatialEntityQuery;
use crate::gameplay::ai::{ExecuteActivity, finish_activity_execution, reservation_purposes};
use crate::prelude::*;

use super::super::prelude::EconomyTuning;
use super::super::{
    FreshInventoryContext, ReleaseWorkerReservationsRequest, finalize_fresh_worker_pickup,
    request_worker_reservation_release,
};
use super::common::{
    ExecutionGameTime, HarvestExecution, HarvestNodeParams, InventoryParams, SpatialParams,
};

#[allow(clippy::too_many_arguments)]
pub fn observe_harvest(
    trigger: On<ExecuteActivity<HarvestFromNode>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    game_time: Option<Res<GameTime>>,
    game_time_config: Option<Res<GameTimeConfig>>,
    economy_tuning: Option<Res<EconomyTuning>>,
    resource_catalog: Res<ResourceCatalog>,
    mut inventories: InventoryParams,
    mut harvest: HarvestNodeParams,
    spatial: SpatialParams,
) {
    let event = &trigger.activity;
    let timing = ExecutionGameTime {
        current_time: game_time.map(|game_time| *game_time).unwrap_or_default(),
        config: game_time_config.map(|config| *config).unwrap_or_default(),
    };
    let tuning = economy_tuning
        .as_deref()
        .copied()
        .unwrap_or_else(|| *EconomyTuning::fallback());
    let result = execute_harvest_primitive(
        &mut commands,
        trigger.agent,
        event.source,
        event.resource,
        event.amount,
        timing.current_time,
        &timing.config,
        &resource_catalog,
        &tuning,
        &mut inventories.citizens,
        &mut harvest.stocks,
        &harvest.facet_markers,
        &harvest.facets_list,
        &harvest.node_markers,
        &spatial.entities,
    );
    match result {
        Ok(execution) => {
            request_harvest_reservation_release(
                &mut release_requests,
                trigger.agent,
                execution.source_facet,
                event.resource,
            );
            finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, Ok(()));
        }
        Err(reason) => {
            finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, Err(reason));
        }
    }
}

pub fn resolve_harvest_source_facet(
    source: Entity,
    resource: ResourceId,
    harvest_facet_markers: &Query<(), With<HarvestFacet>>,
    spatial_entities: &Query<SpatialEntityQuery>,
    harvest_facets_list: &Query<&HarvestFacets>,
    resource_node_stocks: &Query<&mut ResourceNodeStock>,
    resource_node_markers: &Query<(), With<ResourceNode>>,
) -> Result<Entity, ActivityFailureReason> {
    if harvest_facet_markers.contains(source) {
        let stock = resource_node_stocks
            .get(source)
            .map_err(|_| ActivityFailureReason::InvalidSource)?;
        return stock
            .is_resource(resource)
            .then_some(source)
            .ok_or(ActivityFailureReason::InvalidSource);
    }

    let root = if let Ok(source_spatial) = spatial_entities.get(source) {
        if let Some(facet_of) = source_spatial.facet_of {
            facet_of.owner()
        } else if resource_node_markers.contains(source) {
            source
        } else {
            return Err(ActivityFailureReason::InvalidSource);
        }
    } else if resource_node_markers.contains(source) {
        source
    } else {
        return Err(ActivityFailureReason::InvalidSource);
    };

    let facets = harvest_facets_list
        .get(root)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    facets
        .iter()
        .find(|facet| {
            resource_node_stocks
                .get(*facet)
                .ok()
                .is_some_and(|stock| stock.is_resource(resource))
        })
        .ok_or(ActivityFailureReason::InvalidSource)
}

pub fn request_harvest_reservation_release(
    requests: &mut MessageWriter<ReleaseWorkerReservationsRequest>,
    worker: Entity,
    source_facet: Entity,
    resource: ResourceId,
) {
    request_worker_reservation_release(
        requests,
        worker,
        ReservationKind::Source,
        source_facet,
        &[reservation_purposes::HARVEST_SOURCE],
        Some(resource),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn execute_harvest_primitive(
    commands: &mut Commands,
    worker: Entity,
    source: Entity,
    resource: ResourceId,
    amount: u32,
    current_time: GameTime,
    game_time_config: &GameTimeConfig,
    resource_catalog: &ResourceCatalog,
    economy_tuning: &EconomyTuning,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
    resource_node_stocks: &mut Query<&mut ResourceNodeStock>,
    harvest_facet_markers: &Query<(), With<HarvestFacet>>,
    harvest_facets_list: &Query<&HarvestFacets>,
    resource_node_markers: &Query<(), With<ResourceNode>>,
    spatial_entities: &Query<SpatialEntityQuery>,
) -> Result<HarvestExecution, ActivityFailureReason> {
    let source_facet = resolve_harvest_source_facet(
        source,
        resource,
        harvest_facet_markers,
        spatial_entities,
        harvest_facets_list,
        resource_node_stocks,
        resource_node_markers,
    )?;

    let harvested = {
        let mut stock = resource_node_stocks
            .get_mut(source_facet)
            .map_err(|_| ActivityFailureReason::InvalidSource)?;
        stock.take(amount)
    };
    if harvested == 0 {
        return Err(ActivityFailureReason::MissingResource);
    }

    finalize_fresh_worker_pickup(
        commands,
        worker,
        resource,
        harvested,
        FreshInventoryContext::new(
            current_time,
            game_time_config,
            resource_catalog,
            economy_tuning,
        ),
        citizen_inventories,
    )?;

    Ok(HarvestExecution {
        source_facet,
        harvested,
    })
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::ai::queries::SpatialEntityQuery;
    use crate::gameplay::economy::{test_economy_tuning, test_id, test_resource_catalog};

    fn execute_harvest_for_test(
        world: &mut World,
        worker: Entity,
        source: Entity,
        resource: ResourceId,
        amount: u32,
        current_time: GameTime,
    ) -> Result<HarvestExecution, ActivityFailureReason> {
        let config = GameTimeConfig::default();
        let catalog = test_resource_catalog();
        let tuning = test_economy_tuning();
        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut ResourceNodeStock>,
            Query<(), With<HarvestFacet>>,
            Query<&HarvestFacets>,
            Query<(), With<ResourceNode>>,
            Query<SpatialEntityQuery>,
        )> = SystemState::new(world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut stocks,
                facet_markers,
                facets_list,
                node_markers,
                spatial,
            ) = state.get_mut(world);
            execute_harvest_primitive(
                &mut commands,
                worker,
                source,
                resource,
                amount,
                current_time,
                &config,
                &catalog,
                &tuning,
                &mut citizen_invs,
                &mut stocks,
                &facet_markers,
                &facets_list,
                &node_markers,
                &spatial,
            )
        };
        state.apply(world);
        super::super::common::apply_pending_carry_request(world, worker);
        result
    }

    fn drain_release_requests(world: &mut World) -> Vec<ReleaseWorkerReservationsRequest> {
        world
            .resource_mut::<Messages<ReleaseWorkerReservationsRequest>>()
            .drain()
            .collect()
    }

    #[test]
    fn harvest_rejects_invalid_source_resolution() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let invalid_source = world.spawn_empty().id();

        let result = execute_harvest_for_test(
            &mut world,
            worker,
            invalid_source,
            test_id("raw_fish"),
            1,
            GameTime::new(1, Season::Spring, 1, 0),
        );

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
    }

    #[test]
    fn harvest_rejects_missing_stock() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let source_facet = world
            .spawn((HarvestFacet, ResourceNodeStock::new(test_id("raw_fish"), 0)))
            .id();

        let result = execute_harvest_for_test(
            &mut world,
            worker,
            source_facet,
            test_id("raw_fish"),
            1,
            GameTime::new(1, Season::Spring, 1, 0),
        );

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
    }

    #[test]
    fn harvest_uses_transfer_executor_to_add_fresh_inventory() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let source_facet = world
            .spawn((HarvestFacet, ResourceNodeStock::new(test_id("raw_fish"), 2)))
            .id();
        let current_time = GameTime::new(1, Season::Summer, 3, 6);

        let result = execute_harvest_for_test(
            &mut world,
            worker,
            source_facet,
            test_id("raw_fish"),
            2,
            current_time,
        );

        assert_eq!(
            result,
            Ok(HarvestExecution {
                source_facet,
                harvested: 2,
            })
        );
        let mut expected = Inventory::default();
        expected.add(
            test_id("raw_fish"),
            2,
            current_time,
            &GameTimeConfig::default(),
            &test_resource_catalog(),
            &test_economy_tuning(),
        );
        let worker_ref = world.entity(worker);
        assert_eq!(
            worker_ref
                .get::<Inventory>()
                .expect("worker should carry the harvested stack"),
            &expected
        );
        assert_eq!(
            worker_ref.get::<StorageAccess>(),
            Some(&authored_storage_access(
                storage_access_role_ids::WORKER_CARRY
            ))
        );
        assert_eq!(
            world
                .entity(source_facet)
                .get::<ResourceNodeStock>()
                .expect("source facet should keep its stock component")
                .remaining(),
            0
        );
    }

    #[test]
    fn request_harvest_reservation_release_targets_the_resolved_source_facet() {
        let mut world = World::new();
        world.init_resource::<Messages<ReleaseWorkerReservationsRequest>>();
        let worker = world.spawn(Citizen).id();
        let root = world.spawn(ResourceNode).id();
        let source_facet = world
            .spawn((
                HarvestFacet,
                HarvestFacetOf(root),
                ResourceNodeStock::new(test_id("raw_fish"), 1),
            ))
            .id();

        let execution = execute_harvest_for_test(
            &mut world,
            worker,
            root,
            test_id("raw_fish"),
            1,
            GameTime::new(1, Season::Autumn, 1, 0),
        )
        .expect("root harvest should resolve through the matching facet");
        assert_eq!(execution.source_facet, source_facet);

        let mut state: SystemState<MessageWriter<ReleaseWorkerReservationsRequest>> =
            SystemState::new(&mut world);
        {
            let mut writer = state.get_mut(&mut world);
            request_harvest_reservation_release(
                &mut writer,
                worker,
                execution.source_facet,
                test_id("raw_fish"),
            );
        }
        state.apply(&mut world);

        assert_eq!(
            drain_release_requests(&mut world),
            vec![ReleaseWorkerReservationsRequest::new(
                worker,
                ReservationKind::Source,
                source_facet,
                &[reservation_purposes::HARVEST_SOURCE],
                Some(test_id("raw_fish")),
            )]
        );
    }
}
