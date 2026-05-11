use super::*;
use crate::gameplay::construction::components::RestSpotDefinitions;

fn claim_is_valid(
    life_state: LifeState,
    plan: Option<&CurrentActivityPlan>,
    claim: ClaimedSleepSlot,
    shelters: &Query<
        &ShelterCapacity,
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    rest_spots: &Query<&RestSpotDefinitions, Without<construction::ConstructionRuntimeIssues>>,
) -> bool {
    life_state == LifeState::Alive
        && shelters.contains(claim.shelter())
        && claim.rest_spot_slot().is_none_or(|slot| {
            rest_spots
                .get(claim.shelter())
                .ok()
                .and_then(|spots| spots.get(slot))
                .is_some()
        })
        && plan.is_some_and(|plan| plan.has_required_sleep_slot_claim(Some(&claim)))
}

fn claim_counts(
    agents: &Query<
        (
            Entity,
            &LifeState,
            Option<&CurrentActivityPlan>,
            Option<&ClaimedSleepSlot>,
        ),
        With<LivingAgent>,
    >,
    shelters: &Query<
        &ShelterCapacity,
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    rest_spots: &Query<&RestSpotDefinitions, Without<construction::ConstructionRuntimeIssues>>,
) -> HashMap<Entity, u8> {
    let mut counts = HashMap::<Entity, u8>::new();
    for (_, life_state, plan, claim) in agents.iter() {
        let Some(claim) = claim.copied() else {
            continue;
        };
        if !claim_is_valid(*life_state, plan, claim, shelters, rest_spots) {
            continue;
        }
        let entry = counts.entry(claim.shelter()).or_default();
        *entry = entry.saturating_add(1);
    }
    counts
}

pub fn cleanup_stale_sleep_slot_claims(
    mut commands: Commands,
    agents: Query<
        (
            Entity,
            &LifeState,
            Option<&CurrentActivityPlan>,
            &ClaimedSleepSlot,
        ),
        With<LivingAgent>,
    >,
    shelters: Query<
        &ShelterCapacity,
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    rest_spots: Query<&RestSpotDefinitions, Without<construction::ConstructionRuntimeIssues>>,
) {
    for (agent, life_state, plan, claim) in &agents {
        if claim_is_valid(*life_state, plan, *claim, &shelters, &rest_spots) {
            continue;
        }
        commands.entity(agent).remove::<ClaimedSleepSlot>();
    }
}

pub fn claim_sleep_slots_for_rest_plans(
    mut commands: Commands,
    agents: Query<
        (
            Entity,
            &LifeState,
            Option<&CurrentActivityPlan>,
            Option<&ClaimedSleepSlot>,
        ),
        With<LivingAgent>,
    >,
    assigned_rest_spots: Query<&AssignedRestSpot>,
    households: Query<&BelongsToHousehold>,
    household_residences: Query<&HouseholdResidence>,
    shelters: Query<
        &ShelterCapacity,
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    rest_spots: Query<&RestSpotDefinitions, Without<construction::ConstructionRuntimeIssues>>,
) {
    let mut counts = claim_counts(&agents, &shelters, &rest_spots);
    let mut claimed_rest_spots = HashMap::<Entity, BTreeSet<u8>>::new();
    for (_, life_state, plan, claim) in agents.iter() {
        let Some(claim) = claim.copied() else {
            continue;
        };
        if !claim_is_valid(*life_state, plan, claim, &shelters, &rest_spots) {
            continue;
        }
        if let Some(slot) = claim.rest_spot_slot() {
            claimed_rest_spots
                .entry(claim.shelter())
                .or_default()
                .insert(slot);
        }
    }
    let mut pending = agents
        .iter()
        .filter_map(|(agent, life_state, plan, claim)| {
            if *life_state != LifeState::Alive || claim.is_some() {
                return None;
            }
            let shelter = plan.and_then(CurrentActivityPlan::rest_shelter_target)?;
            let capacity = shelters.get(shelter).ok()?.sleep_slot_capacity();
            let residence = households
                .get(agent)
                .ok()
                .and_then(|belongs_to| household_residences.get(belongs_to.household()).ok())
                .map(|residence| residence.residence());
            Some((
                agent,
                shelter,
                capacity,
                Some(shelter) == residence,
                assigned_rest_spots.get(agent).ok().copied(),
            ))
        })
        .collect::<Vec<_>>();
    pending.sort_by_key(|(agent, shelter, _, _, _)| (shelter.to_bits(), agent.to_bits()));

    for (agent, shelter, capacity, is_residence, assigned_rest_spot) in pending {
        let entry = counts.entry(shelter).or_default();
        if *entry >= capacity {
            continue;
        }
        let claimed_for_shelter = claimed_rest_spots.entry(shelter).or_default();
        let rest_spot_slot = assigned_rest_spot
            .filter(|spot| {
                spot.shelter() == shelter
                    && rest_spots
                        .get(shelter)
                        .ok()
                        .and_then(|spots| spots.get(spot.slot()))
                        .is_some()
                    && !claimed_for_shelter.contains(&spot.slot())
            })
            .map(AssignedRestSpot::slot)
            .or_else(|| {
                is_residence
                    .then(|| {
                        rest_spots.get(shelter).ok().and_then(|spots| {
                            spots
                                .iter()
                                .map(|(slot, _)| slot)
                                .find(|slot| !claimed_for_shelter.contains(slot))
                        })
                    })
                    .flatten()
            });
        commands.entity(agent).insert(rest_spot_slot.map_or_else(
            || ClaimedSleepSlot::new(shelter),
            |slot| ClaimedSleepSlot::new(shelter).with_rest_spot_slot(slot),
        ));
        if let Some(slot) = rest_spot_slot {
            claimed_for_shelter.insert(slot);
        }
        *entry = entry.saturating_add(1);
    }
}

pub fn sync_sleep_slot_claims(
    mut claims: ResMut<ShelterSleepSlotClaims>,
    agents: Query<
        (
            Entity,
            &LifeState,
            Option<&CurrentActivityPlan>,
            Option<&ClaimedSleepSlot>,
        ),
        With<LivingAgent>,
    >,
    shelters: Query<
        &ShelterCapacity,
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    rest_spots: Query<&RestSpotDefinitions, Without<construction::ConstructionRuntimeIssues>>,
) {
    let mut claims_by_shelter = HashMap::<Entity, BTreeSet<Entity>>::new();
    for (agent, life_state, plan, claim) in &agents {
        let Some(claim) = claim.copied() else {
            continue;
        };
        if !claim_is_valid(*life_state, plan, claim, &shelters, &rest_spots) {
            continue;
        }
        claims_by_shelter
            .entry(claim.shelter())
            .or_default()
            .insert(agent);
    }
    claims.replace(claims_by_shelter);
}

pub fn sync_rest_spot_claims(
    mut claims: ResMut<ShelterRestSpotClaims>,
    agents: Query<
        (
            &LifeState,
            Option<&CurrentActivityPlan>,
            Option<&ClaimedSleepSlot>,
        ),
        With<LivingAgent>,
    >,
    shelters: Query<
        &ShelterCapacity,
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    rest_spots: Query<&RestSpotDefinitions, Without<construction::ConstructionRuntimeIssues>>,
) {
    let mut claims_by_shelter = HashMap::<Entity, BTreeSet<u8>>::new();
    for (life_state, plan, claim) in &agents {
        let Some(claim) = claim.copied() else {
            continue;
        };
        if !claim_is_valid(*life_state, plan, claim, &shelters, &rest_spots) {
            continue;
        }
        let Some(slot) = claim.rest_spot_slot() else {
            continue;
        };
        claims_by_shelter
            .entry(claim.shelter())
            .or_default()
            .insert(slot);
    }
    claims.replace(claims_by_shelter);
}
