use crate::prelude::*;

use super::support::probes::{
    run_procedural_opening_stability_probe,
    run_procedural_opening_stability_probe_with_start_policy,
    run_procedural_opening_viability_probe_with_start_policy,
};
use super::support::procedural::{
    BOUNDED_V1_SEED_SWEEP, FORAGER_SHORE_V1_SEED_SWEEP, REPEATABILITY_SEED,
    RIDGE_PUSH_V1_SEED_SWEEP, assert_procedural_pacing_benchmarks,
    assert_procedural_seed_repeatability, assert_procedural_seed_variance_contract,
    assert_procedural_start_invariants,
};
use crate::gameplay::testing::scenarios::bootstrap::bootstrapped_procedural_preset_app;
use crate::gameplay::world::bootstrap::{
    ProceduralGenerationReviewSnapshot, ProceduralStartPresetRegistry,
    procedural_generation_review_seed_matrix, procedural_generation_review_snapshot,
};
use crate::gameplay::world::preset_ids;
use crate::gameplay::world::{ForestStandRecoveryProfile, TerrainFixture};

const BARLEY_NEARBY_BAND_MAX: u32 = 9;
const BARLEY_MIDRANGE_BAND_MAX: u32 = 16;

fn default_seed_for(preset_id: &str) -> u64 {
    ProceduralStartPresetRegistry::shared()
        .preset(preset_id)
        .unwrap_or_else(|| panic!("procedural preset `{preset_id}` should exist"))
        .default_seed()
}

fn barley_distances(snapshot: &ProceduralGenerationReviewSnapshot) -> Vec<u32> {
    let area = &snapshot.player_settlement_area;
    let max_x = area.x + area.width as i32 - 1;
    let max_y = area.y + area.height as i32 - 1;
    let mut distances = snapshot
        .resource_nodes
        .iter()
        .filter(|node| node.kind == "wild_barley_patch")
        .map(|node| {
            let dx = if node.position.x < area.x {
                (area.x - node.position.x) as u32
            } else if node.position.x > max_x {
                (node.position.x - max_x) as u32
            } else {
                0
            };
            let dy = if node.position.y < area.y {
                (area.y - node.position.y) as u32
            } else if node.position.y > max_y {
                (node.position.y - max_y) as u32
            } else {
                0
            };
            dx + dy
        })
        .collect::<Vec<_>>();
    distances.sort_unstable();
    distances
}

fn barley_band_signature(snapshot: &ProceduralGenerationReviewSnapshot) -> String {
    let distances = barley_distances(snapshot);
    let nearby = distances
        .iter()
        .filter(|distance| **distance <= BARLEY_NEARBY_BAND_MAX)
        .count();
    let midrange = distances
        .iter()
        .filter(|distance| {
            BARLEY_NEARBY_BAND_MAX < **distance && **distance <= BARLEY_MIDRANGE_BAND_MAX
        })
        .count();
    let frontier = distances
        .iter()
        .filter(|distance| **distance > BARLEY_MIDRANGE_BAND_MAX)
        .count();
    format!("nearby={nearby};midrange={midrange};frontier={frontier};distances={distances:?}")
}

fn assert_barley_emergency_bands(
    preset_id: &str,
    seed: u64,
    snapshot: &ProceduralGenerationReviewSnapshot,
) {
    let distances = barley_distances(snapshot);
    assert!(
        !distances.is_empty(),
        "procedural preset `{preset_id}` seed {seed} should surface wild barley in the review snapshot"
    );
    assert!(
        distances
            .iter()
            .any(|distance| *distance <= BARLEY_NEARBY_BAND_MAX),
        "procedural preset `{preset_id}` seed {seed} should keep at least one nearby barley patch, got {distances:?}"
    );
    assert!(
        distances.iter().any(|distance| {
            BARLEY_NEARBY_BAND_MAX < *distance && *distance <= BARLEY_MIDRANGE_BAND_MAX
        }),
        "procedural preset `{preset_id}` seed {seed} should keep at least one midrange barley patch, got {distances:?}"
    );
    assert!(
        distances
            .iter()
            .any(|distance| *distance > BARLEY_MIDRANGE_BAND_MAX),
        "procedural preset `{preset_id}` seed {seed} should keep at least one frontier barley patch, got {distances:?}"
    );
}

#[test]
fn bounded_v1_seed_sweep_preserves_generated_start_invariants() {
    for &seed in BOUNDED_V1_SEED_SWEEP {
        let mut app = bootstrapped_procedural_preset_app(preset_ids::BOUNDED_V1, Some(seed));
        assert_procedural_start_invariants(app.world_mut(), preset_ids::BOUNDED_V1, seed);
    }
}

#[test]
fn bounded_v1_fixed_seed_bootstrap_is_repeatable() {
    assert_procedural_seed_repeatability(preset_ids::BOUNDED_V1, REPEATABILITY_SEED);
}

#[test]
fn bounded_v1_seed_sweep_produces_distinct_bootstraps() {
    assert_procedural_seed_variance_contract(preset_ids::BOUNDED_V1, BOUNDED_V1_SEED_SWEEP);
}

#[test]
fn bounded_v1_seed_matrix_surfaces_material_novelty_across_representative_seeds() {
    let matrix =
        procedural_generation_review_seed_matrix(preset_ids::BOUNDED_V1, BOUNDED_V1_SEED_SWEEP)
            .expect("bounded_v1 review seed matrix should resolve");

    assert!(matrix.uniqueness.resolved_landscape_profiles > 1);
    assert!(matrix.uniqueness.topology_bundle_signatures > 1);
    assert!(matrix.uniqueness.landmark_package_signatures > 1);
    assert!(matrix.uniqueness.resource_front_shape_signatures > 1);
    assert!(matrix.uniqueness.wildlife_habitat_shape_signatures > 1);
    assert!(matrix.uniqueness.opening_frame_identity_signatures > 1);
    assert!(matrix.uniqueness.structural_signatures > 1);
    assert!(matrix.pairwise_diffs.iter().any(|pair| {
        pair.novelty_diff.changed_metrics.len() >= 3
            && pair.novelty_diff.structural_signature_changed
    }));
}

#[test]
fn procedural_review_snapshots_preserve_barley_emergency_bands_without_collapsing_seed_variety() {
    for (preset_id, seeds) in [
        (preset_ids::BOUNDED_V1, BOUNDED_V1_SEED_SWEEP),
        (preset_ids::FORAGER_SHORE_V1, FORAGER_SHORE_V1_SEED_SWEEP),
        (preset_ids::RIDGE_PUSH_V1, RIDGE_PUSH_V1_SEED_SWEEP),
    ] {
        let mut barley_signatures = BTreeSet::new();
        for &seed in seeds {
            let snapshot = procedural_generation_review_snapshot(preset_id, seed)
                .unwrap_or_else(|error| {
                    panic!(
                        "procedural review snapshot for `{preset_id}` seed {seed} should resolve: {error}"
                    )
                });
            assert_barley_emergency_bands(preset_id, seed, &snapshot);
            barley_signatures.insert(barley_band_signature(&snapshot));
        }
        assert!(
            barley_signatures.len() > 1,
            "procedural preset `{preset_id}` should preserve barley placement variety across seeds, got {barley_signatures:?}"
        );
    }
}

#[test]
fn bounded_v1_default_seed_meets_authored_pacing_benchmarks() {
    let seed = default_seed_for(preset_ids::BOUNDED_V1);
    let mut app = bootstrapped_procedural_preset_app(preset_ids::BOUNDED_V1, None);
    assert_procedural_pacing_benchmarks(app.world_mut(), preset_ids::BOUNDED_V1, seed);
}

#[test]
fn bounded_v1_bootstrap_attaches_live_forest_recovery_profiles_to_stands() {
    let mut app = bootstrapped_procedural_preset_app(preset_ids::BOUNDED_V1, Some(0));
    let world = app.world_mut();
    let profiles = world
        .query_filtered::<&ForestStandRecoveryProfile, With<TerrainFixture>>()
        .iter(world)
        .collect::<Vec<_>>();

    assert!(
        !profiles.is_empty(),
        "bounded_v1 should expose stand-backed forest recovery runtime data"
    );
    assert!(profiles.iter().all(|profile| {
        profile.reseed_interval() == crate::gameplay::world::GameTimeDuration::from_hours(84)
            && profile.sapling_duration()
                == crate::gameplay::world::GameTimeDuration::from_hours(84)
            && profile.candidate_cells().len() > 9
    }));
}

#[test]
fn forager_shore_seed_sweep_preserves_generated_start_invariants() {
    for &seed in FORAGER_SHORE_V1_SEED_SWEEP {
        let mut app = bootstrapped_procedural_preset_app(preset_ids::FORAGER_SHORE_V1, Some(seed));
        assert_procedural_start_invariants(app.world_mut(), preset_ids::FORAGER_SHORE_V1, seed);
    }
}

#[test]
fn forager_shore_seed_sweep_produces_distinct_bootstraps() {
    assert_procedural_seed_variance_contract(
        preset_ids::FORAGER_SHORE_V1,
        FORAGER_SHORE_V1_SEED_SWEEP,
    );
}

#[test]
fn forager_shore_v1_default_seed_meets_authored_pacing_benchmarks() {
    let seed = default_seed_for(preset_ids::FORAGER_SHORE_V1);
    let mut app = bootstrapped_procedural_preset_app(preset_ids::FORAGER_SHORE_V1, None);
    assert_procedural_pacing_benchmarks(app.world_mut(), preset_ids::FORAGER_SHORE_V1, seed);
}

#[test]
fn ridge_push_seed_sweep_preserves_generated_start_invariants() {
    for &seed in RIDGE_PUSH_V1_SEED_SWEEP {
        let mut app = bootstrapped_procedural_preset_app(preset_ids::RIDGE_PUSH_V1, Some(seed));
        assert_procedural_start_invariants(app.world_mut(), preset_ids::RIDGE_PUSH_V1, seed);
    }
}

#[test]
fn ridge_push_seed_sweep_produces_distinct_bootstraps() {
    assert_procedural_seed_variance_contract(preset_ids::RIDGE_PUSH_V1, RIDGE_PUSH_V1_SEED_SWEEP);
}

#[test]
fn ridge_push_v1_default_seed_meets_authored_pacing_benchmarks() {
    let seed = default_seed_for(preset_ids::RIDGE_PUSH_V1);
    let mut app = bootstrapped_procedural_preset_app(preset_ids::RIDGE_PUSH_V1, None);
    assert_procedural_pacing_benchmarks(app.world_mut(), preset_ids::RIDGE_PUSH_V1, seed);
}

#[test]
fn distinct_profile_families_keep_distinct_resource_and_wildlife_signatures() {
    let forager_seed = default_seed_for(preset_ids::FORAGER_SHORE_V1);
    let ridge_seed = default_seed_for(preset_ids::RIDGE_PUSH_V1);
    let forager = procedural_generation_review_snapshot(preset_ids::FORAGER_SHORE_V1, forager_seed)
        .expect("forager shore review snapshot should resolve");
    let ridge = procedural_generation_review_snapshot(preset_ids::RIDGE_PUSH_V1, ridge_seed)
        .expect("ridge push review snapshot should resolve");

    assert_ne!(
        forager.material_placement_signature(),
        ridge.material_placement_signature()
    );
    assert!(forager.generation_summary.as_ref().is_some_and(|summary| {
        summary.contains("opening_frame[policy=topology-anchor-opening-frame-v1")
    }));
    assert!(ridge.generation_summary.as_ref().is_some_and(|summary| {
        summary.contains("opening_frame[policy=topology-anchor-opening-frame-v1")
    }));
    assert_ne!(forager.generation_summary, ridge.generation_summary);
    assert_ne!(forager.resource_nodes, ridge.resource_nodes);
    assert_ne!(forager.wildlife_spawns, ridge.wildlife_spawns);
}

#[test]
fn bounded_v1_seeded_camp_opening_stability_probe_survives_representative_gameplay_window() {
    run_procedural_opening_stability_probe_with_start_policy(
        preset_ids::BOUNDED_V1,
        BOUNDED_V1_SEED_SWEEP[0],
        "seeded_camp_v1",
        "procgen-bounded-v1-opening-stability",
    );
}

#[test]
fn bounded_v1_sparse_camp_opening_viability_probe_survives_representative_gameplay_window() {
    run_procedural_opening_viability_probe_with_start_policy(
        preset_ids::BOUNDED_V1,
        BOUNDED_V1_SEED_SWEEP[0],
        "sparse_camp_v1",
        "procgen-bounded-v1-sparse-opening-stability",
    );
}

#[test]
fn bounded_v1_blank_start_opening_viability_probe_survives_representative_gameplay_window() {
    run_procedural_opening_viability_probe_with_start_policy(
        preset_ids::BOUNDED_V1,
        BOUNDED_V1_SEED_SWEEP[0],
        "blank_start_v1",
        "procgen-bounded-v1-blank-opening-stability",
    );
}

#[test]
fn forager_shore_opening_stability_probe_survives_representative_gameplay_window() {
    run_procedural_opening_stability_probe(
        preset_ids::FORAGER_SHORE_V1,
        FORAGER_SHORE_V1_SEED_SWEEP[0],
        "procgen-forager-shore-v1-opening-stability",
    );
}

#[test]
fn ridge_push_opening_stability_probe_survives_representative_gameplay_window() {
    run_procedural_opening_stability_probe(
        preset_ids::RIDGE_PUSH_V1,
        RIDGE_PUSH_V1_SEED_SWEEP[0],
        "procgen-ridge-push-v1-opening-stability",
    );
}
