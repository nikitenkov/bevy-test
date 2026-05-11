// Intentionally import the diagnostics family vocabulary from the parent module.

use super::*;
#[cfg(test)]
use crate::gameplay::read_model::diagnostics::{
    BuildCardLockedState, BuildCardState, BuildCardView, UnlockCardPosture, UnlockCardState,
    UnlockCardView, collect_unlock_payload_view,
};
#[cfg(test)]
use crate::prelude::RecipeCatalog;

#[cfg(test)]
pub fn collect_unlock_card_view(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: Option<&crate::gameplay::construction::prelude::ConstructionCatalog>,
    definition: &UnlockDefinition,
    posture: UnlockCardPosture,
) -> UnlockCardView {
    let payload = collect_unlock_payload_view(recipe_catalog, construction_catalog, definition);
    let state = match posture {
        UnlockCardPosture::Blocked => UnlockCardState::Blocked {
            prerequisites: unlock_prerequisites(definition),
        },
        UnlockCardPosture::Open => UnlockCardState::Open,
        UnlockCardPosture::Recommended => UnlockCardState::Recommended,
        UnlockCardPosture::Live => UnlockCardState::Live,
    };

    UnlockCardView { payload, state }
}

#[cfg(test)]
pub const fn unlock_card_posture(
    unlocked: bool,
    recommended: bool,
    available: bool,
) -> UnlockCardPosture {
    if unlocked {
        UnlockCardPosture::Live
    } else if !available {
        UnlockCardPosture::Blocked
    } else if recommended {
        UnlockCardPosture::Recommended
    } else {
        UnlockCardPosture::Open
    }
}

#[cfg(test)]
pub fn unlock_prerequisites(definition: &UnlockDefinition) -> Vec<Unlock> {
    definition.prerequisites.to_vec()
}

#[cfg(test)]
pub fn collect_build_card_view(
    building: crate::gameplay::construction::prelude::BuildingContentId,
    construction_catalog: &crate::gameplay::construction::prelude::ConstructionCatalog,
    state: BuildCardState,
) -> BuildCardView {
    BuildCardView {
        materials: construction_catalog
            .material_requirements_for_id(&building)
            .map(|requirements| requirements.costs().to_vec())
            .unwrap_or_default(),
        state,
    }
}

#[cfg(test)]
pub fn build_card_state(
    building: crate::gameplay::construction::prelude::BuildingContentId,
    construction_catalog: &crate::gameplay::construction::prelude::ConstructionCatalog,
    unlocked: bool,
    selected: bool,
) -> BuildCardState {
    if selected {
        BuildCardState::Placing
    } else if unlocked {
        BuildCardState::Ready
    } else if let Some(unlock) = construction_catalog
        .definition(&building)
        .and_then(|definition| definition.unlock.clone())
    {
        BuildCardState::Locked(BuildCardLockedState::RequiresUnlock(unlock))
    } else {
        BuildCardState::Locked(BuildCardLockedState::Unavailable)
    }
}

pub fn compact_unlock_label(unlock: impl Into<Unlock>) -> &'static str {
    unlock_compact_label(unlock)
}

pub fn resource_summary_label(resource: ResourceId, resource_catalog: &ResourceCatalog) -> &str {
    resource_catalog.summary_label(resource)
}

#[cfg(test)]
pub fn unlock_card_summary(definition: &UnlockDefinition, posture: UnlockCardPosture) -> String {
    let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let view = collect_unlock_card_view(
        &recipe_catalog,
        Some(&construction_catalog),
        definition,
        posture,
    );
    crate::gameplay::ui::diagnostics::formatting::format_unlock_card_text(&view)
}

#[cfg(test)]
pub fn build_card_summary(
    building: crate::gameplay::construction::prelude::BuildingContentId,
    state: BuildCardState,
) -> String {
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let view = collect_build_card_view(building, &construction_catalog, state);
    crate::gameplay::ui::diagnostics::formatting::format_build_card_text(
        &view,
        &crate::gameplay::economy::test_resource_catalog(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use {DURABLE_SHELTER, FOOD_PREPARATION, GRAIN_PREPARATION};

    #[test]
    fn unlock_card_posture_distinguishes_live_blocked_recommended_and_open_states() {
        assert_eq!(
            unlock_card_posture(true, true, true),
            UnlockCardPosture::Live
        );
        assert_eq!(
            unlock_card_posture(false, true, false),
            UnlockCardPosture::Blocked
        );
        assert_eq!(
            unlock_card_posture(false, true, true),
            UnlockCardPosture::Recommended
        );
        assert_eq!(
            unlock_card_posture(false, false, true),
            UnlockCardPosture::Open
        );
    }

    #[test]
    fn build_card_state_distinguishes_ready_placing_and_locked_states() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        assert_eq!(
            build_card_state(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
                &construction_catalog,
                true,
                false
            ),
            BuildCardState::Ready
        );
        assert_eq!(
            build_card_state(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
                &construction_catalog,
                true,
                true
            ),
            BuildCardState::Placing
        );
        assert_eq!(
            build_card_state(
                crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
                &construction_catalog,
                false,
                false
            ),
            BuildCardState::Locked(BuildCardLockedState::RequiresUnlock(DURABLE_SHELTER.into()))
        );
    }

    #[test]
    fn grain_preparation_unlock_copy_mentions_threshing_and_porridge() {
        let summary = unlock_card_summary(
            unlock_definition(&GRAIN_PREPARATION),
            UnlockCardPosture::Open,
        );

        assert_eq!(summary, "Adds Thresh Barley (Hand), Barley Porridge (Open)");
    }

    #[test]
    fn food_preparation_unlock_copy_stays_independent_of_grain_processing() {
        let summary = unlock_card_summary(
            unlock_definition(&FOOD_PREPARATION),
            UnlockCardPosture::Open,
        );

        assert_eq!(summary, "Adds Campfire + Cook Fish, Cook Meat (Open)");
    }
}
