use std::hash::Hash;

use super::{JobActionability, JobBlockerWakeups, JobEndpoint, JobUrgency};
use crate::prelude::*;

pub trait DesiredJob: Ord + Eq + Clone {
    type Identity: Ord + Hash + Eq;

    fn actionability(&self) -> JobActionability {
        JobActionability::Actionable
    }

    fn blocker_wakeups(&self) -> Option<JobBlockerWakeups> {
        self.actionability()
            .blocker()
            .map(JobBlockerWakeups::for_blocker)
    }
}

macro_rules! impl_identity_ord {
    (
        $name:ident {
            $($field:ident: $kind:tt),* $(,)?
        }
    ) => {
        impl std::cmp::Ord for $name {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                $(
                    let ordering = impl_identity_ord!(@cmp self, other, $field, $kind);
                    if ordering != std::cmp::Ordering::Equal {
                        return ordering;
                    }
                )*
                std::cmp::Ordering::Equal
            }
        }

        impl std::cmp::PartialOrd for $name {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }
    };

    (@cmp $self:ident, $other:ident, $field:ident, entity) => {
        $self.$field.index().cmp(&$other.$field.index())
    };

    (@cmp $self:ident, $other:ident, $field:ident, resource) => {
        $self.$field.raw().cmp(&$other.$field.raw())
    };

    (@cmp $self:ident, $other:ident, $field:ident, recipe) => {
        $self.$field.cmp(&$other.$field)
    };

    (@cmp $self:ident, $other:ident, $field:ident, ord) => {
        $self.$field.cmp(&$other.$field)
    };
}

macro_rules! impl_desired_job_ord_via_identity {
    ($name:ident) => {
        impl std::cmp::Ord for $name {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.identity().cmp(&other.identity())
            }
        }

        impl std::cmp::PartialOrd for $name {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }

        impl Eq for $name {}

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.identity() == other.identity()
            }
        }
    };
}

#[allow(unused_macros)]
macro_rules! define_desired_job {
    (
        $(#[$desired_meta:meta])*
        $desired_vis:vis struct $desired_name:ident {
            $(
                $(#[$desired_field_meta:meta])*
                $desired_field_vis:vis $desired_field:ident: $desired_field_ty:ty
            ),* $(,)?
        }

        $(#[$identity_meta:meta])*
        identity $identity_vis:vis $identity_name:ident {
            $(
                $(#[$identity_field_meta:meta])*
                $identity_field_vis:vis $identity_field:ident: $identity_field_ty:ty = |$identity_self:ident| $identity_expr:expr => $identity_kind:tt
            ),* $(,)?
        }
    ) => {
        #[derive(Clone)]
        $(#[$desired_meta])*
        $desired_vis struct $desired_name {
            $(
                $(#[$desired_field_meta])*
                $desired_field_vis $desired_field: $desired_field_ty,
            )*
        }

        impl $desired_name {
            pub fn identity(&self) -> $identity_name {
                $identity_name {
                    $(
                        $identity_field: {
                            let $identity_self = self;
                            $identity_expr
                        },
                    )*
                }
            }
        }

        impl DesiredJob for $desired_name {
            type Identity = $identity_name;
        }

        impl_desired_job_ord_via_identity!($desired_name);

        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        $(#[$identity_meta])*
        $identity_vis struct $identity_name {
            $(
                $(#[$identity_field_meta])*
                $identity_field_vis $identity_field: $identity_field_ty,
            )*
        }

        impl_identity_ord!($identity_name {
            $(
                $identity_field: $identity_kind,
            )*
        });
    };
}

#[derive(Clone)]
pub struct NodeDemand {
    pub entity: Entity,
    pub source_position: GridPosition,
    pub name: String,
    pub remaining: u32,
    pub required_tool: Option<ResourceId>,
    pub source_blocker: Option<JobBlocker>,
}

#[derive(Clone, Debug)]
pub struct DesiredJobCore {
    pub settlement: Entity,
    pub labor_priority: i32,
    pub priority_deficit: u32,
}

impl DesiredJobCore {
    pub const fn new(settlement: Entity, labor_priority: i32, priority_deficit: u32) -> Self {
        Self {
            settlement,
            labor_priority,
            priority_deficit,
        }
    }
}

pub use super::reconcile::{
    DesiredNonTransferPayload, ExistingNonTransferJobPayloadMut, ExistingNonTransferJobPayloadRef,
    JobFamilyDescriptor, NonTransferJobFamilyDescriptor, NonTransferJobSpec,
    TransferJobFamilyDescriptor, TransferJobSpec, apply_non_transfer_payload_components,
};

mod construction;
mod field;
mod forestry;
mod gathering;
mod storage;
pub(crate) mod workstation;

pub use construction::{
    ConstructionSupplyJobFamily, ConstructionSupplyJobIdentity, ConstructionWorkJobFamily,
    ConstructionWorkJobIdentity, DesiredConstructionSupplyJob, DesiredConstructionWorkJob,
};
pub use field::{DesiredFieldWorkJob, FieldWorkJobFamily, FieldWorkJobIdentity};
pub use forestry::{DesiredForestryJob, ForestryJobFamily, ForestryJobIdentity};
pub use gathering::{
    DesiredHarvestJob, DesiredHuntJob, HarvestJobFamily, HarvestJobIdentity, HuntJobFamily,
    HuntJobIdentity, HuntPreyCandidate,
};
pub use storage::{
    DesiredPublicStorageHaulJob, PublicStorageHaulJobFamily, PublicStorageHaulJobIdentity,
};
pub use workstation::{
    DesiredRecipeExecutionJob, DesiredWorkstationInputJob, DesiredWorkstationOutputJob,
    PortableRecipeRouting, RecipeExecutionBatchPlan, RecipeExecutionJobFamily,
    RecipeExecutionJobKeyIdentity, TargetedPortableRecipeDemand, TargetedPortableRecipeRuns,
    WorkstationInputBatchPlan, WorkstationInputJobFamily, WorkstationInputJobIdentity,
    WorkstationOutputJobFamily, WorkstationOutputJobIdentity, WorkstationRecipeDemand,
};
