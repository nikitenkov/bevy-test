use super::*;

#[test]
fn wooden_spear_status_requires_crafting_first_before_hunting_can_open() {
    let mut fixture = UiInspectionFixture::new();
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_spear"),
        ),
        Some(RecipeSupportStatus::UnlockRequired(
            "unlock Crafting first".to_string(),
        ))
    );
}

#[test]
fn wooden_spear_status_requires_hunting_after_crafting_is_open() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_spear"),
        ),
        Some(RecipeSupportStatus::UnlockRequired(
            "unlock Hunting".to_string()
        ))
    );
}

#[test]
fn wooden_harpoon_status_text_reports_fishing_support_when_ready() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.stock(test_id("wooden_harpoon"), 1, 1);
    fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.fishing_spot(GridPosition::new(3, 3), 4);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_harpoon"),
        ),
        Some(RecipeSupportStatus::OutputReady(String::from(
            "fishing boost ready",
        )))
    );
}

#[test]
fn wooden_harpoon_status_text_reports_handcraft_when_no_crafter_exists() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.stock(test_id("sticks"), 2, 2);
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.fishing_spot(GridPosition::new(3, 3), 4);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_harpoon"),
        ),
        Some(RecipeSupportStatus::Ready(String::from(
            "handcraft to boost fishing",
        )))
    );
}

#[test]
fn wooden_harpoon_status_text_reports_handcraft_for_small_deficits_with_a_crafter_hut() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.target(test_id("wooden_harpoon"), 1);
    fixture.stock(test_id("sticks"), 2, 2);
    fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.fishing_spot(GridPosition::new(3, 3), 4);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_harpoon"),
        ),
        Some(RecipeSupportStatus::Ready(String::from(
            "handcraft to boost fishing",
        )))
    );
}

#[test]
fn wooden_harpoon_status_text_reports_handcraft_when_a_worker_carries_inputs() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.target(test_id("wooden_harpoon"), 2);
    fixture.stock(test_id("sticks"), 2, 0);
    fixture.crafter_hut();
    fixture.transit_citizen("Aster", {
        let mut inventory = Inventory::default();
        add_inventory_resource(&mut inventory, test_id("sticks"), 2);
        inventory
    });
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.fishing_spot(GridPosition::new(3, 3), 4);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_harpoon"),
        ),
        Some(RecipeSupportStatus::Ready(String::from(
            "handcraft to boost fishing",
        )))
    );
}

#[test]
fn primitive_spud_status_uses_generic_handcraft_text_without_activity_posture() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(FOOD_PREPARATION);
    fixture.unlock(GRAIN_PREPARATION);
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.unlock(STONE_TOOLMAKING);
    fixture.unlock(CULTIVATION);
    fixture.stock(test_id("sticks"), 2, 2);
    fixture.stock(test_id("stone"), 1, 1);
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("primitive_spud"),
        ),
        Some(RecipeSupportStatus::Ready(String::from("handcraft ready")))
    );
}

#[test]
fn wooden_harpoon_status_prefers_workstation_when_portable_is_not_preferred() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.target(test_id("wooden_harpoon"), 4);
    fixture.stock(test_id("sticks"), 2, 2);
    fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.fishing_spot(GridPosition::new(3, 3), 4);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_harpoon"),
        ),
        Some(RecipeSupportStatus::Ready(String::from(
            "craft to boost fishing",
        )))
    );
}

#[test]
fn settlement_structure_availability_distinguishes_missing_site_and_built() {
    let mut fixture = UiInspectionFixture::new();
    let settlement = fixture.settlement();

    assert_eq!(
        fixture_structure_availability(&mut fixture, &building_content_id("crafters_hut")),
        StructureAvailability::Missing
    );

    fixture.world_mut().spawn((
        crate::gameplay::settlement::ConstructionSiteBundle::new(settlement),
        GridPosition::new(2, 2),
        crate::gameplay::construction::prelude::ConstructionTarget(building_content_id(
            "crafters_hut",
        )),
    ));
    assert_eq!(
        fixture_structure_availability(&mut fixture, &building_content_id("crafters_hut")),
        StructureAvailability::SiteOnly
    );

    fixture.crafter_hut();
    assert_eq!(
        fixture_structure_availability(&mut fixture, &building_content_id("crafters_hut")),
        StructureAvailability::Built
    );
}

#[test]
fn wooden_spear_status_reports_structure_required_from_site_only_state() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.unlock(HUNTING);
    fixture.stock(test_id("wood_logs"), 1, 1);
    fixture.stock(test_id("sticks"), 1, 1);
    fixture.public_stash(GridPosition::new(1, 1));
    let settlement = fixture.settlement();
    fixture.world_mut().spawn((
        crate::gameplay::settlement::ConstructionSiteBundle::new(settlement),
        GridPosition::new(2, 2),
        crate::gameplay::construction::prelude::ConstructionTarget(building_content_id(
            "crafters_hut",
        )),
    ));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_spear"),
        ),
        Some(RecipeSupportStatus::StructureRequired {
            building: building_kind("crafters_hut"),
            availability: StructureAvailability::SiteOnly,
        })
    );
}

#[test]
fn primitive_knife_status_text_reports_berry_support_when_ready() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.stock(test_id("primitive_knife"), 1, 1);
    fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.berry_bush(GridPosition::new(3, 3), 4);

    let settlement = fixture.settlement();
    let recipe_catalog = fixture
        .world()
        .resource::<crate::gameplay::crafting::RecipeCatalog>()
        .clone();
    assert!(is_recipe_unlocked(
        &recipe_catalog,
        fixture
            .world()
            .get::<SettlementUnlockState>(settlement)
            .unwrap(),
        CRAFT_PRIMITIVE_KNIFE,
    ));
    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("primitive_knife"),
        ),
        Some(RecipeSupportStatus::OutputReady(String::from(
            "berry boost ready",
        )))
    );
}

#[test]
fn primitive_knife_status_text_reports_handcraft_when_no_crafter_exists() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.target(test_id("primitive_knife"), 1);
    fixture.stock(test_id("sticks"), 1, 1);
    fixture.stock(test_id("stone"), 1, 1);
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.berry_bush(GridPosition::new(3, 3), 4);

    let settlement = fixture.settlement();
    let recipe_catalog = fixture
        .world()
        .resource::<crate::gameplay::crafting::RecipeCatalog>()
        .clone();
    assert!(is_recipe_unlocked(
        &recipe_catalog,
        fixture
            .world()
            .get::<SettlementUnlockState>(settlement)
            .unwrap(),
        CRAFT_PRIMITIVE_KNIFE,
    ));
    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("primitive_knife"),
        ),
        Some(RecipeSupportStatus::Ready(String::from(
            "handcraft to boost berry gathering"
        )))
    );
}

#[test]
fn primitive_knife_status_text_reports_handcraft_when_a_worker_carries_inputs() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.target(test_id("primitive_knife"), 2);
    fixture.stock(test_id("sticks"), 1, 0);
    fixture.stock(test_id("stone"), 1, 0);
    fixture.crafter_hut();
    fixture.transit_citizen("Aster", {
        let mut inventory = Inventory::default();
        add_inventory_resource(&mut inventory, test_id("sticks"), 1);
        add_inventory_resource(&mut inventory, test_id("stone"), 1);
        inventory
    });
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.berry_bush(GridPosition::new(3, 3), 4);

    let settlement = fixture.settlement();
    let recipe_catalog = fixture
        .world()
        .resource::<crate::gameplay::crafting::RecipeCatalog>()
        .clone();
    assert!(is_recipe_unlocked(
        &recipe_catalog,
        fixture
            .world()
            .get::<SettlementUnlockState>(settlement)
            .unwrap(),
        CRAFT_PRIMITIVE_KNIFE,
    ));
    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("primitive_knife"),
        ),
        Some(RecipeSupportStatus::Ready(String::from(
            "handcraft to boost berry gathering"
        )))
    );
}

#[test]
fn wooden_spear_status_text_reports_hunting_support_when_ready() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.unlock(HUNTING);
    fixture.stock(test_id("wooden_spear"), 1, 1);
    fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.wildlife(
        WildlifeSpeciesId::from_authored_key("deer"),
        GridPosition::new(1, 1),
    );

    let settlement = fixture.settlement();
    let recipe_catalog = fixture
        .world()
        .resource::<crate::gameplay::crafting::RecipeCatalog>()
        .clone();
    assert!(is_recipe_unlocked(
        &recipe_catalog,
        fixture
            .world()
            .get::<SettlementUnlockState>(settlement)
            .unwrap(),
        CRAFT_WOODEN_SPEAR,
    ));
    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("wooden_spear"),
        ),
        Some(RecipeSupportStatus::OutputReady(String::from(
            "hunting ready"
        )))
    );
}

#[test]
fn barley_grain_status_text_reports_threshing_when_sheaves_are_ready() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(FOOD_PREPARATION);
    fixture.unlock(GRAIN_PREPARATION);
    fixture.target(test_id("barley_grain"), 1);
    fixture.stock(test_id("barley_sheaf"), 2, 2);
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.wild_barley_patch(GridPosition::new(3, 3), 4);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("barley_grain"),
        ),
        Some(RecipeSupportStatus::Ready(String::from(
            "thresh sheaves into grain",
        )))
    );
}

#[test]
fn barley_grain_status_reports_missing_barley_sheaf_input() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(FOOD_PREPARATION);
    fixture.unlock(GRAIN_PREPARATION);
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert!(matches!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("barley_grain"),
        ),
        Some(RecipeSupportStatus::MissingInput {
            resource,
            availability,
        }) if resource == test_id("barley_sheaf")
            && availability.resource == test_id("barley_sheaf")
            && availability.availability
                == crate::gameplay::read_model::diagnostics::ResourceSourceAvailability::NoKnownSources
    ));
}

#[test]
fn barley_porridge_status_requires_grain_preparation_unlock() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(FOOD_PREPARATION);
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("barley_porridge"),
        ),
        Some(RecipeSupportStatus::UnlockRequired(
            "unlock Grain Prep".to_string(),
        ))
    );
}

#[test]
fn barley_porridge_status_reports_missing_campfire() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(FOOD_PREPARATION);
    fixture.unlock(GRAIN_PREPARATION);
    fixture.stock(test_id("barley_grain"), 2, 2);
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("barley_porridge"),
        ),
        Some(RecipeSupportStatus::StructureRequired {
            building: building_kind("campfire"),
            availability: StructureAvailability::Missing,
        })
    );
}

#[test]
fn barley_porridge_status_reports_missing_barley_grain_input() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(FOOD_PREPARATION);
    fixture.unlock(GRAIN_PREPARATION);
    fixture.building(building_kind("campfire"), GridPosition::new(2, 2));
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert!(matches!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("barley_porridge"),
        ),
        Some(RecipeSupportStatus::MissingInput {
            resource,
            availability,
        }) if resource == test_id("barley_grain")
            && availability.resource == test_id("barley_grain")
            && availability.availability
                == crate::gameplay::read_model::diagnostics::ResourceSourceAvailability::NoKnownSources
    ));
}

#[test]
fn barley_porridge_status_reports_missing_recipe_capable_worker() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(FOOD_PREPARATION);
    fixture.unlock(GRAIN_PREPARATION);
    fixture.stock(test_id("barley_grain"), 2, 2);
    fixture.building(building_kind("campfire"), GridPosition::new(2, 2));
    fixture.public_stash(GridPosition::new(1, 1));

    let settlement = fixture.settlement();
    fixture.world_mut().spawn((
        CitizenBundle::new_with_life_stage("Pip", settlement, CitizenLifeStage::Child),
        LifeState::Alive,
        Inventory::default(),
    ));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(
            &mut fixture,
            public_storage,
            &[],
            test_id("barley_porridge"),
        ),
        Some(RecipeSupportStatus::WorkerCapabilityRequired)
    );
}

#[test]
fn production_support_status_returns_none_for_resources_without_authored_support_metadata() {
    let mut fixture = UiInspectionFixture::new();
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(&mut fixture, public_storage, &[], test_id("sticks")),
        None
    );
}

#[test]
fn stone_axe_status_requires_stone_toolmaking_unlock() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.public_stash(GridPosition::new(1, 1));

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(&mut fixture, public_storage, &[], test_id("stone_axe"),),
        Some(RecipeSupportStatus::UnlockRequired(
            "unlock Toolmaking".to_string(),
        ))
    );
}

#[test]
fn stone_axe_status_text_reports_woodcutting_support_when_ready() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.unlock(STONE_TOOLMAKING);
    fixture.stock(test_id("stone_axe"), 1, 1);
    fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.timber_tree(GridPosition::new(3, 3), 5);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(&mut fixture, public_storage, &[], test_id("stone_axe"),),
        Some(RecipeSupportStatus::OutputReady(String::from(
            "live-tree chopping ready",
        )))
    );
}

#[test]
fn stone_axe_status_text_reports_craft_to_unlock_when_no_stone_axe_but_timber_tree_present() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.unlock(STONE_TOOLMAKING);
    fixture.stock(test_id("sticks"), 2, 2);
    fixture.stock(test_id("stone"), 1, 1);
    fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.timber_tree(GridPosition::new(3, 3), 5);

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(&mut fixture, public_storage, &[], test_id("stone_axe"),),
        Some(RecipeSupportStatus::Ready(String::from(
            "craft to unlock live-tree chopping",
        )))
    );
}

#[test]
fn stone_axe_status_reports_workbench_waiting_for_inputs_when_progress_is_committed() {
    let mut fixture = UiInspectionFixture::new();
    fixture.unlock(PRIMITIVE_CRAFTING);
    fixture.unlock(STONE_TOOLMAKING);
    let settlement = fixture.settlement();
    let hut = fixture.crafter_hut();
    fixture.public_stash(GridPosition::new(1, 1));
    fixture.world_mut().entity_mut(hut).insert(
        crate::gameplay::construction::workstation::WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
    );
    crate::gameplay::construction::install_workstation_storage_entities(
        fixture.world_mut(),
        hut,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
    );
    refresh_ui_test_frame(fixture.world_mut());
    let workbench =
        crate::gameplay::construction::workstation_workbench_entities(fixture.world(), hut)
            .expect("crafter hut should own workbenches")
            .iter()
            .next()
            .expect("crafter hut should have a workbench");

    {
        let world = fixture.world_mut();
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
        world.spawn((
            SettlementJobBundle::new("Blocked stone axe", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::Entity(hut)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(60),
            JobRecipe(crate::gameplay::crafting::CRAFT_STONE_AXE),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobBlockedBy(
                crate::gameplay::jobs::JobBlocker::WorkstationInvalid {
                    workstation: hut,
                    reason: crate::gameplay::jobs::WorkstationJobBlocker::MissingWorkbenchInputs,
                },
            ),
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ));
    }

    let public_storage = fixture_public_storage(&mut fixture);
    assert_eq!(
        fixture_production_support_status(&mut fixture, public_storage, &[], test_id("stone_axe"),),
        Some(RecipeSupportStatus::WorkInProgress {
            execution_context: RecipeExecutionContext::Workstation,
            label: "Workbench waiting for inputs".to_string(),
        })
    );
}

#[test]
fn unlock_card_summary_reports_blocked_hunting_prerequisite() {
    let definition = unlock_definition(HUNTING);

    assert_eq!(
        unlock_card_summary(definition, UnlockCardPosture::Blocked),
        "Adds Spear (Needs Crafting)"
    );
}
