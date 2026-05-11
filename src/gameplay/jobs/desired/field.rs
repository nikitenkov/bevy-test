use super::*;

#[derive(Clone)]
pub struct DesiredFieldWorkJob {
    pub core: DesiredJobCore,
    pub field: Entity,
    pub field_name: String,
    pub target_cell: GridPosition,
    pub step: super::super::FieldWorkStep,
    pub resource_amount: Option<super::JobResourceAmount>,
    pub work_amount: u16,
    pub actionability: JobActionability,
}

impl DesiredFieldWorkJob {
    pub fn identity(&self) -> FieldWorkJobIdentity {
        FieldWorkJobIdentity {
            settlement: self.core.settlement,
            field: self.field,
            cell: FieldWorkCell::new(self.target_cell),
            step: self.step,
        }
    }
}

impl DesiredJob for DesiredFieldWorkJob {
    type Identity = FieldWorkJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }

    fn blocker_wakeups(&self) -> Option<JobBlockerWakeups> {
        self.actionability.blocker().map(|blocker| {
            let mut wakeups = JobBlockerWakeups::for_blocker(blocker).with_wakeup(
                JobBlockerWakeup::SourceEndpoint(JobEndpoint::Entity(self.field)),
            );
            if let Some(resource_amount) = self.resource_amount {
                wakeups = wakeups.with_wakeup(JobBlockerWakeup::SettlementStorageResource(
                    resource_amount.resource,
                ));
            }
            wakeups
        })
    }
}

impl_desired_job_ord_via_identity!(DesiredFieldWorkJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldWorkJobIdentity {
    pub settlement: Entity,
    pub field: Entity,
    pub cell: FieldWorkCell,
    pub step: super::super::FieldWorkStep,
}

impl_identity_ord!(FieldWorkJobIdentity {
    settlement: entity,
    field: entity,
    cell: ord,
    step: ord,
});

pub struct FieldWorkJobFamily;

impl JobFamilyDescriptor for FieldWorkJobFamily {
    type Key = FieldWorkJobIdentity;
    type Desired = DesiredFieldWorkJob;

    const JOB_KIND: super::JobKind = super::JobKind::FieldWork;

    fn job_name(
        desired: &Self::Desired,
        _resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        _construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!(
            "{} {} ({}, {})",
            desired.step.diagnostic_label(),
            desired.field_name,
            desired.target_cell.0.x,
            desired.target_cell.0.y,
        )
    }
}

impl NonTransferJobFamilyDescriptor for FieldWorkJobFamily {
    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(field) = source.0 else {
            debug_assert!(false, "FieldWorkJob missing JobSource");
            return None;
        };
        let _ = payload.work_amount?;

        Some(FieldWorkJobIdentity {
            settlement,
            field,
            cell: payload.field_work_cell?,
            step: payload.field_work_step?,
        })
    }

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec {
        NonTransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::Entity(desired.field),
            destination: JobEndpoint::None,
            labor_priority: desired.core.labor_priority,
            urgency: JobUrgency::Normal,
            target_deficit: desired.core.priority_deficit,
        }
    }

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload {
        DesiredNonTransferPayload {
            resource_amount: desired.resource_amount,
            work_amount: Some(super::JobWorkAmount(desired.work_amount)),
            field_work_step: Some(desired.step),
            field_work_cell: Some(FieldWorkCell::new(desired.target_cell)),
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
            super::JobWorkAmount(desired.work_amount),
            desired.step,
            FieldWorkCell::new(desired.target_cell),
        ));
        if let Some(resource_amount) = desired.resource_amount {
            entity_commands.insert(resource_amount);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(index: u64) -> Entity {
        Entity::from_bits(index)
    }

    fn desired(step: super::super::super::FieldWorkStep) -> DesiredFieldWorkJob {
        DesiredFieldWorkJob {
            core: DesiredJobCore::new(entity(1), 3, 5),
            field: entity(2),
            field_name: "North Field".to_string(),
            target_cell: GridPosition::new(0, 0),
            step,
            resource_amount: None,
            work_amount: 7,
            actionability: JobActionability::Actionable,
        }
    }

    #[test]
    fn field_work_identity_includes_work_step() {
        let plowing = desired(super::super::super::FieldWorkStep::Plowing);
        let sowing = desired(super::super::super::FieldWorkStep::Sowing);

        assert!(plowing.identity() != sowing.identity());
        assert_eq!(plowing.identity().field, sowing.identity().field);
    }

    #[test]
    fn field_work_identity_includes_target_cell() {
        let west = desired(super::super::super::FieldWorkStep::Sowing);
        let mut east = desired(super::super::super::FieldWorkStep::Sowing);
        east.target_cell = GridPosition::new(1, 0);

        assert!(west.identity() != east.identity());
        assert_eq!(west.identity().field, east.identity().field);
        assert_eq!(west.identity().step, east.identity().step);
    }

    #[test]
    fn field_work_extract_key_requires_work_step_and_cell() {
        let settlement = entity(1);
        let field = entity(2);
        let source = super::super::JobSource(JobEndpoint::Entity(field));
        let payload = ExistingNonTransferJobPayloadRef {
            work_amount: Some(super::super::JobWorkAmount(7)),
            field_work_step: Some(super::super::super::FieldWorkStep::Sowing),
            field_work_cell: Some(FieldWorkCell::new(GridPosition::new(3, 4))),
            ..Default::default()
        };

        let key = FieldWorkJobFamily::extract_key(settlement, &source, payload).unwrap();

        assert_eq!(key.settlement, settlement);
        assert_eq!(key.field, field);
        assert_eq!(key.cell, FieldWorkCell::new(GridPosition::new(3, 4)));
        assert_eq!(key.step, super::super::super::FieldWorkStep::Sowing);

        let missing_step = ExistingNonTransferJobPayloadRef {
            work_amount: Some(super::super::JobWorkAmount(7)),
            field_work_cell: Some(FieldWorkCell::new(GridPosition::new(3, 4))),
            ..Default::default()
        };
        assert!(FieldWorkJobFamily::extract_key(settlement, &source, missing_step).is_none());

        let missing_cell = ExistingNonTransferJobPayloadRef {
            work_amount: Some(super::super::JobWorkAmount(7)),
            field_work_step: Some(super::super::super::FieldWorkStep::Sowing),
            ..Default::default()
        };
        assert!(FieldWorkJobFamily::extract_key(settlement, &source, missing_cell).is_none());
    }
}
