use super::*;
use crate::gameplay::ai::need_ids;
use crate::gameplay::ai::planning::builders::{ActivitySequenceBuilder, PlannedReservations};
use crate::gameplay::ai::queries::{resolve_best_hunger_food_source, storage_distance};
use crate::gameplay::catalog::LocalOutputMealPolicy;

pub fn register_citizen_need_behaviors(app: &mut App) {
    static HUNGER: HungerPlanner = HungerPlanner;
    static THIRST: ThirstPlanner = ThirstPlanner;
    static REST: RestPlanner = RestPlanner;

    app.register_citizen_need_behavior(need_ids::HUNGER, NeedBehaviorSpec { planner: &HUNGER });
    app.register_citizen_need_behavior(need_ids::THIRST, NeedBehaviorSpec { planner: &THIRST });
    app.register_citizen_need_behavior(need_ids::REST, NeedBehaviorSpec { planner: &REST });
}

fn resolve_carried_hunger_food_resource(
    planning: &PlanningParams,
    citizen: Entity,
) -> Option<ResourceId> {
    let inventory = planning.inventory.inventory(citizen)?;
    let Ok((
        needs_public_storage_hauling,
        suppress_public_storage_haul_jobs,
        carry_recovery_target,
    )) = planning.carried_food_protection.get(citizen)
    else {
        return None;
    };
    if needs_public_storage_hauling
        || suppress_public_storage_haul_jobs
        || carry_recovery_target.is_some()
    {
        return None;
    }
    inventory
        .iter()
        .map(|(resource, _)| resource)
        .filter(|resource| {
            planning
                .inventory
                .taxonomy_queries
                .is_consumable_food(&planning.resource_catalog, *resource)
        })
        .min_by_key(|resource| {
            economy::hunger_food_preference_key_from_policy(
                planning.economy_policy.as_deref(),
                &planning.resource_catalog,
                inventory,
                *resource,
            )
        })
}

fn local_output_meals_allowed(
    planning: &PlanningParams,
    citizen: Entity,
    public_ready_meals_available: bool,
) -> bool {
    match planning
        .economy_policy
        .as_deref()
        .map(EconomyPolicy::local_output_meal_policy)
        .unwrap_or_default()
    {
        LocalOutputMealPolicy::Disabled => false,
        LocalOutputMealPolicy::CriticalHungerOnly => planning
            .worker_need_states
            .get(citizen)
            .ok()
            .is_some_and(|(_, needs)| {
                let hunger = needs.get(need_ids::HUNGER);
                hunger.current >= hunger.critical_threshold
            }),
        LocalOutputMealPolicy::NoFetchableReadyMeals => !public_ready_meals_available,
    }
}

#[derive(Debug)]
pub struct HungerPlanner;
impl ActivityPlanner for HungerPlanner {
    fn plan(
        &self,
        planning: &PlanningParams,
        citizen: Entity,
        intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason> {
        let CurrentIntention::SatisfyNeed(need_ids::HUNGER) = intention.current() else {
            return Err(ActivityFailureReason::InvalidJob);
        };
        let settlement = planning
            .jobs
            .settlement(citizen)
            .ok_or(ActivityFailureReason::InvalidJob)?;
        let worker_position = planning.spatial.grid_position(citizen);

        if let Some(food_resource) = resolve_carried_hunger_food_resource(planning, citizen) {
            let consumption = planning
                .resource_catalog
                .consumption_profile(food_resource)
                .ok_or(ActivityFailureReason::MissingResource)?;
            let mut seq = ActivitySequenceBuilder::new();
            if !consumption.duration.is_zero() {
                seq.consume_carried_work(food_resource, 1, consumption.duration);
            }
            seq.consume_carried(
                food_resource,
                1,
                need_ids::HUNGER,
                consumption.hunger_relief,
            );
            return Ok(seq.build(ActivityPlanOwner::Need(need_ids::HUNGER)));
        }

        let public_storage_food_sources = planning.inventory.public_storage_hunger_food_sources(
            &planning.reservations,
            settlement,
            1,
        );
        let public_ready_meals_available = !public_storage_food_sources.is_empty();
        let food_result = resolve_best_hunger_food_source(
            public_storage_food_sources.into_iter().chain(
                local_output_meals_allowed(planning, citizen, public_ready_meals_available)
                    .then(|| {
                        planning
                            .edible_workstation_output_hunger_sources(settlement)
                            .into_iter()
                            .filter(|candidate| candidate.amount >= 1)
                            .collect::<Vec<_>>()
                    })
                    .into_iter()
                    .flatten(),
            ),
            worker_position,
            &planning.resource_catalog,
            planning.economy_policy.as_deref(),
            |candidate| match candidate.kind {
                crate::gameplay::ai::queries::HungerFoodSourceKind::PublicStorage => {
                    planning.inventory.inventory(candidate.source)
                }
                crate::gameplay::ai::queries::HungerFoodSourceKind::WorkstationOutput => planning
                    .construction
                    .workstation_semantics
                    .output_inventory(candidate.source),
            },
            |entity| planning.spatial.grid_position(entity),
        );
        let Some(food_source) = food_result else {
            return Err(ActivityFailureReason::MissingResource);
        };
        let consumption = planning
            .resource_catalog
            .consumption_profile(food_source.resource)
            .ok_or(ActivityFailureReason::MissingResource)?;

        let mut reservations_batch = PlannedReservations::new();
        for request in food_source.reservation_requests.iter().copied() {
            reservations_batch.add_source(request);
        }
        let reserved = reservations_batch.build(
            ActivityFailureReason::MissingResource,
            ActivityFailureReason::MissingResource,
        );

        let mut seq = ActivitySequenceBuilder::new();
        seq.move_to(food_source.source)
            .pickup_hunger_food_source(&food_source);
        if !consumption.duration.is_zero() {
            seq.consume_carried_work(
                food_source.resource,
                food_source.amount,
                consumption.duration,
            );
        }
        seq.consume_carried(
            food_source.resource,
            food_source.amount,
            need_ids::HUNGER,
            consumption.hunger_relief,
        );

        Ok(seq.build_with_reservations(ActivityPlanOwner::Need(need_ids::HUNGER), reserved))
    }
}

#[derive(Debug)]
pub struct ThirstPlanner;
impl ActivityPlanner for ThirstPlanner {
    fn plan(
        &self,
        _planning: &PlanningParams,
        _citizen: Entity,
        _intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason> {
        Err(ActivityFailureReason::InvalidJob)
    }
}

#[derive(Debug)]
pub struct RestPlanner;
impl ActivityPlanner for RestPlanner {
    fn plan(
        &self,
        planning: &PlanningParams,
        citizen: Entity,
        intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason> {
        let CurrentIntention::SatisfyNeed(need_ids::REST) = intention.current() else {
            return Err(ActivityFailureReason::InvalidJob);
        };
        let settlement = planning
            .jobs
            .settlement(citizen)
            .ok_or(ActivityFailureReason::InvalidJob)?;
        let (identity, needs) = planning
            .worker_need_states
            .get(citizen)
            .map_err(|_| ActivityFailureReason::InvalidJob)?;
        let rest_profile = planning
            .need_profiles
            .as_deref()
            .ok_or(ActivityFailureReason::InvalidJob)?
            .get(identity.need_profile())
            .get(need_ids::REST)
            .ok_or(ActivityFailureReason::InvalidJob)?;
        let worker_position = planning.spatial.grid_position(citizen);
        let rest_state = *needs.get(need_ids::REST);
        let rest_policy = planning.need_catalog.rest_recovery_policy();
        let minimum_step = GameTimeDuration::from_fixed_steps(1, &planning.game_time_config());

        let owner = ActivityPlanOwner::Need(need_ids::REST);
        let residence = planning
            .jobs
            .households
            .get(citizen)
            .ok()
            .map(|belongs_to| belongs_to.household())
            .and_then(|household| planning.jobs.household_residences.get(household).ok())
            .map(|residence| residence.residence())
            .filter(|&residence| planning.jobs.settlement(residence) == Some(settlement));
        let has_available_sleep_slot = |shelter| {
            planning
                .construction
                .available_claimable_sleep_slots(shelter)
                .is_some_and(|slots| slots > 0)
        };
        let shelter = residence
            .filter(|&residence| has_available_sleep_slot(residence))
            .or_else(|| {
                planning
                    .construction
                    .shelters
                    .iter()
                    .filter(|(_, belongs_to, _, _)| belongs_to.settlement() == settlement)
                    .filter(|(entity, _, _, _)| Some(*entity) != residence)
                    .filter(|(entity, _, _, _)| has_available_sleep_slot(*entity))
                    .map(|(entity, _, position, _)| {
                        (
                            storage_distance(worker_position, position.copied(), entity),
                            entity,
                        )
                    })
                    .min()
                    .map(|(_, entity)| entity)
            });

        let rest_work = |context| RestWork {
            need: need_ids::REST,
            target_exhaustion: rest_policy.target_exhaustion,
            recovery_per_hour: rest_policy
                .effective_recovery_per_game_hour(rest_profile.gain_per_hour, context),
            duration: rest_policy.conservative_max_duration_for_state(
                rest_state,
                rest_profile,
                context,
                minimum_step,
            ),
        };

        if let Some(shelter) = shelter {
            let is_residence = Some(shelter) == residence;
            let rest_quality = planning
                .assigned_rest_spot(citizen)
                .filter(|spot| {
                    spot.shelter() == shelter
                        && planning
                            .construction
                            .shelter_rest_spot_quality(shelter, spot.slot())
                            .is_some()
                        && !planning
                            .construction
                            .is_rest_spot_claimed(shelter, spot.slot())
                })
                .and_then(|spot| {
                    planning
                        .construction
                        .shelter_rest_spot_quality(shelter, spot.slot())
                })
                .or_else(|| {
                    is_residence
                        .then(|| {
                            planning
                                .construction
                                .available_rest_spot_slots(shelter)
                                .and_then(|slots| slots.into_iter().next())
                                .and_then(|slot| {
                                    planning
                                        .construction
                                        .shelter_rest_spot_quality(shelter, slot)
                                })
                        })
                        .flatten()
                })
                .or_else(|| {
                    planning
                        .construction
                        .shelter_rest_quality(shelter)
                        .map(|quality| quality.multiplier)
                });
            let occupied_sleep_slots = planning
                .construction
                .claimed_sleep_slots(shelter)
                .unwrap_or_default()
                .saturating_add(1);
            let context = RestRecoveryContext::Shelter {
                quality: rest_quality,
                residence: is_residence,
                crowding_multiplier: rest_policy.shelter_crowding_multiplier(occupied_sleep_slots),
            };
            let rest_work = rest_work(context);
            let mut seq = ActivitySequenceBuilder::new();
            seq.move_to(shelter);
            if planning.construction.is_enterable(shelter) {
                seq.enter_building(shelter);
            }
            seq.rest_work(
                rest_work.target_exhaustion,
                rest_work.recovery_per_hour,
                rest_work.duration,
            );
            if planning.construction.is_enterable(shelter) {
                seq.exit_building(shelter);
            }
            Ok(seq.build(owner))
        } else {
            let rest_work = rest_work(RestRecoveryContext::InPlace);
            let mut seq = ActivitySequenceBuilder::new();
            seq.rest_work(
                rest_work.target_exhaustion,
                rest_work.recovery_per_hour,
                rest_work.duration,
            );
            Ok(seq.build(owner))
        }
    }
}
