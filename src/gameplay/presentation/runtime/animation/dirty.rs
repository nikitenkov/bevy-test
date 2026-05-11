use crate::gameplay::ai::{
    LifeState, MoveToTarget, NavigationRoute, PhysicalPosition, PreviousPhysicalPosition,
};
use crate::gameplay::economy::Inventory;
use crate::gameplay::settlement::Citizen;
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

use super::super::dirty::PresentationDirty;
use super::super::invalidation::PresentationRemovalDirty;
use super::state::{
    CitizenAnimationContext, CitizenAnimationState, WalkerAnimationState, WalkerPresentation,
};

type ChangedWalkerAnimationInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<WalkerPresentation>,
        Or<(
            Added<WalkerPresentation>,
            Changed<PhysicalPosition>,
            Changed<PreviousPhysicalPosition>,
            Changed<GridPosition>,
            Changed<LifeState>,
            Changed<MoveToTarget>,
            Changed<NavigationRoute>,
        )>,
    ),
>;

type ChangedCitizenAnimationInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Citizen>,
        Or<(
            Added<Citizen>,
            Changed<LifeState>,
            Changed<CitizenAnimationContext>,
            Changed<Inventory>,
        )>,
    ),
>;

#[derive(SystemParam)]
pub struct AnimationSyncDirtyQueries<'w, 's> {
    changed_walkers: ChangedWalkerAnimationInputs<'w, 's>,
    changed_citizens: ChangedCitizenAnimationInputs<'w, 's>,
    changed_walker_states: Query<'w, 's, Entity, Changed<WalkerAnimationState>>,
    changed_citizen_states: Query<'w, 's, Entity, Changed<CitizenAnimationState>>,
}

pub fn refresh_animation_sync_dirty(
    time: Res<Time<Virtual>>,
    queries: AnimationSyncDirtyQueries,
    mut removal_dirty: ResMut<PresentationRemovalDirty>,
    mut dirty: ResMut<PresentationDirty>,
) {
    dirty.remove(
        PresentationDirty::WALKER_ANIMATION
            | PresentationDirty::CITIZEN_ANIMATION
            | PresentationDirty::CITIZEN_PRESENTATION,
    );

    if time.is_paused() {
        return;
    }

    let removed_lanes = removal_dirty.take(
        PresentationDirty::WALKER_ANIMATION
            | PresentationDirty::CITIZEN_ANIMATION
            | PresentationDirty::CITIZEN_PRESENTATION,
    );

    let walker = !queries.changed_walkers.is_empty()
        || removed_lanes.contains(PresentationDirty::WALKER_ANIMATION);

    let citizen = walker
        || !queries.changed_citizens.is_empty()
        || !queries.changed_walker_states.is_empty()
        || removed_lanes.contains(PresentationDirty::CITIZEN_ANIMATION);

    let citizen_presentation = citizen
        || !queries.changed_walker_states.is_empty()
        || !queries.changed_citizen_states.is_empty()
        || removed_lanes.contains(PresentationDirty::CITIZEN_PRESENTATION);

    let mut lanes = PresentationDirty::empty();
    if walker {
        lanes.insert(PresentationDirty::WALKER_ANIMATION);
    }
    if citizen {
        lanes.insert(PresentationDirty::CITIZEN_ANIMATION);
    }
    if citizen_presentation {
        lanes.insert(PresentationDirty::CITIZEN_PRESENTATION);
    }
    dirty.insert(lanes);
}

pub fn should_sync_walker_animation_states(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::WALKER_ANIMATION)
}

pub fn should_sync_citizen_animation_states(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::CITIZEN_ANIMATION)
}

pub fn should_sync_citizen_presentation_states(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::CITIZEN_PRESENTATION)
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::ai::{LifeState, PhysicalPosition, PreviousPhysicalPosition};
    use crate::gameplay::presentation::runtime::animation::state::{
        CitizenAnimationContext, CitizenAnimationIntent, CitizenAnimationState,
        WalkerAnimationState, WalkerPresentation,
    };
    use crate::gameplay::presentation::runtime::dirty::PresentationDirty;
    use crate::gameplay::presentation::runtime::invalidation::{
        PresentationRemovalDirty, register_presentation_invalidation_observers_for_test,
    };

    #[test]
    fn animation_sync_dirty_skips_steady_state_frames_after_priming() {
        let mut world = World::new();
        world.insert_resource(Time::<Virtual>::default());
        world.insert_resource(PresentationDirty::default());
        world.insert_resource(PresentationRemovalDirty::default());
        register_presentation_invalidation_observers_for_test(&mut world);
        world.spawn((
            WalkerPresentation,
            LifeState::Alive,
            PhysicalPosition(Vec2::new(1.0, 2.0)),
            PreviousPhysicalPosition(Vec2::new(1.0, 2.0)),
        ));
        world.spawn((
            crate::gameplay::settlement::Citizen,
            LifeState::Alive,
            CitizenAnimationContext::default(),
            crate::gameplay::economy::Inventory::default(),
            WalkerAnimationState::default(),
            CitizenAnimationState::default(),
        ));
        let mut state = SystemState::<(
            Res<Time<Virtual>>,
            AnimationSyncDirtyQueries,
            ResMut<PresentationRemovalDirty>,
            ResMut<PresentationDirty>,
        )>::new(&mut world);

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);
        world.clear_trackers();

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::default()
        );
    }

    #[test]
    fn animation_sync_dirty_marks_only_affected_subphases() {
        let mut world = World::new();
        world.insert_resource(Time::<Virtual>::default());
        world.insert_resource(PresentationDirty::default());
        world.insert_resource(PresentationRemovalDirty::default());
        register_presentation_invalidation_observers_for_test(&mut world);
        let walker = world
            .spawn((
                WalkerPresentation,
                LifeState::Alive,
                PhysicalPosition(Vec2::new(1.0, 2.0)),
                PreviousPhysicalPosition(Vec2::new(1.0, 2.0)),
            ))
            .id();
        let citizen = world
            .spawn((
                crate::gameplay::settlement::Citizen,
                LifeState::Alive,
                CitizenAnimationContext::default(),
                crate::gameplay::economy::Inventory::default(),
                WalkerAnimationState::default(),
                CitizenAnimationState::default(),
            ))
            .id();
        let mut state = SystemState::<(
            Res<Time<Virtual>>,
            AnimationSyncDirtyQueries,
            ResMut<PresentationRemovalDirty>,
            ResMut<PresentationDirty>,
        )>::new(&mut world);

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);
        world.clear_trackers();

        world
            .entity_mut(walker)
            .insert(PhysicalPosition(Vec2::new(2.0, 2.0)));

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::WALKER_ANIMATION
                | PresentationDirty::CITIZEN_ANIMATION
                | PresentationDirty::CITIZEN_PRESENTATION
        );

        world.clear_trackers();
        world
            .entity_mut(citizen)
            .insert(CitizenAnimationContext { working: true });

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::CITIZEN_ANIMATION | PresentationDirty::CITIZEN_PRESENTATION
        );

        world.clear_trackers();
        world.entity_mut(citizen).insert(CitizenAnimationState {
            activity: CitizenAnimationIntent::Work,
            activity_phase: 0.5,
            carry_blend: 0.0,
            work_blend: 1.0,
            death_blend: 0.0,
        });

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::CITIZEN_PRESENTATION
        );
    }

    #[test]
    fn removing_walker_position_marks_animation_dirty_lanes() {
        let mut world = World::new();
        world.insert_resource(Time::<Virtual>::default());
        world.insert_resource(PresentationDirty::default());
        world.insert_resource(PresentationRemovalDirty::default());
        register_presentation_invalidation_observers_for_test(&mut world);
        let walker = world
            .spawn((
                WalkerPresentation,
                LifeState::Alive,
                PhysicalPosition(Vec2::new(1.0, 2.0)),
                PreviousPhysicalPosition(Vec2::new(1.0, 2.0)),
            ))
            .id();
        let mut state = SystemState::<(
            Res<Time<Virtual>>,
            AnimationSyncDirtyQueries,
            ResMut<PresentationRemovalDirty>,
            ResMut<PresentationDirty>,
        )>::new(&mut world);

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);
        world.clear_trackers();
        world.insert_resource(PresentationDirty::default());

        world.entity_mut(walker).remove::<PhysicalPosition>();

        {
            let (time, queries, removal_dirty, dirty) = state.get_mut(&mut world);
            refresh_animation_sync_dirty(time, queries, removal_dirty, dirty);
        }
        state.apply(&mut world);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::WALKER_ANIMATION
                | PresentationDirty::CITIZEN_ANIMATION
                | PresentationDirty::CITIZEN_PRESENTATION
        );
    }
}
