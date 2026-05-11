pub use std::time::Duration;

pub use super::super::planning::build_job_activity_plan;
pub use super::super::prelude::*;
pub use crate::gameplay::catalog::vanilla_ids::node_kinds;
pub use crate::gameplay::construction::components::{Enterable, PublicStorageCapacity};
pub use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionTarget};
pub use crate::gameplay::crafting::{
    COOK_FISH, CRAFT_WOODEN_HARPOON, CraftingPlugin, RecipeExecutionContext,
};
pub use crate::gameplay::economy::{
    EconomyPlugin, HarvestToolProfile, HarvestWorkProfile, HeldByReservationOwner, Inventory,
    Reservation, ReservationKind, ReservesTarget, ResourceNodeKind, ResourceNodeStock,
    ResourceReservation, StorageAccess, test_id, test_reservation_purpose,
};
pub use crate::gameplay::jobs::{
    ClaimedByWorker, JobBlocker, JobDestination, JobEndpoint, JobHarvestDeliverySink, JobKind,
    JobLifecycle, JobPriorityInputs, JobRecipe, JobRecipeExecutionContext, JobResourceAmount,
    JobSource, JobWorkAmount, ResourceSink,
};
pub use crate::gameplay::settlement::{
    BelongsToHousehold, BelongsToSettlement, Building, BuildingBundle, CitizenBundle,
    CitizenCapabilities, ConstructionSiteBundle, HouseholdBundle, HouseholdResidence, ResourceId,
    SettlementBundle, SettlementId, SettlementJobBundle, SettlementResourceTargets,
};
pub use crate::gameplay::testing::fixtures::{
    NavigationGridBuilder, drain_messages, navigation_cell_world_position,
};
pub use crate::prelude::enable_strict_ecs_error_handler;

pub fn add_inventory_resource(inventory: &mut Inventory, resource: ResourceId, amount: u32) {
    inventory.add_at_time(
        resource,
        amount,
        crate::gameplay::world::GameTime::default(),
        &crate::gameplay::world::GameTimeConfig::default(),
    );
}

pub fn building_content_id(id: &str) -> BuildingContentId {
    BuildingContentId::from(id)
}

pub fn building_kind(id: &str) -> BuildingContentId {
    building_content_id(id)
}

pub use crate::gameplay::testing::harness::ScheduledAppBuilder;
pub use crate::gameplay::testing::runtime::{
    ai_test_app_with_navigation, run_fixed_steps, run_gameplay_loop_steps, run_update_step,
};
pub use crate::gameplay::world::testing::exploration::reveal_cells_for_tests;

pub fn run_ai_steps(app: &mut App, steps: usize) -> &mut World {
    run_gameplay_loop_steps(app, steps, Duration::from_secs(1));
    app.world_mut()
}

pub fn fixed_steps_duration(steps: u16) -> crate::gameplay::world::GameTimeDuration {
    crate::gameplay::world::GameTimeDuration::from_fixed_steps(
        steps,
        &crate::gameplay::world::GameTimeConfig::default(),
    )
}

pub fn fixed_steps_timer(steps: u16) -> crate::gameplay::world::GameTimer {
    crate::gameplay::world::GameTimer::new(fixed_steps_duration(steps))
}

pub fn expected_rest_work_for_profile(
    identity: AiProfileIdentity,
    current_exhaustion: f32,
    context: RestRecoveryContext,
) -> RestWork {
    let profile = NeedProfiles::default()
        .get(identity.need_profile())
        .get(need_ids::REST)
        .expect("rest need profile should exist");
    let mut state = NeedState::new(profile.max, profile.critical_threshold);
    state.current = current_exhaustion;
    let policy = default_need_catalog().rest_recovery_policy();
    RestWork {
        need: need_ids::REST,
        target_exhaustion: policy.target_exhaustion,
        recovery_per_hour: policy.effective_recovery_per_game_hour(profile.gain_per_hour, context),
        duration: policy.conservative_max_duration_for_state(
            state,
            profile,
            context,
            fixed_steps_duration(1),
        ),
    }
}

pub fn expected_citizen_rest_work(
    current_exhaustion: f32,
    context: RestRecoveryContext,
) -> RestWork {
    expected_rest_work_for_profile(AiProfileIdentity::citizen(), current_exhaustion, context)
}

pub fn planned_shelter_rest_quality_for_test(
    app: &mut App,
    citizen: Entity,
    shelter: Entity,
) -> Option<f32> {
    let world = app.world_mut();
    let mut system_state = bevy::ecs::system::SystemState::<PlanningParams>::new(world);
    let planning = system_state.get(world);
    let residence = planning
        .jobs
        .households
        .get(citizen)
        .ok()
        .and_then(|belongs_to| {
            planning
                .jobs
                .household_residences
                .get(belongs_to.household())
                .ok()
        })
        .map(|residence| residence.residence());
    let is_residence = Some(shelter) == residence;
    planning
        .assigned_rest_spot(citizen)
        .filter(|spot| {
            spot.shelter() == shelter
                && planning
                    .construction
                    .shelter_rest_spot_quality(shelter, spot.slot())
                    .is_some()
                && !planning
                    .construction
                    .is_rest_spot_claimed(shelter, spot.slot())
        })
        .and_then(|spot| {
            planning
                .construction
                .shelter_rest_spot_quality(shelter, spot.slot())
        })
        .or_else(|| {
            is_residence
                .then(|| {
                    planning
                        .construction
                        .available_rest_spot_slots(shelter)
                        .and_then(|slots| slots.into_iter().next())
                        .and_then(|slot| {
                            planning
                                .construction
                                .shelter_rest_spot_quality(shelter, slot)
                        })
                })
                .flatten()
        })
        .or_else(|| {
            planning
                .construction
                .shelter_rest_quality(shelter)
                .map(|quality| quality.multiplier)
        })
}

pub use crate::gameplay::threats::{Damageable, Health};
pub use crate::gameplay::world::{
    Carcass, CarcassDrop, FaunaHabitat, FreshCarcassDanger, GridPosition, GridRect,
    HarvestFacetSeed, NavigationBlocker, NavigationGrid, ResourceNode, ResourceNodeRootBundle,
    TerrainCell, TerrainRegistry, Wildlife, WorldMap,
};

pub fn spawn_agent(
    app: &mut App,
    start: GridPosition,
    speed: f32,
    move_target: MoveToTarget,
) -> Entity {
    let world = app.world_mut();
    let world_position = navigation_cell_world_position(world, start);

    world
        .spawn((
            LivingAgent,
            AiProfileIdentity::citizen(),
            PhysicalPosition(world_position),
            PreviousPhysicalPosition(world_position),
            NavigationLocomotion { speed },
            move_target,
        ))
        .id()
}

pub fn drain_completion_messages(app: &mut App) -> Vec<MovementPrimitiveCompleted> {
    drain_messages(app)
}

pub fn drain_failure_messages(app: &mut App) -> Vec<PlanAbandonment> {
    drain_messages(app)
}

pub fn build_job_activity_plan_for_test(
    world: &mut World,
    citizen: Entity,
    job: Entity,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
    ensure_test_need_catalog(world);
    ensure_ai_planning_registries(world);
    let mut system_state = SystemState::<PlanningParams>::new(world);
    let planning = system_state.get(world);
    build_job_activity_plan(&planning, citizen, job)
}

pub fn build_citizen_activity_plan_for_test(
    world: &mut World,
    citizen: Entity,
    intention: CurrentIntention,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
    ensure_test_need_catalog(world);
    ensure_ai_planning_registries(world);
    let mut system_state = SystemState::<PlanningParams>::new(world);
    let planning = system_state.get(world);
    crate::gameplay::ai::planning::build_citizen_activity_plan_for_test(
        &planning, citizen, intention,
    )
}

pub fn build_need_activity_plan_for_test(
    world: &mut World,
    citizen: Entity,
    need: NeedId,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
    ensure_test_need_catalog(world);
    ensure_ai_planning_registries(world);
    let mut system_state = SystemState::<PlanningParams>::new(world);
    let planning = system_state.get(world);

    let intention = CurrentIntention::SatisfyNeed(need);
    let planner = planning
        .citizen_need_behavior
        .behavior(need)
        .ok_or(ActivityFailureReason::InvalidJob)?
        .planner;

    planner.plan(
        &planning,
        citizen,
        ActivityPlanningIntention::new(intention),
    )
}

pub fn fauna_profile_for_test(world: &mut World, fauna: Entity) -> Option<FaunaAiProfile> {
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
    ensure_test_need_catalog(world);
    ensure_ai_planning_registries(world);
    let mut system_state = SystemState::<PlanningParams>::new(world);
    let planning = system_state.get(world);
    planning.fauna_profile(fauna)
}

fn ensure_ai_planning_registries(world: &mut World) {
    world.init_resource::<WorkSessionCapPolicy>();
    if !world.contains_resource::<JobBehaviorRegistry>()
        || !world.contains_resource::<CitizenNeedBehaviorRegistry>()
        || !world.contains_resource::<FaunaNeedBehaviorRegistry>()
    {
        let mut app = App::new();
        app.init_resource::<JobBehaviorRegistry>();
        app.init_resource::<CitizenNeedBehaviorRegistry>();
        app.init_resource::<FaunaNeedBehaviorRegistry>();
        crate::gameplay::ai::planning::register_job_behaviors(&mut app);
        crate::gameplay::ai::planning::register_citizen_need_behaviors(&mut app);
        crate::gameplay::ai::planning::register_fauna_need_behaviors(&mut app);
        if !world.contains_resource::<JobBehaviorRegistry>() {
            let registry = app
                .world_mut()
                .remove_resource::<JobBehaviorRegistry>()
                .unwrap();
            world.insert_resource(registry);
        }
        if !world.contains_resource::<CitizenNeedBehaviorRegistry>() {
            let registry = app
                .world_mut()
                .remove_resource::<CitizenNeedBehaviorRegistry>()
                .unwrap();
            world.insert_resource(registry);
        }
        if !world.contains_resource::<FaunaNeedBehaviorRegistry>() {
            let registry = app
                .world_mut()
                .remove_resource::<FaunaNeedBehaviorRegistry>()
                .unwrap();
            world.insert_resource(registry);
        }
    }
}

fn ensure_test_need_catalog(world: &mut World) {
    if !world.contains_resource::<NeedCatalog>() {
        let mut catalog = NeedCatalog::default();
        catalog.register_defaults();
        world.insert_resource(catalog);
    }
}

pub fn citizen_job_test_app() -> App {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((crate::gameplay::settlement::SettlementPlugin, AiPlugin))
        .configure_app(|app| {
            crate::gameplay::testing::runtime::install_spatial_index_test_runtime(app);
        })
        .build();
    enable_strict_ecs_error_handler(&mut app);
    app
}

pub fn citizen_job_execution_test_app(navigation: NavigationGrid) -> App {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            crate::gameplay::jobs::JobsPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            CraftingPlugin,
            AiPlugin,
        ))
        .configure_app(|app| {
            crate::gameplay::testing::runtime::install_spatial_index_test_runtime(app);
            app.add_plugins((
                crate::gameplay::world::wildlife::WildlifeLifecyclePlugin,
                crate::gameplay::world::runtime::WorldRuntimePlugin,
            ));
        })
        .with_navigation(navigation)
        .build();
    enable_strict_ecs_error_handler(&mut app);
    app
}

pub fn citizen_job_recovery_test_app(navigation: NavigationGrid) -> App {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            CraftingPlugin,
            AiPlugin,
        ))
        .configure_app(|app| {
            crate::gameplay::testing::runtime::install_spatial_index_test_runtime(app);
            app.add_plugins((
                crate::gameplay::world::wildlife::WildlifeLifecyclePlugin,
                crate::gameplay::world::runtime::WorldRuntimePlugin,
            ));
        })
        .with_navigation(navigation)
        .build();
    enable_strict_ecs_error_handler(&mut app);
    app
}

pub fn spawn_citizen_at(
    app: &mut App,
    settlement: Entity,
    name: &str,
    position: GridPosition,
) -> Entity {
    app.world_mut()
        .spawn((CitizenBundle::new(name, settlement), position))
        .id()
}

pub fn spawn_citizen_squad_at(
    app: &mut App,
    settlement: Entity,
    citizens: &[(&str, GridPosition)],
) -> Vec<Entity> {
    citizens
        .iter()
        .map(|(name, position)| spawn_citizen_at(app, settlement, name, *position))
        .collect()
}

pub fn spawn_fauna_at(
    app: &mut App,
    name: &str,
    position: GridPosition,
    habitat: GridRect,
    speed: f32,
) -> Entity {
    spawn_fauna_at_with_water_access(app, name, position, habitat, habitat, speed)
}

pub fn spawn_fauna_at_with_water_access(
    app: &mut App,
    name: &str,
    position: GridPosition,
    habitat: GridRect,
    water_access: GridRect,
    speed: f32,
) -> Entity {
    let world = app.world_mut();
    let world_position = navigation_cell_world_position(world, position);
    let species = WildlifeSpeciesId::from_authored_key("deer");

    world
        .spawn((
            Name::new(name.to_string()),
            FaunaAgent,
            species,
            AiProfileIdentity::from_wildlife_species(species),
            FaunaHabitat(habitat),
            FaunaWaterAccess(water_access),
            FaunaRoamState::with_start_index(
                0,
                AiMovementConfig::default().fauna_roam_anchor_count,
            ),
            position,
            PhysicalPosition(world_position),
            PreviousPhysicalPosition(world_position),
            NavigationLocomotion { speed },
        ))
        .id()
}

pub fn spawn_public_stash(
    app: &mut App,
    settlement: Entity,
    position: GridPosition,
    sticks: u32,
) -> Entity {
    app.world_mut()
        .spawn((
            Name::new("Stash"),
            BelongsToSettlement(settlement),
            position,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), sticks);
                inventory
            },
            StorageAccess::Public,
        ))
        .id()
}

pub fn set_living_agent_position(app: &mut App, entity: Entity, position: GridPosition) {
    let world = app.world_mut();
    let world_position = navigation_cell_world_position(world, position);
    world.entity_mut(entity).insert((
        PhysicalPosition(world_position),
        PreviousPhysicalPosition(world_position),
    ));
}

pub fn spawn_public_tool_stash(
    app: &mut App,
    settlement: Entity,
    name: &str,
    position: GridPosition,
    harpoons: u32,
) -> Entity {
    app.world_mut()
        .spawn((
            Name::new(name.to_string()),
            BelongsToSettlement(settlement),
            position,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("wooden_harpoon"), harpoons);
                inventory
            },
            StorageAccess::Public,
            PublicStorageCapacity(8),
        ))
        .id()
}

pub fn spawn_public_named_tool_stash(
    app: &mut App,
    settlement: Entity,
    name: &str,
    position: GridPosition,
    resource: crate::gameplay::settlement::ResourceId,
    amount: u32,
) -> Entity {
    app.world_mut()
        .spawn((
            Name::new(name.to_string()),
            BelongsToSettlement(settlement),
            position,
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, resource, amount);
                inventory
            },
            StorageAccess::Public,
            PublicStorageCapacity(8),
        ))
        .id()
}

pub fn spawn_fishing_node(
    app: &mut App,
    name: &str,
    position: GridPosition,
    stock: u32,
    base_work_steps: u16,
    boosted_work_steps: u16,
) -> Entity {
    spawn_resource_node_with_facets(
        app,
        name,
        position,
        node_kinds::FISHING_SPOT,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("raw_fish"), stock),
            access: crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: Some(
                HarvestWorkProfile::new(
                    crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        base_work_steps,
                        &crate::gameplay::world::GameTimeConfig::default(),
                    ),
                )
                .with_tool(HarvestToolProfile::new(
                    test_id("wooden_harpoon"),
                    false,
                    crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                        boosted_work_steps,
                        &crate::gameplay::world::GameTimeConfig::default(),
                    ),
                )),
            ),
        }],
    )
}

pub fn spawn_resource_node_with_facets(
    app: &mut App,
    name: &str,
    position: GridPosition,
    kind: ResourceNodeKind,
    facets: &[crate::gameplay::world::HarvestFacetSeed],
) -> Entity {
    let node = app
        .world_mut()
        .spawn((
            Name::new(name.to_string()),
            ResourceNodeRootBundle::new(position, kind),
            HarvestFacets::default(),
        ))
        .id();
    for facet in facets {
        let facet_entity =
            crate::gameplay::world::runtime::spawn_harvest_facet(app.world_mut(), node, *facet);
        app.world_mut()
            .entity_mut(facet_entity)
            .insert(crate::gameplay::economy::TargetedByReservations::default());
    }
    node
}

pub fn spawn_claimed_harvest_job(
    app: &mut App,
    settlement: Entity,
    name: &str,
    source: Entity,
    worker: Entity,
    resource: crate::gameplay::settlement::ResourceId,
    amount: u32,
) -> Entity {
    spawn_claimed_harvest_job_with_sink(
        app,
        settlement,
        name,
        source,
        worker,
        resource,
        amount,
        ResourceSink::PublicStock,
    )
}

pub fn spawn_claimed_harvest_job_with_sink(
    app: &mut App,
    settlement: Entity,
    name: &str,
    source: Entity,
    worker: Entity,
    resource: crate::gameplay::settlement::ResourceId,
    amount: u32,
    sink: ResourceSink,
) -> Entity {
    if let Some(source_position) =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
            app.world_mut(),
            |resolver| {
                resolver
                    .harvest_source_state_for_resource(source, resource)
                    .map(|harvest_source| harvest_source.position())
            },
        )
    {
        // Legacy harvest-plan fixtures assume claimed jobs already point at known sources.
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            app.world_mut(),
            [source_position],
        );
    }
    app.world_mut()
        .spawn((
            SettlementJobBundle::new(name, settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount { resource, amount },
            JobHarvestDeliverySink(sink),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 1),
            ClaimedByWorker(worker),
        ))
        .id()
}

pub fn spawn_claimed_hunt_job(
    app: &mut App,
    settlement: Entity,
    name: &str,
    target: Entity,
    worker: Entity,
    work_amount: u16,
) -> Entity {
    if app.world().get::<GridPosition>(target).is_some() {
        // Legacy claimed-hunt fixtures assume an omniscient current-visibility seam so
        // mobile prey stay valid throughout execution unless a test explicitly hides them.
        crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(
            app.world_mut(),
        );
    }
    app.world_mut()
        .spawn((
            SettlementJobBundle::new(name, settlement),
            JobKind::Hunt,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(target)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("raw_meat"),
                amount: 1,
            },
            JobWorkAmount(work_amount),
            JobPriorityInputs::new(JobKind::Hunt.work_category(), 1, 1),
            ClaimedByWorker(worker),
        ))
        .id()
}

pub fn spawn_construction_site_with_inventory(
    app: &mut App,
    settlement: Entity,
    _name: &str,
    position: GridPosition,
    target: BuildingContentId,
    sticks: u32,
) -> Entity {
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            position,
            ConstructionTarget(target),
        ))
        .id();

    run_update_step(app);
    app.world_mut()
        .get_mut::<Inventory>(site)
        .unwrap()
        .add_stable(test_id("sticks"), sticks);
    site
}

pub fn spawn_claimed_construction_delivery_job(
    app: &mut App,
    settlement: Entity,
    name: &str,
    site: Entity,
    worker: Entity,
    amount: u32,
) -> Entity {
    app.world_mut()
        .spawn((
            SettlementJobBundle::new(name, settlement),
            JobKind::HaulToConstruction,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::Entity(site)),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount,
            },
            JobPriorityInputs::new(
                crate::gameplay::settlement::WorkCategory::Construction,
                1,
                2,
            ),
            ClaimedByWorker(worker),
        ))
        .id()
}
