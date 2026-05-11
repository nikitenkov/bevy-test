use std::borrow::Borrow;

use bevy::asset::{AssetPlugin, io::file::FileAssetReader};

use super::assets::PlaceholderAssets;
use super::shared::ChildPiecePose;
use crate::gameplay::catalog::vanilla_ids::loose_pile_visuals;
use crate::gameplay::construction::catalog::BuildingPlaceholderFamilyId;
use crate::gameplay::construction::prelude::ConstructionCatalog;
use crate::gameplay::economy::LoosePileVisualKind;
use crate::gameplay::world::WildlifeSpeciesRegistry;
use crate::prelude::*;
use serde::{Deserialize, Serialize};

const STRUCTURE_PLACEHOLDER_DIR: &str = "placeholders/structures";
const CITIZEN_CONFIG_PATH: &str = "placeholders/citizens/citizen.ron";
const DETAIL_TEXTURE_CATALOG_CONFIG_PATH: &str = "placeholders/detail_textures.ron";
const MATERIAL_PALETTE_CONFIG_PATH: &str = "placeholders/materials.ron";
const WILDLIFE_PLACEHOLDER_CONFIG_PATH: &str = "placeholders/wildlife.ron";
const RESOURCE_NODE_PLACEHOLDER_CONFIG_PATH: &str = "placeholders/resource_nodes.ron";
const TERRAIN_FEATURE_PLACEHOLDER_CONFIG_PATH: &str = "placeholders/terrain_features.ron";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PieceMesh {
    Plane,
    Cuboid,
    Sphere,
    Cylinder,
    Disk,
}

impl PieceMesh {
    pub fn handle(&self, assets: &PlaceholderAssets) -> Handle<Mesh> {
        match self {
            Self::Plane => assets.plane_mesh.clone(),
            Self::Cuboid => assets.cuboid_mesh.clone(),
            Self::Sphere => assets.sphere_mesh.clone(),
            Self::Cylinder => assets.cylinder_mesh.clone(),
            Self::Disk => assets.disk_mesh.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlaceholderMaterialId(Box<str>);

impl PlaceholderMaterialId {
    pub fn handle(&self, assets: &PlaceholderAssets) -> Handle<StandardMaterial> {
        assets.material(self).expect(
            "validated placeholder assets should contain every authored placeholder material id",
        )
    }
}

impl AsRef<str> for PlaceholderMaterialId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlaceholderMaterialId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for PlaceholderMaterialId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlaceholderDetailTextureId(Box<str>);

impl AsRef<str> for PlaceholderDetailTextureId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlaceholderDetailTextureId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for PlaceholderDetailTextureId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceholderDetailTexturePixel(pub u8, pub u8, pub u8);

impl PlaceholderDetailTexturePixel {
    pub const fn rgba(self) -> [u8; 4] {
        [self.0, self.1, self.2, u8::MAX]
    }

    #[cfg(test)]
    pub const fn has_color_channels(self) -> bool {
        self.0 != self.1 || self.1 != self.2
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceholderDetailTextureConfig {
    pub pixels: Vec<Vec<PlaceholderDetailTexturePixel>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceholderDetailTextureCatalogConfig {
    pub textures: BTreeMap<PlaceholderDetailTextureId, PlaceholderDetailTextureConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceholderMaterialLighting {
    Lit,
    Unlit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceholderMaterialAlphaMode {
    Opaque,
    Blend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaceholderMaterialConfig {
    pub base_color: Vec4,
    pub detail_texture: Option<PlaceholderDetailTextureId>,
    pub lighting: PlaceholderMaterialLighting,
    pub alpha_mode: PlaceholderMaterialAlphaMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaceholderMaterialPaletteConfig {
    pub materials: BTreeMap<PlaceholderMaterialId, PlaceholderMaterialConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChildPiecePoseConfig {
    pub offset: Vec3,
    pub scale: Vec3,
    pub pivot: Vec3,
    pub rotation: Option<Vec3>, // Euler XYZ
    pub quat: Option<Quat>,
}

impl From<ChildPiecePoseConfig> for ChildPiecePose {
    fn from(config: ChildPiecePoseConfig) -> Self {
        let rotation = if let Some(euler) = config.rotation {
            Quat::from_euler(EulerRot::XYZ, euler.x, euler.y, euler.z)
        } else {
            config.quat.unwrap_or(Quat::IDENTITY)
        };
        Self {
            offset: config.offset,
            scale: config.scale,
            pivot: config.pivot,
            rotation,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PieceConfig {
    pub label: String,
    pub mesh: PieceMesh,
    pub material: PlaceholderMaterialId,
    pub pose: ChildPiecePoseConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructureVisualConfig {
    pub pieces: Vec<PieceConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructurePlaceholderFamilyManifest {
    pub building: StructureVisualConfig,
    pub site: StructureVisualConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CitizenPoseId(Box<str>);

impl AsRef<str> for CitizenPoseId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for CitizenPoseId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CitizenPoseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for CitizenPoseId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitizenRigConfig {
    pub ground_contact_offset: Vec3,
    pub ground_contact_scale: Vec3,
    pub head: ChildPiecePoseConfig,
    pub shoulders: ChildPiecePoseConfig,
    pub left_arm: ChildPiecePoseConfig,
    pub right_arm: ChildPiecePoseConfig,
    pub waist_band: ChildPiecePoseConfig,
    pub left_leg: ChildPiecePoseConfig,
    pub right_leg: ChildPiecePoseConfig,
    pub satchel: Option<ChildPiecePoseConfig>,
    pub satchel_strap: Option<ChildPiecePoseConfig>,
    pub carry_bundle: Option<ChildPiecePoseConfig>,
    pub carry_strap: Option<ChildPiecePoseConfig>,
    pub work_apron: Option<ChildPiecePoseConfig>,
    pub tool_blank: Option<ChildPiecePoseConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CitizenPoseBlendConfig {
    pub carry_weight: f32,
    pub work_weight: f32,
    pub activation_threshold: f32,
    pub blend_order: i16,
    pub selection_priority: i16,
}

impl CitizenPoseBlendConfig {
    pub fn sample(self, carry_blend: f32, work_blend: f32) -> f32 {
        self.carry_weight
            .mul_add(carry_blend, self.work_weight * work_blend)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitizenPoseProfileConfig {
    pub blend: CitizenPoseBlendConfig,
    pub rig: CitizenRigConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitizenVisualConfig {
    pub default_pose: CitizenPoseId,
    pub poses: BTreeMap<CitizenPoseId, CitizenPoseProfileConfig>,
    pub dead: Vec<PieceConfig>,
}

impl CitizenVisualConfig {
    pub fn default_pose_profile(&self) -> Option<(&CitizenPoseId, &CitizenPoseProfileConfig)> {
        self.poses.get_key_value(&self.default_pose)
    }

    pub fn pose_profile(&self, pose_id: &str) -> Option<&CitizenPoseProfileConfig> {
        self.poses.get(pose_id)
    }

    pub fn pose_profiles(
        &self,
    ) -> impl Iterator<Item = (&CitizenPoseId, &CitizenPoseProfileConfig)> {
        self.poses.iter()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(transparent)]
pub struct ResourceNodePlaceholderProfileId(Box<str>);

impl AsRef<str> for ResourceNodePlaceholderProfileId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for ResourceNodePlaceholderProfileId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ResourceNodePlaceholderProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for ResourceNodePlaceholderProfileId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(transparent)]
pub struct ResourceNodePieceBuilderId(Box<str>);

impl AsRef<str> for ResourceNodePieceBuilderId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ResourceNodePieceBuilderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for ResourceNodePieceBuilderId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(transparent)]
pub struct TerrainFeaturePlaceholderProfileId(Box<str>);

impl AsRef<str> for TerrainFeaturePlaceholderProfileId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for TerrainFeaturePlaceholderProfileId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TerrainFeaturePlaceholderProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for TerrainFeaturePlaceholderProfileId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TerrainFeaturePlaceholderVariantConfig {
    pub height: f32,
    pub scale: Vec3,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TerrainFeaturePlaceholderProfileConfig {
    pub mesh: PieceMesh,
    pub material: PlaceholderMaterialId,
    pub cell_width: u32,
    pub cell_height: u32,
    pub primary_label: Box<str>,
    pub secondary_label: Box<str>,
    #[serde(default)]
    pub variants: Vec<TerrainFeaturePlaceholderVariantConfig>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TerrainFeaturePlaceholderCatalogConfig {
    #[serde(default)]
    pub profiles:
        BTreeMap<TerrainFeaturePlaceholderProfileId, TerrainFeaturePlaceholderProfileConfig>,
    #[serde(default)]
    pub visuals: BTreeMap<Box<str>, TerrainFeaturePlaceholderProfileId>,
}

impl TerrainFeaturePlaceholderCatalogConfig {
    pub fn has_visual(&self, visual_key: &str) -> bool {
        self.visuals.contains_key(visual_key)
    }

    pub fn resolve_profile(
        &self,
        visual_key: &str,
    ) -> Option<&TerrainFeaturePlaceholderProfileConfig> {
        let profile_id = self.visuals.get(visual_key)?;
        self.profiles.get(profile_id.as_ref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(transparent)]
pub struct WildlifePieceBuilderId(Box<str>);

impl AsRef<str> for WildlifePieceBuilderId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WildlifePieceBuilderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for WildlifePieceBuilderId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WildlifePresentationProfileConfig {
    pub alive_root_material: PlaceholderMaterialId,
    pub detail_material: PlaceholderMaterialId,
    pub accent_material: PlaceholderMaterialId,
    pub dead_root_material: PlaceholderMaterialId,
    pub dead_detail_material: PlaceholderMaterialId,
    pub dead_accent_material: PlaceholderMaterialId,
    pub alive_root_scale: Vec3,
    pub dead_root_scale: Vec3,
    pub bob_amplitude: f32,
    pub alive_ground_contact_scale: Vec3,
    pub dead_ground_contact_scale: Vec3,
    pub pick_volume_elevation: f32,
    pub pick_volume_padding: Vec3,
    pub selection_scale: Vec3,
    pub piece_builder: WildlifePieceBuilderId,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WildlifePlaceholderCatalogConfig {
    #[serde(default)]
    pub profiles: BTreeMap<Box<str>, WildlifePresentationProfileConfig>,
}

impl WildlifePlaceholderCatalogConfig {
    pub fn resolve_profile(
        &self,
        visual_family: &str,
    ) -> Option<&WildlifePresentationProfileConfig> {
        self.profiles.get(visual_family)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ResourceNodeAxisScaleBandConfig {
    pub slope: f32,
    pub base: f32,
    pub min: f32,
    pub max: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ResourceNodeScaleBandConfig {
    pub width: ResourceNodeAxisScaleBandConfig,
    pub height: ResourceNodeAxisScaleBandConfig,
    pub depth_ratio: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ResourceNodeGroundContactTuningConfig {
    pub x_multiplier: f32,
    pub z_multiplier: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ResourceNodePlaceholderProfileConfig {
    pub root_label: Box<str>,
    pub root_mesh: PieceMesh,
    pub material: PlaceholderMaterialId,
    pub scale_band: ResourceNodeScaleBandConfig,
    pub ground_contact: ResourceNodeGroundContactTuningConfig,
    pub piece_builder: ResourceNodePieceBuilderId,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum ResourceNodePlaceholderSelectorConfig {
    LoosePileVisual {
        variants: BTreeMap<LoosePileVisualKind, ResourceNodePlaceholderProfileId>,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ResourceNodePlaceholderCatalogConfig {
    #[serde(default)]
    pub profiles: BTreeMap<ResourceNodePlaceholderProfileId, ResourceNodePlaceholderProfileConfig>,
    #[serde(default)]
    pub selectors:
        BTreeMap<ResourceNodePlaceholderProfileId, ResourceNodePlaceholderSelectorConfig>,
}

impl ResourceNodePlaceholderCatalogConfig {
    pub fn has_profile(&self, id: &str) -> bool {
        self.profiles.contains_key(id) || self.selectors.contains_key(id)
    }

    pub fn uses_loose_pile_visual_selector(&self, id: &str) -> bool {
        self.selectors.contains_key(id)
    }

    pub fn resolve_profile(
        &self,
        id: &str,
        loose_pile_visual: Option<LoosePileVisualKind>,
    ) -> Option<&ResourceNodePlaceholderProfileConfig> {
        if let Some(profile) = self.profiles.get(id) {
            return Some(profile);
        }

        match self.selectors.get(id)? {
            ResourceNodePlaceholderSelectorConfig::LoosePileVisual { variants } => {
                let loose_pile_visual = loose_pile_visual?;
                let profile_id = variants.get(&loose_pile_visual)?;
                self.profiles.get(profile_id.as_ref())
            }
        }
    }
}

#[derive(Resource, Clone, Debug)]
pub struct PlaceholderConfigs {
    pub structure_families:
        HashMap<BuildingPlaceholderFamilyId, StructurePlaceholderFamilyManifest>,
    pub citizen: CitizenVisualConfig,
    pub detail_textures: PlaceholderDetailTextureCatalogConfig,
    pub material_palette: PlaceholderMaterialPaletteConfig,
    pub wildlife_placeholders: WildlifePlaceholderCatalogConfig,
    pub resource_node_placeholders: ResourceNodePlaceholderCatalogConfig,
    pub terrain_feature_placeholders: TerrainFeaturePlaceholderCatalogConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceholderConfigLoadError {
    ReadDirectoryFailed {
        path: Box<str>,
        message: Box<str>,
    },
    ReadDirectoryEntryFailed {
        path: Box<str>,
        message: Box<str>,
    },
    ReadFailed {
        path: Box<str>,
        message: Box<str>,
    },
    ParseFailed {
        path: Box<str>,
        message: Box<str>,
    },
    InvalidFileNameUtf8 {
        path: Box<str>,
    },
    InvalidFileStemUtf8 {
        path: Box<str>,
    },
    DuplicateStructureFamilyId {
        family_id: Box<str>,
        first_path: Box<str>,
        duplicate_path: Box<str>,
    },
    MissingStructureFamilyManifest {
        family_id: Box<str>,
        building_ids: Box<[Box<str>]>,
    },
    MissingPlaceholderMaterialDefinition {
        material_id: Box<str>,
        references: Box<[Box<str>]>,
    },
    MissingCitizenDefaultPose {
        pose_id: Box<str>,
    },
    WildlifeRegistryUnavailable {
        message: Box<str>,
    },
    MissingWildlifePresentationProfile {
        visual_family: Box<str>,
        species_ids: Box<[Box<str>]>,
    },
    UnknownWildlifePieceBuilder {
        visual_family: Box<str>,
        piece_builder_id: Box<str>,
    },
    EmptyResourceNodePlaceholderRootLabel {
        profile_id: Box<str>,
    },
    ConflictingResourceNodePlaceholderId {
        id: Box<str>,
    },
    MissingResourceNodePlaceholderProfile {
        selector_id: Box<str>,
        loose_pile_visual: Box<str>,
        profile_id: Box<str>,
    },
    MissingTerrainFeaturePlaceholderProfile {
        visual_key: Box<str>,
        profile_id: Box<str>,
    },
    InvalidTerrainFeaturePlaceholderCellDimensions {
        profile_id: Box<str>,
        cell_width: u32,
        cell_height: u32,
    },
    EmptyTerrainFeaturePlaceholderVariants {
        profile_id: Box<str>,
    },
    EmptyTerrainFeaturePlaceholderLabel {
        profile_id: Box<str>,
        label_role: Box<str>,
    },
    UnknownResourceNodePieceBuilder {
        profile_id: Box<str>,
        piece_builder_id: Box<str>,
    },
    UnsupportedPlaceholderDetailTextureId {
        material_id: Box<str>,
        detail_texture_id: Box<str>,
    },
    InvalidPlaceholderDetailTextureDimensions {
        detail_texture_id: Box<str>,
        rows: usize,
        columns: Box<[usize]>,
    },
}

impl fmt::Display for PlaceholderConfigLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadDirectoryFailed { path, message } => {
                write!(
                    f,
                    "failed to read placeholder config directory {path}: {message}"
                )
            }
            Self::ReadDirectoryEntryFailed { path, message } => write!(
                f,
                "failed to read a placeholder config entry from {path}: {message}"
            ),
            Self::ReadFailed { path, message } => {
                write!(
                    f,
                    "failed to read placeholder config file {path}: {message}"
                )
            }
            Self::ParseFailed { path, message } => {
                write!(
                    f,
                    "failed to parse placeholder config file {path}: {message}"
                )
            }
            Self::InvalidFileNameUtf8 { path } => {
                write!(
                    f,
                    "placeholder config path must have a valid utf-8 file name: {path}"
                )
            }
            Self::InvalidFileStemUtf8 { path } => {
                write!(
                    f,
                    "placeholder config path must have a valid utf-8 file stem: {path}"
                )
            }
            Self::DuplicateStructureFamilyId {
                family_id,
                first_path,
                duplicate_path,
            } => write!(
                f,
                "duplicate structure placeholder family `{family_id}` in {duplicate_path} (already declared in {first_path})"
            ),
            Self::MissingStructureFamilyManifest {
                family_id,
                building_ids,
            } => write!(
                f,
                "missing structure placeholder family manifest `{family_id}` referenced by building ids: {}",
                building_ids.join(", ")
            ),
            Self::MissingPlaceholderMaterialDefinition {
                material_id,
                references,
            } => write!(
                f,
                "missing placeholder material `{material_id}` referenced by: {}",
                references.join(", ")
            ),
            Self::MissingCitizenDefaultPose { pose_id } => write!(
                f,
                "citizen placeholder config declares unknown default pose `{pose_id}`"
            ),
            Self::WildlifeRegistryUnavailable { message } => {
                write!(
                    f,
                    "failed to load wildlife species registry while validating placeholder configs: {message}"
                )
            }
            Self::MissingWildlifePresentationProfile {
                visual_family,
                species_ids,
            } => write!(
                f,
                "wildlife visual family `{visual_family}` is used by authored species but has no presentation profile; referenced by: {}",
                species_ids.join(", ")
            ),
            Self::UnknownWildlifePieceBuilder {
                visual_family,
                piece_builder_id,
            } => write!(
                f,
                "wildlife presentation profile `{visual_family}` references unknown piece builder `{piece_builder_id}`"
            ),
            Self::EmptyResourceNodePlaceholderRootLabel { profile_id } => write!(
                f,
                "resource-node placeholder profile `{profile_id}` must define a non-empty root label"
            ),
            Self::ConflictingResourceNodePlaceholderId { id } => write!(
                f,
                "resource-node placeholder id `{id}` is declared as both a profile and a selector"
            ),
            Self::MissingResourceNodePlaceholderProfile {
                selector_id,
                loose_pile_visual,
                profile_id,
            } => write!(
                f,
                "resource-node placeholder selector `{selector_id}` maps loose-pile visual `{loose_pile_visual}` to unknown profile `{profile_id}`"
            ),
            Self::MissingTerrainFeaturePlaceholderProfile {
                visual_key,
                profile_id,
            } => write!(
                f,
                "terrain-feature visual key `{visual_key}` maps to unknown profile `{profile_id}`"
            ),
            Self::InvalidTerrainFeaturePlaceholderCellDimensions {
                profile_id,
                cell_width,
                cell_height,
            } => write!(
                f,
                "terrain-feature placeholder profile `{profile_id}` must use non-zero cell dimensions; got width={cell_width}, height={cell_height}"
            ),
            Self::EmptyTerrainFeaturePlaceholderVariants { profile_id } => write!(
                f,
                "terrain-feature placeholder profile `{profile_id}` must define at least one variant"
            ),
            Self::EmptyTerrainFeaturePlaceholderLabel {
                profile_id,
                label_role,
            } => write!(
                f,
                "terrain-feature placeholder profile `{profile_id}` has an empty `{label_role}` label"
            ),
            Self::UnknownResourceNodePieceBuilder {
                profile_id,
                piece_builder_id,
            } => write!(
                f,
                "resource-node placeholder profile `{profile_id}` references unknown piece builder `{piece_builder_id}`"
            ),
            Self::UnsupportedPlaceholderDetailTextureId {
                material_id,
                detail_texture_id,
            } => write!(
                f,
                "placeholder material `{material_id}` references unsupported detail texture `{detail_texture_id}`"
            ),
            Self::InvalidPlaceholderDetailTextureDimensions {
                detail_texture_id,
                rows,
                columns,
            } => write!(
                f,
                "placeholder detail texture `{detail_texture_id}` must be an 8x8 pixel grid, got {rows} rows with column counts: {}",
                columns
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

impl std::error::Error for PlaceholderConfigLoadError {}

impl PlaceholderConfigs {
    pub fn load_from_assets(
        construction_catalog: &ConstructionCatalog,
    ) -> Result<Self, PlaceholderConfigLoadError> {
        load_from_asset_root(&placeholder_asset_root(), construction_catalog)
    }

    pub fn structure_family(
        &self,
        family: &BuildingPlaceholderFamilyId,
    ) -> Option<&StructurePlaceholderFamilyManifest> {
        self.structure_families.get(family)
    }

    pub fn building_visual(
        &self,
        family: &BuildingPlaceholderFamilyId,
    ) -> Option<&StructureVisualConfig> {
        self.structure_family(family).map(|family| &family.building)
    }

    pub fn site_visual(
        &self,
        family: &BuildingPlaceholderFamilyId,
    ) -> Option<&StructureVisualConfig> {
        self.structure_family(family).map(|family| &family.site)
    }

    pub fn material_configs(&self) -> &BTreeMap<PlaceholderMaterialId, PlaceholderMaterialConfig> {
        &self.material_palette.materials
    }

    pub fn citizen_visual_config(&self) -> &CitizenVisualConfig {
        &self.citizen
    }

    pub fn citizen_default_pose_profile(&self) -> (&CitizenPoseId, &CitizenPoseProfileConfig) {
        self.citizen.default_pose_profile().expect(
            "validated placeholder configs should contain the authored default citizen pose",
        )
    }

    pub fn citizen_pose_profile(&self, pose_id: &str) -> Option<&CitizenPoseProfileConfig> {
        self.citizen.pose_profile(pose_id)
    }

    pub fn detail_texture_configs(
        &self,
    ) -> &BTreeMap<PlaceholderDetailTextureId, PlaceholderDetailTextureConfig> {
        &self.detail_textures.textures
    }

    pub fn wildlife_presentation_profile(
        &self,
        visual_family: &str,
    ) -> Option<&WildlifePresentationProfileConfig> {
        self.wildlife_placeholders.resolve_profile(visual_family)
    }

    pub fn resource_node_placeholder_catalog(&self) -> &ResourceNodePlaceholderCatalogConfig {
        &self.resource_node_placeholders
    }

    pub fn terrain_feature_placeholder_catalog(&self) -> &TerrainFeaturePlaceholderCatalogConfig {
        &self.terrain_feature_placeholders
    }

    #[cfg(test)]
    pub fn has_resource_node_placeholder_profile(&self, id: &str) -> bool {
        self.resource_node_placeholders.has_profile(id)
    }

    #[cfg(test)]
    pub fn has_wildlife_presentation_profile(&self, visual_family: &str) -> bool {
        self.wildlife_presentation_profile(visual_family).is_some()
    }

    #[cfg(test)]
    pub fn has_terrain_feature_placeholder_visual(&self, visual_key: &str) -> bool {
        self.terrain_feature_placeholders.has_visual(visual_key)
    }

    pub fn resource_node_placeholder_profile_uses_loose_pile_visual(&self, id: &str) -> bool {
        self.resource_node_placeholders
            .uses_loose_pile_visual_selector(id)
    }
}

pub fn load_resource_node_placeholder_catalog_from_assets()
-> Result<ResourceNodePlaceholderCatalogConfig, PlaceholderConfigLoadError> {
    load_resource_node_placeholder_catalog_from_root(&placeholder_asset_root())
}

fn load_from_asset_root(
    asset_root: &Path,
    construction_catalog: &ConstructionCatalog,
) -> Result<PlaceholderConfigs, PlaceholderConfigLoadError> {
    let structure_families = load_structure_placeholder_family_configs(asset_root)?;
    validate_structure_placeholder_families(construction_catalog, &structure_families)?;
    let citizen = load_ron_from_root(asset_root, CITIZEN_CONFIG_PATH)?;
    validate_citizen_visual_config(&citizen)?;
    let detail_textures = load_ron_from_root(asset_root, DETAIL_TEXTURE_CATALOG_CONFIG_PATH)?;
    validate_placeholder_detail_textures(&detail_textures)?;
    let material_palette = load_ron_from_root(asset_root, MATERIAL_PALETTE_CONFIG_PATH)?;
    let wildlife_placeholders = load_wildlife_placeholder_catalog_from_root(asset_root)?;
    let wildlife_registry = WildlifeSpeciesRegistry::try_shared().map_err(|error| {
        PlaceholderConfigLoadError::WildlifeRegistryUnavailable {
            message: error.to_string().into_boxed_str(),
        }
    })?;
    validate_wildlife_placeholder_catalog(&wildlife_placeholders, wildlife_registry)?;
    let resource_node_placeholders = load_resource_node_placeholder_catalog_from_root(asset_root)?;
    validate_resource_node_placeholder_catalog(&resource_node_placeholders)?;
    let terrain_feature_placeholders =
        load_terrain_feature_placeholder_catalog_from_root(asset_root)?;
    validate_terrain_feature_placeholder_catalog(&terrain_feature_placeholders)?;
    validate_placeholder_material_palette(
        &structure_families,
        &citizen,
        &wildlife_placeholders,
        &resource_node_placeholders,
        &terrain_feature_placeholders,
        &detail_textures,
        &material_palette,
    )?;
    Ok(PlaceholderConfigs {
        structure_families,
        citizen,
        detail_textures,
        material_palette,
        wildlife_placeholders,
        resource_node_placeholders,
        terrain_feature_placeholders,
    })
}

fn load_wildlife_placeholder_catalog_from_root(
    asset_root: &Path,
) -> Result<WildlifePlaceholderCatalogConfig, PlaceholderConfigLoadError> {
    load_ron_from_root(asset_root, WILDLIFE_PLACEHOLDER_CONFIG_PATH)
}

fn load_resource_node_placeholder_catalog_from_root(
    asset_root: &Path,
) -> Result<ResourceNodePlaceholderCatalogConfig, PlaceholderConfigLoadError> {
    load_ron_from_root(asset_root, RESOURCE_NODE_PLACEHOLDER_CONFIG_PATH)
}

fn load_terrain_feature_placeholder_catalog_from_root(
    asset_root: &Path,
) -> Result<TerrainFeaturePlaceholderCatalogConfig, PlaceholderConfigLoadError> {
    load_ron_from_root(asset_root, TERRAIN_FEATURE_PLACEHOLDER_CONFIG_PATH)
}

fn validate_citizen_visual_config(
    citizen: &CitizenVisualConfig,
) -> Result<(), PlaceholderConfigLoadError> {
    if citizen.default_pose_profile().is_some() {
        return Ok(());
    }

    Err(PlaceholderConfigLoadError::MissingCitizenDefaultPose {
        pose_id: citizen.default_pose.to_string().into_boxed_str(),
    })
}

fn validate_placeholder_material_palette(
    structure_families: &HashMap<BuildingPlaceholderFamilyId, StructurePlaceholderFamilyManifest>,
    citizen: &CitizenVisualConfig,
    wildlife_placeholders: &WildlifePlaceholderCatalogConfig,
    resource_node_placeholders: &ResourceNodePlaceholderCatalogConfig,
    terrain_feature_placeholders: &TerrainFeaturePlaceholderCatalogConfig,
    detail_textures: &PlaceholderDetailTextureCatalogConfig,
    material_palette: &PlaceholderMaterialPaletteConfig,
) -> Result<(), PlaceholderConfigLoadError> {
    let required_materials = collect_required_placeholder_material_references(
        structure_families,
        citizen,
        wildlife_placeholders,
        resource_node_placeholders,
        terrain_feature_placeholders,
    );
    for (material_id, mut references) in required_materials {
        if material_palette.materials.contains_key(&material_id) {
            continue;
        }

        references.sort();
        return Err(
            PlaceholderConfigLoadError::MissingPlaceholderMaterialDefinition {
                material_id: material_id.to_string().into_boxed_str(),
                references: references.into_boxed_slice(),
            },
        );
    }

    for (material_id, config) in &material_palette.materials {
        let Some(detail_texture_id) = config.detail_texture.as_ref() else {
            continue;
        };
        if detail_textures.textures.contains_key(detail_texture_id) {
            continue;
        }

        return Err(
            PlaceholderConfigLoadError::UnsupportedPlaceholderDetailTextureId {
                material_id: material_id.to_string().into_boxed_str(),
                detail_texture_id: detail_texture_id.to_string().into_boxed_str(),
            },
        );
    }

    Ok(())
}

fn validate_wildlife_placeholder_catalog(
    catalog: &WildlifePlaceholderCatalogConfig,
    wildlife_registry: &WildlifeSpeciesRegistry,
) -> Result<(), PlaceholderConfigLoadError> {
    for (visual_family, profile) in &catalog.profiles {
        if !super::wildlife::has_wildlife_piece_builder(&profile.piece_builder) {
            return Err(PlaceholderConfigLoadError::UnknownWildlifePieceBuilder {
                visual_family: visual_family.clone(),
                piece_builder_id: profile.piece_builder.to_string().into_boxed_str(),
            });
        }
    }

    let mut missing_profiles = BTreeMap::<Box<str>, Vec<Box<str>>>::new();
    for species in wildlife_registry.iter() {
        let visual_family = wildlife_registry.visual_family(species);
        if catalog.profiles.contains_key(visual_family) {
            continue;
        }

        missing_profiles
            .entry(visual_family.into())
            .or_default()
            .push(wildlife_registry.key(species).into());
    }

    if let Some((visual_family, mut species_ids)) = missing_profiles.into_iter().next() {
        species_ids.sort();
        return Err(
            PlaceholderConfigLoadError::MissingWildlifePresentationProfile {
                visual_family,
                species_ids: species_ids.into_boxed_slice(),
            },
        );
    }

    Ok(())
}

fn validate_resource_node_placeholder_catalog(
    catalog: &ResourceNodePlaceholderCatalogConfig,
) -> Result<(), PlaceholderConfigLoadError> {
    for profile_id in catalog.profiles.keys() {
        if catalog.selectors.contains_key(profile_id.as_ref()) {
            return Err(
                PlaceholderConfigLoadError::ConflictingResourceNodePlaceholderId {
                    id: profile_id.to_string().into_boxed_str(),
                },
            );
        }
    }

    for (profile_id, profile) in &catalog.profiles {
        if profile.root_label.trim().is_empty() {
            return Err(
                PlaceholderConfigLoadError::EmptyResourceNodePlaceholderRootLabel {
                    profile_id: profile_id.to_string().into_boxed_str(),
                },
            );
        }

        if !super::resource_nodes::has_resource_node_piece_builder(&profile.piece_builder) {
            return Err(
                PlaceholderConfigLoadError::UnknownResourceNodePieceBuilder {
                    profile_id: profile_id.to_string().into_boxed_str(),
                    piece_builder_id: profile.piece_builder.to_string().into_boxed_str(),
                },
            );
        }
    }

    for (selector_id, selector) in &catalog.selectors {
        match selector {
            ResourceNodePlaceholderSelectorConfig::LoosePileVisual { variants } => {
                for (loose_pile_visual, profile_id) in variants {
                    if catalog.profiles.contains_key(profile_id.as_ref()) {
                        continue;
                    }

                    return Err(
                        PlaceholderConfigLoadError::MissingResourceNodePlaceholderProfile {
                            selector_id: selector_id.to_string().into_boxed_str(),
                            loose_pile_visual: display_loose_pile_visual(*loose_pile_visual),
                            profile_id: profile_id.to_string().into_boxed_str(),
                        },
                    );
                }
            }
        }
    }

    Ok(())
}

fn validate_terrain_feature_placeholder_catalog(
    catalog: &TerrainFeaturePlaceholderCatalogConfig,
) -> Result<(), PlaceholderConfigLoadError> {
    for (profile_id, profile) in &catalog.profiles {
        if profile.cell_width == 0 || profile.cell_height == 0 {
            return Err(
                PlaceholderConfigLoadError::InvalidTerrainFeaturePlaceholderCellDimensions {
                    profile_id: profile_id.to_string().into_boxed_str(),
                    cell_width: profile.cell_width,
                    cell_height: profile.cell_height,
                },
            );
        }
        if profile.variants.is_empty() {
            return Err(
                PlaceholderConfigLoadError::EmptyTerrainFeaturePlaceholderVariants {
                    profile_id: profile_id.to_string().into_boxed_str(),
                },
            );
        }
        if profile.primary_label.trim().is_empty() {
            return Err(
                PlaceholderConfigLoadError::EmptyTerrainFeaturePlaceholderLabel {
                    profile_id: profile_id.to_string().into_boxed_str(),
                    label_role: "primary".into(),
                },
            );
        }
        if profile.secondary_label.trim().is_empty() {
            return Err(
                PlaceholderConfigLoadError::EmptyTerrainFeaturePlaceholderLabel {
                    profile_id: profile_id.to_string().into_boxed_str(),
                    label_role: "secondary".into(),
                },
            );
        }
    }

    for (visual_key, profile_id) in &catalog.visuals {
        if catalog.profiles.contains_key(profile_id.as_ref()) {
            continue;
        }

        return Err(
            PlaceholderConfigLoadError::MissingTerrainFeaturePlaceholderProfile {
                visual_key: visual_key.clone(),
                profile_id: profile_id.to_string().into_boxed_str(),
            },
        );
    }

    Ok(())
}

fn display_loose_pile_visual(kind: LoosePileVisualKind) -> Box<str> {
    if kind == loose_pile_visuals::STONE {
        return "stone".into();
    }
    if kind == loose_pile_visuals::WOOD_LOGS {
        return "wood_logs".into();
    }
    if kind == loose_pile_visuals::FOOD {
        return "food".into();
    }
    if kind == loose_pile_visuals::MATERIAL {
        return "material".into();
    }
    if kind == loose_pile_visuals::TOOL {
        return "tool".into();
    }

    format!("raw:{}", kind.raw()).into_boxed_str()
}

fn validate_placeholder_detail_textures(
    detail_textures: &PlaceholderDetailTextureCatalogConfig,
) -> Result<(), PlaceholderConfigLoadError> {
    for (detail_texture_id, config) in &detail_textures.textures {
        let columns = config
            .pixels
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        if config.pixels.len() == 8
            && columns
                .iter()
                .copied()
                .all(|column_count| column_count == 8)
        {
            continue;
        }

        return Err(
            PlaceholderConfigLoadError::InvalidPlaceholderDetailTextureDimensions {
                detail_texture_id: detail_texture_id.to_string().into_boxed_str(),
                rows: config.pixels.len(),
                columns,
            },
        );
    }

    Ok(())
}

fn collect_required_placeholder_material_references(
    structure_families: &HashMap<BuildingPlaceholderFamilyId, StructurePlaceholderFamilyManifest>,
    citizen: &CitizenVisualConfig,
    wildlife_placeholders: &WildlifePlaceholderCatalogConfig,
    resource_node_placeholders: &ResourceNodePlaceholderCatalogConfig,
    terrain_feature_placeholders: &TerrainFeaturePlaceholderCatalogConfig,
) -> BTreeMap<PlaceholderMaterialId, Vec<Box<str>>> {
    let mut references = BTreeMap::<PlaceholderMaterialId, Vec<Box<str>>>::new();

    for material_id in required_runtime_placeholder_material_ids() {
        references
            .entry(PlaceholderMaterialId::from(*material_id))
            .or_default()
            .push(format!("runtime:{material_id}").into_boxed_str());
    }

    for (family, manifest) in structure_families {
        collect_piece_material_references(
            &mut references,
            &manifest.building,
            &format!("structure:{family}:building"),
        );
        collect_piece_material_references(
            &mut references,
            &manifest.site,
            &format!("structure:{family}:site"),
        );
    }
    collect_piece_slice_material_references(&mut references, &citizen.dead, "citizen:dead");
    collect_wildlife_placeholder_material_references(&mut references, wildlife_placeholders);
    collect_resource_node_placeholder_material_references(
        &mut references,
        resource_node_placeholders,
    );
    collect_terrain_feature_placeholder_material_references(
        &mut references,
        terrain_feature_placeholders,
    );

    references
}

fn collect_piece_material_references(
    references: &mut BTreeMap<PlaceholderMaterialId, Vec<Box<str>>>,
    config: &StructureVisualConfig,
    prefix: &str,
) {
    collect_piece_slice_material_references(references, &config.pieces, prefix);
}

fn collect_piece_slice_material_references(
    references: &mut BTreeMap<PlaceholderMaterialId, Vec<Box<str>>>,
    pieces: &[PieceConfig],
    prefix: &str,
) {
    for piece in pieces {
        references
            .entry(piece.material.clone())
            .or_default()
            .push(format!("{prefix}:{}", piece.label).into_boxed_str());
    }
}

fn collect_wildlife_placeholder_material_references(
    references: &mut BTreeMap<PlaceholderMaterialId, Vec<Box<str>>>,
    catalog: &WildlifePlaceholderCatalogConfig,
) {
    for (visual_family, profile) in &catalog.profiles {
        for (material_id, slot) in [
            (&profile.alive_root_material, "alive_root"),
            (&profile.detail_material, "detail"),
            (&profile.accent_material, "accent"),
            (&profile.dead_root_material, "dead_root"),
            (&profile.dead_detail_material, "dead_detail"),
            (&profile.dead_accent_material, "dead_accent"),
        ] {
            references
                .entry(material_id.clone())
                .or_default()
                .push(format!("wildlife:{visual_family}:{slot}").into_boxed_str());
        }
    }
}

fn collect_resource_node_placeholder_material_references(
    references: &mut BTreeMap<PlaceholderMaterialId, Vec<Box<str>>>,
    catalog: &ResourceNodePlaceholderCatalogConfig,
) {
    for (profile_id, profile) in &catalog.profiles {
        references
            .entry(profile.material.clone())
            .or_default()
            .push(format!("resource_node:{profile_id}:root").into_boxed_str());
    }
}

fn collect_terrain_feature_placeholder_material_references(
    references: &mut BTreeMap<PlaceholderMaterialId, Vec<Box<str>>>,
    catalog: &TerrainFeaturePlaceholderCatalogConfig,
) {
    for (profile_id, profile) in &catalog.profiles {
        references
            .entry(profile.material.clone())
            .or_default()
            .push(format!("terrain_feature:{profile_id}:piece").into_boxed_str());
    }
}

fn required_runtime_placeholder_material_ids() -> &'static [&'static str] {
    &[
        "ground",
        "landmark_trim",
        "ember",
        "building_marker",
        "stash_marker",
        "resource_marker",
        "starter_stash",
        "forest",
        "stone",
        "building",
        "roof",
        "hardware",
        "cloth",
        "ash",
        "site",
        "site_blocked",
        "citizen",
        "dead_citizen",
        "food_node",
        "material_node",
        "tool_node",
        "ground_contact",
        "job_open",
        "job_claimed",
        "job_problem",
        "selection",
        "pick_volume",
        "preview_valid",
        "preview_invalid",
    ]
}

fn load_structure_placeholder_family_configs(
    asset_root: &Path,
) -> Result<
    HashMap<BuildingPlaceholderFamilyId, StructurePlaceholderFamilyManifest>,
    PlaceholderConfigLoadError,
> {
    let resolved_directory = asset_root.join(STRUCTURE_PLACEHOLDER_DIR);
    let resolved_directory_display = resolved_directory.display().to_string().into_boxed_str();
    let mut entries = std::fs::read_dir(&resolved_directory)
        .map_err(|error| PlaceholderConfigLoadError::ReadDirectoryFailed {
            path: resolved_directory_display.clone(),
            message: error.to_string().into_boxed_str(),
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(
            |error| PlaceholderConfigLoadError::ReadDirectoryEntryFailed {
                path: resolved_directory_display.clone(),
                message: error.to_string().into_boxed_str(),
            },
        )?;
    entries.retain(|entry| {
        entry
            .path()
            .extension()
            .is_some_and(|extension| extension == "ron")
    });
    entries.sort_by_key(std::fs::DirEntry::path);

    let mut configs = HashMap::new();
    let mut loaded_paths = HashMap::<BuildingPlaceholderFamilyId, Box<str>>::new();
    for entry in entries {
        let path = entry.path();
        let path_string = path.display().to_string().into_boxed_str();
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| PlaceholderConfigLoadError::InvalidFileNameUtf8 {
                path: path_string.clone(),
            })?;
        let family = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(BuildingPlaceholderFamilyId::from)
            .ok_or(PlaceholderConfigLoadError::InvalidFileStemUtf8 { path: path_string })?;
        let relative_path = format!("{STRUCTURE_PLACEHOLDER_DIR}/{file_name}");
        if let Some(first_path) =
            loaded_paths.insert(family.clone(), relative_path.clone().into_boxed_str())
        {
            return Err(PlaceholderConfigLoadError::DuplicateStructureFamilyId {
                family_id: family.to_string().into_boxed_str(),
                first_path,
                duplicate_path: relative_path.into_boxed_str(),
            });
        }
        let manifest = load_ron_from_root(asset_root, &relative_path)?;
        configs.insert(family, manifest);
    }

    Ok(configs)
}

fn validate_structure_placeholder_families(
    construction_catalog: &ConstructionCatalog,
    structure_families: &HashMap<BuildingPlaceholderFamilyId, StructurePlaceholderFamilyManifest>,
) -> Result<(), PlaceholderConfigLoadError> {
    let mut referenced_families = BTreeMap::<BuildingPlaceholderFamilyId, Vec<Box<str>>>::new();
    for entry in construction_catalog.entries() {
        let Some(family) = entry.definition().placeholder_family() else {
            continue;
        };
        referenced_families
            .entry(family.clone())
            .or_default()
            .push(entry.id().to_string().into_boxed_str());
    }

    for (family, mut building_ids) in referenced_families {
        if structure_families.contains_key(&family) {
            continue;
        }
        building_ids.sort();
        return Err(PlaceholderConfigLoadError::MissingStructureFamilyManifest {
            family_id: family.to_string().into_boxed_str(),
            building_ids: building_ids.into_boxed_slice(),
        });
    }

    Ok(())
}

fn load_ron_from_root<T: for<'a> Deserialize<'a>>(
    asset_root: &Path,
    path: &str,
) -> Result<T, PlaceholderConfigLoadError> {
    let resolved_path = asset_root.join(path);
    let content = std::fs::read_to_string(&resolved_path).map_err(|error| {
        PlaceholderConfigLoadError::ReadFailed {
            path: path.to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        }
    })?;
    ron::from_str(&content).map_err(|error| PlaceholderConfigLoadError::ParseFailed {
        path: path.to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

fn placeholder_asset_root() -> PathBuf {
    FileAssetReader::get_base_path().join(Path::new(&AssetPlugin::default().file_path))
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    static CWD_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    #[test]
    fn load_from_assets_reads_from_asset_server_root_when_cwd_changes() {
        let _guard = CWD_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
        let original_dir = std::env::current_dir().unwrap();
        let temp_dir = std::env::temp_dir().join(format!(
            "gatherers2-placeholder-config-test-{}-{}",
            std::process::id(),
            unique_test_suffix()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();

        std::env::set_current_dir(&temp_dir).unwrap();

        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let configs = PlaceholderConfigs::load_from_assets(&construction_catalog)
            .expect("placeholder configs should load through the asset root");

        std::env::set_current_dir(original_dir).unwrap();
        std::fs::remove_dir_all(temp_dir).unwrap();

        assert!(
            configs
                .structure_families
                .contains_key(&BuildingPlaceholderFamilyId::from("hut"))
        );
        assert!(!configs.citizen.dead.is_empty());
        assert!(
            configs
                .material_configs()
                .contains_key(&PlaceholderMaterialId::from("building"))
        );
        assert!(
            configs
                .detail_texture_configs()
                .contains_key(&PlaceholderDetailTextureId::from("wood"))
        );
        assert!(configs.has_resource_node_placeholder_profile("apple_tree"));
        assert!(configs.resource_node_placeholder_profile_uses_loose_pile_visual("loose_pile"));
        assert!(configs.has_wildlife_presentation_profile("wildlife:deer"));
        assert!(configs.has_wildlife_presentation_profile("wildlife:wild_pig"));
        assert!(configs.has_wildlife_presentation_profile("wildlife:wolf"));
        assert!(configs.has_terrain_feature_placeholder_visual("stone_outcrop"));
        assert!(configs.has_terrain_feature_placeholder_visual("ridge"));
    }

    #[test]
    fn load_from_asset_root_reports_parse_failures_without_panicking() {
        let temp_root = std::env::temp_dir().join(format!(
            "gatherers2-placeholder-parse-failure-{}-{}",
            std::process::id(),
            unique_test_suffix()
        ));
        let structure_root = temp_root.join(STRUCTURE_PLACEHOLDER_DIR);
        let citizen_root = temp_root.join("placeholders/citizens");
        std::fs::create_dir_all(&structure_root).unwrap();
        std::fs::create_dir_all(&citizen_root).unwrap();

        for entry in
            std::fs::read_dir(placeholder_asset_root().join(STRUCTURE_PLACEHOLDER_DIR)).unwrap()
        {
            let entry = entry.unwrap();
            let target = structure_root.join(entry.file_name());
            std::fs::copy(entry.path(), target).unwrap();
        }
        std::fs::write(temp_root.join(CITIZEN_CONFIG_PATH), "not valid ron").unwrap();

        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let error = load_from_asset_root(&temp_root, &construction_catalog)
            .expect_err("invalid authored citizen config should surface a load error");

        std::fs::remove_dir_all(temp_root).unwrap();

        assert!(matches!(
            error,
            PlaceholderConfigLoadError::ParseFailed { ref path, .. } if path.as_ref() == CITIZEN_CONFIG_PATH
        ));
    }

    #[test]
    fn citizen_visual_config_validation_rejects_unknown_default_pose() {
        let mut citizen = minimal_citizen_visual_config();
        citizen.default_pose = CitizenPoseId::from("missing");

        assert_eq!(
            validate_citizen_visual_config(&citizen),
            Err(PlaceholderConfigLoadError::MissingCitizenDefaultPose {
                pose_id: "missing".into(),
            })
        );
    }

    #[test]
    fn load_from_assets_rejects_missing_structure_family_manifests_referenced_by_construction_catalog()
     {
        let construction_catalog =
            crate::gameplay::construction::authored_test_construction_catalog([
                crate::gameplay::construction::AuthoredConstructionDefinitionBuilder::new(
                    "missing_placeholder_family_building",
                    "Missing Placeholder Family Building",
                )
                .with_placeholder_family("missing_placeholder_family")
                .build(),
            ]);

        let error = PlaceholderConfigs::load_from_assets(&construction_catalog)
            .expect_err("missing referenced family manifests should be rejected during bootstrap");

        assert_eq!(
            error,
            PlaceholderConfigLoadError::MissingStructureFamilyManifest {
                family_id: "missing_placeholder_family".into(),
                building_ids: vec!["missing_placeholder_family_building".into()].into_boxed_slice(),
            }
        );
    }

    #[test]
    fn structure_placeholder_family_manifest_requires_site_variant() {
        let error = ron::from_str::<StructurePlaceholderFamilyManifest>("(building: (pieces: []))")
            .unwrap_err();

        assert!(
            error.to_string().contains("site"),
            "expected missing site field error, got {error}"
        );
    }

    #[test]
    fn placeholder_material_palette_validation_rejects_missing_piece_materials() {
        let structure_families = HashMap::from([(
            BuildingPlaceholderFamilyId::from("hut"),
            StructurePlaceholderFamilyManifest {
                building: StructureVisualConfig {
                    pieces: vec![PieceConfig {
                        label: "Roof".to_string(),
                        mesh: PieceMesh::Cuboid,
                        material: PlaceholderMaterialId::from("missing_roof"),
                        pose: identity_pose(),
                    }],
                },
                site: StructureVisualConfig { pieces: Vec::new() },
            },
        )]);
        let citizen = minimal_citizen_visual_config();
        let detail_textures = minimal_detail_texture_catalog();
        let material_palette = minimal_material_palette();
        let wildlife_placeholders = minimal_wildlife_placeholder_catalog();
        let resource_node_placeholders = minimal_resource_node_placeholder_catalog();
        let terrain_feature_placeholders = minimal_terrain_feature_placeholder_catalog();

        let error = validate_placeholder_material_palette(
            &structure_families,
            &citizen,
            &wildlife_placeholders,
            &resource_node_placeholders,
            &terrain_feature_placeholders,
            &detail_textures,
            &material_palette,
        )
        .expect_err("missing piece material ids should be rejected");

        assert_eq!(
            error,
            PlaceholderConfigLoadError::MissingPlaceholderMaterialDefinition {
                material_id: "missing_roof".into(),
                references: vec!["structure:hut:building:Roof".into()].into_boxed_slice(),
            }
        );
    }

    #[test]
    fn placeholder_material_palette_validation_rejects_unknown_detail_textures() {
        let structure_families = HashMap::new();
        let citizen = minimal_citizen_visual_config();
        let detail_textures = minimal_detail_texture_catalog();
        let wildlife_placeholders = minimal_wildlife_placeholder_catalog();
        let resource_node_placeholders = minimal_resource_node_placeholder_catalog();
        let terrain_feature_placeholders = minimal_terrain_feature_placeholder_catalog();
        let mut material_palette = minimal_material_palette();
        material_palette.materials.insert(
            PlaceholderMaterialId::from("building"),
            PlaceholderMaterialConfig {
                base_color: Vec4::ONE,
                detail_texture: Some(PlaceholderDetailTextureId::from("glow")),
                lighting: PlaceholderMaterialLighting::Lit,
                alpha_mode: PlaceholderMaterialAlphaMode::Opaque,
            },
        );

        let error = validate_placeholder_material_palette(
            &structure_families,
            &citizen,
            &wildlife_placeholders,
            &resource_node_placeholders,
            &terrain_feature_placeholders,
            &detail_textures,
            &material_palette,
        )
        .expect_err("unsupported detail texture ids should be rejected");

        assert_eq!(
            error,
            PlaceholderConfigLoadError::UnsupportedPlaceholderDetailTextureId {
                material_id: "building".into(),
                detail_texture_id: "glow".into(),
            }
        );
    }

    #[test]
    fn authored_detail_textures_preserve_expected_samples() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let configs = PlaceholderConfigs::load_from_assets(&construction_catalog)
            .expect("placeholder configs should load through the asset root");

        let samples = [
            (
                "wood",
                5usize,
                1usize,
                PlaceholderDetailTexturePixel(158, 106, 56),
            ),
            ("roof", 0, 0, PlaceholderDetailTexturePixel(134, 60, 32)),
            ("stone", 3, 2, PlaceholderDetailTexturePixel(176, 186, 198)),
            ("cloth", 0, 0, PlaceholderDetailTexturePixel(196, 182, 150)),
            ("ash", 0, 0, PlaceholderDetailTexturePixel(80, 84, 88)),
            ("trim", 5, 0, PlaceholderDetailTexturePixel(198, 176, 118)),
            (
                "hardware",
                4,
                1,
                PlaceholderDetailTexturePixel(146, 126, 94),
            ),
        ];

        for (id, x, y, expected) in samples {
            assert_eq!(
                configs.detail_texture_configs()[&PlaceholderDetailTextureId::from(id)].pixels[y]
                    [x],
                expected,
                "expected stable authored sample for detail texture `{id}` at ({x}, {y})"
            );
        }
    }

    #[test]
    fn resource_node_placeholder_catalog_validation_rejects_unknown_piece_builders() {
        let mut catalog = minimal_resource_node_placeholder_catalog();
        catalog.profiles.insert(
            ResourceNodePlaceholderProfileId::from("mystery"),
            ResourceNodePlaceholderProfileConfig {
                root_label: "Mystery".into(),
                root_mesh: PieceMesh::Sphere,
                material: PlaceholderMaterialId::from("forest"),
                scale_band: minimal_resource_node_scale_band(),
                ground_contact: minimal_resource_node_ground_contact_tuning(),
                piece_builder: ResourceNodePieceBuilderId::from("mystery"),
            },
        );

        assert_eq!(
            validate_resource_node_placeholder_catalog(&catalog),
            Err(
                PlaceholderConfigLoadError::UnknownResourceNodePieceBuilder {
                    profile_id: "mystery".into(),
                    piece_builder_id: "mystery".into(),
                }
            )
        );
    }

    #[test]
    fn wildlife_placeholder_catalog_validation_rejects_unknown_piece_builders() {
        let resource_catalog =
            crate::gameplay::economy::ResourceCatalog::load_from_assets().unwrap();
        let node_catalog =
            crate::gameplay::economy::NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let wildlife_registry = crate::gameplay::world::WildlifeSpeciesRegistry::from_asset(
            ron::from_str(
                "(species:[(id:\"elk\",label:\"Elk\",visual_family:\"wildlife:elk\",ecology:(prey_role:NotPrey,predator_diet:None),hunt:None)])",
            )
            .unwrap(),
            &node_catalog,
        )
        .unwrap();
        let mut catalog = minimal_wildlife_placeholder_catalog();
        catalog.profiles.insert(
            "wildlife:elk".into(),
            WildlifePresentationProfileConfig {
                piece_builder: WildlifePieceBuilderId::from("elk"),
                ..minimal_wildlife_presentation_profile()
            },
        );

        assert_eq!(
            validate_wildlife_placeholder_catalog(&catalog, &wildlife_registry),
            Err(PlaceholderConfigLoadError::UnknownWildlifePieceBuilder {
                visual_family: "wildlife:elk".into(),
                piece_builder_id: "elk".into(),
            })
        );
    }

    #[test]
    fn wildlife_placeholder_catalog_validation_rejects_missing_profiles_for_authored_species() {
        let resource_catalog =
            crate::gameplay::economy::ResourceCatalog::load_from_assets().unwrap();
        let node_catalog =
            crate::gameplay::economy::NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let wildlife_registry = crate::gameplay::world::WildlifeSpeciesRegistry::from_asset(
            ron::from_str(
                "(species:[(id:\"elk\",label:\"Elk\",visual_family:\"wildlife:elk\",ecology:(prey_role:NotPrey,predator_diet:None),hunt:None)])",
            )
            .unwrap(),
            &node_catalog,
        )
        .unwrap();

        assert_eq!(
            validate_wildlife_placeholder_catalog(
                &minimal_wildlife_placeholder_catalog(),
                &wildlife_registry,
            ),
            Err(
                PlaceholderConfigLoadError::MissingWildlifePresentationProfile {
                    visual_family: "wildlife:elk".into(),
                    species_ids: vec!["elk".into()].into_boxed_slice(),
                }
            )
        );
    }

    #[test]
    fn resource_node_placeholder_catalog_validation_rejects_missing_selector_targets() {
        let mut catalog = minimal_resource_node_placeholder_catalog();
        catalog.selectors.insert(
            ResourceNodePlaceholderProfileId::from("loose_pile"),
            ResourceNodePlaceholderSelectorConfig::LoosePileVisual {
                variants: BTreeMap::from([(
                    LoosePileVisualKind::from_authored_key("stone"),
                    ResourceNodePlaceholderProfileId::from("missing_profile"),
                )]),
            },
        );

        assert_eq!(
            validate_resource_node_placeholder_catalog(&catalog),
            Err(
                PlaceholderConfigLoadError::MissingResourceNodePlaceholderProfile {
                    selector_id: "loose_pile".into(),
                    loose_pile_visual: "stone".into(),
                    profile_id: "missing_profile".into(),
                }
            )
        );
    }

    #[test]
    fn terrain_feature_placeholder_catalog_validation_rejects_missing_visual_targets() {
        let mut catalog = minimal_terrain_feature_placeholder_catalog();
        catalog.visuals.insert(
            "ridge".into(),
            TerrainFeaturePlaceholderProfileId::from("missing_profile"),
        );

        assert_eq!(
            validate_terrain_feature_placeholder_catalog(&catalog),
            Err(
                PlaceholderConfigLoadError::MissingTerrainFeaturePlaceholderProfile {
                    visual_key: "ridge".into(),
                    profile_id: "missing_profile".into(),
                }
            )
        );
    }

    #[test]
    fn terrain_feature_placeholder_catalog_validation_rejects_zero_cell_dimensions() {
        let mut catalog = minimal_terrain_feature_placeholder_catalog();
        catalog.profiles.insert(
            TerrainFeaturePlaceholderProfileId::from("flat"),
            TerrainFeaturePlaceholderProfileConfig {
                mesh: PieceMesh::Cuboid,
                material: PlaceholderMaterialId::from("stone"),
                cell_width: 0,
                cell_height: 3,
                primary_label: "Primary".into(),
                secondary_label: "Secondary".into(),
                variants: vec![TerrainFeaturePlaceholderVariantConfig {
                    height: 0.1,
                    scale: Vec3::ONE,
                }],
            },
        );

        assert_eq!(
            validate_terrain_feature_placeholder_catalog(&catalog),
            Err(
                PlaceholderConfigLoadError::InvalidTerrainFeaturePlaceholderCellDimensions {
                    profile_id: "flat".into(),
                    cell_width: 0,
                    cell_height: 3,
                }
            )
        );
    }

    #[test]
    fn authored_detail_textures_keep_colored_visual_breakup() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let configs = PlaceholderConfigs::load_from_assets(&construction_catalog)
            .expect("placeholder configs should load through the asset root");

        for (id, texture) in configs.detail_texture_configs() {
            assert!(
                texture
                    .pixels
                    .iter()
                    .flat_map(|row| row.iter())
                    .any(|pixel| pixel.has_color_channels()),
                "detail texture `{id}` should keep colored channel breakup"
            );
        }
    }

    fn identity_pose() -> ChildPiecePoseConfig {
        ChildPiecePoseConfig {
            offset: Vec3::ZERO,
            scale: Vec3::ONE,
            pivot: Vec3::ZERO,
            rotation: None,
            quat: None,
        }
    }

    fn minimal_citizen_visual_config() -> CitizenVisualConfig {
        let mut poses = BTreeMap::new();
        poses.insert(
            CitizenPoseId::from("idle"),
            CitizenPoseProfileConfig {
                blend: CitizenPoseBlendConfig {
                    carry_weight: 0.0,
                    work_weight: 0.0,
                    activation_threshold: 0.0,
                    blend_order: 0,
                    selection_priority: 0,
                },
                rig: minimal_citizen_rig_config(),
            },
        );
        poses.insert(
            CitizenPoseId::from("carrying"),
            CitizenPoseProfileConfig {
                blend: CitizenPoseBlendConfig {
                    carry_weight: 1.0,
                    work_weight: 0.0,
                    activation_threshold: 0.25,
                    blend_order: 1,
                    selection_priority: 2,
                },
                rig: minimal_citizen_rig_config(),
            },
        );
        poses.insert(
            CitizenPoseId::from("working"),
            CitizenPoseProfileConfig {
                blend: CitizenPoseBlendConfig {
                    carry_weight: 0.0,
                    work_weight: 1.0,
                    activation_threshold: 0.25,
                    blend_order: 2,
                    selection_priority: 1,
                },
                rig: minimal_citizen_rig_config(),
            },
        );
        CitizenVisualConfig {
            default_pose: CitizenPoseId::from("idle"),
            poses,
            dead: Vec::new(),
        }
    }

    fn minimal_citizen_rig_config() -> CitizenRigConfig {
        CitizenRigConfig {
            ground_contact_offset: Vec3::ZERO,
            ground_contact_scale: Vec3::ONE,
            head: identity_pose(),
            shoulders: identity_pose(),
            left_arm: identity_pose(),
            right_arm: identity_pose(),
            waist_band: identity_pose(),
            left_leg: identity_pose(),
            right_leg: identity_pose(),
            satchel: None,
            satchel_strap: None,
            carry_bundle: None,
            carry_strap: None,
            work_apron: None,
            tool_blank: None,
        }
    }

    fn minimal_material_palette() -> PlaceholderMaterialPaletteConfig {
        let mut materials = BTreeMap::new();
        for id in required_runtime_placeholder_material_ids() {
            materials.insert(
                PlaceholderMaterialId::from(*id),
                PlaceholderMaterialConfig {
                    base_color: Vec4::ONE,
                    detail_texture: None,
                    lighting: PlaceholderMaterialLighting::Lit,
                    alpha_mode: PlaceholderMaterialAlphaMode::Opaque,
                },
            );
        }

        PlaceholderMaterialPaletteConfig { materials }
    }

    fn minimal_resource_node_placeholder_catalog() -> ResourceNodePlaceholderCatalogConfig {
        ResourceNodePlaceholderCatalogConfig {
            profiles: BTreeMap::from([(
                ResourceNodePlaceholderProfileId::from("apple_tree"),
                ResourceNodePlaceholderProfileConfig {
                    root_label: "Tree".into(),
                    root_mesh: PieceMesh::Cylinder,
                    material: PlaceholderMaterialId::from("forest"),
                    scale_band: minimal_resource_node_scale_band(),
                    ground_contact: minimal_resource_node_ground_contact_tuning(),
                    piece_builder: ResourceNodePieceBuilderId::from("apple_tree"),
                },
            )]),
            selectors: BTreeMap::new(),
        }
    }

    fn minimal_wildlife_placeholder_catalog() -> WildlifePlaceholderCatalogConfig {
        WildlifePlaceholderCatalogConfig {
            profiles: BTreeMap::from([(
                "wildlife:deer".into(),
                minimal_wildlife_presentation_profile(),
            )]),
        }
    }

    fn minimal_wildlife_presentation_profile() -> WildlifePresentationProfileConfig {
        WildlifePresentationProfileConfig {
            alive_root_material: PlaceholderMaterialId::from("material_node"),
            detail_material: PlaceholderMaterialId::from("citizen"),
            accent_material: PlaceholderMaterialId::from("hardware"),
            dead_root_material: PlaceholderMaterialId::from("dead_citizen"),
            dead_detail_material: PlaceholderMaterialId::from("citizen"),
            dead_accent_material: PlaceholderMaterialId::from("ash"),
            alive_root_scale: Vec3::ONE,
            dead_root_scale: Vec3::ONE,
            bob_amplitude: 0.0,
            alive_ground_contact_scale: Vec3::ONE,
            dead_ground_contact_scale: Vec3::ONE,
            pick_volume_elevation: 0.1,
            pick_volume_padding: Vec3::ONE,
            selection_scale: Vec3::ONE,
            piece_builder: WildlifePieceBuilderId::from("deer"),
        }
    }

    fn minimal_terrain_feature_placeholder_catalog() -> TerrainFeaturePlaceholderCatalogConfig {
        TerrainFeaturePlaceholderCatalogConfig {
            profiles: BTreeMap::from([(
                TerrainFeaturePlaceholderProfileId::from("stone_outcrop"),
                TerrainFeaturePlaceholderProfileConfig {
                    mesh: PieceMesh::Cuboid,
                    material: PlaceholderMaterialId::from("stone"),
                    cell_width: 4,
                    cell_height: 3,
                    primary_label: "StoneClusterPrimary".into(),
                    secondary_label: "StoneClusterSecondary".into(),
                    variants: vec![TerrainFeaturePlaceholderVariantConfig {
                        height: 0.12,
                        scale: Vec3::ONE,
                    }],
                },
            )]),
            visuals: BTreeMap::from([(
                "stone_outcrop".into(),
                TerrainFeaturePlaceholderProfileId::from("stone_outcrop"),
            )]),
        }
    }

    fn minimal_resource_node_scale_band() -> ResourceNodeScaleBandConfig {
        ResourceNodeScaleBandConfig {
            width: ResourceNodeAxisScaleBandConfig {
                slope: 0.0,
                base: 1.0,
                min: 1.0,
                max: 1.0,
            },
            height: ResourceNodeAxisScaleBandConfig {
                slope: 0.0,
                base: 1.0,
                min: 1.0,
                max: 1.0,
            },
            depth_ratio: 1.0,
        }
    }

    fn minimal_resource_node_ground_contact_tuning() -> ResourceNodeGroundContactTuningConfig {
        ResourceNodeGroundContactTuningConfig {
            x_multiplier: 1.0,
            z_multiplier: 1.0,
        }
    }

    fn minimal_detail_texture_catalog() -> PlaceholderDetailTextureCatalogConfig {
        let mut textures = BTreeMap::new();
        textures.insert(
            PlaceholderDetailTextureId::from("wood"),
            solid_detail_texture(PlaceholderDetailTexturePixel(156, 101, 60)),
        );
        textures.insert(
            PlaceholderDetailTextureId::from("roof"),
            solid_detail_texture(PlaceholderDetailTexturePixel(196, 98, 54)),
        );
        textures.insert(
            PlaceholderDetailTextureId::from("stone"),
            solid_detail_texture(PlaceholderDetailTexturePixel(146, 158, 174)),
        );
        textures.insert(
            PlaceholderDetailTextureId::from("cloth"),
            solid_detail_texture(PlaceholderDetailTexturePixel(214, 198, 162)),
        );
        textures.insert(
            PlaceholderDetailTextureId::from("ash"),
            solid_detail_texture(PlaceholderDetailTexturePixel(122, 126, 132)),
        );
        textures.insert(
            PlaceholderDetailTextureId::from("trim"),
            solid_detail_texture(PlaceholderDetailTexturePixel(236, 210, 146)),
        );
        textures.insert(
            PlaceholderDetailTextureId::from("hardware"),
            solid_detail_texture(PlaceholderDetailTexturePixel(150, 130, 98)),
        );
        PlaceholderDetailTextureCatalogConfig { textures }
    }

    fn solid_detail_texture(
        pixel: PlaceholderDetailTexturePixel,
    ) -> PlaceholderDetailTextureConfig {
        PlaceholderDetailTextureConfig {
            pixels: vec![vec![pixel; 8]; 8],
        }
    }

    fn unique_test_suffix() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }
}
