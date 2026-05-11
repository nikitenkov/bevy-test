use bevy::reflect::TypePath;
use serde::Deserialize;
use strum::{AsRefStr, EnumCount, EnumIter, EnumString};

use crate::gameplay::economy::catalog::AuthoredId;
use crate::gameplay::economy::catalog::loading::{
    CatalogLoadError, STORAGE_ACCESS_POLICY_ASSET_PATH, load_ron_from_assets,
};
use crate::gameplay::economy::catalog::pipeline::{CatalogCoreBuilder, StableIdRegistry};
use crate::prelude::*;

static DEFAULT_STORAGE_ACCESS_POLICY_ASSET: OnceLock<StorageAccessPolicyAsset> = OnceLock::new();
static DEFAULT_STORAGE_ACCESS_POLICY_REGISTRY: OnceLock<StorageAccessPolicyRegistry> =
    OnceLock::new();

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    EnumCount,
    AsRefStr,
    EnumString,
    Deserialize,
)]
#[strum(serialize_all = "snake_case")]
pub enum StorageAccess {
    /// Fetchable stock in the shared settlement pool.
    #[default]
    Public,
    /// Settlement-owned stock that should not be treated as a public source.
    Restricted,
    /// Stock currently carried by a worker between source and destination.
    InTransit,
    /// Stock already assigned to a destination buffer and no longer public.
    CommittedDestination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct StorageAccessRoleIdTag;

pub type StorageAccessRoleId = AuthoredId<StorageAccessRoleIdTag>;

pub mod storage_access_role_ids {
    use super::StorageAccessRoleId;

    pub const PUBLIC_STORAGE: StorageAccessRoleId =
        StorageAccessRoleId::from_authored_key("public_storage");
    pub const CONSTRUCTION_BUFFER: StorageAccessRoleId =
        StorageAccessRoleId::from_authored_key("construction_buffer");
    pub const WORKSTATION_INPUT_BUFFER: StorageAccessRoleId =
        StorageAccessRoleId::from_authored_key("workstation_input_buffer");
    pub const WORKSTATION_WORKBENCH: StorageAccessRoleId =
        StorageAccessRoleId::from_authored_key("workstation_workbench");
    pub const WORKSTATION_OUTPUT_BUFFER: StorageAccessRoleId =
        StorageAccessRoleId::from_authored_key("workstation_output_buffer");
    pub const WORKER_CARRY: StorageAccessRoleId =
        StorageAccessRoleId::from_authored_key("worker_carry");
}

impl fmt::Display for StorageAccessRoleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "storage_access_role_{:#x}", self.raw())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StorageAccessTransitionRule {
    pub current: Option<StorageAccess>,
    pub requested: Option<StorageAccess>,
}

impl StorageAccessTransitionRule {
    pub const fn new(current: Option<StorageAccess>, requested: Option<StorageAccess>) -> Self {
        Self { current, requested }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageAccessRoleDescriptor {
    pub id: StorageAccessRoleId,
    pub key: String,
    pub label: String,
    pub steady_state_access: StorageAccess,
    allowed_transitions: Box<[StorageAccessTransitionRule]>,
}

impl StorageAccessRoleDescriptor {
    pub fn allows_transition(
        &self,
        current: Option<StorageAccess>,
        requested: Option<StorageAccess>,
    ) -> bool {
        self.allowed_transitions
            .iter()
            .any(|rule| rule.current == current && rule.requested == requested)
    }

    pub fn allowed_transitions(&self) -> &[StorageAccessTransitionRule] {
        &self.allowed_transitions
    }

    fn from_asset(asset: StorageAccessRoleAsset) -> Result<Self, CatalogLoadError> {
        let id = StorageAccessRoleId::from_authored_key(&asset.id);
        let authored_id = asset.id;
        let steady_state_access = asset.steady_state_access;
        let mut seen = HashSet::with_capacity(asset.transitions.len());
        let mut allowed_transitions = Vec::with_capacity(asset.transitions.len());

        for transition in asset.transitions {
            let transition = transition.into_runtime();
            if !seen.insert(transition) {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: authored_id.clone().into_boxed_str(),
                    reason: format!(
                        "duplicate storage access transition {} -> {}",
                        format_storage_access_state(transition.current),
                        format_storage_access_state(transition.requested),
                    )
                    .into_boxed_str(),
                });
            }
            allowed_transitions.push(transition);
        }

        let steady_state_transition =
            StorageAccessTransitionRule::new(Some(steady_state_access), Some(steady_state_access));
        if !seen.contains(&steady_state_transition) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: authored_id.clone().into_boxed_str(),
                reason: format!(
                    "missing steady-state transition {} -> {}",
                    format_storage_access_state(steady_state_transition.current),
                    format_storage_access_state(steady_state_transition.requested),
                )
                .into_boxed_str(),
            });
        }

        Ok(Self {
            id,
            key: authored_id,
            label: asset.label,
            steady_state_access,
            allowed_transitions: allowed_transitions.into_boxed_slice(),
        })
    }
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct StorageAccessPolicyRegistry {
    registry: StableIdRegistry<StorageAccessRoleId, StorageAccessRoleDescriptor>,
}

impl StorageAccessPolicyRegistry {
    pub fn load_from_assets() -> Result<Self, CatalogLoadError> {
        Self::from_asset(load_ron_from_assets::<StorageAccessPolicyAsset>(
            STORAGE_ACCESS_POLICY_ASSET_PATH,
        )?)
    }

    pub fn vanilla() -> Self {
        Self::from_asset(default_storage_access_policy_asset())
            .expect("vanilla storage access policy should load from authored assets")
    }

    pub fn from_descriptors(
        descriptors: impl IntoIterator<Item = StorageAccessRoleDescriptor>,
    ) -> Result<Self, CatalogLoadError> {
        let descriptors = descriptors.into_iter().collect::<Vec<_>>();
        let mut registry = CatalogCoreBuilder::new(descriptors.len());

        for descriptor in descriptors {
            let key = registry.prepare_key(
                descriptor.key.clone(),
                descriptor.id,
                |id, collides_with| CatalogLoadError::InvalidDefinition {
                    id: id.into_boxed_str(),
                    reason: format!(
                        "storage access role id collides with authored id `{collides_with}`"
                    )
                    .into_boxed_str(),
                },
            )?;
            registry.push(descriptor.id, key, descriptor);
        }

        Ok(Self {
            registry: registry.finish(),
        })
    }

    pub fn lookup(&self, id: StorageAccessRoleId) -> Option<&StorageAccessRoleDescriptor> {
        self.registry.definition(id)
    }

    pub fn role(&self, id: StorageAccessRoleId) -> &StorageAccessRoleDescriptor {
        self.lookup(id)
            .unwrap_or_else(|| panic!("unknown storage access role {id} in active storage policy"))
    }

    pub fn resolve(&self, key: &str) -> Result<StorageAccessRoleId, String> {
        self.registry.resolve(key)
    }

    pub fn all(&self) -> impl Iterator<Item = &StorageAccessRoleDescriptor> {
        self.registry.entries().map(|(_, descriptor)| descriptor)
    }

    pub fn label(&self, id: StorageAccessRoleId) -> &str {
        self.role(id).label.as_str()
    }

    pub fn steady_state_access(&self, id: StorageAccessRoleId) -> StorageAccess {
        self.role(id).steady_state_access
    }

    pub fn transition(
        &self,
        current: Option<StorageAccess>,
        requested: Option<StorageAccess>,
        role: StorageAccessRoleId,
    ) -> Result<Option<StorageAccess>, InvalidStorageAccessTransition> {
        let descriptor = self.role(role);
        if descriptor.allows_transition(current, requested) {
            Ok(requested)
        } else {
            Err(InvalidStorageAccessTransition::new(
                current,
                requested,
                descriptor.label.clone().into_boxed_str(),
            ))
        }
    }

    pub fn require_current(
        &self,
        current: Option<StorageAccess>,
        role: StorageAccessRoleId,
    ) -> Result<StorageAccess, InvalidStorageAccessTransition> {
        let descriptor = self.role(role);
        let requested = Some(descriptor.steady_state_access);
        if current == requested {
            Ok(descriptor.steady_state_access)
        } else {
            Err(InvalidStorageAccessTransition::new(
                current,
                requested,
                descriptor.label.clone().into_boxed_str(),
            ))
        }
    }

    fn from_asset(asset: StorageAccessPolicyAsset) -> Result<Self, CatalogLoadError> {
        let descriptors = asset
            .roles
            .into_iter()
            .map(StorageAccessRoleDescriptor::from_asset)
            .collect::<Result<Vec<_>, _>>()?;
        Self::from_descriptors(descriptors)
    }
}

fn default_storage_access_policy_asset() -> StorageAccessPolicyAsset {
    DEFAULT_STORAGE_ACCESS_POLICY_ASSET
        .get_or_init(|| {
            load_ron_from_assets::<StorageAccessPolicyAsset>(STORAGE_ACCESS_POLICY_ASSET_PATH)
                .expect("default storage access policy should load from authored assets")
        })
        .clone()
}

pub fn default_storage_access_policy_registry() -> &'static StorageAccessPolicyRegistry {
    DEFAULT_STORAGE_ACCESS_POLICY_REGISTRY.get_or_init(StorageAccessPolicyRegistry::vanilla)
}

pub fn authored_storage_access(role: StorageAccessRoleId) -> StorageAccess {
    default_storage_access_policy_registry().steady_state_access(role)
}

fn format_storage_access_state(access: Option<StorageAccess>) -> &'static str {
    match access {
        None => "none",
        Some(StorageAccess::Public) => "public",
        Some(StorageAccess::Restricted) => "restricted",
        Some(StorageAccess::InTransit) => "in_transit",
        Some(StorageAccess::CommittedDestination) => "committed_destination",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageAccessRole {
    label: &'static str,
    steady_state_access: StorageAccess,
}

impl StorageAccessRole {
    pub const fn new(label: &'static str, steady_state_access: StorageAccess) -> Self {
        Self {
            label,
            steady_state_access,
        }
    }

    pub const fn label(self) -> &'static str {
        self.label
    }

    pub const fn steady_state_access(self) -> StorageAccess {
        self.steady_state_access
    }
}

pub mod storage_access_roles {
    use super::{StorageAccess, StorageAccessRole};

    pub const PUBLIC_STORAGE: StorageAccessRole =
        StorageAccessRole::new("public storage", StorageAccess::Public);
    pub const CONSTRUCTION_BUFFER: StorageAccessRole =
        StorageAccessRole::new("construction buffer", StorageAccess::CommittedDestination);
    pub const WORKSTATION_INPUT_BUFFER: StorageAccessRole =
        StorageAccessRole::new("workstation stock", StorageAccess::CommittedDestination);
    pub const WORKSTATION_WORKBENCH: StorageAccessRole =
        StorageAccessRole::new("workstation workbench", StorageAccess::CommittedDestination);
    pub const WORKSTATION_OUTPUT_BUFFER: StorageAccessRole =
        StorageAccessRole::new("workstation output buffer", StorageAccess::Restricted);
    pub const WORKER_CARRY: StorageAccessRole =
        StorageAccessRole::new("worker carry inventory", StorageAccess::InTransit);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidStorageAccessTransition {
    pub current: Option<StorageAccess>,
    pub requested: Option<StorageAccess>,
    role_label: Box<str>,
}

impl InvalidStorageAccessTransition {
    fn new(
        current: Option<StorageAccess>,
        requested: Option<StorageAccess>,
        role_label: Box<str>,
    ) -> Self {
        Self {
            current,
            requested,
            role_label,
        }
    }

    fn for_compiled_role(
        current: Option<StorageAccess>,
        requested: Option<StorageAccess>,
        role: StorageAccessRole,
    ) -> Self {
        Self::new(current, requested, role.label().into())
    }
}

impl std::fmt::Display for InvalidStorageAccessTransition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "invalid storage access transition for {}: {:?} -> {:?}",
            self.role_label, self.current, self.requested,
        )
    }
}

impl std::error::Error for InvalidStorageAccessTransition {}

pub struct StorageAccessPolicy;

impl StorageAccessPolicy {
    pub fn transition(
        current: Option<StorageAccess>,
        requested: Option<StorageAccess>,
        role: StorageAccessRole,
    ) -> Result<Option<StorageAccess>, InvalidStorageAccessTransition> {
        if Self::matches_role(current, role) && Self::matches_role(requested, role) {
            Ok(requested)
        } else {
            Err(InvalidStorageAccessTransition::for_compiled_role(
                current, requested, role,
            ))
        }
    }

    pub fn require_current(
        current: Option<StorageAccess>,
        role: StorageAccessRole,
    ) -> Result<StorageAccess, InvalidStorageAccessTransition> {
        let requested = Some(role.steady_state_access());
        if current == requested {
            Ok(role.steady_state_access())
        } else {
            Err(InvalidStorageAccessTransition::for_compiled_role(
                current, requested, role,
            ))
        }
    }

    fn matches_role(access: Option<StorageAccess>, role: StorageAccessRole) -> bool {
        access.is_none_or(|access| access == role.steady_state_access())
    }
}

impl StorageAccess {
    pub const fn is_public_fetchable(self) -> bool {
        matches!(self, StorageAccess::Public)
    }

    pub fn summary_contribution(self, amount: u32) -> (u32, u32) {
        if self.is_public_fetchable() {
            (amount, 0)
        } else {
            (0, amount)
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct StorageAccessPolicyAsset {
    roles: Vec<StorageAccessRoleAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct StorageAccessRoleAsset {
    id: String,
    label: String,
    steady_state_access: StorageAccess,
    transitions: Vec<StorageAccessTransitionAsset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
struct StorageAccessTransitionAsset {
    current: Option<StorageAccess>,
    requested: Option<StorageAccess>,
}

impl StorageAccessTransitionAsset {
    fn into_runtime(self) -> StorageAccessTransitionRule {
        StorageAccessTransitionRule::new(self.current, self.requested)
    }
}

#[cfg(test)]
mod authored_policy_tests {
    use super::*;

    #[test]
    fn storage_access_policy_asset_rejects_duplicate_transitions() {
        let error = StorageAccessPolicyRegistry::from_asset(StorageAccessPolicyAsset {
            roles: vec![StorageAccessRoleAsset {
                id: String::from("duplicate"),
                label: String::from("Duplicate"),
                steady_state_access: StorageAccess::Restricted,
                transitions: vec![
                    StorageAccessTransitionAsset {
                        current: None,
                        requested: Some(StorageAccess::Restricted),
                    },
                    StorageAccessTransitionAsset {
                        current: None,
                        requested: Some(StorageAccess::Restricted),
                    },
                    StorageAccessTransitionAsset {
                        current: Some(StorageAccess::Restricted),
                        requested: Some(StorageAccess::Restricted),
                    },
                ],
            }],
        })
        .expect_err("duplicate transitions should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "duplicate".into(),
                reason: "duplicate storage access transition none -> restricted".into(),
            }
        );
    }

    #[test]
    fn storage_access_policy_asset_requires_steady_state_transition() {
        let error = StorageAccessPolicyRegistry::from_asset(StorageAccessPolicyAsset {
            roles: vec![StorageAccessRoleAsset {
                id: String::from("broken_public"),
                label: String::from("Broken Public"),
                steady_state_access: StorageAccess::Public,
                transitions: vec![
                    StorageAccessTransitionAsset {
                        current: None,
                        requested: None,
                    },
                    StorageAccessTransitionAsset {
                        current: None,
                        requested: Some(StorageAccess::Public),
                    },
                ],
            }],
        })
        .expect_err("missing steady-state transitions should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "broken_public".into(),
                reason: "missing steady-state transition public -> public".into(),
            }
        );
    }
}
