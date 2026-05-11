use std::marker::PhantomData;

use bevy::reflect::TypePath;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use strum::{AsRefStr, EnumIter, EnumString};

use crate::gameplay::crafting::{RecipeCatalog, RecipeId};
use crate::gameplay::world::GameTimeDuration;
use crate::prelude::*;

pub const fn stable_authored_key_hash(key: &str) -> u64 {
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
pub struct AuthoredId<Tag: TypePath + Send + Sync + 'static>(
    u64,
    #[reflect(ignore)] PhantomData<fn() -> Tag>,
);

impl<Tag: TypePath + Send + Sync + 'static> AuthoredId<Tag> {
    pub const fn from_authored_key(key: &str) -> Self {
        Self::from_raw(stable_authored_key_hash(key))
    }

    pub const fn from_raw(raw: u64) -> Self {
        Self(raw, PhantomData)
    }

    pub const fn raw(&self) -> u64 {
        self.0
    }
}

impl<Tag: TypePath + Send + Sync + 'static> fmt::Debug for AuthoredId<Tag> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tag_name = std::any::type_name::<Tag>()
            .rsplit("::")
            .next()
            .unwrap_or("AuthoredId");
        let type_name = tag_name.strip_suffix("Tag").unwrap_or(tag_name);
        write!(f, "{type_name}({})", self.raw())
    }
}

impl<Tag: TypePath + Send + Sync + 'static> Serialize for AuthoredId<Tag> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_u64(self.raw())
    }
}

impl<'de, Tag> Deserialize<'de> for AuthoredId<Tag>
where
    Tag: TypePath + Send + Sync + 'static,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let key = String::deserialize(deserializer)?;
        Ok(Self::from_authored_key(&key))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceIdTag;

pub type ResourceId = AuthoredId<ResourceIdTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceConceptTag;

pub type ResourceConcept = AuthoredId<ResourceConceptTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceSemanticIdTag;

pub type ResourceSemanticId = AuthoredId<ResourceSemanticIdTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceSemanticGroupIdTag;

pub type ResourceSemanticGroupId = AuthoredId<ResourceSemanticGroupIdTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceIconIdTag;

pub type ResourceIconId = AuthoredId<ResourceIconIdTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ProductionSupportActivityTag;

pub type ProductionSupportActivity = AuthoredId<ProductionSupportActivityTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct LoosePileVisualKindTag;

pub type LoosePileVisualKind = AuthoredId<LoosePileVisualKindTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceFamilyTag;

pub type ResourceFamilyId = AuthoredId<ResourceFamilyTag>;
pub type ResourceFamily = ResourceFamilyId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct HarvestAccessRequirementTag;

pub type HarvestAccessRequirementId = AuthoredId<HarvestAccessRequirementTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceSpoilage {
    shelf_life: GameTimeDuration,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, AsRefStr, EnumIter, EnumString,
)]
#[strum(serialize_all = "snake_case")]
pub enum FoodPreferenceTier {
    Fresh,
    Preserved,
    LastResort,
}

impl FoodPreferenceTier {
    pub fn from_authored_key(key: &str) -> Result<Self, String> {
        key.parse()
            .map_err(|_| format!("Unknown food preference tier: {key}"))
    }

    pub const fn authored_key(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Preserved => "preserved",
            Self::LastResort => "last_resort",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceConsumptionProfile {
    pub hunger_relief: f32,
    pub meal_value: u16,
    pub duration: GameTimeDuration,
    pub preference_tier: FoodPreferenceTier,
}

impl Eq for ResourceConsumptionProfile {}

impl ResourceConsumptionProfile {
    pub const DEFAULT_HUNGER_RELIEF: f32 = 70.0;
    pub const DEFAULT_MEAL_VALUE: u16 = 10;

    pub const fn new(
        hunger_relief: f32,
        meal_value: u16,
        duration: GameTimeDuration,
        preference_tier: FoodPreferenceTier,
    ) -> Self {
        Self {
            hunger_relief,
            meal_value,
            duration,
            preference_tier,
        }
    }

    pub const fn meal_value_for_amount(self, amount: u32) -> u32 {
        (self.meal_value as u32).saturating_mul(amount)
    }
}

impl ResourceSpoilage {
    pub const fn new(shelf_life: GameTimeDuration) -> Self {
        Self { shelf_life }
    }

    pub const fn shelf_life(self) -> GameTimeDuration {
        self.shelf_life
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResourceUiPresentation {
    pub icon: Option<ResourceIconRef>,
    pub stock_summary_order: Option<u16>,
    pub source_mix_order: Option<u16>,
    pub target: Option<ResourceTargetUiPresentation>,
    pub production_support: Option<ResourceProductionSupport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceIconRef {
    pub icon_key: String,
    pub icon: ResourceIconId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResourcePresentation {
    pub loose_pile_visual: Option<LoosePileVisualKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceProductionSupport {
    pub recipe_id: String,
    pub required_building_id: Option<String>,
    pub posture: Option<ProductionSupportPosture>,
    pub progress_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionSupportPosture {
    pub activity_key: String,
    pub activity: ProductionSupportActivity,
    pub output_ready_text: String,
    pub portable_ready_text: String,
    pub workstation_ready_text: String,
    pub workstation_inactive_text: Option<String>,
}

impl ResourceProductionSupport {
    pub fn resolve_recipe(&self, recipe_catalog: &RecipeCatalog) -> Result<RecipeId, String> {
        recipe_catalog.resolve(&self.recipe_id)
    }
}

impl ResourceIconRef {
    pub fn from_authored_key(icon_key: String) -> Result<Self, String> {
        let trimmed = icon_key.trim();
        if trimmed.is_empty() {
            return Err("resource icon id must not be empty".to_string());
        }

        Ok(Self {
            icon_key: trimmed.to_string(),
            icon: ResourceIconId::from_authored_key(trimmed),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ResourceTargetUiPresentation {
    pub order: u16,
    #[serde(default = "default_resource_target_adjustment_step")]
    pub adjustment_step: u32,
    #[serde(default)]
    pub default_amount: u32,
}

const fn default_resource_target_adjustment_step() -> u32 {
    4
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceDefinition {
    pub label: String,
    pub compact_label: Option<String>,
    pub summary_label: Option<String>,
    pub family: ResourceFamily,
    pub semantics: Vec<ResourceSemanticId>,
    pub spoilage: Option<ResourceSpoilage>,
    pub consumption: Option<ResourceConsumptionProfile>,
    pub ui: ResourceUiPresentation,
    pub presentation: ResourcePresentation,
}

impl ResourceDefinition {
    /// Returns the initial spoilage duration for this resource, if perishable.
    pub fn initial_spoilage_duration(&self) -> Option<GameTimeDuration> {
        self.spoilage.map(ResourceSpoilage::shelf_life)
    }

    pub fn has_semantic(&self, semantic: ResourceSemanticId) -> bool {
        self.semantics.contains(&semantic)
    }

    pub fn consumption_profile(&self) -> Option<ResourceConsumptionProfile> {
        self.consumption
    }

    /// Returns true if this resource is perishable (has finite shelf life).
    pub fn is_perishable(&self) -> bool {
        self.spoilage.is_some()
    }

    /// Returns the compact label, falling back to the main label if not set.
    pub fn compact_label(&self) -> &str {
        match self.compact_label {
            Some(ref label) => label,
            None => &self.label,
        }
    }

    /// Returns the summary label, falling back to the main label if not set.
    pub fn summary_label(&self) -> &str {
        match self.summary_label {
            Some(ref label) => label,
            None => &self.label,
        }
    }
}
