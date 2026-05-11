use super::*;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::ui::inspection::InspectionHudView;
use crate::gameplay::ui::types::MANAGEMENT_TEXT_FIELD_SUMMARY;

const HUD_SUMMARY_TEXT_BINDING_IDS: [&str; 5] = [
    UI_TEXT_SUMMARY,
    UI_TEXT_SUMMARY_META,
    UI_TEXT_WARNING,
    UI_TEXT_SEASON_CURRENT,
    UI_TEXT_SIMULATION_SPEED,
];

const MANAGEMENT_TEXT_BINDING_IDS: [&str; 5] = [
    MANAGEMENT_TEXT_BUILD_STATUS,
    MANAGEMENT_TEXT_FIELD_SUMMARY,
    MANAGEMENT_TEXT_TECH_TITLE,
    MANAGEMENT_TEXT_UNLOCK_STATUS,
    MANAGEMENT_TEXT_PRIORITY_SUMMARY,
];

pub trait UiTextBindingProvider: Send + Sync {
    /// Returned ids define the provider's ownership contract. `collect_values` must yield exactly
    /// this same set so authored validation and runtime resolution stay aligned.
    fn binding_ids(&self) -> &'static [&'static str];

    fn collect_values(
        &self,
        frame: &UiFrameReadModel,
        inspection: &InspectionHudView,
    ) -> HashMap<UiTextBindingId, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiTextBindingRegistrationError {
    DuplicateBindingId { binding_id: Box<str> },
}

impl fmt::Display for UiTextBindingRegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateBindingId { binding_id } => {
                write!(
                    f,
                    "UI text binding `{binding_id}` was registered more than once"
                )
            }
        }
    }
}

impl std::error::Error for UiTextBindingRegistrationError {}

#[derive(Resource, Clone, Default)]
pub struct UiTextBindingRegistry {
    providers: Vec<Arc<dyn UiTextBindingProvider>>,
    binding_ids: HashSet<UiTextBindingId>,
}

impl UiTextBindingRegistry {
    pub fn register_provider(
        &mut self,
        provider: Arc<dyn UiTextBindingProvider>,
    ) -> Result<(), UiTextBindingRegistrationError> {
        let mut new_binding_ids = HashSet::new();
        for binding_id in provider.binding_ids() {
            let binding_id = UiTextBindingId::from(*binding_id);
            if self.binding_ids.contains(&binding_id) || !new_binding_ids.insert(binding_id.clone())
            {
                return Err(UiTextBindingRegistrationError::DuplicateBindingId {
                    binding_id: binding_id.as_str().into(),
                });
            }
        }

        self.binding_ids.extend(new_binding_ids);
        self.providers.push(provider);
        Ok(())
    }

    pub fn contains(&self, id: &UiTextBindingId) -> bool {
        self.binding_ids.contains(id)
    }

    pub fn resolve<'a>(
        &self,
        values: &'a UiResolvedTextBindings,
        id: &UiTextBindingId,
    ) -> Option<&'a str> {
        if !self.contains(id) {
            return None;
        }

        values.resolve(id)
    }
}

pub fn install_ui_text_binding_registry(world: &mut World) {
    if !world.contains_resource::<UiTextBindingRegistry>() {
        world.insert_resource(UiTextBindingRegistry::default());
    }
}

pub fn register_hud_text_binding_providers(world: &mut World) {
    install_ui_text_binding_registry(world);
    let mut registry = world.resource_mut::<UiTextBindingRegistry>();
    registry
        .register_provider(Arc::new(HudSummaryTextBindingProvider))
        .expect("HUD summary text binding ids should stay unique");
    registry
        .register_provider(Arc::new(ManagementTextBindingProvider))
        .expect("management text binding ids should stay unique");
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiResolvedTextBindings {
    values: HashMap<UiTextBindingId, String>,
}

impl UiResolvedTextBindings {
    pub fn from_sources(
        registry: &UiTextBindingRegistry,
        frame: &UiFrameReadModel,
        inspection: &InspectionHudView,
    ) -> Self {
        let mut values = HashMap::with_capacity(registry.binding_ids.len());
        for provider in &registry.providers {
            let provider_values = provider.collect_values(frame, inspection);
            debug_assert_provider_contract(provider.as_ref(), &provider_values);
            values.extend(provider_values);
        }
        Self { values }
    }

    pub fn resolve(&self, id: &UiTextBindingId) -> Option<&str> {
        self.values.get(id).map(String::as_str)
    }
}

struct HudSummaryTextBindingProvider;

impl UiTextBindingProvider for HudSummaryTextBindingProvider {
    fn binding_ids(&self) -> &'static [&'static str] {
        &HUD_SUMMARY_TEXT_BINDING_IDS
    }

    fn collect_values(
        &self,
        frame: &UiFrameReadModel,
        _inspection: &InspectionHudView,
    ) -> HashMap<UiTextBindingId, String> {
        let text = &frame.hud.text;
        HashMap::from([
            (UiTextBindingId::from(UI_TEXT_SUMMARY), text.summary.clone()),
            (
                UiTextBindingId::from(UI_TEXT_SUMMARY_META),
                text.summary_meta.clone(),
            ),
            (UiTextBindingId::from(UI_TEXT_WARNING), text.warning.clone()),
            (
                UiTextBindingId::from(UI_TEXT_SEASON_CURRENT),
                text.season_current.clone(),
            ),
            (
                UiTextBindingId::from(UI_TEXT_SIMULATION_SPEED),
                text.simulation_speed.clone(),
            ),
        ])
    }
}

struct ManagementTextBindingProvider;

impl UiTextBindingProvider for ManagementTextBindingProvider {
    fn binding_ids(&self) -> &'static [&'static str] {
        &MANAGEMENT_TEXT_BINDING_IDS
    }

    fn collect_values(
        &self,
        frame: &UiFrameReadModel,
        _inspection: &InspectionHudView,
    ) -> HashMap<UiTextBindingId, String> {
        let text = &frame.hud.text;
        HashMap::from([
            (
                UiTextBindingId::from(MANAGEMENT_TEXT_BUILD_STATUS),
                text.build_status.clone(),
            ),
            (
                UiTextBindingId::from(MANAGEMENT_TEXT_FIELD_SUMMARY),
                text.field_summary.clone(),
            ),
            (
                UiTextBindingId::from(MANAGEMENT_TEXT_TECH_TITLE),
                text.tech_title.clone(),
            ),
            (
                UiTextBindingId::from(MANAGEMENT_TEXT_UNLOCK_STATUS),
                text.unlock_status.clone(),
            ),
            (
                UiTextBindingId::from(MANAGEMENT_TEXT_PRIORITY_SUMMARY),
                text.priority_summary.clone(),
            ),
        ])
    }
}

#[cfg(debug_assertions)]
fn debug_assert_provider_contract(
    provider: &dyn UiTextBindingProvider,
    values: &HashMap<UiTextBindingId, String>,
) {
    let expected_ids: HashSet<UiTextBindingId> = provider
        .binding_ids()
        .iter()
        .map(|binding_id| UiTextBindingId::from(*binding_id))
        .collect();
    debug_assert!(
        expected_ids
            .iter()
            .all(|binding_id| values.contains_key(binding_id)),
        "ui text binding provider omitted at least one declared binding id",
    );
    debug_assert!(
        values
            .keys()
            .all(|binding_id| expected_ids.contains(binding_id)),
        "ui text binding provider produced a value for an undeclared binding id",
    );
}

#[cfg(not(debug_assertions))]
fn debug_assert_provider_contract(
    _provider: &dyn UiTextBindingProvider,
    _values: &HashMap<UiTextBindingId, String>,
) {
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world as collect_ui_frame_read_model;
    use crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world as collect_inspection_hud_view;
    use crate::gameplay::ui::inspection::register_inspection_text_binding_provider;
    use crate::gameplay::ui::testing::UiHudFixture;

    fn built_in_text_binding_registry() -> UiTextBindingRegistry {
        let mut world = World::new();
        register_hud_text_binding_providers(&mut world);
        register_inspection_text_binding_provider(&mut world);
        world.resource::<UiTextBindingRegistry>().clone()
    }

    #[test]
    fn text_binding_registry_resolves_registered_provider_ids() {
        let mut fixture = UiHudFixture::new();
        let frame = collect_ui_frame_read_model(fixture.world_mut());
        let inspection = collect_inspection_hud_view(fixture.world_mut());
        let registry = built_in_text_binding_registry();
        let values = UiResolvedTextBindings::from_sources(&registry, &frame, &inspection);

        assert!(registry.contains(&UiTextBindingId::from(UI_TEXT_SUMMARY)));
        assert_eq!(
            registry.resolve(&values, &UiTextBindingId::from(UI_TEXT_SUMMARY)),
            Some(frame.hud.text.summary.as_str())
        );
        assert_eq!(
            registry.resolve(&values, &UiTextBindingId::from(UI_TEXT_SUMMARY_META)),
            Some(frame.hud.text.summary_meta.as_str())
        );
        assert_eq!(
            registry.resolve(&values, &UiTextBindingId::from(UI_TEXT_WARNING)),
            Some(frame.hud.text.warning.as_str())
        );
        assert_eq!(
            registry.resolve(&values, &UiTextBindingId::from(UI_TEXT_SEASON_CURRENT)),
            Some(frame.hud.text.season_current.as_str())
        );
        assert_eq!(
            registry.resolve(&values, &UiTextBindingId::from(UI_TEXT_SIMULATION_SPEED)),
            Some(frame.hud.text.simulation_speed.as_str())
        );
        assert_eq!(
            registry.resolve(&values, &UiTextBindingId::from(MANAGEMENT_TEXT_TECH_TITLE)),
            Some(frame.hud.text.tech_title.as_str())
        );
        assert_eq!(
            registry.resolve(&values, &UiTextBindingId::from(UI_TEXT_INSPECTION_TITLE)),
            Some("Inspect")
        );
    }

    #[test]
    fn text_binding_registry_rejects_duplicate_binding_ids() {
        let mut registry = UiTextBindingRegistry::default();
        registry
            .register_provider(Arc::new(HudSummaryTextBindingProvider))
            .expect("tests should register the HUD summary provider once");

        assert_eq!(
            registry.register_provider(Arc::new(HudSummaryTextBindingProvider)),
            Err(UiTextBindingRegistrationError::DuplicateBindingId {
                binding_id: UI_TEXT_SUMMARY.into(),
            })
        );
    }
}
