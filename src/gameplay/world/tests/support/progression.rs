use super::snapshots::ConstructionSiteSnapshot;
use crate::gameplay::construction::prelude::{ConstructionState, ConstructionTarget};
use crate::gameplay::economy::ResourceId;
use crate::gameplay::settlement::{
    BelongsToSettlement, ConstructionSite, SettlementResourceTargets,
};
use crate::gameplay::world::{GridPosition, bootstrap::ScenarioProgressionState};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioProgressionStateSnapshot {
    pub completed_once: Vec<&'static str>,
    pub active_repeatable: Vec<&'static str>,
}

impl ScenarioProgressionStateSnapshot {
    pub fn completed_once_contains(&self, stage_id: &str) -> bool {
        self.completed_once.contains(&stage_id)
    }

    pub fn active_repeatable_contains(&self, stage_id: &str) -> bool {
        self.active_repeatable.contains(&stage_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressionResourceTargetSnapshot {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaisedResourceTargetSnapshot {
    pub resource: ResourceId,
    pub previous_amount: u32,
    pub current_amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressionSettlementSnapshot {
    pub state: Option<ScenarioProgressionStateSnapshot>,
    pub queued_sites: Vec<ConstructionSiteSnapshot>,
    pub resource_targets: Vec<ProgressionResourceTargetSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressionTraceEntry {
    pub label: String,
    pub snapshot: ProgressionSettlementSnapshot,
    pub newly_completed_once: Vec<&'static str>,
    pub newly_activated_repeatable: Vec<&'static str>,
    pub newly_deactivated_repeatable: Vec<&'static str>,
    pub newly_queued_sites: Vec<ConstructionSiteSnapshot>,
    pub raised_resource_targets: Vec<RaisedResourceTargetSnapshot>,
}

impl ProgressionTraceEntry {
    fn from_snapshots(
        label: String,
        previous: Option<&ProgressionSettlementSnapshot>,
        snapshot: ProgressionSettlementSnapshot,
    ) -> Self {
        let Some(previous) = previous else {
            return Self {
                label,
                snapshot,
                newly_completed_once: Vec::new(),
                newly_activated_repeatable: Vec::new(),
                newly_deactivated_repeatable: Vec::new(),
                newly_queued_sites: Vec::new(),
                raised_resource_targets: Vec::new(),
            };
        };

        let current_state = snapshot.state.as_ref();
        let previous_state = previous.state.as_ref();

        Self {
            label,
            newly_completed_once: state_stage_deltas(current_state, previous_state, |state| {
                &state.completed_once
            }),
            newly_activated_repeatable: state_stage_deltas(
                current_state,
                previous_state,
                |state| &state.active_repeatable,
            ),
            newly_deactivated_repeatable: state_stage_deltas(
                previous_state,
                current_state,
                |state| &state.active_repeatable,
            ),
            newly_queued_sites: queued_site_deltas(&previous.queued_sites, &snapshot.queued_sites),
            raised_resource_targets: raised_resource_target_deltas(
                &previous.resource_targets,
                &snapshot.resource_targets,
            ),
            snapshot,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct ProgressionTrace {
    previous: Option<ProgressionSettlementSnapshot>,
    entries: Vec<ProgressionTraceEntry>,
}

impl ProgressionTrace {
    pub fn capture(
        &mut self,
        world: &mut World,
        settlement: Entity,
        label: impl Into<String>,
    ) -> ProgressionTraceEntry {
        let snapshot = progression_snapshot(world, settlement);
        let entry = ProgressionTraceEntry::from_snapshots(
            label.into(),
            self.previous.as_ref(),
            snapshot.clone(),
        );
        self.previous = Some(snapshot);
        self.entries.push(entry.clone());
        entry
    }

    pub fn entries(&self) -> &[ProgressionTraceEntry] {
        &self.entries
    }
}

pub fn progression_state_snapshot(
    world: &World,
    settlement: Entity,
) -> Option<ScenarioProgressionStateSnapshot> {
    let state = world.get::<ScenarioProgressionState>(settlement)?;
    Some(ScenarioProgressionStateSnapshot {
        completed_once: state.completed_once().collect(),
        active_repeatable: state.active_repeatable().collect(),
    })
}

pub fn progression_queued_site_snapshots(
    world: &mut World,
    settlement: Entity,
) -> Vec<ConstructionSiteSnapshot> {
    let mut snapshots = world
        .query_filtered::<(
            &BelongsToSettlement,
            &ConstructionTarget,
            &ConstructionState,
            &GridPosition,
        ), With<ConstructionSite>>()
        .iter(world)
        .filter_map(|(belongs_to, target, state, position)| {
            (belongs_to.settlement() == settlement).then_some(ConstructionSiteSnapshot {
                target: target.clone(),
                state: *state,
                position: *position,
            })
        })
        .collect::<Vec<_>>();
    sort_construction_sites(&mut snapshots);
    snapshots
}

pub fn progression_resource_target_snapshots(
    world: &World,
    settlement: Entity,
) -> Vec<ProgressionResourceTargetSnapshot> {
    let Some(resource_targets) = world.get::<SettlementResourceTargets>(settlement) else {
        return Vec::new();
    };
    let mut snapshots = resource_targets
        .iter()
        .map(|(resource, amount)| ProgressionResourceTargetSnapshot { resource, amount })
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| snapshot.resource);
    snapshots
}

pub fn progression_snapshot(
    world: &mut World,
    settlement: Entity,
) -> ProgressionSettlementSnapshot {
    ProgressionSettlementSnapshot {
        state: progression_state_snapshot(world, settlement),
        queued_sites: progression_queued_site_snapshots(world, settlement),
        resource_targets: progression_resource_target_snapshots(world, settlement),
    }
}

pub fn assert_completed_once_stages(
    snapshot: &ProgressionSettlementSnapshot,
    expected: &[&'static str],
) {
    let state = snapshot
        .state
        .as_ref()
        .expect("progression snapshot should expose state for this settlement");
    assert_eq!(state.completed_once, expected);
}

pub fn assert_active_repeatable_stages(
    snapshot: &ProgressionSettlementSnapshot,
    expected: &[&'static str],
) {
    let state = snapshot
        .state
        .as_ref()
        .expect("progression snapshot should expose state for this settlement");
    assert_eq!(state.active_repeatable, expected);
}

pub fn assert_newly_queued_sites(
    entry: &ProgressionTraceEntry,
    expected: &[ConstructionSiteSnapshot],
) {
    assert_eq!(entry.newly_queued_sites, expected);
}

pub fn assert_raised_resource_targets(
    entry: &ProgressionTraceEntry,
    expected: &[RaisedResourceTargetSnapshot],
) {
    assert_eq!(entry.raised_resource_targets, expected);
}

fn state_stage_deltas(
    current: Option<&ScenarioProgressionStateSnapshot>,
    previous: Option<&ScenarioProgressionStateSnapshot>,
    project: impl Fn(&ScenarioProgressionStateSnapshot) -> &[&'static str],
) -> Vec<&'static str> {
    let Some(current) = current else {
        return Vec::new();
    };
    let previous = previous.map(&project).unwrap_or_default();
    project(current)
        .iter()
        .copied()
        .filter(|stage_id| !previous.contains(stage_id))
        .collect()
}

fn queued_site_deltas(
    previous: &[ConstructionSiteSnapshot],
    current: &[ConstructionSiteSnapshot],
) -> Vec<ConstructionSiteSnapshot> {
    current
        .iter()
        .cloned()
        .filter(|snapshot| !previous.contains(snapshot))
        .collect()
}

fn raised_resource_target_deltas(
    previous: &[ProgressionResourceTargetSnapshot],
    current: &[ProgressionResourceTargetSnapshot],
) -> Vec<RaisedResourceTargetSnapshot> {
    let previous_targets = previous
        .iter()
        .map(|snapshot| (snapshot.resource, snapshot.amount))
        .collect::<BTreeMap<_, _>>();

    current
        .iter()
        .filter_map(|snapshot| {
            let previous_amount = previous_targets
                .get(&snapshot.resource)
                .copied()
                .unwrap_or(0);
            (snapshot.amount > previous_amount).then_some(RaisedResourceTargetSnapshot {
                resource: snapshot.resource,
                previous_amount,
                current_amount: snapshot.amount,
            })
        })
        .collect()
}

fn sort_construction_sites(sites: &mut [ConstructionSiteSnapshot]) {
    sites.sort_unstable_by_key(|snapshot| {
        (
            snapshot.target.0.clone(),
            snapshot.position.0.y,
            snapshot.position.0.x,
            construction_state_sort_key(snapshot.state),
        )
    });
}

const fn construction_state_sort_key(state: ConstructionState) -> u8 {
    match state {
        ConstructionState::Planned => 0,
        ConstructionState::Supplied => 1,
        ConstructionState::UnderConstruction => 2,
        ConstructionState::Completed => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::gameplay::economy::test_support::test_id;
    use crate::gameplay::testing::scenarios::bootstrap::{
        bootstrapped_scenario_app, scenario_settlements,
    };
    use crate::gameplay::world::bootstrap::scenario_ids;

    #[test]
    fn progression_trace_reports_stage_completion_and_side_effect_deltas() {
        let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
        let settlement = scenario_settlements(app.world_mut()).player;
        clear_settlement_construction_sites(app.world_mut(), settlement);

        let mut trace = ProgressionTrace::default();
        let before = trace.capture(app.world_mut(), settlement, "before second wave");
        assert_completed_once_stages(&before.snapshot, &[]);
        assert_active_repeatable_stages(&before.snapshot, &[]);
        assert!(before.newly_completed_once.is_empty());
        assert!(before.newly_queued_sites.is_empty());
        assert!(before.raised_resource_targets.is_empty());

        crate::gameplay::world::tests::support::runtime::run_fixed_step_with_runtime_invariants(
            &mut app,
        );

        let after = trace.capture(app.world_mut(), settlement, "after second wave");
        let mut expected_sites = vec![
            ConstructionSiteSnapshot {
                target: ConstructionTarget(
                    crate::gameplay::world::tests::support::building_content_id("crafters_hut"),
                ),
                state: ConstructionState::Planned,
                position: GridPosition::new(15, 20),
            },
            ConstructionSiteSnapshot {
                target: ConstructionTarget(
                    crate::gameplay::world::tests::support::building_content_id("hut"),
                ),
                state: ConstructionState::Planned,
                position: GridPosition::new(26, 24),
            },
            ConstructionSiteSnapshot {
                target: ConstructionTarget(
                    crate::gameplay::world::tests::support::building_content_id("storage_hut"),
                ),
                state: ConstructionState::Planned,
                position: GridPosition::new(30, 14),
            },
            ConstructionSiteSnapshot {
                target: ConstructionTarget(
                    crate::gameplay::world::tests::support::building_content_id("campfire"),
                ),
                state: ConstructionState::Planned,
                position: GridPosition::new(31, 19),
            },
        ];
        sort_construction_sites(&mut expected_sites);
        let mut expected_targets = vec![
            RaisedResourceTargetSnapshot {
                resource: test_id("sticks"),
                previous_amount: 144,
                current_amount: 176,
            },
            RaisedResourceTargetSnapshot {
                resource: test_id("stone"),
                previous_amount: 80,
                current_amount: 96,
            },
            RaisedResourceTargetSnapshot {
                resource: test_id("wooden_harpoon"),
                previous_amount: 2,
                current_amount: 4,
            },
            RaisedResourceTargetSnapshot {
                resource: test_id("primitive_knife"),
                previous_amount: 2,
                current_amount: 4,
            },
            RaisedResourceTargetSnapshot {
                resource: test_id("wooden_spear"),
                previous_amount: 2,
                current_amount: 4,
            },
        ];
        expected_targets.sort_unstable_by_key(|snapshot| snapshot.resource);
        assert_completed_once_stages(&after.snapshot, &["second_wave"]);
        assert_active_repeatable_stages(&after.snapshot, &[]);
        assert!(
            after
                .snapshot
                .state
                .as_ref()
                .expect("second wave snapshot should expose progression state")
                .completed_once_contains("second_wave")
        );
        assert_eq!(after.newly_completed_once, vec!["second_wave"]);
        assert_newly_queued_sites(&after, &expected_sites);
        assert_raised_resource_targets(&after, &expected_targets);
        assert_eq!(trace.entries().len(), 2);
    }

    #[test]
    fn progression_trace_reports_repeatable_activation_edges() {
        let baseline = ProgressionSettlementSnapshot {
            state: Some(ScenarioProgressionStateSnapshot {
                completed_once: Vec::new(),
                active_repeatable: Vec::new(),
            }),
            queued_sites: Vec::new(),
            resource_targets: Vec::new(),
        };
        let activated = ProgressionSettlementSnapshot {
            state: Some(ScenarioProgressionStateSnapshot {
                completed_once: Vec::new(),
                active_repeatable: vec!["repeatable-stage"],
            }),
            queued_sites: Vec::new(),
            resource_targets: Vec::new(),
        };
        let cleared = ProgressionSettlementSnapshot {
            state: Some(ScenarioProgressionStateSnapshot {
                completed_once: Vec::new(),
                active_repeatable: Vec::new(),
            }),
            queued_sites: Vec::new(),
            resource_targets: Vec::new(),
        };

        let activated_entry = ProgressionTraceEntry::from_snapshots(
            "activated".to_string(),
            Some(&baseline),
            activated.clone(),
        );
        assert!(
            activated_entry
                .snapshot
                .state
                .as_ref()
                .expect("repeatable snapshot should exist")
                .active_repeatable_contains("repeatable-stage")
        );
        assert_eq!(
            activated_entry.newly_activated_repeatable,
            vec!["repeatable-stage"]
        );
        assert!(activated_entry.newly_deactivated_repeatable.is_empty());

        let cleared_entry =
            ProgressionTraceEntry::from_snapshots("cleared".to_string(), Some(&activated), cleared);
        assert_eq!(
            cleared_entry.newly_deactivated_repeatable,
            vec!["repeatable-stage"]
        );
        assert!(cleared_entry.newly_activated_repeatable.is_empty());
    }

    fn clear_settlement_construction_sites(world: &mut World, settlement: Entity) {
        let entities = world
            .query_filtered::<(Entity, &BelongsToSettlement), With<ConstructionSite>>()
            .iter(world)
            .filter_map(|(entity, belongs_to)| {
                (belongs_to.settlement() == settlement).then_some(entity)
            })
            .collect::<Vec<_>>();

        for entity in entities {
            assert!(
                world.despawn(entity),
                "progression support tests should be able to despawn settlement sites"
            );
        }
    }
}
