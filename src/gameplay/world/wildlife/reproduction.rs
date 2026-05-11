use bevy::time::Fixed;

use crate::gameplay::ai::{
    AiMovementConfig, CurrentActivityPlan, CurrentIntention, FaunaAgent, FaunaRoamState, LifeState,
    LivingAgent, LivingMaturationTimer, LivingMaturityStage, LivingSex, MoveToTarget,
    MovementIntent, NavigationLocomotion, NavigationRoute, PhysicalPosition,
    PreviousPhysicalPosition,
};
use crate::gameplay::world::runtime::{
    Carcass, CarcassDrop, FaunaHabitat, FaunaWaterAccess, NeutralOwnership, Wildlife,
};
use crate::gameplay::world::{
    GameTimeConfig, GameTimeDuration, GameTimer, GridPosition, GridRect, NavigationGrid, WorldMap,
};
use crate::prelude::*;

use super::{
    BelongsToHerd, FaunaHerd, FaunaHerdActiveCounts, FaunaHerdCapacity,
    JuvenilePredatorFollowAdultCandidate, JuvenilePredatorFollowTarget,
    WildlifeReproductionProfile, WildlifeSexRatio, WildlifeSpeciesId, WildlifeSpeciesRegistry,
    active_herd_counts_with_pregnancy, is_active_adult_fauna_member, is_active_herd_member,
    requires_juvenile_predator_follow_target, select_juvenile_predator_follow_adult,
};

pub struct WildlifeReproductionPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WildlifeReproductionSet {
    EligibilityCooldown,
    Gestation,
    Births,
    Maturation,
    RuntimeRequests,
    FollowerTargets,
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum WildlifeReproductionRuntimeRequest {
    SpawnOffspring {
        mother: Entity,
        herd: Entity,
        species: WildlifeSpeciesId,
        litter_seed: u64,
        offspring_sexes: Vec<LivingSex>,
    },
    MatureFauna {
        fauna: Entity,
    },
    ClearPregnancy {
        mother: Entity,
    },
}

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct FaunaPregnancy {
    species: WildlifeSpeciesId,
    herd: Entity,
    mother: Entity,
    father: Entity,
    litter_seed: u64,
    offspring_sexes: Vec<LivingSex>,
}

impl FaunaPregnancy {
    pub fn new(
        species: WildlifeSpeciesId,
        herd: Entity,
        mother: Entity,
        father: Entity,
        litter_seed: u64,
        offspring_sexes: impl Into<Vec<LivingSex>>,
    ) -> Self {
        let offspring_sexes = offspring_sexes.into();
        assert!(
            !offspring_sexes.is_empty(),
            "fauna pregnancy must include at least one expected offspring"
        );
        Self {
            species,
            herd,
            mother,
            father,
            litter_seed,
            offspring_sexes,
        }
    }

    pub const fn species(&self) -> WildlifeSpeciesId {
        self.species
    }

    pub const fn herd(&self) -> Entity {
        self.herd
    }

    pub const fn mother(&self) -> Entity {
        self.mother
    }

    pub const fn father(&self) -> Entity {
        self.father
    }

    pub const fn litter_seed(&self) -> u64 {
        self.litter_seed
    }

    pub fn offspring_sexes(&self) -> &[LivingSex] {
        &self.offspring_sexes
    }

    pub fn expected_offspring_count(&self) -> usize {
        self.offspring_sexes.len()
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct FaunaGestationTimer(GameTimer);

impl FaunaGestationTimer {
    pub const fn new(required: GameTimeDuration) -> Self {
        Self(GameTimer::new(required))
    }

    pub const fn with_elapsed(self, elapsed: GameTimeDuration) -> Self {
        Self(self.0.with_elapsed(elapsed))
    }

    pub fn advance(&mut self, delta: GameTimeDuration) {
        self.0.advance(delta);
    }

    pub fn is_due(&self) -> bool {
        self.0.is_complete()
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct FaunaBirthCooldownTimer(GameTimer);

impl FaunaBirthCooldownTimer {
    pub const fn new(required: GameTimeDuration) -> Self {
        Self(GameTimer::new(required))
    }

    pub const fn with_elapsed(self, elapsed: GameTimeDuration) -> Self {
        Self(self.0.with_elapsed(elapsed))
    }

    pub fn advance(&mut self, delta: GameTimeDuration) {
        self.0.advance(delta);
    }

    pub fn is_elapsed(&self) -> bool {
        self.0.is_complete()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaunaMatingBlocker {
    FemaleNotAlive,
    FemaleNotFemale,
    FemaleNotAdult,
    AlreadyPregnant,
    MissingReproductionProfile,
    ReproductionDisabled,
    HerdSpeciesMismatch,
    NoAdultMaleInHerd,
    BirthCooldownActive,
    HerdAtCapacity,
    InvalidHabitat,
    InvalidWaterAccess,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaunaMatingEligibility {
    Eligible,
    Blocked(FaunaMatingBlocker),
}

/// On-demand reproduction diagnostics for one fauna herd.
///
/// This is a read model only: gameplay systems must continue to make decisions from ECS state and
/// reproduction profiles directly rather than consulting this projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaunaReproductionStatus {
    pub herd: Entity,
    pub herd_key: String,
    pub species: WildlifeSpeciesId,
    pub active_counts: FaunaHerdActiveCounts,
    pub pregnancy_count: usize,
    pub juvenile_count: usize,
    pub capacity: FaunaHerdCapacity,
    pub recent_blocker: Option<FaunaMatingBlocker>,
}

/// Collect reproduction diagnostics for every authored or generated fauna herd in the world.
pub fn collect_fauna_reproduction_statuses(world: &mut World) -> Vec<FaunaReproductionStatus> {
    let herds = {
        let mut query = world.query::<(Entity, &FaunaHerd)>();
        let mut herds = query
            .iter(world)
            .map(|(entity, herd)| (entity, herd.clone()))
            .collect::<Vec<_>>();
        herds.sort_by_key(|(entity, _)| entity.index());
        herds
    };

    herds
        .into_iter()
        .map(|(entity, herd)| fauna_reproduction_status_for_herd(world, entity, &herd))
        .collect()
}

/// Collect reproduction diagnostics for one herd entity.
pub fn collect_fauna_reproduction_status(
    world: &mut World,
    herd: Entity,
) -> Option<FaunaReproductionStatus> {
    let herd_state = world.get::<FaunaHerd>(herd)?.clone();
    Some(fauna_reproduction_status_for_herd(world, herd, &herd_state))
}

fn fauna_reproduction_status_for_herd(
    world: &mut World,
    herd_entity: Entity,
    herd: &FaunaHerd,
) -> FaunaReproductionStatus {
    let active_counts = active_herd_counts_with_pregnancy::<FaunaPregnancy>(world, herd_entity);
    FaunaReproductionStatus {
        herd: herd_entity,
        herd_key: herd.key().to_string(),
        species: herd.species(),
        active_counts,
        pregnancy_count: active_counts.pregnant_females(),
        juvenile_count: active_counts.juveniles(),
        capacity: herd.capacity(),
        recent_blocker: current_herd_reproduction_blocker(world, herd_entity, herd, active_counts),
    }
}

fn current_herd_reproduction_blocker(
    world: &mut World,
    herd_entity: Entity,
    herd: &FaunaHerd,
    active_counts: FaunaHerdActiveCounts,
) -> Option<FaunaMatingBlocker> {
    let registry = world
        .get_resource::<WildlifeSpeciesRegistry>()
        .cloned()
        .unwrap_or_else(|| WildlifeSpeciesRegistry::shared().clone());
    let herd_state = FaunaMatingHerdState::from_herd(herd, active_counts);
    let mut blockers = Vec::new();
    let mut query = world.query_filtered::<FemaleMatingQuery, With<Wildlife>>();

    for member in query.iter(world) {
        if member.belongs_to.herd() != herd_entity
            || !is_active_herd_member(true, member.carcass, member.life_state)
            || member.sex != Some(&LivingSex::Female)
        {
            continue;
        }

        let reproduction_profile = registry
            .try_definition(*member.species)
            .and_then(|definition| definition.reproduction());
        let candidate = FaunaMatingCandidate::new(
            *member.species,
            member.life_state.copied().unwrap_or(LifeState::Dead),
            member.sex.copied().unwrap_or(LivingSex::Male),
            member
                .maturity
                .copied()
                .unwrap_or(LivingMaturityStage::Juvenile),
        )
        .with_pregnancy(member.pregnant)
        .with_birth_cooldown(member.birth_cooldown.copied());

        match fauna_mating_eligibility(candidate, herd_state, reproduction_profile) {
            FaunaMatingEligibility::Eligible => return None,
            FaunaMatingEligibility::Blocked(blocker) => {
                blockers.push((member.entity.index(), blocker));
            }
        }
    }

    blockers
        .into_iter()
        .min_by_key(|(entity_index, _)| *entity_index)
        .map(|(_, blocker)| blocker)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaunaMatingCandidate {
    species: WildlifeSpeciesId,
    life_state: LifeState,
    sex: LivingSex,
    maturity_stage: LivingMaturityStage,
    pregnant: bool,
    birth_cooldown: Option<FaunaBirthCooldownTimer>,
}

impl FaunaMatingCandidate {
    pub const fn new(
        species: WildlifeSpeciesId,
        life_state: LifeState,
        sex: LivingSex,
        maturity_stage: LivingMaturityStage,
    ) -> Self {
        Self {
            species,
            life_state,
            sex,
            maturity_stage,
            pregnant: false,
            birth_cooldown: None,
        }
    }

    pub const fn with_pregnancy(mut self, pregnant: bool) -> Self {
        self.pregnant = pregnant;
        self
    }

    pub const fn with_birth_cooldown(
        mut self,
        birth_cooldown: Option<FaunaBirthCooldownTimer>,
    ) -> Self {
        self.birth_cooldown = birth_cooldown;
        self
    }

    fn birth_cooldown_elapsed(self) -> bool {
        match self.birth_cooldown {
            Some(timer) => timer.is_elapsed(),
            None => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaunaMatingHerdState {
    species: WildlifeSpeciesId,
    active_counts: FaunaHerdActiveCounts,
    capacity: FaunaHerdCapacity,
    habitat: GridRect,
    water_access: GridRect,
}

impl FaunaMatingHerdState {
    pub const fn new(
        species: WildlifeSpeciesId,
        active_counts: FaunaHerdActiveCounts,
        capacity: FaunaHerdCapacity,
        habitat: GridRect,
        water_access: GridRect,
    ) -> Self {
        Self {
            species,
            active_counts,
            capacity,
            habitat,
            water_access,
        }
    }

    pub fn from_herd(herd: &FaunaHerd, active_counts: FaunaHerdActiveCounts) -> Self {
        Self::new(
            herd.species(),
            active_counts,
            herd.capacity(),
            herd.habitat(),
            herd.water_access(),
        )
    }

    pub const fn with_species(mut self, species: WildlifeSpeciesId) -> Self {
        self.species = species;
        self
    }

    pub const fn with_active_counts(mut self, active_counts: FaunaHerdActiveCounts) -> Self {
        self.active_counts = active_counts;
        self
    }

    pub const fn with_capacity(mut self, capacity: FaunaHerdCapacity) -> Self {
        self.capacity = capacity;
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
}

pub fn fauna_mating_eligibility(
    candidate: FaunaMatingCandidate,
    herd: FaunaMatingHerdState,
    reproduction_profile: Option<WildlifeReproductionProfile>,
) -> FaunaMatingEligibility {
    if candidate.life_state != LifeState::Alive {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::FemaleNotAlive);
    }
    if candidate.sex != LivingSex::Female {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::FemaleNotFemale);
    }
    if candidate.maturity_stage != LivingMaturityStage::Adult {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::FemaleNotAdult);
    }
    if candidate.pregnant {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::AlreadyPregnant);
    }
    let Some(reproduction_profile) = reproduction_profile else {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::MissingReproductionProfile);
    };
    if !reproduction_profile.enabled() {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::ReproductionDisabled);
    }
    if herd.species != candidate.species {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::HerdSpeciesMismatch);
    }
    if herd.active_counts.adult_males() == 0 {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::NoAdultMaleInHerd);
    }
    if !candidate.birth_cooldown_elapsed() {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::BirthCooldownActive);
    }
    if herd.active_counts.total_active_members() >= usize::from(herd.capacity.target_population()) {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::HerdAtCapacity);
    }
    if !is_valid_reproduction_area(herd.habitat) {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::InvalidHabitat);
    }
    if !is_valid_reproduction_area(herd.water_access) {
        return FaunaMatingEligibility::Blocked(FaunaMatingBlocker::InvalidWaterAccess);
    }

    FaunaMatingEligibility::Eligible
}

const fn is_valid_reproduction_area(area: GridRect) -> bool {
    area.size.x > 0 && area.size.y > 0
}

#[derive(QueryData)]
struct ActiveFaunaMemberQuery {
    entity: Entity,
    species: &'static WildlifeSpeciesId,
    belongs_to: &'static BelongsToHerd,
    wildlife: Has<Wildlife>,
    carcass: Has<Carcass>,
    life_state: Option<&'static LifeState>,
    sex: Option<&'static LivingSex>,
    maturity: Option<&'static LivingMaturityStage>,
    pregnant: Has<FaunaPregnancy>,
}

#[derive(QueryData)]
struct FemaleMatingQuery {
    entity: Entity,
    species: &'static WildlifeSpeciesId,
    belongs_to: &'static BelongsToHerd,
    carcass: Has<Carcass>,
    life_state: Option<&'static LifeState>,
    sex: Option<&'static LivingSex>,
    maturity: Option<&'static LivingMaturityStage>,
    pregnant: Has<FaunaPregnancy>,
    birth_cooldown: Option<&'static FaunaBirthCooldownTimer>,
}

#[derive(Debug, Default, Clone, Copy)]
struct ActiveHerdCountsBuilder {
    total_active_members: usize,
    adult_males: usize,
    adult_females: usize,
    juveniles: usize,
    pregnant_females: usize,
}

impl ActiveHerdCountsBuilder {
    fn record_member(
        &mut self,
        sex: Option<&LivingSex>,
        maturity: Option<&LivingMaturityStage>,
        pregnant: bool,
    ) {
        self.total_active_members += 1;
        match maturity.copied() {
            Some(LivingMaturityStage::Juvenile) => self.juveniles += 1,
            Some(LivingMaturityStage::Adult) => match sex.copied() {
                Some(LivingSex::Male) => self.adult_males += 1,
                Some(LivingSex::Female) => {
                    self.adult_females += 1;
                    if pregnant {
                        self.pregnant_females += 1;
                    }
                }
                None => {}
            },
            None => {}
        }
    }

    const fn counts(self) -> FaunaHerdActiveCounts {
        FaunaHerdActiveCounts::new(
            self.total_active_members,
            self.adult_males,
            self.adult_females,
            self.juveniles,
            self.pregnant_females,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MatingMale {
    entity: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CooldownInitialization {
    fauna: Entity,
    required: GameTimeDuration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PregnancyStart {
    mother: Entity,
    father: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
    gestation_duration: GameTimeDuration,
    birth_cooldown: GameTimeDuration,
    litter_seed: u64,
    offspring_sexes: Vec<LivingSex>,
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
struct FaunaGestationPendingStart;

#[derive(Debug, Clone, PartialEq, Eq)]
struct DueBirth {
    mother: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
    capacity: FaunaHerdCapacity,
    active_member_count: usize,
    litter_seed: u64,
    offspring_sexes: Vec<LivingSex>,
}

impl DueBirth {
    fn can_fit_with_reserved_offspring(&self, reserved_offspring: usize) -> bool {
        let occupied_after_reservations =
            self.active_member_count.saturating_add(reserved_offspring);
        occupied_after_reservations < usize::from(self.capacity.target_population())
            && occupied_after_reservations.saturating_add(self.offspring_sexes.len())
                <= usize::from(self.capacity.max_population())
    }
}

impl Plugin for WildlifeReproductionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<WildlifeReproductionRuntimeRequest>()
            .add_observer(on_removed_fauna_herd_membership_retarget_followers)
            .configure_sets(
                FixedUpdate,
                (
                    WildlifeReproductionSet::EligibilityCooldown,
                    WildlifeReproductionSet::Gestation,
                    WildlifeReproductionSet::Births,
                    WildlifeReproductionSet::Maturation,
                    WildlifeReproductionSet::RuntimeRequests,
                    WildlifeReproductionSet::FollowerTargets,
                )
                    .chain()
                    .in_set(GameplaySimulationSet::World),
            )
            .add_systems(
                FixedUpdate,
                (
                    advance_fauna_birth_cooldowns,
                    start_fauna_pregnancies_from_herd_males,
                )
                    .chain()
                    .in_set(WildlifeReproductionSet::EligibilityCooldown),
            )
            .add_systems(
                FixedUpdate,
                advance_fauna_gestations_and_queue_births
                    .in_set(WildlifeReproductionSet::Gestation),
            )
            .add_systems(
                FixedUpdate,
                advance_fauna_maturation_timers.in_set(WildlifeReproductionSet::Maturation),
            )
            .add_systems(
                FixedUpdate,
                (
                    process_wildlife_reproduction_runtime_requests,
                    ApplyDeferred,
                )
                    .chain()
                    .in_set(WildlifeReproductionSet::RuntimeRequests),
            )
            .add_systems(
                FixedUpdate,
                refresh_juvenile_predator_follow_targets
                    .in_set(WildlifeReproductionSet::FollowerTargets),
            );
    }
}

fn on_removed_fauna_herd_membership_retarget_followers(
    trigger: On<Remove, BelongsToHerd>,
    wildlife: Query<(), With<Wildlife>>,
    mut commands: Commands,
) {
    if wildlife.get(trigger.entity).is_ok() {
        commands.queue(retarget_invalid_juvenile_predator_follow_targets);
    }
}

fn advance_fauna_birth_cooldowns(
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
    mut cooldowns: Query<&mut FaunaBirthCooldownTimer>,
) {
    let delta = GameTimeDuration::from_real_duration(fixed_time.delta(), &game_time_config);
    if delta.is_zero() {
        return;
    }

    for mut cooldown in &mut cooldowns {
        if !cooldown.is_elapsed() {
            cooldown.advance(delta);
        }
    }
}

fn start_fauna_pregnancies_from_herd_males(
    mut commands: Commands,
    registry: Res<WildlifeSpeciesRegistry>,
    herds: Query<&FaunaHerd>,
    active_members: Query<ActiveFaunaMemberQuery>,
    females: Query<FemaleMatingQuery, With<Wildlife>>,
) {
    let (counts_by_herd, adult_males) = collect_active_mating_state(&active_members);
    let mut cooldown_initializations = Vec::new();
    let mut pregnancy_starts = Vec::new();

    for female in &females {
        if !is_active_herd_member(true, female.carcass, female.life_state) {
            continue;
        }

        let Some(herd) = herds.get(female.belongs_to.herd()).ok() else {
            continue;
        };
        let reproduction_profile = registry
            .try_definition(*female.species)
            .and_then(|definition| definition.reproduction());
        let counts = counts_by_herd
            .get(&female.belongs_to.herd())
            .copied()
            .unwrap_or_default()
            .counts();
        let candidate = FaunaMatingCandidate::new(
            *female.species,
            female.life_state.copied().unwrap_or(LifeState::Dead),
            female.sex.copied().unwrap_or(LivingSex::Male),
            female
                .maturity
                .copied()
                .unwrap_or(LivingMaturityStage::Juvenile),
        )
        .with_pregnancy(female.pregnant)
        .with_birth_cooldown(female.birth_cooldown.copied());
        let herd_state = FaunaMatingHerdState::from_herd(herd, counts);

        if fauna_mating_eligibility(candidate, herd_state, reproduction_profile)
            != FaunaMatingEligibility::Eligible
        {
            continue;
        }

        let Some(reproduction_profile) = reproduction_profile else {
            continue;
        };
        if female.birth_cooldown.is_none() {
            cooldown_initializations.push(CooldownInitialization {
                fauna: female.entity,
                required: reproduction_profile.birth_cooldown(),
            });
            continue;
        }

        let Some(father) =
            select_same_herd_father(&adult_males, female.belongs_to.herd(), *female.species)
        else {
            continue;
        };
        let litter_seed = deterministic_litter_seed(
            female.entity,
            father,
            female.belongs_to.herd(),
            *female.species,
        );

        pregnancy_starts.push(PregnancyStart {
            mother: female.entity,
            father,
            herd: female.belongs_to.herd(),
            species: *female.species,
            gestation_duration: reproduction_profile.gestation_duration(),
            birth_cooldown: reproduction_profile.birth_cooldown(),
            litter_seed,
            offspring_sexes: deterministic_offspring_sexes(reproduction_profile, litter_seed),
        });
    }

    cooldown_initializations.sort_by_key(|initialization| initialization.fauna.index());
    for initialization in cooldown_initializations {
        commands
            .entity(initialization.fauna)
            .insert(FaunaBirthCooldownTimer::new(initialization.required));
    }

    pregnancy_starts.sort_by_key(|start| start.mother.index());
    for start in pregnancy_starts {
        commands.entity(start.mother).insert((
            FaunaPregnancy::new(
                start.species,
                start.herd,
                start.mother,
                start.father,
                start.litter_seed,
                start.offspring_sexes,
            ),
            FaunaGestationTimer::new(start.gestation_duration),
            FaunaGestationPendingStart,
            FaunaBirthCooldownTimer::new(start.birth_cooldown),
        ));
    }
}

fn collect_active_mating_state(
    active_members: &Query<ActiveFaunaMemberQuery>,
) -> (HashMap<Entity, ActiveHerdCountsBuilder>, Vec<MatingMale>) {
    let mut counts_by_herd = HashMap::new();
    let mut adult_males = Vec::new();

    for member in active_members {
        if !is_active_herd_member(member.wildlife, member.carcass, member.life_state) {
            continue;
        }

        counts_by_herd
            .entry(member.belongs_to.herd())
            .or_insert_with(ActiveHerdCountsBuilder::default)
            .record_member(member.sex, member.maturity, member.pregnant);

        if member.sex == Some(&LivingSex::Male)
            && member.maturity == Some(&LivingMaturityStage::Adult)
        {
            adult_males.push(MatingMale {
                entity: member.entity,
                herd: member.belongs_to.herd(),
                species: *member.species,
            });
        }
    }

    adult_males.sort_by_key(|male| (male.herd.index(), male.species.raw(), male.entity.index()));
    (counts_by_herd, adult_males)
}

fn select_same_herd_father(
    adult_males: &[MatingMale],
    herd: Entity,
    species: WildlifeSpeciesId,
) -> Option<Entity> {
    adult_males
        .iter()
        .find(|male| male.herd == herd && male.species == species)
        .map(|male| male.entity)
}

fn deterministic_litter_seed(
    mother: Entity,
    father: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
) -> u64 {
    mix_litter_entropy(
        species.raw()
            ^ mother.to_bits().rotate_left(13)
            ^ father.to_bits().rotate_left(29)
            ^ herd.to_bits().rotate_left(47),
    )
}

fn deterministic_offspring_sexes(
    profile: WildlifeReproductionProfile,
    litter_seed: u64,
) -> Vec<LivingSex> {
    let litter_size = usize::from(profile.litter_size().min().max(1));
    (0..litter_size)
        .map(|index| deterministic_weighted_sex(profile.sex_ratio(), litter_seed, index))
        .collect()
}

fn deterministic_weighted_sex(
    sex_ratio: WildlifeSexRatio,
    litter_seed: u64,
    offspring_index: usize,
) -> LivingSex {
    let male_weight = u64::from(sex_ratio.male_weight());
    let female_weight = u64::from(sex_ratio.female_weight());
    let total_weight = male_weight.saturating_add(female_weight);
    if total_weight == 0 {
        return LivingSex::Female;
    }

    let roll = mix_litter_entropy(litter_seed ^ offspring_index as u64) % total_weight;
    if roll < male_weight {
        LivingSex::Male
    } else {
        LivingSex::Female
    }
}

const fn mix_litter_entropy(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58476d1ce4e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}

fn advance_fauna_gestations_and_queue_births(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
    herds: Query<&FaunaHerd>,
    active_members: Query<ActiveFaunaMemberQuery>,
    mut pregnancies: Query<(
        Entity,
        &FaunaPregnancy,
        &mut FaunaGestationTimer,
        Has<Wildlife>,
        Has<Carcass>,
        Option<&LifeState>,
        Option<&BelongsToHerd>,
        Has<FaunaGestationPendingStart>,
    )>,
    mut requests: MessageWriter<WildlifeReproductionRuntimeRequest>,
) {
    let delta = GameTimeDuration::from_real_duration(fixed_time.delta(), &game_time_config);
    let (counts_by_herd, _) = collect_active_mating_state(&active_members);
    let mut due_births = Vec::new();

    for (
        mother,
        pregnancy,
        mut gestation,
        wildlife,
        carcass,
        life_state,
        belongs_to,
        pending_start,
    ) in &mut pregnancies
    {
        if pregnancy.mother() != mother
            || belongs_to.is_none_or(|belongs_to| belongs_to.herd() != pregnancy.herd())
            || !is_active_herd_member(wildlife, carcass, life_state)
        {
            continue;
        }
        if pending_start {
            commands
                .entity(mother)
                .remove::<FaunaGestationPendingStart>();
            continue;
        }

        if !gestation.is_due() {
            gestation.advance(delta);
        }
        if !gestation.is_due() {
            continue;
        }

        let Some(herd) = herds.get(pregnancy.herd()).ok() else {
            continue;
        };
        if !herd.accepts_species(pregnancy.species()) {
            continue;
        }

        let active_counts = counts_by_herd
            .get(&pregnancy.herd())
            .copied()
            .unwrap_or_default()
            .counts();
        due_births.push(DueBirth {
            mother,
            herd: pregnancy.herd(),
            species: pregnancy.species(),
            capacity: herd.capacity(),
            active_member_count: active_counts.total_active_members(),
            litter_seed: pregnancy.litter_seed(),
            offspring_sexes: pregnancy.offspring_sexes().to_vec(),
        });
    }

    due_births.sort_by_key(|birth| birth.mother.index());
    let mut reserved_offspring_by_herd = HashMap::<Entity, usize>::new();
    for birth in due_births {
        let reserved_offspring = reserved_offspring_by_herd
            .get(&birth.herd)
            .copied()
            .unwrap_or_default();
        if !birth.can_fit_with_reserved_offspring(reserved_offspring) {
            continue;
        }

        reserved_offspring_by_herd.insert(
            birth.herd,
            reserved_offspring.saturating_add(birth.offspring_sexes.len()),
        );
        requests.write(WildlifeReproductionRuntimeRequest::SpawnOffspring {
            mother: birth.mother,
            herd: birth.herd,
            species: birth.species,
            litter_seed: birth.litter_seed,
            offspring_sexes: birth.offspring_sexes,
        });
        requests.write(WildlifeReproductionRuntimeRequest::ClearPregnancy {
            mother: birth.mother,
        });
    }
}

fn process_wildlife_reproduction_runtime_requests(
    mut requests: ResMut<Messages<WildlifeReproductionRuntimeRequest>>,
    mut commands: Commands,
) {
    let requests = requests.drain().collect::<Vec<_>>();
    if requests.is_empty() {
        return;
    }

    commands.queue(move |world: &mut World| {
        for request in requests {
            apply_wildlife_reproduction_runtime_request(world, request);
        }
    });
}

fn apply_wildlife_reproduction_runtime_request(
    world: &mut World,
    request: WildlifeReproductionRuntimeRequest,
) {
    match request {
        WildlifeReproductionRuntimeRequest::SpawnOffspring {
            mother,
            herd,
            species,
            litter_seed,
            offspring_sexes,
        } => {
            spawn_fauna_offspring(world, mother, herd, species, litter_seed, offspring_sexes);
        }
        WildlifeReproductionRuntimeRequest::MatureFauna { fauna } => {
            mature_fauna(world, fauna);
        }
        WildlifeReproductionRuntimeRequest::ClearPregnancy { mother } => {
            if let Ok(mut mother) = world.get_entity_mut(mother) {
                mother
                    .remove::<FaunaPregnancy>()
                    .remove::<FaunaGestationTimer>()
                    .remove::<FaunaGestationPendingStart>();
            }
        }
    }
}

fn advance_fauna_maturation_timers(
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
    mut maturations: Query<
        (
            Entity,
            &mut LivingMaturationTimer,
            Has<Carcass>,
            Option<&LifeState>,
            Option<&LivingMaturityStage>,
        ),
        With<Wildlife>,
    >,
    mut requests: MessageWriter<WildlifeReproductionRuntimeRequest>,
) {
    let delta = GameTimeDuration::from_real_duration(fixed_time.delta(), &game_time_config);

    for (fauna, mut maturation, carcass, life_state, maturity_stage) in &mut maturations {
        if maturity_stage != Some(&LivingMaturityStage::Juvenile)
            || !is_active_herd_member(true, carcass, life_state)
        {
            continue;
        }

        if !maturation.is_complete() {
            maturation.advance(delta);
        }
        if maturation.is_complete() {
            requests.write(WildlifeReproductionRuntimeRequest::MatureFauna { fauna });
        }
    }
}

fn mature_fauna(world: &mut World, fauna: Entity) {
    if !is_active_fauna(world, fauna)
        || world.get::<LivingMaturityStage>(fauna) != Some(&LivingMaturityStage::Juvenile)
    {
        return;
    }

    let adult_speed = world
        .get_resource::<AiMovementConfig>()
        .copied()
        .unwrap_or_default()
        .default_locomotion_speed;
    if let Ok(mut fauna) = world.get_entity_mut(fauna) {
        fauna.insert((
            LivingMaturityStage::Adult,
            NavigationLocomotion { speed: adult_speed },
        ));
        clear_fauna_activity_state(&mut fauna);
        fauna
            .remove::<LivingMaturationTimer>()
            .remove::<JuvenilePredatorFollowTarget>();
    }
}

fn spawn_fauna_offspring(
    world: &mut World,
    mother: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
    litter_seed: u64,
    offspring_sexes: Vec<LivingSex>,
) -> Vec<Entity> {
    if offspring_sexes.is_empty() || !is_active_mother_in_herd(world, mother, herd) {
        return Vec::new();
    }

    let Some(herd_state) = world.get::<FaunaHerd>(herd).cloned() else {
        return Vec::new();
    };
    if !herd_state.accepts_species(species) {
        return Vec::new();
    }

    let registry = world
        .get_resource::<WildlifeSpeciesRegistry>()
        .cloned()
        .unwrap_or_else(|| WildlifeSpeciesRegistry::shared().clone());
    let Some(reproduction_profile) = registry.reproduction_profile(species) else {
        return Vec::new();
    };
    if !reproduction_profile.enabled() {
        return Vec::new();
    }

    let movement_config = world
        .get_resource::<AiMovementConfig>()
        .copied()
        .unwrap_or_default();
    let navigation = active_navigation_grid(world);
    let habitat = herd_state.habitat();
    let water_access = herd_state.water_access();
    let preferred_position =
        preferred_offspring_position(world, mother, habitat, navigation.as_ref(), litter_seed);
    let mut occupied_positions = active_wildlife_positions(world, habitat, navigation.as_ref());
    let positions = offspring_spawn_positions(
        habitat,
        preferred_position,
        offspring_sexes.len(),
        &mut occupied_positions,
        navigation.as_ref(),
    );
    if positions.len() != offspring_sexes.len() {
        return Vec::new();
    }

    let parent = world.get::<ChildOf>(mother).map(ChildOf::parent);
    let carcass_drop =
        CarcassDrop::for_species_stage_in(&registry, species, Some(LivingMaturityStage::Juvenile));
    let movement_speed = movement_config.default_locomotion_speed
        * reproduction_profile.juvenile_movement_multiplier();
    let juvenile_follow_target = juvenile_predator_follow_target(world, mother, herd, species);
    let mut spawned = Vec::with_capacity(offspring_sexes.len());

    for (offspring_index, (sex, position)) in offspring_sexes
        .into_iter()
        .zip(positions.into_iter())
        .enumerate()
    {
        let world_position = world_position_for_grid_cell(navigation.as_ref(), position);
        let roam_state = FaunaRoamState::with_start_index(
            deterministic_roam_start_index(
                litter_seed,
                offspring_index,
                movement_config.fauna_roam_anchor_count,
            ),
            movement_config.fauna_roam_anchor_count,
        );
        let mut entity = world.spawn((
            Wildlife,
            NeutralOwnership,
            FaunaAgent,
            LivingAgent,
            species,
            BelongsToHerd::new(herd),
            sex,
        ));
        entity.insert((
            LivingMaturityStage::Juvenile,
            LivingMaturationTimer::new(reproduction_profile.juvenile_maturation_duration()),
            FaunaHabitat(habitat),
            FaunaWaterAccess(water_access),
            roam_state,
            position,
            PhysicalPosition(world_position),
            PreviousPhysicalPosition(world_position),
            NavigationLocomotion {
                speed: movement_speed,
            },
        ));
        if let Some(follow_target) = juvenile_follow_target {
            entity.insert(JuvenilePredatorFollowTarget::new(follow_target));
        }
        if let Some(parent) = parent {
            entity.insert(ChildOf(parent));
        }
        if let Some(carcass_drop) = carcass_drop {
            entity.insert(carcass_drop);
        }
        spawned.push(entity.id());
    }

    spawned
}

fn juvenile_predator_follow_target(
    world: &mut World,
    mother: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
) -> Option<Entity> {
    if !requires_juvenile_predator_follow_target(species, LivingMaturityStage::Juvenile) {
        return None;
    }

    if world.get::<WildlifeSpeciesId>(mother) == Some(&species)
        && world
            .get::<BelongsToHerd>(mother)
            .is_some_and(|belongs_to| belongs_to.herd() == herd)
        && is_active_adult_fauna_member(
            world.get::<Wildlife>(mother).is_some(),
            world.get::<Carcass>(mother).is_some(),
            world.get::<LifeState>(mother),
            world.get::<LivingMaturityStage>(mother),
        )
    {
        return Some(mother);
    }

    let mut adults = world.query::<(
        Entity,
        &WildlifeSpeciesId,
        &BelongsToHerd,
        Has<Wildlife>,
        Has<Carcass>,
        Option<&LifeState>,
        Option<&LivingMaturityStage>,
    )>();
    select_juvenile_predator_follow_adult(
        adults.iter(world).map(
            |(entity, candidate_species, belongs_to, wildlife, carcass, life_state, maturity)| {
                JuvenilePredatorFollowAdultCandidate {
                    entity,
                    herd: belongs_to.herd(),
                    species: *candidate_species,
                    maturity_stage: maturity.copied().unwrap_or(LivingMaturityStage::Juvenile),
                    active: is_active_adult_fauna_member(wildlife, carcass, life_state, maturity),
                }
            },
        ),
        herd,
        species,
        Some(mother),
    )
}

fn refresh_juvenile_predator_follow_targets(world: &mut World) {
    retarget_invalid_juvenile_predator_follow_targets(world);
}

fn retarget_invalid_juvenile_predator_follow_targets(world: &mut World) {
    let adult_candidates = {
        let mut adults = world.query::<(
            Entity,
            &WildlifeSpeciesId,
            &BelongsToHerd,
            Has<Wildlife>,
            Has<Carcass>,
            Option<&LifeState>,
            Option<&LivingMaturityStage>,
        )>();
        adults
            .iter(world)
            .map(
                |(entity, species, belongs_to, wildlife, carcass, life_state, maturity_stage)| {
                    JuvenilePredatorFollowAdultCandidate {
                        entity,
                        herd: belongs_to.herd(),
                        species: *species,
                        maturity_stage: maturity_stage
                            .copied()
                            .unwrap_or(LivingMaturityStage::Juvenile),
                        active: is_active_adult_fauna_member(
                            wildlife,
                            carcass,
                            life_state,
                            maturity_stage,
                        ),
                    }
                },
            )
            .collect::<Vec<_>>()
    };
    let updates = {
        let mut followers = world.query::<(
            Entity,
            &WildlifeSpeciesId,
            &BelongsToHerd,
            Option<&LivingMaturityStage>,
            Option<&JuvenilePredatorFollowTarget>,
            Has<Carcass>,
            Option<&LifeState>,
        )>();
        let mut updates = Vec::<(Entity, Option<Entity>)>::new();

        for (fauna, species, belongs_to, maturity_stage, follow_target, carcass, life_state) in
            followers.iter(world)
        {
            let maturity_stage = maturity_stage
                .copied()
                .unwrap_or(LivingMaturityStage::Adult);
            if !requires_juvenile_predator_follow_target(*species, maturity_stage)
                || !is_active_herd_member(true, carcass, life_state)
            {
                continue;
            }

            let herd = belongs_to.herd();
            if follow_target.is_some_and(|target| {
                is_valid_juvenile_predator_follow_target(
                    &adult_candidates,
                    herd,
                    *species,
                    target.adult(),
                )
            }) {
                continue;
            }

            let next_target = select_juvenile_predator_follow_adult(
                adult_candidates.iter().copied(),
                herd,
                *species,
                Some(fauna),
            );
            if next_target == follow_target.copied().map(|target| target.adult()) {
                continue;
            }
            updates.push((fauna, next_target));
        }

        updates
    };

    for (fauna, next_target) in updates {
        let Ok(mut entity) = world.get_entity_mut(fauna) else {
            continue;
        };
        clear_fauna_activity_state(&mut entity);
        if let Some(next_target) = next_target {
            entity.insert(JuvenilePredatorFollowTarget::new(next_target));
        } else {
            entity.remove::<JuvenilePredatorFollowTarget>();
        }
    }
}

fn is_valid_juvenile_predator_follow_target(
    adult_candidates: &[JuvenilePredatorFollowAdultCandidate],
    herd: Entity,
    species: WildlifeSpeciesId,
    target: Entity,
) -> bool {
    adult_candidates.iter().any(|candidate| {
        candidate.entity == target
            && candidate.herd == herd
            && candidate.species == species
            && candidate.active
            && candidate.maturity_stage == LivingMaturityStage::Adult
    })
}

fn clear_fauna_activity_state(fauna: &mut bevy::ecs::world::EntityWorldMut<'_>) {
    fauna
        .insert((CurrentIntention::Idle, MovementIntent::default()))
        .remove::<CurrentActivityPlan>()
        .remove::<MoveToTarget>()
        .remove::<NavigationRoute>();
}

fn is_active_mother_in_herd(world: &World, mother: Entity, herd: Entity) -> bool {
    world
        .get::<BelongsToHerd>(mother)
        .is_some_and(|belongs_to| belongs_to.herd() == herd && is_active_fauna(world, mother))
}

fn is_active_fauna(world: &World, fauna: Entity) -> bool {
    is_active_herd_member(
        world.get::<Wildlife>(fauna).is_some(),
        world.get::<Carcass>(fauna).is_some(),
        world.get::<LifeState>(fauna),
    )
}

fn active_navigation_grid(world: &mut World) -> Option<NavigationGrid> {
    let mut query = world.query_filtered::<&NavigationGrid, With<WorldMap>>();
    query.single(world).ok().cloned()
}

fn preferred_offspring_position(
    world: &World,
    mother: Entity,
    habitat: GridRect,
    navigation: Option<&NavigationGrid>,
    litter_seed: u64,
) -> GridPosition {
    if let Some(position) = world
        .get::<GridPosition>(mother)
        .copied()
        .filter(|position| habitat.contains(*position))
    {
        return position;
    }

    if let Some(position) = world
        .get::<PhysicalPosition>(mother)
        .and_then(|position| navigation.and_then(|navigation| navigation.world_to_cell(position.0)))
        .filter(|position| habitat.contains(*position))
    {
        return position;
    }

    deterministic_habitat_cell(habitat, litter_seed)
}

fn active_wildlife_positions(
    world: &mut World,
    habitat: GridRect,
    navigation: Option<&NavigationGrid>,
) -> HashSet<GridPosition> {
    let mut query = world.query::<(
        Option<&GridPosition>,
        Option<&PhysicalPosition>,
        Has<Wildlife>,
        Has<Carcass>,
        Option<&LifeState>,
    )>();

    query
        .iter(world)
        .filter_map(
            |(grid_position, physical_position, wildlife, carcass, life_state)| {
                if !is_active_herd_member(wildlife, carcass, life_state) {
                    return None;
                }

                grid_position
                    .copied()
                    .or_else(|| {
                        physical_position.and_then(|position| {
                            navigation.and_then(|navigation| navigation.world_to_cell(position.0))
                        })
                    })
                    .filter(|position| habitat.contains(*position))
            },
        )
        .collect()
}

fn offspring_spawn_positions(
    habitat: GridRect,
    preferred_position: GridPosition,
    count: usize,
    occupied_positions: &mut HashSet<GridPosition>,
    navigation: Option<&NavigationGrid>,
) -> Vec<GridPosition> {
    let mut candidates = habitat
        .iter_cells()
        .filter(|position| !occupied_positions.contains(position))
        .filter(|position| navigation.is_none_or(|navigation| navigation.is_walkable(*position)))
        .collect::<Vec<_>>();
    candidates.sort_by_key(|position| offspring_position_sort_key(*position, preferred_position));

    candidates
        .into_iter()
        .take(count)
        .inspect(|position| {
            occupied_positions.insert(*position);
        })
        .collect()
}

fn offspring_position_sort_key(
    position: GridPosition,
    preferred_position: GridPosition,
) -> (u32, u32, u32, i32, i32) {
    (
        position.manhattan_distance(preferred_position),
        position.0.y.abs_diff(preferred_position.0.y),
        position.0.x.abs_diff(preferred_position.0.x),
        position.0.y,
        position.0.x,
    )
}

fn deterministic_habitat_cell(habitat: GridRect, litter_seed: u64) -> GridPosition {
    let width = u64::from(habitat.size.x.max(1));
    let height = u64::from(habitat.size.y.max(1));
    let index = litter_seed % width.saturating_mul(height).max(1);
    let x_offset = i32::try_from(index % width).unwrap_or_default();
    let y_offset = i32::try_from(index / width).unwrap_or_default();
    GridPosition::new(
        habitat.min.x.saturating_add(x_offset),
        habitat.min.y.saturating_add(y_offset),
    )
}

fn deterministic_roam_start_index(
    litter_seed: u64,
    offspring_index: usize,
    anchor_count: u8,
) -> u8 {
    let safe_anchor_count = u64::from(anchor_count.max(1));
    u8::try_from(mix_litter_entropy(litter_seed ^ offspring_index as u64) % safe_anchor_count)
        .unwrap_or_default()
}

#[allow(clippy::cast_precision_loss)]
fn world_position_for_grid_cell(
    navigation: Option<&NavigationGrid>,
    position: GridPosition,
) -> Vec2 {
    navigation.map_or_else(
        || Vec2::new(position.0.x as f32 + 0.5, position.0.y as f32 + 0.5),
        |navigation| navigation.cell_center(position),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::ActivityPlanOwner;
    use crate::gameplay::testing::runtime::{
        RuntimeInvariantPolicy, TestAppBuilder, run_fixed_steps, step_driver_with_policy,
    };
    use crate::gameplay::world::NavigationPath;

    #[derive(Resource, Default, Debug, PartialEq, Eq)]
    struct ReproductionTrace(Vec<&'static str>);

    #[derive(Resource, Debug, Clone, Copy)]
    struct ControlledFauna(Entity);

    #[derive(Resource, Default, Debug, PartialEq, Eq)]
    struct BirthRequestTrace(Vec<WildlifeReproductionRuntimeRequest>);

    #[test]
    fn fauna_pregnancy_records_conception_context_and_litter_plan() {
        let mut world = World::new();
        let herd = world.spawn_empty().id();
        let mother = world.spawn_empty().id();
        let father = world.spawn_empty().id();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let pregnancy = FaunaPregnancy::new(
            species,
            herd,
            mother,
            father,
            42,
            vec![LivingSex::Female, LivingSex::Male],
        );

        assert_eq!(pregnancy.species(), species);
        assert_eq!(pregnancy.herd(), herd);
        assert_eq!(pregnancy.mother(), mother);
        assert_eq!(pregnancy.father(), father);
        assert_eq!(pregnancy.litter_seed(), 42);
        assert_eq!(pregnancy.expected_offspring_count(), 2);
        assert_eq!(
            pregnancy.offspring_sexes(),
            &[LivingSex::Female, LivingSex::Male]
        );
    }

    #[test]
    fn fauna_gestation_timer_tracks_progress_to_due() {
        let mut timer = FaunaGestationTimer::new(GameTimeDuration::from_hours(10))
            .with_elapsed(GameTimeDuration::from_hours(3));

        assert_eq!(timer.required(), GameTimeDuration::from_hours(10));
        assert_eq!(timer.accumulated(), GameTimeDuration::from_hours(3));
        assert_eq!(timer.remaining(), GameTimeDuration::from_hours(7));
        assert!(!timer.is_due());

        timer.advance(GameTimeDuration::from_hours(4));

        assert_eq!(timer.accumulated(), GameTimeDuration::from_hours(7));
        assert_eq!(timer.remaining(), GameTimeDuration::from_hours(3));
        assert!(!timer.is_due());

        timer.advance(GameTimeDuration::from_hours(8));

        assert_eq!(timer.accumulated(), GameTimeDuration::from_hours(10));
        assert_eq!(timer.remaining(), GameTimeDuration::from_hours(0));
        assert!(timer.is_due());
    }

    #[test]
    fn fauna_birth_cooldown_timer_tracks_elapsed_state() {
        let mut timer = FaunaBirthCooldownTimer::new(GameTimeDuration::from_hours(6))
            .with_elapsed(GameTimeDuration::from_hours(2));

        assert_eq!(timer.remaining(), GameTimeDuration::from_hours(4));
        assert!(!timer.is_elapsed());

        timer.advance(GameTimeDuration::from_hours(8));

        assert_eq!(timer.remaining(), GameTimeDuration::from_hours(0));
        assert!(timer.is_elapsed());
    }

    #[test]
    fn fauna_mating_eligibility_allows_ready_adult_females() {
        let (candidate, herd, profile) = eligible_mating_inputs();

        assert_eq!(
            fauna_mating_eligibility(candidate, herd, Some(profile)),
            FaunaMatingEligibility::Eligible
        );
    }

    #[test]
    fn fauna_mating_eligibility_reports_specific_blockers() {
        let (candidate, herd, profile) = eligible_mating_inputs();
        let other_species = WildlifeSpeciesId::from_authored_key("wild_pig");
        let incomplete_cooldown = FaunaBirthCooldownTimer::new(GameTimeDuration::from_hours(8))
            .with_elapsed(GameTimeDuration::from_hours(3));

        assert_blocked(
            FaunaMatingCandidate::new(
                candidate.species,
                LifeState::Dead,
                LivingSex::Female,
                LivingMaturityStage::Adult,
            ),
            herd,
            Some(profile),
            FaunaMatingBlocker::FemaleNotAlive,
        );
        assert_blocked(
            FaunaMatingCandidate::new(
                candidate.species,
                LifeState::Alive,
                LivingSex::Male,
                LivingMaturityStage::Adult,
            ),
            herd,
            Some(profile),
            FaunaMatingBlocker::FemaleNotFemale,
        );
        assert_blocked(
            FaunaMatingCandidate::new(
                candidate.species,
                LifeState::Alive,
                LivingSex::Female,
                LivingMaturityStage::Juvenile,
            ),
            herd,
            Some(profile),
            FaunaMatingBlocker::FemaleNotAdult,
        );
        assert_blocked(
            candidate.with_pregnancy(true),
            herd,
            Some(profile),
            FaunaMatingBlocker::AlreadyPregnant,
        );
        assert_blocked(
            candidate,
            herd,
            None,
            FaunaMatingBlocker::MissingReproductionProfile,
        );
        assert_blocked(
            candidate,
            herd,
            Some(test_reproduction_profile(false)),
            FaunaMatingBlocker::ReproductionDisabled,
        );
        assert_blocked(
            candidate,
            herd.with_species(other_species),
            Some(profile),
            FaunaMatingBlocker::HerdSpeciesMismatch,
        );
        assert_blocked(
            candidate,
            herd.with_active_counts(FaunaHerdActiveCounts::new(2, 0, 1, 1, 0)),
            Some(profile),
            FaunaMatingBlocker::NoAdultMaleInHerd,
        );
        assert_blocked(
            candidate.with_birth_cooldown(Some(incomplete_cooldown)),
            herd,
            Some(profile),
            FaunaMatingBlocker::BirthCooldownActive,
        );
        assert_blocked(
            candidate,
            herd.with_active_counts(FaunaHerdActiveCounts::new(4, 1, 2, 1, 0)),
            Some(profile),
            FaunaMatingBlocker::HerdAtCapacity,
        );
        assert_blocked(
            candidate,
            herd.with_habitat(GridRect::new(0, 0, 0, 4)),
            Some(profile),
            FaunaMatingBlocker::InvalidHabitat,
        );
        assert_blocked(
            candidate,
            herd.with_water_access(GridRect::new(0, 0, 4, 0)),
            Some(profile),
            FaunaMatingBlocker::InvalidWaterAccess,
        );
    }

    #[test]
    fn eligible_fauna_start_pregnancy_after_birth_cooldown() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "cooldown-herd", species, 3);
        let father = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let mother = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Female);

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert!(app.world().get::<FaunaBirthCooldownTimer>(mother).is_some());
        assert!(app.world().get::<FaunaPregnancy>(mother).is_none());

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        let pregnancy = app
            .world()
            .get::<FaunaPregnancy>(mother)
            .expect("female should become pregnant after cooldown elapses");
        assert_eq!(pregnancy.mother(), mother);
        assert_eq!(pregnancy.father(), father);
        assert_eq!(pregnancy.herd(), herd);
        assert_eq!(pregnancy.species(), species);
        assert!(app.world().get::<FaunaGestationTimer>(mother).is_some());
        assert_eq!(wildlife_count(app.world_mut()), 2);
    }

    #[test]
    fn blocked_herds_do_not_start_pregnancy() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "full-herd", species, 2);
        spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let mother = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Female);
        let birth_cooldown = WildlifeSpeciesRegistry::shared()
            .reproduction_profile(species)
            .expect("deer should define reproduction")
            .birth_cooldown();
        app.world_mut()
            .entity_mut(mother)
            .insert(FaunaBirthCooldownTimer::new(birth_cooldown).with_elapsed(birth_cooldown));

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert!(app.world().get::<FaunaPregnancy>(mother).is_none());
        assert_eq!(wildlife_count(app.world_mut()), 2);
    }

    #[test]
    fn fauna_reproduction_status_reports_counts_capacity_and_blocker() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "status-full-herd", species, 2);
        spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let mother = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Female);
        let birth_cooldown = WildlifeSpeciesRegistry::shared()
            .reproduction_profile(species)
            .expect("deer should define reproduction")
            .birth_cooldown();
        app.world_mut()
            .entity_mut(mother)
            .insert(FaunaBirthCooldownTimer::new(birth_cooldown).with_elapsed(birth_cooldown));

        let status = collect_fauna_reproduction_status(app.world_mut(), herd)
            .expect("herd status should be available");

        assert_eq!(status.herd, herd);
        assert_eq!(status.herd_key, "status-full-herd");
        assert_eq!(status.species, species);
        assert_eq!(status.active_counts.total_active_members(), 2);
        assert_eq!(status.active_counts.adult_males(), 1);
        assert_eq!(status.active_counts.adult_females(), 1);
        assert_eq!(status.pregnancy_count, 0);
        assert_eq!(status.juvenile_count, 0);
        assert_eq!(status.capacity.target_population(), 2);
        assert_eq!(status.capacity.max_population(), 2);
        assert_eq!(
            status.recent_blocker,
            Some(FaunaMatingBlocker::HerdAtCapacity)
        );

        let statuses = collect_fauna_reproduction_statuses(app.world_mut());
        assert_eq!(statuses, vec![status]);
    }

    #[test]
    fn fauna_reproduction_status_reports_pregnancy_and_juvenile_counts() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "status-young-herd", species, 6);
        let (mother, _) = spawn_pregnant_test_fauna(
            app.world_mut(),
            herd,
            species,
            FaunaGestationTimer::new(GameTimeDuration::from_hours(8)),
            vec![LivingSex::Female],
        );
        spawn_test_juvenile_fauna(
            app.world_mut(),
            herd,
            species,
            LivingSex::Female,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(8)),
        );

        let status = collect_fauna_reproduction_status(app.world_mut(), herd)
            .expect("herd status should be available");

        assert_eq!(status.active_counts.total_active_members(), 3);
        assert_eq!(status.pregnancy_count, 1);
        assert_eq!(status.juvenile_count, 1);
        assert_eq!(
            status.recent_blocker,
            Some(FaunaMatingBlocker::AlreadyPregnant)
        );
        assert!(app.world().get::<FaunaPregnancy>(mother).is_some());
    }

    #[test]
    fn father_selection_is_deterministic() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "deterministic-father-herd", species, 4);
        let first_father = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let second_father = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let mother = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Female);
        let birth_cooldown = WildlifeSpeciesRegistry::shared()
            .reproduction_profile(species)
            .expect("deer should define reproduction")
            .birth_cooldown();
        app.world_mut()
            .entity_mut(mother)
            .insert(FaunaBirthCooldownTimer::new(birth_cooldown).with_elapsed(birth_cooldown));

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        let pregnancy = app
            .world()
            .get::<FaunaPregnancy>(mother)
            .expect("female should become pregnant");
        assert_eq!(pregnancy.father(), first_father);
        assert_ne!(pregnancy.father(), second_father);
    }

    #[test]
    fn fauna_gestation_advances_without_birth_before_due() {
        let mut app = reproduction_recording_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "progress-herd", species, 4);
        let (mother, _) = spawn_pregnant_test_fauna(
            app.world_mut(),
            herd,
            species,
            FaunaGestationTimer::new(GameTimeDuration::from_hours(8))
                .with_elapsed(GameTimeDuration::from_hours(2)),
            vec![LivingSex::Female],
        );
        let delta = GameTimeDuration::from_hours(1);

        run_fixed_steps(
            &mut app,
            1,
            delta.to_real_duration(&TestAppBuilder::default_test_game_time_config()),
        );

        let gestation = app
            .world()
            .get::<FaunaGestationTimer>(mother)
            .expect("pregnancy should remain before due time");
        assert_eq!(gestation.accumulated(), GameTimeDuration::from_hours(3));
        assert!(app.world().get::<FaunaPregnancy>(mother).is_some());
        assert!(app.world().resource::<BirthRequestTrace>().0.is_empty());
    }

    #[test]
    fn due_fauna_gestation_queues_birth_and_clears_pregnancy() {
        let mut app = reproduction_recording_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "birth-herd", species, 4);
        let litter_seed = 77;
        let offspring_sexes = vec![LivingSex::Female, LivingSex::Male];
        let (mother, father) = spawn_pregnant_test_fauna_with_seed(
            app.world_mut(),
            herd,
            species,
            FaunaGestationTimer::new(GameTimeDuration::from_hours(8))
                .with_elapsed(GameTimeDuration::from_hours(8)),
            litter_seed,
            offspring_sexes.clone(),
        );

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert_eq!(
            app.world().resource::<BirthRequestTrace>().0,
            vec![
                WildlifeReproductionRuntimeRequest::SpawnOffspring {
                    mother,
                    herd,
                    species,
                    litter_seed,
                    offspring_sexes,
                },
                WildlifeReproductionRuntimeRequest::ClearPregnancy { mother },
            ]
        );
        assert!(app.world().get::<FaunaPregnancy>(mother).is_none());
        assert!(app.world().get::<FaunaGestationTimer>(mother).is_none());
        assert!(
            app.world()
                .resource::<Messages<WildlifeReproductionRuntimeRequest>>()
                .is_empty()
        );
        assert_eq!(wildlife_count(app.world_mut()), 4);

        let offspring = collect_offspring(app.world_mut(), &[mother, father]);
        assert_eq!(offspring.len(), 2);
        assert_eq!(offspring[0].1, LivingSex::Female);
        assert_eq!(offspring[1].1, LivingSex::Male);
        for (offspring, sex, _position) in offspring {
            assert_juvenile_offspring(app.world(), offspring, herd, species, sex);
        }
    }

    #[test]
    fn newborn_wolf_cubs_follow_their_mother() {
        let mut world = World::new();
        world.init_resource::<WildlifeSpeciesRegistry>();
        let species = WildlifeSpeciesId::from_authored_key("wolf");
        let herd = spawn_test_herd(&mut world, "wolf-birth-herd", species, 6);
        let mother = spawn_test_fauna(&mut world, herd, species, LivingSex::Female);
        let father = spawn_test_fauna(&mut world, herd, species, LivingSex::Male);

        let spawned = spawn_fauna_offspring(
            &mut world,
            mother,
            herd,
            species,
            777,
            vec![LivingSex::Male, LivingSex::Female],
        );

        assert_eq!(spawned.len(), 2);
        for cub in spawned {
            assert_eq!(
                world
                    .get::<JuvenilePredatorFollowTarget>(cub)
                    .map(|target| target.adult()),
                Some(mother)
            );
        }
        assert_eq!(
            world
                .get::<JuvenilePredatorFollowTarget>(father)
                .map(|target| target.adult()),
            None
        );
    }

    #[test]
    fn offspring_spawn_as_juvenile_living_fauna_on_nearest_free_cells() {
        let mut world = World::new();
        world.init_resource::<WildlifeSpeciesRegistry>();
        let mut navigation = NavigationGrid::new(UVec2::new(5, 5), 1);
        navigation.apply_dynamic_cells(
            &[GridPosition::new(0, 1)],
            crate::gameplay::world::DynamicBlocker::Building,
        );
        world.spawn((WorldMap, navigation));

        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(&mut world, "positioned-birth-herd", species, 6);
        let mother = spawn_test_fauna_at(
            &mut world,
            herd,
            species,
            LivingSex::Female,
            GridPosition::new(1, 1),
        );
        let father = spawn_test_fauna_at(
            &mut world,
            herd,
            species,
            LivingSex::Male,
            GridPosition::new(2, 1),
        );

        let spawned = spawn_fauna_offspring(
            &mut world,
            mother,
            herd,
            species,
            123,
            vec![LivingSex::Male, LivingSex::Female],
        );

        assert_eq!(spawned.len(), 2);
        let offspring = collect_offspring(&mut world, &[mother, father]);
        assert_eq!(
            offspring,
            vec![
                (spawned[0], LivingSex::Male, GridPosition::new(1, 0)),
                (spawned[1], LivingSex::Female, GridPosition::new(1, 2)),
            ]
        );

        let navigation = active_navigation_grid(&mut world).expect("navigation grid should exist");
        for (offspring, sex, position) in offspring {
            assert_juvenile_offspring(&world, offspring, herd, species, sex);
            assert_eq!(
                world.get::<PhysicalPosition>(offspring),
                Some(&PhysicalPosition(navigation.cell_center(position)))
            );
            assert_eq!(
                world.get::<PreviousPhysicalPosition>(offspring),
                Some(&PreviousPhysicalPosition(navigation.cell_center(position)))
            );
            assert!(navigation.is_walkable(position));
        }
    }

    #[test]
    fn juvenile_fauna_maturation_advances_without_promoting_before_due() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "maturation-progress-herd", species, 4);
        let juvenile = spawn_test_juvenile_fauna(
            app.world_mut(),
            herd,
            species,
            LivingSex::Female,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(8))
                .with_elapsed(GameTimeDuration::from_hours(2)),
        );
        let delta = GameTimeDuration::from_hours(1);

        run_fixed_steps(
            &mut app,
            1,
            delta.to_real_duration(&TestAppBuilder::default_test_game_time_config()),
        );

        let maturation = app
            .world()
            .get::<LivingMaturationTimer>(juvenile)
            .expect("juvenile should keep maturation before due");
        assert_eq!(maturation.accumulated(), GameTimeDuration::from_hours(3));
        assert_eq!(
            app.world().get::<LivingMaturityStage>(juvenile),
            Some(&LivingMaturityStage::Juvenile)
        );
    }

    #[test]
    fn due_juvenile_fauna_maturation_promotes_to_adult_and_clears_juvenile_state() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("wolf");
        let herd = spawn_test_herd(app.world_mut(), "maturation-due-herd", species, 4);
        let adult = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let juvenile = spawn_test_juvenile_fauna(
            app.world_mut(),
            herd,
            species,
            LivingSex::Female,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(8))
                .with_elapsed(GameTimeDuration::from_hours(8)),
        );
        let route = NavigationRoute::from_path(
            &NavigationPath::from_cells(vec![GridPosition::new(0, 0), GridPosition::new(0, 1)], 10),
            1,
        );
        app.world_mut().entity_mut(juvenile).insert((
            CurrentIntention::Roam,
            MovementIntent {
                destination: Some(Vec3::new(0.0, 0.0, 1.0)),
                desired_speed: 1.0,
            },
            CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new()),
            MoveToTarget::default(),
            route,
            JuvenilePredatorFollowTarget::new(adult),
        ));

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        let entity = app.world().entity(juvenile);
        assert_eq!(
            entity.get::<LivingMaturityStage>(),
            Some(&LivingMaturityStage::Adult)
        );
        assert_eq!(
            entity.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert_eq!(
            entity.get::<MovementIntent>(),
            Some(&MovementIntent::default())
        );
        assert_eq!(
            entity
                .get::<NavigationLocomotion>()
                .map(|locomotion| locomotion.speed),
            Some(AiMovementConfig::default().default_locomotion_speed)
        );
        assert!(!entity.contains::<LivingMaturationTimer>());
        assert!(!entity.contains::<JuvenilePredatorFollowTarget>());
        assert!(!entity.contains::<CurrentActivityPlan>());
        assert!(!entity.contains::<MoveToTarget>());
        assert!(!entity.contains::<NavigationRoute>());
    }

    #[test]
    fn missing_followed_adult_retargets_wolf_cubs_to_another_same_herd_adult() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("wolf");
        let herd = spawn_test_herd(app.world_mut(), "retargeted-wolf-pack", species, 5);
        let followed = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Female);
        let replacement = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let cub = spawn_test_juvenile_fauna(
            app.world_mut(),
            herd,
            species,
            LivingSex::Female,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(8)),
        );
        app.world_mut()
            .entity_mut(cub)
            .insert(JuvenilePredatorFollowTarget::new(followed))
            .insert((
                CurrentIntention::Roam,
                MovementIntent {
                    destination: Some(Vec3::new(3.0, 0.0, 2.0)),
                    desired_speed: 1.0,
                },
                CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new()),
                MoveToTarget::default(),
            ));
        assert_eq!(
            app.world()
                .get::<JuvenilePredatorFollowTarget>(cub)
                .map(|target| target.adult()),
            Some(followed)
        );
        app.world_mut()
            .entity_mut(followed)
            .insert(LifeState::Dead)
            .remove::<BelongsToHerd>();
        let delta = GameTimeDuration::from_hours(1)
            .to_real_duration(&TestAppBuilder::default_test_game_time_config());

        run_fixed_steps(&mut app, 1, delta);

        let cub_entity = app.world().entity(cub);
        assert_eq!(
            cub_entity.get::<LivingMaturityStage>(),
            Some(&LivingMaturityStage::Juvenile)
        );
        assert_eq!(
            cub_entity
                .get::<JuvenilePredatorFollowTarget>()
                .map(|target| target.adult()),
            Some(replacement)
        );
        assert_eq!(
            cub_entity.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert_eq!(
            cub_entity.get::<MovementIntent>(),
            Some(&MovementIntent::default())
        );
        assert!(!cub_entity.contains::<CurrentActivityPlan>());
        assert!(!cub_entity.contains::<MoveToTarget>());
    }

    #[test]
    fn missing_followed_adult_clears_wolf_cub_target_when_no_replacement_exists() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("wolf");
        let herd = spawn_test_herd(app.world_mut(), "cleared-wolf-pack", species, 4);
        let followed = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Female);
        let cub = spawn_test_juvenile_fauna(
            app.world_mut(),
            herd,
            species,
            LivingSex::Male,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(8)),
        );
        app.world_mut()
            .entity_mut(cub)
            .insert(JuvenilePredatorFollowTarget::new(followed))
            .insert((
                CurrentIntention::Roam,
                MovementIntent {
                    destination: Some(Vec3::new(1.0, 0.0, 4.0)),
                    desired_speed: 1.0,
                },
                CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new()),
                MoveToTarget::default(),
                NavigationRoute::from_path(
                    &NavigationPath::from_cells(
                        vec![GridPosition::new(0, 0), GridPosition::new(0, 1)],
                        10,
                    ),
                    1,
                ),
            ));
        app.world_mut().despawn(followed);
        let delta = GameTimeDuration::from_hours(1)
            .to_real_duration(&TestAppBuilder::default_test_game_time_config());

        run_fixed_steps(&mut app, 1, delta);

        let cub_entity = app.world().entity(cub);
        assert_eq!(
            cub_entity.get::<LivingMaturityStage>(),
            Some(&LivingMaturityStage::Juvenile)
        );
        assert!(!cub_entity.contains::<JuvenilePredatorFollowTarget>());
        assert_eq!(
            cub_entity.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert_eq!(
            cub_entity.get::<MovementIntent>(),
            Some(&MovementIntent::default())
        );
        assert!(!cub_entity.contains::<CurrentActivityPlan>());
        assert!(!cub_entity.contains::<MoveToTarget>());
        assert!(!cub_entity.contains::<NavigationRoute>());
    }

    #[test]
    fn matured_fauna_can_enter_the_reproduction_pool() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "mature-reproduction-herd", species, 4);
        let father = spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        let juvenile = spawn_test_juvenile_fauna(
            app.world_mut(),
            herd,
            species,
            LivingSex::Female,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(8))
                .with_elapsed(GameTimeDuration::from_hours(8)),
        );
        let birth_cooldown = WildlifeSpeciesRegistry::shared()
            .reproduction_profile(species)
            .expect("deer should define reproduction")
            .birth_cooldown();
        app.world_mut()
            .entity_mut(juvenile)
            .insert(FaunaBirthCooldownTimer::new(birth_cooldown).with_elapsed(birth_cooldown));

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert_eq!(
            app.world().get::<LivingMaturityStage>(juvenile),
            Some(&LivingMaturityStage::Adult)
        );
        assert!(app.world().get::<FaunaPregnancy>(juvenile).is_none());

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        let pregnancy = app
            .world()
            .get::<FaunaPregnancy>(juvenile)
            .expect("matured female should become eligible for pregnancy");
        assert_eq!(pregnancy.father(), father);
        assert_eq!(pregnancy.mother(), juvenile);
    }

    #[test]
    fn due_fauna_gestation_does_not_birth_from_dead_mother() {
        let mut app = reproduction_recording_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "dead-mother-herd", species, 4);
        let (mother, _) = spawn_pregnant_test_fauna(
            app.world_mut(),
            herd,
            species,
            FaunaGestationTimer::new(GameTimeDuration::from_hours(8))
                .with_elapsed(GameTimeDuration::from_hours(8)),
            vec![LivingSex::Female],
        );
        app.world_mut()
            .entity_mut(mother)
            .insert(LifeState::Dead)
            .remove::<BelongsToHerd>();

        step_driver_with_policy(&mut app, RuntimeInvariantPolicy::Ignore)
            .run_fixed_steps(1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert!(app.world().resource::<BirthRequestTrace>().0.is_empty());
        assert!(app.world().get::<FaunaPregnancy>(mother).is_some());
        assert!(app.world().get::<FaunaGestationTimer>(mother).is_some());
    }

    #[test]
    fn due_fauna_gestation_respects_herd_capacity_at_birth_time() {
        let mut app = reproduction_recording_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "blocked-birth-herd", species, 2);
        let (mother, _) = spawn_pregnant_test_fauna(
            app.world_mut(),
            herd,
            species,
            FaunaGestationTimer::new(GameTimeDuration::from_hours(8))
                .with_elapsed(GameTimeDuration::from_hours(8)),
            vec![LivingSex::Female],
        );

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert!(app.world().resource::<BirthRequestTrace>().0.is_empty());
        assert!(app.world().get::<FaunaPregnancy>(mother).is_some());
        assert!(
            app.world()
                .get::<FaunaGestationTimer>(mother)
                .expect("blocked pregnancy should remain due")
                .is_due()
        );
    }

    #[test]
    fn herd_population_stabilizes_at_target_capacity() {
        let mut app = reproduction_test_app();
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let herd = spawn_test_herd(app.world_mut(), "balanced-herd", species, 4);
        spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Male);
        spawn_test_fauna(app.world_mut(), herd, species, LivingSex::Female);
        let lifecycle_step = GameTimeDuration::from_hours(6000)
            .to_real_duration(&TestAppBuilder::default_test_game_time_config());

        run_fixed_steps(&mut app, 10, lifecycle_step);

        assert_eq!(active_herd_member_count(app.world_mut(), herd), 4);
        assert_eq!(pregnant_fauna_count(app.world_mut()), 0);

        run_fixed_steps(&mut app, 6, lifecycle_step);

        assert_eq!(active_herd_member_count(app.world_mut(), herd), 4);
        assert_eq!(pregnant_fauna_count(app.world_mut()), 0);
    }

    fn eligible_mating_inputs() -> (
        FaunaMatingCandidate,
        FaunaMatingHerdState,
        WildlifeReproductionProfile,
    ) {
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let candidate = FaunaMatingCandidate::new(
            species,
            LifeState::Alive,
            LivingSex::Female,
            LivingMaturityStage::Adult,
        );
        let herd = FaunaMatingHerdState::new(
            species,
            FaunaHerdActiveCounts::new(2, 1, 1, 0, 0),
            FaunaHerdCapacity::new(3, 4),
            GridRect::new(0, 0, 4, 4),
            GridRect::new(0, 3, 4, 1),
        );

        (candidate, herd, test_reproduction_profile(true))
    }

    fn assert_blocked(
        candidate: FaunaMatingCandidate,
        herd: FaunaMatingHerdState,
        profile: Option<WildlifeReproductionProfile>,
        expected: FaunaMatingBlocker,
    ) {
        assert_eq!(
            fauna_mating_eligibility(candidate, herd, profile),
            FaunaMatingEligibility::Blocked(expected)
        );
    }

    fn test_reproduction_profile(enabled: bool) -> WildlifeReproductionProfile {
        WildlifeReproductionProfile {
            enabled,
            gestation_duration: GameTimeDuration::from_hours(8),
            birth_cooldown: GameTimeDuration::from_hours(12),
            juvenile_maturation_duration: GameTimeDuration::from_hours(16),
            litter_size: super::super::WildlifeLitterSizeRange { min: 1, max: 2 },
            sex_ratio: super::super::WildlifeSexRatio {
                male_weight: 1,
                female_weight: 1,
            },
            juvenile_movement_multiplier: 0.75,
            juvenile_scale_multiplier: 0.6,
            stage_hunt_policy: super::super::WildlifeStageHuntPolicy {
                juvenile: super::super::WildlifeStageHuntProfile {
                    huntable: false,
                    yield_multiplier: 0.5,
                },
                adult: super::super::WildlifeStageHuntProfile {
                    huntable: true,
                    yield_multiplier: 1.0,
                },
            },
            capacity_hints: super::super::WildlifeCarryingCapacityHints {
                target_population: 3,
                max_population: 4,
            },
        }
    }

    fn reproduction_test_app() -> App {
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .configure_app(crate::gameplay::configure_gameplay_schedule)
            .with_plugins(WildlifeReproductionPlugin)
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .build();
        app.init_resource::<WildlifeSpeciesRegistry>();
        app
    }

    fn reproduction_recording_app() -> App {
        let mut app = reproduction_test_app();
        app.init_resource::<BirthRequestTrace>().add_systems(
            FixedUpdate,
            record_birth_requests.in_set(WildlifeReproductionSet::Births),
        );
        app
    }

    fn spawn_test_herd(
        world: &mut World,
        key: &str,
        species: WildlifeSpeciesId,
        target_population: u16,
    ) -> Entity {
        world
            .spawn(FaunaHerd::new(
                key,
                species,
                GridRect::new(0, 0, 4, 4),
                GridRect::new(0, 3, 4, 1),
                FaunaHerdCapacity::new(target_population, target_population),
            ))
            .id()
    }

    fn spawn_test_fauna(
        world: &mut World,
        herd: Entity,
        species: WildlifeSpeciesId,
        sex: LivingSex,
    ) -> Entity {
        world
            .spawn((
                Wildlife,
                species,
                BelongsToHerd::new(herd),
                LifeState::Alive,
                sex,
                LivingMaturityStage::Adult,
            ))
            .id()
    }

    fn spawn_test_fauna_at(
        world: &mut World,
        herd: Entity,
        species: WildlifeSpeciesId,
        sex: LivingSex,
        position: GridPosition,
    ) -> Entity {
        let navigation = active_navigation_grid(world);
        let world_position = world_position_for_grid_cell(navigation.as_ref(), position);
        world
            .spawn((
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

    fn spawn_test_juvenile_fauna(
        world: &mut World,
        herd: Entity,
        species: WildlifeSpeciesId,
        sex: LivingSex,
        maturation: LivingMaturationTimer,
    ) -> Entity {
        let profile = world
            .resource::<WildlifeSpeciesRegistry>()
            .reproduction_profile(species)
            .expect("test species should define reproduction");
        world
            .spawn((
                Wildlife,
                species,
                BelongsToHerd::new(herd),
                LifeState::Alive,
                sex,
                LivingMaturityStage::Juvenile,
                maturation,
                NavigationLocomotion {
                    speed: AiMovementConfig::default().default_locomotion_speed
                        * profile.juvenile_movement_multiplier(),
                },
            ))
            .id()
    }

    fn collect_offspring(
        world: &mut World,
        parents: &[Entity],
    ) -> Vec<(Entity, LivingSex, GridPosition)> {
        let mut query = world.query_filtered::<
            (Entity, &LivingSex, &GridPosition),
            (With<Wildlife>, With<LivingMaturationTimer>),
        >();
        let mut offspring = query
            .iter(world)
            .filter(|(entity, _, _)| !parents.contains(entity))
            .map(|(entity, sex, position)| (entity, *sex, *position))
            .collect::<Vec<_>>();
        offspring.sort_by_key(|(entity, _, _)| entity.index());
        offspring
    }

    fn assert_juvenile_offspring(
        world: &World,
        offspring: Entity,
        herd: Entity,
        species: WildlifeSpeciesId,
        sex: LivingSex,
    ) {
        let entity = world.entity(offspring);
        let profile = world
            .resource::<WildlifeSpeciesRegistry>()
            .reproduction_profile(species)
            .expect("test species should define reproduction");

        assert!(entity.contains::<Wildlife>());
        assert!(entity.contains::<NeutralOwnership>());
        assert!(entity.contains::<FaunaAgent>());
        assert!(entity.contains::<LivingAgent>());
        assert_eq!(entity.get::<LifeState>(), Some(&LifeState::Alive));
        assert_eq!(entity.get::<WildlifeSpeciesId>(), Some(&species));
        assert_eq!(entity.get::<LivingSex>(), Some(&sex));
        assert_eq!(
            entity.get::<LivingMaturityStage>(),
            Some(&LivingMaturityStage::Juvenile)
        );
        assert_eq!(
            entity
                .get::<BelongsToHerd>()
                .map(|belongs_to| belongs_to.herd()),
            Some(herd)
        );
        assert_eq!(
            entity.get::<FaunaHabitat>(),
            Some(&FaunaHabitat(GridRect::new(0, 0, 4, 4)))
        );
        assert_eq!(
            entity.get::<FaunaWaterAccess>(),
            Some(&FaunaWaterAccess(GridRect::new(0, 3, 4, 1)))
        );
        assert_eq!(
            entity
                .get::<LivingMaturationTimer>()
                .map(|timer| timer.required()),
            Some(profile.juvenile_maturation_duration())
        );
        assert_eq!(
            entity
                .get::<NavigationLocomotion>()
                .map(|locomotion| locomotion.speed),
            Some(
                AiMovementConfig::default().default_locomotion_speed
                    * profile.juvenile_movement_multiplier()
            )
        );
        assert!(entity.contains::<FaunaRoamState>());
    }

    fn spawn_pregnant_test_fauna(
        world: &mut World,
        herd: Entity,
        species: WildlifeSpeciesId,
        gestation: FaunaGestationTimer,
        offspring_sexes: Vec<LivingSex>,
    ) -> (Entity, Entity) {
        spawn_pregnant_test_fauna_with_seed(world, herd, species, gestation, 42, offspring_sexes)
    }

    fn spawn_pregnant_test_fauna_with_seed(
        world: &mut World,
        herd: Entity,
        species: WildlifeSpeciesId,
        gestation: FaunaGestationTimer,
        litter_seed: u64,
        offspring_sexes: Vec<LivingSex>,
    ) -> (Entity, Entity) {
        let father = spawn_test_fauna(world, herd, species, LivingSex::Male);
        let mother = spawn_test_fauna(world, herd, species, LivingSex::Female);
        world.entity_mut(mother).insert((
            FaunaPregnancy::new(species, herd, mother, father, litter_seed, offspring_sexes),
            gestation,
        ));
        (mother, father)
    }

    fn wildlife_count(world: &mut World) -> usize {
        let mut query = world.query_filtered::<Entity, With<Wildlife>>();
        query.iter(world).count()
    }

    fn active_herd_member_count(world: &mut World, herd: Entity) -> usize {
        super::super::active_herd_counts_with_pregnancy::<FaunaPregnancy>(world, herd)
            .total_active_members()
    }

    fn pregnant_fauna_count(world: &mut World) -> usize {
        let mut query = world.query_filtered::<Entity, With<FaunaPregnancy>>();
        query.iter(world).count()
    }

    #[test]
    fn wildlife_reproduction_sets_run_in_explicit_order() {
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .configure_app(crate::gameplay::configure_gameplay_schedule)
            .with_plugins(WildlifeReproductionPlugin)
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .build();
        app.init_resource::<WildlifeSpeciesRegistry>();
        app.init_resource::<ReproductionTrace>()
            .add_systems(
                FixedUpdate,
                record_eligibility_cooldown.in_set(WildlifeReproductionSet::EligibilityCooldown),
            )
            .add_systems(
                FixedUpdate,
                record_gestation.in_set(WildlifeReproductionSet::Gestation),
            )
            .add_systems(
                FixedUpdate,
                record_births.in_set(WildlifeReproductionSet::Births),
            )
            .add_systems(
                FixedUpdate,
                record_maturation.in_set(WildlifeReproductionSet::Maturation),
            )
            .add_systems(
                FixedUpdate,
                record_runtime_requests.in_set(WildlifeReproductionSet::RuntimeRequests),
            )
            .add_systems(
                FixedUpdate,
                record_follower_targets.in_set(WildlifeReproductionSet::FollowerTargets),
            );

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert_eq!(
            app.world().resource::<ReproductionTrace>().0,
            vec![
                "eligibility_cooldown",
                "gestation",
                "births",
                "maturation",
                "runtime_requests",
                "follower_targets",
            ]
        );
    }

    #[test]
    fn wildlife_reproduction_runtime_requests_are_drained_by_schedule() {
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .configure_app(crate::gameplay::configure_gameplay_schedule)
            .with_plugins(WildlifeReproductionPlugin)
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .build();
        app.init_resource::<WildlifeSpeciesRegistry>();
        let fauna = app.world_mut().spawn_empty().id();
        app.insert_resource(ControlledFauna(fauna)).add_systems(
            FixedUpdate,
            queue_mature_fauna_request.in_set(WildlifeReproductionSet::Maturation),
        );

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert!(
            app.world()
                .resource::<Messages<WildlifeReproductionRuntimeRequest>>()
                .is_empty()
        );
    }

    fn record_eligibility_cooldown(mut trace: ResMut<ReproductionTrace>) {
        trace.0.push("eligibility_cooldown");
    }

    fn record_gestation(mut trace: ResMut<ReproductionTrace>) {
        trace.0.push("gestation");
    }

    fn record_births(mut trace: ResMut<ReproductionTrace>) {
        trace.0.push("births");
    }

    fn record_maturation(mut trace: ResMut<ReproductionTrace>) {
        trace.0.push("maturation");
    }

    fn record_runtime_requests(mut trace: ResMut<ReproductionTrace>) {
        trace.0.push("runtime_requests");
    }

    fn record_follower_targets(mut trace: ResMut<ReproductionTrace>) {
        trace.0.push("follower_targets");
    }

    fn record_birth_requests(
        mut trace: ResMut<BirthRequestTrace>,
        mut messages: MessageReader<WildlifeReproductionRuntimeRequest>,
    ) {
        trace.0.extend(messages.read().cloned());
    }

    fn queue_mature_fauna_request(
        mut requests: MessageWriter<WildlifeReproductionRuntimeRequest>,
        fauna: Res<ControlledFauna>,
    ) {
        requests.write(WildlifeReproductionRuntimeRequest::MatureFauna { fauna: fauna.0 });
    }
}
