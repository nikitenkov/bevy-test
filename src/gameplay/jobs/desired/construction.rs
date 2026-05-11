use super::*;

#[derive(Clone)]
pub struct DesiredConstructionSupplyJob {
    pub core: DesiredJobCore,
    pub destination: Entity,
    pub site_name: Option<Name>,
    pub target: ConstructionTarget,
    pub resource: ResourceId,
    pub amount: u32,
    pub actionability: JobActionability,
}

impl DesiredConstructionSupplyJob {
    pub fn identity(&self) -> ConstructionSupplyJobIdentity {
        ConstructionSupplyJobIdentity {
            settlement: self.core.settlement,
            destination: self.destination,
            resource: self.resource,
        }
    }
}

impl DesiredJob for DesiredConstructionSupplyJob {
    type Identity = ConstructionSupplyJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredConstructionSupplyJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConstructionSupplyJobIdentity {
    pub settlement: Entity,
    pub destination: Entity,
    pub resource: ResourceId,
}

impl_identity_ord!(ConstructionSupplyJobIdentity {
    settlement: entity,
    destination: entity,
    resource: resource,
});

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConstructionWorkJobIdentity {
    pub settlement: Entity,
    pub site: Entity,
    pub slot: u8,
}

impl_identity_ord!(ConstructionWorkJobIdentity {
    settlement: entity,
    site: entity,
    slot: ord,
});

#[derive(Clone)]
pub struct DesiredConstructionWorkJob {
    pub core: DesiredJobCore,
    pub site: Entity,
    pub site_name: Option<Name>,
    pub target: ConstructionTarget,
    pub slot: u8,
    pub remaining_work: u16,
    pub actionability: JobActionability,
}

impl DesiredConstructionWorkJob {
    pub fn identity(&self) -> ConstructionWorkJobIdentity {
        ConstructionWorkJobIdentity {
            settlement: self.core.settlement,
            site: self.site,
            slot: self.slot,
        }
    }
}

impl DesiredJob for DesiredConstructionWorkJob {
    type Identity = ConstructionWorkJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredConstructionWorkJob);

pub struct ConstructionSupplyJobFamily;

impl JobFamilyDescriptor for ConstructionSupplyJobFamily {
    type Key = ConstructionSupplyJobIdentity;
    type Desired = DesiredConstructionSupplyJob;

    const JOB_KIND: super::JobKind = super::JobKind::HaulToConstruction;

    fn job_name(
        desired: &Self::Desired,
        resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!(
            "Deliver {} to {}",
            resource_catalog.display_label(desired.resource),
            super::super::site_name(
                desired.site_name.as_ref(),
                desired.destination,
                Some(&desired.target),
                construction_catalog,
            )
        )
    }
}

impl TransferJobFamilyDescriptor for ConstructionSupplyJobFamily {
    type ExtraComponents = ();

    fn extract_key(
        settlement: Entity,
        _source: &super::JobSource,
        destination: &super::JobDestination,
        resource_amount: &super::JobResourceAmount,
        _recipe: Option<&super::JobRecipe>,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(destination) = destination.0 else {
            debug_assert!(false, "ConstructionSupplyJob missing JobDestination");
            return None;
        };

        Some(ConstructionSupplyJobIdentity {
            settlement,
            destination,
            resource: resource_amount.resource,
        })
    }

    fn transfer_spec(desired: &Self::Desired) -> TransferJobSpec {
        TransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::AnyPublicStorage,
            destination: JobEndpoint::Entity(desired.destination),
            resource: desired.resource,
            amount: desired.amount,
            labor_priority: desired.core.labor_priority,
            urgency: JobUrgency::Normal,
            target_deficit: desired.core.priority_deficit,
            assigned_worker: None,
        }
    }

    fn extra_components(_desired: Self::Desired) -> Self::ExtraComponents {}
}

pub struct ConstructionWorkJobFamily;

impl JobFamilyDescriptor for ConstructionWorkJobFamily {
    type Key = ConstructionWorkJobIdentity;
    type Desired = DesiredConstructionWorkJob;

    const JOB_KIND: super::JobKind = super::JobKind::ConstructionWork;

    fn job_name(
        desired: &Self::Desired,
        _resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!(
            "Build {}",
            super::super::site_name(
                desired.site_name.as_ref(),
                desired.site,
                Some(&desired.target),
                construction_catalog,
            )
        )
    }
}

impl NonTransferJobFamilyDescriptor for ConstructionWorkJobFamily {
    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(site) = source.0 else {
            debug_assert!(false, "ConstructionWorkJob missing JobSource");
            return None;
        };
        let _ = payload.slot_index?;

        Some(ConstructionWorkJobIdentity {
            settlement,
            site,
            slot: payload.slot_index?.0,
        })
    }

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec {
        NonTransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::Entity(desired.site),
            destination: JobEndpoint::None,
            labor_priority: desired.core.labor_priority,
            urgency: JobUrgency::Normal,
            target_deficit: desired.core.priority_deficit,
        }
    }

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload {
        DesiredNonTransferPayload {
            work_amount: Some(super::JobWorkAmount(desired.remaining_work)),
            slot_index: Some(super::JobSlotIndex(desired.slot)),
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
            super::JobWorkAmount(desired.remaining_work),
            super::JobSlotIndex(desired.slot),
        ));
    }
}
