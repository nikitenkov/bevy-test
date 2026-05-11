use crate::gameplay::economy::catalog::nodes::{
    ForestLifecyclePolicy, ForestWoodLifecycleLayer, ForestWoodLifecycleMembership,
};
use crate::gameplay::world::{ForestLifecycleStage, GameTimeDuration};

#[test]
fn mature_stage_occupies_cell_and_is_harvestable() {
    assert!(ForestLifecycleStage::Mature.occupies_cell());
    assert!(ForestLifecycleStage::Mature.is_harvestable());
}

#[test]
fn stump_stage_is_non_occupying_and_non_harvestable() {
    assert!(!ForestLifecycleStage::Stump.occupies_cell());
    assert!(!ForestLifecycleStage::Stump.is_harvestable());
}

#[test]
fn sapling_stage_is_non_occupying_and_non_harvestable() {
    assert!(!ForestLifecycleStage::Sapling.occupies_cell());
    assert!(!ForestLifecycleStage::Sapling.is_harvestable());
}

#[test]
fn forest_lifecycle_policy_total_duration_sums_stage_durations() {
    let policy = ForestLifecyclePolicy::new(
        GameTimeDuration::from_hours(84),
        GameTimeDuration::from_hours(84),
    );

    assert_eq!(policy.total_duration(), GameTimeDuration::from_hours(168));
}

#[test]
fn ground_wood_layers_are_marked_as_low_tech_salvage() {
    let fallen_timber = ForestWoodLifecycleMembership::new(
        "temperate_woodland",
        ForestWoodLifecycleLayer::FallenTimber,
    );
    let stick_scrub = ForestWoodLifecycleMembership::new(
        "temperate_woodland",
        ForestWoodLifecycleLayer::StickScrub,
    );

    assert!(fallen_timber.is_low_tech_salvage());
    assert!(stick_scrub.is_low_tech_salvage());
    assert!(!fallen_timber.is_living_tree());
    assert!(!stick_scrub.is_living_tree());
}
