mod asset;
mod registry;

pub use asset::*;
pub use registry::*;

#[cfg(test)]
mod tests {
    use crate::gameplay::economy::test_resource_catalog;
    use crate::gameplay::ui::authored_data::test_ui_authored_data;

    use super::*;

    #[test]
    fn resource_icon_registry_loads_authored_defaults_from_assets() {
        let catalog = test_resource_catalog();
        let icons = test_ui_authored_data().resource_icons;

        assert_eq!(
            icons.placeholder().image_path.as_ref(),
            "icons/resources/placeholder.png"
        );
        assert_eq!(icons.placeholder().profile.as_ref(), "resource_placeholder");

        let raw_fish = catalog.resolve("raw_fish").unwrap();
        let resolved = icons.resolve(raw_fish, &catalog);

        assert!(!resolved.is_placeholder());
        assert_eq!(resolved.image_path(), "icons/resources/raw_fish.png");
    }

    #[test]
    fn resource_text_fallback_policy_uses_catalog_labels() {
        let catalog = test_resource_catalog();
        let harpoon = catalog
            .resolve("wooden_harpoon")
            .expect("test resource catalog should include the harpoon");

        assert_eq!(
            ResourceTextFallbackPolicy::SummaryLabel.text(harpoon, &catalog),
            "Harpoons"
        );
        assert_eq!(
            ResourceTextFallbackPolicy::CompactLabel.text(harpoon, &catalog),
            "Harpoon"
        );
        assert_eq!(
            ResourceTextFallbackPolicy::Label.text(harpoon, &catalog),
            "Wooden Harpoon"
        );
    }
}
