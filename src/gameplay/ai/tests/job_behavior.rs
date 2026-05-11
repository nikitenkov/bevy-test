// Tests for JobBehaviorSpec and job behavior centralization.

use strum::{EnumCount, IntoEnumIterator};

use super::support::*;
use crate::gameplay::ai::queries::{
    JobBehaviorContinuationSpec, JobBehaviorQueries, JobBehaviorRegistry, JobPlanContext,
    JobWorkSessionCompatibility, PlanningParams, citizen_can_perform_job,
    citizen_can_perform_job_behavior_key, job_behavior, job_behavior_for_key,
    job_behavior_for_kind,
};
use crate::prelude::{JobBehaviorKey, job_behavior_keys};

fn test_registry() -> JobBehaviorRegistry {
    let mut app = App::new();
    app.init_resource::<JobBehaviorRegistry>();
    crate::gameplay::ai::planning::register_job_behaviors(&mut app);
    app.world_mut()
        .remove_resource::<JobBehaviorRegistry>()
        .unwrap()
}

fn expected_planner_name(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Harvest => "HarvestJobPlanner",
        JobKind::Hunt => "HuntJobPlanner",
        JobKind::ForestryWork => "ForestryJobPlanner",
        JobKind::FieldWork => "FieldWorkPlanner",
        JobKind::HaulToPublicStorage => "PublicStorageHaulPlanner",
        JobKind::HaulToConstruction => "ConstructionSupplyPlanner",
        JobKind::ConstructionWork => "ConstructionWorkPlanner",
        JobKind::HaulToWorkstationInput => "WorkstationInputHaulPlanner",
        JobKind::RecipeExecution => "RecipeExecutionPlanner",
        JobKind::HaulWorkstationOutputToStorage => "WorkstationOutputHaulPlanner",
    }
}

fn expected_behavior_key(kind: JobKind) -> JobBehaviorKey {
    match kind {
        JobKind::Harvest => job_behavior_keys::HARVEST,
        JobKind::Hunt => job_behavior_keys::HUNT,
        JobKind::ForestryWork => job_behavior_keys::FORESTRY_WORK,
        JobKind::FieldWork => job_behavior_keys::FIELD_WORK,
        JobKind::HaulToPublicStorage => job_behavior_keys::HAUL_TO_PUBLIC_STORAGE,
        JobKind::HaulToConstruction => job_behavior_keys::HAUL_TO_CONSTRUCTION,
        JobKind::ConstructionWork => job_behavior_keys::CONSTRUCTION_WORK,
        JobKind::HaulToWorkstationInput => job_behavior_keys::HAUL_TO_WORKSTATION_INPUT,
        JobKind::RecipeExecution => job_behavior_keys::RECIPE_EXECUTION,
        JobKind::HaulWorkstationOutputToStorage => {
            job_behavior_keys::HAUL_WORKSTATION_OUTPUT_TO_STORAGE
        }
    }
}

#[test]
fn job_behavior_planners_are_accessible() {
    let registry = test_registry();
    for kind in JobKind::iter() {
        let spec = job_behavior(&registry, expected_behavior_key(kind));
        // Verify the planner implements Debug and contains "Planner" in its name
        let debug_str = format!("{:?}", spec.planner);
        assert!(
            debug_str.contains("Planner"),
            "Planner for {:?} should have 'Planner' in its Debug name, got: {}",
            kind,
            debug_str
        );
    }
}

#[test]
fn job_behavior_exhaustive_for_all_job_kinds() {
    // This test ensures that every vanilla JobKind maps to a registered behavior key.
    // If a new variant is added without key registration, this test catches it.
    let all_kinds: Vec<JobKind> = JobKind::iter().collect();
    assert!(!all_kinds.is_empty(), "JobKind should have variants");

    let registry = test_registry();
    for kind in all_kinds {
        // This call should not panic and should return a valid spec
        let spec = job_behavior(&registry, expected_behavior_key(kind));
        // Verify the spec has a valid capability function by calling it with a dummy capability
        let dummy_caps = CitizenCapabilities {
            can_claim_jobs: true,
            can_haul_resources: true,
            can_build: true,
            can_execute_recipes: true,
        };
        let _ = (spec.required_capability)(dummy_caps);
    }
}

#[test]
fn job_behavior_continuation_descriptors_are_exposed_without_changing_opt_out_families() {
    let registry = test_registry();

    let field_spec = job_behavior(&registry, job_behavior_keys::FIELD_WORK);
    assert_eq!(
        field_spec.continuation,
        Some(JobBehaviorContinuationSpec::field_work())
    );

    let recipe_spec = job_behavior(&registry, job_behavior_keys::RECIPE_EXECUTION);
    let continuation = recipe_spec
        .continuation
        .expect("recipe execution should document its future session policy");
    let Some(JobWorkSessionCompatibility::Disabled(policy)) = continuation.session_compatibility
    else {
        panic!("recipe execution should keep its candidate policy disabled for now");
    };
    assert!(!policy.policy_name.is_empty());
    assert!(!policy.reason.is_empty());

    let harvest_spec = job_behavior(&registry, job_behavior_keys::HARVEST);
    assert_eq!(harvest_spec.continuation, None);
}

#[test]
fn job_behavior_hauling_jobs_require_haul_capability() {
    let hauling_kinds = [
        JobKind::Harvest,
        JobKind::Hunt,
        JobKind::HaulToPublicStorage,
        JobKind::HaulToConstruction,
        JobKind::HaulToWorkstationInput,
        JobKind::HaulWorkstationOutputToStorage,
    ];

    let can_haul_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: false,
    };
    let cannot_haul_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: true,
        can_execute_recipes: true,
    };

    let registry = test_registry();
    for kind in hauling_kinds {
        let spec = job_behavior(&registry, expected_behavior_key(kind));
        assert!(
            (spec.required_capability)(can_haul_caps),
            "{:?} should be performable with can_haul_resources=true",
            kind
        );
        assert!(
            !(spec.required_capability)(cannot_haul_caps),
            "{:?} should not be performable with can_haul_resources=false",
            kind
        );
    }
}

#[test]
fn job_behavior_construction_work_requires_build_capability() {
    let can_build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: true,
        can_execute_recipes: false,
    };
    let cannot_build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: true,
    };

    let registry = test_registry();
    let spec = job_behavior(&registry, job_behavior_keys::CONSTRUCTION_WORK);
    assert!(
        (spec.required_capability)(can_build_caps),
        "ConstructionWork should be performable with can_build=true"
    );
    assert!(
        !(spec.required_capability)(cannot_build_caps),
        "ConstructionWork should not be performable with can_build=false"
    );
    let forestry_spec = job_behavior(&registry, job_behavior_keys::FORESTRY_WORK);
    assert!(
        (forestry_spec.required_capability)(can_build_caps),
        "ForestryWork should be performable with can_build=true"
    );
    assert!(
        !(forestry_spec.required_capability)(cannot_build_caps),
        "ForestryWork should not be performable with can_build=false"
    );
    let field_spec = job_behavior(&registry, job_behavior_keys::FIELD_WORK);
    assert!(
        (field_spec.required_capability)(can_build_caps),
        "FieldWork should be performable with can_build=true"
    );
    assert!(
        !(field_spec.required_capability)(cannot_build_caps),
        "FieldWork should not be performable with can_build=false"
    );
}

#[test]
fn job_behavior_recipe_execution_requires_recipe_capability() {
    let can_execute_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: false,
        can_execute_recipes: true,
    };
    let cannot_execute_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: true,
        can_execute_recipes: false,
    };

    let registry = test_registry();
    let spec = job_behavior(&registry, job_behavior_keys::RECIPE_EXECUTION);
    assert!(
        (spec.required_capability)(can_execute_caps),
        "RecipeExecution should be performable with can_execute_recipes=true"
    );
    assert!(
        !(spec.required_capability)(cannot_execute_caps),
        "RecipeExecution should not be performable with can_execute_recipes=false"
    );
}

#[test]
fn register_job_behaviors_wires_every_job_kind_to_the_expected_planner_and_gate() {
    let registry = test_registry();
    assert_eq!(
        registry.behaviors.len(),
        JobKind::COUNT,
        "register_job_behaviors should register every JobKind exactly once"
    );
    assert_eq!(
        registry.behavior_keys.len(),
        JobKind::COUNT,
        "register_job_behaviors should register every vanilla behavior key exactly once"
    );
    assert_eq!(
        registry.kind_behavior_keys.len(),
        JobKind::COUNT,
        "register_job_behaviors should bind every JobKind to a compatibility behavior key"
    );

    let haul_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: false,
    };
    let no_haul_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: true,
        can_execute_recipes: true,
    };
    let build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: true,
        can_execute_recipes: false,
    };
    let no_build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: true,
    };
    let execute_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: false,
        can_execute_recipes: true,
    };
    let no_execute_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: true,
        can_execute_recipes: false,
    };

    for kind in JobKind::iter() {
        assert!(
            registry.behaviors.contains_key(&kind),
            "missing behavior registration for {kind:?}"
        );
        assert_eq!(kind.behavior_key(), expected_behavior_key(kind));
        assert_eq!(registry.key_for_kind(kind), expected_behavior_key(kind));

        let spec = job_behavior(&registry, expected_behavior_key(kind));
        assert_eq!(
            format!("{:?}", spec.planner),
            expected_planner_name(kind),
            "unexpected planner registered for {kind:?}"
        );
        let keyed_spec = job_behavior_for_key(&registry, expected_behavior_key(kind))
            .unwrap_or_else(|| panic!("missing behavior-key registration for {kind:?}"));
        assert_eq!(
            format!("{:?}", keyed_spec.planner),
            expected_planner_name(kind)
        );

        let (allowed_caps, denied_caps) = match kind {
            JobKind::ConstructionWork | JobKind::ForestryWork | JobKind::FieldWork => {
                (build_caps, no_build_caps)
            }
            JobKind::RecipeExecution => (execute_caps, no_execute_caps),
            JobKind::Harvest
            | JobKind::Hunt
            | JobKind::HaulToPublicStorage
            | JobKind::HaulToConstruction
            | JobKind::HaulToWorkstationInput
            | JobKind::HaulWorkstationOutputToStorage => (haul_caps, no_haul_caps),
        };

        assert!(
            (spec.required_capability)(allowed_caps),
            "{kind:?} should accept its expected capability profile"
        );
        assert!(
            !(spec.required_capability)(denied_caps),
            "{kind:?} should reject the wrong capability profile"
        );
    }
}

#[test]
fn forestry_registration_is_resolved_through_explicit_behavior_key() {
    let registry = test_registry();

    assert_eq!(
        registry.key_for_kind(JobKind::ForestryWork),
        job_behavior_keys::FORESTRY_WORK
    );
    let keyed_spec = job_behavior_for_key(&registry, job_behavior_keys::FORESTRY_WORK).unwrap();
    let kind_spec = job_behavior_for_kind(&registry, JobKind::ForestryWork);

    assert_eq!(format!("{:?}", keyed_spec.planner), "ForestryJobPlanner");
    assert_eq!(
        format!("{:?}", keyed_spec.planner),
        format!("{:?}", kind_spec.planner)
    );
}

#[test]
fn behavior_for_context_uses_behavior_key_as_dispatch_identity() {
    let mut world = World::new();
    world.insert_resource(test_registry());
    let mut system_state = SystemState::<JobBehaviorQueries>::new(&mut world);
    let behavior_queries = system_state.get(&world);

    let context = JobPlanContext {
        job: Entity::PLACEHOLDER,
        citizen: Entity::PLACEHOLDER,
        settlement: Entity::PLACEHOLDER,
        kind: JobKind::Harvest,
        behavior_key: job_behavior_keys::CONSTRUCTION_WORK,
        source: JobSource(JobEndpoint::None),
        destination: JobDestination(JobEndpoint::None),
        resource_amount: None,
        work_amount: None,
        recipe: None,
        recipe_execution_context: None,
        recipe_execution_phase: None,
        harvest_delivery_sink: None,
        slot_index: None,
        field_work_step: None,
        field_work_cell: None,
        worker_position: None,
    };

    let spec = behavior_queries.behavior_for_context(context);
    assert_eq!(format!("{:?}", spec.planner), "ConstructionWorkPlanner");
}

#[test]
fn citizen_can_perform_job_returns_false_when_cannot_claim_jobs() {
    let caps = CitizenCapabilities {
        can_claim_jobs: false,
        can_haul_resources: true,
        can_build: true,
        can_execute_recipes: true,
    };

    let registry = test_registry();
    for kind in JobKind::iter() {
        assert!(
            !citizen_can_perform_job(&registry, caps, kind),
            "citizen_can_perform_job should return false when can_claim_jobs=false for {:?}",
            kind
        );
    }
}

#[test]
fn citizen_can_perform_job_behavior_key_uses_keyed_capability_gate() {
    let build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: true,
        can_execute_recipes: false,
    };
    let no_build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: true,
    };

    let registry = test_registry();
    assert!(citizen_can_perform_job_behavior_key(
        &registry,
        build_caps,
        job_behavior_keys::CONSTRUCTION_WORK,
    ));
    assert!(!citizen_can_perform_job_behavior_key(
        &registry,
        no_build_caps,
        job_behavior_keys::CONSTRUCTION_WORK,
    ));
    assert!(!citizen_can_perform_job_behavior_key(
        &registry,
        build_caps,
        job_behavior_keys::HARVEST,
    ));
}

#[test]
fn behavior_failure_blockers_cover_generic_haul_and_specialized_gathering() {
    let mut app = citizen_job_execution_test_app(NavigationGrid::new(UVec2::new(4, 4), 1));
    let world = app.world_mut();
    let mut system_state = SystemState::<PlanningParams>::new(world);
    let planning = system_state.get(world);
    let generic_context = JobPlanContext {
        job: Entity::PLACEHOLDER,
        citizen: Entity::PLACEHOLDER,
        settlement: Entity::PLACEHOLDER,
        kind: JobKind::HaulToPublicStorage,
        behavior_key: job_behavior_keys::HAUL_TO_PUBLIC_STORAGE,
        source: JobSource(JobEndpoint::AnyPublicStorage),
        destination: JobDestination(JobEndpoint::AnyPublicStorage),
        resource_amount: None,
        work_amount: None,
        recipe: None,
        recipe_execution_context: None,
        recipe_execution_phase: None,
        harvest_delivery_sink: None,
        slot_index: None,
        field_work_step: None,
        field_work_cell: None,
        worker_position: None,
    };
    let generic_spec = planning
        .behavior
        .behavior_for_key(job_behavior_keys::HAUL_TO_PUBLIC_STORAGE);
    assert_eq!(
        (generic_spec.failure_blocker)(
            &planning,
            generic_context,
            ActivityFailureReason::MissingResource,
        ),
        Some(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        })
    );

    let harvest_spec = planning
        .behavior
        .behavior_for_key(job_behavior_keys::HARVEST);
    let mut harvest_context = generic_context;
    harvest_context.kind = JobKind::Harvest;
    harvest_context.behavior_key = job_behavior_keys::HARVEST;
    assert_eq!(
        (harvest_spec.failure_blocker)(
            &planning,
            harvest_context,
            ActivityFailureReason::MissingResource,
        ),
        None,
        "harvest should use its behavior-local inference instead of the generic source blocker"
    );

    let hunt_spec = planning.behavior.behavior_for_key(job_behavior_keys::HUNT);
    let mut hunt_context = generic_context;
    hunt_context.kind = JobKind::Hunt;
    hunt_context.behavior_key = job_behavior_keys::HUNT;
    hunt_context.source = JobSource(JobEndpoint::Entity(Entity::PLACEHOLDER));
    hunt_context.resource_amount = Some(JobResourceAmount {
        resource: test_id("raw_meat"),
        amount: 1,
    });
    assert!(matches!(
        (hunt_spec.failure_blocker)(
            &planning,
            hunt_context,
            ActivityFailureReason::MissingResource
        ),
        Some(JobBlocker::MissingTool { .. })
    ));
}

#[test]
fn citizen_can_perform_job_delegates_to_job_behavior() {
    let full_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: true,
        can_execute_recipes: true,
    };

    let registry = test_registry();
    // All job kinds should be performable with full capabilities
    for kind in JobKind::iter() {
        assert!(
            citizen_can_perform_job(&registry, full_caps, kind),
            "citizen_can_perform_job should return true with full capabilities for {:?}",
            kind
        );
    }
}

#[test]
fn citizen_can_perform_job_behavior_key_returns_false_when_behavior_is_unregistered() {
    let capabilities = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: true,
        can_execute_recipes: true,
    };

    assert!(!citizen_can_perform_job_behavior_key(
        &JobBehaviorRegistry::default(),
        capabilities,
        job_behavior_keys::HARVEST,
    ));
}

#[test]
fn citizen_can_perform_job_hauling_jobs_require_haul() {
    let haul_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: false,
    };
    let no_haul_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: false,
        can_execute_recipes: false,
    };

    let hauling_kinds = [
        JobKind::Harvest,
        JobKind::Hunt,
        JobKind::HaulToPublicStorage,
        JobKind::HaulToConstruction,
        JobKind::HaulToWorkstationInput,
        JobKind::HaulWorkstationOutputToStorage,
    ];

    let registry = test_registry();
    for kind in hauling_kinds {
        assert!(
            citizen_can_perform_job(&registry, haul_caps, kind),
            "Should be able to perform {:?} with haul capabilities",
            kind
        );
        assert!(
            !citizen_can_perform_job(&registry, no_haul_caps, kind),
            "Should not be able to perform {:?} without haul capabilities",
            kind
        );
    }
}

#[test]
fn citizen_can_perform_job_construction_requires_build() {
    let build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: true,
        can_execute_recipes: false,
    };
    let no_build_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: true,
    };

    let registry = test_registry();
    assert!(citizen_can_perform_job(
        &registry,
        build_caps,
        JobKind::ConstructionWork
    ));
    assert!(!citizen_can_perform_job(
        &registry,
        no_build_caps,
        JobKind::ConstructionWork
    ));
}

#[test]
fn citizen_can_perform_job_recipe_execution_requires_execute() {
    let execute_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: false,
        can_build: false,
        can_execute_recipes: true,
    };
    let no_execute_caps = CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: true,
        can_execute_recipes: false,
    };

    let registry = test_registry();
    assert!(citizen_can_perform_job(
        &registry,
        execute_caps,
        JobKind::RecipeExecution
    ));
    assert!(!citizen_can_perform_job(
        &registry,
        no_execute_caps,
        JobKind::RecipeExecution
    ));
}
