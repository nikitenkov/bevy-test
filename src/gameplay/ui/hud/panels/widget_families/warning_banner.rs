use super::super::super::super::styling::{body_text_font, themed_banner_palette};
use super::*;
use crate::gameplay::read_model::diagnostics::WarningBannerTone;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct WarningBannerWidgetAssetPayload {
    binding: String,
    #[serde(default)]
    default_text: Option<String>,
}

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER,
        Arc::new(WarningBannerWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct WarningBannerWidgetFamily;

impl ManagementWidgetFamily for WarningBannerWidgetFamily {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        _widget_families: &ManagementWidgetFamilyRegistry,
        text_bindings: &UiTextBindingRegistry,
        _management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        let payload: WarningBannerWidgetAssetPayload =
            descriptor.decode_payload(asset_path, surface_id)?;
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
            ManagementWarningBannerWidgetDescriptor {
                binding: binding_id,
                default_text: payload.default_text.unwrap_or_default(),
            },
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        let Some(payload) = expect_widget_payload::<ManagementWarningBannerWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER,
        ) else {
            return;
        };
        let palette = themed_banner_palette(deps.theme, WarningBannerTone::Info);

        body.spawn((
            Name::new("WarningBanner"),
            WarningBanner,
            Node {
                max_width: percent(100),
                align_self: AlignSelf::FlexStart,
                padding: UiRect::axes(px(8.0), px(3.0)),
                border: UiRect::all(px(1.5)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(palette.background),
            BorderColor::all(palette.border),
        ))
        .with_children(|banner| {
            banner.spawn((
                UiTextBinding::with_default(payload.binding.clone(), payload.default_text.clone()),
                HudTextBindingWidget,
                Text::new(payload.default_text.clone()),
                body_text_font(10.5),
                TextColor(palette.text),
            ));
        });
    }
}
