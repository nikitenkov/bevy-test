mod contracts;

mod player_posture;

mod snapshots;

pub use self::contracts::{
    assert_scenario_bootstrap_manifest_contract, assert_scenario_manifest_matches_authored,
    assert_scenario_manifest_stays_within_authored_bounds,
    assert_scenario_storage_manifest_matches_authored, assert_scenario_world_fixture_contract,
};
pub use self::player_posture::{
    ScenarioBootstrapContractExpectations, assert_bootstrapped_build_placement_affordance,
    assert_bootstrapped_build_queue_posture, assert_open_job_minima,
    assert_scenario_logistics_posture, assert_scenario_unlock_posture,
    assert_shared_scenario_bootstrap_contracts, assert_starter_stash_matches_authored,
};
pub use self::snapshots::{
    ScenarioManifestSnapshot, ScenarioQueuedBuildSnapshot, ScenarioResourceAmountSnapshot,
    ScenarioResourceNodeSnapshot, ScenarioSettlementControlKind,
    ScenarioSettlementManifestSnapshot, ScenarioSettlementSnapshot, ScenarioStarterStashSnapshot,
    ScenarioStorageAnchorSnapshot, ScenarioWildlifeSnapshot, authored_scenario_manifest,
    authored_scenario_manifest_for_world_state, bootstrapped_settlement_snapshots, count_open_jobs,
    materialize_authored_scenario_manifest_for_world_state, scenario_manifest_snapshot,
    scenario_resource_node_snapshots, scenario_storage_anchor_snapshots,
    scenario_wildlife_snapshots, settlement_citizen_count, settlement_household_count,
    settlement_queued_build_snapshots, starter_stash_snapshot,
};
