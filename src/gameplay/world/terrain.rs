use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::{Deserialize, Deserializer};

use crate::gameplay::economy::CatalogLoadError;
use crate::prelude::*;

pub const TERRAIN_CATALOG_ASSET_PATH: &str = "data/world/terrain.ron";

const fn stable_terrain_key_hash(key: &str) -> u64 {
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
pub struct TerrainKind(u64);

impl TerrainKind {
    pub const fn from_authored_key(key: &str) -> Self {
        Self::from_raw(stable_terrain_key_hash(key))
    }

    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl fmt::Debug for TerrainKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("TerrainKind({})", self.raw()))
    }
}

impl<'de> Deserialize<'de> for TerrainKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let key = String::deserialize(deserializer)?;
        Ok(Self::from_authored_key(&key))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainNavigationClass {
    Walkable,
    Blocker,
    Water,
}

impl TerrainNavigationClass {
    pub const fn blocks_navigation(self) -> bool {
        !matches!(self, Self::Walkable)
    }

    pub const fn is_water(self) -> bool {
        matches!(self, Self::Water)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainSurfaceMetadata {
    paints_feature: bool,
    top_color_srgb: [f32; 3],
    lowland_color_srgb: [f32; 3],
}

impl TerrainSurfaceMetadata {
    pub const fn new(
        paints_feature: bool,
        top_color_srgb: [f32; 3],
        lowland_color_srgb: [f32; 3],
    ) -> Self {
        Self {
            paints_feature,
            top_color_srgb,
            lowland_color_srgb,
        }
    }

    pub const fn paints_feature(self) -> bool {
        self.paints_feature
    }

    pub const fn top_color_srgb(self) -> [f32; 3] {
        self.top_color_srgb
    }

    pub const fn lowland_color_srgb(self) -> [f32; 3] {
        self.lowland_color_srgb
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TerrainDescriptor {
    label: Box<str>,
    placement_label: Box<str>,
    visual_key: Box<str>,
    walk_cost_multiplier: f32,
    navigation_classification: TerrainNavigationClass,
    surface: TerrainSurfaceMetadata,
}

impl TerrainDescriptor {
    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn placement_label(&self) -> &str {
        &self.placement_label
    }

    pub fn visual_key(&self) -> &str {
        &self.visual_key
    }

    pub const fn walk_cost_multiplier(&self) -> f32 {
        self.walk_cost_multiplier
    }

    pub const fn navigation_classification(&self) -> TerrainNavigationClass {
        self.navigation_classification
    }

    pub const fn surface(&self) -> TerrainSurfaceMetadata {
        self.surface
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BuiltinTerrainKinds {
    boundary: TerrainKind,
    water: TerrainKind,
    marsh: TerrainKind,
    pond: TerrainKind,
    lake: TerrainKind,
    ridge: TerrainKind,
    shelf: TerrainKind,
    pass: TerrainKind,
    boundary_bluff: TerrainKind,
    dense_forest: TerrainKind,
    stone_outcrop: TerrainKind,
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct TerrainRegistry {
    ids: Box<[TerrainKind]>,
    keys: Box<[Box<str>]>,
    definitions: Box<[TerrainDescriptor]>,
    by_key: HashMap<Box<str>, TerrainKind>,
    index_by_id: HashMap<TerrainKind, usize>,
    builtins: BuiltinTerrainKinds,
}

impl TerrainRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load terrain registry: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static CatalogLoadError> {
        static REGISTRY: OnceLock<Result<TerrainRegistry, CatalogLoadError>> = OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, CatalogLoadError> {
        Self::from_asset(load_terrain_catalog_asset()?)
    }

    pub fn from_asset(asset: TerrainCatalogAsset) -> Result<Self, CatalogLoadError> {
        let mut ids = Vec::with_capacity(asset.terrains.len());
        let mut keys = Vec::with_capacity(asset.terrains.len());
        let mut definitions = Vec::with_capacity(asset.terrains.len());
        let mut by_key = HashMap::with_capacity(asset.terrains.len());
        let mut index_by_id = HashMap::with_capacity(asset.terrains.len());

        for authored in asset.terrains {
            if by_key.contains_key(authored.id.as_str()) {
                return Err(CatalogLoadError::DuplicateId {
                    id: authored.id.into_boxed_str(),
                });
            }

            let terrain = TerrainKind::from_authored_key(&authored.id);
            if let Some(existing_index) = index_by_id.get(&terrain).copied() {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: authored.id.into_boxed_str(),
                    reason: format!(
                        "terrain id collides with authored id `{}`",
                        keys[existing_index]
                    )
                    .into_boxed_str(),
                });
            }

            let key = authored.id.clone().into_boxed_str();
            let definition = authored.into_definition().map_err(|reason| {
                CatalogLoadError::InvalidDefinition {
                    id: key.clone(),
                    reason: reason.into_boxed_str(),
                }
            })?;

            let index = ids.len();
            ids.push(terrain);
            keys.push(key.clone());
            definitions.push(definition);
            by_key.insert(key, terrain);
            index_by_id.insert(terrain, index);
        }

        let builtins = BuiltinTerrainKinds {
            boundary: resolve_builtin_terrain(&by_key, "boundary")?,
            water: resolve_builtin_terrain(&by_key, "water")?,
            marsh: resolve_builtin_terrain(&by_key, "marsh")?,
            pond: resolve_builtin_terrain(&by_key, "pond")?,
            lake: resolve_builtin_terrain(&by_key, "lake")?,
            ridge: resolve_builtin_terrain(&by_key, "ridge")?,
            shelf: resolve_builtin_terrain(&by_key, "shelf")?,
            pass: resolve_builtin_terrain(&by_key, "pass")?,
            boundary_bluff: resolve_builtin_terrain(&by_key, "boundary_bluff")?,
            dense_forest: resolve_builtin_terrain(&by_key, "dense_forest")?,
            stone_outcrop: resolve_builtin_terrain(&by_key, "stone_outcrop")?,
        };

        Ok(Self {
            ids: ids.into_boxed_slice(),
            keys: keys.into_boxed_slice(),
            definitions: definitions.into_boxed_slice(),
            by_key,
            index_by_id,
            builtins,
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = TerrainKind> + '_ {
        self.ids.iter().copied()
    }

    pub fn resolve(&self, key: &str) -> Result<TerrainKind, String> {
        self.by_key
            .get(key)
            .copied()
            .ok_or_else(|| format!("Unknown terrain id: {key}"))
    }

    pub fn contains(&self, terrain: TerrainKind) -> bool {
        self.try_definition(terrain).is_some()
    }

    pub fn try_definition(&self, terrain: TerrainKind) -> Option<&TerrainDescriptor> {
        self.index_by_id
            .get(&terrain)
            .copied()
            .map(|index| &self.definitions[index])
    }

    pub fn definition(&self, terrain: TerrainKind) -> &TerrainDescriptor {
        self.try_definition(terrain).unwrap_or_else(|| {
            panic!(
                "unknown terrain id {:?}; resolve ids through the active terrain registry",
                terrain
            )
        })
    }

    pub fn try_key(&self, terrain: TerrainKind) -> Option<&str> {
        self.index_by_id
            .get(&terrain)
            .copied()
            .map(|index| self.keys[index].as_ref())
    }

    pub fn key(&self, terrain: TerrainKind) -> &str {
        self.try_key(terrain).unwrap_or_else(|| {
            panic!(
                "unknown terrain id {:?}; resolve ids through the active terrain registry",
                terrain
            )
        })
    }

    pub fn display_key(&self, terrain: TerrainKind) -> String {
        self.try_key(terrain)
            .map(str::to_string)
            .unwrap_or_else(|| format!("unknown terrain {}", terrain.raw()))
    }

    pub fn label(&self, terrain: TerrainKind) -> &str {
        self.definition(terrain).label()
    }

    pub fn placement_label(&self, terrain: TerrainKind) -> &str {
        self.definition(terrain).placement_label()
    }

    pub fn visual_key(&self, terrain: TerrainKind) -> &str {
        self.definition(terrain).visual_key()
    }

    pub fn walk_cost_multiplier(&self, terrain: TerrainKind) -> f32 {
        self.definition(terrain).walk_cost_multiplier()
    }

    pub fn navigation_classification(&self, terrain: TerrainKind) -> TerrainNavigationClass {
        self.definition(terrain).navigation_classification()
    }

    pub fn is_walkable(&self, terrain: TerrainKind) -> bool {
        !self.navigation_classification(terrain).blocks_navigation()
    }

    pub fn is_water(&self, terrain: TerrainKind) -> bool {
        self.navigation_classification(terrain).is_water()
    }

    pub fn paints_feature(&self, terrain: TerrainKind) -> bool {
        self.definition(terrain).surface().paints_feature()
    }

    pub fn surface(&self, terrain: TerrainKind) -> TerrainSurfaceMetadata {
        self.definition(terrain).surface()
    }

    pub const fn boundary(&self) -> TerrainKind {
        self.builtins.boundary
    }

    pub const fn water(&self) -> TerrainKind {
        self.builtins.water
    }

    pub const fn marsh(&self) -> TerrainKind {
        self.builtins.marsh
    }

    pub const fn pond(&self) -> TerrainKind {
        self.builtins.pond
    }

    pub const fn lake(&self) -> TerrainKind {
        self.builtins.lake
    }

    pub const fn ridge(&self) -> TerrainKind {
        self.builtins.ridge
    }

    pub const fn shelf(&self) -> TerrainKind {
        self.builtins.shelf
    }

    pub const fn pass(&self) -> TerrainKind {
        self.builtins.pass
    }

    pub const fn boundary_bluff(&self) -> TerrainKind {
        self.builtins.boundary_bluff
    }

    pub const fn dense_forest(&self) -> TerrainKind {
        self.builtins.dense_forest
    }

    pub const fn stone_outcrop(&self) -> TerrainKind {
        self.builtins.stone_outcrop
    }
}

impl Default for TerrainRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Debug, Deserialize)]
pub struct TerrainCatalogAsset {
    terrains: Vec<TerrainDescriptorAsset>,
}

#[derive(Debug, Deserialize)]
struct TerrainDescriptorAsset {
    id: String,
    label: String,
    placement_label: String,
    visual_key: String,
    walk_cost_multiplier: f32,
    navigation_classification: TerrainNavigationClass,
    surface: TerrainSurfaceMetadataAsset,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct TerrainSurfaceMetadataAsset {
    paints_feature: bool,
    top_color_srgb: (f32, f32, f32),
    lowland_color_srgb: (f32, f32, f32),
}

impl TerrainDescriptorAsset {
    fn into_definition(self) -> Result<TerrainDescriptor, String> {
        if self.label.trim().is_empty() {
            return Err("label must not be empty".to_string());
        }
        if self.placement_label.trim().is_empty() {
            return Err("placement_label must not be empty".to_string());
        }
        if self.visual_key.trim().is_empty() {
            return Err("visual_key must not be empty".to_string());
        }
        if !self.walk_cost_multiplier.is_finite() || self.walk_cost_multiplier <= 0.0 {
            return Err(
                "walk_cost_multiplier must be a finite value greater than zero".to_string(),
            );
        }

        Ok(TerrainDescriptor {
            label: self.label.into_boxed_str(),
            placement_label: self.placement_label.into_boxed_str(),
            visual_key: self.visual_key.into_boxed_str(),
            walk_cost_multiplier: self.walk_cost_multiplier,
            navigation_classification: self.navigation_classification,
            surface: self.surface.into_runtime(),
        })
    }
}

impl TerrainSurfaceMetadataAsset {
    fn into_runtime(self) -> TerrainSurfaceMetadata {
        TerrainSurfaceMetadata::new(
            self.paints_feature,
            [
                self.top_color_srgb.0,
                self.top_color_srgb.1,
                self.top_color_srgb.2,
            ],
            [
                self.lowland_color_srgb.0,
                self.lowland_color_srgb.1,
                self.lowland_color_srgb.2,
            ],
        )
    }
}

fn resolve_builtin_terrain(
    by_key: &HashMap<Box<str>, TerrainKind>,
    key: &str,
) -> Result<TerrainKind, CatalogLoadError> {
    by_key
        .get(key)
        .copied()
        .ok_or_else(|| CatalogLoadError::InvalidDefinition {
            id: "terrain_registry".into(),
            reason: format!("missing built-in terrain `{key}`").into_boxed_str(),
        })
}

fn load_terrain_catalog_asset() -> Result<TerrainCatalogAsset, CatalogLoadError> {
    let path = asset_path(TERRAIN_CATALOG_ASSET_PATH);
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
    use crate::gameplay::world::{GridPosition, GridRect, NavigationGrid};

    #[test]
    fn terrain_registry_loads_vanilla_terrain_from_assets() {
        let registry = TerrainRegistry::load_from_assets().unwrap();

        let water = registry.water();
        let marsh = registry.marsh();
        let pond = registry.pond();
        let lake = registry.lake();
        let ridge = registry.ridge();
        let shelf = registry.shelf();
        let pass = registry.pass();
        let boundary_bluff = registry.boundary_bluff();
        let dense_forest = registry.dense_forest();
        assert_eq!(registry.key(water), "water");
        assert_eq!(registry.label(water), "Water");
        assert_eq!(registry.placement_label(water), "water");
        assert_eq!(registry.visual_key(water), "water");
        assert_eq!(
            registry.navigation_classification(water),
            TerrainNavigationClass::Water
        );
        assert!(registry.paints_feature(water));
        assert!(registry.walk_cost_multiplier(water) > 0.0);
        assert_eq!(registry.key(marsh), "marsh");
        assert_eq!(registry.label(marsh), "Marsh");
        assert_eq!(registry.visual_key(marsh), "marsh");
        assert_eq!(
            registry.navigation_classification(marsh),
            TerrainNavigationClass::Water
        );
        assert!(registry.is_water(marsh));
        assert_eq!(registry.key(pond), "pond");
        assert_eq!(registry.key(lake), "lake");
        assert_eq!(registry.visual_key(pond), "pond");
        assert_eq!(registry.visual_key(lake), "lake");
        assert!(registry.is_water(pond));
        assert!(registry.is_water(lake));
        assert_eq!(registry.key(ridge), "ridge");
        assert_eq!(registry.key(shelf), "shelf");
        assert_eq!(registry.key(pass), "pass");
        assert_eq!(registry.key(boundary_bluff), "boundary_bluff");
        assert_eq!(
            registry.navigation_classification(ridge),
            TerrainNavigationClass::Blocker
        );
        assert_eq!(
            registry.navigation_classification(shelf),
            TerrainNavigationClass::Blocker
        );
        assert_eq!(
            registry.navigation_classification(pass),
            TerrainNavigationClass::Walkable
        );
        assert_eq!(
            registry.navigation_classification(boundary_bluff),
            TerrainNavigationClass::Blocker
        );
        assert_eq!(registry.key(dense_forest), "dense_forest");
        assert_eq!(
            registry.navigation_classification(dense_forest),
            TerrainNavigationClass::Walkable
        );
        assert!(registry.paints_feature(dense_forest));
    }

    #[test]
    fn terrain_registry_water_adjacent_entries_can_drive_navigation_from_authored_data() {
        let asset = ron::from_str::<TerrainCatalogAsset>(
            r#"
                TerrainCatalogAsset(
                    terrains: [
                        TerrainDescriptorAsset(
                            id: "boundary",
                            label: "Boundary",
                            placement_label: "the map boundary",
                            visual_key: "boundary",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: blocker,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: false,
                                top_color_srgb: (0.22, 0.25, 0.23),
                                lowland_color_srgb: (0.17, 0.19, 0.17),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "water",
                            label: "Water",
                            placement_label: "water",
                            visual_key: "water",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: water,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.25, 0.40, 0.52),
                                lowland_color_srgb: (0.16, 0.24, 0.31),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "dense_forest",
                            label: "Dense forest",
                            placement_label: "dense forest",
                            visual_key: "dense_forest",
                            walk_cost_multiplier: 1.4,
                            navigation_classification: blocker,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.20, 0.32, 0.21),
                                lowland_color_srgb: (0.13, 0.20, 0.14),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "stone_outcrop",
                            label: "Stone outcrop",
                            placement_label: "a stone outcrop",
                            visual_key: "stone_outcrop",
                            walk_cost_multiplier: 1.6,
                            navigation_classification: blocker,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.40, 0.42, 0.40),
                                lowland_color_srgb: (0.30, 0.31, 0.32),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "marsh",
                            label: "Marsh",
                            placement_label: "marsh water",
                            visual_key: "marsh",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: water,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.27, 0.35, 0.23),
                                lowland_color_srgb: (0.18, 0.24, 0.16),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "pond",
                            label: "Pond",
                            placement_label: "pond water",
                            visual_key: "pond",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: water,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.24, 0.38, 0.42),
                                lowland_color_srgb: (0.15, 0.25, 0.29),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "lake",
                            label: "Lake",
                            placement_label: "lake water",
                            visual_key: "lake",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: water,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.18, 0.34, 0.48),
                                lowland_color_srgb: (0.11, 0.21, 0.33),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "ridge",
                            label: "Ridge",
                            placement_label: "a rocky ridge",
                            visual_key: "ridge",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: blocker,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.42, 0.41, 0.39),
                                lowland_color_srgb: (0.30, 0.29, 0.28),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "shelf",
                            label: "Shelf",
                            placement_label: "a stone shelf",
                            visual_key: "shelf",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: blocker,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.48, 0.44, 0.38),
                                lowland_color_srgb: (0.34, 0.31, 0.28),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "pass",
                            label: "Pass",
                            placement_label: "a high pass",
                            visual_key: "pass",
                            walk_cost_multiplier: 1.5,
                            navigation_classification: walkable,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.43, 0.36, 0.29),
                                lowland_color_srgb: (0.31, 0.26, 0.22),
                            ),
                        ),
                        TerrainDescriptorAsset(
                            id: "boundary_bluff",
                            label: "Boundary bluff",
                            placement_label: "a boundary bluff",
                            visual_key: "boundary_bluff",
                            walk_cost_multiplier: 1.0,
                            navigation_classification: blocker,
                            surface: TerrainSurfaceMetadataAsset(
                                paints_feature: true,
                                top_color_srgb: (0.36, 0.35, 0.34),
                                lowland_color_srgb: (0.25, 0.25, 0.25),
                            ),
                        ),
                    ],
                )
            "#,
        )
        .unwrap();
        let registry = TerrainRegistry::from_asset(asset).unwrap();
        let marsh = registry.resolve("marsh").unwrap();
        let pond = registry.resolve("pond").unwrap();
        let lake = registry.resolve("lake").unwrap();
        let mut grid = NavigationGrid::new(UVec2::new(5, 3), 1);
        grid.set_terrain_rect(GridRect::new(1, 0, 1, 3), marsh, &registry);
        grid.set_terrain_rect(GridRect::new(2, 0, 1, 3), pond, &registry);
        grid.set_terrain_rect(GridRect::new(3, 0, 1, 3), lake, &registry);

        assert_eq!(
            grid.get(GridPosition::new(1, 1)),
            Some(crate::gameplay::world::TerrainCell::Blocked(
                crate::gameplay::world::NavigationBlocker::Terrain(marsh),
            ))
        );
        assert_eq!(
            grid.get(GridPosition::new(2, 1)),
            Some(crate::gameplay::world::TerrainCell::Blocked(
                crate::gameplay::world::NavigationBlocker::Terrain(pond),
            ))
        );
        assert_eq!(
            grid.get(GridPosition::new(3, 1)),
            Some(crate::gameplay::world::TerrainCell::Blocked(
                crate::gameplay::world::NavigationBlocker::Terrain(lake),
            ))
        );
        assert!(
            grid.find_path(GridPosition::new(0, 1), GridPosition::new(4, 1))
                .is_none()
        );
    }
}
