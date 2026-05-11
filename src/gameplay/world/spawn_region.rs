use bevy::asset::{AssetPlugin, io::file::FileAssetReader};

use serde::{Deserialize, Deserializer};

use super::terrain::TerrainKind;
use crate::gameplay::economy::CatalogLoadError;
use crate::prelude::*;

pub const SPAWN_REGION_CATALOG_ASSET_PATH: &str = "data/world/spawn_regions.ron";

pub const fn stable_spawn_region_key_hash(key: &str) -> u64 {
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

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Reflect)]
#[repr(transparent)]
pub struct SpawnRegionKind(u64);

impl SpawnRegionKind {
    pub const fn from_authored_key(key: &str) -> Self {
        Self::from_raw(stable_spawn_region_key_hash(key))
    }

    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl fmt::Debug for SpawnRegionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("SpawnRegionKind({})", self.raw()))
    }
}

impl<'de> Deserialize<'de> for SpawnRegionKind {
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
pub enum SpawnRegionSlotPolicy {
    Required,
    Forbidden,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnRegionDescriptor {
    label: Box<str>,
    slot_policy: SpawnRegionSlotPolicy,
    density: u16,
    allowed_terrain: Box<[TerrainKind]>,
    adjacency_rules: Box<[SpawnRegionAdjacencyRule]>,
    spawn_tags: Box<[Box<str>]>,
}

impl SpawnRegionDescriptor {
    pub fn label(&self) -> &str {
        &self.label
    }

    pub const fn slot_policy(&self) -> SpawnRegionSlotPolicy {
        self.slot_policy
    }

    pub const fn density(&self) -> u16 {
        self.density
    }

    pub fn allowed_terrain(&self) -> &[TerrainKind] {
        &self.allowed_terrain
    }

    pub fn adjacency_rules(&self) -> &[SpawnRegionAdjacencyRule] {
        &self.adjacency_rules
    }

    pub fn has_spawn_tag(&self, tag: &str) -> bool {
        self.spawn_tags
            .iter()
            .any(|existing| existing.as_ref() == tag)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SpawnRegionAdjacencyRule {
    terrain: TerrainKind,
    #[serde(default)]
    max_distance: u16,
}

impl SpawnRegionAdjacencyRule {
    pub const fn terrain(&self) -> TerrainKind {
        self.terrain
    }

    pub const fn max_distance(&self) -> u16 {
        self.max_distance
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BuiltinSpawnRegionKinds {
    settlement_start: SpawnRegionKind,
    wildlife_habitat: SpawnRegionKind,
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct SpawnRegionRegistry {
    ids: Box<[SpawnRegionKind]>,
    keys: Box<[Box<str>]>,
    definitions: Box<[SpawnRegionDescriptor]>,
    by_key: HashMap<Box<str>, SpawnRegionKind>,
    index_by_id: HashMap<SpawnRegionKind, usize>,
    builtins: BuiltinSpawnRegionKinds,
}

impl SpawnRegionRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load spawn region registry: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static CatalogLoadError> {
        static REGISTRY: OnceLock<Result<SpawnRegionRegistry, CatalogLoadError>> = OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, CatalogLoadError> {
        Self::from_asset(load_spawn_region_catalog_asset()?)
    }

    pub fn from_asset(asset: SpawnRegionCatalogAsset) -> Result<Self, CatalogLoadError> {
        let mut ids = Vec::with_capacity(asset.spawn_regions.len());
        let mut keys = Vec::with_capacity(asset.spawn_regions.len());
        let mut definitions = Vec::with_capacity(asset.spawn_regions.len());
        let mut by_key = HashMap::with_capacity(asset.spawn_regions.len());
        let mut index_by_id = HashMap::with_capacity(asset.spawn_regions.len());

        for authored in asset.spawn_regions {
            if by_key.contains_key(authored.id.as_str()) {
                return Err(CatalogLoadError::DuplicateId {
                    id: authored.id.into_boxed_str(),
                });
            }

            let kind = SpawnRegionKind::from_authored_key(&authored.id);
            if let Some(existing_index) = index_by_id.get(&kind).copied() {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: authored.id.into_boxed_str(),
                    reason: format!(
                        "spawn region id collides with authored id `{}`",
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
            ids.push(kind);
            keys.push(key.clone());
            definitions.push(definition);
            by_key.insert(key, kind);
            index_by_id.insert(kind, index);
        }

        let builtins = BuiltinSpawnRegionKinds {
            settlement_start: resolve_builtin_spawn_region(&by_key, "settlement_start")?,
            wildlife_habitat: resolve_builtin_spawn_region(&by_key, "wildlife_habitat")?,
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

    pub fn iter(&self) -> impl Iterator<Item = SpawnRegionKind> + '_ {
        self.ids.iter().copied()
    }

    pub fn resolve(&self, key: &str) -> Result<SpawnRegionKind, String> {
        self.by_key
            .get(key)
            .copied()
            .ok_or_else(|| format!("Unknown spawn region id: {key}"))
    }

    pub fn try_definition(&self, kind: SpawnRegionKind) -> Option<&SpawnRegionDescriptor> {
        self.index_by_id
            .get(&kind)
            .copied()
            .map(|index| &self.definitions[index])
    }

    pub fn definition(&self, kind: SpawnRegionKind) -> &SpawnRegionDescriptor {
        self.try_definition(kind).unwrap_or_else(|| {
            panic!(
                "unknown spawn region id {:?} (key: {:?}); resolve ids through the active spawn region registry",
                kind,
                self.try_key(kind)
            )
        })
    }

    fn try_key(&self, kind: SpawnRegionKind) -> Option<&str> {
        self.index_by_id
            .get(&kind)
            .copied()
            .map(|index| self.keys[index].as_ref())
    }

    pub const fn settlement_start(&self) -> SpawnRegionKind {
        self.builtins.settlement_start
    }

    pub const fn wildlife_habitat(&self) -> SpawnRegionKind {
        self.builtins.wildlife_habitat
    }
}

impl Default for SpawnRegionRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Debug, Deserialize)]
pub struct SpawnRegionCatalogAsset {
    pub spawn_regions: Vec<SpawnRegionDescriptorAsset>,
}

#[derive(Debug, Deserialize)]
pub struct SpawnRegionDescriptorAsset {
    pub id: String,
    pub label: String,
    pub slot_policy: SpawnRegionSlotPolicy,
    pub density: u16,
    #[serde(default)]
    pub allowed_terrain: Vec<TerrainKind>,
    #[serde(default)]
    pub adjacency_rules: Vec<SpawnRegionAdjacencyRule>,
    #[serde(default)]
    pub spawn_tags: Vec<String>,
}

impl SpawnRegionDescriptorAsset {
    pub fn into_definition(self) -> Result<SpawnRegionDescriptor, String> {
        if self.label.trim().is_empty() {
            return Err("label must not be empty".to_string());
        }
        if self.density == 0 {
            return Err("density must be greater than zero".to_string());
        }
        if self.spawn_tags.is_empty() {
            return Err("spawn_tags must declare at least one tag".to_string());
        }

        let mut spawn_tags = Vec::with_capacity(self.spawn_tags.len());
        for tag in self.spawn_tags {
            let trimmed = tag.trim();
            if trimmed.is_empty() {
                return Err("spawn_tags must not contain blank values".to_string());
            }
            if spawn_tags
                .iter()
                .map(Box::<str>::as_ref)
                .any(|existing| existing == trimmed)
            {
                return Err(format!("spawn tag `{trimmed}` is duplicated"));
            }
            spawn_tags.push(trimmed.to_string().into_boxed_str());
        }

        Ok(SpawnRegionDescriptor {
            label: self.label.into_boxed_str(),
            slot_policy: self.slot_policy,
            density: self.density,
            allowed_terrain: self.allowed_terrain.into_boxed_slice(),
            adjacency_rules: self.adjacency_rules.into_boxed_slice(),
            spawn_tags: spawn_tags.into_boxed_slice(),
        })
    }
}

fn resolve_builtin_spawn_region(
    by_key: &HashMap<Box<str>, SpawnRegionKind>,
    key: &str,
) -> Result<SpawnRegionKind, CatalogLoadError> {
    by_key
        .get(key)
        .copied()
        .ok_or_else(|| CatalogLoadError::InvalidDefinition {
            id: "spawn_region_registry".into(),
            reason: format!("missing built-in spawn region `{key}`").into_boxed_str(),
        })
}

fn load_spawn_region_catalog_asset() -> Result<SpawnRegionCatalogAsset, CatalogLoadError> {
    let path = asset_path(SPAWN_REGION_CATALOG_ASSET_PATH);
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

    #[test]
    fn spawn_region_registry_loads_vanilla_kinds_from_assets() {
        let registry = SpawnRegionRegistry::load_from_assets().unwrap();

        let settlement_start = registry.settlement_start();
        let wildlife_habitat = registry.wildlife_habitat();
        assert_eq!(
            registry.resolve("settlement_start").unwrap(),
            settlement_start
        );
        assert_eq!(
            registry.resolve("wildlife_habitat").unwrap(),
            wildlife_habitat
        );
        assert_eq!(
            registry.definition(settlement_start).slot_policy(),
            SpawnRegionSlotPolicy::Required
        );
        assert_eq!(
            registry.definition(wildlife_habitat).slot_policy(),
            SpawnRegionSlotPolicy::Forbidden
        );
    }

    #[test]
    fn spawn_region_registry_fixture_kind_loads_end_to_end() {
        // Proves that a new kind can be added via data without code changes.
        let asset = ron::from_str::<SpawnRegionCatalogAsset>(
            r#"
            SpawnRegionCatalogAsset(
                spawn_regions: [
                    SpawnRegionDescriptorAsset(
                        id: "settlement_start",
                        label: "Settlement Start",
                        slot_policy: required,
                        density: 1,
                        allowed_terrain: [],
                        adjacency_rules: [],
                        spawn_tags: ["settlement", "starter"],
                    ),
                    SpawnRegionDescriptorAsset(
                        id: "wildlife_habitat",
                        label: "Wildlife Habitat",
                        slot_policy: forbidden,
                        density: 6,
                        allowed_terrain: [],
                        adjacency_rules: [(
                            terrain: "water",
                            max_distance: 1,
                        )],
                        spawn_tags: ["wildlife", "habitat"],
                    ),
                    SpawnRegionDescriptorAsset(
                        id: "fixture_riverside_gather",
                        label: "Riverside Gather Zone",
                        slot_policy: forbidden,
                        density: 3,
                        allowed_terrain: ["dense_forest"],
                        adjacency_rules: [(
                            terrain: "water",
                            max_distance: 2,
                        )],
                        spawn_tags: ["wildlife", "gather", "fixture"],
                    ),
                ],
            )
            "#,
        )
        .expect("inline fixture RON should parse");
        let registry = SpawnRegionRegistry::from_asset(asset).expect("registry should load");

        let fixture = registry.resolve("fixture_riverside_gather").unwrap();
        let fixture_descriptor = registry.definition(fixture);
        assert_eq!(
            fixture_descriptor.slot_policy(),
            SpawnRegionSlotPolicy::Forbidden
        );
        assert_eq!(fixture_descriptor.label(), "Riverside Gather Zone");
        assert_eq!(fixture_descriptor.density(), 3);
        assert_eq!(
            fixture_descriptor.allowed_terrain(),
            &[TerrainKind::from_authored_key("dense_forest")]
        );
        assert_eq!(fixture_descriptor.adjacency_rules().len(), 1);
        assert_eq!(
            fixture_descriptor.adjacency_rules()[0].terrain(),
            TerrainKind::from_authored_key("water")
        );
        assert_eq!(fixture_descriptor.adjacency_rules()[0].max_distance(), 2);
        assert!(fixture_descriptor.has_spawn_tag("fixture"));
    }
}
