mod follower;
mod herd;
mod lifecycle;
mod reproduction;

use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::{Deserialize, Deserializer};

use crate::gameplay::ai;
use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
use crate::gameplay::catalog::vanilla_ids::node_roles;
use crate::gameplay::economy::{CatalogLoadError, NodeCatalog, ResourceNodeKind};
use crate::gameplay::world::GameTimeDuration;
use crate::prelude::*;

pub use follower::{
    JuvenilePredatorFollowAdultCandidate, JuvenilePredatorFollowTarget,
    is_active_adult_fauna_member, requires_juvenile_predator_follow_target,
    select_juvenile_predator_follow_adult,
};
pub use herd::{
    BelongsToHerd, FaunaHerd, FaunaHerdActiveCounts, FaunaHerdCapacity, FaunaHerdId, FaunaHerdKey,
    FaunaHerdMembers, active_herd_counts, active_herd_counts_with_pregnancy,
    cleanup_inactive_herd_memberships, is_active_herd_member,
};
pub use lifecycle::{WildlifeLifecyclePlugin, convert_wildlife_entity_to_carcass};
pub use reproduction::{
    FaunaBirthCooldownTimer, FaunaGestationTimer, FaunaMatingBlocker, FaunaMatingCandidate,
    FaunaMatingEligibility, FaunaMatingHerdState, FaunaPregnancy, FaunaReproductionStatus,
    WildlifeReproductionPlugin, WildlifeReproductionRuntimeRequest, WildlifeReproductionSet,
    collect_fauna_reproduction_status, collect_fauna_reproduction_statuses,
    fauna_mating_eligibility,
};

pub const WILDLIFE_SPECIES_ASSET_PATH: &str = "data/world/wildlife_species.ron";

const fn stable_wildlife_key_hash(key: &str) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    let mut hash = FNV_OFFSET_BASIS;
    let bytes = key.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    hash
}

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
#[repr(transparent)]
pub struct WildlifeSpeciesId(u64);

impl WildlifeSpeciesId {
    pub const fn from_authored_key(key: &str) -> Self {
        Self::from_raw(stable_wildlife_key_hash(key))
    }

    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl fmt::Debug for WildlifeSpeciesId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("WildlifeSpeciesId({})", self.raw()))
    }
}

impl<'de> Deserialize<'de> for WildlifeSpeciesId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let key = String::deserialize(deserializer)?;
        Ok(Self::from_authored_key(&key))
    }
}

pub mod wildlife_visual_families {
    pub const DEER: &str = "wildlife:deer";
    pub const WILD_PIG: &str = "wildlife:wild_pig";
    pub const WOLF: &str = "wildlife:wolf";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WildlifePreyRole {
    NotPrey,
    Herbivore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WildlifePredatorDiet {
    HerbivoreWildlife,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WildlifeEcologyProfile {
    prey_role: WildlifePreyRole,
    predator_diet: Option<WildlifePredatorDiet>,
}

impl WildlifeEcologyProfile {
    pub const fn new(
        prey_role: WildlifePreyRole,
        predator_diet: Option<WildlifePredatorDiet>,
    ) -> Self {
        Self {
            prey_role,
            predator_diet,
        }
    }

    pub const fn prey_role(self) -> WildlifePreyRole {
        self.prey_role
    }

    pub const fn predator_diet(self) -> Option<WildlifePredatorDiet> {
        self.predator_diet
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WildlifeHuntProfile {
    carcass_kind: ResourceNodeKind,
    yield_amount: u32,
}

impl WildlifeHuntProfile {
    pub const fn new(carcass_kind: ResourceNodeKind, yield_amount: u32) -> Self {
        Self {
            carcass_kind,
            yield_amount,
        }
    }

    pub const fn carcass_kind(self) -> ResourceNodeKind {
        self.carcass_kind
    }

    pub const fn yield_amount(self) -> u32 {
        self.yield_amount
    }

    pub fn with_yield_multiplier(self, multiplier: f32) -> Self {
        debug_assert!(multiplier.is_finite());
        debug_assert!(multiplier >= 0.0);
        let scaled = ((self.yield_amount as f32) * multiplier).round();
        let yield_amount = if scaled <= 0.0 {
            0
        } else {
            scaled.clamp(1.0, u32::MAX as f32) as u32
        };

        Self {
            carcass_kind: self.carcass_kind,
            yield_amount,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WildlifeReproductionProfile {
    enabled: bool,
    gestation_duration: GameTimeDuration,
    birth_cooldown: GameTimeDuration,
    juvenile_maturation_duration: GameTimeDuration,
    litter_size: WildlifeLitterSizeRange,
    sex_ratio: WildlifeSexRatio,
    juvenile_movement_multiplier: f32,
    juvenile_scale_multiplier: f32,
    stage_hunt_policy: WildlifeStageHuntPolicy,
    capacity_hints: WildlifeCarryingCapacityHints,
}

impl WildlifeReproductionProfile {
    pub const fn enabled(self) -> bool {
        self.enabled
    }

    pub const fn gestation_duration(self) -> GameTimeDuration {
        self.gestation_duration
    }

    pub const fn birth_cooldown(self) -> GameTimeDuration {
        self.birth_cooldown
    }

    pub const fn juvenile_maturation_duration(self) -> GameTimeDuration {
        self.juvenile_maturation_duration
    }

    pub const fn litter_size(self) -> WildlifeLitterSizeRange {
        self.litter_size
    }

    pub const fn sex_ratio(self) -> WildlifeSexRatio {
        self.sex_ratio
    }

    pub const fn juvenile_movement_multiplier(self) -> f32 {
        self.juvenile_movement_multiplier
    }

    pub const fn juvenile_scale_multiplier(self) -> f32 {
        self.juvenile_scale_multiplier
    }

    pub const fn stage_hunt_policy(self) -> WildlifeStageHuntPolicy {
        self.stage_hunt_policy
    }

    pub const fn capacity_hints(self) -> WildlifeCarryingCapacityHints {
        self.capacity_hints
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WildlifeLitterSizeRange {
    min: u8,
    max: u8,
}

impl WildlifeLitterSizeRange {
    pub const fn min(self) -> u8 {
        self.min
    }

    pub const fn max(self) -> u8 {
        self.max
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WildlifeSexRatio {
    male_weight: u16,
    female_weight: u16,
}

impl WildlifeSexRatio {
    pub const fn male_weight(self) -> u16 {
        self.male_weight
    }

    pub const fn female_weight(self) -> u16 {
        self.female_weight
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WildlifeStageHuntPolicy {
    juvenile: WildlifeStageHuntProfile,
    adult: WildlifeStageHuntProfile,
}

impl WildlifeStageHuntPolicy {
    pub const fn juvenile(self) -> WildlifeStageHuntProfile {
        self.juvenile
    }

    pub const fn adult(self) -> WildlifeStageHuntProfile {
        self.adult
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WildlifeStageHuntProfile {
    huntable: bool,
    yield_multiplier: f32,
}

impl WildlifeStageHuntProfile {
    pub const fn new(huntable: bool, yield_multiplier: f32) -> Self {
        Self {
            huntable,
            yield_multiplier,
        }
    }

    pub const fn huntable(self) -> bool {
        self.huntable
    }

    pub const fn yield_multiplier(self) -> f32 {
        self.yield_multiplier
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WildlifeCarryingCapacityHints {
    target_population: u16,
    max_population: u16,
}

impl WildlifeCarryingCapacityHints {
    pub const fn target_population(self) -> u16 {
        self.target_population
    }

    pub const fn max_population(self) -> u16 {
        self.max_population
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WildlifeSpeciesDefinition {
    label: Box<str>,
    ai_species: ai::SpeciesId,
    ecology: WildlifeEcologyProfile,
    hunt: Option<WildlifeHuntProfile>,
    reproduction: Option<WildlifeReproductionProfile>,
    visual_family: Box<str>,
}

impl WildlifeSpeciesDefinition {
    pub fn label(&self) -> &str {
        &self.label
    }

    pub const fn ai_species(&self) -> ai::SpeciesId {
        self.ai_species
    }

    pub const fn ecology(&self) -> WildlifeEcologyProfile {
        self.ecology
    }

    pub const fn hunt(&self) -> Option<WildlifeHuntProfile> {
        self.hunt
    }

    pub const fn reproduction(&self) -> Option<WildlifeReproductionProfile> {
        self.reproduction
    }

    pub fn visual_family(&self) -> &str {
        &self.visual_family
    }
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct WildlifeSpeciesRegistry {
    ids: Box<[WildlifeSpeciesId]>,
    keys: Box<[Box<str>]>,
    definitions: Box<[WildlifeSpeciesDefinition]>,
    by_key: HashMap<Box<str>, WildlifeSpeciesId>,
    index_by_id: HashMap<WildlifeSpeciesId, usize>,
}

impl WildlifeSpeciesRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load wildlife species registry: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static CatalogLoadError> {
        static REGISTRY: OnceLock<Result<WildlifeSpeciesRegistry, CatalogLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, CatalogLoadError> {
        let node_catalog = load_gameplay_catalogs_from_assets()
            .map_err(|error| CatalogLoadError::InvalidDefinition {
                id: "wildlife_species_registry".into(),
                reason: format!("failed to load supporting gameplay catalogs: {error}")
                    .into_boxed_str(),
            })?
            .node_catalog;
        let asset = load_wildlife_species_asset()?;
        Self::from_asset(asset, &node_catalog)
    }

    pub fn from_asset(
        asset: WildlifeSpeciesCatalogAsset,
        node_catalog: &NodeCatalog,
    ) -> Result<Self, CatalogLoadError> {
        let mut ids = Vec::with_capacity(asset.species.len());
        let mut keys = Vec::with_capacity(asset.species.len());
        let mut definitions = Vec::with_capacity(asset.species.len());
        let mut by_key = HashMap::with_capacity(asset.species.len());
        let mut index_by_id = HashMap::with_capacity(asset.species.len());

        for authored in asset.species {
            if by_key.contains_key(authored.id.as_str()) {
                return Err(CatalogLoadError::DuplicateId {
                    id: authored.id.into_boxed_str(),
                });
            }

            let species = WildlifeSpeciesId::from_authored_key(&authored.id);
            if let Some(existing_index) = index_by_id.get(&species).copied() {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: authored.id.into_boxed_str(),
                    reason: format!(
                        "wildlife species id collides with authored id `{}`",
                        keys[existing_index]
                    )
                    .into_boxed_str(),
                });
            }

            let key = authored.id.clone().into_boxed_str();
            let definition = authored
                .into_definition(key.as_ref(), node_catalog)
                .map_err(|reason| CatalogLoadError::InvalidDefinition {
                    id: key.clone(),
                    reason: reason.into_boxed_str(),
                })?;

            let index = ids.len();
            ids.push(species);
            keys.push(key.clone());
            definitions.push(definition);
            by_key.insert(key, species);
            index_by_id.insert(species, index);
        }

        Ok(Self {
            ids: ids.into_boxed_slice(),
            keys: keys.into_boxed_slice(),
            definitions: definitions.into_boxed_slice(),
            by_key,
            index_by_id,
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = WildlifeSpeciesId> + '_ {
        self.ids.iter().copied()
    }

    pub fn resolve(&self, key: &str) -> Result<WildlifeSpeciesId, String> {
        self.by_key
            .get(key)
            .copied()
            .ok_or_else(|| format!("Unknown wildlife species id: {key}"))
    }

    pub fn contains(&self, species: WildlifeSpeciesId) -> bool {
        self.try_definition(species).is_some()
    }

    pub fn try_definition(&self, species: WildlifeSpeciesId) -> Option<&WildlifeSpeciesDefinition> {
        self.index_by_id
            .get(&species)
            .copied()
            .map(|index| &self.definitions[index])
    }

    pub fn definition(&self, species: WildlifeSpeciesId) -> &WildlifeSpeciesDefinition {
        self.try_definition(species).unwrap_or_else(|| {
            panic!(
                "unknown wildlife species id {:?}; resolve ids through the active wildlife species registry",
                species
            )
        })
    }

    pub fn try_key(&self, species: WildlifeSpeciesId) -> Option<&str> {
        self.index_by_id
            .get(&species)
            .copied()
            .map(|index| self.keys[index].as_ref())
    }

    pub fn key(&self, species: WildlifeSpeciesId) -> &str {
        self.try_key(species).unwrap_or_else(|| {
            panic!(
                "unknown wildlife species id {:?}; resolve ids through the active wildlife species registry",
                species
            )
        })
    }

    pub fn display_key(&self, species: WildlifeSpeciesId) -> String {
        self.try_key(species)
            .map(str::to_string)
            .unwrap_or_else(|| format!("unknown wildlife species {}", species.raw()))
    }

    pub fn try_label(&self, species: WildlifeSpeciesId) -> Option<&str> {
        self.try_definition(species)
            .map(WildlifeSpeciesDefinition::label)
    }

    pub fn label(&self, species: WildlifeSpeciesId) -> &str {
        self.definition(species).label()
    }

    pub fn ai_species_id(&self, species: WildlifeSpeciesId) -> ai::SpeciesId {
        self.definition(species).ai_species()
    }

    pub fn is_herbivore_prey(&self, species: WildlifeSpeciesId) -> bool {
        self.definition(species).ecology().prey_role() == WildlifePreyRole::Herbivore
    }

    pub fn is_predator(&self, species: WildlifeSpeciesId) -> bool {
        self.definition(species).ecology().predator_diet().is_some()
    }

    pub fn predator_can_target_prey(
        &self,
        predator_species: WildlifeSpeciesId,
        prey_species: WildlifeSpeciesId,
    ) -> bool {
        if predator_species == prey_species {
            return false;
        }

        match self.definition(predator_species).ecology().predator_diet() {
            Some(WildlifePredatorDiet::HerbivoreWildlife) => self.is_herbivore_prey(prey_species),
            None => false,
        }
    }

    pub fn is_huntable(&self, species: WildlifeSpeciesId) -> bool {
        self.hunt_profile(species).is_some()
    }

    pub fn is_huntable_at_stage(
        &self,
        species: WildlifeSpeciesId,
        maturity_stage: Option<ai::LivingMaturityStage>,
    ) -> bool {
        self.hunt_profile_for_stage(species, maturity_stage)
            .is_some()
    }

    pub fn hunt_profile_for_stage(
        &self,
        species: WildlifeSpeciesId,
        maturity_stage: Option<ai::LivingMaturityStage>,
    ) -> Option<WildlifeHuntProfile> {
        let hunt_profile = self.hunt_profile(species)?;
        let stage_profile = self.stage_hunt_profile(species, maturity_stage);
        stage_profile
            .huntable()
            .then(|| hunt_profile.with_yield_multiplier(stage_profile.yield_multiplier()))
    }

    pub fn stage_hunt_profile(
        &self,
        species: WildlifeSpeciesId,
        maturity_stage: Option<ai::LivingMaturityStage>,
    ) -> WildlifeStageHuntProfile {
        let maturity_stage = maturity_stage.unwrap_or(ai::LivingMaturityStage::Adult);
        if let Some(reproduction) = self.reproduction_profile(species) {
            return match maturity_stage {
                ai::LivingMaturityStage::Juvenile => reproduction.stage_hunt_policy().juvenile(),
                ai::LivingMaturityStage::Adult => reproduction.stage_hunt_policy().adult(),
            };
        }

        match maturity_stage {
            ai::LivingMaturityStage::Juvenile => WildlifeStageHuntProfile::new(false, 0.0),
            ai::LivingMaturityStage::Adult => WildlifeStageHuntProfile::new(true, 1.0),
        }
    }

    pub fn hunt_profile(&self, species: WildlifeSpeciesId) -> Option<WildlifeHuntProfile> {
        self.definition(species).hunt()
    }

    pub fn reproduction_profile(
        &self,
        species: WildlifeSpeciesId,
    ) -> Option<WildlifeReproductionProfile> {
        self.definition(species).reproduction()
    }

    pub fn visual_family(&self, species: WildlifeSpeciesId) -> &str {
        self.definition(species).visual_family()
    }
}

impl Default for WildlifeSpeciesRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Debug, Deserialize)]
pub struct WildlifeSpeciesCatalogAsset {
    species: Vec<WildlifeSpeciesAsset>,
}

#[derive(Debug, Deserialize)]
struct WildlifeSpeciesAsset {
    id: String,
    label: String,
    visual_family: String,
    ecology: WildlifeEcologyAsset,
    hunt: Option<WildlifeHuntAsset>,
    reproduction: Option<WildlifeReproductionAsset>,
}

#[derive(Debug, Deserialize)]
struct WildlifeEcologyAsset {
    prey_role: WildlifePreyRoleAsset,
    predator_diet: Option<WildlifePredatorDietAsset>,
}

#[derive(Debug, Deserialize)]
enum WildlifePreyRoleAsset {
    NotPrey,
    Herbivore,
}

#[derive(Debug, Deserialize)]
enum WildlifePredatorDietAsset {
    HerbivoreWildlife,
}

#[derive(Debug, Deserialize)]
struct WildlifeHuntAsset {
    carcass_node: String,
    yield_amount: u32,
}

#[derive(Debug, Deserialize)]
struct WildlifeReproductionAsset {
    enabled: bool,
    gestation_duration: GameTimeDuration,
    birth_cooldown: GameTimeDuration,
    juvenile_maturation_duration: GameTimeDuration,
    litter_size: WildlifeLitterSizeAsset,
    sex_ratio: WildlifeSexRatioAsset,
    juvenile_movement_multiplier: f32,
    juvenile_scale_multiplier: f32,
    stage_hunt_policy: WildlifeStageHuntPolicyAsset,
    capacity_hints: WildlifeCarryingCapacityAsset,
}

#[derive(Debug, Deserialize)]
struct WildlifeLitterSizeAsset {
    min: u8,
    max: u8,
}

#[derive(Debug, Deserialize)]
struct WildlifeSexRatioAsset {
    male_weight: u16,
    female_weight: u16,
}

#[derive(Debug, Deserialize)]
struct WildlifeStageHuntPolicyAsset {
    juvenile: WildlifeStageHuntAsset,
    adult: WildlifeStageHuntAsset,
}

#[derive(Debug, Deserialize)]
struct WildlifeStageHuntAsset {
    huntable: bool,
    yield_multiplier: f32,
}

#[derive(Debug, Deserialize)]
struct WildlifeCarryingCapacityAsset {
    target_population: u16,
    max_population: u16,
}

impl WildlifeSpeciesAsset {
    fn into_definition(
        self,
        key: &str,
        node_catalog: &NodeCatalog,
    ) -> Result<WildlifeSpeciesDefinition, String> {
        let Self {
            id: _,
            label,
            visual_family,
            ecology,
            hunt,
            reproduction,
        } = self;

        if label.trim().is_empty() {
            return Err("label must not be empty".to_string());
        }
        if visual_family.trim().is_empty() {
            return Err("visual_family must not be empty".to_string());
        }

        let hunt = hunt
            .map(|hunt| hunt.into_runtime(node_catalog))
            .transpose()?;
        let reproduction = reproduction
            .map(|reproduction| reproduction.into_runtime(hunt.is_some()))
            .transpose()?;

        Ok(WildlifeSpeciesDefinition {
            label: label.into_boxed_str(),
            ai_species: ai::SpeciesId::from_authored_key(key),
            ecology: ecology.into_runtime(),
            hunt,
            reproduction,
            visual_family: visual_family.into_boxed_str(),
        })
    }
}

impl WildlifeEcologyAsset {
    fn into_runtime(self) -> WildlifeEcologyProfile {
        WildlifeEcologyProfile::new(
            self.prey_role.into_runtime(),
            self.predator_diet
                .map(WildlifePredatorDietAsset::into_runtime),
        )
    }
}

impl WildlifePreyRoleAsset {
    const fn into_runtime(self) -> WildlifePreyRole {
        match self {
            Self::NotPrey => WildlifePreyRole::NotPrey,
            Self::Herbivore => WildlifePreyRole::Herbivore,
        }
    }
}

impl WildlifePredatorDietAsset {
    const fn into_runtime(self) -> WildlifePredatorDiet {
        match self {
            Self::HerbivoreWildlife => WildlifePredatorDiet::HerbivoreWildlife,
        }
    }
}

impl WildlifeHuntAsset {
    fn into_runtime(self, node_catalog: &NodeCatalog) -> Result<WildlifeHuntProfile, String> {
        if self.yield_amount == 0 {
            return Err("hunt yield_amount must be greater than zero".to_string());
        }

        let carcass_kind = node_catalog.resolve(&self.carcass_node).map_err(|error| {
            format!("unknown hunt carcass node `{}`: {error}", self.carcass_node)
        })?;
        let definition = node_catalog.definition(carcass_kind);
        if !definition.has_role(node_roles::CARCASS_SOURCE) {
            let role = node_catalog
                .role_key(node_roles::CARCASS_SOURCE)
                .unwrap_or("carcass_source");
            return Err(format!(
                "hunt carcass node `{}` must have role `{role}`",
                self.carcass_node
            ));
        }
        let Some(resource) = definition.primary_fixed_resource() else {
            return Err(format!(
                "hunt carcass node `{}` must expose a fixed primary resource",
                self.carcass_node
            ));
        };
        if definition.facet_definition_for_resource(resource).is_none() {
            return Err(format!(
                "hunt carcass node `{}` must expose a harvest facet for its fixed resource",
                self.carcass_node
            ));
        }

        Ok(WildlifeHuntProfile::new(carcass_kind, self.yield_amount))
    }
}

impl WildlifeReproductionAsset {
    fn into_runtime(
        self,
        species_has_hunt_profile: bool,
    ) -> Result<WildlifeReproductionProfile, String> {
        validate_positive_duration("reproduction gestation_duration", self.gestation_duration)?;
        validate_positive_duration("reproduction birth_cooldown", self.birth_cooldown)?;
        validate_positive_duration(
            "reproduction juvenile_maturation_duration",
            self.juvenile_maturation_duration,
        )?;
        let litter_size = self.litter_size.into_runtime()?;
        let sex_ratio = self.sex_ratio.into_runtime()?;
        validate_positive_multiplier(
            "reproduction juvenile_movement_multiplier",
            self.juvenile_movement_multiplier,
        )?;
        validate_positive_multiplier(
            "reproduction juvenile_scale_multiplier",
            self.juvenile_scale_multiplier,
        )?;
        let stage_hunt_policy = self
            .stage_hunt_policy
            .into_runtime(species_has_hunt_profile)?;
        let capacity_hints = self.capacity_hints.into_runtime()?;

        Ok(WildlifeReproductionProfile {
            enabled: self.enabled,
            gestation_duration: self.gestation_duration,
            birth_cooldown: self.birth_cooldown,
            juvenile_maturation_duration: self.juvenile_maturation_duration,
            litter_size,
            sex_ratio,
            juvenile_movement_multiplier: self.juvenile_movement_multiplier,
            juvenile_scale_multiplier: self.juvenile_scale_multiplier,
            stage_hunt_policy,
            capacity_hints,
        })
    }
}

impl WildlifeLitterSizeAsset {
    fn into_runtime(self) -> Result<WildlifeLitterSizeRange, String> {
        if self.min == 0 {
            return Err("reproduction litter_size min must be greater than zero".to_string());
        }
        if self.max < self.min {
            return Err(
                "reproduction litter_size max must be greater than or equal to min".to_string(),
            );
        }
        Ok(WildlifeLitterSizeRange {
            min: self.min,
            max: self.max,
        })
    }
}

impl WildlifeSexRatioAsset {
    fn into_runtime(self) -> Result<WildlifeSexRatio, String> {
        if self.male_weight == 0 || self.female_weight == 0 {
            return Err(
                "reproduction sex_ratio male_weight and female_weight must both be greater than zero"
                    .to_string(),
            );
        }
        Ok(WildlifeSexRatio {
            male_weight: self.male_weight,
            female_weight: self.female_weight,
        })
    }
}

impl WildlifeStageHuntPolicyAsset {
    fn into_runtime(
        self,
        species_has_hunt_profile: bool,
    ) -> Result<WildlifeStageHuntPolicy, String> {
        Ok(WildlifeStageHuntPolicy {
            juvenile: self
                .juvenile
                .into_runtime("juvenile", species_has_hunt_profile)?,
            adult: self.adult.into_runtime("adult", species_has_hunt_profile)?,
        })
    }
}

impl WildlifeStageHuntAsset {
    fn into_runtime(
        self,
        stage: &str,
        species_has_hunt_profile: bool,
    ) -> Result<WildlifeStageHuntProfile, String> {
        let label = format!("reproduction stage_hunt_policy {stage} yield_multiplier");
        if !self.yield_multiplier.is_finite() || self.yield_multiplier < 0.0 {
            return Err(format!("{label} must be finite and non-negative"));
        }
        if self.huntable {
            if !species_has_hunt_profile {
                return Err(format!(
                    "reproduction stage_hunt_policy {stage} cannot be huntable without a hunt profile"
                ));
            }
            if self.yield_multiplier <= 0.0 {
                return Err(format!("{label} must be greater than zero when huntable"));
            }
        }
        Ok(WildlifeStageHuntProfile {
            huntable: self.huntable,
            yield_multiplier: self.yield_multiplier,
        })
    }
}

impl WildlifeCarryingCapacityAsset {
    fn into_runtime(self) -> Result<WildlifeCarryingCapacityHints, String> {
        if self.target_population == 0 {
            return Err(
                "reproduction capacity_hints target_population must be greater than zero"
                    .to_string(),
            );
        }
        if self.max_population < self.target_population {
            return Err(
                "reproduction capacity_hints max_population must be greater than or equal to target_population"
                    .to_string(),
            );
        }
        Ok(WildlifeCarryingCapacityHints {
            target_population: self.target_population,
            max_population: self.max_population,
        })
    }
}

fn validate_positive_duration(label: &str, duration: GameTimeDuration) -> Result<(), String> {
    if duration.is_zero() {
        return Err(format!("{label} must be greater than zero"));
    }
    Ok(())
}

fn validate_positive_multiplier(label: &str, value: f32) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{label} must be finite and greater than zero"));
    }
    Ok(())
}

fn load_wildlife_species_asset() -> Result<WildlifeSpeciesCatalogAsset, CatalogLoadError> {
    let path = asset_path(WILDLIFE_SPECIES_ASSET_PATH);
    let content = std::fs::read_to_string(&path).map_err(|error| CatalogLoadError::ReadFailed {
        path: path.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })?;

    ron::from_str(&content).map_err(|error| CatalogLoadError::ParseFailed {
        path: path.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

fn asset_path(path: &str) -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::catalog::vanilla_ids::node_kinds;
    use crate::gameplay::economy::ResourceCatalog;

    #[test]
    fn wildlife_species_registry_loads_vanilla_species_from_assets() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let registry = WildlifeSpeciesRegistry::from_asset(
            load_wildlife_species_asset().unwrap(),
            &node_catalog,
        )
        .unwrap();

        let deer = registry.definition(registry.resolve("deer").unwrap());
        assert_eq!(deer.label(), "Deer");
        assert_eq!(deer.ai_species(), ai::species_ids::DEER);
        assert_eq!(deer.visual_family(), wildlife_visual_families::DEER);
        assert_eq!(
            deer.ecology(),
            WildlifeEcologyProfile::new(WildlifePreyRole::Herbivore, None)
        );
        assert_eq!(
            deer.hunt(),
            Some(WildlifeHuntProfile::new(node_kinds::DEER_CARCASS, 10))
        );
        assert_vanilla_deer_reproduction(deer.reproduction().unwrap());

        let wild_pig = registry.definition(registry.resolve("wild_pig").unwrap());
        assert_eq!(wild_pig.label(), "Wild Pig");
        assert_eq!(wild_pig.ai_species(), ai::species_ids::WILD_PIG);
        assert_eq!(wild_pig.visual_family(), wildlife_visual_families::WILD_PIG);
        assert_eq!(
            wild_pig.ecology(),
            WildlifeEcologyProfile::new(WildlifePreyRole::Herbivore, None)
        );
        assert_eq!(
            wild_pig.hunt(),
            Some(WildlifeHuntProfile::new(node_kinds::WILD_PIG_CARCASS, 12))
        );
        assert_vanilla_wild_pig_reproduction(wild_pig.reproduction().unwrap());

        let wolf = registry.definition(registry.resolve("wolf").unwrap());
        assert_eq!(wolf.label(), "Wolf");
        assert_eq!(wolf.ai_species(), ai::species_ids::WOLF);
        assert_eq!(wolf.visual_family(), wildlife_visual_families::WOLF);
        assert_eq!(
            wolf.ecology(),
            WildlifeEcologyProfile::new(
                WildlifePreyRole::NotPrey,
                Some(WildlifePredatorDiet::HerbivoreWildlife),
            )
        );
        assert_eq!(wolf.hunt(), None);
        assert_vanilla_wolf_reproduction(wolf.reproduction().unwrap());
    }

    #[test]
    fn wildlife_species_registry_reads_visual_family_from_authored_data() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let registry = WildlifeSpeciesRegistry::from_asset(
            WildlifeSpeciesCatalogAsset {
                species: vec![WildlifeSpeciesAsset {
                    id: "elk".to_string(),
                    label: "Elk".to_string(),
                    visual_family: "wildlife:elk".to_string(),
                    ecology: authored_ecology_asset(),
                    hunt: None,
                    reproduction: None,
                }],
            },
            &node_catalog,
        )
        .unwrap();

        let elk = registry.resolve("elk").unwrap();

        assert_eq!(registry.visual_family(elk), "wildlife:elk");
    }

    #[test]
    fn authored_species_hunt_profiles_drive_carcass_drops_without_code_specific_ids() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let registry = WildlifeSpeciesRegistry::from_asset(
            WildlifeSpeciesCatalogAsset {
                species: vec![WildlifeSpeciesAsset {
                    id: "elk".to_string(),
                    label: "Elk".to_string(),
                    visual_family: wildlife_visual_families::DEER.to_string(),
                    ecology: authored_ecology_asset(),
                    hunt: Some(WildlifeHuntAsset {
                        carcass_node: "deer_carcass".to_string(),
                        yield_amount: 7,
                    }),
                    reproduction: None,
                }],
            },
            &node_catalog,
        )
        .unwrap();

        let elk = registry.resolve("elk").unwrap();
        let hunt = registry.hunt_profile(elk).unwrap();

        assert_eq!(hunt, WildlifeHuntProfile::new(node_kinds::DEER_CARCASS, 7));
        assert!(registry.is_huntable_at_stage(elk, Some(ai::LivingMaturityStage::Adult)));
        assert!(!registry.is_huntable_at_stage(elk, Some(ai::LivingMaturityStage::Juvenile)));
        assert_eq!(
            registry.hunt_profile_for_stage(elk, Some(ai::LivingMaturityStage::Adult)),
            Some(WildlifeHuntProfile::new(node_kinds::DEER_CARCASS, 7))
        );
        assert_eq!(
            registry.hunt_profile_for_stage(elk, Some(ai::LivingMaturityStage::Juvenile)),
            None
        );
        assert_eq!(
            crate::gameplay::world::CarcassDrop::for_species_in(&registry, elk).unwrap(),
            crate::gameplay::world::CarcassDrop::new(7, node_kinds::DEER_CARCASS)
        );
    }

    #[test]
    fn wildlife_species_registry_loads_reproduction_profiles_from_authored_data() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let asset: WildlifeSpeciesCatalogAsset = ron::from_str(
            r#"
            WildlifeSpeciesCatalogAsset(
                species: [
                    WildlifeSpeciesAsset(
                        id: "elk",
                        label: "Elk",
                        visual_family: "wildlife:elk",
                        ecology: (
                            prey_role: Herbivore,
                            predator_diet: None,
                        ),
                        hunt: Some(WildlifeHuntAsset(
                            carcass_node: "deer_carcass",
                            yield_amount: 7,
                        )),
                        reproduction: Some(WildlifeReproductionAsset(
                            enabled: true,
                            gestation_duration: (hours: 120.0),
                            birth_cooldown: (hours: 240.0),
                            juvenile_maturation_duration: (hours: 720.0),
                            litter_size: WildlifeLitterSizeAsset(min: 1, max: 2),
                            sex_ratio: WildlifeSexRatioAsset(male_weight: 1, female_weight: 1),
                            juvenile_movement_multiplier: 0.75,
                            juvenile_scale_multiplier: 0.65,
                            stage_hunt_policy: WildlifeStageHuntPolicyAsset(
                                juvenile: WildlifeStageHuntAsset(
                                    huntable: false,
                                    yield_multiplier: 0.0,
                                ),
                                adult: WildlifeStageHuntAsset(
                                    huntable: true,
                                    yield_multiplier: 1.0,
                                ),
                            ),
                            capacity_hints: WildlifeCarryingCapacityAsset(
                                target_population: 8,
                                max_population: 12,
                            ),
                        )),
                    ),
                ],
            )
            "#,
        )
        .unwrap();
        let registry = WildlifeSpeciesRegistry::from_asset(asset, &node_catalog).unwrap();

        let elk = registry.resolve("elk").unwrap();
        let profile = registry.reproduction_profile(elk).unwrap();

        assert!(profile.enabled());
        assert_eq!(
            profile.gestation_duration(),
            GameTimeDuration::from_hours(120)
        );
        assert_eq!(profile.birth_cooldown(), GameTimeDuration::from_hours(240));
        assert_eq!(
            profile.juvenile_maturation_duration(),
            GameTimeDuration::from_hours(720)
        );
        assert_eq!(profile.litter_size().min(), 1);
        assert_eq!(profile.litter_size().max(), 2);
        assert_eq!(profile.sex_ratio().male_weight(), 1);
        assert_eq!(profile.sex_ratio().female_weight(), 1);
        assert_eq!(profile.juvenile_movement_multiplier(), 0.75);
        assert_eq!(profile.juvenile_scale_multiplier(), 0.65);
        assert!(!profile.stage_hunt_policy().juvenile().huntable());
        assert_eq!(
            profile.stage_hunt_policy().juvenile().yield_multiplier(),
            0.0
        );
        assert!(profile.stage_hunt_policy().adult().huntable());
        assert_eq!(profile.stage_hunt_policy().adult().yield_multiplier(), 1.0);
        assert!(!registry.is_huntable_at_stage(elk, Some(ai::LivingMaturityStage::Juvenile)));
        assert!(registry.is_huntable_at_stage(elk, Some(ai::LivingMaturityStage::Adult)));
        assert_eq!(
            registry.hunt_profile_for_stage(elk, Some(ai::LivingMaturityStage::Adult)),
            Some(WildlifeHuntProfile::new(node_kinds::DEER_CARCASS, 7))
        );
        assert_eq!(profile.capacity_hints().target_population(), 8);
        assert_eq!(profile.capacity_hints().max_population(), 12);
        assert_eq!(registry.hunt_profile(elk).unwrap().yield_amount(), 7);
    }

    #[test]
    fn wildlife_species_registry_answers_predator_prey_questions_from_authored_ecology() {
        let registry = WildlifeSpeciesRegistry::shared();
        let deer = registry.resolve("deer").unwrap();
        let wild_pig = registry.resolve("wild_pig").unwrap();
        let wolf = registry.resolve("wolf").unwrap();

        assert!(registry.is_herbivore_prey(deer));
        assert!(registry.is_herbivore_prey(wild_pig));
        assert!(!registry.is_herbivore_prey(wolf));
        assert!(registry.is_predator(wolf));
        assert!(!registry.is_predator(deer));
        assert!(registry.predator_can_target_prey(wolf, deer));
        assert!(registry.predator_can_target_prey(wolf, wild_pig));
        assert!(!registry.predator_can_target_prey(wolf, wolf));
        assert!(!registry.predator_can_target_prey(deer, wild_pig));
        assert!(!registry.is_huntable(wolf));
        assert_eq!(
            crate::gameplay::world::CarcassDrop::for_species_in(registry, wolf),
            None
        );
    }

    #[test]
    fn wildlife_species_registry_accepts_disabled_reproduction_profile_metadata() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let mut reproduction = authored_reproduction_asset(false);
        reproduction.stage_hunt_policy.adult.huntable = false;
        reproduction.stage_hunt_policy.adult.yield_multiplier = 0.0;
        let registry = WildlifeSpeciesRegistry::from_asset(
            WildlifeSpeciesCatalogAsset {
                species: vec![authored_elk_species(None, Some(reproduction))],
            },
            &node_catalog,
        )
        .unwrap();

        let elk = registry.resolve("elk").unwrap();
        let profile = registry.reproduction_profile(elk).unwrap();

        assert!(!profile.enabled());
        assert!(!registry.is_huntable(elk));
        assert!(!profile.stage_hunt_policy().adult().huntable());
        assert_eq!(profile.stage_hunt_policy().adult().yield_multiplier(), 0.0);
    }

    #[test]
    fn wildlife_reproduction_profiles_reject_invalid_authored_values() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();

        let mut reproduction = authored_reproduction_asset(true);
        reproduction.gestation_duration = GameTimeDuration::default();
        assert_reproduction_rejected(
            &node_catalog,
            Some(authored_hunt_asset()),
            reproduction,
            "reproduction gestation_duration must be greater than zero",
        );

        let mut reproduction = authored_reproduction_asset(true);
        reproduction.litter_size.max = 0;
        assert_reproduction_rejected(
            &node_catalog,
            Some(authored_hunt_asset()),
            reproduction,
            "reproduction litter_size max must be greater than or equal to min",
        );

        let mut reproduction = authored_reproduction_asset(true);
        reproduction.sex_ratio.female_weight = 0;
        assert_reproduction_rejected(
            &node_catalog,
            Some(authored_hunt_asset()),
            reproduction,
            "reproduction sex_ratio male_weight and female_weight must both be greater than zero",
        );

        let mut reproduction = authored_reproduction_asset(true);
        reproduction.juvenile_scale_multiplier = f32::INFINITY;
        assert_reproduction_rejected(
            &node_catalog,
            Some(authored_hunt_asset()),
            reproduction,
            "reproduction juvenile_scale_multiplier must be finite and greater than zero",
        );

        let mut reproduction = authored_reproduction_asset(true);
        reproduction.stage_hunt_policy.adult.yield_multiplier = 0.0;
        assert_reproduction_rejected(
            &node_catalog,
            Some(authored_hunt_asset()),
            reproduction,
            "reproduction stage_hunt_policy adult yield_multiplier must be greater than zero when huntable",
        );

        let mut reproduction = authored_reproduction_asset(true);
        reproduction.capacity_hints.max_population = 7;
        assert_reproduction_rejected(
            &node_catalog,
            Some(authored_hunt_asset()),
            reproduction,
            "reproduction capacity_hints max_population must be greater than or equal to target_population",
        );

        let reproduction = authored_reproduction_asset(true);
        assert_reproduction_rejected(
            &node_catalog,
            None,
            reproduction,
            "reproduction stage_hunt_policy adult cannot be huntable without a hunt profile",
        );
    }

    fn assert_reproduction_rejected(
        node_catalog: &NodeCatalog,
        hunt: Option<WildlifeHuntAsset>,
        reproduction: WildlifeReproductionAsset,
        expected_reason: &str,
    ) {
        let error = WildlifeSpeciesRegistry::from_asset(
            WildlifeSpeciesCatalogAsset {
                species: vec![authored_elk_species(hunt, Some(reproduction))],
            },
            node_catalog,
        )
        .unwrap_err();

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "elk".into(),
                reason: expected_reason.into(),
            }
        );
    }

    fn authored_elk_species(
        hunt: Option<WildlifeHuntAsset>,
        reproduction: Option<WildlifeReproductionAsset>,
    ) -> WildlifeSpeciesAsset {
        WildlifeSpeciesAsset {
            id: "elk".to_string(),
            label: "Elk".to_string(),
            visual_family: "wildlife:elk".to_string(),
            ecology: authored_ecology_asset(),
            hunt,
            reproduction,
        }
    }

    fn authored_ecology_asset() -> WildlifeEcologyAsset {
        WildlifeEcologyAsset {
            prey_role: WildlifePreyRoleAsset::NotPrey,
            predator_diet: None,
        }
    }

    fn authored_hunt_asset() -> WildlifeHuntAsset {
        WildlifeHuntAsset {
            carcass_node: "deer_carcass".to_string(),
            yield_amount: 7,
        }
    }

    fn authored_reproduction_asset(enabled: bool) -> WildlifeReproductionAsset {
        WildlifeReproductionAsset {
            enabled,
            gestation_duration: GameTimeDuration::from_hours(120),
            birth_cooldown: GameTimeDuration::from_hours(240),
            juvenile_maturation_duration: GameTimeDuration::from_hours(720),
            litter_size: WildlifeLitterSizeAsset { min: 1, max: 2 },
            sex_ratio: WildlifeSexRatioAsset {
                male_weight: 1,
                female_weight: 1,
            },
            juvenile_movement_multiplier: 0.75,
            juvenile_scale_multiplier: 0.65,
            stage_hunt_policy: WildlifeStageHuntPolicyAsset {
                juvenile: WildlifeStageHuntAsset {
                    huntable: false,
                    yield_multiplier: 0.0,
                },
                adult: WildlifeStageHuntAsset {
                    huntable: true,
                    yield_multiplier: 1.0,
                },
            },
            capacity_hints: WildlifeCarryingCapacityAsset {
                target_population: 8,
                max_population: 12,
            },
        }
    }

    fn assert_vanilla_deer_reproduction(profile: WildlifeReproductionProfile) {
        assert!(profile.enabled());
        assert_eq!(
            profile.gestation_duration(),
            GameTimeDuration::from_hours(1080)
        );
        assert_eq!(profile.birth_cooldown(), GameTimeDuration::from_hours(2880));
        assert_eq!(
            profile.juvenile_maturation_duration(),
            GameTimeDuration::from_hours(5760)
        );
        assert_eq!(profile.litter_size().min(), 1);
        assert_eq!(profile.litter_size().max(), 2);
        assert_eq!(profile.sex_ratio().male_weight(), 1);
        assert_eq!(profile.sex_ratio().female_weight(), 1);
        assert_eq!(profile.juvenile_movement_multiplier(), 0.75);
        assert_eq!(profile.juvenile_scale_multiplier(), 0.65);
        assert!(!profile.stage_hunt_policy().juvenile().huntable());
        assert_eq!(
            profile.stage_hunt_policy().juvenile().yield_multiplier(),
            0.0
        );
        assert!(profile.stage_hunt_policy().adult().huntable());
        assert_eq!(profile.stage_hunt_policy().adult().yield_multiplier(), 1.0);
        assert_eq!(profile.capacity_hints().target_population(), 12);
        assert_eq!(profile.capacity_hints().max_population(), 18);
    }

    fn assert_vanilla_wild_pig_reproduction(profile: WildlifeReproductionProfile) {
        assert!(profile.enabled());
        assert_eq!(
            profile.gestation_duration(),
            GameTimeDuration::from_hours(360)
        );
        assert_eq!(profile.birth_cooldown(), GameTimeDuration::from_hours(1440));
        assert_eq!(
            profile.juvenile_maturation_duration(),
            GameTimeDuration::from_hours(2880)
        );
        assert_eq!(profile.litter_size().min(), 2);
        assert_eq!(profile.litter_size().max(), 4);
        assert_eq!(profile.sex_ratio().male_weight(), 1);
        assert_eq!(profile.sex_ratio().female_weight(), 1);
        assert_eq!(profile.juvenile_movement_multiplier(), 0.8);
        assert_eq!(profile.juvenile_scale_multiplier(), 0.55);
        assert!(!profile.stage_hunt_policy().juvenile().huntable());
        assert_eq!(
            profile.stage_hunt_policy().juvenile().yield_multiplier(),
            0.0
        );
        assert!(profile.stage_hunt_policy().adult().huntable());
        assert_eq!(profile.stage_hunt_policy().adult().yield_multiplier(), 1.0);
        assert_eq!(profile.capacity_hints().target_population(), 8);
        assert_eq!(profile.capacity_hints().max_population(), 12);
    }

    fn assert_vanilla_wolf_reproduction(profile: WildlifeReproductionProfile) {
        assert!(profile.enabled());
        assert_eq!(
            profile.gestation_duration(),
            GameTimeDuration::from_hours(1512)
        );
        assert_eq!(profile.birth_cooldown(), GameTimeDuration::from_hours(4320));
        assert_eq!(
            profile.juvenile_maturation_duration(),
            GameTimeDuration::from_hours(4320)
        );
        assert_eq!(profile.litter_size().min(), 3);
        assert_eq!(profile.litter_size().max(), 6);
        assert_eq!(profile.sex_ratio().male_weight(), 1);
        assert_eq!(profile.sex_ratio().female_weight(), 1);
        assert_eq!(profile.juvenile_movement_multiplier(), 0.85);
        assert_eq!(profile.juvenile_scale_multiplier(), 0.6);
        assert!(!profile.stage_hunt_policy().juvenile().huntable());
        assert_eq!(
            profile.stage_hunt_policy().juvenile().yield_multiplier(),
            0.0
        );
        assert!(!profile.stage_hunt_policy().adult().huntable());
        assert_eq!(profile.stage_hunt_policy().adult().yield_multiplier(), 0.0);
        assert_eq!(profile.capacity_hints().target_population(), 6);
        assert_eq!(profile.capacity_hints().max_population(), 10);
    }
}
