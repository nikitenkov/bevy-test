// Keep the shared UI test vocabulary local to the UI inspection family.

pub use self::support::*;
use super::support::*;
use crate::gameplay::presentation::support::JobRecipeSnapshot;
use crate::gameplay::presentation::support::{
    ResourceNodeExplorationViewState, WildlifeExplorationViewState,
};
use crate::gameplay::ui::inspection::{
    CitizenActivityView, CitizenIntentionView, ConstructionMaterialProgressView,
    ConstructionSiteBlockerView, FieldSeasonStatusView, FieldWorkBlockerView, FieldWorkStatusView,
    HarvestToolModeView, HarvestWorkView, HouseholdInspectionView, JobEndpointView,
    NamedEntityView, RelatedJobView, ResidenceInspectionView, ResourceAmountView,
    ResourceNodeHarvestStatusView, ResourceNodeToolSupportView, SettlementGrowthInspectionView,
    ToolAccessView, WildlifeSpeciesView, WorkerAssignmentView,
};

mod support;

mod entities;

mod fields;

mod overview;

mod recipe_support;

mod resource_nodes;
