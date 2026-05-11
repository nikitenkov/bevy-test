use super::collection::{
    AutonomyForestLifecycleStock, AutonomyStepState, settlement_completed_job_kind,
    settlement_completed_recipe, settlement_owned_resource_amount,
};
use super::*;
use crate::gameplay::testing::autonomy::trace::AutonomyFieldState;
use crate::gameplay::world::ForestLifecycleStage;

pub fn collect_autonomy_signals(
    world: &mut World,
    settlement: Entity,
    step_state: &AutonomyStepState,
    ready_food_owned: u32,
    catalog_ids: &AutonomyCatalogIds,
) -> BTreeSet<AutonomySignal> {
    let (harpoons_owned, knives_owned, spears_owned) =
        collect_tool_ownership(world, settlement, catalog_ids);
    let mut signals = BTreeSet::new();

    if world
        .query_filtered::<&Building, With<Building>>()
        .iter(world)
        .any(|building| {
            building.content_id()
                == &crate::gameplay::construction::prelude::BuildingContentId::from("campfire")
        })
    {
        signals.insert(AutonomySignal::CampfireBuilt);
    }
    if ready_food_owned > 0 {
        signals.insert(AutonomySignal::ReadyFoodInStorage);
    }
    if harpoons_owned > 0
        || settlement_completed_recipe(world, settlement, catalog_ids.craft_wooden_harpoon)
    {
        signals.insert(AutonomySignal::HarpoonAvailable);
    }
    if knives_owned > 0
        || settlement_completed_recipe(world, settlement, catalog_ids.craft_primitive_knife)
    {
        signals.insert(AutonomySignal::KnifeAvailable);
    }
    if spears_owned > 0
        || settlement_completed_recipe(world, settlement, catalog_ids.craft_wooden_spear)
    {
        signals.insert(AutonomySignal::SpearAvailable);
    }
    if [
        catalog_ids.cook_fish,
        catalog_ids.cook_meat,
        catalog_ids.dry_fish,
        catalog_ids.dry_meat,
    ]
    .into_iter()
    .any(|recipe| settlement_completed_recipe(world, settlement, recipe))
    {
        signals.insert(AutonomySignal::FoodRecipeCompleted);
    }
    if settlement_completed_job_kind(world, settlement, JobKind::Hunt)
        || world
            .query_filtered::<Entity, With<Carcass>>()
            .iter(world)
            .next()
            .is_some()
    {
        signals.insert(AutonomySignal::HuntCompleted);
    }
    if step_state.active_job_counts.iter().any(|count| {
        matches!(
            count.kind.work_category(),
            WorkCategory::Gathering | WorkCategory::Hauling
        )
    }) {
        signals.insert(AutonomySignal::ActiveGatherOrHaulJob);
    }

    signals
}

fn collect_tool_ownership(
    world: &mut World,
    settlement: Entity,
    catalog_ids: &AutonomyCatalogIds,
) -> (u32, u32, u32) {
    (
        settlement_owned_resource_amount(world, settlement, catalog_ids.wooden_harpoon),
        settlement_owned_resource_amount(world, settlement, catalog_ids.primitive_knife),
        settlement_owned_resource_amount(world, settlement, catalog_ids.wooden_spear),
    )
}

pub fn next_idle_deficit_streak(previous_streak: u32, step_state: &AutonomyStepState) -> u32 {
    if !step_state.shortages.is_empty()
        && step_state.non_terminal_jobs == 0
        && step_state.busy_workers == 0
    {
        previous_streak + 1
    } else {
        0
    }
}

pub fn record_food_source_signals(
    signals: &mut BTreeSet<AutonomySignal>,
    previous: &BTreeMap<Entity, AutonomyRenewableFoodStock>,
    current: &BTreeMap<Entity, AutonomyRenewableFoodStock>,
) {
    for (entity, current_stock) in current {
        let Some(previous_stock) = previous.get(entity) else {
            continue;
        };
        if current_stock.remaining < previous_stock.remaining {
            signals.insert(AutonomySignal::RenewableFoodHarvested);
        }
        if current_stock.remaining > previous_stock.remaining {
            signals.insert(AutonomySignal::RenewableFoodRegrew);
        }
    }
}

pub fn record_hunt_signals(
    signals: &mut BTreeSet<AutonomySignal>,
    previous: &BTreeSet<Entity>,
    current: &BTreeSet<Entity>,
) {
    if previous.iter().any(|entity| !current.contains(entity)) {
        signals.insert(AutonomySignal::HuntCompleted);
    }
}

pub fn record_stone_pressure_signals(
    signals: &mut BTreeSet<AutonomySignal>,
    baseline: &BTreeMap<Entity, AutonomyPressureNodeStock>,
    current: &BTreeMap<Entity, AutonomyPressureNodeStock>,
) {
    if stone_pressure_nodes_reached(baseline, current) > 0 {
        signals.insert(AutonomySignal::StonePressureReached);
    }
}

pub fn record_forest_lifecycle_signals(
    signals: &mut BTreeSet<AutonomySignal>,
    previous: &BTreeMap<String, AutonomyForestLifecycleStock>,
    current: &BTreeMap<String, AutonomyForestLifecycleStock>,
) {
    for (label, previous_state) in previous {
        let current_state = current.get(label);
        if forest_lifecycle_slot_is_stable_mature(Some(previous_state))
            && forest_lifecycle_slot_is_recovering(current_state)
        {
            signals.insert(AutonomySignal::ForestLifecycleRecoveryStarted);
        }
        if forest_lifecycle_slot_is_recovering(Some(previous_state))
            && forest_lifecycle_slot_is_stable_mature(current_state)
        {
            signals.insert(AutonomySignal::ForestLifecycleRecovered);
        }
    }
}

pub fn record_farming_signals(
    signals: &mut BTreeSet<AutonomySignal>,
    previous_fields: &BTreeMap<Entity, AutonomyFieldState>,
    current_fields: &BTreeMap<Entity, AutonomyFieldState>,
    previous_barley_sheaf_owned: u32,
    current_barley_sheaf_owned: u32,
    previous_completed_thresh_recipe_jobs: usize,
    current_completed_thresh_recipe_jobs: usize,
) {
    for (field, current) in current_fields {
        let previous = previous_fields.get(field).cloned();

        if !previous.as_ref().is_some_and(|state| state.plowed) && current.plowed {
            signals.insert(AutonomySignal::FieldPlowed);
        }
        if !previous.as_ref().is_some_and(|state| state.sown) && current.sown {
            signals.insert(AutonomySignal::FieldSown);
        }
        if !previous
            .as_ref()
            .is_some_and(|state| state.tending_complete)
            && current.tending_complete
        {
            signals.insert(AutonomySignal::FieldTended);
        }
        if !previous.as_ref().is_some_and(|state| state.harvest_ready) && current.harvest_ready {
            signals.insert(AutonomySignal::FieldHarvestReady);
        }
        if !previous.as_ref().is_some_and(|state| state.harvested) && current.harvested {
            signals.insert(AutonomySignal::FieldHarvested);
        }
    }

    if current_barley_sheaf_owned > previous_barley_sheaf_owned {
        signals.insert(AutonomySignal::FieldSheavesStored);
        signals.insert(AutonomySignal::RenewableFoodHarvested);
    }
    if current_completed_thresh_recipe_jobs > previous_completed_thresh_recipe_jobs {
        signals.insert(AutonomySignal::GrainThreshed);
    }
}

fn forest_lifecycle_slot_is_stable_mature(state: Option<&AutonomyForestLifecycleStock>) -> bool {
    state.is_some_and(|state| {
        state.stage == Some(ForestLifecycleStage::Mature) && state.pending_transition.is_none()
    })
}

fn forest_lifecycle_slot_is_recovering(state: Option<&AutonomyForestLifecycleStock>) -> bool {
    state.is_some_and(|state| {
        matches!(
            state.stage,
            Some(ForestLifecycleStage::Stump | ForestLifecycleStage::Sapling)
        ) || state.pending_transition.is_some()
    })
}

pub fn stone_pressure_nodes_reached(
    baseline: &BTreeMap<Entity, AutonomyPressureNodeStock>,
    current: &BTreeMap<Entity, AutonomyPressureNodeStock>,
) -> usize {
    current
        .iter()
        .filter(|(entity, current_stock)| {
            baseline
                .get(entity)
                .is_some_and(|baseline_stock| current_stock.remaining < baseline_stock.remaining)
        })
        .count()
}

pub fn reservation_churn_counts(
    previous: &BTreeSet<Entity>,
    current: &BTreeSet<Entity>,
) -> (usize, usize) {
    let created = current.difference(previous).count();
    let released = previous.difference(current).count();
    (created, released)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::farming::FieldLifecycleStage;

    fn field_state(stage: FieldLifecycleStage) -> AutonomyFieldState {
        AutonomyFieldState {
            label: String::from("Probe Field"),
            stage,
            total_cells: 6,
            plowed_cells: u32::from(stage != FieldLifecycleStage::Fallow) * 6,
            prepared_cells: u32::from(stage == FieldLifecycleStage::Prepared) * 6,
            sown_cells: u32::from(matches!(
                stage,
                FieldLifecycleStage::Sown
                    | FieldLifecycleStage::Growing
                    | FieldLifecycleStage::Harvestable
                    | FieldLifecycleStage::Harvested
            )) * 6,
            tending_complete_cells: u32::from(matches!(
                stage,
                FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
            )) * 6,
            harvestable_cells: u32::from(matches!(
                stage,
                FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
            )) * 6,
            harvested_cells: u32::from(stage == FieldLifecycleStage::Harvested) * 6,
            plowed: stage != FieldLifecycleStage::Fallow,
            sown: matches!(
                stage,
                FieldLifecycleStage::Sown
                    | FieldLifecycleStage::Growing
                    | FieldLifecycleStage::Harvestable
                    | FieldLifecycleStage::Harvested
            ),
            harvest_ready: matches!(
                stage,
                FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
            ),
            tending_complete: matches!(
                stage,
                FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
            ),
            harvested: stage == FieldLifecycleStage::Harvested,
        }
    }

    #[test]
    fn forest_lifecycle_signals_detect_recovery_start_and_completion() {
        let previous = BTreeMap::from([(
            String::from("Apple Tree (30, 16)"),
            AutonomyForestLifecycleStock {
                label: String::from("Apple Tree (30, 16)"),
                stage: Some(ForestLifecycleStage::Mature),
                pending_transition: None,
            },
        )]);
        let recovering = BTreeMap::from([(
            String::from("Apple Tree (30, 16)"),
            AutonomyForestLifecycleStock {
                label: String::from("Apple Tree (30, 16)"),
                stage: Some(ForestLifecycleStage::Stump),
                pending_transition: Some(ForestLifecycleStage::Sapling),
            },
        )]);
        let recovered = BTreeMap::from([(
            String::from("Apple Tree (30, 16)"),
            AutonomyForestLifecycleStock {
                label: String::from("Apple Tree (30, 16)"),
                stage: Some(ForestLifecycleStage::Mature),
                pending_transition: None,
            },
        )]);

        let mut start_signals = BTreeSet::new();
        record_forest_lifecycle_signals(&mut start_signals, &previous, &recovering);
        assert!(start_signals.contains(&AutonomySignal::ForestLifecycleRecoveryStarted));

        let mut recovered_signals = BTreeSet::new();
        record_forest_lifecycle_signals(&mut recovered_signals, &recovering, &recovered);
        assert!(recovered_signals.contains(&AutonomySignal::ForestLifecycleRecovered));
    }

    #[test]
    fn farming_signals_detect_stage_crossings_and_storage_progress() {
        let field = Entity::from_bits(7);
        let previous = BTreeMap::from([(field, field_state(FieldLifecycleStage::Fallow))]);
        let current = BTreeMap::from([(field, field_state(FieldLifecycleStage::Harvested))]);

        let mut signals = BTreeSet::new();
        record_farming_signals(&mut signals, &previous, &current, 0, 24, 0, 1);

        assert!(signals.contains(&AutonomySignal::FieldPlowed));
        assert!(signals.contains(&AutonomySignal::FieldSown));
        assert!(signals.contains(&AutonomySignal::FieldTended));
        assert!(signals.contains(&AutonomySignal::FieldHarvestReady));
        assert!(signals.contains(&AutonomySignal::FieldHarvested));
        assert!(signals.contains(&AutonomySignal::FieldSheavesStored));
        assert!(signals.contains(&AutonomySignal::GrainThreshed));
    }
}
