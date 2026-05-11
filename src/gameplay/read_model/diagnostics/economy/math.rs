// Intentionally import the diagnostics family vocabulary from the parent module.

use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::read_model::diagnostics::*;
use crate::gameplay::world::dominant_resource_node_blocker;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodCoverageInputs {
    pub season: Season,
    pub next_season: Season,
    pub formatted_date: String,
    pub fetchable_ready_owned: u32,
    pub total_ready_owned: u32,
    pub ready_target: u32,
    pub fetchable_stable_ready_owned: u32,
    pub stable_target: u32,
    pub convertible_owned: u32,
    pub fresh_owned: u32,
    pub fresh_target: u32,
    pub preserved_owned: u32,
    pub preserved_target: u32,
    pub emergency_owned: u32,
    pub stable_ready_meal_value: u32,
    pub practical_stable_convertible_meal_value: u32,
    pub stable_meal_value_target: u32,
    pub ready_coverage_days_tenths: u32,
    pub survival_coverage_days_tenths: u32,
    pub recent_spoilage_loss: u32,
    pub public_storage: PublicStorageState,
    pub food_sources: FoodSourceStatus,
    pub processing_status: Option<FoodConversionBlocker>,
    pub conversion_blockers: Vec<FoodConversionBlocker>,
    pub stranded_output_ready_owned: u32,
    pub pending_ready_to_unload_owned: u32,
}

pub fn build_food_diagnostics(inputs: &FoodCoverageInputs) -> FoodDiagnostics {
    let practical_stable_meal_value = inputs
        .stable_ready_meal_value
        .saturating_add(inputs.practical_stable_convertible_meal_value);
    FoodDiagnostics {
        ready_target: inputs.ready_target,
        stable_target: inputs.stable_target,
        convertible_owned: inputs.convertible_owned,
        convertible_meal_value: inputs.practical_stable_convertible_meal_value,
        stable_meal_value_target: inputs.stable_meal_value_target,
        season: inputs.season,
        next_season: inputs.next_season,
        formatted_date: inputs.formatted_date.clone(),
        fresh_owned: inputs.fresh_owned,
        fetchable_ready_owned: inputs.fetchable_ready_owned,
        total_ready_owned: inputs.total_ready_owned,
        fresh_target: inputs.fresh_target,
        preserved_owned: inputs.preserved_owned,
        fetchable_stable_ready_owned: inputs.fetchable_stable_ready_owned,
        preserved_target: inputs.preserved_target,
        emergency_owned: inputs.emergency_owned,
        practical_stable_convertible_owned: inputs.convertible_owned,
        practical_stable_convertible_meal_value: inputs.practical_stable_convertible_meal_value,
        ready_coverage_days_tenths: inputs.ready_coverage_days_tenths,
        survival_coverage_days_tenths: inputs.survival_coverage_days_tenths,
        recent_spoilage_loss: inputs.recent_spoilage_loss,
        winter_readiness: winter_readiness(
            inputs.season,
            practical_stable_meal_value,
            inputs.stable_meal_value_target,
        ),
        relying_on_fresh_in_winter: inputs.season == Season::Winter
            && practical_stable_meal_value < inputs.stable_meal_value_target
            && inputs.fresh_owned > 0,
        only_emergency_food_remaining: inputs.fresh_owned == 0
            && inputs.preserved_owned == 0
            && inputs.emergency_owned > 0,
        stranded_output_ready_owned: inputs.stranded_output_ready_owned,
        pending_ready_to_unload_owned: inputs.pending_ready_to_unload_owned,
        blocker: food_blocker(
            inputs.public_storage,
            &inputs.food_sources,
            inputs.processing_status,
            inputs.conversion_blockers.as_slice(),
            inputs.stranded_output_ready_owned,
            inputs.pending_ready_to_unload_owned,
            inputs.fresh_owned < inputs.fresh_target
                || inputs.preserved_owned < inputs.preserved_target,
        ),
    }
}

pub fn food_blocker(
    public_storage: PublicStorageState,
    food_sources: &FoodSourceStatus,
    processing_status: Option<FoodConversionBlocker>,
    conversion_blockers: &[FoodConversionBlocker],
    stranded_output_ready_owned: u32,
    pending_ready_to_unload_owned: u32,
    food_targets_under_pressure: bool,
) -> Option<FoodBlocker> {
    if food_targets_under_pressure
        && (stranded_output_ready_owned > 0 || pending_ready_to_unload_owned > 0)
    {
        return Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: stranded_output_ready_owned,
            pending_ready_to_unload_owned,
            storage: public_storage.constraint(),
        }));
    }

    public_storage.constraint().map_or_else(
        || {
            if food_targets_under_pressure && processing_status.is_some() {
                processing_status.map(FoodBlocker::Conversion)
            } else if food_targets_under_pressure
                && let Some(blocker) = dominant_food_conversion_blocker(conversion_blockers)
            {
                Some(FoodBlocker::Conversion(blocker))
            } else if food_sources.ready_sources > 0 {
                None
            } else if food_sources.food_nodes == 0 {
                Some(FoodBlocker::NoKnownFoodSources)
            } else {
                dominant_resource_node_blocker(&food_sources.blockers).map(FoodBlocker::Blocked)
            }
        },
        |constraint| Some(FoodBlocker::Storage(constraint)),
    )
}

const fn food_conversion_blocker_priority(kind: FoodConversionBlockerKind) -> u8 {
    match kind {
        FoodConversionBlockerKind::ProcessingReady => 0,
        FoodConversionBlockerKind::WorkerCapabilityRequired => 1,
        FoodConversionBlockerKind::OutputBlocked => 2,
        FoodConversionBlockerKind::ProtectedSeedStock => 3,
        FoodConversionBlockerKind::LockedRecipe => 4,
        FoodConversionBlockerKind::MissingWorkstation => 5,
        FoodConversionBlockerKind::InactiveWorkstation => 6,
        FoodConversionBlockerKind::AmbiguousChain => 7,
        FoodConversionBlockerKind::CyclicChain => 8,
        FoodConversionBlockerKind::NoMealValueOutput => 9,
        FoodConversionBlockerKind::MissingRecipeChain => 10,
        FoodConversionBlockerKind::MissingInput => 11,
    }
}

fn dominant_food_conversion_blocker(
    blockers: &[FoodConversionBlocker],
) -> Option<FoodConversionBlocker> {
    blockers.iter().copied().min_by_key(|blocker| {
        (
            food_conversion_blocker_priority(blocker.kind),
            blocker.source_resource.raw(),
            blocker.next_recipe.map(RecipeId::raw).unwrap_or(usize::MAX),
        )
    })
}

pub fn describe_resource_source_blocker(
    resource: ResourceId,
    blocker: ResourceNodeBlocker,
    resource_catalog: &ResourceCatalog,
) -> String {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    match blocker {
        ResourceNodeBlocker::Depleted => {
            if taxonomy_queries.is_food_source(resource_catalog, resource) {
                "food sources depleted".to_string()
            } else {
                "all known sources depleted".to_string()
            }
        }
        ResourceNodeBlocker::Regrowing => {
            if taxonomy_queries.is_food_source(resource_catalog, resource) {
                "food sources regrowing".to_string()
            } else {
                "sources regrowing".to_string()
            }
        }
        ResourceNodeBlocker::OutOfSeason => {
            if taxonomy_queries.is_food_source(resource_catalog, resource) {
                "food sources out of season".to_string()
            } else {
                "sources out of season".to_string()
            }
        }
        ResourceNodeBlocker::NoReachableApproach => "all known sources unreachable".to_string(),
        ResourceNodeBlocker::NoReachableBank => "no reachable fishing bank".to_string(),
        ResourceNodeBlocker::Occupied => "all interaction cells occupied".to_string(),
    }
}

const fn winter_readiness(
    season: Season,
    practical_stable_meal_value: u32,
    stable_meal_value_target: u32,
) -> WinterReadiness {
    if matches!(season, Season::Spring | Season::Summer) {
        WinterReadiness::NotTracking
    } else if practical_stable_meal_value >= stable_meal_value_target {
        WinterReadiness::Ready
    } else {
        WinterReadiness::Low
    }
}

pub const fn storage_constraint(public_storage: PublicStorageState) -> Option<StorageConstraint> {
    public_storage.constraint()
}

pub fn find_source_status(
    source_mix: &[(ResourceId, ResourceSourceStatus)],
    resource: ResourceId,
) -> Option<&ResourceSourceStatus> {
    source_mix
        .iter()
        .find_map(|(entry_resource, status)| (*entry_resource == resource).then_some(status))
}

pub fn source_mix_resource_label(
    resource: ResourceId,
    resource_catalog: &ResourceCatalog,
) -> String {
    resource_catalog
        .try_compact_label(resource)
        .map(str::to_string)
        .unwrap_or_else(|| resource_catalog.display_key(resource))
}

pub fn collect_resource_source_availability(
    resource: ResourceId,
    public_storage: PublicStorageState,
    source_status: Option<&ResourceSourceStatus>,
) -> ResourceSourceAvailabilityView {
    let availability = storage_constraint(public_storage).map_or_else(
        || {
            source_status.map_or(
                ResourceSourceAvailability::NoKnownSources,
                |source_status| {
                    if source_status.ready_sources > 0 {
                        ResourceSourceAvailability::ReadySourcesAvailable
                    } else if source_status.source_count == 0 {
                        ResourceSourceAvailability::NoKnownSources
                    } else {
                        dominant_resource_node_blocker(&source_status.blockers).map_or(
                            ResourceSourceAvailability::WaitingOnSourceAccess,
                            ResourceSourceAvailability::Blocked,
                        )
                    }
                },
            )
        },
        ResourceSourceAvailability::StorageBlocked,
    );

    ResourceSourceAvailabilityView {
        resource,
        availability,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn food_inputs(
        public_storage: PublicStorageState,
        food_sources: FoodSourceStatus,
    ) -> FoodCoverageInputs {
        FoodCoverageInputs {
            season: Season::Winter,
            next_season: Season::Spring,
            formatted_date: "Day 15 of Winter, Year 1".to_string(),
            fetchable_ready_owned: 3,
            total_ready_owned: 3,
            ready_target: 4,
            fetchable_stable_ready_owned: 1,
            stable_target: 5,
            convertible_owned: 0,
            fresh_owned: 3,
            fresh_target: 4,
            preserved_owned: 1,
            preserved_target: 5,
            emergency_owned: 0,
            stable_ready_meal_value: 10,
            practical_stable_convertible_meal_value: 0,
            stable_meal_value_target: 50,
            ready_coverage_days_tenths: 12,
            survival_coverage_days_tenths: 12,
            recent_spoilage_loss: 2,
            public_storage,
            food_sources,
            processing_status: None,
            conversion_blockers: Vec::new(),
            stranded_output_ready_owned: 0,
            pending_ready_to_unload_owned: 0,
        }
    }

    #[test]
    fn dominant_resource_node_blocker_uses_count_then_priority() {
        assert_eq!(
            dominant_resource_node_blocker(&[
                ResourceNodeBlocker::Depleted,
                ResourceNodeBlocker::OutOfSeason,
                ResourceNodeBlocker::OutOfSeason,
                ResourceNodeBlocker::Regrowing,
            ]),
            Some(ResourceNodeBlocker::OutOfSeason)
        );

        assert_eq!(
            dominant_resource_node_blocker(&[
                ResourceNodeBlocker::Depleted,
                ResourceNodeBlocker::Occupied,
                ResourceNodeBlocker::Depleted,
                ResourceNodeBlocker::Occupied,
            ]),
            Some(ResourceNodeBlocker::Occupied)
        );
    }

    #[test]
    fn build_food_diagnostics_prefers_storage_constraints_without_world_state() {
        let diagnostics = build_food_diagnostics(&food_inputs(
            PublicStorageState::Missing,
            FoodSourceStatus {
                food_nodes: 3,
                ready_sources: 2,
                blockers: vec![ResourceNodeBlocker::Regrowing],
            },
        ));

        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::Storage(StorageConstraint::NoPublicStorage))
        );
        assert_eq!(diagnostics.winter_readiness, WinterReadiness::Low);
        assert!(diagnostics.relying_on_fresh_in_winter);
        assert!(!diagnostics.only_emergency_food_remaining);
    }

    #[test]
    fn build_food_diagnostics_reports_missing_food_sources_without_world_state() {
        let diagnostics = build_food_diagnostics(&food_inputs(
            PublicStorageState::Available,
            FoodSourceStatus {
                food_nodes: 0,
                ready_sources: 0,
                blockers: Vec::new(),
            },
        ));

        assert_eq!(diagnostics.blocker, Some(FoodBlocker::NoKnownFoodSources));
    }

    #[test]
    fn build_food_diagnostics_prioritizes_ready_meals_blocked_in_output_buffers() {
        let diagnostics = build_food_diagnostics(&FoodCoverageInputs {
            public_storage: PublicStorageState::Available,
            food_sources: FoodSourceStatus {
                food_nodes: 0,
                ready_sources: 0,
                blockers: Vec::new(),
            },
            stranded_output_ready_owned: 2,
            ..food_inputs(
                PublicStorageState::Available,
                FoodSourceStatus {
                    food_nodes: 0,
                    ready_sources: 0,
                    blockers: Vec::new(),
                },
            )
        });

        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
                stranded_output_owned: 2,
                pending_ready_to_unload_owned: 0,
                storage: None,
            }))
        );
    }

    #[test]
    fn build_food_diagnostics_keeps_storage_context_for_blocked_ready_meals() {
        let diagnostics = build_food_diagnostics(&FoodCoverageInputs {
            public_storage: PublicStorageState::Full,
            food_sources: FoodSourceStatus {
                food_nodes: 0,
                ready_sources: 0,
                blockers: Vec::new(),
            },
            pending_ready_to_unload_owned: 3,
            ..food_inputs(
                PublicStorageState::Full,
                FoodSourceStatus {
                    food_nodes: 0,
                    ready_sources: 0,
                    blockers: Vec::new(),
                },
            )
        });

        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
                stranded_output_owned: 0,
                pending_ready_to_unload_owned: 3,
                storage: Some(StorageConstraint::PublicStorageFull),
            }))
        );
    }

    #[test]
    fn build_food_diagnostics_marks_when_only_emergency_food_remains() {
        let diagnostics = build_food_diagnostics(&FoodCoverageInputs {
            season: Season::Winter,
            next_season: Season::Spring,
            formatted_date: "Day 10 of Winter, Year 1".to_string(),
            fetchable_ready_owned: 0,
            total_ready_owned: 0,
            ready_target: 4,
            fetchable_stable_ready_owned: 0,
            stable_target: 5,
            convertible_owned: 0,
            fresh_owned: 0,
            fresh_target: 4,
            preserved_owned: 0,
            preserved_target: 5,
            emergency_owned: 6,
            stable_ready_meal_value: 0,
            practical_stable_convertible_meal_value: 0,
            stable_meal_value_target: 50,
            ready_coverage_days_tenths: 0,
            survival_coverage_days_tenths: 30,
            recent_spoilage_loss: 0,
            public_storage: PublicStorageState::Available,
            food_sources: FoodSourceStatus {
                food_nodes: 1,
                ready_sources: 1,
                blockers: Vec::new(),
            },
            processing_status: None,
            conversion_blockers: Vec::new(),
            stranded_output_ready_owned: 0,
            pending_ready_to_unload_owned: 0,
        });

        assert!(diagnostics.only_emergency_food_remaining);
        assert_eq!(diagnostics.emergency_owned, 6);
        assert_eq!(diagnostics.ready_coverage_days_tenths, 0);
        assert_eq!(diagnostics.survival_coverage_days_tenths, 30);
    }

    #[test]
    fn build_food_diagnostics_counts_practical_stable_conversion_toward_winter_readiness() {
        let diagnostics = build_food_diagnostics(&FoodCoverageInputs {
            season: Season::Autumn,
            next_season: Season::Winter,
            formatted_date: "Day 20 of Autumn, Year 1".to_string(),
            fetchable_ready_owned: 0,
            total_ready_owned: 0,
            ready_target: 2,
            fetchable_stable_ready_owned: 0,
            stable_target: 4,
            convertible_owned: 4,
            fresh_owned: 0,
            fresh_target: 2,
            preserved_owned: 0,
            preserved_target: 4,
            emergency_owned: 0,
            stable_ready_meal_value: 0,
            practical_stable_convertible_meal_value: 40,
            stable_meal_value_target: 40,
            ready_coverage_days_tenths: 0,
            survival_coverage_days_tenths: 0,
            recent_spoilage_loss: 0,
            public_storage: PublicStorageState::Available,
            food_sources: FoodSourceStatus {
                food_nodes: 0,
                ready_sources: 0,
                blockers: Vec::new(),
            },
            processing_status: None,
            conversion_blockers: Vec::new(),
            stranded_output_ready_owned: 0,
            pending_ready_to_unload_owned: 0,
        });

        assert_eq!(diagnostics.winter_readiness, WinterReadiness::Ready);
        assert!(!diagnostics.relying_on_fresh_in_winter);
    }

    #[test]
    fn build_food_diagnostics_prefers_highest_priority_conversion_blocker_stably() {
        let blocker = |source_resource, kind| FoodConversionBlocker {
            source_resource,
            next_recipe: None,
            kind,
        };
        let candidates = vec![
            blocker(
                test_id("barley_grain"),
                FoodConversionBlockerKind::MissingRecipeChain,
            ),
            blocker(
                test_id("barley_grain"),
                FoodConversionBlockerKind::ProtectedSeedStock,
            ),
            blocker(
                test_id("raw_fish"),
                FoodConversionBlockerKind::MissingWorkstation,
            ),
        ];

        let diagnostics = build_food_diagnostics(&FoodCoverageInputs {
            conversion_blockers: candidates.clone(),
            ..food_inputs(
                PublicStorageState::Available,
                FoodSourceStatus {
                    food_nodes: 0,
                    ready_sources: 0,
                    blockers: Vec::new(),
                },
            )
        });
        let reversed = build_food_diagnostics(&FoodCoverageInputs {
            conversion_blockers: candidates.into_iter().rev().collect(),
            ..food_inputs(
                PublicStorageState::Available,
                FoodSourceStatus {
                    food_nodes: 0,
                    ready_sources: 0,
                    blockers: Vec::new(),
                },
            )
        });

        let expected = Some(FoodBlocker::Conversion(FoodConversionBlocker {
            source_resource: test_id("barley_grain"),
            next_recipe: None,
            kind: FoodConversionBlockerKind::ProtectedSeedStock,
        }));
        assert_eq!(diagnostics.blocker, expected);
        assert_eq!(reversed.blocker, expected);
    }

    #[test]
    fn build_food_diagnostics_prefers_processing_status_over_missing_sources() {
        let diagnostics = build_food_diagnostics(&FoodCoverageInputs {
            processing_status: Some(FoodConversionBlocker {
                source_resource: test_id("raw_fish"),
                next_recipe: Some(crate::gameplay::crafting::COOK_FISH),
                kind: FoodConversionBlockerKind::ProcessingReady,
            }),
            ..food_inputs(
                PublicStorageState::Available,
                FoodSourceStatus {
                    food_nodes: 0,
                    ready_sources: 0,
                    blockers: Vec::new(),
                },
            )
        });

        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::Conversion(FoodConversionBlocker {
                source_resource: test_id("raw_fish"),
                next_recipe: Some(crate::gameplay::crafting::COOK_FISH),
                kind: FoodConversionBlockerKind::ProcessingReady,
            }))
        );
    }

    #[test]
    fn resource_source_availability_prioritizes_storage_then_source_access() {
        let source_status = ResourceSourceStatus {
            source_count: 2,
            ready_sources: 0,
            blockers: vec![
                ResourceNodeBlocker::Regrowing,
                ResourceNodeBlocker::Regrowing,
            ],
            kind_entries: Vec::new(),
        };

        assert_eq!(
            collect_resource_source_availability(
                test_id("sticks"),
                PublicStorageState::Full,
                Some(&source_status)
            ),
            ResourceSourceAvailabilityView {
                resource: test_id("sticks"),
                availability: ResourceSourceAvailability::StorageBlocked(
                    StorageConstraint::PublicStorageFull,
                ),
            }
        );
        assert_eq!(
            collect_resource_source_availability(
                test_id("sticks"),
                PublicStorageState::Available,
                Some(&source_status)
            ),
            ResourceSourceAvailabilityView {
                resource: test_id("sticks"),
                availability: ResourceSourceAvailability::Blocked(ResourceNodeBlocker::Regrowing),
            }
        );
        assert_eq!(
            collect_resource_source_availability(
                test_id("sticks"),
                PublicStorageState::Available,
                None
            ),
            ResourceSourceAvailabilityView {
                resource: test_id("sticks"),
                availability: ResourceSourceAvailability::NoKnownSources,
            }
        );
    }
}
