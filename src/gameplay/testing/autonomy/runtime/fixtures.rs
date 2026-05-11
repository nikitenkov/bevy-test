use super::*;
use crate::gameplay::catalog::vanilla_ids::resource_semantics;
use crate::gameplay::economy::ResourceNodeStock;
use crate::gameplay::farming::{
    CropCatalog, CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldPlacementContext, FieldSeasonalWorkState, ProposedFieldPlacement,
    validate_field_placement,
};
use crate::gameplay::settlement::{
    Settlement, SettlementBuildQueue, mark_jobs_planning_inputs_dirty_entities,
};
use crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_authored_start;
use crate::gameplay::world::bootstrap::ScenarioProgressionState;
use crate::gameplay::world::{
    GameTime, GameTimeConfig, GridPosition, GridRect, NavigationGrid, Season, WorldMap,
    WorldSeasonState,
};
use crate::prelude::*;

const SANDBOX_FIELD_YEAR_SECONDS_PER_GAME_HOUR: f32 = 0.12;
const SANDBOX_FIELD_YEAR_PROBE_GRAIN: u32 = 4;
const SANDBOX_FIELD_YEAR_PROBE_SHEAVES: u32 = 0;
const SANDBOX_FIELD_YEAR_PROBE_TOOLS: u32 = 1;
const SANDBOX_CELLULAR_FIELD_PROBE_TOOLS: u32 = 2;
const SANDBOX_CELLULAR_FIELD_PROBE_SIZE: UVec2 = UVec2::new(3, 2);
const SANDBOX_MAX_FIELD_PROFILE_SIZE: UVec2 = UVec2::new(6, 4);
const SANDBOX_MAX_FIELD_PROFILE_GRAIN: u32 = 24;
const SANDBOX_MAX_FIELD_PROFILE_TOOLS: u32 = 4;
const SANDBOX_FIELD_YEAR_NEED_MAX: f32 = 3_000.0;
const SANDBOX_FIELD_YEAR_NEED_CRITICAL_THRESHOLD: f32 = 2_400.0;
const SANDBOX_FIELD_YEAR_FIELD_SEARCH_RADIUS: i32 = 12;
const SANDBOX_FIELD_PRESSURE_FIELD_COUNT: usize = 6;
const SANDBOX_FIELD_PRESSURE_PROBE_GRAIN: u32 = SANDBOX_FIELD_YEAR_PROBE_GRAIN;
const SANDBOX_FIELD_PRESSURE_PROBE_SHEAVES: u32 =
    SANDBOX_FIELD_YEAR_PROBE_GRAIN * (SANDBOX_FIELD_PRESSURE_FIELD_COUNT as u32 - 1);
const SANDBOX_FIELD_PRESSURE_STORAGE_CAPACITY: u32 = 4_096;

#[derive(Resource, Clone, Copy)]
struct SandboxFieldProbeNeedBuffer {
    settlement: Entity,
}

struct SandboxFieldProbeLayout {
    field_count: usize,
    field_size: UVec2,
    seed_grain: u32,
    seed_sheaves: u32,
    farming_tools: u32,
    storage_capacity: u32,
}

pub struct GuidedAutonomyFixture {
    pub app: App,
    pub settlement: Entity,
}

impl GuidedAutonomyFixture {
    pub fn opening() -> Self {
        let mut app = bootstrapped_gameplay_app_with_authored_start(
            crate::gameplay::world::scenario_ids::GUIDED_OPENING,
        );
        let settlement = player_controlled_settlement(app.world_mut());
        Self { app, settlement }
    }

    pub fn progression() -> Self {
        let mut fixture = Self::opening();
        configure_guided_progression_autonomy_probe(&mut fixture.app, fixture.settlement);
        fixture
    }

    pub fn clear_food_stock(&mut self) {
        clear_settlement_food_stock(&mut self.app, self.settlement);
    }

    pub fn run_probe(&mut self, seconds: u32) -> SettlementAutonomyReport {
        run_settlement_autonomy_probe(&mut self.app, self.settlement, seconds)
    }
}

/// Return the single player-controlled settlement entity from a handcrafted test world.
pub fn player_controlled_settlement(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .expect("a single player-controlled settlement")
}

/// Apply the guided-opening autonomy setup used by acceptance tests.
pub fn configure_guided_autonomy_scenario(app: &mut App, settlement: Entity) {
    {
        let world = app.world_mut();
        let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, STORAGE));
    }
    {
        let world = app.world_mut();
        let mut priorities = world
            .get_mut::<SettlementLaborPriorities>(settlement)
            .unwrap();
        priorities.set(WorkCategory::Construction, 5);
        priorities.set(WorkCategory::Hauling, 5);
        priorities.set(WorkCategory::Processing, 5);
        priorities.set(WorkCategory::Gathering, 4);
    }
    {
        let world = app.world_mut();
        let sticks = resource_id(world, "sticks");
        let stone = resource_id(world, "stone");
        let wooden_harpoon = resource_id(world, "wooden_harpoon");
        let primitive_knife = resource_id(world, "primitive_knife");
        let wooden_spear = resource_id(world, "wooden_spear");
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .unwrap();
        // Guided progression should reach a first follow-up storage hut without a second target
        // bump after the food-restock probe finishes, so keep a full hut's worth of sticks live.
        targets.set(sticks, 24);
        targets.set(stone, 8);
        targets.set_reserve_days(2);
        targets.set(wooden_harpoon, 0);
        targets.set(primitive_knife, 0);
        targets.set(wooden_spear, 0);
    }
    {
        let world = app.world_mut();
        let citizens: Vec<_> = world
            .query_filtered::<Entity, With<Citizen>>()
            .iter(world)
            .collect();
        for citizen in citizens {
            let mut needs = world.get_mut::<Needs>(citizen).unwrap();
            // The progression scenario runs ~400s probe + ~420s build follow-up (~820s total).
            // Buffers must be large enough that citizens survive long enough for the food pipeline
            // to sustain them, without relying on non-deterministic extra simulation steps.
            needs.get_mut(need_ids::HUNGER).max = 1000.0;
            needs.get_mut(need_ids::HUNGER).critical_threshold = 800.0;
            needs.get_mut(need_ids::REST).max = 1000.0;
            needs.get_mut(need_ids::REST).critical_threshold = 800.0;
        }
    }
}

pub fn configure_guided_progression_autonomy_probe(app: &mut App, settlement: Entity) {
    configure_guided_autonomy_scenario(app, settlement);
    clear_settlement_food_stock(app, settlement);
}

pub fn configure_sandbox_second_wave_autonomy_probe(app: &mut App, settlement: Entity) {
    clear_sandbox_probe_construction_sites(app.world_mut(), settlement);
}

pub fn configure_sandbox_food_preservation_autonomy_probe(app: &mut App, settlement: Entity) {
    clear_settlement_food_stock(app, settlement);

    let world = app.world_mut();
    let raw_fish = resource_id(world, "raw_fish");
    let dried_fish = resource_id(world, "dried_fish");
    let berries = resource_id(world, "berries");

    {
        let mut priorities = world
            .get_mut::<SettlementLaborPriorities>(settlement)
            .expect("sandbox food preservation probe should expose labor priorities");
        priorities.set(WorkCategory::Processing, 8);
        priorities.set(WorkCategory::Hauling, 7);
    }

    let citizens = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<Citizen>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for citizen in citizens {
        let Some(mut needs) = world.get_mut::<Needs>(citizen) else {
            continue;
        };
        needs.get_mut(need_ids::HUNGER).max = 3_000.0;
        needs.get_mut(need_ids::HUNGER).critical_threshold = 2_400.0;
        needs.get_mut(need_ids::REST).max = 3_000.0;
        needs.get_mut(need_ids::REST).critical_threshold = 2_400.0;
    }

    world
        .get_mut::<SettlementResourceTargets>(settlement)
        .expect("sandbox food preservation probe should expose resource targets")
        .set(dried_fish, 12);

    let storage_entities = world
        .query::<(Entity, &BelongsToSettlement, &StorageAccess)>()
        .iter(world)
        .filter_map(|(entity, belongs_to, access)| {
            (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                .then_some(entity)
        })
        .collect::<Vec<_>>();
    for storage in storage_entities {
        if let Some(mut inventory) = world.get_mut::<Inventory>(storage) {
            inventory.add_stable(raw_fish, 12);
            inventory.add_stable(berries, 80);
        }
    }

    let drying_rack = world
        .query_filtered::<(Entity, &BelongsToSettlement, &Building), With<Building>>()
        .iter(world)
        .find_map(|(entity, belongs_to, building)| {
            (belongs_to.settlement() == settlement
                && building.content_id().as_str() == "drying_rack")
                .then_some(entity)
        })
        .expect("sandbox food preservation probe should include the authored drying rack");
    let input_buffer = world
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>(drying_rack)
        .map(|buffers| buffers.input())
        .expect("sandbox food preservation probe should materialize drying rack buffers");
    if let Some(mut inventory) = world.get_mut::<Inventory>(input_buffer) {
        inventory.add_stable(raw_fish, 6);
    }

    crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    crate::gameplay::economy::run_storage_summary_runtime(world);
    mark_jobs_planning_inputs_dirty_entities(world, [settlement, drying_rack, input_buffer]);
}

pub fn configure_sandbox_fish_cascade_autonomy_probe(app: &mut App, settlement: Entity) {
    clear_settlement_food_stock(app, settlement);

    let world = app.world_mut();
    let raw_fish = resource_id(world, "raw_fish");
    let dried_fish = resource_id(world, "dried_fish");

    {
        let mut priorities = world
            .get_mut::<SettlementLaborPriorities>(settlement)
            .expect("sandbox fish cascade probe should expose labor priorities");
        priorities.set(WorkCategory::Processing, 8);
        priorities.set(WorkCategory::Hauling, 7);
        priorities.set(WorkCategory::Gathering, 7);
    }

    let mut citizens = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<Citizen>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    citizens.sort_by_key(|entity| entity.index());
    for (index, citizen) in citizens.into_iter().enumerate() {
        let Some(mut needs) = world.get_mut::<Needs>(citizen) else {
            continue;
        };
        needs.get_mut(need_ids::HUNGER).max = 3_000.0;
        needs.get_mut(need_ids::HUNGER).critical_threshold = 2_400.0;
        needs.get_mut(need_ids::REST).max = 3_000.0;
        needs.get_mut(need_ids::REST).critical_threshold = 2_400.0;
        needs.get_mut(need_ids::HUNGER).current = if index == 0 { 2_450.0 } else { 1_200.0 };
    }

    world
        .get_mut::<SettlementResourceTargets>(settlement)
        .expect("sandbox fish cascade probe should expose resource targets")
        .set(dried_fish, 12);

    let storage_entities = world
        .query::<(
            Entity,
            &BelongsToSettlement,
            &StorageAccess,
            Option<&PublicStorageCapacity>,
        )>()
        .iter(world)
        .filter_map(|(entity, belongs_to, access, capacity)| {
            (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                .then_some((entity, capacity.copied()))
        })
        .collect::<Vec<_>>();
    for (index, (storage, capacity)) in storage_entities.into_iter().enumerate() {
        let seed_amount = capacity.map_or(2, |capacity| {
            if index == 0 {
                capacity.0.saturating_sub(1)
            } else {
                2
            }
        });
        if let Some(mut inventory) = world.get_mut::<Inventory>(storage) {
            inventory.add_stable(raw_fish, seed_amount);
        }
    }

    let drying_rack = world
        .query_filtered::<(Entity, &BelongsToSettlement, &Building), With<Building>>()
        .iter(world)
        .find_map(|(entity, belongs_to, building)| {
            (belongs_to.settlement() == settlement
                && building.content_id().as_str() == "drying_rack")
                .then_some(entity)
        })
        .expect("sandbox fish cascade probe should include the authored drying rack");
    let buffers = world
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>(drying_rack)
        .copied()
        .expect("sandbox fish cascade probe should materialize drying rack buffers");
    if let Some(mut inventory) = world.get_mut::<Inventory>(buffers.input()) {
        inventory.add_stable(raw_fish, 2);
    }
    if let Some(mut inventory) = world.get_mut::<Inventory>(buffers.output()) {
        inventory.add_stable(dried_fish, 1);
    }

    crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    crate::gameplay::economy::run_storage_summary_runtime(world);
    mark_jobs_planning_inputs_dirty_entities(
        world,
        [settlement, drying_rack, buffers.input(), buffers.output()],
    );
}

pub fn configure_sandbox_forest_lifecycle_autonomy_probe(app: &mut App, _settlement: Entity) {
    let world = app.world_mut();
    let resource_catalog = world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .clone();
    let node_catalog = world
        .resource::<crate::gameplay::economy::NodeCatalog>()
        .clone();
    let apple_tree = node_catalog
        .resolve("apple_tree")
        .expect("sandbox forest lifecycle probe should resolve apple_tree");
    let sticks = resource_catalog
        .resolve("sticks")
        .expect("sandbox forest lifecycle probe should resolve sticks");
    let apple_tree_root = world
        .query::<(
            Entity,
            &crate::gameplay::economy::ResourceNodeKind,
            &crate::gameplay::world::GridPosition,
        )>()
        .iter(world)
        .find_map(|(entity, kind, position)| {
            (*kind == apple_tree && *position == crate::gameplay::world::GridPosition::new(30, 16))
                .then_some(entity)
        })
        .expect("sandbox should seed one far apple tree");
    let stick_facet =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resolver.harvest_source_facets_state(apple_tree_root)
        })
        .and_then(|state| {
            state
                .facets()
                .iter()
                .copied()
                .find(|facet| facet.resource() == sticks)
                .map(|facet| facet.entity())
        })
        .expect("sandbox apple tree should expose a stick facet");
    world
        .entity_mut(stick_facet)
        .insert(crate::gameplay::economy::ResourceNodeStock::new(sticks, 0));
}

pub fn configure_sandbox_field_autonomy_probe(app: &mut App, settlement: Entity) {
    configure_sandbox_field_autonomy_probe_with_layout(
        app,
        settlement,
        SandboxFieldProbeLayout {
            field_count: 1,
            field_size: UVec2::new(2, 2),
            seed_grain: SANDBOX_FIELD_YEAR_PROBE_GRAIN,
            seed_sheaves: SANDBOX_FIELD_YEAR_PROBE_SHEAVES,
            farming_tools: SANDBOX_FIELD_YEAR_PROBE_TOOLS,
            storage_capacity: 512,
        },
    );
    isolate_sandbox_field_probe(app.world_mut(), settlement);
}

pub fn configure_sandbox_cellular_field_autonomy_probe(app: &mut App, settlement: Entity) {
    configure_sandbox_field_autonomy_probe_with_layout(
        app,
        settlement,
        SandboxFieldProbeLayout {
            field_count: 1,
            field_size: SANDBOX_CELLULAR_FIELD_PROBE_SIZE,
            seed_grain: SANDBOX_FIELD_YEAR_PROBE_GRAIN,
            seed_sheaves: SANDBOX_FIELD_YEAR_PROBE_SHEAVES,
            farming_tools: SANDBOX_CELLULAR_FIELD_PROBE_TOOLS,
            storage_capacity: 512,
        },
    );
    isolate_sandbox_field_probe(app.world_mut(), settlement);
}

pub fn configure_sandbox_tight_storage_cellular_field_autonomy_probe(
    app: &mut App,
    settlement: Entity,
) {
    configure_sandbox_field_autonomy_probe_with_layout(
        app,
        settlement,
        SandboxFieldProbeLayout {
            field_count: 1,
            field_size: SANDBOX_CELLULAR_FIELD_PROBE_SIZE,
            seed_grain: SANDBOX_FIELD_YEAR_PROBE_GRAIN,
            seed_sheaves: SANDBOX_FIELD_YEAR_PROBE_SHEAVES,
            farming_tools: SANDBOX_CELLULAR_FIELD_PROBE_TOOLS,
            storage_capacity: 10,
        },
    );
    isolate_sandbox_field_probe(app.world_mut(), settlement);
}

pub fn configure_sandbox_small_field_profile_autonomy_probe(app: &mut App, settlement: Entity) {
    configure_sandbox_field_autonomy_probe_with_layout(
        app,
        settlement,
        SandboxFieldProbeLayout {
            field_count: 1,
            field_size: UVec2::new(2, 2),
            seed_grain: SANDBOX_FIELD_YEAR_PROBE_GRAIN,
            seed_sheaves: SANDBOX_FIELD_YEAR_PROBE_SHEAVES,
            farming_tools: SANDBOX_CELLULAR_FIELD_PROBE_TOOLS,
            storage_capacity: 512,
        },
    );
    isolate_sandbox_field_probe(app.world_mut(), settlement);
}

pub fn configure_sandbox_max_field_profile_autonomy_probe(app: &mut App, settlement: Entity) {
    configure_sandbox_field_autonomy_probe_with_layout(
        app,
        settlement,
        SandboxFieldProbeLayout {
            field_count: 1,
            field_size: SANDBOX_MAX_FIELD_PROFILE_SIZE,
            seed_grain: SANDBOX_MAX_FIELD_PROFILE_GRAIN,
            seed_sheaves: SANDBOX_FIELD_YEAR_PROBE_SHEAVES,
            farming_tools: SANDBOX_MAX_FIELD_PROFILE_TOOLS,
            storage_capacity: 1_024,
        },
    );
    isolate_sandbox_field_probe(app.world_mut(), settlement);
}

pub fn configure_sandbox_field_pressure_autonomy_probe(app: &mut App, settlement: Entity) {
    configure_sandbox_field_autonomy_probe_with_layout(
        app,
        settlement,
        SandboxFieldProbeLayout {
            field_count: SANDBOX_FIELD_PRESSURE_FIELD_COUNT,
            field_size: UVec2::new(2, 2),
            seed_grain: SANDBOX_FIELD_PRESSURE_PROBE_GRAIN,
            seed_sheaves: SANDBOX_FIELD_PRESSURE_PROBE_SHEAVES,
            farming_tools: SANDBOX_FIELD_YEAR_PROBE_TOOLS,
            storage_capacity: SANDBOX_FIELD_PRESSURE_STORAGE_CAPACITY,
        },
    );
}

fn configure_sandbox_field_autonomy_probe_with_layout(
    app: &mut App,
    settlement: Entity,
    layout: SandboxFieldProbeLayout,
) {
    configure_sandbox_second_wave_autonomy_probe(app, settlement);
    app.insert_resource(SandboxFieldProbeNeedBuffer { settlement })
        .add_systems(FixedUpdate, maintain_sandbox_field_probe_needs);

    let world = app.world_mut();
    ensure_sandbox_field_probe_unlocks(world, settlement);
    configure_sandbox_field_probe_priorities(world, settlement);
    clear_sandbox_field_probe_targets(world, settlement);
    buffer_sandbox_field_probe_needs(world, settlement);
    configure_sandbox_field_probe_time(world);
    clear_existing_settlement_fields(world, settlement);
    seed_sandbox_field_probe_storage(
        world,
        settlement,
        layout.seed_grain,
        layout.seed_sheaves,
        layout.farming_tools,
        layout.storage_capacity,
    );
    zero_wild_barley_nodes(world);
    place_sandbox_probe_fields(world, settlement, layout.field_count, layout.field_size);
}

fn isolate_sandbox_field_probe(world: &mut World, settlement: Entity) {
    world
        .entity_mut(settlement)
        .insert(SettlementBuildQueue::default())
        .remove::<ScenarioProgressionState>();
    clear_sandbox_probe_construction_sites(world, settlement);
}

fn clear_sandbox_probe_construction_sites(world: &mut World, settlement: Entity) {
    let site_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<ConstructionSite>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();

    for entity in site_entities {
        assert!(
            world.despawn(entity),
            "sandbox progression probes should be able to clear settlement construction sites"
        );
    }
}

fn ensure_sandbox_field_probe_unlocks(world: &mut World, settlement: Entity) {
    let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
    apply_unlock(&mut unlocks, STORAGE);
    apply_unlock(&mut unlocks, FOOD_PREPARATION);
    apply_unlock(&mut unlocks, GRAIN_PREPARATION);
    apply_unlock(&mut unlocks, CULTIVATION);
}

fn configure_sandbox_field_probe_priorities(world: &mut World, settlement: Entity) {
    let mut priorities = world
        .get_mut::<SettlementLaborPriorities>(settlement)
        .unwrap();
    priorities.set(WorkCategory::Farming, 7);
    priorities.set(WorkCategory::Processing, 6);
    priorities.set(WorkCategory::Hauling, 5);
    priorities.set(WorkCategory::Gathering, 0);
    priorities.set(WorkCategory::Construction, 0);
    priorities.set(WorkCategory::Forestry, 0);
}

fn buffer_sandbox_field_probe_needs(world: &mut World, settlement: Entity) {
    let citizens = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<Citizen>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for citizen in citizens {
        let mut needs = world.get_mut::<Needs>(citizen).unwrap();
        needs.get_mut(need_ids::HUNGER).max = SANDBOX_FIELD_YEAR_NEED_MAX;
        needs.get_mut(need_ids::HUNGER).critical_threshold =
            SANDBOX_FIELD_YEAR_NEED_CRITICAL_THRESHOLD;
        needs.get_mut(need_ids::REST).max = SANDBOX_FIELD_YEAR_NEED_MAX;
        needs.get_mut(need_ids::REST).critical_threshold =
            SANDBOX_FIELD_YEAR_NEED_CRITICAL_THRESHOLD;
    }
}

fn maintain_sandbox_field_probe_needs(
    buffer: Res<SandboxFieldProbeNeedBuffer>,
    mut citizens: Query<(&BelongsToSettlement, &mut Needs), With<Citizen>>,
) {
    for (belongs_to, mut needs) in &mut citizens {
        if belongs_to.settlement() != buffer.settlement {
            continue;
        }

        needs.get_mut(need_ids::HUNGER).max = SANDBOX_FIELD_YEAR_NEED_MAX;
        needs.get_mut(need_ids::HUNGER).critical_threshold =
            SANDBOX_FIELD_YEAR_NEED_CRITICAL_THRESHOLD;
        needs.get_mut(need_ids::REST).max = SANDBOX_FIELD_YEAR_NEED_MAX;
        needs.get_mut(need_ids::REST).critical_threshold =
            SANDBOX_FIELD_YEAR_NEED_CRITICAL_THRESHOLD;
    }
}

fn clear_sandbox_field_probe_targets(world: &mut World, settlement: Entity) {
    let mut targets = world
        .get_mut::<SettlementResourceTargets>(settlement)
        .unwrap();
    let resources = targets
        .iter()
        .map(|(resource, _)| resource)
        .collect::<Vec<_>>();
    for resource in resources {
        targets.set(resource, 0);
    }
    targets.set_reserve_days(0);
    targets.set_birth_reserve_days(0);
}

fn configure_sandbox_field_probe_time(world: &mut World) {
    world.resource_mut::<GameTimeConfig>().seconds_per_game_hour =
        SANDBOX_FIELD_YEAR_SECONDS_PER_GAME_HOUR;
    let spring_start = GameTime::new(1, Season::Spring, 1, 0);
    *world.resource_mut::<GameTime>() = spring_start;
    *world.resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
}

fn clear_existing_settlement_fields(world: &mut World, settlement: Entity) {
    let fields = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<CultivatedField>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for field in fields {
        assert!(
            world.despawn(field),
            "sandbox field autonomy probe should be able to clear prior cultivated fields"
        );
    }
}

fn seed_sandbox_field_probe_storage(
    world: &mut World,
    settlement: Entity,
    seed_grain: u32,
    seed_sheaves: u32,
    farming_tools: u32,
    storage_capacity: u32,
) {
    let primitive_spud = resource_id(world, "primitive_spud");
    let barley_grain = resource_id(world, "barley_grain");
    let barley_sheaf = resource_id(world, "barley_sheaf");
    let anchor = settlement_probe_anchor(world, settlement);

    {
        let mut inventories = world.query::<(&BelongsToSettlement, &mut Inventory)>();
        for (belongs_to, mut inventory) in inventories.iter_mut(world) {
            if belongs_to.settlement() != settlement {
                continue;
            }

            for resource in [primitive_spud, barley_grain, barley_sheaf] {
                let amount = inventory.amount(resource);
                inventory.remove(resource, amount);
            }
        }
    }

    let probe_storage = world
        .spawn((
            Name::new("Probe Public Storage"),
            BelongsToSettlement(settlement),
            anchor,
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(storage_capacity),
        ))
        .id();
    let mut inventory = world.get_mut::<Inventory>(probe_storage).unwrap();
    inventory.add_stable(primitive_spud, farming_tools);
    inventory.add_stable(barley_grain, seed_grain);
    inventory.add_stable(barley_sheaf, seed_sheaves);

    crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    crate::gameplay::economy::run_storage_summary_runtime(world);
}

fn zero_wild_barley_nodes(world: &mut World) {
    let barley_sheaf = resource_id(world, "barley_sheaf");
    let resource_nodes = world
        .query_filtered::<Entity, With<ResourceNode>>()
        .iter(world)
        .collect::<Vec<_>>();
    let barley_facets =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resource_nodes
                .iter()
                .filter_map(|entity| {
                    resolver
                        .harvest_source_state_for_resource(*entity, barley_sheaf)
                        .map(|state| state.primary_facet_entity())
                })
                .collect::<Vec<_>>()
        });

    for facet in barley_facets {
        if let Some(mut stock) = world.get_mut::<ResourceNodeStock>(facet) {
            stock.clear_remaining();
        }
    }
}

fn place_sandbox_probe_fields(
    world: &mut World,
    settlement: Entity,
    field_count: usize,
    field_size: UVec2,
) {
    let barley = world
        .resource::<CropCatalog>()
        .resolve("barley")
        .expect("sandbox field autonomy probe should resolve barley");
    let footprints =
        find_probe_field_footprints(world, settlement, barley, field_count, field_size);
    let mut fields = Vec::with_capacity(footprints.len());
    let season = world.resource::<WorldSeasonState>().current();
    for (index, footprint) in footprints.into_iter().enumerate() {
        let field = world
            .spawn((
                Name::new(format!("Cultivated Field {}", index + 1)),
                CultivatedField,
                BelongsToSettlement(settlement),
                FieldCrop(barley),
                footprint.clone(),
                FieldCellStates::from_footprint(&footprint, season),
                FieldLifecycleStage::Fallow,
                FieldSeasonalWorkState::new(season),
                FieldHarvestState::default(),
            ))
            .id();
        fields.push(field);
    }
    let dirty_entities = std::iter::once(settlement)
        .chain(fields.iter().copied())
        .collect::<Vec<_>>();
    mark_jobs_planning_inputs_dirty_entities(world, dirty_entities);
}

fn find_probe_field_footprints(
    world: &mut World,
    settlement: Entity,
    crop: crate::gameplay::farming::CropId,
    field_count: usize,
    field_size: UVec2,
) -> Vec<FieldFootprint> {
    let anchor = settlement_probe_anchor(world, settlement);
    let settlements = world
        .query_filtered::<Entity, With<Settlement>>()
        .iter(world)
        .collect::<Vec<_>>();
    let mut existing_fields = world
        .query_filtered::<&FieldFootprint, With<CultivatedField>>()
        .iter(world)
        .cloned()
        .collect::<Vec<_>>();
    let crop_catalog = world.resource::<CropCatalog>().clone();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .expect("sandbox field autonomy probe requires a navigation grid");
    let mut selected = Vec::with_capacity(field_count);

    for radius in 0..=SANDBOX_FIELD_YEAR_FIELD_SEARCH_RADIUS {
        for y in (anchor.0.y - radius)..=(anchor.0.y + radius) {
            for x in (anchor.0.x - radius)..=(anchor.0.x + radius) {
                let rect = GridRect::new(x, y, field_size.x, field_size.y);
                let footprint = FieldFootprint::rectangle(rect);
                let request = ProposedFieldPlacement {
                    settlement,
                    crop,
                    footprint: footprint.clone(),
                };
                if validate_field_placement(
                    &FieldPlacementContext {
                        crop_catalog: &crop_catalog,
                        navigation,
                        settlements: &settlements,
                        existing_fields: &existing_fields,
                    },
                    request,
                )
                .is_ok()
                {
                    existing_fields.push(footprint.clone());
                    selected.push(footprint);
                    if selected.len() == field_count {
                        return selected;
                    }
                }
            }
        }
    }

    panic!(
        "sandbox field autonomy probe could only place {} of {} requested nearby {}x{} barley fields",
        selected.len(),
        field_count,
        field_size.x,
        field_size.y
    );
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn field_probe_need_buffer_updates_late_arriving_citizens() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let other_settlement = world.spawn_empty().id();
        world.insert_resource(SandboxFieldProbeNeedBuffer { settlement });

        let citizen = world
            .spawn((Citizen, BelongsToSettlement(settlement), Needs::default()))
            .id();
        let other_citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(other_settlement),
                Needs::default(),
            ))
            .id();

        world
            .run_system_once(maintain_sandbox_field_probe_needs)
            .expect("field probe need buffering should run");

        let buffered = world.get::<Needs>(citizen).unwrap();
        assert_eq!(
            buffered.get(need_ids::HUNGER).max,
            SANDBOX_FIELD_YEAR_NEED_MAX
        );
        assert_eq!(
            buffered.get(need_ids::HUNGER).critical_threshold,
            SANDBOX_FIELD_YEAR_NEED_CRITICAL_THRESHOLD
        );
        assert_eq!(
            buffered.get(need_ids::REST).max,
            SANDBOX_FIELD_YEAR_NEED_MAX
        );
        assert_eq!(
            buffered.get(need_ids::REST).critical_threshold,
            SANDBOX_FIELD_YEAR_NEED_CRITICAL_THRESHOLD
        );

        let untouched = world.get::<Needs>(other_citizen).unwrap();
        assert_ne!(
            untouched.get(need_ids::HUNGER).max,
            SANDBOX_FIELD_YEAR_NEED_MAX
        );
        assert_ne!(
            untouched.get(need_ids::REST).max,
            SANDBOX_FIELD_YEAR_NEED_MAX
        );
    }
}

fn settlement_probe_anchor(world: &mut World, settlement: Entity) -> GridPosition {
    if let Some(anchor) = world.get::<GridPosition>(settlement).copied() {
        return anchor;
    }

    world
        .query_filtered::<(&GridPosition, &BelongsToSettlement), With<Citizen>>()
        .iter(world)
        .find_map(|(position, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(*position)
        })
        .expect("sandbox field autonomy probe requires a settlement anchor or citizen position")
}

pub fn clear_settlement_food_stock(app: &mut App, settlement: Entity) {
    {
        let world = app.world_mut();
        let resource_catalog = world
            .resource::<crate::gameplay::economy::ResourceCatalog>()
            .clone();
        let taxonomy_queries = world.resource::<ResourceTaxonomyQueryService>().clone();
        let mut inventories =
            world.query::<(&BelongsToSettlement, &StorageAccess, &mut Inventory)>();
        for (belongs_to, access, mut inventory) in inventories.iter_mut(world) {
            if belongs_to.settlement() != settlement || *access != StorageAccess::Public {
                continue;
            }

            let food_resources = inventory
                .iter()
                .filter_map(|(resource, _amount)| {
                    (taxonomy_queries.is_consumable_food(&resource_catalog, resource)
                        || resource_catalog
                            .has_semantic(resource, resource_semantics::RAW_INGREDIENT))
                    .then_some(resource)
                })
                .collect::<Vec<_>>();
            for resource in food_resources {
                let amount = inventory.amount(resource);
                inventory.remove(resource, amount);
            }
        }
        crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    }
    crate::gameplay::economy::run_storage_summary_runtime(app.world_mut());
}
