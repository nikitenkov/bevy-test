use std::fmt::Write;

use crate::gameplay::read_model::diagnostics::{
    FoodBlocker, FoodDiagnostics, ForestryManagementView, PendingTimberRecoveryView,
    ReadyMealAccessBlocker, RecipeSupportStatus, ResourceSourceAvailability,
    ResourceSourceAvailabilityView, ResourceSourceKindStatus, ResourceSourceStatus,
    SettlementEconomyDiagnostics, SettlementFoodCoverageView, SettlementResourceDiagnostic,
    SettlementResourceStatusView, SettlementShortagesView, SettlementSleepDebtDiagnostics,
    SettlementSourceMixView, StorageConstraint, WinterReadiness,
};
use crate::gameplay::read_model::hud::{
    format_food_blocker, format_recipe_support_status, format_resource_source_availability,
    format_tenths,
};
use crate::gameplay::ui::ResourceTextFallbackPolicy;
use crate::prelude::*;

use super::model::{InspectionRow, InspectionSpan};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementEconomyRowOptions {
    pub food_label: &'static str,
    pub colon_separated_breakdown: bool,
    pub include_date: bool,
    pub include_food_blocker: bool,
    pub include_top_shortage: bool,
    pub met_message: Option<&'static str>,
}

impl SettlementEconomyRowOptions {
    pub const INSPECTION_OVERVIEW: Self = Self {
        food_label: "Food",
        colon_separated_breakdown: false,
        include_date: false,
        include_food_blocker: true,
        include_top_shortage: false,
        met_message: None,
    };

    pub const TARGET_SUMMARY: Self = Self {
        food_label: "Food cover",
        colon_separated_breakdown: true,
        include_date: true,
        include_food_blocker: true,
        include_top_shortage: true,
        met_message: Some("Targets met. Raise a number only when you want more gathering jobs."),
    };
}

pub fn build_settlement_economy_rows(
    economy: &SettlementEconomyDiagnostics,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
    options: SettlementEconomyRowOptions,
) -> Vec<InspectionRow> {
    let mut rows = Vec::new();
    if let SettlementFoodCoverageView::Coverage(food) = &economy.food {
        let winter_readiness = format_winter_readiness(food);
        if options.include_date {
            rows.push(InspectionRow::text(format!(
                "Date: {}. Winter reserve: {}.",
                food.formatted_date, winter_readiness
            )));
        } else {
            rows.push(InspectionRow::text(format!(
                "Winter reserve: {winter_readiness}."
            )));
        }
        rows.push(InspectionRow::text(format_food_coverage_line(
            food,
            options.food_label,
            options.colon_separated_breakdown,
        )));
        if food.recent_spoilage_loss > 0 {
            rows.push(InspectionRow::text(format!(
                "Recent spoilage: {}.",
                food.recent_spoilage_loss
            )));
        }
        if options.include_food_blocker
            && let Some(blocker) = food.blocker
        {
            rows.push(InspectionRow::text(format!(
                "Food blocker: {}.",
                format_food_blocker(blocker, resource_catalog)
            )));
        }
    }
    if let Some(sleep) = economy.sleep {
        rows.extend(settlement_sleep_debt_rows(sleep));
    }
    if let Some(source_mix_row) = settlement_source_mix_row(&economy.source_mix, resource_catalog) {
        rows.push(source_mix_row);
    }
    if let Some(forestry_row) = forestry_management_row(economy.forestry) {
        rows.push(forestry_row);
    }
    if let Some(pending_timber_row) =
        pending_timber_recovery_row(economy.pending_timber_recovery, resource_catalog)
    {
        rows.push(pending_timber_row);
    }
    match &economy.shortages {
        SettlementShortagesView::Entries(shortages) if !shortages.is_empty() => {
            if options.include_top_shortage
                && let Some(top_shortage) = shortages.first()
            {
                rows.push(top_shortage_row(top_shortage, resource_catalog));
            }
            rows.push(settlement_shortages_row(
                shortages,
                resource_catalog,
                construction_catalog,
            ));
        }
        SettlementShortagesView::Entries(_) => {}
        SettlementShortagesView::Met => {
            if let Some(message) = options.met_message {
                rows.push(InspectionRow::text(message));
            }
        }
    }
    rows
}

fn settlement_sleep_debt_rows(view: SettlementSleepDebtDiagnostics) -> Vec<InspectionRow> {
    vec![
        InspectionRow::text(format!(
            "Sleep debt: avg rest {}, exhausted {}/{}, sleeping {}.",
            format_tenths(view.average_rest_tenths),
            view.exhausted_citizens,
            view.total_citizens,
            view.active_sleepers
        )),
        InspectionRow::text(format_sleep_capacity_line(view)),
    ]
}

fn format_sleep_capacity_line(view: SettlementSleepDebtDiagnostics) -> String {
    if view.sleep_slot_capacity == 0 {
        return format!(
            "Sleep capacity: no shelter slots, shortage {}.",
            view.slot_shortage
        );
    }

    let mut line = format!(
        "Sleep capacity: {}/{} slots used",
        view.sheltered_sleepers, view.sleep_slot_capacity
    );
    if let Some(beds) = view.bed_capacity {
        write!(line, ", {beds} beds").expect("writing to String should succeed");
    }
    if view.slot_shortage > 0 {
        write!(line, ", shortage {}", view.slot_shortage)
            .expect("writing to String should succeed");
    } else {
        line.push_str(", covered");
    }
    if let Some(best_quality) = view.best_shelter_quality_tenths {
        write!(line, ", best quality {}x", format_tenths(best_quality))
            .expect("writing to String should succeed");
    }
    line.push('.');
    line
}

fn pending_timber_recovery_row(
    view: Option<PendingTimberRecoveryView>,
    resource_catalog: &ResourceCatalog,
) -> Option<InspectionRow> {
    let view = view?;
    let wood_logs = resource_catalog.resolve("wood_logs").ok()?;
    let tree_label = if view.tree_count == 1 {
        "tree"
    } else {
        "trees"
    };
    Some(InspectionRow::new(Some("Timber recovery"), {
        let mut spans = resource_spans(
            wood_logs,
            ResourceTextFallbackPolicy::CompactLabel,
            resource_catalog,
        );
        let salvage_text = if view.salvage_source_count == 0 {
            String::new()
        } else if view.salvage_source_count == 1 {
            " 1 salvage source remains live.".to_string()
        } else {
            format!(
                " {} salvage sources remain live.",
                view.salvage_source_count
            )
        };
        spans.push(InspectionSpan::text(format!(
            " {} from {} {}.{} Next {}.",
            view.wood_yield,
            view.tree_count,
            tree_label,
            salvage_text,
            view.next_recovery.format_date()
        )));
        spans
    }))
}

fn forestry_management_row(view: Option<ForestryManagementView>) -> Option<InspectionRow> {
    let view = view?;
    let sapling_label = if view.tendable_saplings == 1 {
        "sapling"
    } else {
        "saplings"
    };
    Some(InspectionRow::text(format!(
        "Forestry: priority {}. {} {} need tending. {} jobs live, {} claimed.",
        view.priority, view.tendable_saplings, sapling_label, view.live_jobs, view.claimed_jobs
    )))
}

fn top_shortage_row(
    shortage: &SettlementResourceDiagnostic,
    resource_catalog: &ResourceCatalog,
) -> InspectionRow {
    let mut spans = resource_spans(
        shortage.shortage.resource,
        ResourceTextFallbackPolicy::SummaryLabel,
        resource_catalog,
    );
    spans.push(InspectionSpan::text(format!(
        " {}/{}",
        shortage.shortage.owned, shortage.shortage.target
    )));
    InspectionRow::new(Some("Top shortage"), spans)
}

fn format_winter_readiness(food: &FoodDiagnostics) -> &'static str {
    match food.winter_readiness {
        WinterReadiness::NotTracking => "not tracking yet",
        WinterReadiness::Ready => "ready",
        WinterReadiness::Low => {
            if food.only_emergency_food_remaining {
                "low; emergency food only"
            } else if food.relying_on_fresh_in_winter {
                "low; living on fresh food"
            } else {
                "low"
            }
        }
    }
}

fn format_food_coverage_line(
    food: &FoodDiagnostics,
    food_label: &str,
    colon_separated_breakdown: bool,
) -> String {
    let ready_label = if colon_separated_breakdown {
        "Ready:"
    } else {
        "Ready"
    };
    let stable_label = if colon_separated_breakdown {
        "Stable:"
    } else {
        "Stable"
    };

    let mut line = format!(
        "{food_label}: {} days. {ready_label} {}/{}.",
        format_tenths(food.ready_coverage_days_tenths),
        food.fetchable_ready_owned,
        food.ready_target,
    );
    if food.stranded_output_ready_owned > 0 {
        line.push_str(&format!(
            " Output{} {}.",
            if colon_separated_breakdown { ":" } else { "" },
            food.stranded_output_ready_owned
        ));
    }
    if food.pending_ready_to_unload_owned > 0 {
        line.push_str(&format!(
            " Pending{} {}.",
            if colon_separated_breakdown { ":" } else { "" },
            food.pending_ready_to_unload_owned
        ));
    }
    line.push_str(&format!(
        " {stable_label} {}/{}.",
        food.fetchable_stable_ready_owned, food.stable_target
    ));
    if food.practical_stable_convertible_owned > 0
        || food.practical_stable_convertible_meal_value > 0
    {
        line.push_str(&format!(
            " Potential{} {}.",
            if colon_separated_breakdown { ":" } else { "" },
            food.practical_stable_convertible_owned
        ));
    }
    if food.emergency_owned > 0 {
        line.push_str(&format!(
            " Emergency{} {}. Survival{} {} days.",
            if colon_separated_breakdown { ":" } else { "" },
            food.emergency_owned,
            if colon_separated_breakdown { ":" } else { "" },
            format_tenths(food.survival_coverage_days_tenths)
        ));
    }
    if let Some(FoodBlocker::ReadyMealsBlocked(blocker)) = food.blocker {
        line.push_str(&format!(
            " Blocked{} {}.",
            if colon_separated_breakdown { ":" } else { "" },
            format_ready_meal_access_line(blocker)
        ));
    }
    line
}

fn format_ready_meal_access_line(blocker: ReadyMealAccessBlocker) -> &'static str {
    match (
        blocker.storage,
        blocker.pending_ready_to_unload_owned > 0,
        blocker.stranded_output_owned > 0,
    ) {
        (Some(StorageConstraint::NoPublicStorage), true, _) => {
            "add public storage to unload ready meals"
        }
        (Some(StorageConstraint::NoPublicStorage), false, true) => {
            "add public storage for ready meals in workstation output"
        }
        (Some(StorageConstraint::PublicStorageFull), true, _) => {
            "storage full blocks unloading ready meals"
        }
        (Some(StorageConstraint::PublicStorageFull), false, true) => {
            "storage full blocks ready meals in workstation output"
        }
        (None, true, _) => "unload ready meals from workbenches",
        (None, false, true) => "haul ready meals from workstation output",
        _ => "ready meals blocked at workstations",
    }
}

fn settlement_source_mix_row(
    view: &SettlementSourceMixView,
    resource_catalog: &ResourceCatalog,
) -> Option<InspectionRow> {
    let SettlementSourceMixView::Entries(entries) = view else {
        return None;
    };
    if entries.is_empty() {
        return None;
    }

    Some(InspectionRow::new(
        Some("Source mix"),
        join_span_groups(
            entries
                .iter()
                .map(|(resource, status)| {
                    source_mix_entry_spans(*resource, status, resource_catalog)
                })
                .collect(),
            "; ",
        ),
    ))
}

fn source_mix_entry_spans(
    resource: ResourceId,
    status: &ResourceSourceStatus,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionSpan> {
    let mut spans = resource_spans(
        resource,
        ResourceTextFallbackPolicy::CompactLabel,
        resource_catalog,
    );
    spans.push(InspectionSpan::text(format!(
        " {}/{} ready",
        status.ready_sources, status.source_count
    )));
    if status.kind_entries.len() > 1
        || status
            .kind_entries
            .iter()
            .any(|kind| !kind.shared_resources.is_empty())
    {
        spans.push(InspectionSpan::text(" ("));
        spans.extend(join_span_groups(
            status
                .kind_entries
                .iter()
                .map(|kind| source_kind_status_spans(kind, resource_catalog))
                .collect(),
            ", ",
        ));
        spans.push(InspectionSpan::text(")"));
    }
    spans
}

fn source_kind_status_spans(
    kind: &ResourceSourceKindStatus,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionSpan> {
    let mut spans = vec![InspectionSpan::text(format!(
        "{} {}/{}",
        kind.kind_label, kind.ready_sources, kind.source_count
    ))];
    if !kind.shared_resources.is_empty() {
        if kind.shared_root_count == kind.source_count {
            spans.push(InspectionSpan::text(", shares "));
        } else {
            spans.push(InspectionSpan::text(format!(
                ", {}/{} share ",
                kind.shared_root_count, kind.source_count
            )));
        }
        spans.extend(join_span_groups(
            kind.shared_resources
                .iter()
                .copied()
                .map(|resource| {
                    resource_spans(
                        resource,
                        ResourceTextFallbackPolicy::CompactLabel,
                        resource_catalog,
                    )
                })
                .collect(),
            "+",
        ));
    }
    spans
}

fn settlement_shortages_row(
    shortages: &[SettlementResourceDiagnostic],
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> InspectionRow {
    InspectionRow::new(
        Some("Missing"),
        join_span_groups(
            shortages
                .iter()
                .map(|shortage| {
                    shortage_entry_spans(shortage, resource_catalog, construction_catalog)
                })
                .collect(),
            "; ",
        ),
    )
}

fn shortage_entry_spans(
    shortage: &SettlementResourceDiagnostic,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> Vec<InspectionSpan> {
    let mut spans = resource_spans(
        shortage.shortage.resource,
        ResourceTextFallbackPolicy::SummaryLabel,
        resource_catalog,
    );
    spans.push(InspectionSpan::text(format!(
        " {}/{} -> ",
        shortage.shortage.owned, shortage.shortage.target
    )));
    spans.extend(settlement_resource_status_spans(
        &shortage.status,
        resource_catalog,
        construction_catalog,
    ));
    spans
}

fn settlement_resource_status_spans(
    status: &SettlementResourceStatusView,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> Vec<InspectionSpan> {
    match status {
        SettlementResourceStatusView::Source(availability) => {
            vec![InspectionSpan::text(format_resource_source_availability(
                *availability,
                resource_catalog,
            ))]
        }
        SettlementResourceStatusView::Recipe(status) => {
            recipe_support_status_spans(status, resource_catalog, construction_catalog)
        }
    }
}

fn recipe_support_status_spans(
    status: &RecipeSupportStatus,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> Vec<InspectionSpan> {
    match status {
        RecipeSupportStatus::MissingInput {
            resource,
            availability,
        } => {
            let mut spans = vec![InspectionSpan::text("needs ")];
            spans.extend(resource_spans(
                *resource,
                ResourceTextFallbackPolicy::SummaryLabel,
                resource_catalog,
            ));
            if availability.availability != ResourceSourceAvailability::ReadySourcesAvailable {
                spans.push(InspectionSpan::text(format!(
                    " ({})",
                    format_resource_source_availability(*availability, resource_catalog)
                )));
            }
            spans
        }
        RecipeSupportStatus::UpstreamAvailability(availability) => {
            recipe_upstream_availability_spans(*availability, resource_catalog)
        }
        _ => vec![InspectionSpan::text(format_recipe_support_status(
            status,
            resource_catalog,
            construction_catalog,
        ))],
    }
}

fn recipe_upstream_availability_spans(
    availability: ResourceSourceAvailabilityView,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionSpan> {
    if availability.availability == ResourceSourceAvailability::ReadySourcesAvailable {
        vec![InspectionSpan::text("food sources ready")]
    } else {
        vec![InspectionSpan::text(format_resource_source_availability(
            availability,
            resource_catalog,
        ))]
    }
}

fn join_span_groups(entries: Vec<Vec<InspectionSpan>>, separator: &str) -> Vec<InspectionSpan> {
    let mut spans = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        if index > 0 {
            spans.push(InspectionSpan::text(separator));
        }
        spans.extend(entry);
    }
    spans
}

fn resource_spans(
    resource: ResourceId,
    fallback_policy: ResourceTextFallbackPolicy,
    resource_catalog: &ResourceCatalog,
) -> Vec<InspectionSpan> {
    vec![InspectionSpan::resource(
        resource,
        fallback_policy,
        fallback_policy.text(resource, resource_catalog),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn food() -> FoodDiagnostics {
        FoodDiagnostics {
            ready_target: 4,
            stable_target: 2,
            convertible_owned: 0,
            convertible_meal_value: 0,
            stable_meal_value_target: 20,
            season: Season::Autumn,
            next_season: Season::Winter,
            formatted_date: "Day 28 of Autumn, Year 1".to_string(),
            fresh_owned: 4,
            fetchable_ready_owned: 4,
            total_ready_owned: 4,
            fresh_target: 4,
            preserved_owned: 2,
            fetchable_stable_ready_owned: 2,
            preserved_target: 2,
            emergency_owned: 0,
            practical_stable_convertible_owned: 0,
            practical_stable_convertible_meal_value: 0,
            ready_coverage_days_tenths: 20,
            survival_coverage_days_tenths: 20,
            recent_spoilage_loss: 0,
            winter_readiness: WinterReadiness::Ready,
            relying_on_fresh_in_winter: false,
            only_emergency_food_remaining: false,
            stranded_output_ready_owned: 0,
            pending_ready_to_unload_owned: 0,
            blocker: None,
        }
    }

    #[test]
    fn food_coverage_line_formats_sufficient_stores_with_ready_and_stable_labels() {
        let line = format_food_coverage_line(&food(), "Food", false);

        assert_eq!(line, "Food: 2.0 days. Ready 4/4. Stable 2/2.");
    }

    #[test]
    fn food_coverage_line_formats_blocked_potential_without_listing_recipe_chain() {
        let mut food = food();
        food.fresh_owned = 0;
        food.fetchable_ready_owned = 0;
        food.total_ready_owned = 0;
        food.ready_target = 4;
        food.fresh_target = 4;
        food.preserved_owned = 0;
        food.fetchable_stable_ready_owned = 0;
        food.convertible_owned = 6;
        food.convertible_meal_value = 6;
        food.practical_stable_convertible_owned = 6;
        food.practical_stable_convertible_meal_value = 6;

        let line = format_food_coverage_line(&food, "Food", false);

        assert_eq!(line, "Food: 2.0 days. Ready 0/4. Stable 0/2. Potential 6.");
    }

    #[test]
    fn food_coverage_line_formats_emergency_only_stores_with_survival_window() {
        let mut food = food();
        food.fresh_owned = 0;
        food.fetchable_ready_owned = 0;
        food.total_ready_owned = 0;
        food.ready_target = 4;
        food.fresh_target = 4;
        food.preserved_owned = 0;
        food.fetchable_stable_ready_owned = 0;
        food.emergency_owned = 6;
        food.ready_coverage_days_tenths = 0;
        food.survival_coverage_days_tenths = 30;

        let line = format_food_coverage_line(&food, "Food", false);

        assert_eq!(
            line,
            "Food: 0.0 days. Ready 0/4. Stable 0/2. Emergency 6. Survival 3.0 days."
        );
    }

    #[test]
    fn food_coverage_line_keeps_no_ready_food_visible_even_when_targets_are_under_pressure() {
        let mut food = food();
        food.fresh_owned = 0;
        food.fetchable_ready_owned = 0;
        food.total_ready_owned = 0;
        food.ready_target = 4;
        food.fresh_target = 4;
        food.preserved_owned = 1;
        food.fetchable_stable_ready_owned = 1;

        let line = format_food_coverage_line(&food, "Food", true);

        assert_eq!(line, "Food: 2.0 days. Ready: 0/4. Stable: 1/2.");
    }

    #[test]
    fn food_coverage_line_surfaces_stranded_output_meals_and_haul_blocker() {
        let mut food = food();
        food.fresh_owned = 0;
        food.fetchable_ready_owned = 0;
        food.total_ready_owned = 2;
        food.ready_target = 4;
        food.fresh_target = 4;
        food.preserved_owned = 0;
        food.fetchable_stable_ready_owned = 0;
        food.stranded_output_ready_owned = 2;
        food.ready_coverage_days_tenths = 0;
        food.blocker = Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: 2,
            pending_ready_to_unload_owned: 0,
            storage: None,
        }));

        let line = format_food_coverage_line(&food, "Food", false);

        assert_eq!(
            line,
            "Food: 0.0 days. Ready 0/4. Output 2. Stable 0/2. Blocked haul ready meals from workstation output."
        );
    }

    #[test]
    fn food_coverage_line_surfaces_pending_unload_meals_and_storage_blockage() {
        let mut food = food();
        food.fresh_owned = 0;
        food.fetchable_ready_owned = 0;
        food.total_ready_owned = 2;
        food.ready_target = 4;
        food.fresh_target = 4;
        food.preserved_owned = 0;
        food.fetchable_stable_ready_owned = 0;
        food.pending_ready_to_unload_owned = 2;
        food.ready_coverage_days_tenths = 0;
        food.blocker = Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: 0,
            pending_ready_to_unload_owned: 2,
            storage: Some(StorageConstraint::PublicStorageFull),
        }));

        let line = format_food_coverage_line(&food, "Food", false);

        assert_eq!(
            line,
            "Food: 0.0 days. Ready 0/4. Pending 2. Stable 0/2. Blocked storage full blocks unloading ready meals."
        );
    }
}
