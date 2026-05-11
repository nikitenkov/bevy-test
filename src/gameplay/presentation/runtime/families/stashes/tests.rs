use super::super::testing::starter_stash_visual_spec_from_world;
use super::*;
use crate::gameplay::presentation::placeholder::starter_stash_visual_transform;
use crate::gameplay::settlement::{SettlementBundle, SettlementId, StarterStashBundle};

#[test]
fn starter_stash_visual_spec_uses_grid_anchor() {
    let mut world = crate::gameplay::presentation::placeholder::placeholder_test_world(false);
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(9), "Gamma"))
        .id();
    let stash = world
        .spawn((StarterStashBundle::new(settlement), GridPosition::new(3, 4)))
        .id();

    let spec = starter_stash_visual_spec_from_world(&mut world, stash).expect("stash spec");

    assert_eq!(
        spec.transform,
        starter_stash_visual_transform(GridPosition::new(3, 4))
    );
}
