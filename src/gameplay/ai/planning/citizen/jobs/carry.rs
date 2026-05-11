use super::*;
use crate::gameplay::ai::planning::builders::ActivitySequenceBuilder;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarryPickup {
    Inventory(Entity),
    WorkstationOutput(Entity),
    AlreadyCarrying,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeliveryStep {
    PublicStorage {
        destination: Entity,
    },
    Construction {
        site: Entity,
    },
    WorkstationInput {
        workstation: Entity,
        input_target: Entity,
    },
    Primitive {
        destination: Entity,
        deposit: ActivityPrimitive,
    },
}

impl DeliveryStep {
    pub fn public_storage(destination: Entity) -> Self {
        Self::PublicStorage { destination }
    }

    pub fn construction(site: Entity) -> Self {
        Self::Construction { site }
    }

    pub fn workstation_input(workstation: Entity) -> Self {
        Self::WorkstationInput {
            workstation,
            input_target: workstation,
        }
    }

    pub fn workbench_input(workstation: Entity, input_target: Entity) -> Self {
        Self::WorkstationInput {
            workstation,
            input_target,
        }
    }

    pub fn from_delivery_target(delivery_target: &ResolvedDeliveryTarget) -> Self {
        Self::Primitive {
            destination: delivery_target.entity,
            deposit: delivery_target.deposit_primitive(),
        }
    }

    fn destination(&self) -> Entity {
        match self {
            Self::PublicStorage { destination } | Self::Primitive { destination, .. } => {
                *destination
            }
            Self::Construction { site } => *site,
            Self::WorkstationInput { input_target, .. } => *input_target,
        }
    }

    fn append_to(&self, seq: &mut ActivitySequenceBuilder, resource_amount: JobResourceAmount) {
        match self {
            Self::PublicStorage { destination } => {
                seq.move_to(*destination).deposit_to_public_storage(
                    *destination,
                    resource_amount.resource,
                    resource_amount.amount,
                );
            }
            Self::Construction { site } => {
                seq.move_to(*site).deposit_to_construction(
                    *site,
                    resource_amount.resource,
                    resource_amount.amount,
                );
            }
            Self::WorkstationInput {
                workstation,
                input_target,
            } => {
                seq.move_to(*workstation).deposit_to_workstation_input(
                    *workstation,
                    *input_target,
                    resource_amount.resource,
                    resource_amount.amount,
                );
            }
            Self::Primitive {
                destination,
                deposit,
            } => {
                seq.move_to(*destination).deposit(deposit.clone());
            }
        }
    }
}

pub fn append_delivery(
    seq: &mut ActivitySequenceBuilder,
    delivery: &DeliveryStep,
    resource_amount: JobResourceAmount,
) {
    delivery.append_to(seq, resource_amount);
}

pub fn append_delivery_from_current(
    seq: &mut ActivitySequenceBuilder,
    delivery: &DeliveryStep,
    resource_amount: JobResourceAmount,
    current_location: Option<Entity>,
) -> Entity {
    let destination = delivery.destination();
    if current_location == Some(destination) {
        match delivery {
            DeliveryStep::PublicStorage { destination } => {
                seq.deposit_to_public_storage(
                    *destination,
                    resource_amount.resource,
                    resource_amount.amount,
                );
            }
            DeliveryStep::Construction { site } => {
                seq.deposit_to_construction(
                    *site,
                    resource_amount.resource,
                    resource_amount.amount,
                );
            }
            DeliveryStep::WorkstationInput {
                workstation,
                input_target,
            } => {
                seq.deposit_to_workstation_input(
                    *workstation,
                    *input_target,
                    resource_amount.resource,
                    resource_amount.amount,
                );
            }
            DeliveryStep::Primitive { deposit, .. } => {
                seq.deposit(deposit.clone());
            }
        }
    } else {
        append_delivery(seq, delivery, resource_amount);
    }
    destination
}

pub fn append_carry_delivery(
    seq: &mut ActivitySequenceBuilder,
    pickup: CarryPickup,
    delivery: &DeliveryStep,
    resource_amount: JobResourceAmount,
) {
    match pickup {
        CarryPickup::Inventory(source) => {
            seq.move_to(source).pickup_inventory(
                source,
                resource_amount.resource,
                resource_amount.amount,
            );
        }
        CarryPickup::WorkstationOutput(workstation) => {
            seq.move_to(workstation).pickup_workstation_output(
                workstation,
                resource_amount.resource,
                resource_amount.amount,
            );
        }
        CarryPickup::AlreadyCarrying => {}
    }
    delivery.append_to(seq, resource_amount);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    fn resource_amount() -> JobResourceAmount {
        JobResourceAmount {
            resource: test_id("sticks"),
            amount: 2,
        }
    }

    #[test]
    fn append_carry_delivery_adds_inventory_pickup_then_public_storage_dropoff() {
        let source = Entity::from_raw_u32(1).unwrap();
        let destination = Entity::from_raw_u32(2).unwrap();
        let resource_amount = resource_amount();
        let mut seq = ActivitySequenceBuilder::new();

        append_carry_delivery(
            &mut seq,
            CarryPickup::Inventory(source),
            &DeliveryStep::public_storage(destination),
            resource_amount,
        );

        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(source)),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source,
                    resource: resource_amount.resource,
                    amount: resource_amount.amount,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(destination)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination,
                    resource: resource_amount.resource,
                    amount: resource_amount.amount,
                }),
            ]
        );
    }

    #[test]
    fn append_carry_delivery_skips_pickup_when_worker_already_carries_resource() {
        let destination = Entity::from_raw_u32(2).unwrap();
        let resource_amount = resource_amount();
        let mut seq = ActivitySequenceBuilder::new();

        append_carry_delivery(
            &mut seq,
            CarryPickup::AlreadyCarrying,
            &DeliveryStep::public_storage(destination),
            resource_amount,
        );

        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(destination)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination,
                    resource: resource_amount.resource,
                    amount: resource_amount.amount,
                }),
            ]
        );
    }

    #[test]
    fn append_carry_delivery_uses_workstation_output_pickup() {
        let workstation = Entity::from_raw_u32(1).unwrap();
        let site = Entity::from_raw_u32(2).unwrap();
        let resource_amount = resource_amount();
        let mut seq = ActivitySequenceBuilder::new();

        append_carry_delivery(
            &mut seq,
            CarryPickup::WorkstationOutput(workstation),
            &DeliveryStep::construction(site),
            resource_amount,
        );

        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(workstation)),
                ActivityPrimitive::instant(PickUpFromWorkstationOutput {
                    workstation,
                    resource: resource_amount.resource,
                    amount: resource_amount.amount,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(site)),
                ActivityPrimitive::instant(DepositToConstruction {
                    site,
                    resource: resource_amount.resource,
                    amount: resource_amount.amount,
                }),
            ]
        );
    }

    #[test]
    fn append_delivery_from_current_skips_redundant_move() {
        let destination = Entity::from_raw_u32(2).unwrap();
        let resource_amount = resource_amount();
        let mut seq = ActivitySequenceBuilder::new();
        seq.move_to(destination);

        let current_location = append_delivery_from_current(
            &mut seq,
            &DeliveryStep::public_storage(destination),
            resource_amount,
            Some(destination),
        );

        assert_eq!(current_location, destination);
        assert_eq!(
            seq.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(destination)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination,
                    resource: resource_amount.resource,
                    amount: resource_amount.amount,
                }),
            ]
        );
    }
}
