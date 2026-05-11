use super::super::*;

#[test]
fn settlement_marker_adds_scoped_state_components() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(7), "Founders"))
        .id();
    let entity_ref = world.entity(settlement);

    assert_eq!(
        entity_ref.get::<SettlementId>(),
        Some(&SettlementId::new(7))
    );
    assert!(entity_ref.contains::<SettlementStorageMembers>());
    assert!(entity_ref.contains::<SettlementReservationMembers>());
    assert!(entity_ref.contains::<SettlementStorageSummary>());
    assert!(entity_ref.contains::<SettlementResourceTargets>());
    assert!(entity_ref.contains::<SettlementSpoilageLossTracker>());
    assert!(entity_ref.contains::<SettlementLaborPriorities>());
    assert!(entity_ref.contains::<SettlementUnlockState>());
    assert!(entity_ref.contains::<SettlementBuildQueue>());
}

#[test]
fn settlement_owned_bundles_keep_membership_explicit_and_synchronized() {
    let mut world = World::new();
    let (alpha, beta, citizen, household, job, building, site, stash) = {
        let mut alpha_graph = OwnershipGraphBuilder::new(&mut world, SettlementId::new(1), "Alpha");
        let alpha = alpha_graph.settlement();
        let citizen = alpha_graph.citizen("Citizen");
        let household = alpha_graph.household();
        let job = alpha_graph.job("Gather sticks");
        let building = alpha_graph.building();
        let site = alpha_graph.site();
        let stash = alpha_graph.stash();
        let beta =
            OwnershipGraphBuilder::new(&mut world, SettlementId::new(2), "Beta").settlement();

        (alpha, beta, citizen, household, job, building, site, stash)
    };

    let alpha_members = world.entity(alpha).get::<SettlementMembers>().unwrap();

    assert_eq!(alpha_members.len(), 6);
    assert!(alpha_members.contains(citizen));
    assert!(alpha_members.contains(household));
    assert!(alpha_members.contains(job));
    assert!(alpha_members.contains(building));
    assert!(alpha_members.contains(site));
    assert!(alpha_members.contains(stash));

    world.entity_mut(citizen).insert(BelongsToSettlement(beta));

    let alpha_members = world.entity(alpha).get::<SettlementMembers>().unwrap();
    let beta_members = world.entity(beta).get::<SettlementMembers>().unwrap();

    assert!(!alpha_members.contains(citizen));
    assert!(beta_members.contains(citizen));
    assert_eq!(
        world.entity(citizen).get::<BelongsToSettlement>(),
        Some(&BelongsToSettlement(beta))
    );
}

#[test]
fn building_and_site_markers_opt_into_damageability_hooks() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(5), "Outpost"))
        .id();
    let building = world.spawn(BuildingBundle::new(settlement, "hut")).id();
    let site = world.spawn(ConstructionSiteBundle::new(settlement)).id();

    assert!(world.entity(building).contains::<Damageable>());
    assert!(world.entity(site).contains::<Damageable>());
}
