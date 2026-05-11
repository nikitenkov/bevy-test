use super::assets::ScenarioLoadError;
use super::presets::ProceduralStartPresetRegistry;
use super::registry::{ScenarioRegistry, scenario_ids};
use crate::prelude::*;

/// IDs for procedural preset start variants.
pub mod preset_ids {
    /// Authored bounded v1 starter preset.
    pub const BOUNDED_V1: &str = "bounded_v1";
    /// Food-friendlier bounded starter preset.
    pub const FORAGER_SHORE_V1: &str = "forager_shore_v1";
    /// Leaner long-haul bounded starter preset.
    pub const RIDGE_PUSH_V1: &str = "ridge_push_v1";
}

/// Discriminates the kind of a start variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartVariantKind {
    /// A handcrafted authored scenario loaded from asset files.
    AuthoredScenario,
    /// A procedural preset loaded from authored generation policy.
    ProceduralPreset,
}

/// Player-facing metadata for a single start variant entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartVariantEntry {
    id: Box<str>,
    label: Box<str>,
    description: Box<str>,
    kind: StartVariantKind,
}

impl StartVariantEntry {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn kind(&self) -> StartVariantKind {
        self.kind
    }

    pub fn is_authored_scenario(&self) -> bool {
        self.kind == StartVariantKind::AuthoredScenario
    }

    pub fn is_procedural_preset(&self) -> bool {
        self.kind == StartVariantKind::ProceduralPreset
    }
}

/// The single registry for all start-variant metadata.
///
/// Authored scenario asset loading stays in [`ScenarioRegistry`]; this registry
/// aggregates player-facing metadata for selection, enumeration, and defaults
/// for all start variant kinds (authored scenarios and procedural presets).
///
/// Procedural presets are registered as siblings to authored scenarios and do
/// not impersonate authored scenarios.
#[derive(Resource, Clone)]
pub struct StartVariantRegistry {
    entries: BTreeMap<Box<str>, StartVariantEntry>,
    /// Authored scenario IDs in lexicographic ID order, then procedural preset IDs in
    /// registration order.
    ordered_ids: Box<[Box<str>]>,
}

impl StartVariantRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to build start variant registry: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static ScenarioLoadError> {
        static REGISTRY: OnceLock<Result<StartVariantRegistry, ScenarioLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load).as_ref()
    }

    /// Loads the registry by delegating to the cached [`ScenarioRegistry::try_shared`].
    ///
    /// Callers that already hold a [`ScenarioRegistry`] should prefer
    /// [`Self::from_scenario_registry`] to avoid redundant asset IO.
    pub fn load() -> Result<Self, ScenarioLoadError> {
        // Reuse the cached `ScenarioRegistry` to avoid a duplicate asset IO pass
        // when `parse_start_variant` (via `try_shared`) and
        // `resolve_bootstrap_start_variant_resources` both run during the same
        // startup sequence.
        let scenario_registry = ScenarioRegistry::try_shared().map_err(|e| e.clone())?;
        let preset_registry = ProceduralStartPresetRegistry::try_shared().map_err(|e| e.clone())?;
        Ok(Self::from_registries(scenario_registry, preset_registry))
    }

    /// Build from an already-loaded [`ScenarioRegistry`] to avoid a second IO pass.
    pub fn from_scenario_registry(
        scenario_registry: &ScenarioRegistry,
    ) -> Result<Self, ScenarioLoadError> {
        let preset_registry = ProceduralStartPresetRegistry::try_shared().map_err(|e| e.clone())?;
        Ok(Self::from_registries(scenario_registry, preset_registry))
    }

    pub fn from_registries(
        scenario_registry: &ScenarioRegistry,
        preset_registry: &ProceduralStartPresetRegistry,
    ) -> Self {
        let mut entries: BTreeMap<Box<str>, StartVariantEntry> = BTreeMap::new();
        let mut ordered_ids: Vec<Box<str>> = Vec::new();

        for id in scenario_registry.ordered_ids() {
            let meta = scenario_registry
                .metadata(id)
                .expect("ordered scenario id must have metadata");
            let id_box: Box<str> = id.into();
            entries.insert(
                id_box.clone(),
                StartVariantEntry {
                    id: id_box.clone(),
                    label: meta.label().into(),
                    description: meta.description().into(),
                    kind: StartVariantKind::AuthoredScenario,
                },
            );
            ordered_ids.push(id_box);
        }

        for id in preset_registry.ordered_ids() {
            let preset = preset_registry
                .preset(id)
                .expect("ordered preset id must have metadata");
            let id_box: Box<str> = id.into();
            entries.insert(
                id_box.clone(),
                StartVariantEntry {
                    id: id_box.clone(),
                    label: preset.label().into(),
                    description: preset.description().into(),
                    kind: StartVariantKind::ProceduralPreset,
                },
            );
            ordered_ids.push(id_box);
        }

        Self {
            entries,
            ordered_ids: ordered_ids.into_boxed_slice(),
        }
    }

    /// Returns `true` if `variant_id` is a known start variant.
    pub fn contains(&self, variant_id: &str) -> bool {
        self.entries.contains_key(variant_id)
    }

    /// Returns the metadata entry for `variant_id`, or `None` if unknown.
    pub fn entry(&self, variant_id: &str) -> Option<&StartVariantEntry> {
        self.entries.get(variant_id)
    }

    /// Returns all variant IDs in player-facing order (authored scenarios first).
    pub fn ordered_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.ordered_ids.iter().map(|id| id.as_ref())
    }

    /// Returns the default variant ID — the first authored scenario ID, or `guided_opening`
    /// as a hard fallback if no authored scenarios are registered.
    ///
    /// This is always an authored scenario ID so that the caller does not need to inspect
    /// the kind of the returned value before constructing a [`super::registry::SelectedStartVariant`].
    pub fn default_id(&self) -> &str {
        self.ordered_ids
            .iter()
            .find(|id| {
                self.entries
                    .get(id.as_ref())
                    .is_some_and(|e| e.kind == StartVariantKind::AuthoredScenario)
            })
            .map(|id| id.as_ref())
            .unwrap_or(scenario_ids::GUIDED_OPENING)
    }
}

impl Default for StartVariantRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_lists_authored_scenarios_then_procedural_presets_in_order() {
        let registry = StartVariantRegistry::load().expect("registry should load");

        let ids: Vec<&str> = registry.ordered_ids().collect();
        assert_eq!(
            ids,
            vec![
                scenario_ids::GUIDED_OPENING,
                scenario_ids::SANDBOX,
                preset_ids::BOUNDED_V1,
                preset_ids::FORAGER_SHORE_V1,
                preset_ids::RIDGE_PUSH_V1,
            ]
        );
    }

    #[test]
    fn default_id_returns_first_authored_scenario() {
        let registry = StartVariantRegistry::load().expect("registry should load");
        assert_eq!(registry.default_id(), scenario_ids::GUIDED_OPENING);
    }

    #[test]
    fn authored_entries_report_authored_scenario_kind() {
        let registry = StartVariantRegistry::load().expect("registry should load");

        let guided = registry
            .entry(scenario_ids::GUIDED_OPENING)
            .expect("guided entry");
        assert_eq!(guided.kind(), StartVariantKind::AuthoredScenario);
        assert!(guided.is_authored_scenario());
        assert!(!guided.is_procedural_preset());
        assert_eq!(guided.label(), "Guided opening");

        let sandbox = registry
            .entry(scenario_ids::SANDBOX)
            .expect("sandbox entry");
        assert_eq!(sandbox.kind(), StartVariantKind::AuthoredScenario);
        assert!(sandbox.is_authored_scenario());
    }

    #[test]
    fn bounded_v1_entry_reports_procedural_preset_kind() {
        let registry = StartVariantRegistry::load().expect("registry should load");

        let bounded = registry
            .entry(preset_ids::BOUNDED_V1)
            .expect("bounded_v1 entry");
        assert_eq!(bounded.kind(), StartVariantKind::ProceduralPreset);
        assert!(bounded.is_procedural_preset());
        assert!(!bounded.is_authored_scenario());
        assert_eq!(bounded.label(), "Bounded start (v1)");
        assert!(bounded.description().contains("deterministic"));

        let forager = registry
            .entry(preset_ids::FORAGER_SHORE_V1)
            .expect("forager_shore_v1 entry");
        assert_eq!(forager.kind(), StartVariantKind::ProceduralPreset);
        assert_eq!(forager.label(), "Bounded start - Forager shore");

        let ridge = registry
            .entry(preset_ids::RIDGE_PUSH_V1)
            .expect("ridge_push_v1 entry");
        assert_eq!(ridge.kind(), StartVariantKind::ProceduralPreset);
        assert_eq!(ridge.label(), "Bounded start - Ridge push");
    }

    #[test]
    fn registry_does_not_contain_unknown_ids() {
        let registry = StartVariantRegistry::load().expect("registry should load");
        assert!(!registry.contains("nonexistent_variant"));
        assert!(!registry.contains("starter"));
    }

    #[test]
    fn from_scenario_registry_builds_same_result_as_load() {
        let scenario_registry =
            ScenarioRegistry::load_from_assets().expect("scenario registry should load");
        let derived =
            StartVariantRegistry::from_scenario_registry(&scenario_registry).expect("derived load");
        let loaded = StartVariantRegistry::load().expect("load should succeed");

        assert_eq!(
            derived.ordered_ids().collect::<Vec<_>>(),
            loaded.ordered_ids().collect::<Vec<_>>()
        );
        for id in derived.ordered_ids() {
            assert_eq!(
                derived.entry(id).unwrap().kind(),
                loaded.entry(id).unwrap().kind()
            );
        }
    }
}
