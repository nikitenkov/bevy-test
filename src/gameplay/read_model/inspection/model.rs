use crate::gameplay::construction::components::ActiveWorkstationWorkers;
use crate::gameplay::farming::{CropWorkKind, FieldLifecycleStage};
use crate::gameplay::presentation::support::{
    ResourceNodeExplorationViewState, WildlifeExplorationViewState,
};
use crate::gameplay::read_model::diagnostics::{SettlementAlert, SettlementEconomyDiagnostics};
use crate::gameplay::ui::ResourceTextFallbackPolicy;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct StorageView {
    pub access: StorageAccess,
    pub capacity: u32,
    pub stored: Inventory,
}

impl StorageView {
    pub fn usage(&self) -> (u32, u32) {
        (self.stored.total_amount(), self.capacity)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementOverviewAttentionView {
    Stable,
    Alert(SettlementAlert),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementOverviewNextStepView {
    WaitingForSettlementState,
    Unlock(Unlock),
    UnlockStorage,
    PlaceBuildingOrRaiseTarget,
    InspectActiveSiteIfProgressStalls,
    InspectCampOrPlaceNextStructure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum SettlementOverviewEconomyView {
    Unavailable,
    Economy(SettlementEconomyDiagnostics),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementOverviewInspectionView {
    pub attention: SettlementOverviewAttentionView,
    pub population: SettlementPopulationCounts,
    pub growth: SettlementGrowthInspectionView,
    pub blocked_work: Option<String>,
    pub next_step: SettlementOverviewNextStepView,
    pub economy: SettlementOverviewEconomyView,
    pub generation_rows: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResidenceInspectionView {
    None,
    Residence {
        name: String,
        occupant_usage: Option<(u32, u32)>,
        household_usage: Option<(u32, u32)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementGrowthInspectionView {
    NoEligibleCouple,
    Blocked {
        household: HouseholdInspectionView,
        blocker: PopulationGrowthBlocker,
        residence: ResidenceInspectionView,
    },
    Progressing {
        household: HouseholdInspectionView,
        progress_display: String,
        required_display: String,
        residence: ResidenceInspectionView,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedEntityView {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HouseholdInspectionView {
    None,
    Household,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CitizenIntentionView {
    Idle,
    Roam,
    AvoidDanger,
    SatisfyNeed(NeedId),
    ExecuteSettlementJob { job_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CitizenActivityView {
    MoveToEntity {
        target_name: String,
    },
    MoveToArea {
        center_x: i32,
        center_y: i32,
    },
    Harvest {
        source_name: String,
        resource: ResourceId,
        amount: u32,
    },
    PickUp {
        source_name: String,
        resource: ResourceId,
        amount: u32,
    },
    Collect {
        workstation_name: String,
        resource: ResourceId,
        amount: u32,
    },
    Store {
        destination_name: String,
        resource: ResourceId,
        amount: u32,
    },
    Deliver {
        site_name: String,
        resource: ResourceId,
        amount: u32,
    },
    Feed {
        workstation_name: String,
        direct_to_workbench: bool,
        resource: ResourceId,
        amount: u32,
    },
    HarvestWork {
        source_name: String,
        using_tool: bool,
        remaining_duration: GameTimeDuration,
    },
    HuntWork {
        target_name: String,
        remaining_duration: GameTimeDuration,
    },
    Strike {
        target_name: String,
    },
    ConstructionWork {
        site_name: String,
        amount: u16,
    },
    ForestryWork {
        sapling_name: String,
    },
    FieldWorkSession {
        field_name: String,
        step: FieldWorkStep,
        session: FieldWorkSessionSummaryView,
    },
    FieldWork {
        field_name: String,
        step: FieldWorkStep,
        target_cell: GridPosition,
        remaining_duration: GameTimeDuration,
    },
    ApplyFieldWork {
        field_name: String,
        step: FieldWorkStep,
        target_cell: GridPosition,
    },
    RecipeWork {
        workstation_name: String,
        on_workbench: bool,
        recipe: crate::gameplay::crafting::RecipeId,
        amount: u16,
    },
    StartUnattendedRecipeProcess {
        workstation_name: String,
        on_workbench: bool,
        recipe: crate::gameplay::crafting::RecipeId,
        amount: u16,
    },
    UnloadUnattendedRecipeOutput {
        workstation_name: String,
        on_workbench: bool,
        recipe: crate::gameplay::crafting::RecipeId,
        expected_output_amount: u32,
    },
    PortableRecipeWork {
        recipe: crate::gameplay::crafting::RecipeId,
        amount: u16,
    },
    ConsumeCarriedResourceWork {
        resource: ResourceId,
        amount: u32,
        remaining_duration: GameTimeDuration,
    },
    ConsumeCarriedResource {
        resource: ResourceId,
        amount: u32,
    },
    Drink,
    Forage,
    Rest {
        remaining_duration: Option<GameTimeDuration>,
    },
    EnterBuilding,
    ExitBuilding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceAmountView {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionMaterialProgressView {
    pub resource: ResourceId,
    pub delivered: u32,
    pub required: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkstationInputProgressView {
    pub resource: ResourceId,
    pub delivered: u32,
    pub required: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkstationPassiveProgressView {
    pub elapsed: GameTimeDuration,
    pub required: GameTimeDuration,
}

impl WorkstationPassiveProgressView {
    pub fn remaining(&self) -> GameTimeDuration {
        self.required.saturating_sub(self.elapsed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkstationWorkbenchInspectionView {
    pub slot: u8,
    pub lifecycle: crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle,
    pub recipe_label: Option<String>,
    pub input_progress: Vec<WorkstationInputProgressView>,
    pub passive_progress: Option<WorkstationPassiveProgressView>,
    pub completed_outputs: Vec<ResourceAmountView>,
    pub output_blocked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelatedJobView {
    pub kind: JobKind,
    pub lifecycle: JobLifecycle,
    pub blocker: Option<JobBlocker>,
    pub field_work_cell: Option<GridPosition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldFootprintInspectionView {
    pub area: u32,
    pub bounds: Option<GridRect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldSeasonStatusView {
    Active { seasons: Vec<Season> },
    Waiting { seasons: Vec<Season> },
    NoPendingWork,
    UnknownCrop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldWorkInspectionView {
    pub step: Option<FieldWorkStep>,
    pub status: FieldWorkStatusView,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldWorkStatusView {
    Ready,
    Blocked(FieldWorkBlockerView),
    NoPendingWork,
    UnknownCrop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldWorkBlockerView {
    Season {
        seasons: Vec<Season>,
    },
    MissingSeed {
        resource: ResourceId,
        required: u32,
        public: u32,
    },
    SeedProtectedForFood {
        resource: ResourceId,
    },
    SeedProtectedForSeed {
        resource: ResourceId,
        reserved: u32,
    },
    SeedReservedElsewhere {
        resource: ResourceId,
        required: u32,
        reserved: u32,
    },
    MissingTool {
        resource: ResourceId,
        access: ToolAccessView,
    },
    RouteUnavailable,
    StorageFull {
        resource: Option<ResourceId>,
    },
    Job(JobBlocker),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldToolRequirementView {
    pub resource: ResourceId,
    pub access: ToolAccessView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldWorkPlanningSummaryView {
    pub snapshot_rows: usize,
    pub actionable_rows: usize,
    pub blocked_rows: usize,
    pub settlement_dirty: bool,
    pub live_job_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFieldCellInspectionView {
    pub target_cell: GridPosition,
    pub step: FieldWorkStep,
    pub status: FieldWorkStatusView,
    pub live_job: Option<RelatedJobView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolAccessView {
    PlayerSettlementUnavailable,
    NoneInPublicStorage,
    Public(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstructionSiteBlockerView {
    None,
    NoActiveJobs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvestToolModeView {
    Optional,
    Required,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceNodeToolSupportView {
    None,
    Tool {
        resource: ResourceId,
        mode: HarvestToolModeView,
        boosted_duration: GameTimeDuration,
        access: ToolAccessView,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestWorkView {
    pub base_work_duration: GameTimeDuration,
    pub tool_support: ResourceNodeToolSupportView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceNodeHarvestStatusView {
    Ready,
    Blocked(ResourceNodeBlocker),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceNodeSeasonalStatusView {
    Peak,
    Reduced,
    Dormant {
        next_active_season: NextActiveSeasonView,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextActiveSeasonView {
    Known(Season),
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEndpointView {
    None,
    Entity(String),
    AnyPublicStorage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerAssignmentView {
    Unassigned,
    Assigned(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldWorkSessionSummaryView {
    pub total_cells: usize,
    pub completed_cells: usize,
    pub current_target_cell: GridPosition,
    pub carried_payload: Option<ResourceAmountView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CitizenInspectionView {
    pub name: String,
    pub household: HouseholdInspectionView,
    pub life_stage: CitizenLifeStage,
    pub sex: LivingSex,
    pub partner: Option<NamedEntityView>,
    pub parents: Vec<NamedEntityView>,
    pub dependents: Vec<NamedEntityView>,
    pub life_state: LifeState,
    pub health: Health,
    pub intention: CitizenIntentionView,
    pub activity: Option<CitizenActivityView>,
    pub rest: Option<RestInspectionView>,
    pub claimed_jobs: Vec<NamedEntityView>,
    pub needs: Needs,
    pub carried: Inventory,
    pub maturation: Option<ChildMaturationView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestInspectionView {
    pub target: RestTargetInspectionView,
    pub quality: Option<RestQualityInspectionView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestTargetInspectionView {
    Residence { name: String },
    Shelter { name: String },
    InPlace,
    Unavailable { reason: RestPlanAvailabilityView },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestQualityInspectionView {
    pub source: RestQualitySourceView,
    pub source_multiplier: f32,
    pub effective_multiplier: f32,
    pub residence_bonus: bool,
    pub crowding: Option<RestCrowdingInspectionView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestQualitySourceView {
    InPlaceBaseline,
    RestSpot,
    AuthoredShelter,
    FallbackShelter,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestCrowdingInspectionView {
    pub occupied_sleep_slots: u8,
    pub sleep_slot_capacity: u8,
    pub crowding_multiplier: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestPlanAvailabilityView {
    MissingSettlement,
    InvalidResidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildMaturationView {
    pub progress_display: String,
    pub required_display: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WildlifeInspectionView {
    pub name: String,
    pub species: WildlifeSpeciesView,
    pub exploration: WildlifeExplorationViewState,
    pub sex: LivingSex,
    pub life_state: LifeState,
    pub health: Health,
    pub intention: CitizenIntentionView,
    pub activity: Option<CitizenActivityView>,
    pub needs: Needs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WildlifeSpeciesView {
    Known {
        id: WildlifeSpeciesId,
        label: String,
    },
    Unavailable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionSiteInspectionView {
    pub name: String,
    pub target: crate::gameplay::construction::prelude::BuildingContentId,
    pub state: ConstructionState,
    pub completed_work: u16,
    pub total_work: u16,
    pub material_progress: Vec<ConstructionMaterialProgressView>,
    pub delivered: Inventory,
    pub remaining_work: u16,
    pub outstanding: Vec<ResourceAmountView>,
    pub blocker: ConstructionSiteBlockerView,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildingInspectionView {
    pub name: String,
    pub kind: crate::gameplay::construction::prelude::BuildingContentId,
    pub storage: Option<StorageView>,
    pub shelter: Option<ShelterCapacity>,
    pub assigned_household: HouseholdInspectionView,
    pub occupant_usage: Option<(u32, u32)>,
    pub household_usage: Option<(u32, u32)>,
    pub workstation: Option<WorkstationCapacity>,
    pub active_workers: ActiveWorkstationWorkers,
    pub station_stock: Inventory,
    pub output_buffer: Inventory,
    pub workbenches: Vec<WorkstationWorkbenchInspectionView>,
    pub related_jobs: Vec<RelatedJobView>,
    pub household_growth: Option<HouseholdGrowthView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdGrowthView {
    pub has_couple: bool,
    pub birth_progress_display: String,
    pub birth_interval_display: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StarterStashInspectionView {
    pub name: String,
    pub storage: StorageView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceNodeInspectionTitleView {
    ResourceNode,
    Carcass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceNodeInspectionView {
    pub name: String,
    pub title: ResourceNodeInspectionTitleView,
    pub presentation_family: ResourceNodePresentationFamily,
    pub species: Option<WildlifeSpeciesView>,
    pub exploration: ResourceNodeExplorationViewState,
    pub kind: ResourceNodeKind,
    pub kind_label: String,
    pub facets: Vec<ResourceNodeFacetInspectionView>,
    pub open_jobs: usize,
    pub claimed_jobs: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceNodeFacetInspectionView {
    pub stock: crate::gameplay::economy::ResourceNodeStock,
    pub access: HarvestAccessRequirement,
    pub harvest_work: Option<HarvestWorkView>,
    pub harvest_status: ResourceNodeHarvestStatusView,
    pub seasonal_status: Option<ResourceNodeSeasonalStatusView>,
    pub max_ready: Option<u32>,
    pub regrow_amount: Option<u32>,
    pub regrow_interval_display: Option<String>,
    pub next_regrow_display: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldCellProgressView {
    pub fallow_cells: u32,
    pub prepared_cells: u32,
    pub sown_cells: u32,
    pub growing_cells: u32,
    pub harvestable_cells: u32,
    pub harvested_cells: u32,
    pub plowing_cells: u32,
    pub sowing_cells: u32,
    pub tending_cells: u32,
    pub harvesting_cells: u32,
}

impl FieldCellProgressView {
    pub const fn remaining_sowable_cells(&self) -> u32 {
        self.prepared_cells
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CultivatedFieldInspectionView {
    pub name: String,
    pub crop_label: String,
    pub field_label: String,
    pub stage: FieldLifecycleStage,
    pub season: Season,
    pub season_status: FieldSeasonStatusView,
    pub footprint: FieldFootprintInspectionView,
    pub area: u32,
    pub next_work: FieldWorkInspectionView,
    pub cell_progress: FieldCellProgressView,
    pub seed_requirement: Option<ResourceAmountView>,
    pub seed_public_amount: Option<u32>,
    pub required_tool: Option<FieldToolRequirementView>,
    pub expected_harvest: Option<ResourceAmountView>,
    pub planning: Option<FieldWorkPlanningSummaryView>,
    pub planned_cells: Vec<PlannedFieldCellInspectionView>,
    pub completed_steps: Vec<CropWorkKind>,
    pub expected_units: u16,
    pub harvested_units: u16,
    pub related_jobs: Vec<RelatedJobView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobInspectionView {
    pub name: String,
    pub kind: JobKind,
    pub lifecycle: JobLifecycle,
    pub source: JobEndpointView,
    pub destination: JobEndpointView,
    pub assigned_worker: WorkerAssignmentView,
    pub blocker: Option<JobBlocker>,
    pub resource_amount: Option<crate::gameplay::jobs::JobResourceAmount>,
    pub work_amount: Option<u16>,
    pub field_work_step: Option<FieldWorkStep>,
    pub field_work_cell: Option<GridPosition>,
    pub recipe: Option<crate::gameplay::presentation::support::JobRecipeSnapshot>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InspectionContentView {
    NoSettlement,
    SettlementOverview(SettlementOverviewInspectionView),
    Citizen(CitizenInspectionView),
    Wildlife(WildlifeInspectionView),
    ConstructionSite(ConstructionSiteInspectionView),
    Building(BuildingInspectionView),
    StarterStash(StarterStashInspectionView),
    ResourceNode(ResourceNodeInspectionView),
    CultivatedField(CultivatedFieldInspectionView),
    Job(JobInspectionView),
    MissingInspectableData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionDocument {
    pub title: String,
    pub sections: Vec<InspectionSection>,
}

impl InspectionDocument {
    pub fn new(title: impl Into<String>, sections: Vec<InspectionSection>) -> Self {
        Self {
            title: title.into(),
            sections,
        }
    }

    pub fn single_section<R>(title: impl Into<String>, rows: Vec<R>) -> Self
    where
        R: Into<InspectionRow>,
    {
        Self::new(title, vec![InspectionSection::rows(rows)])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionSection {
    pub title: Option<String>,
    pub rows: Vec<InspectionRow>,
}

impl InspectionSection {
    pub fn new<R>(title: Option<impl Into<String>>, rows: Vec<R>) -> Self
    where
        R: Into<InspectionRow>,
    {
        Self {
            title: title.map(Into::into),
            rows: rows.into_iter().map(Into::into).collect(),
        }
    }

    pub fn rows<R>(rows: Vec<R>) -> Self
    where
        R: Into<InspectionRow>,
    {
        Self {
            title: None,
            rows: rows.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionRow {
    pub label: Option<String>,
    pub spans: Vec<InspectionSpan>,
}

impl InspectionRow {
    pub fn new(label: Option<impl Into<String>>, spans: Vec<InspectionSpan>) -> Self {
        Self {
            label: label.map(Into::into),
            spans,
        }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::new(None::<String>, vec![InspectionSpan::text(text)])
    }

    pub fn labeled_text(label: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new(Some(label), vec![InspectionSpan::text(text)])
    }

    pub fn compat_text(&self) -> String {
        let body = self
            .spans
            .iter()
            .map(InspectionSpan::compat_text)
            .collect::<Vec<_>>()
            .join("");
        match (&self.label, body.is_empty()) {
            (Some(label), false) => format!("{label}: {body}"),
            (Some(label), true) => label.clone(),
            (None, _) => body,
        }
    }
}

impl From<String> for InspectionRow {
    fn from(value: String) -> Self {
        Self::text(value)
    }
}

impl From<&str> for InspectionRow {
    fn from(value: &str) -> Self {
        Self::text(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionSpan {
    pub tokens: Vec<InspectionToken>,
}

impl InspectionSpan {
    pub fn new(tokens: Vec<InspectionToken>) -> Self {
        Self { tokens }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::new(vec![InspectionToken::text(text)])
    }

    pub fn quantity(text: impl Into<String>) -> Self {
        Self::new(vec![InspectionToken::quantity(text)])
    }

    pub fn resource(
        resource: ResourceId,
        fallback_policy: ResourceTextFallbackPolicy,
        fallback_text: impl Into<String>,
    ) -> Self {
        Self::new(vec![InspectionToken::resource(
            resource,
            fallback_policy,
            fallback_text,
        )])
    }

    pub fn compat_text(&self) -> String {
        self.tokens
            .iter()
            .map(InspectionToken::compat_text)
            .collect::<Vec<_>>()
            .join("")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectionToken {
    Text(String),
    Quantity(String),
    Resource(InspectionResourceToken),
}

impl InspectionToken {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    pub fn quantity(text: impl Into<String>) -> Self {
        Self::Quantity(text.into())
    }

    pub fn resource(
        resource: ResourceId,
        fallback_policy: ResourceTextFallbackPolicy,
        fallback_text: impl Into<String>,
    ) -> Self {
        Self::Resource(InspectionResourceToken::new(
            resource,
            fallback_policy,
            fallback_text,
        ))
    }

    pub fn compat_text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Quantity(text) => text.as_str(),
            Self::Resource(token) => token.fallback_text.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionResourceToken {
    pub resource: ResourceId,
    pub fallback_policy: ResourceTextFallbackPolicy,
    pub fallback_text: String,
}

impl InspectionResourceToken {
    pub fn new(
        resource: ResourceId,
        fallback_policy: ResourceTextFallbackPolicy,
        fallback_text: impl Into<String>,
    ) -> Self {
        Self {
            resource,
            fallback_policy,
            fallback_text: fallback_text.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspection_row_compat_text_preserves_labeled_resource_tokens() {
        let row = InspectionRow::new(
            Some("Payload"),
            vec![
                InspectionSpan::quantity("3"),
                InspectionSpan::text(" "),
                InspectionSpan::resource(
                    test_id("sticks"),
                    ResourceTextFallbackPolicy::Label,
                    "Sticks",
                ),
            ],
        );

        assert_eq!(row.compat_text(), "Payload: 3 Sticks");
        assert_eq!(
            row.spans[2].tokens,
            vec![InspectionToken::resource(
                test_id("sticks"),
                ResourceTextFallbackPolicy::Label,
                "Sticks",
            )]
        );
    }

    #[test]
    fn inspection_section_keeps_string_row_compatibility() {
        let section = InspectionSection::new(Some("Summary"), vec!["Status: ready"]);

        assert_eq!(section.rows.len(), 1);
        assert_eq!(section.rows[0].compat_text(), "Status: ready");
    }
}
