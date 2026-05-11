use bevy::ecs::system::{ParamSet, SystemParam};

use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservationAdjustment {
    pub resource: ResourceId,
    pub amount: u32,
    pub kind: ReservationKind,
    pub target_access: StorageAccess,
}

// ─────────────────────────────────────────────────────────────────────────────
// Unified settlement storage context — shared by storage summary rebuilds,
// spoilage updates, and future settlement-wide storage traversals.
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct SettlementStorageInventoryRef<'a> {
    pub inventory: &'a Inventory,
    pub access: StorageAccess,
}

pub struct SettlementStorageInventoryMut<'a> {
    pub settlement: Entity,
    pub inventory: Mut<'a, Inventory>,
}

#[derive(SystemParam)]
pub struct SettlementStorageContext<'w, 's> {
    settlement_storage_members:
        Query<'w, 's, (Entity, &'static SettlementStorageMembers), With<Settlement>>,
    settlement_reservation_members:
        Query<'w, 's, &'static SettlementReservationMembers, With<Settlement>>,
    inventories: ParamSet<
        'w,
        's,
        (
            Query<'w, 's, (&'static Inventory, &'static StorageAccess)>,
            Query<'w, 's, (&'static mut Inventory, &'static StorageAccess)>,
        ),
    >,
    reservations: Query<
        'w,
        's,
        (
            &'static ReservesTarget,
            &'static Reservation,
            &'static ReservationState,
        ),
        With<ResourceReservation>,
    >,
    reservation_targets: Query<'w, 's, &'static StorageAccess>,
}

impl<'w, 's> SettlementStorageContext<'w, 's> {
    pub fn for_each_inventory(
        &mut self,
        settlement: Entity,
        mut visitor: impl FnMut(SettlementStorageInventoryRef<'_>),
    ) {
        let Ok((_settlement_entity, members)) = self.settlement_storage_members.get(settlement)
        else {
            return;
        };
        let inventories = self.inventories.p0();

        for storage in members.iter() {
            let Ok((inventory, access)) = inventories.get(storage) else {
                continue;
            };
            visitor(SettlementStorageInventoryRef {
                inventory,
                access: *access,
            });
        }
    }

    pub fn for_each_inventory_mut(
        &mut self,
        settlement: Entity,
        mut visitor: impl FnMut(SettlementStorageInventoryMut<'_>),
    ) {
        let Ok((_settlement_entity, members)) = self.settlement_storage_members.get(settlement)
        else {
            return;
        };
        let mut inventories = self.inventories.p1();

        for storage in members.iter() {
            let Ok((inventory, _access)) = inventories.get_mut(storage) else {
                continue;
            };

            visitor(SettlementStorageInventoryMut {
                settlement,
                inventory,
            });
        }
    }

    pub fn for_each_inventory_mut_all(
        &mut self,
        mut visitor: impl FnMut(SettlementStorageInventoryMut<'_>),
    ) {
        let settlements = self
            .settlement_storage_members
            .iter()
            .map(|(settlement, _members)| settlement)
            .collect::<Vec<_>>();

        for settlement in settlements {
            self.for_each_inventory_mut(settlement, &mut visitor);
        }
    }

    pub fn accumulate_losses_into(
        &mut self,
        spoiled_by_settlement: &mut BTreeMap<
            Entity,
            BTreeMap<SettlementSpoilageLossCategoryId, u32>,
        >,
        category_for_resource: &impl Fn(ResourceId) -> Option<SettlementSpoilageLossCategoryId>,
        mut reducer: impl FnMut(&mut Inventory) -> BTreeMap<ResourceId, u32>,
    ) {
        self.for_each_inventory_mut_all(|mut entry| {
            record_spoilage_losses(
                spoiled_by_settlement,
                category_for_resource,
                entry.settlement,
                reducer(&mut entry.inventory),
            );
        });
    }

    pub fn reservation_adjustments(
        &self,
        settlement: Entity,
    ) -> impl Iterator<Item = ReservationAdjustment> + '_ {
        self.settlement_reservation_members
            .get(settlement)
            .into_iter()
            .flat_map(SettlementReservationMembers::iter)
            .filter_map(move |reservation_entity| {
                let Ok((target, reservation, state)) = self.reservations.get(reservation_entity)
                else {
                    return None;
                };
                if !state.is_active() {
                    return None;
                }
                let Ok(target_access) = self.reservation_targets.get(target.target()) else {
                    return None;
                };

                Some(ReservationAdjustment {
                    resource: reservation.resource,
                    amount: reservation.amount,
                    kind: reservation.kind,
                    target_access: *target_access,
                })
            })
    }
}

fn record_spoilage_losses(
    spoiled_by_settlement: &mut BTreeMap<Entity, BTreeMap<SettlementSpoilageLossCategoryId, u32>>,
    category_for_resource: &impl Fn(ResourceId) -> Option<SettlementSpoilageLossCategoryId>,
    settlement: Entity,
    spoiled_by_resource: BTreeMap<ResourceId, u32>,
) {
    for (resource, spoiled) in spoiled_by_resource {
        if spoiled == 0 {
            continue;
        }

        let Some(category) = category_for_resource(resource) else {
            continue;
        };

        *spoiled_by_settlement
            .entry(settlement)
            .or_default()
            .entry(category)
            .or_default() += spoiled;
    }
}
