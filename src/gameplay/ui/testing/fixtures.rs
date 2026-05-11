use super::*;
use std::ops::{Deref, DerefMut};

use crate::gameplay::catalog::{
    default_resource_taxonomy_query_service, vanilla_ids::resource_semantics,
};

pub struct UiWorldFixture {
    world: World,
    settlement: Entity,
}

pub fn ensure_ui_test_bootstrap(world: &mut World) {
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
    world.init_resource::<crate::gameplay::ai::NeedCatalog>();
    world.init_resource::<WildlifeSpeciesRegistry>();
    crate::gameplay::ui::install_ui_runtime_environment(world);
    crate::gameplay::ui::authored_data::install_ui_authored_data(world).expect(
        "UI tests should install gameplay catalogs and UI authored data through the shared bootstrap",
    );
    world.init_resource::<UiState>();
    world.init_resource::<ManagementPanelState>();
    crate::gameplay::ui::geometry::install_ui_geometry_bootstrap(world);
}

pub fn refresh_ui_test_frame(world: &mut World) -> crate::gameplay::read_model::UiFrameReadModel {
    let frame = crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world(world);
    world.insert_resource(frame.clone());
    frame
}

impl UiWorldFixture {
    pub fn new() -> Self {
        let mut world = World::new();
        world.insert_resource(GameTimeConfig::default());
        world.insert_resource(GameTime::default());
        world.insert_resource(WorldSeasonState::new(Season::Autumn));

        ensure_ui_test_bootstrap(&mut world);

        let settlement = {
            let mut fixture =
                SettlementFixtureBuilder::new(&mut world, SettlementId::new(1), "Founders");
            fixture.player_controlled();
            let settlement = fixture.settlement();
            world.entity_mut(settlement).insert(
                crate::gameplay::settlement::SettlementResourceTargets::from_catalog(
                    &crate::prelude::test_resource_catalog(),
                ),
            );
            settlement
        };
        Self { world, settlement }
    }

    pub const fn settlement(&self) -> Entity {
        self.settlement
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn season(&mut self, season: Season, _seconds_until_next: u64) -> &mut Self {
        // Convert season + remaining to a GameTime configuration
        // For simplicity in tests, we just set the season directly
        // and let the default GameTimeConfig handle the duration
        let _config = self
            .world
            .get_resource::<GameTimeConfig>()
            .copied()
            .unwrap_or_default();

        // Create a GameTime at the start of the specified season
        self.world.insert_resource(GameTime::new(1, season, 1, 0));
        self.world.insert_resource(WorldSeasonState::new(season));
        self
    }

    pub fn with_navigation(&mut self, dimensions: UVec2) -> &mut Self {
        let existing_maps = {
            let mut query = self.world.query_filtered::<Entity, With<WorldMap>>();
            query.iter(&self.world).collect::<Vec<_>>()
        };
        for entity in existing_maps {
            let _ = self.world.despawn(entity);
        }
        self.world
            .spawn((WorldMap, NavigationGridBuilder::new(dimensions, 1).build()));
        self
    }

    pub fn unlock(&mut self, unlock: impl Into<Unlock>) -> &mut Self {
        let unlock = unlock.into();
        let mut unlocks = self
            .world
            .get_mut::<SettlementUnlockState>(self.settlement)
            .expect("diagnostics fixture settlements should have unlock state");
        assert!(
            apply_unlock(&mut unlocks, unlock.clone()),
            "unlock {unlock:?} should apply once in diagnostics fixtures"
        );
        self
    }

    pub fn target(&mut self, resource: ResourceId, amount: u32) -> &mut Self {
        self.world
            .get_mut::<SettlementResourceTargets>(self.settlement)
            .expect("diagnostics fixture settlements should have resource targets")
            .set(resource, amount);
        self
    }

    pub fn stock_summary(&mut self, resource: ResourceId, summary: ResourceSummary) -> &mut Self {
        self.world
            .get_mut::<SettlementStorageSummary>(self.settlement)
            .expect("diagnostics fixture settlements should have storage summaries")
            .set(resource, summary);
        self
    }

    pub fn stock(
        &mut self,
        resource: ResourceId,
        total_owned: u32,
        fetchable_public: u32,
    ) -> &mut Self {
        self.stock_summary(
            resource,
            ResourceSummary {
                total_owned,
                fetchable_public,
                reserved_or_committed: 0,
            },
        )
    }

    pub fn ready_food_stock(
        &mut self,
        resource: ResourceId,
        total_owned: u32,
        fetchable_public: u32,
    ) -> &mut Self {
        self.assert_ready_food_resource(resource);
        self.stock(resource, total_owned, fetchable_public)
    }

    pub fn stable_raw_food_stock(
        &mut self,
        resource: ResourceId,
        total_owned: u32,
        fetchable_public: u32,
    ) -> &mut Self {
        self.assert_stable_raw_food_resource(resource);
        self.stock(resource, total_owned, fetchable_public)
    }

    pub fn emergency_food_stock(
        &mut self,
        resource: ResourceId,
        total_owned: u32,
        fetchable_public: u32,
    ) -> &mut Self {
        self.assert_emergency_food_resource(resource);
        self.stock(resource, total_owned, fetchable_public)
    }

    pub fn protected_seed_stock(
        &mut self,
        resource: ResourceId,
        total_owned: u32,
        protected_amount: u32,
    ) -> &mut Self {
        self.assert_stable_raw_food_resource(resource);
        self.stock_summary(
            resource,
            ResourceSummary {
                total_owned,
                fetchable_public: total_owned,
                reserved_or_committed: protected_amount,
            },
        )
    }

    pub fn install_jobs_planning_snapshot(
        &mut self,
        snapshot: crate::gameplay::jobs::SettlementJobsPlanningSnapshot,
    ) -> &mut Self {
        let mut planning = self
            .world
            .get_resource::<crate::gameplay::jobs::JobsPlanningSnapshot>()
            .cloned()
            .unwrap_or_default();
        planning.insert_settlement(self.settlement, snapshot);
        self.world.insert_resource(planning);
        if !self
            .world
            .contains_resource::<crate::gameplay::jobs::DirtySettlementJobFamilies>()
        {
            self.world
                .insert_resource(crate::gameplay::jobs::DirtySettlementJobFamilies::default());
        }
        self
    }

    pub fn unlock_many(&mut self, unlocks: impl IntoIterator<Item = Unlock>) -> &mut Self {
        for unlock in unlocks {
            self.unlock(unlock);
        }
        self
    }

    pub fn conversion_workstation(
        &mut self,
        building: crate::gameplay::construction::prelude::BuildingContentId,
        position: GridPosition,
    ) -> &mut Self {
        self.building(building, position);
        self
    }

    pub fn public_stash(&mut self, position: GridPosition) -> Entity {
        self.public_stash_with_inventory(position, Inventory::default())
    }

    pub fn public_stash_with_inventory(
        &mut self,
        position: GridPosition,
        inventory: Inventory,
    ) -> Entity {
        self.fixture()
            .stash(position, inventory, StorageAccess::Public, None)
    }

    pub fn starter_stash(&mut self, position: GridPosition) -> Entity {
        self.world.spawn((StarterStash, position)).id()
    }

    pub fn construction_site(
        &mut self,
        target: crate::gameplay::construction::prelude::BuildingContentId,
        position: GridPosition,
    ) -> Entity {
        self.world
            .spawn((
                crate::gameplay::settlement::ConstructionSiteBundle::new(self.settlement),
                position,
                crate::gameplay::construction::prelude::ConstructionTarget(target),
            ))
            .id()
    }

    pub fn job(&mut self, name: &str, kind: JobKind) -> Entity {
        self.world
            .spawn((SettlementJobBundle::new(name, self.settlement), kind))
            .id()
    }

    pub fn building(
        &mut self,
        kind: crate::gameplay::construction::prelude::BuildingContentId,
        position: GridPosition,
    ) -> Entity {
        self.fixture().building(kind, position)
    }

    pub fn crafter_hut(&mut self) -> Entity {
        self.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(0, 0),
        )
    }

    pub fn citizen(&mut self, name: &str, position: GridPosition) -> Entity {
        self.fixture().citizen(name, position)
    }

    pub fn transit_citizen(&mut self, name: &str, inventory: Inventory) -> Entity {
        self.world
            .spawn((
                CitizenBundle::new(name, self.settlement),
                LifeState::Alive,
                inventory,
                StorageAccess::InTransit,
            ))
            .id()
    }

    pub fn resource_node_with_facets(
        &mut self,
        position: GridPosition,
        kind: ResourceNodeKind,
        facets: &[HarvestFacetSeed],
    ) -> Entity {
        self.fixture()
            .resource_node_with_facets(position, kind, facets)
    }

    pub fn berry_bush(&mut self, position: GridPosition, stock: u32) -> Entity {
        self.authored_resource_node(position, "berry_bush", stock)
    }

    pub fn fishing_spot(&mut self, position: GridPosition, stock: u32) -> Entity {
        self.authored_resource_node(position, "fishing_spot", stock)
    }

    pub fn stick_scrub(&mut self, position: GridPosition, stock: u32) -> Entity {
        self.authored_resource_node(position, "stick_scrub", stock)
    }

    pub fn timber_tree(&mut self, position: GridPosition, stock: u32) -> Entity {
        self.authored_resource_node(position, "timber_tree", stock)
    }

    pub fn wild_barley_patch(&mut self, position: GridPosition, stock: u32) -> Entity {
        self.authored_resource_node(position, "wild_barley_patch", stock)
    }

    pub fn wildlife(&mut self, species: WildlifeSpeciesId, position: GridPosition) -> Entity {
        self.fixture().wildlife(species, position)
    }

    fn fixture(&mut self) -> SettlementFixtureBuilder<'_> {
        SettlementFixtureBuilder::existing(&mut self.world, self.settlement)
    }

    fn assert_ready_food_resource(&self, resource: ResourceId) {
        let catalog = self.world.resource::<ResourceCatalog>();
        let taxonomy = default_resource_taxonomy_query_service();
        assert!(taxonomy.is_directly_consumable_food(catalog, resource));
        assert!(!catalog.has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE));
    }

    fn assert_stable_raw_food_resource(&self, resource: ResourceId) {
        let catalog = self.world.resource::<ResourceCatalog>();
        let taxonomy = default_resource_taxonomy_query_service();
        assert!(taxonomy.has_convertible_food_potential(catalog, resource));
        assert!(!taxonomy.is_directly_consumable_food(catalog, resource));
    }

    fn assert_emergency_food_resource(&self, resource: ResourceId) {
        let catalog = self.world.resource::<ResourceCatalog>();
        assert!(catalog.has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE));
    }

    fn authored_resource_node(
        &mut self,
        position: GridPosition,
        node_id: &str,
        remaining: u32,
    ) -> Entity {
        self.fixture()
            .authored_resource_node(position, node_id, remaining)
    }

    fn ensure_ui_state(&mut self) -> Mut<'_, crate::gameplay::ui::UiState> {
        if !self
            .world
            .contains_resource::<crate::gameplay::ui::UiState>()
        {
            self.world
                .insert_resource(crate::gameplay::ui::UiState::default());
        }
        self.world.resource_mut::<crate::gameplay::ui::UiState>()
    }
}

impl Default for UiWorldFixture {
    fn default() -> Self {
        Self::new()
    }
}

pub struct UiHudFixture {
    fixture: UiWorldFixture,
}

impl UiHudFixture {
    pub fn new() -> Self {
        Self {
            fixture: UiWorldFixture::new(),
        }
    }

    pub fn public_storage_state(
        &mut self,
    ) -> crate::gameplay::read_model::diagnostics::PublicStorageState {
        let settlement = self.settlement();
        let world = self.world_mut();
        let mut system_state = SystemState::<
            crate::gameplay::read_model::diagnostics::EconomyDiagnosticsQueries,
        >::new(world);
        let queries = system_state.get(world);
        queries.collect_public_storage_state(settlement)
    }

    pub fn diagnostics(
        &mut self,
    ) -> crate::gameplay::read_model::diagnostics::SettlementDiagnosticsSnapshot {
        self.frame_read_model().diagnostics
    }

    pub fn alert_context(
        &mut self,
    ) -> crate::gameplay::read_model::diagnostics::SettlementAlertContext {
        let settlement = self.settlement();
        let world = self.world_mut();
        ensure_ui_test_bootstrap(world);
        let mut system_state = SystemState::<
            crate::gameplay::read_model::diagnostics::SettlementAlertQueries,
        >::new(world);
        let queries = system_state.get(world);
        crate::gameplay::read_model::diagnostics::collect_alert_context(&queries, settlement)
    }

    pub fn frame_read_model(&mut self) -> crate::gameplay::read_model::UiFrameReadModel {
        refresh_ui_test_frame(self.world_mut())
    }
}

impl Deref for UiHudFixture {
    type Target = UiWorldFixture;

    fn deref(&self) -> &Self::Target {
        &self.fixture
    }
}

impl DerefMut for UiHudFixture {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.fixture
    }
}

impl Default for UiHudFixture {
    fn default() -> Self {
        Self::new()
    }
}

pub struct UiInspectionFixture {
    fixture: UiWorldFixture,
}

impl UiInspectionFixture {
    pub fn new() -> Self {
        Self {
            fixture: UiWorldFixture::new(),
        }
    }

    pub fn select_entity(&mut self, entity: Entity) -> &mut Self {
        self.fixture.ensure_ui_state().selected_entity = Some(entity);
        self
    }

    pub fn inspection_view(&mut self) -> ui::inspection::InspectionContentView {
        let diagnostics = refresh_ui_test_frame(self.world_mut()).diagnostics;
        let world = self.world_mut();
        let mut system_state = SystemState::<
            crate::gameplay::read_model::inspection::InspectionProjectionQueries,
        >::new(world);
        let queries = system_state.get(world);
        crate::gameplay::read_model::inspection::collect_inspection_content_view(
            &queries,
            &diagnostics,
            queries.selected_inspectable_entity(),
        )
    }
}

impl Deref for UiInspectionFixture {
    type Target = UiWorldFixture;

    fn deref(&self) -> &Self::Target {
        &self.fixture
    }
}

impl DerefMut for UiInspectionFixture {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.fixture
    }
}

impl Default for UiInspectionFixture {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_builder_applies_shared_ui_setup_shortcuts() {
        let mut fixture = UiWorldFixture::new();
        fixture
            .with_navigation(UVec2::new(6, 6))
            .unlock(PRIMITIVE_CRAFTING)
            .target(test_id("sticks"), 12)
            .stock(test_id("sticks"), 4, 4);
        fixture.public_stash(GridPosition::new(1, 1));
        fixture.crafter_hut();
        fixture.fishing_spot(GridPosition::new(3, 3), 4);

        let settlement = fixture.settlement();
        let world = fixture.world_mut();
        assert!(
            world
                .entity(settlement)
                .contains::<PlayerControlledSettlement>()
        );
        assert_eq!(
            world
                .entity(settlement)
                .get::<SettlementResourceTargets>()
                .expect("fixture should keep resource targets")
                .get(test_id("sticks")),
            Some(12)
        );
        assert_eq!(
            *world
                .entity(settlement)
                .get::<SettlementStorageSummary>()
                .expect("fixture should keep storage summaries")
                .get(test_id("sticks"))
                .expect("fixture should store the configured stock"),
            ResourceSummary {
                total_owned: 4,
                fetchable_public: 4,
                reserved_or_committed: 0,
            }
        );
        assert!(
            world
                .query_filtered::<Entity, With<WorldMap>>()
                .single(world)
                .is_ok()
        );
        assert!(
            world
                .query_filtered::<Entity, With<crate::gameplay::settlement::StarterStash>>()
                .single(world)
                .is_ok()
        );
        assert!(
            world
                .query_filtered::<Entity, With<ResourceNode>>()
                .single(world)
                .is_ok()
        );
    }
}
