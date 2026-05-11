use std::time::Duration;

use super::{GameplayStepDriver, TestAppBuilder};
use crate::gameplay::world::wildlife::{
    FaunaGestationTimer, FaunaPregnancy, FaunaReproductionStatus, WildlifeReproductionPlugin,
    collect_fauna_reproduction_status,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaunaReproductionProbeConfig {
    species_key: Box<str>,
    herd_key: Box<str>,
    habitat: GridRect,
    water_access: GridRect,
    capacity: FaunaHerdCapacity,
    adult_males: usize,
    adult_females: usize,
    fixed_delta: Duration,
}

impl FaunaReproductionProbeConfig {
    pub fn new(species_key: impl Into<Box<str>>) -> Self {
        Self {
            species_key: species_key.into(),
            ..Self::default()
        }
    }

    pub fn with_herd_key(mut self, herd_key: impl Into<Box<str>>) -> Self {
        self.herd_key = herd_key.into();
        self
    }

    pub const fn with_habitat(mut self, habitat: GridRect) -> Self {
        self.habitat = habitat;
        self
    }

    pub const fn with_water_access(mut self, water_access: GridRect) -> Self {
        self.water_access = water_access;
        self
    }

    pub const fn with_capacity(mut self, capacity: FaunaHerdCapacity) -> Self {
        self.capacity = capacity;
        self
    }

    pub const fn with_adult_males(mut self, adult_males: usize) -> Self {
        self.adult_males = adult_males;
        self
    }

    pub const fn with_adult_females(mut self, adult_females: usize) -> Self {
        self.adult_females = adult_females;
        self
    }

    pub const fn with_fixed_delta(mut self, fixed_delta: Duration) -> Self {
        self.fixed_delta = fixed_delta;
        self
    }
}

impl Default for FaunaReproductionProbeConfig {
    fn default() -> Self {
        Self {
            species_key: "wild_pig".into(),
            herd_key: "probe-herd".into(),
            habitat: GridRect::new(0, 0, 4, 4),
            water_access: GridRect::new(0, 3, 4, 1),
            capacity: FaunaHerdCapacity::new(4, 4),
            adult_males: 1,
            adult_females: 1,
            fixed_delta: TestAppBuilder::TEST_FIXED_TIMESTEP,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FaunaReproductionProbeCounts {
    pub adult_count: usize,
    pub juvenile_count: usize,
    pub pregnant_count: usize,
    pub offspring_count: usize,
}

pub struct FaunaReproductionProbe {
    app: App,
    herd: Entity,
    seeded_adults: Vec<Entity>,
    fixed_delta: Duration,
}

impl FaunaReproductionProbe {
    pub fn new(config: FaunaReproductionProbeConfig) -> Self {
        assert!(config.adult_males > 0, "probe herd must include a male");
        assert!(config.adult_females > 0, "probe herd must include a female");

        let registry = WildlifeSpeciesRegistry::shared().clone();
        let species = registry
            .resolve(config.species_key.as_ref())
            .unwrap_or_else(|error| panic!("invalid probe species: {error}"));
        assert!(
            registry
                .reproduction_profile(species)
                .is_some_and(|profile| profile.enabled()),
            "probe species must have enabled reproduction"
        );

        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .configure_app(crate::gameplay::configure_gameplay_schedule)
            .with_plugins(WildlifeReproductionPlugin)
            .with_fixed_timestep(config.fixed_delta)
            .with_default_test_game_time()
            .build();
        app.insert_resource(registry);

        let herd = app
            .world_mut()
            .spawn(FaunaHerd::new(
                config.herd_key.clone(),
                species,
                config.habitat,
                config.water_access,
                config.capacity,
            ))
            .id();
        let seeded_adults = spawn_seeded_adults(app.world_mut(), herd, species, &config);

        Self {
            app,
            herd,
            seeded_adults,
            fixed_delta: config.fixed_delta,
        }
    }

    pub const fn herd(&self) -> Entity {
        self.herd
    }

    pub const fn app(&self) -> &App {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn step_fixed(&mut self) {
        self.step_fixed_steps(1);
    }

    pub fn step_fixed_steps(&mut self, steps: usize) {
        GameplayStepDriver::new(&mut self.app).run_fixed_steps(steps, self.fixed_delta);
    }

    pub fn counts(&mut self) -> FaunaReproductionProbeCounts {
        collect_probe_counts(self.app.world_mut(), self.herd, &self.seeded_adults)
    }

    pub fn reproduction_status(&mut self) -> Option<FaunaReproductionStatus> {
        collect_fauna_reproduction_status(self.app.world_mut(), self.herd)
    }
}

fn spawn_seeded_adults(
    world: &mut World,
    herd: Entity,
    species: WildlifeSpeciesId,
    config: &FaunaReproductionProbeConfig,
) -> Vec<Entity> {
    let total_adults = config.adult_males.saturating_add(config.adult_females);
    let positions = config
        .habitat
        .iter_cells()
        .take(total_adults)
        .collect::<Vec<_>>();
    assert_eq!(
        positions.len(),
        total_adults,
        "probe habitat must contain one cell per seed adult"
    );

    let mut seeded_adults = Vec::with_capacity(total_adults);
    for adult_index in 0..config.adult_males {
        seeded_adults.push(spawn_seeded_adult(
            world,
            herd,
            species,
            LivingSex::Male,
            positions[seeded_adults.len()],
            adult_index,
            config.herd_key.as_ref(),
        ));
    }
    for adult_index in 0..config.adult_females {
        seeded_adults.push(spawn_seeded_adult(
            world,
            herd,
            species,
            LivingSex::Female,
            positions[seeded_adults.len()],
            adult_index,
            config.herd_key.as_ref(),
        ));
    }

    seeded_adults
}

fn spawn_seeded_adult(
    world: &mut World,
    herd: Entity,
    species: WildlifeSpeciesId,
    sex: LivingSex,
    position: GridPosition,
    adult_index: usize,
    herd_key: &str,
) -> Entity {
    let sex_label = match sex {
        LivingSex::Male => "male",
        LivingSex::Female => "female",
    };
    let world_position = world_position_for_grid_position(position);

    world
        .spawn((
            Name::new(format!("{herd_key} {sex_label} {}", adult_index + 1)),
            Wildlife,
            species,
            BelongsToHerd::new(herd),
            LifeState::Alive,
            sex,
            LivingMaturityStage::Adult,
            position,
            PhysicalPosition(world_position),
            PreviousPhysicalPosition(world_position),
        ))
        .id()
}

fn world_position_for_grid_position(position: GridPosition) -> Vec2 {
    position.coords().as_vec2() + Vec2::splat(0.5)
}

fn collect_probe_counts(
    world: &mut World,
    herd: Entity,
    seeded_adults: &[Entity],
) -> FaunaReproductionProbeCounts {
    let mut counts = FaunaReproductionProbeCounts::default();
    let mut query = world.query::<(
        Entity,
        &BelongsToHerd,
        Has<Wildlife>,
        Has<Carcass>,
        Option<&LifeState>,
        Option<&LivingMaturityStage>,
        Has<FaunaPregnancy>,
    )>();

    for (entity, belongs_to, wildlife, carcass, life_state, maturity, pregnant) in query.iter(world)
    {
        if belongs_to.herd() != herd || !is_active_herd_member(wildlife, carcass, life_state) {
            continue;
        }

        if !seeded_adults.contains(&entity) {
            counts.offspring_count += 1;
        }
        match maturity.copied() {
            Some(LivingMaturityStage::Adult) => counts.adult_count += 1,
            Some(LivingMaturityStage::Juvenile) => counts.juvenile_count += 1,
            None => {}
        }
        if pregnant {
            counts.pregnant_count += 1;
        }
    }

    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fauna_reproduction_probe_steps_mating_birth_and_maturation_windows() {
        let mut probe = FaunaReproductionProbe::new(
            FaunaReproductionProbeConfig::new("wild_pig")
                .with_herd_key("probe:birth-to-maturity")
                .with_capacity(FaunaHerdCapacity::new(4, 4))
                .with_fixed_delta(Duration::from_secs(360)),
        );

        assert_eq!(
            probe.counts(),
            FaunaReproductionProbeCounts {
                adult_count: 2,
                juvenile_count: 0,
                pregnant_count: 0,
                offspring_count: 0,
            }
        );

        probe.step_fixed();
        assert_eq!(probe.counts().pregnant_count, 0);

        probe.step_fixed();
        assert_eq!(probe.counts().pregnant_count, 1);
        let status = probe
            .reproduction_status()
            .expect("probe herd status should be available");
        assert_eq!(status.active_counts.total_active_members(), 2);
        assert_eq!(status.pregnancy_count, 1);

        probe.step_fixed_steps(2);
        assert_eq!(
            probe.counts(),
            FaunaReproductionProbeCounts {
                adult_count: 2,
                juvenile_count: 2,
                pregnant_count: 0,
                offspring_count: 2,
            }
        );

        probe.step_fixed();
        assert_eq!(
            probe.counts(),
            FaunaReproductionProbeCounts {
                adult_count: 4,
                juvenile_count: 0,
                pregnant_count: 0,
                offspring_count: 2,
            }
        );
    }

    #[test]
    fn fauna_reproduction_probe_exposes_underlying_app_for_targeted_arrangements() {
        let mut probe = FaunaReproductionProbe::new(FaunaReproductionProbeConfig::default());
        let herd = probe.herd();
        let (mother, father) = {
            let world = probe.app_mut().world_mut();
            let mut query = world.query::<(Entity, &LivingSex)>();
            let mut mother = None;
            let mut father = None;
            for (entity, sex) in query.iter(world) {
                match *sex {
                    LivingSex::Female => mother = Some(entity),
                    LivingSex::Male => father = Some(entity),
                }
            }
            (
                mother.expect("seeded female fauna should exist"),
                father.expect("seeded male fauna should exist"),
            )
        };

        probe.app_mut().world_mut().entity_mut(mother).insert((
            FaunaPregnancy::new(
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                herd,
                mother,
                father,
                7,
                vec![LivingSex::Female, LivingSex::Male],
            ),
            FaunaGestationTimer::new(GameTimeDuration::from_hours(1)),
        ));

        assert_eq!(probe.counts().pregnant_count, 1);
    }
}
