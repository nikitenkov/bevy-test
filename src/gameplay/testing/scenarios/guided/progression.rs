use crate::prelude::*;

use crate::gameplay::ai::{ActivityPlanOwner, ActivityPrimitive, CurrentIntention};
use crate::gameplay::construction::components::{
    ConstructionMaterialRequirements, RemainingConstructionWork,
};
use crate::gameplay::construction::prelude::{ConstructionState, ConstructionTarget};
use crate::gameplay::economy::{Inventory, StorageAccess};
use crate::gameplay::settlement::{ConstructionSite, StarterStash};
use crate::gameplay::testing::{
    autonomy::{AutonomySignal, GuidedAutonomyFixture, SettlementAutonomyReport},
    capture::collect_single_marked_storage_snapshot,
    inspectors::{
        TestingCitizenSnapshot, TestingJobSnapshot, collect_citizen_snapshots,
        collect_job_snapshots,
    },
    resource_snapshots::{snapshot_ready_food_amount, snapshot_resource_amount},
};
use crate::gameplay::world::GridRect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuidedProbeWindow {
    SharedSignals,
    EconomyFunctional,
    FoodRestockAcceptance,
    FollowUpStorageCompletionBudget,
    BuildCompletionStall,
    BuildCompletionGrace,
}

impl GuidedProbeWindow {
    pub const fn seconds(self) -> u32 {
        match self {
            Self::SharedSignals => 240,
            Self::EconomyFunctional => 400,
            Self::FoodRestockAcceptance => 360,
            Self::FollowUpStorageCompletionBudget => 240,
            Self::BuildCompletionStall => 90,
            Self::BuildCompletionGrace => 180,
        }
    }

    pub const fn steps(self) -> usize {
        self.seconds() as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuidedProgressionScenarioSpec {
    seconds: u32,
}

impl GuidedProgressionScenarioSpec {
    pub const fn new(seconds: u32) -> Self {
        Self { seconds }
    }

    pub const fn shared_signals() -> Self {
        Self::new(GuidedProbeWindow::SharedSignals.seconds())
    }

    pub const fn economy_functional() -> Self {
        Self::new(GuidedProbeWindow::EconomyFunctional.seconds())
    }

    pub const fn seconds(self) -> u32 {
        self.seconds
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidedCampfireSiteSnapshot {
    pub state: ConstructionState,
    pub delivered_sticks: u32,
    pub delivered_stone: u32,
    pub required_sticks: u32,
    pub required_stone: u32,
    pub remaining_work: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidedStarterStashSnapshot {
    pub public_sticks: u32,
    pub public_stone: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidedJobSnapshot(pub TestingJobSnapshot);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidedCitizenInventorySnapshot {
    pub sticks: u32,
    pub stone: u32,
    pub ready_food: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuidedCitizenSnapshot {
    pub entity: Entity,
    pub intention: CurrentIntention,
    pub plan_owner: Option<ActivityPlanOwner>,
    pub current_activity: Option<ActivityPrimitive>,
    pub move_target: Option<GridRect>,
    pub carried_resources: Option<GuidedCitizenInventorySnapshot>,
    pub storage_access: Option<StorageAccess>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuidedProgressionSnapshot {
    pub campfire_site: Option<GuidedCampfireSiteSnapshot>,
    pub starter_stash: Option<GuidedStarterStashSnapshot>,
    pub jobs: Vec<GuidedJobSnapshot>,
    pub citizens: Vec<GuidedCitizenSnapshot>,
}

pub struct GuidedProgressionProbe {
    report: SettlementAutonomyReport,
    snapshot: GuidedProgressionSnapshot,
}

impl GuidedProgressionProbe {
    pub const fn report(&self) -> &SettlementAutonomyReport {
        &self.report
    }

    pub fn expect_campfire_completed(&self) {
        self.report.expect_signal(
            AutonomySignal::CampfireBuilt,
            &format!(
                "guided campfire progress stalled; snapshot: {:?}",
                self.snapshot
            ),
        );
    }

    pub fn expect_ready_food_stocked(&self) {
        self.report.expect_signal(
            AutonomySignal::ReadyFoodInStorage,
            &format!(
                "guided ready-food restock stalled; snapshot: {:?}",
                self.snapshot
            ),
        );
    }
}

pub fn run_guided_progression_probe(
    fixture: &mut GuidedAutonomyFixture,
    seconds: u32,
) -> GuidedProgressionProbe {
    run_guided_progression_scenario(fixture, GuidedProgressionScenarioSpec::new(seconds))
}

pub fn run_guided_progression_scenario(
    fixture: &mut GuidedAutonomyFixture,
    spec: GuidedProgressionScenarioSpec,
) -> GuidedProgressionProbe {
    let report = fixture.run_probe(spec.seconds());
    let snapshot = collect_guided_progression_snapshot(&mut fixture.app);
    GuidedProgressionProbe { report, snapshot }
}

pub fn collect_guided_progression_snapshot(app: &mut App) -> GuidedProgressionSnapshot {
    let world = app.world_mut();
    GuidedProgressionSnapshot {
        campfire_site: collect_guided_campfire_site_snapshot(world),
        starter_stash: collect_guided_starter_stash_snapshot(world),
        jobs: collect_guided_job_snapshots(world),
        citizens: collect_guided_citizen_snapshots(world),
    }
}

fn collect_guided_campfire_site_snapshot(world: &mut World) -> Option<GuidedCampfireSiteSnapshot> {
    world
        .query_filtered::<(
            &ConstructionTarget,
            &ConstructionState,
            &ConstructionMaterialRequirements,
            &Inventory,
            &RemainingConstructionWork,
        ), With<ConstructionSite>>()
        .iter(world)
        .find_map(|(target, state, requirements, inventory, remaining_work)| {
            (*target
                == ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ))
            .then_some(GuidedCampfireSiteSnapshot {
                state: *state,
                delivered_sticks: inventory.amount(test_id("sticks")),
                delivered_stone: inventory.amount(test_id("stone")),
                required_sticks: requirements.required_amount(test_id("sticks")),
                required_stone: requirements.required_amount(test_id("stone")),
                remaining_work: remaining_work.0,
            })
        })
}

fn collect_guided_starter_stash_snapshot(world: &mut World) -> Option<GuidedStarterStashSnapshot> {
    collect_single_marked_storage_snapshot::<StarterStash>(world, StorageAccess::Public).map(
        |snapshot| GuidedStarterStashSnapshot {
            public_sticks: snapshot_resource_amount(&snapshot.contents, test_id("sticks")),
            public_stone: snapshot_resource_amount(&snapshot.contents, test_id("stone")),
        },
    )
}

fn collect_guided_job_snapshots(world: &mut World) -> Vec<GuidedJobSnapshot> {
    collect_job_snapshots(world)
        .into_iter()
        .map(GuidedJobSnapshot)
        .collect()
}

fn collect_guided_citizen_snapshots(world: &mut World) -> Vec<GuidedCitizenSnapshot> {
    let resource_catalog = world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .clone();
    collect_citizen_snapshots(world)
        .into_iter()
        .map(|snapshot| guided_citizen_snapshot_from_testing(snapshot, &resource_catalog))
        .collect()
}

fn guided_citizen_snapshot_from_testing(
    snapshot: TestingCitizenSnapshot,
    resource_catalog: &crate::gameplay::economy::ResourceCatalog,
) -> GuidedCitizenSnapshot {
    GuidedCitizenSnapshot {
        entity: snapshot.entity,
        intention: snapshot.intention,
        plan_owner: snapshot.plan_owner,
        current_activity: snapshot.current_activity,
        move_target: snapshot.move_target,
        carried_resources: (!snapshot.carried_resources.is_empty()).then_some(
            GuidedCitizenInventorySnapshot {
                sticks: snapshot_resource_amount(&snapshot.carried_resources, test_id("sticks")),
                stone: snapshot_resource_amount(&snapshot.carried_resources, test_id("stone")),
                ready_food: snapshot_ready_food_amount(
                    &snapshot.carried_resources,
                    resource_catalog,
                ),
            },
        ),
        storage_access: snapshot.storage_access,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guided_progression_probe_uses_shared_autonomy_signals() {
        let mut fixture = GuidedAutonomyFixture::progression();
        let probe = run_guided_progression_probe(&mut fixture, 240);

        probe.expect_campfire_completed();
        probe.expect_ready_food_stocked();
        assert!(probe.report().observed(AutonomySignal::ReadyFoodInStorage));
    }

    #[test]
    fn guided_progression_economy_is_functional_after_campfire() {
        let mut fixture = GuidedAutonomyFixture::progression();
        let probe = run_guided_progression_probe(&mut fixture, 400);
        probe.expect_ready_food_stocked();
        probe.expect_campfire_completed();
    }
}
