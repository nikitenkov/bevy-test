use std::borrow::Borrow;

use crate::gameplay::GameplayFixedLoopSet;
use crate::gameplay::construction::catalog::is_building_content_unlocked_for_settlement;
use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionCatalog};
use crate::gameplay::economy::{ResourceCatalog, ResourceId};
use crate::gameplay::farming::{CropCatalog, CropId};
use crate::gameplay::settlement::{
    SettlementLaborPriorities, SettlementResourceTargets, SettlementUnlockState, WorkCategory,
};
use crate::prelude::*;
use bevy::app::RunFixedMainLoop;
use ron::de::from_str;
use serde::Deserialize;

pub const MANAGEMENT_ACTION_BUILD_PREFIX: &str = "build:";
pub const MANAGEMENT_ACTION_FIELD_DESIGNATION_PREFIX: &str = "field_designation:";
pub const MANAGEMENT_ACTION_UNLOCK_PREFIX: &str = "unlock:";
pub const MANAGEMENT_ACTION_KIND_BUILD: &str = "build";
pub const MANAGEMENT_ACTION_KIND_FIELD_DESIGNATION: &str = "field_designation";
pub const MANAGEMENT_ACTION_KIND_UNLOCK: &str = "unlock";
pub const MANAGEMENT_ADJUSTMENT_ASSET_PATH: &str = "data/ui/management_adjustments.ron";

pub struct ManagementActionPlugin;

pub fn ensure_management_action_plugin(app: &mut App) {
    if !app.is_plugin_added::<ManagementActionPlugin>() {
        app.add_plugins(ManagementActionPlugin);
    }
}

impl Plugin for ManagementActionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ManagementActionRequest>()
            .add_message::<ManagementAdjustmentRequest>()
            .add_systems(
                RunFixedMainLoop,
                (
                    process_management_action_requests,
                    process_management_adjustment_requests,
                )
                    .chain()
                    .in_set(GameplayFixedLoopSet::SimulationIngress),
            );
    }
}

macro_rules! boxed_str_id {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(Box<str>);

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.into())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value.into_boxed_str())
            }
        }

        impl From<Box<str>> for $name {
            fn from(value: Box<str>) -> Self {
                Self(value)
            }
        }

        impl $name {
            pub fn as_str(&self) -> &str {
                self.as_ref()
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                self.as_ref()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_ref())
            }
        }
    };
}

boxed_str_id!(ManagementActionId);
boxed_str_id!(ManagementAdjustmentId);

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ManagementActionRequest {
    pub settlement: Entity,
    pub action_id: ManagementActionId,
}

#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct ManagementBuildPlacementRequest {
    pub building: BuildingContentId,
}

#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct ManagementFieldDesignationRequest {
    pub crop: CropId,
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ManagementAdjustmentRequest {
    pub settlement: Entity,
    pub adjustment_id: ManagementAdjustmentId,
    pub delta: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManagementAdjustmentTarget {
    Priority(WorkCategory),
    ReserveDays,
    BirthReserveDays,
    ResourceTarget(ResourceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum ManagementAdjustmentGroup {
    Priorities,
    Targets,
}

impl ManagementAdjustmentGroup {
    fn parse(group: &str) -> Option<Self> {
        match group {
            "priorities" => Some(Self::Priorities),
            "targets" => Some(Self::Targets),
            _ => None,
        }
    }

    fn sort_key(self) -> u8 {
        match self {
            Self::Priorities => 0,
            Self::Targets => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManagementAdjustmentDeltaPolicy {
    DirectDelta,
    UnitStep,
    CatalogTargetStep,
}

impl ManagementAdjustmentDeltaPolicy {
    fn parse(policy: &str) -> Option<Self> {
        match policy {
            "direct_delta" => Some(Self::DirectDelta),
            "unit_step" => Some(Self::UnitStep),
            "catalog_target_step" => Some(Self::CatalogTargetStep),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementAdjustmentDescriptor {
    pub id: ManagementAdjustmentId,
    pub label: String,
    pub group: ManagementAdjustmentGroup,
    pub order: u32,
    pub target: ManagementAdjustmentTarget,
    pub delta_policy: ManagementAdjustmentDeltaPolicy,
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ManagementAdjustmentRegistry {
    adjustments: Vec<ManagementAdjustmentDescriptor>,
    adjustments_by_id: HashMap<ManagementAdjustmentId, usize>,
    adjustments_by_target: HashMap<ManagementAdjustmentTarget, usize>,
    adjustments_by_group: HashMap<ManagementAdjustmentGroup, Vec<usize>>,
}

impl ManagementAdjustmentRegistry {
    pub fn load_from_assets(
        resource_catalog: &ResourceCatalog,
    ) -> Result<Self, ManagementAdjustmentRegistryLoadError> {
        let asset = load_management_adjustment_asset_from_assets()?;
        Self::build(asset, resource_catalog)
    }

    pub fn build(
        asset: ManagementAdjustmentRegistryAsset,
        resource_catalog: &ResourceCatalog,
    ) -> Result<Self, ManagementAdjustmentRegistryLoadError> {
        let mut seen_ids = HashSet::with_capacity(asset.adjustments.len());
        let mut seen_targets = HashMap::<ManagementAdjustmentTarget, ManagementAdjustmentId>::new();
        let mut seen_group_orders =
            HashMap::<(ManagementAdjustmentGroup, u32), ManagementAdjustmentId>::new();
        let mut adjustments = Vec::with_capacity(asset.adjustments.len());

        for adjustment in asset.adjustments {
            if adjustment.target_kind.trim() == "resource_target" {
                return Err(ManagementAdjustmentRegistryLoadError::InvalidDescriptor {
                    id: adjustment.id.into_boxed_str(),
                    message: "resource-target adjustments are derived automatically from the \
                              resource catalog; remove this entry from management_adjustments.ron"
                        .into(),
                });
            }

            let descriptor = parse_management_adjustment_descriptor(adjustment, resource_catalog)?;

            if !seen_ids.insert(descriptor.id.clone()) {
                return Err(ManagementAdjustmentRegistryLoadError::DuplicateId {
                    id: descriptor.id.as_str().into(),
                });
            }

            if let Some(existing_id) = seen_targets.insert(descriptor.target, descriptor.id.clone())
            {
                return Err(ManagementAdjustmentRegistryLoadError::DuplicateTarget {
                    id: descriptor.id.as_str().into(),
                    conflicts_with: existing_id.as_str().into(),
                });
            }

            if let Some(existing_id) = seen_group_orders
                .insert((descriptor.group, descriptor.order), descriptor.id.clone())
            {
                return Err(ManagementAdjustmentRegistryLoadError::DuplicateOrder {
                    group: management_adjustment_group_label(descriptor.group).into(),
                    order: descriptor.order,
                    id: descriptor.id.as_str().into(),
                    conflicts_with: existing_id.as_str().into(),
                });
            }

            adjustments.push(descriptor);
        }

        for (resource_id, _default) in resource_catalog.tracked_target_roster() {
            let key = resource_catalog.key(resource_id).to_string();
            let target = resource_catalog.definition(resource_id);
            let order = target.ui.target.map_or(0, |t| u32::from(t.order));
            let id = ManagementAdjustmentId::from(format!("target_{key}"));
            adjustments.push(ManagementAdjustmentDescriptor {
                id,
                label: resource_catalog.compact_label(resource_id).to_string(),
                group: ManagementAdjustmentGroup::Targets,
                order,
                target: ManagementAdjustmentTarget::ResourceTarget(resource_id),
                delta_policy: ManagementAdjustmentDeltaPolicy::CatalogTargetStep,
            });
        }

        adjustments.sort_by_key(|descriptor| {
            let resource_tier = matches!(
                descriptor.target,
                ManagementAdjustmentTarget::ResourceTarget(_)
            ) as u8;
            (descriptor.group.sort_key(), resource_tier, descriptor.order)
        });

        let mut adjustments_by_id = HashMap::with_capacity(adjustments.len());
        let mut adjustments_by_target = HashMap::with_capacity(adjustments.len());
        let mut adjustments_by_group = HashMap::<ManagementAdjustmentGroup, Vec<usize>>::new();

        for (index, descriptor) in adjustments.iter().enumerate() {
            adjustments_by_id.insert(descriptor.id.clone(), index);
            adjustments_by_target.insert(descriptor.target, index);
            adjustments_by_group
                .entry(descriptor.group)
                .or_default()
                .push(index);
        }

        Ok(Self {
            adjustments,
            adjustments_by_id,
            adjustments_by_target,
            adjustments_by_group,
        })
    }

    pub fn adjustment(
        &self,
        adjustment_id: &ManagementAdjustmentId,
    ) -> Option<&ManagementAdjustmentDescriptor> {
        self.adjustments_by_id
            .get(adjustment_id)
            .and_then(|index| self.adjustments.get(*index))
    }

    pub fn adjustment_for_target(
        &self,
        target: ManagementAdjustmentTarget,
    ) -> Option<&ManagementAdjustmentDescriptor> {
        self.adjustments_by_target
            .get(&target)
            .and_then(|index| self.adjustments.get(*index))
    }

    pub fn adjustments_for_group(
        &self,
        group: ManagementAdjustmentGroup,
    ) -> impl Iterator<Item = &ManagementAdjustmentDescriptor> + '_ {
        self.adjustments_by_group
            .get(&group)
            .into_iter()
            .flat_map(|indexes| indexes.iter().map(|index| &self.adjustments[*index]))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ManagementAdjustmentRegistryAsset {
    pub adjustments: Vec<ManagementAdjustmentAsset>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ManagementAdjustmentAsset {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub group: String,
    pub order: u32,
    pub target_kind: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub resource: String,
    pub delta_policy: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagementAdjustmentRegistryLoadError {
    ReadFailed {
        path: Box<str>,
        message: Box<str>,
    },
    ParseFailed {
        path: Box<str>,
        message: Box<str>,
    },
    DuplicateId {
        id: Box<str>,
    },
    DuplicateTarget {
        id: Box<str>,
        conflicts_with: Box<str>,
    },
    DuplicateOrder {
        group: Box<str>,
        order: u32,
        id: Box<str>,
        conflicts_with: Box<str>,
    },
    InvalidGroup {
        id: Box<str>,
        group: Box<str>,
    },
    InvalidDeltaPolicy {
        id: Box<str>,
        policy: Box<str>,
    },
    InvalidTargetDescriptor {
        id: Box<str>,
        message: Box<str>,
    },
    InvalidDescriptor {
        id: Box<str>,
        message: Box<str>,
    },
}

impl fmt::Display for ManagementAdjustmentRegistryLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadFailed { path, message } => {
                write!(
                    f,
                    "failed to read management adjustments at {path}: {message}"
                )
            }
            Self::ParseFailed { path, message } => {
                write!(
                    f,
                    "failed to parse management adjustments at {path}: {message}"
                )
            }
            Self::DuplicateId { id } => {
                write!(f, "duplicate management adjustment id `{id}`")
            }
            Self::DuplicateTarget { id, conflicts_with } => write!(
                f,
                "management adjustment `{id}` duplicates target already used by `{conflicts_with}`"
            ),
            Self::DuplicateOrder {
                group,
                order,
                id,
                conflicts_with,
            } => write!(
                f,
                "management adjustment `{id}` duplicates order `{order}` in group `{group}` already used by `{conflicts_with}`"
            ),
            Self::InvalidGroup { id, group } => {
                write!(
                    f,
                    "management adjustment `{id}` uses unknown group `{group}`"
                )
            }
            Self::InvalidDeltaPolicy { id, policy } => write!(
                f,
                "management adjustment `{id}` uses unknown delta policy `{policy}`"
            ),
            Self::InvalidTargetDescriptor { id, message } => {
                write!(
                    f,
                    "invalid target descriptor for management adjustment `{id}`: {message}"
                )
            }
            Self::InvalidDescriptor { id, message } => {
                write!(f, "invalid management adjustment `{id}`: {message}")
            }
        }
    }
}

impl std::error::Error for ManagementAdjustmentRegistryLoadError {}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ManagementActionRuntimeId {
    Build(BuildingContentId),
    FieldDesignation(CropId),
    Unlock(Unlock),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementActionDescriptor {
    pub id: ManagementActionId,
    pub kind_id: String,
    pub target_id: String,
    pub label: String,
    pub runtime: ManagementActionRuntimeId,
    pub materials: Vec<MaterialCost>,
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ManagementActionRegistry {
    actions: Vec<ManagementActionDescriptor>,
    actions_by_id: HashMap<ManagementActionId, usize>,
    actions_by_runtime: HashMap<ManagementActionRuntimeId, usize>,
    actions_by_kind_and_target: HashMap<String, HashMap<String, usize>>,
}

impl ManagementActionRegistry {
    pub fn vanilla(construction_catalog: &ConstructionCatalog, crop_catalog: &CropCatalog) -> Self {
        let actions = construction_catalog
            .entries()
            .map(|entry| {
                management_build_action_descriptor(entry.id().clone(), construction_catalog)
            })
            .chain(crop_catalog.entries().map(|(crop, definition)| {
                management_field_designation_action_descriptor(
                    crop,
                    crop_catalog
                        .key(crop)
                        .expect("crop catalog entries must expose their authored key"),
                    definition.field_label.as_ref(),
                )
            }))
            .chain(
                all_unlock_definitions()
                    .map(unlock_from_definition)
                    .map(management_unlock_action_descriptor),
            )
            .collect();
        Self::new(actions)
    }

    pub fn actions(&self) -> &[ManagementActionDescriptor] {
        &self.actions
    }

    pub fn action(&self, action_id: &ManagementActionId) -> Option<&ManagementActionDescriptor> {
        self.actions_by_id
            .get(action_id)
            .and_then(|index| self.actions.get(*index))
    }

    pub fn action_for_runtime(
        &self,
        runtime: ManagementActionRuntimeId,
    ) -> Option<&ManagementActionDescriptor> {
        self.actions_by_runtime
            .get(&runtime)
            .and_then(|index| self.actions.get(*index))
    }

    pub fn action_for_kind_and_target(
        &self,
        action_kind_id: &str,
        target_id: &str,
    ) -> Option<&ManagementActionDescriptor> {
        self.actions_by_kind_and_target
            .get(action_kind_id)
            .and_then(|actions| actions.get(target_id))
            .and_then(|index| self.actions.get(*index))
    }

    pub fn actions_for_kind(
        &self,
        action_kind_id: &str,
    ) -> impl Iterator<Item = &ManagementActionDescriptor> {
        self.actions
            .iter()
            .filter(move |action| action.kind_id == action_kind_id)
    }

    pub fn supports_kind(&self, action_kind_id: &str) -> bool {
        self.actions_by_kind_and_target.contains_key(action_kind_id)
    }

    fn new(actions: Vec<ManagementActionDescriptor>) -> Self {
        let mut actions_by_id = HashMap::with_capacity(actions.len());
        let mut actions_by_runtime = HashMap::with_capacity(actions.len());
        let mut actions_by_kind_and_target = HashMap::<String, HashMap<String, usize>>::new();

        for (index, action) in actions.iter().enumerate() {
            assert!(
                actions_by_id.insert(action.id.clone(), index).is_none(),
                "duplicate management action id `{}`",
                action.id
            );
            assert!(
                actions_by_runtime
                    .insert(action.runtime.clone(), index)
                    .is_none(),
                "duplicate management action runtime {:?}",
                action.runtime
            );
            assert!(
                actions_by_kind_and_target
                    .entry(action.kind_id.clone())
                    .or_default()
                    .insert(action.target_id.clone(), index)
                    .is_none(),
                "duplicate management action target `{}` for kind `{}`",
                action.target_id,
                action.kind_id
            );
        }

        Self {
            actions,
            actions_by_id,
            actions_by_runtime,
            actions_by_kind_and_target,
        }
    }
}

pub fn process_management_action_requests(
    mut requests: ResMut<Messages<ManagementActionRequest>>,
    management_actions: Res<ManagementActionRegistry>,
    construction_catalog: Res<ConstructionCatalog>,
    mut settlements: Query<&mut SettlementUnlockState>,
    mut commands: Commands,
) {
    for request in requests.drain() {
        let mut queued_build = None;
        let mut queued_field = None;
        resolve_management_action_request(
            &request,
            &management_actions,
            &construction_catalog,
            &mut settlements,
            |building| queued_build = Some(building),
            |crop| queued_field = Some(crop),
        );
        if let Some(building) = queued_build {
            commands.trigger(ManagementBuildPlacementRequest { building });
        }
        if let Some(crop) = queued_field {
            commands.trigger(ManagementFieldDesignationRequest { crop });
        }
    }
}

pub fn process_management_adjustment_requests(
    mut requests: ResMut<Messages<ManagementAdjustmentRequest>>,
    management_adjustments: Res<ManagementAdjustmentRegistry>,
    mut labor_priorities: Query<&mut SettlementLaborPriorities>,
    mut resource_targets: Query<&mut SettlementResourceTargets>,
    resource_catalog: Res<ResourceCatalog>,
) {
    for request in requests.drain() {
        resolve_management_adjustment_request(
            &request,
            &management_adjustments,
            &mut labor_priorities,
            &mut resource_targets,
            &resource_catalog,
        );
    }
}

pub fn resolve_management_action_request(
    request: &ManagementActionRequest,
    management_actions: &ManagementActionRegistry,
    construction_catalog: &ConstructionCatalog,
    settlements: &mut Query<&mut SettlementUnlockState>,
    mut queue_build_placement: impl FnMut(BuildingContentId),
    mut queue_field_designation: impl FnMut(CropId),
) {
    let Some(action) = management_actions.action(&request.action_id) else {
        return;
    };

    match &action.runtime {
        ManagementActionRuntimeId::Unlock(unlock) => {
            activate_unlock_management_action(unlock, request.settlement, settlements);
        }
        ManagementActionRuntimeId::Build(building) => {
            queue_management_build_placement(
                construction_catalog,
                building,
                request.settlement,
                settlements,
                &mut queue_build_placement,
            );
        }
        ManagementActionRuntimeId::FieldDesignation(crop) => {
            queue_field_designation(*crop);
        }
    }
}

pub fn resolve_management_adjustment_request(
    request: &ManagementAdjustmentRequest,
    management_adjustments: &ManagementAdjustmentRegistry,
    labor_priorities: &mut Query<&mut SettlementLaborPriorities>,
    resource_targets: &mut Query<&mut SettlementResourceTargets>,
    resource_catalog: &ResourceCatalog,
) {
    let Some(adjustment) = management_adjustments.adjustment(&request.adjustment_id) else {
        return;
    };

    match adjustment.target {
        ManagementAdjustmentTarget::Priority(category) => {
            let Ok(mut priorities) = labor_priorities.get_mut(request.settlement) else {
                return;
            };
            let current = priorities.get(category).unwrap_or(1);
            priorities.set(
                category,
                apply_priority_delta(current, request.delta, adjustment.delta_policy),
            );
        }
        ManagementAdjustmentTarget::ReserveDays => {
            let Ok(mut targets) = resource_targets.get_mut(request.settlement) else {
                return;
            };
            let current = targets.reserve_days();
            let Some(next) = apply_unsigned_policy(
                current,
                request.delta,
                adjustment.delta_policy,
                adjustment.target,
                resource_catalog,
            ) else {
                return;
            };
            targets.set_reserve_days(next);
        }
        ManagementAdjustmentTarget::BirthReserveDays => {
            let Ok(mut targets) = resource_targets.get_mut(request.settlement) else {
                return;
            };
            let current = targets.birth_reserve_days();
            let Some(next) = apply_unsigned_policy(
                current,
                request.delta,
                adjustment.delta_policy,
                adjustment.target,
                resource_catalog,
            ) else {
                return;
            };
            targets.set_birth_reserve_days(next);
        }
        ManagementAdjustmentTarget::ResourceTarget(resource) => {
            let Ok(mut targets) = resource_targets.get_mut(request.settlement) else {
                return;
            };
            let current = targets.get(resource).unwrap_or_default();
            let Some(next) = apply_unsigned_policy(
                current,
                request.delta,
                adjustment.delta_policy,
                adjustment.target,
                resource_catalog,
            ) else {
                return;
            };
            targets.set(resource, next);
        }
    }
}

fn apply_priority_delta(current: i32, delta: i32, policy: ManagementAdjustmentDeltaPolicy) -> i32 {
    match policy {
        ManagementAdjustmentDeltaPolicy::DirectDelta => current.saturating_add(delta).clamp(0, 5),
        _ => current,
    }
}

fn apply_unsigned_policy(
    current: u32,
    delta: i32,
    policy: ManagementAdjustmentDeltaPolicy,
    target: ManagementAdjustmentTarget,
    resource_catalog: &ResourceCatalog,
) -> Option<u32> {
    match policy {
        ManagementAdjustmentDeltaPolicy::UnitStep => Some(apply_unsigned_step(current, delta, 1)),
        ManagementAdjustmentDeltaPolicy::CatalogTargetStep => match target {
            ManagementAdjustmentTarget::ResourceTarget(resource) => Some(apply_unsigned_step(
                current,
                delta,
                resource_catalog.target_adjustment_step(resource),
            )),
            _ => None,
        },
        ManagementAdjustmentDeltaPolicy::DirectDelta => None,
    }
}

fn apply_unsigned_step(current: u32, delta: i32, step: u32) -> u32 {
    if delta < 0 {
        current.saturating_sub(step)
    } else if delta > 0 {
        current.saturating_add(step)
    } else {
        current
    }
}

fn load_management_adjustment_asset_from_assets()
-> Result<ManagementAdjustmentRegistryAsset, ManagementAdjustmentRegistryLoadError> {
    let resolved = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(MANAGEMENT_ADJUSTMENT_ASSET_PATH);
    let content = std::fs::read_to_string(&resolved).map_err(|error| {
        ManagementAdjustmentRegistryLoadError::ReadFailed {
            path: resolved.display().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        }
    })?;
    from_str(&content).map_err(|error| ManagementAdjustmentRegistryLoadError::ParseFailed {
        path: resolved.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

fn parse_management_adjustment_descriptor(
    asset: ManagementAdjustmentAsset,
    resource_catalog: &ResourceCatalog,
) -> Result<ManagementAdjustmentDescriptor, ManagementAdjustmentRegistryLoadError> {
    let group = ManagementAdjustmentGroup::parse(asset.group.trim()).ok_or_else(|| {
        ManagementAdjustmentRegistryLoadError::InvalidGroup {
            id: asset.id.clone().into_boxed_str(),
            group: asset.group.clone().into_boxed_str(),
        }
    })?;

    let delta_policy = ManagementAdjustmentDeltaPolicy::parse(asset.delta_policy.trim())
        .ok_or_else(
            || ManagementAdjustmentRegistryLoadError::InvalidDeltaPolicy {
                id: asset.id.clone().into_boxed_str(),
                policy: asset.delta_policy.clone().into_boxed_str(),
            },
        )?;

    let target = parse_management_adjustment_target(&asset, resource_catalog)?;
    let label = resolve_management_adjustment_label(&asset, target, resource_catalog)?;
    validate_management_adjustment_descriptor(&asset.id, target, delta_policy)?;

    Ok(ManagementAdjustmentDescriptor {
        id: asset.id.into(),
        label,
        group,
        order: asset.order,
        target,
        delta_policy,
    })
}

fn resolve_management_adjustment_label(
    asset: &ManagementAdjustmentAsset,
    target: ManagementAdjustmentTarget,
    resource_catalog: &ResourceCatalog,
) -> Result<String, ManagementAdjustmentRegistryLoadError> {
    match target {
        ManagementAdjustmentTarget::ResourceTarget(resource) => {
            Ok(resource_catalog.compact_label(resource).to_string())
        }
        _ if asset.label.trim().is_empty() => {
            Err(ManagementAdjustmentRegistryLoadError::InvalidDescriptor {
                id: asset.id.clone().into_boxed_str(),
                message: "label must not be empty".into(),
            })
        }
        _ => Ok(asset.label.clone()),
    }
}

fn parse_management_adjustment_target(
    asset: &ManagementAdjustmentAsset,
    resource_catalog: &ResourceCatalog,
) -> Result<ManagementAdjustmentTarget, ManagementAdjustmentRegistryLoadError> {
    match asset.target_kind.trim() {
        "priority" => {
            let category = parse_management_adjustment_work_category(&asset.id, &asset.category)?;
            if !asset.resource.trim().is_empty() {
                return Err(
                    ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                        id: asset.id.clone().into_boxed_str(),
                        message: "priority targets do not accept a resource field".into(),
                    },
                );
            }
            Ok(ManagementAdjustmentTarget::Priority(category))
        }
        "reserve_days" => {
            validate_no_target_fields(asset, "reserve-day")?;
            Ok(ManagementAdjustmentTarget::ReserveDays)
        }
        "birth_reserve_days" => {
            validate_no_target_fields(asset, "birth-reserve-day")?;
            Ok(ManagementAdjustmentTarget::BirthReserveDays)
        }
        "resource_target" => {
            if !asset.category.trim().is_empty() {
                return Err(
                    ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                        id: asset.id.clone().into_boxed_str(),
                        message: "resource targets do not accept a category field".into(),
                    },
                );
            }
            if asset.resource.trim().is_empty() {
                return Err(
                    ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                        id: asset.id.clone().into_boxed_str(),
                        message: "resource targets require a resource id".into(),
                    },
                );
            }
            let resource = resource_catalog
                .resolve(asset.resource.trim())
                .map_err(|message| {
                    ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                        id: asset.id.clone().into_boxed_str(),
                        message: message.into_boxed_str(),
                    }
                })?;
            Ok(ManagementAdjustmentTarget::ResourceTarget(resource))
        }
        _ => Err(
            ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                id: asset.id.clone().into_boxed_str(),
                message: format!("unknown target kind `{}`", asset.target_kind).into_boxed_str(),
            },
        ),
    }
}

fn validate_no_target_fields(
    asset: &ManagementAdjustmentAsset,
    label: &str,
) -> Result<(), ManagementAdjustmentRegistryLoadError> {
    if !asset.category.trim().is_empty() {
        return Err(
            ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                id: asset.id.clone().into_boxed_str(),
                message: format!("{label} adjustments do not accept a category field")
                    .into_boxed_str(),
            },
        );
    }
    if !asset.resource.trim().is_empty() {
        return Err(
            ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                id: asset.id.clone().into_boxed_str(),
                message: format!("{label} adjustments do not accept a resource field")
                    .into_boxed_str(),
            },
        );
    }
    Ok(())
}

fn parse_management_adjustment_work_category(
    id: &str,
    category: &str,
) -> Result<WorkCategory, ManagementAdjustmentRegistryLoadError> {
    match category.trim() {
        "gathering" => Ok(WorkCategory::Gathering),
        "hauling" => Ok(WorkCategory::Hauling),
        "construction" => Ok(WorkCategory::Construction),
        "farming" => Ok(WorkCategory::Farming),
        "forestry" => Ok(WorkCategory::Forestry),
        "processing" => Ok(WorkCategory::Processing),
        _ => Err(
            ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                id: id.to_string().into_boxed_str(),
                message: format!("unknown priority category `{category}`").into_boxed_str(),
            },
        ),
    }
}

fn validate_management_adjustment_descriptor(
    id: &str,
    target: ManagementAdjustmentTarget,
    delta_policy: ManagementAdjustmentDeltaPolicy,
) -> Result<(), ManagementAdjustmentRegistryLoadError> {
    let is_valid = matches!(
        (target, delta_policy),
        (
            ManagementAdjustmentTarget::Priority(_),
            ManagementAdjustmentDeltaPolicy::DirectDelta,
        ) | (
            ManagementAdjustmentTarget::ReserveDays,
            ManagementAdjustmentDeltaPolicy::UnitStep,
        ) | (
            ManagementAdjustmentTarget::BirthReserveDays,
            ManagementAdjustmentDeltaPolicy::UnitStep,
        ) | (
            ManagementAdjustmentTarget::ResourceTarget(_),
            ManagementAdjustmentDeltaPolicy::CatalogTargetStep,
        )
    );

    if is_valid {
        Ok(())
    } else {
        Err(ManagementAdjustmentRegistryLoadError::InvalidDescriptor {
            id: id.to_string().into_boxed_str(),
            message: "delta policy is not valid for the selected target kind".into(),
        })
    }
}

fn management_adjustment_group_label(group: ManagementAdjustmentGroup) -> &'static str {
    match group {
        ManagementAdjustmentGroup::Priorities => "priorities",
        ManagementAdjustmentGroup::Targets => "targets",
    }
}

fn activate_unlock_management_action(
    unlock: &Unlock,
    settlement: Entity,
    settlements: &mut Query<&mut SettlementUnlockState>,
) {
    let Ok(mut unlocks) = settlements.get_mut(settlement) else {
        return;
    };

    apply_unlock(&mut unlocks, unlock.clone());
}

fn queue_management_build_placement(
    construction_catalog: &ConstructionCatalog,
    building: &BuildingContentId,
    settlement: Entity,
    settlements: &mut Query<&mut SettlementUnlockState>,
    queue_build_placement: &mut impl FnMut(BuildingContentId),
) {
    let Ok(unlocks) = settlements.get_mut(settlement) else {
        return;
    };

    if is_building_content_unlocked_for_settlement(construction_catalog, &unlocks, building) {
        queue_build_placement(building.clone());
    }
}

pub fn management_build_action_id(
    building: impl std::borrow::Borrow<BuildingContentId>,
) -> ManagementActionId {
    let building = building.borrow();
    format!("{MANAGEMENT_ACTION_BUILD_PREFIX}{}", building.as_str()).into()
}

pub fn management_field_designation_action_id(crop_key: &str) -> ManagementActionId {
    format!("{MANAGEMENT_ACTION_FIELD_DESIGNATION_PREFIX}{crop_key}").into()
}

pub fn management_unlock_action_id(unlock: impl Into<Unlock>) -> ManagementActionId {
    let unlock = unlock.into();
    format!("{MANAGEMENT_ACTION_UNLOCK_PREFIX}{}", unlock.as_str()).into()
}

pub fn management_build_action_descriptor(
    building: BuildingContentId,
    construction_catalog: &ConstructionCatalog,
) -> ManagementActionDescriptor {
    let materials = construction_catalog
        .material_requirements_for_id(&building)
        .map(|req| req.costs().to_vec())
        .unwrap_or_default();
    ManagementActionDescriptor {
        id: management_build_action_id(&building),
        kind_id: MANAGEMENT_ACTION_KIND_BUILD.to_string(),
        target_id: building.as_str().to_string(),
        label: construction_catalog.definition(&building).map_or_else(
            || building.to_string(),
            |definition| definition.label.to_string(),
        ),
        runtime: ManagementActionRuntimeId::Build(building),
        materials,
    }
}

pub fn management_unlock_action_descriptor(
    unlock: impl Into<Unlock>,
) -> ManagementActionDescriptor {
    let unlock = unlock.into();
    ManagementActionDescriptor {
        id: management_unlock_action_id(&unlock),
        kind_id: MANAGEMENT_ACTION_KIND_UNLOCK.to_string(),
        target_id: unlock.as_str().to_string(),
        label: unlock_label(&unlock).to_string(),
        runtime: ManagementActionRuntimeId::Unlock(unlock),
        materials: Vec::new(),
    }
}

pub fn management_field_designation_action_descriptor(
    crop: CropId,
    crop_key: &str,
    label: &str,
) -> ManagementActionDescriptor {
    ManagementActionDescriptor {
        id: management_field_designation_action_id(crop_key),
        kind_id: MANAGEMENT_ACTION_KIND_FIELD_DESIGNATION.to_string(),
        target_id: crop_key.to_string(),
        label: label.to_string(),
        runtime: ManagementActionRuntimeId::FieldDesignation(crop),
        materials: Vec::new(),
    }
}

#[cfg(test)]
pub fn test_management_action_registry() -> ManagementActionRegistry {
    let resource_catalog = ResourceCatalog::load_from_assets()
        .expect("tests should load authored resources for crop-backed management actions");
    let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
        .expect("tests should load authored crops for crop-backed management actions");
    ManagementActionRegistry::vanilla(
        &crate::gameplay::construction::test_construction_catalog(),
        &crop_catalog,
    )
}

#[cfg(test)]
pub fn test_management_adjustment_registry() -> ManagementAdjustmentRegistry {
    ManagementAdjustmentRegistry::load_from_assets(&crate::prelude::test_resource_catalog())
        .expect("tests should load authored management adjustments from assets")
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::catalog::install_gameplay_catalogs;
    use crate::gameplay::construction::test_construction_catalog;
    use crate::prelude::*;

    fn test_adjustment_asset(
        id: &str,
        group: &str,
        order: u32,
        target_kind: &str,
        category: &str,
        resource: &str,
        delta_policy: &str,
    ) -> ManagementAdjustmentAsset {
        ManagementAdjustmentAsset {
            id: id.to_string(),
            label: id.to_string(),
            group: group.to_string(),
            order,
            target_kind: target_kind.to_string(),
            category: category.to_string(),
            resource: resource.to_string(),
            delta_policy: delta_policy.to_string(),
        }
    }

    #[test]
    fn registry_installs_build_then_unlock_actions_deterministically() {
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("tests should load resources for crop-backed management actions");
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
            .expect("tests should load crops for crop-backed management actions");
        let registry = ManagementActionRegistry::vanilla(
            &crate::gameplay::construction::test_construction_catalog(),
            &crop_catalog,
        );
        let expected_ids = crate::gameplay::construction::test_construction_catalog()
            .entries()
            .map(|entry| management_build_action_id(entry.id()))
            .chain(crop_catalog.iter().map(|crop| {
                management_field_designation_action_id(
                    crop_catalog
                        .key(crop)
                        .expect("crop catalog entries must expose their authored key"),
                )
            }))
            .chain(
                all_unlock_definitions()
                    .map(unlock_from_definition)
                    .map(management_unlock_action_id),
            )
            .collect::<Vec<_>>();

        assert_eq!(
            registry
                .actions()
                .iter()
                .map(|action| action.id.clone())
                .collect::<Vec<_>>(),
            expected_ids
        );
    }

    #[test]
    fn registry_resolves_representative_build_and_unlock_actions() {
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("tests should load resources for crop-backed management actions");
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
            .expect("tests should load crops for crop-backed management actions");
        let registry = ManagementActionRegistry::vanilla(
            &crate::gameplay::construction::test_construction_catalog(),
            &crop_catalog,
        );

        assert_eq!(
            registry.action_for_kind_and_target(MANAGEMENT_ACTION_KIND_BUILD, "hut"),
            registry.action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("hut")
            ))
        );
        assert_eq!(
            registry.action_for_runtime(ManagementActionRuntimeId::Build(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut")
            )),
            registry.action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("hut")
            ))
        );

        let barley = CropId::from_authored_key("barley");
        let field_action = registry
            .action_for_kind_and_target(MANAGEMENT_ACTION_KIND_FIELD_DESIGNATION, "barley")
            .unwrap();
        assert_eq!(
            field_action.id,
            management_field_designation_action_id("barley")
        );
        assert_eq!(field_action.label, "Barley Field");
        assert_eq!(
            field_action.runtime,
            ManagementActionRuntimeId::FieldDesignation(barley)
        );

        let unlock_action = registry
            .action_for_kind_and_target(MANAGEMENT_ACTION_KIND_UNLOCK, "food_preparation")
            .unwrap();
        assert_eq!(
            unlock_action.id,
            management_unlock_action_id(authored_unlock("food_preparation"))
        );
        assert_eq!(unlock_action.label, "Food Preparation");
        assert_eq!(
            unlock_action.runtime,
            ManagementActionRuntimeId::Unlock(authored_unlock("food_preparation"))
        );
    }

    #[test]
    fn request_processing_unlocks_through_stable_action_ids() {
        let mut app = App::new();
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("tests should load resources for crop-backed management actions");
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
            .expect("tests should load crops for crop-backed management actions");
        app.add_plugins(MinimalPlugins)
            .insert_resource(ManagementActionRegistry::vanilla(
                &crate::gameplay::construction::test_construction_catalog(),
                &crop_catalog,
            ));
        let settlement = app.world_mut().spawn(SettlementUnlockState::default()).id();

        let request = ManagementActionRequest {
            settlement,
            action_id: management_unlock_action_id(authored_unlock("primitive_crafting")),
        };
        let registry = app.world().resource::<ManagementActionRegistry>().clone();
        let mut triggered_builds = Vec::new();
        let mut system_state =
            SystemState::<Query<&mut SettlementUnlockState>>::new(app.world_mut());
        let construction_catalog = test_construction_catalog();
        {
            let mut settlements = system_state.get_mut(app.world_mut());
            resolve_management_action_request(
                &request,
                &registry,
                &construction_catalog,
                &mut settlements,
                |building| {
                    triggered_builds.push(building);
                },
                |_crop| {},
            );
        }
        system_state.apply(app.world_mut());

        assert!(
            app.world()
                .get::<SettlementUnlockState>(settlement)
                .is_some_and(|unlocks| unlocks.is_unlocked(authored_unlock("primitive_crafting")))
        );
        assert!(triggered_builds.is_empty());
    }

    #[test]
    fn request_processing_only_emits_build_placement_for_unlocked_buildings() {
        let mut app = App::new();
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("tests should load resources for crop-backed management actions");
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
            .expect("tests should load crops for crop-backed management actions");
        app.add_plugins(MinimalPlugins)
            .insert_resource(ManagementActionRegistry::vanilla(
                &crate::gameplay::construction::test_construction_catalog(),
                &crop_catalog,
            ));
        let settlement = app.world_mut().spawn(SettlementUnlockState::default()).id();

        let request = ManagementActionRequest {
            settlement,
            action_id: management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            ),
        };
        let registry = app.world().resource::<ManagementActionRegistry>().clone();
        let mut triggered_builds = Vec::new();
        let mut system_state =
            SystemState::<Query<&mut SettlementUnlockState>>::new(app.world_mut());
        let construction_catalog = test_construction_catalog();
        {
            let mut settlements = system_state.get_mut(app.world_mut());
            resolve_management_action_request(
                &request,
                &registry,
                &construction_catalog,
                &mut settlements,
                |building| {
                    triggered_builds.push(building);
                },
                |_crop| {},
            );
        }
        system_state.apply(app.world_mut());

        assert!(triggered_builds.is_empty());

        assert!(apply_unlock(
            &mut app
                .world_mut()
                .get_mut::<SettlementUnlockState>(settlement)
                .unwrap(),
            authored_unlock("basic_shelter"),
        ));
        let mut triggered_builds = Vec::new();
        let mut system_state =
            SystemState::<Query<&mut SettlementUnlockState>>::new(app.world_mut());
        let construction_catalog = test_construction_catalog();
        {
            let mut settlements = system_state.get_mut(app.world_mut());
            resolve_management_action_request(
                &request,
                &registry,
                &construction_catalog,
                &mut settlements,
                |building| {
                    triggered_builds.push(building);
                },
                |_crop| {},
            );
        }
        system_state.apply(app.world_mut());

        assert_eq!(
            triggered_builds,
            vec![crate::gameplay::construction::prelude::BuildingContentId::from("tent")]
        );
    }

    #[test]
    fn request_processing_emits_field_designation_for_crop_actions() {
        let mut app = App::new();
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("tests should load resources for crop-backed management actions");
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
            .expect("tests should load crops for crop-backed management actions");
        app.add_plugins(MinimalPlugins)
            .insert_resource(ManagementActionRegistry::vanilla(
                &crate::gameplay::construction::test_construction_catalog(),
                &crop_catalog,
            ));
        let settlement = app.world_mut().spawn(SettlementUnlockState::default()).id();

        let request = ManagementActionRequest {
            settlement,
            action_id: management_field_designation_action_id("barley"),
        };
        let registry = app.world().resource::<ManagementActionRegistry>().clone();
        let mut triggered_builds = Vec::new();
        let mut triggered_fields = Vec::new();
        let mut system_state =
            SystemState::<Query<&mut SettlementUnlockState>>::new(app.world_mut());
        let construction_catalog = test_construction_catalog();
        {
            let mut settlements = system_state.get_mut(app.world_mut());
            resolve_management_action_request(
                &request,
                &registry,
                &construction_catalog,
                &mut settlements,
                |building| {
                    triggered_builds.push(building);
                },
                |crop| {
                    triggered_fields.push(crop);
                },
            );
        }
        system_state.apply(app.world_mut());

        assert!(triggered_builds.is_empty());
        assert_eq!(triggered_fields, vec![CropId::from_authored_key("barley")]);
    }

    #[test]
    fn adjustment_registry_loads_authored_defaults_in_group_order() {
        let registry = test_management_adjustment_registry();

        assert_eq!(
            registry
                .adjustments_for_group(ManagementAdjustmentGroup::Priorities)
                .map(|adjustment| adjustment.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "priority_gathering",
                "priority_hauling",
                "priority_construction",
                "priority_farming",
                "priority_processing",
                "priority_forestry",
            ]
        );
        assert_eq!(
            registry
                .adjustments_for_group(ManagementAdjustmentGroup::Targets)
                .map(|adjustment| adjustment.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "reserve_days",
                "birth_reserve_days",
                "target_sticks",
                "target_stone",
                "target_wood_logs",
                "target_barley_sheaf",
                "target_barley_grain",
                "target_wooden_harpoon",
                "target_primitive_knife",
                "target_wooden_spear",
                "target_stone_axe",
                "target_primitive_spud",
            ]
        );
    }

    #[test]
    fn adjustment_registry_rejects_duplicate_ids() {
        let resource_catalog = crate::prelude::test_resource_catalog();
        let asset = ManagementAdjustmentRegistryAsset {
            adjustments: vec![
                test_adjustment_asset(
                    "duplicate",
                    "priorities",
                    0,
                    "priority",
                    "gathering",
                    "",
                    "direct_delta",
                ),
                test_adjustment_asset(
                    "duplicate",
                    "priorities",
                    1,
                    "priority",
                    "hauling",
                    "",
                    "direct_delta",
                ),
            ],
        };

        assert_eq!(
            ManagementAdjustmentRegistry::build(asset, &resource_catalog),
            Err(ManagementAdjustmentRegistryLoadError::DuplicateId {
                id: "duplicate".into(),
            })
        );
    }

    #[test]
    fn adjustment_registry_rejects_invalid_target_descriptors() {
        let resource_catalog = crate::prelude::test_resource_catalog();
        let asset = ManagementAdjustmentRegistryAsset {
            adjustments: vec![test_adjustment_asset(
                "missing_priority_category",
                "priorities",
                0,
                "priority",
                "missing",
                "",
                "direct_delta",
            )],
        };

        assert_eq!(
            ManagementAdjustmentRegistry::build(asset, &resource_catalog),
            Err(
                ManagementAdjustmentRegistryLoadError::InvalidTargetDescriptor {
                    id: "missing_priority_category".into(),
                    message: "unknown priority category `missing`".into(),
                }
            )
        );
    }

    #[test]
    fn adjustment_registry_rejects_duplicate_order_within_a_group() {
        let resource_catalog = crate::prelude::test_resource_catalog();
        let asset = ManagementAdjustmentRegistryAsset {
            adjustments: vec![
                test_adjustment_asset("first", "targets", 0, "reserve_days", "", "", "unit_step"),
                test_adjustment_asset(
                    "second",
                    "targets",
                    0,
                    "birth_reserve_days",
                    "",
                    "",
                    "unit_step",
                ),
            ],
        };

        assert_eq!(
            ManagementAdjustmentRegistry::build(asset, &resource_catalog),
            Err(ManagementAdjustmentRegistryLoadError::DuplicateOrder {
                group: "targets".into(),
                order: 0,
                id: "second".into(),
                conflicts_with: "first".into(),
            })
        );
    }

    #[test]
    fn resource_target_labels_derive_from_the_resource_catalog() {
        let registry = test_management_adjustment_registry();
        let descriptor = registry
            .adjustment_for_target(ManagementAdjustmentTarget::ResourceTarget(test_id(
                "wooden_harpoon",
            )))
            .expect("expected a catalog-derived resource-target adjustment descriptor");

        assert_eq!(descriptor.label, "Harpoon");
    }

    #[test]
    fn authored_resource_target_entries_are_rejected_with_a_clear_error() {
        let resource_catalog = crate::prelude::test_resource_catalog();
        let asset = ManagementAdjustmentRegistryAsset {
            adjustments: vec![ManagementAdjustmentAsset {
                id: "target_wooden_harpoon".to_string(),
                label: String::new(),
                group: "targets".to_string(),
                order: 0,
                target_kind: "resource_target".to_string(),
                category: String::new(),
                resource: "wooden_harpoon".to_string(),
                delta_policy: "catalog_target_step".to_string(),
            }],
        };

        assert!(matches!(
            ManagementAdjustmentRegistry::build(asset, &resource_catalog),
            Err(ManagementAdjustmentRegistryLoadError::InvalidDescriptor { .. })
        ));
    }

    fn adjustment_test_world() -> World {
        let mut world = World::new();
        install_gameplay_catalogs(&mut world)
            .expect("tests should install gameplay catalogs before resolving adjustments");
        world
    }

    fn run_adjustment_request(
        world: &mut World,
        settlement: Entity,
        target: ManagementAdjustmentTarget,
        delta: i32,
    ) {
        let adjustment_id = world
            .resource::<ManagementAdjustmentRegistry>()
            .adjustment_for_target(target)
            .unwrap()
            .id
            .clone();
        let request = ManagementAdjustmentRequest {
            settlement,
            adjustment_id,
            delta,
        };
        let mut system_state = SystemState::<(
            Res<ManagementAdjustmentRegistry>,
            Query<&mut SettlementLaborPriorities>,
            Query<&mut SettlementResourceTargets>,
            Res<ResourceCatalog>,
        )>::new(world);
        let (management_adjustments, mut labor_priorities, mut resource_targets, resource_catalog) =
            system_state.get_mut(world);
        resolve_management_adjustment_request(
            &request,
            &management_adjustments,
            &mut labor_priorities,
            &mut resource_targets,
            &resource_catalog,
        );
        system_state.apply(world);
    }

    #[test]
    fn adjustment_requests_clamp_priority_changes_between_zero_and_five() {
        let mut world = adjustment_test_world();
        let settlement = world.spawn(SettlementLaborPriorities::default()).id();

        run_adjustment_request(
            &mut world,
            settlement,
            ManagementAdjustmentTarget::Priority(WorkCategory::Construction),
            10,
        );
        assert_eq!(
            world
                .get::<SettlementLaborPriorities>(settlement)
                .unwrap()
                .get(WorkCategory::Construction),
            Some(5)
        );

        run_adjustment_request(
            &mut world,
            settlement,
            ManagementAdjustmentTarget::Priority(WorkCategory::Construction),
            -10,
        );
        assert_eq!(
            world
                .get::<SettlementLaborPriorities>(settlement)
                .unwrap()
                .get(WorkCategory::Construction),
            Some(0)
        );
    }

    #[test]
    fn adjustment_requests_preserve_reserve_day_saturation() {
        let mut world = adjustment_test_world();
        let settlement = world.spawn(SettlementResourceTargets::default()).id();

        run_adjustment_request(
            &mut world,
            settlement,
            ManagementAdjustmentTarget::BirthReserveDays,
            1,
        );
        assert_eq!(
            world
                .get::<SettlementResourceTargets>(settlement)
                .unwrap()
                .birth_reserve_days(),
            6
        );

        for _ in 0..8 {
            run_adjustment_request(
                &mut world,
                settlement,
                ManagementAdjustmentTarget::ReserveDays,
                -1,
            );
            run_adjustment_request(
                &mut world,
                settlement,
                ManagementAdjustmentTarget::BirthReserveDays,
                -1,
            );
        }

        let targets = world.get::<SettlementResourceTargets>(settlement).unwrap();
        assert_eq!(targets.reserve_days(), 0);
        assert_eq!(targets.birth_reserve_days(), 0);
    }

    #[test]
    fn adjustment_requests_use_resource_catalog_steps_for_target_changes() {
        let mut world = adjustment_test_world();
        let sticks = test_id("sticks");
        let step = world
            .resource::<ResourceCatalog>()
            .target_adjustment_step(sticks);
        let settlement = world.spawn(SettlementResourceTargets::default()).id();
        world
            .get_mut::<SettlementResourceTargets>(settlement)
            .unwrap()
            .set(sticks, 3);

        run_adjustment_request(
            &mut world,
            settlement,
            ManagementAdjustmentTarget::ResourceTarget(sticks),
            1,
        );
        assert_eq!(
            world
                .get::<SettlementResourceTargets>(settlement)
                .unwrap()
                .get(sticks),
            Some(3 + step)
        );

        for _ in 0..3 {
            run_adjustment_request(
                &mut world,
                settlement,
                ManagementAdjustmentTarget::ResourceTarget(sticks),
                -1,
            );
        }

        assert_eq!(
            world
                .get::<SettlementResourceTargets>(settlement)
                .unwrap()
                .get(sticks),
            Some(0)
        );
    }
}
