use serde::Deserialize;

use super::identity::{
    FoodPreferenceTier, LoosePileVisualKind, ProductionSupportActivity, ProductionSupportPosture,
    ResourceConcept, ResourceConsumptionProfile, ResourceDefinition, ResourceFamily,
    ResourceIconRef, ResourcePresentation, ResourceProductionSupport, ResourceSemanticId,
    ResourceTargetUiPresentation, ResourceUiPresentation,
};
use super::nodes::{
    ForestLifecyclePolicy, ForestWoodLifecycleLayer, ForestWoodLifecycleMembership,
    HarvestAccessRequirement, HarvestToolProfile, HarvestWorkProfile, ResourceNodeDefinition,
    ResourceNodeFacetDefinition, ResourceNodeKind, ResourceNodeLifecycleDefinition,
    ResourceNodePresentationFamily, ResourceNodeRole, ResourceSelector, WholeNodeRespawnPolicy,
};
use super::resource_catalog::ResourceCatalog;
use super::taxonomy::ResourceTaxonomyFamilyRule;
use super::validation::ResourceFamilyDefinition;
use crate::gameplay::economy::nodes::{
    AnnualRestockSpec, AuthoredRenewalSpec, SeasonalNodeProfile, SeasonalRenewalModifier,
};
use crate::gameplay::economy::{ReservationKind, SeasonalAsset};
use crate::gameplay::world::{GameTimeDuration, Season, WORLD_CALENDAR};
use crate::prelude::*;

#[derive(Debug, Deserialize)]
pub struct ResourceCatalogAsset {
    pub resources: Vec<ResourceDefinitionAsset>,
}

#[derive(Debug, Deserialize)]
pub struct ResourceFamilyCatalogAsset {
    pub families: Vec<ResourceFamilyDefinitionAsset>,
}

#[derive(Debug, Deserialize)]
pub struct ResourceFamilyDefinitionAsset {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub allowed_groups: Vec<String>,
    #[serde(default)]
    pub allows_perishable_resources: bool,
}

impl ResourceFamilyDefinitionAsset {
    pub fn into_definition(self) -> ResourceFamilyDefinition {
        ResourceFamilyDefinition::new(
            self.label,
            ResourceTaxonomyFamilyRule::new(self.allowed_groups, self.allows_perishable_resources),
        )
    }
}

#[derive(Debug, Deserialize)]
pub struct ResourceDefinitionAsset {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub compact_label: Option<String>,
    #[serde(default)]
    pub summary_label: Option<String>,
    pub family: ResourceFamily,
    #[serde(default)]
    pub concepts: Vec<String>,
    #[serde(default)]
    pub semantics: Vec<String>,
    #[serde(default)]
    pub spoilage: Option<ResourceSpoilageAsset>,
    #[serde(default)]
    pub consumption: ResourceConsumptionProfileAsset,
    #[serde(default)]
    pub ui: ResourceUiPresentationAsset,
    #[serde(default)]
    pub presentation: ResourcePresentationAsset,
}

impl ResourceDefinitionAsset {
    pub fn authored_concepts(&self) -> impl Iterator<Item = (&str, ResourceConcept)> + '_ {
        self.concepts.iter().map(|concept| {
            (
                concept.as_str(),
                ResourceConcept::from_authored_key(concept.as_str()),
            )
        })
    }

    pub fn authored_semantics(&self) -> impl Iterator<Item = (&str, ResourceSemanticId)> + '_ {
        self.semantics.iter().map(|semantic| {
            (
                semantic.as_str(),
                ResourceSemanticId::from_authored_key(semantic.as_str()),
            )
        })
    }

    pub fn into_definition(self) -> Result<ResourceDefinition, String> {
        let semantics = self
            .semantics
            .iter()
            .map(|s| ResourceSemanticId::from_authored_key(s.as_str()))
            .collect();
        let default_consumption = self.default_consumption_profile();
        let consumption = self
            .consumption
            .into_runtime(default_consumption, &self.id)?;

        Ok(ResourceDefinition {
            label: self.label,
            compact_label: self.compact_label,
            summary_label: self.summary_label,
            family: self.family,
            semantics,
            spoilage: self.spoilage.map(Into::into),
            consumption,
            ui: self.ui.into_runtime()?,
            presentation: self.presentation.into_runtime(),
        })
    }

    fn default_consumption_profile(&self) -> Option<ResourceConsumptionProfile> {
        self.default_food_preference_tier().map(|preference_tier| {
            ResourceConsumptionProfile::new(
                ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
                ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
                GameTimeDuration::from_hours(0),
                preference_tier,
            )
        })
    }

    fn default_food_preference_tier(&self) -> Option<FoodPreferenceTier> {
        if self.has_authored_semantic("fresh_edible") {
            Some(FoodPreferenceTier::Fresh)
        } else if self.has_authored_semantic("preserved_edible") {
            Some(FoodPreferenceTier::Preserved)
        } else if self.has_authored_semantic("last_resort_edible") {
            Some(FoodPreferenceTier::LastResort)
        } else {
            None
        }
    }

    fn has_authored_semantic(&self, semantic: &str) -> bool {
        self.semantics.iter().any(|candidate| candidate == semantic)
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ResourceSpoilageAsset {
    pub shelf_life_hours: u16,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ResourceConsumptionProfileAsset {
    #[serde(default)]
    pub hunger_relief: Option<f32>,
    #[serde(default)]
    pub meal_value: Option<u16>,
    #[serde(default)]
    pub duration_hours: Option<f32>,
    #[serde(default)]
    pub preference_tier: Option<String>,
}

impl ResourceConsumptionProfileAsset {
    fn into_runtime(
        self,
        default_profile: Option<ResourceConsumptionProfile>,
        resource_id: &str,
    ) -> Result<Option<ResourceConsumptionProfile>, String> {
        let authored = self.hunger_relief.is_some()
            || self.meal_value.is_some()
            || self.duration_hours.is_some()
            || self.preference_tier.is_some();

        let Some(default_profile) = default_profile else {
            return if authored {
                Err(format!(
                    "resource `{resource_id}` authors consumption metadata but is not a consumable food"
                ))
            } else {
                Ok(None)
            };
        };

        if !authored {
            return Ok(Some(default_profile));
        }

        let hunger_relief = match self.hunger_relief {
            Some(hunger_relief) if hunger_relief.is_finite() && hunger_relief >= 0.0 => {
                hunger_relief
            }
            Some(_) => {
                return Err(format!(
                    "resource `{resource_id}` consumption hunger_relief must be finite and non-negative"
                ));
            }
            None => default_profile.hunger_relief,
        };

        let meal_value = match self.meal_value {
            Some(meal_value) if meal_value > 0 => meal_value,
            Some(_) => {
                return Err(format!(
                    "resource `{resource_id}` consumption meal_value must be positive"
                ));
            }
            None => default_profile.meal_value,
        };

        let duration = match self.duration_hours {
            Some(duration_hours) if duration_hours.is_finite() && duration_hours >= 0.0 => {
                GameTimeDuration::from_hours_f32(duration_hours)
            }
            Some(_) => {
                return Err(format!(
                    "resource `{resource_id}` consumption duration_hours must be finite and non-negative"
                ));
            }
            None => default_profile.duration,
        };

        let preference_tier = match self.preference_tier {
            Some(preference_tier) => FoodPreferenceTier::from_authored_key(&preference_tier)
                .map_err(|_| {
                    format!(
                        "resource `{resource_id}` has unknown food preference tier `{preference_tier}`"
                    )
                })?,
            None => default_profile.preference_tier,
        };

        Ok(Some(ResourceConsumptionProfile::new(
            hunger_relief,
            meal_value,
            duration,
            preference_tier,
        )))
    }
}

impl From<ResourceConsumptionProfile> for ResourceConsumptionProfileAsset {
    fn from(value: ResourceConsumptionProfile) -> Self {
        Self {
            hunger_relief: Some(value.hunger_relief),
            meal_value: Some(value.meal_value),
            duration_hours: Some(value.duration.as_hours_f32()),
            preference_tier: Some(value.preference_tier.authored_key().to_string()),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ResourcePresentationAsset {
    #[serde(default)]
    pub loose_pile_visual: Option<String>,
}

impl ResourcePresentationAsset {
    fn into_runtime(self) -> ResourcePresentation {
        ResourcePresentation {
            loose_pile_visual: self
                .loose_pile_visual
                .as_deref()
                .map(LoosePileVisualKind::from_authored_key),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ResourceUiPresentationAsset {
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub stock_summary_order: Option<u16>,
    #[serde(default)]
    pub source_mix_order: Option<u16>,
    #[serde(default)]
    pub target: Option<ResourceTargetUiPresentation>,
    #[serde(default)]
    pub production_support: Option<ResourceProductionSupportAsset>,
}

impl ResourceUiPresentationAsset {
    fn into_runtime(self) -> Result<ResourceUiPresentation, String> {
        Ok(ResourceUiPresentation {
            icon: self
                .icon
                .map(ResourceIconRef::from_authored_key)
                .transpose()?,
            stock_summary_order: self.stock_summary_order,
            source_mix_order: self.source_mix_order,
            target: self.target,
            production_support: self
                .production_support
                .map(ResourceProductionSupportAsset::into_runtime)
                .transpose()?,
        })
    }
}

impl From<ResourceUiPresentation> for ResourceUiPresentationAsset {
    fn from(value: ResourceUiPresentation) -> Self {
        Self {
            icon: value.icon.map(|icon| icon.icon_key),
            stock_summary_order: value.stock_summary_order,
            source_mix_order: value.source_mix_order,
            target: value.target,
            production_support: value.production_support.map(Into::into),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResourceProductionSupportAsset {
    pub recipe: String,
    #[serde(default)]
    pub required_building: Option<String>,
    #[serde(default)]
    pub posture: Option<ProductionSupportPostureAsset>,
    pub progress_label: String,
}

impl ResourceProductionSupportAsset {
    fn into_runtime(self) -> Result<ResourceProductionSupport, String> {
        Ok(ResourceProductionSupport {
            recipe_id: self.recipe,
            required_building_id: self.required_building,
            posture: self
                .posture
                .map(ProductionSupportPostureAsset::into_runtime),
            progress_label: self.progress_label,
        })
    }
}

impl From<ResourceProductionSupport> for ResourceProductionSupportAsset {
    fn from(value: ResourceProductionSupport) -> Self {
        Self {
            recipe: value.recipe_id,
            required_building: value.required_building_id,
            posture: value.posture.map(Into::into),
            progress_label: value.progress_label,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProductionSupportPostureAsset {
    pub activity: String,
    pub output_ready_text: String,
    pub portable_ready_text: String,
    pub workstation_ready_text: String,
    #[serde(default)]
    pub workstation_inactive_text: Option<String>,
}

impl ProductionSupportPostureAsset {
    fn into_runtime(self) -> ProductionSupportPosture {
        let activity_key = self.activity;

        ProductionSupportPosture {
            activity: ProductionSupportActivity::from_authored_key(&activity_key),
            activity_key,
            output_ready_text: self.output_ready_text,
            portable_ready_text: self.portable_ready_text,
            workstation_ready_text: self.workstation_ready_text,
            workstation_inactive_text: self.workstation_inactive_text,
        }
    }
}

impl From<ProductionSupportPosture> for ProductionSupportPostureAsset {
    fn from(value: ProductionSupportPosture) -> Self {
        Self {
            activity: value.activity_key,
            output_ready_text: value.output_ready_text,
            portable_ready_text: value.portable_ready_text,
            workstation_ready_text: value.workstation_ready_text,
            workstation_inactive_text: value.workstation_inactive_text,
        }
    }
}

impl From<ResourceSpoilageAsset> for super::identity::ResourceSpoilage {
    fn from(value: ResourceSpoilageAsset) -> Self {
        super::identity::ResourceSpoilage::new(GameTimeDuration::from_hours(
            value.shelf_life_hours.into(),
        ))
    }
}

#[derive(Debug, Deserialize)]
pub struct NodeCatalogAsset {
    pub nodes: Vec<NodeDefinitionAsset>,
}

#[derive(Debug, Deserialize)]
pub struct ReservationPurposeCatalogAsset {
    pub purposes: Vec<ReservationPurposeAsset>,
}

#[derive(Debug, Deserialize)]
pub struct ReservationPurposeAsset {
    pub key: String,
    pub trace_label: String,
    pub kind: ReservationKind,
    pub validation_rule: String,
}

#[derive(Debug, Deserialize)]
pub struct NodeDefinitionAsset {
    pub id: String,
    pub label: String,
    pub presentation_family: String,
    #[serde(default)]
    pub roles: Vec<String>,
    #[serde(default)]
    pub occupies_cell: bool,
    #[serde(default)]
    pub whole_node_respawn: Option<WholeNodeRespawnPolicyAsset>,
    #[serde(default)]
    pub forest_lifecycle: Option<ForestLifecyclePolicyAsset>,
    #[serde(default)]
    pub forest_wood_lifecycle: Option<ForestWoodLifecycleMembershipAsset>,
    pub facets: Vec<NodeFacetAsset>,
}

#[derive(Debug, Deserialize)]
pub enum ResourceSelectorAsset {
    Any,
    Exact(String),
}

#[derive(Debug, Deserialize)]
pub struct AuthoredRenewalAsset {
    pub max_ready: u32,
    pub regrow_amount: u32,
    pub regrow_interval_hours: u16,
}

#[derive(Debug, Deserialize)]
pub struct SeasonalRenewalModifierAsset {
    pub ready_cap: u16,
    pub regrow_units: u16,
    pub regrow_delay: u16,
}

pub type SeasonalNodeProfileAsset = SeasonalAsset<SeasonalRenewalModifierAsset>;

#[derive(Debug, Deserialize)]
pub struct HarvestToolProfileAsset {
    pub resource: String,
    pub required: bool,
    pub work_duration_with_tool: GameTimeDuration,
}

#[derive(Debug, Deserialize)]
pub struct HarvestWorkProfileAsset {
    pub base_work_duration: GameTimeDuration,
    #[serde(default)]
    pub tool: Option<HarvestToolProfileAsset>,
}

#[derive(Debug, Deserialize)]
pub struct AnnualRestockAsset {
    pub season: String,
    pub day_of_season: u8,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct WholeNodeRespawnPolicyAsset {
    pub respawn_delay: GameTimeDuration,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ForestLifecyclePolicyAsset {
    pub stump_duration: GameTimeDuration,
    pub sapling_duration: GameTimeDuration,
}

#[derive(Debug, Deserialize)]
pub struct ForestWoodLifecycleMembershipAsset {
    pub family_id: String,
    pub layer: String,
}

#[derive(Debug, Deserialize)]
pub struct NodeFacetAsset {
    pub resource: ResourceSelectorAsset,
    pub access: HarvestAccessRequirement,
    #[serde(default)]
    pub renewal: Option<AuthoredRenewalAsset>,
    #[serde(default)]
    pub seasonality: Option<SeasonalNodeProfileAsset>,
    #[serde(default)]
    pub annual_restock: Option<AnnualRestockAsset>,
    #[serde(default)]
    pub harvest_work: Option<HarvestWorkProfileAsset>,
    #[serde(default)]
    pub drives_forest_lifecycle: bool,
}

impl NodeDefinitionAsset {
    pub fn authored_roles(&self) -> impl Iterator<Item = (&str, ResourceNodeRole)> + '_ {
        self.roles.iter().map(|role| {
            (
                role.as_str(),
                ResourceNodeRole::from_authored_key(role.as_str()),
            )
        })
    }

    pub fn into_definition(
        self,
        kind: ResourceNodeKind,
        resource_catalog: &ResourceCatalog,
    ) -> Result<ResourceNodeDefinition, String> {
        let label = self.label;
        let presentation_family =
            ResourceNodePresentationFamily::from_authored_key(&self.presentation_family);
        let mut roles = Vec::with_capacity(self.roles.len());
        let mut facets = Vec::with_capacity(self.facets.len());
        let whole_node_respawn = self
            .whole_node_respawn
            .map(compile_whole_node_respawn_policy)
            .transpose()?;
        let forest_lifecycle =
            self.forest_lifecycle
                .map(|forest_lifecycle| {
                    if forest_lifecycle.stump_duration.is_zero()
                        || forest_lifecycle.sapling_duration.is_zero()
                    {
                        return Err("forest lifecycle stage durations must be greater than zero"
                            .to_string());
                    }
                    Ok(ForestLifecyclePolicy::new(
                        forest_lifecycle.stump_duration,
                        forest_lifecycle.sapling_duration,
                    ))
                })
                .transpose()?;
        if forest_lifecycle.is_some() && whole_node_respawn.is_none() {
            return Err("forest lifecycle requires whole-node respawn to be authored".to_string());
        }
        if let (Some(forest_lifecycle), Some(whole_node_respawn)) =
            (forest_lifecycle, whole_node_respawn)
            && forest_lifecycle.total_duration() != whole_node_respawn.respawn_delay()
        {
            return Err(
                "forest lifecycle total duration must match whole-node respawn delay".to_string(),
            );
        }
        let forest_wood_lifecycle = self
            .forest_wood_lifecycle
            .map(|membership| {
                if membership.family_id.trim().is_empty() {
                    return Err("forest wood lifecycle family_id must not be empty".to_string());
                }

                let layer = membership
                    .layer
                    .parse::<ForestWoodLifecycleLayer>()
                    .map_err(|_| {
                        format!("unknown forest wood lifecycle layer `{}`", membership.layer)
                    })?;
                let membership = ForestWoodLifecycleMembership::new(membership.family_id, layer);

                if membership.is_living_tree() && forest_lifecycle.is_none() {
                    return Err(
                        "forest wood lifecycle living_tree members require forest_lifecycle"
                            .to_string(),
                    );
                }

                if !membership.is_living_tree() && forest_lifecycle.is_some() {
                    return Err("only living_tree members may author forest_lifecycle".to_string());
                }

                Ok(membership)
            })
            .transpose()?;

        {
            let mut seen_roles = HashSet::new();
            for role in self.roles {
                let role_id = ResourceNodeRole::from_authored_key(&role);
                if !seen_roles.insert(role_id) {
                    return Err(format!("node role `{role}` is listed more than once"));
                }
                roles.push(role_id);
            }
        }

        for facet_asset in self.facets {
            let resource = match facet_asset.resource {
                ResourceSelectorAsset::Any => ResourceSelector::Any,
                ResourceSelectorAsset::Exact(id) => {
                    let resource_id = resource_catalog.resolve(&id)?;
                    ResourceSelector::Exact(resource_id)
                }
            };

            let access = facet_asset.access;

            let renewal_spec = facet_asset.renewal.map(|r| {
                AuthoredRenewalSpec::new(
                    r.max_ready,
                    r.regrow_amount,
                    GameTimeDuration::from_hours(r.regrow_interval_hours.into()),
                )
            });

            let seasonal_profile = facet_asset.seasonality.map(Into::into);
            let annual_restock = facet_asset
                .annual_restock
                .map(|asset| compile_annual_restock_spec(asset, seasonal_profile))
                .transpose()?;

            let harvest_work = facet_asset
                .harvest_work
                .map(|work_profile| compile_harvest_work_profile(work_profile, resource_catalog))
                .transpose()?;

            facets.push(ResourceNodeFacetDefinition {
                resource,
                access,
                renewal_spec,
                seasonal_profile,
                annual_restock,
                harvest_work,
                drives_forest_lifecycle: facet_asset.drives_forest_lifecycle,
            });
        }

        Ok(ResourceNodeDefinition::new(
            kind,
            label,
            presentation_family,
            self.occupies_cell,
            ResourceNodeLifecycleDefinition {
                whole_node_respawn,
                forest_lifecycle,
                forest_wood_lifecycle,
            },
            facets.into_boxed_slice(),
            roles.into_boxed_slice(),
        ))
    }
}

fn compile_annual_restock_spec(
    asset: AnnualRestockAsset,
    seasonal_profile: Option<SeasonalNodeProfile>,
) -> Result<AnnualRestockSpec, String> {
    let season = match asset.season.to_ascii_lowercase().as_str() {
        "spring" => Season::Spring,
        "summer" => Season::Summer,
        "autumn" => Season::Autumn,
        "winter" => Season::Winter,
        _ => {
            return Err(format!("unknown annual restock season `{}`", asset.season));
        }
    };

    if !(1..=WORLD_CALENDAR.days_per_season()).contains(&asset.day_of_season) {
        return Err(format!(
            "annual restock day_of_season must be between 1 and {}",
            WORLD_CALENDAR.days_per_season()
        ));
    }

    let seasonal_profile =
        seasonal_profile.ok_or_else(|| "annual restock requires seasonality".to_string())?;
    if seasonal_profile.modifier_for(season).is_dormant() {
        return Err("annual restock trigger season must be active in seasonality".to_string());
    }

    Ok(AnnualRestockSpec::new(season, asset.day_of_season))
}

fn compile_harvest_work_profile(
    work_profile: HarvestWorkProfileAsset,
    resource_catalog: &ResourceCatalog,
) -> Result<HarvestWorkProfile, String> {
    if work_profile.base_work_duration.is_zero() {
        return Err("harvest work base duration must be greater than zero".to_string());
    }

    let mut profile = HarvestWorkProfile::new(work_profile.base_work_duration);
    if let Some(tool) = work_profile.tool {
        if tool.work_duration_with_tool.is_zero() {
            return Err("harvest tool work duration must be greater than zero".to_string());
        }

        let tool_resource = resource_catalog
            .resolve(&tool.resource)
            .map_err(|e| format!("unknown tool resource `{}`: {e}", tool.resource))?;
        profile = profile.with_tool(HarvestToolProfile::new(
            tool_resource,
            tool.required,
            tool.work_duration_with_tool,
        ));
    }

    Ok(profile)
}

fn compile_whole_node_respawn_policy(
    policy: WholeNodeRespawnPolicyAsset,
) -> Result<WholeNodeRespawnPolicy, String> {
    if policy.respawn_delay.is_zero() {
        return Err("whole-node respawn delay must be greater than zero".to_string());
    }

    Ok(WholeNodeRespawnPolicy::new(policy.respawn_delay))
}

impl From<SeasonalRenewalModifierAsset> for SeasonalRenewalModifier {
    fn from(asset: SeasonalRenewalModifierAsset) -> Self {
        SeasonalRenewalModifier::new(asset.ready_cap, asset.regrow_units, asset.regrow_delay)
    }
}

impl From<SeasonalNodeProfileAsset> for SeasonalNodeProfile {
    fn from(asset: SeasonalNodeProfileAsset) -> Self {
        SeasonalNodeProfile::new(asset.map(Into::into).into_runtime())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::Season;

    #[test]
    fn seasonal_node_profile_asset_preserves_named_season_fields_in_ron() {
        let asset: SeasonalNodeProfileAsset = ron::from_str(
            "(spring: (ready_cap: 100, regrow_units: 90, regrow_delay: 120), \
              summer: (ready_cap: 125, regrow_units: 100, regrow_delay: 90), \
              autumn: (ready_cap: 100, regrow_units: 100, regrow_delay: 100), \
              winter: (ready_cap: 0, regrow_units: 0, regrow_delay: 100))",
        )
        .expect("seasonal node profile asset should deserialize from named seasonal fields");

        let profile = SeasonalNodeProfile::from(asset);
        assert_eq!(profile.modifier_for(Season::Spring).ready_cap(), 100);
        assert_eq!(profile.modifier_for(Season::Summer).ready_cap(), 125);
        assert_eq!(profile.modifier_for(Season::Autumn).ready_cap(), 100);
        assert_eq!(profile.modifier_for(Season::Winter).ready_cap(), 0);
    }
}
