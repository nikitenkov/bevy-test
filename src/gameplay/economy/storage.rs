use crate::prelude::*;

mod access;
mod cleanup;
mod membership;
mod runtime;

pub use access::{
    InvalidStorageAccessTransition, StorageAccess, StorageAccessPolicy,
    StorageAccessPolicyRegistry, StorageAccessRole, StorageAccessRoleDescriptor,
    StorageAccessRoleId, StorageAccessTransitionRule, authored_storage_access,
    default_storage_access_policy_registry, storage_access_role_ids, storage_access_roles,
};
pub use cleanup::{DepletableStorage, EconomyStorageCleanupSet};
pub use membership::{
    ReservationMemberOfSettlement, SettlementReservationMembers, SettlementStorageMembers,
    StorageMemberOfSettlement,
};
pub use runtime::SettlementStorageSummaryDirtying;
pub use runtime::mark_dirty_settlement_storage_summaries;
pub use runtime::run_storage_summary_runtime;

pub struct EconomyStoragePlugin;

impl Plugin for EconomyStoragePlugin {
    fn build(&self, app: &mut App) {
        runtime::build_storage_runtime(app);
        cleanup::build_storage_cleanup_runtime(app);
    }
}
