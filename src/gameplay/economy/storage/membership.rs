use crate::gameplay::settlement::impl_entity_collection;
use crate::prelude::*;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = SettlementStorageMembers)]
pub struct StorageMemberOfSettlement(pub Entity);

impl StorageMemberOfSettlement {
    pub const fn settlement(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = StorageMemberOfSettlement)]
pub struct SettlementStorageMembers(Vec<Entity>);

impl_entity_collection!(SettlementStorageMembers, 0);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = SettlementReservationMembers)]
pub struct ReservationMemberOfSettlement(pub Entity);

impl ReservationMemberOfSettlement {
    pub const fn settlement(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = ReservationMemberOfSettlement)]
pub struct SettlementReservationMembers(Vec<Entity>);

impl_entity_collection!(SettlementReservationMembers, 0);
