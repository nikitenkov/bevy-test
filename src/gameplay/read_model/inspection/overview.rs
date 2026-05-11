use super::descriptions::entity_name;
use super::format_game_time_duration;
use super::model::{
    HouseholdInspectionView, ResidenceInspectionView, SettlementGrowthInspectionView,
    SettlementOverviewAttentionView, SettlementOverviewEconomyView,
    SettlementOverviewInspectionView, SettlementOverviewNextStepView,
};
use super::queries::InspectionProjectionQueries;
use crate::gameplay::read_model::diagnostics::{
    SettlementAlertKind, SettlementDiagnosticsSnapshot,
};
use crate::prelude::*;

pub fn collect_settlement_overview_view(
    queries: &InspectionProjectionQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementOverviewInspectionView {
    SettlementOverviewInspectionView {
        attention: diagnostics.alerts.first().cloned().map_or(
            SettlementOverviewAttentionView::Stable,
            SettlementOverviewAttentionView::Alert,
        ),
        population: diagnostics.population,
        growth: collect_growth_view(queries, diagnostics),
        blocked_work: blocked_work_summary(diagnostics),
        next_step: collect_overview_next_step(diagnostics),
        economy: diagnostics.economy.clone().map_or(
            SettlementOverviewEconomyView::Unavailable,
            SettlementOverviewEconomyView::Economy,
        ),
        generation_rows: collect_generation_rows(queries),
    }
}

fn blocked_work_summary(diagnostics: &SettlementDiagnosticsSnapshot) -> Option<String> {
    if diagnostics.blocked_jobs.total == 0 {
        return None;
    }

    diagnostics
        .blocked_jobs
        .top_reasons
        .first()
        .map(|reason| {
            format!(
                "{} blocked; top blocker {}",
                diagnostics.blocked_jobs.total, reason.label
            )
        })
        .or_else(|| {
            Some(format!(
                "{} blocked job{}",
                diagnostics.blocked_jobs.total,
                if diagnostics.blocked_jobs.total == 1 {
                    ""
                } else {
                    "s"
                }
            ))
        })
}

fn collect_generation_rows(queries: &InspectionProjectionQueries) -> Vec<String> {
    let Some(diagnostics) = queries.start_variant_diagnostics() else {
        return Vec::new();
    };

    let Some(world_identity) = diagnostics.world_identity.as_ref() else {
        return Vec::new();
    };
    let start_label = diagnostics
        .world_request
        .as_ref()
        .map(|request| request.world.label.as_ref())
        .unwrap_or(world_identity.start_policy_label.as_str());

    let mut rows = vec![format!(
        "Start: {} (seed {})",
        start_label,
        diagnostics.seed.unwrap_or_default()
    )];
    rows.push(format!(
        "World source: {}",
        world_identity.world_identity_source_label
    ));
    rows.push(format!("World: {}", world_identity.world_label));
    rows.push(format!("Geography: {}", world_identity.geography_summary));
    rows.push(format!("Water: {}", world_identity.watercourse_read));
    rows.push(format!("Landmarks: {}", world_identity.landmark_read));
    rows.push(format!("Fallback: {}", world_identity.fallback_summary));
    if let Some(world_overview) = diagnostics.world_overview.as_ref() {
        rows.push(format!("Regions: {}", world_overview.regions_read));
        rows.push(format!("Corridors: {}", world_overview.corridors_read));
        rows.push(format!("Settlements: {}", world_overview.settlements_read));
        rows.push(format!(
            "World landmarks: {}",
            world_overview.landmarks_read
        ));
    }

    if let Some(provenance) = diagnostics.generation_provenance.as_ref()
        && let Some(wildlife) = provenance.resolved_details.wildlife.as_ref()
    {
        rows.push(format!(
            "Wildlife: {}",
            wildlife
                .habitats
                .iter()
                .map(|habitat| {
                    format!(
                        "{} ({})",
                        habitat.habitat_name,
                        habitat
                            .species
                            .iter()
                            .map(|species| format!("{} x{}", species.label, species.spawn_count))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    rows
}

fn collect_overview_next_step(
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementOverviewNextStepView {
    if diagnostics.unlock_count.is_none() {
        return SettlementOverviewNextStepView::WaitingForSettlementState;
    }

    if diagnostics.unlocked_building_count == 0
        && let Some(unlock) = diagnostics.recommended_unlock.as_ref()
    {
        return SettlementOverviewNextStepView::Unlock(unlock.key.clone());
    }

    if diagnostics
        .alerts
        .iter()
        .any(|alert| alert.kind == SettlementAlertKind::NoStorageCapacity)
    {
        return SettlementOverviewNextStepView::UnlockStorage;
    }

    if diagnostics
        .alerts
        .iter()
        .any(|alert| alert.kind == SettlementAlertKind::IdleWorkers)
        && diagnostics.unlocked_building_count > 0
    {
        return SettlementOverviewNextStepView::PlaceBuildingOrRaiseTarget;
    }

    if diagnostics.queued_builds > 0 {
        return SettlementOverviewNextStepView::InspectActiveSiteIfProgressStalls;
    }

    SettlementOverviewNextStepView::InspectCampOrPlaceNextStructure
}

fn collect_growth_view(
    queries: &InspectionProjectionQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> SettlementGrowthInspectionView {
    match diagnostics
        .growth_status
        .unwrap_or(PopulationGrowthStatus::NoEligibleCouple)
    {
        PopulationGrowthStatus::NoEligibleCouple => {
            SettlementGrowthInspectionView::NoEligibleCouple
        }
        PopulationGrowthStatus::Blocked { household, blocker } => {
            SettlementGrowthInspectionView::Blocked {
                household: HouseholdInspectionView::Household,
                blocker,
                residence: collect_residence_view(queries, household),
            }
        }
        PopulationGrowthStatus::Progressing {
            household,
            progress,
            required,
        } => SettlementGrowthInspectionView::Progressing {
            household: HouseholdInspectionView::Household,
            progress_display: format_game_time_duration(&progress),
            required_display: format_game_time_duration(&required),
            residence: collect_residence_view(queries, household),
        },
    }
}

fn collect_residence_view(
    queries: &InspectionProjectionQueries,
    household: Entity,
) -> ResidenceInspectionView {
    let Some(residence) = queries
        .household_residence
        .get(household)
        .ok()
        .map(|residence| residence.residence())
    else {
        return ResidenceInspectionView::None;
    };
    let usage = queries.household_residence_usage(household);

    ResidenceInspectionView::Residence {
        name: entity_name(queries, residence),
        occupant_usage: usage.map(|usage| (usage.occupant_count, usage.occupant_capacity)),
        household_usage: usage.map(|usage| (usage.household_count, usage.household_capacity)),
    }
}
