pub mod ai;
pub mod catalog;
pub mod cleanup;
pub mod construction;
pub mod crafting;
pub mod economy;
pub mod farming;
pub mod jobs;
mod labels;
pub mod management_actions;
pub mod presentation;
pub mod progression;
pub mod read_model;
pub mod settlement;
pub mod testing;
pub mod threats;
pub mod ui;
pub mod world;

pub mod content_id;

use crate::prelude::*;
use crate::schedule_diagnostics::configure_development_ambiguity_detection;

pub struct GameplayPlugin;

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct SimulationCadenceDiagnostics {
    pub update_passes: u64,
    /// Resets to `0` at the start of each `Update` pass.
    pub fixed_steps_this_update: u32,
    pub max_fixed_steps_per_update: u32,
    pub update_passes_with_multiple_fixed_steps: u64,
    pub total_fixed_steps: u64,
    pub jobs_planning_refresh_runs: u64,
    pub last_jobs_planning_dirty_settlements: u32,
    pub max_jobs_planning_dirty_settlements: u32,
    pub total_jobs_planning_dirty_settlements: u64,
}

impl SimulationCadenceDiagnostics {
    pub fn begin_update_pass(&mut self) {
        self.update_passes += 1;
        self.fixed_steps_this_update = 0;
    }

    pub fn record_fixed_step(&mut self) {
        self.fixed_steps_this_update += 1;
        self.total_fixed_steps += 1;
        self.max_fixed_steps_per_update = self
            .max_fixed_steps_per_update
            .max(self.fixed_steps_this_update);
        // Count each Update pass once when fixed-step pressure crosses from 1 to 2.
        if self.fixed_steps_this_update == 2 {
            self.update_passes_with_multiple_fixed_steps += 1;
        }
    }

    pub fn record_jobs_planning_refresh(&mut self, dirty_settlements: usize) {
        let dirty_settlements = dirty_settlements as u32;
        self.jobs_planning_refresh_runs += 1;
        self.last_jobs_planning_dirty_settlements = dirty_settlements;
        self.max_jobs_planning_dirty_settlements = self
            .max_jobs_planning_dirty_settlements
            .max(dirty_settlements);
        self.total_jobs_planning_dirty_settlements += u64::from(dirty_settlements);
    }
}

/// Update-loop stages. During the transition to fixed-owned simulation, only
/// the `*Bridge` stages should own simulation-facing work outside fixed time.
/// `SettlementProjection` is for frame-owned derivations that do not define
/// authoritative gameplay state.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameplayFrameSet {
    InputCapture,
    SettlementProjection,
    EconomyBridge,
    ConstructionBridge,
    JobsBridge,
    AiBridge,
    Presentation,
    SimulationIngress,
}

/// Fixed-main-loop ingress stages. These should only capture frame-owned input
/// and route it toward fixed-owned simulation.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameplayFixedLoopSet {
    SimulationIngress,
}

/// Fixed-owned authoritative simulation stages.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameplaySimulationSet {
    World,
    Economy,
    Construction,
    Settlement,
    Ai,
}

impl Plugin for GameplayPlugin {
    fn build(&self, app: &mut App) {
        configure_gameplay_schedule(app);
        app.init_resource::<SimulationCadenceDiagnostics>()
            .add_systems(
                Update,
                begin_simulation_update_pass.in_set(GameplayFrameSet::InputCapture),
            )
            .add_systems(
                FixedUpdate,
                record_simulation_fixed_step.in_set(GameplaySimulationSet::World),
            )
            .add_plugins((
                catalog::GameplayCatalogPlugin,
                world::WorldPlugin,
                economy::EconomyPlugin,
                settlement::SettlementPlugin,
                farming::FarmingPlugin,
                construction::ConstructionPlugin,
                jobs::JobsPlugin,
                crafting::CraftingPlugin,
                progression::ProgressionPlugin,
                ai::AiPlugin,
                read_model::ReadModelProjectionPlugin,
                ui::UiPlugin,
            ));
    }
}

fn begin_simulation_update_pass(mut diagnostics: ResMut<SimulationCadenceDiagnostics>) {
    diagnostics.begin_update_pass();
}

fn record_simulation_fixed_step(mut diagnostics: ResMut<SimulationCadenceDiagnostics>) {
    diagnostics.record_fixed_step();
}

pub fn configure_gameplay_schedule(app: &mut App) {
    configure_development_ambiguity_detection(app);
    app.configure_sets(
        Update,
        (
            GameplayFrameSet::InputCapture,
            GameplayFrameSet::SettlementProjection,
            GameplayFrameSet::EconomyBridge,
            GameplayFrameSet::ConstructionBridge,
            GameplayFrameSet::JobsBridge,
            GameplayFrameSet::AiBridge,
            GameplayFrameSet::Presentation,
            GameplayFrameSet::SimulationIngress,
        )
            .chain(),
    );
    app.configure_sets(
        RunFixedMainLoop,
        GameplayFixedLoopSet::SimulationIngress
            .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
    );
    app.configure_sets(
        FixedUpdate,
        (
            GameplaySimulationSet::World,
            GameplaySimulationSet::Economy,
            GameplaySimulationSet::Construction,
            GameplaySimulationSet::Settlement,
            GameplaySimulationSet::Ai,
        )
            .chain(),
    );
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::app::RunFixedMainLoop;
    use bevy::ecs::schedule::{LogLevel, ScheduleLabel};

    use super::*;
    use crate::gameplay::ai::AiPlugin;
    use crate::gameplay::construction::ConstructionPlugin;
    use crate::gameplay::construction::components::RemainingConstructionWork;
    use crate::gameplay::construction::prelude::ConstructionState;
    use crate::gameplay::economy::{EconomyPlugin, Inventory, StorageAccess, test_id};
    use crate::gameplay::jobs::{
        ClaimedByWorker, JobKind, JobLifecycle, JobResourceAmount, JobWorkAmount, JobsPlugin,
    };
    use crate::gameplay::settlement::{
        SettlementId, SettlementLaborPriorities, SettlementPlugin, WorkCategory,
    };
    use crate::gameplay::testing::fixtures::SettlementFixtureBuilder;
    use crate::gameplay::testing::harness::{GameplayScheduleHarness, ScheduledAppBuilder};
    use crate::gameplay::testing::runtime::{TestAppBuilder, gameplay_test_app, run_fixed_steps};
    use crate::gameplay::world::{GridPosition, NavigationGrid};

    #[derive(Resource, Default, Debug, PartialEq, Eq)]
    struct ExecutionTrace(Vec<&'static str>);

    #[test]
    fn gameplay_plugin_registers_all_subsystems() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(GameplayPlugin);

        assert!(app.is_plugin_added::<world::WorldPlugin>());
        assert!(app.is_plugin_added::<catalog::GameplayCatalogPlugin>());
        assert!(app.is_plugin_added::<settlement::SettlementPlugin>());
        assert!(app.is_plugin_added::<economy::EconomyPlugin>());
        assert!(app.is_plugin_added::<construction::ConstructionPlugin>());
        assert!(app.is_plugin_added::<farming::FarmingPlugin>());
        assert!(app.is_plugin_added::<jobs::JobsPlugin>());
        assert!(app.is_plugin_added::<crafting::CraftingPlugin>());
        assert!(app.is_plugin_added::<progression::ProgressionPlugin>());
        assert!(app.is_plugin_added::<ai::AiPlugin>());
        assert!(app.is_plugin_added::<read_model::ReadModelProjectionPlugin>());
        assert!(app.is_plugin_added::<ui::UiPlugin>());
        assert!(app.is_plugin_added::<world::wildlife::WildlifeReproductionPlugin>());
        assert!(app.is_plugin_added::<world::runtime::WorldExplorationRuntimePlugin>());
    }

    #[test]
    fn gameplay_frame_sets_make_boundary_order_explicit() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(GameplayPlugin)
            .init_resource::<ExecutionTrace>()
            .add_systems(
                Update,
                record_input_capture.in_set(GameplayFrameSet::InputCapture),
            )
            .add_systems(
                Update,
                record_settlement_projection.in_set(GameplayFrameSet::SettlementProjection),
            )
            .add_systems(
                Update,
                record_economy_bridge.in_set(GameplayFrameSet::EconomyBridge),
            )
            .add_systems(
                Update,
                record_construction_bridge.in_set(GameplayFrameSet::ConstructionBridge),
            )
            .add_systems(
                Update,
                record_jobs_bridge.in_set(GameplayFrameSet::JobsBridge),
            )
            .add_systems(Update, record_ai_bridge.in_set(GameplayFrameSet::AiBridge))
            .add_systems(
                Update,
                record_presentation.in_set(GameplayFrameSet::Presentation),
            )
            .add_systems(
                Update,
                record_simulation_ingress.in_set(GameplayFrameSet::SimulationIngress),
            );

        app.update();

        assert_eq!(
            app.world().resource::<ExecutionTrace>().0,
            vec![
                "input_capture",
                "settlement_projection",
                "economy_bridge",
                "construction_bridge",
                "jobs_bridge",
                "ai_bridge",
                "presentation",
                "simulation_ingress",
            ]
        );
    }

    #[test]
    fn gameplay_simulation_sets_run_in_dependency_order() {
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(GameplayPlugin)
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .build();
        app.init_resource::<ExecutionTrace>()
            .add_systems(
                FixedUpdate,
                record_simulation_world.in_set(GameplaySimulationSet::World),
            )
            .add_systems(
                FixedUpdate,
                record_simulation_economy.in_set(GameplaySimulationSet::Economy),
            )
            .add_systems(
                FixedUpdate,
                record_simulation_construction.in_set(GameplaySimulationSet::Construction),
            )
            .add_systems(
                FixedUpdate,
                record_simulation_settlement.in_set(GameplaySimulationSet::Settlement),
            )
            .add_systems(
                FixedUpdate,
                record_simulation_ai.in_set(GameplaySimulationSet::Ai),
            );

        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

        assert_eq!(
            app.world().resource::<ExecutionTrace>().0,
            vec![
                "simulation_world",
                "simulation_economy",
                "simulation_construction",
                "simulation_settlement",
                "simulation_ai"
            ]
        );
    }

    #[test]
    fn gameplay_fixed_loop_ingress_runs_before_fixed_simulation() {
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(GameplayPlugin)
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .build();
        app.init_resource::<ExecutionTrace>()
            .add_systems(
                RunFixedMainLoop,
                record_fixed_loop_ingress.in_set(GameplayFixedLoopSet::SimulationIngress),
            )
            .add_systems(
                FixedUpdate,
                record_simulation_world.in_set(GameplaySimulationSet::World),
            );

        crate::gameplay::testing::runtime::advance_fixed_time(
            app.world_mut(),
            Duration::from_millis(250),
        );
        app.world_mut().run_schedule(RunFixedMainLoop);
        app.world_mut().run_schedule(FixedUpdate);

        assert_eq!(
            app.world().resource::<ExecutionTrace>().0,
            vec!["fixed_loop_ingress", "simulation_world"]
        );
    }

    #[test]
    fn gameplay_schedule_enables_dev_ambiguity_detection() {
        let mut app = App::new();

        app.add_plugins(MinimalPlugins);
        configure_gameplay_schedule(&mut app);

        let update_settings = app.get_schedule(Update).unwrap().get_build_settings();
        assert_eq!(update_settings.ambiguity_detection, LogLevel::Warn);
        assert!(!update_settings.use_shortnames);

        let fixed_update_settings = app.get_schedule(FixedUpdate).unwrap().get_build_settings();
        assert_eq!(fixed_update_settings.ambiguity_detection, LogLevel::Warn);
        assert!(!fixed_update_settings.use_shortnames);
    }

    #[test]
    fn gameplay_schedules_have_no_unresolved_ambiguities() {
        let mut app = gameplay_test_app();

        require_unambiguous_schedule(&mut app, Update);
        require_unambiguous_schedule(&mut app, FixedUpdate);

        app.update();
        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
    }

    #[test]
    fn subsystem_plugins_can_be_composed_in_targeted_tests() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_gameplay_schedule(&mut app);
        app.add_plugins((
            world::WorldPlugin,
            settlement::SettlementPlugin,
            economy::EconomyPlugin,
            crafting::CraftingPlugin,
            progression::ProgressionPlugin,
        ));

        app.update();

        assert!(app.is_plugin_added::<world::WorldPlugin>());
        assert!(app.is_plugin_added::<catalog::GameplayCatalogPlugin>());
        assert!(app.is_plugin_added::<settlement::SettlementPlugin>());
        assert!(app.is_plugin_added::<economy::EconomyPlugin>());
        assert!(!app.is_plugin_added::<farming::FarmingPlugin>());
        assert!(!app.is_plugin_added::<jobs::JobsPlugin>());
        assert!(app.is_plugin_added::<crafting::CraftingPlugin>());
        assert!(app.is_plugin_added::<progression::ProgressionPlugin>());
        assert!(!app.is_plugin_added::<construction::ConstructionPlugin>());
        assert!(!app.is_plugin_added::<ai::AiPlugin>());
        assert!(!app.is_plugin_added::<ui::UiPlugin>());
    }

    #[test]
    fn construction_jobs_cross_the_update_fixed_boundary_in_a_deterministic_order() {
        let mut scenario = ConstructionBoundaryScenario::new();

        assert!(
            scenario
                .job_entities(JobKind::HaulToConstruction, JobLifecycle::Open)
                .is_empty()
        );

        scenario.harness.run_update();

        assert!(
            scenario
                .job_entities(JobKind::HaulToConstruction, JobLifecycle::Open)
                .is_empty()
        );
        assert!(
            scenario
                .job_entities(JobKind::HaulToConstruction, JobLifecycle::Claimed)
                .is_empty()
        );
        assert!(
            scenario
                .job_entities(JobKind::ConstructionWork, JobLifecycle::Open)
                .is_empty()
        );

        scenario.harness.run_fixed_step(Duration::from_secs(1));

        let mut haul_jobs = scenario.job_entities(JobKind::HaulToConstruction, JobLifecycle::Open);
        haul_jobs.extend(scenario.job_entities(JobKind::HaulToConstruction, JobLifecycle::Claimed));
        assert_eq!(haul_jobs.len(), 1);
        let haul_job = haul_jobs[0];
        assert_eq!(scenario.site_state(), Some(ConstructionState::Planned));
        assert_eq!(
            scenario.job_resource_amount(haul_job),
            Some(JobResourceAmount {
                resource: test_id("wood_logs"),
                amount: 10,
            })
        );
        assert!(
            scenario
                .job_entities(JobKind::ConstructionWork, JobLifecycle::Open)
                .is_empty()
        );

        scenario.harness.run_fixed_step(Duration::from_secs(1));

        assert_eq!(
            scenario.worker_intention(),
            Some(CurrentIntention::ExecuteSettlementJob(haul_job))
        );
        assert_eq!(
            scenario.claimed_by(haul_job),
            Some(ClaimedByWorker(scenario.citizen))
        );
        assert_eq!(
            scenario.job_lifecycle(haul_job),
            Some(JobLifecycle::Claimed)
        );

        scenario.run_until_job_completed(haul_job, 8);

        assert_eq!(
            scenario.job_lifecycle(haul_job),
            Some(JobLifecycle::Completed)
        );
        assert_eq!(scenario.stash_wood_logs(), 0);
        assert_eq!(scenario.site_wood_logs(), 10);
        for _ in 0..=1 {
            let open_jobs = scenario.job_entities(JobKind::ConstructionWork, JobLifecycle::Open);
            let claimed_jobs =
                scenario.job_entities(JobKind::ConstructionWork, JobLifecycle::Claimed);
            let total_jobs = open_jobs.len() + claimed_jobs.len();
            if scenario.site_state() == Some(ConstructionState::Supplied) && total_jobs >= 2 {
                break;
            }
            scenario.harness.run_fixed_step(Duration::from_secs(1));
        }

        assert_eq!(scenario.site_state(), Some(ConstructionState::Supplied));
        let open_jobs = scenario.job_entities(JobKind::ConstructionWork, JobLifecycle::Open);
        let claimed_jobs = scenario.job_entities(JobKind::ConstructionWork, JobLifecycle::Claimed);
        let all_jobs = open_jobs
            .iter()
            .chain(&claimed_jobs)
            .copied()
            .collect::<Vec<_>>();
        let diagnostics = scenario.describe_construction_work_jobs();
        assert_eq!(
            all_jobs.len(),
            2,
            "after the construction site becomes supplied in fixed refresh: construction work jobs drifted. all work jobs: {diagnostics}"
        );
        for job in all_jobs {
            let actual = scenario
                .harness
                .world()
                .entity(job)
                .get::<JobWorkAmount>()
                .copied();
            assert_eq!(
                actual,
                Some(JobWorkAmount(60)),
                "after the construction site becomes supplied in fixed refresh: construction work amount drifted. all work jobs: {diagnostics}"
            );
        }

        scenario.run_until_remaining_work(50, 30);

        assert_eq!(
            scenario.remaining_work(),
            Some(RemainingConstructionWork(50))
        );

        scenario.harness.run_update();

        let open_jobs = scenario.job_entities(JobKind::ConstructionWork, JobLifecycle::Open);
        let claimed_jobs = scenario.job_entities(JobKind::ConstructionWork, JobLifecycle::Claimed);
        let all_jobs = open_jobs
            .iter()
            .chain(&claimed_jobs)
            .copied()
            .collect::<Vec<_>>();
        let diagnostics = scenario.describe_construction_work_jobs();
        assert_eq!(
            all_jobs.len(),
            2,
            "after completed construction work re-enters the job sync update: non-terminal construction work jobs drifted. all work jobs: {diagnostics}"
        );
        for job in all_jobs {
            let actual = scenario
                .harness
                .world()
                .entity(job)
                .get::<JobWorkAmount>()
                .copied();
            assert_eq!(
                actual,
                Some(JobWorkAmount(50)),
                "after completed construction work crosses an update-only bridge: construction work amount drifted. all work jobs: {diagnostics}"
            );
        }
    }

    struct ConstructionBoundaryScenario {
        harness: GameplayScheduleHarness,
        citizen: Entity,
        stash: Entity,
        site: Entity,
    }

    impl ConstructionBoundaryScenario {
        fn new() -> Self {
            let mut wood_logs = Inventory::default();
            wood_logs.add_stable(test_id("wood_logs"), 10);

            let mut harness = ScheduledAppBuilder::new()
                .with_navigation(NavigationGrid::new(UVec2::new(8, 6), 1))
                .configure_app(|app| {
                    app.init_resource::<world::SpatialIndex>();
                })
                .with_plugins((
                    SettlementPlugin,
                    EconomyPlugin,
                    ConstructionPlugin,
                    JobsPlugin,
                    AiPlugin,
                ))
                .build_harness();

            let (settlement, citizen, stash, site) = {
                let mut fixture = SettlementFixtureBuilder::new(
                    harness.world_mut(),
                    SettlementId::new(41),
                    "Delta",
                );
                fixture.player_controlled();
                let settlement = fixture.settlement();
                let citizen = fixture.citizen("Aster", GridPosition::new(0, 1));
                let stash = fixture.stash(
                    GridPosition::new(1, 1),
                    wood_logs,
                    StorageAccess::Public,
                    Some(32),
                );
                let site = fixture.construction_site(
                    crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
                    GridPosition::new(3, 1),
                );
                (settlement, citizen, stash, site)
            };
            harness
                .world_mut()
                .get_mut::<SettlementLaborPriorities>(settlement)
                .unwrap()
                .set(WorkCategory::Construction, 5);

            Self {
                harness,
                citizen,
                stash,
                site,
            }
        }

        fn claimed_by(&self, job: Entity) -> Option<ClaimedByWorker> {
            self.harness
                .world()
                .entity(job)
                .get::<ClaimedByWorker>()
                .copied()
        }

        fn job_entities(&mut self, kind: JobKind, lifecycle: JobLifecycle) -> Vec<Entity> {
            job_entities(self.harness.world_mut(), kind, lifecycle)
        }

        fn job_lifecycle(&self, job: Entity) -> Option<JobLifecycle> {
            self.harness
                .world()
                .entity(job)
                .get::<JobLifecycle>()
                .copied()
        }

        fn job_resource_amount(&self, job: Entity) -> Option<JobResourceAmount> {
            self.harness
                .world()
                .entity(job)
                .get::<JobResourceAmount>()
                .copied()
        }

        fn remaining_work(&self) -> Option<RemainingConstructionWork> {
            self.harness
                .world()
                .entity(self.site)
                .get::<RemainingConstructionWork>()
                .copied()
        }

        fn run_until_job_completed(&mut self, job: Entity, max_steps: usize) {
            for _ in 0..max_steps {
                if self.job_lifecycle(job) == Some(JobLifecycle::Completed) {
                    return;
                }
                self.harness.run_fixed_step(Duration::from_secs(1));
            }
        }

        fn run_until_remaining_work(&mut self, remaining_work: u16, max_steps: usize) {
            for _ in 0..max_steps {
                if self.remaining_work() == Some(RemainingConstructionWork(remaining_work)) {
                    return;
                }
                self.harness.run_fixed_step(Duration::from_secs(1));
            }
        }

        fn site_state(&self) -> Option<ConstructionState> {
            self.harness
                .world()
                .entity(self.site)
                .get::<ConstructionState>()
                .copied()
        }

        fn site_wood_logs(&self) -> u32 {
            self.harness
                .world()
                .entity(self.site)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("wood_logs"))
        }

        fn stash_wood_logs(&self) -> u32 {
            self.harness
                .world()
                .get_entity(self.stash)
                .ok()
                .and_then(|e| e.get::<Inventory>())
                .map_or(0, |inv| inv.amount(test_id("wood_logs")))
        }

        fn worker_intention(&self) -> Option<CurrentIntention> {
            self.harness
                .world()
                .entity(self.citizen)
                .get::<CurrentIntention>()
                .copied()
        }

        fn describe_construction_work_jobs(&mut self) -> String {
            let mut query = self.harness.world_mut().query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                Option<&JobWorkAmount>,
                Option<&ClaimedByWorker>,
            )>();
            let mut jobs = query
                .iter(self.harness.world())
                .filter_map(|(entity, kind, lifecycle, work_amount, claimed_by)| {
                    (*kind == JobKind::ConstructionWork).then_some((
                        entity,
                        *lifecycle,
                        work_amount.copied(),
                        claimed_by.copied(),
                    ))
                })
                .collect::<Vec<_>>();
            jobs.sort_by_key(|(entity, ..)| entity.index());

            jobs.into_iter()
                .map(|(entity, lifecycle, work_amount, claimed_by)| {
                    format!(
                        "{entity:?}:{lifecycle:?}:work={:?}:claimed={:?}",
                        work_amount.map(|amount| amount.0),
                        claimed_by.map(ClaimedByWorker::worker)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    fn job_entities(world: &mut World, kind: JobKind, lifecycle: JobLifecycle) -> Vec<Entity> {
        let mut query = world.query::<(Entity, &JobKind, &JobLifecycle)>();
        query
            .iter(world)
            .filter_map(|(entity, job_kind, job_lifecycle)| {
                (*job_kind == kind && *job_lifecycle == lifecycle).then_some(entity)
            })
            .collect()
    }

    fn record_input_capture(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("input_capture");
    }

    fn record_settlement_projection(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("settlement_projection");
    }

    fn record_economy_bridge(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("economy_bridge");
    }

    fn record_construction_bridge(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("construction_bridge");
    }

    fn record_jobs_bridge(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("jobs_bridge");
    }

    fn record_ai_bridge(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("ai_bridge");
    }

    fn record_presentation(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("presentation");
    }

    fn record_simulation_ingress(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("simulation_ingress");
    }

    fn record_simulation_world(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("simulation_world");
    }

    fn record_simulation_economy(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("simulation_economy");
    }

    fn record_simulation_construction(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("simulation_construction");
    }

    fn record_simulation_settlement(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("simulation_settlement");
    }

    fn record_simulation_ai(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("simulation_ai");
    }

    fn record_fixed_loop_ingress(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("fixed_loop_ingress");
    }

    fn require_unambiguous_schedule(app: &mut App, label: impl ScheduleLabel) {
        app.edit_schedule(label, |schedule| {
            let mut settings = schedule.get_build_settings();
            settings.ambiguity_detection = LogLevel::Error;
            schedule.set_build_settings(settings);
        });
    }
}
