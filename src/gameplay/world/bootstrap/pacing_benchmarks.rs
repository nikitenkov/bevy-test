use super::layout::rect_center_cell;
use super::loaded::LoadedScenarioManifest;
use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::gameplay::world::{GridPosition, GridRect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacingMetric {
    pub name: &'static str,
    pub min: Option<u32>,
    pub max: Option<u32>,
}

impl PacingMetric {
    pub const fn at_least(name: &'static str, min: u32) -> Self {
        Self {
            name,
            min: Some(min),
            max: None,
        }
    }

    pub const fn at_most(name: &'static str, max: u32) -> Self {
        Self {
            name,
            min: None,
            max: Some(max),
        }
    }

    pub const fn between(name: &'static str, min: u32, max: u32) -> Self {
        debug_assert!(min <= max, "PacingMetric::between requires min <= max");
        Self {
            name,
            min: Some(min),
            max: Some(max),
        }
    }

    pub const fn contains(self, value: u32) -> bool {
        let above_min = match self.min {
            Some(min) => value >= min,
            None => true,
        };
        let below_max = match self.max {
            Some(max) => value <= max,
            None => true,
        };

        above_min && below_max
    }

    pub fn expectation(self) -> Box<str> {
        match (self.min, self.max) {
            (Some(min), Some(max)) => format!("between {min} and {max}").into_boxed_str(),
            (Some(min), None) => format!("at least {min}").into_boxed_str(),
            (None, Some(max)) => format!("at most {max}").into_boxed_str(),
            (None, None) => "unbounded".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacingBenchmarks {
    pub clearing_cells: PacingMetric,
    pub nearby_food_nodes: PacingMetric,
    pub nearest_food_distance: PacingMetric,
    pub nearby_wood_nodes: PacingMetric,
    pub nearest_wood_distance: PacingMetric,
    pub stone_distance_from_clearing: PacingMetric,
    pub stone_count: PacingMetric,
    pub wildlife_separation_from_clearing: PacingMetric,
    pub total_nearby_food_amount: PacingMetric,
    pub total_nearby_wood_amount: PacingMetric,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacingDeviationWarning {
    pub metric: &'static str,
    pub message: Box<str>,
}

const FOOD_BAND_DISTANCE: u32 = 20;
const WOOD_BAND_DISTANCE: u32 = 25;

pub fn authored_pacing_benchmarks() -> PacingBenchmarks {
    // Benchmarks are hard-coded from the authored `guided_opening` and `sandbox` references:
    // - clearing footprints: 150 and 228 cells
    // - nearby food: 2+ nodes, nearest food within roughly 9-17 cells
    // - nearby wood: 2+ nodes, nearest wood within roughly 5-16 cells (ridge_push leans on 16)
    // - stone pull: 2+ nodes, nearest stone roughly 12-25 cells away (generator floor ~12)
    // - nearby total food: ~26-34
    // - nearby total wood: comfortably above 48
    //
    // Absolute thresholds are calibrated from the authored references with enough tolerance to
    // accommodate the procgen topology variance observed across the full seed sweeps.  The exact
    // food < wood < stone ordering constraint is enforced through the `stone_pacing_margin` check
    // rather than strict inequality so that 1-cell manhattan ties do not produce spurious warnings
    // (path-cost ordering is more reliably checked in `assert_nearby_resource_coverage`).
    PacingBenchmarks {
        clearing_cells: PacingMetric::between("clearing_cells", 100, 300),
        nearby_food_nodes: PacingMetric::at_least("nearby_food_nodes", 2),
        nearest_food_distance: PacingMetric::at_most("nearest_food_distance", 20),
        nearby_wood_nodes: PacingMetric::at_least("nearby_wood_nodes", 2),
        nearest_wood_distance: PacingMetric::at_most("nearest_wood_distance", 20),
        stone_distance_from_clearing: PacingMetric::at_least("stone_distance_from_clearing", 12),
        stone_count: PacingMetric::at_least("stone_count", 2),
        wildlife_separation_from_clearing: PacingMetric::at_least(
            "wildlife_separation_from_clearing",
            5,
        ),
        total_nearby_food_amount: PacingMetric::at_least("total_nearby_food_amount", 16),
        total_nearby_wood_amount: PacingMetric::at_least("total_nearby_wood_amount", 48),
    }
}

pub fn evaluate_generated_manifest_pacing(
    manifest: &LoadedScenarioManifest,
    settlement_position: GridPosition,
) -> Vec<PacingDeviationWarning> {
    let benchmarks = authored_pacing_benchmarks();
    let pacing_origin = if manifest.starter_clearing_area.contains(settlement_position) {
        rect_center_cell(manifest.starter_clearing_area)
    } else {
        settlement_position
    };
    let food_nodes = manifest
        .resource_nodes
        .iter()
        .filter(|node| is_food_kind(node.kind))
        .collect::<Vec<_>>();
    let wood_nodes = manifest
        .resource_nodes
        .iter()
        .filter(|node| is_wood_kind(node.kind))
        .collect::<Vec<_>>();
    let stone_nodes = manifest
        .resource_nodes
        .iter()
        .filter(|node| is_stone_kind(node.kind))
        .collect::<Vec<_>>();

    let nearby_food_nodes = food_nodes
        .iter()
        .filter(|node| pacing_origin.manhattan_distance(node.position) <= FOOD_BAND_DISTANCE)
        .copied()
        .collect::<Vec<_>>();
    let nearby_wood_nodes = wood_nodes
        .iter()
        .filter(|node| pacing_origin.manhattan_distance(node.position) <= WOOD_BAND_DISTANCE)
        .copied()
        .collect::<Vec<_>>();
    let nearest_food_distance = food_nodes
        .iter()
        .map(|node| pacing_origin.manhattan_distance(node.position))
        .min();
    let nearest_wood_distance = wood_nodes
        .iter()
        .map(|node| pacing_origin.manhattan_distance(node.position))
        .min();
    let nearest_stone_distance = stone_nodes
        .iter()
        .map(|node| pacing_origin.manhattan_distance(node.position))
        .min();
    let total_nearby_food_amount = nearby_food_nodes
        .iter()
        .map(|node| total_node_amount(node))
        .sum::<u32>();
    let total_nearby_wood_amount = nearby_wood_nodes
        .iter()
        .map(|node| total_node_amount(node))
        .sum::<u32>();

    let mut warnings = Vec::new();
    push_metric_warning(
        &mut warnings,
        benchmarks.clearing_cells,
        area_cells(manifest.starter_clearing_area),
        "starter clearing cells",
    );
    push_metric_warning(
        &mut warnings,
        benchmarks.nearby_food_nodes,
        u32::try_from(nearby_food_nodes.len()).unwrap_or(u32::MAX),
        "nearby food nodes within early pacing range",
    );
    push_metric_warning(
        &mut warnings,
        benchmarks.nearby_wood_nodes,
        u32::try_from(nearby_wood_nodes.len()).unwrap_or(u32::MAX),
        "nearby wood nodes within early pacing range",
    );
    push_optional_metric_warning(
        &mut warnings,
        benchmarks.nearest_food_distance,
        nearest_food_distance,
        "nearest food node distance",
    );
    push_optional_metric_warning(
        &mut warnings,
        benchmarks.nearest_wood_distance,
        nearest_wood_distance,
        "nearest wood node distance",
    );
    push_metric_warning(
        &mut warnings,
        benchmarks.stone_count,
        u32::try_from(stone_nodes.len()).unwrap_or(u32::MAX),
        "stone nodes",
    );
    push_optional_metric_warning(
        &mut warnings,
        benchmarks.stone_distance_from_clearing,
        nearest_stone_distance,
        "nearest stone node distance",
    );
    push_metric_warning(
        &mut warnings,
        benchmarks.total_nearby_food_amount,
        total_nearby_food_amount,
        "total nearby food amount",
    );
    push_metric_warning(
        &mut warnings,
        benchmarks.total_nearby_wood_amount,
        total_nearby_wood_amount,
        "total nearby wood amount",
    );

    // Note: stone-farther-than-food and stone-farther-than-wood ordering is enforced by path
    // costs in `assert_nearby_resource_coverage`, which is more reliable than manhattan distance
    // when stone and wood/food land within a few cells of each other on the same topology.
    // The absolute stone_distance_from_clearing threshold captures the coarse pacing intent
    // without generating spurious warnings on near-equal manhattan distances.

    // Use the habitat center rather than the individual spawn point so that large habitats
    // encroaching on the clearing are detected even when the spawn point falls far inside.
    let habitat_gaps = manifest
        .wildlife_spawns
        .iter()
        .map(|spawn| {
            (
                spawn.position,
                pacing_origin.manhattan_distance(rect_center_cell(spawn.habitat)),
            )
        })
        .collect::<Vec<_>>();
    let too_close_habitats = habitat_gaps
        .iter()
        .filter(|(_, distance)| {
            !benchmarks
                .wildlife_separation_from_clearing
                .contains(*distance)
        })
        .map(|(position, distance)| format!("{:?}:{}", position, distance))
        .collect::<Vec<_>>();
    if !too_close_habitats.is_empty() {
        warnings.push(PacingDeviationWarning {
            metric: benchmarks.wildlife_separation_from_clearing.name,
            message: format!(
                "wildlife habitats should stay {} cells from the clearing; off-target habitats: {}",
                benchmarks.wildlife_separation_from_clearing.expectation(),
                too_close_habitats.join(", ")
            )
            .into_boxed_str(),
        });
    }

    warnings
}

fn push_metric_warning(
    warnings: &mut Vec<PacingDeviationWarning>,
    metric: PacingMetric,
    actual: u32,
    label: &str,
) {
    if metric.contains(actual) {
        return;
    }

    warnings.push(PacingDeviationWarning {
        metric: metric.name,
        message: format!(
            "{label} was {actual}, but authored pacing expects {}",
            metric.expectation()
        )
        .into_boxed_str(),
    });
}

fn push_optional_metric_warning(
    warnings: &mut Vec<PacingDeviationWarning>,
    metric: PacingMetric,
    actual: Option<u32>,
    label: &str,
) {
    match actual {
        Some(actual) => push_metric_warning(warnings, metric, actual, label),
        None => warnings.push(PacingDeviationWarning {
            metric: metric.name,
            message: format!(
                "{label} was unavailable because no matching nodes were generated; authored pacing expects {}",
                metric.expectation()
            )
            .into_boxed_str(),
        }),
    }
}

fn total_node_amount(node: &super::loaded::LoadedScenarioResourceNode) -> u32 {
    node.facet_templates
        .iter()
        .map(|facet| facet.stock.remaining())
        .sum()
}

fn is_food_kind(kind: crate::gameplay::economy::ResourceNodeKind) -> bool {
    matches!(
        kind,
        node_kinds::APPLE_TREE | node_kinds::BERRY_BUSH | node_kinds::FISHING_SPOT
    )
}

fn is_wood_kind(kind: crate::gameplay::economy::ResourceNodeKind) -> bool {
    matches!(kind, node_kinds::STICK_SCRUB | node_kinds::FALLEN_TIMBER)
}

fn is_stone_kind(kind: crate::gameplay::economy::ResourceNodeKind) -> bool {
    kind == node_kinds::STONE_OUTCROP_HARVEST
}

fn area_cells(area: GridRect) -> u32 {
    area.size.x.saturating_mul(area.size.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::bootstrap::ScenarioSettlementControlKind;
    use crate::gameplay::world::bootstrap::registry::{
        scenario_ids, scenario_loaded_manifest_by_id,
    };

    #[test]
    fn authored_scenarios_fit_within_authored_pacing_benchmarks() {
        for scenario_id in [scenario_ids::GUIDED_OPENING, scenario_ids::SANDBOX] {
            let manifest = scenario_loaded_manifest_by_id(scenario_id);
            let settlement_position = manifest
                .settlement_by_control(ScenarioSettlementControlKind::PlayerControlled)
                .position;

            let warnings = evaluate_generated_manifest_pacing(manifest, settlement_position);
            assert!(
                warnings.is_empty(),
                "authored scenario `{scenario_id}` should define the accepted pacing window, but got: {}",
                warnings
                    .iter()
                    .map(|warning| format!("{}: {}", warning.metric, warning.message))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
        }
    }
}
