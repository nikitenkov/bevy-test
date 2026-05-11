#[cfg(test)]
use std::time::Duration;

#[cfg(test)]
use super::fixtures::{OwnershipGraphBuilder, wire_household_child, wire_household_couple};
use super::runtime::describe_entity;
#[cfg(test)]
use super::runtime::{GameplayStepDriver, gameplay_test_app};
use crate::prelude::*;

mod households;

mod interior;

mod job_claims;

mod farming;

mod derived;

mod forest_lifecycle;

mod ownership;

mod reservations;

mod wildlife;

mod buildings;

type RuntimeInvariantCollector = fn(&mut World, &mut Vec<String>);

#[derive(Clone, Copy)]
struct RuntimeInvariantSuite {
    collectors: &'static [RuntimeInvariantCollector],
}

impl RuntimeInvariantSuite {
    const fn new(collectors: &'static [RuntimeInvariantCollector]) -> Self {
        Self { collectors }
    }

    fn collect(self, world: &mut World, violations: &mut Vec<String>) {
        for collector in self.collectors {
            collector(world, violations);
        }
    }
}

const OWNERSHIP_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[ownership::collect_missing_settlement_ownership_violations]);
const HOUSEHOLD_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[households::collect_household_and_family_invariant_violations]);
const JOB_CLAIM_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[job_claims::collect_job_invariant_violations]);
const FARMING_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[farming::collect_farming_invariant_violations]);
const RESERVATION_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[reservations::collect_reservation_invariant_violations]);
const WILDLIFE_STEP_INVARIANT_SUITE: RuntimeInvariantSuite = RuntimeInvariantSuite::new(&[
    wildlife::collect_carcass_transition_invariant_violations,
    wildlife::collect_herd_membership_invariant_violations,
    wildlife::collect_reproduction_lifecycle_invariant_violations,
]);
const INTERIOR_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[interior::collect_interior_relationship_violations]);
const WILDLIFE_POST_CLEANUP_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[wildlife::collect_dead_wildlife_cleanup_violations]);
const BUILDING_CAPABILITY_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[buildings::collect_building_capability_violations]);
const CLEANUP_OWNERSHIP_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[derived::collect_cleanup_ownership_violations]);
const FOREST_LIFECYCLE_INVARIANT_SUITE: RuntimeInvariantSuite =
    RuntimeInvariantSuite::new(&[forest_lifecycle::collect_forest_lifecycle_violations]);

const STEP_RUNTIME_INVARIANT_SUITES: &[RuntimeInvariantSuite] = &[
    OWNERSHIP_INVARIANT_SUITE,
    HOUSEHOLD_INVARIANT_SUITE,
    JOB_CLAIM_INVARIANT_SUITE,
    FARMING_INVARIANT_SUITE,
    RESERVATION_INVARIANT_SUITE,
    WILDLIFE_STEP_INVARIANT_SUITE,
    INTERIOR_INVARIANT_SUITE,
    BUILDING_CAPABILITY_INVARIANT_SUITE,
    CLEANUP_OWNERSHIP_INVARIANT_SUITE,
    FOREST_LIFECYCLE_INVARIANT_SUITE,
];

const FULL_RUNTIME_INVARIANT_SUITES: &[RuntimeInvariantSuite] = &[
    OWNERSHIP_INVARIANT_SUITE,
    HOUSEHOLD_INVARIANT_SUITE,
    JOB_CLAIM_INVARIANT_SUITE,
    FARMING_INVARIANT_SUITE,
    RESERVATION_INVARIANT_SUITE,
    WILDLIFE_STEP_INVARIANT_SUITE,
    INTERIOR_INVARIANT_SUITE,
    BUILDING_CAPABILITY_INVARIANT_SUITE,
    CLEANUP_OWNERSHIP_INVARIANT_SUITE,
    FOREST_LIFECYCLE_INVARIANT_SUITE,
    WILDLIFE_POST_CLEANUP_INVARIANT_SUITE,
];

/// Assert shared runtime invariants.
pub fn assert_runtime_invariants(world: &mut World) {
    assert_runtime_invariants_with_context(world, "runtime invariant check");
}

/// Assert runtime invariants that should hold during ordinary gameplay steps, before post-probe
/// cleanup has run.
pub fn assert_runtime_step_invariants_with_context(world: &mut World, context: &str) {
    let violations = runtime_step_invariant_violations(world);
    assert!(
        violations.is_empty(),
        "{context}: runtime invariant violations:\n{}",
        violations.join("\n")
    );
}

/// Assert shared runtime invariants and include a caller-provided context label on failure.
pub fn assert_runtime_invariants_with_context(world: &mut World, context: &str) {
    let violations = runtime_invariant_violations(world);
    assert!(
        violations.is_empty(),
        "{context}: runtime invariant violations:\n{}",
        violations.join("\n")
    );
}

pub fn assert_cleanup_ownership_invariants(world: &mut World) {
    assert_cleanup_ownership_invariants_with_context(world, "cleanup ownership invariant check");
}

pub fn assert_cleanup_ownership_invariants_with_context(world: &mut World, context: &str) {
    let violations = cleanup_ownership_invariant_violations(world);
    assert!(
        violations.is_empty(),
        "{context}: cleanup ownership invariant violations:\n{}",
        violations.join("\n")
    );
}

pub fn runtime_step_invariant_violations(world: &mut World) -> Vec<String> {
    collect_runtime_invariant_violations(world, STEP_RUNTIME_INVARIANT_SUITES)
}

pub fn runtime_invariant_violations(world: &mut World) -> Vec<String> {
    collect_runtime_invariant_violations(world, FULL_RUNTIME_INVARIANT_SUITES)
}

pub fn cleanup_ownership_invariant_violations(world: &mut World) -> Vec<String> {
    collect_runtime_invariant_violations(world, &[CLEANUP_OWNERSHIP_INVARIANT_SUITE])
}

fn collect_runtime_invariant_violations(
    world: &mut World,
    suites: &[RuntimeInvariantSuite],
) -> Vec<String> {
    let mut violations = Vec::new();
    for suite in suites {
        suite.collect(world, &mut violations);
    }
    violations.sort_unstable();
    violations
}

pub fn flush_post_probe_cleanup(app: &mut App) {
    for _ in 0..12 {
        wildlife::cleanup_dead_wildlife(app.world_mut());
        crate::gameplay::world::wildlife::cleanup_inactive_herd_memberships(app.world_mut());
        app.update();
    }
    wildlife::cleanup_dead_wildlife(app.world_mut());
    crate::gameplay::world::wildlife::cleanup_inactive_herd_memberships(app.world_mut());
}

#[cfg(test)]
mod tests {
    use bevy::ecs::relationship::RelationshipHookMode;

    use super::*;
    use crate::gameplay::world::wildlife::{
        FaunaBirthCooldownTimer, FaunaGestationTimer, FaunaPregnancy,
    };

    #[derive(Clone, Copy)]
    struct OwnershipInvariantEntities {
        alpha_worker: Entity,
        alpha_job: Entity,
        alpha_building: Entity,
        alpha_site: Entity,
        beta_worker: Entity,
        beta_stash: Entity,
        reservation: Entity,
    }

    fn build_valid_ownership_invariant_world() -> (World, OwnershipInvariantEntities) {
        let mut world = World::new();
        let (alpha_settlement, alpha_worker, alpha_job, alpha_building, alpha_site, alpha_stash) = {
            let mut alpha = OwnershipGraphBuilder::new(&mut world, SettlementId::new(1), "Alpha");
            (
                alpha.settlement(),
                alpha.citizen("Alpha worker"),
                alpha.job("Carry logs"),
                alpha.building(),
                alpha.site(),
                alpha.stash(),
            )
        };
        let (beta_worker, beta_stash) = {
            let mut beta = OwnershipGraphBuilder::new(&mut world, SettlementId::new(2), "Beta");
            (beta.citizen("Beta worker"), beta.stash())
        };

        world
            .entity_mut(alpha_job)
            .insert((JobLifecycle::Claimed, ClaimedByWorker(alpha_worker)));
        world
            .entity_mut(alpha_building)
            .insert((Inventory::default(), StorageAccess::Public));
        let reservation = world
            .spawn((
                Name::new("Food reservation"),
                ResourceReservation,
                BelongsToSettlement(alpha_settlement),
                HeldByReservationOwner(alpha_worker),
                ReservesTarget(alpha_stash),
                Reservation {
                    resource: test_id("raw_fish"),
                    amount: 1,
                    kind: ReservationKind::Source,
                    purpose: reservation_purposes::FOOD_SOURCE,
                },
            ))
            .id();

        (
            world,
            OwnershipInvariantEntities {
                alpha_worker,
                alpha_job,
                alpha_building,
                alpha_site,
                beta_worker,
                beta_stash,
                reservation,
            },
        )
    }

    #[test]
    #[should_panic(
        expected = "gameplay-loop update before fixed step 1: runtime invariant violations"
    )]
    fn strict_gameplay_step_helper_panics_with_step_context() {
        let mut app = gameplay_test_app();
        app.world_mut().spawn(Citizen);

        GameplayStepDriver::new(&mut app).run_gameplay_steps(1, Duration::from_secs(1));
    }

    #[test]
    fn runtime_invariant_sweep_flags_claimed_jobs_without_active_claimants() {
        let (mut world, entities) = build_valid_ownership_invariant_world();
        world
            .entity_mut(entities.alpha_job)
            .remove::<ClaimedByWorker>();

        let violations = runtime_step_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("has no active ClaimedByWorker")),
            "expected a missing active-claimant violation, got {violations:?}"
        );
    }

    #[test]
    fn runtime_invariant_sweep_flags_claim_relationships_on_non_claimed_lifecycles() {
        for lifecycle in [
            JobLifecycle::Open,
            JobLifecycle::Blocked,
            JobLifecycle::Suspended,
            JobLifecycle::Completed,
            JobLifecycle::Cancelled,
        ] {
            let (mut world, entities) = build_valid_ownership_invariant_world();
            world.entity_mut(entities.alpha_job).insert(lifecycle);

            let violations = runtime_step_invariant_violations(&mut world);

            assert!(
                violations.iter().any(|violation| {
                    violation.contains(&format!("lifecycle {lifecycle:?}"))
                        && violation.contains("still carries ClaimedByWorker")
                }),
                "expected a stale claim relationship violation for {lifecycle:?}, got {violations:?}"
            );
        }
    }

    #[test]
    fn runtime_invariant_sweep_flags_missing_claim_workers_and_reverse_links() {
        for case in [
            "missing_worker",
            "worker_without_settlement",
            "missing_reverse_claims",
        ] {
            let (mut world, entities) = build_valid_ownership_invariant_world();

            match case {
                "missing_worker" => {
                    let missing_worker =
                        Entity::from_raw_u32(900_001).expect("valid missing worker entity");
                    world
                        .entity_mut(entities.alpha_job)
                        .remove::<ClaimedByWorker>();
                    world
                        .entity_mut(entities.alpha_job)
                        .insert_with_relationship_hook_mode(
                            ClaimedByWorker(missing_worker),
                            RelationshipHookMode::Skip,
                        );
                }
                "worker_without_settlement" => {
                    world
                        .entity_mut(entities.alpha_worker)
                        .remove::<BelongsToSettlement>();
                }
                "missing_reverse_claims" => {
                    world
                        .entity_mut(entities.alpha_job)
                        .remove::<ClaimedByWorker>();
                    world
                        .entity_mut(entities.alpha_job)
                        .insert_with_relationship_hook_mode(
                            ClaimedByWorker(entities.alpha_worker),
                            RelationshipHookMode::Skip,
                        );
                }
                _ => unreachable!(),
            }

            let violations = runtime_step_invariant_violations(&mut world);
            let expected_fragment = match case {
                "missing_worker" => "references missing worker",
                "worker_without_settlement" => "without BelongsToSettlement",
                "missing_reverse_claims" => "missing reverse ClaimedSettlementJobs",
                _ => unreachable!(),
            };
            assert!(
                violations
                    .iter()
                    .any(|violation| violation.contains(expected_fragment)),
                "expected {expected_fragment:?} for {case}, got {violations:?}"
            );
        }
    }

    #[test]
    fn runtime_invariant_sweep_flags_cross_settlement_claims() {
        let mut world = World::new();
        let alpha_job = {
            let mut alpha = OwnershipGraphBuilder::new(&mut world, SettlementId::new(1), "Alpha");
            alpha.job("Carry logs")
        };
        let beta_worker = {
            let mut beta = OwnershipGraphBuilder::new(&mut world, SettlementId::new(2), "Beta");
            beta.citizen("Beta worker")
        };

        world
            .entity_mut(alpha_job)
            .insert((JobLifecycle::Claimed, ClaimedByWorker(beta_worker)));

        let violations = runtime_step_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("crosses settlement boundary")),
            "expected a cross-settlement claim violation, got {violations:?}"
        );
    }

    #[test]
    fn runtime_invariant_sweep_flags_stale_hunt_reservations_and_carcass_behavior_leaks() {
        let mut world = World::new();
        let (settlement, worker) = {
            let mut graph =
                OwnershipGraphBuilder::new(&mut world, SettlementId::new(1), "Founders");
            (graph.settlement(), graph.citizen("Hunter"))
        };
        let carcass = world
            .spawn((
                Name::new("Old Deer"),
                Carcass,
                CurrentIntention::Roam,
                Needs::default(),
            ))
            .id();
        world.spawn((
            Name::new("Stale hunt target"),
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(carcass),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::HUNT_TARGET,
            },
        ));

        let violations = runtime_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("hunt-target reservation")),
            "expected a stale hunt-target reservation violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("carcass")),
            "expected a carcass behavior leak violation, got {violations:?}"
        );
    }

    #[test]
    fn runtime_invariant_sweep_flags_stale_herd_memberships() {
        let mut world = World::new();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let wild_pig = WildlifeSpeciesId::from_authored_key("wild_pig");
        let herd = world
            .spawn(FaunaHerd::new(
                "deer:north_woods",
                deer,
                GridRect::new(0, 0, 6, 6),
                GridRect::new(0, 5, 6, 1),
                FaunaHerdCapacity::new(4, 8),
            ))
            .id();

        world.spawn((
            Name::new("Dead herd deer"),
            Wildlife,
            deer,
            LifeState::Dead,
            BelongsToHerd::new(herd),
        ));
        world.spawn((
            Name::new("Wrong herd pig"),
            Wildlife,
            wild_pig,
            LifeState::Alive,
            BelongsToHerd::new(herd),
        ));
        let carcass = world
            .spawn((
                Name::new("Herd carcass"),
                Carcass,
                deer,
                BelongsToHerd::new(herd),
                LivingMaturationTimer::new(GameTimeDuration::from_hours(1)),
                FaunaGestationTimer::new(GameTimeDuration::from_hours(1)),
                FaunaBirthCooldownTimer::new(GameTimeDuration::from_hours(1)),
            ))
            .id();
        world.entity_mut(carcass).insert(FaunaPregnancy::new(
            deer,
            herd,
            carcass,
            carcass,
            1,
            vec![LivingSex::Female],
        ));

        let violations = runtime_step_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("inactive but still belongs to herd")),
            "expected inactive herd member violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("has species")),
            "expected wrong-species herd member violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("BelongsToHerd")),
            "expected carcass herd membership leak violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("FaunaPregnancy")),
            "expected carcass pregnancy leak violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("FaunaGestationTimer")),
            "expected carcass gestation leak violation, got {violations:?}"
        );
    }

    #[test]
    fn runtime_invariant_sweep_flags_invalid_reproduction_lifecycle_state() {
        let mut world = World::new();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let herd = world
            .spawn(FaunaHerd::new(
                "deer:reproduction_invalid",
                deer,
                GridRect::new(0, 0, 6, 6),
                GridRect::new(0, 5, 6, 1),
                FaunaHerdCapacity::new(4, 8),
            ))
            .id();

        let pregnant_male = world
            .spawn((
                Name::new("Pregnant buck"),
                Wildlife,
                deer,
                LifeState::Alive,
                LivingSex::Male,
                LivingMaturityStage::Adult,
                BelongsToHerd::new(herd),
                FaunaGestationTimer::new(GameTimeDuration::from_hours(1)),
            ))
            .id();
        world.entity_mut(pregnant_male).insert(FaunaPregnancy::new(
            deer,
            herd,
            pregnant_male,
            pregnant_male,
            2,
            vec![LivingSex::Female],
        ));

        let pregnant_juvenile = world
            .spawn((
                Name::new("Pregnant juvenile"),
                Wildlife,
                deer,
                LifeState::Alive,
                LivingSex::Female,
                LivingMaturityStage::Juvenile,
                LivingMaturationTimer::new(GameTimeDuration::from_hours(1)),
                BelongsToHerd::new(herd),
                FaunaGestationTimer::new(GameTimeDuration::from_hours(1)),
            ))
            .id();
        world
            .entity_mut(pregnant_juvenile)
            .insert(FaunaPregnancy::new(
                deer,
                herd,
                pregnant_juvenile,
                pregnant_male,
                3,
                vec![LivingSex::Female],
            ));

        let dead_pregnant_mother = world
            .spawn((
                Name::new("Dead pregnant doe"),
                Wildlife,
                deer,
                LifeState::Dead,
                LivingSex::Female,
                LivingMaturityStage::Adult,
                BelongsToHerd::new(herd),
                FaunaGestationTimer::new(GameTimeDuration::from_hours(1)),
            ))
            .id();
        world
            .entity_mut(dead_pregnant_mother)
            .insert(FaunaPregnancy::new(
                deer,
                herd,
                dead_pregnant_mother,
                pregnant_male,
                4,
                vec![LivingSex::Female],
            ));

        world.spawn((
            Name::new("Lost juvenile"),
            Wildlife,
            deer,
            LifeState::Alive,
            LivingSex::Female,
            LivingMaturityStage::Juvenile,
            LivingMaturationTimer::new(GameTimeDuration::from_hours(1)),
        ));

        world.spawn((
            Name::new("Timerless herd juvenile"),
            Wildlife,
            deer,
            LifeState::Alive,
            LivingSex::Female,
            LivingMaturityStage::Juvenile,
            BelongsToHerd::new(herd),
        ));

        let adult_with_maturation = world
            .spawn((
                Name::new("Adult with stale maturation"),
                Wildlife,
                deer,
                LifeState::Alive,
                LivingSex::Female,
                LivingMaturityStage::Adult,
                BelongsToHerd::new(herd),
                LivingMaturationTimer::new(GameTimeDuration::from_hours(1)),
            ))
            .id();

        let violations = runtime_step_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("requires LivingSex::Female")),
            "expected pregnant male violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("requires LivingMaturityStage::Adult")),
            "expected pregnant juvenile violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("not an alive wildlife mother")),
            "expected dead pregnant mother violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("has no herd membership")),
            "expected juvenile herd violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("has no LivingMaturationTimer")),
            "expected juvenile maturation violation, got {violations:?}"
        );
        assert!(
            violations.iter().any(|violation| {
                violation.contains("Adult with stale maturation")
                    && violation.contains("LivingMaturationTimer but maturity")
            }),
            "expected adult stale maturation violation, got {violations:?}"
        );
        assert!(world.get_entity(adult_with_maturation).is_ok());
    }

    #[test]
    fn runtime_invariant_sweep_accepts_valid_reproduction_lifecycle_state() {
        let mut world = World::new();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let herd = world
            .spawn(FaunaHerd::new(
                "deer:reproduction_valid",
                deer,
                GridRect::new(0, 0, 6, 6),
                GridRect::new(0, 5, 6, 1),
                FaunaHerdCapacity::new(4, 8),
            ))
            .id();
        let father = world
            .spawn((
                Name::new("Valid buck"),
                Wildlife,
                deer,
                LifeState::Alive,
                LivingSex::Male,
                LivingMaturityStage::Adult,
                BelongsToHerd::new(herd),
            ))
            .id();
        let mother = world
            .spawn((
                Name::new("Valid pregnant doe"),
                Wildlife,
                deer,
                LifeState::Alive,
                LivingSex::Female,
                LivingMaturityStage::Adult,
                BelongsToHerd::new(herd),
                FaunaGestationTimer::new(GameTimeDuration::from_hours(1)),
            ))
            .id();
        world.entity_mut(mother).insert(FaunaPregnancy::new(
            deer,
            herd,
            mother,
            father,
            5,
            vec![LivingSex::Female],
        ));
        world.spawn((
            Name::new("Valid juvenile doe"),
            Wildlife,
            deer,
            LifeState::Alive,
            LivingSex::Female,
            LivingMaturityStage::Juvenile,
            BelongsToHerd::new(herd),
            LivingMaturationTimer::new(GameTimeDuration::from_hours(1)),
        ));

        assert!(runtime_step_invariant_violations(&mut world).is_empty());
    }

    #[test]
    fn runtime_invariant_sweep_accepts_bootstrapped_wildlife() {
        let mut app = bootstrapped_gameplay_app();

        assert!(runtime_step_invariant_violations(app.world_mut()).is_empty());
    }

    #[test]
    fn post_probe_cleanup_despawns_non_damage_dead_wildlife() {
        let mut app = App::new();
        let herd = app
            .world_mut()
            .spawn(FaunaHerd::new(
                "wild_pig:test_herd",
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                GridRect::new(0, 0, 4, 4),
                GridRect::new(0, 3, 4, 1),
                FaunaHerdCapacity::new(2, 4),
            ))
            .id();
        let wildlife = app
            .world_mut()
            .spawn((
                Name::new("Exhausted Pig"),
                Wildlife,
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                LifeState::Dead,
                BelongsToHerd::new(herd),
                crate::gameplay::ai::DeathRecord {
                    reason: death_reason_ids::STARVATION,
                },
            ))
            .id();

        flush_post_probe_cleanup(&mut app);

        assert!(app.world().get_entity(wildlife).is_err());
        let herd_members = app
            .world()
            .get::<FaunaHerdMembers>(herd)
            .map(FaunaHerdMembers::len)
            .unwrap_or_default();
        assert_eq!(herd_members, 0);
        assert!(runtime_invariant_violations(app.world_mut()).is_empty());
    }

    #[test]
    fn step_runtime_sweep_excludes_post_cleanup_wildlife_suite() {
        let mut world = World::new();
        world.spawn((
            Name::new("Exhausted Pig"),
            Wildlife,
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Dead,
            crate::gameplay::ai::DeathRecord {
                reason: death_reason_ids::STARVATION,
            },
        ));

        assert!(runtime_step_invariant_violations(&mut world).is_empty());
    }

    #[test]
    fn full_runtime_sweep_includes_post_cleanup_wildlife_suite() {
        let mut world = World::new();
        world.spawn((
            Name::new("Exhausted Pig"),
            Wildlife,
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Dead,
            crate::gameplay::ai::DeathRecord {
                reason: death_reason_ids::STARVATION,
            },
        ));

        let violations = runtime_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("not alive after post-probe cleanup")),
            "expected post-cleanup wildlife violation, got {violations:?}"
        );
    }

    #[test]
    fn deterministic_cross_settlement_link_sweep_flags_foreign_claims_and_reservations() {
        for case in [
            "foreign_worker_claim",
            "foreign_owner_reservation",
            "foreign_target_reservation",
        ] {
            let (mut world, entities) = build_valid_ownership_invariant_world();
            assert!(
                runtime_step_invariant_violations(&mut world).is_empty(),
                "expected the baseline graph to be valid before corrupting {case}"
            );

            match case {
                "foreign_worker_claim" => {
                    world
                        .entity_mut(entities.alpha_job)
                        .insert(ClaimedByWorker(entities.beta_worker));
                }
                "foreign_owner_reservation" => {
                    world
                        .entity_mut(entities.reservation)
                        .insert(HeldByReservationOwner(entities.beta_worker));
                }
                "foreign_target_reservation" => {
                    world
                        .entity_mut(entities.reservation)
                        .insert(ReservesTarget(entities.beta_stash));
                }
                _ => unreachable!(),
            }

            let violations = runtime_step_invariant_violations(&mut world);
            assert!(
                violations
                    .iter()
                    .any(|violation| violation.contains("crosses settlement boundary")),
                "expected a cross-settlement violation for {case}, got {violations:?}"
            );
        }
    }

    #[test]
    fn deterministic_missing_ownership_marker_sweep_flags_all_supported_entity_types() {
        for case in [
            "citizen",
            "building",
            "construction_site",
            "settlement_job",
            "reservation",
        ] {
            let (mut world, entities) = build_valid_ownership_invariant_world();
            assert!(
                runtime_step_invariant_violations(&mut world).is_empty(),
                "expected the baseline graph to be valid before corrupting {case}"
            );

            let expected_fragment = match case {
                "citizen" => {
                    world
                        .entity_mut(entities.alpha_worker)
                        .remove::<BelongsToSettlement>();
                    "citizen"
                }
                "building" => {
                    world
                        .entity_mut(entities.alpha_building)
                        .remove::<BelongsToSettlement>();
                    "building"
                }
                "construction_site" => {
                    world
                        .entity_mut(entities.alpha_site)
                        .remove::<BelongsToSettlement>();
                    "construction site"
                }
                "settlement_job" => {
                    world
                        .entity_mut(entities.alpha_job)
                        .remove::<BelongsToSettlement>();
                    "settlement job"
                }
                "reservation" => {
                    world
                        .entity_mut(entities.reservation)
                        .remove::<BelongsToSettlement>();
                    "resource reservation"
                }
                _ => unreachable!(),
            };

            let violations = runtime_step_invariant_violations(&mut world);
            assert!(
                violations.iter().any(|violation| {
                    violation.contains(expected_fragment)
                        && violation.contains("missing BelongsToSettlement")
                }),
                "expected a missing ownership marker violation for {case}, got {violations:?}"
            );
        }
    }

    #[test]
    fn runtime_invariant_sweep_flags_family_link_and_child_capability_drift() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(3), "Families"))
            .id();
        let household = world
            .spawn(crate::gameplay::settlement::HouseholdBundle::new(
                settlement,
            ))
            .id();
        let parent_a = world.spawn(CitizenBundle::new("Aster", settlement)).id();
        let parent_b = world.spawn(CitizenBundle::new("Bram", settlement)).id();
        let child = world
            .spawn(CitizenBundle::new_with_life_stage(
                "Mina",
                settlement,
                CitizenLifeStage::Child,
            ))
            .id();
        world.entity_mut(child).insert((
            ChildMaturation::default(),
            CitizenCapabilities::for_life_stage(CitizenLifeStage::Adult),
        ));

        wire_household_couple(&mut world, household, parent_a, parent_b);
        world
            .entity_mut(parent_b)
            .get_mut::<CitizenFamily>()
            .unwrap()
            .set_partner(None);

        world.entity_mut(parent_b).insert(CitizenLifeStage::Child);

        wire_household_child(&mut world, household, child, [parent_a, parent_b]);

        let violations = runtime_step_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("retained adult-only capabilities")),
            "expected child capability drift violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("non-reciprocal partner link")),
            "expected non-reciprocal partner violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("references non-adult parent")),
            "expected invalid parent-slot violation, got {violations:?}"
        );
    }

    #[test]
    fn runtime_invariant_sweep_flags_household_membership_and_residence_drift() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(4), "Households"))
            .id();
        let residence = world.spawn(BuildingBundle::new(settlement, "hut")).id();
        let household = world.spawn(HouseholdBundle::new(settlement)).id();
        let resident_household = world.spawn((HouseholdBundle::new(settlement),)).id();
        let citizen = world.spawn(CitizenBundle::new("Aster", settlement)).id();
        world
            .entity_mut(citizen)
            .insert_with_relationship_hook_mode(
                BelongsToHousehold(household),
                RelationshipHookMode::Skip,
            );
        world
            .entity_mut(resident_household)
            .insert_with_relationship_hook_mode(
                HouseholdResidence(residence),
                RelationshipHookMode::Skip,
            );

        let violations = runtime_step_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("without HouseholdMembers")),
            "expected missing household-members reverse link, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("without ResidentHouseholds")),
            "expected missing residence reverse link, got {violations:?}"
        );
    }
}
