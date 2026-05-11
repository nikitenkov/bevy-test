mod action_index;
mod hud_shell_slots;
mod panel_compilation;
mod surface_compilation;

use super::super::*;
use super::assets::{
    HUD_CHROME_ASSET_PATH, HudChromeRegistryAsset, MANAGEMENT_PANEL_ASSET_PATH,
    ManagementPanelRegistryAsset, UiSurfaceCatalog,
};
#[cfg(test)]
use super::assets::{
    HUD_SURFACE_INSPECTION_PANEL, HUD_SURFACE_MANAGEMENT_LAUNCHER, HUD_SURFACE_SEASON_PANEL,
    HUD_SURFACE_SUMMARY_FOOTER_PANEL, HUD_SURFACE_SUMMARY_PANEL, HUD_SURFACE_TIME_PANEL,
    ManagementPanelAsset, ManagementPanelHeaderAsset, ManagementWidgetAsset, UiSurfaceAsset,
    UiSurfaceDefinition,
};
use super::errors::ManagementPanelRegistryLoadError;
use super::widget_families::ManagementWidgetFamilyRegistry;

pub use self::action_index::resolve_management_action_descriptors;
use self::hud_shell_slots::compile_hud_shell_slot_catalog;
use self::panel_compilation::compile_management_panel_definitions;
use self::surface_compilation::{
    SurfaceCompilationContext, compile_surface_definitions, validate_required_hud_surfaces,
};

pub fn compile_management_panel_registry(
    asset: ManagementPanelRegistryAsset,
    controls: &UiControlsTheme,
    ui_surfaces: &UiSurfaceCatalog,
    text_bindings: &UiTextBindingRegistry,
) -> Result<ManagementPanelRegistry, ManagementPanelRegistryLoadError> {
    let (panels, actions_by_id) =
        compile_management_panel_definitions(asset.panels, controls, ui_surfaces, text_bindings)?;
    Ok(ManagementPanelRegistry::new(panels, actions_by_id))
}

pub fn compile_ui_surface_catalog(
    hud_chrome: HudChromeRegistryAsset,
    management_panels: &ManagementPanelRegistryAsset,
    management_actions: &ManagementActionRegistry,
    widget_families: &ManagementWidgetFamilyRegistry,
    text_bindings: &UiTextBindingRegistry,
) -> Result<UiSurfaceCatalog, ManagementPanelRegistryLoadError> {
    let total_surface_count = hud_chrome.surfaces.len() + management_panels.surfaces.len();
    let mut surface_assets =
        HashMap::<UiSurfaceId, &'static str>::with_capacity(total_surface_count);
    let mut compilation = SurfaceCompilationContext {
        management_actions,
        widget_families,
        text_bindings,
        surface_assets: &mut surface_assets,
    };
    let mut surfaces = compile_surface_definitions(
        HUD_CHROME_ASSET_PATH,
        &hud_chrome.surfaces,
        &mut compilation,
    )?;
    surfaces.extend(compile_surface_definitions(
        MANAGEMENT_PANEL_ASSET_PATH,
        &management_panels.surfaces,
        &mut compilation,
    )?);
    validate_required_hud_surfaces(&surfaces)?;
    let hud_shell_slots = compile_hud_shell_slot_catalog(&hud_chrome.shell_slots, &surfaces)?;
    Ok(UiSurfaceCatalog::new(surfaces, hud_shell_slots))
}

#[cfg(test)]
mod tests {
    use super::action_index::record_management_surface_action_ids;
    use super::panel_compilation::compile_management_panel_header;
    use super::surface_compilation::validate_required_hud_surfaces;
    use super::*;
    use crate::gameplay::ui::hud::panels::widget_families::{
        install_management_widget_family_registry, register_control_widget_families,
        register_layout_widget_families, register_sync_widget_families,
    };
    use crate::gameplay::ui::hud::register_hud_text_binding_providers;
    use crate::gameplay::ui::inspection::register_inspection_text_binding_provider;
    use crate::gameplay::ui::tests::support::{
        MANAGEMENT_PANEL_BUILD, MANAGEMENT_PANEL_PRIORITIES, MANAGEMENT_PANEL_TARGETS,
        MANAGEMENT_PANEL_TECH,
    };

    fn authored_controls() -> UiControlsTheme {
        crate::gameplay::ui::authored_data::test_ui_authored_data()
            .theme
            .controls
    }

    fn authored_widget(ron_str: &str) -> ManagementWidgetAsset {
        ron::from_str(ron_str)
            .expect("tests should deserialize supported management widget authored schema")
    }

    fn overlay_surface(
        surface_id: &str,
        overlay_height: f32,
        widgets: Vec<ManagementWidgetAsset>,
    ) -> UiSurfaceAsset {
        UiSurfaceAsset {
            surface_id: surface_id.to_string(),
            overlay_height: Some(overlay_height),
            widgets,
        }
    }

    fn chrome_surface(surface_id: &str, widgets: Vec<ManagementWidgetAsset>) -> UiSurfaceAsset {
        UiSurfaceAsset {
            surface_id: surface_id.to_string(),
            overlay_height: None,
            widgets,
        }
    }

    fn management_panel(
        id: &str,
        title: &str,
        launcher_label: &str,
        surface_id: &str,
    ) -> ManagementPanelAsset {
        let launcher_label = launcher_label
            .lines()
            .next()
            .unwrap_or(launcher_label)
            .to_string();
        let hotkey = match id {
            MANAGEMENT_PANEL_BUILD => "B",
            MANAGEMENT_PANEL_TECH => "T",
            MANAGEMENT_PANEL_PRIORITIES => "P",
            MANAGEMENT_PANEL_TARGETS => "R",
            _ => "B",
        };
        ManagementPanelAsset {
            id: id.to_string(),
            title: title.to_string(),
            launcher_label,
            hotkey: hotkey.to_string(),
            surface_id: surface_id.to_string(),
            header: ManagementPanelHeaderAsset::default(),
        }
    }

    fn built_in_widget_families() -> ManagementWidgetFamilyRegistry {
        let mut world = World::new();
        install_management_widget_family_registry(&mut world);
        register_layout_widget_families(&mut world);
        register_control_widget_families(&mut world);
        register_sync_widget_families(&mut world);
        world.resource::<ManagementWidgetFamilyRegistry>().clone()
    }

    fn built_in_text_bindings() -> UiTextBindingRegistry {
        let mut world = World::new();
        register_hud_text_binding_providers(&mut world);
        register_inspection_text_binding_provider(&mut world);
        world.resource::<UiTextBindingRegistry>().clone()
    }

    fn required_hud_surface_catalog_asset() -> HudChromeRegistryAsset {
        HudChromeRegistryAsset {
            shell_slots: vec![
                HudShellSlotAsset {
                    slot: HudShellSlotId::Summary,
                    surface_id: HUD_SURFACE_SUMMARY_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::Season,
                    surface_id: HUD_SURFACE_SEASON_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::Time,
                    surface_id: HUD_SURFACE_TIME_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::SummaryFooter,
                    surface_id: HUD_SURFACE_SUMMARY_FOOTER_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::ManagementLauncher,
                    surface_id: HUD_SURFACE_MANAGEMENT_LAUNCHER.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::Inspection,
                    surface_id: HUD_SURFACE_INSPECTION_PANEL.into(),
                },
            ],
            surfaces: vec![
                chrome_surface(HUD_SURFACE_SUMMARY_PANEL, vec![]),
                chrome_surface(HUD_SURFACE_SEASON_PANEL, vec![]),
                chrome_surface(HUD_SURFACE_TIME_PANEL, vec![]),
                chrome_surface(HUD_SURFACE_SUMMARY_FOOTER_PANEL, vec![]),
                chrome_surface(HUD_SURFACE_MANAGEMENT_LAUNCHER, vec![]),
                chrome_surface(HUD_SURFACE_INSPECTION_PANEL, vec![]),
            ],
        }
    }

    fn compile_test_management_panel_registry(
        asset: ManagementPanelRegistryAsset,
        controls: &UiControlsTheme,
        management_actions: &ManagementActionRegistry,
        widget_families: &ManagementWidgetFamilyRegistry,
        text_bindings: &UiTextBindingRegistry,
    ) -> Result<ManagementPanelRegistry, ManagementPanelRegistryLoadError> {
        let ui_surfaces = compile_ui_surface_catalog(
            required_hud_surface_catalog_asset(),
            &asset,
            management_actions,
            widget_families,
            text_bindings,
        )?;
        compile_management_panel_registry(asset, controls, &ui_surfaces, text_bindings)
    }

    #[test]
    fn management_panel_registry_loads_authored_defaults_from_assets() {
        let registry =
            crate::gameplay::ui::authored_data::test_ui_authored_data().management_panels;

        assert_eq!(
            registry
                .panels()
                .iter()
                .map(|panel| panel.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                MANAGEMENT_PANEL_BUILD,
                MANAGEMENT_PANEL_TECH,
                MANAGEMENT_PANEL_PRIORITIES,
                MANAGEMENT_PANEL_TARGETS,
            ]
        );
    }

    #[test]
    fn management_panel_registry_rejects_invalid_panel_hotkeys() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(MANAGEMENT_PANEL_BUILD, 240.0, vec![])],
            panels: vec![ManagementPanelAsset {
                id: MANAGEMENT_PANEL_BUILD.to_string(),
                title: "Build".to_string(),
                launcher_label: "Build".to_string(),
                hotkey: "??".to_string(),
                surface_id: MANAGEMENT_PANEL_BUILD.to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                panel_id: MANAGEMENT_PANEL_BUILD.into(),
                message: "invalid hotkey `??`".into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_duplicate_panel_hotkeys() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![
                overlay_surface(MANAGEMENT_PANEL_BUILD, 240.0, vec![]),
                overlay_surface("custom", 240.0, vec![]),
            ],
            panels: vec![
                ManagementPanelAsset {
                    id: MANAGEMENT_PANEL_BUILD.to_string(),
                    title: "Build".to_string(),
                    launcher_label: "Build".to_string(),
                    hotkey: "B".to_string(),
                    surface_id: MANAGEMENT_PANEL_BUILD.to_string(),
                    header: ManagementPanelHeaderAsset::default(),
                },
                ManagementPanelAsset {
                    id: "custom".to_string(),
                    title: "Custom".to_string(),
                    launcher_label: "Custom".to_string(),
                    hotkey: "B".to_string(),
                    surface_id: "custom".to_string(),
                    header: ManagementPanelHeaderAsset::default(),
                },
            ],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                panel_id: "custom".into(),
                message: "hotkey `B` duplicates management panel `build`".into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_hotkeys_reserved_by_theme_controls() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(MANAGEMENT_PANEL_BUILD, 240.0, vec![])],
            panels: vec![ManagementPanelAsset {
                id: MANAGEMENT_PANEL_BUILD.to_string(),
                title: "Build".to_string(),
                launcher_label: "Build".to_string(),
                hotkey: "Space".to_string(),
                surface_id: MANAGEMENT_PANEL_BUILD.to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                panel_id: MANAGEMENT_PANEL_BUILD.into(),
                message:
                    "hotkey `Space` conflicts with theme hotkey command `Local(TogglePauseResume)`"
                        .into(),
            })
        );
    }

    #[test]
    fn ui_surface_catalog_loads_authored_sections_from_assets() {
        let registry = crate::gameplay::ui::authored_data::test_ui_authored_data().ui_surfaces;

        assert_eq!(
            registry
                .surfaces()
                .into_iter()
                .map(|surface| surface.surface_id.as_str())
                .collect::<Vec<_>>(),
            vec![
                HUD_SURFACE_SUMMARY_PANEL,
                HUD_SURFACE_SUMMARY_FOOTER_PANEL,
                HUD_SURFACE_SEASON_PANEL,
                HUD_SURFACE_TIME_PANEL,
                HUD_SURFACE_MANAGEMENT_LAUNCHER,
                HUD_SURFACE_INSPECTION_PANEL,
                MANAGEMENT_PANEL_BUILD,
                MANAGEMENT_PANEL_TECH,
                MANAGEMENT_PANEL_PRIORITIES,
                MANAGEMENT_PANEL_TARGETS,
            ]
        );
        assert_eq!(
            registry.widgets(HUD_SURFACE_SUMMARY_PANEL).unwrap().len(),
            1
        );
        assert_eq!(registry.widgets(HUD_SURFACE_SEASON_PANEL).unwrap().len(), 2);
        assert_eq!(registry.widgets(HUD_SURFACE_TIME_PANEL).unwrap().len(), 0);
        assert_eq!(
            registry
                .widgets(HUD_SURFACE_SUMMARY_FOOTER_PANEL)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            registry
                .widgets(HUD_SURFACE_MANAGEMENT_LAUNCHER)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            registry
                .widgets(HUD_SURFACE_INSPECTION_PANEL)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(registry.overlay_height(MANAGEMENT_PANEL_BUILD), Some(380.0));
        assert_eq!(
            registry.hud_shell_surface_id(HudShellSlotId::Summary),
            Some(&UiSurfaceId::from(HUD_SURFACE_SUMMARY_PANEL))
        );
        assert_eq!(
            registry.hud_shell_surface_id(HudShellSlotId::Season),
            Some(&UiSurfaceId::from(HUD_SURFACE_SEASON_PANEL))
        );
        assert_eq!(
            registry.hud_shell_surface_id(HudShellSlotId::Time),
            Some(&UiSurfaceId::from(HUD_SURFACE_TIME_PANEL))
        );
        assert_eq!(
            registry.hud_shell_surface_id(HudShellSlotId::SummaryFooter),
            Some(&UiSurfaceId::from(HUD_SURFACE_SUMMARY_FOOTER_PANEL))
        );
        assert_eq!(
            registry.hud_shell_surface_id(HudShellSlotId::ManagementLauncher),
            Some(&UiSurfaceId::from(HUD_SURFACE_MANAGEMENT_LAUNCHER))
        );
        assert_eq!(
            registry.hud_shell_surface_id(HudShellSlotId::Inspection),
            Some(&UiSurfaceId::from(HUD_SURFACE_INSPECTION_PANEL))
        );
    }

    #[test]
    fn management_panel_registry_rejects_unknown_text_binding_ids() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_status_text",
                        family_id: "text",
                        payload: (
                            binding: "missing_binding",
                        ),
                    )
                    "#,
                )],
            )],
            panels: vec![ManagementPanelAsset {
                id: MANAGEMENT_PANEL_BUILD.to_string(),
                title: "Build".to_string(),
                launcher_label: "Build\n[B]".to_string(),
                hotkey: "B".to_string(),
                surface_id: MANAGEMENT_PANEL_BUILD.to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: MANAGEMENT_PANEL_BUILD.into(),
                family: MANAGEMENT_WIDGET_FAMILY_TEXT.into(),
                widget: "build_status_text".into(),
                message: "unknown text binding `missing_binding`".into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_unknown_widget_family_ids() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_status_text",
                        family_id: "missing_family",
                    )
                    "#,
                )],
            )],
            panels: vec![ManagementPanelAsset {
                id: MANAGEMENT_PANEL_BUILD.to_string(),
                title: "Build".to_string(),
                launcher_label: "Build\n[B]".to_string(),
                hotkey: "B".to_string(),
                surface_id: MANAGEMENT_PANEL_BUILD.to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::UnknownWidgetFamily {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: MANAGEMENT_PANEL_BUILD.into(),
                family: "missing_family".into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_duplicate_widget_ids_within_a_surface() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![
                    authored_widget(
                        r#"
                        (
                            widget_id: "duplicate_widget",
                            family_id: "text",
                            payload: (
                                binding: "build_status",
                            ),
                        )
                        "#,
                    ),
                    authored_widget(
                        r#"
                        (
                            widget_id: "build_body",
                            family_id: "container",
                            payload: (
                                layout: (),
                                children: [
                                    (
                                        widget_id: "duplicate_widget",
                                        family_id: "text",
                                        payload: (
                                            binding: "build_status",
                                        ),
                                    ),
                                ],
                            ),
                        )
                        "#,
                    ),
                ],
            )],
            panels: vec![management_panel(
                MANAGEMENT_PANEL_BUILD,
                "Build",
                "Build\n[B]",
                MANAGEMENT_PANEL_BUILD,
            )],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::DuplicateWidgetId {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: MANAGEMENT_PANEL_BUILD.into(),
                widget_id: "duplicate_widget".into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_invalid_family_payloads() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_status_text",
                        family_id: "text",
                    )
                    "#,
                )],
            )],
            panels: vec![ManagementPanelAsset {
                id: MANAGEMENT_PANEL_BUILD.to_string(),
                title: "Build".to_string(),
                launcher_label: "Build\n[B]".to_string(),
                hotkey: "B".to_string(),
                surface_id: MANAGEMENT_PANEL_BUILD.to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: MANAGEMENT_PANEL_BUILD.into(),
                family: MANAGEMENT_WIDGET_FAMILY_TEXT.into(),
                widget: "build_status_text".into(),
                message:
                    "invalid payload: 1:2: Unexpected missing field named `binding` in `TextWidgetAssetPayload`"
                        .into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_unknown_authored_action_ids() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_catalog",
                        family_id: "action_catalog",
                        payload: (
                            action_kind_id: "build",
                            actions: ["missing"],
                        ),
                    )
                    "#,
                )],
            )],
            panels: vec![ManagementPanelAsset {
                id: "build".to_string(),
                title: "Build".to_string(),
                launcher_label: "Build\n[B]".to_string(),
                hotkey: "B".to_string(),
                surface_id: "build".to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidActionDescriptor {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: "build".into(),
                widget: "build_catalog".into(),
                action_kind: MANAGEMENT_ACTION_KIND_BUILD.into(),
                action_id: "missing".into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_derives_all_actions_for_a_kind_when_ids_are_omitted() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_catalog",
                        family_id: "action_catalog",
                        payload: (
                            action_kind_id: "build",
                        ),
                    )
                    "#,
                )],
            )],
            panels: vec![ManagementPanelAsset {
                id: "build".to_string(),
                title: "Build".to_string(),
                launcher_label: "Build\n[B]".to_string(),
                hotkey: "B".to_string(),
                surface_id: "build".to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        let ui_surfaces = compile_ui_surface_catalog(
            required_hud_surface_catalog_asset(),
            &asset,
            &management_actions,
            &widget_families,
            &text_bindings,
        )
        .expect("omitting explicit action ids should still compile the widget");
        let catalog = ui_surfaces
            .widgets(MANAGEMENT_PANEL_BUILD)
            .expect("compiled build panel should expose widgets")
            .first()
            .and_then(ManagementPanelWidgetDescriptor::action_catalog)
            .expect("compiled widget should remain an action catalog");
        let expected = management_actions
            .actions_for_kind(MANAGEMENT_ACTION_KIND_BUILD)
            .map(|action| action.id.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            catalog
                .actions
                .iter()
                .map(|action| action.id.clone())
                .collect::<Vec<_>>(),
            expected
        );
        let registry = compile_test_management_panel_registry(
            asset,
            &controls,
            &management_actions,
            &widget_families,
            &text_bindings,
        )
        .expect("compiled panels should still index derived actions");
        for action in &catalog.actions {
            assert_eq!(registry.action(&action.id), Some(action));
        }
    }

    #[test]
    fn management_panel_registry_rejects_nested_chrome_only_widget_families() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                "build",
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_body",
                        family_id: "container",
                        payload: (
                            layout: (),
                            children: [
                                (
                                    widget_id: "time_controls",
                                    family_id: "time_controls",
                                ),
                            ],
                        ),
                    )
                    "#,
                )],
            )],
            panels: vec![ManagementPanelAsset {
                id: "build".to_string(),
                title: "Build".to_string(),
                launcher_label: "Build\n[B]".to_string(),
                hotkey: "B".to_string(),
                surface_id: "build".to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: "build".into(),
                family: MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS.into(),
                widget: "time_controls".into(),
                message:
                    "chrome-only widget family `time_controls` is not permitted in management panels"
                        .into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_cross_panel_duplicate_action_ids() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let first_build_action = management_actions
            .actions()
            .iter()
            .find(|a| a.kind_id == MANAGEMENT_ACTION_KIND_BUILD)
            .expect("test requires at least one build action");
        let authored_target_id = first_build_action.target_id.clone();
        let expected_full_id = first_build_action.id.clone();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![
                overlay_surface(
                    MANAGEMENT_PANEL_BUILD,
                    240.0,
                    vec![authored_widget(&format!(
                        r#"
                        (
                            widget_id: "build_catalog",
                            family_id: "action_catalog",
                            payload: (
                                action_kind_id: "{MANAGEMENT_ACTION_KIND_BUILD}",
                                actions: ["{authored_target_id}"],
                            ),
                        )
                        "#
                    ))],
                ),
                overlay_surface(
                    MANAGEMENT_PANEL_TECH,
                    240.0,
                    vec![authored_widget(&format!(
                        r#"
                        (
                            widget_id: "build_catalog",
                            family_id: "action_catalog",
                            payload: (
                                action_kind_id: "{MANAGEMENT_ACTION_KIND_BUILD}",
                                actions: ["{authored_target_id}"],
                            ),
                        )
                        "#
                    ))],
                ),
            ],
            panels: vec![
                management_panel(
                    MANAGEMENT_PANEL_BUILD,
                    "Build",
                    "Build\n[B]",
                    MANAGEMENT_PANEL_BUILD,
                ),
                management_panel(
                    MANAGEMENT_PANEL_TECH,
                    "Tech",
                    "Tech\n[T]",
                    MANAGEMENT_PANEL_TECH,
                ),
            ],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::DuplicateActionId {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                panel_id: MANAGEMENT_PANEL_TECH.into(),
                action_id: expected_full_id.as_str().into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_missing_registered_widget_families() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = ManagementWidgetFamilyRegistry::default();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_body",
                        family_id: "container",
                    )
                    "#,
                )],
            )],
            panels: vec![ManagementPanelAsset {
                id: MANAGEMENT_PANEL_BUILD.to_string(),
                title: "Build".to_string(),
                launcher_label: "Build\n[B]".to_string(),
                hotkey: "B".to_string(),
                surface_id: MANAGEMENT_PANEL_BUILD.to_string(),
                header: ManagementPanelHeaderAsset::default(),
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::UnknownWidgetFamily {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: MANAGEMENT_PANEL_BUILD.into(),
                family: MANAGEMENT_WIDGET_FAMILY_CONTAINER.into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_unknown_header_title_binding_ids() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(MANAGEMENT_PANEL_TECH, 240.0, vec![])],
            panels: vec![ManagementPanelAsset {
                id: MANAGEMENT_PANEL_TECH.to_string(),
                title: "Tech".to_string(),
                launcher_label: "Tech\n[T]".to_string(),
                hotkey: "T".to_string(),
                surface_id: MANAGEMENT_PANEL_TECH.to_string(),
                header: ManagementPanelHeaderAsset {
                    title_binding: Some("missing_binding".to_string()),
                },
            }],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                panel_id: MANAGEMENT_PANEL_TECH.into(),
                message: "unknown header title binding `missing_binding`".into(),
            })
        );
    }

    #[test]
    fn management_panel_registry_rejects_unknown_surface_ids() {
        let controls = authored_controls();
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let asset = ManagementPanelRegistryAsset {
            surfaces: vec![],
            panels: vec![management_panel(
                MANAGEMENT_PANEL_BUILD,
                "Build",
                "Build\n[B]",
                "missing_surface",
            )],
        };

        assert_eq!(
            compile_test_management_panel_registry(
                asset,
                &controls,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::UnknownSurfaceId {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                owner: MANAGEMENT_PANEL_BUILD.into(),
                surface_id: "missing_surface".into(),
            })
        );
    }

    #[test]
    fn ui_surface_catalog_rejects_duplicate_surface_ids() {
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let chrome = HudChromeRegistryAsset {
            shell_slots: vec![],
            surfaces: vec![chrome_surface(HUD_SURFACE_SUMMARY_PANEL, vec![])],
        };
        let panels = ManagementPanelRegistryAsset {
            surfaces: vec![chrome_surface(HUD_SURFACE_SUMMARY_PANEL, vec![])],
            panels: vec![],
        };

        assert_eq!(
            compile_ui_surface_catalog(
                chrome,
                &panels,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::DuplicateSurfaceId {
                original_asset_path: HUD_CHROME_ASSET_PATH.into(),
                duplicate_asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: HUD_SURFACE_SUMMARY_PANEL.into(),
            })
        );
    }

    #[test]
    fn required_hud_surface_validation_rejects_missing_required_surface_directly() {
        assert_eq!(
            validate_required_hud_surfaces(&[
                UiSurfaceDefinition {
                    surface_id: HUD_SURFACE_SUMMARY_PANEL.into(),
                    overlay_height: None,
                    widgets: vec![],
                },
                UiSurfaceDefinition {
                    surface_id: HUD_SURFACE_SEASON_PANEL.into(),
                    overlay_height: None,
                    widgets: vec![],
                },
                UiSurfaceDefinition {
                    surface_id: HUD_SURFACE_TIME_PANEL.into(),
                    overlay_height: None,
                    widgets: vec![],
                },
                UiSurfaceDefinition {
                    surface_id: HUD_SURFACE_SUMMARY_FOOTER_PANEL.into(),
                    overlay_height: None,
                    widgets: vec![],
                },
                UiSurfaceDefinition {
                    surface_id: HUD_SURFACE_MANAGEMENT_LAUNCHER.into(),
                    overlay_height: None,
                    widgets: vec![],
                },
            ]),
            Err(ManagementPanelRegistryLoadError::UnknownSurfaceId {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                owner: HUD_CHROME_ASSET_PATH.into(),
                surface_id: HUD_SURFACE_INSPECTION_PANEL.into(),
            })
        );
    }

    #[test]
    fn ui_surface_catalog_rejects_duplicate_hud_shell_slot_assignments() {
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let chrome = HudChromeRegistryAsset {
            shell_slots: vec![
                HudShellSlotAsset {
                    slot: HudShellSlotId::Summary,
                    surface_id: HUD_SURFACE_SUMMARY_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::Summary,
                    surface_id: HUD_SURFACE_SEASON_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::Season,
                    surface_id: HUD_SURFACE_SEASON_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::Time,
                    surface_id: HUD_SURFACE_TIME_PANEL.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::ManagementLauncher,
                    surface_id: HUD_SURFACE_MANAGEMENT_LAUNCHER.into(),
                },
                HudShellSlotAsset {
                    slot: HudShellSlotId::Inspection,
                    surface_id: HUD_SURFACE_INSPECTION_PANEL.into(),
                },
            ],
            surfaces: required_hud_surface_catalog_asset().surfaces,
        };
        let panels = ManagementPanelRegistryAsset {
            surfaces: vec![],
            panels: vec![],
        };

        assert_eq!(
            compile_ui_surface_catalog(
                chrome,
                &panels,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::DuplicateHudShellSlot {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                slot: "summary".into(),
            })
        );
    }

    #[test]
    fn ui_surface_catalog_rejects_unknown_hud_shell_slot_surface_ids() {
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let mut chrome = required_hud_surface_catalog_asset();
        chrome.shell_slots[0].surface_id = "missing_surface".into();
        let panels = ManagementPanelRegistryAsset {
            surfaces: vec![],
            panels: vec![],
        };

        assert_eq!(
            compile_ui_surface_catalog(
                chrome,
                &panels,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::UnknownSurfaceId {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                owner: "hud shell slot `summary`".into(),
                surface_id: "missing_surface".into(),
            })
        );
    }

    #[test]
    fn ui_surface_catalog_rejects_missing_required_hud_shell_slots() {
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let mut chrome = required_hud_surface_catalog_asset();
        chrome
            .shell_slots
            .retain(|slot| slot.slot != HudShellSlotId::Inspection);
        let panels = ManagementPanelRegistryAsset {
            surfaces: vec![],
            panels: vec![],
        };

        assert_eq!(
            compile_ui_surface_catalog(
                chrome,
                &panels,
                &management_actions,
                &widget_families,
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::MissingHudShellSlot {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                slot: "inspection".into(),
            })
        );
    }

    #[test]
    fn panel_header_compilation_rejects_unknown_title_bindings_directly() {
        let text_bindings = built_in_text_bindings();

        assert_eq!(
            compile_management_panel_header(
                MANAGEMENT_PANEL_ASSET_PATH,
                MANAGEMENT_PANEL_TECH,
                ManagementPanelHeaderAsset {
                    title_binding: Some("missing_binding".into()),
                },
                &text_bindings,
            ),
            Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                panel_id: MANAGEMENT_PANEL_TECH.into(),
                message: "unknown header title binding `missing_binding`".into(),
            })
        );
    }

    #[test]
    fn action_index_builder_collects_nested_catalog_actions_directly() {
        let management_actions = crate::prelude::test_management_action_registry();
        let widget_families = built_in_widget_families();
        let text_bindings = built_in_text_bindings();
        let panels = ManagementPanelRegistryAsset {
            surfaces: vec![overlay_surface(
                MANAGEMENT_PANEL_BUILD,
                240.0,
                vec![authored_widget(
                    r#"
                    (
                        widget_id: "build_body",
                        family_id: "container",
                        payload: (
                            layout: (),
                            children: [
                                (
                                    widget_id: "build_catalog",
                                    family_id: "action_catalog",
                                    payload: (
                                        action_kind_id: "build",
                                    ),
                                ),
                            ],
                        ),
                    )
                    "#,
                )],
            )],
            panels: vec![],
        };
        let ui_surfaces = compile_ui_surface_catalog(
            required_hud_surface_catalog_asset(),
            &panels,
            &management_actions,
            &widget_families,
            &text_bindings,
        )
        .expect("nested action catalog widgets should compile for direct indexing tests");
        let widgets = ui_surfaces
            .widgets(MANAGEMENT_PANEL_BUILD)
            .expect("compiled surface should expose nested widgets");
        let mut all_action_ids = HashSet::new();
        let mut actions_by_id = HashMap::new();

        record_management_surface_action_ids(
            MANAGEMENT_PANEL_BUILD,
            widgets,
            &mut all_action_ids,
            &mut actions_by_id,
        )
        .expect("direct action-index pass should collect nested catalog actions");

        let mut indexed_ids = actions_by_id.keys().cloned().collect::<Vec<_>>();
        indexed_ids.sort();
        let mut expected_ids = management_actions
            .actions_for_kind(MANAGEMENT_ACTION_KIND_BUILD)
            .map(|action| action.id.clone())
            .collect::<Vec<_>>();
        expected_ids.sort();

        assert_eq!(all_action_ids.len(), actions_by_id.len());
        assert_eq!(indexed_ids, expected_ids);
    }

    #[test]
    fn management_panel_registry_all_authored_widgets_load_successfully() {
        let authored_data = crate::gameplay::ui::authored_data::test_ui_authored_data();
        let registry = authored_data.management_panels;
        let ui_surfaces = authored_data.ui_surfaces;
        let mut widget_ids = Vec::new();
        for panel in registry.panels() {
            collect_widget_ids(
                ui_surfaces
                    .widgets(&panel.surface_id)
                    .expect("authored management panels should resolve their compiled surfaces"),
                &mut widget_ids,
            );
        }
        let expected = [
            "build_body",
            "build_status_text",
            "build_catalog",
            "tech_body",
            "unlock_status_text",
            "unlock_catalog",
            "priorities_body",
            "priority_summary_text",
            "priority_adjustments",
            "targets_body",
            "target_summary_document",
            "target_adjustments",
        ];
        for widget_id in expected {
            assert!(
                widget_ids.contains(&widget_id),
                "authored management panels should include widget `{widget_id}`"
            );
        }
    }

    fn collect_widget_ids<'a>(
        widgets: &'a [ManagementPanelWidgetDescriptor],
        widget_ids: &mut Vec<&'a str>,
    ) {
        for widget in widgets {
            widget_ids.push(widget.widget_id.as_str());
            collect_widget_ids(widget.children(), widget_ids);
        }
    }
}
