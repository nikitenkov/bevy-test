use super::*;
use strum::{EnumCount, IntoEnumIterator};

#[test]
fn storage_access_public_contributes_fully_to_fetchable() {
    assert_eq!(StorageAccess::Public.summary_contribution(10), (10, 0));
    assert_eq!(StorageAccess::Public.summary_contribution(0), (0, 0));
    assert_eq!(
        StorageAccess::Public.summary_contribution(u32::MAX),
        (u32::MAX, 0)
    );
}

#[test]
fn storage_access_restricted_contributes_fully_to_reserved() {
    assert_eq!(StorageAccess::Restricted.summary_contribution(10), (0, 10));
    assert_eq!(StorageAccess::Restricted.summary_contribution(0), (0, 0));
}

#[test]
fn storage_access_in_transit_contributes_fully_to_reserved() {
    assert_eq!(StorageAccess::InTransit.summary_contribution(10), (0, 10));
    assert_eq!(StorageAccess::InTransit.summary_contribution(0), (0, 0));
}

#[test]
fn storage_access_committed_destination_contributes_fully_to_reserved() {
    assert_eq!(
        StorageAccess::CommittedDestination.summary_contribution(10),
        (0, 10)
    );
    assert_eq!(
        StorageAccess::CommittedDestination.summary_contribution(0),
        (0, 0)
    );
}

#[test]
fn storage_access_policy_accepts_documented_lifecycle_transitions() {
    let registry = StorageAccessPolicyRegistry::vanilla();

    assert_eq!(
        registry.transition(
            None,
            Some(StorageAccess::InTransit),
            storage_access_role_ids::WORKER_CARRY,
        ),
        Ok(Some(StorageAccess::InTransit))
    );
    assert_eq!(
        registry.transition(
            Some(StorageAccess::Public),
            None,
            storage_access_role_ids::PUBLIC_STORAGE,
        ),
        Ok(None)
    );
    assert_eq!(
        registry.transition(
            Some(StorageAccess::CommittedDestination),
            Some(StorageAccess::CommittedDestination),
            storage_access_role_ids::CONSTRUCTION_BUFFER,
        ),
        Ok(Some(StorageAccess::CommittedDestination))
    );
}

#[test]
fn storage_access_policy_rejects_cross_role_transitions() {
    let registry = StorageAccessPolicyRegistry::vanilla();

    assert!(
        registry
            .transition(
                Some(StorageAccess::Public),
                Some(StorageAccess::InTransit),
                storage_access_role_ids::WORKER_CARRY,
            )
            .is_err()
    );
    assert!(
        registry
            .transition(
                Some(StorageAccess::Restricted),
                Some(StorageAccess::Public),
                storage_access_role_ids::PUBLIC_STORAGE,
            )
            .is_err()
    );
    assert!(
        registry
            .transition(
                Some(StorageAccess::CommittedDestination),
                Some(StorageAccess::Restricted),
                storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER,
            )
            .is_err()
    );
}

#[test]
fn storage_access_policy_requires_the_expected_runtime_role() {
    let registry = StorageAccessPolicyRegistry::vanilla();

    assert_eq!(
        registry.require_current(
            Some(StorageAccess::Public),
            storage_access_role_ids::PUBLIC_STORAGE,
        ),
        Ok(StorageAccess::Public)
    );
    assert!(
        registry
            .require_current(
                Some(StorageAccess::Restricted),
                storage_access_role_ids::CONSTRUCTION_BUFFER,
            )
            .is_err()
    );
    assert!(
        registry
            .require_current(None, storage_access_role_ids::WORKER_CARRY)
            .is_err()
    );
}

#[test]
fn storage_access_policy_accepts_custom_role_descriptors() {
    let staging = StorageAccessRole::new("staging buffer", StorageAccess::Restricted);

    assert_eq!(
        StorageAccessPolicy::transition(None, Some(StorageAccess::Restricted), staging),
        Ok(Some(StorageAccess::Restricted))
    );
    assert_eq!(
        StorageAccessPolicy::require_current(Some(StorageAccess::Restricted), staging),
        Ok(StorageAccess::Restricted)
    );
}

#[test]
fn storage_access_strum_metadata_matches_runtime_variants() {
    assert_eq!(StorageAccess::COUNT, 4);
    assert_eq!(
        StorageAccess::iter().collect::<Vec<_>>(),
        vec![
            StorageAccess::Public,
            StorageAccess::Restricted,
            StorageAccess::InTransit,
            StorageAccess::CommittedDestination,
        ]
    );
    assert_eq!(StorageAccess::Public.as_ref(), "public");
    assert_eq!(StorageAccess::Restricted.as_ref(), "restricted");
    assert_eq!(StorageAccess::InTransit.as_ref(), "in_transit");
    assert_eq!(
        StorageAccess::CommittedDestination.as_ref(),
        "committed_destination"
    );
}

#[test]
fn vanilla_storage_access_policy_registry_matches_seeded_role_definitions() {
    let registry = StorageAccessPolicyRegistry::vanilla();
    let public_storage = registry
        .lookup(storage_access_role_ids::PUBLIC_STORAGE)
        .expect("public storage role should exist");
    let workstation_workbench = registry
        .lookup(storage_access_role_ids::WORKSTATION_WORKBENCH)
        .expect("workstation workbench role should exist");
    let worker_carry = registry
        .lookup(storage_access_role_ids::WORKER_CARRY)
        .expect("worker carry role should exist");

    assert_eq!(registry.all().count(), 6);
    assert_eq!(public_storage.label, "public storage");
    assert_eq!(public_storage.steady_state_access, StorageAccess::Public);
    assert!(public_storage.allows_transition(None, Some(StorageAccess::Public)));
    assert!(public_storage.allows_transition(Some(StorageAccess::Public), None));
    assert!(
        !public_storage
            .allows_transition(Some(StorageAccess::Restricted), Some(StorageAccess::Public),)
    );

    assert_eq!(workstation_workbench.label, "workstation workbench");
    assert_eq!(
        workstation_workbench.steady_state_access,
        StorageAccess::CommittedDestination
    );
    assert!(
        workstation_workbench.allows_transition(None, Some(StorageAccess::CommittedDestination),)
    );
    assert!(
        workstation_workbench.allows_transition(Some(StorageAccess::CommittedDestination), None,)
    );

    assert_eq!(worker_carry.label, "worker carry inventory");
    assert_eq!(worker_carry.steady_state_access, StorageAccess::InTransit);
    assert!(worker_carry.allows_transition(None, Some(StorageAccess::InTransit)));
    assert!(worker_carry.allows_transition(
        Some(StorageAccess::InTransit),
        Some(StorageAccess::InTransit),
    ));
}
