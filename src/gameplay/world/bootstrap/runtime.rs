mod clock;
mod map;
mod progression;
mod resource_nodes;
mod settlements;
mod wildlife;

use super::assets::ScenarioLoadError;
use super::generated::resolve_generated_world_manifest;
use super::loaded::LoadedScenarioManifest;
use super::registry::{ScenarioRegistry, SelectedStartVariant};
use crate::gameplay::economy;
use crate::gameplay::world::{GameTime, GameTimeConfig};
use crate::prelude::*;

pub use self::progression::{ScenarioProgressionSet, ScenarioProgressionState};

#[cfg(test)]
pub use self::progression::ScenarioProgressionPlugin;

pub(super) struct WorldBootstrapRuntimePlugin;

#[derive(Resource, Debug, Clone)]
struct ErroredResource<T, E> {
    value: Result<T, E>,
}

impl<T, E> ErroredResource<T, E> {
    fn ready(value: T) -> Self {
        Self { value: Ok(value) }
    }

    fn error(error: E) -> Self {
        Self { value: Err(error) }
    }

    fn get(&self) -> Result<&T, &E> {
        self.value.as_ref()
    }

    fn get_mut(&mut self) -> Result<&mut T, &mut E> {
        self.value.as_mut()
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
/// Startup bootstrap stages must stay chained in declaration order.
///
/// - `Prepare` resolves the selected start variant into one loaded manifest and inserts the
///   temporary runtime state.
/// - `Map` spawns the manifest-backed map root and records its entity for later stages.
/// - `ResourceNodes` attaches resource nodes under that map root.
/// - `Wildlife` attaches wildlife under the same map root after terrain is available.
/// - `Settlements` attaches settlements after the map and its children exist.
/// - `Cleanup` removes the temporary runtime state once every startup consumer has run.
pub(super) enum WorldBootstrapStartupSet {
    Prepare,
    Map,
    ResourceNodes,
    Wildlife,
    Settlements,
    Cleanup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WorldBootstrapRuntimeError {
    RuntimeStateUnavailable,
    UnknownScenarioManifest {
        scenario_id: Box<str>,
    },
    StartVariantManifestLoadFailed {
        start_variant: Box<str>,
        error: ScenarioLoadError,
    },
    MapEntityUnavailable,
}

impl fmt::Display for WorldBootstrapRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RuntimeStateUnavailable => {
                f.write_str("world bootstrap runtime state is unavailable")
            }
            Self::UnknownScenarioManifest { scenario_id } => {
                write!(f, "missing loaded scenario manifest for id `{scenario_id}`")
            }
            Self::StartVariantManifestLoadFailed {
                start_variant,
                error,
            } => write!(
                f,
                "failed to resolve bootstrap manifest for {start_variant}: {error}"
            ),
            Self::MapEntityUnavailable => f.write_str(
                "world bootstrap map entity is unavailable; the map step must run before child spawning",
            ),
        }
    }
}

type WorldBootstrapRuntimeResource =
    ErroredResource<WorldBootstrapRuntimeState, WorldBootstrapRuntimeError>;

#[derive(Clone)]
pub(super) struct WorldBootstrapRuntimeState {
    loaded_manifest: LoadedScenarioManifest,
    bootstrap_clock: clock::BootstrapClockContext,
    economy_tuning: economy::EconomyTuning,
    map_entity: Option<Entity>,
}

impl Plugin for WorldBootstrapRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Startup,
            (
                WorldBootstrapStartupSet::Prepare,
                WorldBootstrapStartupSet::Map,
                WorldBootstrapStartupSet::ResourceNodes,
                WorldBootstrapStartupSet::Wildlife,
                WorldBootstrapStartupSet::Settlements,
                WorldBootstrapStartupSet::Cleanup,
            )
                .chain(),
        )
        .add_plugins((
            map::WorldBootstrapMapPlugin,
            resource_nodes::WorldBootstrapResourceNodesPlugin,
            wildlife::WorldBootstrapWildlifePlugin,
            settlements::WorldBootstrapSettlementsPlugin,
            progression::ScenarioProgressionPlugin,
        ))
        .add_systems(
            Startup,
            (
                prepare_bootstrap_runtime.in_set(WorldBootstrapStartupSet::Prepare),
                cleanup_bootstrap_runtime_state.in_set(WorldBootstrapStartupSet::Cleanup),
            ),
        );
    }
}

impl WorldBootstrapRuntimeState {
    fn new(
        loaded_manifest: LoadedScenarioManifest,
        bootstrap_clock: clock::BootstrapClockContext,
        economy_tuning: economy::EconomyTuning,
    ) -> Self {
        Self {
            loaded_manifest,
            bootstrap_clock,
            economy_tuning,
            map_entity: None,
        }
    }

    pub(super) fn loaded_manifest(&self) -> &LoadedScenarioManifest {
        &self.loaded_manifest
    }

    fn bootstrap_clock(&self) -> clock::BootstrapClockContext {
        self.bootstrap_clock
    }

    pub(super) fn economy_tuning(&self) -> economy::EconomyTuning {
        self.economy_tuning
    }

    pub(super) fn set_map_entity(&mut self, map_entity: Entity) {
        self.map_entity = Some(map_entity);
    }

    fn map_entity(&self) -> Result<Entity, WorldBootstrapRuntimeError> {
        self.map_entity
            .ok_or(WorldBootstrapRuntimeError::MapEntityUnavailable)
    }
}

fn selected_loaded_manifest<'a>(
    scenario_registry: &'a ScenarioRegistry,
    scenario_id: &str,
) -> Result<&'a LoadedScenarioManifest, WorldBootstrapRuntimeError> {
    scenario_registry
        .loaded_manifest(scenario_id)
        .ok_or_else(|| WorldBootstrapRuntimeError::UnknownScenarioManifest {
            scenario_id: scenario_id.into(),
        })
}

fn describe_start_variant(selected_variant: &SelectedStartVariant) -> Box<str> {
    match selected_variant {
        SelectedStartVariant::AuthoredScenario(scenario_id) => {
            format!("authored scenario `{}`", scenario_id.as_str()).into_boxed_str()
        }
        SelectedStartVariant::ProceduralPreset {
            preset_id,
            world_request,
        } => format!(
            "procedural preset `{preset_id}` with start policy `{}` and seed {}",
            world_request.start_policy.policy_id, world_request.requested_seed
        )
        .into_boxed_str(),
    }
}

fn resolve_bootstrap_manifest(
    selected_variant: &SelectedStartVariant,
    scenario_registry: &ScenarioRegistry,
) -> Result<LoadedScenarioManifest, WorldBootstrapRuntimeError> {
    match selected_variant {
        SelectedStartVariant::AuthoredScenario(selected_scenario) => {
            selected_loaded_manifest(scenario_registry, selected_scenario.as_str()).cloned()
        }
        SelectedStartVariant::ProceduralPreset { world_request, .. } => {
            resolve_generated_world_manifest(world_request).map_err(|error| {
                WorldBootstrapRuntimeError::StartVariantManifestLoadFailed {
                    start_variant: describe_start_variant(selected_variant),
                    error,
                }
            })
        }
    }
}

fn log_bootstrap_runtime_error(context: &'static str, error: &WorldBootstrapRuntimeError) {
    error!(
        target: "world_bootstrap",
        bootstrap_step = context,
        error = %error,
        "world bootstrap precondition failed"
    );
}

fn world_bootstrap_state<'a>(
    bootstrap_state: Option<&'a WorldBootstrapRuntimeResource>,
    context: &'static str,
) -> Option<&'a WorldBootstrapRuntimeState> {
    let Some(bootstrap_state) = bootstrap_state else {
        let error = WorldBootstrapRuntimeError::RuntimeStateUnavailable;
        log_bootstrap_runtime_error(context, &error);
        return None;
    };
    match bootstrap_state.get() {
        Ok(state) => Some(state),
        Err(error) => {
            log_bootstrap_runtime_error(context, error);
            None
        }
    }
}

fn world_bootstrap_state_mut<'a>(
    bootstrap_state: Option<&'a mut WorldBootstrapRuntimeResource>,
    context: &'static str,
) -> Option<&'a mut WorldBootstrapRuntimeState> {
    let Some(bootstrap_state) = bootstrap_state else {
        let error = WorldBootstrapRuntimeError::RuntimeStateUnavailable;
        log_bootstrap_runtime_error(context, &error);
        return None;
    };
    match bootstrap_state.get_mut() {
        Ok(state) => Some(state),
        Err(error) => {
            log_bootstrap_runtime_error(context, error);
            None
        }
    }
}

fn world_bootstrap_map_entity(
    bootstrap_state: &WorldBootstrapRuntimeState,
    context: &'static str,
) -> Option<Entity> {
    match bootstrap_state.map_entity() {
        Ok(map_entity) => Some(map_entity),
        Err(error) => {
            log_bootstrap_runtime_error(context, &error);
            None
        }
    }
}

pub fn prepare_bootstrap_runtime(
    mut commands: Commands,
    selected_variant: Res<SelectedStartVariant>,
    scenario_registry: Res<ScenarioRegistry>,
    economy_tuning: Option<Res<economy::EconomyTuning>>,
    game_time_config: Res<GameTimeConfig>,
    game_time: Option<Res<GameTime>>,
) {
    let loaded_manifest =
        match resolve_bootstrap_manifest(selected_variant.as_ref(), &scenario_registry) {
            Ok(loaded_manifest) => loaded_manifest,
            Err(error) => {
                log_bootstrap_runtime_error("prepare bootstrap runtime", &error);
                commands.insert_resource(WorldBootstrapRuntimeResource::error(error));
                return;
            }
        };
    let economy_tuning = economy_tuning
        .as_deref()
        .copied()
        .unwrap_or_else(|| *economy::EconomyTuning::fallback());
    let bootstrap_clock = clock::BootstrapClockContext::new(
        loaded_manifest.starting_season,
        *game_time_config,
        game_time.as_deref().copied(),
    );
    bootstrap_clock.insert_resources(&mut commands);
    commands.insert_resource(WorldBootstrapRuntimeResource::ready(
        WorldBootstrapRuntimeState::new(loaded_manifest, bootstrap_clock, economy_tuning),
    ));
}

fn cleanup_bootstrap_runtime_state(mut commands: Commands) {
    commands.remove_resource::<WorldBootstrapRuntimeResource>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::settlement::{Settlement, StarterStash};
    use crate::gameplay::testing::runtime::bootstrapped_gameplay_app;
    use crate::gameplay::testing::scenarios::manifest::{
        ScenarioSettlementControlKind as RuntimeSettlementControlKind,
        bootstrapped_settlement_snapshots, materialize_authored_scenario_manifest_for_world_state,
        scenario_manifest_snapshot,
    };
    use crate::gameplay::world::{
        GridRect, ResourceNode, SettlementSpawnSlot, SpawnRegion, Wildlife, WorldMap,
    };

    #[test]
    fn bootstrap_runtime_plugins_clear_temporary_state_after_startup() {
        let app = bootstrapped_gameplay_app();

        assert!(
            app.world()
                .get_resource::<WorldBootstrapRuntimeResource>()
                .is_none(),
            "bootstrap runtime state should not persist after startup finishes"
        );
    }

    #[test]
    fn bootstrap_runtime_state_reports_missing_map_entity() {
        let loaded_manifest = ScenarioRegistry::shared()
            .loaded_manifest(super::super::registry::scenario_ids::GUIDED_OPENING)
            .expect("guided opening manifest should load")
            .clone();
        let state = WorldBootstrapRuntimeState::new(
            loaded_manifest,
            clock::BootstrapClockContext::new(
                crate::gameplay::world::Season::Autumn,
                GameTimeConfig::default(),
                None,
            ),
            *economy::EconomyTuning::fallback(),
        );

        assert_eq!(
            state.map_entity(),
            Err(WorldBootstrapRuntimeError::MapEntityUnavailable)
        );
    }

    #[test]
    fn selected_loaded_manifest_reports_missing_scenario_id() {
        let registry = ScenarioRegistry::shared();

        assert!(
            matches!(
                selected_loaded_manifest(registry, "missing_scenario"),
                Err(WorldBootstrapRuntimeError::UnknownScenarioManifest { scenario_id })
                    if scenario_id.as_ref() == "missing_scenario"
            ),
            "missing selected scenario ids should surface a typed bootstrap error"
        );
    }

    #[test]
    fn bootstrap_runtime_resolves_procedural_start_variants() {
        let mut app = App::new();
        app.insert_resource(SelectedStartVariant::procedural_preset(
            super::super::preset_ids::BOUNDED_V1,
            42,
        ))
        .insert_resource(ScenarioRegistry::default())
        .insert_resource(GameTimeConfig::default())
        .add_systems(Startup, prepare_bootstrap_runtime);

        app.update();

        let expected = super::super::resolve_generated_preset_manifest_with_seed(
            super::super::preset_ids::BOUNDED_V1,
            42,
        )
        .expect("procedural preset manifest should resolve");

        assert!(matches!(
            app.world()
                .resource::<WorldBootstrapRuntimeResource>()
                .get(),
            Ok(state)
                if state.loaded_manifest().map_name == expected.map_name
                    && state.loaded_manifest().dimensions == expected.dimensions
                    && state.loaded_manifest().resource_nodes.len() == expected.resource_nodes.len()
                    && state.loaded_manifest().wildlife_spawns.len()
                        == expected.wildlife_spawns.len()
                    && state.loaded_manifest().settlements.len() == expected.settlements.len()
        ));
    }

    #[test]
    fn procedural_start_variants_bootstrap_map_children_through_shared_runtime() {
        let mut app = crate::gameplay::testing::runtime::TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(crate::gameplay::GameplayPlugin)
            .with_default_test_fixed_timestep()
            .with_start_variant(SelectedStartVariant::procedural_preset(
                super::super::preset_ids::BOUNDED_V1,
                42,
            ))
            .bootstrapped()
            .build();
        let world = app.world_mut();
        let map = world
            .query_filtered::<Entity, With<WorldMap>>()
            .single(world)
            .unwrap();

        let resource_node_parents = world
            .query_filtered::<&ChildOf, With<ResourceNode>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect::<Vec<_>>();
        let wildlife_parents = world
            .query_filtered::<&ChildOf, With<Wildlife>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect::<Vec<_>>();
        let settlement_parents = world
            .query_filtered::<&ChildOf, With<Settlement>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect::<Vec<_>>();

        assert!(
            !resource_node_parents.is_empty(),
            "procedural starts should still spawn resource nodes under the shared map root"
        );
        assert!(
            !wildlife_parents.is_empty(),
            "procedural starts should still spawn wildlife under the shared map root"
        );
        assert!(
            !settlement_parents.is_empty(),
            "procedural starts should still spawn settlements under the shared map root"
        );
        assert!(resource_node_parents.iter().all(|parent| *parent == map));
        assert!(wildlife_parents.iter().all(|parent| *parent == map));
        assert!(settlement_parents.iter().all(|parent| *parent == map));
    }

    #[test]
    fn procedural_expansion_starts_materialize_loaded_multi_settlement_state_without_forking_runtime()
     {
        let seed = 42;
        let loaded_manifest = super::super::resolve_generated_preset_manifest_with_seed(
            super::super::preset_ids::BOUNDED_V1,
            seed,
        )
        .expect("procedural preset manifest should resolve");
        let mut app = crate::gameplay::testing::runtime::TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(crate::gameplay::GameplayPlugin)
            .with_default_test_fixed_timestep()
            .with_start_variant(SelectedStartVariant::procedural_preset(
                super::super::preset_ids::BOUNDED_V1,
                seed,
            ))
            .bootstrapped()
            .build();
        let world = app.world_mut();

        assert_eq!(
            scenario_manifest_snapshot(world),
            materialize_authored_scenario_manifest_for_world_state(
                world,
                loaded_manifest.authored_contract().manifest,
            ),
            "shared runtime bootstrap should faithfully materialize the loaded procedural manifest"
        );

        let settlement_snapshots = bootstrapped_settlement_snapshots(world);
        assert_eq!(
            settlement_snapshots.len(),
            loaded_manifest.settlements.len()
        );
        assert_eq!(
            settlement_snapshots
                .iter()
                .filter(|settlement| {
                    settlement.control == RuntimeSettlementControlKind::PlayerControlled
                })
                .count(),
            1,
            "procedural expansion starts should preserve one player-controlled settlement"
        );
        let ai_settlement_count = settlement_snapshots
            .iter()
            .filter(|settlement| settlement.control == RuntimeSettlementControlKind::AiControlled)
            .count();
        assert_eq!(
            ai_settlement_count,
            loaded_manifest
                .settlements
                .iter()
                .filter(|settlement| {
                    settlement.control
                        == super::super::spec::ScenarioSettlementControlKind::AiControlled
                })
                .count()
        );
        assert!(
            ai_settlement_count > 0,
            "bounded expansion starts should now bootstrap at least one AI settlement"
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<StarterStash>>()
                .iter(world)
                .count(),
            1,
            "multi-settlement procedural worlds should still expose exactly one starter stash"
        );

        let spawn_regions_by_slot = world
            .query_filtered::<(&GridRect, &SettlementSpawnSlot), With<SpawnRegion>>()
            .iter(world)
            .map(|(area, slot)| (slot.0, *area))
            .collect::<BTreeMap<_, _>>();
        for settlement in loaded_manifest.settlements.iter() {
            let spawn_region = spawn_regions_by_slot
                .get(&settlement.spawn_slot.0)
                .unwrap_or_else(|| {
                    panic!(
                        "missing runtime spawn region for settlement {} slot {}",
                        settlement.id.raw(),
                        settlement.spawn_slot.0
                    )
                });
            assert!(
                spawn_region.contains_rect(settlement.occupied_area()),
                "spawn region {:?} should contain settlement {} occupied area {:?}",
                spawn_region,
                settlement.id.raw(),
                settlement.occupied_area()
            );
        }
    }

    #[test]
    fn bootstrap_runtime_resolves_authored_start_variants_without_legacy_scenario_resources() {
        let mut app = App::new();
        app.insert_resource(SelectedStartVariant::authored_scenario(
            super::super::registry::scenario_ids::SANDBOX,
        ))
        .insert_resource(ScenarioRegistry::default())
        .insert_resource(GameTimeConfig::default())
        .add_systems(Startup, prepare_bootstrap_runtime);

        app.update();

        assert!(matches!(
            app.world()
                .resource::<WorldBootstrapRuntimeResource>()
                .get(),
            Ok(state)
                if state.loaded_manifest().dimensions
                    == ScenarioRegistry::shared()
                        .loaded_manifest(super::super::registry::scenario_ids::SANDBOX)
                        .expect("sandbox manifest should load")
                        .dimensions
        ));
    }

    #[test]
    fn bootstrap_startup_order_spawns_map_before_dependent_children() {
        let mut app = bootstrapped_gameplay_app();
        let world = app.world_mut();
        let map = world
            .query_filtered::<Entity, With<WorldMap>>()
            .single(world)
            .unwrap();

        let resource_node_parents = world
            .query_filtered::<&ChildOf, With<ResourceNode>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect::<Vec<_>>();
        let wildlife_parents = world
            .query_filtered::<&ChildOf, With<Wildlife>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect::<Vec<_>>();
        let settlement_parents = world
            .query_filtered::<&ChildOf, With<Settlement>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect::<Vec<_>>();

        assert!(
            !resource_node_parents.is_empty(),
            "bootstrap startup should spawn resource nodes under the map"
        );
        assert!(
            !wildlife_parents.is_empty(),
            "bootstrap startup should spawn wildlife under the map"
        );
        assert!(
            !settlement_parents.is_empty(),
            "bootstrap startup should spawn settlements under the map"
        );
        assert!(resource_node_parents.iter().all(|parent| *parent == map));
        assert!(wildlife_parents.iter().all(|parent| *parent == map));
        assert!(settlement_parents.iter().all(|parent| *parent == map));
    }
}
