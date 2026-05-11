use super::super::animation::{
    CitizenPresentationState, WalkerAnimationState, walker_visual_motion_from_animation_state,
};
use super::*;
use crate::gameplay::ai::{InsideBuilding, LifeState, LivingMaturityStage};
use crate::gameplay::presentation::placeholder::WalkerVisualMotion;
use crate::gameplay::presentation::placeholder::{
    PlaceholderAssets, PlaceholderConfigs, PlaceholderVisualSpec, citizen_placeholder_visual_spec,
    wildlife_placeholder_visual_spec,
};
use crate::gameplay::presentation::support::{
    CITIZEN_INTERACTION_METADATA, WILDLIFE_INTERACTION_METADATA, wildlife_interaction_metadata,
};
use crate::gameplay::settlement::Citizen;
use crate::gameplay::world::Wildlife;

pub const CITIZEN_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::CITIZEN_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "Citizen",
            selection_priority: CITIZEN_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_citizen_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits()
                    | FamilyVisualResourceDependencies::CONFIGS.bits(),
            ),
            dependent_lanes: PresentationDirty::empty(),
        },
    },
    add_to_app: register_citizen_visual_family,
    #[cfg(test)]
    add_to_schedule: register_citizen_visual_family_schedule,
};

pub const WILDLIFE_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::WILDLIFE_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "Wildlife",
            selection_priority: WILDLIFE_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_wildlife_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits()
                    | FamilyVisualResourceDependencies::CONFIGS.bits()
                    | FamilyVisualResourceDependencies::WILDLIFE_REGISTRY.bits()
                    | FamilyVisualResourceDependencies::EXPLORATION_REVISIONS.bits()
                    | FamilyVisualResourceDependencies::EXPLORATION_DEBUG_VIEW.bits(),
            ),
            dependent_lanes: PresentationDirty::empty(),
        },
    },
    add_to_app: register_wildlife_visual_family,
    #[cfg(test)]
    add_to_schedule: register_wildlife_visual_family_schedule,
};

#[derive(SystemParam)]
pub struct CitizenEntityQueries<'w, 's> {
    citizens: Query<
        'w,
        's,
        (
            Option<&'static InsideBuilding>,
            &'static LifeState,
            Option<&'static CitizenPresentationState>,
            Option<&'static PhysicalPosition>,
            Option<&'static GridPosition>,
        ),
    >,
}

#[derive(SystemParam)]
pub struct WildlifeEntityQueries<'w, 's> {
    wildlife: Query<
        'w,
        's,
        (
            Option<&'static InsideBuilding>,
            &'static WildlifeSpeciesId,
            &'static LifeState,
            Option<&'static LivingMaturityStage>,
            Option<&'static WalkerAnimationState>,
            Option<&'static PhysicalPosition>,
            Option<&'static GridPosition>,
        ),
    >,
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    exploration_mode: Option<Res<'w, crate::gameplay::world::ExplorationPresentationMode>>,
}

fn register_citizen_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_citizen_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_citizen_visual_family_schedule(
    schedule: &mut Schedule,
    family: FamilyVisualDefinition,
) {
    schedule.add_systems(
        sync_citizen_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

fn register_wildlife_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_wildlife_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_wildlife_visual_family_schedule(
    schedule: &mut Schedule,
    family: FamilyVisualDefinition,
) {
    schedule.add_systems(
        sync_wildlife_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

fn sync_citizen_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    configs: Res<PlaceholderConfigs>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    citizens: Query<Entity, With<Citizen>>,
    queries: CitizenEntityQueries,
) {
    sync_mesh_family_visuals(
        &mut commands,
        &pieces_query,
        &citizens,
        &queries,
        CITIZEN_VISUAL_FAMILY.definition.runtime,
        |queries, entity| citizen_visual_spec(queries, entity, &assets, &configs),
        |_, _| pick_volume_target_from_metadata(CITIZEN_INTERACTION_METADATA),
    );
}

fn sync_wildlife_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    configs: Res<PlaceholderConfigs>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    wildlife_entities: Query<Entity, With<Wildlife>>,
    wildlife_registry: Res<WildlifeSpeciesRegistry>,
    queries: WildlifeEntityQueries,
) {
    sync_mesh_family_visuals(
        &mut commands,
        &pieces_query,
        &wildlife_entities,
        &queries,
        WILDLIFE_VISUAL_FAMILY.definition.runtime,
        |queries, entity| {
            wildlife_visual_spec(queries, entity, &wildlife_registry, &assets, &configs)
        },
        |queries, entity| {
            queries
                .wildlife
                .get(entity)
                .ok()
                .and_then(|(_, species, ..)| {
                    configs
                        .wildlife_presentation_profile(wildlife_registry.visual_family(*species))
                        .and_then(|profile| {
                            pick_volume_target_from_metadata(wildlife_interaction_metadata(profile))
                        })
                })
        },
    );
}

pub fn citizen_visual_spec(
    queries: &CitizenEntityQueries,
    entity: Entity,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Option<PlaceholderVisualSpec> {
    queries.citizens.extract_descriptor(
        entity,
        |(inside_building, life_state, presentation, physical_position, grid_position)| {
            if inside_building.is_some() {
                return None;
            }
            let motion = presentation.map(|state| state.motion).unwrap_or_default();
            citizen_placeholder_visual_spec(
                world_position_for_actor(physical_position, grid_position),
                *life_state,
                None,
                motion,
                assets,
                configs,
            )
        },
    )
}

pub fn wildlife_visual_spec(
    queries: &WildlifeEntityQueries,
    entity: Entity,
    wildlife_registry: &WildlifeSpeciesRegistry,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Option<PlaceholderVisualSpec> {
    let exploration = queries
        .exploration
        .as_deref()
        .map(crate::gameplay::world::WorldExplorationRead::from_state);
    let mode = queries
        .exploration_mode
        .as_deref()
        .copied()
        .unwrap_or_default();
    queries.wildlife.extract_descriptor(
        entity,
        |(
            inside_building,
            species,
            life_state,
            maturity_stage,
            animation_state,
            physical_position,
            grid_position,
        )| {
            if inside_building.is_some() {
                return None;
            }
            let is_visible = exploration.is_none_or(|exploration| {
                grid_position
                    .is_none_or(|position| exploration.dynamic_entity_is_visible(*position))
            });
            if !is_visible
                && matches!(
                    mode,
                    crate::gameplay::world::ExplorationPresentationMode::Normal
                )
            {
                return None;
            }
            let mut spec = wildlife_placeholder_visual_spec(
                world_position_for_actor(physical_position, grid_position),
                *species,
                *life_state,
                maturity_stage
                    .copied()
                    .unwrap_or(LivingMaturityStage::Adult),
                walker_visual_motion_for_entity(animation_state),
                wildlife_registry,
                configs,
                assets,
            )?;
            if !is_visible
                && matches!(
                    mode,
                    crate::gameplay::world::ExplorationPresentationMode::DebugFullVision
                )
            {
                super::apply_debug_ghost_material(&mut spec, assets.debug_ghost_material.clone());
            }
            Some(spec)
        },
    )
}

fn world_position_for_actor(
    physical_position: Option<&PhysicalPosition>,
    grid_position: Option<&GridPosition>,
) -> Vec2 {
    physical_position
        .map(|position| position.0)
        .or_else(|| grid_position.copied().map(grid_to_vec2))
        .unwrap_or(Vec2::ZERO)
}

fn walker_visual_motion_for_entity(
    animation_state: Option<&WalkerAnimationState>,
) -> WalkerVisualMotion {
    walker_visual_motion_from_animation_state(
        animation_state
            .copied()
            .unwrap_or_else(WalkerAnimationState::default),
    )
}

#[cfg(test)]
mod tests;
