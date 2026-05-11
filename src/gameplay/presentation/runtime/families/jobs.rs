use super::*;
use crate::gameplay::presentation::placeholder::PlaceholderAssets;
use crate::gameplay::presentation::support::{
    JOB_INTERACTION_METADATA, JobReadModelQueries, JobSnapshot, PresentationSpatialQueries,
};
use crate::gameplay::settlement::SettlementJob;

pub const JOB_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::JOB_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "Job",
            selection_priority: JOB_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_job_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits()
                    | FamilyVisualResourceDependencies::CONSTRUCTION_CATALOG.bits(),
            ),
            dependent_lanes: PresentationDirty::empty(),
        },
    },
    add_to_app: register_job_visual_family,
    #[cfg(test)]
    add_to_schedule: register_job_visual_family_schedule,
};

fn register_job_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_job_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_job_visual_family_schedule(schedule: &mut Schedule, family: FamilyVisualDefinition) {
    schedule.add_systems(
        sync_job_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

fn sync_job_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    jobs: Query<Entity, With<SettlementJob>>,
    job_queries: JobReadModelQueries,
    spatial_queries: PresentationSpatialQueries,
) {
    let job_snapshots_by_entity = job_queries
        .collect_job_snapshots()
        .into_iter()
        .map(|snapshot| (snapshot.entity, snapshot))
        .collect();

    for entity in &jobs {
        sync_job_visual(
            &assets,
            &job_snapshots_by_entity,
            &mut commands,
            &job_queries,
            &spatial_queries,
            entity,
        );
    }
}

fn sync_job_visual(
    assets: &PlaceholderAssets,
    job_snapshots_by_entity: &HashMap<Entity, JobSnapshot>,
    commands: &mut Commands,
    job_queries: &JobReadModelQueries,
    spatial_queries: &PresentationSpatialQueries,
    entity: Entity,
) {
    let descriptor = job_snapshots_by_entity.extract_descriptor(entity, |snapshot| {
        let selection_target = selection_target(
            entity,
            JOB_VISUAL_FAMILY.definition.runtime.selection_priority,
        );
        let marker_position = job_queries.resolve_job_marker_position(spatial_queries, snapshot)?;
        job_visual_descriptor(
            snapshot.lifecycle,
            marker_position,
            assets,
            Some(selection_target),
        )
    });

    let Some(descriptor) = descriptor else {
        commands.entity(entity).insert(Visibility::Hidden);
        return;
    };
    apply_overlay_visual(&mut commands.entity(entity), "Job", descriptor);
}

fn job_visual_descriptor(
    lifecycle: JobLifecycle,
    position: Vec3,
    assets: &PlaceholderAssets,
    selection_target: Option<WorldSelectionPickTarget>,
) -> Option<OverlayVisualDescriptor> {
    match lifecycle {
        JobLifecycle::Open => Some(OverlayVisualDescriptor::new(
            "Open",
            assets.disk_mesh.clone(),
            assets.job_open_material.clone(),
            open_job_marker_transform(position),
            selection_target,
        )),
        JobLifecycle::Claimed => Some(OverlayVisualDescriptor::new(
            "Claimed",
            assets.sphere_mesh.clone(),
            assets.job_claimed_material.clone(),
            claimed_job_marker_transform(position),
            selection_target,
        )),
        JobLifecycle::Blocked | JobLifecycle::Suspended => Some(OverlayVisualDescriptor::new(
            "Problem",
            assets.disk_mesh.clone(),
            assets.job_problem_material.clone(),
            problem_job_marker_transform(position),
            selection_target,
        )),
        JobLifecycle::Completed | JobLifecycle::Cancelled => None,
    }
}

const fn open_job_marker_transform(position: Vec3) -> Transform {
    Transform::from_translation(Vec3::new(position.x, 0.08, position.z))
        .with_scale(Vec3::new(0.24, 1.0, 0.24))
}

const fn claimed_job_marker_transform(position: Vec3) -> Transform {
    Transform::from_translation(Vec3::new(position.x, 0.30, position.z))
        .with_scale(Vec3::splat(0.18))
}

const fn problem_job_marker_transform(position: Vec3) -> Transform {
    Transform::from_translation(Vec3::new(position.x, 0.08, position.z))
        .with_scale(Vec3::new(0.34, 1.0, 0.34))
}
