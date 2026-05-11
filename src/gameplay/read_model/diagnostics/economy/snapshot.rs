use super::math::{FoodCoverageInputs, build_food_diagnostics};
use crate::gameplay::ai::{ActiveTimedPrimitive, FatigueBand, NeedCatalog, RestWork};
use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::catalog::vanilla_ids::reservation_purposes;
use crate::gameplay::construction;
use crate::gameplay::construction::components::{RestQuality, RestSpotDefinitions};
use crate::gameplay::crafting::{
    FoodChainOutputKind, FoodRecipeChainPlan, FoodRecipeChainPlanner, is_food_processing_input,
};
use crate::gameplay::farming::{
    CropCatalog, CultivatedField, FieldCrop, FieldFootprint, FieldLifecycleStage,
};
use crate::gameplay::jobs::{SeedDemandFieldRow, build_protected_seed_amounts};
use crate::gameplay::read_model::diagnostics::*;
use crate::gameplay::settlement::{
    FoodAvailabilityProjectionContext, FoodSecurityConvertibleBlockerKind,
    FoodSecurityProjectionContext, FoodSecuritySnapshot, food_availability_projection,
    owned_food_security_snapshot, practical_food_security_blocker,
};
use crate::gameplay::world::HarvestSourceFacetsState;

#[cfg(test)]
use crate::gameplay::farming::{
    CropId, FieldCellStates, FieldHarvestState, FieldSeasonalWorkState,
};

#[derive(SystemParam)]
pub struct EconomyDiagnosticsSnapshotQueries<'w, 's> {
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    economy_policy: Res<'w, EconomyPolicy>,
    need_catalog: Res<'w, NeedCatalog>,
    resource_catalog: Res<'w, ResourceCatalog>,
    presentation_catalog: Res<'w, ResourcePresentationCatalog>,
    game_time: Option<Res<'w, GameTime>>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
    settlement_targets: Query<'w, 's, &'static SettlementResourceTargets>,
    storage_summaries: Query<'w, 's, &'static SettlementStorageSummary>,
    spoilage_trackers: Query<'w, 's, &'static SettlementSpoilageLossTracker>,
    reservation_members: Query<'w, 's, &'static SettlementReservationMembers>,
    reservations: Query<
        'w,
        's,
        (
            &'static ReservesTarget,
            &'static Reservation,
            &'static ReservationState,
        ),
        With<ResourceReservation>,
    >,
    reservation_targets: Query<'w, 's, &'static StorageAccess>,
    fields: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static FieldCrop,
            &'static FieldFootprint,
            &'static FieldLifecycleStage,
        ),
        With<CultivatedField>,
    >,
    citizens: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static Needs,
            Option<&'static ActiveTimedPrimitive>,
            Option<&'static InsideBuilding>,
        ),
        With<Citizen>,
    >,
    shelters: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static ShelterCapacity,
            Option<&'static RestQuality>,
            Option<&'static RestSpotDefinitions>,
        ),
        Without<construction::ConstructionRuntimeIssues>,
    >,
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    pub recipes: RecipeStatusQueries<'w, 's>,
}

pub(crate) struct HarvestSourceDiagnosticsCache<'query, 'sources> {
    navigation: &'query NavigationGrid,
    occupied_cells: HashSet<GridPosition>,
    harvest_sources: &'sources [HarvestSourceFacetsState],
}

pub fn collect_settlement_economy_diagnostics(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
    harvest_sources: &[HarvestSourceFacetsState],
) -> Option<SettlementEconomyDiagnostics> {
    let targets = queries.settlement_targets.get(settlement).ok()?.clone();
    let storage = queries.storage_summaries.get(settlement).ok().cloned()?;
    let harvest_source_cache = collect_harvest_source_diagnostics_cache(queries, harvest_sources);
    let food =
        collect_food_diagnostics_with_cache(queries, settlement, harvest_source_cache.as_ref());
    let public_storage = queries
        .recipes
        .economy
        .collect_public_storage_state(settlement);
    let (source_mix, source_mix_view) =
        collect_settlement_source_mix(queries, harvest_source_cache.as_ref());
    let shortages = build_shortage_diagnostics(
        &queries.presentation_catalog,
        &queries.recipes,
        settlement,
        &targets,
        &storage,
        public_storage,
        &source_mix,
    );

    Some(SettlementEconomyDiagnostics {
        food: food.map_or(
            SettlementFoodCoverageView::Unavailable,
            SettlementFoodCoverageView::Coverage,
        ),
        sleep: Some(collect_settlement_sleep_debt_diagnostics(
            queries, settlement,
        )),
        source_mix: source_mix_view,
        forestry: queries
            .recipes
            .economy
            .collect_forestry_management(settlement),
        pending_timber_recovery: queries.recipes.economy.collect_pending_timber_recovery(),
        shortages: if shortages.is_empty() {
            SettlementShortagesView::Met
        } else {
            SettlementShortagesView::Entries(shortages)
        },
    })
}

fn collect_settlement_sleep_debt_diagnostics(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
) -> SettlementSleepDebtDiagnostics {
    let fatigue_policy = queries.need_catalog.fatigue_performance_policy();
    let mut total_rest = 0.0;
    let mut total_citizens = 0u32;
    let mut exhausted_citizens = 0u32;
    let mut active_sleepers = 0u32;
    let mut sheltered_sleepers = 0u32;

    for (belongs_to, needs, active_timed, inside_building) in &queries.citizens {
        if belongs_to.settlement() != settlement {
            continue;
        }
        total_citizens = total_citizens.saturating_add(1);
        let rest = *needs.get(need_ids::REST);
        total_rest += rest.current.max(0.0);
        if fatigue_policy.band_for_rest_state(rest) >= FatigueBand::Exhausted {
            exhausted_citizens = exhausted_citizens.saturating_add(1);
        }
        if active_timed.is_some_and(|timed| timed.activity.as_any().is::<RestWork>()) {
            active_sleepers = active_sleepers.saturating_add(1);
            if inside_building.is_some() {
                sheltered_sleepers = sheltered_sleepers.saturating_add(1);
            }
        }
    }

    let mut sleep_slot_capacity = 0u32;
    let mut bed_capacity = 0u32;
    let mut has_beds = false;
    let mut best_shelter_quality = None::<f32>;
    for (belongs_to, shelter_capacity, rest_quality, rest_spots) in &queries.shelters {
        if belongs_to.settlement() != settlement {
            continue;
        }
        sleep_slot_capacity =
            sleep_slot_capacity.saturating_add(u32::from(shelter_capacity.sleep_slot_capacity()));
        let fallback_quality = rest_quality.map_or(1.0, |quality| quality.multiplier.max(0.0));
        best_shelter_quality = Some(
            best_shelter_quality
                .unwrap_or(0.0)
                .max(fallback_quality.max(1.0)),
        );
        if let Some(rest_spots) = rest_spots {
            has_beds = true;
            bed_capacity = bed_capacity.saturating_add(rest_spots.len() as u32);
            for (_, spot) in rest_spots.iter() {
                best_shelter_quality = Some(
                    best_shelter_quality
                        .unwrap_or(0.0)
                        .max(spot.quality_multiplier.max(0.0)),
                );
            }
        }
    }

    let average_rest_tenths = if total_citizens == 0 {
        0
    } else {
        ((total_rest * 10.0) / total_citizens as f32).round() as u32
    };

    SettlementSleepDebtDiagnostics {
        average_rest_tenths,
        exhausted_citizens,
        total_citizens,
        active_sleepers,
        sheltered_sleepers,
        sleep_slot_capacity,
        bed_capacity: has_beds.then_some(bed_capacity),
        slot_shortage: total_citizens.saturating_sub(sleep_slot_capacity),
        best_shelter_quality_tenths: best_shelter_quality
            .map(|quality| (quality * 10.0).round() as u32),
    }
}

pub fn collect_settlement_food_diagnostics(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
    harvest_sources: &[HarvestSourceFacetsState],
) -> Option<FoodDiagnostics> {
    let harvest_source_cache = collect_harvest_source_diagnostics_cache(queries, harvest_sources);
    collect_food_diagnostics_with_cache(queries, settlement, harvest_source_cache.as_ref())
}

#[cfg(test)]
pub fn collect_food_diagnostics(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
) -> Option<FoodDiagnostics> {
    let sources = queries.recipes.economy.collect_harvest_sources();
    collect_settlement_food_diagnostics(queries, settlement, sources.as_slice())
}

pub fn collect_food_diagnostics_with_cache(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
    harvest_source_cache: Option<&HarvestSourceDiagnosticsCache<'_, '_>>,
) -> Option<FoodDiagnostics> {
    let game_time = queries.game_time.as_deref().copied().unwrap_or_default();
    let targets = queries.settlement_targets.get(settlement).ok()?.clone();
    let storage = queries.storage_summaries.get(settlement).ok().cloned()?;
    let living_population = queries.recipes.economy.count_living_population(settlement);
    let plan = derive_food_reserve_plan(&targets, living_population);
    let protected_dual_use_amounts =
        collect_protected_seed_amounts(queries, settlement, game_time.season(), &storage);
    let built_workstations = queries
        .recipes
        .economy
        .settlement_built_building_kinds(settlement);
    let food_security = FoodSecurityProjectionContext {
        living_population,
        recipe_catalog: Some(queries.recipes.recipe_catalog()),
        economy_policy: Some(&queries.economy_policy),
        protected_dual_use_amounts: Some(&protected_dual_use_amounts),
        unlock_state: queries.recipes.settlement_unlock_state(settlement),
        construction_catalog: queries.construction_catalog.as_deref(),
        built_workstations: Some(built_workstations.as_slice()),
    };
    let snapshot = owned_food_security_snapshot(&storage, &queries.resource_catalog, food_security);
    let (source_mix, _) = collect_settlement_source_mix(queries, harvest_source_cache);
    let workstation_output_reservations =
        collect_settlement_workstation_output_reservations(queries, settlement);
    let workstations = queries
        .recipes
        .food_availability_workstations(settlement, &workstation_output_reservations);
    let availability = food_availability_projection(
        &storage,
        &queries.resource_catalog,
        FoodAvailabilityProjectionContext {
            food_security,
            workstations: workstations.as_slice(),
        },
    );
    let conversion_blockers = collect_food_conversion_blockers(
        &queries.resource_catalog,
        &snapshot,
        &protected_dual_use_amounts,
    );
    let public_storage = queries
        .recipes
        .economy
        .collect_public_storage_state(settlement);
    let processing_status = dominant_food_processing_status(
        queries,
        settlement,
        &storage,
        &protected_dual_use_amounts,
        food_security,
        public_storage,
        &source_mix,
    );
    let food_sources = collect_navigation_food_sources(queries, harvest_source_cache)?;

    Some(build_food_diagnostics(&FoodCoverageInputs {
        season: game_time.season(),
        next_season: game_time.season().next(),
        formatted_date: game_time.format_date(),
        fetchable_ready_owned: availability.fetchable_ready_owned,
        total_ready_owned: availability
            .fetchable_ready_owned
            .saturating_add(availability.stranded_output_ready_owned)
            .saturating_add(availability.pending_ready_to_unload_owned),
        ready_target: plan.fresh_edible_target,
        fetchable_stable_ready_owned: availability.fetchable_stable_ready_owned,
        stable_target: plan.preserved_edible_target,
        convertible_owned: availability.practical_stable_convertible_owned,
        fresh_owned: availability.fetchable_ready_owned,
        fresh_target: plan.fresh_edible_target,
        preserved_owned: availability.fetchable_stable_ready_owned,
        preserved_target: plan.preserved_edible_target,
        emergency_owned: availability.emergency_owned,
        stable_ready_meal_value: availability.fetchable_stable_ready_meal_value,
        practical_stable_convertible_meal_value: availability
            .practical_stable_convertible_meal_value,
        stable_meal_value_target: plan.preserved_meal_value_target,
        ready_coverage_days_tenths: coverage_days_tenths(
            availability.fetchable_ready_meal_value,
            living_population,
        ),
        survival_coverage_days_tenths: coverage_days_tenths(
            availability
                .total_owned_ready_meal_value
                .saturating_add(availability.emergency_meal_value),
            living_population,
        ),
        recent_spoilage_loss: queries
            .spoilage_trackers
            .get(settlement)
            .ok()
            .map_or(0, |tracker| {
                recent_food_spoilage_loss(
                    tracker,
                    &queries.resource_catalog,
                    &queries.economy_policy,
                )
            }),
        public_storage,
        food_sources,
        processing_status,
        conversion_blockers,
        stranded_output_ready_owned: availability.stranded_output_ready_owned,
        pending_ready_to_unload_owned: availability.pending_ready_to_unload_owned,
    }))
}

const fn coverage_days_tenths(meal_value: u32, living_population: u32) -> u32 {
    if living_population == 0 {
        meal_value
    } else {
        meal_value / living_population
    }
}

fn collect_food_conversion_blockers(
    resource_catalog: &ResourceCatalog,
    snapshot: &FoodSecuritySnapshot,
    protected_dual_use_amounts: &BTreeMap<ResourceId, u32>,
) -> Vec<FoodConversionBlocker> {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    let mut blockers = protected_dual_use_amounts
        .iter()
        .filter_map(|(resource, amount)| {
            (*amount > 0
                && !taxonomy_queries.is_immediate_edible_food(resource_catalog, *resource)
                && is_food_processing_input(*resource, resource_catalog))
            .then_some(FoodConversionBlocker {
                source_resource: *resource,
                next_recipe: None,
                kind: FoodConversionBlockerKind::ProtectedSeedStock,
            })
        })
        .collect::<Vec<_>>();

    blockers.extend(
        snapshot
            .convertible_blockers
            .iter()
            .map(|blocker| FoodConversionBlocker {
                source_resource: blocker.source_resource,
                next_recipe: blocker.next_recipe,
                kind: match blocker.blocker {
                    FoodSecurityConvertibleBlockerKind::LockedRecipe => {
                        FoodConversionBlockerKind::LockedRecipe
                    }
                    FoodSecurityConvertibleBlockerKind::MissingWorkstation => {
                        FoodConversionBlockerKind::MissingWorkstation
                    }
                    FoodSecurityConvertibleBlockerKind::InactiveWorkstation => {
                        FoodConversionBlockerKind::InactiveWorkstation
                    }
                    FoodSecurityConvertibleBlockerKind::ProtectedDualUseStock => {
                        FoodConversionBlockerKind::ProtectedSeedStock
                    }
                    FoodSecurityConvertibleBlockerKind::NoMealValueOutput => {
                        FoodConversionBlockerKind::NoMealValueOutput
                    }
                    FoodSecurityConvertibleBlockerKind::MissingInput => {
                        FoodConversionBlockerKind::MissingInput
                    }
                    FoodSecurityConvertibleBlockerKind::MissingRecipeChain => {
                        FoodConversionBlockerKind::MissingRecipeChain
                    }
                    FoodSecurityConvertibleBlockerKind::AmbiguousChain => {
                        FoodConversionBlockerKind::AmbiguousChain
                    }
                    FoodSecurityConvertibleBlockerKind::CyclicChain => {
                        FoodConversionBlockerKind::CyclicChain
                    }
                },
            }),
    );
    blockers.sort_by_key(|blocker| {
        (
            blocker_priority(blocker.kind),
            resource_catalog.key(blocker.source_resource),
            blocker.next_recipe.map(RecipeId::raw).unwrap_or(usize::MAX),
        )
    });
    blockers.dedup();
    blockers
}

const fn blocker_priority(kind: FoodConversionBlockerKind) -> u8 {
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

fn dominant_food_processing_status(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
    storage: &SettlementStorageSummary,
    protected_dual_use_amounts: &BTreeMap<ResourceId, u32>,
    food_security: FoodSecurityProjectionContext<'_>,
    public_storage: PublicStorageState,
    source_mix: &[(ResourceId, ResourceSourceStatus)],
) -> Option<FoodConversionBlocker> {
    let recipe_catalog = queries.recipes.recipe_catalog();
    let planner = FoodRecipeChainPlanner::new(&queries.resource_catalog, recipe_catalog);
    let taxonomy_queries = default_resource_taxonomy_query_service();
    let mut best = None::<(ResourceId, FoodRecipeChainPlan)>;

    for (resource, summary) in storage.iter() {
        let protected_dual_use_amount = protected_dual_use_amounts
            .get(&resource)
            .copied()
            .unwrap_or_default()
            .min(summary.total_owned);
        let convertible_owned = summary
            .total_owned
            .saturating_sub(protected_dual_use_amount);
        if convertible_owned == 0
            || taxonomy_queries.is_immediate_edible_food(&queries.resource_catalog, resource)
            || !is_food_processing_input(resource, &queries.resource_catalog)
        {
            continue;
        }

        for output_kind in [FoodChainOutputKind::Fresh, FoodChainOutputKind::Preserved] {
            let Ok(plan) = planner.choose_plan(resource, output_kind) else {
                continue;
            };
            let source_units_used = (convertible_owned / plan.source_units_per_run)
                .saturating_mul(plan.source_units_per_run);
            if source_units_used == 0
                || practical_food_security_blocker(
                    &planner,
                    recipe_catalog,
                    food_security,
                    resource,
                    output_kind,
                )
                .is_some()
            {
                continue;
            }

            if best.is_none_or(|(_, current)| better_processing_plan(plan, current)) {
                best = Some((resource, plan));
            }
        }
    }

    let (source_resource, plan) = best?;
    Some(FoodConversionBlocker {
        source_resource,
        next_recipe: Some(plan.next_recipe),
        kind: practical_food_processing_kind(
            queries,
            settlement,
            public_storage,
            source_mix,
            plan.next_recipe,
        ),
    })
}

fn better_processing_plan(left: FoodRecipeChainPlan, right: FoodRecipeChainPlan) -> bool {
    let left_efficiency =
        u64::from(left.meal_value_per_run) * u64::from(right.source_units_per_run);
    let right_efficiency =
        u64::from(right.meal_value_per_run) * u64::from(left.source_units_per_run);

    if left_efficiency != right_efficiency {
        return left_efficiency > right_efficiency;
    }

    let left_priority = match left.output_kind {
        FoodChainOutputKind::Preserved => 0,
        FoodChainOutputKind::Fresh => 1,
    };
    let right_priority = match right.output_kind {
        FoodChainOutputKind::Preserved => 0,
        FoodChainOutputKind::Fresh => 1,
    };

    (
        left_priority,
        left.hops,
        left.next_recipe.raw(),
        left.target_resource,
    ) < (
        right_priority,
        right.hops,
        right.next_recipe.raw(),
        right.target_resource,
    )
}

fn practical_food_processing_kind(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
    public_storage: PublicStorageState,
    source_mix: &[(ResourceId, ResourceSourceStatus)],
    recipe: RecipeId,
) -> FoodConversionBlockerKind {
    if let Some((_, blocker)) = queries
        .recipes
        .economy
        .active_recipe_execution_status(settlement, recipe)
    {
        return blocker.map_or(
            FoodConversionBlockerKind::ProcessingReady,
            |blocker| match blocker {
                JobBlocker::DestinationFull { .. }
                | JobBlocker::WorkstationInvalid {
                    reason: WorkstationJobBlocker::OutputBlocked,
                    ..
                } => FoodConversionBlockerKind::OutputBlocked,
                JobBlocker::WorkstationInvalid {
                    reason: WorkstationJobBlocker::MissingWorkbenchInputs,
                    ..
                } => FoodConversionBlockerKind::MissingInput,
                JobBlocker::RouteUnavailable { .. }
                | JobBlocker::WorkstationInvalid { .. }
                | JobBlocker::MissingTool { .. }
                | JobBlocker::SourceDepleted { .. }
                | JobBlocker::SourceProtectedForFood { .. }
                | JobBlocker::SourceRegrowing { .. }
                | JobBlocker::ConstructionSiteInvalid { .. } => {
                    FoodConversionBlockerKind::InactiveWorkstation
                }
            },
        );
    }

    if queries
        .recipes
        .missing_recipe_input_status(settlement, recipe, public_storage, source_mix)
        .is_some()
    {
        FoodConversionBlockerKind::MissingInput
    } else if queries
        .recipes
        .settlement_lacks_recipe_capable_workers(settlement)
    {
        FoodConversionBlockerKind::WorkerCapabilityRequired
    } else {
        FoodConversionBlockerKind::ProcessingReady
    }
}

fn recent_food_spoilage_loss(
    tracker: &SettlementSpoilageLossTracker,
    resource_catalog: &ResourceCatalog,
    economy_policy: &EconomyPolicy,
) -> u32 {
    let food_family = resource_catalog
        .resolve_family("food")
        .expect("food family should exist in the active resource catalog");

    resource_catalog
        .iter()
        .filter(|resource| resource_catalog.family(*resource) == food_family)
        .filter_map(|resource| economy_policy.spoilage_loss_category(resource))
        .collect::<HashSet<_>>()
        .into_iter()
        .map(|category| tracker.recent_loss(category))
        .sum()
}

fn collect_navigation_food_sources(
    queries: &EconomyDiagnosticsSnapshotQueries,
    harvest_source_cache: Option<&HarvestSourceDiagnosticsCache<'_, '_>>,
) -> Option<FoodSourceStatus> {
    let harvest_source_cache = harvest_source_cache?;
    Some(
        queries
            .recipes
            .economy
            .collect_food_source_status_from_sources(
                harvest_source_cache.harvest_sources,
                harvest_source_cache.navigation,
                &harvest_source_cache.occupied_cells,
            ),
    )
}

fn collect_protected_seed_amounts(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
    current_season: Season,
    storage: &SettlementStorageSummary,
) -> BTreeMap<ResourceId, u32> {
    let seed_reservations = collect_settlement_seed_reservations(queries, settlement);
    let Some(crop_catalog) = queries.crop_catalog.as_deref() else {
        return seed_reservations;
    };
    let seed_fields = queries
        .fields
        .iter()
        .filter_map(|(belongs_to, crop, footprint, stage)| {
            (belongs_to.settlement() == settlement).then_some(SeedDemandFieldRow {
                crop: crop.0,
                area: footprint.area(),
                lifecycle_stage: *stage,
            })
        })
        .collect::<Vec<_>>();
    let public_amounts = storage.fetchable_public_amounts();

    build_protected_seed_amounts(
        seed_fields.as_slice(),
        current_season,
        &public_amounts,
        &seed_reservations,
        crop_catalog,
    )
}

fn collect_settlement_seed_reservations(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
) -> BTreeMap<ResourceId, u32> {
    let Ok(members) = queries.reservation_members.get(settlement) else {
        return BTreeMap::new();
    };

    let mut seed_reserved = BTreeMap::new();
    for reservation_entity in members.iter() {
        let Ok((target, reservation, state)) = queries.reservations.get(reservation_entity) else {
            continue;
        };
        if !state.is_active()
            || reservation.kind != ReservationKind::Source
            || reservation.purpose != reservation_purposes::SEED_SOURCE
        {
            continue;
        }
        let Ok(access) = queries.reservation_targets.get(target.target()) else {
            continue;
        };
        if *access != StorageAccess::Public {
            continue;
        }

        seed_reserved
            .entry(reservation.resource)
            .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
            .or_insert(reservation.amount);
    }

    seed_reserved
}

fn collect_settlement_workstation_output_reservations(
    queries: &EconomyDiagnosticsSnapshotQueries,
    settlement: Entity,
) -> HashMap<Entity, BTreeMap<ResourceId, u32>> {
    let Ok(members) = queries.reservation_members.get(settlement) else {
        return HashMap::new();
    };

    let mut reserved_output = HashMap::new();
    for reservation_entity in members.iter() {
        let Ok((target, reservation, state)) = queries.reservations.get(reservation_entity) else {
            continue;
        };
        if !state.is_active()
            || reservation.kind != ReservationKind::Source
            || reservation.purpose != reservation_purposes::WORKSTATION_OUTPUT_SOURCE
        {
            continue;
        }

        reserved_output
            .entry(target.target())
            .or_insert_with(BTreeMap::new)
            .entry(reservation.resource)
            .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
            .or_insert(reservation.amount);
    }

    reserved_output
}

fn collect_settlement_source_mix(
    queries: &EconomyDiagnosticsSnapshotQueries,
    harvest_source_cache: Option<&HarvestSourceDiagnosticsCache<'_, '_>>,
) -> (
    Vec<(ResourceId, ResourceSourceStatus)>,
    SettlementSourceMixView,
) {
    harvest_source_cache.map_or_else(
        || (Vec::new(), SettlementSourceMixView::Unavailable),
        |harvest_source_cache| {
            let source_mix = queries.recipes.economy.collect_source_mix_from_sources(
                harvest_source_cache.harvest_sources,
                harvest_source_cache.navigation,
                &harvest_source_cache.occupied_cells,
            );
            let source_mix_view = if source_mix.is_empty() {
                SettlementSourceMixView::Empty
            } else {
                SettlementSourceMixView::Entries(source_mix.clone())
            };
            (source_mix, source_mix_view)
        },
    )
}

fn collect_harvest_source_diagnostics_cache<'query, 'sources>(
    queries: &'query EconomyDiagnosticsSnapshotQueries,
    harvest_sources: &'sources [HarvestSourceFacetsState],
) -> Option<HarvestSourceDiagnosticsCache<'query, 'sources>> {
    let navigation = queries.navigation.single().ok()?;
    let occupied_cells = queries
        .recipes
        .economy
        .collect_occupied_navigation_cells(navigation);

    Some(HarvestSourceDiagnosticsCache {
        navigation,
        occupied_cells,
        harvest_sources,
    })
}

fn build_shortage_diagnostics(
    presentation_catalog: &ResourcePresentationCatalog,
    queries: &RecipeStatusQueries,
    settlement: Entity,
    targets: &SettlementResourceTargets,
    storage: &SettlementStorageSummary,
    public_storage: PublicStorageState,
    source_mix: &[(ResourceId, ResourceSourceStatus)],
) -> Vec<SettlementResourceDiagnostic> {
    let mut shortages = presentation_catalog
        .target_resources()
        .filter_map(|resource| {
            let target = targets.get(resource).unwrap_or_default();
            let owned = storage
                .get(resource)
                .map_or(0, |summary| summary.total_owned);
            let deficit = target.saturating_sub(owned);

            (deficit > 0).then_some(SettlementResourceShortage {
                resource,
                owned,
                target,
                deficit,
            })
        })
        .collect::<Vec<_>>();
    shortages.sort_by_key(|shortage| {
        (
            std::cmp::Reverse(shortage.deficit),
            std::cmp::Reverse(shortage.target),
            shortage.resource,
        )
    });

    shortages
        .into_iter()
        .map(|shortage| {
            let status = shortage_status(queries, settlement, public_storage, source_mix, shortage);
            SettlementResourceDiagnostic { shortage, status }
        })
        .collect()
}

fn shortage_status(
    queries: &RecipeStatusQueries,
    settlement: Entity,
    public_storage: PublicStorageState,
    source_mix: &[(ResourceId, ResourceSourceStatus)],
    shortage: SettlementResourceShortage,
) -> SettlementResourceStatusView {
    production_support_status(
        queries,
        settlement,
        public_storage,
        source_mix,
        shortage.resource,
    )
    .map_or_else(
        || {
            SettlementResourceStatusView::Source(collect_resource_source_availability(
                shortage.resource,
                public_storage,
                find_source_status(source_mix, shortage.resource),
            ))
        },
        SettlementResourceStatusView::Recipe,
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::gameplay::catalog::economy_policy::{
        EconomyPolicyAsset, SpoilageLossCategoryPolicyAsset, SpoilageLossCategoryQueryAsset,
    };
    use crate::gameplay::construction::components::PublicStorageCapacity;
    use crate::gameplay::construction::workstation::{
        WorkstationBufferEntities, WorkstationBufferOwner, WorkstationCapacity,
        WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities,
        WorkstationWorkbenchLifecycle, WorkstationWorkbenchSlot,
    };
    use crate::gameplay::economy::test_support::test_node_catalog;
    use crate::gameplay::ui::testing::UiHudFixture;

    fn authored_policy_asset() -> EconomyPolicyAsset {
        ron::from_str(
            &fs::read_to_string("assets/data/economy/policy.ron")
                .expect("tests should read the authored economy policy asset"),
        )
        .expect("tests should parse the authored economy policy asset")
    }

    fn baseline_food_diagnostics(
        season: Season,
        reserve_days: u32,
        stock: &[(ResourceId, u32)],
    ) -> FoodDiagnostics {
        let mut fixture = UiHudFixture::new();
        fixture.with_navigation(UVec2::new(4, 4)).season(season, 40);
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.citizen("Bram", GridPosition::new(2, 1));
        for (resource, amount) in stock {
            fixture.stock(*resource, *amount, *amount);
        }
        let settlement = fixture.settlement();
        fixture
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("fixture settlement should keep resource targets")
            .set_reserve_days(reserve_days);

        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        collect_food_diagnostics(&queries, settlement)
            .expect("baseline fixture should expose food diagnostics")
    }

    fn workstation_output_inventory_mut(
        world: &mut World,
        workstation: Entity,
    ) -> Mut<'_, Inventory> {
        let output = world
            .get::<WorkstationBufferEntities>(workstation)
            .expect("workstation should expose buffer entities")
            .output();
        world.get_mut::<Inventory>(output).unwrap()
    }

    fn install_single_workbench_runtime(world: &mut World, workstation: Entity) -> Entity {
        let input = world
            .spawn((Inventory::default(), WorkstationBufferOwner(workstation)))
            .id();
        let output = world
            .spawn((Inventory::default(), WorkstationBufferOwner(workstation)))
            .id();
        let workbench = world
            .spawn((
                ChildOf(workstation),
                Inventory::default(),
                WorkstationWorkbenchSlot(0),
                WorkstationWorkbenchLifecycle::Unassigned,
            ))
            .id();

        world.entity_mut(workstation).insert((
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 8,
            },
            WorkstationBufferEntities::new(input, output),
            WorkstationWorkbenchEntities::new([workbench]),
            ConstructionState::Completed,
        ));
        workbench
    }

    fn workstation_workbenches(world: &World, workstation: Entity) -> Vec<Entity> {
        world
            .get::<WorkstationWorkbenchEntities>(workstation)
            .map_or_else(Vec::new, |workbenches| workbenches.iter().collect())
    }

    #[test]
    fn economy_and_food_diagnostics_return_none_when_storage_summary_is_missing() {
        let mut fixture = UiHudFixture::new();
        let settlement = fixture.settlement();
        fixture
            .world_mut()
            .entity_mut(settlement)
            .remove::<SettlementStorageSummary>();

        let diagnostics = fixture.diagnostics();

        assert!(
            diagnostics.economy.is_none(),
            "economy diagnostics should be None when SettlementStorageSummary is absent, \
             not silently collapsed to empty storage"
        );
        assert!(
            diagnostics.settlement.is_some(),
            "settlement itself should still be present"
        );
    }

    #[test]
    fn recent_food_spoilage_loss_follows_authored_policy_categories_not_vanilla_ids() {
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        let node_catalog = test_node_catalog();
        let mut asset = authored_policy_asset();
        asset.spoilage_loss_categories = vec![SpoilageLossCategoryPolicyAsset {
            category: String::from("stored_food"),
            query: SpoilageLossCategoryQueryAsset::Family(ResourceFamily::from_authored_key(
                "food",
            )),
        }];
        let policy = EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog).unwrap();
        let mut tracker = SettlementSpoilageLossTracker::default();
        tracker.record_loss(
            SettlementSpoilageLossCategoryId::from_authored_key("stored_food"),
            5,
            2,
        );

        assert_eq!(
            recent_food_spoilage_loss(&tracker, &resource_catalog, &policy),
            5
        );
    }

    #[test]
    fn collect_food_diagnostics_tracks_emergency_food_separately_from_normal_reserves() {
        let mut fixture = UiHudFixture::new();
        fixture.with_navigation(UVec2::new(4, 4));
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.citizen("Bram", GridPosition::new(2, 1));
        fixture.stock(test_id("barley_sheaf"), 6, 6);

        let settlement = fixture.settlement();
        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

        assert_eq!(diagnostics.fresh_owned, 0);
        assert_eq!(diagnostics.preserved_owned, 0);
        assert_eq!(diagnostics.emergency_owned, 6);
        assert_eq!(diagnostics.ready_coverage_days_tenths, 0);
        assert_eq!(diagnostics.survival_coverage_days_tenths, 15);
        assert!(diagnostics.only_emergency_food_remaining);
        assert_eq!(diagnostics.stranded_output_ready_owned, 0);
        assert_eq!(diagnostics.pending_ready_to_unload_owned, 0);
    }

    #[test]
    fn diagnostics_use_immediate_edible_food_for_direct_coverage() {
        let dried_only =
            baseline_food_diagnostics(Season::Autumn, 3, &[(test_id("dried_fish"), 4)]);
        assert_eq!(dried_only.fresh_owned, 4);
        assert_eq!(dried_only.fetchable_ready_owned, 4);
        assert_eq!(dried_only.total_ready_owned, 4);
        assert_eq!(dried_only.preserved_owned, 4);
        assert_eq!(dried_only.fetchable_stable_ready_owned, 4);
        assert_eq!(dried_only.emergency_owned, 0);
        assert_eq!(dried_only.practical_stable_convertible_owned, 0);
        assert_eq!(dried_only.ready_coverage_days_tenths, 20);
        assert_eq!(dried_only.survival_coverage_days_tenths, 20);
        assert_eq!(dried_only.winter_readiness, WinterReadiness::Ready);

        let porridge_only =
            baseline_food_diagnostics(Season::Autumn, 3, &[(test_id("barley_porridge"), 4)]);
        assert_eq!(porridge_only.fresh_owned, 4);
        assert_eq!(porridge_only.preserved_owned, 0);
        assert_eq!(porridge_only.emergency_owned, 0);
        assert_eq!(porridge_only.ready_coverage_days_tenths, 20);
        assert_eq!(porridge_only.survival_coverage_days_tenths, 20);
        assert_eq!(porridge_only.winter_readiness, WinterReadiness::Low);

        let grain_only =
            baseline_food_diagnostics(Season::Autumn, 3, &[(test_id("barley_grain"), 6)]);
        assert_eq!(grain_only.fresh_owned, 0);
        assert_eq!(grain_only.fetchable_ready_owned, 0);
        assert_eq!(grain_only.total_ready_owned, 0);
        assert_eq!(grain_only.preserved_owned, 0);
        assert_eq!(grain_only.emergency_owned, 0);
        assert_eq!(grain_only.practical_stable_convertible_owned, 0);
        assert_eq!(grain_only.ready_coverage_days_tenths, 0);
        assert_eq!(grain_only.survival_coverage_days_tenths, 0);
        assert_eq!(grain_only.winter_readiness, WinterReadiness::Low);

        let sheaves_only =
            baseline_food_diagnostics(Season::Autumn, 3, &[(test_id("barley_sheaf"), 6)]);
        assert_eq!(sheaves_only.fresh_owned, 0);
        assert_eq!(sheaves_only.preserved_owned, 0);
        assert_eq!(sheaves_only.emergency_owned, 6);
        assert_eq!(sheaves_only.ready_coverage_days_tenths, 0);
        assert_eq!(sheaves_only.survival_coverage_days_tenths, 15);
        assert_eq!(sheaves_only.winter_readiness, WinterReadiness::Low);

        let grain_plus_porridge = baseline_food_diagnostics(
            Season::Autumn,
            3,
            &[
                (test_id("barley_grain"), 6),
                (test_id("barley_porridge"), 4),
            ],
        );
        assert_eq!(grain_plus_porridge.fresh_owned, 4);
        assert_eq!(grain_plus_porridge.preserved_owned, 0);
        assert_eq!(grain_plus_porridge.emergency_owned, 0);
        assert_eq!(grain_plus_porridge.ready_coverage_days_tenths, 20);
        assert_eq!(grain_plus_porridge.survival_coverage_days_tenths, 20);
        assert_eq!(grain_plus_porridge.winter_readiness, WinterReadiness::Low);

        let sheaves_plus_porridge = baseline_food_diagnostics(
            Season::Autumn,
            3,
            &[
                (test_id("barley_sheaf"), 6),
                (test_id("barley_porridge"), 4),
            ],
        );
        assert_eq!(sheaves_plus_porridge.fresh_owned, 4);
        assert_eq!(sheaves_plus_porridge.preserved_owned, 0);
        assert_eq!(sheaves_plus_porridge.emergency_owned, 6);
        assert_eq!(sheaves_plus_porridge.ready_coverage_days_tenths, 20);
        assert_eq!(sheaves_plus_porridge.survival_coverage_days_tenths, 35);
        assert!(!sheaves_plus_porridge.only_emergency_food_remaining);

        let sheaves_plus_dried = baseline_food_diagnostics(
            Season::Autumn,
            3,
            &[(test_id("barley_sheaf"), 6), (test_id("dried_fish"), 2)],
        );
        assert_eq!(sheaves_plus_dried.fresh_owned, 2);
        assert_eq!(sheaves_plus_dried.preserved_owned, 2);
        assert_eq!(sheaves_plus_dried.emergency_owned, 6);
        assert_eq!(sheaves_plus_dried.ready_coverage_days_tenths, 10);
        assert_eq!(sheaves_plus_dried.survival_coverage_days_tenths, 25);
        assert!(!sheaves_plus_dried.only_emergency_food_remaining);
    }

    #[test]
    fn diagnostics_mark_practical_grain_potential_as_winter_ready_once_cooking_is_available() {
        let mut fixture = UiHudFixture::new();
        fixture
            .with_navigation(UVec2::new(4, 4))
            .season(Season::Autumn, 40);
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.citizen("Bram", GridPosition::new(2, 1));
        fixture.public_stash(GridPosition::new(1, 1));
        fixture.stock(test_id("barley_grain"), 4, 4);
        fixture.unlock(FOOD_PREPARATION);
        fixture.unlock(GRAIN_PREPARATION);
        fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(0, 0),
        );
        let settlement = fixture.settlement();
        fixture
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("fixture settlement should keep resource targets")
            .set_reserve_days(3);

        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

        assert_eq!(diagnostics.winter_readiness, WinterReadiness::Ready);
        assert_eq!(diagnostics.total_ready_owned, 0);
        assert_eq!(diagnostics.fetchable_ready_owned, 0);
        assert_eq!(diagnostics.practical_stable_convertible_owned, 4);
        assert_eq!(diagnostics.practical_stable_convertible_meal_value, 40);
        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::Conversion(FoodConversionBlocker {
                source_resource: test_id("barley_grain"),
                next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
                kind: FoodConversionBlockerKind::ProcessingReady,
            }))
        );
    }

    #[test]
    fn collect_food_diagnostics_reports_workstation_output_ready_meals() {
        let mut fixture = UiHudFixture::new();
        fixture.with_navigation(UVec2::new(4, 4));
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.public_stash(GridPosition::new(1, 1));
        let campfire = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(0, 0),
        );
        install_single_workbench_runtime(fixture.world_mut(), campfire);
        workstation_output_inventory_mut(fixture.world_mut(), campfire)
            .add_stable(test_id("cooked_fish"), 2);

        let settlement = fixture.settlement();
        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

        assert_eq!(diagnostics.fetchable_ready_owned, 0);
        assert_eq!(diagnostics.total_ready_owned, 2);
        assert_eq!(diagnostics.stranded_output_ready_owned, 2);
        assert_eq!(diagnostics.pending_ready_to_unload_owned, 0);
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
    fn collect_food_diagnostics_prefers_raw_fish_processing_when_cooking_is_viable() {
        let mut fixture = UiHudFixture::new();
        fixture.with_navigation(UVec2::new(4, 4));
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.public_stash(GridPosition::new(1, 1));
        fixture.stock(test_id("raw_fish"), 3, 3);
        fixture.unlock(FOOD_PREPARATION);
        fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(0, 0),
        );

        let settlement = fixture.settlement();
        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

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
    fn collect_food_diagnostics_prefers_barley_sheaf_processing_when_chain_is_viable() {
        let mut fixture = UiHudFixture::new();
        fixture.with_navigation(UVec2::new(4, 4));
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.public_stash(GridPosition::new(1, 1));
        fixture.stock(test_id("barley_sheaf"), 3, 3);
        fixture.unlock(FOOD_PREPARATION);
        fixture.unlock(GRAIN_PREPARATION);
        fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(0, 0),
        );

        let settlement = fixture.settlement();
        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::Conversion(FoodConversionBlocker {
                source_resource: test_id("barley_sheaf"),
                next_recipe: Some(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
                kind: FoodConversionBlockerKind::ProcessingReady,
            }))
        );
    }

    #[test]
    fn collect_food_diagnostics_reports_storage_blocked_ready_to_unload_meals() {
        let mut fixture = UiHudFixture::new();
        fixture.with_navigation(UVec2::new(4, 4));
        fixture.citizen("Aster", GridPosition::new(1, 1));
        let public_stash = fixture.public_stash(GridPosition::new(1, 1));
        let drying_rack = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("drying_rack"),
            GridPosition::new(0, 0),
        );
        install_single_workbench_runtime(fixture.world_mut(), drying_rack);
        let workbench = workstation_workbenches(fixture.world_mut(), drying_rack)[0];

        {
            let world = fixture.world_mut();
            world
                .entity_mut(public_stash)
                .insert(PublicStorageCapacity(4));
            let capacity = world
                .get::<PublicStorageCapacity>(public_stash)
                .expect("public stash should expose capacity")
                .0;
            world
                .get_mut::<Inventory>(public_stash)
                .expect("public stash should expose inventory")
                .add_stable(test_id("berries"), capacity);
            world.entity_mut(workbench).insert((
                WorkstationWorkbenchLifecycle::ReadyToUnload,
                WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                },
            ));
            world
                .get_mut::<Inventory>(workbench)
                .expect("workbench should expose inventory")
                .add_stable(test_id("dried_fish"), 2);
        }

        let settlement = fixture.settlement();
        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

        assert_eq!(diagnostics.fetchable_ready_owned, 0);
        assert_eq!(diagnostics.total_ready_owned, 2);
        assert_eq!(diagnostics.stranded_output_ready_owned, 0);
        assert_eq!(diagnostics.pending_ready_to_unload_owned, 2);
        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
                stranded_output_owned: 0,
                pending_ready_to_unload_owned: 2,
                storage: Some(StorageConstraint::PublicStorageFull),
            }))
        );
    }

    #[test]
    fn diagnostics_keep_theoretical_only_grain_potential_winter_low_with_a_blocker() {
        let mut fixture = UiHudFixture::new();
        fixture
            .with_navigation(UVec2::new(4, 4))
            .season(Season::Autumn, 40);
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.citizen("Bram", GridPosition::new(2, 1));
        fixture.public_stash(GridPosition::new(1, 1));
        fixture.stock(test_id("barley_grain"), 4, 4);
        fixture.unlock(FOOD_PREPARATION);
        fixture.unlock(GRAIN_PREPARATION);
        let settlement = fixture.settlement();
        fixture
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("fixture settlement should keep resource targets")
            .set_reserve_days(3);

        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

        assert_eq!(diagnostics.winter_readiness, WinterReadiness::Low);
        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::Conversion(FoodConversionBlocker {
                source_resource: test_id("barley_grain"),
                next_recipe: Some(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
                kind: FoodConversionBlockerKind::MissingWorkstation,
            }))
        );
    }

    #[test]
    fn collect_food_diagnostics_surfaces_protected_seed_as_the_top_conversion_blocker() {
        let mut fixture = UiHudFixture::new();
        fixture
            .with_navigation(UVec2::new(4, 4))
            .season(Season::Spring, 0);
        fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.public_stash(GridPosition::new(1, 1));
        fixture.stock(test_id("barley_grain"), 2, 2);
        let settlement = fixture.settlement();
        let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
        fixture.world_mut().spawn((
            Name::new("Food Security Barley Field"),
            CultivatedField,
            FieldCrop(CropId::from_authored_key("barley")),
            footprint.clone(),
            FieldCellStates::from_footprint(&footprint, Season::Spring),
            FieldLifecycleStage::Prepared,
            FieldSeasonalWorkState::new(Season::Spring),
            FieldHarvestState::default(),
            BelongsToSettlement(settlement),
        ));

        let world = fixture.world_mut();
        let mut system_state = SystemState::<EconomyDiagnosticsSnapshotQueries>::new(world);
        let queries = system_state.get(world);
        let diagnostics = collect_food_diagnostics(&queries, settlement)
            .expect("fixture should expose food diagnostics");

        assert_eq!(
            diagnostics.blocker,
            Some(FoodBlocker::Conversion(FoodConversionBlocker {
                source_resource: test_id("barley_grain"),
                next_recipe: None,
                kind: FoodConversionBlockerKind::ProtectedSeedStock,
            }))
        );
    }
}
