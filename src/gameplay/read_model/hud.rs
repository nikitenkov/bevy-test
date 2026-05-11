use std::fmt::Write;

use super::diagnostics::{
    BuildCardLockedState, BuildCardState, BuildCardView, BuildStatusPrompt, BuildStatusView,
    ExplorationProgressView, FoodBlocker, FoodConversionBlocker, FoodConversionBlockerKind,
    ReadyMealAccessBlocker, RecipeSupportStatus, ResourceSourceAvailability,
    ResourceSourceAvailabilityView, SettlementActionFlowAttentionView, SettlementActionFlowView,
    SettlementDiagnosticsSnapshot, SettlementFarmingDiagnostics, SettlementFoodCoverageView,
    SettlementPrioritySummaryView, SettlementStockSummaryView, SettlementSummaryView,
    SettlementTargetSummaryView, SettlementUnlockCountView, SettlementUnlockStatusView,
    StorageConstraint, StructureAvailability, UnlockCardPosture, UnlockCardState, UnlockCardView,
    UnlockPayloadView, WarningBannerView, collect_unlock_payload_view,
    recommended_unlock_definition,
};
use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::construction::placement::{
    BuildingPlacementPolicyError, BuildingPlacementValidationError, PlacementFailureReason,
};
use crate::gameplay::farming::{CropCatalog, CropId};
use crate::gameplay::management_actions::{
    management_field_designation_action_id, management_unlock_action_id,
};
use crate::gameplay::progression::is_crop_unlocked;
use crate::gameplay::ui::{
    BuildPlacementState, BuildPreviewHoverState, FieldDesignationState, ResourceTextFallbackPolicy,
    UiState,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildHudContext {
    pub unlock_state: Option<SettlementUnlockState>,
    pub selected_building: Option<crate::gameplay::construction::prelude::BuildingContentId>,
    pub selected_crop: Option<CropId>,
    pub build_preview_hover: BuildPreviewHoverState,
}

impl BuildHudContext {
    pub fn unlocked_buildings(
        &self,
        construction_catalog: &ConstructionCatalog,
    ) -> Vec<crate::gameplay::construction::prelude::BuildingContentId> {
        self.unlock_state
            .as_ref()
            .map(|unlocks| unlocked_buildings(construction_catalog, unlocks).collect())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudActionTone {
    Disabled,
    Neutral,
    Active,
    Recommended,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementActionBindingValue {
    pub text: String,
    pub tone: HudActionTone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementHudProjection {
    pub build_status: BuildStatusView,
    pub field_summary: Option<SettlementFarmingDiagnostics>,
    pub unlock_status: SettlementUnlockStatusView,
    pub priority_summary: SettlementPrioritySummaryView,
    pub target_summary: SettlementTargetSummaryView,
    actions: HashMap<ManagementActionId, ManagementActionBindingValue>,
    labor_priorities: Option<SettlementLaborPriorities>,
    resource_targets: Option<SettlementResourceTargets>,
}

impl Default for ManagementHudProjection {
    fn default() -> Self {
        Self {
            build_status: BuildStatusView {
                prompt: BuildStatusPrompt::NoSettlement,
            },
            field_summary: None,
            unlock_status: SettlementUnlockStatusView::NoSettlement,
            priority_summary: SettlementPrioritySummaryView::NoSettlement,
            target_summary: SettlementTargetSummaryView::NoSettlement,
            actions: HashMap::new(),
            labor_priorities: None,
            resource_targets: None,
        }
    }
}

impl ManagementHudProjection {
    pub fn action(&self, action_id: &ManagementActionId) -> Option<&ManagementActionBindingValue> {
        self.actions.get(action_id)
    }

    pub fn refresh_action_bindings(
        &mut self,
        build_ctx: Option<&BuildHudContext>,
        construction_catalog: Option<&ConstructionCatalog>,
        crop_catalog: Option<&CropCatalog>,
        recipe_catalog: &RecipeCatalog,
    ) {
        let next_build_status = collect_build_status_view(build_ctx, construction_catalog);
        if self.build_status != next_build_status {
            self.build_status = next_build_status;
        }

        let next_actions = collect_management_action_bindings(
            build_ctx,
            construction_catalog,
            crop_catalog,
            recipe_catalog,
        );
        if self.actions != next_actions {
            self.actions = next_actions;
        }
    }

    pub fn refresh_adjustment_values(
        &mut self,
        labor_priorities: Option<SettlementLaborPriorities>,
        resource_targets: Option<SettlementResourceTargets>,
    ) {
        if self.labor_priorities != labor_priorities {
            self.labor_priorities = labor_priorities;
        }
        if self.resource_targets != resource_targets {
            self.resource_targets = resource_targets;
        }
    }

    pub fn refresh_summary_views(&mut self, diagnostics: &SettlementDiagnosticsSnapshot) {
        if self.field_summary != diagnostics.farming {
            self.field_summary = diagnostics.farming.clone();
        }

        let next_unlock_status = collect_unlock_status_view(diagnostics);
        if self.unlock_status != next_unlock_status {
            self.unlock_status = next_unlock_status;
        }

        let next_priority_summary = collect_priority_summary_view(diagnostics);
        if self.priority_summary != next_priority_summary {
            self.priority_summary = next_priority_summary;
        }

        let next_target_summary = collect_target_summary_view(diagnostics);
        if self.target_summary != next_target_summary {
            self.target_summary = next_target_summary;
        }
    }

    pub fn priority_value_text(&self, category: WorkCategory) -> String {
        self.labor_priorities
            .as_ref()
            .map(|priorities| priorities.get(category).unwrap_or(1).to_string())
            .unwrap_or_else(|| "-".to_string())
    }

    pub fn reserve_days_value_text(&self) -> String {
        self.resource_targets
            .as_ref()
            .map(|targets| targets.reserve_days().to_string())
            .unwrap_or_else(|| "-".to_string())
    }

    pub fn birth_reserve_days_value_text(&self) -> String {
        self.resource_targets
            .as_ref()
            .map(|targets| targets.birth_reserve_days().to_string())
            .unwrap_or_else(|| "-".to_string())
    }

    pub fn resource_target_value_text(&self, resource: ResourceId) -> String {
        self.resource_targets
            .as_ref()
            .map(|targets| targets.get(resource).unwrap_or_default().to_string())
            .unwrap_or_else(|| "-".to_string())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiHudTextBindings {
    pub summary: String,
    pub summary_meta: String,
    pub warning: String,
    pub season_current: String,
    pub simulation_speed: String,
    pub build_status: String,
    pub field_summary: String,
    pub tech_title: String,
    pub unlock_status: String,
    pub priority_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceChipView {
    pub resource: ResourceId,
    pub fallback_policy: ResourceTextFallbackPolicy,
    pub value_text: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct UiHudProjection {
    pub text: UiHudTextBindings,
    pub management: ManagementHudProjection,
}

pub struct ManagementHudProjectionInputs<'a> {
    pub diagnostics: &'a SettlementDiagnosticsSnapshot,
    pub build_placement: Option<&'a State<BuildPlacementState>>,
    pub field_designation: Option<&'a State<FieldDesignationState>>,
    pub ui_state: Option<&'a UiState>,
    pub settlement: Option<Entity>,
    pub unlock_state: Option<SettlementUnlockState>,
    pub labor_priorities: Option<SettlementLaborPriorities>,
    pub resource_targets: Option<SettlementResourceTargets>,
}

pub struct ManagementHudCatalogs<'a> {
    pub construction_catalog: Option<&'a ConstructionCatalog>,
    pub crop_catalog: Option<&'a CropCatalog>,
    pub recipe_catalog: &'a RecipeCatalog,
    pub resource_catalog: &'a ResourceCatalog,
}

pub fn collect_summary_view(diagnostics: &SettlementDiagnosticsSnapshot) -> SettlementSummaryView {
    diagnostics
        .settlement
        .map_or(SettlementSummaryView::NoSettlement, |_| {
            SettlementSummaryView::Settlement {
                population: diagnostics.population,
                simulation_speed: diagnostics.simulation_speed,
                unlock_count: diagnostics.unlock_count.map_or(
                    SettlementUnlockCountView::Unavailable,
                    SettlementUnlockCountView::Count,
                ),
            }
        })
}

#[cfg(test)]
pub fn build_summary_text(diagnostics: &SettlementDiagnosticsSnapshot) -> String {
    format_summary_text(&collect_summary_view(diagnostics))
}

pub fn collect_stock_summary_view(
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementStockSummaryView {
    diagnostics
        .settlement
        .map_or(SettlementStockSummaryView::NoSettlement, |_| {
            SettlementStockSummaryView::Settlement {
                stock: diagnostics.stock.clone(),
            }
        })
}

pub fn collect_stock_summary_resource_chip_views(
    view: &SettlementStockSummaryView,
) -> Vec<ResourceChipView> {
    let SettlementStockSummaryView::Settlement { stock } = view else {
        return Vec::new();
    };

    stock
        .iter()
        .map(|entry| ResourceChipView {
            resource: entry.resource,
            fallback_policy: ResourceTextFallbackPolicy::SummaryLabel,
            value_text: format!("{}/{}", entry.owned, entry.fetchable_public),
        })
        .collect()
}

#[cfg(test)]
pub fn build_summary_meta_text(diagnostics: &SettlementDiagnosticsSnapshot) -> String {
    format_summary_meta_text(
        &collect_stock_summary_view(diagnostics),
        &crate::gameplay::economy::test_resource_catalog(),
        diagnostics.economy.as_ref().map(|economy| &economy.food),
        diagnostics.exploration.as_ref(),
    )
}

pub fn collect_warning_banner_view(
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> WarningBannerView {
    if diagnostics.settlement.is_none() {
        return WarningBannerView::NoSettlement;
    }

    if diagnostics.alerts.is_empty() {
        return WarningBannerView::Stable;
    }

    WarningBannerView::Warnings {
        alerts: diagnostics.alerts.clone(),
    }
}

#[cfg(test)]
pub fn build_warning_banner_view(diagnostics: &SettlementDiagnosticsSnapshot) -> WarningBannerView {
    collect_warning_banner_view(diagnostics)
}

pub fn collect_build_hud_context(
    build_placement: Option<&State<BuildPlacementState>>,
    field_designation: Option<&State<FieldDesignationState>>,
    ui_state: Option<&UiState>,
    unlock_state: Option<SettlementUnlockState>,
    settlement: Option<Entity>,
) -> Option<BuildHudContext> {
    let _settlement = settlement?;
    let selected_building = build_placement.and_then(|state| state.get().building());
    let selected_crop = field_designation.and_then(|state| state.get().crop());
    let build_preview_hover = ui_state
        .map(|state| state.build_preview_hover.clone())
        .unwrap_or(BuildPreviewHoverState::Inactive);

    Some(BuildHudContext {
        unlock_state,
        selected_building,
        selected_crop,
        build_preview_hover,
    })
}

pub fn collect_build_status_view(
    ctx: Option<&BuildHudContext>,
    construction_catalog: Option<&ConstructionCatalog>,
) -> BuildStatusView {
    let Some(ctx) = ctx else {
        return BuildStatusView {
            prompt: BuildStatusPrompt::NoSettlement,
        };
    };

    let Some(unlocks) = ctx.unlock_state.as_ref() else {
        return BuildStatusView {
            prompt: BuildStatusPrompt::UnlockStateUnavailable,
        };
    };
    let Some(construction_catalog) = construction_catalog else {
        return BuildStatusView {
            prompt: BuildStatusPrompt::NoSettlement,
        };
    };

    let prompt = ctx.selected_building.clone().map_or_else(
        || {
            let available = unlocked_buildings(construction_catalog, unlocks).count();
            if available == 0 {
                recommended_unlock_definition(unlocks).map_or(
                    BuildStatusPrompt::NoUnlockedBuildings,
                    |unlock| BuildStatusPrompt::UnlockForBuildings {
                        unlock_label: compact_unlock_label(unlock_from_definition(unlock)),
                        buildings: unlock
                            .buildings
                            .iter()
                            .map(|building| {
                                compact_building_label(
                                    construction_catalog,
                                    &BuildingContentId::from(building.clone()),
                                )
                            })
                            .collect(),
                    },
                )
            } else {
                BuildStatusPrompt::PickBuilding
            }
        },
        |building| {
            let label = building_label(construction_catalog, &building);
            match ctx.build_preview_hover.validation() {
                Some(Ok(_)) => BuildStatusPrompt::PlacementValid {
                    building_label: label,
                },
                Some(Err(reason)) => BuildStatusPrompt::PlacementInvalid {
                    building_label: label,
                    reason: reason.clone(),
                },
                None => BuildStatusPrompt::PlaceOnWalkableGround {
                    building_label: label,
                },
            }
        },
    );

    BuildStatusView { prompt }
}

pub fn collect_action_flow_view(
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementActionFlowView {
    let idle_workers = diagnostics
        .alert_context
        .map_or(0, |context| context.idle_workers);

    diagnostics
        .settlement
        .map_or(SettlementActionFlowView::NoSettlement, |_| {
            SettlementActionFlowView::Settlement {
                idle_workers,
                actionable_jobs: diagnostics.job_flow.actionable,
                blocked_jobs: diagnostics.blocked_jobs.total,
                queued_builds: diagnostics.queued_builds,
                attention: diagnostics.alerts.first().cloned().map_or(
                    SettlementActionFlowAttentionView::Stable,
                    SettlementActionFlowAttentionView::Alert,
                ),
            }
        })
}

pub fn collect_unlock_status_view(
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementUnlockStatusView {
    if diagnostics.settlement.is_none() {
        return SettlementUnlockStatusView::NoSettlement;
    }

    if diagnostics.unlock_count.is_none() {
        return SettlementUnlockStatusView::UnlockStateUnavailable;
    }

    diagnostics.recommended_unlock.clone().map_or(
        SettlementUnlockStatusView::AllVisibleStarterUnlocksLive,
        SettlementUnlockStatusView::Recommended,
    )
}

pub fn collect_priority_summary_view(
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementPrioritySummaryView {
    if diagnostics.settlement.is_none() {
        return SettlementPrioritySummaryView::NoSettlement;
    }

    let Some(priority_entries) = diagnostics.labor_priorities.as_ref() else {
        return SettlementPrioritySummaryView::Unavailable;
    };
    if priority_entries.is_empty() {
        return SettlementPrioritySummaryView::Empty;
    }

    SettlementPrioritySummaryView::Entries(priority_entries.clone())
}

#[cfg(test)]
pub fn build_priority_summary_text(diagnostics: &SettlementDiagnosticsSnapshot) -> String {
    format_priority_summary_text(&collect_priority_summary_view(diagnostics))
}

pub fn collect_target_summary_view(
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementTargetSummaryView {
    if diagnostics.settlement.is_none() {
        return SettlementTargetSummaryView::NoSettlement;
    }

    diagnostics.economy.clone().map_or(
        SettlementTargetSummaryView::Unavailable,
        SettlementTargetSummaryView::Economy,
    )
}

pub fn collect_unlock_card_view(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: Option<&ConstructionCatalog>,
    definition: &UnlockDefinition,
    posture: UnlockCardPosture,
) -> UnlockCardView {
    let payload = collect_unlock_payload_view(recipe_catalog, construction_catalog, definition);
    let state = match posture {
        UnlockCardPosture::Blocked => UnlockCardState::Blocked {
            prerequisites: unlock_prerequisites(definition),
        },
        UnlockCardPosture::Open => UnlockCardState::Open,
        UnlockCardPosture::Recommended => UnlockCardState::Recommended,
        UnlockCardPosture::Live => UnlockCardState::Live,
    };

    UnlockCardView { payload, state }
}

pub const fn unlock_card_posture(
    unlocked: bool,
    recommended: bool,
    available: bool,
) -> UnlockCardPosture {
    if unlocked {
        UnlockCardPosture::Live
    } else if !available {
        UnlockCardPosture::Blocked
    } else if recommended {
        UnlockCardPosture::Recommended
    } else {
        UnlockCardPosture::Open
    }
}

pub fn unlock_prerequisites(definition: &UnlockDefinition) -> Vec<Unlock> {
    definition.prerequisites.to_vec()
}

pub fn collect_build_card_view(
    building: crate::gameplay::construction::prelude::BuildingContentId,
    construction_catalog: &crate::gameplay::construction::prelude::ConstructionCatalog,
    state: BuildCardState,
) -> BuildCardView {
    BuildCardView {
        materials: construction_catalog
            .material_requirements_for_id(&building)
            .map(|requirements| requirements.costs().to_vec())
            .unwrap_or_default(),
        state,
    }
}

pub fn build_card_state(
    building: crate::gameplay::construction::prelude::BuildingContentId,
    construction_catalog: &ConstructionCatalog,
    unlocked: bool,
    selected: bool,
) -> BuildCardState {
    if selected {
        BuildCardState::Placing
    } else if unlocked {
        BuildCardState::Ready
    } else if let Some(unlock) = construction_catalog
        .definition(&building)
        .and_then(|definition| definition.unlock.clone())
    {
        BuildCardState::Locked(BuildCardLockedState::RequiresUnlock(unlock))
    } else {
        BuildCardState::Locked(BuildCardLockedState::Unavailable)
    }
}

pub fn compact_building_label(
    construction_catalog: &ConstructionCatalog,
    building: &crate::gameplay::construction::prelude::BuildingContentId,
) -> String {
    construction_catalog.definition(building).map_or_else(
        || format!("missing building content `{}`", building.as_ref()),
        |definition| definition.compact_label.to_string(),
    )
}

pub fn building_label(
    construction_catalog: &ConstructionCatalog,
    building: &crate::gameplay::construction::prelude::BuildingContentId,
) -> String {
    construction_catalog.definition(building).map_or_else(
        || format!("Missing building content `{}`", building.as_ref()),
        |definition| definition.label.to_string(),
    )
}

pub fn compact_unlock_label(unlock: impl Into<Unlock>) -> &'static str {
    unlock_compact_label(unlock)
}

pub fn resource_summary_label(resource: ResourceId, resource_catalog: &ResourceCatalog) -> &str {
    resource_catalog.summary_label(resource)
}

pub fn format_summary_text(view: &SettlementSummaryView) -> String {
    match view {
        SettlementSummaryView::NoSettlement => "No settlement loaded.".to_string(),
        SettlementSummaryView::Settlement {
            population,
            simulation_speed: _,
            unlock_count: _,
        } => {
            format!(
                "{} villagers | Men: {} Women: {} | Boys: {} Girls: {}",
                population.total,
                population.adult_males,
                population.adult_females,
                population.child_males,
                population.child_females,
            )
        }
    }
}

pub fn format_tech_title_text(view: &SettlementSummaryView) -> String {
    let total_unlocks = all_unlock_definitions().count();

    match view {
        SettlementSummaryView::NoSettlement => "Tech  [T / Esc]".to_string(),
        SettlementSummaryView::Settlement { unlock_count, .. } => {
            let count_label = match unlock_count {
                SettlementUnlockCountView::Unavailable => format!("-/{total_unlocks}"),
                SettlementUnlockCountView::Count(count) => format!("{count}/{total_unlocks}"),
            };
            format!("Tech {count_label}  [T / Esc]")
        }
    }
}

pub fn format_simulation_speed_text(
    simulation_speed: super::diagnostics::SimulationSpeedDiagnostics,
) -> String {
    if simulation_speed.paused {
        return "||".to_string();
    }

    if simulation_speed.relative_speed.fract().abs() < f32::EPSILON {
        format!("{:.0}x", simulation_speed.relative_speed)
    } else {
        format!("{:.1}x", simulation_speed.relative_speed)
    }
}

pub fn format_summary_meta_text(
    view: &SettlementStockSummaryView,
    resource_catalog: &ResourceCatalog,
    food: Option<&SettlementFoodCoverageView>,
    exploration: Option<&ExplorationProgressView>,
) -> String {
    if matches!(view, SettlementStockSummaryView::NoSettlement)
        && food.is_none()
        && exploration.is_none()
    {
        return String::new();
    }

    let food_status = food.and_then(|food| format_food_status_summary(food, resource_catalog));
    let exploration_status = exploration.map(format_exploration_status_summary);
    let stock = collect_stock_summary_resource_chip_views(view);
    let stock_text = if stock.is_empty() {
        "Stock (owned/fetchable): no resources available right now.".to_string()
    } else {
        let stock = stock
            .iter()
            .map(|entry| format_resource_chip_fallback_text(entry, resource_catalog))
            .collect::<Vec<_>>()
            .join("  |  ");
        format!("Stock (owned/fetchable): {stock}")
    };

    [Some(stock_text), food_status, exploration_status]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("  |  ")
}

fn format_food_status_summary(
    view: &SettlementFoodCoverageView,
    resource_catalog: &ResourceCatalog,
) -> Option<String> {
    let SettlementFoodCoverageView::Coverage(food) = view else {
        return None;
    };

    let mut summary = format!(
        "Food: Ready {}/{}; Stable {}/{}",
        food.fetchable_ready_owned,
        food.ready_target,
        food.fetchable_stable_ready_owned,
        food.stable_target
    );
    if food.stranded_output_ready_owned > 0 {
        let _ = write!(summary, "; Output {}", food.stranded_output_ready_owned);
    }
    if food.pending_ready_to_unload_owned > 0 {
        let _ = write!(summary, "; Pending {}", food.pending_ready_to_unload_owned);
    }
    if food.practical_stable_convertible_meal_value > 0 {
        let _ = write!(
            summary,
            "; Potential {}",
            food.practical_stable_convertible_meal_value
        );
    }
    if food.emergency_owned > 0 {
        let _ = write!(summary, "; Emergency {}", food.emergency_owned);
    }
    if let Some(blocker) = food.blocker {
        let _ = write!(
            summary,
            "; Next {}",
            format_food_blocker(blocker, resource_catalog)
        );
    }
    Some(summary)
}

fn format_exploration_status_summary(view: &ExplorationProgressView) -> String {
    format!(
        "Explore: {}/{} discovered; Visible {}",
        view.discovered_cells, view.total_cells, view.visible_cells
    )
}

pub fn format_resource_chip_fallback_text(
    view: &ResourceChipView,
    resource_catalog: &ResourceCatalog,
) -> String {
    let label = view.fallback_policy.text(view.resource, resource_catalog);
    if view.value_text.is_empty() {
        label.to_string()
    } else {
        format!("{label} {}", view.value_text)
    }
}

pub fn format_warning_banner_text(view: &WarningBannerView) -> String {
    match view {
        WarningBannerView::NoSettlement => "No warnings available.".to_string(),
        WarningBannerView::Stable => "Stable: food, storage, and work look good.".to_string(),
        WarningBannerView::Warnings { alerts } => {
            let mut warning_lines = alerts
                .iter()
                .map(|alert| alert.message.clone())
                .collect::<Vec<_>>();
            let hidden_count = warning_lines.len().saturating_sub(2);
            warning_lines.truncate(2);
            let mut warning_summary = warning_lines.join("  |  ");
            if hidden_count > 0 {
                let _ = write!(warning_summary, "  |  +{hidden_count} more");
            }
            warning_summary
        }
    }
}

pub fn describe_placement_failure(reason: &BuildingPlacementValidationError) -> String {
    match reason {
        BuildingPlacementValidationError::Content(ConstructionContentError::UnknownBuilding {
            ..
        }) => "building is not in the construction catalog".to_string(),
        BuildingPlacementValidationError::Policy(
            BuildingPlacementPolicyError::LockedForSettlement,
        ) => "building is not unlocked for this settlement".to_string(),
        BuildingPlacementValidationError::Geometry(PlacementFailureReason::OutOfBounds) => {
            "placement is outside the handcrafted map".to_string()
        }
        BuildingPlacementValidationError::Geometry(PlacementFailureReason::BlockedByTerrain(
            terrain,
        )) => format!(
            "blocked by {}",
            crate::gameplay::world::TerrainRegistry::shared().placement_label(*terrain)
        ),
        BuildingPlacementValidationError::Geometry(PlacementFailureReason::BlockedByBuilding) => {
            "blocked by an existing building".to_string()
        }
        BuildingPlacementValidationError::Geometry(
            PlacementFailureReason::BlockedByConstructionSite,
        ) => "blocked by another construction site".to_string(),
        BuildingPlacementValidationError::Geometry(
            PlacementFailureReason::BlockedByResourceNode,
        ) => "blocked by a resource node".to_string(),
        BuildingPlacementValidationError::Geometry(
            PlacementFailureReason::NoReachableInteractionFringe,
        ) => "nobody can reach the edge of this footprint".to_string(),
    }
}

pub fn format_build_status_text(view: &BuildStatusView) -> String {
    match &view.prompt {
        BuildStatusPrompt::NoSettlement => "No settlement available.".to_string(),
        BuildStatusPrompt::UnlockStateUnavailable => "No settlement unlock state.".to_string(),
        BuildStatusPrompt::NoUnlockedBuildings => "No unlocked buildings yet.".to_string(),
        BuildStatusPrompt::UnlockForBuildings {
            unlock_label,
            buildings,
        } => {
            format!("Next: unlock {unlock_label} for {}.", buildings.join(", "))
        }
        BuildStatusPrompt::PickBuilding => "Pick a building, then click open ground.".to_string(),
        BuildStatusPrompt::PlaceOnWalkableGround { building_label } => {
            format!("{building_label}: move over walkable ground.")
        }
        BuildStatusPrompt::PlacementValid { building_label } => {
            format!("{building_label}: placement valid. Click to place.")
        }
        BuildStatusPrompt::PlacementInvalid {
            building_label,
            reason,
        } => format!("{building_label}: {}", describe_placement_failure(reason)),
    }
}

pub fn format_action_flow_text(view: &SettlementActionFlowView) -> String {
    match view {
        SettlementActionFlowView::NoSettlement => String::new(),
        SettlementActionFlowView::Settlement {
            idle_workers,
            actionable_jobs,
            blocked_jobs,
            queued_builds,
            attention,
        } => {
            let lead_alert = match attention {
                SettlementActionFlowAttentionView::Stable => "No urgent blockers.".to_string(),
                SettlementActionFlowAttentionView::Alert(alert) => alert.message.clone(),
            };

            format!(
                "{idle_workers} idle  |  {actionable_jobs} actionable  |  {blocked_jobs} blocked  |  {queued_builds} queued. {lead_alert}"
            )
        }
    }
}

pub fn format_unlock_status_text(view: &SettlementUnlockStatusView) -> String {
    match view {
        SettlementUnlockStatusView::NoSettlement => String::new(),
        SettlementUnlockStatusView::UnlockStateUnavailable => {
            "Unlock state unavailable.".to_string()
        }
        SettlementUnlockStatusView::AllVisibleStarterUnlocksLive => {
            "All visible starter unlocks are already live.".to_string()
        }
        SettlementUnlockStatusView::Recommended(definition) => format!(
            "First unlock: {}. {}.",
            compact_unlock_label(definition.key.clone()),
            format_unlock_payload(&definition.payload)
        ),
    }
}

pub fn format_priority_summary_text(view: &SettlementPrioritySummaryView) -> String {
    match view {
        SettlementPrioritySummaryView::NoSettlement => String::new(),
        SettlementPrioritySummaryView::Unavailable => "Labor priorities unavailable.".to_string(),
        SettlementPrioritySummaryView::Empty => "No labor priorities configured.".to_string(),
        SettlementPrioritySummaryView::Entries(priority_entries) => {
            let &(lowest_category, lowest_priority) = priority_entries.first().unwrap();
            let &(highest_category, highest_priority) = priority_entries.last().unwrap();

            if highest_priority == lowest_priority {
                format!("Balanced: every work category is set to {highest_priority}.")
            } else {
                format!(
                    "Lead: {} {highest_priority}. Lowest: {} {lowest_priority}.",
                    highest_category.label(),
                    lowest_category.label()
                )
            }
        }
    }
}

pub fn format_tenths(value: u32) -> String {
    format!("{}.{}", value / 10, value % 10)
}

pub const fn format_storage_constraint(constraint: StorageConstraint) -> &'static str {
    match constraint {
        StorageConstraint::NoPublicStorage => "no public storage",
        StorageConstraint::PublicStorageFull => "storage full",
    }
}

pub fn describe_resource_source_blocker(
    resource: ResourceId,
    blocker: ResourceNodeBlocker,
    resource_catalog: &ResourceCatalog,
) -> String {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    match blocker {
        ResourceNodeBlocker::Depleted => {
            if taxonomy_queries.is_food_source(resource_catalog, resource) {
                "food sources depleted".to_string()
            } else {
                "all known sources depleted".to_string()
            }
        }
        ResourceNodeBlocker::Regrowing => {
            if taxonomy_queries.is_food_source(resource_catalog, resource) {
                "food sources regrowing".to_string()
            } else {
                "sources regrowing".to_string()
            }
        }
        ResourceNodeBlocker::OutOfSeason => {
            if taxonomy_queries.is_food_source(resource_catalog, resource) {
                "food sources out of season".to_string()
            } else {
                "sources out of season".to_string()
            }
        }
        ResourceNodeBlocker::NoReachableApproach => "all known sources unreachable".to_string(),
        ResourceNodeBlocker::NoReachableBank => "no reachable fishing bank".to_string(),
        ResourceNodeBlocker::Occupied => "all interaction cells occupied".to_string(),
    }
}

fn describe_food_source_blocker(blocker: ResourceNodeBlocker) -> String {
    match blocker {
        ResourceNodeBlocker::Depleted => "food providers depleted".to_string(),
        ResourceNodeBlocker::Regrowing => "food providers regrowing".to_string(),
        ResourceNodeBlocker::OutOfSeason => "food providers out of season".to_string(),
        ResourceNodeBlocker::NoReachableApproach => "all known providers unreachable".to_string(),
        ResourceNodeBlocker::NoReachableBank => "no reachable fishing bank".to_string(),
        ResourceNodeBlocker::Occupied => "all interaction cells occupied".to_string(),
    }
}

pub fn format_food_blocker(blocker: FoodBlocker, resource_catalog: &ResourceCatalog) -> String {
    match blocker {
        FoodBlocker::Storage(constraint) => format_storage_constraint(constraint).into(),
        FoodBlocker::ReadyMealsBlocked(blocker) => format_ready_meal_access_blocker(blocker),
        FoodBlocker::Conversion(blocker) => {
            format_food_conversion_blocker(blocker, resource_catalog)
        }
        FoodBlocker::NoKnownFoodSources => "no known food providers".to_string(),
        FoodBlocker::Blocked(blocker) => describe_food_source_blocker(blocker),
    }
}

fn format_ready_meal_access_blocker(blocker: ReadyMealAccessBlocker) -> String {
    match (
        blocker.storage,
        blocker.pending_ready_to_unload_owned > 0,
        blocker.stranded_output_owned > 0,
    ) {
        (Some(StorageConstraint::NoPublicStorage), true, _) => {
            "add public storage to unload ready meals".to_string()
        }
        (Some(StorageConstraint::NoPublicStorage), false, true) => {
            "add public storage for workstation output meals".to_string()
        }
        (Some(StorageConstraint::PublicStorageFull), true, _) => {
            "storage full blocks unloading ready meals".to_string()
        }
        (Some(StorageConstraint::PublicStorageFull), false, true) => {
            "storage full blocks workstation output meals".to_string()
        }
        (None, true, _) => "unload ready meals from workbenches".to_string(),
        (None, false, true) => "haul ready meals from workstation output".to_string(),
        _ => "ready meals blocked at workstations".to_string(),
    }
}

fn format_food_conversion_blocker(
    blocker: FoodConversionBlocker,
    resource_catalog: &ResourceCatalog,
) -> String {
    let resource = resource_catalog.display_label(blocker.source_resource);
    match blocker.kind {
        FoodConversionBlockerKind::ProcessingReady => {
            format!("{resource} ready for food processing")
        }
        FoodConversionBlockerKind::LockedRecipe => {
            format!("{resource} conversion locked behind progression")
        }
        FoodConversionBlockerKind::MissingWorkstation => {
            format!("no food workstation to process {resource}")
        }
        FoodConversionBlockerKind::InactiveWorkstation => {
            format!("{resource} processing blocked at workstation")
        }
        FoodConversionBlockerKind::WorkerCapabilityRequired => {
            format!("{resource} needs recipe-capable worker")
        }
        FoodConversionBlockerKind::ProtectedSeedStock => {
            format!("{resource} seed reserve protected")
        }
        FoodConversionBlockerKind::OutputBlocked => {
            format!("{resource} processing output blocked")
        }
        FoodConversionBlockerKind::NoMealValueOutput => {
            format!("{resource} chain yields no meal value")
        }
        FoodConversionBlockerKind::MissingInput => {
            format!("{resource} processing missing upstream input")
        }
        FoodConversionBlockerKind::MissingRecipeChain => {
            format!("no viable meal chain for {resource}")
        }
        FoodConversionBlockerKind::AmbiguousChain => {
            format!("ambiguous meal chain for {resource}")
        }
        FoodConversionBlockerKind::CyclicChain => {
            format!("cyclic meal chain for {resource}")
        }
    }
}

pub fn format_unlock_card_text(view: &UnlockCardView) -> String {
    match &view.state {
        UnlockCardState::Blocked { prerequisites } => {
            format!(
                "{} ({})",
                format_unlock_payload(&view.payload),
                format_unlock_prerequisites(prerequisites)
            )
        }
        UnlockCardState::Open => {
            format!("{} (Open)", format_unlock_payload(&view.payload))
        }
        UnlockCardState::Recommended => {
            format!("{} (First)", format_unlock_payload(&view.payload))
        }
        UnlockCardState::Live => {
            format!("{} (Live)", format_unlock_payload(&view.payload))
        }
    }
}

pub fn build_card_state_label(state: &BuildCardState) -> &'static str {
    match state {
        BuildCardState::Locked(BuildCardLockedState::RequiresUnlock(_)) => "Needs Unlock",
        BuildCardState::Locked(BuildCardLockedState::Unavailable) => "Locked",
        BuildCardState::Ready => "Ready",
        BuildCardState::Placing => "Placing",
    }
}

pub fn build_card_state_text(state: &BuildCardState) -> String {
    match state {
        BuildCardState::Locked(BuildCardLockedState::RequiresUnlock(unlock)) => {
            format!("Needs {}", compact_unlock_label(unlock))
        }
        BuildCardState::Locked(BuildCardLockedState::Unavailable) => "Locked".to_string(),
        BuildCardState::Ready => "Ready".to_string(),
        BuildCardState::Placing => "Placing".to_string(),
    }
}

pub fn collect_management_hud_projection(
    inputs: ManagementHudProjectionInputs<'_>,
    catalogs: ManagementHudCatalogs<'_>,
) -> ManagementHudProjection {
    let build_ctx = collect_build_hud_context(
        inputs.build_placement,
        inputs.field_designation,
        inputs.ui_state,
        inputs.unlock_state,
        inputs.settlement,
    );
    let mut projection = ManagementHudProjection::default();
    projection.refresh_action_bindings(
        build_ctx.as_ref(),
        catalogs.construction_catalog,
        catalogs.crop_catalog,
        catalogs.recipe_catalog,
    );
    projection.refresh_adjustment_values(inputs.labor_priorities, inputs.resource_targets);
    projection.refresh_summary_views(inputs.diagnostics);
    projection
}

pub fn collect_ui_hud_text_bindings(
    diagnostics: &SettlementDiagnosticsSnapshot,
    game_time: &GameTime,
    resource_catalog: &ResourceCatalog,
    management: &ManagementHudProjection,
) -> UiHudTextBindings {
    let summary = collect_summary_view(diagnostics);
    let stock = collect_stock_summary_view(diagnostics);
    let warning = collect_warning_banner_view(diagnostics);

    UiHudTextBindings {
        summary: format_summary_text(&summary),
        summary_meta: format_summary_meta_text(
            &stock,
            resource_catalog,
            diagnostics.economy.as_ref().map(|economy| &economy.food),
            diagnostics.exploration.as_ref(),
        ),
        warning: format_warning_banner_text(&warning),
        season_current: game_time.format_date(),
        simulation_speed: format_simulation_speed_text(diagnostics.simulation_speed),
        build_status: format_build_status_text(&management.build_status),
        field_summary: format_field_summary_text(
            management.field_summary.as_ref(),
            resource_catalog,
        ),
        tech_title: format_tech_title_text(&summary),
        unlock_status: format_unlock_status_text(&management.unlock_status),
        priority_summary: format_priority_summary_text(&management.priority_summary),
    }
}

pub fn format_field_summary_text(
    view: Option<&SettlementFarmingDiagnostics>,
    resource_catalog: &ResourceCatalog,
) -> String {
    let Some(view) = view else {
        return "Fields: no settlement farming data.".to_string();
    };

    if view.active_fields == 0 {
        return "Fields: none designated. Start a cultivated barley field below.".to_string();
    }

    let crop_mix = view
        .crop_mix
        .iter()
        .map(|entry| format!("{} x{}", entry.label, entry.field_count))
        .collect::<Vec<_>>()
        .join(", ");
    let stages = view
        .stage_counts
        .iter()
        .map(|entry| format!("{} {}", entry.field_count, entry.stage))
        .collect::<Vec<_>>()
        .join(", ");
    let next_work = if view.next_work.is_empty() {
        "idle".to_string()
    } else {
        view.next_work
            .iter()
            .map(|entry| format!("{} {}", entry.field_count, entry.step.diagnostic_label()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let seed_line = if view.seed_demand.is_empty() {
        "Seeds: covered".to_string()
    } else {
        let entries = view
            .seed_demand
            .iter()
            .filter(|entry| entry.required_amount > 0)
            .map(|entry| {
                let label = resource_catalog.summary_label(entry.resource);
                if entry.outstanding_amount > 0 {
                    format!(
                        "{} {} short ({} public, {} food-held)",
                        label,
                        entry.outstanding_amount,
                        entry.public_amount,
                        entry.food_protected_amount
                    )
                } else {
                    format!(
                        "{} {} ready ({} reserved)",
                        label, entry.required_amount, entry.reserved_amount
                    )
                }
            })
            .collect::<Vec<_>>();
        if entries.is_empty() {
            "Seeds: covered".to_string()
        } else {
            format!("Seeds: {}", entries.join(", "))
        }
    };
    let planning = &view.field_work_planning;
    let planning_line = format!(
        "Planning: {} source cells, {} ready, {} blocked, {}, live jobs {}",
        planning.source_cell_count,
        planning.actionable_rows,
        planning.blocked_rows,
        if planning.dirty { "dirty" } else { "clean" },
        if planning.live_job_match {
            "aligned"
        } else {
            "drifted"
        }
    );

    format!(
        "Fields: {} active, {} harvest-ready.\nCrops: {}\nStages: {}\nNext: {}\n{}\n{}",
        view.active_fields,
        view.harvest_ready_fields,
        crop_mix,
        stages,
        next_work,
        seed_line,
        planning_line,
    )
}

fn collect_management_action_bindings(
    build_ctx: Option<&BuildHudContext>,
    construction_catalog: Option<&ConstructionCatalog>,
    crop_catalog: Option<&CropCatalog>,
    recipe_catalog: &RecipeCatalog,
) -> HashMap<ManagementActionId, ManagementActionBindingValue> {
    let unlocks = build_ctx
        .and_then(|ctx| ctx.unlock_state.as_ref())
        .cloned()
        .unwrap_or_default();
    let recommended_unlock = recommended_unlock_definition(&unlocks).map(unlock_from_definition);
    let unlocked_buildings: Vec<BuildingContentId> = build_ctx
        .and_then(|ctx| construction_catalog.map(|catalog| ctx.unlocked_buildings(catalog)))
        .unwrap_or_default();
    let selected_building = build_ctx.and_then(|ctx| ctx.selected_building.clone());
    let selected_crop = build_ctx.and_then(|ctx| ctx.selected_crop);

    let mut actions = construction_catalog
        .map(|construction_catalog| {
            construction_catalog
                .entries()
                .map(|entry| entry.id().clone())
                .map(|building| {
                    let unlocked = unlocked_buildings.contains(&building);
                    let state = build_card_state(
                        building.clone(),
                        construction_catalog,
                        unlocked,
                        Some(building.clone()) == selected_building,
                    );
                    let view = collect_build_card_view(
                        building.clone(),
                        construction_catalog,
                        state.clone(),
                    );
                    let text = format!(
                        "{}\n{}",
                        building_label(construction_catalog, &building),
                        build_card_state_text(&view.state)
                    );
                    let tone = match state {
                        BuildCardState::Locked(_) => HudActionTone::Disabled,
                        BuildCardState::Placing => HudActionTone::Active,
                        BuildCardState::Ready => HudActionTone::Neutral,
                    };
                    (
                        management_build_action_id(&building),
                        ManagementActionBindingValue { text, tone },
                    )
                })
                .collect::<HashMap<_, _>>()
        })
        .unwrap_or_default();

    actions.extend(
        crop_catalog
            .map(|crop_catalog| {
                crop_catalog
                    .entries()
                    .map(|(crop, definition)| {
                        let crop_key = crop_catalog
                            .key(crop)
                            .expect("crop catalog entries must expose their authored key");
                        let unlocked = is_crop_unlocked(crop_catalog, &unlocks, crop);
                        let text = if unlocked {
                            definition.field_label.to_string()
                        } else {
                            let unlock = definition
                                .unlock
                                .as_ref()
                                .expect("locked crops should declare an unlock");
                            format!(
                                "{}\nNeeds {}",
                                definition.field_label,
                                unlock_compact_label(unlock)
                            )
                        };
                        let tone = if build_ctx.is_none() || !unlocked {
                            HudActionTone::Disabled
                        } else if Some(crop) == selected_crop {
                            HudActionTone::Active
                        } else {
                            HudActionTone::Neutral
                        };
                        (
                            management_field_designation_action_id(crop_key),
                            ManagementActionBindingValue { text, tone },
                        )
                    })
                    .collect::<HashMap<_, _>>()
            })
            .unwrap_or_default(),
    );

    actions.extend(all_unlock_definitions().map(|definition| {
        let unlock = unlock_from_definition(definition);
        let posture = unlock_card_posture(
            unlocks.is_unlocked(&unlock),
            Some(unlock.clone()) == recommended_unlock,
            unlock_prerequisites_met(&unlocks, &unlock),
        );
        let view =
            collect_unlock_card_view(recipe_catalog, construction_catalog, definition, posture);
        let text = construction_catalog.map_or_else(
            || definition.label.to_string(),
            |_construction_catalog| {
                format!("{}\n{}", definition.label, format_unlock_card_text(&view))
            },
        );
        let tone = match posture {
            UnlockCardPosture::Live => HudActionTone::Completed,
            UnlockCardPosture::Blocked => HudActionTone::Disabled,
            UnlockCardPosture::Recommended => HudActionTone::Recommended,
            UnlockCardPosture::Open => HudActionTone::Neutral,
        };
        (
            management_unlock_action_id(unlock),
            ManagementActionBindingValue { text, tone },
        )
    }));

    actions
}

fn format_unlock_payload(view: &UnlockPayloadView) -> String {
    let buildings = view.buildings.to_vec();
    let recipes = view.recipes.to_vec();

    match (buildings.is_empty(), recipes.is_empty()) {
        (false, true) => format!("Adds {}", buildings.join(", ")),
        (true, false) => format!("Adds {}", recipes.join(", ")),
        (false, false) => format!("Adds {} + {}", buildings.join(", "), recipes.join(", ")),
        (true, true) => "No payload".to_string(),
    }
}

fn format_unlock_prerequisites(prerequisites: &[Unlock]) -> String {
    let labels = prerequisites
        .iter()
        .map(|unlock| compact_unlock_label(unlock.clone()))
        .collect::<Vec<_>>();

    match labels.as_slice() {
        [] => "Open".to_string(),
        [label] => format!("Needs {label}"),
        _ => format!("Needs {}", labels.join(" + ")),
    }
}

pub fn format_resource_source_availability(
    view: ResourceSourceAvailabilityView,
    resource_catalog: &ResourceCatalog,
) -> String {
    match view.availability {
        ResourceSourceAvailability::StorageBlocked(constraint) => {
            format_storage_constraint(constraint).to_string()
        }
        ResourceSourceAvailability::NoKnownSources => "no known sources".to_string(),
        ResourceSourceAvailability::ReadySourcesAvailable => "ready sources available".to_string(),
        ResourceSourceAvailability::WaitingOnSourceAccess => "waiting on source access".to_string(),
        ResourceSourceAvailability::Blocked(blocker) => {
            describe_resource_source_blocker(view.resource, blocker, resource_catalog)
        }
    }
}

fn format_structure_required_status(
    building: crate::gameplay::construction::prelude::BuildingContentId,
    availability: StructureAvailability,
    construction_catalog: &ConstructionCatalog,
) -> String {
    if construction_catalog.definition(&building).is_none() {
        return format!("missing building content `{}`", building.as_ref());
    }

    match (building, availability) {
        (building, StructureAvailability::SiteOnly) if building.as_str() == "campfire" => {
            "campfire under construction".to_string()
        }
        (building, StructureAvailability::Missing) if building.as_str() == "campfire" => {
            "no campfire".to_string()
        }
        (building, StructureAvailability::SiteOnly) if building.as_str() == "crafters_hut" => {
            "crafter hut under construction".to_string()
        }
        (building, StructureAvailability::Missing) if building.as_str() == "crafters_hut" => {
            "no crafter hut".to_string()
        }
        (building, StructureAvailability::SiteOnly) => {
            let label = compact_building_label(construction_catalog, &building);
            format!("{label} under construction")
        }
        (building, StructureAvailability::Missing) => {
            let label = compact_building_label(construction_catalog, &building);
            format!("no {}", label.to_lowercase())
        }
        (_building, StructureAvailability::NotRequired | StructureAvailability::Built) => {
            unreachable!("structure-required statuses should only carry missing structure states")
        }
    }
}

fn format_recipe_work_in_progress(
    execution_context: RecipeExecutionContext,
    label: &str,
) -> String {
    if execution_context == RecipeExecutionContext::Portable {
        "handcraft in progress".to_string()
    } else if label.contains("awaiting")
        || label.contains("blocked")
        || label.contains("full")
        || label.contains("ready to")
        || label.contains("in progress")
    {
        label.to_string()
    } else {
        format!("{label} work in progress")
    }
}

pub fn format_recipe_support_status(
    status: &RecipeSupportStatus,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> String {
    match status {
        RecipeSupportStatus::StorageBlocked(constraint) => {
            format_storage_constraint(*constraint).to_string()
        }
        RecipeSupportStatus::UnlockStateMissing => "unlock state missing".to_string(),
        RecipeSupportStatus::UnlockRequired(text) => text.to_string(),
        RecipeSupportStatus::WorkerCapabilityRequired => "needs recipe-capable worker".to_string(),
        RecipeSupportStatus::StructureRequired {
            building,
            availability,
        } => {
            format_structure_required_status(building.clone(), *availability, construction_catalog)
        }
        RecipeSupportStatus::WorkInProgress {
            execution_context,
            label,
        } => format_recipe_work_in_progress(*execution_context, label),
        RecipeSupportStatus::OutputReady(text) => text.to_string(),
        RecipeSupportStatus::MissingInput {
            resource,
            availability,
        } => {
            if availability.availability == ResourceSourceAvailability::ReadySourcesAvailable {
                format!(
                    "needs {}",
                    resource_summary_label(*resource, resource_catalog).to_lowercase()
                )
            } else {
                format!(
                    "needs {} ({})",
                    resource_summary_label(*resource, resource_catalog).to_lowercase(),
                    format_resource_source_availability(*availability, resource_catalog)
                )
            }
        }
        RecipeSupportStatus::Ready(text) => text.to_string(),
        RecipeSupportStatus::RawFoodInStorage => "raw food in storage".to_string(),
        RecipeSupportStatus::UpstreamAvailability(availability) => {
            if availability.availability == ResourceSourceAvailability::ReadySourcesAvailable {
                "food sources ready".to_string()
            } else {
                format_resource_source_availability(*availability, resource_catalog)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::gameplay::construction::test_construction_catalog;
    use crate::gameplay::economy::test_support::{
        ResourceCatalogAsset, ResourceDefinitionAssetTestExt, resource_asset,
    };
    use crate::gameplay::read_model::diagnostics::{SettlementAlert, SettlementAlertKind};
    use crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world;
    use crate::gameplay::ui::testing::UiHudFixture;
    use crate::gameplay::ui::{BuildPlacementState, UiState};
    use authored_unlock;

    fn multi_provider_fresh_harvest_resource_catalog() -> ResourceCatalog {
        crate::gameplay::economy::ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "mushrooms",
                    "Mushrooms",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
                resource_asset(
                    "apples",
                    "Apples",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
            ],
        })
        .unwrap()
    }

    fn raw_fish() -> ResourceId {
        test_id("raw_fish")
    }

    fn sticks() -> ResourceId {
        test_id("sticks")
    }

    fn alert(message: &str) -> SettlementAlert {
        SettlementAlert {
            kind: SettlementAlertKind::IdleWorkers,
            message: message.to_string(),
        }
    }

    fn resource_availability(
        resource: ResourceId,
        availability: ResourceSourceAvailability,
    ) -> ResourceSourceAvailabilityView {
        ResourceSourceAvailabilityView {
            resource,
            availability,
        }
    }

    fn unlocked_context(unlocks: SettlementUnlockState) -> BuildHudContext {
        BuildHudContext {
            unlock_state: Some(unlocks),
            selected_building: None,
            selected_crop: None,
            build_preview_hover: BuildPreviewHoverState::Inactive,
        }
    }

    #[test]
    fn format_warning_banner_text_truncates_after_two_alerts() {
        let view = WarningBannerView::Warnings {
            alerts: vec![
                alert("Storage full"),
                alert("Idle workers"),
                alert("Winter reserve low"),
                alert("Need more stone"),
            ],
        };

        assert_eq!(
            format_warning_banner_text(&view),
            "Storage full  |  Idle workers  |  +2 more"
        );
    }

    #[test]
    fn format_action_flow_text_separates_actionable_and_blocked_work() {
        let view = SettlementActionFlowView::Settlement {
            idle_workers: 2,
            actionable_jobs: 1,
            blocked_jobs: 3,
            queued_builds: 4,
            attention: SettlementActionFlowAttentionView::Alert(alert(
                "2 idle workers; top blocker: Missing Stone Axe",
            )),
        };

        assert_eq!(
            format_action_flow_text(&view),
            "2 idle  |  1 actionable  |  3 blocked  |  4 queued. 2 idle workers; top blocker: Missing Stone Axe"
        );
    }

    #[test]
    fn format_recipe_support_status_covers_storage_unlock_work_and_input_branches() {
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        let construction_catalog = test_construction_catalog();
        let cases = [
            (
                RecipeSupportStatus::StorageBlocked(StorageConstraint::NoPublicStorage),
                "no public storage",
            ),
            (
                RecipeSupportStatus::UnlockStateMissing,
                "unlock state missing",
            ),
            (
                RecipeSupportStatus::UnlockRequired("unlock Food Prep".to_string()),
                "unlock Food Prep",
            ),
            (
                RecipeSupportStatus::StructureRequired {
                    building: crate::gameplay::construction::prelude::BuildingContentId::from(
                        "campfire",
                    ),
                    availability: StructureAvailability::SiteOnly,
                },
                "campfire under construction",
            ),
            (
                RecipeSupportStatus::WorkInProgress {
                    execution_context: RecipeExecutionContext::Portable,
                    label: String::from("harpoon"),
                },
                "handcraft in progress",
            ),
            (
                RecipeSupportStatus::WorkInProgress {
                    execution_context: RecipeExecutionContext::Workstation,
                    label: String::from("knife"),
                },
                "knife work in progress",
            ),
            (
                RecipeSupportStatus::WorkInProgress {
                    execution_context: RecipeExecutionContext::Workstation,
                    label: String::from("ready to unload"),
                },
                "ready to unload",
            ),
            (
                RecipeSupportStatus::OutputReady(String::from("support tool in storage")),
                "support tool in storage",
            ),
            (
                RecipeSupportStatus::MissingInput {
                    resource: sticks(),
                    availability: resource_availability(
                        sticks(),
                        ResourceSourceAvailability::ReadySourcesAvailable,
                    ),
                },
                "needs sticks",
            ),
            (
                RecipeSupportStatus::MissingInput {
                    resource: sticks(),
                    availability: resource_availability(
                        sticks(),
                        ResourceSourceAvailability::WaitingOnSourceAccess,
                    ),
                },
                "needs sticks (waiting on source access)",
            ),
            (
                RecipeSupportStatus::Ready(String::from("craft to enable hunting")),
                "craft to enable hunting",
            ),
            (
                RecipeSupportStatus::Ready(String::from("hut under construction; handcraft ready")),
                "hut under construction; handcraft ready",
            ),
            (RecipeSupportStatus::RawFoodInStorage, "raw food in storage"),
            (
                RecipeSupportStatus::UpstreamAvailability(resource_availability(
                    raw_fish(),
                    ResourceSourceAvailability::ReadySourcesAvailable,
                )),
                "food sources ready",
            ),
            (
                RecipeSupportStatus::WorkerCapabilityRequired,
                "needs recipe-capable worker",
            ),
            (
                RecipeSupportStatus::UpstreamAvailability(resource_availability(
                    raw_fish(),
                    ResourceSourceAvailability::NoKnownSources,
                )),
                "no known sources",
            ),
        ];

        for (status, expected) in cases {
            assert_eq!(
                format_recipe_support_status(&status, &resource_catalog, &construction_catalog),
                expected
            );
        }
    }

    #[test]
    fn missing_building_content_surfaces_explicit_labels() {
        let construction_catalog = test_construction_catalog();
        let building =
            crate::gameplay::construction::prelude::BuildingContentId::from("mystery_hut");

        assert_eq!(
            building_label(&construction_catalog, &building),
            "Missing building content `mystery_hut`"
        );
        assert_eq!(
            compact_building_label(&construction_catalog, &building),
            "missing building content `mystery_hut`"
        );
        assert_eq!(
            format_structure_required_status(
                building,
                StructureAvailability::Missing,
                &construction_catalog,
            ),
            "missing building content `mystery_hut`"
        );
    }

    #[test]
    fn collect_build_hud_context_returns_none_without_settlement() {
        let build_placement = State::new(BuildPlacementState::Inactive);
        let ui_state = UiState::default();

        assert_eq!(
            collect_build_hud_context(
                Some(&build_placement),
                Some(&State::new(FieldDesignationState::Inactive)),
                Some(&ui_state),
                Some(SettlementUnlockState::default()),
                None,
            ),
            None
        );
    }

    #[test]
    fn collect_build_hud_context_captures_selected_building_and_hover_state() {
        let build_placement = State::new(BuildPlacementState::Active(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
        ));
        let field_designation = State::new(FieldDesignationState::Active(
            CropId::from_authored_key("barley"),
        ));
        let ui_state = UiState {
            selected_entity: None,
            build_preview_hover: BuildPreviewHoverState::Anchored {
                anchor: GridPosition::new(2, 3),
                validation: Err(BuildingPlacementValidationError::Geometry(
                    PlacementFailureReason::BlockedByBuilding,
                )),
            },
            field_designation_preview: crate::gameplay::ui::FieldDesignationPreviewState::Inactive,
        };

        let ctx = collect_build_hud_context(
            Some(&build_placement),
            Some(&field_designation),
            Some(&ui_state),
            Some(SettlementUnlockState::default()),
            Some(Entity::from_bits(1)),
        )
        .expect("settlement context should be collected when a settlement exists");

        assert_eq!(
            ctx.selected_building,
            Some(crate::gameplay::construction::prelude::BuildingContentId::from("hut"))
        );
        assert_eq!(ctx.selected_crop, Some(CropId::from_authored_key("barley")));
        assert_eq!(ctx.build_preview_hover, ui_state.build_preview_hover);
        assert_eq!(ctx.unlock_state, Some(SettlementUnlockState::default()));
    }

    #[test]
    fn build_status_view_returns_no_settlement_when_context_is_absent() {
        assert_eq!(
            collect_build_status_view(None, None).prompt,
            BuildStatusPrompt::NoSettlement
        );
    }

    #[test]
    fn build_status_view_returns_unlock_state_unavailable_when_unlock_state_is_missing() {
        let ctx = BuildHudContext {
            unlock_state: None,
            selected_building: None,
            selected_crop: None,
            build_preview_hover: BuildPreviewHoverState::Inactive,
        };
        let construction_catalog = test_construction_catalog();
        assert_eq!(
            collect_build_status_view(Some(&ctx), Some(&construction_catalog)).prompt,
            BuildStatusPrompt::UnlockStateUnavailable
        );
    }

    #[test]
    fn build_status_view_suggests_unlock_when_no_buildings_are_available() {
        let ctx = unlocked_context(SettlementUnlockState::default());
        let construction_catalog = test_construction_catalog();
        assert!(matches!(
            collect_build_status_view(Some(&ctx), Some(&construction_catalog)).prompt,
            BuildStatusPrompt::UnlockForBuildings { .. }
        ));
    }

    #[test]
    fn build_status_view_prompts_pick_building_when_any_building_is_unlocked() {
        let mut unlocks = SettlementUnlockState::default();
        apply_unlock(&mut unlocks, authored_unlock("basic_shelter"));
        let ctx = unlocked_context(unlocks);
        let construction_catalog = test_construction_catalog();
        assert_eq!(
            collect_build_status_view(Some(&ctx), Some(&construction_catalog)).prompt,
            BuildStatusPrompt::PickBuilding
        );
    }

    #[test]
    fn build_status_view_prompts_place_on_ground_when_building_selected_with_no_hover() {
        let mut unlocks = SettlementUnlockState::default();
        apply_unlock(&mut unlocks, authored_unlock("basic_shelter"));
        let ctx = BuildHudContext {
            unlock_state: Some(unlocks),
            selected_building: Some(
                crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            ),
            selected_crop: None,
            build_preview_hover: BuildPreviewHoverState::Inactive,
        };
        let construction_catalog = test_construction_catalog();
        assert!(matches!(
            collect_build_status_view(Some(&ctx), Some(&construction_catalog)).prompt,
            BuildStatusPrompt::PlaceOnWalkableGround { .. }
        ));
    }

    #[test]
    fn build_hud_context_unlocked_buildings_reflects_current_unlock_state() {
        let construction_catalog = test_construction_catalog();
        let ctx_no_unlocks = unlocked_context(SettlementUnlockState::default());
        assert!(
            ctx_no_unlocks
                .unlocked_buildings(&construction_catalog)
                .is_empty(),
            "no buildings should be unlocked before any unlock is applied"
        );

        let mut unlocks = SettlementUnlockState::default();
        apply_unlock(&mut unlocks, authored_unlock("basic_shelter"));
        let ctx_with_shelter = unlocked_context(unlocks.clone());
        assert!(
            ctx_with_shelter
                .unlocked_buildings(&construction_catalog)
                .contains(
                    &crate::gameplay::construction::prelude::BuildingContentId::from("tent",)
                ),
            "tent should become available after applying basic_shelter"
        );
        assert!(
            !ctx_with_shelter
                .unlocked_buildings(&construction_catalog)
                .contains(&crate::gameplay::construction::prelude::BuildingContentId::from("hut")),
            "hut should remain locked until durable_shelter"
        );

        assert!(apply_unlock(
            &mut unlocks,
            authored_unlock("durable_shelter")
        ));
        let ctx_with_durable_shelter = unlocked_context(unlocks);
        assert!(
            ctx_with_durable_shelter
                .unlocked_buildings(&construction_catalog)
                .contains(&crate::gameplay::construction::prelude::BuildingContentId::from("hut")),
            "hut should become available after applying durable_shelter"
        );
    }

    #[test]
    fn build_status_view_reports_invalid_placement_reason_on_bad_hover() {
        let mut unlocks = SettlementUnlockState::default();
        apply_unlock(&mut unlocks, authored_unlock("basic_shelter"));
        let ctx = BuildHudContext {
            unlock_state: Some(unlocks),
            selected_building: Some(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            ),
            selected_crop: None,
            build_preview_hover: BuildPreviewHoverState::Anchored {
                anchor: GridPosition::new(0, 0),
                validation: Err(BuildingPlacementValidationError::Geometry(
                    PlacementFailureReason::BlockedByBuilding,
                )),
            },
        };
        let construction_catalog = test_construction_catalog();
        assert!(matches!(
            collect_build_status_view(Some(&ctx), Some(&construction_catalog)).prompt,
            BuildStatusPrompt::PlacementInvalid {
                reason: BuildingPlacementValidationError::Geometry(
                    PlacementFailureReason::BlockedByBuilding,
                ),
                ..
            }
        ));
    }

    #[test]
    fn management_projection_caches_action_card_copy_and_tones_by_stable_action_id() {
        let mut fixture = UiHudFixture::new();
        fixture.unlock(authored_unlock("basic_shelter"));
        fixture
            .world_mut()
            .insert_resource(crate::gameplay::construction::test_construction_catalog());

        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());

        let ready_tent = frame
            .hud
            .management
            .action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            ))
            .unwrap();
        assert_eq!(ready_tent.tone, HudActionTone::Neutral);
        assert!(ready_tent.text.contains("Ready"));

        let locked_hut = frame
            .hud
            .management
            .action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            ))
            .unwrap();
        assert_eq!(locked_hut.tone, HudActionTone::Disabled);
        assert!(locked_hut.text.contains("Needs Durable Shelter"));

        let locked_crafter = frame
            .hud
            .management
            .action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            ))
            .unwrap();
        assert_eq!(locked_crafter.tone, HudActionTone::Disabled);
        assert!(locked_crafter.text.contains("Needs"));

        let unlock = frame
            .hud
            .management
            .action(&management_unlock_action_id(authored_unlock(
                "primitive_crafting",
            )))
            .unwrap();
        assert!(matches!(
            unlock.tone,
            HudActionTone::Recommended | HudActionTone::Neutral
        ));
        assert!(unlock.text.contains("Adds"));

        let barley_field = frame
            .hud
            .management
            .action(&management_field_designation_action_id("barley"))
            .unwrap();
        assert_eq!(barley_field.tone, HudActionTone::Disabled);
        assert!(barley_field.text.contains("Barley Field"));
        assert!(barley_field.text.contains("Needs Cultivation"));
    }

    #[test]
    fn management_projection_caches_numeric_adjustment_bindings() {
        let mut fixture = UiHudFixture::new();

        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());

        assert_eq!(
            frame
                .hud
                .management
                .priority_value_text(WorkCategory::Construction),
            "1"
        );
        assert_eq!(frame.hud.management.reserve_days_value_text(), "5");
        assert_eq!(frame.hud.management.birth_reserve_days_value_text(), "5");
        assert_eq!(
            frame
                .hud
                .management
                .resource_target_value_text(test_id("sticks")),
            "40"
        );
    }

    #[test]
    fn food_blocker_format_is_independent_of_fresh_harvest_provider_order() {
        let resource_catalog = multi_provider_fresh_harvest_resource_catalog();

        assert_eq!(
            format_food_blocker(FoodBlocker::NoKnownFoodSources, &resource_catalog),
            "no known food providers"
        );
        assert_eq!(
            format_food_blocker(
                FoodBlocker::Blocked(ResourceNodeBlocker::OutOfSeason),
                &resource_catalog,
            ),
            "food providers out of season"
        );
    }

    #[test]
    fn food_blocker_format_covers_conversion_blocker_vocabulary() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let barley_grain = test_id("barley_grain");
        let cases = [
            (
                FoodConversionBlockerKind::ProcessingReady,
                "Barley Grain ready for food processing",
            ),
            (
                FoodConversionBlockerKind::LockedRecipe,
                "Barley Grain conversion locked behind progression",
            ),
            (
                FoodConversionBlockerKind::MissingWorkstation,
                "no food workstation to process Barley Grain",
            ),
            (
                FoodConversionBlockerKind::InactiveWorkstation,
                "Barley Grain processing blocked at workstation",
            ),
            (
                FoodConversionBlockerKind::WorkerCapabilityRequired,
                "Barley Grain needs recipe-capable worker",
            ),
            (
                FoodConversionBlockerKind::ProtectedSeedStock,
                "Barley Grain seed reserve protected",
            ),
            (
                FoodConversionBlockerKind::OutputBlocked,
                "Barley Grain processing output blocked",
            ),
            (
                FoodConversionBlockerKind::NoMealValueOutput,
                "Barley Grain chain yields no meal value",
            ),
            (
                FoodConversionBlockerKind::MissingInput,
                "Barley Grain processing missing upstream input",
            ),
            (
                FoodConversionBlockerKind::MissingRecipeChain,
                "no viable meal chain for Barley Grain",
            ),
            (
                FoodConversionBlockerKind::AmbiguousChain,
                "ambiguous meal chain for Barley Grain",
            ),
            (
                FoodConversionBlockerKind::CyclicChain,
                "cyclic meal chain for Barley Grain",
            ),
        ];

        for (kind, expected) in cases {
            assert_eq!(
                format_food_blocker(
                    FoodBlocker::Conversion(FoodConversionBlocker {
                        source_resource: barley_grain,
                        next_recipe: None,
                        kind,
                    }),
                    &resource_catalog,
                ),
                expected
            );
        }
    }
}
