use super::super::support::*;

use crate::gameplay::read_model::inspection as inspection_read_model;
use crate::gameplay::read_model::inspection::CultivatedFieldInspectionView;
use crate::gameplay::ui::inspection::InspectionContentView;

pub fn with_inspection_projection_queries<T>(
    world: &mut World,
    read: impl for<'w, 's> FnOnce(
        &crate::gameplay::read_model::inspection::InspectionProjectionQueries<'w, 's>,
    ) -> T,
) -> T {
    refresh_ui_test_frame(world);
    let mut system_state = SystemState::<
        crate::gameplay::read_model::inspection::InspectionProjectionQueries,
    >::new(world);
    let queries = system_state.get(world);
    read(&queries)
}

pub fn format_test_inspection_text(
    world: &mut World,
    view: &InspectionContentView,
) -> (String, String) {
    ensure_ui_test_bootstrap(world);
    let document = inspection_read_model::build_inspection_document(
        view,
        &crate::gameplay::economy::test_resource_catalog(),
        &crate::gameplay::construction::test_construction_catalog(),
        &crate::gameplay::economy::HarvestAccessRuleRegistry::default(),
        &crate::gameplay::crafting::test_recipe_catalog(),
    );
    crate::gameplay::ui::inspection::format_inspection_text(&document)
}

pub fn format_test_settlement_overview_body(
    world: &mut World,
    view: &crate::gameplay::ui::inspection::SettlementOverviewInspectionView,
) -> String {
    let inspection = InspectionContentView::SettlementOverview(view.clone());
    format_test_inspection_text(world, &inspection).1
}

pub fn collect_inspection_view(
    world: &mut World,
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> InspectionContentView {
    with_inspection_projection_queries(world, |queries| {
        inspection_read_model::collect_inspection_content_view(
            queries,
            diagnostics,
            queries.selected_inspectable_entity(),
        )
    })
}

pub fn build_inspection_text(
    world: &mut World,
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> (String, String) {
    let view = collect_inspection_view(world, diagnostics);
    format_test_inspection_text(world, &view)
}

pub fn inspection_panel_document_root(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<crate::gameplay::ui::inspection::InspectionDocumentWidgetRoot>>()
        .single(world)
        .unwrap()
}

pub fn inspection_panel_texts(world: &mut World) -> Vec<String> {
    let root = inspection_panel_document_root(world);
    let mut texts = Vec::new();
    collect_descendant_texts(world, root, &mut texts);
    texts
}

pub fn inspection_panel_chip_resources(world: &mut World) -> Vec<ResourceId> {
    let root = inspection_panel_document_root(world);
    let mut resources = Vec::new();
    collect_visible_resource_chips(world, root, &mut resources);
    resources
}

pub fn inspection_panel_chip_text(world: &mut World, resource: ResourceId) -> String {
    let root = inspection_panel_document_root(world);
    let chip_entity =
        find_visible_resource_chip_entity(world, root, resource).expect("expected resource chip");
    let children = world.get::<Children>(chip_entity).unwrap();

    children
        .iter()
        .find_map(|child| {
            world
                .get::<HudResourceChipText>(child)
                .and_then(|_| world.get::<Text>(child).map(|text| text.0.clone()))
        })
        .unwrap()
}

pub fn build_citizen_inspection(world: &mut World, citizen: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::collect_citizen_inspection_view(queries, citizen)
    });
    let inspection = InspectionContentView::Citizen(view);
    format_test_inspection_text(world, &inspection)
}

pub fn build_wildlife_inspection(world: &mut World, wildlife: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::collect_wildlife_inspection_view(queries, wildlife)
    });
    let inspection = InspectionContentView::Wildlife(view);
    format_test_inspection_text(world, &inspection)
}

pub fn build_site_inspection(world: &mut World, site: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::try_collect_site_inspection_view(queries, site)
            .unwrap_or_else(|| panic!("missing structure context for construction site {:?}", site))
    });
    let inspection = InspectionContentView::ConstructionSite(view);
    format_test_inspection_text(world, &inspection)
}

pub fn build_building_inspection(world: &mut World, building: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::try_collect_building_inspection_view(queries, building)
            .unwrap_or_else(|| panic!("missing structure context for building {:?}", building))
    });
    let inspection = InspectionContentView::Building(view);
    format_test_inspection_text(world, &inspection)
}

pub fn build_starter_stash_inspection(world: &mut World, stash: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::collect_starter_stash_inspection_view(queries, stash)
    });
    let inspection = InspectionContentView::StarterStash(view);
    format_test_inspection_text(world, &inspection)
}

pub fn build_resource_node_inspection(world: &mut World, node: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::collect_resource_node_inspection_view(queries, node)
    });
    let inspection = InspectionContentView::ResourceNode(view);
    format_test_inspection_text(world, &inspection)
}

pub fn build_cultivated_field_inspection(world: &mut World, field: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::collect_cultivated_field_inspection_view(queries, field)
            .expect("expected cultivated field inspection data")
    });
    let inspection = InspectionContentView::CultivatedField(view);
    format_test_inspection_text(world, &inspection)
}

pub fn build_job_inspection(world: &mut World, job: Entity) -> (String, String) {
    let view = with_inspection_projection_queries(world, |queries| {
        inspection_read_model::collect_job_inspection_view(queries, job)
    });
    let inspection = InspectionContentView::Job(view);
    format_test_inspection_text(world, &inspection)
}

pub fn expect_job_inspection(view: InspectionContentView) -> JobInspectionView {
    match view {
        InspectionContentView::Job(view) => view,
        other => panic!("expected typed job inspection, got {other:?}"),
    }
}

pub fn expect_citizen_inspection(view: InspectionContentView) -> CitizenInspectionView {
    match view {
        InspectionContentView::Citizen(view) => view,
        other => panic!("expected typed citizen inspection, got {other:?}"),
    }
}

pub fn expect_wildlife_inspection(view: InspectionContentView) -> WildlifeInspectionView {
    match view {
        InspectionContentView::Wildlife(view) => view,
        other => panic!("expected typed wildlife inspection, got {other:?}"),
    }
}

pub fn expect_building_inspection(view: InspectionContentView) -> BuildingInspectionView {
    match view {
        InspectionContentView::Building(view) => view,
        other => panic!("expected typed building inspection, got {other:?}"),
    }
}

pub fn expect_starter_stash_inspection(view: InspectionContentView) -> StarterStashInspectionView {
    match view {
        InspectionContentView::StarterStash(view) => view,
        other => panic!("expected typed starter stash inspection, got {other:?}"),
    }
}

pub fn expect_resource_node_inspection(view: InspectionContentView) -> ResourceNodeInspectionView {
    match view {
        InspectionContentView::ResourceNode(view) => view,
        other => panic!("expected typed resource inspection, got {other:?}"),
    }
}

pub fn expect_cultivated_field_inspection(
    view: InspectionContentView,
) -> CultivatedFieldInspectionView {
    match view {
        InspectionContentView::CultivatedField(view) => view,
        other => panic!("expected typed cultivated field inspection, got {other:?}"),
    }
}

pub fn expect_construction_site_inspection(
    view: InspectionContentView,
) -> ConstructionSiteInspectionView {
    match view {
        InspectionContentView::ConstructionSite(view) => view,
        other => panic!("expected typed site inspection, got {other:?}"),
    }
}

pub fn expect_overview_economy(
    view: SettlementOverviewEconomyView,
) -> SettlementEconomyDiagnostics {
    match view {
        SettlementOverviewEconomyView::Economy(economy) => economy,
        other @ SettlementOverviewEconomyView::Unavailable => {
            panic!("expected typed overview economy, got {other:?}")
        }
    }
}

pub fn collect_building_inspection_view(
    queries: &crate::gameplay::read_model::inspection::InspectionProjectionQueries,
    building: Entity,
) -> BuildingInspectionView {
    inspection_read_model::try_collect_building_inspection_view(queries, building)
        .unwrap_or_else(|| panic!("missing structure context for building {:?}", building))
}

pub fn collect_site_inspection_view(
    queries: &crate::gameplay::read_model::inspection::InspectionProjectionQueries,
    site: Entity,
) -> ConstructionSiteInspectionView {
    inspection_read_model::try_collect_site_inspection_view(queries, site)
        .unwrap_or_else(|| panic!("missing structure context for construction site {:?}", site))
}

pub fn fixture_public_storage(
    fixture: &mut UiInspectionFixture,
) -> crate::gameplay::read_model::diagnostics::PublicStorageState {
    let settlement = fixture.settlement();
    let world = fixture.world_mut();
    let mut system_state = SystemState::<
        crate::gameplay::read_model::diagnostics::EconomyDiagnosticsQueries,
    >::new(world);
    let queries = system_state.get(world);
    queries.collect_public_storage_state(settlement)
}

pub fn fixture_structure_availability(
    fixture: &mut UiInspectionFixture,
    building: &BuildingContentId,
) -> crate::gameplay::read_model::diagnostics::StructureAvailability {
    let settlement = fixture.settlement();
    let world = fixture.world_mut();
    ensure_ui_test_bootstrap(world);
    let mut system_state = SystemState::<
        crate::gameplay::read_model::diagnostics::EconomyDiagnosticsQueries,
    >::new(world);
    let queries = system_state.get(world);
    queries.settlement_structure_availability(settlement, building.clone())
}

pub fn fixture_production_support_status(
    fixture: &mut UiInspectionFixture,
    public_storage: crate::gameplay::read_model::diagnostics::PublicStorageState,
    source_mix: &[(ResourceId, ResourceSourceStatus)],
    resource: ResourceId,
) -> Option<crate::gameplay::read_model::diagnostics::RecipeSupportStatus> {
    let settlement = fixture.settlement();
    let world = fixture.world_mut();
    ensure_ui_test_bootstrap(world);
    let mut system_state =
        SystemState::<crate::gameplay::read_model::diagnostics::RecipeStatusQueries>::new(world);
    let queries = system_state.get(world);
    crate::gameplay::read_model::diagnostics::production_support_status(
        &queries,
        settlement,
        public_storage,
        source_mix,
        resource,
    )
}

pub fn selected_fixture_inspection<T>(
    fixture: &mut UiInspectionFixture,
    entity: Entity,
    read: impl FnOnce(&mut UiInspectionFixture) -> T,
) -> T {
    fixture.select_entity(entity);
    read(fixture)
}

pub fn projected_fixture_inspection<T>(
    fixture: &mut UiInspectionFixture,
    read: impl for<'w, 's> FnOnce(
        &crate::gameplay::read_model::inspection::InspectionProjectionQueries<'w, 's>,
    ) -> T,
) -> T {
    with_inspection_projection_queries(fixture.world_mut(), read)
}

pub fn formatted_fixture_inspection<T>(
    fixture: &mut UiInspectionFixture,
    entity: Entity,
    build: impl FnOnce(&mut World, Entity) -> T,
) -> T {
    build(fixture.world_mut(), entity)
}

pub fn selected_job_inspection(fixture: &mut UiInspectionFixture) -> JobInspectionView {
    expect_job_inspection(fixture.inspection_view())
}

pub fn selected_citizen_inspection(fixture: &mut UiInspectionFixture) -> CitizenInspectionView {
    expect_citizen_inspection(fixture.inspection_view())
}

pub fn selected_wildlife_inspection(fixture: &mut UiInspectionFixture) -> WildlifeInspectionView {
    expect_wildlife_inspection(fixture.inspection_view())
}

fn collect_descendant_texts(world: &World, entity: Entity, texts: &mut Vec<String>) {
    let Some(children) = world.get::<Children>(entity) else {
        return;
    };

    for child in children.iter() {
        if let Some(text) = world.get::<Text>(child) {
            texts.push(text.0.clone());
        }
        collect_descendant_texts(world, child, texts);
    }
}

fn collect_visible_resource_chips(world: &World, entity: Entity, resources: &mut Vec<ResourceId>) {
    let Some(children) = world.get::<Children>(entity) else {
        return;
    };

    for child in children.iter() {
        if let (Some(chip), Some(node)) = (
            world.get::<HudResourceChip>(child),
            world.get::<Node>(child),
        ) && node.display != Display::None
        {
            resources.push(chip.resource);
        }
        collect_visible_resource_chips(world, child, resources);
    }
}

fn find_visible_resource_chip_entity(
    world: &World,
    entity: Entity,
    resource: ResourceId,
) -> Option<Entity> {
    let children = world.get::<Children>(entity)?;

    for child in children.iter() {
        if let (Some(chip), Some(node)) = (
            world.get::<HudResourceChip>(child),
            world.get::<Node>(child),
        ) && chip.resource == resource
            && node.display != Display::None
        {
            return Some(child);
        }
        if let Some(found) = find_visible_resource_chip_entity(world, child, resource) {
            return Some(found);
        }
    }

    None
}

pub fn selected_resource_node_inspection(
    fixture: &mut UiInspectionFixture,
) -> ResourceNodeInspectionView {
    expect_resource_node_inspection(fixture.inspection_view())
}

pub fn selected_starter_stash_inspection(
    fixture: &mut UiInspectionFixture,
) -> StarterStashInspectionView {
    expect_starter_stash_inspection(fixture.inspection_view())
}
