use serde::Deserialize;

use super::super::*;
use super::assets::ManagementWidgetAsset;
use super::compiler::resolve_management_action_descriptors;
use super::errors::ManagementPanelRegistryLoadError;

mod action_catalog;
mod adjustment_rows;
mod container;
mod inspection_document;
mod management_launcher_buttons;
mod resource_chips;
mod season_icon;
mod season_progress;
mod target_summary_document;
mod text;
mod time_controls;
mod warning_banner;

pub use resource_chips::{
    HudResourceChip, HudResourceChipContent, HudResourceChipIcon, HudResourceChipStrip,
    HudResourceChipText, spawn_resource_chip_slot,
};
pub use season_icon::HudSeasonIcon;

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct EmptyManagementWidgetAssetPayload;

fn expect_widget_payload<'a, T: 'static>(
    widget: &'a ManagementPanelWidgetDescriptor,
    family_id: &str,
) -> Option<&'a T> {
    let payload = widget.payload::<T>();
    if payload.is_none() {
        error!(
            "{family_id} widget family received unexpected compiled payload type for widget `{}`; \
            this is a programming error — the widget was not compiled by this family",
            widget.widget_id
        );
    }
    payload
}

fn resolve_text_binding(
    descriptor: &ManagementWidgetAsset,
    asset_path: &str,
    surface_id: &str,
    binding: &str,
    text_bindings: &UiTextBindingRegistry,
) -> Result<UiTextBindingId, ManagementPanelRegistryLoadError> {
    let binding_id = UiTextBindingId::from(binding);
    if !text_bindings.contains(&binding_id) {
        return Err(descriptor.invalid_config(
            asset_path,
            surface_id,
            format!("unknown text binding `{binding}`"),
        ));
    }
    Ok(binding_id)
}

pub trait ManagementWidgetFamily: Send + Sync {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        widget_families: &ManagementWidgetFamilyRegistry,
        text_bindings: &UiTextBindingRegistry,
        management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError>;

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    );
}

#[derive(Clone, Copy)]
pub struct ManagementWidgetSpawnDeps<'a> {
    pub widget_families: &'a ManagementWidgetFamilyRegistry,
    pub management_panels: &'a ManagementPanelRegistry,
    pub management_adjustments: &'a ManagementAdjustmentRegistry,
    pub resource_catalog: &'a crate::gameplay::economy::ResourceCatalog,
    pub resource_presentation_catalog: &'a crate::gameplay::catalog::ResourcePresentationCatalog,
    pub theme: &'a UiTheme,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagementWidgetFamilyRegistrationError {
    DuplicateFamilyId { family_id: Box<str> },
}

impl fmt::Display for ManagementWidgetFamilyRegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateFamilyId { family_id } => {
                write!(
                    f,
                    "management widget family `{family_id}` was registered more than once"
                )
            }
        }
    }
}

impl std::error::Error for ManagementWidgetFamilyRegistrationError {}

#[derive(Resource, Clone, Default)]
pub struct ManagementWidgetFamilyRegistry {
    families: HashMap<ManagementWidgetFamilyId, Arc<dyn ManagementWidgetFamily>>,
}

impl ManagementWidgetFamilyRegistry {
    pub fn register_family(
        &mut self,
        family_id: impl Into<ManagementWidgetFamilyId>,
        family: Arc<dyn ManagementWidgetFamily>,
    ) -> Result<(), ManagementWidgetFamilyRegistrationError> {
        let family_id = family_id.into();
        if self.families.contains_key(&family_id) {
            return Err(ManagementWidgetFamilyRegistrationError::DuplicateFamilyId {
                family_id: family_id.as_str().into(),
            });
        }

        self.families.insert(family_id, family);
        Ok(())
    }

    pub fn compile_widget(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        text_bindings: &UiTextBindingRegistry,
        management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        let family_id = descriptor.family_id();
        let Some(family) = self.families.get(&family_id) else {
            return Err(ManagementPanelRegistryLoadError::UnknownWidgetFamily {
                asset_path: asset_path.into(),
                surface_id: surface_id.into(),
                family: family_id.as_ref().into(),
            });
        };

        family.compile(
            asset_path,
            surface_id,
            descriptor,
            self,
            text_bindings,
            management_actions,
        )
    }

    pub fn compile_children(
        &self,
        asset_path: &str,
        surface_id: &str,
        children: &[ManagementWidgetAsset],
        text_bindings: &UiTextBindingRegistry,
        management_actions: &ManagementActionRegistry,
    ) -> Result<Vec<ManagementPanelWidgetDescriptor>, ManagementPanelRegistryLoadError> {
        children
            .iter()
            .map(|child| {
                self.compile_widget(
                    asset_path,
                    surface_id,
                    child,
                    text_bindings,
                    management_actions,
                )
            })
            .collect()
    }

    pub fn spawn_widget(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        let Some(family) = self.families.get(&widget.family_id) else {
            error!(
                "compiled management widget `{}` references missing family `{}`; \
                bootstrap validation should have caught this before spawning",
                widget.widget_id, widget.family_id
            );
            return;
        };

        family.spawn(body, widget, deps);
    }

    #[cfg(test)]
    pub fn supports_family(&self, family_id: &ManagementWidgetFamilyId) -> bool {
        self.families.contains_key(family_id)
    }
}

pub fn install_management_widget_family_registry(world: &mut World) {
    if world.contains_resource::<ManagementWidgetFamilyRegistry>() {
        return;
    }

    world.insert_resource(ManagementWidgetFamilyRegistry::default());
}

fn register_management_widget_family(
    world: &mut World,
    family_id: impl Into<ManagementWidgetFamilyId>,
    family: Arc<dyn ManagementWidgetFamily>,
) {
    install_management_widget_family_registry(world);
    let family_id = family_id.into();
    if world
        .resource::<ManagementWidgetFamilyRegistry>()
        .families
        .contains_key(&family_id)
    {
        return;
    }
    world
        .resource_mut::<ManagementWidgetFamilyRegistry>()
        .register_family(family_id, family)
        .expect("built-in management widget family ids should stay unique");
}

pub fn register_layout_widget_families(world: &mut World) {
    management_launcher_buttons::register(world);
    container::register(world);
}

pub fn register_control_widget_families(world: &mut World) {
    action_catalog::register(world);
    adjustment_rows::register(world);
    time_controls::register(world);
}

pub fn register_sync_widget_families(world: &mut World) {
    text::register(world);
    season_icon::register(world);
    warning_banner::register(world);
    season_progress::register(world);
    resource_chips::register(world);
    inspection_document::register(world);
    target_summary_document::register(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_local_widget_family_registration_covers_built_ins() {
        let mut world = World::new();
        install_management_widget_family_registry(&mut world);
        register_layout_widget_families(&mut world);
        register_control_widget_families(&mut world);
        register_sync_widget_families(&mut world);
        let widget_families = world.resource::<ManagementWidgetFamilyRegistry>();

        for family_id in [
            MANAGEMENT_WIDGET_FAMILY_TEXT,
            MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER,
            MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG,
            MANAGEMENT_WIDGET_FAMILY_ADJUSTMENT_ROWS,
            MANAGEMENT_WIDGET_FAMILY_SEASON_ICON,
            MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS,
            MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS,
            MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS,
            MANAGEMENT_WIDGET_FAMILY_CONTAINER,
            MANAGEMENT_WIDGET_FAMILY_RESOURCE_CHIPS,
            MANAGEMENT_WIDGET_FAMILY_INSPECTION_DOCUMENT,
            MANAGEMENT_WIDGET_FAMILY_TARGET_SUMMARY_DOCUMENT,
        ] {
            assert!(widget_families.supports_family(&family_id.into()));
        }
    }

    #[test]
    fn install_management_widget_family_registry_leaves_existing_registration_ownership_intact() {
        let mut world = World::new();
        world.insert_resource(ManagementWidgetFamilyRegistry::default());

        install_management_widget_family_registry(&mut world);

        assert!(
            !world
                .resource::<ManagementWidgetFamilyRegistry>()
                .supports_family(&MANAGEMENT_WIDGET_FAMILY_TEXT.into())
        );
    }

    #[test]
    fn install_management_widget_family_registry_initializes_empty_registry() {
        let mut world = World::new();

        install_management_widget_family_registry(&mut world);

        assert!(
            !world
                .resource::<ManagementWidgetFamilyRegistry>()
                .supports_family(&MANAGEMENT_WIDGET_FAMILY_TEXT.into())
        );
    }

    #[test]
    fn compile_widget_rejects_unregistered_family_before_spawn() {
        use super::super::assets::ManagementWidgetAsset;
        use super::super::errors::ManagementPanelRegistryLoadError;

        let registry = ManagementWidgetFamilyRegistry::default();
        let text_bindings = UiTextBindingRegistry::default();
        let management_actions = test_management_action_registry();
        let asset: ManagementWidgetAsset =
            ron::from_str(r#"(widget_id: "test_widget", family_id: "unregistered_family")"#)
                .expect("test widget asset should deserialize");

        assert_eq!(
            registry.compile_widget(
                "test_asset.ron",
                "test_surface",
                &asset,
                &text_bindings,
                &management_actions
            ),
            Err(ManagementPanelRegistryLoadError::UnknownWidgetFamily {
                asset_path: "test_asset.ron".into(),
                surface_id: "test_surface".into(),
                family: "unregistered_family".into(),
            })
        );
    }

    #[test]
    fn duplicate_family_registration_returns_error() {
        let mut world = World::new();
        install_management_widget_family_registry(&mut world);
        text::register(&mut world);
        let registry = world.resource::<ManagementWidgetFamilyRegistry>().clone();
        let family_id = ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_TEXT);

        assert_eq!(
            world
                .resource_mut::<ManagementWidgetFamilyRegistry>()
                .register_family(
                    family_id.clone(),
                    registry
                        .families
                        .get(&family_id)
                        .expect("text family should be registered for the duplicate test")
                        .clone()
                ),
            Err(ManagementWidgetFamilyRegistrationError::DuplicateFamilyId {
                family_id: MANAGEMENT_WIDGET_FAMILY_TEXT.into(),
            })
        );
    }
}
