use super::super::super::super::styling::body_text_font;
use super::*;
use serde::Deserialize;

fn default_text_widget_font_size() -> f32 {
    11.0
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextWidgetAssetPayload {
    binding: String,
    #[serde(default)]
    default_text: Option<String>,
    #[serde(default = "default_text_widget_font_size")]
    font_size: f32,
    #[serde(default)]
    tone: WidgetTextTone,
}

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_TEXT,
        Arc::new(TextWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct TextWidgetFamily;

impl ManagementWidgetFamily for TextWidgetFamily {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        _widget_families: &ManagementWidgetFamilyRegistry,
        text_bindings: &UiTextBindingRegistry,
        _management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        let payload: TextWidgetAssetPayload = descriptor.decode_payload(asset_path, surface_id)?;
        let binding_id = resolve_text_binding(
            descriptor,
            asset_path,
            surface_id,
            &payload.binding,
            text_bindings,
        )?;

        Ok(ManagementPanelWidgetDescriptor::new(
            descriptor.family_id(),
            descriptor.widget_id().into(),
            ManagementTextWidgetDescriptor {
                binding: binding_id,
                default_text: payload.default_text.unwrap_or_default(),
                font_size: payload.font_size,
                tone: payload.tone,
            },
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        let Some(payload) = expect_widget_payload::<ManagementTextWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_TEXT,
        ) else {
            return;
        };

        let binding =
            UiTextBinding::with_default(payload.binding.clone(), payload.default_text.clone());
        let mut text = body.spawn((
            binding.clone(),
            Text::new(payload.default_text.clone()),
            body_text_font(payload.font_size),
            TextColor(text_color(deps.theme, payload.tone)),
        ));
        if is_inspection_title_text_binding(&binding.id) {
            text.insert(InspectionTitleTextBindingWidget);
        } else {
            text.insert(HudTextBindingWidget);
        }
    }
}

fn text_color(theme: &UiTheme, tone: WidgetTextTone) -> Color {
    match tone {
        WidgetTextTone::Primary => theme.palette.text_primary,
        WidgetTextTone::Accent => theme.palette.panel_accent,
        WidgetTextTone::Muted => theme.palette.text_muted,
    }
}
