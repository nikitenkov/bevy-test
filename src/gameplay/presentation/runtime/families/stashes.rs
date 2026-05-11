use super::*;
use crate::gameplay::presentation::placeholder::{
    PlaceholderAssets, starter_stash_placeholder_visual_spec,
};
use crate::gameplay::presentation::support::STARTER_STASH_INTERACTION_METADATA;
use crate::gameplay::settlement::StarterStash;

pub const STARTER_STASH_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::STARTER_STASH_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "StarterStash",
            selection_priority: STARTER_STASH_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_starter_stash_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits(),
            ),
            dependent_lanes: PresentationDirty::empty(),
        },
    },
    add_to_app: register_starter_stash_visual_family,
    #[cfg(test)]
    add_to_schedule: register_starter_stash_visual_family_schedule,
};

#[derive(SystemParam)]
pub struct StarterStashEntityQueries<'w, 's> {
    stashes: Query<'w, 's, &'static GridPosition, With<StarterStash>>,
}

fn register_starter_stash_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_starter_stash_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_starter_stash_visual_family_schedule(
    schedule: &mut Schedule,
    family: FamilyVisualDefinition,
) {
    schedule.add_systems(
        sync_starter_stash_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

fn sync_starter_stash_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    stash_entities: Query<Entity, With<StarterStash>>,
    queries: StarterStashEntityQueries,
) {
    sync_landmark_family_visuals(
        &mut commands,
        &pieces_query,
        &stash_entities,
        &queries,
        STARTER_STASH_VISUAL_FAMILY.definition.runtime,
        None,
        |queries, entity| starter_stash_visual_spec(queries, entity, &assets),
    );
}

pub fn starter_stash_visual_spec(
    queries: &StarterStashEntityQueries,
    entity: Entity,
    assets: &PlaceholderAssets,
) -> Option<PlaceholderVisualSpec> {
    starter_stash_placeholder_visual_spec(*queries.stashes.get(entity).ok()?, assets)
}

#[cfg(test)]
mod tests;
