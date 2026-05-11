use super::*;

#[derive(Clone)]
pub struct DesiredForestryJob {
    pub core: DesiredJobCore,
    pub sapling: Entity,
    pub sapling_name: String,
    pub work_amount: u16,
    pub actionability: JobActionability,
}

impl DesiredForestryJob {
    pub fn identity(&self) -> ForestryJobIdentity {
        ForestryJobIdentity {
            settlement: self.core.settlement,
            sapling: self.sapling,
        }
    }
}

impl DesiredJob for DesiredForestryJob {
    type Identity = ForestryJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredForestryJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ForestryJobIdentity {
    pub settlement: Entity,
    pub sapling: Entity,
}

impl_identity_ord!(ForestryJobIdentity {
    settlement: entity,
    sapling: entity,
});

pub struct ForestryJobFamily;

impl JobFamilyDescriptor for ForestryJobFamily {
    type Key = ForestryJobIdentity;
    type Desired = DesiredForestryJob;

    const JOB_KIND: super::JobKind = super::JobKind::ForestryWork;

    fn job_name(
        desired: &Self::Desired,
        _resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        _construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!("Tend {}", desired.sapling_name)
    }
}

impl NonTransferJobFamilyDescriptor for ForestryJobFamily {
    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(sapling) = source.0 else {
            debug_assert!(false, "ForestryJob missing JobSource");
            return None;
        };
        let _ = payload.work_amount?;

        Some(ForestryJobIdentity {
            settlement,
            sapling,
        })
    }

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec {
        NonTransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::Entity(desired.sapling),
            destination: JobEndpoint::None,
            labor_priority: desired.core.labor_priority,
            urgency: JobUrgency::Normal,
            target_deficit: desired.core.priority_deficit,
        }
    }

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload {
        DesiredNonTransferPayload {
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
        entity_commands.insert(super::JobWorkAmount(desired.work_amount));
    }
}
