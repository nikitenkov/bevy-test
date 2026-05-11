use super::shared::{format_material_costs, format_unlock_payload, format_unlock_prerequisites};
use super::*;

pub fn format_unlock_card_text(view: &UnlockCardView) -> String {
    match &view.state {
        UnlockCardState::Blocked { prerequisites } => {
            format!(
                "{} ({})",
                format_unlock_payload(&view.payload),
                format_unlock_prerequisites(prerequisites)
            )
        }
        UnlockCardState::Open => {
            format!("{} (Open)", format_unlock_payload(&view.payload))
        }
        UnlockCardState::Recommended => {
            format!("{} (First)", format_unlock_payload(&view.payload))
        }
        UnlockCardState::Live => {
            format!("{} (Live)", format_unlock_payload(&view.payload))
        }
    }
}

pub fn format_build_card_text(view: &BuildCardView, resource_catalog: &ResourceCatalog) -> String {
    let materials = format_material_costs(&view.materials, resource_catalog);
    match &view.state {
        BuildCardState::Locked(BuildCardLockedState::RequiresUnlock(unlock)) => {
            format!(
                "Needs {} ({materials})",
                compact_unlock_label(unlock.clone())
            )
        }
        BuildCardState::Locked(BuildCardLockedState::Unavailable) => {
            format!("Locked ({materials})")
        }
        BuildCardState::Ready => format!("Ready ({materials})"),
        BuildCardState::Placing => format!("Placing ({materials})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn materials() -> Vec<MaterialCost> {
        vec![
            MaterialCost::new(test_id("sticks"), 12),
            MaterialCost::new(test_id("stone"), 8),
        ]
    }

    #[test]
    fn format_build_card_text_covers_build_card_states() {
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        for (state, expected) in [
            (
                BuildCardState::Locked(BuildCardLockedState::RequiresUnlock(
                    FOOD_PREPARATION.into(),
                )),
                "Needs Food Prep (12 Sticks, 8 Stone)",
            ),
            (
                BuildCardState::Locked(BuildCardLockedState::Unavailable),
                "Locked (12 Sticks, 8 Stone)",
            ),
            (BuildCardState::Ready, "Ready (12 Sticks, 8 Stone)"),
            (BuildCardState::Placing, "Placing (12 Sticks, 8 Stone)"),
        ] {
            let view = BuildCardView {
                materials: materials(),
                state,
            };
            assert_eq!(format_build_card_text(&view, &resource_catalog), expected);
        }
    }

    #[test]
    fn format_unlock_card_text_uses_pre_resolved_payload_labels() {
        let view = UnlockCardView {
            payload: UnlockPayloadView {
                buildings: vec!["missing building content `mystery_hut`".to_string()],
                recipes: Vec::new(),
            },
            state: UnlockCardState::Open,
        };

        assert_eq!(
            format_unlock_card_text(&view),
            "Adds missing building content `mystery_hut` (Open)"
        );
    }
}
