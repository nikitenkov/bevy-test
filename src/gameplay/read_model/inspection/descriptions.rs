use super::model::{
    CitizenActivityView, CitizenIntentionView, JobEndpointView, ToolAccessView,
    WorkerAssignmentView,
};
use super::queries::InspectionProjectionQueries;
use crate::gameplay::ai::ActivityPrimitive;
use crate::gameplay::read_model::{ActivityPresentationDescriptor, describe_activity};
use crate::prelude::*;

pub fn resource_node_tool_access_view(
    queries: &InspectionProjectionQueries,
    resource: ResourceId,
) -> ToolAccessView {
    queries.resource_node_tool_access_view(resource)
}

pub fn entity_name(queries: &InspectionProjectionQueries, entity: Entity) -> String {
    queries.entity_name(entity)
}

pub fn intention_view(
    queries: &InspectionProjectionQueries,
    intention: CurrentIntention,
) -> CitizenIntentionView {
    match intention {
        CurrentIntention::Idle => CitizenIntentionView::Idle,
        CurrentIntention::Roam => CitizenIntentionView::Roam,
        CurrentIntention::AvoidDanger => CitizenIntentionView::AvoidDanger,
        CurrentIntention::SatisfyNeed(need) => CitizenIntentionView::SatisfyNeed(need),
        CurrentIntention::ExecuteSettlementJob(job) => CitizenIntentionView::ExecuteSettlementJob {
            job_name: entity_name(queries, job),
        },
    }
}

pub fn activity_view(
    queries: &InspectionProjectionQueries,
    activity: &ActivityPrimitive,
) -> CitizenActivityView {
    match describe_activity(activity) {
        ActivityPresentationDescriptor::MoveToEntity { target } => {
            move_to_entity_activity_view(queries, target)
        }
        ActivityPresentationDescriptor::MoveToArea { area } => move_to_area_activity_view(area),
        ActivityPresentationDescriptor::Harvest {
            source,
            resource,
            amount,
        } => resource_activity_view(
            queries,
            amount,
            resource,
            source,
            ResourceActivityKind::Harvest,
        ),
        ActivityPresentationDescriptor::PickUp {
            source,
            resource,
            amount,
        } => resource_activity_view(
            queries,
            amount,
            resource,
            source,
            ResourceActivityKind::PickUp,
        ),
        ActivityPresentationDescriptor::Collect {
            workstation,
            resource,
            amount,
        } => resource_activity_view(
            queries,
            amount,
            resource,
            workstation,
            ResourceActivityKind::Collect,
        ),
        ActivityPresentationDescriptor::Store {
            destination,
            resource,
            amount,
        } => resource_activity_view(
            queries,
            amount,
            resource,
            destination,
            ResourceActivityKind::Store,
        ),
        ActivityPresentationDescriptor::Deliver {
            site,
            resource,
            amount,
        } => resource_activity_view(
            queries,
            amount,
            resource,
            site,
            ResourceActivityKind::Deliver,
        ),
        ActivityPresentationDescriptor::Feed {
            workstation,
            input_target,
            resource,
            amount,
        } => workstation_feed_activity_view(queries, workstation, input_target, resource, amount),
        ActivityPresentationDescriptor::HarvestWork {
            source,
            using_tool,
            remaining_duration,
        } => harvest_work_activity_view(queries, source, using_tool, remaining_duration),
        ActivityPresentationDescriptor::HuntWork {
            target,
            remaining_duration,
        } => hunt_work_activity_view(queries, target, remaining_duration),
        ActivityPresentationDescriptor::Strike { target } => strike_activity_view(queries, target),
        ActivityPresentationDescriptor::ConstructionWork { site, amount } => {
            construction_work_activity_view(queries, site, amount)
        }
        ActivityPresentationDescriptor::ForestryWork { sapling } => {
            forestry_work_activity_view(queries, sapling)
        }
        ActivityPresentationDescriptor::FieldWork {
            field,
            step,
            target_cell,
            remaining_duration,
        } => field_work_activity_view(queries, field, step, target_cell, remaining_duration),
        ActivityPresentationDescriptor::ApplyFieldWork {
            field,
            step,
            target_cell,
        } => apply_field_work_activity_view(queries, field, step, target_cell),
        ActivityPresentationDescriptor::RecipeWork {
            workstation,
            workbench,
            recipe,
            amount,
        } => recipe_work_activity_view(queries, workstation, workbench, recipe, amount),
        ActivityPresentationDescriptor::StartUnattendedRecipeProcess {
            workstation,
            workbench,
            recipe,
            amount,
        } => start_unattended_recipe_process_activity_view(
            queries,
            workstation,
            workbench,
            recipe,
            amount,
        ),
        ActivityPresentationDescriptor::UnloadUnattendedRecipeOutput {
            workstation,
            workbench,
            recipe,
            expected_output_amount,
        } => unload_unattended_recipe_output_activity_view(
            queries,
            workstation,
            workbench,
            recipe,
            expected_output_amount,
        ),
        ActivityPresentationDescriptor::PortableRecipeWork { recipe, amount } => {
            portable_recipe_work_activity_view(recipe, amount)
        }
        ActivityPresentationDescriptor::ConsumeCarriedResourceWork {
            resource,
            amount,
            remaining_duration,
        } => consume_carried_resource_work_activity_view(resource, amount, remaining_duration),
        ActivityPresentationDescriptor::ConsumeCarriedResource { resource, amount } => {
            consume_carried_resource_activity_view(resource, amount)
        }
        ActivityPresentationDescriptor::Drink => simple_activity_view(SimpleCitizenActivity::Drink),
        ActivityPresentationDescriptor::Forage => {
            simple_activity_view(SimpleCitizenActivity::Forage)
        }
        ActivityPresentationDescriptor::RestWork { remaining_duration } => {
            CitizenActivityView::Rest {
                remaining_duration: Some(remaining_duration),
            }
        }
        ActivityPresentationDescriptor::EnterBuilding { .. } => {
            simple_activity_view(SimpleCitizenActivity::EnterBuilding)
        }
        ActivityPresentationDescriptor::ExitBuilding { .. } => {
            simple_activity_view(SimpleCitizenActivity::ExitBuilding)
        }
    }
}

fn move_to_entity_activity_view(
    queries: &InspectionProjectionQueries,
    entity: Entity,
) -> CitizenActivityView {
    CitizenActivityView::MoveToEntity {
        target_name: entity_name(queries, entity),
    }
}

fn move_to_area_activity_view(area: GridRect) -> CitizenActivityView {
    CitizenActivityView::MoveToArea {
        center_x: area.min.x + i32::try_from(area.size.x / 2).unwrap_or_default(),
        center_y: area.min.y + i32::try_from(area.size.y / 2).unwrap_or_default(),
    }
}

fn harvest_work_activity_view(
    queries: &InspectionProjectionQueries,
    source: Entity,
    using_tool: bool,
    remaining_duration: GameTimeDuration,
) -> CitizenActivityView {
    CitizenActivityView::HarvestWork {
        source_name: entity_name(queries, source),
        using_tool,
        remaining_duration,
    }
}

fn hunt_work_activity_view(
    queries: &InspectionProjectionQueries,
    target: Entity,
    remaining_duration: GameTimeDuration,
) -> CitizenActivityView {
    CitizenActivityView::HuntWork {
        target_name: entity_name(queries, target),
        remaining_duration,
    }
}

fn strike_activity_view(
    queries: &InspectionProjectionQueries,
    target: Entity,
) -> CitizenActivityView {
    CitizenActivityView::Strike {
        target_name: entity_name(queries, target),
    }
}

fn construction_work_activity_view(
    queries: &InspectionProjectionQueries,
    site: Entity,
    amount: u16,
) -> CitizenActivityView {
    CitizenActivityView::ConstructionWork {
        site_name: entity_name(queries, site),
        amount,
    }
}

fn forestry_work_activity_view(
    queries: &InspectionProjectionQueries,
    sapling: Entity,
) -> CitizenActivityView {
    CitizenActivityView::ForestryWork {
        sapling_name: entity_name(queries, sapling),
    }
}

fn field_work_activity_view(
    queries: &InspectionProjectionQueries,
    field: Entity,
    step: FieldWorkStep,
    target_cell: GridPosition,
    remaining_duration: GameTimeDuration,
) -> CitizenActivityView {
    CitizenActivityView::FieldWork {
        field_name: entity_name(queries, field),
        step,
        target_cell,
        remaining_duration,
    }
}

fn apply_field_work_activity_view(
    queries: &InspectionProjectionQueries,
    field: Entity,
    step: FieldWorkStep,
    target_cell: GridPosition,
) -> CitizenActivityView {
    CitizenActivityView::ApplyFieldWork {
        field_name: entity_name(queries, field),
        step,
        target_cell,
    }
}

fn recipe_work_activity_view(
    queries: &InspectionProjectionQueries,
    workstation: Entity,
    workbench: Entity,
    recipe: crate::gameplay::crafting::RecipeId,
    amount: u16,
) -> CitizenActivityView {
    CitizenActivityView::RecipeWork {
        workstation_name: entity_name(queries, workstation),
        on_workbench: workbench != workstation,
        recipe,
        amount,
    }
}

fn start_unattended_recipe_process_activity_view(
    queries: &InspectionProjectionQueries,
    workstation: Entity,
    workbench: Entity,
    recipe: crate::gameplay::crafting::RecipeId,
    amount: u16,
) -> CitizenActivityView {
    CitizenActivityView::StartUnattendedRecipeProcess {
        workstation_name: entity_name(queries, workstation),
        on_workbench: workbench != workstation,
        recipe,
        amount,
    }
}

fn unload_unattended_recipe_output_activity_view(
    queries: &InspectionProjectionQueries,
    workstation: Entity,
    workbench: Entity,
    recipe: crate::gameplay::crafting::RecipeId,
    expected_output_amount: u32,
) -> CitizenActivityView {
    CitizenActivityView::UnloadUnattendedRecipeOutput {
        workstation_name: entity_name(queries, workstation),
        on_workbench: workbench != workstation,
        recipe,
        expected_output_amount,
    }
}

const fn portable_recipe_work_activity_view(
    recipe: crate::gameplay::crafting::RecipeId,
    amount: u16,
) -> CitizenActivityView {
    CitizenActivityView::PortableRecipeWork { recipe, amount }
}

const fn consume_carried_resource_work_activity_view(
    resource: ResourceId,
    amount: u32,
    remaining_duration: GameTimeDuration,
) -> CitizenActivityView {
    CitizenActivityView::ConsumeCarriedResourceWork {
        resource,
        amount,
        remaining_duration,
    }
}

const fn consume_carried_resource_activity_view(
    resource: ResourceId,
    amount: u32,
) -> CitizenActivityView {
    CitizenActivityView::ConsumeCarriedResource { resource, amount }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SimpleCitizenActivity {
    Drink,
    Forage,
    EnterBuilding,
    ExitBuilding,
}

const fn simple_activity_view(activity: SimpleCitizenActivity) -> CitizenActivityView {
    match activity {
        SimpleCitizenActivity::Drink => CitizenActivityView::Drink,
        SimpleCitizenActivity::Forage => CitizenActivityView::Forage,
        SimpleCitizenActivity::EnterBuilding => CitizenActivityView::EnterBuilding,
        SimpleCitizenActivity::ExitBuilding => CitizenActivityView::ExitBuilding,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResourceActivityKind {
    Harvest,
    PickUp,
    Collect,
    Store,
    Deliver,
}

fn resource_activity_view(
    queries: &InspectionProjectionQueries,
    amount: u32,
    resource: ResourceId,
    entity: Entity,
    kind: ResourceActivityKind,
) -> CitizenActivityView {
    let name = entity_name(queries, entity);
    match kind {
        ResourceActivityKind::Harvest => CitizenActivityView::Harvest {
            source_name: name,
            resource,
            amount,
        },
        ResourceActivityKind::PickUp => CitizenActivityView::PickUp {
            source_name: name,
            resource,
            amount,
        },
        ResourceActivityKind::Collect => CitizenActivityView::Collect {
            workstation_name: name,
            resource,
            amount,
        },
        ResourceActivityKind::Store => CitizenActivityView::Store {
            destination_name: name,
            resource,
            amount,
        },
        ResourceActivityKind::Deliver => CitizenActivityView::Deliver {
            site_name: name,
            resource,
            amount,
        },
    }
}

fn workstation_feed_activity_view(
    queries: &InspectionProjectionQueries,
    workstation: Entity,
    input_target: Entity,
    resource: ResourceId,
    amount: u32,
) -> CitizenActivityView {
    CitizenActivityView::Feed {
        workstation_name: entity_name(queries, workstation),
        direct_to_workbench: input_target != workstation,
        resource,
        amount,
    }
}

pub fn job_endpoint_view(
    queries: &InspectionProjectionQueries,
    endpoint: JobEndpoint,
) -> JobEndpointView {
    match endpoint {
        JobEndpoint::None => JobEndpointView::None,
        JobEndpoint::Entity(entity) => JobEndpointView::Entity(entity_name(queries, entity)),
        JobEndpoint::AnyPublicStorage => JobEndpointView::AnyPublicStorage,
    }
}

pub fn worker_assignment_view(worker: Option<String>) -> WorkerAssignmentView {
    worker.map_or(
        WorkerAssignmentView::Unassigned,
        WorkerAssignmentView::Assigned,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::jobs::JobEndpoint;
    use crate::gameplay::read_model::testing::with_inspection_projection_queries;
    use crate::gameplay::settlement::ResourceSummary;

    fn wooden_harpoon() -> ResourceId {
        test_id("wooden_harpoon")
    }

    #[test]
    fn resource_node_tool_access_view_reports_missing_zero_and_positive_public_tools() {
        let mut world = World::new();

        assert_eq!(
            with_inspection_projection_queries(&mut world, |queries| {
                resource_node_tool_access_view(queries, wooden_harpoon())
            }),
            ToolAccessView::PlayerSettlementUnavailable
        );

        let settlement = world
            .spawn((
                PlayerControlledSettlement,
                SettlementStorageSummary::default(),
            ))
            .id();

        assert_eq!(
            with_inspection_projection_queries(&mut world, |queries| {
                resource_node_tool_access_view(queries, wooden_harpoon())
            }),
            ToolAccessView::NoneInPublicStorage
        );

        world
            .entity_mut(settlement)
            .get_mut::<SettlementStorageSummary>()
            .unwrap()
            .set(
                wooden_harpoon(),
                ResourceSummary {
                    total_owned: 4,
                    fetchable_public: 3,
                    reserved_or_committed: 1,
                },
            );

        assert_eq!(
            with_inspection_projection_queries(&mut world, |queries| {
                resource_node_tool_access_view(queries, wooden_harpoon())
            }),
            ToolAccessView::Public(3)
        );
    }

    #[test]
    fn intention_and_job_endpoint_views_preserve_names_and_fallbacks() {
        let mut world = World::new();
        let named_job = world.spawn(Name::new("Build Hut")).id();
        let unnamed_job = world.spawn_empty().id();

        with_inspection_projection_queries(&mut world, |queries| {
            assert_eq!(
                intention_view(queries, CurrentIntention::Idle),
                CitizenIntentionView::Idle
            );
            assert_eq!(
                intention_view(queries, CurrentIntention::SatisfyNeed(need_ids::REST)),
                CitizenIntentionView::SatisfyNeed(need_ids::REST)
            );
            assert_eq!(
                intention_view(queries, CurrentIntention::ExecuteSettlementJob(named_job)),
                CitizenIntentionView::ExecuteSettlementJob {
                    job_name: "Build Hut".to_string(),
                }
            );
            assert_eq!(
                job_endpoint_view(queries, JobEndpoint::None),
                JobEndpointView::None
            );
            assert_eq!(
                job_endpoint_view(queries, JobEndpoint::Entity(named_job)),
                JobEndpointView::Entity("Build Hut".to_string())
            );
            assert_eq!(
                job_endpoint_view(queries, JobEndpoint::Entity(unnamed_job)),
                JobEndpointView::Entity(format!("Entity {}", unnamed_job.index()))
            );
            assert_eq!(
                job_endpoint_view(queries, JobEndpoint::AnyPublicStorage),
                JobEndpointView::AnyPublicStorage
            );
            assert_eq!(
                worker_assignment_view(None),
                WorkerAssignmentView::Unassigned
            );
            assert_eq!(
                worker_assignment_view(Some("Aster".to_string())),
                WorkerAssignmentView::Assigned("Aster".to_string())
            );
        });
    }

    #[test]
    fn activity_view_maps_timed_consume_work_with_remaining_duration() {
        let mut world = World::new();
        let barley = test_id("barley_sheaf");
        let activity = ActivityPrimitive::timed(crate::gameplay::ai::ConsumeCarriedResourceWork {
            resource: barley,
            amount: 1,
            duration: GameTimeDuration::from_hours_f32(2.5),
        });

        let view = with_inspection_projection_queries(&mut world, |queries| {
            activity_view(queries, &activity)
        });

        assert_eq!(
            view,
            CitizenActivityView::ConsumeCarriedResourceWork {
                resource: barley,
                amount: 1,
                remaining_duration: GameTimeDuration::from_hours_f32(2.5),
            }
        );
    }

    #[test]
    fn activity_view_maps_timed_rest_with_remaining_duration() {
        let mut world = World::new();
        let activity = ActivityPrimitive::timed(crate::gameplay::ai::RestWork {
            need: need_ids::REST,
            target_exhaustion: 0.0,
            recovery_per_hour: 12.0,
            duration: GameTimeDuration::from_hours_f32(3.0),
        });

        let view = with_inspection_projection_queries(&mut world, |queries| {
            activity_view(queries, &activity)
        });

        assert_eq!(
            view,
            CitizenActivityView::Rest {
                remaining_duration: Some(GameTimeDuration::from_hours_f32(3.0)),
            }
        );
    }
}
