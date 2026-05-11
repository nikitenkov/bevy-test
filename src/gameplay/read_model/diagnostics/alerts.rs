use super::*;
use crate::prelude::{ResourceCatalog, ResourceTaxonomyQueryService};

#[derive(SystemParam)]
pub struct SettlementAlertQueries<'w, 's> {
    resource_catalog: Res<'w, ResourceCatalog>,
    taxonomy_queries: Res<'w, ResourceTaxonomyQueryService>,
    storage_summaries: Query<'w, 's, &'static SettlementStorageSummary>,
    public_storages: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static Inventory,
            &'static StorageAccess,
            Option<&'static PublicStorageCapacity>,
        ),
    >,
    construction_sites: Query<
        'w,
        's,
        (
            Entity,
            &'static BelongsToSettlement,
            Option<&'static ConstructionState>,
        ),
        With<ConstructionSite>,
    >,
    citizens: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static LifeState,
            Option<&'static CurrentIntention>,
            Option<&'static Inventory>,
        ),
        With<Citizen>,
    >,
    deaths: Query<'w, 's, &'static BelongsToSettlement, With<DeathRecord>>,
    jobs: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static JobKind,
            &'static JobLifecycle,
            &'static crate::gameplay::jobs::JobSource,
            &'static crate::gameplay::jobs::JobDestination,
        ),
        With<crate::gameplay::settlement::SettlementJob>,
    >,
}

pub fn collect_alert_context(
    queries: &SettlementAlertQueries,
    settlement: Entity,
) -> SettlementAlertContext {
    let summary = queries
        .storage_summaries
        .get(settlement)
        .cloned()
        .unwrap_or_default();
    let fetchable_food = summary
        .iter()
        .filter(|(resource, _summary)| {
            queries
                .taxonomy_queries
                .is_immediate_edible_food(&queries.resource_catalog, *resource)
        })
        .map(|(_resource, summary)| summary.fetchable_public)
        .sum();

    let mut storage_capacity = 0_u32;
    let mut used_public_storage = 0_u32;
    for (belongs_to, inventory, access, capacity) in queries.public_storages.iter() {
        if belongs_to.settlement() != settlement || *access != StorageAccess::Public {
            continue;
        }

        if let Some(capacity) = capacity {
            used_public_storage += inventory.total_amount();
            storage_capacity += capacity.0;
        }
    }

    let mut blocked_construction_sites = 0_u32;
    for (site, belongs_to, state) in queries.construction_sites.iter() {
        if belongs_to.settlement() != settlement {
            continue;
        }

        let state = state.copied().unwrap_or_default();
        if site_is_blocked_without_active_jobs(queries, site, settlement, state) {
            blocked_construction_sites = blocked_construction_sites.saturating_add(1);
        }
    }

    let mut idle_workers = 0_u32;
    for (belongs_to, life_state, intention, inventory) in queries.citizens.iter() {
        if belongs_to.settlement() != settlement || *life_state != LifeState::Alive {
            continue;
        }
        if intention.copied() == Some(CurrentIntention::Idle)
            && inventory.is_none_or(Inventory::is_empty)
        {
            idle_workers = idle_workers.saturating_add(1);
        }
    }

    SettlementAlertContext {
        fetchable_food,
        storage_capacity,
        used_public_storage,
        blocked_construction_sites,
        idle_workers,
        settlement_deaths: u32::try_from(
            queries
                .deaths
                .iter()
                .filter(|belongs_to| belongs_to.settlement() == settlement)
                .count(),
        )
        .unwrap_or(u32::MAX),
    }
}

fn site_is_blocked_without_active_jobs(
    queries: &SettlementAlertQueries,
    site: Entity,
    settlement: Entity,
    state: ConstructionState,
) -> bool {
    if matches!(
        state,
        ConstructionState::UnderConstruction | ConstructionState::Completed
    ) {
        return false;
    }

    !queries
        .jobs
        .iter()
        .any(|(belongs_to, kind, lifecycle, source, destination)| {
            belongs_to.settlement() == settlement
                && !lifecycle.is_terminal()
                && matches!(
                    *kind,
                    JobKind::HaulToConstruction | JobKind::ConstructionWork
                )
                && (destination.0 == JobEndpoint::Entity(site)
                    || source.0 == JobEndpoint::Entity(site))
        })
}

pub fn derive_settlement_alerts(
    context: SettlementAlertContext,
    food: Option<&FoodDiagnostics>,
    blocked_jobs: Option<&BlockedJobSummary>,
) -> Vec<SettlementAlert> {
    derive_settlement_alerts_with_catalog(context, food, blocked_jobs, None)
}

pub fn derive_settlement_alerts_with_catalog(
    context: SettlementAlertContext,
    food: Option<&FoodDiagnostics>,
    blocked_jobs: Option<&BlockedJobSummary>,
    resource_catalog: Option<&ResourceCatalog>,
) -> Vec<SettlementAlert> {
    let mut alerts = Vec::new();

    if context.fetchable_food == 0 {
        alerts.push(SettlementAlert {
            kind: SettlementAlertKind::NoReadyFood,
            message: no_edible_food_message(food, resource_catalog),
        });
    }

    if let Some(food) = food
        && food.winter_readiness == WinterReadiness::Low
    {
        alerts.push(SettlementAlert {
            kind: SettlementAlertKind::WinterReserveLow,
            message: winter_reserve_low_message(food, resource_catalog),
        });
    }

    if context.storage_capacity == 0 || context.used_public_storage >= context.storage_capacity {
        alerts.push(SettlementAlert {
            kind: SettlementAlertKind::NoStorageCapacity,
            message: "Storage full".to_string(),
        });
    }

    if context.blocked_construction_sites > 0 {
        alerts.push(SettlementAlert {
            kind: SettlementAlertKind::BlockedConstruction,
            message: format!(
                "{} blocked site{}",
                context.blocked_construction_sites,
                if context.blocked_construction_sites == 1 {
                    ""
                } else {
                    "s"
                }
            ),
        });
    }

    if context.idle_workers > 0 {
        let blocker_detail = blocked_jobs
            .and_then(|blocked_jobs| blocked_jobs.top_reasons.first())
            .map(|reason| format!("; top blocker: {}", reason.label));
        alerts.push(SettlementAlert {
            kind: SettlementAlertKind::IdleWorkers,
            message: format!(
                "{} idle worker{}{}",
                context.idle_workers,
                if context.idle_workers == 1 { "" } else { "s" },
                blocker_detail.unwrap_or_default()
            ),
        });
    }

    if context.settlement_deaths > 0 {
        alerts.push(SettlementAlert {
            kind: SettlementAlertKind::SettlementDeaths,
            message: format!(
                "{} death{}",
                context.settlement_deaths,
                if context.settlement_deaths == 1 {
                    ""
                } else {
                    "s"
                }
            ),
        });
    }

    alerts
}

fn no_edible_food_message(
    food: Option<&FoodDiagnostics>,
    resource_catalog: Option<&ResourceCatalog>,
) -> String {
    let prefix = food_alert_prefix(food);
    match food {
        Some(food) if food.only_emergency_food_remaining => {
            "No ready food; only emergency food remains".to_string()
        }
        Some(food) => food
            .blocker
            .map(|blocker| {
                format!(
                    "{prefix}; {}",
                    describe_food_alert_blocker(blocker, resource_catalog)
                )
            })
            .unwrap_or_else(|| format!("{prefix} in storage")),
        None => "No food in storage".to_string(),
    }
}

fn food_alert_prefix(food: Option<&FoodDiagnostics>) -> &'static str {
    let Some(food) = food else {
        return "No food";
    };
    if food.fetchable_ready_owned == 0 && food.total_ready_owned > 0 {
        "No fetchable ready food"
    } else if food.total_ready_owned == 0
        && food.practical_stable_convertible_owned == 0
        && !food.only_emergency_food_remaining
    {
        "No food"
    } else {
        "No ready food"
    }
}

fn winter_reserve_low_message(
    food: &FoodDiagnostics,
    resource_catalog: Option<&ResourceCatalog>,
) -> String {
    if food.only_emergency_food_remaining {
        "Winter stores low; only emergency food remains".to_string()
    } else if food.season == Season::Winter && food.relying_on_fresh_in_winter {
        "Winter stores low; living on fresh food".to_string()
    } else if let Some(blocker) = food.blocker {
        format!(
            "Winter stores low; {}",
            describe_food_alert_blocker(blocker, resource_catalog)
        )
    } else {
        "Winter stores low".to_string()
    }
}

fn describe_food_alert_blocker(
    blocker: FoodBlocker,
    resource_catalog: Option<&ResourceCatalog>,
) -> String {
    match blocker {
        FoodBlocker::Storage(StorageConstraint::NoPublicStorage) => {
            "add public storage".to_string()
        }
        FoodBlocker::Storage(StorageConstraint::PublicStorageFull) => "storage full".to_string(),
        FoodBlocker::ReadyMealsBlocked(blocker) => describe_ready_meal_access_alert(blocker),
        FoodBlocker::Conversion(blocker) => {
            describe_food_conversion_alert(blocker, resource_catalog)
        }
        FoodBlocker::NoKnownFoodSources => "no known food providers".to_string(),
        FoodBlocker::Blocked(ResourceNodeBlocker::Depleted) => "food sources depleted".to_string(),
        FoodBlocker::Blocked(ResourceNodeBlocker::Regrowing) => {
            "food sources regrowing".to_string()
        }
        FoodBlocker::Blocked(ResourceNodeBlocker::OutOfSeason) => {
            "food sources out of season".to_string()
        }
        FoodBlocker::Blocked(ResourceNodeBlocker::NoReachableApproach) => {
            "food sources unreachable".to_string()
        }
        FoodBlocker::Blocked(ResourceNodeBlocker::NoReachableBank) => {
            "no reachable fishing bank".to_string()
        }
        FoodBlocker::Blocked(ResourceNodeBlocker::Occupied) => "food sources blocked".to_string(),
    }
}

fn describe_ready_meal_access_alert(blocker: ReadyMealAccessBlocker) -> String {
    match (
        blocker.storage,
        blocker.pending_ready_to_unload_owned > 0,
        blocker.stranded_output_owned > 0,
    ) {
        (Some(StorageConstraint::NoPublicStorage), true, _) => {
            "add public storage to unload ready meals".to_string()
        }
        (Some(StorageConstraint::NoPublicStorage), false, true) => {
            "add public storage for ready meals in workstation output".to_string()
        }
        (Some(StorageConstraint::PublicStorageFull), true, _) => {
            "storage full blocks unloading ready meals".to_string()
        }
        (Some(StorageConstraint::PublicStorageFull), false, true) => {
            "storage full blocks ready meals in workstation output".to_string()
        }
        (None, true, _) => "unload ready meals from workbenches".to_string(),
        (None, false, true) => "haul ready meals from workstation output".to_string(),
        _ => "ready meals blocked at workstations".to_string(),
    }
}

fn describe_food_conversion_alert(
    blocker: FoodConversionBlocker,
    resource_catalog: Option<&ResourceCatalog>,
) -> String {
    let resource = resource_catalog
        .map(|catalog| {
            catalog
                .try_compact_label(blocker.source_resource)
                .map(str::to_lowercase)
                .unwrap_or_else(|| {
                    catalog
                        .display_label(blocker.source_resource)
                        .to_lowercase()
                })
        })
        .unwrap_or_else(|| "food".to_string());

    match blocker.kind {
        FoodConversionBlockerKind::ProcessingReady => format!("{resource} needs processing"),
        FoodConversionBlockerKind::ProtectedSeedStock => "seed reserve protected".to_string(),
        FoodConversionBlockerKind::LockedRecipe => blocker.next_recipe.map_or_else(
            || format!("{resource} needs unlocking"),
            |_| "unlock food prep".to_string(),
        ),
        FoodConversionBlockerKind::MissingWorkstation => {
            format!("{resource} needs a food workstation")
        }
        FoodConversionBlockerKind::InactiveWorkstation => {
            format!("{resource} processing is blocked")
        }
        FoodConversionBlockerKind::WorkerCapabilityRequired => {
            format!("no recipe-capable worker for {resource}")
        }
        FoodConversionBlockerKind::OutputBlocked => {
            format!("{resource} processing output is blocked")
        }
        FoodConversionBlockerKind::MissingInput => {
            format!("{resource} processing is missing ingredients")
        }
        FoodConversionBlockerKind::MissingRecipeChain => format!("no meal path for {resource}"),
        FoodConversionBlockerKind::NoMealValueOutput => {
            format!("{resource} does not become meals")
        }
        FoodConversionBlockerKind::AmbiguousChain | FoodConversionBlockerKind::CyclicChain => {
            format!("{resource} needs processing")
        }
    }
}
