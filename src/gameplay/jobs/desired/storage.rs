use super::*;

#[derive(Clone)]
pub struct DesiredPublicStorageHaulJob {
    pub core: DesiredJobCore,
    pub source: Entity,
    pub assigned_worker: Option<Entity>,
    pub source_name: Option<Name>,
    pub source_building_kind: Option<BuildingContentId>,
    pub source_node_kind: Option<ResourceNodeKind>,
    pub has_starter_stash: bool,
    pub source_access: Option<StorageAccess>,
    pub resource: ResourceId,
    pub amount: u32,
    pub actionability: JobActionability,
}

impl DesiredPublicStorageHaulJob {
    pub fn identity(&self) -> PublicStorageHaulJobIdentity {
        PublicStorageHaulJobIdentity {
            settlement: self.core.settlement,
            source: self.source,
            resource: self.resource,
        }
    }
}

impl DesiredJob for DesiredPublicStorageHaulJob {
    type Identity = PublicStorageHaulJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredPublicStorageHaulJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublicStorageHaulJobIdentity {
    pub settlement: Entity,
    pub source: Entity,
    pub resource: ResourceId,
}

impl_identity_ord!(PublicStorageHaulJobIdentity {
    settlement: entity,
    source: entity,
    resource: resource,
});

pub struct PublicStorageHaulJobFamily;

impl JobFamilyDescriptor for PublicStorageHaulJobFamily {
    type Key = PublicStorageHaulJobIdentity;
    type Desired = DesiredPublicStorageHaulJob;

    const JOB_KIND: super::JobKind = super::JobKind::HaulToPublicStorage;

    fn job_name(
        desired: &Self::Desired,
        resource_catalog: &ResourceCatalog,
        node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!(
            "Return {} from {}",
            resource_catalog.display_label(desired.resource),
            super::super::generic_source_name(
                desired.source_name.as_ref(),
                desired.source,
                desired.source_building_kind.as_ref(),
                desired.source_node_kind.as_ref(),
                desired.has_starter_stash,
                desired.source_access.as_ref(),
                node_catalog,
                construction_catalog,
            )
        )
    }
}

impl TransferJobFamilyDescriptor for PublicStorageHaulJobFamily {
    type ExtraComponents = ();

    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        _destination: &super::JobDestination,
        resource_amount: &super::JobResourceAmount,
        _recipe: Option<&super::JobRecipe>,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(source) = source.0 else {
            debug_assert!(false, "PublicStorageHaulJob missing JobSource");
            return None;
        };

        Some(PublicStorageHaulJobIdentity {
            settlement,
            source,
            resource: resource_amount.resource,
        })
    }

    fn transfer_spec(desired: &Self::Desired) -> TransferJobSpec {
        TransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::Entity(desired.source),
            destination: JobEndpoint::AnyPublicStorage,
            resource: desired.resource,
            amount: desired.amount,
            labor_priority: desired.core.labor_priority,
            urgency: JobUrgency::Normal,
            target_deficit: desired.core.priority_deficit,
            assigned_worker: desired.assigned_worker.map(JobAssignedWorker),
        }
    }

    fn extra_components(_desired: Self::Desired) -> Self::ExtraComponents {}
}
