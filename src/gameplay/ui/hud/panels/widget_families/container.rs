use super::*;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ContainerWidgetAssetPayload {
    #[serde(default)]
    layout: ManagementContainerLayout,
    children: Vec<ManagementWidgetAsset>,
}

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_CONTAINER,
        Arc::new(ContainerWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct ContainerWidgetFamily;

impl ManagementWidgetFamily for ContainerWidgetFamily {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        widget_families: &ManagementWidgetFamilyRegistry,
        text_bindings: &UiTextBindingRegistry,
        management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        let payload: ContainerWidgetAssetPayload =
            descriptor.decode_payload(asset_path, surface_id)?;
        let compiled_children = widget_families.compile_children(
            asset_path,
            surface_id,
            &payload.children,
            text_bindings,
            management_actions,
        )?;

        Ok(ManagementPanelWidgetDescriptor::new(
            descriptor.family_id(),
            descriptor.widget_id().into(),
            ManagementContainerWidgetDescriptor {
                layout: payload.layout,
                children: compiled_children,
            },
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        let Some(payload) = expect_widget_payload::<ManagementContainerWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_CONTAINER,
        ) else {
            return;
        };

        body.spawn((
            Name::new(widget.widget_id.to_string()),
            container_node(&payload.layout),
        ))
        .with_children(|content| {
            for child in &payload.children {
                deps.widget_families.spawn_widget(content, child, deps);
            }
        });
    }
}

fn container_node(layout: &ManagementContainerLayout) -> Node {
    Node {
        width: match layout.width {
            ManagementContainerWidth::Fill => percent(100),
            ManagementContainerWidth::Auto => Val::Auto,
        },
        flex_direction: match layout.direction {
            ManagementContainerDirection::Row => FlexDirection::Row,
            ManagementContainerDirection::Column => FlexDirection::Column,
        },
        padding: ui_rect_px(layout.padding),
        row_gap: px(layout.row_gap),
        column_gap: px(layout.column_gap),
        flex_grow: layout.flex_grow,
        min_width: layout.min_width.map_or(Val::Auto, px),
        overflow: match layout.overflow {
            ManagementContainerOverflow::Visible => Overflow::default(),
            ManagementContainerOverflow::Clip => Overflow::clip(),
        },
        justify_content: match layout.justify_content {
            ManagementContainerJustifyContent::FlexStart => JustifyContent::FlexStart,
            ManagementContainerJustifyContent::Center => JustifyContent::Center,
            ManagementContainerJustifyContent::SpaceBetween => JustifyContent::SpaceBetween,
        },
        align_items: match layout.align_items {
            ManagementContainerAlignItems::FlexStart => AlignItems::FlexStart,
            ManagementContainerAlignItems::Center => AlignItems::Center,
            ManagementContainerAlignItems::Stretch => AlignItems::Stretch,
        },
        ..default()
    }
}

fn ui_rect_px(values: [f32; 4]) -> UiRect {
    UiRect {
        left: px(values[3]),
        right: px(values[1]),
        top: px(values[0]),
        bottom: px(values[2]),
    }
}
