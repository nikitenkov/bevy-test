// Keep the shared AI test vocabulary local to the AI test family.

use bevy::ecs::system::RunSystemOnce;

use super::support::*;
use crate::gameplay::ai::execution::{
    advance_timed_activity_primitives, start_timed_activity_primitives,
};
use crate::gameplay::world::wildlife::FaunaPregnancy;
use crate::prelude::{
    BelongsToHerd, FaunaHerd, FaunaHerdCapacity, GameTimeDuration, LivingMaturationTimer,
};

#[test]
fn fauna_pick_roam_intentions_and_stay_within_their_habitats() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(1, 1, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let fauna = spawn_fauna_at(
        &mut app,
        "Habitat Deer",
        GridPosition::new(2, 2),
        habitat,
        1.0,
    );

    run_fixed_steps(&mut app, 1, Duration::from_millis(250));

    let plan = app
        .world()
        .entity(fauna)
        .get::<CurrentActivityPlan>()
        .cloned()
        .unwrap();
    assert_eq!(
        app.world().entity(fauna).get::<CurrentIntention>(),
        Some(&CurrentIntention::Roam)
    );
    assert_eq!(plan.owner(), ActivityPlanOwner::Roam);
    assert!(matches!(
        plan.current(),
        Some(&ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(area))) if habitat.contains(GridPosition::new(area.min.x, area.min.y))
    ));

    run_fixed_steps(&mut app, 16, Duration::from_millis(250));

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let position = world.entity(fauna).get::<PhysicalPosition>().unwrap().0;
    let current_cell = navigation.world_to_cell(position).unwrap();
    assert!(habitat.contains(current_cell));
}

#[test]
fn fauna_profiles_expose_juvenile_capabilities_and_mating_gate() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(1, 1, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let species = WildlifeSpeciesId::from_authored_key("deer");
    let herd = spawn_fauna_profile_herd(&mut app, "juvenile-profile-herd", species, habitat);
    let fauna = spawn_fauna_at(
        &mut app,
        "Juvenile Deer",
        GridPosition::new(2, 2),
        habitat,
        1.0,
    );
    attach_fauna_profile_inputs(
        &mut app,
        fauna,
        herd,
        species,
        LivingSex::Female,
        LivingMaturityStage::Juvenile,
    );

    let profile = fauna_profile_for_test(app.world_mut(), fauna).expect("fauna profile");
    let capabilities = profile.capabilities();
    let expected_multiplier = app
        .world()
        .resource::<WildlifeSpeciesRegistry>()
        .reproduction_profile(species)
        .expect("deer should define reproduction")
        .juvenile_movement_multiplier();

    assert_eq!(profile.species(), Some(species));
    assert_eq!(profile.herd(), Some(herd));
    assert_eq!(profile.sex(), Some(LivingSex::Female));
    assert_eq!(profile.maturity_stage(), LivingMaturityStage::Juvenile);
    assert!(!profile.is_pregnant());
    assert_eq!(
        profile.juvenile_movement_multiplier(),
        Some(expected_multiplier)
    );
    assert!(capabilities.can_roam());
    assert!(capabilities.can_satisfy_basic_needs());
    assert!(!capabilities.can_be_selected_for_mating());
    assert_eq!(
        capabilities.movement_speed_multiplier(),
        expected_multiplier
    );
}

#[test]
fn fauna_profiles_expose_adult_pregnancy_and_mating_capability() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(1, 1, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let species = WildlifeSpeciesId::from_authored_key("deer");
    let herd = spawn_fauna_profile_herd(&mut app, "adult-profile-herd", species, habitat);
    let fauna = spawn_fauna_at(&mut app, "Adult Doe", GridPosition::new(2, 2), habitat, 1.0);
    attach_fauna_profile_inputs(
        &mut app,
        fauna,
        herd,
        species,
        LivingSex::Female,
        LivingMaturityStage::Adult,
    );

    let profile = fauna_profile_for_test(app.world_mut(), fauna).expect("adult fauna profile");
    assert_eq!(profile.maturity_stage(), LivingMaturityStage::Adult);
    assert_eq!(profile.capabilities().movement_speed_multiplier(), 1.0);
    assert!(profile.capabilities().can_be_selected_for_mating());

    let father = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(fauna)
        .insert(FaunaPregnancy::new(
            species,
            herd,
            fauna,
            father,
            11,
            vec![LivingSex::Female],
        ));

    let pregnant_profile =
        fauna_profile_for_test(app.world_mut(), fauna).expect("pregnant adult fauna profile");
    assert!(pregnant_profile.is_pregnant());
    assert!(!pregnant_profile.capabilities().can_be_selected_for_mating());
}

#[test]
fn juvenile_fauna_continue_to_roam_and_satisfy_basic_needs() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(1, 1, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let species = WildlifeSpeciesId::from_authored_key("deer");
    let herd = spawn_fauna_profile_herd(&mut app, "juvenile-planner-herd", species, habitat);
    let roamer = spawn_fauna_at(
        &mut app,
        "Juvenile Roamer",
        GridPosition::new(2, 2),
        habitat,
        1.0,
    );
    let hungry = spawn_fauna_at(
        &mut app,
        "Hungry Juvenile",
        GridPosition::new(3, 3),
        habitat,
        1.0,
    );
    attach_fauna_profile_inputs(
        &mut app,
        roamer,
        herd,
        species,
        LivingSex::Male,
        LivingMaturityStage::Juvenile,
    );
    attach_fauna_profile_inputs(
        &mut app,
        hungry,
        herd,
        species,
        LivingSex::Female,
        LivingMaturityStage::Juvenile,
    );
    {
        let mut entity = app.world_mut().entity_mut(hungry);
        let mut needs = entity.get_mut::<Needs>().unwrap();
        needs.get_mut(need_ids::HUNGER).current = 90.0;
        needs.get_mut(need_ids::THIRST).current = 0.0;
        needs.get_mut(need_ids::REST).current = 0.0;
    }

    run_fixed_steps(&mut app, 1, Duration::from_millis(250));

    let roam_plan = app
        .world()
        .entity(roamer)
        .get::<CurrentActivityPlan>()
        .expect("juvenile roamer should receive a roam plan");
    let hunger_plan = app
        .world()
        .entity(hungry)
        .get::<CurrentActivityPlan>()
        .expect("hungry juvenile should receive a need plan");

    assert_eq!(roam_plan.owner(), ActivityPlanOwner::Roam);
    assert_eq!(
        hunger_plan.owner(),
        ActivityPlanOwner::Need(need_ids::HUNGER)
    );
}

#[test]
fn fauna_roam_plans_cross_meaningful_habitat_distance() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(1, 1, 5, 5);
    let start = GridPosition::new(2, 2);
    let mut app = ai_test_app_with_navigation(grid);
    let fauna = spawn_fauna_at(&mut app, "Wide-Ranging Deer", start, habitat, 4.0);

    let mut visited_cells = vec![start];
    for _ in 0..8 {
        run_fixed_steps(&mut app, 1, Duration::from_millis(250));

        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap()
            .clone();
        let current_cell = navigation
            .world_to_cell(world.entity(fauna).get::<PhysicalPosition>().unwrap().0)
            .unwrap();
        visited_cells.push(current_cell);
    }

    let max_distance = visited_cells
        .iter()
        .map(|cell| cell.manhattan_distance(start))
        .max()
        .unwrap_or_default();
    assert!(
        max_distance >= 4,
        "expected fauna to traverse a meaningful portion of the habitat, visited {visited_cells:?}"
    );
}

#[test]
fn fauna_relieve_critical_hunger_with_shared_need_plans() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(1, 1, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let fauna = spawn_fauna_at(
        &mut app,
        "Hungry Pig",
        GridPosition::new(2, 2),
        habitat,
        2.0,
    );

    {
        let mut entity = app.world_mut().entity_mut(fauna);
        let mut needs = entity.get_mut::<Needs>().unwrap();
        needs.get_mut(need_ids::HUNGER).current = 90.0;
        needs.get_mut(need_ids::REST).current = 0.0;
    }

    run_fixed_steps(&mut app, 12, Duration::from_millis(250));

    let needs = app.world().entity(fauna).get::<Needs>().unwrap();
    assert!(needs.get(need_ids::HUNGER).current < 40.0);
    assert_ne!(
        app.world().entity(fauna).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
}

#[test]
fn fauna_relieve_critical_thirst_at_authored_water_targets() {
    let terrain_registry = TerrainRegistry::shared();
    let mut grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    grid.set_terrain_rect(
        GridRect::new(0, 4, 2, 2),
        terrain_registry.water(),
        terrain_registry,
    );
    let habitat = GridRect::new(4, 3, 4, 4);
    let water_access = GridRect::new(0, 4, 2, 2);
    let mut app = ai_test_app_with_navigation(grid);
    let fauna = spawn_fauna_at_with_water_access(
        &mut app,
        "Thirsty Deer",
        GridPosition::new(5, 5),
        habitat,
        water_access,
        3.0,
    );

    {
        let mut entity = app.world_mut().entity_mut(fauna);
        let mut needs = entity.get_mut::<Needs>().unwrap();
        needs.get_mut(need_ids::HUNGER).current = 0.0;
        needs.get_mut(need_ids::THIRST).current = 90.0;
        needs.get_mut(need_ids::REST).current = 0.0;
    }

    run_fixed_steps(&mut app, 1, Duration::from_millis(250));
    assert_eq!(
        app.world().entity(fauna).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::THIRST))
    );

    run_fixed_steps(&mut app, 15, Duration::from_millis(250));

    let needs = app.world().entity(fauna).get::<Needs>().unwrap();
    assert!(needs.get(need_ids::THIRST).current < 40.0);
    assert_ne!(
        app.world().entity(fauna).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::THIRST))
    );
}

#[test]
fn fauna_plan_critical_rest_with_registered_need_behavior() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(1, 1, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let fauna = spawn_fauna_at(
        &mut app,
        "Tired Deer",
        GridPosition::new(2, 2),
        habitat,
        2.0,
    );

    {
        let mut entity = app.world_mut().entity_mut(fauna);
        let mut needs = entity.get_mut::<Needs>().unwrap();
        needs.get_mut(need_ids::HUNGER).current = 0.0;
        needs.get_mut(need_ids::THIRST).current = 0.0;
        needs.get_mut(need_ids::REST).current = 90.0;
    }

    run_fixed_steps(&mut app, 1, Duration::from_millis(250));

    let plan = app
        .world()
        .entity(fauna)
        .get::<CurrentActivityPlan>()
        .expect("resting fauna should receive a need plan");
    let current_rest = app
        .world()
        .entity(fauna)
        .get::<Needs>()
        .expect("resting fauna should keep needs")
        .get(need_ids::REST)
        .current;
    assert_eq!(plan.owner(), ActivityPlanOwner::Need(need_ids::REST));
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("resting fauna should plan timed rest work");
    assert_eq!(
        rest,
        &expected_rest_work_for_profile(
            AiProfileIdentity::from_wildlife_species(WildlifeSpeciesId::from_authored_key("deer")),
            current_rest,
            RestRecoveryContext::InPlace,
        )
    );
}

#[test]
fn timed_fauna_rest_runs_to_full_recovery() {
    let mut app = App::new();
    app.insert_resource(GameTimeConfig::default());
    let species = WildlifeSpeciesId::from_authored_key("deer");
    let identity = AiProfileIdentity::from_wildlife_species(species);
    let fauna = app
        .world_mut()
        .spawn((
            FaunaAgent,
            LivingAgent,
            identity,
            Needs::default().with_current(need_ids::REST, 90.0),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::REST),
                vec![ActivityPrimitive::timed(expected_rest_work_for_profile(
                    identity,
                    90.0,
                    RestRecoveryContext::InPlace,
                ))],
            ),
        ))
        .id();

    let _ = app
        .world_mut()
        .run_system_once(start_timed_activity_primitives);
    for _ in 0..200 {
        let _ = app
            .world_mut()
            .run_system_once(advance_timed_activity_primitives);
        if !app.world().entity(fauna).contains::<ActiveTimedPrimitive>() {
            break;
        }
    }

    let fauna_ref = app.world().entity(fauna);
    assert_eq!(
        fauna_ref
            .get::<Needs>()
            .expect("fauna should still have needs")
            .get(need_ids::REST)
            .current,
        0.0
    );
    assert!(
        !fauna_ref.contains::<ActiveTimedPrimitive>(),
        "fauna timed rest should complete once exhaustion reaches zero"
    );
}

#[test]
fn fauna_flee_nearby_armed_hunters() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(2, 2, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(120), "Hunters"))
        .id();
    let hunter = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(5, 4));
    let fauna = spawn_fauna_at_with_water_access(
        &mut app,
        "Skittish Deer",
        GridPosition::new(4, 4),
        habitat,
        habitat,
        3.0,
    );

    app.world_mut().entity_mut(hunter).insert({
        let mut inventory = Inventory::default();
        add_inventory_resource(&mut inventory, test_id("wooden_spear"), 1);
        inventory
    });
    set_living_agent_position(&mut app, hunter, GridPosition::new(5, 4));

    run_fixed_steps(&mut app, 1, Duration::from_millis(250));

    assert!(
        app.world()
            .entity(fauna)
            .get::<FaunaDangerMemory>()
            .is_some()
    );

    let initial_distance = GridPosition::new(4, 4).manhattan_distance(GridPosition::new(5, 4));
    run_fixed_steps(&mut app, 8, Duration::from_millis(250));

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let current_cell = navigation
        .world_to_cell(world.entity(fauna).get::<PhysicalPosition>().unwrap().0)
        .unwrap();
    assert!(
        current_cell.manhattan_distance(GridPosition::new(5, 4)) > initial_distance,
        "fauna did not increase distance from armed hunter"
    );
}

#[test]
fn fresh_carcasses_trigger_flee_behavior() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(2, 2, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let fauna = spawn_fauna_at_with_water_access(
        &mut app,
        "Alarmed Pig",
        GridPosition::new(4, 4),
        habitat,
        habitat,
        2.5,
    );

    app.world_mut().spawn((
        Name::new("Fresh Carcass"),
        Carcass,
        FreshCarcassDanger::default(),
        GridPosition::new(4, 2),
    ));

    run_fixed_steps(&mut app, 1, Duration::from_millis(250));

    assert!(
        app.world()
            .entity(fauna)
            .get::<FaunaDangerMemory>()
            .is_some()
    );

    let initial_distance = GridPosition::new(4, 4).manhattan_distance(GridPosition::new(4, 2));
    run_fixed_steps(&mut app, 8, Duration::from_millis(250));

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let current_cell = navigation
        .world_to_cell(world.entity(fauna).get::<PhysicalPosition>().unwrap().0)
        .unwrap();
    assert!(
        current_cell.manhattan_distance(GridPosition::new(4, 2)) > initial_distance,
        "fauna did not increase distance from fresh carcass"
    );
}

#[test]
fn reserved_hunt_targets_do_not_flee_from_the_active_hunter() {
    let grid = NavigationGrid::new(UVec2::new(10, 10), 1);
    let habitat = GridRect::new(2, 2, 5, 5);
    let mut app = ai_test_app_with_navigation(grid);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(121), "Hunters"))
        .id();
    let hunter = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(5, 4));
    let prey = spawn_fauna_at_with_water_access(
        &mut app,
        "Tracked Deer",
        GridPosition::new(4, 4),
        habitat,
        habitat,
        3.0,
    );

    app.world_mut().entity_mut(hunter).insert({
        let mut inventory = Inventory::default();
        add_inventory_resource(&mut inventory, test_id("wooden_spear"), 1);
        inventory
    });
    set_living_agent_position(&mut app, hunter, GridPosition::new(5, 4));
    app.world_mut().spawn((
        Name::new("Reserved Hunt Target"),
        ResourceReservation,
        BelongsToSettlement(settlement),
        HeldByReservationOwner(hunter),
        ReservesTarget(prey),
        Reservation {
            resource: test_id("raw_fish"),
            amount: 1,
            kind: ReservationKind::Source,
            purpose: test_reservation_purpose("hunt_target"),
        },
    ));

    run_fixed_steps(&mut app, 1, Duration::from_millis(250));

    assert_ne!(
        app.world().entity(prey).get::<CurrentIntention>(),
        Some(&CurrentIntention::AvoidDanger)
    );
    assert!(
        app.world()
            .entity(prey)
            .get::<FaunaDangerMemory>()
            .is_none()
    );
}

fn spawn_fauna_profile_herd(
    app: &mut App,
    key: &str,
    species: WildlifeSpeciesId,
    habitat: GridRect,
) -> Entity {
    app.world_mut()
        .spawn(FaunaHerd::new(
            key,
            species,
            habitat,
            habitat,
            FaunaHerdCapacity::new(2, 6),
        ))
        .id()
}

fn attach_fauna_profile_inputs(
    app: &mut App,
    fauna: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
    sex: LivingSex,
    maturity_stage: LivingMaturityStage,
) {
    let mut entity = app.world_mut().entity_mut(fauna);
    entity.insert((
        Wildlife,
        species,
        AiProfileIdentity::from_wildlife_species(species),
        BelongsToHerd::new(herd),
        sex,
        maturity_stage,
    ));
    if maturity_stage == LivingMaturityStage::Juvenile {
        entity.insert(LivingMaturationTimer::new(GameTimeDuration::from_hours(1)));
    }
}
