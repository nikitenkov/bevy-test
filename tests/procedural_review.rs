use std::process::Command;

use serde::de::DeserializeOwned;

use gatherers2::gameplay::world::bootstrap::{
    ProceduralGenerationReviewDiff, ProceduralGenerationReviewSeedMatrix,
    ProceduralGenerationReviewSnapshot,
};

fn resource_amount(
    entries: &[gatherers2::gameplay::world::bootstrap::ProceduralReviewResourceAmount],
    resource: &str,
) -> u32 {
    entries
        .iter()
        .find(|entry| entry.resource == resource)
        .map(|entry| entry.amount)
        .unwrap_or_default()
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

fn decode_stdout_json<T>(output: std::process::Output) -> T
where
    T: DeserializeOwned,
{
    assert!(
        output.status.success(),
        "procedural_review failed\nstatus: {:?}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout)
        .expect("procedural_review should print exactly one JSON artifact")
}

#[test]
fn snapshot_command_emits_diff_friendly_generated_world_artifact() {
    let snapshot: ProceduralGenerationReviewSnapshot = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args(["snapshot", "--preset", "bounded_v1", "--seed", "0"])
            .output()
            .expect("procedural_review snapshot should run"),
    );

    assert_eq!(snapshot.preset_id, "bounded_v1");
    assert_eq!(snapshot.seed, 0);
    assert!(
        snapshot
            .world_request
            .as_ref()
            .is_some_and(|request| request.start_policy.policy_id.as_ref() == "seeded_camp_v1")
    );
    assert_eq!(
        snapshot.resolved_landscape_profile_id.as_deref(),
        Some("rich_bounded_v1")
    );
    assert!(
        snapshot
            .world_identity
            .as_ref()
            .is_some_and(|identity| identity.world_label == "Rich bounded landscape (v1)")
    );
    assert!(snapshot.world_overview.as_ref().is_some_and(|overview| {
        overview.regions_read.contains("regions:")
            && overview.corridors_read.contains("corridors:")
            && overview.settlements_read.contains("player")
            && overview.landmarks_read.contains("landmarks:")
    }));
    assert_eq!(snapshot.generation_attempt_index, Some(0));
    assert_eq!(snapshot.generation_attempt_seed, Some(0));
    assert!(
        snapshot
            .topology_families
            .as_ref()
            .is_some_and(|families| !families.landmark_family_ids.is_empty())
    );
    assert!(
        snapshot
            .opening_frame
            .as_ref()
            .is_some_and(|opening_frame| !opening_frame.focus_anchors.is_empty())
    );
    assert!(
        snapshot
            .novelty_metrics
            .topology_bundle
            .signature
            .contains("bundle=rich_bounded_v1::")
    );
    assert!(
        snapshot
            .novelty_metrics
            .landmark_package
            .summary
            .contains("generated_mineral_ridges_v1")
    );
    assert!(
        snapshot
            .novelty_metrics
            .resource_front_shape
            .summary
            .contains("berry_bush")
    );
    assert!(
        snapshot
            .novelty_metrics
            .wildlife_habitat_shape
            .summary
            .contains("forest_edge_browse_v1")
    );
    assert!(
        snapshot
            .novelty_metrics
            .opening_frame_identity
            .summary
            .contains("starter_siting_candidate")
    );
    assert!(snapshot.ecology_pacing.as_ref().is_some_and(|ecology| {
        ecology
            .pacing_knob_ids
            .iter()
            .any(|id| id.as_ref() == "balanced_seeded_camp_opening_v1")
            && ecology.guardrails.nearby_food_amount >= 20
    }));
    assert_eq!(snapshot.farming.cultivation_unlock_label, "Cultivation");
    assert!(!snapshot.farming.cultivation_unlock_available);
    let barley = snapshot
        .farming
        .crop_availability
        .iter()
        .find(|crop| crop.crop == "barley")
        .expect("procedural review snapshot should expose barley crop availability");
    assert!(!barley.unlocked);
    assert_eq!(barley.seed_resource, "barley_grain");
    assert!(
        barley
            .required_tools
            .iter()
            .any(|tool| tool == "primitive_spud")
    );
    assert_eq!(
        resource_amount(&snapshot.farming.seed_stock, "barley_grain"),
        0
    );
    assert_eq!(
        resource_amount(&snapshot.farming.cultivation_tool_stock, "primitive_spud"),
        0
    );
    assert!(snapshot.farming.seeded_fields.is_empty());
    assert!(snapshot.farming.nearby_plantable_land.iter().any(|entry| {
        entry.crop == "barley"
            && entry.valid_designations > 0
            && entry.plantable_cells >= 4
            && entry.largest_designation_area >= 4
    }));
    let topology = snapshot
        .generation_provenance
        .as_ref()
        .and_then(|provenance| provenance.resolved_details.topology.as_ref())
        .expect("procedural review snapshot should expose topology detail");
    assert!(!snapshot.terrain_features.is_empty());
    assert!(!snapshot.resource_nodes.is_empty());
    assert!(!snapshot.wildlife_spawns.is_empty());
    let barley_nodes = snapshot
        .resource_nodes
        .iter()
        .filter(|node| node.kind == "wild_barley_patch")
        .collect::<Vec<_>>();
    assert!(!barley_nodes.is_empty());
    assert!(barley_nodes.iter().all(|node| {
        node.facets
            .iter()
            .any(|facet| facet.resource == "barley_sheaf" && facet.remaining > 0)
    }));
    let barley_distances = barley_distances(&snapshot);
    assert!(barley_distances.iter().any(|distance| *distance <= 9));
    assert!(
        barley_distances
            .iter()
            .any(|distance| (10..=16).contains(distance))
    );
    assert!(barley_distances.iter().any(|distance| *distance >= 17));
    assert!(
        topology
            .anchors
            .iter()
            .any(|anchor| anchor.role.as_ref() == "starter_siting_candidate")
    );
    assert!(
        topology
            .anchors
            .iter()
            .any(|anchor| anchor.role.as_ref() == "shoreline_focus")
    );
    assert!(
        topology
            .regions
            .iter()
            .any(|region| region.role.as_ref() == "first_wave_build_plateau")
    );
    assert!(snapshot.generation_summary.as_ref().is_some_and(|summary| {
        summary.contains("resolved_world=rich_bounded_v1")
            && summary.contains("resolved_landscape_profile=rich_bounded_v1")
            && summary.contains("starter_siting_candidate")
            && summary.contains("first_wave_build_plateau")
    }));
}

#[test]
fn snapshot_command_supports_explicit_start_policy_selection() {
    let snapshot: ProceduralGenerationReviewSnapshot = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args([
                "snapshot",
                "--preset",
                "bounded_v1",
                "--seed",
                "0",
                "--start-policy",
                "blank_start_v1",
            ])
            .output()
            .expect("procedural_review snapshot should run"),
    );

    let world_request = snapshot
        .world_request
        .expect("snapshot should expose the resolved world request");
    assert_eq!(
        world_request.start_policy.policy_id.as_ref(),
        "blank_start_v1"
    );
    assert_eq!(
        world_request.start_policy.label.as_ref(),
        "Blank start opening (v1)"
    );
}

#[test]
fn diff_command_emits_structural_change_summary_for_seed_comparisons() {
    let diff: ProceduralGenerationReviewDiff = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args([
                "diff",
                "--left-preset",
                "bounded_v1",
                "--left-seed",
                "42",
                "--right-preset",
                "bounded_v1",
                "--right-seed",
                "256",
            ])
            .output()
            .expect("procedural_review diff should run"),
    );

    assert_eq!(diff.left_preset_id, "bounded_v1");
    assert_eq!(diff.right_preset_id, "bounded_v1");
    assert_eq!(diff.left_seed, 42);
    assert_eq!(diff.right_seed, 256);
    assert!(diff.left_resolved_landscape_profile_id.is_some());
    assert!(diff.right_resolved_landscape_profile_id.is_some());
    assert!(diff.left_topology_families.is_some());
    assert!(diff.right_topology_families.is_some());
    assert!(diff.left_ecology_pacing.is_some());
    assert!(diff.right_ecology_pacing.is_some());
    assert!(diff.left_opening_frame.is_some());
    assert!(diff.right_opening_frame.is_some());
    assert!(
        diff.resolved_landscape_profile_changed
            || diff.left_resolved_landscape_profile_id == diff.right_resolved_landscape_profile_id
    );
    assert!(
        diff.player_spawn_region_changed
            || diff.player_settlement_area_changed
            || !diff.only_in_left_resource_nodes.is_empty()
            || !diff.only_in_left_wildlife_spawns.is_empty()
    );
    assert!(diff.novelty_diff.structural_signature_changed);
    assert!(!diff.novelty_diff.changed_metrics.is_empty());
    assert!(
        diff.novelty_diff
            .summary
            .contains("Changed novelty metrics")
    );
    assert!(diff.novelty_diff.metrics.iter().any(|metric| {
        metric.metric_id == "resource_front_shape" && metric.left_summary != metric.right_summary
    }));
}

#[test]
fn diff_command_supports_explicit_start_policy_selection() {
    let diff: ProceduralGenerationReviewDiff = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args([
                "diff",
                "--left-preset",
                "bounded_v1",
                "--left-seed",
                "7",
                "--left-start-policy",
                "seeded_camp_v1",
                "--right-preset",
                "bounded_v1",
                "--right-seed",
                "7",
                "--right-start-policy",
                "blank_start_v1",
            ])
            .output()
            .expect("procedural_review diff should run"),
    );

    assert_eq!(
        diff.left_world_request
            .as_ref()
            .map(|request| request.start_policy.policy_id.as_ref()),
        Some("seeded_camp_v1")
    );
    assert_eq!(
        diff.right_world_request
            .as_ref()
            .map(|request| request.start_policy.policy_id.as_ref()),
        Some("blank_start_v1")
    );
}

#[test]
fn diff_command_surfaces_profile_driven_silhouette_changes_between_presets() {
    let diff: ProceduralGenerationReviewDiff = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args([
                "diff",
                "--left-preset",
                "bounded_v1",
                "--left-seed",
                "0",
                "--right-preset",
                "forager_shore_v1",
                "--right-seed",
                "7",
            ])
            .output()
            .expect("procedural_review diff should run"),
    );

    assert_eq!(
        diff.left_resolved_landscape_profile_id.as_deref(),
        Some("rich_bounded_v1")
    );
    assert_eq!(
        diff.right_resolved_landscape_profile_id.as_deref(),
        Some("shoreline_shelf_bounded_v1")
    );
    assert!(diff.resolved_landscape_profile_changed);
    assert!(diff.topology_families_changed);
    assert!(diff.ecology_pacing_changed);
    assert!(diff.opening_frame_changed);
    assert!(diff.starter_clearing_changed);
    assert!(
        diff.novelty_diff
            .changed_metrics
            .iter()
            .any(|metric| { metric == "topology_bundle" || metric == "landmark_package" })
    );
    assert!(
        !diff.only_in_left_terrain_features.is_empty()
            || !diff.only_in_right_terrain_features.is_empty()
    );
}

#[test]
fn diff_command_surfaces_forest_and_highland_signature_changes() {
    let diff: ProceduralGenerationReviewDiff = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args([
                "diff",
                "--left-preset",
                "bounded_v1",
                "--left-seed",
                "0",
                "--right-preset",
                "ridge_push_v1",
                "--right-seed",
                "22",
            ])
            .output()
            .expect("procedural_review diff should run"),
    );

    assert_eq!(
        diff.left_resolved_landscape_profile_id.as_deref(),
        Some("rich_bounded_v1")
    );
    assert_eq!(
        diff.right_resolved_landscape_profile_id.as_deref(),
        Some("highland_pass_bounded_v1")
    );
    assert!(diff.resolved_landscape_profile_changed);
    assert!(diff.topology_families_changed);
    assert!(diff.ecology_pacing_changed);
    assert!(diff.opening_frame_changed);
    assert!(
        diff.novelty_diff.changed_metrics.iter().any(|metric| {
            metric == "resource_front_shape" || metric == "wildlife_habitat_shape"
        })
    );
    assert!(
        !diff.only_in_left_terrain_features.is_empty()
            || !diff.only_in_right_terrain_features.is_empty()
    );
    assert!(
        !diff.only_in_left_resource_nodes.is_empty()
            || !diff.only_in_right_resource_nodes.is_empty()
    );
}

#[test]
fn snapshot_command_makes_attempt_status_explicit() {
    let snapshot: ProceduralGenerationReviewSnapshot = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args(["snapshot", "--preset", "ridge_push_v1", "--seed", "19"])
            .output()
            .expect("procedural_review snapshot should run"),
    );

    let provenance = snapshot
        .generation_provenance
        .expect("retrying snapshot should expose provenance");
    assert_eq!(
        snapshot.resolved_landscape_profile_id.as_deref(),
        Some(provenance.resolved_landscape_profile_id())
    );
    assert_eq!(
        snapshot.generation_attempt_index,
        Some(provenance.attempt_index)
    );
    assert_eq!(
        snapshot.generation_attempt_seed,
        Some(provenance.attempt_seed)
    );
    assert_eq!(
        provenance.resolved_landscape_profile_id(),
        snapshot
            .resolved_landscape_profile_id
            .as_deref()
            .expect("snapshot should expose the resolved landscape profile id")
    );
    assert!(provenance.attempt_seed >= snapshot.seed);
    assert!(snapshot.generation_summary.as_ref().is_some_and(|summary| {
        summary.contains("requested_seed=19")
            && summary.contains(&format!("attempt_index={}", provenance.attempt_index))
            && summary.contains(&format!("attempt_seed={}", provenance.attempt_seed))
            && summary.contains(&format!(
                "resolved_world={}",
                provenance.resolved_landscape_profile_id()
            ))
            && summary.contains(&format!(
                "resolved_landscape_profile={}",
                provenance.resolved_landscape_profile_id()
            ))
    }));
}

#[test]
fn matrix_command_emits_seed_sweep_novelty_artifact() {
    let matrix: ProceduralGenerationReviewSeedMatrix = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args([
                "matrix",
                "--preset",
                "bounded_v1",
                "--seed",
                "0",
                "--seed",
                "42",
                "--seed",
                "256",
            ])
            .output()
            .expect("procedural_review matrix should run"),
    );

    assert_eq!(matrix.preset_id, "bounded_v1");
    assert_eq!(matrix.seeds, vec![0, 42, 256]);
    assert_eq!(matrix.start_policy_ids, vec!["seeded_camp_v1"]);
    assert_eq!(matrix.entries.len(), 3);
    assert_eq!(matrix.pairwise_diffs.len(), 3);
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
fn matrix_command_supports_start_policy_matrices() {
    let matrix: ProceduralGenerationReviewSeedMatrix = decode_stdout_json(
        Command::new(env!("CARGO_BIN_EXE_procedural_review"))
            .args([
                "matrix",
                "--preset",
                "bounded_v1",
                "--seed",
                "0",
                "--seed",
                "42",
                "--start-policy",
                "seeded_camp_v1",
                "--start-policy",
                "blank_start_v1",
            ])
            .output()
            .expect("procedural_review matrix should run"),
    );

    assert_eq!(
        matrix.start_policy_ids,
        vec!["seeded_camp_v1", "blank_start_v1"]
    );
    assert_eq!(matrix.entries.len(), 4);
    assert!(matrix.entries.iter().any(|entry| {
        entry
            .world_request
            .as_ref()
            .is_some_and(|request| request.start_policy.policy_id.as_ref() == "blank_start_v1")
    }));
    assert!(matrix.pairwise_diffs.iter().any(|pair| {
        pair.left_world_request
            .as_ref()
            .zip(pair.right_world_request.as_ref())
            .is_some_and(|(left, right)| {
                left.requested_seed == right.requested_seed
                    && left.start_policy.policy_id != right.start_policy.policy_id
            })
    }));
}
