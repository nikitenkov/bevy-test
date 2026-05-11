use std::time::Duration;

use super::fixtures::{
    CitizenFixture, CoupledHouseholdFixture, FoodStoreFixture, HouseholdFixtureBuilder,
    SettlementFamilyScenarioFixture, ShelterFixture, wire_household_child, wire_household_couple,
};
use super::harness::{GameplayScheduleHarness, ScheduledAppBuilder};
use super::queries::{find_named_settlement_entity, settlement_entity_count};
use crate::gameplay::settlement::SettlementPlugin;
use crate::gameplay::world::GameTimeDuration;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleCitizenHouseholdFixture<'a> {
    pub residence: ShelterFixture,
    pub citizen: CitizenFixture<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FamilyGrowthHouseholdSpec<'a> {
    Coupled(SettlementFamilyScenarioFixture<'a>),
    SingleCitizen(SingleCitizenHouseholdFixture<'a>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyGrowthScenarioSpec<'a> {
    settlement_id: u32,
    settlement_name: &'a str,
    households: Vec<FamilyGrowthHouseholdSpec<'a>>,
    public_food_stores: Vec<FoodStoreFixture<'a>>,
    focus_household_index: usize,
}

impl<'a> FamilyGrowthScenarioSpec<'a> {
    pub fn new(
        settlement_id: u32,
        settlement_name: &'a str,
        household: FamilyGrowthHouseholdSpec<'a>,
    ) -> Self {
        Self {
            settlement_id,
            settlement_name,
            households: vec![household],
            public_food_stores: Vec::new(),
            focus_household_index: 0,
        }
    }

    pub fn coupled_settlement(
        settlement_id: u32,
        settlement_name: &'a str,
        household: SettlementFamilyScenarioFixture<'a>,
    ) -> Self {
        Self::new(
            settlement_id,
            settlement_name,
            FamilyGrowthHouseholdSpec::Coupled(household),
        )
    }

    pub fn with_household(mut self, household: FamilyGrowthHouseholdSpec<'a>) -> Self {
        self.households.push(household);
        self
    }

    pub fn with_public_food_store(mut self, name: &'a str, edible_food: u32) -> Self {
        self.public_food_stores
            .push(FoodStoreFixture { name, edible_food });
        self
    }

    pub const fn with_focus_household_index(mut self, focus_household_index: usize) -> Self {
        self.focus_household_index = focus_household_index;
        self
    }

    fn spawn(&self, world: &mut World) -> (Entity, Entity) {
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(self.settlement_id.into()),
                self.settlement_name,
            ))
            .id();
        let mut fixtures = HouseholdFixtureBuilder::new(world, settlement);
        let households = self
            .households
            .iter()
            .cloned()
            .map(|household| match household {
                FamilyGrowthHouseholdSpec::Coupled(spec) => {
                    fixtures.family_scenario(spec).household
                }
                FamilyGrowthHouseholdSpec::SingleCitizen(spec) => {
                    fixtures
                        .single_citizen_household(spec.residence, spec.citizen)
                        .household
                }
            })
            .collect::<Vec<_>>();
        for store in &self.public_food_stores {
            fixtures.public_food_store(store.name, store.edible_food);
        }

        let focus_household = households.get(self.focus_household_index).copied().unwrap_or_else(
            || {
                panic!(
                    "family growth scenario focus household index {} out of bounds for {} households",
                    self.focus_household_index,
                    households.len()
                )
            },
        );

        (settlement, focus_household)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FamilyGrowthProbeWindow {
    Birth,
    Maturation,
    Independence,
    Courtship,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FamilyGrowthProbePreset {
    EligibleBirth,
    HousingBlocked,
    FoodBlocked,
    NearMaturityChild,
    /// Adult male child with parent links in a coupled household, plus an empty shelter.
    /// Ready for independence timer insertion and subsequent fission.
    IndependenceReady,
    /// Unpartnered adult male in his own household (no couple), plus a female adult in
    /// a separate household. Both housed. Ready for partner seeking and formation.
    CourtshipReady,
}

impl FamilyGrowthProbePreset {
    fn scenario_spec(self) -> FamilyGrowthScenarioSpec<'static> {
        match self {
            Self::EligibleBirth => FamilyGrowthScenarioSpec::coupled_settlement(
                901,
                "Family Growth Probe",
                coupled_household_probe_fixture(4).with_food_support("Supported Store", 50),
            ),
            Self::HousingBlocked => FamilyGrowthScenarioSpec::coupled_settlement(
                901,
                "Family Growth Probe",
                coupled_household_probe_fixture(2)
                    .with_child(
                        CitizenFixture::child("Mina", CitizenSex::Female)
                            .with_maturation(GameTimeDuration::from_hours(24)),
                    )
                    .with_food_support("Supported Store", 50),
            ),
            Self::FoodBlocked => FamilyGrowthScenarioSpec::coupled_settlement(
                901,
                "Family Growth Probe",
                coupled_household_probe_fixture(4).with_food_support("Supported Store", 0),
            ),
            Self::NearMaturityChild => FamilyGrowthScenarioSpec::coupled_settlement(
                901,
                "Family Growth Probe",
                coupled_household_probe_fixture(4)
                    .with_child(
                        CitizenFixture::child("Mina", CitizenSex::Female)
                            .with_maturation(GameTimeDuration::from_hours(4)),
                    )
                    .with_food_support("Supported Store", 50),
            ),
            Self::IndependenceReady => FamilyGrowthScenarioSpec::coupled_settlement(
                902,
                "Independence Probe",
                SettlementFamilyScenarioFixture::new(CoupledHouseholdFixture {
                    residence: ShelterFixture::authored("hut", GridPosition::new(3, 3), 6, 1),
                    first_parent: CitizenFixture::adult("Aster", CitizenSex::Female),
                    second_parent: CitizenFixture::adult("Bram", CitizenSex::Male),
                    birth_interval: GameTimeDuration::from_hours(8),
                })
                .with_child(CitizenFixture::adult("Dane", CitizenSex::Male))
                .with_empty_shelter(ShelterFixture::authored(
                    "hut",
                    GridPosition::new(7, 7),
                    4,
                    1,
                ))
                .with_food_support("Supported Store", 50),
            ),
            Self::CourtshipReady => FamilyGrowthScenarioSpec::new(
                903,
                "Courtship Probe",
                FamilyGrowthHouseholdSpec::SingleCitizen(SingleCitizenHouseholdFixture {
                    residence: ShelterFixture::authored("hut", GridPosition::new(3, 3), 4, 1),
                    citizen: CitizenFixture::adult("Bram", CitizenSex::Male),
                }),
            )
            .with_household(FamilyGrowthHouseholdSpec::SingleCitizen(
                SingleCitizenHouseholdFixture {
                    residence: ShelterFixture::authored("hut", GridPosition::new(7, 7), 4, 1),
                    citizen: CitizenFixture::adult("Cora", CitizenSex::Female),
                },
            ))
            .with_public_food_store("Supported Store", 50),
        }
    }
}

fn coupled_household_probe_fixture(
    occupant_capacity: u8,
) -> SettlementFamilyScenarioFixture<'static> {
    SettlementFamilyScenarioFixture::new(CoupledHouseholdFixture {
        residence: ShelterFixture::authored("hut", GridPosition::new(3, 3), occupant_capacity, 1),
        first_parent: CitizenFixture::adult("Aster", CitizenSex::Female),
        second_parent: CitizenFixture::adult("Bram", CitizenSex::Male),
        birth_interval: GameTimeDuration::from_hours(8),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyGrowthCitizenSnapshot {
    pub name: String,
    pub life_stage: CitizenLifeStage,
    pub sex: CitizenSex,
    pub capabilities: CitizenCapabilities,
    pub parents: Vec<String>,
    pub partner: Option<String>,
    pub household_bits: u64,
    pub has_independence_timer: bool,
    pub has_partner_seeking_timer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyGrowthProbeSnapshot {
    pub population: SettlementPopulationCounts,
    pub growth_status: PopulationGrowthStatus,
    pub residence_usage: Option<HouseholdResidenceUsage>,
    pub citizens: Vec<FamilyGrowthCitizenSnapshot>,
}

pub struct FamilyGrowthProbe {
    harness: GameplayScheduleHarness,
    settlement: Entity,
    household: Entity,
}

impl FamilyGrowthProbe {
    pub fn new(preset: FamilyGrowthProbePreset) -> Self {
        Self::from_spec(preset.scenario_spec())
    }

    pub fn from_spec(spec: FamilyGrowthScenarioSpec<'_>) -> Self {
        let mut harness = ScheduledAppBuilder::new()
            .with_plugins(SettlementPlugin)
            .build_gameplay_loop_harness();

        let (settlement, household) = spec.spawn(harness.world_mut());

        let mut probe = Self {
            harness,
            settlement,
            household,
        };
        probe.refresh();
        probe
    }

    pub const fn settlement(&self) -> Entity {
        self.settlement
    }

    pub const fn household(&self) -> Entity {
        self.household
    }

    pub fn world(&self) -> &World {
        self.harness.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.harness.world_mut()
    }

    pub fn refresh(&mut self) {
        self.harness
            .run_gameplay_loop_step(Duration::from_millis(1));
    }

    fn spawn_food_store(world: &mut World, settlement: Entity, with_food: bool) {
        HouseholdFixtureBuilder::new(world, settlement)
            .public_food_store("Supported Store", if with_food { 50 } else { 0 });
    }

    fn spawn_shelter(
        world: &mut World,
        settlement: Entity,
        position: GridPosition,
        occupant_capacity: u8,
        household_capacity: u8,
    ) -> Entity {
        HouseholdFixtureBuilder::new(world, settlement).shelter(ShelterFixture::authored(
            "hut",
            position,
            occupant_capacity,
            household_capacity,
        ))
    }

    pub fn advance_window(&mut self, window: FamilyGrowthProbeWindow) {
        match window {
            FamilyGrowthProbeWindow::Birth => {
                self.harness
                    .run_authoritative_fixed_steps(2, Duration::from_secs(1));
            }
            FamilyGrowthProbeWindow::Maturation => {
                self.harness
                    .run_authoritative_fixed_step(Duration::from_secs(1));
            }
            FamilyGrowthProbeWindow::Independence => {
                self.harness
                    .run_authoritative_fixed_step(Duration::from_secs(60));
            }
            FamilyGrowthProbeWindow::Courtship => {
                self.harness
                    .run_authoritative_fixed_step(Duration::from_secs(90));
            }
        }
        self.harness.run_isolated_update_step();
    }

    pub fn run_birth_window(&mut self) {
        self.advance_window(FamilyGrowthProbeWindow::Birth);
    }

    pub fn run_maturation_window(&mut self) {
        self.advance_window(FamilyGrowthProbeWindow::Maturation);
    }

    /// Advance by a large enough fixed step for the default independence timer to complete (60s).
    pub fn run_independence_window(&mut self) {
        self.advance_window(FamilyGrowthProbeWindow::Independence);
    }

    /// Advance by a large enough fixed step for the default partner seeking timer to complete (90s).
    pub fn run_courtship_window(&mut self) {
        self.advance_window(FamilyGrowthProbeWindow::Courtship);
    }

    /// Find a citizen entity by name in this probe's settlement.
    pub fn citizen_by_name(&mut self, target: &str) -> Option<Entity> {
        find_named_settlement_entity::<Citizen>(self.harness.world_mut(), self.settlement, target)
    }

    /// Count how many households exist in the settlement.
    pub fn household_count(&mut self) -> usize {
        settlement_entity_count::<crate::gameplay::settlement::Household>(
            self.harness.world_mut(),
            self.settlement,
        )
    }

    pub fn snapshot(&mut self) -> FamilyGrowthProbeSnapshot {
        collect_family_growth_snapshot(self.harness.world_mut(), self.settlement, self.household)
    }
}

pub fn family_growth_probe(preset: FamilyGrowthProbePreset) -> FamilyGrowthProbe {
    FamilyGrowthProbe::new(preset)
}

#[cfg(test)]
pub fn collect_family_growth_snapshot(
    world: &mut World,
    settlement: Entity,
    household: Entity,
) -> FamilyGrowthProbeSnapshot {
    let residence_usage =
        crate::gameplay::settlement::testing::household_residence_usage(world, household);
    let population =
        crate::gameplay::settlement::testing::settlement_population_counts(world, settlement);
    let growth_status = crate::gameplay::settlement::testing::derive_population_growth_status(
        world,
        settlement,
        &world.resource::<ResourceCatalog>().clone(),
    );
    let citizen_rows = world
        .query::<(
            Entity,
            &Name,
            &crate::gameplay::settlement::BelongsToSettlement,
            &CitizenLifeStage,
            &CitizenSex,
            &CitizenCapabilities,
            &CitizenFamily,
            &BelongsToHousehold,
        )>()
        .iter(world)
        .filter(|(_, _, belongs_to, _, _, _, _, _)| belongs_to.settlement() == settlement)
        .map(
            |(entity, name, _belongs_to, life_stage, sex, capabilities, family, household)| {
                (
                    entity,
                    name.to_string(),
                    *life_stage,
                    *sex,
                    *capabilities,
                    *family,
                    *household,
                )
            },
        )
        .collect::<Vec<_>>();
    let mut citizens = citizen_rows
        .into_iter()
        .map(
            |(entity, name, life_stage, sex, capabilities, family, household)| {
                let partner_name = family
                    .partner()
                    .and_then(|partner| world.get::<Name>(partner).map(ToString::to_string));
                let household_bits = household.household().to_bits();
                FamilyGrowthCitizenSnapshot {
                    name,
                    life_stage,
                    sex,
                    capabilities,
                    parents: family
                        .parents()
                        .map(|parent| {
                            world.get::<Name>(parent).map_or_else(
                                || format!("Entity {}", parent.index()),
                                ToString::to_string,
                            )
                        })
                        .collect(),
                    partner: partner_name,
                    household_bits,
                    has_independence_timer: world.get::<IndependenceTimer>(entity).is_some(),
                    has_partner_seeking_timer: world.get::<PartnerSeekingTimer>(entity).is_some(),
                }
            },
        )
        .collect::<Vec<_>>();
    citizens.sort_by(|left, right| left.name.cmp(&right.name));

    FamilyGrowthProbeSnapshot {
        population,
        growth_status,
        residence_usage,
        citizens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_presets_seed_expected_starting_growth_states() {
        let mut eligible = family_growth_probe(FamilyGrowthProbePreset::EligibleBirth);
        assert!(matches!(
            eligible.snapshot().growth_status,
            PopulationGrowthStatus::Progressing { .. }
        ));

        let mut housing_blocked = family_growth_probe(FamilyGrowthProbePreset::HousingBlocked);
        assert_eq!(
            housing_blocked.snapshot().growth_status,
            PopulationGrowthStatus::Blocked {
                household: housing_blocked.household(),
                blocker: PopulationGrowthBlocker::Housing,
            }
        );

        let mut food_blocked = family_growth_probe(FamilyGrowthProbePreset::FoodBlocked);
        assert_eq!(
            food_blocked.snapshot().growth_status,
            PopulationGrowthStatus::Blocked {
                household: food_blocked.household(),
                blocker: PopulationGrowthBlocker::Food,
            }
        );
    }

    #[test]
    fn independence_ready_preset_has_adult_male_with_parents_and_empty_shelter() {
        let mut probe = family_growth_probe(FamilyGrowthProbePreset::IndependenceReady);
        let snap = probe.snapshot();

        assert_eq!(snap.population.total, 3);
        assert_eq!(snap.population.adults, 3);

        let dane = snap.citizens.iter().find(|c| c.name == "Dane").unwrap();
        assert_eq!(dane.life_stage, CitizenLifeStage::Adult);
        assert_eq!(dane.sex, CitizenSex::Male);
        assert_eq!(dane.parents.len(), 2);
        assert!(
            dane.has_independence_timer,
            "Dane should have an independence timer"
        );
    }

    #[test]
    fn courtship_ready_preset_has_unpartnered_male_and_female_in_separate_households() {
        let mut probe = family_growth_probe(FamilyGrowthProbePreset::CourtshipReady);
        let snap = probe.snapshot();

        assert_eq!(snap.population.total, 2);
        assert_eq!(snap.population.adults, 2);
        assert_eq!(probe.household_count(), 2);

        let bram = snap.citizens.iter().find(|c| c.name == "Bram").unwrap();
        assert_eq!(bram.sex, CitizenSex::Male);
        assert!(bram.partner.is_none());
        assert!(bram.has_partner_seeking_timer);

        let cora = snap.citizens.iter().find(|c| c.name == "Cora").unwrap();
        assert_eq!(cora.sex, CitizenSex::Female);
        assert!(cora.partner.is_none());
        assert!(cora.has_partner_seeking_timer);
    }

    // ─── Full lifecycle integration tests ───

    #[test]
    fn full_lifecycle_maturation_to_fission_to_courtship_to_birth() {
        let mut probe = FamilyGrowthProbe::from_spec(
            FamilyGrowthScenarioSpec::coupled_settlement(
                910,
                "Lifecycle",
                SettlementFamilyScenarioFixture::new(CoupledHouseholdFixture {
                    residence: ShelterFixture::authored("hut", GridPosition::new(3, 3), 6, 1),
                    first_parent: CitizenFixture::adult("Aster", CitizenSex::Female),
                    second_parent: CitizenFixture::adult("Bram", CitizenSex::Male),
                    birth_interval: GameTimeDuration::from_hours(8),
                })
                .with_child(
                    CitizenFixture::child("Dane", CitizenSex::Male)
                        .with_maturation(GameTimeDuration::from_hours(4)),
                )
                .with_empty_shelter(ShelterFixture::authored(
                    "hut",
                    GridPosition::new(7, 7),
                    4,
                    1,
                )),
            )
            .with_household(FamilyGrowthHouseholdSpec::SingleCitizen(
                SingleCitizenHouseholdFixture {
                    residence: ShelterFixture::authored("hut", GridPosition::new(10, 10), 4, 1),
                    citizen: CitizenFixture::adult("Cora", CitizenSex::Female),
                },
            ))
            .with_public_food_store("Supported Store", 50),
        );

        // Phase 1: Child matures to adult.
        probe.run_maturation_window();
        let dane = probe.citizen_by_name("Dane").unwrap();
        assert_eq!(
            probe.world().get::<CitizenLifeStage>(dane),
            Some(&CitizenLifeStage::Adult),
            "Dane should have matured"
        );

        // Phase 2: Independence timer starts (already inserted by start_independence_timers)
        // and completes after 60 seconds, triggering fission.
        probe.run_independence_window();
        let dane_household = probe
            .world()
            .get::<BelongsToHousehold>(dane)
            .unwrap()
            .household();
        assert_ne!(
            dane_household,
            probe.household(),
            "Dane should have left the founding household"
        );
        assert!(
            probe
                .world()
                .get::<HouseholdResidence>(dane_household)
                .is_some(),
            "Dane's new household should have a residence"
        );

        // Phase 3: Partner seeking starts. Advance through courtship timer (90s).
        probe.run_courtship_window();
        let snap = probe.snapshot();
        let dane_snap = snap.citizens.iter().find(|c| c.name == "Dane").unwrap();
        let cora_snap = snap.citizens.iter().find(|c| c.name == "Cora").unwrap();
        assert_eq!(dane_snap.partner.as_deref(), Some("Cora"));
        assert_eq!(cora_snap.partner.as_deref(), Some("Dane"));
        assert_eq!(
            dane_snap.household_bits, cora_snap.household_bits,
            "parents should share a household"
        );
        // Phase 4: New couple produces a child after birth interval.
        let dane_household_entity = probe
            .world()
            .get::<BelongsToHousehold>(dane)
            .unwrap()
            .household();
        let updated_growth = probe
            .world()
            .get::<HouseholdGrowthState>(dane_household_entity)
            .copied()
            .unwrap()
            .with_birth_interval(GameTimeDuration::from_hours(8));
        probe
            .world_mut()
            .entity_mut(dane_household_entity)
            .insert(updated_growth);
        probe.run_birth_window();
        let snap = probe.snapshot();
        assert!(
            snap.population.children >= 1,
            "New couple should have produced a child"
        );
    }

    #[test]
    fn partner_death_dissolves_couple_and_enables_remarriage() {
        let mut probe = family_growth_probe(FamilyGrowthProbePreset::EligibleBirth);

        // Verify couple is progressing.
        assert!(matches!(
            probe.snapshot().growth_status,
            PopulationGrowthStatus::Progressing { .. }
        ));

        // Kill one parent and let the settlement growth systems dissolve the couple.
        let aster = probe.citizen_by_name("Aster").unwrap();
        {
            let world = probe.world_mut();
            world
                .entity_mut(aster)
                .insert(crate::gameplay::ai::LifeState::Dead);
        }
        probe.refresh();

        // Couple should be dissolved.
        let growth_state = probe
            .world()
            .get::<HouseholdGrowthState>(probe.household())
            .unwrap();
        assert!(
            growth_state.couple().is_none(),
            "Couple should be dissolved after partner death"
        );

        // Surviving partner should have no partner link.
        let bram = probe.citizen_by_name("Bram").unwrap();
        let bram_family = probe.world().get::<CitizenFamily>(bram).unwrap();
        assert!(
            bram_family.partner().is_none(),
            "Bram should be unpartnered"
        );

        // Bring in a new female for remarriage.
        let settlement = probe.settlement();
        let household = probe.household();
        let new_female_home = FamilyGrowthProbe::spawn_shelter(
            probe.world_mut(),
            settlement,
            GridPosition::new(10, 10),
            4,
            1,
        );
        let new_female_household = probe
            .world_mut()
            .spawn((
                HouseholdBundle::new(settlement),
                HouseholdResidence(new_female_home),
            ))
            .id();
        let new_female = probe
            .world_mut()
            .spawn(CitizenBundle::new_with_details(
                "Edda",
                settlement,
                CitizenLifeStage::Adult,
                CitizenSex::Female,
            ))
            .id();
        probe
            .world_mut()
            .entity_mut(new_female)
            .insert(BelongsToHousehold(new_female_household));

        // Set Bram's sex explicitly (default is Male, which is correct).
        probe.world_mut().entity_mut(bram).insert(CitizenSex::Male);

        // Advance through courtship.
        probe.run_courtship_window();
        let snap = probe.snapshot();
        let bram_snap = snap.citizens.iter().find(|c| c.name == "Bram").unwrap();
        assert_eq!(
            bram_snap.partner.as_deref(),
            Some("Edda"),
            "Bram should have remarried Edda"
        );

        // Verify growth is progressing again.
        let growth_state = probe
            .world()
            .get::<HouseholdGrowthState>(household)
            .unwrap();
        assert!(
            growth_state.couple().is_some(),
            "Household should have a new couple"
        );
    }

    #[test]
    fn orphaned_children_survive_and_mature_normally() {
        let mut probe = {
            let mut harness = ScheduledAppBuilder::new()
                .with_plugins(SettlementPlugin)
                .build_harness();

            let (settlement, household) = {
                let world = harness.world_mut();
                let settlement = world
                    .spawn(SettlementBundle::new(SettlementId::new(911), "Orphan Test"))
                    .id();
                let home = FamilyGrowthProbe::spawn_shelter(
                    world,
                    settlement,
                    GridPosition::new(3, 3),
                    6,
                    1,
                );
                let household = world
                    .spawn((HouseholdBundle::new(settlement), HouseholdResidence(home)))
                    .id();
                let mother = world
                    .spawn(CitizenBundle::new_with_details(
                        "Aster",
                        settlement,
                        CitizenLifeStage::Adult,
                        CitizenSex::Female,
                    ))
                    .id();
                let father = world
                    .spawn(CitizenBundle::new_with_details(
                        "Bram",
                        settlement,
                        CitizenLifeStage::Adult,
                        CitizenSex::Male,
                    ))
                    .id();
                wire_household_couple(world, household, mother, father);
                world.entity_mut(household).insert(
                    HouseholdGrowthState::default()
                        .with_couple(HouseholdCouple::new(mother, father)),
                );

                // Child near maturity.
                let child = world
                    .spawn((
                        CitizenBundle::new_with_details(
                            "Mina",
                            settlement,
                            CitizenLifeStage::Child,
                            CitizenSex::Female,
                        ),
                        ChildMaturation::new(GameTimeDuration::from_hours(8)),
                    ))
                    .id();
                wire_household_child(world, household, child, [mother, father]);

                FamilyGrowthProbe::spawn_food_store(world, settlement, true);
                (settlement, household)
            };

            let mut probe = FamilyGrowthProbe {
                harness,
                settlement,
                household,
            };
            probe.refresh();
            probe
        };

        // Kill both parents.
        let aster = probe.citizen_by_name("Aster").unwrap();
        let bram = probe.citizen_by_name("Bram").unwrap();
        probe
            .world_mut()
            .entity_mut(aster)
            .insert(crate::gameplay::ai::LifeState::Dead);
        probe
            .world_mut()
            .entity_mut(bram)
            .insert(crate::gameplay::ai::LifeState::Dead);
        probe.refresh();

        // Couple should be dissolved.
        let growth_state = probe
            .world()
            .get::<HouseholdGrowthState>(probe.household())
            .unwrap();
        assert!(growth_state.couple().is_none());

        // Child should still be alive and in the household.
        let mina = probe.citizen_by_name("Mina").unwrap();
        assert_eq!(
            probe.world().get::<CitizenLifeStage>(mina),
            Some(&CitizenLifeStage::Child)
        );
        assert_eq!(
            probe
                .world()
                .get::<BelongsToHousehold>(mina)
                .unwrap()
                .household(),
            probe.household()
        );

        // Mature the child.
        probe.run_maturation_window();
        probe.run_maturation_window();

        assert_eq!(
            probe.world().get::<CitizenLifeStage>(mina),
            Some(&CitizenLifeStage::Adult),
            "Orphaned child should still mature"
        );
        assert!(
            probe.world().get::<ChildMaturation>(mina).is_none(),
            "Maturation timer should be removed"
        );
    }

    #[test]
    fn fission_blocked_without_empty_shelter_resumes_when_shelter_built() {
        let mut probe = family_growth_probe(FamilyGrowthProbePreset::IndependenceReady);

        // Remove the empty shelter by occupying it.
        let settlement = probe.settlement();
        {
            let world = probe.world_mut();
            let mut shelters = world.query::<(
                Entity,
                &BelongsToSettlement,
                &ResidentHouseholds,
                &ShelterCapacity,
            )>();
            let empty_shelter = shelters
                .iter(world)
                .find(|(_, belongs, households, _)| {
                    belongs.settlement() == settlement && households.is_empty()
                })
                .map(|(e, _, _, _)| e);

            if let Some(shelter) = empty_shelter {
                // Occupy it with a dummy household.
                let dummy = world
                    .spawn((
                        HouseholdBundle::new(settlement),
                        HouseholdResidence(shelter),
                    ))
                    .id();
                let _ = dummy;
            }
        }

        // Independence timer should complete but fission should not proceed.
        // When fission fails, IndependenceTimer is removed and IndependenceRetryTimer is added.
        probe.run_independence_window();

        let dane = probe.citizen_by_name("Dane").unwrap();
        assert_eq!(
            probe
                .world()
                .get::<BelongsToHousehold>(dane)
                .unwrap()
                .household(),
            probe.household(),
            "Dane should still be in founding household (no empty shelter)"
        );
        assert!(
            probe.world().get::<IndependenceTimer>(dane).is_none(),
            "IndependenceTimer should be removed when fission fails"
        );
        assert!(
            probe.world().get::<IndependenceRetryTimer>(dane).is_some(),
            "IndependenceRetryTimer should be added when fission fails"
        );

        // Build a new empty shelter.
        FamilyGrowthProbe::spawn_shelter(
            probe.world_mut(),
            settlement,
            GridPosition::new(12, 12),
            4,
            1,
        );

        // Retry timer completes quickly (1s), then fission proceeds.
        probe.run_independence_window();
        assert_ne!(
            probe
                .world()
                .get::<BelongsToHousehold>(dane)
                .unwrap()
                .household(),
            probe.household(),
            "Dane should have left after new shelter was built"
        );
    }

    #[test]
    fn partner_formation_blocked_when_no_opposite_sex_available() {
        let mut probe = {
            let mut harness = ScheduledAppBuilder::new()
                .with_plugins(SettlementPlugin)
                .build_harness();

            let (settlement, household) = {
                let world = harness.world_mut();
                let settlement = world
                    .spawn(SettlementBundle::new(SettlementId::new(912), "No Match"))
                    .id();

                let home = FamilyGrowthProbe::spawn_shelter(
                    world,
                    settlement,
                    GridPosition::new(3, 3),
                    4,
                    1,
                );
                let household = world
                    .spawn((HouseholdBundle::new(settlement), HouseholdResidence(home)))
                    .id();
                let male = world
                    .spawn(CitizenBundle::new_with_details(
                        "Bram",
                        settlement,
                        CitizenLifeStage::Adult,
                        CitizenSex::Male,
                    ))
                    .id();
                world.entity_mut(male).insert(BelongsToHousehold(household));

                FamilyGrowthProbe::spawn_food_store(world, settlement, true);
                (settlement, household)
            };

            let mut probe = FamilyGrowthProbe {
                harness,
                settlement,
                household,
            };
            probe.refresh();
            probe
        };

        // Advance through courtship timer — no female exists.
        probe.run_courtship_window();

        let bram = probe.citizen_by_name("Bram").unwrap();
        let bram_family = probe.world().get::<CitizenFamily>(bram).unwrap();
        assert!(
            bram_family.partner().is_none(),
            "Bram should remain unpartnered with no female available"
        );
        // Timer should still exist (complete, waiting for a partner to appear).
        assert!(probe.world().get::<PartnerSeekingTimer>(bram).is_some());
    }

    #[test]
    fn partner_formation_skips_full_shelter() {
        let mut probe = {
            let mut harness = ScheduledAppBuilder::new()
                .with_plugins(SettlementPlugin)
                .build_harness();

            let (settlement, household) = {
                let world = harness.world_mut();
                let settlement = world
                    .spawn(SettlementBundle::new(
                        SettlementId::new(913),
                        "Full Shelter",
                    ))
                    .id();

                // Both shelters at capacity 1 — neither can accept a second occupant.
                let male_home = FamilyGrowthProbe::spawn_shelter(
                    world,
                    settlement,
                    GridPosition::new(3, 3),
                    1,
                    1,
                );
                let household = world
                    .spawn((
                        HouseholdBundle::new(settlement),
                        HouseholdResidence(male_home),
                    ))
                    .id();
                let male = world
                    .spawn(CitizenBundle::new_with_details(
                        "Bram",
                        settlement,
                        CitizenLifeStage::Adult,
                        CitizenSex::Male,
                    ))
                    .id();
                world.entity_mut(male).insert(BelongsToHousehold(household));

                let female_home = FamilyGrowthProbe::spawn_shelter(
                    world,
                    settlement,
                    GridPosition::new(7, 7),
                    1,
                    1,
                );
                let female_household = world
                    .spawn((
                        HouseholdBundle::new(settlement),
                        HouseholdResidence(female_home),
                    ))
                    .id();
                let female = world
                    .spawn(CitizenBundle::new_with_details(
                        "Cora",
                        settlement,
                        CitizenLifeStage::Adult,
                        CitizenSex::Female,
                    ))
                    .id();
                world
                    .entity_mut(female)
                    .insert(BelongsToHousehold(female_household));

                FamilyGrowthProbe::spawn_food_store(world, settlement, true);
                (settlement, household)
            };

            let mut probe = FamilyGrowthProbe {
                harness,
                settlement,
                household,
            };
            probe.refresh();
            probe
        };

        // Advance through courtship timer.
        probe.run_courtship_window();

        let bram = probe.citizen_by_name("Bram").unwrap();
        let bram_family = probe.world().get::<CitizenFamily>(bram).unwrap();
        assert!(
            bram_family.partner().is_none(),
            "Bram should remain unpartnered when all shelters are full"
        );
        let cora = probe.citizen_by_name("Cora").unwrap();
        let cora_family = probe.world().get::<CitizenFamily>(cora).unwrap();
        assert!(
            cora_family.partner().is_none(),
            "Cora should remain unpartnered when all shelters are full"
        );
    }
}
