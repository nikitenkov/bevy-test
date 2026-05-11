use std::time::Duration;

use bevy::ecs::system::{RunSystemOnce, SystemState};

use crate::gameplay::construction::placement::{
    RuntimeBuildingPlacementError, ScriptedBuildingPlacement,
};
use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionState, ConstructionTarget,
};
use crate::gameplay::economy::{Inventory, ResourceId, StorageAccess};
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::read_model::diagnostics::{
    SettlementAlert, SettlementAlertContext, SettlementStockEntry,
};
use crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world;
use crate::gameplay::settlement::{
    AiControlledSettlement, BelongsToSettlement, Citizen, ConstructionSite,
    PlayerControlledSettlement, SettlementLaborPriorities, SettlementResourceTargets,
    SettlementUnlockState, WorkCategory,
};
use crate::gameplay::testing::capture::collect_settlement_job_snapshots;
use crate::gameplay::testing::fixtures::SettlementFixtureBuilder;
use crate::gameplay::testing::inspectors::{
    TestingJobSnapshot, TestingStorageSnapshot, TestingWorkerSnapshot, collect_worker_snapshots,
};
use crate::gameplay::testing::performance::{
    callgrind_runtime_collection_active, profiling_trace_features_enabled,
    take_callgrind_gameplay_step_warmup_steps,
};
use crate::gameplay::testing::runtime::{
    GameplayStepDriver, RuntimeInvariantPolicy, bootstrapped_gameplay_app,
    bootstrapped_gameplay_app_with_start_variant, procedural_test_start_variant,
    run_profiled_gameplay_loop_steps,
};
use crate::gameplay::world::bootstrap::{ScenarioProgressionState, scenario_ids};
use crate::gameplay::world::{
    DynamicBlocker, GameTime, GameTimeDuration, GridPosition, NavigationGrid, Season,
    SelectedScenarioId, SelectedStartVariant, WorldMap, WorldSeasonState,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameplayPerturbationSource {
    DefaultGameplay,
    StartVariant(Box<SelectedStartVariant>),
}

impl GameplayPerturbationSource {
    fn label(&self) -> String {
        match self {
            Self::DefaultGameplay => "default gameplay runtime".to_string(),
            Self::StartVariant(start_variant) => match start_variant.as_ref() {
                SelectedStartVariant::AuthoredScenario(scenario) => scenario.as_str().to_string(),
                SelectedStartVariant::ProceduralPreset {
                    preset_id,
                    world_request,
                } => {
                    format!(
                        "procedural preset `{preset_id}` with seed {}",
                        world_request.requested_seed
                    )
                }
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameplayPerturbationSettlements {
    pub player: Entity,
    pub ai_controlled: Vec<Entity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerturbationNavigationBlocker {
    Building,
    ConstructionSite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstructionSitePlacementMode {
    /// Uses the scripted placement authority while preserving the bootstrap
    /// provenance label in perturbation scenarios.
    BootstrapQueued,
    /// Uses the same scripted placement authority for non-bootstrap authored or
    /// test setup.
    ScriptedValidated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryPerturbation {
    AddStable(u32),
    Remove(u32),
    SetStable(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameplayPerturbation {
    SetNavigationCells {
        blocker: PerturbationNavigationBlocker,
        blocked: bool,
        cells: Vec<GridPosition>,
    },
    DespawnEntity {
        entity: Entity,
    },
    AddPlayerConstructionSite {
        building: BuildingContentId,
        anchor: GridPosition,
        mode: ConstructionSitePlacementMode,
    },
    AddPlayerPublicStorage {
        position: GridPosition,
        capacity: u32,
    },
    AddPlayerStash {
        position: GridPosition,
        access: StorageAccess,
        capacity: Option<u32>,
        contents: Vec<(ResourceId, u32)>,
    },
    SetPlayerLaborPriority {
        category: WorkCategory,
        priority: i32,
    },
    SetPlayerResourceTarget {
        resource: ResourceId,
        target: u32,
    },
    SetPlayerUnlock {
        unlock: Unlock,
        unlocked: bool,
    },
    SetGameTime {
        game_time: GameTime,
    },
    AdvanceGameTime {
        duration: GameTimeDuration,
    },
    SetSeason {
        season: Season,
    },
    EditInventory {
        entity: Entity,
        resource: ResourceId,
        edit: InventoryPerturbation,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameplayProgressionSnapshot {
    pub completed_once: Vec<&'static str>,
    pub active_repeatable: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameplayConstructionSiteSnapshot {
    pub entity: Entity,
    pub target: BuildingContentId,
    pub state: ConstructionState,
    pub position: GridPosition,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameplayPerturbationSnapshot {
    pub source: GameplayPerturbationSource,
    pub player_settlement: Entity,
    pub game_time: GameTime,
    pub season: WorldSeasonState,
    pub progression: Option<GameplayProgressionSnapshot>,
    pub jobs: Vec<TestingJobSnapshot>,
    pub workers: Vec<TestingWorkerSnapshot>,
    pub storages: Vec<TestingStorageSnapshot>,
    pub construction_sites: Vec<GameplayConstructionSiteSnapshot>,
    pub resource_targets: Vec<(ResourceId, u32)>,
    pub labor_priorities: Vec<(WorkCategory, i32)>,
    pub unlocks: Vec<Unlock>,
    pub storage: Vec<SettlementStockEntry>,
    pub alert_context: Option<SettlementAlertContext>,
    pub alerts: Vec<SettlementAlert>,
    pub read_model: UiFrameReadModel,
    pub trace: Vec<String>,
}

impl GameplayPerturbationSnapshot {
    pub fn open_actionable_jobs(&self) -> Vec<&TestingJobSnapshot> {
        self.jobs
            .iter()
            .filter(|job| job.is_open_actionable())
            .collect()
    }

    pub fn blocked_jobs(&self) -> Vec<&TestingJobSnapshot> {
        self.jobs.iter().filter(|job| job.is_blocked()).collect()
    }

    pub fn reopened_jobs_since<'a>(&'a self, previous: &'a Self) -> Vec<&'a TestingJobSnapshot> {
        let previous_by_entity = previous
            .jobs
            .iter()
            .map(|job| (job.entity, job))
            .collect::<HashMap<_, _>>();
        self.jobs
            .iter()
            .filter(|job| {
                previous_by_entity
                    .get(&job.entity)
                    .is_some_and(|previous| job.reopened_from(previous))
            })
            .collect()
    }
}

pub struct GameplayPerturbationHarness {
    app: App,
    source: GameplayPerturbationSource,
    settlements: GameplayPerturbationSettlements,
    pending_mutations: Vec<GameplayPerturbation>,
    trace: Vec<String>,
}

impl GameplayPerturbationHarness {
    pub fn default_gameplay() -> Self {
        Self::from_app(
            bootstrapped_gameplay_app(),
            GameplayPerturbationSource::DefaultGameplay,
        )
    }

    pub fn new<S>(scenario: S) -> Self
    where
        S: Into<SelectedScenarioId>,
    {
        Self::scenario(scenario)
    }

    pub fn scenario<S>(scenario: S) -> Self
    where
        S: Into<SelectedScenarioId>,
    {
        let scenario = scenario.into();
        Self::start_variant(SelectedStartVariant::from(scenario))
    }

    pub fn start_variant<V>(start_variant: V) -> Self
    where
        V: Into<SelectedStartVariant>,
    {
        let start_variant = start_variant.into();
        Self::from_app(
            bootstrapped_gameplay_app_with_start_variant(start_variant.clone()),
            GameplayPerturbationSource::StartVariant(Box::new(start_variant)),
        )
    }

    pub fn procedural_preset(preset_id: impl Into<Box<str>>, seed: Option<u64>) -> Self {
        Self::start_variant(procedural_test_start_variant(preset_id, seed))
    }

    pub fn guided_opening() -> Self {
        Self::scenario(scenario_ids::GUIDED_OPENING)
    }

    pub fn sandbox() -> Self {
        Self::scenario(scenario_ids::SANDBOX)
    }

    fn from_app(mut app: App, source: GameplayPerturbationSource) -> Self {
        let settlements = discover_settlements(app.world_mut());
        let mut harness = Self {
            app,
            source,
            settlements,
            pending_mutations: Vec::new(),
            trace: Vec::new(),
        };
        harness.record_trace("bootstrapped perturbation harness");
        harness
    }

    pub const fn source(&self) -> &GameplayPerturbationSource {
        &self.source
    }

    pub fn scenario_id(&self) -> Option<&str> {
        self.selected_start_variant()
            .and_then(SelectedStartVariant::as_authored_scenario_id)
            .map(SelectedScenarioId::as_str)
    }

    pub fn selected_start_variant(&self) -> Option<&SelectedStartVariant> {
        match &self.source {
            GameplayPerturbationSource::DefaultGameplay => None,
            GameplayPerturbationSource::StartVariant(start_variant) => Some(start_variant.as_ref()),
        }
    }

    pub fn settlements(&self) -> &GameplayPerturbationSettlements {
        &self.settlements
    }

    pub const fn player_settlement(&self) -> Entity {
        self.settlements.player
    }

    pub fn with_setup(mut self, setup: impl FnOnce(&mut App, Entity)) -> Self {
        let player = self.player_settlement();
        setup(&mut self.app, player);
        self.record_trace("applied player setup");
        self
    }

    pub fn queue(&mut self, mutation: GameplayPerturbation) -> &mut Self {
        self.record_trace(format!("queued {mutation:?}"));
        self.pending_mutations.push(mutation);
        self
    }

    pub fn queue_navigation_cells(
        &mut self,
        blocker: PerturbationNavigationBlocker,
        blocked: bool,
        cells: impl IntoIterator<Item = GridPosition>,
    ) -> &mut Self {
        self.queue(GameplayPerturbation::SetNavigationCells {
            blocker,
            blocked,
            cells: cells.into_iter().collect(),
        })
    }

    pub fn queue_player_construction_site(
        &mut self,
        building: BuildingContentId,
        anchor: GridPosition,
    ) -> &mut Self {
        self.queue_player_construction_site_with_mode(
            building,
            anchor,
            ConstructionSitePlacementMode::ScriptedValidated,
        )
    }

    pub fn queue_player_construction_site_with_mode(
        &mut self,
        building: BuildingContentId,
        anchor: GridPosition,
        mode: ConstructionSitePlacementMode,
    ) -> &mut Self {
        self.queue(GameplayPerturbation::AddPlayerConstructionSite {
            building,
            anchor,
            mode,
        })
    }

    pub fn queue_player_public_storage(
        &mut self,
        position: GridPosition,
        capacity: u32,
    ) -> &mut Self {
        self.queue(GameplayPerturbation::AddPlayerPublicStorage { position, capacity })
    }

    pub fn queue_player_stash(
        &mut self,
        position: GridPosition,
        access: StorageAccess,
        capacity: Option<u32>,
        contents: impl IntoIterator<Item = (ResourceId, u32)>,
    ) -> &mut Self {
        self.queue(GameplayPerturbation::AddPlayerStash {
            position,
            access,
            capacity,
            contents: contents.into_iter().collect(),
        })
    }

    pub fn queue_player_labor_priority(
        &mut self,
        category: WorkCategory,
        priority: i32,
    ) -> &mut Self {
        self.queue(GameplayPerturbation::SetPlayerLaborPriority { category, priority })
    }

    pub fn queue_player_resource_target(&mut self, resource: ResourceId, target: u32) -> &mut Self {
        self.queue(GameplayPerturbation::SetPlayerResourceTarget { resource, target })
    }

    pub fn queue_player_unlock(&mut self, unlock: impl Into<Unlock>, unlocked: bool) -> &mut Self {
        let unlock = unlock.into();
        self.queue(GameplayPerturbation::SetPlayerUnlock { unlock, unlocked })
    }

    pub fn queue_game_time(&mut self, game_time: GameTime) -> &mut Self {
        self.queue(GameplayPerturbation::SetGameTime { game_time })
    }

    pub fn queue_advance_game_time(&mut self, duration: GameTimeDuration) -> &mut Self {
        self.queue(GameplayPerturbation::AdvanceGameTime { duration })
    }

    pub fn queue_season(&mut self, season: Season) -> &mut Self {
        self.queue(GameplayPerturbation::SetSeason { season })
    }

    pub fn queue_inventory_edit(
        &mut self,
        entity: Entity,
        resource: ResourceId,
        edit: InventoryPerturbation,
    ) -> &mut Self {
        self.queue(GameplayPerturbation::EditInventory {
            entity,
            resource,
            edit,
        })
    }

    pub fn queue_despawn(&mut self, entity: Entity) -> &mut Self {
        self.queue(GameplayPerturbation::DespawnEntity { entity })
    }

    pub fn apply_pending(&mut self) -> &mut Self {
        let pending_mutations = std::mem::take(&mut self.pending_mutations);
        for mutation in pending_mutations {
            self.apply_mutation(mutation);
        }
        self
    }

    pub fn mutate(
        &mut self,
        mutation: impl FnOnce(&mut App, &GameplayPerturbationSettlements),
    ) -> &mut Self {
        self.mutate_named("custom mutation", mutation)
    }

    pub fn mutate_named(
        &mut self,
        label: impl Into<String>,
        mutation: impl FnOnce(&mut App, &GameplayPerturbationSettlements),
    ) -> &mut Self {
        let label = label.into();
        mutation(&mut self.app, &self.settlements);
        self.record_trace(format!("applied {label}"));
        self
    }

    pub fn mutate_player(&mut self, mutation: impl FnOnce(&mut App, Entity)) -> &mut Self {
        self.mutate_player_named("custom player mutation", mutation)
    }

    pub fn mutate_player_named(
        &mut self,
        label: impl Into<String>,
        mutation: impl FnOnce(&mut App, Entity),
    ) -> &mut Self {
        let player = self.player_settlement();
        let label = label.into();
        mutation(&mut self.app, player);
        self.record_trace(format!("applied {label}"));
        self
    }

    pub fn run_update(&mut self) -> &mut Self {
        self.apply_pending();
        GameplayStepDriver::new(&mut self.app).run_update();
        self.record_trace("ran update step");
        self
    }

    pub fn advance_steps(&mut self, steps: usize, delta: Duration) -> &mut Self {
        self.apply_pending();
        if !callgrind_runtime_collection_active() {
            let _measured_span = profiling_trace_features_enabled()
                .then(|| tracing::info_span!("perf_probe.runtime_measured").entered());
            GameplayStepDriver::new(&mut self.app).run_gameplay_steps(steps, delta);
        } else {
            let warmup_steps = take_callgrind_gameplay_step_warmup_steps(steps);
            if warmup_steps > 0 {
                let _warmup_span = profiling_trace_features_enabled()
                    .then(|| tracing::info_span!("perf_probe.runtime_warmup").entered());
                GameplayStepDriver::new(&mut self.app).run_gameplay_steps(warmup_steps, delta);
            }

            let profiled_steps = steps - warmup_steps;
            if profiled_steps > 0 {
                let _measured_span = profiling_trace_features_enabled()
                    .then(|| tracing::info_span!("perf_probe.runtime_measured").entered());
                run_profiled_gameplay_loop_steps(
                    &mut self.app,
                    RuntimeInvariantPolicy::Ignore,
                    profiled_steps,
                    delta,
                );
            }
        }
        self.record_trace(format!("advanced {steps} gameplay steps by {delta:?}"));
        self
    }

    pub fn advance_seconds(&mut self, seconds: u32) -> &mut Self {
        self.advance_steps(seconds as usize, Duration::from_secs(1))
    }

    pub fn capture_player_snapshot(&mut self) -> GameplayPerturbationSnapshot {
        self.apply_pending();
        self.record_trace("captured player snapshot");

        let settlement = self.player_settlement();
        let read_model = collect_ui_frame_read_model_from_world(self.app.world_mut());
        let game_time = read_model.game_time;
        let season = *self
            .app
            .world()
            .get_resource::<WorldSeasonState>()
            .expect("world season state should be present in gameplay perturbation harness");
        let jobs = collect_settlement_job_snapshots(self.app.world_mut(), settlement);
        let workers = collect_worker_snapshots(self.app.world_mut(), settlement);
        let storages = collect_settlement_storage_snapshots(self.app.world_mut(), settlement);
        let construction_sites = collect_construction_sites(self.app.world_mut(), settlement);
        let progression = collect_progression_snapshot(self.app.world(), settlement);
        let resource_targets = collect_resource_targets(self.app.world(), settlement);
        let labor_priorities = collect_labor_priorities(self.app.world(), settlement);
        let unlocks = collect_unlocks(self.app.world(), settlement);
        let storage = read_model.diagnostics.stock.clone();
        let alert_context = read_model.diagnostics.alert_context;
        let alerts = read_model.diagnostics.alerts.clone();

        GameplayPerturbationSnapshot {
            source: self.source.clone(),
            player_settlement: settlement,
            game_time,
            season,
            progression,
            jobs,
            workers,
            storages,
            construction_sites,
            resource_targets,
            labor_priorities,
            unlocks,
            storage,
            alert_context,
            alerts,
            read_model,
            trace: self.trace.clone(),
        }
    }

    pub fn assert_player_read_model_consistent(&mut self) -> GameplayPerturbationSnapshot {
        let snapshot = self.capture_player_snapshot();
        assert_eq!(
            snapshot.storage, snapshot.read_model.diagnostics.stock,
            "stock summary diverged from the UI frame read model: {snapshot:?}"
        );
        assert_eq!(
            snapshot.alerts, snapshot.read_model.diagnostics.alerts,
            "alert summary diverged from the UI frame read model: {snapshot:?}"
        );
        snapshot
    }

    pub fn trace(&self) -> &[String] {
        self.trace.as_slice()
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn world(&self) -> &World {
        self.app.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub fn into_app(self) -> App {
        self.app
    }

    fn apply_mutation(&mut self, mutation: GameplayPerturbation) {
        let mutation_label = format!("{mutation:?}");
        let result = match mutation {
            GameplayPerturbation::SetNavigationCells {
                blocker,
                blocked,
                cells,
            } => {
                apply_navigation_perturbation(self.app.world_mut(), blocker, blocked, &cells);
                Ok(())
            }
            GameplayPerturbation::DespawnEntity { entity } => {
                assert!(
                    self.app.world_mut().despawn(entity),
                    "failed to despawn missing entity {entity:?} in {}",
                    self.source.label()
                );
                Ok(())
            }
            GameplayPerturbation::AddPlayerConstructionSite {
                building,
                anchor,
                mode,
            } => {
                let settlement = self.player_settlement();
                match mode {
                    ConstructionSitePlacementMode::BootstrapQueued => {
                        place_bootstrap_construction_site(
                            self.app.world_mut(),
                            settlement,
                            building,
                            anchor,
                        )
                        .map(|_| ())
                    }
                    ConstructionSitePlacementMode::ScriptedValidated => {
                        place_scripted_construction_site(
                            self.app.world_mut(),
                            settlement,
                            building,
                            anchor,
                        )
                        .map(|_| ())
                    }
                }
            }
            GameplayPerturbation::AddPlayerPublicStorage { position, capacity } => {
                let settlement = self.player_settlement();
                let mut fixture =
                    SettlementFixtureBuilder::existing(self.app.world_mut(), settlement);
                fixture.public_storage(position, capacity);
                Ok(())
            }
            GameplayPerturbation::AddPlayerStash {
                position,
                access,
                capacity,
                contents,
            } => {
                let settlement = self.player_settlement();
                let inventory = stable_inventory(contents);
                let mut fixture =
                    SettlementFixtureBuilder::existing(self.app.world_mut(), settlement);
                fixture.stash(position, inventory, access, capacity);
                Ok(())
            }
            GameplayPerturbation::SetPlayerLaborPriority { category, priority } => {
                let settlement = self.player_settlement();
                self.app
                    .world_mut()
                    .get_mut::<SettlementLaborPriorities>(settlement)
                    .unwrap_or_else(|| {
                        panic!(
                            "player settlement {:?} is missing labor priorities in {}",
                            settlement,
                            self.source.label()
                        )
                    })
                    .set(category, priority);
                Ok(())
            }
            GameplayPerturbation::SetPlayerResourceTarget { resource, target } => {
                let settlement = self.player_settlement();
                self.app
                    .world_mut()
                    .get_mut::<SettlementResourceTargets>(settlement)
                    .unwrap_or_else(|| {
                        panic!(
                            "player settlement {:?} is missing resource targets in {}",
                            settlement,
                            self.source.label()
                        )
                    })
                    .set(resource, target);
                Ok(())
            }
            GameplayPerturbation::SetPlayerUnlock { unlock, unlocked } => {
                let settlement = self.player_settlement();
                self.app
                    .world_mut()
                    .get_mut::<SettlementUnlockState>(settlement)
                    .unwrap_or_else(|| {
                        panic!(
                            "player settlement {:?} is missing unlock state in {}",
                            settlement,
                            self.source.label()
                        )
                    })
                    .set_unlocked(unlock, unlocked);
                Ok(())
            }
            GameplayPerturbation::SetGameTime { game_time } => {
                set_game_time(self.app.world_mut(), game_time);
                Ok(())
            }
            GameplayPerturbation::AdvanceGameTime { duration } => {
                let next = self
                    .app
                    .world()
                    .resource::<GameTime>()
                    .advance_by_duration(duration);
                set_game_time(self.app.world_mut(), next);
                Ok(())
            }
            GameplayPerturbation::SetSeason { season } => {
                let current = *self.app.world().resource::<GameTime>();
                set_game_time(
                    self.app.world_mut(),
                    GameTime::new(
                        current.year(),
                        season,
                        current.day_of_season(),
                        current.hour_of_day(),
                    ),
                );
                Ok(())
            }
            GameplayPerturbation::EditInventory {
                entity,
                resource,
                edit,
            } => {
                apply_inventory_perturbation(self.app.world_mut(), entity, resource, edit);
                Ok(())
            }
        };

        if let Err(error) = result {
            panic!(
                "failed to apply {mutation_label} in {}: {error:?}; trace: {:?}",
                self.source.label(),
                self.trace
            );
        }
        self.record_trace(format!("applied {mutation_label}"));
    }

    fn record_trace(&mut self, message: impl Into<String>) {
        let stamp = self
            .app
            .world()
            .get_resource::<GameTime>()
            .map(GameTime::format_date_time)
            .unwrap_or_else(|| "time unavailable".to_string());
        self.trace.push(format!(
            "[{} @ {}] {}",
            self.source.label(),
            stamp,
            message.into()
        ));
    }
}

fn discover_settlements(world: &mut World) -> GameplayPerturbationSettlements {
    let player = world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .expect("gameplay perturbation harness expects exactly one player settlement");
    let ai_controlled = world
        .query_filtered::<Entity, With<AiControlledSettlement>>()
        .iter(world)
        .collect();

    GameplayPerturbationSettlements {
        player,
        ai_controlled,
    }
}

fn apply_navigation_perturbation(
    world: &mut World,
    blocker: PerturbationNavigationBlocker,
    blocked: bool,
    cells: &[GridPosition],
) {
    let mut navigation = world
        .query_filtered::<&mut NavigationGrid, With<WorldMap>>()
        .single_mut(world)
        .expect("gameplay perturbation harness requires exactly one navigation grid");
    let blocker = match blocker {
        PerturbationNavigationBlocker::Building => DynamicBlocker::Building,
        PerturbationNavigationBlocker::ConstructionSite => DynamicBlocker::ConstructionSite,
    };
    if blocked {
        navigation.apply_dynamic_cells(cells, blocker);
    } else {
        navigation.clear_dynamic_cells(cells, blocker);
    }
}

fn place_scripted_construction_site(
    world: &mut World,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
) -> Result<Entity, RuntimeBuildingPlacementError> {
    let mut system_state = SystemState::<
        crate::gameplay::construction::placement::RuntimeBuildingPlacementContext,
    >::new(world);
    let site = {
        let mut placement = system_state.get_mut(world);
        crate::gameplay::construction::placement::place_scripted_building_order(
            &mut placement,
            ScriptedBuildingPlacement {
                settlement,
                building,
                anchor,
            },
        )
    };
    system_state.apply(world);
    world
        .run_system_once(crate::gameplay::settlement::queue_placed_construction_sites)
        .expect("scripted perturbation placement should sync settlement queues");
    site
}

fn place_bootstrap_construction_site(
    world: &mut World,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
) -> Result<Entity, RuntimeBuildingPlacementError> {
    let mut system_state = SystemState::<
        crate::gameplay::construction::placement::RuntimeBuildingPlacementContext,
    >::new(world);
    let site = {
        let mut placement = system_state.get_mut(world);
        let plan = placement.plan_scripted_placement(ScriptedBuildingPlacement {
            settlement,
            building,
            anchor,
        })?;
        placement.place_construction_site(&plan)
    };
    system_state.apply(world);
    world
        .run_system_once(crate::gameplay::settlement::queue_placed_construction_sites)
        .expect("bootstrap perturbation placement should sync settlement queues");
    site
}

fn stable_inventory(contents: Vec<(ResourceId, u32)>) -> Inventory {
    let mut inventory = Inventory::default();
    for (resource, amount) in contents {
        inventory.add_stable(resource, amount);
    }
    inventory
}

fn apply_inventory_perturbation(
    world: &mut World,
    entity: Entity,
    resource: ResourceId,
    edit: InventoryPerturbation,
) {
    {
        let mut entity_mut = world.get_entity_mut(entity).unwrap_or_else(|_| {
            panic!("inventory perturbation targeted missing entity {entity:?}")
        });
        if !entity_mut.contains::<Inventory>() {
            entity_mut.insert(Inventory::default());
        }
    }

    let mut inventory = world
        .get_mut::<Inventory>(entity)
        .expect("inventory perturbation should ensure the target keeps an inventory");
    match edit {
        InventoryPerturbation::AddStable(amount) => inventory.add_stable(resource, amount),
        InventoryPerturbation::Remove(amount) => {
            inventory.remove(resource, amount);
        }
        InventoryPerturbation::SetStable(amount) => {
            let existing = inventory.amount(resource);
            if existing > 0 {
                inventory.remove(resource, existing);
            }
            if amount > 0 {
                inventory.add_stable(resource, amount);
            }
        }
    }
}

fn set_game_time(world: &mut World, game_time: GameTime) {
    *world.resource_mut::<GameTime>() = game_time;
    world
        .resource_mut::<WorldSeasonState>()
        .sync_from_game_time(&game_time);
}

fn collect_progression_snapshot(
    world: &World,
    settlement: Entity,
) -> Option<GameplayProgressionSnapshot> {
    let state = world.get::<ScenarioProgressionState>(settlement)?;
    Some(GameplayProgressionSnapshot {
        completed_once: state.completed_once().collect(),
        active_repeatable: state.active_repeatable().collect(),
    })
}

fn collect_resource_targets(world: &World, settlement: Entity) -> Vec<(ResourceId, u32)> {
    let Some(targets) = world.get::<SettlementResourceTargets>(settlement) else {
        return Vec::new();
    };
    let mut values = targets.iter().collect::<Vec<_>>();
    values.sort_unstable_by_key(|(resource, _)| *resource);
    values
}

fn collect_labor_priorities(world: &World, settlement: Entity) -> Vec<(WorkCategory, i32)> {
    let Some(priorities) = world.get::<SettlementLaborPriorities>(settlement) else {
        return Vec::new();
    };
    let mut values = priorities.iter().collect::<Vec<_>>();
    values.sort_unstable_by_key(|(category, _)| *category);
    values
}

fn collect_unlocks(world: &World, settlement: Entity) -> Vec<Unlock> {
    let Some(unlocks) = world.get::<SettlementUnlockState>(settlement) else {
        return Vec::new();
    };
    let mut values = unlocks.iter().collect::<Vec<_>>();
    values.sort_unstable_by(|left, right| left.as_str().cmp(right.as_str()));
    values
}

fn collect_settlement_storage_snapshots(
    world: &mut World,
    settlement: Entity,
) -> Vec<TestingStorageSnapshot> {
    let mut snapshots = world
        .query_filtered::<
            (&BelongsToSettlement, &Inventory, &StorageAccess, Option<&GridPosition>),
            Without<Citizen>,
        >()
        .iter(world)
        .filter(|(belongs_to, _inventory, _access, _position)| {
            belongs_to.settlement() == settlement
        })
        .map(
            |(_belongs_to, inventory, access, position)| TestingStorageSnapshot {
                access: *access,
                position: position.copied(),
                contents: inventory
                    .iter()
                    .map(|(resource, amount)| {
                        crate::gameplay::testing::resource_snapshots::TestingResourceAmountSnapshot {
                            resource,
                            amount,
                        }
                    })
                    .collect(),
            },
        )
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| {
        snapshot.position.map_or((i32::MIN, i32::MIN), |position| {
            (position.0.y, position.0.x)
        })
    });
    snapshots
}

fn collect_construction_sites(
    world: &mut World,
    settlement: Entity,
) -> Vec<GameplayConstructionSiteSnapshot> {
    let mut snapshots = world
        .query_filtered::<(
            Entity,
            &BelongsToSettlement,
            &ConstructionTarget,
            &ConstructionState,
            &GridPosition,
        ), With<ConstructionSite>>()
        .iter(world)
        .filter(|(_entity, belongs_to, _target, _state, _position)| {
            belongs_to.settlement() == settlement
        })
        .map(
            |(entity, _belongs_to, target, state, position)| GameplayConstructionSiteSnapshot {
                entity,
                target: target.0.clone(),
                state: *state,
                position: *position,
            },
        )
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| {
        (
            snapshot.position.0.y,
            snapshot.position.0.x,
            snapshot.target.clone(),
            snapshot.entity.to_bits(),
        )
    });
    snapshots
}

pub type ScenarioPerturbationHarness = GameplayPerturbationHarness;
pub type ScenarioPerturbationSnapshot = GameplayPerturbationSnapshot;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::jobs::{
        JobBlocker, JobBlockerWakeups, JobEndpoint, JobKind, JobLifecycle,
    };
    use crate::gameplay::read_model::diagnostics::SettlementAlertKind;
    use crate::gameplay::settlement::SettlementBuildQueue;
    use crate::gameplay::testing::autonomy::{
        clear_settlement_food_stock, configure_guided_autonomy_scenario,
    };
    use crate::gameplay::testing::inspectors::TestingJobSnapshot;
    use crate::prelude::{NavigationBlocker, TerrainCell, test_id};

    #[test]
    fn default_gameplay_harness_boots_a_player_world_and_captures_a_snapshot() {
        let mut harness = GameplayPerturbationHarness::default_gameplay();

        let snapshot = harness.assert_player_read_model_consistent();

        assert_eq!(snapshot.source, GameplayPerturbationSource::DefaultGameplay);
        assert_eq!(snapshot.player_settlement, harness.player_settlement());
        assert!(
            !snapshot.trace.is_empty(),
            "default gameplay perturbation harness should keep a trace"
        );
    }

    #[test]
    fn perturbation_harness_captures_alerts_storage_jobs_and_read_model_after_stockout() {
        let mut harness = GameplayPerturbationHarness::guided_opening()
            .with_setup(configure_guided_autonomy_scenario);

        harness
            .mutate_player_named("clear settlement food stock", clear_settlement_food_stock)
            .advance_seconds(1);

        let snapshot = harness.assert_player_read_model_consistent();

        assert_eq!(
            snapshot.alert_context.map(|context| context.fetchable_food),
            Some(0)
        );
        assert!(
            snapshot
                .alerts
                .iter()
                .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood),
            "guided opening should surface a food alert after a scripted stockout: {snapshot:?}"
        );
        assert!(
            snapshot.jobs.iter().any(|job| job.kind == JobKind::Harvest),
            "guided opening should keep harvest jobs visible after the stockout: {snapshot:?}"
        );
        assert!(
            snapshot
                .trace
                .iter()
                .any(|entry| entry.contains("clear settlement food stock")),
            "trace should record the scripted perturbation: {snapshot:?}"
        );
    }

    #[test]
    fn perturbation_harness_boots_procedural_presets_without_manual_variant_setup() {
        let mut harness = GameplayPerturbationHarness::procedural_preset(
            crate::gameplay::world::preset_ids::BOUNDED_V1,
            None,
        );

        let snapshot = harness.assert_player_read_model_consistent();
        let default_seed =
            crate::gameplay::world::bootstrap::presets::ProceduralStartPresetRegistry::shared()
                .preset(crate::gameplay::world::preset_ids::BOUNDED_V1)
                .expect("bounded_v1 preset should exist")
                .default_seed();

        assert_eq!(
            snapshot.source,
            GameplayPerturbationSource::StartVariant(Box::new(
                SelectedStartVariant::procedural_preset(
                    crate::gameplay::world::preset_ids::BOUNDED_V1,
                    default_seed
                )
            ))
        );
        assert_eq!(snapshot.player_settlement, harness.player_settlement());
        assert_eq!(harness.scenario_id(), None);
    }

    fn find_valid_player_anchor(
        harness: &mut GameplayPerturbationHarness,
        building: &BuildingContentId,
    ) -> GridPosition {
        let settlement = harness.player_settlement();
        let candidate_anchors = [
            GridPosition::new(14, 10),
            GridPosition::new(18, 10),
            GridPosition::new(22, 10),
            GridPosition::new(14, 14),
        ];

        for anchor in candidate_anchors {
            let mut system_state = SystemState::<
                crate::gameplay::construction::placement::RuntimeBuildingPlacementContext,
            >::new(harness.world_mut());
            let plan_result = {
                let mut placement = system_state.get_mut(harness.world_mut());
                placement.plan_scripted_placement(ScriptedBuildingPlacement {
                    settlement,
                    building: building.clone(),
                    anchor,
                })
            };
            system_state.apply(harness.world_mut());

            if plan_result.is_ok() {
                return anchor;
            }
        }

        panic!(
            "failed to find a valid anchor for `{}` in the default gameplay harness",
            building.as_str()
        );
    }

    #[test]
    fn bootstrap_queued_construction_sites_use_the_validated_placement_pipeline() {
        let mut harness = GameplayPerturbationHarness::default_gameplay();
        let building = BuildingContentId::from("campfire");
        let anchor = find_valid_player_anchor(&mut harness, &building);
        let settlement = harness.player_settlement();
        let queue_len_before = harness
            .world()
            .get::<SettlementBuildQueue>(settlement)
            .expect("player settlement should have a build queue")
            .iter()
            .count();
        let queued_sites_before: Vec<_> = harness
            .world()
            .get::<SettlementBuildQueue>(settlement)
            .expect("player settlement should have a build queue")
            .iter()
            .map(|entry| entry.site)
            .collect();

        harness
            .queue_player_construction_site_with_mode(
                building.clone(),
                anchor,
                ConstructionSitePlacementMode::BootstrapQueued,
            )
            .apply_pending();

        {
            let queue = harness
                .world()
                .get::<SettlementBuildQueue>(settlement)
                .expect("player settlement should have a build queue");
            assert_eq!(queue.iter().count(), queue_len_before + 1);
        }

        let queued_site = {
            let world = harness.world_mut();
            let mut query = world.query_filtered::<(
                Entity,
                &BelongsToSettlement,
                &ConstructionTarget,
                &GridPosition,
            ), With<ConstructionSite>>();
            query
                .iter(world)
                .find(|(entity, belongs_to, target, position)| {
                    belongs_to.settlement() == settlement
                        && target.0 == building
                        && **position == anchor
                        && !queued_sites_before.contains(entity)
                })
                .map(|(entity, ..)| entity)
                .expect(
                    "bootstrap placement should spawn a new construction site at the requested anchor",
                )
        };

        {
            let queue = harness
                .world()
                .get::<SettlementBuildQueue>(settlement)
                .expect("player settlement should have a build queue");
            assert!(
                queue
                    .iter()
                    .any(|entry| entry.building == building && entry.site == queued_site),
                "bootstrap placement should enqueue the spawned construction site"
            );
        }

        assert_eq!(
            harness.world().get::<ConstructionTarget>(queued_site),
            Some(&ConstructionTarget(building.clone()))
        );
        assert_eq!(
            harness.world().get::<GridPosition>(queued_site),
            Some(&anchor)
        );
        assert_eq!(
            harness.world().get::<ConstructionState>(queued_site),
            Some(&ConstructionState::Planned)
        );

        let navigation = harness
            .world_mut()
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(harness.world_mut())
            .unwrap();
        assert_eq!(
            navigation.get(anchor),
            Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
        );
    }

    fn test_snapshot_with_jobs(jobs: Vec<TestingJobSnapshot>) -> GameplayPerturbationSnapshot {
        GameplayPerturbationSnapshot {
            source: GameplayPerturbationSource::DefaultGameplay,
            player_settlement: Entity::from_bits(1),
            game_time: GameTime::default(),
            season: WorldSeasonState::default(),
            progression: None,
            jobs,
            workers: Vec::new(),
            storages: Vec::new(),
            construction_sites: Vec::new(),
            resource_targets: Vec::new(),
            labor_priorities: Vec::new(),
            unlocks: Vec::new(),
            storage: Vec::new(),
            alert_context: None,
            alerts: Vec::new(),
            read_model: UiFrameReadModel::default(),
            trace: Vec::new(),
        }
    }

    fn test_job_snapshot(
        entity: Entity,
        lifecycle: JobLifecycle,
        blocked_by: Option<JobBlocker>,
    ) -> TestingJobSnapshot {
        TestingJobSnapshot {
            entity,
            settlement: Some(Entity::from_bits(1)),
            kind: JobKind::Harvest,
            lifecycle,
            source: JobEndpoint::Entity(Entity::from_bits(10)),
            destination: JobEndpoint::AnyPublicStorage,
            recipe: None,
            resource_amount: None,
            work_amount: None,
            claimed_by: None,
            assigned_worker: None,
            blocked_by,
            blocker_wakeups: blocked_by.map(JobBlockerWakeups::for_blocker),
        }
    }

    #[test]
    fn perturbation_snapshot_helpers_report_blocked_actionable_and_reopened_jobs() {
        let blocked = test_job_snapshot(
            Entity::from_bits(21),
            JobLifecycle::Blocked,
            Some(JobBlocker::MissingTool {
                tool: test_id("stone"),
            }),
        );
        let still_blocked = test_job_snapshot(
            Entity::from_bits(22),
            JobLifecycle::Blocked,
            Some(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }),
        );
        let previously_open = test_job_snapshot(Entity::from_bits(23), JobLifecycle::Open, None);
        let previous = test_snapshot_with_jobs(vec![
            blocked.clone(),
            still_blocked.clone(),
            previously_open.clone(),
        ]);

        let reopened = test_job_snapshot(blocked.entity, JobLifecycle::Claimed, None);
        let currently_open = test_job_snapshot(previously_open.entity, JobLifecycle::Open, None);
        let current = test_snapshot_with_jobs(vec![
            reopened.clone(),
            still_blocked.clone(),
            currently_open.clone(),
        ]);

        assert_eq!(
            current
                .open_actionable_jobs()
                .into_iter()
                .map(|job| job.entity)
                .collect::<Vec<_>>(),
            vec![currently_open.entity]
        );
        assert_eq!(
            current
                .blocked_jobs()
                .into_iter()
                .map(|job| (job.entity, job.blocker()))
                .collect::<Vec<_>>(),
            vec![(still_blocked.entity, still_blocked.blocker())]
        );
        assert_eq!(
            current
                .reopened_jobs_since(&previous)
                .into_iter()
                .map(|job| job.entity)
                .collect::<Vec<_>>(),
            vec![reopened.entity]
        );
    }
}
