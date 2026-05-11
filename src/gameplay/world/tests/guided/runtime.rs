use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::building_kind;
use super::fixtures::{
    place_runtime_building_near_camp, player_camp_anchor, runtime_speed_guided_snapshot,
};
use crate::gameplay::settlement::PlayerControlledSettlement;
use crate::gameplay::world::Season;
use crate::gameplay::world::scenario_ids;
use crate::prelude::*;

fn assert_guided_opening_three_manual_follow_up_buildings_keep_everyone_alive(speed: f32) {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let camp_anchor = player_camp_anchor(app.world_mut());

    let follow_up_buildings = [
        building_kind("hut"),
        building_kind("storage_hut"),
        building_kind("drying_rack"),
    ]
    .into_iter()
    .map(|building| {
        let anchor = place_runtime_building_near_camp(
            app.world_mut(),
            settlement,
            building.clone(),
            camp_anchor,
        );
        (building, anchor)
    })
    .collect::<Vec<_>>();

    let snapshot = runtime_speed_guided_snapshot(app, settlement, &follow_up_buildings, speed);

    assert_eq!(snapshot.season, Season::Winter);
    assert!(
        snapshot.death_reasons.is_empty(),
        "guided opening should survive the first winter after placing hut, storage hut, and drying rack at {speed}x; snapshot={snapshot:#?}",
    );
    assert_eq!(
        snapshot.completed_buildings.len(),
        follow_up_buildings.len(),
        "guided opening should complete the placed follow-up buildings before first winter at {speed}x: {snapshot:#?}"
    );
    assert!(
        snapshot.frames_with_multiple_fixed_steps > 0,
        "guided cadence diagnostics should record multi-step Updates at {speed}x: {snapshot:#?}"
    );
    assert!(
        snapshot.max_fixed_steps_per_frame > 1,
        "guided cadence diagnostics should report fixed-step pressure greater than one per Update at {speed}x: {snapshot:#?}"
    );
}

#[test]
fn guided_opening_three_manual_follow_up_buildings_keep_everyone_alive_at_16x() {
    assert_guided_opening_three_manual_follow_up_buildings_keep_everyone_alive(16.0);
}

#[test]
fn guided_opening_three_manual_follow_up_buildings_keep_everyone_alive_at_32x() {
    assert_guided_opening_three_manual_follow_up_buildings_keep_everyone_alive(32.0);
}
