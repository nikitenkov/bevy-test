use super::super::*;
use super::reservations::ReservationQueries;
use super::spatial::storage_distance;
use crate::gameplay::catalog::EconomyPolicy;
use crate::gameplay::construction::components::PublicStorageCapacity;

pub fn find_nearest_storage<T>(
    candidates: impl Iterator<Item = (Entity, Option<world::GridPosition>)>,
    anchor: Option<world::GridPosition>,
    mut filter_map: impl FnMut(Entity) -> Option<T>,
) -> Option<(Entity, T)> {
    candidates
        .filter_map(|(entity, position)| {
            filter_map(entity).map(|val| (storage_distance(anchor, position, entity), entity, val))
        })
        .min_by_key(|(dist, entity, _)| (*dist, *entity))
        .map(|(_, entity, val)| (entity, val))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedPublicStorageSource {
    pub entity: Entity,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HungerFoodSourceKind {
    PublicStorage,
    WorkstationOutput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedHungerFoodSource {
    pub source: Entity,
    pub kind: HungerFoodSourceKind,
    pub resource: settlement::ResourceId,
    pub amount: u32,
    pub reservation_requests: Vec<ReservationRequest>,
}

impl ResolvedHungerFoodSource {
    pub fn public_storage(source: Entity, resource: settlement::ResourceId, amount: u32) -> Self {
        Self {
            source,
            kind: HungerFoodSourceKind::PublicStorage,
            resource,
            amount,
            reservation_requests: vec![ReservationRequest {
                target: source,
                resource,
                amount,
                kind: economy::ReservationKind::Source,
                purpose: reservation_purposes::FOOD_SOURCE,
            }],
        }
    }

    pub fn workstation_output(
        source: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> Self {
        Self {
            source,
            kind: HungerFoodSourceKind::WorkstationOutput,
            resource,
            amount,
            reservation_requests: vec![ReservationRequest {
                target: source,
                resource,
                amount,
                kind: economy::ReservationKind::Source,
                purpose: reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
            }],
        }
    }
}

pub fn resolve_best_hunger_food_source<'a>(
    candidates: impl IntoIterator<Item = ResolvedHungerFoodSource>,
    anchor: Option<world::GridPosition>,
    resource_catalog: &ResourceCatalog,
    economy_policy: Option<&EconomyPolicy>,
    inventory_for_source: impl Fn(&ResolvedHungerFoodSource) -> Option<&'a economy::Inventory>,
    position_for_source: impl Fn(Entity) -> Option<world::GridPosition>,
) -> Option<ResolvedHungerFoodSource> {
    candidates
        .into_iter()
        .filter_map(|candidate| {
            let inventory = inventory_for_source(&candidate)?;
            let (distance, _) = storage_distance(
                anchor,
                position_for_source(candidate.source),
                candidate.source,
            );
            Some((
                economy::hunger_food_preference_key_from_policy(
                    economy_policy,
                    resource_catalog,
                    inventory,
                    candidate.resource,
                ),
                distance,
                candidate.kind,
                candidate.source,
                candidate.resource,
                candidate,
            ))
        })
        .min_by_key(|(preference, distance, kind, source, resource, _)| {
            (*preference, *distance, *kind, *source, *resource)
        })
        .map(|(_, _, _, _, _, candidate)| candidate)
}

pub(crate) fn resolve_storage_sources_in_route_order(
    mut candidates: Vec<(Entity, Option<world::GridPosition>, u32)>,
    mut anchor: Option<world::GridPosition>,
    mut amount: u32,
) -> Option<Vec<ResolvedPublicStorageSource>> {
    let mut resolved = Vec::new();
    while amount > 0 {
        let (index, &(entity, position, available)) = candidates
            .iter()
            .enumerate()
            .filter(|(_, (_, _, available))| *available > 0)
            .min_by_key(|(_, (entity, position, _))| {
                storage_distance(anchor, *position, *entity)
            })?;
        let taken = available.min(amount);
        resolved.push(ResolvedPublicStorageSource {
            entity,
            amount: taken,
        });
        amount -= taken;
        anchor = position;
        candidates.remove(index);
    }
    Some(resolved)
}

#[derive(SystemParam)]
pub struct InventoryQueries<'w, 's> {
    pub catalog: Res<'w, ResourceCatalog>,
    pub economy_policy: Option<Res<'w, EconomyPolicy>>,
    pub taxonomy_queries: Res<'w, ResourceTaxonomyQueryService>,
    pub inventories: Query<'w, 's, &'static economy::Inventory>,
    pub carry_targets: Query<'w, 's, &'static jobs::CarryRecoveryTarget>,
    pub storages: Query<
        'w,
        's,
        (
            Entity,
            &'static settlement::BelongsToSettlement,
            &'static economy::StorageAccess,
            Option<&'static world::GridPosition>,
            Option<&'static PublicStorageCapacity>,
            Has<economy::DepletableStorage>,
        ),
    >,
}

impl<'w, 's> InventoryQueries<'w, 's> {
    pub fn inventory(&self, entity: Entity) -> Option<&economy::Inventory> {
        self.inventories.get(entity).ok()
    }

    pub fn carry_recovery_target(
        &self,
        entity: Entity,
        resource: settlement::ResourceId,
    ) -> Option<Entity> {
        self.carry_targets
            .get(entity)
            .ok()
            .filter(|target| target.resource == resource)
            .map(|target| target.input_target)
    }

    pub fn available_inventory_amount(
        &self,
        reservations: &ReservationQueries,
        entity: Entity,
        resource: settlement::ResourceId,
        reservation_purposes: &[economy::ReservationPurposeId],
    ) -> Option<u32> {
        let stored_amount = self.inventory(entity)?.amount(resource);
        let reserved = reservations.reserved_amount(
            entity,
            Some(resource),
            economy::ReservationKind::Source,
            reservation_purposes,
        );
        Some(stored_amount.saturating_sub(reserved))
    }

    pub fn available_public_storage_capacity(
        &self,
        reservations: &ReservationQueries,
        entity: Entity,
    ) -> Option<u32> {
        let (_, _, _, _, capacity, _) = self.storages.get(entity).ok()?;
        let capacity = capacity?.0;
        let stored_amount = self.inventory(entity)?.total_amount();
        let reserved = reservations.reserved_amount(
            entity,
            None,
            economy::ReservationKind::Destination,
            &[reservation_purposes::PUBLIC_STORAGE_CAPACITY],
        );
        Some(capacity.saturating_sub(stored_amount.saturating_add(reserved)))
    }

    pub fn resolve_public_storage_destination(
        &self,
        reservations: &ReservationQueries,
        settlement: Entity,
        anchor: Option<world::GridPosition>,
        amount: u32,
    ) -> Option<Entity> {
        let candidates = self.storages.iter().filter_map(
            |(entity, belongs_to, access, position, _, depletable)| {
                (belongs_to.settlement() == settlement
                    && access.is_public_fetchable()
                    && !depletable)
                    .then_some((entity, position.copied()))
            },
        );

        find_nearest_storage(candidates, anchor, |entity| {
            self.available_public_storage_capacity(reservations, entity)
                .is_none_or(|available| available >= amount)
                .then_some(())
        })
        .map(|(entity, _)| entity)
    }

    pub fn resolve_public_storage_source(
        &self,
        reservations: &ReservationQueries,
        settlement: Entity,
        anchor: Option<world::GridPosition>,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> Option<Entity> {
        let candidates =
            self.storages
                .iter()
                .filter_map(|(entity, belongs_to, access, position, _, _)| {
                    (belongs_to.settlement() == settlement && access.is_public_fetchable())
                        .then_some((entity, position.copied()))
                });

        find_nearest_storage(candidates, anchor, |entity| {
            self.available_inventory_amount(
                reservations,
                entity,
                resource,
                &INVENTORY_SOURCE_RESERVATION_PURPOSES,
            )
            .filter(|available| *available >= amount)
        })
        .map(|(entity, _)| entity)
    }

    pub fn resolve_public_storage_sources(
        &self,
        reservations: &ReservationQueries,
        settlement: Entity,
        anchor: Option<world::GridPosition>,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> Option<Vec<ResolvedPublicStorageSource>> {
        let candidates = self
            .storages
            .iter()
            .filter_map(|(entity, belongs_to, access, position, _, _)| {
                (belongs_to.settlement() == settlement && access.is_public_fetchable()).then_some((
                    entity,
                    position.copied(),
                    self.available_inventory_amount(
                        reservations,
                        entity,
                        resource,
                        &INVENTORY_SOURCE_RESERVATION_PURPOSES,
                    )
                    .unwrap_or(0),
                ))
            })
            .collect();

        resolve_storage_sources_in_route_order(candidates, anchor, amount)
    }

    pub fn public_storage_hunger_food_sources(
        &self,
        reservations: &ReservationQueries,
        settlement: Entity,
        amount: u32,
    ) -> Vec<ResolvedHungerFoodSource> {
        let mut candidates = self
            .storages
            .iter()
            .filter_map(|(entity, belongs_to, access, _, _, _)| {
                (belongs_to.settlement() == settlement && access.is_public_fetchable())
                    .then_some(entity)
            })
            .flat_map(|entity| {
                self.inventory(entity)
                    .into_iter()
                    .flat_map(move |inventory| {
                        inventory.iter().filter_map(move |(resource, _)| {
                            self.taxonomy_queries
                                .is_consumable_food(&self.catalog, resource)
                                .then(|| {
                                    self.available_inventory_amount(
                                        reservations,
                                        entity,
                                        resource,
                                        &INVENTORY_SOURCE_RESERVATION_PURPOSES,
                                    )
                                })
                                .flatten()
                                .filter(|available| *available >= amount)
                                .map(|_| {
                                    ResolvedHungerFoodSource::public_storage(
                                        entity, resource, amount,
                                    )
                                })
                        })
                    })
            })
            .collect::<Vec<_>>();
        candidates.sort_by_key(|candidate| (candidate.source.index(), candidate.resource));
        candidates
    }

    pub fn maybe_public_storage_capacity_request(
        &self,
        destination: Entity,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> Option<ReservationRequest> {
        self.storages
            .get(destination)
            .ok()?
            .4
            .map(|_| ReservationRequest {
                target: destination,
                resource,
                amount,
                kind: economy::ReservationKind::Destination,
                purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
            })
    }

    pub fn resolve_public_storage_tool_source(
        &self,
        reservations: &ReservationQueries,
        settlement: Entity,
        anchor: Option<world::GridPosition>,
        resource: settlement::ResourceId,
        amount: u32,
    ) -> Option<Entity> {
        self.resolve_public_storage_source(reservations, settlement, anchor, resource, amount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::test_id;
    use crate::gameplay::world::GridPosition;

    #[test]
    fn resolve_best_hunger_food_source_breaks_equal_candidates_by_source_kind() {
        let mut world = World::new();
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
        let public_source = world
            .spawn({
                let mut inventory = economy::Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            })
            .id();
        let output_source = world
            .spawn({
                let mut inventory = economy::Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            })
            .id();

        let best = resolve_best_hunger_food_source(
            vec![
                ResolvedHungerFoodSource::workstation_output(
                    output_source,
                    test_id("dried_fish"),
                    1,
                ),
                ResolvedHungerFoodSource::public_storage(public_source, test_id("dried_fish"), 1),
            ],
            Some(GridPosition::new(0, 0)),
            world.resource::<ResourceCatalog>(),
            None,
            |candidate| world.get::<economy::Inventory>(candidate.source),
            |_entity| Some(GridPosition::new(2, 0)),
        )
        .expect("one equal dried-fish candidate should still win deterministically");

        assert_eq!(
            best,
            ResolvedHungerFoodSource::public_storage(public_source, test_id("dried_fish"), 1)
        );
    }
}
