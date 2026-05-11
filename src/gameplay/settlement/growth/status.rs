use bevy::ecs::system::{SystemParam, SystemState};

use crate::gameplay::catalog::vanilla_ids::reservation_purposes;
use crate::gameplay::construction::components::{Building, ConstructionState};
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationBuffers, WorkstationWorkbenchAssignment,
    WorkstationWorkbenchLifecycle, WorkstationWorkbenchSlot, WorkstationWorkbenchSnapshot,
};
use crate::gameplay::farming::{
    CropCatalog, CultivatedField, FieldCrop, FieldFootprint, FieldLifecycleStage,
};
use crate::gameplay::jobs::{SeedDemandFieldRow, build_protected_seed_amounts};
use crate::gameplay::settlement::{
    FoodAvailabilityProjectionContext, FoodAvailabilityWorkstationSnapshot,
    FoodSecurityProjectionContext, food_availability_projection,
};
use crate::prelude::*;

const DEFAULT_FOOD_MEAL_VALUE: u32 =
    crate::gameplay::economy::catalog::identity::ResourceConsumptionProfile::DEFAULT_MEAL_VALUE
        as u32;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettlementPopulationCounts {
    pub total: u32,
    pub adults: u32,
    pub children: u32,
    pub adult_males: u32,
    pub adult_females: u32,
    pub child_males: u32,
    pub child_females: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopulationGrowthBlocker {
    Housing,
    Food,
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PopulationGrowthStatus {
    #[default]
    NoEligibleCouple,
    Blocked {
        household: Entity,
        blocker: PopulationGrowthBlocker,
    },
    Progressing {
        household: Entity,
        progress: GameTimeDuration,
        required: GameTimeDuration,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HouseholdResidenceUsage {
    pub occupant_count: u32,
    pub occupant_capacity: u32,
    pub household_count: u32,
    pub household_capacity: u32,
}

#[derive(SystemParam)]
pub struct SettlementGrowthQueries<'w, 's> {
    citizens: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static LifeState,
            &'static CitizenLifeStage,
            &'static LivingSex,
        ),
        With<Citizen>,
    >,
    household_members:
        Query<'w, 's, (&'static BelongsToHousehold, &'static LifeState), With<Citizen>>,
    citizen_households: Query<'w, 's, &'static BelongsToHousehold>,
    household_residences: Query<'w, 's, &'static HouseholdResidence>,
    shelter_capacities: Query<'w, 's, &'static ShelterCapacity>,
    resident_households: Query<'w, 's, &'static ResidentHouseholds>,
}

impl SettlementGrowthQueries<'_, '_> {
    pub fn settlement_population_counts(&self, settlement: Entity) -> SettlementPopulationCounts {
        let mut counts = SettlementPopulationCounts::default();
        for (belongs_to, life_state, life_stage, _sex) in &self.citizens {
            if belongs_to.settlement() != settlement || *life_state != LifeState::Alive {
                continue;
            }

            counts.total = counts.total.saturating_add(1);
            match life_stage {
                CitizenLifeStage::Adult => counts.adults = counts.adults.saturating_add(1),
                CitizenLifeStage::Child => counts.children = counts.children.saturating_add(1),
            }
        }

        counts
    }

    pub fn living_household_member_count(&self, household: Entity) -> u32 {
        u32::try_from(
            self.household_members
                .iter()
                .filter(|(belongs_to, life_state)| {
                    belongs_to.household() == household && **life_state == LifeState::Alive
                })
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn citizen_household_residence(&self, citizen: Entity) -> Option<Entity> {
        let household = self.citizen_households.get(citizen).ok()?.household();
        self.household_residences
            .get(household)
            .ok()
            .map(|residence| residence.residence())
    }

    pub fn household_residence_usage(&self, household: Entity) -> Option<HouseholdResidenceUsage> {
        let residence = self.household_residences.get(household).ok()?.residence();
        let capacity = *self.shelter_capacities.get(residence).ok()?;
        let occupant_count = self.living_household_member_count(household);
        let household_count =
            u32::try_from(self.resident_households.get(residence).ok()?.iter().count())
                .unwrap_or(u32::MAX);

        Some(HouseholdResidenceUsage {
            occupant_count,
            occupant_capacity: u32::from(capacity.occupant_capacity),
            household_count,
            household_capacity: u32::from(capacity.household_capacity),
        })
    }
}

pub fn settlement_population_counts_in_world(
    world: &mut World,
    settlement: Entity,
) -> SettlementPopulationCounts {
    let mut state = SystemState::<SettlementGrowthQueries>::new(world);
    let queries = state.get(world);
    queries.settlement_population_counts(settlement)
}

#[derive(SystemParam)]
pub struct HouseholdGrowthEvaluationContext<'w, 's> {
    growth: SettlementGrowthQueries<'w, 's>,
    families: Query<'w, 's, &'static CitizenFamily>,
    settlement_resource_targets: Query<'w, 's, &'static SettlementResourceTargets>,
    inventories: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static Inventory,
            &'static StorageAccess,
        ),
    >,
    unlock_states: Query<'w, 's, &'static SettlementUnlockState>,
    reservation_members: Query<'w, 's, &'static SettlementReservationMembers>,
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
    workstation_buildings: Query<
        'w,
        's,
        (
            Entity,
            &'static BelongsToSettlement,
            &'static WorkstationBufferEntities,
            Option<&'static ConstructionState>,
        ),
        With<Building>,
    >,
    workbench_states: Query<
        'w,
        's,
        (
            Entity,
            &'static ChildOf,
            &'static WorkstationWorkbenchLifecycle,
            Option<&'static WorkstationWorkbenchAssignment>,
            &'static Inventory,
            &'static WorkstationWorkbenchSlot,
        ),
        With<WorkstationWorkbenchSlot>,
    >,
    inventory_lookup: Query<'w, 's, &'static Inventory>,
    fields: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static FieldCrop,
            &'static FieldFootprint,
            &'static FieldLifecycleStage,
        ),
        With<CultivatedField>,
    >,
    buildings: Query<'w, 's, (&'static BelongsToSettlement, &'static Building), With<Building>>,
    game_time: Option<Res<'w, GameTime>>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
    recipe_catalog: Option<Res<'w, RecipeCatalog>>,
    economy_policy: Option<Res<'w, EconomyPolicy>>,
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
}

impl HouseholdGrowthEvaluationContext<'_, '_> {
    pub fn household_growth_eligibility(
        &self,
        settlement: Entity,
        household: Entity,
        couple: Option<HouseholdCouple>,
        catalog: &ResourceCatalog,
    ) -> HouseholdGrowthEligibility {
        let Some(couple) = couple else {
            return HouseholdGrowthEligibility::NoEligibleCouple;
        };

        for parent in couple.parents() {
            let Ok((belongs_to_settlement, life_state, life_stage, _sex)) =
                self.growth.citizens.get(parent)
            else {
                return HouseholdGrowthEligibility::NoEligibleCouple;
            };
            let Ok(belongs_to_household) = self.growth.citizen_households.get(parent) else {
                return HouseholdGrowthEligibility::NoEligibleCouple;
            };

            if belongs_to_settlement.settlement() != settlement
                || belongs_to_household.household() != household
                || *life_state != LifeState::Alive
                || *life_stage != CitizenLifeStage::Adult
            {
                return HouseholdGrowthEligibility::NoEligibleCouple;
            }
        }

        let partner_matches = self
            .families
            .get(couple.first_parent)
            .ok()
            .and_then(|family| family.partner())
            == Some(couple.second_parent)
            && self
                .families
                .get(couple.second_parent)
                .ok()
                .and_then(|family| family.partner())
                == Some(couple.first_parent);
        if !partner_matches {
            return HouseholdGrowthEligibility::NoEligibleCouple;
        }

        let Some(residence) = self
            .growth
            .household_residences
            .get(household)
            .ok()
            .map(|residence| residence.residence())
        else {
            return HouseholdGrowthEligibility::Blocked(PopulationGrowthBlocker::Housing);
        };

        let Some(usage) = self.growth.household_residence_usage(household) else {
            return HouseholdGrowthEligibility::Blocked(PopulationGrowthBlocker::Housing);
        };
        let projected_occupants = usage.occupant_count.saturating_add(1);
        if projected_occupants > usage.occupant_capacity
            || usage.household_count > usage.household_capacity
        {
            return HouseholdGrowthEligibility::Blocked(PopulationGrowthBlocker::Housing);
        }

        let current_population = self.growth.settlement_population_counts(settlement).total;
        let food_targets = self
            .settlement_resource_targets
            .get(settlement)
            .cloned()
            .unwrap_or_default();
        let birth_reserve_days = food_targets.birth_reserve_days();
        let fresh_buffer_days = birth_reserve_days.min(2);
        let preserved_reserve_days = birth_reserve_days.saturating_sub(fresh_buffer_days);
        let birth_food_target = fresh_buffer_days
            .saturating_mul(current_population)
            .saturating_add(preserved_reserve_days.saturating_mul(current_population))
            .saturating_mul(DEFAULT_FOOD_MEAL_VALUE);
        if self.growth_food_meal_value_owned(settlement, current_population, catalog)
            < birth_food_target
        {
            return HouseholdGrowthEligibility::Blocked(PopulationGrowthBlocker::Food);
        }

        HouseholdGrowthEligibility::Eligible { couple, residence }
    }

    fn growth_food_meal_value_owned(
        &self,
        settlement: Entity,
        living_population: u32,
        catalog: &ResourceCatalog,
    ) -> u32 {
        let storage = self.settlement_storage_summary(settlement);
        let game_time = self.game_time.as_deref().copied().unwrap_or_default();
        let protected_dual_use_amounts =
            self.collect_protected_seed_amounts(settlement, game_time.season(), &storage);
        let built_workstations = self.settlement_built_building_kinds(settlement);
        let food_security = FoodSecurityProjectionContext {
            living_population,
            recipe_catalog: self.recipe_catalog.as_deref(),
            economy_policy: self.economy_policy.as_deref(),
            protected_dual_use_amounts: Some(&protected_dual_use_amounts),
            unlock_state: self.unlock_states.get(settlement).ok(),
            construction_catalog: self.construction_catalog.as_deref(),
            built_workstations: Some(built_workstations.as_slice()),
        };
        let workstations = self.food_availability_workstations(settlement);
        let availability = food_availability_projection(
            &storage,
            catalog,
            FoodAvailabilityProjectionContext {
                food_security,
                workstations: workstations.as_slice(),
            },
        );

        // Growth requires food that is already fetchable or practically convertible. Stranded
        // workstation output and pending unload goods do not satisfy the birth reserve until they
        // cross the public-storage boundary.
        availability
            .fetchable_ready_meal_value
            .saturating_add(availability.practical_stable_convertible_meal_value)
    }

    fn settlement_storage_summary(&self, settlement: Entity) -> SettlementStorageSummary {
        let mut summary = SettlementStorageSummary::default();
        for (belongs_to, inventory, access) in &self.inventories {
            if belongs_to.settlement() != settlement {
                continue;
            }
            for (resource, amount) in inventory.iter() {
                let entry = summary.get_or_default_mut(resource);
                entry.total_owned = entry.total_owned.saturating_add(amount);
                let (fetchable, reserved) = access.summary_contribution(amount);
                entry.fetchable_public = entry.fetchable_public.saturating_add(fetchable);
                entry.reserved_or_committed = entry.reserved_or_committed.saturating_add(reserved);
            }
        }

        let Ok(members) = self.reservation_members.get(settlement) else {
            return summary;
        };
        for reservation_entity in members.iter() {
            let Ok((target, reservation, state)) = self.reservations.get(reservation_entity) else {
                continue;
            };
            if !state.is_active() || reservation.kind != ReservationKind::Source {
                continue;
            }
            let Ok(access) = self.reservation_targets.get(target.target()) else {
                continue;
            };
            if !access.is_public_fetchable() {
                continue;
            }
            let Some(entry) = summary.get_mut(reservation.resource) else {
                continue;
            };
            let reserved = entry.fetchable_public.min(reservation.amount);
            if reserved == 0 {
                continue;
            }
            entry.fetchable_public = entry.fetchable_public.saturating_sub(reserved);
            entry.reserved_or_committed = entry.reserved_or_committed.saturating_add(reserved);
        }

        summary
    }

    fn collect_protected_seed_amounts(
        &self,
        settlement: Entity,
        current_season: Season,
        storage: &SettlementStorageSummary,
    ) -> BTreeMap<ResourceId, u32> {
        let seed_reservations = self.collect_settlement_seed_reservations(settlement);
        let Some(crop_catalog) = self.crop_catalog.as_deref() else {
            return seed_reservations;
        };
        let seed_fields = self
            .fields
            .iter()
            .filter_map(|(belongs_to, crop, footprint, stage)| {
                (belongs_to.settlement() == settlement).then_some(SeedDemandFieldRow {
                    crop: crop.0,
                    area: footprint.area(),
                    lifecycle_stage: *stage,
                })
            })
            .collect::<Vec<_>>();
        let public_amounts = storage.fetchable_public_amounts();

        build_protected_seed_amounts(
            seed_fields.as_slice(),
            current_season,
            &public_amounts,
            &seed_reservations,
            crop_catalog,
        )
    }

    fn collect_settlement_seed_reservations(
        &self,
        settlement: Entity,
    ) -> BTreeMap<ResourceId, u32> {
        let Ok(members) = self.reservation_members.get(settlement) else {
            return BTreeMap::new();
        };

        let mut seed_reserved = BTreeMap::new();
        for reservation_entity in members.iter() {
            let Ok((target, reservation, state)) = self.reservations.get(reservation_entity) else {
                continue;
            };
            if !state.is_active()
                || reservation.kind != ReservationKind::Source
                || reservation.purpose != reservation_purposes::SEED_SOURCE
            {
                continue;
            }
            let Ok(access) = self.reservation_targets.get(target.target()) else {
                continue;
            };
            if *access != StorageAccess::Public {
                continue;
            }

            seed_reserved
                .entry(reservation.resource)
                .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
                .or_insert(reservation.amount);
        }

        seed_reserved
    }

    fn settlement_built_building_kinds(&self, settlement: Entity) -> Vec<BuildingContentId> {
        self.buildings
            .iter()
            .filter_map(|(belongs_to, building)| {
                (belongs_to.settlement() == settlement).then_some(building.content_id().clone())
            })
            .collect()
    }

    fn collect_settlement_workstation_output_reservations(
        &self,
        settlement: Entity,
    ) -> HashMap<Entity, BTreeMap<ResourceId, u32>> {
        let Ok(members) = self.reservation_members.get(settlement) else {
            return HashMap::new();
        };

        let mut reserved_output = HashMap::new();
        for reservation_entity in members.iter() {
            let Ok((target, reservation, state)) = self.reservations.get(reservation_entity) else {
                continue;
            };
            if !state.is_active()
                || reservation.kind != ReservationKind::Source
                || reservation.purpose != reservation_purposes::WORKSTATION_OUTPUT_SOURCE
            {
                continue;
            }

            reserved_output
                .entry(target.target())
                .or_insert_with(BTreeMap::new)
                .entry(reservation.resource)
                .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
                .or_insert(reservation.amount);
        }

        reserved_output
    }

    fn food_availability_workstations(
        &self,
        settlement: Entity,
    ) -> Vec<FoodAvailabilityWorkstationSnapshot> {
        let reserved_output = self.collect_settlement_workstation_output_reservations(settlement);

        self.workstation_buildings
            .iter()
            .filter_map(|(entity, belongs_to, buffers, construction_state)| {
                if belongs_to.settlement() != settlement
                    || construction_state
                        .is_some_and(|state| *state != ConstructionState::Completed)
                {
                    return None;
                }

                let input = self.inventory_lookup.get(buffers.input()).ok()?.clone();
                let output = self.inventory_lookup.get(buffers.output()).ok()?.clone();
                let workbenches = self
                    .workbench_states
                    .iter()
                    .filter_map(
                        |(workbench, parent, lifecycle, assignment, inventory, slot)| {
                            (parent.parent() == entity).then_some(WorkstationWorkbenchSnapshot {
                                entity: workbench,
                                slot: slot.index(),
                                lifecycle: *lifecycle,
                                assignment: assignment.copied(),
                                inventory: inventory.clone(),
                                unattended_process: None,
                            })
                        },
                    )
                    .collect();

                Some(FoodAvailabilityWorkstationSnapshot {
                    buffers: WorkstationBuffers::new(input, output),
                    reserved_output: reserved_output
                        .get(&buffers.output())
                        .cloned()
                        .unwrap_or_default(),
                    workbenches,
                })
            })
            .collect()
    }
}

#[derive(SystemParam)]
pub struct PopulationGrowthStatusCollector<'w, 's> {
    households: Query<
        'w,
        's,
        (
            Entity,
            &'static BelongsToSettlement,
            &'static HouseholdGrowthState,
        ),
    >,
    evaluations: HouseholdGrowthEvaluationContext<'w, 's>,
}

impl PopulationGrowthStatusCollector<'_, '_> {
    pub fn population_growth_status(
        &self,
        settlement: Entity,
        catalog: &ResourceCatalog,
    ) -> PopulationGrowthStatus {
        let households = self.collect_households(settlement, catalog);
        derive_population_growth_status_from_households(&households)
    }

    fn collect_households(
        &self,
        settlement: Entity,
        catalog: &ResourceCatalog,
    ) -> Vec<PopulationGrowthStatusHousehold> {
        self.households
            .iter()
            .filter(|(_household, belongs_to, _growth_state)| belongs_to.settlement() == settlement)
            .map(
                |(household, _belongs_to, growth_state)| PopulationGrowthStatusHousehold {
                    household,
                    progress: growth_state.birth_progress(),
                    required: growth_state.birth_interval(),
                    eligibility: self.evaluations.household_growth_eligibility(
                        settlement,
                        household,
                        growth_state.couple(),
                        catalog,
                    ),
                },
            )
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PopulationGrowthStatusHousehold {
    household: Entity,
    progress: GameTimeDuration,
    required: GameTimeDuration,
    eligibility: HouseholdGrowthEligibility,
}

fn derive_population_growth_status_from_households(
    households: &[PopulationGrowthStatusHousehold],
) -> PopulationGrowthStatus {
    let mut best_progressing = None::<(Entity, GameTimeDuration, GameTimeDuration)>;
    let mut best_blocked = None::<(Entity, PopulationGrowthBlocker)>;

    for household in households {
        match household.eligibility {
            HouseholdGrowthEligibility::Eligible { .. } => {
                let candidate = (household.household, household.progress, household.required);
                if best_progressing.is_none_or(|current| {
                    candidate.1 > current.1
                        || (candidate.1 == current.1 && candidate.0.index() < current.0.index())
                }) {
                    best_progressing = Some(candidate);
                }
            }
            HouseholdGrowthEligibility::Blocked(blocker) => {
                if best_blocked.is_none_or(|current| {
                    growth_blocker_priority(blocker) > growth_blocker_priority(current.1)
                        || (growth_blocker_priority(blocker) == growth_blocker_priority(current.1)
                            && household.household.index() < current.0.index())
                }) {
                    best_blocked = Some((household.household, blocker));
                }
            }
            HouseholdGrowthEligibility::NoEligibleCouple => {}
        }
    }

    if let Some((household, progress, required)) = best_progressing {
        PopulationGrowthStatus::Progressing {
            household,
            progress,
            required,
        }
    } else if let Some((household, blocker)) = best_blocked {
        PopulationGrowthStatus::Blocked { household, blocker }
    } else {
        PopulationGrowthStatus::NoEligibleCouple
    }
}

const fn growth_blocker_priority(blocker: PopulationGrowthBlocker) -> u8 {
    match blocker {
        PopulationGrowthBlocker::Housing => 2,
        PopulationGrowthBlocker::Food => 1,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdGrowthEligibility {
    NoEligibleCouple,
    Blocked(PopulationGrowthBlocker),
    Eligible {
        couple: HouseholdCouple,
        residence: Entity,
    },
}
