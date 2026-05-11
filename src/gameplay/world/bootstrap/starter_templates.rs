use std::str::FromStr;

use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use bevy::math::IVec2;
use serde::Deserialize;
use strum::{Display, EnumString};

use super::assets::ScenarioLoadError;
#[cfg(test)]
use super::loaded::LoadedScenarioSettlement;
use super::owned::{
    OwnedCitizenSpec, OwnedConstructionSiteSpec, OwnedHouseholdCoupleSpec, OwnedHouseholdSpec,
    OwnedPlacedBuildingSpec, OwnedResourceAmount, OwnedScenarioSettlementDefinition,
    OwnedScenarioStorageAnchorSpec, OwnedWorkstationBufferSeedSpec,
};
use super::spec::{
    CitizenSpec, ConstructionSiteSpec, HouseholdCoupleSpec, HouseholdSpec, LaborPrioritySpec,
    PlacedBuildingSpec, ScenarioProgressionStage, ScenarioSettlementControlKind,
    ScenarioSettlementDefinition, ScenarioStorageAnchorSpec, WorkstationBufferSeedSpec,
};
use crate::gameplay::ai::{NeedState, Needs, default_need_catalog};
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::StorageAccess;
use crate::gameplay::settlement::{CitizenLifeStage, CitizenSex, SettlementId, WorkCategory};
use crate::gameplay::world::{GridPosition, GridRect, SettlementSpawnSlot};
use crate::prelude::*;

pub const STARTER_SETTLEMENT_TEMPLATE_ASSET_DIR: &str = "data/world/starter_settlement_templates";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, EnumString, Display)]
#[strum(serialize_all = "snake_case")]
pub enum StarterTemplateRotation {
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarterSettlementPlacementVariant {
    rotation: StarterTemplateRotation,
    mirrored: bool,
}

impl StarterSettlementPlacementVariant {
    const AUTHORED: Self = Self {
        rotation: StarterTemplateRotation::Deg0,
        mirrored: false,
    };

    pub fn label(self) -> String {
        if self.mirrored {
            format!("{} mirrored", self.rotation)
        } else {
            self.rotation.to_string()
        }
    }

    pub fn stable_hash(self) -> u64 {
        let rotation = match self.rotation {
            StarterTemplateRotation::Deg0 => 0_u64,
            StarterTemplateRotation::Deg90 => 1,
            StarterTemplateRotation::Deg180 => 2,
            StarterTemplateRotation::Deg270 => 3,
        };

        rotation | (u64::from(self.mirrored) << 8)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct StarterTemplateAnchorJitter {
    x: u32,
    y: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarterSettlementPlacementEnvelope {
    variant: StarterSettlementPlacementVariant,
    occupied_area: GridRect,
}

impl StarterSettlementPlacementEnvelope {
    pub fn variant(self) -> StarterSettlementPlacementVariant {
        self.variant
    }

    pub fn occupied_area(self) -> GridRect {
        self.occupied_area
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarterSettlementPlacementProfile {
    variants: Box<[StarterSettlementPlacementEnvelope]>,
    anchor_jitter: StarterTemplateAnchorJitter,
}

impl StarterSettlementPlacementProfile {
    pub fn variants(&self) -> &[StarterSettlementPlacementEnvelope] {
        &self.variants
    }

    pub fn occupied_area_for_variant(
        &self,
        variant: StarterSettlementPlacementVariant,
    ) -> Option<GridRect> {
        self.variants
            .iter()
            .find(|placement| placement.variant == variant)
            .map(|placement| placement.occupied_area)
    }

    pub fn jittered_anchor_in_region(
        &self,
        anchor: GridPosition,
        region: GridRect,
        variant: StarterSettlementPlacementVariant,
        seed: u64,
    ) -> GridPosition {
        let occupied_area = self
            .occupied_area_for_variant(variant)
            .expect("placement profile variant should exist");
        let min_anchor_x = region.min.x - occupied_area.min.x;
        let max_anchor_x = region.max_exclusive().x - occupied_area.max_exclusive().x;
        let min_anchor_y = region.min.y - occupied_area.min.y;
        let max_anchor_y = region.max_exclusive().y - occupied_area.max_exclusive().y;

        GridPosition::new(
            jittered_anchor_axis(
                anchor.0.x,
                min_anchor_x,
                max_anchor_x,
                self.anchor_jitter.x,
                seed,
            ),
            jittered_anchor_axis(
                anchor.0.y,
                min_anchor_y,
                max_anchor_y,
                self.anchor_jitter.y,
                splitmix64(seed ^ 0x8d58_ac26_afe1_2e47),
            ),
        )
    }
}

#[derive(Debug, Clone)]
struct StarterSettlementPlacementPolicy {
    allowed_rotations: Arc<[StarterTemplateRotation]>,
    allow_mirroring: bool,
    anchor_jitter: StarterTemplateAnchorJitter,
}

impl Default for StarterSettlementPlacementPolicy {
    fn default() -> Self {
        Self {
            allowed_rotations: vec![StarterTemplateRotation::Deg0].into(),
            allow_mirroring: false,
            anchor_jitter: StarterTemplateAnchorJitter::default(),
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct SettlementLayoutSignature {
    occupied_area: GridRect,
    citizens: Vec<(Box<str>, GridPosition)>,
    buildings: Vec<(Box<str>, GridPosition)>,
    sites: Vec<(Box<str>, GridPosition, ConstructionState)>,
    storage_anchors: Vec<(GridPosition, bool)>,
}

#[derive(Clone)]
pub struct StarterSettlementTemplateRegistry {
    templates: BTreeMap<Box<str>, StarterSettlementTemplate>,
    #[cfg_attr(not(test), allow(dead_code))]
    ordered_ids: Box<[Box<str>]>,
}

impl StarterSettlementTemplateRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load starter settlement templates: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static ScenarioLoadError> {
        static REGISTRY: OnceLock<Result<StarterSettlementTemplateRegistry, ScenarioLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, ScenarioLoadError> {
        let directory = starter_template_asset_directory();
        let mut entries = std::fs::read_dir(&directory)
            .map_err(|error| ScenarioLoadError::ReadDirectoryFailed {
                path: directory.display().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ScenarioLoadError::ReadDirectoryFailed {
                path: directory.display().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            })?;
        entries.sort_by_key(std::fs::DirEntry::path);

        let mut templates = BTreeMap::new();
        let mut ordered_ids = Vec::new();
        let mut seen_ids = BTreeMap::<String, Box<str>>::new();

        for entry in entries {
            let path = entry.path();
            if path.extension().and_then(std::ffi::OsStr::to_str) != Some("ron") {
                continue;
            }

            let path_string = path.display().to_string().into_boxed_str();
            let content =
                std::fs::read_to_string(&path).map_err(|error| ScenarioLoadError::ReadFailed {
                    path: path_string.clone(),
                    message: error.to_string().into_boxed_str(),
                })?;
            let asset: StarterSettlementTemplateAsset =
                ron::from_str(&content).map_err(|error| ScenarioLoadError::ParseFailed {
                    path: path_string.clone(),
                    message: error.to_string().into_boxed_str(),
                })?;
            if let Some(first_path) = seen_ids.get(&asset.id) {
                return Err(ScenarioLoadError::DuplicateId {
                    id: asset.id.into_boxed_str(),
                    first_path: first_path.clone(),
                    duplicate_path: path_string,
                });
            }

            let template = asset.into_template(path_string.as_ref())?;
            let template_id = template.id().to_string();
            seen_ids.insert(template_id.clone(), path_string);
            ordered_ids.push(Box::<str>::from(template_id.as_str()));
            templates.insert(Box::<str>::from(template_id.as_str()), template);
        }

        if templates.is_empty() {
            return Err(ScenarioLoadError::NoStarterSettlementTemplateAssetsFound {
                path: directory.display().to_string().into_boxed_str(),
            });
        }

        Ok(Self {
            templates,
            ordered_ids: ordered_ids.into_boxed_slice(),
        })
    }

    pub fn template(&self, template_id: &str) -> Option<&StarterSettlementTemplate> {
        self.templates.get(template_id)
    }

    #[cfg(test)]
    pub fn ordered_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.ordered_ids
            .iter()
            .map(|template_id| template_id.as_ref())
    }
}

impl Default for StarterSettlementTemplateRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Clone)]
pub struct StarterSettlementTemplate {
    id: Box<str>,
    #[cfg_attr(not(test), allow(dead_code))]
    label: Box<str>,
    #[cfg_attr(not(test), allow(dead_code))]
    description: Box<str>,
    households: Arc<[StarterHouseholdTemplate]>,
    buildings: Arc<[StarterPlacedBuildingTemplate]>,
    sites: Arc<[StarterConstructionSiteTemplate]>,
    storage_anchors: Arc<[StarterStorageAnchorTemplate]>,
    resource_targets: Arc<[(&'static str, u32)]>,
    unlocks: Arc<[Unlock]>,
    needs: Option<Needs>,
    labor_priorities: Arc<[LaborPrioritySpec]>,
    workstation_buffer_seeds: Arc<[WorkstationBufferSeedSpec]>,
    placement_policy: StarterSettlementPlacementPolicy,
}

impl StarterSettlementTemplate {
    pub fn id(&self) -> &str {
        &self.id
    }

    #[cfg(test)]
    pub fn label(&self) -> &str {
        &self.label
    }

    #[cfg(test)]
    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn household_count(&self) -> usize {
        self.households.len()
    }

    pub fn citizen_count(&self) -> usize {
        self.households
            .iter()
            .map(|household| household.citizens.len())
            .sum()
    }

    pub fn building_kinds(&self) -> impl Iterator<Item = &str> + '_ {
        self.buildings.iter().map(|building| building.kind)
    }

    pub fn site_targets(&self) -> impl Iterator<Item = &str> + '_ {
        self.sites.iter().map(|site| site.target)
    }

    pub fn starting_stock(&self) -> impl Iterator<Item = (&str, u32)> + '_ {
        self.storage_anchors
            .iter()
            .filter(|anchor| anchor.starter_stash)
            .flat_map(|anchor| {
                anchor
                    .contents
                    .iter()
                    .map(|(resource, amount)| (*resource, *amount))
            })
    }

    pub fn instantiate_spec(
        &self,
        settlement_id: SettlementId,
        settlement_name: &'static str,
        control: ScenarioSettlementControlKind,
        position: GridPosition,
        spawn_slot: SettlementSpawnSlot,
        progression_stages: Arc<[ScenarioProgressionStage]>,
    ) -> ScenarioSettlementDefinition {
        ScenarioSettlementDefinition {
            id: settlement_id,
            settlement_name,
            control,
            position,
            spawn_slot,
            households: self
                .households
                .iter()
                .map(|household| {
                    household
                        .instantiate_spec(position, StarterSettlementPlacementVariant::AUTHORED)
                })
                .collect::<Vec<_>>()
                .into(),
            buildings: self
                .buildings
                .iter()
                .map(|building| {
                    building.instantiate_spec(position, StarterSettlementPlacementVariant::AUTHORED)
                })
                .collect::<Vec<_>>()
                .into(),
            sites: self
                .sites
                .iter()
                .map(|site| {
                    site.instantiate_spec(position, StarterSettlementPlacementVariant::AUTHORED)
                })
                .collect::<Vec<_>>()
                .into(),
            storage_anchors: self
                .storage_anchors
                .iter()
                .map(|anchor| {
                    anchor.instantiate_spec(position, StarterSettlementPlacementVariant::AUTHORED)
                })
                .collect::<Vec<_>>()
                .into(),
            resource_targets: self.resource_targets.clone(),
            unlocks: self.unlocks.clone(),
            needs: self.needs.clone(),
            labor_priorities: self.labor_priorities.clone(),
            workstation_buffer_seeds: self.workstation_buffer_seeds.clone(),
            progression_stages,
        }
    }

    #[cfg(test)]
    pub fn instantiate_owned(
        &self,
        settlement_id: SettlementId,
        settlement_name: impl Into<Box<str>>,
        control: ScenarioSettlementControlKind,
        position: GridPosition,
        spawn_slot: SettlementSpawnSlot,
    ) -> OwnedScenarioSettlementDefinition {
        self.instantiate_owned_with_variant(
            settlement_id,
            settlement_name,
            control,
            position,
            spawn_slot,
            StarterSettlementPlacementVariant::AUTHORED,
        )
    }

    pub fn instantiate_owned_with_variant(
        &self,
        settlement_id: SettlementId,
        settlement_name: impl Into<Box<str>>,
        control: ScenarioSettlementControlKind,
        position: GridPosition,
        spawn_slot: SettlementSpawnSlot,
        variant: StarterSettlementPlacementVariant,
    ) -> OwnedScenarioSettlementDefinition {
        OwnedScenarioSettlementDefinition {
            id: settlement_id,
            settlement_name: settlement_name.into(),
            control,
            bootstrap_policy: None,
            position,
            spawn_slot,
            households: self
                .households
                .iter()
                .map(|household| household.instantiate_owned(position, variant))
                .collect::<Vec<_>>()
                .into(),
            buildings: self
                .buildings
                .iter()
                .map(|building| building.instantiate_owned(position, variant))
                .collect::<Vec<_>>()
                .into(),
            sites: self
                .sites
                .iter()
                .map(|site| site.instantiate_owned(position, variant))
                .collect::<Vec<_>>()
                .into(),
            storage_anchors: self
                .storage_anchors
                .iter()
                .map(|anchor| anchor.instantiate_owned(position, variant))
                .collect::<Vec<_>>()
                .into(),
            resource_targets: self
                .resource_targets
                .iter()
                .map(|(resource, amount)| OwnedResourceAmount::new(*resource, *amount))
                .collect::<Vec<_>>()
                .into(),
            unlocks: self.unlocks.clone(),
            needs: self.needs.clone(),
            labor_priorities: self.labor_priorities.clone(),
            workstation_buffer_seeds: self
                .workstation_buffer_seeds
                .iter()
                .map(|seed| {
                    OwnedWorkstationBufferSeedSpec::inputs(
                        seed.building_id,
                        seed.inputs
                            .iter()
                            .map(|(resource, amount)| OwnedResourceAmount::new(*resource, *amount))
                            .collect::<Vec<_>>()
                            .into(),
                    )
                })
                .collect::<Vec<_>>()
                .into(),
        }
    }

    #[cfg(test)]
    pub fn occupied_area(&self) -> GridRect {
        self.occupied_area_for_variant(StarterSettlementPlacementVariant::AUTHORED)
    }

    pub fn occupied_area_for_variant(
        &self,
        variant: StarterSettlementPlacementVariant,
    ) -> GridRect {
        let mut min = GridPosition::new(0, 0).coords();
        let mut max_exclusive = IVec2::new(1, 1);

        let mut include_position = |position: GridPosition| {
            let coords = position.coords();
            min.x = min.x.min(coords.x);
            min.y = min.y.min(coords.y);
            max_exclusive.x = max_exclusive.x.max(coords.x.saturating_add(1));
            max_exclusive.y = max_exclusive.y.max(coords.y.saturating_add(1));
        };

        for household in self.households.iter() {
            for citizen in household.citizens.iter() {
                include_position(transform_position_offset(citizen.position_offset, variant));
            }
        }
        for building in self.buildings.iter() {
            include_position(transform_position_offset(building.position_offset, variant));
        }
        for site in self.sites.iter() {
            include_position(transform_position_offset(site.position_offset, variant));
        }
        for anchor in self.storage_anchors.iter() {
            include_position(transform_position_offset(anchor.position_offset, variant));
        }

        GridRect::from_min_max_exclusive(min, max_exclusive)
    }

    #[cfg(test)]
    pub fn occupied_area_at(&self, anchor: GridPosition) -> GridRect {
        self.occupied_area_at_variant(anchor, StarterSettlementPlacementVariant::AUTHORED)
    }

    #[cfg(test)]
    pub fn occupied_area_at_variant(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> GridRect {
        let occupied_area = self.occupied_area_for_variant(variant);
        GridRect::from_min_max_exclusive(
            occupied_area.min + anchor.coords(),
            occupied_area.max_exclusive() + anchor.coords(),
        )
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn centered_anchor_in_region(&self, region: GridRect) -> Option<GridPosition> {
        self.centered_anchor_in_region_with_variant(
            region,
            StarterSettlementPlacementVariant::AUTHORED,
        )
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn centered_anchor_in_region_with_variant(
        &self,
        region: GridRect,
        variant: StarterSettlementPlacementVariant,
    ) -> Option<GridPosition> {
        centered_anchor_in_region_for_area(self.occupied_area_for_variant(variant), region)
    }

    pub fn supported_variants(&self) -> Vec<StarterSettlementPlacementVariant> {
        let mut variants = Vec::with_capacity(
            self.placement_policy.allowed_rotations.len()
                * if self.placement_policy.allow_mirroring {
                    2
                } else {
                    1
                },
        );
        for &rotation in self.placement_policy.allowed_rotations.iter() {
            variants.push(StarterSettlementPlacementVariant {
                rotation,
                mirrored: false,
            });
            if self.placement_policy.allow_mirroring {
                variants.push(StarterSettlementPlacementVariant {
                    rotation,
                    mirrored: true,
                });
            }
        }
        variants
    }

    pub fn placement_profile(&self) -> StarterSettlementPlacementProfile {
        StarterSettlementPlacementProfile {
            variants: self
                .supported_variants()
                .into_iter()
                .map(|variant| StarterSettlementPlacementEnvelope {
                    variant,
                    occupied_area: self.occupied_area_for_variant(variant),
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            anchor_jitter: self.placement_policy.anchor_jitter,
        }
    }

    #[cfg(test)]
    pub fn matching_variant_for_loaded_settlement(
        &self,
        settlement: &LoadedScenarioSettlement,
    ) -> Option<StarterSettlementPlacementVariant> {
        let actual = loaded_settlement_layout_signature(settlement);

        self.supported_variants().into_iter().find(|variant| {
            instantiated_layout_signature(&self.instantiate_owned_with_variant(
                settlement.id,
                settlement.settlement_name.clone(),
                settlement.control,
                settlement.position,
                settlement.spawn_slot,
                *variant,
            )) == actual
        })
    }
}

fn centered_anchor_in_region_for_area(
    occupied_area: GridRect,
    region: GridRect,
) -> Option<GridPosition> {
    if occupied_area.size.x > region.size.x || occupied_area.size.y > region.size.y {
        return None;
    }

    let x_padding = i32::try_from(region.size.x.saturating_sub(occupied_area.size.x) / 2).ok()?;
    let y_padding = i32::try_from(region.size.y.saturating_sub(occupied_area.size.y) / 2).ok()?;
    let target_min = IVec2::new(region.min.x + x_padding, region.min.y + y_padding);
    let anchor = target_min - occupied_area.min;

    Some(GridPosition::new(anchor.x, anchor.y))
}

fn jittered_anchor_axis(base: i32, min: i32, max: i32, max_jitter: u32, seed: u64) -> i32 {
    if max <= min || max_jitter == 0 {
        return base.clamp(min, max);
    }

    let jitter = i32::try_from(max_jitter).unwrap_or(i32::MAX);
    let allowed_min = base.saturating_sub(jitter).max(min);
    let allowed_max = base.saturating_add(jitter).min(max);
    if allowed_max <= allowed_min {
        return allowed_min.clamp(min, max);
    }

    let span = u64::try_from(allowed_max.saturating_sub(allowed_min).saturating_add(1))
        .unwrap_or(1)
        .max(1);
    allowed_min + i32::try_from(seed % span).unwrap_or_default()
}

fn transform_position_offset(
    offset: GridPosition,
    variant: StarterSettlementPlacementVariant,
) -> GridPosition {
    let coords = offset.coords();
    let mirrored = if variant.mirrored {
        IVec2::new(-coords.x, coords.y)
    } else {
        coords
    };
    let transformed = match variant.rotation {
        StarterTemplateRotation::Deg0 => mirrored,
        StarterTemplateRotation::Deg90 => IVec2::new(mirrored.y, -mirrored.x),
        StarterTemplateRotation::Deg180 => IVec2::new(-mirrored.x, -mirrored.y),
        StarterTemplateRotation::Deg270 => IVec2::new(-mirrored.y, mirrored.x),
    };

    GridPosition::new(transformed.x, transformed.y)
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
fn instantiated_layout_signature(
    settlement: &OwnedScenarioSettlementDefinition,
) -> SettlementLayoutSignature {
    build_layout_signature(
        owned_settlement_occupied_area(settlement),
        settlement.households.iter().flat_map(|household| {
            household
                .citizens
                .iter()
                .map(|citizen| (citizen.name.clone(), citizen.position))
        }),
        settlement
            .buildings
            .iter()
            .map(|building| (building.kind.clone(), building.position)),
        settlement
            .sites
            .iter()
            .map(|site| (site.target.clone(), site.position, site.state)),
        settlement
            .storage_anchors
            .iter()
            .map(|anchor| (anchor.position, anchor.starter_stash)),
    )
}

#[cfg(test)]
fn loaded_settlement_layout_signature(
    settlement: &LoadedScenarioSettlement,
) -> SettlementLayoutSignature {
    build_layout_signature(
        settlement.occupied_area(),
        settlement.households.iter().flat_map(|household| {
            household
                .citizens
                .iter()
                .map(|citizen| (citizen.name.clone(), citizen.position))
        }),
        settlement
            .buildings
            .iter()
            .map(|building| (building.kind.clone(), building.position)),
        settlement
            .sites
            .iter()
            .map(|site| (site.target.clone(), site.position, site.state)),
        settlement
            .storage_anchors
            .iter()
            .map(|anchor| (anchor.position, anchor.starter_stash)),
    )
}

#[cfg(test)]
fn build_layout_signature(
    occupied_area: GridRect,
    citizens: impl IntoIterator<Item = (Box<str>, GridPosition)>,
    buildings: impl IntoIterator<Item = (Box<str>, GridPosition)>,
    sites: impl IntoIterator<Item = (Box<str>, GridPosition, ConstructionState)>,
    storage_anchors: impl IntoIterator<Item = (GridPosition, bool)>,
) -> SettlementLayoutSignature {
    let mut citizens = citizens.into_iter().collect::<Vec<_>>();
    citizens
        .sort_unstable_by_key(|(name, position)| (position.0.y, position.0.x, name.to_string()));

    let mut buildings = buildings.into_iter().collect::<Vec<_>>();
    buildings
        .sort_unstable_by_key(|(kind, position)| (position.0.y, position.0.x, kind.to_string()));

    let mut sites = sites.into_iter().collect::<Vec<_>>();
    sites.sort_unstable_by_key(|(target, position, state)| {
        (
            position.0.y,
            position.0.x,
            target.to_string(),
            state.to_string(),
        )
    });

    let mut storage_anchors = storage_anchors.into_iter().collect::<Vec<_>>();
    storage_anchors.sort_unstable_by_key(|(position, starter_stash)| {
        (position.0.y, position.0.x, *starter_stash)
    });

    SettlementLayoutSignature {
        occupied_area,
        citizens,
        buildings,
        sites,
        storage_anchors,
    }
}

#[cfg(test)]
fn owned_settlement_occupied_area(settlement: &OwnedScenarioSettlementDefinition) -> GridRect {
    let mut min = settlement.position.coords();
    let mut max_exclusive = settlement.position.coords() + IVec2::new(1, 1);
    let mut include = |position: GridPosition| {
        let coords = position.coords();
        min.x = min.x.min(coords.x);
        min.y = min.y.min(coords.y);
        max_exclusive.x = max_exclusive.x.max(coords.x.saturating_add(1));
        max_exclusive.y = max_exclusive.y.max(coords.y.saturating_add(1));
    };

    for household in settlement.households.iter() {
        for citizen in household.citizens.iter() {
            include(citizen.position);
        }
    }
    for building in settlement.buildings.iter() {
        include(building.position);
    }
    for site in settlement.sites.iter() {
        include(site.position);
    }
    for anchor in settlement.storage_anchors.iter() {
        include(anchor.position);
    }

    GridRect::from_min_max_exclusive(min, max_exclusive)
}

#[derive(Clone)]
struct StarterHouseholdTemplate {
    citizens: Arc<[StarterCitizenTemplate]>,
    residence_building_id: Option<&'static str>,
    birth_couple: Option<HouseholdCoupleSpec>,
}

impl StarterHouseholdTemplate {
    fn instantiate_spec(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> HouseholdSpec {
        HouseholdSpec {
            citizens: self
                .citizens
                .iter()
                .map(|citizen| citizen.instantiate_spec(anchor, variant))
                .collect::<Vec<_>>()
                .into(),
            residence_building_id: self.residence_building_id,
            birth_couple: self.birth_couple,
        }
    }

    fn instantiate_owned(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> OwnedHouseholdSpec {
        OwnedHouseholdSpec {
            citizens: self
                .citizens
                .iter()
                .map(|citizen| citizen.instantiate_owned(anchor, variant))
                .collect::<Vec<_>>()
                .into(),
            residence_building_id: self.residence_building_id.map(Into::into),
            birth_couple: self.birth_couple.map(|couple| {
                OwnedHouseholdCoupleSpec::new(couple.first_parent, couple.second_parent)
            }),
        }
    }
}

#[derive(Clone)]
struct StarterCitizenTemplate {
    name: &'static str,
    position_offset: GridPosition,
    life_stage: CitizenLifeStage,
    sex: CitizenSex,
    parents: Arc<[&'static str]>,
}

impl StarterCitizenTemplate {
    fn instantiate_spec(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> CitizenSpec {
        CitizenSpec {
            name: self.name,
            position: offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
            life_stage: self.life_stage,
            sex: self.sex,
            parents: self.parents.clone(),
        }
    }

    fn instantiate_owned(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> OwnedCitizenSpec {
        OwnedCitizenSpec {
            name: self.name.into(),
            position: offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
            life_stage: self.life_stage,
            sex: self.sex,
            parents: self
                .parents
                .iter()
                .map(|parent| Box::<str>::from(*parent))
                .collect::<Vec<_>>()
                .into(),
        }
    }
}

#[derive(Clone)]
struct StarterPlacedBuildingTemplate {
    id: &'static str,
    kind: &'static str,
    position_offset: GridPosition,
}

impl StarterPlacedBuildingTemplate {
    fn instantiate_spec(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> PlacedBuildingSpec {
        PlacedBuildingSpec::new(
            self.id,
            self.kind,
            offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
        )
    }

    fn instantiate_owned(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> OwnedPlacedBuildingSpec {
        OwnedPlacedBuildingSpec::new(
            self.id,
            self.kind,
            offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
        )
    }
}

#[derive(Clone)]
struct StarterConstructionSiteTemplate {
    target: &'static str,
    position_offset: GridPosition,
    state: ConstructionState,
}

impl StarterConstructionSiteTemplate {
    fn instantiate_spec(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> ConstructionSiteSpec {
        ConstructionSiteSpec::new(
            self.target,
            offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
            self.state,
        )
    }

    fn instantiate_owned(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> OwnedConstructionSiteSpec {
        OwnedConstructionSiteSpec::new(
            self.target,
            offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
            self.state,
        )
    }
}

#[derive(Clone)]
struct StarterStorageAnchorTemplate {
    position_offset: GridPosition,
    access: StorageAccess,
    contents: Arc<[(&'static str, u32)]>,
    starter_stash: bool,
}

impl StarterStorageAnchorTemplate {
    fn instantiate_spec(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> ScenarioStorageAnchorSpec {
        ScenarioStorageAnchorSpec::new(
            offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
            self.access,
            self.contents.clone(),
            self.starter_stash,
        )
    }

    fn instantiate_owned(
        &self,
        anchor: GridPosition,
        variant: StarterSettlementPlacementVariant,
    ) -> OwnedScenarioStorageAnchorSpec {
        OwnedScenarioStorageAnchorSpec::new(
            offset_position(
                anchor,
                transform_position_offset(self.position_offset, variant),
            ),
            self.access,
            self.contents
                .iter()
                .map(|(resource, amount)| OwnedResourceAmount::new(*resource, *amount))
                .collect::<Vec<_>>()
                .into(),
            self.starter_stash,
        )
    }
}

#[derive(Debug, Deserialize)]
struct StarterSettlementTemplateAsset {
    id: String,
    label: String,
    description: String,
    households: Vec<HouseholdTemplateAsset>,
    buildings: Vec<PlacedBuildingTemplateAsset>,
    sites: Vec<ConstructionSiteTemplateAsset>,
    storage_anchors: Vec<StorageAnchorTemplateAsset>,
    resource_targets: Vec<ResourceAmountAsset>,
    unlocks: Vec<String>,
    needs: Option<Vec<NeedStateAsset>>,
    labor_priorities: Vec<LaborPriorityAsset>,
    workstation_buffer_seeds: Vec<WorkstationBufferSeedAsset>,
    #[serde(default)]
    placement_policy: StarterSettlementPlacementPolicyAsset,
}

#[derive(Debug, Deserialize)]
struct RelativeGridPositionAsset {
    x: i32,
    y: i32,
}

#[derive(Debug, Deserialize)]
struct ResourceAmountAsset {
    resource: String,
    amount: u32,
}

#[derive(Debug, Deserialize)]
struct NeedStateAsset {
    need: String,
    current: f32,
    max: f32,
    critical_threshold: f32,
}

#[derive(Debug, Deserialize)]
struct LaborPriorityAsset {
    category: String,
    priority: i32,
}

#[derive(Debug, Deserialize)]
struct WorkstationBufferSeedAsset {
    building_id: String,
    inputs: Vec<ResourceAmountAsset>,
}

#[derive(Debug, Deserialize)]
struct CitizenTemplateAsset {
    name: String,
    position_offset: RelativeGridPositionAsset,
    life_stage: CitizenLifeStage,
    sex: CitizenSex,
    parents: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct HouseholdCoupleTemplateAsset {
    first_parent: String,
    second_parent: String,
}

#[derive(Debug, Deserialize)]
struct HouseholdTemplateAsset {
    citizens: Vec<CitizenTemplateAsset>,
    residence_building_id: Option<String>,
    birth_couple: Option<HouseholdCoupleTemplateAsset>,
}

#[derive(Debug, Deserialize)]
struct PlacedBuildingTemplateAsset {
    id: String,
    kind: String,
    position_offset: RelativeGridPositionAsset,
}

#[derive(Debug, Deserialize)]
struct ConstructionSiteTemplateAsset {
    target: String,
    position_offset: RelativeGridPositionAsset,
    state: String,
}

#[derive(Debug, Deserialize)]
struct StorageAnchorTemplateAsset {
    position_offset: RelativeGridPositionAsset,
    access: String,
    contents: Vec<ResourceAmountAsset>,
    starter_stash: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct StarterSettlementPlacementPolicyAsset {
    allowed_rotations: Option<Vec<String>>,
    allow_mirroring: bool,
    anchor_jitter: StarterTemplateAnchorJitterAsset,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct StarterTemplateAnchorJitterAsset {
    x: u32,
    y: u32,
}

impl StarterSettlementTemplateAsset {
    fn into_template(self, path: &str) -> Result<StarterSettlementTemplate, ScenarioLoadError> {
        validate_non_empty(&self.id, path, path, "template id")?;
        validate_non_empty(&self.label, &self.id, path, "template label")?;
        validate_non_empty(&self.description, &self.id, path, "template description")?;
        validate_starter_template_asset(&self, path)?;

        let StarterSettlementTemplateAsset {
            id,
            label,
            description,
            households,
            buildings,
            sites,
            storage_anchors,
            resource_targets,
            unlocks,
            needs,
            labor_priorities,
            workstation_buffer_seeds,
            placement_policy,
        } = self;

        Ok(StarterSettlementTemplate {
            id: id.clone().into_boxed_str(),
            label: label.into_boxed_str(),
            description: description.into_boxed_str(),
            households: households
                .into_iter()
                .map(HouseholdTemplateAsset::into_template)
                .collect::<Vec<_>>()
                .into(),
            buildings: buildings
                .into_iter()
                .map(PlacedBuildingTemplateAsset::into_template)
                .collect::<Vec<_>>()
                .into(),
            sites: sites
                .into_iter()
                .map(|site| site.into_template(&id, path))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            storage_anchors: storage_anchors
                .into_iter()
                .map(|anchor| anchor.into_template(&id, path))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            resource_targets: arc_resource_amounts(resource_targets),
            unlocks: unlocks
                .into_iter()
                .map(|unlock| {
                    default_unlock_catalog()
                        .resolve(&unlock)
                        .map_err(|error| invalid_template_definition(&id, path, error))
                })
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            needs: needs
                .map(|needs| build_needs(&id, path, needs))
                .transpose()?,
            labor_priorities: labor_priorities
                .into_iter()
                .map(|priority| priority.into_runtime(&id, path))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            workstation_buffer_seeds: workstation_buffer_seeds
                .into_iter()
                .map(WorkstationBufferSeedAsset::into_runtime)
                .collect::<Vec<_>>()
                .into(),
            placement_policy: placement_policy.into_runtime(&id, path)?,
        })
    }
}

impl StarterSettlementPlacementPolicyAsset {
    fn into_runtime(
        self,
        template_id: &str,
        path: &str,
    ) -> Result<StarterSettlementPlacementPolicy, ScenarioLoadError> {
        let allowed_rotations = match self.allowed_rotations {
            Some(rotations) => {
                if rotations.is_empty() {
                    return Err(invalid_template_definition(
                        template_id,
                        path,
                        "starter template placement policy must list at least one allowed rotation",
                    ));
                }

                let mut seen = BTreeSet::new();
                rotations
                    .into_iter()
                    .map(|rotation| {
                        let parsed = parse_authored_enum::<StarterTemplateRotation>(
                            template_id,
                            path,
                            &rotation,
                            "starter template rotation",
                        )?;
                        if !seen.insert(parsed) {
                            return Err(invalid_template_definition(
                                template_id,
                                path,
                                format!(
                                    "starter template placement policy repeats allowed rotation `{parsed}`"
                                ),
                            ));
                        }
                        Ok(parsed)
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .into()
            }
            None => vec![StarterTemplateRotation::Deg0].into(),
        };

        Ok(StarterSettlementPlacementPolicy {
            allowed_rotations,
            allow_mirroring: self.allow_mirroring,
            anchor_jitter: StarterTemplateAnchorJitter {
                x: self.anchor_jitter.x,
                y: self.anchor_jitter.y,
            },
        })
    }
}

impl HouseholdTemplateAsset {
    fn into_template(self) -> StarterHouseholdTemplate {
        StarterHouseholdTemplate {
            citizens: self
                .citizens
                .into_iter()
                .map(CitizenTemplateAsset::into_template)
                .collect::<Vec<_>>()
                .into(),
            residence_building_id: self.residence_building_id.map(leak_str),
            birth_couple: self
                .birth_couple
                .map(HouseholdCoupleTemplateAsset::into_runtime),
        }
    }
}

impl CitizenTemplateAsset {
    fn into_template(self) -> StarterCitizenTemplate {
        StarterCitizenTemplate {
            name: leak_str(self.name),
            position_offset: self.position_offset.into_runtime(),
            life_stage: self.life_stage,
            sex: self.sex,
            parents: self
                .parents
                .into_iter()
                .map(leak_str)
                .collect::<Vec<_>>()
                .into(),
        }
    }
}

impl HouseholdCoupleTemplateAsset {
    fn into_runtime(self) -> HouseholdCoupleSpec {
        HouseholdCoupleSpec::new(leak_str(self.first_parent), leak_str(self.second_parent))
    }
}

impl PlacedBuildingTemplateAsset {
    fn into_template(self) -> StarterPlacedBuildingTemplate {
        StarterPlacedBuildingTemplate {
            id: leak_str(self.id),
            kind: leak_str(self.kind),
            position_offset: self.position_offset.into_runtime(),
        }
    }
}

impl ConstructionSiteTemplateAsset {
    fn into_template(
        self,
        template_id: &str,
        path: &str,
    ) -> Result<StarterConstructionSiteTemplate, ScenarioLoadError> {
        Ok(StarterConstructionSiteTemplate {
            target: leak_str(self.target),
            position_offset: self.position_offset.into_runtime(),
            state: parse_construction_state(template_id, path, &self.state)?,
        })
    }
}

impl StorageAnchorTemplateAsset {
    fn into_template(
        self,
        template_id: &str,
        path: &str,
    ) -> Result<StarterStorageAnchorTemplate, ScenarioLoadError> {
        Ok(StarterStorageAnchorTemplate {
            position_offset: self.position_offset.into_runtime(),
            access: parse_storage_access(template_id, path, &self.access)?,
            contents: arc_resource_amounts(self.contents),
            starter_stash: self.starter_stash,
        })
    }
}

impl RelativeGridPositionAsset {
    fn into_runtime(self) -> GridPosition {
        GridPosition::new(self.x, self.y)
    }
}

impl LaborPriorityAsset {
    fn into_runtime(
        self,
        template_id: &str,
        path: &str,
    ) -> Result<LaborPrioritySpec, ScenarioLoadError> {
        Ok(LaborPrioritySpec::new(
            parse_work_category(template_id, path, &self.category)?,
            self.priority,
        ))
    }
}

impl WorkstationBufferSeedAsset {
    fn into_runtime(self) -> WorkstationBufferSeedSpec {
        WorkstationBufferSeedSpec::inputs(
            leak_str(self.building_id),
            arc_resource_amounts(self.inputs),
        )
    }
}

fn validate_starter_template_asset(
    template: &StarterSettlementTemplateAsset,
    path: &str,
) -> Result<(), ScenarioLoadError> {
    let mut building_ids = BTreeSet::new();
    for building in &template.buildings {
        if !building_ids.insert(building.id.as_str()) {
            return Err(invalid_template_definition(
                &template.id,
                path,
                format!("starter template repeats building id `{}`", building.id),
            ));
        }
    }

    let mut citizen_names = BTreeSet::new();
    for household in &template.households {
        if let Some(residence_building_id) = household.residence_building_id.as_deref()
            && !building_ids.contains(residence_building_id)
        {
            return Err(invalid_template_definition(
                &template.id,
                path,
                format!(
                    "a household references missing residence building `{residence_building_id}`"
                ),
            ));
        }

        for citizen in &household.citizens {
            if !citizen_names.insert(citizen.name.as_str()) {
                return Err(invalid_template_definition(
                    &template.id,
                    path,
                    format!("starter template repeats citizen name `{}`", citizen.name),
                ));
            }
        }
    }

    for household in &template.households {
        if let Some(couple) = &household.birth_couple {
            for parent in [&couple.first_parent, &couple.second_parent] {
                if !citizen_names.contains(parent.as_str()) {
                    return Err(invalid_template_definition(
                        &template.id,
                        path,
                        format!("a household references unknown birth-couple citizen `{parent}`"),
                    ));
                }
            }
        }

        for citizen in &household.citizens {
            for parent in &citizen.parents {
                if !citizen_names.contains(parent.as_str()) {
                    return Err(invalid_template_definition(
                        &template.id,
                        path,
                        format!(
                            "citizen `{}` references unknown parent `{parent}`",
                            citizen.name
                        ),
                    ));
                }
            }
        }
    }

    for seed in &template.workstation_buffer_seeds {
        if !building_ids.contains(seed.building_id.as_str()) {
            return Err(invalid_template_definition(
                &template.id,
                path,
                format!(
                    "starter template references missing workstation seed building `{}`",
                    seed.building_id
                ),
            ));
        }
    }

    Ok(())
}

fn offset_position(anchor: GridPosition, offset: GridPosition) -> GridPosition {
    GridPosition::new(
        anchor.coords().x + offset.coords().x,
        anchor.coords().y + offset.coords().y,
    )
}

fn build_needs(
    template_id: &str,
    path: &str,
    entries: Vec<NeedStateAsset>,
) -> Result<Needs, ScenarioLoadError> {
    Ok(Needs::from_entries(
        entries
            .into_iter()
            .map(|entry| {
                let need = resolve_need_id(template_id, path, &entry.need)?;
                Ok((
                    need,
                    NeedState {
                        current: entry.current,
                        max: entry.max,
                        critical_threshold: entry.critical_threshold,
                    },
                ))
            })
            .collect::<Result<Vec<_>, ScenarioLoadError>>()?,
    ))
}

fn arc_resource_amounts(entries: Vec<ResourceAmountAsset>) -> Arc<[(&'static str, u32)]> {
    entries
        .into_iter()
        .map(|entry| (leak_str(entry.resource), entry.amount))
        .collect::<Vec<_>>()
        .into()
}

fn leak_str(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

fn validate_non_empty(
    value: &str,
    template_id: &str,
    path: &str,
    label: &str,
) -> Result<(), ScenarioLoadError> {
    if value.trim().is_empty() {
        return Err(invalid_template_definition(
            template_id,
            path,
            format!("{label} must not be empty"),
        ));
    }

    Ok(())
}

fn invalid_template_definition(
    template_id: &str,
    path: &str,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: template_id.into(),
        path: path.into(),
        reason: reason.into(),
    }
}

fn parse_construction_state(
    template_id: &str,
    path: &str,
    value: &str,
) -> Result<ConstructionState, ScenarioLoadError> {
    parse_authored_enum(template_id, path, value, "construction state")
}

fn parse_storage_access(
    template_id: &str,
    path: &str,
    value: &str,
) -> Result<StorageAccess, ScenarioLoadError> {
    StorageAccess::from_str(value)
        .map_err(|_| ())
        .or_else(|_| {
            let normalized = authored_camel_case_to_snake_case(value);
            StorageAccess::from_str(&normalized).map_err(|_| ())
        })
        .map_err(|_| {
            invalid_template_definition(
                template_id,
                path,
                format!("unknown storage access `{value}`"),
            )
        })
}

fn parse_work_category(
    template_id: &str,
    path: &str,
    value: &str,
) -> Result<WorkCategory, ScenarioLoadError> {
    WorkCategory::from_str(value).map_err(|_| {
        invalid_template_definition(
            template_id,
            path,
            format!("unknown work category `{value}`"),
        )
    })
}

fn resolve_need_id(
    template_id: &str,
    path: &str,
    value: &str,
) -> Result<crate::gameplay::ai::NeedId, ScenarioLoadError> {
    default_need_catalog().resolve(value).ok_or_else(|| {
        invalid_template_definition(template_id, path, format!("unknown need id `{value}`"))
    })
}

fn parse_authored_enum<T>(
    template_id: &str,
    path: &str,
    value: &str,
    kind: &str,
) -> Result<T, ScenarioLoadError>
where
    T: FromStr,
{
    T::from_str(value).map_err(|_| {
        invalid_template_definition(template_id, path, format!("unknown {kind} `{value}`"))
    })
}

fn authored_camel_case_to_snake_case(value: &str) -> String {
    let mut normalized = String::with_capacity(value.len() + 4);
    for (index, ch) in value.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                normalized.push('_');
            }
            normalized.push(ch.to_ascii_lowercase());
        } else {
            normalized.push(ch);
        }
    }
    normalized
}

fn starter_template_asset_directory() -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(STARTER_SETTLEMENT_TEMPLATE_ASSET_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settlement_positions_with_variant(
        template: &StarterSettlementTemplate,
        variant: StarterSettlementPlacementVariant,
    ) -> (
        GridRect,
        GridPosition,
        GridPosition,
        GridPosition,
        Vec<GridPosition>,
    ) {
        let anchor = GridPosition::new(20, 10);
        let settlement = template.instantiate_owned_with_variant(
            SettlementId::new(5),
            "Player Settlement",
            ScenarioSettlementControlKind::PlayerControlled,
            anchor,
            SettlementSpawnSlot(0),
            variant,
        );
        let citizen_positions = settlement.households[0]
            .citizens
            .iter()
            .map(|citizen| citizen.position)
            .collect::<Vec<_>>();

        (
            template.occupied_area_for_variant(variant),
            settlement.buildings[0].position,
            settlement.sites[0].position,
            settlement.storage_anchors[0].position,
            citizen_positions,
        )
    }

    fn assert_settlement_members_fit_region(
        template: &StarterSettlementTemplate,
        variant: StarterSettlementPlacementVariant,
        region: GridRect,
        seed: u64,
    ) {
        let anchor = template
            .centered_anchor_in_region_with_variant(region, variant)
            .expect("variant should fit inside the region");
        let anchor = template
            .placement_profile()
            .jittered_anchor_in_region(anchor, region, variant, seed);
        let settlement = template.instantiate_owned_with_variant(
            SettlementId::new(5),
            "Player Settlement",
            ScenarioSettlementControlKind::PlayerControlled,
            anchor,
            SettlementSpawnSlot(0),
            variant,
        );

        assert!(region.contains_rect(template.occupied_area_at_variant(anchor, variant)));
        for citizen in settlement.households[0].citizens.iter() {
            assert!(region.contains(citizen.position));
        }
        assert!(region.contains(settlement.buildings[0].position));
        assert!(region.contains(settlement.sites[0].position));
        assert!(region.contains(settlement.storage_anchors[0].position));
    }

    fn seeded_camp_template() -> StarterSettlementTemplate {
        StarterSettlementTemplateRegistry::load_from_assets()
            .expect("starter settlement templates should load")
            .template("seeded_camp_v1")
            .expect("seeded camp starter template should exist")
            .clone()
    }

    #[test]
    fn template_registry_loads_authored_start_templates_from_assets() {
        let registry = StarterSettlementTemplateRegistry::load_from_assets()
            .expect("starter settlement templates should load");

        assert_eq!(
            registry.ordered_ids().collect::<Vec<_>>(),
            vec!["blank_start_v1", "seeded_camp_v1", "sparse_camp_v1"]
        );
        let template = registry
            .template("seeded_camp_v1")
            .expect("seeded camp starter template should exist");
        assert_eq!(template.label(), "Seeded camp (v1)");
        assert!(template.description().contains("campfire foundation"));
        assert_eq!(
            template
                .supported_variants()
                .into_iter()
                .map(StarterSettlementPlacementVariant::label)
                .collect::<Vec<_>>(),
            vec![
                "deg0",
                "deg0 mirrored",
                "deg90",
                "deg90 mirrored",
                "deg180",
                "deg180 mirrored",
                "deg270",
                "deg270 mirrored",
            ]
        );
    }

    #[test]
    fn template_instantiation_preserves_relative_layout_and_explicit_campfire_site() {
        let template = seeded_camp_template();

        let settlement = template.instantiate_owned(
            SettlementId::new(5),
            "Player Settlement",
            ScenarioSettlementControlKind::PlayerControlled,
            GridPosition::new(20, 10),
            SettlementSpawnSlot(0),
        );

        assert_eq!(settlement.position, GridPosition::new(20, 10));
        assert_eq!(settlement.households.len(), 1);
        assert_eq!(settlement.buildings.len(), 1);
        assert_eq!(settlement.buildings[0].kind.as_ref(), "hut");
        assert_eq!(settlement.buildings[0].position, GridPosition::new(18, 8));
        assert_eq!(settlement.sites.len(), 1);
        assert_eq!(settlement.sites[0].target.as_ref(), "campfire");
        assert_eq!(settlement.sites[0].position, GridPosition::new(22, 10));
        assert_eq!(settlement.storage_anchors.len(), 1);
        assert!(settlement.storage_anchors[0].starter_stash);
        assert_eq!(
            settlement.storage_anchors[0].position,
            GridPosition::new(21, 9)
        );
    }

    #[test]
    fn template_occupied_area_tracks_seeded_camp_layout_bounds() {
        let template = seeded_camp_template();

        assert_eq!(template.occupied_area(), GridRect::new(-2, -2, 5, 4));
    }

    #[test]
    fn template_centered_anchor_keeps_seeded_camp_inside_target_region() {
        let template = seeded_camp_template();
        let region = GridRect::new(11, 10, 12, 8);

        let anchor = template
            .centered_anchor_in_region(region)
            .expect("seeded camp should fit inside the generated player spawn region");

        assert_eq!(anchor, GridPosition::new(16, 14));
        assert!(region.contains_rect(template.occupied_area_at(anchor)));
    }

    #[test]
    fn template_centered_anchor_rejects_regions_that_are_too_small() {
        let template = seeded_camp_template();

        assert!(
            template
                .centered_anchor_in_region(GridRect::new(0, 0, 4, 8))
                .is_none()
        );
        assert!(
            template
                .centered_anchor_in_region(GridRect::new(0, 0, 5, 3))
                .is_none()
        );
    }

    #[test]
    fn template_supported_variants_snapshot_seeded_camp_layouts() {
        let template = seeded_camp_template();

        let snapshots = template
            .supported_variants()
            .into_iter()
            .map(|variant| {
                let (occupied_area, building, site, stash, citizens) =
                    settlement_positions_with_variant(&template, variant);
                (
                    variant.label(),
                    occupied_area,
                    building,
                    site,
                    stash,
                    citizens,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            snapshots,
            vec![
                (
                    String::from("deg0"),
                    GridRect::new(-2, -2, 5, 4),
                    GridPosition::new(18, 8),
                    GridPosition::new(22, 10),
                    GridPosition::new(21, 9),
                    vec![
                        GridPosition::new(19, 10),
                        GridPosition::new(20, 9),
                        GridPosition::new(21, 10),
                        GridPosition::new(20, 11),
                    ],
                ),
                (
                    String::from("deg0 mirrored"),
                    GridRect::new(-2, -2, 5, 4),
                    GridPosition::new(22, 8),
                    GridPosition::new(18, 10),
                    GridPosition::new(19, 9),
                    vec![
                        GridPosition::new(21, 10),
                        GridPosition::new(20, 9),
                        GridPosition::new(19, 10),
                        GridPosition::new(20, 11),
                    ],
                ),
                (
                    String::from("deg90"),
                    GridRect::new(-2, -2, 4, 5),
                    GridPosition::new(18, 12),
                    GridPosition::new(20, 8),
                    GridPosition::new(19, 9),
                    vec![
                        GridPosition::new(20, 11),
                        GridPosition::new(19, 10),
                        GridPosition::new(20, 9),
                        GridPosition::new(21, 10),
                    ],
                ),
                (
                    String::from("deg90 mirrored"),
                    GridRect::new(-2, -2, 4, 5),
                    GridPosition::new(18, 8),
                    GridPosition::new(20, 12),
                    GridPosition::new(19, 11),
                    vec![
                        GridPosition::new(20, 9),
                        GridPosition::new(19, 10),
                        GridPosition::new(20, 11),
                        GridPosition::new(21, 10),
                    ],
                ),
                (
                    String::from("deg180"),
                    GridRect::new(-2, -1, 5, 4),
                    GridPosition::new(22, 12),
                    GridPosition::new(18, 10),
                    GridPosition::new(19, 11),
                    vec![
                        GridPosition::new(21, 10),
                        GridPosition::new(20, 11),
                        GridPosition::new(19, 10),
                        GridPosition::new(20, 9),
                    ],
                ),
                (
                    String::from("deg180 mirrored"),
                    GridRect::new(-2, -1, 5, 4),
                    GridPosition::new(18, 12),
                    GridPosition::new(22, 10),
                    GridPosition::new(21, 11),
                    vec![
                        GridPosition::new(19, 10),
                        GridPosition::new(20, 11),
                        GridPosition::new(21, 10),
                        GridPosition::new(20, 9),
                    ],
                ),
                (
                    String::from("deg270"),
                    GridRect::new(-1, -2, 4, 5),
                    GridPosition::new(22, 8),
                    GridPosition::new(20, 12),
                    GridPosition::new(21, 11),
                    vec![
                        GridPosition::new(20, 9),
                        GridPosition::new(21, 10),
                        GridPosition::new(20, 11),
                        GridPosition::new(19, 10),
                    ],
                ),
                (
                    String::from("deg270 mirrored"),
                    GridRect::new(-1, -2, 4, 5),
                    GridPosition::new(22, 12),
                    GridPosition::new(20, 8),
                    GridPosition::new(21, 9),
                    vec![
                        GridPosition::new(20, 11),
                        GridPosition::new(21, 10),
                        GridPosition::new(20, 9),
                        GridPosition::new(19, 10),
                    ],
                ),
            ]
        );
    }

    #[test]
    fn template_supported_variants_and_jitter_keep_seeded_camp_inside_target_region() {
        let template = seeded_camp_template();
        let region = GridRect::new(11, 10, 12, 8);

        for (index, variant) in template.supported_variants().into_iter().enumerate() {
            assert_settlement_members_fit_region(
                &template,
                variant,
                region,
                u64::try_from(index).unwrap_or_default() + 7,
            );
        }
    }
}
