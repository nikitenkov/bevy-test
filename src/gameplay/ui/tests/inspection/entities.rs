use super::*;
use crate::gameplay::construction::components::ActiveBuilders;
use crate::gameplay::ui::inspection::FieldWorkSessionSummaryView;
use crate::prelude::*;

#[test]
fn inspectable_entity_classifier_covers_supported_families_in_shared_order() {
    let mut fixture = UiInspectionFixture::new();
    let citizen = fixture.citizen("Aster", GridPosition::new(1, 1));
    let wildlife = fixture.wildlife(
        WildlifeSpeciesId::from_authored_key("deer"),
        GridPosition::new(2, 1),
    );
    let building = fixture.crafter_hut();
    let site =
        fixture.construction_site(building_content_id("crafters_hut"), GridPosition::new(2, 2));
    let resource_node = fixture.berry_bush(GridPosition::new(3, 3), 2);
    let stash = fixture.starter_stash(GridPosition::new(4, 4));
    let job = fixture.job("Harvest", JobKind::Harvest);

    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(
            fixture.world(),
            citizen,
        ),
        Some(crate::gameplay::presentation::support::InspectableEntity::Citizen(citizen))
    );
    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(
            fixture.world(),
            wildlife,
        ),
        Some(crate::gameplay::presentation::support::InspectableEntity::Wildlife(wildlife))
    );
    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(fixture.world(), site,),
        Some(crate::gameplay::presentation::support::InspectableEntity::ConstructionSite(site))
    );
    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(
            fixture.world(),
            building,
        ),
        Some(crate::gameplay::presentation::support::InspectableEntity::Building(building))
    );
    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(
            fixture.world(),
            resource_node,
        ),
        Some(
            crate::gameplay::presentation::support::InspectableEntity::ResourceNode(resource_node,)
        )
    );
    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(fixture.world(), job,),
        Some(crate::gameplay::presentation::support::InspectableEntity::Job(job))
    );
    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(fixture.world(), stash,),
        Some(crate::gameplay::presentation::support::InspectableEntity::StarterStash(stash))
    );
}

#[test]
fn selected_building_placeholder_without_structure_context_surfaces_missing_inspectable_data() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let broken_building = fixture
        .world_mut()
        .spawn((BuildingPlaceholder, BelongsToSettlement(settlement)))
        .id();
    fixture.select_entity(broken_building);

    let world = fixture.world_mut();
    let diagnostics = collect_settlement_diagnostics_snapshot(world, Some(settlement));

    assert_eq!(
        collect_inspection_view(world, &diagnostics),
        InspectionContentView::MissingInspectableData
    );
}

#[test]
fn selected_starter_stash_inspection_reports_public_inventory_and_formats_contents() {
    let mut fixture = UiInspectionFixture::new();
    let mut stored = Inventory::default();
    add_inventory_resource(&mut stored, test_id("sticks"), 6);
    add_inventory_resource(&mut stored, test_id("stone"), 3);
    let stash = fixture.public_stash_with_inventory(GridPosition::new(4, 4), stored.clone());

    let view = selected_fixture_inspection(&mut fixture, stash, selected_starter_stash_inspection);
    assert_eq!(view.name, "Starter Stash");
    assert_eq!(view.storage.access, StorageAccess::Public);
    assert_eq!(view.storage.stored, stored);

    let collected = projected_fixture_inspection(&mut fixture, |queries| {
        collect_starter_stash_inspection_view(queries, stash)
    });
    assert_eq!(collected, view);

    let (title, body) =
        formatted_fixture_inspection(&mut fixture, stash, build_starter_stash_inspection);
    assert_eq!(title, "Starter Stash");
    assert!(body.contains("Access: public"));
    assert!(body.contains("Stored: 6 Sticks, 3 Stone"));
}

#[test]
fn selected_starter_stash_inspection_renders_resource_chips_for_stored_inventory() {
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let mut app = bootstrapped_gameplay_app();
    let stash = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<StarterStash>>()
            .single(world)
            .unwrap()
    };

    {
        let world = app.world_mut();
        let mut stored = Inventory::default();
        add_inventory_resource(&mut stored, sticks, 6);
        add_inventory_resource(&mut stored, stone, 3);
        *world.get_mut::<Inventory>(stash).unwrap() = stored;
        world.resource_mut::<UiState>().selected_entity = Some(stash);
    }

    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert!(
        inspection_panel_texts(world)
            .iter()
            .any(|text| text == "Access: public")
    );
    let rendered_resources = inspection_panel_chip_resources(world);
    assert!(rendered_resources.contains(&sticks));
    assert!(rendered_resources.contains(&stone));
}

#[test]
fn selected_starter_stash_inspection_keeps_placeholder_inventory_resources_readable() {
    let apples = test_id("apples");
    let mut app = bootstrapped_gameplay_app();
    let stash = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<StarterStash>>()
            .single(world)
            .unwrap()
    };

    {
        let world = app.world_mut();
        let mut stored = Inventory::default();
        add_inventory_resource(&mut stored, apples, 6);
        *world.get_mut::<Inventory>(stash).unwrap() = stored;
        world.resource_mut::<UiState>().selected_entity = Some(stash);
    }

    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert!(
        inspection_panel_chip_resources(world).contains(&apples),
        "placeholder inventory resources should render through the shared inspection chip path"
    );
    assert_eq!(inspection_panel_chip_text(world, apples), "6 Apples");
}

#[test]
fn portable_recipe_job_and_citizen_inspection_surface_handcraft_context() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let world = fixture.world_mut();
    world.insert_resource(UiState::default());
    let job = world
        .spawn((
            SettlementJobBundle::new("Handcraft harpoon", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(60),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ))
        .id();
    let citizen = world
        .spawn((
            CitizenBundle::new("Aster", settlement),
            Health {
                current: 72.0,
                max: 90.0,
            },
            CurrentIntention::ExecuteSettlementJob(job),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Job(job),
                vec![ActivityPrimitive::instant(PerformPortableRecipeWork {
                    recipe: CRAFT_WOODEN_HARPOON,
                    amount: 60,
                })],
            ),
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("sticks"), 2);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();
    world.entity_mut(job).insert(ClaimedByWorker(citizen));

    let view = selected_fixture_inspection(&mut fixture, job, selected_job_inspection);
    assert_eq!(view.source, JobEndpointView::AnyPublicStorage);
    assert_eq!(view.destination, JobEndpointView::AnyPublicStorage);
    assert_eq!(
        view.assigned_worker,
        WorkerAssignmentView::Assigned("Aster".to_string())
    );
    assert_eq!(
        view.recipe,
        Some(JobRecipeSnapshot {
            recipe: CRAFT_WOODEN_HARPOON,
            execution_context: RecipeExecutionContext::Portable,
            phase: crate::gameplay::jobs::RecipeExecutionPhase::Attended,
        })
    );

    let job_view = projected_fixture_inspection(&mut fixture, |queries| {
        collect_job_inspection_view(queries, job)
    });
    assert_eq!(job_view.source, JobEndpointView::AnyPublicStorage);
    assert_eq!(job_view.destination, JobEndpointView::AnyPublicStorage);

    let (_job_title, job_body) =
        formatted_fixture_inspection(&mut fixture, job, build_job_inspection);
    assert!(job_body.contains("Execution: Portable"));
    assert!(job_body.contains("Recipe: Wooden Harpoon"));

    let view = selected_fixture_inspection(&mut fixture, citizen, selected_citizen_inspection);
    assert_eq!(view.household, HouseholdInspectionView::None);
    assert_eq!(
        view.intention,
        CitizenIntentionView::ExecuteSettlementJob {
            job_name: "Handcraft harpoon".to_string(),
        }
    );
    assert_eq!(
        view.activity,
        Some(CitizenActivityView::PortableRecipeWork {
            recipe: CRAFT_WOODEN_HARPOON,
            amount: 60,
        })
    );
    assert_eq!(
        view.claimed_jobs,
        vec![NamedEntityView {
            name: "Handcraft harpoon".to_string(),
        }]
    );
    assert_eq!(view.carried.amount(test_id("sticks")), 2);
    assert_eq!(
        view.health,
        Health {
            current: 72.0,
            max: 90.0,
        }
    );

    let citizen_view = projected_fixture_inspection(&mut fixture, |queries| {
        collect_citizen_inspection_view(queries, citizen)
    });
    assert_eq!(citizen_view.household, HouseholdInspectionView::None);
    assert_eq!(
        citizen_view.health,
        Health {
            current: 72.0,
            max: 90.0,
        }
    );
    assert_eq!(citizen_view.carried.amount(test_id("sticks")), 2);

    let (_citizen_title, citizen_body) =
        formatted_fixture_inspection(&mut fixture, citizen, build_citizen_inspection);
    assert!(citizen_body.contains("Intention: Handcraft harpoon"));
    assert!(citizen_body.contains("Activity: Handcraft Wooden Harpoon (60 work)"));
    assert!(citizen_body.contains("Health: 72/90"));
    assert!(citizen_body.contains("Carried: 2 Sticks"));
    assert!(citizen_body.contains("Life Stage: Adult"));
}

#[test]
fn grain_recipe_job_and_citizen_inspection_distinguish_threshing_from_porridge() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let campfire = fixture.building(building_kind("campfire"), GridPosition::new(2, 2));
    let world = fixture.world_mut();
    world.insert_resource(UiState::default());

    let thresh_job = world
        .spawn((
            SettlementJobBundle::new("Thresh barley", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(40),
            JobRecipe(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ))
        .id();
    let thresh_worker = world
        .spawn((
            CitizenBundle::new("Aster", settlement),
            Health {
                current: 72.0,
                max: 90.0,
            },
            CurrentIntention::ExecuteSettlementJob(thresh_job),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Job(thresh_job),
                vec![ActivityPrimitive::instant(PerformPortableRecipeWork {
                    recipe: crate::gameplay::crafting::THRESH_BARLEY_SHEAVES,
                    amount: 40,
                })],
            ),
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("barley_sheaf"), 2);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();
    world
        .entity_mut(thresh_job)
        .insert(ClaimedByWorker(thresh_worker));

    let porridge_job = world
        .spawn((
            SettlementJobBundle::new("Cook porridge", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::Entity(campfire)),
            JobWorkAmount(60),
            JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ))
        .id();
    let porridge_worker = world
        .spawn((
            CitizenBundle::new("Bryn", settlement),
            Health {
                current: 80.0,
                max: 90.0,
            },
            CurrentIntention::ExecuteSettlementJob(porridge_job),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Job(porridge_job),
                vec![ActivityPrimitive::instant(
                    crate::gameplay::ai::PerformRecipeWork {
                        workstation: campfire,
                        workbench: campfire,
                        recipe: crate::gameplay::crafting::COOK_BARLEY_PORRIDGE,
                        amount: 60,
                    },
                )],
            ),
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("barley_grain"), 2);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();
    world
        .entity_mut(porridge_job)
        .insert(ClaimedByWorker(porridge_worker));

    let (_thresh_title, thresh_job_body) =
        formatted_fixture_inspection(&mut fixture, thresh_job, build_job_inspection);
    assert!(thresh_job_body.contains("Recipe: Thresh Barley Sheaves"));

    let (_thresh_worker_title, thresh_worker_body) =
        formatted_fixture_inspection(&mut fixture, thresh_worker, build_citizen_inspection);
    assert!(thresh_worker_body.contains("Activity: Handcraft Thresh Barley Sheaves (40 work)"));

    let (_porridge_title, porridge_job_body) =
        formatted_fixture_inspection(&mut fixture, porridge_job, build_job_inspection);
    assert!(porridge_job_body.contains("Recipe: Cook Barley Porridge"));

    let (_porridge_worker_title, porridge_worker_body) =
        formatted_fixture_inspection(&mut fixture, porridge_worker, build_citizen_inspection);
    assert!(
        porridge_worker_body.contains("Activity: Run Cook Barley Porridge at Campfire (60 work)")
    );
}

#[test]
fn blocked_grain_recipe_job_inspection_names_missing_inputs_by_recipe_stage() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let campfire = fixture.building(building_kind("campfire"), GridPosition::new(2, 2));
    let world = fixture.world_mut();

    let thresh_job = world
        .spawn((
            SettlementJobBundle::new("Blocked thresh barley", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(40),
            JobRecipe(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobBlockedBy(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            }),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ))
        .id();
    let porridge_job = world
        .spawn((
            SettlementJobBundle::new("Blocked cook porridge", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::Entity(campfire)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(60),
            JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            JobBlockedBy(JobBlocker::WorkstationInvalid {
                workstation: campfire,
                reason: WorkstationJobBlocker::MissingWorkbenchInputs,
            }),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ))
        .id();

    let (_thresh_title, thresh_body) =
        formatted_fixture_inspection(&mut fixture, thresh_job, build_job_inspection);
    assert!(
        thresh_body.contains("Blocker: missing Barley Sheaf for Thresh Barley Sheaves"),
        "{thresh_body}"
    );

    let (_porridge_title, porridge_body) =
        formatted_fixture_inspection(&mut fixture, porridge_job, build_job_inspection);
    assert!(
        porridge_body
            .contains("Blocker: workbench waiting for Barley Grain for Cook Barley Porridge"),
        "{porridge_body}"
    );
}

#[test]
fn blocked_porridge_job_inspection_reports_full_campfire_output() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let campfire = fixture.building(building_kind("campfire"), GridPosition::new(2, 2));
    let world = fixture.world_mut();

    let porridge_job = world
        .spawn((
            SettlementJobBundle::new("Blocked cook porridge", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::Entity(campfire)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(60),
            JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            JobBlockedBy(JobBlocker::WorkstationInvalid {
                workstation: campfire,
                reason: WorkstationJobBlocker::OutputBlocked,
            }),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ))
        .id();

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, porridge_job, build_job_inspection);
    assert!(
        body.contains("Blocker: Barley Porridge output blocked for Cook Barley Porridge"),
        "{body}"
    );
}

#[test]
fn selected_wildlife_inspection_surfaces_species_and_shared_need_state() {
    let mut fixture = UiInspectionFixture::new();
    let wildlife = fixture.wildlife(
        WildlifeSpeciesId::from_authored_key("wild_pig"),
        GridPosition::new(6, 7),
    );
    {
        let world = fixture.world_mut();
        let mut needs = Needs::default();
        needs.get_mut(need_ids::THIRST).current = 56.0;
        world.entity_mut(wildlife).insert((
            Health {
                current: 42.0,
                max: 60.0,
            },
            CurrentIntention::SatisfyNeed(need_ids::THIRST),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::THIRST),
                vec![
                    ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(
                        4, 6, 3, 2,
                    ))),
                    ActivityPrimitive::instant(Drink {
                        need: need_ids::THIRST,
                        relief: 70.0,
                    }),
                ],
            ),
            needs,
        ));
    }

    let view = selected_fixture_inspection(&mut fixture, wildlife, selected_wildlife_inspection);
    assert_eq!(
        view.species,
        WildlifeSpeciesView::Known {
            id: WildlifeSpeciesId::from_authored_key("wild_pig"),
            label: "Wild Pig".to_string(),
        }
    );
    assert_eq!(view.life_state, LifeState::Alive);
    assert_eq!(
        view.intention,
        CitizenIntentionView::SatisfyNeed(need_ids::THIRST)
    );
    assert_eq!(
        view.activity,
        Some(CitizenActivityView::MoveToArea {
            center_x: 5,
            center_y: 7,
        })
    );
    assert_eq!(
        view.health,
        Health {
            current: 42.0,
            max: 60.0,
        }
    );
    assert!((view.needs.get(need_ids::THIRST).current - 56.0).abs() < f32::EPSILON);

    let (title, body) =
        formatted_fixture_inspection(&mut fixture, wildlife, build_wildlife_inspection);
    assert_eq!(title, "Wild Pig (Male)");
    assert!(!body.contains("Species: Wild Pig"));
    assert!(!body.contains("Sex: Male"));
    assert!(body.contains("Health: 42/60"));
    assert!(body.contains("Intention: Satisfy thirst"));
    assert!(body.contains("Activity: Move near (5, 7)"));
    assert!(body.contains("thirst 56/100"));
}

#[test]
fn selected_wildlife_inspection_surfaces_unavailable_species_when_missing() {
    let mut fixture = UiInspectionFixture::new();
    let wildlife = fixture.wildlife(
        WildlifeSpeciesId::from_authored_key("deer"),
        GridPosition::new(6, 7),
    );
    fixture
        .world_mut()
        .entity_mut(wildlife)
        .remove::<WildlifeSpeciesId>();

    let view = selected_fixture_inspection(&mut fixture, wildlife, selected_wildlife_inspection);
    assert_eq!(view.species, WildlifeSpeciesView::Unavailable);

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, wildlife, build_wildlife_inspection);
    assert!(!body.contains("Species: unavailable"));
}

#[test]
fn selected_wildlife_inspection_marks_debug_only_visibility_without_revealing_the_cell() {
    let mut fixture = UiInspectionFixture::new();
    fixture.with_navigation(UVec2::new(8, 8));
    let wildlife = fixture.wildlife(
        WildlifeSpeciesId::from_authored_key("deer"),
        GridPosition::new(6, 7),
    );
    {
        let world = fixture.world_mut();
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 8));
        world.insert_resource(exploration);
        world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::DebugFullVision);
    }
    let initial_visible_revision = fixture
        .world()
        .resource::<crate::gameplay::world::WorldExplorationState>()
        .visible_revision();

    let view = selected_fixture_inspection(&mut fixture, wildlife, selected_wildlife_inspection);
    assert_eq!(
        view.exploration,
        WildlifeExplorationViewState::DebugVisibleHidden
    );
    assert_eq!(
        fixture
            .world()
            .resource::<crate::gameplay::world::WorldExplorationState>()
            .visible_revision(),
        initial_visible_revision
    );

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, wildlife, build_wildlife_inspection);
    assert!(body.contains("Visibility: debug only (currently unseen)"));
}

#[test]
fn citizen_inspection_reports_family_links_and_dependents() {
    let mut app = gameplay_test_app();
    let (household, parent_a, parent_b, child) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(83), "Inspectors");
        let household = graph.household();
        let parent_a = graph.citizen("Aster");
        let parent_b = graph.citizen("Bram");
        let child = graph.citizen("Mina");
        (household, parent_a, parent_b, child)
    };

    {
        let world = app.world_mut();
        wire_household_couple(world, household, parent_a, parent_b);
        world.entity_mut(child).insert((
            CitizenLifeStage::Child,
            CitizenCapabilities::for_life_stage(CitizenLifeStage::Child),
            crate::gameplay::settlement::ChildMaturation::default(),
        ));
        wire_household_child(world, household, child, [parent_a, parent_b]);
    }

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_citizen_inspection_view(queries, parent_a)
    });
    assert_eq!(view.life_stage, CitizenLifeStage::Adult);
    assert_eq!(
        view.partner,
        Some(NamedEntityView {
            name: "Bram".to_string(),
        })
    );
    assert_eq!(
        view.dependents,
        vec![NamedEntityView {
            name: "Mina".to_string(),
        }]
    );

    let child_view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_citizen_inspection_view(queries, child)
    });
    assert_eq!(child_view.life_stage, CitizenLifeStage::Child);
    assert_eq!(
        child_view.parents,
        vec![
            NamedEntityView {
                name: "Aster".to_string(),
            },
            NamedEntityView {
                name: "Bram".to_string(),
            },
        ]
    );

    let (_title, body) = build_citizen_inspection(app.world_mut(), child);
    assert!(body.contains("Life Stage: Child"));
    assert!(body.contains("Parents: Aster, Bram"));
    assert!(body.contains("Dependents: none"));
    assert!(
        body.contains("Maturation:"),
        "Child inspection should show maturation progress, got: {}",
        body
    );
}

#[test]
fn child_inspection_shows_maturation_progress_toward_adulthood() {
    let mut app = gameplay_test_app();
    let (household, child) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(84), "Growers");
        let household = graph.household();
        let child = graph.citizen("Young");
        (household, child)
    };

    {
        let world = app.world_mut();
        world.entity_mut(child).insert((
            CitizenLifeStage::Child,
            CitizenCapabilities::for_life_stage(CitizenLifeStage::Child),
            crate::gameplay::settlement::ChildMaturation::new(
                crate::gameplay::world::GameTimeDuration::from_hours(1080),
            )
            .with_elapsed(crate::gameplay::world::GameTimeDuration::from_hours(480)),
        ));
        world
            .entity_mut(child)
            .insert(BelongsToHousehold(household));
    }

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_citizen_inspection_view(queries, child)
    });
    assert_eq!(view.life_stage, CitizenLifeStage::Child);
    let maturation = view
        .maturation
        .expect("Child should have maturation progress");
    assert_eq!(maturation.progress_display, "20 days");
    assert_eq!(maturation.required_display, "45 days");

    let (_title, body) = build_citizen_inspection(app.world_mut(), child);
    assert!(
        body.contains("Maturation: 20 days / 45 days"),
        "Child inspection should show maturation progress as '20 days / 45 days', got: {}",
        body
    );
}

#[test]
fn adult_inspection_does_not_show_maturation_line() {
    let mut app = gameplay_test_app();
    let adult = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(85), "Adults");
        graph.citizen("Grown")
    };

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_citizen_inspection_view(queries, adult)
    });
    assert_eq!(view.life_stage, CitizenLifeStage::Adult);
    assert!(
        view.maturation.is_none(),
        "Adults should not have maturation progress"
    );

    let (_title, body) = build_citizen_inspection(app.world_mut(), adult);
    assert!(
        !body.contains("Maturation:"),
        "Adult inspection should not show maturation line, got: {}",
        body
    );
}

#[test]
fn multi_cell_field_sessions_project_aggregate_activity_and_keep_member_jobs_visible() {
    let mut fixture = UiInspectionFixture::new();
    fixture.season(Season::Spring, 0);
    let settlement = fixture.settlement();
    let stash = fixture.public_stash(GridPosition::new(1, 1));
    let field = spawn_session_test_field(&mut fixture, "North Field");
    let barley_grain = test_id("barley_grain");

    let first_job = spawn_session_test_field_job(
        &mut fixture,
        field,
        "Sow (2, 2)",
        GridPosition::new(2, 2),
        barley_grain,
    );
    let second_job = spawn_session_test_field_job(
        &mut fixture,
        field,
        "Sow (3, 2)",
        GridPosition::new(3, 2),
        barley_grain,
    );
    let third_job = spawn_session_test_field_job(
        &mut fixture,
        field,
        "Sow (2, 3)",
        GridPosition::new(2, 3),
        barley_grain,
    );

    let mut carried = Inventory::default();
    add_inventory_resource(&mut carried, barley_grain, 3);
    let mut plan = CurrentActivityPlan::new(
        ActivityPlanOwner::session([first_job, second_job, third_job]),
        vec![ActivityPrimitive::instant(
            crate::gameplay::ai::PickUpFromInventory {
                source: stash,
                resource: barley_grain,
                amount: 3,
            },
        )],
    );
    assert!(plan.mark_job_completed(first_job));
    let citizen = fixture
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            CurrentIntention::ExecuteSettlementJob(first_job),
            plan,
            carried,
            StorageAccess::InTransit,
        ))
        .id();

    for job in [first_job, second_job, third_job] {
        fixture
            .world_mut()
            .entity_mut(job)
            .insert(ClaimedByWorker(citizen));
    }

    let view = selected_fixture_inspection(&mut fixture, citizen, selected_citizen_inspection);
    assert_eq!(
        view.activity,
        Some(CitizenActivityView::FieldWorkSession {
            field_name: "North Field".to_string(),
            step: FieldWorkStep::Sowing,
            session: FieldWorkSessionSummaryView {
                total_cells: 3,
                completed_cells: 1,
                current_target_cell: GridPosition::new(3, 2),
                carried_payload: Some(ResourceAmountView {
                    resource: barley_grain,
                    amount: 3,
                }),
            },
        })
    );
    assert_eq!(
        view.claimed_jobs,
        vec![
            NamedEntityView {
                name: "Sow (2, 2)".to_string(),
            },
            NamedEntityView {
                name: "Sow (3, 2)".to_string(),
            },
            NamedEntityView {
                name: "Sow (2, 3)".to_string(),
            },
        ]
    );

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, citizen, build_citizen_inspection);
    assert!(body.contains("Activity: Sowing North Field (3 cells)"));
    assert!(body.contains("Session: 3 cells, 1 complete"));
    assert!(body.contains("Current Target: (3, 2)"));
    assert!(body.contains("Session Cargo: 3 Barley Grain"));
    assert!(body.contains("Claimed Jobs: Sow (2, 2), Sow (3, 2), Sow (2, 3)"));
}

fn spawn_session_test_field(fixture: &mut UiInspectionFixture, name: &str) -> Entity {
    let settlement = fixture.settlement();
    let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
    fixture
        .world_mut()
        .spawn((
            Name::new(name.to_string()),
            CultivatedField,
            FieldCrop(CropId::from_authored_key("barley")),
            footprint.clone(),
            FieldCellStates::from_footprint(&footprint, Season::Spring),
            FieldLifecycleStage::Prepared,
            FieldSeasonalWorkState::new(Season::Spring),
            FieldHarvestState::default(),
            BelongsToSettlement(settlement),
        ))
        .id()
}

fn spawn_session_test_field_job(
    fixture: &mut UiInspectionFixture,
    field: Entity,
    name: &str,
    target_cell: GridPosition,
    resource: ResourceId,
) -> Entity {
    let job = fixture.job(name, JobKind::FieldWork);
    fixture.world_mut().entity_mut(job).insert((
        JobLifecycle::Claimed,
        JobSource(JobEndpoint::AnyPublicStorage),
        JobDestination(JobEndpoint::Entity(field)),
        JobResourceAmount {
            resource,
            amount: 1,
        },
        FieldWorkStep::Sowing,
        FieldWorkCell(target_cell),
    ));
    job
}

#[test]
fn selected_building_inspection_returns_a_typed_building_view_before_formatting() {
    let mut app = bootstrapped_gameplay_app();
    let hut = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Building)>()
            .iter(world)
            .find_map(|(entity, building)| {
                (*building.content_id() == building_content_id("hut")).then_some(entity)
            })
            .unwrap()
    };
    app.world_mut().resource_mut::<UiState>().selected_entity = Some(hut);

    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);
    let view = collect_inspection_view(world, &diagnostics);

    let view = expect_building_inspection(view);
    assert_eq!(view.kind, building_kind("hut"));
    assert!(view.name.contains("Hut"));
    assert!(view.station_stock.is_empty());
    assert!(view.output_buffer.is_empty());
    assert!(view.workbenches.is_empty());
    assert!(view.related_jobs.is_empty());

    let (_title, body) = build_building_inspection(world, hut);
    assert!(
        !body.contains("Kind: Hut"),
        "Building inspection should not repeat the title as a kind row, got: {}",
        body
    );
}

fn workstation_building_workbench(world: &World, building: Entity) -> Entity {
    crate::gameplay::construction::workstation_workbench_entities(world, building)
        .expect("workstation building should own workbenches")
        .iter()
        .next()
        .expect("workstation should have at least one workbench")
}

#[test]
fn workstation_building_inspection_lists_ready_workbench_progress_separately_from_station_stock() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.crafter_hut();
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    {
        let world = fixture.world_mut();
        let buffers = crate::gameplay::construction::workstation_buffer_entities(world, building)
            .expect("workstation buffers should exist");
        world
            .entity_mut(buffers.input())
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 4);
        world.entity_mut(workbench).insert((
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            },
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("sticks"), 1);
                add_inventory_resource(&mut inventory, test_id("stone"), 1);
                inventory
            },
        ));
    }

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert_eq!(view.station_stock.amount(test_id("sticks")), 4);
    assert_eq!(view.workbenches.len(), 1);
    assert_eq!(
        view.workbenches[0].recipe_label.as_deref(),
        Some("Stone Axe")
    );
    assert_eq!(
        view.workbenches[0].lifecycle,
        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready
    );
    assert_eq!(
        view.workbenches[0].input_progress,
        vec![
            crate::gameplay::ui::inspection::WorkstationInputProgressView {
                resource: test_id("sticks"),
                delivered: 1,
                required: 1,
            },
            crate::gameplay::ui::inspection::WorkstationInputProgressView {
                resource: test_id("stone"),
                delivered: 1,
                required: 1,
            },
        ]
    );

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(body.contains("Station Stock: 4 Sticks"), "{body}");
    assert!(body.contains("Bench 1: Stone Axe (Ready)"), "{body}");
    assert!(
        body.contains("Bench 1 Inputs: 1/1 Sticks, 1/1 Stone"),
        "{body}"
    );
}

#[test]
fn citizen_inspection_labels_direct_workbench_input_delivery() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.crafter_hut();
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    let worker = fixture
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            Health {
                current: 72.0,
                max: 90.0,
            },
            CurrentIntention::Roam,
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::instant(DepositToWorkstationInput {
                    workstation: building,
                    input_target: workbench,
                    resource: test_id("stone"),
                    amount: 1,
                })],
            ),
            Inventory::default(),
            StorageAccess::InTransit,
        ))
        .id();

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, worker, build_citizen_inspection);
    assert!(
        body.contains("Activity: Load 1 Stone to workbench at Crafter's Hut"),
        "{body}"
    );
}

#[test]
fn citizen_inspection_labels_workbench_recipe_execution() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.crafter_hut();
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    let worker = fixture
        .world_mut()
        .spawn((
            CitizenBundle::new("Bryn", settlement),
            Health {
                current: 80.0,
                max: 90.0,
            },
            CurrentIntention::Roam,
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::instant(PerformRecipeWork {
                    workstation: building,
                    workbench,
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                    amount: 60,
                })],
            ),
            Inventory::default(),
            StorageAccess::InTransit,
        ))
        .id();

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, worker, build_citizen_inspection);
    assert!(
        body.contains("Activity: Run Stone Axe on workbench at Crafter's Hut (60 work)"),
        "{body}"
    );
}

#[test]
fn citizen_inspection_labels_unattended_recipe_start() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.crafter_hut();
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    let worker = fixture
        .world_mut()
        .spawn((
            CitizenBundle::new("Bryn", settlement),
            Health {
                current: 80.0,
                max: 90.0,
            },
            CurrentIntention::Roam,
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::instant(StartUnattendedRecipeProcess {
                    workstation: building,
                    workbench,
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                    amount: 60,
                    completed_job: None,
                })],
            ),
            Inventory::default(),
            StorageAccess::InTransit,
        ))
        .id();

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, worker, build_citizen_inspection);
    assert!(
        body.contains(
            "Activity: Start unattended Stone Axe on workbench at Crafter's Hut (60 work)"
        ),
        "{body}"
    );
}

#[test]
fn citizen_inspection_labels_unattended_recipe_unload() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.crafter_hut();
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    let worker = fixture
        .world_mut()
        .spawn((
            CitizenBundle::new("Bryn", settlement),
            Health {
                current: 80.0,
                max: 90.0,
            },
            CurrentIntention::Roam,
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::instant(UnloadUnattendedRecipeOutput {
                    workstation: building,
                    workbench,
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                    expected_output_amount: 2,
                    completed_job: None,
                })],
            ),
            Inventory::default(),
            StorageAccess::InTransit,
        ))
        .id();

    let (_title, body) =
        formatted_fixture_inspection(&mut fixture, worker, build_citizen_inspection);
    assert!(
        body.contains(
            "Activity: Unload completed Stone Axe from workbench at Crafter's Hut (2 output)"
        ),
        "{body}"
    );
}

#[test]
fn workstation_building_inspection_shows_waiting_workbench_inputs_without_hiding_station_stock() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.crafter_hut();
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    {
        let world = fixture.world_mut();
        let buffers = crate::gameplay::construction::workstation_buffer_entities(world, building)
            .expect("workstation buffers should exist");
        world
            .entity_mut(buffers.input())
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 4);
        world.entity_mut(workbench).insert((
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::AwaitingInputs,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            },
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("sticks"), 1);
                inventory
            },
        ));
    }

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert_eq!(view.station_stock.amount(test_id("sticks")), 4);
    assert_eq!(
        view.workbenches[0].lifecycle,
        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::AwaitingInputs
    );
    assert_eq!(
        view.workbenches[0].input_progress,
        vec![
            crate::gameplay::ui::inspection::WorkstationInputProgressView {
                resource: test_id("sticks"),
                delivered: 1,
                required: 1,
            },
            crate::gameplay::ui::inspection::WorkstationInputProgressView {
                resource: test_id("stone"),
                delivered: 0,
                required: 1,
            },
        ]
    );

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(body.contains("Station Stock: 4 Sticks"), "{body}");
    assert!(
        body.contains("Bench 1: Stone Axe (Awaiting Inputs)"),
        "{body}"
    );
    assert!(
        body.contains("Bench 1 Inputs: 1/1 Sticks, 0/1 Stone"),
        "{body}"
    );
}

#[test]
fn workstation_building_inspection_shows_unattended_passive_progress() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.building(
        BuildingContentId::from("drying_rack"),
        GridPosition::new(0, 0),
    );
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    {
        let world = fixture.world_mut();
        let buffers = crate::gameplay::construction::workstation_buffer_entities(world, building)
            .expect("workstation buffers should exist");
        world
            .entity_mut(buffers.input())
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        world.entity_mut(workbench).insert((
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
            Inventory::default(),
            crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
                crate::gameplay::crafting::DRY_FISH,
                GameTimer::new(GameTimeDuration::from_hours(3))
                    .with_elapsed(GameTimeDuration::from_hours(1)),
                [ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
        refresh_ui_test_frame(world);
    }

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert_eq!(view.station_stock.amount(test_id("raw_fish")), 2);
    assert!(view.workbenches[0].input_progress.is_empty());
    assert_eq!(
        view.workbenches[0].passive_progress,
        Some(
            crate::gameplay::ui::inspection::WorkstationPassiveProgressView {
                elapsed: GameTimeDuration::from_hours(1),
                required: GameTimeDuration::from_hours(3),
            }
        )
    );
    assert!(view.workbenches[0].completed_outputs.is_empty());

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(body.contains("Station Stock: 2 Raw Fish"), "{body}");
    assert!(
        body.contains("Bench 1: Dry Fish (Passive Processing)"),
        "{body}"
    );
    assert!(
        body.contains("Bench 1 Progress: 1 hour / 3 hours complete, 2 hours remaining"),
        "{body}"
    );
}

#[test]
fn workstation_building_inspection_shows_ready_to_unload_outputs_separately_from_output_buffer() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.building(
        BuildingContentId::from("drying_rack"),
        GridPosition::new(0, 0),
    );
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    {
        let world = fixture.world_mut();
        let buffers = crate::gameplay::construction::workstation_buffer_entities(world, building)
            .expect("workstation buffers should exist");
        world
            .entity_mut(buffers.output())
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("dried_fish"), 2);
        world.entity_mut(workbench).insert((
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("dried_fish"), 1);
                inventory
            },
            crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
                crate::gameplay::crafting::DRY_FISH,
                GameTimer::new(GameTimeDuration::from_hours(3))
                    .with_elapsed(GameTimeDuration::from_hours(3)),
                [ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
        refresh_ui_test_frame(world);
    }

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert_eq!(view.output_buffer.amount(test_id("dried_fish")), 2);
    assert!(view.workbenches[0].input_progress.is_empty());
    assert_eq!(view.workbenches[0].passive_progress, None);
    assert_eq!(
        view.workbenches[0].completed_outputs,
        vec![crate::gameplay::ui::inspection::ResourceAmountView {
            resource: test_id("dried_fish"),
            amount: 1,
        }]
    );

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(body.contains("Output Buffer: 2 Dried Fish"), "{body}");
    assert!(
        body.contains("Ready Food in Output: 2 Dried Fish"),
        "{body}"
    );
    assert!(
        body.contains("Bench 1: Dry Fish (Ready To Unload)"),
        "{body}"
    );
    assert!(body.contains("Bench 1 Outputs: 1 Dried Fish"), "{body}");
    assert!(body.contains("Bench 1 Ready Food: 1 Dried Fish"), "{body}");
}

#[test]
fn workstation_building_inspection_marks_unattended_ready_to_unload_output_blockers() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.building(
        BuildingContentId::from("drying_rack"),
        GridPosition::new(0, 0),
    );
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    {
        let world = fixture.world_mut();
        let buffers = crate::gameplay::construction::workstation_buffer_entities(world, building)
            .expect("workstation buffers should exist");
        world
            .entity_mut(buffers.output())
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("dried_fish"), 4);
        world.entity_mut(workbench).insert((
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("dried_fish"), 1);
                inventory
            },
            crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
                crate::gameplay::crafting::DRY_FISH,
                GameTimer::new(GameTimeDuration::from_hours(3))
                    .with_elapsed(GameTimeDuration::from_hours(3)),
                [ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
        refresh_ui_test_frame(world);
    }

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert!(view.workbenches[0].output_blocked);

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(body.contains("Bench 1 Outputs: 1 Dried Fish"), "{body}");
    assert!(
        body.contains("Bench 1 Status: ready food unload blocked by full output buffer"),
        "{body}"
    );
}

#[test]
fn workstation_building_inspection_marks_ready_bench_output_blockers() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.crafter_hut();
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench = workstation_building_workbench(fixture.world(), building);
    {
        let world = fixture.world_mut();
        world.entity_mut(workbench).insert((
            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
            crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            },
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("sticks"), 1);
                add_inventory_resource(&mut inventory, test_id("stone"), 1);
                inventory
            },
        ));
        world.spawn((
            SettlementJobBundle::new("Blocked stone axe", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::Entity(workbench)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(60),
            JobRecipe(crate::gameplay::crafting::CRAFT_STONE_AXE),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobBlockedBy(
                crate::gameplay::jobs::JobBlocker::WorkstationInvalid {
                    workstation: building,
                    reason: crate::gameplay::jobs::WorkstationJobBlocker::OutputBlocked,
                },
            ),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ));
        refresh_ui_test_frame(world);
    }

    let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert!(view.workbenches[0].output_blocked);

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(body.contains("Bench 1 Status: output blocked"), "{body}");
}

#[test]
fn workstation_building_inspection_marks_campfire_output_food_in_output_buffer() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.building(building_kind("campfire"), GridPosition::new(0, 0));
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    {
        let world = fixture.world_mut();
        let buffers = crate::gameplay::construction::workstation_buffer_entities(world, building)
            .expect("workstation buffers should exist");
        world
            .entity_mut(buffers.output())
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("cooked_fish"), 2);
        refresh_ui_test_frame(world);
    }

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(body.contains("Output Buffer: 2 Cooked Fish"), "{body}");
    assert!(
        body.contains("Ready Food in Output: 2 Cooked Fish"),
        "{body}"
    );
}

#[test]
fn workstation_building_inspection_marks_output_food_blocked_by_public_storage() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();
    let building = fixture.building(building_kind("campfire"), GridPosition::new(0, 0));
    fixture.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        building,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    {
        let world = fixture.world_mut();
        let buffers = crate::gameplay::construction::workstation_buffer_entities(world, building)
            .expect("workstation buffers should exist");
        world
            .entity_mut(buffers.output())
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("cooked_fish"), 2);
        world.spawn((
            SettlementJobBundle::new("Blocked output haul", settlement),
            JobKind::HaulWorkstationOutputToStorage,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::Entity(building)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobBlockedBy(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }),
            JobPriorityInputs::new(
                JobKind::HaulWorkstationOutputToStorage.work_category(),
                1,
                1,
            ),
        ));
        refresh_ui_test_frame(world);
    }

    let (_title, body) = build_building_inspection(fixture.world_mut(), building);
    assert!(
        body.contains("Ready Food in Output: 2 Cooked Fish"),
        "{body}"
    );
    assert!(
        body.contains("Ready Food Status: haul blocked by public storage"),
        "{body}"
    );
}

#[test]
fn site_inspection_reports_material_and_work_progress() {
    let mut app = bootstrapped_gameplay_app();
    let site = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap()
    };

    {
        let world = app.world_mut();
        let mut site_entity = world.entity_mut(site);
        site_entity
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 4);
        site_entity
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 3);
        *site_entity.get_mut::<RemainingConstructionWork>().unwrap() =
            RemainingConstructionWork(20);
    }

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_site_inspection_view(queries, site)
    });
    assert_eq!(view.completed_work, 15);
    assert_eq!(
        view.material_progress,
        vec![
            ConstructionMaterialProgressView {
                resource: test_id("sticks"),
                delivered: 4,
                required: 12,
            },
            ConstructionMaterialProgressView {
                resource: test_id("stone"),
                delivered: 3,
                required: 8,
            },
        ]
    );

    let (title, body) = build_site_inspection(app.world_mut(), site);

    assert_eq!(title, "Campfire Site");
    assert!(body.contains("Work Progress: 15/35"));
    assert!(body.contains("Material Progress: Sticks 4/12, Stone 3/8"));
    assert!(body.contains("Missing Materials: 8 Sticks, 5 Stone"));
}

#[test]
fn selected_site_inspection_renders_resource_chips_for_material_rows() {
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let mut app = bootstrapped_gameplay_app();
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    let site = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap()
    };

    {
        let world = app.world_mut();
        let mut site_entity = world.entity_mut(site);
        site_entity
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(sticks, 4);
        site_entity
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(stone, 3);
        *site_entity.get_mut::<RemainingConstructionWork>().unwrap() =
            RemainingConstructionWork(20);
        world.resource_mut::<UiState>().selected_entity = Some(site);
    }

    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert!(
        inspection_panel_texts(world)
            .iter()
            .any(|text| text == "Work Progress: 15/35")
    );
    let rendered_resources = inspection_panel_chip_resources(world);
    assert!(rendered_resources.contains(&sticks));
    assert!(rendered_resources.contains(&stone));
}

#[test]
fn selected_site_inspection_returns_typed_material_progress_before_formatting() {
    let mut app = bootstrapped_gameplay_app();
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    let site = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap()
    };

    {
        let world = app.world_mut();
        let mut site_entity = world.entity_mut(site);
        site_entity
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 4);
        site_entity
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 3);
        *site_entity.get_mut::<RemainingConstructionWork>().unwrap() =
            RemainingConstructionWork(20);
        world.resource_mut::<UiState>().selected_entity = Some(site);
    }

    let world = app.world_mut();
    let settlement = player_settlement_in_world(world);
    let diagnostics = collect_settlement_diagnostics_snapshot(world, settlement);

    let view = expect_construction_site_inspection(collect_inspection_view(world, &diagnostics));
    assert_eq!(view.blocker, ConstructionSiteBlockerView::None);
    assert_eq!(
        view.material_progress,
        vec![
            ConstructionMaterialProgressView {
                resource: test_id("sticks"),
                delivered: 4,
                required: 12,
            },
            ConstructionMaterialProgressView {
                resource: test_id("stone"),
                delivered: 3,
                required: 8,
            },
        ]
    );
    assert_eq!(view.delivered.amount(test_id("sticks")), 4);
    assert_eq!(view.delivered.amount(test_id("stone")), 3);
    assert_eq!(
        view.outstanding,
        vec![
            ResourceAmountView {
                resource: test_id("sticks"),
                amount: 8,
            },
            ResourceAmountView {
                resource: test_id("stone"),
                amount: 5,
            },
        ]
    );
}

#[test]
fn building_inspection_only_lists_active_related_jobs() {
    let mut app = gameplay_test_app();
    let (building, completed_job, cancelled_job, open_job) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(41), "Inspectors");
        let building = graph.building();
        let completed_job = graph.job("Complete Work");
        let cancelled_job = graph.job("Cancelled Supply");
        let open_job = graph.job("Open Work");
        (building, completed_job, cancelled_job, open_job)
    };

    {
        let world = app.world_mut();
        world.entity_mut(completed_job).insert((
            JobKind::ConstructionWork,
            JobLifecycle::Completed,
            JobSource(JobEndpoint::Entity(building)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(10),
            JobSlotIndex(0),
            JobPriorityInputs::new(JobKind::ConstructionWork.work_category(), 1, 10),
        ));
        world.entity_mut(cancelled_job).insert((
            JobKind::HaulToConstruction,
            JobLifecycle::Cancelled,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::Entity(building)),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 18,
            },
            JobPriorityInputs::new(JobKind::HaulToConstruction.work_category(), 1, 18),
        ));
        world.entity_mut(open_job).insert((
            JobKind::ConstructionWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(building)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(20),
            JobSlotIndex(1),
            JobPriorityInputs::new(JobKind::ConstructionWork.work_category(), 1, 20),
        ));
    }

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert_eq!(
        view.related_jobs,
        vec![RelatedJobView {
            kind: JobKind::ConstructionWork,
            lifecycle: JobLifecycle::Open,
            blocker: None,
            field_work_cell: None,
        }]
    );

    let (_title, body) = build_building_inspection(app.world_mut(), building);

    assert!(body.contains("Active Jobs: Construction Work (Open)"));
    assert!(!body.contains("Completed"));
    assert!(!body.contains("Cancelled"));
}

#[test]
fn promoted_building_inspection_clears_blocked_construction_jobs() {
    let mut app = bootstrapped_gameplay_app();
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    let site = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap()
    };

    {
        let world = app.world_mut();
        let requirements = world
            .get::<ConstructionMaterialRequirements>(site)
            .cloned()
            .expect("construction site should expose material requirements");
        let mut inventory = world
            .get_mut::<Inventory>(site)
            .expect("construction site should expose inventory");
        for requirement in requirements.iter() {
            inventory.add_stable(requirement.resource, requirement.amount);
        }
    }

    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut app);

    let settlement = {
        let world = app.world_mut();
        world
            .get::<BelongsToSettlement>(site)
            .copied()
            .expect("construction site should belong to a settlement")
            .settlement()
    };
    let worker = {
        let world = app.world_mut();
        world
            .query::<(Entity, &BelongsToSettlement)>()
            .iter(world)
            .find_map(|(entity, belongs_to)| {
                (belongs_to.settlement() == settlement && world.get::<Citizen>(entity).is_some())
                    .then_some(entity)
            })
            .expect("bootstrapped gameplay app should include a citizen in the site settlement")
    };
    let work_job = {
        let world = app.world_mut();
        world
            .query::<(Entity, &JobKind, &JobLifecycle, &JobSource)>()
            .iter(world)
            .find_map(|(entity, kind, lifecycle, source)| {
                (*kind == JobKind::ConstructionWork
                    && *lifecycle == JobLifecycle::Open
                    && *source == JobSource(JobEndpoint::Entity(site)))
                .then_some(entity)
            })
            .expect("supplied construction site should expose an open construction work job")
    };

    {
        let world = app.world_mut();
        world.entity_mut(work_job).insert((
            JobLifecycle::Claimed,
            ClaimedByWorker(worker),
            JobAssignedWorker(worker),
        ));
        world.entity_mut(site).insert(ActiveBuilders(1));
    }

    run_update_step_with_runtime_invariants(&mut app);

    {
        let world = app.world_mut();
        world
            .entity_mut(work_job)
            .remove::<(ClaimedByWorker, JobAssignedWorker)>();
        world.entity_mut(work_job).insert(JobLifecycle::Blocked);
        *world
            .get_mut::<RemainingConstructionWork>(site)
            .expect("construction site should expose remaining work") =
            RemainingConstructionWork(0);
    }

    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut app);

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_building_inspection_view(queries, site)
    });
    assert!(view.related_jobs.is_empty(), "{view:?}");

    let (_title, body) = build_building_inspection(app.world_mut(), site);
    assert!(body.contains("Active Jobs: none"), "{body}");
    assert!(!body.contains("Construction Work (Blocked)"), "{body}");
}

#[test]
fn shelter_inspection_reports_assigned_household_and_occupancy() {
    let mut app = gameplay_test_app();
    let (building, household, adult, child) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(82), "Inspectors");
        let building = graph.building();
        let household = graph.household();
        let adult = graph.citizen("Aster");
        let child = graph.citizen("Mina");
        (building, household, adult, child)
    };

    {
        let world = app.world_mut();
        world
            .entity_mut(household)
            .insert(HouseholdResidence(building));
        world
            .entity_mut(adult)
            .insert(BelongsToHousehold(household));
        world.entity_mut(child).insert((
            BelongsToHousehold(household),
            CitizenLifeStage::Child,
            CitizenCapabilities::for_life_stage(CitizenLifeStage::Child),
            crate::gameplay::settlement::ChildMaturation::default(),
        ));
    }

    run_update_step(&mut app);

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    assert_eq!(view.assigned_household, HouseholdInspectionView::Household);
    assert_eq!(view.occupant_usage, Some((2, 4)));
    assert_eq!(view.household_usage, Some((1, 1)));

    let (_title, body) = build_building_inspection(app.world_mut(), building);

    assert!(body.contains("Occupants: 2/4"));
    assert!(body.contains("Households: 1/1"));
}

#[test]
fn shelter_inspection_shows_household_birth_progress_with_couple() {
    use crate::gameplay::settlement::{HouseholdCouple, HouseholdGrowthState};

    let mut app = gameplay_test_app();
    let (building, household, parent_a, parent_b) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(87), "Growers");
        let building = graph.building();
        let household = graph.household();
        let parent_a = graph.citizen("Mom");
        let parent_b = graph.citizen("Dad");
        (building, household, parent_a, parent_b)
    };

    {
        let world = app.world_mut();
        world
            .entity_mut(household)
            .insert(HouseholdResidence(building));
        world
            .entity_mut(parent_a)
            .insert(BelongsToHousehold(household));
        world
            .entity_mut(parent_b)
            .insert(BelongsToHousehold(household));
        wire_household_couple(world, household, parent_a, parent_b);
        world.entity_mut(household).insert(
            HouseholdGrowthState::default()
                .with_couple(HouseholdCouple::new(parent_a, parent_b))
                .with_elapsed(crate::gameplay::world::GameTimeDuration::from_hours(240)),
        );
    }

    run_update_step(&mut app);

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    let growth = view
        .household_growth
        .expect("Should have household growth info");
    assert!(growth.has_couple);
    assert_eq!(growth.birth_progress_display, "10 days");
    assert_eq!(growth.birth_interval_display, "30 days");

    let (_title, body) = build_building_inspection(app.world_mut(), building);
    assert!(
        body.contains("Birth Progress: 10 days / 30 days"),
        "Building should show birth progress with couple, got: {}",
        body
    );
}

#[test]
fn shelter_inspection_shows_no_couple_when_household_lacks_couple() {
    use crate::gameplay::settlement::HouseholdGrowthState;

    let mut app = gameplay_test_app();
    let (building, household) = {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(88), "Singles");
        let building = graph.building();
        let household = graph.household();
        (building, household)
    };

    {
        let world = app.world_mut();
        world
            .entity_mut(household)
            .insert(HouseholdResidence(building));
        // Growth state without couple
        world
            .entity_mut(household)
            .insert(HouseholdGrowthState::default());
    }

    run_update_step(&mut app);

    let view = with_inspection_projection_queries(app.world_mut(), |queries| {
        collect_building_inspection_view(queries, building)
    });
    let growth = view
        .household_growth
        .expect("Should have household growth info");
    assert!(!growth.has_couple);

    let (_title, body) = build_building_inspection(app.world_mut(), building);
    assert!(
        body.contains("Birth Progress: no eligible couple"),
        "Building should show 'no eligible couple' when household lacks couple, got: {}",
        body
    );
}
