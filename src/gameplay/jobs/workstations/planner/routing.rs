use super::*;

pub fn portable_recipe_routing(
    recipe_catalog: &RecipeCatalog,
    citizens: &[CitizenPortableRow<'_>],
    context: PortableRoutingContext<'_>,
) -> PortableRecipeRouting {
    let fully_portable_recipes: HashSet<_> =
        unlocked_portable_recipes(recipe_catalog, context.unlock_state)
            .filter(|(recipe_key, recipe)| {
                let target_deficit = recipe_planning_target_deficit(
                    *recipe_key,
                    recipe,
                    context.target_deficits,
                    context.food_demand,
                    context.seed_demand,
                );
                !settlement_has_workstation_for_recipe_in_buildings(
                    recipe_catalog,
                    context.construction_catalog,
                    context.building_kinds,
                    *recipe_key,
                ) || target_deficit <= PORTABLE_RECIPE_SMALL_DEFICIT_THRESHOLD
            })
            .map(|(recipe_key, _)| recipe_key)
            .collect();
    let (opportunistic_carried_runs, targeted_carried_runs) = opportunistic_carried_recipe_runs(
        citizens,
        recipe_catalog,
        context,
        &fully_portable_recipes,
    );

    PortableRecipeRouting {
        fully_portable_recipes,
        opportunistic_carried_runs,
        targeted_carried_runs,
    }
}

fn opportunistic_carried_recipe_runs(
    citizens: &[CitizenPortableRow<'_>],
    recipe_catalog: &RecipeCatalog,
    context: PortableRoutingContext<'_>,
    fully_portable_recipes: &HashSet<RecipeId>,
) -> (HashMap<RecipeId, u32>, Vec<TargetedPortableRecipeRuns>) {
    let recipe_demands: Vec<(RecipeId, WorkstationRecipeDemand<'static>)> =
        unlocked_portable_recipes(recipe_catalog, context.unlock_state)
            .filter(|(recipe_key, _)| !fully_portable_recipes.contains(recipe_key))
            .filter_map(|(recipe_key, recipe)| {
                let target_deficit = recipe_planning_target_deficit(
                    recipe_key,
                    recipe,
                    context.target_deficits,
                    context.food_demand,
                    context.seed_demand,
                );
                let remaining_runs = recipe_planning_batches_needed(
                    recipe_key,
                    recipe,
                    context.target_deficits,
                    context.food_demand,
                    context.seed_demand,
                );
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

    let mut remaining_runs: HashMap<RecipeId, u32> = recipe_demands
        .iter()
        .map(|(recipe_key, demand)| (*recipe_key, demand.remaining_runs))
        .collect();
    let mut carried_totals: HashMap<RecipeId, u32> = HashMap::new();
    let mut targeted_runs = Vec::new();

    for (citizen, belongs_to, life_state, capabilities, inventory) in citizens {
        if belongs_to.settlement() != context.settlement
            || **life_state != LifeState::Alive
            || !capabilities.can_execute_recipes
        {
            continue;
        }
        let Some(inventory) = inventory else {
            continue;
        };
        let mut carried_inventory = (*inventory).clone();

        for (_recipe_key, demand) in &recipe_demands {
            let Some(recipe_remaining_runs) = remaining_runs.get_mut(&demand.recipe_key) else {
                continue;
            };
            if *recipe_remaining_runs == 0 {
                continue;
            }

            let supported_runs =
                portable_recipe_runs_supported_by_inventory(&carried_inventory, demand.recipe)
                    .min(*recipe_remaining_runs);
            if supported_runs == 0 {
                continue;
            }

            consume_recipe_inputs(&mut carried_inventory, demand.recipe, supported_runs);
            *recipe_remaining_runs -= supported_runs;
            *carried_totals.entry(demand.recipe_key).or_default() += supported_runs;
            targeted_runs.push(TargetedPortableRecipeRuns {
                worker: *citizen,
                recipe: demand.recipe_key,
                runs: supported_runs,
            });
        }
    }

    (carried_totals, targeted_runs)
}

fn portable_recipe_runs_supported_by_inventory(
    inventory: &Inventory,
    recipe: &RecipeDefinition,
) -> u32 {
    recipe
        .inputs
        .iter()
        .map(|input| inventory.amount(input.resource) / input.amount)
        .min()
        .unwrap_or_default()
}

fn consume_recipe_inputs(inventory: &mut Inventory, recipe: &RecipeDefinition, runs: u32) {
    if runs == 0 {
        return;
    }

    for input in recipe.inputs {
        inventory.remove(input.resource, input.amount.saturating_mul(runs));
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_harness::{
        inventory_with, primitive_crafting_unlocks, summary_with, targets_with,
    };
    use super::*;

    use crate::gameplay::crafting::CRAFT_WOODEN_HARPOON;
    use crate::gameplay::settlement::BelongsToSettlement;

    #[test]
    fn portable_routing_marks_small_deficits_fully_portable_even_with_a_workstation() {
        let recipe_catalog = test_recipe_catalog();
        let summary = summary_with(&[]);
        let targets = targets_with(5, &[(test_id("wooden_harpoon"), 1)]);
        let deficits: BTreeMap<_, _> = derive_target_deficits(&summary, &targets)
            .into_iter()
            .collect();

        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        let seed_demand = crate::gameplay::jobs::demand::SeedDemandSnapshot::default();
        let routing = portable_recipe_routing(
            &recipe_catalog,
            &[],
            PortableRoutingContext {
                construction_catalog: &construction_catalog,
                building_kinds: &[
                    crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
                ],
                unlock_state: &primitive_crafting_unlocks(),
                summary: &summary,
                resource_targets: &targets,
                food_demand: &food_demand,
                seed_demand: &seed_demand,
                target_deficits: &deficits,
                settlement: Entity::from_raw_u32(1).unwrap(),
            },
        );

        assert!(routing.is_fully_portable(CRAFT_WOODEN_HARPOON));
        assert_eq!(routing.opportunistic_carried_runs(CRAFT_WOODEN_HARPOON), 0);
    }

    #[test]
    fn portable_routing_sweeps_workstation_threshold_and_carried_stock() {
        let recipe_catalog = test_recipe_catalog();
        let settlement = Entity::from_raw_u32(1).unwrap();
        let worker = Entity::from_raw_u32(2).unwrap();
        let summary = summary_with(&[]);
        let belongs_to = BelongsToSettlement(settlement);
        let life_state = LifeState::Alive;
        let capabilities = CitizenCapabilities::default();

        for has_workstation in [false, true] {
            for deficit in 0..=3 {
                for carried_sticks in [0, 1, 2, 4] {
                    let targets = targets_with(5, &[(test_id("wooden_harpoon"), deficit)]);
                    let deficits: BTreeMap<_, _> = derive_target_deficits(&summary, &targets)
                        .into_iter()
                        .collect();
                    let inventory = inventory_with(&[(test_id("sticks"), carried_sticks)]);
                    let citizens = [(
                        worker,
                        &belongs_to,
                        &life_state,
                        &capabilities,
                        Some(&inventory),
                    )];
                    let building_kinds = has_workstation
                        .then_some(vec![
                            crate::gameplay::construction::prelude::BuildingContentId::from(
                                "crafters_hut",
                            ),
                        ])
                        .unwrap_or_default();
                    let construction_catalog =
                        crate::gameplay::construction::test_construction_catalog();
                    let food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
                    let seed_demand = crate::gameplay::jobs::demand::SeedDemandSnapshot::default();
                    let routing = portable_recipe_routing(
                        &recipe_catalog,
                        &citizens,
                        PortableRoutingContext {
                            construction_catalog: &construction_catalog,
                            building_kinds: &building_kinds,
                            unlock_state: &primitive_crafting_unlocks(),
                            summary: &summary,
                            resource_targets: &targets,
                            food_demand: &food_demand,
                            seed_demand: &seed_demand,
                            target_deficits: &deficits,
                            settlement,
                        },
                    );
                    let fully_portable =
                        !has_workstation || deficit <= PORTABLE_RECIPE_SMALL_DEFICIT_THRESHOLD;
                    let expected_runs = if fully_portable {
                        0
                    } else {
                        (carried_sticks / 2).min(deficit)
                    };
                    let context = format!(
                        "has_workstation={has_workstation}, deficit={deficit}, carried_sticks={carried_sticks}"
                    );

                    assert_eq!(
                        routing.is_fully_portable(CRAFT_WOODEN_HARPOON),
                        fully_portable,
                        "{context}"
                    );
                    assert_eq!(
                        routing.opportunistic_carried_runs(CRAFT_WOODEN_HARPOON),
                        expected_runs,
                        "{context}"
                    );
                    assert_eq!(
                        routing
                            .targeted_carried_runs_for(CRAFT_WOODEN_HARPOON)
                            .collect::<Vec<_>>(),
                        if expected_runs == 0 {
                            Vec::new()
                        } else {
                            vec![TargetedPortableRecipeRuns {
                                worker,
                                recipe: CRAFT_WOODEN_HARPOON,
                                runs: expected_runs,
                            }]
                        },
                        "{context}"
                    );
                }
            }
        }
    }
}
