use crate::gameplay::settlement::{
    BuildingBundle, CitizenBundle, ConstructionSiteBundle, SettlementBundle, SettlementId,
    SettlementJobBundle, StarterStashBundle,
};
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

pub struct OwnershipGraphBuilder<'w> {
    world: &'w mut World,
    settlement: Entity,
}

impl<'w> OwnershipGraphBuilder<'w> {
    pub fn new(world: &'w mut World, settlement_id: SettlementId, name: &str) -> Self {
        let settlement = world.spawn(SettlementBundle::new(settlement_id, name)).id();

        Self { world, settlement }
    }

    pub const fn settlement(&self) -> Entity {
        self.settlement
    }

    pub fn citizen(&mut self, name: &str) -> Entity {
        self.world
            .spawn(CitizenBundle::new(name, self.settlement))
            .id()
    }

    pub fn household(&mut self) -> Entity {
        self.world
            .spawn(crate::gameplay::settlement::HouseholdBundle::new(
                self.settlement,
            ))
            .id()
    }

    pub fn job(&mut self, name: &str) -> Entity {
        self.world
            .spawn(SettlementJobBundle::new(name, self.settlement))
            .id()
    }

    pub fn building(&mut self) -> Entity {
        let entity = self.world.spawn_empty().id();
        let index = i32::try_from(entity.index().index()).unwrap_or(i32::MAX);
        self.world.entity_mut(entity).insert((
            BuildingBundle::new(self.settlement, "hut"),
            GridPosition::new(index, 0),
        ));
        entity
    }

    pub fn site(&mut self) -> Entity {
        let entity = self.world.spawn_empty().id();
        let index = i32::try_from(entity.index().index()).unwrap_or(i32::MAX);
        self.world.entity_mut(entity).insert((
            ConstructionSiteBundle::new(self.settlement),
            GridPosition::new(index, 1),
        ));
        entity
    }

    pub fn stash(&mut self) -> Entity {
        self.world
            .spawn(StarterStashBundle::new(self.settlement))
            .id()
    }
}
