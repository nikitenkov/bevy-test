pub mod construction;
pub mod fauna;
pub mod fields;
pub mod harvest;
pub mod inventory;
pub mod jobs;
pub mod reservations;
pub mod spatial;

use super::*;
use crate::gameplay::catalog::EconomyPolicy;
use crate::gameplay::construction::lifecycle::{
    ConstructionSiteSnapshotError, ConstructionSiteView,
};
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::testing::performance::{AppPerformanceCollector, PerformanceCollector};
use crate::gameplay::world::GameTimeConfig;

pub use construction::*;
pub use fauna::*;
pub use fields::*;
pub use harvest::*;
pub use inventory::*;
pub use jobs::*;
pub use reservations::*;
pub use spatial::*;

#[derive(SystemParam)]
pub struct PlanningParams<'w, 's> {
    pub spatial: SpatialQueries<'w, 's>,
    pub world_exploration_policy: Option<Res<'w, crate::gameplay::world::WorldExplorationPolicy>>,
    pub inventory: InventoryQueries<'w, 's>,
    pub jobs: JobQueries<'w, 's>,
    pub behavior: JobBehaviorQueries<'w, 's>,
    pub citizen_need_behavior: CitizenNeedBehaviorQueries<'w, 's>,
    pub fauna_need_behavior: FaunaNeedBehaviorQueries<'w, 's>,
    pub need_catalog: Res<'w, NeedCatalog>,
    pub need_profiles: Option<Res<'w, NeedProfiles>>,
    pub game_time_config: Option<Res<'w, GameTimeConfig>>,
    pub jobs_planning_snapshot: Option<Res<'w, crate::gameplay::jobs::JobsPlanningSnapshot>>,
    pub pending_job_claims: Option<Res<'w, PendingJobClaims>>,
    pub work_session_cap_policy: Res<'w, WorkSessionCapPolicy>,
    pub resource_catalog: Res<'w, ResourceCatalog>,
    pub economy_policy: Option<Res<'w, EconomyPolicy>>,
    pub construction: ConstructionQueries<'w, 's>,
    pub fauna: FaunaQueries<'w, 's>,
    pub fields: FieldQueries<'w, 's>,
    pub harvest: HarvestQueries<'w, 's>,
    pub reservations: ReservationQueries<'w, 's>,
    pub carried_food_protection: Query<
        'w,
        's,
        (
            Has<NeedsPublicStorageHauling>,
            Has<SuppressPublicStorageHaulJobs>,
            Option<&'static CarryRecoveryTarget>,
        ),
    >,
    pub open_job_index: Option<Res<'w, super::intentions::SettlementOpenJobCandidateIndex>>,
    pub worker_need_states: Query<'w, 's, (&'static AiProfileIdentity, &'static Needs)>,
    pub assigned_rest_spots: Query<'w, 's, &'static AssignedRestSpot>,
    pub names: Query<'w, 's, &'static Name>,
    pub perf_collector: Option<Res<'w, AppPerformanceCollector>>,
}

impl<'w, 's> PlanningParams<'w, 's> {
    pub fn edible_workstation_output_hunger_sources(
        &self,
        settlement: Entity,
    ) -> Vec<ResolvedHungerFoodSource> {
        self.construction.edible_workstation_output_hunger_sources(
            &self.reservations,
            settlement,
            &self.resource_catalog,
            &self.inventory.taxonomy_queries,
        )
    }

    pub fn game_time_config(&self) -> GameTimeConfig {
        self.game_time_config
            .as_deref()
            .copied()
            .unwrap_or_default()
    }

    pub fn work_session_cap_policy(&self) -> WorkSessionCapPolicy {
        *self.work_session_cap_policy
    }

    pub fn need_bounded_work_session_cap_policy(&self, worker: Entity) -> WorkSessionCapPolicy {
        let mut policy = self.work_session_cap_policy();
        let Some(need_profiles) = self.need_profiles.as_deref() else {
            return policy;
        };
        let Ok((identity, needs)) = self.worker_need_states.get(worker) else {
            return policy;
        };
        let profile = need_profiles.get(identity.need_profile());
        let Some(time_until_critical) =
            needs.minimum_time_until_critical(profile, [need_ids::HUNGER, need_ids::REST])
        else {
            return policy;
        };
        let fatigue_policy = self.need_catalog.fatigue_performance_policy();
        let rest_band = fatigue_policy.band_for_rest_state(*needs.get(need_ids::REST));
        let rest_bounded_duration =
            fatigue_policy.duration_for_band(rest_band, policy.max_planned_duration);
        if rest_bounded_duration < policy.max_planned_duration {
            policy.max_planned_duration = rest_bounded_duration;
        }

        if time_until_critical < policy.max_planned_duration {
            policy.max_planned_duration = time_until_critical;
        }

        policy
    }

    pub fn pending_job_claims(&self) -> Option<&PendingJobClaims> {
        self.pending_job_claims.as_deref()
    }

    pub fn public_available_seed_for_settlement(
        &self,
        settlement: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.jobs_planning_snapshot
            .as_deref()?
            .settlements
            .get(&settlement)
            .map(|snapshot| snapshot.seed_demand.public_available_for_seed(resource))
    }

    pub fn open_job_index(&self) -> Option<&super::intentions::SettlementOpenJobCandidateIndex> {
        self.open_job_index.as_deref()
    }

    pub fn perf_collector(&self) -> Option<&PerformanceCollector> {
        self.perf_collector.as_deref().map(|collector| &collector.0)
    }

    pub fn navigation_grid(&self) -> Option<&world::NavigationGrid> {
        self.spatial.navigation_grid()
    }

    pub fn grid_position(&self, entity: Entity) -> Option<world::GridPosition> {
        self.spatial.grid_position(entity)
    }

    pub fn settlement(&self, entity: Entity) -> Option<Entity> {
        self.jobs.settlement(entity)
    }

    pub fn inventory(&self, entity: Entity) -> Option<&economy::Inventory> {
        self.inventory.inventory(entity)
    }

    pub fn assigned_rest_spot(&self, entity: Entity) -> Option<AssignedRestSpot> {
        self.assigned_rest_spots.get(entity).ok().copied()
    }

    pub fn is_enterable(&self, entity: Entity) -> bool {
        self.construction.is_enterable(entity)
    }

    pub fn fauna_habitat(&self, entity: Entity) -> Option<world::GridRect> {
        self.fauna.fauna_habitat(entity)
    }

    pub fn fauna_roam_state(&self, entity: Entity) -> Option<FaunaRoamState> {
        self.fauna.fauna_roam_state(entity)
    }

    pub fn fauna_profile(&self, entity: Entity) -> Option<FaunaAiProfile> {
        self.fauna.fauna_profile(entity)
    }

    pub fn entity_grid_rect(&self, entity: Entity) -> Option<world::GridRect> {
        self.spatial.entity_grid_rect(entity)
    }

    pub fn available_inventory_amount(
        &self,
        entity: Entity,
        resource: settlement::ResourceId,
        reservation_purposes: &[economy::ReservationPurposeId],
    ) -> Option<u32> {
        self.inventory.available_inventory_amount(
            &self.reservations,
            entity,
            resource,
            reservation_purposes,
        )
    }

    pub fn available_public_storage_capacity(&self, entity: Entity) -> Option<u32> {
        self.inventory
            .available_public_storage_capacity(&self.reservations, entity)
    }

    pub fn available_node_amount(
        &self,
        entity: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        self.harvest
            .available_node_amount(&self.reservations, entity, resource)
    }

    pub fn available_workstation_input_capacity(&self, workstation: Entity) -> Option<u32> {
        self.construction
            .available_workstation_input_capacity(&self.reservations, workstation)
    }

    pub fn available_workstation_output_resource(
        &self,
        workstation: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        self.construction.available_workstation_output_resource(
            &self.reservations,
            workstation,
            resource,
        )
    }

    pub fn outstanding_construction_demand(
        &self,
        site: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        self.construction
            .outstanding_construction_demand(site, resource)
    }

    pub fn hunt_target_is_valid(&self, target: Entity) -> bool {
        self.fauna.hunt_target_is_valid(&self.spatial, target)
    }

    pub fn resolve_public_storage_destination(
        &self,
        settlement: Entity,
        anchor: Option<world::GridPosition>,
        amount: u32,
    ) -> Option<Entity> {
        self.inventory.resolve_public_storage_destination(
            &self.reservations,
            settlement,
            anchor,
            amount,
        )
    }

    pub fn resolve_public_storage_source(
        &self,
        settlement: Entity,
        anchor: Option<world::GridPosition>,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> Option<Entity> {
        self.inventory.resolve_public_storage_source(
            &self.reservations,
            settlement,
            anchor,
            resource,
            amount,
        )
    }

    pub fn harvest_source_for_resource(
        &self,
        entity: Entity,
        resource: settlement::ResourceId,
    ) -> Option<HarvestPlanningSource> {
        self.harvest.harvest_source_for_resource(entity, resource)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_delivery_target_for_request(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    settlement: Entity,
    anchor: Option<world::GridPosition>,
    request: &crate::gameplay::ai::DeliveryTargetRequest,
) -> Option<crate::gameplay::ai::reservations::ResolvedDeliveryTarget> {
    use crate::gameplay::ai::reservations::{
        DeliveryTargetCandidateRanking, DeliveryTargetClass, ResolvedDeliveryTarget,
        compare_delivery_target_candidates,
    };

    let resource = request.resource;
    let amount = request.amount;

    let construction_site_candidates = construction
        .construction_site_snapshots
        .try_snapshots()
        .filter_map(|snapshot| match snapshot {
            Ok(snapshot) => Some(snapshot),
            Err(ConstructionSiteSnapshotError::RuntimeIssue { .. }) => None,
            Err(ConstructionSiteSnapshotError::IncompleteSite {
                missing_components,
                ..
            }) => {
                warn!(
                    target: "construction",
                    "construction site is missing runtime components during delivery target resolution: {missing_components:?}"
                );
                None
            }
            Err(ConstructionSiteSnapshotError::InvalidSite { error, .. }) => {
                warn!(
                    target: "construction",
                    "failed to collect construction site snapshot during delivery target resolution: {error}"
                );
                None
            }
        })
        .filter(|snapshot| snapshot.settlement == settlement)
        .filter_map(|snapshot| {
            let entity = snapshot.site;
            let outstanding = snapshot.outstanding_amount(resource)?;
            (outstanding > 0
                && request.accepts_non_public_candidate(
                    DeliveryTargetClass::ConstructionSite,
                    entity,
                    None,
                ))
            .then(|| {
                request.resolved_amount(outstanding).map(|effective_amount| {
                    (
                        storage_distance(anchor, snapshot.position, entity),
                        DeliveryTargetClass::ConstructionSite,
                        entity,
                        effective_amount,
                    )
                })
            })
            .flatten()
        })
        .collect::<Vec<_>>();
    let construction_site = construction_site_candidates
        .iter()
        .min_by_key(|candidate| candidate.0)
        .copied();

    let workstation = construction
        .workstations
        .iter()
        .filter(|(_, belongs_to, _)| belongs_to.settlement() == settlement)
        .filter_map(|(entity, _, position)| {
            let available =
                construction.available_workstation_input_demand(reservations, entity, resource)?;
            (available > 0
                && request.accepts_non_public_candidate(
                    DeliveryTargetClass::WorkstationInput,
                    entity,
                    None,
                ))
            .then(|| {
                request.resolved_amount(available).map(|effective_amount| {
                    (
                        storage_distance(anchor, position.copied(), entity),
                        DeliveryTargetClass::WorkstationInput,
                        entity,
                        effective_amount,
                    )
                })
            })
            .flatten()
        })
        .min_by_key(|candidate| candidate.0);

    let workbench = construction
        .workstations
        .iter()
        .filter(|(_, belongs_to, _)| belongs_to.settlement() == settlement)
        .filter_map(|(workstation, _, position)| {
            let workbenches = construction
                .workstation_semantics
                .workbench_entities(workstation)?;
            workbenches
                .iter()
                .filter_map(|workbench| {
                    let available = construction.available_workbench_input_demand(
                        reservations,
                        workbench,
                        resource,
                    )?;
                    (available > 0
                        && request.accepts_non_public_candidate(
                            DeliveryTargetClass::WorkbenchInput,
                            workstation,
                            Some(workbench),
                        ))
                    .then(|| {
                        request.resolved_amount(available).map(|effective_amount| {
                            (
                                storage_distance(anchor, position.copied(), workstation),
                                DeliveryTargetClass::WorkbenchInput,
                                workstation,
                                Some(workbench),
                                effective_amount,
                            )
                        })
                    })
                    .flatten()
                })
                .min_by_key(|candidate| candidate.0)
        })
        .min_by_key(|candidate| candidate.0);

    let public_storage = request
        .allows_public_storage_candidate()
        .then(|| {
            inventory
                .resolve_public_storage_destination(reservations, settlement, anchor, amount)
                .map(|entity| {
                    (
                        storage_distance(anchor, spatial.grid_position(entity), entity),
                        DeliveryTargetClass::PublicStorage,
                        entity,
                        None,
                        amount,
                    )
                })
        })
        .flatten();

    let construction_site = construction_site.map(|(distance, class, entity, effective_amount)| {
        (distance, class, entity, None, effective_amount)
    });
    let workstation = workstation.map(|(distance, class, entity, effective_amount)| {
        (distance, class, entity, None, effective_amount)
    });
    let prefer_public_storage_over_station_stock =
        crate::gameplay::crafting::is_food_processing_input(resource, &inventory.catalog);
    let prefer_construction_site_over_public_storage = construction_site_candidates.len() > 1;

    [workbench, construction_site, workstation, public_storage]
        .into_iter()
        .flatten()
        .min_by(|left, right| {
            compare_delivery_target_candidates(
                request,
                DeliveryTargetCandidateRanking {
                    class: left.1,
                    entity: left.2,
                    input_target: left.3,
                    distance: left.0,
                    matches_requested_sink: request
                        .matches_requested_sink_candidate(left.1, left.2, left.3),
                },
                DeliveryTargetCandidateRanking {
                    class: right.1,
                    entity: right.2,
                    input_target: right.3,
                    distance: right.0,
                    matches_requested_sink: request
                        .matches_requested_sink_candidate(right.1, right.2, right.3),
                },
                prefer_public_storage_over_station_stock,
                prefer_construction_site_over_public_storage,
            )
        })
        .map(|(_, class, entity, input_target, effective_amount)| {
            let reservation_requests = match class {
                DeliveryTargetClass::ConstructionSite => vec![ReservationRequest {
                    target: entity,
                    resource,
                    amount: effective_amount,
                    kind: economy::ReservationKind::Destination,
                    purpose: reservation_purposes::CONSTRUCTION_DEMAND,
                }],
                DeliveryTargetClass::WorkstationInput => vec![ReservationRequest {
                    target: entity,
                    resource,
                    amount: effective_amount,
                    kind: economy::ReservationKind::Destination,
                    purpose: reservation_purposes::WORKSTATION_INPUT_DEMAND,
                }],
                DeliveryTargetClass::WorkbenchInput => vec![ReservationRequest {
                    target: input_target.unwrap_or(entity),
                    resource,
                    amount: effective_amount,
                    kind: economy::ReservationKind::Destination,
                    purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
                }],
                DeliveryTargetClass::PublicStorage => inventory
                    .maybe_public_storage_capacity_request(entity, resource, effective_amount)
                    .into_iter()
                    .collect(),
            };
            ResolvedDeliveryTarget {
                entity,
                input_target,
                class,
                resource,
                amount: effective_amount,
                reservation_requests,
            }
        })
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_delivery_target(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    settlement: Entity,
    anchor: Option<world::GridPosition>,
    resource: settlement::ResourceId,
    amount: u32,
) -> Option<crate::gameplay::ai::reservations::ResolvedDeliveryTarget> {
    resolve_delivery_target_for_request(
        inventory,
        construction,
        reservations,
        spatial,
        settlement,
        anchor,
        &crate::gameplay::ai::DeliveryTargetRequest::compatibility(resource, amount),
    )
}
