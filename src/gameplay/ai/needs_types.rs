use serde::{Deserialize, Serialize};

use crate::prelude::*;

use super::activity_primitives::{NeedId, need_ids};
use super::core_types::{SpeciesId, species_ids};

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct NeedCatalog {
    definitions: Vec<NeedDefinition>,
    keys: HashMap<NeedId, &'static str>,
}

impl Default for NeedCatalog {
    fn default() -> Self {
        let mut catalog = Self::empty();
        catalog.register_defaults();
        catalog
    }
}

impl NeedCatalog {
    pub fn empty() -> Self {
        Self {
            definitions: Vec::new(),
            keys: HashMap::new(),
        }
    }

    pub fn register(&mut self, key: &'static str) -> NeedId {
        self.register_descriptor(NeedDescriptor::new(
            key,
            DEFAULT_AUTHORED_NEED_STATS,
            DEFAULT_AUTHORED_NEED_PLANNING,
        ))
    }

    pub fn register_descriptor(&mut self, descriptor: NeedDescriptor) -> NeedId {
        let key = descriptor.key;
        let id = NeedId::from_authored_key(key);
        if self.keys.contains_key(&id) {
            return id;
        }
        self.definitions.push(NeedDefinition {
            id,
            key,
            stats: descriptor.stats,
            planning: descriptor.planning,
        });
        self.keys.insert(id, key);
        id
    }

    pub fn register_defaults(&mut self) {
        for descriptor in VANILLA_NEED_DESCRIPTORS {
            self.register_descriptor(descriptor);
        }
    }

    pub fn key(&self, need: NeedId) -> Option<&'static str> {
        self.keys.get(&need).copied()
    }

    pub fn resolve(&self, key: &str) -> Option<NeedId> {
        self.keys
            .iter()
            .find_map(|(id, existing)| (*existing == key).then_some(*id))
    }

    pub fn display_key(&self, need: NeedId) -> String {
        self.key(need)
            .map(str::to_string)
            .unwrap_or_else(|| format!("unknown need {:#x}", need.raw()))
    }

    pub fn iter(&self) -> impl Iterator<Item = NeedId> + '_ {
        self.definitions.iter().map(|definition| definition.id)
    }

    pub fn definitions(&self) -> impl Iterator<Item = NeedDefinition> + '_ {
        self.definitions.iter().copied()
    }

    pub fn definition(&self, need: NeedId) -> Option<NeedDefinition> {
        self.definitions
            .iter()
            .find(|definition| definition.id == need)
            .copied()
    }

    pub fn planning_metadata(&self, need: NeedId) -> Option<NeedPlanningMetadata> {
        self.definition(need).map(|definition| definition.planning)
    }

    pub fn relief_amount(&self, need: NeedId) -> Option<f32> {
        self.planning_metadata(need)
            .map(|planning| planning.relief_amount)
    }

    pub const fn rest_recovery_policy(&self) -> RestRecoveryPolicy {
        DEFAULT_REST_RECOVERY_POLICY
    }

    pub const fn fatigue_performance_policy(&self) -> FatiguePerformancePolicy {
        DEFAULT_FATIGUE_PERFORMANCE_POLICY
    }

    pub const fn fatigue_job_choice_policy(&self) -> FatigueJobChoicePolicy {
        DEFAULT_FATIGUE_JOB_CHOICE_POLICY
    }

    pub const fn pre_critical_rest_policy(&self) -> PreCriticalRestPolicy {
        DEFAULT_PRE_CRITICAL_REST_POLICY
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NeedStats {
    pub max: f32,
    pub critical_threshold: f32,
    pub gain_per_hour: f32,
    pub damage_per_hour: f32,
}

impl NeedStats {
    pub const fn new(
        max: f32,
        critical_threshold: f32,
        gain_per_hour: f32,
        damage_per_hour: f32,
    ) -> Self {
        Self {
            max,
            critical_threshold,
            gain_per_hour,
            damage_per_hour,
        }
    }

    pub const fn state(self) -> NeedState {
        NeedState::new(self.max, self.critical_threshold)
    }

    pub const fn profile(self) -> PerNeedProfile {
        PerNeedProfile::new(
            self.max,
            self.critical_threshold,
            self.gain_per_hour,
            self.damage_per_hour,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NeedDescriptor {
    pub key: &'static str,
    pub stats: NeedStats,
    pub planning: NeedPlanningMetadata,
}

impl NeedDescriptor {
    pub const fn new(key: &'static str, stats: NeedStats, planning: NeedPlanningMetadata) -> Self {
        Self {
            key,
            stats,
            planning,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NeedPlanningMetadata {
    pub relief_amount: f32,
    pub refresh_dependencies: NeedPlanRefreshDependencies,
}

impl NeedPlanningMetadata {
    pub const fn new(
        relief_amount: f32,
        refresh_dependencies: NeedPlanRefreshDependencies,
    ) -> Self {
        Self {
            relief_amount,
            refresh_dependencies,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RestRecoveryContext {
    InPlace,
    Shelter {
        quality: Option<f32>,
        residence: bool,
        crowding_multiplier: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestRecoveryPolicy {
    pub target_exhaustion: f32,
    pub base_recovery_per_game_hour: f32,
    pub rest_in_place_quality: f32,
    pub shelter_quality_fallback: f32,
    pub residence_multiplier: f32,
    pub crowding: RestCrowdingPolicy,
    pub minimum_net_recovery_per_game_hour: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestCrowdingPolicy {
    pub penalty_per_additional_sleeper: f32,
    pub minimum_multiplier: f32,
}

impl RestCrowdingPolicy {
    pub const fn new(penalty_per_additional_sleeper: f32, minimum_multiplier: f32) -> Self {
        Self {
            penalty_per_additional_sleeper,
            minimum_multiplier,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FatigueBand {
    Alert,
    Tired,
    Exhausted,
    Collapsing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreCriticalRestPolicy {
    pub trigger_ratio_within_critical: f32,
}

impl PreCriticalRestPolicy {
    pub const fn new(trigger_ratio_within_critical: f32) -> Self {
        Self {
            trigger_ratio_within_critical,
        }
    }

    pub fn should_seek_rest(self, rest: NeedState) -> bool {
        let threshold = sanitize_non_negative(rest.critical_threshold)
            * sanitize_unit_interval(self.trigger_ratio_within_critical);
        !rest.is_critical() && sanitize_non_negative(rest.current) >= threshold
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FatiguePerformancePolicy {
    pub tired_threshold_ratio_within_critical: f32,
    pub collapsing_threshold_ratio_between_critical_and_max: f32,
    pub tired_session_duration_multiplier: f32,
    pub exhausted_session_duration_multiplier: f32,
    pub collapsing_session_duration_multiplier: f32,
    pub minimum_session_duration_hours: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FatigueJobChoicePolicy {
    pub tired_distance_penalty_per_work_hour: f32,
    pub exhausted_distance_penalty_per_work_hour: f32,
    pub collapsing_distance_penalty_per_work_hour: f32,
}

impl FatigueJobChoicePolicy {
    pub const fn new(
        tired_distance_penalty_per_work_hour: f32,
        exhausted_distance_penalty_per_work_hour: f32,
        collapsing_distance_penalty_per_work_hour: f32,
    ) -> Self {
        Self {
            tired_distance_penalty_per_work_hour,
            exhausted_distance_penalty_per_work_hour,
            collapsing_distance_penalty_per_work_hour,
        }
    }

    pub fn distance_penalty_per_work_hour(self, band: FatigueBand) -> f32 {
        match band {
            FatigueBand::Alert => 0.0,
            FatigueBand::Tired => sanitize_non_negative(self.tired_distance_penalty_per_work_hour),
            FatigueBand::Exhausted => {
                sanitize_non_negative(self.exhausted_distance_penalty_per_work_hour)
            }
            FatigueBand::Collapsing => {
                sanitize_non_negative(self.collapsing_distance_penalty_per_work_hour)
            }
        }
    }

    pub fn distance_penalty(self, band: FatigueBand, duration: GameTimeDuration) -> f32 {
        self.distance_penalty_per_work_hour(band) * duration.as_hours_f32()
    }
}

impl FatiguePerformancePolicy {
    pub const fn new(
        tired_threshold_ratio_within_critical: f32,
        collapsing_threshold_ratio_between_critical_and_max: f32,
        tired_session_duration_multiplier: f32,
        exhausted_session_duration_multiplier: f32,
        collapsing_session_duration_multiplier: f32,
        minimum_session_duration_hours: f32,
    ) -> Self {
        Self {
            tired_threshold_ratio_within_critical,
            collapsing_threshold_ratio_between_critical_and_max,
            tired_session_duration_multiplier,
            exhausted_session_duration_multiplier,
            collapsing_session_duration_multiplier,
            minimum_session_duration_hours,
        }
    }

    pub fn band_for_rest_state(self, rest: NeedState) -> FatigueBand {
        let current = sanitize_non_negative(rest.current);
        let critical = sanitize_non_negative(rest.critical_threshold);
        let max = sanitize_non_negative(rest.max).max(critical);
        let tired_threshold =
            critical * sanitize_unit_interval(self.tired_threshold_ratio_within_critical);
        let collapsing_threshold = critical
            + (max - critical)
                * sanitize_unit_interval(self.collapsing_threshold_ratio_between_critical_and_max);

        if current >= collapsing_threshold {
            FatigueBand::Collapsing
        } else if current >= critical {
            FatigueBand::Exhausted
        } else if current >= tired_threshold {
            FatigueBand::Tired
        } else {
            FatigueBand::Alert
        }
    }

    pub fn session_duration_multiplier(self, band: FatigueBand) -> f32 {
        match band {
            FatigueBand::Alert => 1.0,
            FatigueBand::Tired => sanitize_non_negative(self.tired_session_duration_multiplier),
            FatigueBand::Exhausted => {
                sanitize_non_negative(self.exhausted_session_duration_multiplier)
            }
            FatigueBand::Collapsing => {
                sanitize_non_negative(self.collapsing_session_duration_multiplier)
            }
        }
    }

    pub fn minimum_session_duration(self) -> GameTimeDuration {
        GameTimeDuration::from_hours_f32(sanitize_non_negative(self.minimum_session_duration_hours))
    }

    pub fn duration_for_band(
        self,
        band: FatigueBand,
        base_duration: GameTimeDuration,
    ) -> GameTimeDuration {
        let scaled_duration = GameTimeDuration::from_hours_f32(
            base_duration.as_hours_f32() * self.session_duration_multiplier(band),
        );
        scaled_duration.max(self.minimum_session_duration())
    }
}

impl RestRecoveryPolicy {
    pub const fn new(
        target_exhaustion: f32,
        base_recovery_per_game_hour: f32,
        rest_in_place_quality: f32,
        shelter_quality_fallback: f32,
        residence_multiplier: f32,
        crowding: RestCrowdingPolicy,
        minimum_net_recovery_per_game_hour: f32,
    ) -> Self {
        Self {
            target_exhaustion,
            base_recovery_per_game_hour,
            rest_in_place_quality,
            shelter_quality_fallback,
            residence_multiplier,
            crowding,
            minimum_net_recovery_per_game_hour,
        }
    }

    pub fn effective_recovery_per_game_hour(
        self,
        rest_gain_per_hour: f32,
        context: RestRecoveryContext,
    ) -> f32 {
        let minimum = sanitize_non_negative(self.minimum_net_recovery_per_game_hour);
        let gross_recovery = sanitize_non_negative(self.base_recovery_per_game_hour)
            * self.recovery_quality_multiplier(context);
        let rest_gain = sanitize_non_negative(rest_gain_per_hour);
        (gross_recovery - rest_gain).max(minimum)
    }

    pub fn conservative_max_duration(
        self,
        current_exhaustion: f32,
        rest_gain_per_hour: f32,
        context: RestRecoveryContext,
        minimum_step: GameTimeDuration,
    ) -> GameTimeDuration {
        let remaining_exhaustion = (sanitize_non_negative(current_exhaustion)
            - sanitize_non_negative(self.target_exhaustion))
        .max(0.0);
        if remaining_exhaustion <= 0.0 {
            return GameTimeDuration::default();
        }

        let effective_recovery = self.effective_recovery_per_game_hour(rest_gain_per_hour, context);
        if effective_recovery <= 0.0 {
            return minimum_step;
        }

        let duration = GameTimeDuration::from_hours_f32(remaining_exhaustion / effective_recovery);
        if duration.is_zero() || (!minimum_step.is_zero() && duration < minimum_step) {
            minimum_step
        } else {
            duration
        }
    }

    pub fn conservative_max_duration_for_state(
        self,
        state: NeedState,
        profile: PerNeedProfile,
        context: RestRecoveryContext,
        minimum_step: GameTimeDuration,
    ) -> GameTimeDuration {
        self.conservative_max_duration(state.current, profile.gain_per_hour, context, minimum_step)
    }

    fn recovery_quality_multiplier(self, context: RestRecoveryContext) -> f32 {
        let base_quality = match context {
            RestRecoveryContext::InPlace => self.rest_in_place_quality,
            RestRecoveryContext::Shelter { quality, .. } => {
                quality.unwrap_or(self.shelter_quality_fallback)
            }
        };
        let mut multiplier = sanitize_non_negative(base_quality);
        if let RestRecoveryContext::Shelter {
            crowding_multiplier,
            ..
        } = context
        {
            multiplier *= self.clamped_crowding_multiplier(crowding_multiplier);
        }
        if matches!(
            context,
            RestRecoveryContext::Shelter {
                residence: true,
                ..
            }
        ) {
            multiplier *= sanitize_non_negative(self.residence_multiplier);
        }
        multiplier
    }

    pub fn shelter_crowding_multiplier(self, occupied_sleep_slots: u8) -> f32 {
        if occupied_sleep_slots <= 1 {
            return 1.0;
        }

        let penalty = sanitize_non_negative(self.crowding.penalty_per_additional_sleeper)
            * f32::from(occupied_sleep_slots.saturating_sub(1));
        (1.0 - penalty).clamp(self.minimum_crowding_multiplier(), 1.0)
    }

    fn clamped_crowding_multiplier(self, crowding_multiplier: f32) -> f32 {
        sanitize_non_negative(crowding_multiplier).clamp(self.minimum_crowding_multiplier(), 1.0)
    }

    fn minimum_crowding_multiplier(self) -> f32 {
        sanitize_non_negative(self.crowding.minimum_multiplier).min(1.0)
    }
}

fn sanitize_non_negative(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn sanitize_unit_interval(value: f32) -> f32 {
    sanitize_non_negative(value).min(1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NeedPlanRefreshDependencies {
    pub public_storage_summary: bool,
}

impl NeedPlanRefreshDependencies {
    pub const fn none() -> Self {
        Self {
            public_storage_summary: false,
        }
    }

    pub const fn public_storage_summary() -> Self {
        Self {
            public_storage_summary: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NeedDefinition {
    pub id: NeedId,
    pub key: &'static str,
    pub stats: NeedStats,
    pub planning: NeedPlanningMetadata,
}

#[derive(Component, Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct Needs {
    states: HashMap<NeedId, NeedState>,
}

impl Default for Needs {
    fn default() -> Self {
        Self::from_entries(default_need_states())
    }
}

impl Needs {
    pub fn from_entries(entries: impl IntoIterator<Item = (NeedId, NeedState)>) -> Self {
        Self {
            states: entries.into_iter().collect(),
        }
    }

    pub fn with_current(mut self, need: NeedId, current: f32) -> Self {
        self.ensure(need, default_need_state(need)).current = current;
        self
    }

    pub fn ensure(&mut self, need: NeedId, state: NeedState) -> &mut NeedState {
        self.states.entry(need).or_insert(state)
    }

    pub fn ensure_from_profile(&mut self, profile: &NeedProfile) {
        for (need, per_need) in profile.iter() {
            self.ensure(
                need,
                NeedState::new(per_need.max, per_need.critical_threshold),
            );
        }
    }

    pub fn get(&self, need: NeedId) -> &NeedState {
        self.states
            .get(&need)
            .unwrap_or_else(|| panic!("missing need state for {need:?}"))
    }

    pub fn get_mut(&mut self, need: NeedId) -> &mut NeedState {
        self.states
            .get_mut(&need)
            .unwrap_or_else(|| panic!("missing need state for {need:?}"))
    }

    pub fn maybe_get(&self, need: NeedId) -> Option<&NeedState> {
        self.states.get(&need)
    }

    pub fn maybe_get_mut(&mut self, need: NeedId) -> Option<&mut NeedState> {
        self.states.get_mut(&need)
    }

    fn most_critical_kind_for_policy(&self, policy: &NeedControlPolicy) -> Option<NeedId> {
        self.states
            .iter()
            .filter(|(need, state)| policy.allows_selection(**need, **state))
            .max_by(|(_, a), (_, b)| policy.compare_priority(**a, **b))
            .map(|(need, _)| *need)
    }

    pub fn minimum_time_until_critical(
        &self,
        profile: &NeedProfile,
        needs: impl IntoIterator<Item = NeedId>,
    ) -> Option<GameTimeDuration> {
        needs
            .into_iter()
            .filter_map(|need| {
                let state = self.maybe_get(need)?;
                let per_need = profile.get(need)?;
                state.time_until_critical(per_need)
            })
            .min()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub enum NeedControlRule {
    Ignore,
    SatisfyWhenCritical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub enum NeedPriorityMode {
    HighestCurrentValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub struct NeedControlPolicy {
    priority: NeedPriorityMode,
    rules: HashMap<NeedId, NeedControlRule>,
}

impl NeedControlPolicy {
    pub fn from_entries(entries: impl IntoIterator<Item = (NeedId, NeedControlRule)>) -> Self {
        Self {
            priority: NeedPriorityMode::HighestCurrentValue,
            rules: entries.into_iter().collect(),
        }
    }

    pub fn rule_for(&self, need: NeedId) -> NeedControlRule {
        self.rules
            .get(&need)
            .copied()
            .unwrap_or(NeedControlRule::Ignore)
    }

    pub const fn priority(&self) -> NeedPriorityMode {
        self.priority
    }

    pub fn select_critical_need(&self, needs: &Needs) -> Option<NeedId> {
        needs.most_critical_kind_for_policy(self)
    }

    fn allows_selection(&self, need: NeedId, state: NeedState) -> bool {
        self.rule_for(need) == NeedControlRule::SatisfyWhenCritical && state.is_critical()
    }

    fn compare_priority(&self, a: NeedState, b: NeedState) -> std::cmp::Ordering {
        match self.priority {
            NeedPriorityMode::HighestCurrentValue => a
                .current
                .partial_cmp(&b.current)
                .unwrap_or(std::cmp::Ordering::Equal),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub struct NeedState {
    pub current: f32,
    pub max: f32,
    pub critical_threshold: f32,
}

impl NeedState {
    pub const fn new(max: f32, critical_threshold: f32) -> Self {
        Self {
            current: 0.0,
            max,
            critical_threshold,
        }
    }

    pub fn is_critical(self) -> bool {
        self.current >= self.critical_threshold
    }

    pub fn time_until_critical(self, profile: PerNeedProfile) -> Option<GameTimeDuration> {
        if profile.gain_per_hour <= 0.0 {
            return None;
        }

        Some(GameTimeDuration::from_hours_f32(
            (self.critical_threshold - self.current).max(0.0) / profile.gain_per_hour,
        ))
    }

    pub fn increase(&mut self, amount: f32) {
        self.current = (self.current + amount).min(self.max);
    }

    pub fn relieve(&mut self, amount: f32) {
        self.current = (self.current - amount).max(0.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerNeedProfile {
    pub max: f32,
    pub critical_threshold: f32,
    pub gain_per_hour: f32,
    pub damage_per_hour: f32,
}

impl PerNeedProfile {
    pub const fn new(
        max: f32,
        critical_threshold: f32,
        gain_per_hour: f32,
        damage_per_hour: f32,
    ) -> Self {
        Self {
            max,
            critical_threshold,
            gain_per_hour,
            damage_per_hour,
        }
    }
}

impl From<NeedStats> for PerNeedProfile {
    fn from(stats: NeedStats) -> Self {
        stats.profile()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileNeedDescriptor {
    pub need: NeedId,
    stats: Option<NeedStats>,
}

impl ProfileNeedDescriptor {
    pub const fn from_catalog(need: NeedId) -> Self {
        Self { need, stats: None }
    }

    pub const fn with_stats(need: NeedId, stats: NeedStats) -> Self {
        Self {
            need,
            stats: Some(stats),
        }
    }

    fn stats(self, catalog: &NeedCatalog) -> NeedStats {
        self.stats.unwrap_or_else(|| {
            catalog
                .definition(self.need)
                .unwrap_or_else(|| panic!("missing need descriptor for {:?}", self.need))
                .stats
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NeedProfile {
    needs: HashMap<NeedId, PerNeedProfile>,
}

impl NeedProfile {
    pub fn from_entries(entries: impl IntoIterator<Item = (NeedId, PerNeedProfile)>) -> Self {
        Self {
            needs: entries.into_iter().collect(),
        }
    }

    pub fn from_descriptors(
        catalog: &NeedCatalog,
        descriptors: impl IntoIterator<Item = ProfileNeedDescriptor>,
    ) -> Self {
        Self::from_entries(
            descriptors
                .into_iter()
                .map(|descriptor| (descriptor.need, descriptor.stats(catalog).profile())),
        )
    }

    pub fn get(&self, need: NeedId) -> Option<PerNeedProfile> {
        self.needs.get(&need).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (NeedId, PerNeedProfile)> + '_ {
        self.needs.iter().map(|(need, profile)| (*need, *profile))
    }
}

#[derive(Resource, Debug, Clone)]
pub struct NeedProfiles(pub HashMap<SpeciesId, NeedProfile>);

impl Default for NeedProfiles {
    fn default() -> Self {
        let mut profiles = Self(HashMap::new());
        register_builtin_need_profiles(&mut profiles);
        profiles
    }
}

impl NeedProfiles {
    pub fn get(&self, identity: SpeciesId) -> &NeedProfile {
        self.0
            .get(&identity)
            .or_else(|| self.0.get(&species_ids::CITIZEN))
            .unwrap_or(&DEFAULT_CITIZEN_NEED_PROFILE)
    }

    pub fn get_explicit(&self, identity: SpeciesId) -> Option<&NeedProfile> {
        self.0.get(&identity)
    }

    pub fn contains(&self, identity: SpeciesId) -> bool {
        self.0.contains_key(&identity)
    }
}

#[derive(Resource, Debug, Clone)]
pub struct NeedControlPolicies(pub HashMap<SpeciesId, NeedControlPolicy>);

impl Default for NeedControlPolicies {
    fn default() -> Self {
        let mut policies = Self(HashMap::new());
        register_builtin_need_control_policies(&mut policies);
        policies
    }
}

impl NeedControlPolicies {
    pub fn get(&self, identity: SpeciesId) -> &NeedControlPolicy {
        self.0
            .get(&identity)
            .or_else(|| self.0.get(&species_ids::CITIZEN))
            .unwrap_or(&DEFAULT_CITIZEN_NEED_CONTROL_POLICY)
    }

    pub fn get_explicit(&self, identity: SpeciesId) -> Option<&NeedControlPolicy> {
        self.0.get(&identity)
    }

    pub fn contains(&self, identity: SpeciesId) -> bool {
        self.0.contains_key(&identity)
    }
}

pub fn register_default_need_profiles(
    profiles: &mut NeedProfiles,
    wildlife_registry: &crate::gameplay::world::WildlifeSpeciesRegistry,
) {
    register_builtin_need_profiles(profiles);
    for species in wildlife_registry.iter() {
        profiles
            .0
            .entry(SpeciesId::from_wildlife_species(species))
            .or_insert_with(default_fauna_need_profile);
    }
}

pub fn register_default_need_control_policies(
    policies: &mut NeedControlPolicies,
    wildlife_registry: &crate::gameplay::world::WildlifeSpeciesRegistry,
) {
    register_builtin_need_control_policies(policies);
    for species in wildlife_registry.iter() {
        policies
            .0
            .entry(SpeciesId::from_wildlife_species(species))
            .or_insert_with(default_fauna_need_control_policy);
    }
}

fn register_builtin_need_profiles(profiles: &mut NeedProfiles) {
    profiles
        .0
        .insert(species_ids::CITIZEN, default_citizen_need_profile());
    for identity in [species_ids::DEER, species_ids::WILD_PIG] {
        profiles
            .0
            .entry(identity)
            .or_insert_with(default_fauna_need_profile);
    }
}

fn register_builtin_need_control_policies(policies: &mut NeedControlPolicies) {
    policies
        .0
        .entry(species_ids::CITIZEN)
        .or_insert_with(default_citizen_need_control_policy);
    for identity in [species_ids::DEER, species_ids::WILD_PIG] {
        policies
            .0
            .entry(identity)
            .or_insert_with(default_fauna_need_control_policy);
    }
}

const DEFAULT_AUTHORED_NEED_STATS: NeedStats = NeedStats::new(100.0, 80.0, 0.0, 0.0);
const DEFAULT_AUTHORED_NEED_PLANNING: NeedPlanningMetadata =
    NeedPlanningMetadata::new(70.0, NeedPlanRefreshDependencies::none());
const HUNGER_NEED_STATS: NeedStats = NeedStats::new(100.0, 80.0, 0.375, 1.5);
const THIRST_NEED_STATS: NeedStats = NeedStats::new(100.0, 80.0, 0.125, 1.25);
const CITIZEN_THIRST_NEED_STATS: NeedStats = NeedStats::new(100.0, 80.0, 0.0, 0.0);
const REST_NEED_STATS: NeedStats = NeedStats::new(100.0, 80.0, 0.1875, 0.75);
const NEED_RELIEF_AMOUNT: f32 = 70.0;
// These defaults aim for overnight-scale recovery: roughly 9h resting in place, 7.5h in a tent,
// and 6h in a hut from the critical threshold, with max exhaustion still clearing in under 12h.
const DEFAULT_REST_RECOVERY_POLICY: RestRecoveryPolicy = RestRecoveryPolicy::new(
    0.0,
    12.0,
    0.75,
    1.0,
    1.15,
    RestCrowdingPolicy::new(0.15, 0.55),
    0.5,
);
const DEFAULT_FATIGUE_PERFORMANCE_POLICY: FatiguePerformancePolicy =
    FatiguePerformancePolicy::new(0.5, 0.5, 0.85, 0.65, 0.4, 1.0);
const DEFAULT_FATIGUE_JOB_CHOICE_POLICY: FatigueJobChoicePolicy =
    FatigueJobChoicePolicy::new(1.0, 2.0, 4.0);
const DEFAULT_PRE_CRITICAL_REST_POLICY: PreCriticalRestPolicy = PreCriticalRestPolicy::new(0.75);
const HUNGER_NEED_PLANNING: NeedPlanningMetadata = NeedPlanningMetadata::new(
    NEED_RELIEF_AMOUNT,
    NeedPlanRefreshDependencies::public_storage_summary(),
);
const THIRST_NEED_PLANNING: NeedPlanningMetadata =
    NeedPlanningMetadata::new(NEED_RELIEF_AMOUNT, NeedPlanRefreshDependencies::none());
const REST_NEED_PLANNING: NeedPlanningMetadata =
    NeedPlanningMetadata::new(NEED_RELIEF_AMOUNT, NeedPlanRefreshDependencies::none());

const VANILLA_NEED_DESCRIPTORS: [NeedDescriptor; 3] = [
    NeedDescriptor::new("hunger", HUNGER_NEED_STATS, HUNGER_NEED_PLANNING),
    NeedDescriptor::new("thirst", THIRST_NEED_STATS, THIRST_NEED_PLANNING),
    NeedDescriptor::new("rest", REST_NEED_STATS, REST_NEED_PLANNING),
];

const CITIZEN_NEED_PROFILE_DESCRIPTORS: [ProfileNeedDescriptor; 3] = [
    ProfileNeedDescriptor::from_catalog(need_ids::HUNGER),
    ProfileNeedDescriptor::with_stats(need_ids::THIRST, CITIZEN_THIRST_NEED_STATS),
    ProfileNeedDescriptor::from_catalog(need_ids::REST),
];

const FAUNA_NEED_PROFILE_DESCRIPTORS: [ProfileNeedDescriptor; 3] = [
    ProfileNeedDescriptor::from_catalog(need_ids::HUNGER),
    ProfileNeedDescriptor::from_catalog(need_ids::THIRST),
    ProfileNeedDescriptor::from_catalog(need_ids::REST),
];

fn default_need_states() -> Vec<(NeedId, NeedState)> {
    default_need_catalog()
        .definitions()
        .map(|definition| (definition.id, definition.stats.state()))
        .collect()
}

fn default_need_state(need: NeedId) -> NeedState {
    default_need_catalog()
        .definition(need)
        .map(|definition| definition.stats.state())
        .unwrap_or_else(|| DEFAULT_AUTHORED_NEED_STATS.state())
}

static DEFAULT_NEED_CATALOG: LazyLock<NeedCatalog> = LazyLock::new(|| {
    let mut catalog = NeedCatalog::default();
    catalog.register_defaults();
    catalog
});

pub fn default_need_catalog() -> &'static NeedCatalog {
    &DEFAULT_NEED_CATALOG
}

static DEFAULT_CITIZEN_NEED_PROFILE: LazyLock<NeedProfile> =
    LazyLock::new(default_citizen_need_profile);

static DEFAULT_CITIZEN_NEED_CONTROL_POLICY: LazyLock<NeedControlPolicy> =
    LazyLock::new(default_citizen_need_control_policy);

fn default_citizen_need_profile() -> NeedProfile {
    NeedProfile::from_descriptors(default_need_catalog(), CITIZEN_NEED_PROFILE_DESCRIPTORS)
}

fn default_fauna_need_profile() -> NeedProfile {
    NeedProfile::from_descriptors(default_need_catalog(), FAUNA_NEED_PROFILE_DESCRIPTORS)
}

fn default_citizen_need_control_policy() -> NeedControlPolicy {
    NeedControlPolicy::from_entries([
        (need_ids::HUNGER, NeedControlRule::SatisfyWhenCritical),
        (need_ids::THIRST, NeedControlRule::Ignore),
        (need_ids::REST, NeedControlRule::SatisfyWhenCritical),
    ])
}

fn default_fauna_need_control_policy() -> NeedControlPolicy {
    NeedControlPolicy::from_entries([
        (need_ids::HUNGER, NeedControlRule::SatisfyWhenCritical),
        (need_ids::THIRST, NeedControlRule::SatisfyWhenCritical),
        (need_ids::REST, NeedControlRule::SatisfyWhenCritical),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_rest_duration_hours(current_exhaustion: f32, context: RestRecoveryContext) -> f32 {
        let catalog = default_need_catalog();
        let policy = catalog.rest_recovery_policy();
        let minimum_step = GameTimeDuration::from_fixed_steps(1, &GameTimeConfig::default());
        let citizen_rest = default_citizen_need_profile()
            .get(need_ids::REST)
            .expect("citizen rest profile should exist");
        let mut state = NeedState::new(100.0, 80.0);
        state.current = current_exhaustion;
        policy
            .conservative_max_duration_for_state(state, citizen_rest, context, minimum_step)
            .as_hours_f32()
    }

    #[test]
    #[should_panic(expected = "missing need state for")]
    fn needs_get_panics_when_internal_state_is_missing() {
        let needs = Needs::from_entries([]);
        let _ = needs.get(need_ids::HUNGER);
    }

    #[test]
    fn rest_recovery_policy_clamps_zero_or_negative_recovery_inputs() {
        let policy = RestRecoveryPolicy::new(
            0.0,
            0.0,
            -1.0,
            -2.0,
            -3.0,
            RestCrowdingPolicy::new(-4.0, -5.0),
            0.75,
        );
        assert_eq!(
            policy.effective_recovery_per_game_hour(0.1875, RestRecoveryContext::InPlace),
            0.75
        );
        assert_eq!(
            policy.effective_recovery_per_game_hour(
                0.1875,
                RestRecoveryContext::Shelter {
                    quality: Some(-4.0),
                    residence: true,
                    crowding_multiplier: -6.0,
                }
            ),
            0.75
        );
    }

    #[test]
    fn rest_recovery_policy_clamps_too_low_net_recovery_to_minimum() {
        let policy = RestRecoveryPolicy::new(
            0.0,
            1.0,
            1.0,
            1.0,
            1.0,
            RestCrowdingPolicy::new(0.15, 0.55),
            0.5,
        );
        assert_eq!(
            policy.effective_recovery_per_game_hour(
                0.75,
                RestRecoveryContext::Shelter {
                    quality: Some(0.8),
                    residence: false,
                    crowding_multiplier: 1.0,
                }
            ),
            0.5
        );
    }

    #[test]
    fn rest_recovery_policy_conservative_duration_uses_full_exhaustion_delta() {
        let policy = RestRecoveryPolicy::new(
            0.0,
            10.0,
            1.0,
            1.0,
            1.0,
            RestCrowdingPolicy::new(0.15, 0.55),
            0.5,
        );
        let minimum_step = GameTimeDuration::from_fixed_steps(1, &GameTimeConfig::default());
        assert_eq!(
            policy.conservative_max_duration(
                100.0,
                2.0,
                RestRecoveryContext::Shelter {
                    quality: Some(1.0),
                    residence: false,
                    crowding_multiplier: 1.0,
                },
                minimum_step,
            ),
            GameTimeDuration::from_hours_f32(12.5)
        );
    }

    #[test]
    fn rest_recovery_policy_keeps_positive_duration_above_one_fixed_step() {
        let policy = RestRecoveryPolicy::new(
            0.0,
            1000.0,
            1.0,
            1.0,
            1.0,
            RestCrowdingPolicy::new(0.15, 0.55),
            0.5,
        );
        let minimum_step = GameTimeDuration::from_fixed_steps(1, &GameTimeConfig::default());
        assert_eq!(
            policy
                .conservative_max_duration(0.01, 0.0, RestRecoveryContext::InPlace, minimum_step,),
            minimum_step
        );
    }

    #[test]
    fn rest_recovery_policy_applies_bounded_crowding_penalties() {
        let policy = default_need_catalog().rest_recovery_policy();

        let assert_close = |actual: f32, expected: f32| {
            assert!(
                (actual - expected).abs() < 0.001,
                "expected {expected}, got {actual}"
            );
        };

        assert_close(policy.shelter_crowding_multiplier(1), 1.0);
        assert_close(policy.shelter_crowding_multiplier(2), 0.85);
        assert_close(policy.shelter_crowding_multiplier(4), 0.55);
        assert_close(policy.shelter_crowding_multiplier(7), 0.55);
    }

    #[test]
    fn default_rest_recovery_policy_recovers_a_maxed_citizen_in_hours_not_days() {
        let duration = default_rest_duration_hours(
            100.0,
            RestRecoveryContext::Shelter {
                quality: None,
                residence: false,
                crowding_multiplier: 1.0,
            },
        );
        assert!(
            duration >= 4.0 && duration <= 12.0,
            "default rest policy should recover a maxed citizen in plausible sleep hours, got {duration}"
        );
    }

    #[test]
    fn default_rest_recovery_policy_has_plausible_critical_sleep_durations_by_quality() {
        let in_place = default_rest_duration_hours(80.0, RestRecoveryContext::InPlace);
        let tent = default_rest_duration_hours(
            80.0,
            RestRecoveryContext::Shelter {
                quality: Some(0.9),
                residence: false,
                crowding_multiplier: 1.0,
            },
        );
        let hut = default_rest_duration_hours(
            80.0,
            RestRecoveryContext::Shelter {
                quality: Some(1.1),
                residence: false,
                crowding_multiplier: 1.0,
            },
        );

        assert!(
            (8.5..=9.5).contains(&in_place),
            "resting in place from the critical threshold should take about 9h, got {in_place}"
        );
        assert!(
            (7.0..=8.0).contains(&tent),
            "tent rest from the critical threshold should take about 7.5h, got {tent}"
        );
        assert!(
            (5.5..=6.5).contains(&hut),
            "hut rest from the critical threshold should take about 6h, got {hut}"
        );
        assert!(
            in_place > tent && tent > hut,
            "better shelter quality should reduce critical-threshold sleep duration: in_place={in_place}, tent={tent}, hut={hut}"
        );
    }

    #[test]
    fn default_rest_recovery_policy_has_plausible_max_exhaustion_durations_by_quality() {
        let in_place = default_rest_duration_hours(100.0, RestRecoveryContext::InPlace);
        let tent = default_rest_duration_hours(
            100.0,
            RestRecoveryContext::Shelter {
                quality: Some(0.9),
                residence: false,
                crowding_multiplier: 1.0,
            },
        );
        let hut = default_rest_duration_hours(
            100.0,
            RestRecoveryContext::Shelter {
                quality: Some(1.1),
                residence: false,
                crowding_multiplier: 1.0,
            },
        );

        assert!(
            (10.5..=12.0).contains(&in_place),
            "resting in place from max exhaustion should stay under half a day, got {in_place}"
        );
        assert!(
            (9.0..=10.0).contains(&tent),
            "tent rest from max exhaustion should take about 9.5h, got {tent}"
        );
        assert!(
            (7.0..=8.5).contains(&hut),
            "hut rest from max exhaustion should take about 7.5h, got {hut}"
        );
        assert!(
            in_place > tent && tent > hut,
            "better shelter quality should reduce max-exhaustion sleep duration: in_place={in_place}, tent={tent}, hut={hut}"
        );
    }

    #[test]
    fn fatigue_performance_policy_maps_rest_bands_at_expected_thresholds() {
        let policy = default_need_catalog().fatigue_performance_policy();

        let rest_state = |current| NeedState {
            current,
            ..NeedState::new(100.0, 80.0)
        };

        assert_eq!(
            policy.band_for_rest_state(rest_state(39.9)),
            FatigueBand::Alert
        );
        assert_eq!(
            policy.band_for_rest_state(rest_state(40.0)),
            FatigueBand::Tired
        );
        assert_eq!(
            policy.band_for_rest_state(rest_state(80.0)),
            FatigueBand::Exhausted
        );
        assert_eq!(
            policy.band_for_rest_state(rest_state(90.0)),
            FatigueBand::Collapsing
        );
    }

    #[test]
    fn fatigue_performance_policy_exposes_expected_duration_multipliers() {
        let policy = default_need_catalog().fatigue_performance_policy();

        assert_eq!(policy.session_duration_multiplier(FatigueBand::Alert), 1.0);
        assert_eq!(policy.session_duration_multiplier(FatigueBand::Tired), 0.85);
        assert_eq!(
            policy.session_duration_multiplier(FatigueBand::Exhausted),
            0.65
        );
        assert_eq!(
            policy.session_duration_multiplier(FatigueBand::Collapsing),
            0.4
        );
    }

    #[test]
    fn fatigue_performance_policy_preserves_minimum_session_duration_floor() {
        let policy = default_need_catalog().fatigue_performance_policy();

        assert_eq!(
            policy.minimum_session_duration(),
            GameTimeDuration::from_hours_f32(1.0)
        );
        assert_eq!(
            policy.duration_for_band(
                FatigueBand::Collapsing,
                GameTimeDuration::from_hours_f32(2.0)
            ),
            GameTimeDuration::from_hours_f32(1.0)
        );
    }

    #[test]
    fn fatigue_job_choice_policy_scales_distance_penalty_by_band_and_duration() {
        let policy = default_need_catalog().fatigue_job_choice_policy();

        assert_eq!(
            policy.distance_penalty(FatigueBand::Alert, GameTimeDuration::from_hours_f32(3.0)),
            0.0
        );
        assert_eq!(
            policy.distance_penalty(FatigueBand::Tired, GameTimeDuration::from_hours_f32(2.0)),
            2.0
        );
        assert_eq!(
            policy.distance_penalty(
                FatigueBand::Collapsing,
                GameTimeDuration::from_hours_f32(0.5)
            ),
            2.0
        );
    }

    #[test]
    fn pre_critical_rest_policy_triggers_before_critical_but_above_light_fatigue() {
        let catalog = default_need_catalog();
        let policy = catalog.pre_critical_rest_policy();
        let rest_state = |current| NeedState {
            current,
            ..NeedState::new(100.0, 80.0)
        };

        assert!(!policy.should_seek_rest(rest_state(59.9)));
        assert!(policy.should_seek_rest(rest_state(60.0)));
        assert!(!policy.should_seek_rest(rest_state(80.0)));
    }
}
