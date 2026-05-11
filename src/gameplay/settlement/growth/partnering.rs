use bevy::time::Fixed;

use super::SettlementGrowthRuntimeRequest;
use super::status::SettlementGrowthQueries;
use super::support::{advance_timer_value, fixed_game_delta_for};
use crate::prelude::*;

pub fn start_partner_seeking(
    citizens: Query<
        (
            Entity,
            &CitizenLifeStage,
            &CitizenFamily,
            &BelongsToHousehold,
            &CitizenSex,
            &LifeState,
        ),
        Without<PartnerSeekingTimer>,
    >,
    household_residences: Query<&HouseholdResidence>,
    household_growth_states: Query<&HouseholdGrowthState>,
    mut commands: Commands,
) {
    let candidates = citizens
        .iter()
        .filter_map(
            |(entity, life_stage, family, belongs_to_household, _sex, life_state)| {
                if *life_stage != CitizenLifeStage::Adult
                    || *life_state != LifeState::Alive
                    || family.partner().is_some()
                {
                    return None;
                }

                let household = belongs_to_household.household();
                let has_residence = household_residences.get(household).is_ok();
                let has_no_couple = household_growth_states
                    .get(household)
                    .ok()
                    .is_none_or(|growth_state| growth_state.couple().is_none());

                (has_residence && has_no_couple).then_some(entity)
            },
        )
        .collect::<Vec<_>>();

    for citizen in candidates {
        commands.entity(citizen).insert(PartnerSeekingTimer::new(
            super::super::DEFAULT_PARTNER_SEEKING_DELAY,
        ));
    }
}

pub fn advance_partner_seeking(
    mut timers: Query<&mut PartnerSeekingTimer>,
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
) {
    let delta = fixed_game_delta_for(&fixed_time, &game_time_config);

    for mut timer in &mut timers {
        *timer = advance_timer_value(*timer, delta);
    }
}

pub fn process_partner_formation(
    collector: PartnerFormationCollector,
    mut growth_requests: MessageWriter<SettlementGrowthRuntimeRequest>,
) {
    for action in collector.plan_actions() {
        match action {
            PartnerFormationAction::ClearTimer { citizen } => {
                growth_requests
                    .write(SettlementGrowthRuntimeRequest::ClearPartnerSeekingTimer { citizen });
            }
            PartnerFormationAction::EstablishCouple {
                household,
                first_parent,
                second_parent,
            } => {
                growth_requests.write(SettlementGrowthRuntimeRequest::EstablishHouseholdCouple {
                    household,
                    first_parent,
                    second_parent,
                });
            }
        }
    }
}

#[derive(SystemParam)]
pub struct PartnerFormationCollector<'w, 's> {
    seekers: Query<'w, 's, (Entity, &'static PartnerSeekingTimer)>,
    partners: Query<
        'w,
        's,
        (
            Entity,
            &'static CitizenLifeStage,
            &'static CitizenSex,
            &'static CitizenFamily,
            &'static BelongsToSettlement,
            &'static LifeState,
        ),
        With<Citizen>,
    >,
    citizen_settlements: Query<'w, 's, &'static BelongsToSettlement>,
    citizen_sexes: Query<'w, 's, &'static CitizenSex>,
    citizen_households: Query<'w, 's, &'static BelongsToHousehold>,
    citizen_families: Query<'w, 's, &'static CitizenFamily>,
    household_growth_states: Query<'w, 's, &'static HouseholdGrowthState>,
    household_residences: Query<'w, 's, &'static HouseholdResidence>,
    shelter_capacities: Query<'w, 's, &'static ShelterCapacity>,
    growth: SettlementGrowthQueries<'w, 's>,
}

impl PartnerFormationCollector<'_, '_> {
    fn plan_actions(&self) -> Vec<PartnerFormationAction> {
        let seekers = self.collect_completed_seekers();
        let partners = self.collect_available_partners();
        let household_occupants = self.household_occupants(&seekers);
        let residence_capacities = self.residence_capacities(&seekers);

        plan_partner_formations(
            &seekers,
            &partners,
            &household_occupants,
            &residence_capacities,
        )
    }

    fn collect_completed_seekers(&self) -> Vec<CompletedPartnerSeeker> {
        self.seekers
            .iter()
            .filter(|(_citizen, timer)| timer.is_complete())
            .filter_map(|(citizen, _timer)| {
                let settlement = self.citizen_settlements.get(citizen).ok()?.settlement();
                let sex = *self.citizen_sexes.get(citizen).ok()?;
                let household = self.citizen_households.get(citizen).ok()?.household();
                let partnered = self
                    .citizen_families
                    .get(citizen)
                    .copied()
                    .unwrap_or_default()
                    .partner()
                    .is_some();
                let household_has_couple = self
                    .household_growth_states
                    .get(household)
                    .copied()
                    .unwrap_or_default()
                    .couple()
                    .is_some();
                let residence = self
                    .household_residences
                    .get(household)
                    .ok()
                    .map(|household_residence| household_residence.residence());

                Some(CompletedPartnerSeeker {
                    citizen,
                    settlement,
                    sex,
                    household,
                    partnered,
                    household_has_couple,
                    residence,
                })
            })
            .collect()
    }

    fn collect_available_partners(&self) -> Vec<AvailablePartnerCandidate> {
        self.partners
            .iter()
            .filter_map(
                |(citizen, life_stage, sex, family, belongs_to_settlement, life_state)| {
                    self.citizen_households.get(citizen).ok()?;
                    if *life_stage != CitizenLifeStage::Adult
                        || *life_state != LifeState::Alive
                        || family.partner().is_some()
                    {
                        return None;
                    }

                    Some(AvailablePartnerCandidate {
                        citizen,
                        settlement: belongs_to_settlement.settlement(),
                        sex: *sex,
                    })
                },
            )
            .collect()
    }

    fn household_occupants(&self, seekers: &[CompletedPartnerSeeker]) -> HashMap<Entity, u32> {
        let mut occupants = HashMap::new();
        for seeker in seekers {
            occupants
                .entry(seeker.household)
                .or_insert_with(|| self.growth.living_household_member_count(seeker.household));
        }
        occupants
    }

    fn residence_capacities(&self, seekers: &[CompletedPartnerSeeker]) -> HashMap<Entity, u32> {
        let mut capacities = HashMap::new();
        for seeker in seekers {
            let Some(residence) = seeker.residence else {
                continue;
            };
            if capacities.contains_key(&residence) {
                continue;
            }

            let Some(capacity) = self
                .shelter_capacities
                .get(residence)
                .ok()
                .map(|shelter| u32::from(shelter.occupant_capacity))
            else {
                continue;
            };
            capacities.insert(residence, capacity);
        }
        capacities
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompletedPartnerSeeker {
    citizen: Entity,
    settlement: Entity,
    sex: CitizenSex,
    household: Entity,
    partnered: bool,
    household_has_couple: bool,
    residence: Option<Entity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AvailablePartnerCandidate {
    citizen: Entity,
    settlement: Entity,
    sex: CitizenSex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartnerFormationAction {
    ClearTimer {
        citizen: Entity,
    },
    EstablishCouple {
        household: Entity,
        first_parent: Entity,
        second_parent: Entity,
    },
}

fn plan_partner_formations(
    seekers: &[CompletedPartnerSeeker],
    partners: &[AvailablePartnerCandidate],
    household_occupants: &HashMap<Entity, u32>,
    residence_capacities: &HashMap<Entity, u32>,
) -> Vec<PartnerFormationAction> {
    let mut active_partners = partners.to_vec();
    let mut actions = Vec::new();
    let mut newly_partnered = HashSet::new();
    let mut newly_coupled_households = HashSet::new();

    for seeker in seekers {
        if newly_partnered.contains(&seeker.citizen) {
            continue;
        }

        if seeker.partnered
            || seeker.household_has_couple
            || newly_coupled_households.contains(&seeker.household)
        {
            actions.push(PartnerFormationAction::ClearTimer {
                citizen: seeker.citizen,
            });
            continue;
        }

        let Some(residence) = seeker.residence else {
            actions.push(PartnerFormationAction::ClearTimer {
                citizen: seeker.citizen,
            });
            continue;
        };

        let Some(capacity) = residence_capacities.get(&residence).copied() else {
            continue;
        };
        let Some(current_occupants) = household_occupants.get(&seeker.household).copied() else {
            continue;
        };
        if current_occupants >= capacity {
            continue;
        }

        let target_sex = opposite_sex(seeker.sex);
        let Some(partner) = active_partners
            .iter()
            .find(|candidate| {
                candidate.settlement == seeker.settlement
                    && candidate.sex == target_sex
                    && !newly_partnered.contains(&candidate.citizen)
            })
            .copied()
        else {
            continue;
        };

        actions.push(PartnerFormationAction::EstablishCouple {
            household: seeker.household,
            first_parent: seeker.citizen,
            second_parent: partner.citizen,
        });
        newly_partnered.insert(seeker.citizen);
        newly_partnered.insert(partner.citizen);
        newly_coupled_households.insert(seeker.household);
        // Keep the active pool aligned with the old live-query path's deterministic pair ordering.
        swap_remove_partner_candidate(&mut active_partners, partner.citizen);
    }

    actions
}

fn swap_remove_partner_candidate(partners: &mut Vec<AvailablePartnerCandidate>, citizen: Entity) {
    let Some(index) = partners
        .iter()
        .position(|candidate| candidate.citizen == citizen)
    else {
        return;
    };
    partners.swap_remove(index);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(index: u32) -> Entity {
        Entity::from_raw_u32(index).expect("small test indices should form valid entities")
    }

    #[test]
    fn plan_partner_formations_clears_a_second_same_household_seeker() {
        let settlement = entity(1);
        let household = entity(10);
        let residence = entity(20);
        let first_seeker = entity(100);
        let second_seeker = entity(101);
        let partner = entity(102);

        let seekers = vec![
            CompletedPartnerSeeker {
                citizen: first_seeker,
                settlement,
                sex: CitizenSex::Male,
                household,
                partnered: false,
                household_has_couple: false,
                residence: Some(residence),
            },
            CompletedPartnerSeeker {
                citizen: second_seeker,
                settlement,
                sex: CitizenSex::Female,
                household,
                partnered: false,
                household_has_couple: false,
                residence: Some(residence),
            },
        ];
        let partners = vec![
            AvailablePartnerCandidate {
                citizen: first_seeker,
                settlement,
                sex: CitizenSex::Male,
            },
            AvailablePartnerCandidate {
                citizen: partner,
                settlement,
                sex: CitizenSex::Female,
            },
            AvailablePartnerCandidate {
                citizen: second_seeker,
                settlement,
                sex: CitizenSex::Female,
            },
        ];
        let household_occupants = HashMap::from([(household, 2)]);
        let residence_capacities = HashMap::from([(residence, 4)]);

        assert_eq!(
            plan_partner_formations(
                &seekers,
                &partners,
                &household_occupants,
                &residence_capacities,
            ),
            vec![
                PartnerFormationAction::EstablishCouple {
                    household,
                    first_parent: first_seeker,
                    second_parent: partner,
                },
                PartnerFormationAction::ClearTimer {
                    citizen: second_seeker,
                },
            ]
        );
    }

    #[test]
    fn plan_partner_formations_skips_a_seeker_consumed_as_another_seekers_partner() {
        let settlement = entity(2);
        let first_household = entity(11);
        let second_household = entity(12);
        let first_residence = entity(21);
        let second_residence = entity(22);
        let first_seeker = entity(110);
        let second_seeker = entity(111);

        let seekers = vec![
            CompletedPartnerSeeker {
                citizen: first_seeker,
                settlement,
                sex: CitizenSex::Male,
                household: first_household,
                partnered: false,
                household_has_couple: false,
                residence: Some(first_residence),
            },
            CompletedPartnerSeeker {
                citizen: second_seeker,
                settlement,
                sex: CitizenSex::Female,
                household: second_household,
                partnered: false,
                household_has_couple: false,
                residence: Some(second_residence),
            },
        ];
        let partners = vec![
            AvailablePartnerCandidate {
                citizen: first_seeker,
                settlement,
                sex: CitizenSex::Male,
            },
            AvailablePartnerCandidate {
                citizen: second_seeker,
                settlement,
                sex: CitizenSex::Female,
            },
        ];
        let household_occupants = HashMap::from([(first_household, 1), (second_household, 1)]);
        let residence_capacities = HashMap::from([(first_residence, 4), (second_residence, 4)]);

        assert_eq!(
            plan_partner_formations(
                &seekers,
                &partners,
                &household_occupants,
                &residence_capacities,
            ),
            vec![PartnerFormationAction::EstablishCouple {
                household: first_household,
                first_parent: first_seeker,
                second_parent: second_seeker,
            }]
        );
    }

    #[test]
    fn plan_partner_formations_leaves_capacity_blocked_seekers_waiting() {
        let settlement = entity(3);
        let household = entity(13);
        let residence = entity(23);
        let seeker = entity(120);
        let partner = entity(121);

        let seekers = vec![CompletedPartnerSeeker {
            citizen: seeker,
            settlement,
            sex: CitizenSex::Male,
            household,
            partnered: false,
            household_has_couple: false,
            residence: Some(residence),
        }];
        let partners = vec![AvailablePartnerCandidate {
            citizen: partner,
            settlement,
            sex: CitizenSex::Female,
        }];
        let household_occupants = HashMap::from([(household, 1)]);
        let residence_capacities = HashMap::from([(residence, 1)]);

        assert!(
            plan_partner_formations(
                &seekers,
                &partners,
                &household_occupants,
                &residence_capacities,
            )
            .is_empty()
        );
    }
}

const fn opposite_sex(sex: CitizenSex) -> CitizenSex {
    match sex {
        CitizenSex::Male => CitizenSex::Female,
        CitizenSex::Female => CitizenSex::Male,
    }
}
