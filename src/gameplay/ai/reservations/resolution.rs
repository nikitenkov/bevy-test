use super::super::prelude::*;
#[cfg(test)]
use super::super::queries::inventory::{
    ResolvedPublicStorageSource, resolve_storage_sources_in_route_order,
};
#[cfg(test)]
use super::super::queries::storage_distance;
#[cfg(test)]
use super::query::{
    available_inventory_amount, available_public_storage_capacity, outstanding_construction_demand,
};
#[cfg(test)]
use crate::prelude::{HungerFoodPreferenceKey, ResourceCatalog, ResourceTaxonomyQueryService};
#[cfg(test)]
#[cfg(test)]
fn test_id(id: &str) -> ResourceId {
    ResourceCatalog::load_from_assets()
        .expect("reservation resolution tests should load the resource catalog")
        .resolve(id)
        .unwrap_or_else(|_| panic!("unknown test resource id `{id}`"))
}

#[cfg(test)]
pub fn resolve_public_storage_destination(
    world: &World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    amount: u32,
) -> Option<Entity> {
    let mut query = world.try_query::<(
        Entity,
        &BelongsToSettlement,
        &StorageAccess,
        Option<&GridPosition>,
    )>()?;

    let candidates = query
        .iter(world)
        .filter(|(_, belongs_to, access, _)| {
            belongs_to.settlement() == settlement && access.is_public_fetchable()
        })
        .map(|(entity, _, _, position)| (entity, position.copied()));

    super::super::queries::inventory::find_nearest_storage(candidates, anchor, |entity| {
        if world.get::<DepletableStorage>(entity).is_some() {
            return None;
        }
        let accepts = if world.get::<PublicStorageCapacity>(entity).is_some() {
            available_public_storage_capacity(world, entity)
                .is_some_and(|available| available >= amount)
        } else {
            true
        };
        accepts.then_some(())
    })
    .map(|(entity, _)| entity)
}

#[cfg(test)]
pub fn resolve_public_storage_source(
    world: &World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    resource: ResourceId,
    amount: u32,
) -> Option<Entity> {
    let mut query = world.try_query::<(
        Entity,
        &BelongsToSettlement,
        &StorageAccess,
        Option<&GridPosition>,
    )>()?;

    let candidates = query
        .iter(world)
        .filter(|(_, belongs_to, access, _)| {
            belongs_to.settlement() == settlement && access.is_public_fetchable()
        })
        .map(|(entity, _, _, position)| (entity, position.copied()));

    super::super::queries::inventory::find_nearest_storage(candidates, anchor, |entity| {
        available_inventory_amount(
            world,
            entity,
            resource,
            &INVENTORY_SOURCE_RESERVATION_PURPOSES,
        )
        .is_some_and(|available| available >= amount)
        .then_some(())
    })
    .map(|(entity, _)| entity)
}

#[cfg(test)]
pub fn resolve_public_storage_sources(
    world: &World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    resource: ResourceId,
    amount: u32,
) -> Option<Vec<ResolvedPublicStorageSource>> {
    let mut query = world.try_query::<(
        Entity,
        &BelongsToSettlement,
        &StorageAccess,
        Option<&GridPosition>,
    )>()?;

    let candidates = query
        .iter(world)
        .filter(|(_, belongs_to, access, _)| {
            belongs_to.settlement() == settlement && access.is_public_fetchable()
        })
        .map(|(entity, _, _, position)| {
            (
                entity,
                position.copied(),
                available_inventory_amount(
                    world,
                    entity,
                    resource,
                    &INVENTORY_SOURCE_RESERVATION_PURPOSES,
                )
                .unwrap_or(0),
            )
        })
        .collect();

    resolve_storage_sources_in_route_order(candidates, anchor, amount)
}

#[cfg(test)]
fn best_available_public_food_resource(
    world: &World,
    entity: Entity,
    amount: u32,
) -> Option<(ResourceId, HungerFoodPreferenceKey)> {
    let catalog = world.get_resource::<ResourceCatalog>()?;
    let economy_policy = world.get_resource::<crate::gameplay::catalog::EconomyPolicy>();
    let taxonomy_queries = world.get_resource::<ResourceTaxonomyQueryService>()?;
    let inventory = world.get::<Inventory>(entity)?.clone();

    inventory
        .iter()
        .map(|(resource, _amount)| resource)
        .filter(|resource| taxonomy_queries.is_consumable_food(catalog, *resource))
        .filter(|resource| {
            available_inventory_amount(
                world,
                entity,
                *resource,
                &INVENTORY_SOURCE_RESERVATION_PURPOSES,
            )
            .is_some_and(|available| available >= amount)
        })
        .map(|resource| {
            (
                resource,
                economy::hunger_food_preference_key_from_policy(
                    economy_policy,
                    catalog,
                    &inventory,
                    resource,
                ),
            )
        })
        .min_by_key(|(_, preference)| *preference)
}

#[cfg(test)]
pub fn resolve_public_storage_hunger_food_source(
    world: &World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    amount: u32,
) -> Option<(Entity, ResourceId)> {
    let mut query = world.try_query::<(
        Entity,
        &BelongsToSettlement,
        &StorageAccess,
        Option<&GridPosition>,
    )>()?;

    let candidates = query
        .iter(world)
        .filter(|(_, belongs_to, access, _)| {
            belongs_to.settlement() == settlement && access.is_public_fetchable()
        })
        .map(|(entity, _, _, position)| (entity, position.copied()));

    candidates
        .filter_map(|(entity, position)| {
            best_available_public_food_resource(world, entity, amount).map(
                |(resource, preference)| {
                    (
                        preference,
                        storage_distance(anchor, position, entity),
                        entity,
                        resource,
                    )
                },
            )
        })
        .min_by_key(|(preference, distance, entity, resource)| {
            (*preference, *distance, *entity, *resource)
        })
        .map(|(_, _, entity, resource)| (entity, resource))
}

#[cfg(test)]
pub fn maybe_public_storage_capacity_request(
    world: &World,
    destination: Entity,
    resource: ResourceId,
    amount: u32,
) -> Option<ReservationRequest> {
    world
        .get::<PublicStorageCapacity>(destination)
        .map(|_capacity| ReservationRequest {
            target: destination,
            resource,
            amount,
            kind: ReservationKind::Destination,
            purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
        })
}

/// The class of a resolved delivery destination, which determines which deposit primitive to use
/// and what reservation purpose authorizes the handoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryTargetClass {
    PublicStorage,
    ConstructionSite,
    WorkstationInput,
    WorkbenchInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryRequestReason {
    PublicStock,
    ConstructionMaterial,
    StationStock,
    WorkbenchInput,
    ProducerFallback,
    Recovery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryRequestPublicStoragePolicy {
    Primary,
    FallbackOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryRequestSink {
    PublicStorage,
    ConstructionSite {
        site: Entity,
    },
    WorkstationInput {
        workstation: Entity,
    },
    WorkbenchInput {
        workstation: Entity,
        input_target: Entity,
    },
}

impl DeliveryRequestSink {
    pub fn class(self) -> DeliveryTargetClass {
        match self {
            Self::PublicStorage => DeliveryTargetClass::PublicStorage,
            Self::ConstructionSite { .. } => DeliveryTargetClass::ConstructionSite,
            Self::WorkstationInput { .. } => DeliveryTargetClass::WorkstationInput,
            Self::WorkbenchInput { .. } => DeliveryTargetClass::WorkbenchInput,
        }
    }

    pub fn entity(self) -> Option<Entity> {
        match self {
            Self::PublicStorage => None,
            Self::ConstructionSite { site } => Some(site),
            Self::WorkstationInput { workstation } | Self::WorkbenchInput { workstation, .. } => {
                Some(workstation)
            }
        }
    }

    pub fn input_target(self) -> Option<Entity> {
        match self {
            Self::WorkbenchInput { input_target, .. } => Some(input_target),
            _ => None,
        }
    }

    pub fn matches_candidate(
        self,
        class: DeliveryTargetClass,
        entity: Entity,
        input_target: Option<Entity>,
    ) -> bool {
        match self {
            Self::PublicStorage => class == DeliveryTargetClass::PublicStorage,
            Self::ConstructionSite { site } => {
                class == DeliveryTargetClass::ConstructionSite && entity == site
            }
            Self::WorkstationInput { workstation } => {
                class == DeliveryTargetClass::WorkstationInput && entity == workstation
            }
            Self::WorkbenchInput {
                workstation,
                input_target: expected_target,
            } => {
                class == DeliveryTargetClass::WorkbenchInput
                    && entity == workstation
                    && input_target == Some(expected_target)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryRequestSinkPolicy {
    None,
    Prefer(DeliveryRequestSink),
    Pin(DeliveryRequestSink),
}

impl DeliveryRequestSinkPolicy {
    pub fn sink(self) -> Option<DeliveryRequestSink> {
        match self {
            Self::None => None,
            Self::Prefer(sink) | Self::Pin(sink) => Some(sink),
        }
    }

    pub fn is_pinned(self) -> bool {
        matches!(self, Self::Pin(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryTargetCandidateRanking {
    pub class: DeliveryTargetClass,
    pub entity: Entity,
    pub input_target: Option<Entity>,
    pub distance: (u32, u64),
    pub matches_requested_sink: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryTargetRequest {
    pub resource: ResourceId,
    pub amount: u32,
    pub sink_policy: DeliveryRequestSinkPolicy,
    pub public_storage_policy: DeliveryRequestPublicStoragePolicy,
    pub reason: DeliveryRequestReason,
    pub allow_partial_delivery: bool,
}

impl DeliveryTargetRequest {
    pub fn compatibility(resource: ResourceId, amount: u32) -> Self {
        Self {
            resource,
            amount,
            sink_policy: DeliveryRequestSinkPolicy::None,
            public_storage_policy: DeliveryRequestPublicStoragePolicy::Primary,
            reason: DeliveryRequestReason::ProducerFallback,
            allow_partial_delivery: true,
        }
    }

    pub fn public_stock(resource: ResourceId, amount: u32) -> Self {
        Self {
            reason: DeliveryRequestReason::PublicStock,
            ..Self::compatibility(resource, amount)
        }
    }

    pub fn pinned_construction(resource: ResourceId, amount: u32, site: Entity) -> Self {
        Self {
            resource,
            amount,
            sink_policy: DeliveryRequestSinkPolicy::Pin(DeliveryRequestSink::ConstructionSite {
                site,
            }),
            public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
            reason: DeliveryRequestReason::ConstructionMaterial,
            allow_partial_delivery: true,
        }
    }

    pub fn pinned_workstation_input(
        resource: ResourceId,
        amount: u32,
        workstation: Entity,
    ) -> Self {
        Self {
            resource,
            amount,
            sink_policy: DeliveryRequestSinkPolicy::Pin(DeliveryRequestSink::WorkstationInput {
                workstation,
            }),
            public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
            reason: DeliveryRequestReason::StationStock,
            allow_partial_delivery: true,
        }
    }

    pub fn pinned_workbench_input(
        resource: ResourceId,
        amount: u32,
        workstation: Entity,
        input_target: Entity,
    ) -> Self {
        Self {
            resource,
            amount,
            sink_policy: DeliveryRequestSinkPolicy::Pin(DeliveryRequestSink::WorkbenchInput {
                workstation,
                input_target,
            }),
            public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
            reason: DeliveryRequestReason::WorkbenchInput,
            allow_partial_delivery: true,
        }
    }

    pub fn producer_fallback(resource: ResourceId, amount: u32) -> Self {
        Self {
            resource,
            amount,
            sink_policy: DeliveryRequestSinkPolicy::None,
            public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
            reason: DeliveryRequestReason::ProducerFallback,
            allow_partial_delivery: true,
        }
    }

    pub fn recovery(resource: ResourceId, amount: u32) -> Self {
        Self {
            resource,
            amount,
            sink_policy: DeliveryRequestSinkPolicy::None,
            public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
            reason: DeliveryRequestReason::Recovery,
            allow_partial_delivery: true,
        }
    }

    pub fn with_preferred_sink(mut self, sink: DeliveryRequestSink) -> Self {
        self.sink_policy = DeliveryRequestSinkPolicy::Prefer(sink);
        self
    }

    pub fn with_pinned_sink(mut self, sink: DeliveryRequestSink) -> Self {
        self.sink_policy = DeliveryRequestSinkPolicy::Pin(sink);
        self
    }

    pub fn with_public_storage_policy(
        mut self,
        policy: DeliveryRequestPublicStoragePolicy,
    ) -> Self {
        self.public_storage_policy = policy;
        self
    }

    pub fn with_partial_delivery(mut self, allow_partial_delivery: bool) -> Self {
        self.allow_partial_delivery = allow_partial_delivery;
        self
    }

    pub fn requested_sink(&self) -> Option<DeliveryRequestSink> {
        self.sink_policy.sink()
    }

    pub fn matches_requested_sink_candidate(
        &self,
        class: DeliveryTargetClass,
        entity: Entity,
        input_target: Option<Entity>,
    ) -> bool {
        self.requested_sink()
            .is_some_and(|sink| sink.matches_candidate(class, entity, input_target))
    }

    pub fn accepts_non_public_candidate(
        &self,
        class: DeliveryTargetClass,
        entity: Entity,
        input_target: Option<Entity>,
    ) -> bool {
        if self.prefers_public_stock_storage() {
            return false;
        }
        self.requested_sink()
            .is_none_or(|sink| sink.matches_candidate(class, entity, input_target))
    }

    pub fn resolved_amount(&self, available_amount: u32) -> Option<u32> {
        if self.allow_partial_delivery {
            Some(available_amount.min(self.amount))
        } else {
            (available_amount >= self.amount).then_some(self.amount)
        }
    }

    pub fn allows_public_storage_candidate(&self) -> bool {
        match self.public_storage_policy {
            DeliveryRequestPublicStoragePolicy::Primary
            | DeliveryRequestPublicStoragePolicy::FallbackOnly => true,
        }
    }

    pub fn prefers_public_stock_storage(&self) -> bool {
        self.sink_policy == DeliveryRequestSinkPolicy::None
            && self.public_storage_policy == DeliveryRequestPublicStoragePolicy::Primary
            && self.reason == DeliveryRequestReason::PublicStock
    }

    pub fn requester_first_for_requested_sink(&self) -> bool {
        self.requested_sink().is_some()
            && self.public_storage_policy == DeliveryRequestPublicStoragePolicy::FallbackOnly
    }

    pub fn requester_first_for_any_requester(&self) -> bool {
        self.requested_sink().is_none()
            && self.public_storage_policy == DeliveryRequestPublicStoragePolicy::FallbackOnly
            && matches!(
                self.reason,
                DeliveryRequestReason::ConstructionMaterial
                    | DeliveryRequestReason::StationStock
                    | DeliveryRequestReason::WorkbenchInput
            )
    }

    pub fn uses_compatibility_ranking(&self) -> bool {
        !self.prefers_public_stock_storage()
            && !self.requester_first_for_requested_sink()
            && !self.requester_first_for_any_requester()
    }
}

fn compare_distance_then_requester_tiebreak(
    left: DeliveryTargetCandidateRanking,
    right: DeliveryTargetCandidateRanking,
) -> std::cmp::Ordering {
    left.distance
        .0
        .cmp(&right.distance.0)
        .then_with(|| match (left.class, right.class) {
            (DeliveryTargetClass::WorkbenchInput, DeliveryTargetClass::WorkbenchInput) => {
                std::cmp::Ordering::Equal
            }
            (DeliveryTargetClass::WorkbenchInput, _) => std::cmp::Ordering::Less,
            (_, DeliveryTargetClass::WorkbenchInput) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        })
        .then_with(|| left.distance.cmp(&right.distance))
        .then_with(|| left.entity.cmp(&right.entity))
        .then_with(|| left.input_target.cmp(&right.input_target))
}

fn compare_compatibility_delivery_candidates(
    left: DeliveryTargetCandidateRanking,
    right: DeliveryTargetCandidateRanking,
    prefer_public_storage_over_station_stock: bool,
    prefer_construction_site_over_public_storage: bool,
) -> std::cmp::Ordering {
    match (left.class, right.class) {
        (
            DeliveryTargetClass::WorkbenchInput,
            DeliveryTargetClass::WorkstationInput | DeliveryTargetClass::PublicStorage,
        ) => std::cmp::Ordering::Less,
        (
            DeliveryTargetClass::WorkstationInput | DeliveryTargetClass::PublicStorage,
            DeliveryTargetClass::WorkbenchInput,
        ) => std::cmp::Ordering::Greater,
        _ => left
            .distance
            .0
            .cmp(&right.distance.0)
            .then_with(|| match (left.class, right.class) {
                (DeliveryTargetClass::WorkbenchInput, DeliveryTargetClass::WorkbenchInput) => {
                    std::cmp::Ordering::Equal
                }
                (DeliveryTargetClass::WorkbenchInput, _) => std::cmp::Ordering::Less,
                (_, DeliveryTargetClass::WorkbenchInput) => std::cmp::Ordering::Greater,
                (DeliveryTargetClass::WorkstationInput, DeliveryTargetClass::PublicStorage)
                    if prefer_public_storage_over_station_stock =>
                {
                    std::cmp::Ordering::Greater
                }
                (DeliveryTargetClass::PublicStorage, DeliveryTargetClass::WorkstationInput)
                    if prefer_public_storage_over_station_stock =>
                {
                    std::cmp::Ordering::Less
                }
                (DeliveryTargetClass::ConstructionSite, DeliveryTargetClass::PublicStorage)
                    if prefer_construction_site_over_public_storage =>
                {
                    std::cmp::Ordering::Less
                }
                (DeliveryTargetClass::PublicStorage, DeliveryTargetClass::ConstructionSite)
                    if prefer_construction_site_over_public_storage =>
                {
                    std::cmp::Ordering::Greater
                }
                _ => left.distance.cmp(&right.distance),
            }),
    }
}

fn delivery_candidate_policy_rank(
    request: &DeliveryTargetRequest,
    candidate: DeliveryTargetCandidateRanking,
) -> u8 {
    if request.prefers_public_stock_storage() {
        return u8::from(candidate.class != DeliveryTargetClass::PublicStorage);
    }
    if request.requester_first_for_requested_sink() {
        return if candidate.matches_requested_sink {
            0
        } else if candidate.class == DeliveryTargetClass::PublicStorage {
            2
        } else {
            1
        };
    }
    if request.requester_first_for_any_requester() {
        return u8::from(candidate.class == DeliveryTargetClass::PublicStorage);
    }
    0
}

pub fn compare_delivery_target_candidates(
    request: &DeliveryTargetRequest,
    left: DeliveryTargetCandidateRanking,
    right: DeliveryTargetCandidateRanking,
    prefer_public_storage_over_station_stock: bool,
    prefer_construction_site_over_public_storage: bool,
) -> std::cmp::Ordering {
    if request.uses_compatibility_ranking() {
        return compare_compatibility_delivery_candidates(
            left,
            right,
            prefer_public_storage_over_station_stock,
            prefer_construction_site_over_public_storage,
        );
    }

    delivery_candidate_policy_rank(request, left)
        .cmp(&delivery_candidate_policy_rank(request, right))
        .then_with(|| compare_distance_then_requester_tiebreak(left, right))
}

/// A fully resolved delivery destination for carried goods. Carries everything the plan builder
/// needs to emit the correct deposit step and reservation without knowing sink-specific details.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedDeliveryTarget {
    pub entity: Entity,
    pub input_target: Option<Entity>,
    pub class: DeliveryTargetClass,
    pub resource: ResourceId,
    pub amount: u32,
    /// Destination-side reservation requests needed to claim this handoff.
    pub reservation_requests: Vec<ReservationRequest>,
}

impl ResolvedDeliveryTarget {
    /// Returns the `ActivityPrimitive` that deposits the carried resource into this destination.
    pub fn deposit_primitive(&self) -> ActivityPrimitive {
        match self.class {
            DeliveryTargetClass::PublicStorage => {
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: self.entity,
                    resource: self.resource,
                    amount: self.amount,
                })
            }
            DeliveryTargetClass::ConstructionSite => {
                ActivityPrimitive::instant(DepositToConstruction {
                    site: self.entity,
                    resource: self.resource,
                    amount: self.amount,
                })
            }
            DeliveryTargetClass::WorkstationInput => {
                ActivityPrimitive::instant(DepositToWorkstationInput {
                    workstation: self.entity,
                    input_target: self.input_target.unwrap_or(self.entity),
                    resource: self.resource,
                    amount: self.amount,
                })
            }
            DeliveryTargetClass::WorkbenchInput => {
                ActivityPrimitive::instant(DepositToWorkstationInput {
                    workstation: self.entity,
                    input_target: self.input_target.unwrap_or(self.entity),
                    resource: self.resource,
                    amount: self.amount,
                })
            }
        }
    }
}

/// A candidate delivery destination with its distance and class for cross-class ranking.
#[cfg(test)]
struct DeliveryCandidate {
    entity: Entity,
    input_target: Option<Entity>,
    class: DeliveryTargetClass,
    distance: (u32, u64),
    /// The amount this target can actually absorb, which may be less than the requested amount
    /// when a construction site or workstation has partial demand.
    effective_amount: u32,
}

#[cfg(test)]
fn all_construction_demand_candidates(
    world: &World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    request: &DeliveryTargetRequest,
) -> Vec<DeliveryCandidate> {
    let resource = request.resource;
    let candidates: Vec<_> = world
        .archetypes()
        .iter()
        .flat_map(|archetype| archetype.entities().iter())
        .filter_map(|entity| {
            let entity_ref = world.get_entity(entity.id()).ok()?;
            let belongs_to = entity_ref.get::<BelongsToSettlement>()?;
            entity_ref.get::<ConstructionMaterialRequirements>()?;
            (belongs_to.settlement() == settlement)
                .then_some((entity.id(), entity_ref.get::<GridPosition>().copied()))
        })
        .collect();

    let mut construction_demand_candidates = Vec::new();
    for (entity, position) in candidates {
        // Use outstanding demand (ignoring reservations) so construction remains a valid
        // delivery target even when all demand slots are reservation-saturated. This prevents
        // deadlocks where in-flight workers hold all reservations but some stall or fail,
        // leaving no path for fresh deliveries. Over-delivery is harmless: extra materials
        // persist in the construction site inventory and transfer to the completed building.
        if let Some(outstanding) = outstanding_construction_demand(world, entity, resource)
            && outstanding > 0
            && request.accepts_non_public_candidate(
                DeliveryTargetClass::ConstructionSite,
                entity,
                None,
            )
            && let Some(effective_amount) = request.resolved_amount(outstanding)
        {
            let distance = storage_distance(anchor, position, entity);
            construction_demand_candidates.push(DeliveryCandidate {
                entity,
                input_target: None,
                class: DeliveryTargetClass::ConstructionSite,
                distance,
                effective_amount,
            });
        }
    }
    construction_demand_candidates
}

#[cfg(test)]
fn workstation_input_demand_candidates(
    world: &mut World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    request: &DeliveryTargetRequest,
) -> Option<DeliveryCandidate> {
    let resource = request.resource;
    let candidates: Vec<_> = world
        .archetypes()
        .iter()
        .flat_map(|archetype| archetype.entities().iter())
        .filter_map(|entity| {
            let entity_ref = world.get_entity(entity.id()).ok()?;
            let belongs_to = entity_ref.get::<BelongsToSettlement>()?;
            entity_ref.get::<crate::gameplay::construction::components::WorkstationCapacity>()?;
            (belongs_to.settlement() == settlement)
                .then_some((entity.id(), entity_ref.get::<GridPosition>().copied()))
        })
        .collect();

    let mut system_state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(world);
    let (construction, reservations) = system_state.get(world);
    let mut best: Option<DeliveryCandidate> = None;
    for (entity, position) in candidates {
        if let Some(available) =
            construction.available_workstation_input_demand(&reservations, entity, resource)
            && available > 0
            && request.accepts_non_public_candidate(
                DeliveryTargetClass::WorkstationInput,
                entity,
                None,
            )
            && let Some(effective_amount) = request.resolved_amount(available)
        {
            let distance = storage_distance(anchor, position, entity);
            if best
                .as_ref()
                .is_none_or(|current| distance < current.distance)
            {
                best = Some(DeliveryCandidate {
                    entity,
                    input_target: None,
                    class: DeliveryTargetClass::WorkstationInput,
                    distance,
                    effective_amount,
                });
            }
        }
    }
    best
}

#[cfg(test)]
fn workbench_input_demand_candidates(
    world: &mut World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    request: &DeliveryTargetRequest,
) -> Option<DeliveryCandidate> {
    let resource = request.resource;
    let mut system_state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(world);
    let (construction, reservations) = system_state.get(world);
    let mut best: Option<DeliveryCandidate> = None;

    for (workstation, belongs_to, position) in construction.workstations.iter() {
        if belongs_to.settlement() != settlement {
            continue;
        }
        let Some(workbenches) = construction
            .workstation_semantics
            .workbench_entities(workstation)
        else {
            continue;
        };
        for workbench in workbenches.iter() {
            let Some(available) =
                construction.available_workbench_input_demand(&reservations, workbench, resource)
            else {
                continue;
            };
            let Some(effective_amount) = request.resolved_amount(available) else {
                continue;
            };
            if available == 0
                || !request.accepts_non_public_candidate(
                    DeliveryTargetClass::WorkbenchInput,
                    workstation,
                    Some(workbench),
                )
            {
                continue;
            }
            let distance = storage_distance(anchor, position.copied(), workstation);
            if best
                .as_ref()
                .is_none_or(|current| distance < current.distance)
            {
                best = Some(DeliveryCandidate {
                    entity: workstation,
                    input_target: Some(workbench),
                    class: DeliveryTargetClass::WorkbenchInput,
                    distance,
                    effective_amount,
                });
            }
        }
    }

    best
}

#[cfg(test)]
fn public_storage_candidate(
    world: &World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    request: &DeliveryTargetRequest,
) -> Option<DeliveryCandidate> {
    if !request.allows_public_storage_candidate() {
        return None;
    }

    let amount = request.amount;
    let mut best = None;
    for (entity, _, _, position) in world
        .try_query::<(
            Entity,
            &BelongsToSettlement,
            &StorageAccess,
            Option<&GridPosition>,
        )>()?
        .iter(world)
        .filter(|(_, belongs_to, access, _)| {
            belongs_to.settlement() == settlement && access.is_public_fetchable()
        })
    {
        if world.get::<DepletableStorage>(entity).is_some() {
            continue;
        }
        let accepts = if world.get::<PublicStorageCapacity>(entity).is_some() {
            available_public_storage_capacity(world, entity)
                .is_some_and(|available| available >= amount)
        } else {
            true
        };
        if !accepts {
            continue;
        }
        let distance = storage_distance(anchor, position.copied(), entity);
        if best
            .as_ref()
            .is_none_or(|current: &DeliveryCandidate| distance < current.distance)
        {
            best = Some(DeliveryCandidate {
                entity,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                distance,
                effective_amount: request.amount,
            });
        }
    }
    best
}

#[cfg(test)]
fn build_resolved_target(
    world: &World,
    candidate: DeliveryCandidate,
    resource: ResourceId,
    amount: u32,
) -> ResolvedDeliveryTarget {
    let reservation_requests = match candidate.class {
        DeliveryTargetClass::ConstructionSite => vec![ReservationRequest {
            target: candidate.entity,
            resource,
            amount,
            kind: ReservationKind::Destination,
            purpose: reservation_purposes::CONSTRUCTION_DEMAND,
        }],
        DeliveryTargetClass::WorkstationInput => vec![ReservationRequest {
            target: candidate.entity,
            resource,
            amount,
            kind: ReservationKind::Destination,
            purpose: reservation_purposes::WORKSTATION_INPUT_DEMAND,
        }],
        DeliveryTargetClass::WorkbenchInput => vec![ReservationRequest {
            target: candidate.input_target.unwrap_or(candidate.entity),
            resource,
            amount,
            kind: ReservationKind::Destination,
            purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
        }],
        DeliveryTargetClass::PublicStorage => {
            maybe_public_storage_capacity_request(world, candidate.entity, resource, amount)
                .into_iter()
                .collect()
        }
    };
    ResolvedDeliveryTarget {
        entity: candidate.entity,
        input_target: candidate.input_target,
        class: candidate.class,
        resource,
        amount,
        reservation_requests,
    }
}

/// Resolves the best available delivery destination for the given request. Compatibility requests
/// keep the historical nearest-sink ranking, while request-aware calls can prioritize an explicit
/// requester ahead of public storage and only fall back when the request policy allows it.
#[cfg(test)]
pub fn resolve_delivery_target_for_request(
    world: &mut World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    request: &DeliveryTargetRequest,
) -> Option<ResolvedDeliveryTarget> {
    let mut best: Option<DeliveryCandidate> = None;
    let prefer_public_storage_over_station_stock = world
        .get_resource::<ResourceCatalog>()
        .is_some_and(|catalog| {
            crate::gameplay::crafting::is_food_processing_input(request.resource, catalog)
        });
    let construction_candidates =
        all_construction_demand_candidates(world, settlement, anchor, request);
    let prefer_construction_site_over_public_storage = construction_candidates.len() > 1;

    // Collect the nearest candidate in each class.
    let candidates = [
        workbench_input_demand_candidates(world, settlement, anchor, request),
        construction_candidates
            .into_iter()
            .min_by_key(|candidate| candidate.distance),
        workstation_input_demand_candidates(world, settlement, anchor, request),
        public_storage_candidate(world, settlement, anchor, request),
    ];

    for candidate in candidates.into_iter().flatten() {
        let preferred = best.as_ref().is_none_or(|current| {
            compare_delivery_target_candidates(
                request,
                DeliveryTargetCandidateRanking {
                    class: candidate.class,
                    entity: candidate.entity,
                    input_target: candidate.input_target,
                    distance: candidate.distance,
                    matches_requested_sink: request.matches_requested_sink_candidate(
                        candidate.class,
                        candidate.entity,
                        candidate.input_target,
                    ),
                },
                DeliveryTargetCandidateRanking {
                    class: current.class,
                    entity: current.entity,
                    input_target: current.input_target,
                    distance: current.distance,
                    matches_requested_sink: request.matches_requested_sink_candidate(
                        current.class,
                        current.entity,
                        current.input_target,
                    ),
                },
                prefer_public_storage_over_station_stock,
                prefer_construction_site_over_public_storage,
            ) == std::cmp::Ordering::Less
        });
        if preferred {
            best = Some(candidate);
        }
    }

    best.map(|candidate| {
        let effective = candidate.effective_amount;
        build_resolved_target(world, candidate, request.resource, effective)
    })
}

#[cfg(test)]
pub fn resolve_delivery_target(
    world: &mut World,
    settlement: Entity,
    anchor: Option<GridPosition>,
    resource: ResourceId,
    amount: u32,
) -> Option<ResolvedDeliveryTarget> {
    resolve_delivery_target_for_request(
        world,
        settlement,
        anchor,
        &DeliveryTargetRequest::compatibility(resource, amount),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::ConstructionPlugin;
    use crate::gameplay::construction::components::{
        AllowedWorkstationRoutes, PublicStorageCapacity, WorkstationCapacity,
    };
    use crate::gameplay::construction::prelude::ConstructionTarget;
    use crate::gameplay::construction::workstation::{
        WorkstationBuffers, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
        WorkstationWorkbenchState,
    };
    use crate::gameplay::crafting::{COOK_MEAT, CRAFT_WOODEN_SPEAR};
    use crate::gameplay::economy::{DepletableStorage, Inventory, StorageAccess};
    use crate::gameplay::settlement::{
        BelongsToSettlement, ConstructionSiteBundle, SettlementBundle, SettlementId,
    };
    use crate::gameplay::world::{GameTime, GameTimeConfig, Season};
    use crate::prelude::enable_strict_ecs_error_handler;

    fn spawn_depletable_storage(
        world: &mut World,
        settlement: Entity,
        position: GridPosition,
        inventory: Inventory,
    ) -> Entity {
        world
            .spawn((
                Name::new("Depletable"),
                BelongsToSettlement(settlement),
                position,
                inventory,
                StorageAccess::Public,
                DepletableStorage,
            ))
            .id()
    }

    fn spawn_public_storage(
        world: &mut World,
        settlement: Entity,
        position: GridPosition,
        capacity: u32,
    ) -> Entity {
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
        world
            .spawn((
                Name::new("Storage"),
                BelongsToSettlement(settlement),
                position,
                Inventory::default(),
                StorageAccess::Public,
                PublicStorageCapacity(capacity),
            ))
            .id()
    }

    fn spawn_workstation_with_workbench(
        world: &mut World,
        settlement: Entity,
        position: GridPosition,
        route: &str,
        input_buffer_capacity: u32,
        input_inventory: Inventory,
        workbench_state: WorkstationWorkbenchState,
    ) -> (Entity, Entity) {
        let workstation = world
            .spawn((
                Name::new("Workstation"),
                BelongsToSettlement(settlement),
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
                ),
                AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from(route),
                ]),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity,
                    output_buffer_capacity: 4,
                },
                position,
            ))
            .id();
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            world,
            workstation,
            Some(BelongsToSettlement(settlement)),
            WorkstationBuffers::new(input_inventory, Inventory::default()),
            [workbench_state],
        );
        (
            workstation,
            workbenches
                .iter()
                .next()
                .expect("fixture should create one workbench"),
        )
    }

    #[test]
    fn delivery_target_request_builders_cover_public_stock_pinned_and_fallback_shapes() {
        let site = Entity::from_raw_u32(100).unwrap();
        let workstation = Entity::from_raw_u32(101).unwrap();
        let workbench = Entity::from_raw_u32(102).unwrap();

        assert_eq!(
            DeliveryTargetRequest::public_stock(test_id("sticks"), 2),
            DeliveryTargetRequest {
                resource: test_id("sticks"),
                amount: 2,
                sink_policy: DeliveryRequestSinkPolicy::None,
                public_storage_policy: DeliveryRequestPublicStoragePolicy::Primary,
                reason: DeliveryRequestReason::PublicStock,
                allow_partial_delivery: true,
            }
        );
        assert_eq!(
            DeliveryTargetRequest::pinned_construction(test_id("sticks"), 3, site),
            DeliveryTargetRequest {
                resource: test_id("sticks"),
                amount: 3,
                sink_policy: DeliveryRequestSinkPolicy::Pin(
                    DeliveryRequestSink::ConstructionSite { site },
                ),
                public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
                reason: DeliveryRequestReason::ConstructionMaterial,
                allow_partial_delivery: true,
            }
        );
        assert_eq!(
            DeliveryTargetRequest::pinned_workstation_input(test_id("sticks"), 4, workstation,),
            DeliveryTargetRequest {
                resource: test_id("sticks"),
                amount: 4,
                sink_policy: DeliveryRequestSinkPolicy::Pin(
                    DeliveryRequestSink::WorkstationInput { workstation },
                ),
                public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
                reason: DeliveryRequestReason::StationStock,
                allow_partial_delivery: true,
            }
        );
        assert_eq!(
            DeliveryTargetRequest::pinned_workbench_input(
                test_id("sticks"),
                5,
                workstation,
                workbench,
            ),
            DeliveryTargetRequest {
                resource: test_id("sticks"),
                amount: 5,
                sink_policy: DeliveryRequestSinkPolicy::Pin(DeliveryRequestSink::WorkbenchInput {
                    workstation,
                    input_target: workbench,
                },),
                public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
                reason: DeliveryRequestReason::WorkbenchInput,
                allow_partial_delivery: true,
            }
        );
        assert_eq!(
            DeliveryTargetRequest::recovery(test_id("sticks"), 1)
                .with_preferred_sink(DeliveryRequestSink::ConstructionSite { site })
                .with_partial_delivery(false),
            DeliveryTargetRequest {
                resource: test_id("sticks"),
                amount: 1,
                sink_policy: DeliveryRequestSinkPolicy::Prefer(
                    DeliveryRequestSink::ConstructionSite { site },
                ),
                public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
                reason: DeliveryRequestReason::Recovery,
                allow_partial_delivery: false,
            }
        );
    }

    #[test]
    fn resolve_delivery_target_for_request_narrows_to_requested_construction_site() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
            .id();
        let _storage = spawn_public_storage(world, settlement, GridPosition::new(12, 0), 4);
        let _nearer_site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(2, 0),
            ))
            .id();
        let requested_site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(6, 0),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::pinned_construction(test_id("sticks"), 1, requested_site),
        );

        assert!(matches!(
            target,
            Some(ResolvedDeliveryTarget {
                class: DeliveryTargetClass::ConstructionSite,
                ..
            })
        ));
        assert_eq!(target.map(|target| target.entity), Some(requested_site));
    }

    #[test]
    fn resolve_delivery_target_for_request_matches_compatibility_wrapper() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let _storage = spawn_public_storage(world, settlement, GridPosition::new(2, 0), 4);
        let site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(5, 0),
            ))
            .id();
        app.update();

        let request_target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::compatibility(test_id("sticks"), 1),
        );
        let compatibility_target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert_eq!(request_target, compatibility_target);
        assert_ne!(
            request_target.map(|target| target.entity),
            Some(site),
            "this coverage should continue matching the current compatibility wrapper until requester-first ranking changes"
        );
    }

    #[test]
    fn resolve_delivery_target_for_public_stock_request_prefers_public_storage() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(5, 0), 4);
        let nearer_site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(1, 0),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::public_stock(test_id("sticks"), 1),
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
        assert_ne!(storage, nearer_site);
    }

    #[test]
    fn resolve_delivery_target_for_request_prefers_pinned_construction_over_closer_storage() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(6, 0),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::pinned_construction(test_id("sticks"), 1, site),
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: site,
                input_target: None,
                class: DeliveryTargetClass::ConstructionSite,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: site,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::CONSTRUCTION_DEMAND,
                }],
            })
        );
        assert_ne!(storage, site);
    }

    #[test]
    fn resolve_delivery_target_for_request_prefers_preferred_workbench_over_closer_storage() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let (workstation, workbench) = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(6, 0),
            "primitive_crafting",
            4,
            Inventory::default(),
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_SPEAR,
                }),
                inventory: Inventory::default(),
                unattended_process: None,
            },
        );
        app.update();

        let target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::recovery(test_id("sticks"), 1).with_preferred_sink(
                DeliveryRequestSink::WorkbenchInput {
                    workstation,
                    input_target: workbench,
                },
            ),
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: workstation,
                input_target: Some(workbench),
                class: DeliveryTargetClass::WorkbenchInput,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: workbench,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
                }],
            })
        );
        assert_ne!(storage, workstation);
    }

    #[test]
    fn resolve_delivery_target_for_request_falls_back_when_pinned_requester_is_invalid() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let storage = spawn_public_storage(&mut world, settlement, GridPosition::new(2, 0), 4);

        let target = resolve_delivery_target_for_request(
            &mut world,
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::pinned_construction(
                test_id("sticks"),
                1,
                Entity::from_raw_u32(999).unwrap(),
            ),
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_for_request_falls_back_when_pinned_workbench_is_full() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(3, 0), 4);
        let current_time = GameTime::default();
        let config = GameTimeConfig::default();
        let mut full_workbench_inventory = Inventory::default();
        full_workbench_inventory.add_at_time(test_id("sticks"), 3, current_time, &config);
        let (workstation, workbench) = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(1, 0),
            "primitive_crafting",
            4,
            Inventory::default(),
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_SPEAR,
                }),
                inventory: full_workbench_inventory,
                unattended_process: None,
            },
        );
        app.update();

        let target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::pinned_workbench_input(
                test_id("sticks"),
                1,
                workstation,
                workbench,
            ),
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
        assert_ne!(storage, workbench);
    }

    #[test]
    fn resolve_delivery_target_for_request_falls_back_when_pinned_workbench_is_reservation_saturated()
     {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(3, 0), 4);
        let (workstation, workbench) = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(1, 0),
            "primitive_crafting",
            4,
            Inventory::default(),
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_SPEAR,
                }),
                inventory: Inventory::default(),
                unattended_process: None,
            },
        );
        let reservation_owner = world.spawn_empty().id();
        world.spawn((
            ResourceReservation,
            ReservationState::Active,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(reservation_owner),
            ReservesTarget(workbench),
            Reservation {
                resource: test_id("sticks"),
                amount: 3,
                kind: ReservationKind::Destination,
                purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
            },
        ));
        app.update();

        let target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::pinned_workbench_input(
                test_id("sticks"),
                1,
                workstation,
                workbench,
            ),
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_for_request_limits_pinned_workstation_delivery_to_remaining_demand()
    {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let _storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let workstation = world
            .spawn((
                Name::new("Crafters Hut"),
                BelongsToSettlement(settlement),
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
                ),
                AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from(
                        "primitive_crafting",
                    ),
                ]),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
                GridPosition::new(6, 0),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target_for_request(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            &DeliveryTargetRequest::pinned_workstation_input(test_id("sticks"), 4, workstation),
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: workstation,
                input_target: None,
                class: DeliveryTargetClass::WorkstationInput,
                resource: test_id("sticks"),
                amount: 3,
                reservation_requests: vec![ReservationRequest {
                    target: workstation,
                    resource: test_id("sticks"),
                    amount: 3,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::WORKSTATION_INPUT_DEMAND,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_falls_back_to_public_storage_when_no_explicit_requester() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let storage = spawn_public_storage(&mut world, settlement, GridPosition::new(2, 0), 4);

        let target = resolve_delivery_target(
            &mut world,
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_prefers_construction_site_over_public_storage() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
            .id();
        let _storage = spawn_public_storage(world, settlement, GridPosition::new(5, 0), 4);
        let site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(2, 0),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert!(matches!(
            target,
            Some(ResolvedDeliveryTarget {
                class: DeliveryTargetClass::ConstructionSite,
                ..
            })
        ));
        assert_eq!(target.map(|t| t.entity), Some(site));
    }

    #[test]
    fn resolve_delivery_target_currently_prefers_closer_public_storage_over_single_construction_site()
     {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(6, 0),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
        assert_ne!(
            storage, site,
            "the characterization needs a farther requester so future pinned-requester resolver work can flip this expectation"
        );
    }

    #[test]
    fn resolve_delivery_target_prefers_workstation_over_public_storage_for_recipe_inputs() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let _storage = spawn_public_storage(world, settlement, GridPosition::new(5, 0), 4);
        // crafters_hut supports primitive crafting recipes that use Resource::Sticks as an input.
        let workstation = world
            .spawn((
                Name::new("Crafters Hut"),
                BelongsToSettlement(settlement),
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
                ),
                crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from(
                        "primitive_crafting",
                    ),
                ]),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
                GridPosition::new(2, 0),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert!(matches!(
            target,
            Some(ResolvedDeliveryTarget {
                class: DeliveryTargetClass::WorkstationInput,
                ..
            })
        ));
        assert_eq!(target.map(|t| t.entity), Some(workstation));
    }

    #[test]
    fn resolve_delivery_target_prefers_workbench_input_over_public_storage() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let _storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let (workstation, workbench) = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(0, 1),
            "primitive_crafting",
            4,
            Inventory::default(),
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_SPEAR,
                }),
                inventory: Inventory::default(),
                unattended_process: None,
            },
        );
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: workstation,
                input_target: Some(workbench),
                class: DeliveryTargetClass::WorkbenchInput,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: workbench,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_keeps_public_storage_over_station_stock_on_equal_distance() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let _ = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(0, 1),
            "food_preparation",
            4,
            Inventory::default(),
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment { recipe: COOK_MEAT }),
                inventory: Inventory::default(),
                unattended_process: None,
            },
        );
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("raw_fish"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("raw_fish"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("raw_fish"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_keeps_station_stock_over_public_storage_for_non_food_inputs_on_equal_distance()
     {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let workstation = world
            .spawn((
                Name::new("Crafters Hut"),
                BelongsToSettlement(settlement),
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
                ),
                AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from(
                        "primitive_crafting",
                    ),
                ]),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
                GridPosition::new(0, 1),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: workstation,
                input_target: None,
                class: DeliveryTargetClass::WorkstationInput,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: workstation,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::WORKSTATION_INPUT_DEMAND,
                }],
            })
        );
        assert_ne!(storage, workstation);
    }

    #[test]
    fn resolve_delivery_target_prefers_construction_site_on_equal_distance_when_multiple_sites_need_the_resource()
     {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(0, 1),
            ))
            .id();
        let _other_site = world
            .spawn((
                ConstructionSiteBundle::new(settlement),
                ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                Inventory::default(),
                GridPosition::new(3, 3),
            ))
            .id();
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: site,
                input_target: None,
                class: DeliveryTargetClass::ConstructionSite,
                resource: test_id("sticks"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: site,
                    resource: test_id("sticks"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::CONSTRUCTION_DEMAND,
                }],
            })
        );
        assert_ne!(storage, site);
    }

    #[test]
    fn resolve_delivery_target_limits_workbench_delivery_to_remaining_recipe_need() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let (workstation, workbench) = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(2, 0),
            "primitive_crafting",
            4,
            Inventory::default(),
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_SPEAR,
                }),
                inventory: {
                    let current_time = GameTime::default();
                    let config = GameTimeConfig::default();
                    let mut inventory = Inventory::default();
                    inventory.add_at_time(test_id("sticks"), 1, current_time, &config);
                    inventory
                },
                unattended_process: None,
            },
        );
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            3,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: workstation,
                input_target: Some(workbench),
                class: DeliveryTargetClass::WorkbenchInput,
                resource: test_id("sticks"),
                amount: 2,
                reservation_requests: vec![ReservationRequest {
                    target: workbench,
                    resource: test_id("sticks"),
                    amount: 2,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_prefers_workbench_when_station_stock_is_full() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let _storage = spawn_public_storage(world, settlement, GridPosition::new(3, 0), 4);
        let (workstation, workbench) = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(1, 0),
            "primitive_crafting",
            1,
            {
                let current_time = GameTime::default();
                let config = GameTimeConfig::default();
                let mut inventory = Inventory::default();
                inventory.add_at_time(test_id("sticks"), 1, current_time, &config);
                inventory
            },
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                }),
                inventory: {
                    let current_time = GameTime::default();
                    let config = GameTimeConfig::default();
                    let mut inventory = Inventory::default();
                    inventory.add_at_time(test_id("sticks"), 1, current_time, &config);
                    inventory
                },
                unattended_process: None,
            },
        );
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("stone"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: workstation,
                input_target: Some(workbench),
                class: DeliveryTargetClass::WorkbenchInput,
                resource: test_id("stone"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: workbench,
                    resource: test_id("stone"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_falls_back_to_public_storage_when_workbench_cannot_use_resource() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.add_plugins(ConstructionPlugin);

        let world = app.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Crafters"))
            .id();
        let storage = spawn_public_storage(world, settlement, GridPosition::new(1, 0), 4);
        let _ = spawn_workstation_with_workbench(
            world,
            settlement,
            GridPosition::new(6, 0),
            "primitive_crafting",
            4,
            Inventory::default(),
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_SPEAR,
                }),
                inventory: Inventory::default(),
                unattended_process: None,
            },
        );
        app.update();

        let target = resolve_delivery_target(
            app.world_mut(),
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("berries"),
            1,
        );

        assert_eq!(
            target,
            Some(ResolvedDeliveryTarget {
                entity: storage,
                input_target: None,
                class: DeliveryTargetClass::PublicStorage,
                resource: test_id("berries"),
                amount: 1,
                reservation_requests: vec![ReservationRequest {
                    target: storage,
                    resource: test_id("berries"),
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                }],
            })
        );
    }

    #[test]
    fn resolve_delivery_target_deposit_primitive_matches_class() {
        let entity = Entity::from_raw_u32(42).unwrap();
        let make_target = |class| ResolvedDeliveryTarget {
            entity,
            input_target: None,
            class,
            resource: test_id("sticks"),
            amount: 1,
            reservation_requests: vec![],
        };

        assert!(
            make_target(DeliveryTargetClass::PublicStorage)
                .deposit_primitive()
                .is_instant::<DepositToPublicStorage>()
        );
        assert!(
            make_target(DeliveryTargetClass::ConstructionSite)
                .deposit_primitive()
                .is_instant::<DepositToConstruction>()
        );
        assert!(
            make_target(DeliveryTargetClass::WorkstationInput)
                .deposit_primitive()
                .is_instant::<DepositToWorkstationInput>()
        );
        assert!(
            make_target(DeliveryTargetClass::WorkbenchInput)
                .deposit_primitive()
                .is_instant::<DepositToWorkstationInput>()
        );
    }

    #[test]
    fn depletable_storage_is_excluded_from_destination_resolution() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        spawn_depletable_storage(
            &mut world,
            settlement,
            GridPosition::new(1, 0),
            Inventory::default(),
        );

        let result = resolve_public_storage_destination(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            1,
        );
        assert_eq!(result, None);
    }

    #[test]
    fn depletable_storage_is_excluded_from_destination_but_normal_storage_is_found() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        spawn_depletable_storage(
            &mut world,
            settlement,
            GridPosition::new(1, 0),
            Inventory::default(),
        );
        let storage = spawn_public_storage(&mut world, settlement, GridPosition::new(3, 0), 10);

        let result = resolve_public_storage_destination(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            1,
        );
        assert_eq!(result, Some(storage));
    }

    #[test]
    fn depletable_storage_is_valid_as_source() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let mut inventory = Inventory::default();
        inventory.add_stable(test_id("sticks"), 5);
        let stash =
            spawn_depletable_storage(&mut world, settlement, GridPosition::new(1, 0), inventory);

        let result = resolve_public_storage_source(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            test_id("sticks"),
            1,
        );
        assert_eq!(result, Some(stash));
    }

    #[test]
    fn resolve_public_storage_sources_collects_split_storages_in_route_order() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let barley_grain = test_id("barley_grain");
        let farther = spawn_public_storage(&mut world, settlement, GridPosition::new(5, 0), 10);
        let nearest = spawn_public_storage(&mut world, settlement, GridPosition::new(1, 0), 10);
        let middle = spawn_public_storage(&mut world, settlement, GridPosition::new(2, 0), 10);
        world
            .get_mut::<Inventory>(nearest)
            .unwrap()
            .add_stable(barley_grain, 2);
        world
            .get_mut::<Inventory>(middle)
            .unwrap()
            .add_stable(barley_grain, 2);
        world
            .get_mut::<Inventory>(farther)
            .unwrap()
            .add_stable(barley_grain, 1);

        let result = resolve_public_storage_sources(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            barley_grain,
            5,
        );

        assert_eq!(
            result,
            Some(vec![
                ResolvedPublicStorageSource {
                    entity: nearest,
                    amount: 2,
                },
                ResolvedPublicStorageSource {
                    entity: middle,
                    amount: 2,
                },
                ResolvedPublicStorageSource {
                    entity: farther,
                    amount: 1,
                },
            ])
        );
    }

    #[test]
    fn resolve_public_storage_sources_returns_none_when_total_is_insufficient() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let barley_grain = test_id("barley_grain");
        let first = spawn_public_storage(&mut world, settlement, GridPosition::new(1, 0), 10);
        let second = spawn_public_storage(&mut world, settlement, GridPosition::new(2, 0), 10);
        world
            .get_mut::<Inventory>(first)
            .unwrap()
            .add_stable(barley_grain, 2);
        world
            .get_mut::<Inventory>(second)
            .unwrap()
            .add_stable(barley_grain, 2);

        let result = resolve_public_storage_sources(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            barley_grain,
            5,
        );

        assert_eq!(result, None);
    }

    #[test]
    fn resolve_public_storage_hunger_food_source_prefers_fresh_food_before_preserved_food() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let storage = spawn_public_storage(&mut world, settlement, GridPosition::new(1, 0), 10);

        let current_time = GameTime::new(1, Season::Autumn, 1, 0);
        let config = GameTimeConfig::default();
        let mut inventory = world.get_mut::<Inventory>(storage).unwrap();
        inventory.add_stable(test_id("dried_meat"), 2);
        inventory.add_at_time(test_id("berries"), 2, current_time, &config);

        let result = resolve_public_storage_hunger_food_source(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            1,
        );

        assert_eq!(result, Some((storage, test_id("berries"))));
    }

    #[test]
    fn resolve_public_storage_hunger_food_source_prefers_farther_normal_food_over_nearer_barley() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let nearer_barley =
            spawn_public_storage(&mut world, settlement, GridPosition::new(1, 0), 10);
        let farther_preserved =
            spawn_public_storage(&mut world, settlement, GridPosition::new(4, 0), 10);

        let current_time = GameTime::new(1, Season::Autumn, 1, 0);
        let config = GameTimeConfig::default();
        world
            .get_mut::<Inventory>(nearer_barley)
            .unwrap()
            .add_at_time(test_id("barley_sheaf"), 2, current_time, &config);
        world
            .get_mut::<Inventory>(farther_preserved)
            .unwrap()
            .add_stable(test_id("dried_meat"), 2);

        let result = resolve_public_storage_hunger_food_source(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            1,
        );

        assert_eq!(result, Some((farther_preserved, test_id("dried_meat"))));
    }

    #[test]
    fn resolve_public_storage_hunger_food_source_prefers_nearest_barley_when_it_is_only_food() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let nearer_barley =
            spawn_public_storage(&mut world, settlement, GridPosition::new(1, 0), 10);
        let farther_barley =
            spawn_public_storage(&mut world, settlement, GridPosition::new(4, 0), 10);

        let current_time = GameTime::new(1, Season::Autumn, 1, 0);
        let config = GameTimeConfig::default();
        world
            .get_mut::<Inventory>(nearer_barley)
            .unwrap()
            .add_at_time(test_id("barley_sheaf"), 2, current_time, &config);
        world
            .get_mut::<Inventory>(farther_barley)
            .unwrap()
            .add_at_time(test_id("barley_sheaf"), 2, current_time, &config);

        let result = resolve_public_storage_hunger_food_source(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            1,
        );

        assert_eq!(result, Some((nearer_barley, test_id("barley_sheaf"))));
    }

    #[test]
    fn resolve_public_storage_hunger_food_source_skips_reserved_better_food_in_other_store() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let reservation_owner = world.spawn_empty().id();
        let nearer_barley =
            spawn_public_storage(&mut world, settlement, GridPosition::new(1, 0), 10);
        let farther_preserved =
            spawn_public_storage(&mut world, settlement, GridPosition::new(4, 0), 10);

        let current_time = GameTime::new(1, Season::Autumn, 1, 0);
        let config = GameTimeConfig::default();
        world
            .get_mut::<Inventory>(nearer_barley)
            .unwrap()
            .add_at_time(test_id("barley_sheaf"), 2, current_time, &config);
        world
            .get_mut::<Inventory>(farther_preserved)
            .unwrap()
            .add_stable(test_id("dried_meat"), 1);
        world.spawn((
            ResourceReservation,
            ReservationState::Active,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(reservation_owner),
            ReservesTarget(farther_preserved),
            Reservation {
                resource: test_id("dried_meat"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::FOOD_SOURCE,
            },
        ));

        let result = resolve_public_storage_hunger_food_source(
            &world,
            settlement,
            Some(GridPosition::new(0, 0)),
            1,
        );

        assert_eq!(result, Some((nearer_barley, test_id("barley_sheaf"))));
    }
}
