use super::super::lifecycle::ConstructionSiteLifecycle;
use super::super::*;
use super::issues::{
    ConstructionRuntimeIssuePhase, clear_construction_runtime_issue,
    record_construction_runtime_issue,
};
use super::promotion::promote_construction_site;
use crate::gameplay::construction::prelude::BuildingDefinitionQuery;

#[derive(Message, Debug, Clone, Copy)]
struct ConstructionSiteStateTransition {
    entity: Entity,
    previous: ConstructionState,
    current: ConstructionState,
}

#[derive(Message, Debug, Clone, Copy)]
struct ConstructionSitePromotionCandidate {
    entity: Entity,
}

pub struct ConstructionSiteRuntimePlugin;

impl Plugin for ConstructionSiteRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ConstructionSiteStateTransition>()
            .add_message::<ConstructionSitePromotionCandidate>()
            .add_message::<ConstructionSitePlaced>()
            .add_message::<ConstructionStateChanged>()
            .add_message::<BuildingPromoted>()
            .add_systems(
                FixedUpdate,
                (
                    sync_construction_site_state,
                    emit_construction_site_state_transitions,
                    promote_completed_construction_sites,
                )
                    .chain()
                    .in_set(GameplaySimulationSet::Construction),
            );
    }
}

fn sync_construction_site_state(
    mut commands: Commands,
    construction_catalog: Res<ConstructionCatalog>,
    mut transitions: MessageWriter<ConstructionSiteStateTransition>,
    mut promotion_candidates: MessageWriter<ConstructionSitePromotionCandidate>,
    mut sites: Query<
        (
            Entity,
            &ConstructionTarget,
            &ConstructionMaterialRequirements,
            &Inventory,
            &RemainingConstructionWork,
            &ActiveBuilderLimit,
            &ActiveBuilders,
            &mut ConstructionState,
            Has<Building>,
            Option<&ConstructionRuntimeIssues>,
        ),
        (
            With<ConstructionSite>,
            Or<(
                Changed<Inventory>,
                Changed<RemainingConstructionWork>,
                Changed<ActiveBuilders>,
                Changed<ActiveBuilderLimit>,
                Changed<ConstructionMaterialRequirements>,
            )>,
        ),
    >,
) {
    for (
        entity,
        target,
        requirements,
        inventory,
        remaining_work,
        active_builder_limit,
        active_builders,
        mut state,
        has_building,
        issues,
    ) in &mut sites
    {
        crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
            &mut commands,
            [entity],
        );
        let mut issue_state = issues.cloned();
        let lifecycle = match ConstructionSiteLifecycle::try_from_components(
            &construction_catalog,
            &target.0,
            requirements,
            inventory,
            *remaining_work,
            Some(*active_builder_limit),
            Some(*active_builders),
        ) {
            Ok(lifecycle) => {
                clear_construction_runtime_issue(
                    &mut commands,
                    entity,
                    &mut issue_state,
                    ConstructionRuntimeIssuePhase::SiteLifecycle,
                );
                lifecycle
            }
            Err(error) => {
                clear_construction_runtime_issue(
                    &mut commands,
                    entity,
                    &mut issue_state,
                    ConstructionRuntimeIssuePhase::SitePromotion,
                );
                record_construction_runtime_issue(
                    &mut commands,
                    entity,
                    &mut issue_state,
                    ConstructionRuntimeIssuePhase::SiteLifecycle,
                    error.into(),
                );
                continue;
            }
        };
        let derived_state = lifecycle.state();

        if derived_state != *state {
            debug_assert!(
                state.is_valid_transition_to(derived_state),
                "invalid construction state transition: {state:?} -> {derived_state:?} for {entity:?}"
            );

            transitions.write(ConstructionSiteStateTransition {
                entity,
                previous: *state,
                current: derived_state,
            });
            *state = derived_state;
        }

        if lifecycle.should_promote(has_building) {
            promotion_candidates.write(ConstructionSitePromotionCandidate { entity });
        } else {
            clear_construction_runtime_issue(
                &mut commands,
                entity,
                &mut issue_state,
                ConstructionRuntimeIssuePhase::SitePromotion,
            );
        }
    }
}

fn emit_construction_site_state_transitions(
    mut transitions: MessageReader<ConstructionSiteStateTransition>,
    mut events_state: MessageWriter<ConstructionStateChanged>,
) {
    for transition in transitions.read() {
        events_state.write(ConstructionStateChanged {
            entity: transition.entity,
            previous: transition.previous,
            current: transition.current,
        });
    }
}

fn promote_completed_construction_sites(
    mut commands: Commands,
    building_definitions: BuildingDefinitionQuery,
    capability_registry: Res<super::capabilities::BuildingCapabilityRegistry>,
    mut promotion_candidates: MessageReader<ConstructionSitePromotionCandidate>,
    mut events_promoted: MessageWriter<BuildingPromoted>,
    sites: Query<
        (
            &ConstructionTarget,
            Option<&Health>,
            &Inventory,
            Option<&ConstructionRuntimeIssues>,
        ),
        (With<ConstructionSite>, Without<Building>),
    >,
) {
    for candidate in promotion_candidates.read() {
        let Ok((target, health, inventory, issues)) = sites.get(candidate.entity) else {
            continue;
        };
        let mut issue_state = issues.cloned();

        if let Err(error) = promote_construction_site(
            &mut commands,
            building_definitions.catalog(),
            &capability_registry,
            candidate.entity,
            target.0.clone(),
            health.copied(),
            inventory,
        ) {
            {
                let mut entity_commands = commands.entity(candidate.entity);
                capability_registry.clear_all_building_components(&mut entity_commands);
            }
            record_construction_runtime_issue(
                &mut commands,
                candidate.entity,
                &mut issue_state,
                ConstructionRuntimeIssuePhase::SitePromotion,
                error,
            );
            continue;
        }

        clear_construction_runtime_issue(
            &mut commands,
            candidate.entity,
            &mut issue_state,
            ConstructionRuntimeIssuePhase::SitePromotion,
        );
        events_promoted.write(BuildingPromoted {
            entity: candidate.entity,
            building: target.0.clone(),
        });
    }
}
