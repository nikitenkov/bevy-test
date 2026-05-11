use super::*;
use crate::gameplay::jobs::{JobRecipeExecutionPhase, RecipeExecutionPhase};

#[derive(Clone)]
pub struct DesiredWorkstationInputJob {
    pub core: DesiredJobCore,
    pub urgency: JobUrgency,
    pub workstation: Entity,
    pub input_target: Entity,
    pub purpose: JobWorkstationInputPurpose,
    pub workstation_name: Option<Name>,
    pub workstation_kind: BuildingContentId,
    pub recipe: RecipeId,
    pub resource: ResourceId,
    pub amount: u32,
    pub actionability: JobActionability,
}

impl DesiredWorkstationInputJob {
    pub fn identity(&self) -> WorkstationInputJobIdentity {
        WorkstationInputJobIdentity {
            settlement: self.core.settlement,
            workstation: self.input_target,
            input_target: self.input_target,
            recipe: self.recipe,
            resource: self.resource,
        }
    }
}

impl DesiredJob for DesiredWorkstationInputJob {
    type Identity = WorkstationInputJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredWorkstationInputJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorkstationInputJobIdentity {
    pub settlement: Entity,
    pub workstation: Entity,
    pub input_target: Entity,
    pub recipe: RecipeId,
    pub resource: ResourceId,
}

impl_identity_ord!(WorkstationInputJobIdentity {
    settlement: entity,
    workstation: entity,
    input_target: entity,
    recipe: recipe,
    resource: resource,
});

#[derive(Clone)]
pub struct DesiredRecipeExecutionJob {
    pub core: DesiredJobCore,
    pub urgency: JobUrgency,
    execution: RecipeExecutionJobIdentity,
    pub workstation: Option<Entity>,
    pub workbench: Option<Entity>,
    pub source: JobEndpoint,
    pub destination: JobEndpoint,
    pub assigned_worker: Option<Entity>,
    pub execution_context: RecipeExecutionContext,
    pub phase: RecipeExecutionPhase,
    pub slot: u8,
    pub recipe: RecipeId,
    pub work_amount: u16,
    pub workstation_name: Option<Name>,
    pub workstation_kind: Option<BuildingContentId>,
    pub actionability: JobActionability,
}

impl DesiredRecipeExecutionJob {
    pub fn identity(&self) -> RecipeExecutionJobKeyIdentity {
        RecipeExecutionJobKeyIdentity {
            settlement: self.core.settlement,
            execution: self.execution_identity(),
            phase: self.phase,
            recipe: self.recipe,
            slot: self.slot,
        }
    }
}

impl DesiredJob for DesiredRecipeExecutionJob {
    type Identity = RecipeExecutionJobKeyIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredRecipeExecutionJob);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecipeExecutionJobKeyIdentity {
    pub settlement: Entity,
    pub execution: RecipeExecutionJobIdentity,
    pub phase: RecipeExecutionPhase,
    pub recipe: RecipeId,
    pub slot: u8,
}

impl_identity_ord!(RecipeExecutionJobKeyIdentity {
    settlement: entity,
    execution: ord,
    phase: ord,
    recipe: recipe,
    slot: ord,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecipeExecutionJobIdentity {
    Workstation(Entity),
    Portable(Option<Entity>),
}

impl DesiredRecipeExecutionJob {
    pub fn workstation(
        core: DesiredJobCore,
        workstation: Entity,
        workbench: Entity,
        slot: u8,
        recipe: RecipeId,
        work_amount: u16,
    ) -> Self {
        Self {
            core,
            urgency: JobUrgency::Normal,
            execution: RecipeExecutionJobIdentity::Workstation(workbench),
            workstation: Some(workstation),
            workbench: Some(workbench),
            source: JobEndpoint::Entity(workstation),
            destination: JobEndpoint::None,
            assigned_worker: None,
            execution_context: RecipeExecutionContext::Workstation,
            phase: RecipeExecutionPhase::Attended,
            slot,
            recipe,
            work_amount,
            workstation_name: None,
            workstation_kind: None,
            actionability: JobActionability::Actionable,
        }
    }

    pub fn workstation_blocked(
        core: DesiredJobCore,
        workstation: Entity,
        recipe: RecipeId,
        work_amount: u16,
    ) -> Self {
        Self {
            core,
            urgency: JobUrgency::Normal,
            execution: RecipeExecutionJobIdentity::Workstation(workstation),
            workstation: Some(workstation),
            workbench: None,
            source: JobEndpoint::Entity(workstation),
            destination: JobEndpoint::None,
            assigned_worker: None,
            execution_context: RecipeExecutionContext::Workstation,
            phase: RecipeExecutionPhase::Attended,
            slot: 0,
            recipe,
            work_amount,
            workstation_name: None,
            workstation_kind: None,
            actionability: JobActionability::Actionable,
        }
    }

    pub fn portable(
        core: DesiredJobCore,
        slot: u8,
        recipe: RecipeId,
        work_amount: u16,
        assigned_worker: Option<Entity>,
    ) -> Self {
        Self {
            core,
            urgency: JobUrgency::Normal,
            execution: RecipeExecutionJobIdentity::Portable(assigned_worker),
            workstation: None,
            workbench: None,
            source: JobEndpoint::AnyPublicStorage,
            destination: JobEndpoint::AnyPublicStorage,
            assigned_worker,
            execution_context: RecipeExecutionContext::Portable,
            phase: RecipeExecutionPhase::Attended,
            slot,
            recipe,
            work_amount,
            workstation_name: None,
            workstation_kind: None,
            actionability: JobActionability::Actionable,
        }
    }

    pub fn with_actionability(mut self, actionability: JobActionability) -> Self {
        self.actionability = actionability;
        self
    }

    pub fn with_workstation_metadata(
        mut self,
        workstation_name: Option<Name>,
        workstation_kind: BuildingContentId,
    ) -> Self {
        self.workstation_name = workstation_name;
        self.workstation_kind = Some(workstation_kind);
        self
    }

    pub const fn with_phase(mut self, phase: RecipeExecutionPhase) -> Self {
        self.phase = phase;
        self
    }

    pub const fn execution_identity(&self) -> RecipeExecutionJobIdentity {
        self.execution
    }

    pub const fn with_urgency(mut self, urgency: JobUrgency) -> Self {
        self.urgency = urgency;
        self
    }
}

fn recipe_execution_job_execution_identity(
    execution_context: RecipeExecutionContext,
    source: JobEndpoint,
    workbench_target: Option<Entity>,
    assigned_worker: Option<Entity>,
) -> Option<RecipeExecutionJobIdentity> {
    match execution_context {
        RecipeExecutionContext::Workstation => workbench_target
            .map(RecipeExecutionJobIdentity::Workstation)
            .or(match source {
                JobEndpoint::Entity(workstation) => {
                    Some(RecipeExecutionJobIdentity::Workstation(workstation))
                }
                _ => None,
            }),
        RecipeExecutionContext::Portable => {
            Some(RecipeExecutionJobIdentity::Portable(assigned_worker))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::crafting::{CRAFT_PRIMITIVE_KNIFE, CRAFT_WOODEN_HARPOON};

    #[test]
    fn workstation_recipe_execution_jobs_have_total_entity_backed_identity() {
        let settlement = Entity::from_raw_u32(1).unwrap();
        let workstation = Entity::from_raw_u32(2).unwrap();
        let workbench = Entity::from_raw_u32(3).unwrap();
        let desired = DesiredRecipeExecutionJob::workstation(
            DesiredJobCore::new(settlement, 3, 4),
            workstation,
            workbench,
            0,
            CRAFT_PRIMITIVE_KNIFE,
            35,
        );

        assert_eq!(
            desired.execution_identity(),
            RecipeExecutionJobIdentity::Workstation(workbench)
        );
        assert_eq!(desired.workstation, Some(workstation));
        assert_eq!(desired.workbench, Some(workbench));
        assert_eq!(desired.source, JobEndpoint::Entity(workstation));
        assert_eq!(desired.destination, JobEndpoint::None);
        assert_eq!(
            desired.execution_context,
            RecipeExecutionContext::Workstation
        );
        assert_eq!(desired.assigned_worker, None);
        assert_eq!(
            desired.identity(),
            RecipeExecutionJobKeyIdentity {
                settlement,
                execution: RecipeExecutionJobIdentity::Workstation(workbench),
                phase: RecipeExecutionPhase::Attended,
                recipe: CRAFT_PRIMITIVE_KNIFE,
                slot: 0,
            }
        );
    }

    #[test]
    fn workstation_input_jobs_keep_input_target_in_identity() {
        let settlement = Entity::from_raw_u32(1).unwrap();
        let workstation = Entity::from_raw_u32(2).unwrap();
        let first_workbench = Entity::from_raw_u32(3).unwrap();
        let second_workbench = Entity::from_raw_u32(4).unwrap();
        let sticks = ResourceId::from_authored_key("sticks");
        let desired_a = DesiredWorkstationInputJob {
            core: DesiredJobCore::new(settlement, 3, 2),
            urgency: JobUrgency::Normal,
            workstation,
            input_target: first_workbench,
            purpose: JobWorkstationInputPurpose::WorkbenchInput,
            workstation_name: None,
            workstation_kind: BuildingContentId::from("crafters_hut"),
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: sticks,
            amount: 1,
            actionability: JobActionability::Actionable,
        };
        let desired_b = DesiredWorkstationInputJob {
            input_target: second_workbench,
            ..desired_a.clone()
        };

        assert!(desired_a.identity() != desired_b.identity());
    }

    #[test]
    fn portable_recipe_execution_jobs_have_total_identity_for_targeted_and_untargeted_runs() {
        let settlement = Entity::from_raw_u32(1).unwrap();
        let worker = Entity::from_raw_u32(3).unwrap();
        let untargeted = DesiredRecipeExecutionJob::portable(
            DesiredJobCore::new(settlement, 2, 1),
            0,
            CRAFT_WOODEN_HARPOON,
            60,
            None,
        );
        let targeted = DesiredRecipeExecutionJob::portable(
            DesiredJobCore::new(settlement, 2, 1),
            1,
            CRAFT_WOODEN_HARPOON,
            60,
            Some(worker),
        );

        assert_eq!(
            untargeted.identity(),
            RecipeExecutionJobKeyIdentity {
                settlement,
                execution: RecipeExecutionJobIdentity::Portable(None),
                phase: RecipeExecutionPhase::Attended,
                recipe: CRAFT_WOODEN_HARPOON,
                slot: 0,
            }
        );
        assert_eq!(
            targeted.identity(),
            RecipeExecutionJobKeyIdentity {
                settlement,
                execution: RecipeExecutionJobIdentity::Portable(Some(worker)),
                phase: RecipeExecutionPhase::Attended,
                recipe: CRAFT_WOODEN_HARPOON,
                slot: 1,
            }
        );
        assert_eq!(targeted.source, JobEndpoint::AnyPublicStorage);
        assert_eq!(targeted.destination, JobEndpoint::AnyPublicStorage);
        assert_eq!(targeted.execution_context, RecipeExecutionContext::Portable);
        assert_eq!(targeted.assigned_worker, Some(worker));
        assert_eq!(targeted.workbench, None);
    }

    #[test]
    fn workstation_recipe_execution_job_identity_distinguishes_unattended_phases() {
        let settlement = Entity::from_raw_u32(1).unwrap();
        let workstation = Entity::from_raw_u32(2).unwrap();
        let workbench = Entity::from_raw_u32(3).unwrap();
        let start = DesiredRecipeExecutionJob::workstation(
            DesiredJobCore::new(settlement, 3, 1),
            workstation,
            workbench,
            0,
            CRAFT_PRIMITIVE_KNIFE,
            35,
        )
        .with_phase(RecipeExecutionPhase::UnattendedStart);
        let unload = DesiredRecipeExecutionJob::workstation(
            DesiredJobCore::new(settlement, 3, 1),
            workstation,
            workbench,
            0,
            CRAFT_PRIMITIVE_KNIFE,
            35,
        )
        .with_phase(RecipeExecutionPhase::UnattendedUnload);

        assert_ne!(start.identity(), unload.identity());
        assert_eq!(
            start.identity().phase,
            RecipeExecutionPhase::UnattendedStart
        );
        assert_eq!(
            unload.identity().phase,
            RecipeExecutionPhase::UnattendedUnload
        );
    }

    #[test]
    fn workstation_input_transfer_spec_preserves_desired_urgency() {
        let desired = DesiredWorkstationInputJob {
            core: DesiredJobCore::new(Entity::from_raw_u32(1).unwrap(), 3, 2),
            urgency: JobUrgency::PipelineUnblocker,
            workstation: Entity::from_raw_u32(2).unwrap(),
            input_target: Entity::from_raw_u32(3).unwrap(),
            purpose: JobWorkstationInputPurpose::WorkbenchInput,
            workstation_name: None,
            workstation_kind: BuildingContentId::from("drying_rack"),
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: ResourceId::from_authored_key("sticks"),
            amount: 1,
            actionability: JobActionability::Actionable,
        };

        assert_eq!(
            WorkstationInputJobFamily::transfer_spec(&desired).urgency,
            JobUrgency::PipelineUnblocker
        );
    }

    #[test]
    fn recipe_execution_spec_preserves_desired_urgency() {
        let desired = DesiredRecipeExecutionJob::workstation(
            DesiredJobCore::new(Entity::from_raw_u32(1).unwrap(), 3, 2),
            Entity::from_raw_u32(2).unwrap(),
            Entity::from_raw_u32(3).unwrap(),
            0,
            CRAFT_PRIMITIVE_KNIFE,
            30,
        )
        .with_urgency(JobUrgency::ImmediateFoodAccess);

        assert_eq!(
            RecipeExecutionJobFamily::non_transfer_spec(&desired).urgency,
            JobUrgency::ImmediateFoodAccess
        );
    }

    #[test]
    fn workstation_output_transfer_spec_preserves_desired_urgency() {
        let desired = DesiredWorkstationOutputJob {
            core: DesiredJobCore::new(Entity::from_raw_u32(1).unwrap(), 3, 2),
            urgency: JobUrgency::ImmediateFoodAccess,
            workstation: Entity::from_raw_u32(2).unwrap(),
            workstation_name: None,
            workstation_kind: BuildingContentId::from("drying_rack"),
            resource: ResourceId::from_authored_key("dried_fish"),
            amount: 1,
            actionability: JobActionability::Actionable,
        };

        assert_eq!(
            WorkstationOutputJobFamily::transfer_spec(&desired).urgency,
            JobUrgency::ImmediateFoodAccess
        );
    }
}

#[derive(Clone)]
pub struct DesiredWorkstationOutputJob {
    pub core: DesiredJobCore,
    pub urgency: JobUrgency,
    pub workstation: Entity,
    pub workstation_name: Option<Name>,
    pub workstation_kind: BuildingContentId,
    pub resource: ResourceId,
    pub amount: u32,
    pub actionability: JobActionability,
}

impl DesiredWorkstationOutputJob {
    pub fn identity(&self) -> WorkstationOutputJobIdentity {
        WorkstationOutputJobIdentity {
            settlement: self.core.settlement,
            workstation: self.workstation,
            resource: self.resource,
        }
    }
}

impl DesiredJob for DesiredWorkstationOutputJob {
    type Identity = WorkstationOutputJobIdentity;

    fn actionability(&self) -> JobActionability {
        self.actionability
    }
}

impl_desired_job_ord_via_identity!(DesiredWorkstationOutputJob);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorkstationOutputJobIdentity {
    pub settlement: Entity,
    pub workstation: Entity,
    pub resource: ResourceId,
}

impl_identity_ord!(WorkstationOutputJobIdentity {
    settlement: entity,
    workstation: entity,
    resource: resource,
});

#[derive(Clone, Copy)]
pub struct WorkstationRecipeDemand<'a> {
    pub recipe_key: RecipeId,
    pub recipe: &'a RecipeDefinition,
    pub target_deficit: u32,
    pub remaining_runs: u32,
    pub coverage_owned: u32,
    pub coverage_target: u32,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PortableRecipeRouting {
    pub fully_portable_recipes: HashSet<RecipeId>,
    pub opportunistic_carried_runs: HashMap<RecipeId, u32>,
    pub targeted_carried_runs: Vec<TargetedPortableRecipeRuns>,
}

impl PortableRecipeRouting {
    pub fn is_fully_portable(&self, recipe: RecipeId) -> bool {
        self.fully_portable_recipes.contains(&recipe)
    }

    pub fn opportunistic_carried_runs(&self, recipe: RecipeId) -> u32 {
        self.opportunistic_carried_runs
            .get(&recipe)
            .copied()
            .unwrap_or_default()
    }

    pub fn targeted_carried_runs_for(
        &self,
        recipe: RecipeId,
    ) -> impl Iterator<Item = TargetedPortableRecipeRuns> + '_ {
        self.targeted_carried_runs
            .iter()
            .copied()
            .filter(move |run| run.recipe == recipe)
    }

    pub fn opportunistic_carried_workers(&self) -> usize {
        self.targeted_carried_runs
            .iter()
            .map(|run| run.worker)
            .collect::<HashSet<_>>()
            .len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetedPortableRecipeRuns {
    pub worker: Entity,
    pub recipe: RecipeId,
    pub runs: u32,
}

#[derive(Default)]
pub struct WorkstationInputBatchPlan {
    pub public_inputs: HashMap<(RecipeId, ResourceId), u32>,
    blocked_inputs: HashMap<(RecipeId, ResourceId), WorkstationInputBlockedNeed>,
}

impl WorkstationInputBatchPlan {
    pub fn add_input(&mut self, recipe: RecipeId, resource: ResourceId, amount: u32) {
        if amount > 0 {
            *self.public_inputs.entry((recipe, resource)).or_default() += amount;
        }
    }

    pub fn add_blocked_input(
        &mut self,
        recipe: RecipeId,
        resource: ResourceId,
        amount: u32,
        blocker: WorkstationInputPlanBlocker,
    ) {
        if amount > 0 {
            self.blocked_inputs.insert(
                (recipe, resource),
                WorkstationInputBlockedNeed { amount, blocker },
            );
        }
    }

    pub fn amount_for<R>(&self, recipe: RecipeId, resource: R) -> u32
    where
        R: Into<ResourceId>,
    {
        self.public_inputs
            .get(&(recipe, resource.into()))
            .copied()
            .unwrap_or_default()
    }

    pub fn blocked_need_for<R>(
        &self,
        recipe: RecipeId,
        resource: R,
    ) -> Option<WorkstationInputBlockedNeed>
    where
        R: Into<ResourceId>,
    {
        self.blocked_inputs.get(&(recipe, resource.into())).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkstationInputPlanBlocker {
    SourceDepleted,
    StationStockFull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkstationInputBlockedNeed {
    pub amount: u32,
    pub blocker: WorkstationInputPlanBlocker,
}

#[derive(Default)]
pub struct RecipeExecutionBatchPlan {
    runs: HashMap<RecipeId, u32>,
    blocked_runs: HashMap<RecipeId, RecipeExecutionPlanBlocker>,
}

#[derive(Clone, Copy)]
pub struct TargetedPortableRecipeDemand<'a> {
    pub worker: Entity,
    pub demand: WorkstationRecipeDemand<'a>,
}

impl RecipeExecutionBatchPlan {
    pub fn add_run(&mut self, recipe: RecipeId) {
        *self.runs.entry(recipe).or_default() += 1;
    }

    pub fn add_blocked_run(&mut self, recipe: RecipeId, blocker: RecipeExecutionPlanBlocker) {
        self.blocked_runs.entry(recipe).or_insert(blocker);
    }

    pub fn runs_for(&self, recipe: RecipeId) -> u32 {
        self.runs.get(&recipe).copied().unwrap_or_default()
    }

    pub fn blocker_for(&self, recipe: RecipeId) -> Option<RecipeExecutionPlanBlocker> {
        self.blocked_runs.get(&recipe).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeExecutionPlanBlocker {
    MissingInputs,
    OutputBlocked,
    NoExecutionSlots,
}

pub struct WorkstationInputJobFamily;

impl JobFamilyDescriptor for WorkstationInputJobFamily {
    type Key = WorkstationInputJobIdentity;
    type Desired = DesiredWorkstationInputJob;

    const JOB_KIND: super::JobKind = super::JobKind::HaulToWorkstationInput;

    fn job_name(
        desired: &Self::Desired,
        resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!(
            "{} {} at {}",
            match desired.purpose {
                JobWorkstationInputPurpose::StationStock => "Restock",
                JobWorkstationInputPurpose::WorkbenchInput => "Supply",
            },
            match desired.purpose {
                JobWorkstationInputPurpose::StationStock => {
                    resource_catalog.display_label(desired.resource)
                }
                JobWorkstationInputPurpose::WorkbenchInput => format!(
                    "{} for {}",
                    resource_catalog.display_label(desired.resource),
                    recipe_catalog.label(desired.recipe),
                ),
            },
            super::super::workstation_name(
                desired.workstation_name.as_ref(),
                desired.workstation,
                Some(&desired.workstation_kind),
                construction_catalog,
            )
        )
    }
}

impl TransferJobFamilyDescriptor for WorkstationInputJobFamily {
    type ExtraComponents = (super::JobRecipe, super::JobWorkstationInputPurpose);

    fn extract_key(
        settlement: Entity,
        _source: &super::JobSource,
        destination: &super::JobDestination,
        resource_amount: &super::JobResourceAmount,
        recipe: Option<&super::JobRecipe>,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(input_target) = destination.0 else {
            debug_assert!(false, "WorkstationInputJob missing JobDestination");
            return None;
        };
        let _ = recipe?;
        let _ = resource_amount;

        Some(WorkstationInputJobIdentity {
            settlement,
            workstation: input_target,
            input_target,
            recipe: recipe?.0,
            resource: resource_amount.resource,
        })
    }

    fn transfer_spec(desired: &Self::Desired) -> TransferJobSpec {
        TransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::AnyPublicStorage,
            destination: JobEndpoint::Entity(desired.input_target),
            resource: desired.resource,
            amount: desired.amount,
            labor_priority: desired.core.labor_priority,
            urgency: desired.urgency,
            target_deficit: desired.core.priority_deficit,
            assigned_worker: None,
        }
    }

    fn extra_components(desired: Self::Desired) -> Self::ExtraComponents {
        (super::JobRecipe(desired.recipe), desired.purpose)
    }
}

pub struct RecipeExecutionJobFamily;

impl JobFamilyDescriptor for RecipeExecutionJobFamily {
    type Key = RecipeExecutionJobKeyIdentity;
    type Desired = DesiredRecipeExecutionJob;

    const JOB_KIND: super::JobKind = super::JobKind::RecipeExecution;

    fn job_name(
        desired: &Self::Desired,
        _resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
    ) -> String {
        match desired.execution_context {
            RecipeExecutionContext::Workstation => {
                let JobEndpoint::Entity(workbench) = desired.source else {
                    debug_assert!(
                        false,
                        "workstation recipe execution job missing entity source"
                    );
                    return format!("Execute {}", recipe_catalog.label(desired.recipe));
                };
                let workstation = desired.workstation.unwrap_or(workbench);

                format!(
                    "Execute {} at {}",
                    recipe_catalog.label(desired.recipe),
                    super::super::workstation_name(
                        desired.workstation_name.as_ref(),
                        workstation,
                        desired.workstation_kind.as_ref(),
                        construction_catalog,
                    )
                )
            }
            RecipeExecutionContext::Portable => {
                format!("Handcraft {}", recipe_catalog.label(desired.recipe))
            }
        }
    }
}

impl NonTransferJobFamilyDescriptor for RecipeExecutionJobFamily {
    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key> {
        let execution_context = payload
            .execution_context
            .map_or(RecipeExecutionContext::Workstation, |execution_context| {
                execution_context.0
            });
        let execution_identity_opt = recipe_execution_job_execution_identity(
            execution_context,
            source.0,
            payload.workbench_target.map(|target| target.0),
            payload
                .assigned_worker
                .map(super::JobAssignedWorker::worker),
        );
        debug_assert!(
            execution_identity_opt.is_some(),
            "RecipeExecutionJob missing execution_identity"
        );
        let execution_identity = execution_identity_opt?;

        Some(RecipeExecutionJobKeyIdentity {
            settlement,
            execution: execution_identity,
            phase: payload
                .execution_phase
                .map_or(RecipeExecutionPhase::Attended, |phase| phase.0),
            recipe: payload.recipe?.0,
            slot: payload.slot_index?.0,
        })
    }

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec {
        NonTransferJobSpec {
            settlement: desired.core.settlement,
            source: desired.source,
            destination: desired.destination,
            labor_priority: desired.core.labor_priority,
            urgency: desired.urgency,
            target_deficit: desired.core.priority_deficit,
        }
    }

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload {
        DesiredNonTransferPayload {
            work_amount: Some(super::JobWorkAmount(desired.work_amount)),
            slot_index: Some(super::JobSlotIndex(desired.slot)),
            recipe: Some(super::JobRecipe(desired.recipe)),
            execution_context: Some(super::JobRecipeExecutionContext(desired.execution_context)),
            execution_phase: Some(JobRecipeExecutionPhase(desired.phase)),
            workbench_target: desired.workbench.map(super::super::JobWorkbenchTarget),
            assigned_worker: desired.assigned_worker.map(super::JobAssignedWorker),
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
            super::JobSlotIndex(desired.slot),
            super::JobRecipe(desired.recipe),
            super::JobRecipeExecutionContext(desired.execution_context),
            JobRecipeExecutionPhase(desired.phase),
        ));
        if let Some(worker) = desired.assigned_worker {
            entity_commands.insert(super::JobAssignedWorker(worker));
        }
    }
}

pub struct WorkstationOutputJobFamily;

impl JobFamilyDescriptor for WorkstationOutputJobFamily {
    type Key = WorkstationOutputJobIdentity;
    type Desired = DesiredWorkstationOutputJob;

    const JOB_KIND: super::JobKind = super::JobKind::HaulWorkstationOutputToStorage;

    fn job_name(
        desired: &Self::Desired,
        resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
    ) -> String {
        format!(
            "Collect {} from {}",
            resource_catalog.display_label(desired.resource),
            super::super::workstation_name(
                desired.workstation_name.as_ref(),
                desired.workstation,
                Some(&desired.workstation_kind),
                construction_catalog,
            )
        )
    }
}

impl TransferJobFamilyDescriptor for WorkstationOutputJobFamily {
    type ExtraComponents = ();

    fn extract_key(
        settlement: Entity,
        source: &super::JobSource,
        _destination: &super::JobDestination,
        resource_amount: &super::JobResourceAmount,
        _recipe: Option<&super::JobRecipe>,
    ) -> Option<Self::Key> {
        let JobEndpoint::Entity(workstation) = source.0 else {
            debug_assert!(false, "WorkstationOutputJob missing JobSource");
            return None;
        };
        let _ = resource_amount;

        Some(WorkstationOutputJobIdentity {
            settlement,
            workstation,
            resource: resource_amount.resource,
        })
    }

    fn transfer_spec(desired: &Self::Desired) -> TransferJobSpec {
        TransferJobSpec {
            settlement: desired.core.settlement,
            source: JobEndpoint::Entity(desired.workstation),
            destination: JobEndpoint::AnyPublicStorage,
            resource: desired.resource,
            amount: desired.amount,
            labor_priority: desired.core.labor_priority,
            urgency: desired.urgency,
            target_deficit: desired.core.priority_deficit,
            assigned_worker: None,
        }
    }

    fn extra_components(_desired: Self::Desired) -> Self::ExtraComponents {}
}
