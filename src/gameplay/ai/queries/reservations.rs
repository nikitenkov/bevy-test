use super::super::*;

#[derive(SystemParam)]
pub struct ReservationQueries<'w, 's> {
    pub targeted_by: Query<'w, 's, &'static economy::TargetedByReservations>,
    pub reservations: Query<
        'w,
        's,
        (
            &'static economy::Reservation,
            &'static economy::ReservationState,
        ),
        With<economy::ResourceReservation>,
    >,
}

impl<'w, 's> ReservationQueries<'w, 's> {
    pub fn reserved_amount(
        &self,
        target: Entity,
        resource: Option<settlement::ResourceId>,
        kind: economy::ReservationKind,
        purposes: &[economy::ReservationPurposeId],
    ) -> u32 {
        self.targeted_by
            .get(target)
            .map_or_else(|_| Vec::new(), |tracked| tracked.iter().collect::<Vec<_>>())
            .into_iter()
            .filter_map(|reservation| {
                let Ok((reservation, state)) = self.reservations.get(reservation) else {
                    return None;
                };
                if !state.is_active() {
                    return None;
                }

                if resource.is_none_or(|resource| reservation.resource == resource)
                    && reservation.kind == kind
                    && purposes.contains(&reservation.purpose)
                {
                    Some(reservation.amount)
                } else {
                    None
                }
            })
            .sum()
    }
}

pub fn reserved_as_hunt_target(
    targeted_by: Option<&economy::TargetedByReservations>,
    reservations: &Query<
        (&economy::Reservation, &economy::ReservationState),
        With<economy::ResourceReservation>,
    >,
) -> bool {
    targeted_by.is_some_and(|targeted_by| {
        targeted_by.iter().any(|reservation| {
            reservations
                .get(reservation)
                .is_ok_and(|(reservation, state)| {
                    state.is_active() && reservation.purpose == reservation_purposes::HUNT_TARGET
                })
        })
    })
}
