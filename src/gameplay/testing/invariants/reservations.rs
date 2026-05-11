use super::*;

pub fn collect_reservation_invariant_violations(world: &mut World, violations: &mut Vec<String>) {
    let reservations = {
        let mut query = world.query_filtered::<(
            Entity,
            &BelongsToSettlement,
            &HeldByReservationOwner,
            &ReservesTarget,
            &Reservation,
            &ReservationState,
        ), With<ResourceReservation>>();
        query
            .iter(world)
            .filter(|(_, _, _, _, _, state)| state.is_active())
            .map(|(entity, belongs_to, owner, target, reservation, _state)| {
                (
                    entity,
                    belongs_to.settlement(),
                    owner.owner(),
                    target.target(),
                    reservation.purpose,
                )
            })
            .collect::<Vec<_>>()
    };

    for (reservation, settlement, owner, target, purpose) in reservations {
        if world.get_entity(owner).is_err() {
            violations.push(format!(
                "resource reservation {} references missing owner {owner:?}",
                describe_entity(world, reservation)
            ));
            continue;
        }

        if world.get_entity(target).is_err() {
            violations.push(format!(
                "resource reservation {} references missing target {target:?}",
                describe_entity(world, reservation)
            ));
            continue;
        }

        if world
            .get::<HeldReservations>(owner)
            .is_none_or(|held| !held.contains(reservation))
        {
            violations.push(format!(
                "resource reservation {} is missing reverse HeldReservations on {}",
                describe_entity(world, reservation),
                describe_entity(world, owner)
            ));
        }

        if world
            .get::<TargetedByReservations>(target)
            .is_none_or(|held| !held.iter().any(|candidate| candidate == reservation))
        {
            violations.push(format!(
                "resource reservation {} is missing reverse TargetedByReservations on {}",
                describe_entity(world, reservation),
                describe_entity(world, target)
            ));
        }

        if let Some(owner_settlement) = world
            .get::<BelongsToSettlement>(owner)
            .map(|belongs_to| belongs_to.settlement())
            && owner_settlement != settlement
        {
            violations.push(format!(
                "resource reservation {} crosses settlement boundary: reservation belongs to {}, owner {} belongs to {}",
                describe_entity(world, reservation),
                describe_entity(world, settlement),
                describe_entity(world, owner),
                describe_entity(world, owner_settlement)
            ));
        }

        if let Some(target_settlement) = world
            .get::<BelongsToSettlement>(target)
            .map(|belongs_to| belongs_to.settlement())
            && target_settlement != settlement
        {
            violations.push(format!(
                "resource reservation {} crosses settlement boundary: reservation belongs to {}, target {} belongs to {}",
                describe_entity(world, reservation),
                describe_entity(world, settlement),
                describe_entity(world, target),
                describe_entity(world, target_settlement)
            ));
        }

        if purpose == reservation_purposes::HUNT_TARGET
            && (world.get::<Wildlife>(target).is_none()
                || world
                    .get::<LifeState>(target)
                    .is_none_or(|life_state| *life_state != LifeState::Alive))
        {
            violations.push(format!(
                "hunt-target reservation {} still points at resolved prey {}",
                describe_entity(world, reservation),
                describe_entity(world, target)
            ));
        }
    }
}
