use super::*;
use crate::gameplay::jobs::{JobHarvestDeliverySink, ResourceSink};

#[derive(Clone)]
pub struct DesiredHarvestJob {
    pub core: DesiredJobCore,
    pub source: Entity,
    pub source_position: GridPosition,
    pub source_name: String,
    pub resource: ResourceId,
    pub delivery_sink: ResourceSink,
    pub amount: u32,
    pub urgency: JobUrgency,
    pub actionability: JobActionability,
}

impl DesiredHarvestJob {
    pub fn identity(&self) -> HarvestJobIdentity {
        HarvestJobIdentity {
            settlement: self.core.settlement,
            source: self.source,
            resource: self.resource,
            delivery_sink: self.delivery_sink,
        }
    }
}

impl DesiredJob for DesiredHarvestJob {
    type Identity = HarvestJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredHarvestJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct HarvestJobIdentity {
    pub settlement: Entity,
    pub source: Entity,
    pub resource: ResourceId,
    pub delivery_sink: ResourceSink,
}

impl_identity_ord!(HarvestJobIdentity {
    settlement: entity,
    source: entity,
    resource: resource,
    delivery_sink: ord,
});

#[derive(Clone)]
pub struct HuntPreyCandidate {
    pub entity: Entity,
    pub name: String,
    pub position: GridPosition,
    pub source_blocker: Option<JobBlocker>,
}

#[derive(Clone)]
pub struct DesiredHuntJob {
    pub core: DesiredJobCore,
    pub prey: Entity,
    pub prey_name: String,
    pub resource: ResourceId,
    pub work_amount: u16,
    pub actionability: JobActionability,
}

impl DesiredHuntJob {
    pub fn identity(&self) -> HuntJobIdentity {
        HuntJobIdentity {
            settlement: self.core.settlement,
            prey: self.prey,
        }
    }
}

impl DesiredJob for DesiredHuntJob {
    type Identity = HuntJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredHuntJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct HuntJobIdentity {
    pub settlement: Entity,
    pub prey: Entity,
}

impl_identity_ord!(HuntJobIdentity {
    settlement: entity,
    prey: entity,
});

pub struct HarvestJobFamily;

impl JobFamilyDescriptor for HarvestJobFamily {
    type Key = HarvestJobIdentity;
    type Desired = DesiredHarvestJob;

    const JOB_KIND: super::JobKind = super::JobKind::Harvest;

    fn job_name(
        desired: &Self::Desired,
        resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        _construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!(
            "Harvest {} from {}",
            resource_catalog.display_label(desired.resource),
            desired.source_name
        )
    }
}

impl NonTransferJobFamilyDescriptor for HarvestJobFamily {
    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(source_entity) = source.0 else {
            debug_assert!(false, "HarvestJob missing JobSource");
            return None;
        };
        let _ = payload.resource_amount?;

        Some(HarvestJobIdentity {
            settlement,
            source: source_entity,
            resource: payload.resource_amount?.resource,
            delivery_sink: payload
                .harvest_delivery_sink
                .map(|sink| sink.0)
                .unwrap_or(ResourceSink::PublicStock),
        })
    }

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec {
        NonTransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::Entity(desired.source),
            destination: JobEndpoint::AnyPublicStorage,
            labor_priority: desired.core.labor_priority,
            urgency: desired.urgency,
            target_deficit: desired.core.priority_deficit,
        }
    }

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload {
        DesiredNonTransferPayload {
            resource_amount: Some(super::JobResourceAmount {
                resource: desired.resource,
                amount: desired.amount,
            }),
            harvest_delivery_sink: Some(JobHarvestDeliverySink(desired.delivery_sink)),
            ..Default::default()
        }
    }

    fn apply_payload(
        entity_commands: &mut EntityCommands,
        payload: ExistingNonTransferJobPayloadMut<'_>,
        desired: &Self::Desired,
    ) {
        apply_non_transfer_payload_components(
            entity_commands,
            payload,
            Self::desired_payload(desired),
        );
    }

    fn spawn_payload(entity_commands: &mut EntityCommands, desired: Self::Desired) {
        entity_commands.insert((
            super::JobResourceAmount {
                resource: desired.resource,
                amount: desired.amount,
            },
            JobHarvestDeliverySink(desired.delivery_sink),
        ));
    }
}

pub struct HuntJobFamily;

impl JobFamilyDescriptor for HuntJobFamily {
    type Key = HuntJobIdentity;
    type Desired = DesiredHuntJob;

    const JOB_KIND: super::JobKind = super::JobKind::Hunt;

    fn job_name(
        desired: &Self::Desired,
        _resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        _construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!("Hunt {}", desired.prey_name)
    }
}

impl NonTransferJobFamilyDescriptor for HuntJobFamily {
    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(prey) = source.0 else {
            debug_assert!(false, "HuntJob missing JobSource");
            return None;
        };
        debug_assert!(
            payload.work_amount.is_some() && payload.resource_amount.is_some(),
            "HuntJob missing JobWorkAmount or JobResourceAmount"
        );
        let _ = payload.work_amount?;
        let _ = payload.resource_amount?;

        Some(HuntJobIdentity { settlement, prey })
    }

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec {
        NonTransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::Entity(desired.prey),
            destination: JobEndpoint::AnyPublicStorage,
            labor_priority: desired.core.labor_priority,
            urgency: JobUrgency::Normal,
            target_deficit: desired.core.priority_deficit,
        }
    }

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload {
        DesiredNonTransferPayload {
            resource_amount: Some(super::JobResourceAmount {
                resource: desired.resource,
                amount: 1,
            }),
            work_amount: Some(super::JobWorkAmount(desired.work_amount)),
            ..Default::default()
        }
    }

    fn apply_payload(
        entity_commands: &mut EntityCommands,
        payload: ExistingNonTransferJobPayloadMut<'_>,
        desired: &Self::Desired,
    ) {
        apply_non_transfer_payload_components(
            entity_commands,
            payload,
            Self::desired_payload(desired),
        );
    }

    fn spawn_payload(entity_commands: &mut EntityCommands, desired: Self::Desired) {
        entity_commands.insert((
            super::JobResourceAmount {
                resource: desired.resource,
                amount: 1,
            },
            super::JobWorkAmount(desired.work_amount),
        ));
    }
}
