use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::Deserialize;

use super::assets::ScenarioLoadError;
use super::spec::{SettlementPopulationBand, SettlementStockPosture};
use super::starter_templates::{
    StarterSettlementPlacementProfile, StarterSettlementTemplateRegistry,
};
use crate::prelude::*;

pub const PROCEDURAL_START_POLICY_ASSET_DIR: &str = "data/world/procedural_start_policies";

#[derive(Resource, Clone)]
pub struct ProceduralStartPolicyRegistry {
    policies: BTreeMap<Box<str>, ProceduralStartPolicy>,
    #[cfg_attr(not(test), allow(dead_code))]
    ordered_ids: Box<[Box<str>]>,
}

impl ProceduralStartPolicyRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load procedural start policies: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static ScenarioLoadError> {
        static REGISTRY: OnceLock<Result<ProceduralStartPolicyRegistry, ScenarioLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, ScenarioLoadError> {
        let starter_template_registry =
            StarterSettlementTemplateRegistry::try_shared().map_err(|error| error.clone())?;
        let directory = start_policy_asset_directory();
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

        let mut policies = BTreeMap::new();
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
            let asset: ProceduralStartPolicyAsset =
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

            let policy = asset.into_policy(path_string.as_ref(), starter_template_registry)?;
            let policy_id = policy.id().to_string();
            seen_ids.insert(policy_id.clone(), path_string);
            ordered_ids.push(Box::<str>::from(policy_id.as_str()));
            policies.insert(Box::<str>::from(policy_id.as_str()), policy);
        }

        if policies.is_empty() {
            return Err(ScenarioLoadError::NoProceduralStartPolicyAssetsFound {
                path: directory.display().to_string().into_boxed_str(),
            });
        }

        Ok(Self {
            policies,
            ordered_ids: ordered_ids.into_boxed_slice(),
        })
    }

    pub fn contains(&self, policy_id: &str) -> bool {
        self.policies.contains_key(policy_id)
    }

    pub fn policy(&self, policy_id: &str) -> Option<&ProceduralStartPolicy> {
        self.policies.get(policy_id)
    }

    pub fn ordered_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.ordered_ids.iter().map(|id| id.as_ref())
    }
}

impl Default for ProceduralStartPolicyRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralStartStockAmount {
    resource_id: Box<str>,
    amount: u32,
}

impl ProceduralStartStockAmount {
    pub fn resource_id(&self) -> &str {
        &self.resource_id
    }

    pub fn amount(&self) -> u32 {
        self.amount
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProceduralStartPolicyKindSummary {
    StarterTemplateCompatibility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProceduralStartPlacementIntent {
    SpawnOnly,
    SeededSites,
    SeededStructures,
}

impl ProceduralStartPlacementIntent {
    pub fn label(self) -> &'static str {
        match self {
            Self::SpawnOnly => "spawn_only",
            Self::SeededSites => "seeded_sites",
            Self::SeededStructures => "seeded_structures",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralStartPolicy {
    id: Box<str>,
    label: Box<str>,
    description: Box<str>,
    kind: ProceduralStartPolicyKindSummary,
    starter_template_id: Option<Box<str>>,
    placement_intent: ProceduralStartPlacementIntent,
    placement_profile: StarterSettlementPlacementProfile,
    household_count: u16,
    citizen_count: u16,
    starter_structure_kinds: Box<[Box<str>]>,
    starter_site_targets: Box<[Box<str>]>,
    starting_stock: Box<[ProceduralStartStockAmount]>,
}

impl ProceduralStartPolicy {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn kind(&self) -> ProceduralStartPolicyKindSummary {
        self.kind
    }

    pub fn starter_template_id(&self) -> Option<&str> {
        self.starter_template_id.as_deref()
    }

    pub fn placement_intent(&self) -> ProceduralStartPlacementIntent {
        self.placement_intent
    }

    pub fn placement_profile(&self) -> &StarterSettlementPlacementProfile {
        &self.placement_profile
    }

    pub fn household_count(&self) -> u16 {
        self.household_count
    }

    pub fn citizen_count(&self) -> u16 {
        self.citizen_count
    }

    pub fn starter_structure_kinds(&self) -> impl Iterator<Item = &str> + '_ {
        self.starter_structure_kinds
            .iter()
            .map(|kind| kind.as_ref())
    }

    pub fn starter_site_targets(&self) -> impl Iterator<Item = &str> + '_ {
        self.starter_site_targets
            .iter()
            .map(|target| target.as_ref())
    }

    pub fn starting_stock(&self) -> &[ProceduralStartStockAmount] {
        &self.starting_stock
    }

    pub fn population_band(&self) -> SettlementPopulationBand {
        match (self.household_count, self.citizen_count) {
            (households, citizens) if households <= 1 && citizens <= 4 => {
                SettlementPopulationBand::Camp
            }
            (households, citizens) if households <= 3 && citizens <= 12 => {
                SettlementPopulationBand::Hamlet
            }
            _ => SettlementPopulationBand::Village,
        }
    }

    pub fn stock_posture(&self) -> SettlementStockPosture {
        let total_stock = self
            .starting_stock
            .iter()
            .map(ProceduralStartStockAmount::amount)
            .sum::<u32>();
        match total_stock {
            0 => SettlementStockPosture::Bare,
            1..=24 => SettlementStockPosture::Lean,
            25..=30 => SettlementStockPosture::Balanced,
            _ => SettlementStockPosture::Provisioned,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ProceduralStartPolicyAsset {
    id: String,
    label: String,
    description: String,
    opening: ProceduralStartOpeningAsset,
}

#[derive(Debug, Deserialize)]
enum ProceduralStartOpeningAsset {
    StarterTemplateCompatibility { starter_template_id: String },
}

impl ProceduralStartPolicyAsset {
    fn into_policy(
        self,
        path: &str,
        starter_template_registry: &StarterSettlementTemplateRegistry,
    ) -> Result<ProceduralStartPolicy, ScenarioLoadError> {
        validate_non_empty(&self.id, path, "start policy id")?;
        validate_non_empty(&self.label, path, "start policy label")?;
        validate_non_empty(&self.description, path, "start policy description")?;

        match self.opening {
            ProceduralStartOpeningAsset::StarterTemplateCompatibility {
                starter_template_id,
            } => {
                validate_non_empty(&starter_template_id, path, "starter settlement template id")?;
                let template = starter_template_registry
                    .template(&starter_template_id)
                    .ok_or_else(|| {
                        invalid_start_policy_definition(
                            &self.id,
                            path,
                            format!("unknown starter settlement template `{starter_template_id}`"),
                        )
                    })?;

                let household_count = u16::try_from(template.household_count()).map_err(|_| {
                    invalid_start_policy_definition(
                        &self.id,
                        path,
                        "starter template household count overflowed u16",
                    )
                })?;
                let citizen_count = u16::try_from(template.citizen_count()).map_err(|_| {
                    invalid_start_policy_definition(
                        &self.id,
                        path,
                        "starter template citizen count overflowed u16",
                    )
                })?;

                Ok(ProceduralStartPolicy {
                    id: self.id.into_boxed_str(),
                    label: self.label.into_boxed_str(),
                    description: self.description.into_boxed_str(),
                    kind: ProceduralStartPolicyKindSummary::StarterTemplateCompatibility,
                    starter_template_id: Some(starter_template_id.into_boxed_str()),
                    placement_intent: if template.building_kinds().next().is_some() {
                        ProceduralStartPlacementIntent::SeededStructures
                    } else if template.site_targets().next().is_some() {
                        ProceduralStartPlacementIntent::SeededSites
                    } else {
                        ProceduralStartPlacementIntent::SpawnOnly
                    },
                    placement_profile: template.placement_profile(),
                    household_count,
                    citizen_count,
                    starter_structure_kinds: template
                        .building_kinds()
                        .map(Box::<str>::from)
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                    starter_site_targets: template
                        .site_targets()
                        .map(Box::<str>::from)
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                    starting_stock: template
                        .starting_stock()
                        .map(|(resource_id, amount)| ProceduralStartStockAmount {
                            resource_id: resource_id.into(),
                            amount,
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                })
            }
        }
    }
}

fn invalid_start_policy_definition(
    policy_id: &str,
    path: &str,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: policy_id.into(),
        path: path.into(),
        reason: reason.into(),
    }
}

fn validate_non_empty(value: &str, path: &str, field: &str) -> Result<(), ScenarioLoadError> {
    if value.trim().is_empty() {
        return Err(ScenarioLoadError::InvalidDefinition {
            scenario_id: value.trim().into(),
            path: path.into(),
            reason: format!("{field} must not be empty").into_boxed_str(),
        });
    }
    Ok(())
}

fn start_policy_asset_directory() -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(std::path::Path::new(&AssetPlugin::default().file_path))
        .join(PROCEDURAL_START_POLICY_ASSET_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_registry_loads_seeded_camp_policy() {
        let registry =
            ProceduralStartPolicyRegistry::load_from_assets().expect("policy assets should load");

        assert_eq!(
            registry.ordered_ids().collect::<Vec<_>>(),
            vec!["blank_start_v1", "seeded_camp_v1", "sparse_camp_v1"]
        );

        let policy = registry
            .policy("seeded_camp_v1")
            .expect("seeded_camp_v1 policy should exist");
        assert_eq!(policy.label(), "Seeded camp opening (v1)");
        assert_eq!(
            policy.kind(),
            ProceduralStartPolicyKindSummary::StarterTemplateCompatibility
        );
        assert_eq!(policy.starter_template_id(), Some("seeded_camp_v1"));
        assert_eq!(
            policy.placement_intent(),
            ProceduralStartPlacementIntent::SeededStructures
        );
        assert_eq!(policy.household_count(), 1);
        assert_eq!(policy.citizen_count(), 4);
        assert_eq!(policy.population_band(), SettlementPopulationBand::Camp);
        assert_eq!(policy.stock_posture(), SettlementStockPosture::Provisioned);
        assert_eq!(
            policy.starter_structure_kinds().collect::<Vec<_>>(),
            vec!["hut"]
        );
        assert_eq!(
            policy.starter_site_targets().collect::<Vec<_>>(),
            vec!["campfire"]
        );
        assert_eq!(
            policy
                .starting_stock()
                .iter()
                .map(|amount| (amount.resource_id(), amount.amount()))
                .collect::<Vec<_>>(),
            vec![
                ("dried_meat", 4),
                ("dried_fish", 8),
                ("sticks", 12),
                ("wood_logs", 8),
            ]
        );
        assert_eq!(
            registry
                .policy("sparse_camp_v1")
                .expect("sparse_camp_v1 policy should exist")
                .placement_intent(),
            ProceduralStartPlacementIntent::SeededSites
        );
        assert_eq!(
            registry
                .policy("sparse_camp_v1")
                .expect("sparse_camp_v1 policy should exist")
                .starter_structure_kinds()
                .collect::<Vec<_>>(),
            Vec::<&str>::new()
        );
        assert_eq!(
            registry
                .policy("sparse_camp_v1")
                .expect("sparse_camp_v1 policy should exist")
                .stock_posture(),
            SettlementStockPosture::Balanced
        );
        assert_eq!(
            registry
                .policy("blank_start_v1")
                .expect("blank_start_v1 policy should exist")
                .placement_intent(),
            ProceduralStartPlacementIntent::SpawnOnly
        );
        assert_eq!(
            registry
                .policy("blank_start_v1")
                .expect("blank_start_v1 policy should exist")
                .starter_site_targets()
                .collect::<Vec<_>>(),
            Vec::<&str>::new()
        );
        assert_eq!(
            registry
                .policy("blank_start_v1")
                .expect("blank_start_v1 policy should exist")
                .stock_posture(),
            SettlementStockPosture::Lean
        );
    }

    #[test]
    fn unknown_template_in_policy_asset_is_rejected() {
        let starter_template_registry = StarterSettlementTemplateRegistry::shared();
        let asset = ProceduralStartPolicyAsset {
            id: String::from("broken"),
            label: String::from("Broken"),
            description: String::from("Broken"),
            opening: ProceduralStartOpeningAsset::StarterTemplateCompatibility {
                starter_template_id: String::from("missing_template"),
            },
        };

        let error = asset
            .into_policy("synthetic.ron", starter_template_registry)
            .expect_err("missing starter template should fail validation");

        assert!(matches!(
            error,
            ScenarioLoadError::InvalidDefinition { ref path, ref reason, .. }
                if path.as_ref() == "synthetic.ron"
                    && reason.as_ref().contains("unknown starter settlement template `missing_template`")
        ));
        assert_eq!(
            Path::new(PROCEDURAL_START_POLICY_ASSET_DIR)
                .join("seeded_camp_v1.ron")
                .display()
                .to_string(),
            "data/world/procedural_start_policies/seeded_camp_v1.ron"
        );
    }
}
