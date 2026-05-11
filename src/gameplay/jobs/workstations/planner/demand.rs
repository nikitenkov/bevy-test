use super::*;
pub use crate::gameplay::jobs::demand::derive_target_deficits;

pub fn collect_workstation_recipe_demands(
    recipe_catalog: &RecipeCatalog,
    building_kind: impl std::borrow::Borrow<BuildingContentId>,
    context: RecipeDemandContext<'_>,
) -> Vec<WorkstationRecipeDemand<'static>> {
    let building_kind = building_kind.borrow().clone();
    let mut demands: Vec<_> = unlocked_workstation_recipes(
        recipe_catalog,
        context.construction_catalog,
        &building_kind,
        context.unlock_state,
    )
    .filter(|(recipe_key, _)| !context.portable_routing.is_fully_portable(*recipe_key))
    .filter_map(|(recipe_key, recipe)| {
        let (target_deficit, remaining_runs, coverage_owned, coverage_target) = {
            let chain_runs =
                recipe_chain_runs(context.food_demand, context.seed_demand, recipe_key);
            if chain_runs > 0 {
                let (coverage_owned, coverage_target) =
                    recipe_chain_coverage(recipe_key, context.food_demand, context.seed_demand)
                        .or_else(|| {
                            recipe_output_coverage(
                                recipe,
                                context.summary,
                                context.resource_targets,
                            )
                        })
                        .unwrap_or((0, chain_runs.max(1)));
                (
                    chain_runs,
                    chain_runs.saturating_sub(
                        context
                            .portable_routing
                            .opportunistic_carried_runs(recipe_key),
                    ),
                    coverage_owned,
                    coverage_target,
                )
            } else {
                let target_deficit = recipe_target_deficit(recipe, context.target_deficits);
                let remaining_runs = recipe_batches_needed(recipe, context.target_deficits)
                    .saturating_sub(
                        context
                            .portable_routing
                            .opportunistic_carried_runs(recipe_key),
                    );
                let (coverage_owned, coverage_target) =
                    recipe_output_coverage(recipe, context.summary, context.resource_targets)?;
                (
                    target_deficit,
                    remaining_runs,
                    coverage_owned,
                    coverage_target,
                )
            }
        };
        (target_deficit > 0 && remaining_runs > 0).then_some(WorkstationRecipeDemand {
            recipe_key,
            recipe,
            target_deficit,
            remaining_runs,
            coverage_owned,
            coverage_target,
        })
    })
    .collect();
    sort_recipe_demands_by_coverage(&mut demands);
    demands
}

pub fn collect_portable_recipe_demands(
    recipe_catalog: &RecipeCatalog,
    context: PortableRecipeDemandContext<'_>,
) -> Vec<WorkstationRecipeDemand<'static>> {
    let mut demands: Vec<_> = unlocked_portable_recipes(recipe_catalog, context.unlock_state)
        .filter(|(recipe_key, _)| context.portable_routing.is_fully_portable(*recipe_key))
        .filter_map(|(recipe_key, recipe)| {
            let chain_driven_runs =
                recipe_chain_runs(context.food_demand, context.seed_demand, recipe_key);
            let (target_deficit, remaining_runs, coverage_owned, coverage_target) =
                if chain_driven_runs > 0 {
                    let (coverage_owned, coverage_target) =
                        recipe_chain_coverage(recipe_key, context.food_demand, context.seed_demand)
                            .or_else(|| {
                                recipe_output_coverage(
                                    recipe,
                                    context.summary,
                                    context.resource_targets,
                                )
                            })
                            .unwrap_or((0, chain_driven_runs.max(1)));
                    (
                        chain_driven_runs,
                        chain_driven_runs,
                        coverage_owned,
                        coverage_target,
                    )
                } else {
                    let target_deficit = recipe_target_deficit(recipe, context.target_deficits);
                    let remaining_runs = recipe_batches_needed(recipe, context.target_deficits);
                    let (coverage_owned, coverage_target) =
                        recipe_output_coverage(recipe, context.summary, context.resource_targets)?;
                    (
                        target_deficit,
                        remaining_runs,
                        coverage_owned,
                        coverage_target,
                    )
                };
            (target_deficit > 0 && remaining_runs > 0).then_some(WorkstationRecipeDemand {
                recipe_key,
                recipe,
                target_deficit,
                remaining_runs,
                coverage_owned,
                coverage_target,
            })
        })
        .collect();
    sort_recipe_demands_by_coverage(&mut demands);
    demands
}

pub fn collect_opportunistic_carried_portable_demands(
    recipe_catalog: &RecipeCatalog,
    context: PortableRecipeDemandContext<'_>,
) -> Vec<TargetedPortableRecipeDemand<'static>> {
    let recipe_demands: Vec<(RecipeId, WorkstationRecipeDemand<'static>)> =
        unlocked_portable_recipes(recipe_catalog, context.unlock_state)
            .filter(|(recipe_key, _)| !context.portable_routing.is_fully_portable(*recipe_key))
            .filter_map(|(recipe_key, recipe)| {
                let target_deficit = recipe_planning_target_deficit(
                    recipe_key,
                    recipe,
                    context.target_deficits,
                    context.food_demand,
                    context.seed_demand,
                );
                let remaining_runs = context
                    .portable_routing
                    .opportunistic_carried_runs(recipe_key);
                let (coverage_owned, coverage_target) =
                    recipe_chain_coverage(recipe_key, context.food_demand, context.seed_demand)
                        .or_else(|| {
                            recipe_output_coverage(
                                recipe,
                                context.summary,
                                context.resource_targets,
                            )
                        })?;
                (target_deficit > 0 && remaining_runs > 0).then_some((
                    recipe_key,
                    WorkstationRecipeDemand {
                        recipe_key,
                        recipe,
                        target_deficit,
                        remaining_runs,
                        coverage_owned,
                        coverage_target,
                    },
                ))
            })
            .collect();

    let mut demands = Vec::new();
    for (recipe_key, recipe_demand) in recipe_demands {
        let mut targeted_runs: Vec<_> = context
            .portable_routing
            .targeted_carried_runs_for(recipe_key)
            .collect();
        targeted_runs.sort_by_key(|run| run.worker.index());
        for run in targeted_runs {
            demands.push(TargetedPortableRecipeDemand {
                worker: run.worker,
                demand: WorkstationRecipeDemand {
                    remaining_runs: run.runs,
                    ..recipe_demand
                },
            });
        }
    }

    demands
}

#[cfg(test)]
mod tests {
    use super::super::test_harness::{
        buffers_with, capacity, pooled_amounts_with, primitive_crafting_unlocks, summary_with,
        targets_with,
    };
    use super::*;

    use crate::gameplay::crafting::{
        COOK_BARLEY_PORRIDGE, COOK_FISH, COOK_MEAT, CRAFT_WOODEN_HARPOON, DRY_FISH, DRY_MEAT,
    };

    fn food_preparation_unlocks() -> SettlementUnlockState {
        let mut unlocks = SettlementUnlockState::default();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        unlocks
    }

    fn grain_preparation_unlocks() -> SettlementUnlockState {
        let mut unlocks = food_preparation_unlocks();
        assert!(apply_unlock(&mut unlocks, GRAIN_PREPARATION));
        unlocks
    }

    fn authored_food_demand(
        summary: &SettlementStorageSummary,
        targets: &SettlementResourceTargets,
        living_population: u32,
    ) -> crate::gameplay::jobs::demand::FoodDemandSnapshot {
        authored_food_demand_with_context(
            summary,
            targets,
            living_population,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext::default(),
        )
    }

    fn authored_food_demand_with_context(
        summary: &SettlementStorageSummary,
        targets: &SettlementResourceTargets,
        living_population: u32,
        projection: crate::gameplay::jobs::demand::FoodDemandProjectionContext<'_>,
    ) -> crate::gameplay::jobs::demand::FoodDemandSnapshot {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let recipe_catalog = test_recipe_catalog();
        crate::gameplay::jobs::demand::build_food_demand_snapshot_with_context(
            summary,
            targets,
            living_population,
            crate::gameplay::jobs::demand::FoodDemandBuildContext {
                economy_policy: &economy_policy,
                resource_catalog: &resource_catalog,
                presentation_catalog: &ResourcePresentationCatalog::from_resource_catalog(
                    &resource_catalog,
                ),
                recipe_catalog: &recipe_catalog,
                projection,
            },
        )
    }

    fn built_workstations(
        entries: &[&str],
    ) -> Vec<crate::gameplay::construction::prelude::BuildingContentId> {
        entries
            .iter()
            .map(|entry| crate::gameplay::construction::prelude::BuildingContentId::from(*entry))
            .collect()
    }

    fn workstation_demands_for(
        recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
        building_kind: &str,
        unlock_state: &SettlementUnlockState,
        summary: &SettlementStorageSummary,
        targets: &SettlementResourceTargets,
        food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    ) -> Vec<WorkstationRecipeDemand<'static>> {
        let seed_demand = crate::gameplay::jobs::demand::SeedDemandSnapshot::default();
        let target_deficits: BTreeMap<_, _> = derive_target_deficits(summary, targets)
            .into_iter()
            .collect();
        collect_workstation_recipe_demands(
            recipe_catalog,
            &crate::gameplay::construction::prelude::BuildingContentId::from(building_kind),
            RecipeDemandContext {
                construction_catalog,
                unlock_state,
                summary,
                resource_targets: targets,
                target_deficits: &target_deficits,
                food_demand,
                seed_demand: &seed_demand,
                portable_routing: &PortableRecipeRouting::default(),
            },
        )
    }

    fn portable_demands_for(
        recipe_catalog: &RecipeCatalog,
        unlock_state: &SettlementUnlockState,
        summary: &SettlementStorageSummary,
        targets: &SettlementResourceTargets,
        food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    ) -> Vec<WorkstationRecipeDemand<'static>> {
        let seed_demand = crate::gameplay::jobs::demand::SeedDemandSnapshot::default();
        let target_deficits: BTreeMap<_, _> = derive_target_deficits(summary, targets)
            .into_iter()
            .collect();
        let portable_routing = PortableRecipeRouting {
            fully_portable_recipes: recipe_catalog
                .entries()
                .filter(|(recipe_key, recipe)| {
                    recipe.supports_execution_context(RecipeExecutionContext::Portable)
                        && is_recipe_unlocked(recipe_catalog, unlock_state, *recipe_key)
                })
                .map(|(recipe_key, _)| recipe_key)
                .collect(),
            ..PortableRecipeRouting::default()
        };

        collect_portable_recipe_demands(
            recipe_catalog,
            PortableRecipeDemandContext {
                unlock_state,
                summary,
                resource_targets: targets,
                food_demand,
                seed_demand: &seed_demand,
                target_deficits: &target_deficits,
                portable_routing: &portable_routing,
            },
        )
    }

    fn barley_seed_demand_for_summary(
        summary: &SettlementStorageSummary,
        area: u32,
    ) -> crate::gameplay::jobs::demand::SeedDemandSnapshot {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let crop_catalog =
            crate::gameplay::farming::CropCatalog::load_from_assets(&resource_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        crate::gameplay::jobs::demand::build_seed_demand_snapshot(
            &[crate::gameplay::jobs::demand::SeedDemandFieldRow {
                crop: crate::gameplay::farming::CropId::from_authored_key("barley"),
                area,
                lifecycle_stage: crate::gameplay::farming::FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &crop_catalog,
            crate::gameplay::jobs::demand::SeedDemandChainContext {
                summary,
                food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot::default(),
                recipe_catalog: &recipe_catalog,
            },
        )
    }

    #[test]
    fn derive_target_deficits_only_reports_missing_resources() {
        let summary = summary_with(&[
            (test_id("wooden_harpoon"), 1, 0),
            (test_id("primitive_knife"), 1, 0),
        ]);
        let targets = targets_with(
            0,
            &[
                (test_id("wooden_harpoon"), 1),
                (test_id("primitive_knife"), 3),
                (test_id("stone"), 0),
            ],
        );

        let deficits = derive_target_deficits(&summary, &targets);

        assert_eq!(deficits.get(&test_id("primitive_knife")), Some(&2));
        assert_eq!(deficits.get(&test_id("wooden_harpoon")), None);
        assert_eq!(deficits.get(&test_id("stone")), None);
    }

    #[test]
    fn food_recipe_demands_split_raw_inputs_between_fresh_and_preserved_targets() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("raw_fish"), 3, 0), (test_id("raw_meat"), 2, 0)]);
        let targets = targets_with(3, &[]);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );

        assert_eq!(food_demand.recipe_runs(COOK_FISH), 3);
        assert_eq!(food_demand.recipe_runs(COOK_MEAT), 1);
        assert_eq!(food_demand.recipe_runs(DRY_FISH), 0);
        assert_eq!(food_demand.recipe_runs(DRY_MEAT), 1);
    }

    #[test]
    fn workstation_food_recipe_demands_stop_when_food_outputs_are_covered() {
        let recipe_catalog = test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let summary = summary_with(&[
            (test_id("cooked_fish"), 4, 4),
            (test_id("dried_meat"), 2, 2),
            (test_id("raw_fish"), 6, 6),
            (test_id("raw_meat"), 2, 2),
        ]);
        let targets = targets_with(3, &[]);
        let food_demand = authored_food_demand(&summary, &targets, 2);
        let unlocks = food_preparation_unlocks();

        assert_eq!(food_demand.fresh_deficit, 0);
        assert_eq!(food_demand.preserved_deficit, 0);
        assert_eq!(food_demand.survival_deficit, 0);
        assert_eq!(food_demand.recipe_runs(COOK_FISH), 0);
        assert_eq!(food_demand.recipe_runs(COOK_MEAT), 0);
        assert_eq!(food_demand.recipe_runs(DRY_FISH), 0);
        assert_eq!(food_demand.recipe_runs(DRY_MEAT), 0);

        let campfire_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "campfire",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );
        let drying_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "drying_rack",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );

        assert!(campfire_demands.is_empty());
        assert!(drying_demands.is_empty());

        let mut public_amounts =
            pooled_amounts_with(&[(test_id("raw_fish"), 6), (test_id("raw_meat"), 2)]);
        let capacity = capacity(2, 8, 8);
        let buffers = buffers_with(&[], &[]);
        let input_plan = plan_workstation_input_batches(
            &campfire_demands,
            &capacity,
            &buffers,
            &mut public_amounts,
        );
        let execution_plan =
            plan_recipe_execution_batches(&campfire_demands, &capacity, &buffers, 2);

        assert_eq!(input_plan.amount_for(COOK_FISH, test_id("raw_fish")), 0);
        assert_eq!(execution_plan.runs_for(COOK_FISH), 0);
    }

    #[test]
    fn workstation_food_recipe_demands_do_not_create_raw_input_urgency_without_inputs() {
        let recipe_catalog = test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let summary = summary_with(&[]);
        let targets = targets_with(3, &[]);
        let food_demand = authored_food_demand(&summary, &targets, 2);
        let unlocks = grain_preparation_unlocks();

        assert!(food_demand.fresh_deficit > 0);
        assert!(food_demand.preserved_deficit > 0);
        assert_eq!(food_demand.recipe_runs(COOK_FISH), 0);
        assert_eq!(food_demand.recipe_runs(COOK_MEAT), 0);
        assert_eq!(food_demand.recipe_runs(DRY_FISH), 0);
        assert_eq!(food_demand.recipe_runs(DRY_MEAT), 0);
        assert_eq!(food_demand.recipe_runs(COOK_BARLEY_PORRIDGE), 0);

        let campfire_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "campfire",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );
        let drying_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "drying_rack",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );

        assert!(campfire_demands.is_empty());
        assert!(drying_demands.is_empty());
    }

    #[test]
    fn workstation_food_recipe_demands_ignore_barley_grain_without_grain_unlock() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("barley_grain"), 6, 0)]);
        let targets = targets_with(3, &[]);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let unlocks = food_preparation_unlocks();
        let built_workstations = built_workstations(&["campfire", "drying_rack"]);
        let food_demand = authored_food_demand_with_context(
            &summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        let campfire_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "campfire",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );
        let drying_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "drying_rack",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );

        assert!(!campfire_demands.iter().any(|demand| {
            matches!(
                demand.recipe_key,
                COOK_FISH | COOK_MEAT | COOK_BARLEY_PORRIDGE
            )
        }));
        assert!(
            !drying_demands
                .iter()
                .any(|demand| { matches!(demand.recipe_key, DRY_FISH | DRY_MEAT) })
        );
    }

    #[test]
    fn workstation_food_recipe_demands_do_not_treat_sheaves_as_campfire_inputs() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("barley_sheaf"), 6, 0)]);
        let targets = targets_with(3, &[]);
        let food_demand = authored_food_demand(&summary, &targets, 2);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let unlocks = grain_preparation_unlocks();

        let campfire_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "campfire",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );

        assert!(
            !campfire_demands
                .iter()
                .any(|demand| demand.recipe_key == COOK_BARLEY_PORRIDGE),
            "expected no campfire porridge demand from sheaves alone, got {:?}",
            campfire_demands
                .iter()
                .map(|demand| (demand.recipe_key.raw(), demand.remaining_runs))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn workstation_food_recipe_demands_include_barley_porridge_once_grain_is_available() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("barley_grain"), 6, 0)]);
        let targets = targets_with(3, &[]);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let unlocks = grain_preparation_unlocks();
        let built_workstations = built_workstations(&["campfire"]);
        let food_demand = authored_food_demand_with_context(
            &summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        let campfire_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "campfire",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );

        assert!(
            campfire_demands.iter().any(|demand| {
                demand.recipe_key == COOK_BARLEY_PORRIDGE && demand.remaining_runs == 4
            }),
            "expected grain-ready campfire demand, got {:?}",
            campfire_demands
                .iter()
                .map(|demand| (demand.recipe_key.raw(), demand.remaining_runs))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn workstation_food_recipe_demands_keep_grain_as_stable_food_when_meals_are_already_covered() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[
            (test_id("cooked_fish"), 4, 4),
            (test_id("barley_grain"), 6, 0),
        ]);
        let targets = targets_with(3, &[]);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let unlocks = grain_preparation_unlocks();
        let built_workstations = built_workstations(&["campfire"]);
        let food_demand = authored_food_demand_with_context(
            &summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        assert_eq!(food_demand.direct_edible_deficit, 0);
        assert!(food_demand.stable_reserve_deficit > 0);
        assert_eq!(food_demand.recipe_runs(COOK_BARLEY_PORRIDGE), 0);

        let campfire_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "campfire",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );

        assert!(
            campfire_demands
                .iter()
                .all(|demand| demand.recipe_key != COOK_BARLEY_PORRIDGE)
        );
    }

    #[test]
    fn portable_food_recipe_demands_include_threshing_from_sheaf_pressure() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("barley_sheaf"), 6, 6)]);
        let targets = targets_with(3, &[]);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let unlocks = grain_preparation_unlocks();
        let built_workstations = built_workstations(&["campfire"]);
        let food_demand = authored_food_demand_with_context(
            &summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        let demands =
            portable_demands_for(&recipe_catalog, &unlocks, &summary, &targets, &food_demand);

        assert!(demands.iter().any(|demand| {
            demand.recipe_key == crate::gameplay::crafting::THRESH_BARLEY_SHEAVES
                && demand.target_deficit == 4
                && demand.remaining_runs == 4
        }));
    }

    #[test]
    fn portable_food_recipe_demands_require_unlock_and_available_sheaves() {
        let recipe_catalog = test_recipe_catalog();
        let targets = targets_with(3, &[]);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let built_workstations = built_workstations(&["campfire"]);

        let no_unlock_summary = summary_with(&[(test_id("barley_sheaf"), 6, 6)]);
        let no_unlock_food_demand = authored_food_demand_with_context(
            &no_unlock_summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&food_preparation_unlocks()),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );
        assert!(
            portable_demands_for(
                &recipe_catalog,
                &food_preparation_unlocks(),
                &no_unlock_summary,
                &targets,
                &no_unlock_food_demand,
            )
            .iter()
            .all(|demand| demand.recipe_key != crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
        );

        let no_sheaves_summary = summary_with(&[]);
        let no_sheaves_food_demand = authored_food_demand_with_context(
            &no_sheaves_summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&grain_preparation_unlocks()),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );
        assert!(
            portable_demands_for(
                &recipe_catalog,
                &grain_preparation_unlocks(),
                &no_sheaves_summary,
                &targets,
                &no_sheaves_food_demand,
            )
            .iter()
            .all(|demand| demand.recipe_key != crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
        );
    }

    #[test]
    fn portable_food_recipe_demands_skip_blocked_barley_processing_without_a_campfire() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("barley_sheaf"), 6, 6)]);
        let targets = targets_with(3, &[]);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let unlocks = grain_preparation_unlocks();
        let built_workstations = Vec::new();
        let food_demand = authored_food_demand_with_context(
            &summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        assert_eq!(
            food_demand.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            0
        );
        assert!(
            portable_demands_for(&recipe_catalog, &unlocks, &summary, &targets, &food_demand)
                .is_empty()
        );
    }

    #[test]
    fn workstation_food_recipe_demands_skip_protected_barley_grain() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("barley_grain"), 4, 0)]);
        let targets = targets_with(3, &[]);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let unlocks = grain_preparation_unlocks();
        let built_workstations = built_workstations(&["campfire"]);
        let protected_dual_use_amounts = BTreeMap::from([(test_id("barley_grain"), 4)]);
        let food_demand = authored_food_demand_with_context(
            &summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                protected_dual_use_amounts: Some(&protected_dual_use_amounts),
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        assert_eq!(food_demand.recipe_runs(COOK_BARLEY_PORRIDGE), 0);
        assert!(
            workstation_demands_for(
                &recipe_catalog,
                &construction_catalog,
                "campfire",
                &unlocks,
                &summary,
                &targets,
                &food_demand,
            )
            .is_empty()
        );
    }

    #[test]
    fn portable_seed_recipe_demands_include_threshing_from_seed_pressure() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[(test_id("barley_sheaf"), 4, 4)]);
        let targets = targets_with(0, &[]);
        let target_deficits: BTreeMap<_, _> = derive_target_deficits(&summary, &targets)
            .into_iter()
            .collect();
        let food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        let seed_demand = barley_seed_demand_for_summary(&summary, 4);
        let portable_routing = PortableRecipeRouting {
            fully_portable_recipes: recipe_catalog
                .entries()
                .filter(|(recipe_key, recipe)| {
                    recipe.supports_execution_context(RecipeExecutionContext::Portable)
                        && is_recipe_unlocked(
                            &recipe_catalog,
                            &grain_preparation_unlocks(),
                            *recipe_key,
                        )
                })
                .map(|(recipe_key, _)| recipe_key)
                .collect(),
            ..PortableRecipeRouting::default()
        };

        let demands = collect_portable_recipe_demands(
            &recipe_catalog,
            PortableRecipeDemandContext {
                unlock_state: &grain_preparation_unlocks(),
                summary: &summary,
                resource_targets: &targets,
                food_demand: &food_demand,
                seed_demand: &seed_demand,
                target_deficits: &target_deficits,
                portable_routing: &portable_routing,
            },
        );

        assert!(demands.iter().any(|demand| {
            demand.recipe_key == crate::gameplay::crafting::THRESH_BARLEY_SHEAVES
                && demand.target_deficit == 4
                && demand.remaining_runs == 4
        }));
    }

    #[test]
    fn mixed_grain_chain_demands_split_between_portable_and_workstation_stages() {
        let recipe_catalog = test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let summary = summary_with(&[
            (test_id("barley_grain"), 2, 2),
            (test_id("barley_sheaf"), 6, 6),
        ]);
        let targets = targets_with(3, &[]);
        let unlocks = grain_preparation_unlocks();
        let built_workstations = built_workstations(&["campfire"]);
        let food_demand = authored_food_demand_with_context(
            &summary,
            &targets,
            2,
            crate::gameplay::jobs::demand::FoodDemandProjectionContext {
                unlock_state: Some(&unlocks),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        let portable_demands =
            portable_demands_for(&recipe_catalog, &unlocks, &summary, &targets, &food_demand);
        let campfire_demands = workstation_demands_for(
            &recipe_catalog,
            &construction_catalog,
            "campfire",
            &unlocks,
            &summary,
            &targets,
            &food_demand,
        );

        assert!(portable_demands.iter().any(|demand| {
            demand.recipe_key == crate::gameplay::crafting::THRESH_BARLEY_SHEAVES
                && demand.remaining_runs == 2
        }));
        assert!(campfire_demands.iter().any(|demand| {
            demand.recipe_key == crate::gameplay::crafting::COOK_BARLEY_PORRIDGE
                && demand.remaining_runs == 2
        }));
    }

    #[test]
    fn workstation_recipe_demands_subtract_opportunistic_carried_runs() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[]);
        let targets = targets_with(5, &[(test_id("wooden_harpoon"), 3)]);
        let target_deficits: BTreeMap<_, _> = derive_target_deficits(&summary, &targets)
            .into_iter()
            .collect();
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );
        let mut portable_routing = PortableRecipeRouting::default();
        portable_routing
            .opportunistic_carried_runs
            .insert(CRAFT_WOODEN_HARPOON, 1);

        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let demands = collect_workstation_recipe_demands(
            &recipe_catalog,
            &crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            RecipeDemandContext {
                construction_catalog: &construction_catalog,
                unlock_state: &primitive_crafting_unlocks(),
                summary: &summary,
                resource_targets: &targets,
                target_deficits: &target_deficits,
                food_demand: &food_demand,
                seed_demand: &crate::gameplay::jobs::demand::SeedDemandSnapshot::default(),
                portable_routing: &portable_routing,
            },
        );

        assert_eq!(demands.len(), 1);
        assert_eq!(
            demands[0].recipe,
            CRAFT_WOODEN_HARPOON.definition(&recipe_catalog)
        );
        assert_eq!(demands[0].target_deficit, 3);
        assert_eq!(demands[0].remaining_runs, 2);
    }
}
