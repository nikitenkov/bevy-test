// Keep the shared UI test vocabulary local to the UI test family.

use super::support::*;
use super::{hud, inspection, presentation};
use crate::gameplay::settlement::ResourceSummary;

const FOLLOW_UP_STORAGE_HUT_ANCHOR: GridPosition = GridPosition::new(14, 10);

fn follow_up_storage_hut_completion_spec() -> ScenarioBuildCompletionSpec {
    ScenarioBuildCompletionSpec::new(
        crate::gameplay::construction::prelude::BuildingContentId::from("storage_hut"),
        FOLLOW_UP_STORAGE_HUT_ANCHOR,
        test_id("sticks"),
        GuidedProbeWindow::FollowUpStorageCompletionBudget.steps(),
        "storage hut missing after progression placement",
    )
}

const fn required_owned_target_for_fetchable_budget(
    summary: ResourceSummary,
    required_fetchable: u32,
) -> u32 {
    required_fetchable.saturating_add(summary.reserved_or_committed)
}

fn queue_follow_up_storage_hut(app: &mut App, settlement: Entity) {
    let building = crate::gameplay::construction::prelude::BuildingContentId::from("storage_hut");
    ensure_player_building_unlocked(app.world_mut(), &building);
    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building,
        anchor: FOLLOW_UP_STORAGE_HUT_ANCHOR,
    });
    run_fixed_steps(app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(app);
}

fn seed_public_storage_resource(app: &mut App, resource: ResourceId, amount: u32) {
    let world = app.world_mut();
    let current_time = world
        .get_resource::<GameTime>()
        .copied()
        .unwrap_or_default();
    let game_time_config = world
        .get_resource::<GameTimeConfig>()
        .copied()
        .unwrap_or_default();
    let public_storage = world
        .query_filtered::<Entity, (With<Inventory>, With<StorageAccess>)>()
        .iter(world)
        .find(|entity| world.get::<StorageAccess>(*entity) == Some(&StorageAccess::Public))
        .expect("guided progression should retain at least one public storage");
    world
        .get_mut::<Inventory>(public_storage)
        .expect("public storage should have an inventory")
        .add_at_time(resource, amount, current_time, &game_time_config);
    run_update_step_with_runtime_invariants(app);
}

fn seed_follow_up_build_food_buffer(app: &mut App) {
    seed_public_storage_resource(app, test_id("cooked_fish"), 8);
}

fn assert_crafters_hut_crafts_workstation_recipe(
    app: &mut App,
    settlement: Entity,
    anchor: GridPosition,
    recipe: crate::gameplay::crafting::RecipeId,
    output_resource: ResourceId,
    required_inputs: &[(ResourceId, u32)],
) -> Entity {
    let building = {
        let world = app.world_mut();
        world
            .query::<(Entity, &GridPosition, &Building)>()
            .iter(world)
            .find(|(_, pos, building)| {
                **pos == anchor
                    && *building.content_id()
                        == crate::gameplay::construction::prelude::BuildingContentId::from(
                            "crafters_hut",
                        )
            })
            .map(|(e, _, _)| e)
            .expect("crafter's hut should exist at anchor")
    };

    {
        let world = app.world_mut();
        let input = workstation_buffer_entities(&*world, building)
            .expect("crafter's hut should expose buffer entities")
            .input();
        let mut input_inventory = world.get_mut::<Inventory>(input).unwrap();
        for (resource, amount) in required_inputs {
            add_inventory_resource(&mut input_inventory, *resource, *amount);
        }
    }

    let _citizen = {
        let world = app.world_mut();
        world
            .spawn((
                CitizenBundle::new("Crafter", settlement),
                GridPosition(anchor.0 + IVec2::new(0, -1)),
            ))
            .id()
    };

    for _ in 0..180 {
        run_gameplay_steps(app, 1, Duration::from_secs(1));

        let world = app.world_mut();
        let output_public = world
            .get::<crate::gameplay::economy::SettlementStorageSummary>(settlement)
            .and_then(|summary| summary.get(output_resource))
            .map_or(0, |resource| resource.fetchable_public);
        if let Some((job, _lifecycle)) = world
            .query_filtered::<(
                Entity,
                &BelongsToSettlement,
                &JobKind,
                &JobLifecycle,
                Option<&JobRecipe>,
                Option<&JobSource>,
                Option<&JobRecipeExecutionContext>,
            ), With<SettlementJob>>()
            .iter(world)
            .find_map(
                |(job, belongs_to, kind, lifecycle, job_recipe, source, execution_context)| {
                    (belongs_to.settlement() == settlement
                        && *kind == JobKind::RecipeExecution
                        && job_recipe.is_some_and(|job_recipe| *job_recipe == JobRecipe(recipe))
                        && source.is_some_and(|source| {
                            *source == JobSource(JobEndpoint::Entity(building))
                        })
                        && execution_context.is_some_and(|execution_context| {
                            execution_context.0 == RecipeExecutionContext::Workstation
                        }))
                    .then_some((job, *lifecycle))
                },
            )
            .filter(|(_, lifecycle)| {
                output_public > 0
                    && matches!(
                        *lifecycle,
                        JobLifecycle::Completed | JobLifecycle::Cancelled
                    )
            })
        {
            return job;
        }
    }

    let world = app.world_mut();
    let summary = world
        .get::<crate::gameplay::economy::SettlementStorageSummary>(settlement)
        .expect("settlement should expose storage summaries");
    let summary_debug = format!("{summary:?}");
    let buffers = workstation_buffers_snapshot(world, building).unwrap();
    let buffers_debug = format!("{buffers:?}");
    let recipe_jobs = world
        .query_filtered::<(
            Entity,
            &BelongsToSettlement,
            &JobKind,
            &JobLifecycle,
            Option<&JobRecipe>,
            Option<&ClaimedByWorker>,
            Option<&JobSource>,
            Option<&JobRecipeExecutionContext>,
        ), With<SettlementJob>>()
        .iter(world)
        .filter_map(
            |(
                job,
                belongs_to,
                kind,
                lifecycle,
                job_recipe,
                claimed_by,
                source,
                execution_context,
            )| {
                (belongs_to.settlement() == settlement
                    && *kind == JobKind::RecipeExecution
                    && job_recipe.is_some_and(|job_recipe| *job_recipe == JobRecipe(recipe)))
                .then_some((
                    job,
                    *lifecycle,
                    claimed_by.map(|claimed_by| claimed_by.worker()),
                    source.copied(),
                    execution_context.copied(),
                ))
            },
        )
        .collect::<Vec<_>>();
    panic!(
        "AI should have completed workstation recipe {recipe:?}; summary={summary_debug}, buffers={buffers_debug}, recipe_jobs={recipe_jobs:?}"
    );
}

fn settlement_production_support_status(
    app: &mut App,
    settlement: Entity,
    resource: ResourceId,
) -> Option<RecipeSupportStatus> {
    let public_storage = {
        let world = app.world_mut();
        crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
        let mut system_state = SystemState::<EconomyDiagnosticsQueries>::new(world);
        let queries = system_state.get(world);
        queries.collect_public_storage_state(settlement)
    };

    let world = app.world_mut();
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
    let mut system_state = SystemState::<RecipeStatusQueries>::new(world);
    let queries = system_state.get(world);
    production_support_status(&queries, settlement, public_storage, &[], resource)
}

fn assert_storage_hut_usable_by_ai(app: &mut App, settlement: Entity, anchor: GridPosition) {
    let stored_resource = test_id("primitive_knife");
    let (building, start_position, start_physical_position) = {
        let world = app.world_mut();
        let (building, building_rect) = world
            .query::<(Entity, &GridPosition, &Building)>()
            .iter(world)
            .find(|(_, pos, building)| {
                **pos == anchor
                    && *building.content_id()
                        == crate::gameplay::construction::prelude::BuildingContentId::from(
                            "storage_hut",
                        )
            })
            .map(|(entity, position, building)| {
                let footprint = world
                    .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
                    .definition(building.content_id())
                    .expect("storage hut should exist in the construction catalog")
                    .footprint;
                (
                    entity,
                    GridRect::new(position.0.x, position.0.y, footprint.x, footprint.y),
                )
            })
            .expect("storage hut should exist at anchor");
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .expect("acceptance tests should have a world navigation grid");
        let start_position = navigation
            .interaction_cells(building_rect)
            .into_iter()
            .next()
            .expect("storage hut should expose at least one interaction cell");
        let start_physical_position = navigation.cell_center(start_position);
        (building, start_position, start_physical_position)
    };

    let citizen = {
        let world = app.world_mut();
        let citizen = world
            .spawn((
                CitizenBundle::new("Usability Tester", settlement),
                start_position,
                PhysicalPosition(start_physical_position),
                PreviousPhysicalPosition(start_physical_position),
                Inventory::default(),
            ))
            .id();

        let mut inventory = world.get_mut::<Inventory>(citizen).unwrap();
        add_inventory_resource(&mut inventory, stored_resource, 1);

        world.entity_mut(citizen).insert(StorageAccess::InTransit);

        citizen
    };

    let recovery_job = {
        let world = app.world_mut();
        world
            .spawn((
                SettlementJobBundle::new("Return tool", settlement),
                JobKind::HaulToPublicStorage,
                JobLifecycle::Claimed,
                JobSource(JobEndpoint::Entity(citizen)),
                JobDestination(JobEndpoint::AnyPublicStorage),
                ClaimedByWorker(citizen),
                JobResourceAmount {
                    resource: stored_resource,
                    amount: 1,
                },
                JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 2),
            ))
            .id()
    };
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(recovery_job));

    for _ in 0..40 {
        run_gameplay_steps(app, 1, Duration::from_secs(1));

        let world = app.world_mut();
        let inventory = world
            .get::<Inventory>(building)
            .expect("building should have inventory");
        if inventory.amount(stored_resource) > 0 {
            return;
        }
    }

    let world = app.world_mut();
    let inventory = world
        .get::<Inventory>(building)
        .expect("building should have inventory");
    panic!(
        "AI should have deposited the carried tool into the new storage hut; inventory={inventory:?}"
    );
}

mod build_placement;
mod guided_progression;
mod inspection_flows;
mod management_overlays;
