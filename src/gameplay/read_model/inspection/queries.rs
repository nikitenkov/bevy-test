use super::model::{ResourceNodeInspectionTitleView, ToolAccessView};
use crate::gameplay::ai::{ClaimedSleepSlot, RestRecoveryPolicy, ShelterSleepSlotClaims};
use crate::gameplay::catalog::vanilla_ids::reservation_purposes;
use crate::gameplay::catalog::{ResourceNodePresentationRegistry, ResourceNodePresentationTitle};
use crate::gameplay::construction::components::{RestQuality, RestSpotDefinitions};
use crate::gameplay::construction::runtime::ConstructionRuntimeIssues;
use crate::gameplay::construction::runtime::capabilities::rest_quality_capability_id;
use crate::gameplay::construction::workstation::WorkstationWorkbenchQueries;
use crate::gameplay::farming::{
    CropCatalog, CultivatedField, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::jobs::{
    DirtySettlementJobFamilies, JobsPlanningSnapshot, SettlementJobsPlanningSnapshot,
};
use crate::gameplay::presentation::support::{
    InspectableEntity, InspectableExplorationState, JobSnapshot, ResourceNodeExplorationViewState,
    WildlifeExplorationViewState, exploration_presentation_mode,
    resource_node_exploration_view_state, wildlife_exploration_view_state,
};
use crate::gameplay::read_model::diagnostics::SettlementDiagnosticsSnapshot;
use crate::gameplay::read_model::{
    EntityNamingQueries, SelectedInspectionProjection, StructureViewContext, StructureViewQueries,
    UiFrameReadModel,
};
use crate::gameplay::settlement::{ChildMaturation, HouseholdGrowthState, HouseholdResidenceUsage};
use crate::gameplay::world::{
    ExplorationPresentationMode, HarvestSourceResolver, SelectedStartVariantDiagnostics, Wildlife,
    WorldExplorationRead, WorldExplorationState,
};
use crate::prelude::*;

#[derive(SystemParam)]
struct InspectionEconomyQueries<'w, 's> {
    access_rules: Res<'w, HarvestAccessRuleRegistry>,
    node_catalog: Res<'w, NodeCatalog>,
    presentation_registry: Res<'w, ResourceNodePresentationRegistry>,
    storage_summaries: Query<'w, 's, &'static SettlementStorageSummary>,
    reservation_members: Query<'w, 's, &'static SettlementReservationMembers>,
    reservations: Query<
        'w,
        's,
        (
            &'static ReservesTarget,
            &'static Reservation,
            &'static ReservationState,
        ),
        With<ResourceReservation>,
    >,
    reservation_targets: Query<'w, 's, &'static StorageAccess>,
    occupied_navigation: Query<
        'w,
        's,
        (
            &'static LifeState,
            Option<&'static PhysicalPosition>,
            Option<&'static GridPosition>,
        ),
    >,
}

impl InspectionEconomyQueries<'_, '_> {
    fn node_catalog(&self) -> &NodeCatalog {
        &self.node_catalog
    }

    fn access_rules(&self) -> &HarvestAccessRuleRegistry {
        &self.access_rules
    }

    fn resource_node_title_view(
        &self,
        family: ResourceNodePresentationFamily,
    ) -> ResourceNodeInspectionTitleView {
        match self.presentation_registry.title(family) {
            Some(ResourceNodePresentationTitle::Carcass) => {
                ResourceNodeInspectionTitleView::Carcass
            }
            Some(ResourceNodePresentationTitle::ResourceNode) | None => {
                ResourceNodeInspectionTitleView::ResourceNode
            }
        }
    }

    fn fetchable_public_resource_amount(&self, settlement: Entity, resource: ResourceId) -> u32 {
        self.storage_summaries
            .get(settlement)
            .ok()
            .and_then(|summary| summary.get(resource))
            .map_or(0, |summary| summary.fetchable_public)
    }

    fn reserved_or_committed_resource_amount(
        &self,
        settlement: Entity,
        resource: ResourceId,
    ) -> u32 {
        self.storage_summaries
            .get(settlement)
            .ok()
            .and_then(|summary| summary.get(resource))
            .map_or(0, |summary| summary.reserved_or_committed)
    }

    fn seed_reserved_resource_amount(&self, settlement: Entity, resource: ResourceId) -> u32 {
        let Ok(members) = self.reservation_members.get(settlement) else {
            return 0;
        };

        let mut reserved: u32 = 0;
        for reservation in members.iter() {
            let Ok((target, claim, state)) = self.reservations.get(reservation) else {
                continue;
            };
            if !state.is_active()
                || claim.resource != resource
                || claim.kind != ReservationKind::Source
                || claim.purpose != reservation_purposes::SEED_SOURCE
            {
                continue;
            }
            let Ok(access) = self.reservation_targets.get(target.target()) else {
                continue;
            };
            if *access != StorageAccess::Public {
                continue;
            }
            reserved = reserved.saturating_add(claim.amount);
        }

        reserved
    }

    fn collect_occupied_navigation_cells(
        &self,
        navigation: &NavigationGrid,
    ) -> HashSet<GridPosition> {
        let mut occupied = HashSet::new();
        for (life_state, physical_position, grid_position) in self.occupied_navigation.iter() {
            if *life_state != LifeState::Alive {
                continue;
            }

            let cell = grid_position.copied().or_else(|| {
                physical_position.and_then(|position| navigation.world_to_cell(position.0))
            });
            if let Some(cell) = cell {
                occupied.insert(cell);
            }
        }

        occupied
    }
}

#[derive(SystemParam)]
pub struct InspectionProjectionQueries<'w, 's> {
    pub frame: Option<Res<'w, UiFrameReadModel>>,
    start_variant_diagnostics: Option<Res<'w, SelectedStartVariantDiagnostics>>,
    resource_catalog: Res<'w, ResourceCatalog>,
    exploration: Option<Res<'w, WorldExplorationState>>,
    exploration_mode: Option<Res<'w, ExplorationPresentationMode>>,
    need_catalog: Option<Res<'w, NeedCatalog>>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
    jobs_planning: Option<Res<'w, JobsPlanningSnapshot>>,
    dirty_job_families: Option<Res<'w, DirtySettlementJobFamilies>>,
    construction_catalog: Res<'w, ConstructionCatalog>,
    recipe_catalog: Res<'w, RecipeCatalog>,
    pub structure: StructureViewQueries<'w, 's>,
    pub workstation_workbenches: WorkstationWorkbenchQueries<'w, 's>,
    pub naming: EntityNamingQueries<'w, 's>,
    economy: InspectionEconomyQueries<'w, 's>,
    pub harvest_source_resolver: HarvestSourceResolver<'w, 's>,
    pub navigation: Option<Single<'w, 's, &'static NavigationGrid, With<WorldMap>>>,
    pub belongs_to_household: Query<'w, 's, &'static BelongsToHousehold>,
    pub belongs_to_settlement: Query<'w, 's, &'static BelongsToSettlement>,
    pub citizen_life_stage: Query<'w, 's, &'static CitizenLifeStage>,
    pub citizen_family: Query<'w, 's, &'static CitizenFamily>,
    pub citizen_family_members: Query<
        'w,
        's,
        (
            Entity,
            &'static CitizenFamily,
            &'static CitizenLifeStage,
            &'static LifeState,
        ),
    >,
    pub household_members:
        Query<'w, 's, (&'static BelongsToHousehold, &'static LifeState), With<Citizen>>,
    pub life_state: Query<'w, 's, &'static LifeState>,
    pub sex: Query<'w, 's, &'static LivingSex>,
    pub health: Query<'w, 's, &'static Health>,
    pub needs: Query<'w, 's, &'static Needs>,
    pub intention: Query<'w, 's, &'static CurrentIntention>,
    pub claimed_sleep_slot: Query<'w, 's, &'static ClaimedSleepSlot>,
    pub claimed_jobs: Query<'w, 's, &'static ClaimedSettlementJobs>,
    pub activity_plan: Query<'w, 's, &'static CurrentActivityPlan>,
    pub inventory: Query<'w, 's, &'static Inventory>,
    pub child_maturation: Query<'w, 's, &'static ChildMaturation>,
    pub fauna_species: Query<'w, 's, &'static WildlifeSpeciesId>,
    pub resident_households: Query<'w, 's, &'static ResidentHouseholds>,
    pub household_growth_state: Query<'w, 's, &'static HouseholdGrowthState>,
    pub household_residence: Query<'w, 's, &'static HouseholdResidence>,
    pub shelter_capacity: Query<'w, 's, &'static ShelterCapacity>,
    pub rest_spot_definitions:
        Query<'w, 's, &'static RestSpotDefinitions, Without<ConstructionRuntimeIssues>>,
    pub shelter_sleep_slot_claims: Option<Res<'w, ShelterSleepSlotClaims>>,
    pub resource_node_kind: Query<'w, 's, &'static ResourceNodeKind>,
    resource_node_positions: Query<'w, 's, &'static GridPosition, With<ResourceNode>>,
    wildlife_positions: Query<'w, 's, Option<&'static GridPosition>, With<Wildlife>>,
    pub fields: Query<
        'w,
        's,
        (
            &'static FieldCrop,
            &'static FieldFootprint,
            &'static FieldCellStates,
            &'static FieldLifecycleStage,
            &'static FieldSeasonalWorkState,
            &'static FieldHarvestState,
        ),
        With<CultivatedField>,
    >,
    pub storage_access: Query<'w, 's, &'static StorageAccess>,
    pub wildlife_registry: Res<'w, WildlifeSpeciesRegistry>,
}

impl InspectionProjectionQueries<'_, '_> {
    fn exploration_read(&self) -> Option<WorldExplorationRead<'_>> {
        self.exploration
            .as_deref()
            .map(WorldExplorationRead::from_state)
    }

    pub fn selected_inspection(&self) -> SelectedInspectionProjection {
        self.frame()
            .map_or_else(SelectedInspectionProjection::default, |frame| {
                frame.selected_inspection
            })
    }

    pub fn selected_entity(&self) -> Option<Entity> {
        self.selected_inspection().selected_entity()
    }

    pub fn selected_inspectable_entity(&self) -> Option<InspectableEntity> {
        self.selected_inspection().selected_inspectable()
    }

    pub fn selected_exploration_state(&self) -> Option<InspectableExplorationState> {
        self.selected_inspection().selected_exploration_state()
    }

    pub fn diagnostics(&self) -> Option<&SettlementDiagnosticsSnapshot> {
        self.frame().map(|frame| &frame.diagnostics)
    }

    pub fn start_variant_diagnostics(&self) -> Option<&SelectedStartVariantDiagnostics> {
        self.start_variant_diagnostics.as_deref()
    }

    pub fn jobs_planning_for_settlement(
        &self,
        settlement: Entity,
    ) -> Option<&SettlementJobsPlanningSnapshot> {
        self.jobs_planning
            .as_deref()
            .and_then(|planning| planning.settlements.get(&settlement))
    }

    pub fn is_settlement_field_work_dirty(&self, settlement: Entity) -> bool {
        self.dirty_job_families
            .as_deref()
            .is_some_and(|dirty| dirty.is_field_work_dirty(settlement))
    }

    pub fn frame(&self) -> Option<&UiFrameReadModel> {
        self.frame.as_deref()
    }

    pub fn resource_catalog(&self) -> &ResourceCatalog {
        &self.resource_catalog
    }

    pub fn rest_recovery_policy(&self) -> RestRecoveryPolicy {
        self.need_catalog.as_deref().map_or_else(
            || NeedCatalog::default().rest_recovery_policy(),
            NeedCatalog::rest_recovery_policy,
        )
    }

    pub fn crop_catalog(&self) -> Option<&CropCatalog> {
        self.crop_catalog.as_deref()
    }

    pub fn construction_catalog(&self) -> &ConstructionCatalog {
        &self.construction_catalog
    }

    pub fn recipe_catalog(&self) -> &RecipeCatalog {
        &self.recipe_catalog
    }

    pub fn wildlife_exploration_state(&self, wildlife: Entity) -> WildlifeExplorationViewState {
        wildlife_exploration_view_state(
            self.exploration_read(),
            exploration_presentation_mode(self.exploration_mode.as_deref()),
            self.wildlife_positions
                .get(wildlife)
                .ok()
                .and_then(|position| position.copied()),
        )
    }

    pub fn resource_node_exploration_state(
        &self,
        node: Entity,
    ) -> ResourceNodeExplorationViewState {
        self.resource_node_positions.get(node).ok().copied().map_or(
            ResourceNodeExplorationViewState::Discovered,
            |position| {
                resource_node_exploration_view_state(
                    self.exploration_read(),
                    exploration_presentation_mode(self.exploration_mode.as_deref()),
                    position,
                )
            },
        )
    }

    pub fn harvest_access_rules(&self) -> &HarvestAccessRuleRegistry {
        self.economy.access_rules()
    }

    pub fn active_settlement(&self) -> Option<Entity> {
        self.frame()
            .and_then(|frame| frame.active_settlement.map(|context| context.entity()))
    }

    pub fn collect_structure_view_context(&self, entity: Entity) -> Option<StructureViewContext> {
        self.structure.collect_structure_view_context(entity)
    }

    pub fn shelter_rest_quality(&self, shelter: Entity) -> Option<RestQuality> {
        let content_id = self
            .collect_structure_view_context(shelter)?
            .content_id()
            .clone();
        self.construction_catalog
            .definition(&content_id)?
            .try_capability(&rest_quality_capability_id())
            .ok()
            .flatten()
            .copied()
    }

    pub fn shelter_sleep_slot_capacity(&self, shelter: Entity) -> Option<u8> {
        Some(
            self.shelter_capacity
                .get(shelter)
                .ok()?
                .sleep_slot_capacity(),
        )
    }

    pub fn claimed_sleep_slots(&self, shelter: Entity) -> Option<u8> {
        self.shelter_sleep_slot_capacity(shelter)?;
        Some(
            self.shelter_sleep_slot_claims
                .as_deref()
                .map_or(0, |claims| claims.claimed_slots(shelter)),
        )
    }

    pub fn shelter_rest_spot_quality(&self, shelter: Entity, slot: u8) -> Option<f32> {
        Some(
            self.rest_spot_definitions
                .get(shelter)
                .ok()?
                .get(slot)?
                .quality_multiplier,
        )
    }

    pub fn job_snapshots(&self) -> &[JobSnapshot] {
        self.frame()
            .map(UiFrameReadModel::job_snapshots)
            .unwrap_or(&[])
    }

    pub fn snapshot_for_job(&self, entity: Entity) -> Option<JobSnapshot> {
        self.job_snapshots()
            .iter()
            .find(|snapshot| snapshot.entity == entity)
            .copied()
    }

    pub fn entity_name(&self, entity: Entity) -> String {
        self.naming.entity_name(entity)
    }

    pub fn node_catalog(&self) -> &NodeCatalog {
        self.economy.node_catalog()
    }

    pub fn resource_node_title_view(
        &self,
        family: ResourceNodePresentationFamily,
    ) -> ResourceNodeInspectionTitleView {
        self.economy.resource_node_title_view(family)
    }

    pub fn resource_node_tool_access_view(&self, resource: ResourceId) -> ToolAccessView {
        let Some(settlement) = self.active_settlement() else {
            return ToolAccessView::PlayerSettlementUnavailable;
        };

        let count = self
            .economy
            .fetchable_public_resource_amount(settlement, resource);
        if count == 0 {
            ToolAccessView::NoneInPublicStorage
        } else {
            ToolAccessView::Public(count)
        }
    }

    pub fn public_resource_amount(&self, resource: ResourceId) -> Option<u32> {
        self.active_settlement().map(|settlement| {
            self.economy
                .fetchable_public_resource_amount(settlement, resource)
        })
    }

    pub fn seed_reserved_resource_amount(&self, resource: ResourceId) -> Option<u32> {
        self.active_settlement().map(|settlement| {
            self.economy
                .seed_reserved_resource_amount(settlement, resource)
        })
    }

    pub fn reserved_elsewhere_resource_amount(&self, resource: ResourceId) -> Option<u32> {
        self.active_settlement().map(|settlement| {
            self.economy
                .reserved_or_committed_resource_amount(settlement, resource)
                .saturating_sub(
                    self.economy
                        .seed_reserved_resource_amount(settlement, resource),
                )
        })
    }

    pub fn game_time_config(&self) -> GameTimeConfig {
        self.frame()
            .map_or_else(GameTimeConfig::default, |frame| frame.game_time_config)
    }

    pub fn game_time(&self) -> GameTime {
        self.frame()
            .map_or_else(GameTime::default, |frame| frame.game_time)
    }

    pub fn navigation(&self) -> Option<&NavigationGrid> {
        self.navigation.as_deref().copied()
    }

    pub fn occupied_navigation_cells(&self, navigation: &NavigationGrid) -> HashSet<GridPosition> {
        self.economy.collect_occupied_navigation_cells(navigation)
    }

    pub fn living_household_member_count(&self, household: Entity) -> u32 {
        u32::try_from(
            self.household_members
                .iter()
                .filter(|(belongs_to, life_state)| {
                    belongs_to.household() == household && **life_state == LifeState::Alive
                })
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn household_residence_usage(&self, household: Entity) -> Option<HouseholdResidenceUsage> {
        let residence = self.household_residence.get(household).ok()?.residence();
        let capacity = *self.shelter_capacity.get(residence).ok()?;
        let occupant_count = self.living_household_member_count(household);
        let household_count =
            u32::try_from(self.resident_households.get(residence).ok()?.iter().count())
                .unwrap_or(u32::MAX);

        Some(HouseholdResidenceUsage {
            occupant_count,
            occupant_capacity: u32::from(capacity.occupant_capacity),
            household_count,
            household_capacity: u32::from(capacity.household_capacity),
        })
    }
}
