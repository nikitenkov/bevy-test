use crate::gameplay::ai::{
    CurrentIntention, LifeState, MoveToTarget, NavigationRoute, PhysicalPosition,
    PreviousPhysicalPosition,
};
use crate::gameplay::economy::Inventory;
use crate::gameplay::settlement::Citizen;
use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, PerformanceCollector,
};
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

use super::super::super::support::grid_to_vec2;
use super::math::{derive_citizen_animation_state, derive_walker_animation_state};
use super::state::{
    CitizenAnimationContext, CitizenAnimationInputs, CitizenAnimationState,
    CitizenPresentationState, WalkerAnimationInputs, WalkerAnimationState, WalkerPresentation,
    citizen_visual_motion_from_animation_states,
};

/// Query components needed to sync walker animation states.
type WalkerAnimationQuery<'a, 'b> = Query<
    'a,
    'b,
    (
        Entity,
        Option<&'static PhysicalPosition>,
        Option<&'static PreviousPhysicalPosition>,
        Option<&'static GridPosition>,
        &'static LifeState,
        Option<&'static MoveToTarget>,
        Option<&'static NavigationRoute>,
        Option<&'static mut WalkerAnimationState>,
    ),
    With<WalkerPresentation>,
>;

/// Query components needed to sync citizen animation states.
type CitizenAnimationQuery<'a, 'b> = Query<
    'a,
    'b,
    (
        Entity,
        &'static LifeState,
        &'static CitizenAnimationContext,
        Option<&'static Inventory>,
        Option<&'static mut CitizenAnimationState>,
        Option<&'static WalkerAnimationState>,
    ),
    With<Citizen>,
>;

fn animation_sync_perf_scope(
    perf_collector: Option<&PerformanceCollector>,
    name: &'static str,
) -> PerfTimingScope {
    PerfTimingScope::start_with_collector(perf_collector, "PresentationAnimationSync", name)
}

/// Observer: fires whenever `CurrentIntention` is inserted (or replaced) on a citizen.
/// Updates the citizen's `CitizenAnimationContext` so the per-frame animation system no longer
/// needs to poll `CurrentIntention` to decide whether to play the work animation.
pub fn on_insert_citizen_intention(
    trigger: On<Insert, CurrentIntention>,
    mut query: Query<(&CurrentIntention, &mut CitizenAnimationContext), With<Citizen>>,
) {
    let Ok((intention, mut ctx)) = query.get_mut(trigger.entity) else {
        return;
    };
    ctx.working = matches!(intention, CurrentIntention::ExecuteSettlementJob(_));
}

pub fn sync_walker_animation_states(
    time: Res<Time<Virtual>>,
    mut query: WalkerAnimationQuery,
    mut commands: Commands,
) {
    if time.is_paused() {
        return;
    }
    let delta_secs = time.delta_secs();

    for (
        entity,
        physical_position,
        previous_physical_position,
        grid_position,
        life_state,
        move_target,
        navigation_route,
        mut existing_state,
    ) in &mut query
    {
        let current_position = match physical_position {
            Some(p) => p.0,
            None => match grid_position {
                Some(gp) => grid_to_vec2(*gp),
                None => continue,
            },
        };
        let previous_position = previous_physical_position
            .map(|p| p.0)
            .or_else(|| grid_position.copied().map(grid_to_vec2))
            .unwrap_or(current_position);

        let inputs = WalkerAnimationInputs {
            current_position,
            previous_position,
            life_state: *life_state,
            has_move_target: move_target.is_some(),
            has_navigation_route: navigation_route.is_some(),
        };

        let new_state =
            derive_walker_animation_state(existing_state.as_deref().copied(), inputs, delta_secs);
        if let Some(existing) = existing_state.as_mut() {
            existing.set_if_neq(new_state);
        } else {
            commands.entity(entity).insert(new_state);
        }
    }
}

pub fn sync_citizen_animation_states(
    time: Res<Time<Virtual>>,
    mut query: CitizenAnimationQuery,
    mut commands: Commands,
) {
    if time.is_paused() {
        return;
    }
    let delta_secs = time.delta_secs();

    for (entity, life_state, context, inventory, mut existing_state, walker_state) in &mut query {
        let inputs = CitizenAnimationInputs {
            life_state: *life_state,
            working_context: context.working,
            carrying_inventory: inventory.is_some_and(|i| !i.is_empty()),
        };

        let locomotion = walker_state.map(|w| w.locomotion).unwrap_or_default();
        let new_state = derive_citizen_animation_state(
            existing_state.as_deref().copied(),
            inputs,
            locomotion,
            delta_secs,
        );
        if let Some(existing) = existing_state.as_mut() {
            existing.set_if_neq(new_state);
        } else {
            commands.entity(entity).insert(new_state);
        }
    }
}

pub fn sync_citizen_presentation_states(
    mut commands: Commands,
    mut query: Query<
        (
            Entity,
            &WalkerAnimationState,
            &CitizenAnimationState,
            Option<Mut<CitizenPresentationState>>,
        ),
        Or<(
            Changed<WalkerAnimationState>,
            Changed<CitizenAnimationState>,
        )>,
    >,
) {
    for (entity, walker, citizen, mut existing) in &mut query {
        let new_state = CitizenPresentationState {
            motion: citizen_visual_motion_from_animation_states(*walker, *citizen),
        };
        if let Some(existing) = existing.as_mut() {
            existing.set_if_neq(new_state);
        } else {
            commands.entity(entity).insert(new_state);
        }
    }
}

pub fn timed_sync_walker_animation_states(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    time: Res<Time<Virtual>>,
    query: WalkerAnimationQuery,
    commands: Commands,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = animation_sync_perf_scope(perf_collector, "sync_walker_animation_states");
    sync_walker_animation_states(time, query, commands);
}

pub fn timed_sync_citizen_animation_states(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    time: Res<Time<Virtual>>,
    query: CitizenAnimationQuery,
    commands: Commands,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = animation_sync_perf_scope(perf_collector, "sync_citizen_animation_states");
    sync_citizen_animation_states(time, query, commands);
}

pub fn timed_sync_citizen_presentation_states(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    commands: Commands,
    query: Query<
        (
            Entity,
            &WalkerAnimationState,
            &CitizenAnimationState,
            Option<Mut<CitizenPresentationState>>,
        ),
        Or<(
            Changed<WalkerAnimationState>,
            Changed<CitizenAnimationState>,
        )>,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = animation_sync_perf_scope(perf_collector, "sync_citizen_presentation_states");
    sync_citizen_presentation_states(commands, query);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::gameplay::ai::{PhysicalPosition, PreviousPhysicalPosition};
    use crate::gameplay::presentation::runtime::animation::state::{
        CitizenAnimationIntent, CitizenAnimationState, CitizenPresentationState,
        WalkerAnimationState, WalkerLocomotionState,
    };
    use crate::gameplay::world::Wildlife;

    #[test]
    fn sync_walker_animation_states_updates_wildlife_entities() {
        let mut world = World::new();
        let mut time = Time::<Virtual>::default();
        time.advance_by(Duration::from_secs_f32(0.1));
        world.insert_resource(time);
        world.spawn((
            Wildlife,
            PhysicalPosition(Vec2::new(5.0, 4.0)),
            PreviousPhysicalPosition(Vec2::new(4.0, 4.0)),
        ));

        let mut system_state: SystemState<(Res<Time<Virtual>>, WalkerAnimationQuery, Commands)> =
            SystemState::new(&mut world);

        let (time_res, query, commands) = system_state.get_mut(&mut world);

        sync_walker_animation_states(time_res, query, commands);

        system_state.apply(&mut world);

        let wildlife = world
            .query_filtered::<Entity, With<Wildlife>>()
            .iter(&world)
            .next()
            .unwrap();
        let state = world
            .get::<WalkerAnimationState>(wildlife)
            .copied()
            .unwrap();
        assert_eq!(state.locomotion, WalkerLocomotionState::Moving);
        assert_eq!(state.facing, Vec2::X);
        assert!(state.root_yaw > 0.0);
    }

    #[test]
    fn sync_citizen_presentation_states_composes_walker_and_citizen_states() {
        let mut world = World::new();
        let entity = world
            .spawn((
                WalkerAnimationState {
                    facing: Vec2::X,
                    root_yaw: 1.25,
                    locomotion: WalkerLocomotionState::Moving,
                    gait_phase: 2.5,
                    locomotion_blend: 0.6,
                },
                CitizenAnimationState {
                    activity: CitizenAnimationIntent::Work,
                    activity_phase: 0.75,
                    carry_blend: 0.0,
                    work_blend: 1.0,
                    death_blend: 0.0,
                },
            ))
            .id();

        let mut system_state: SystemState<(
            Commands,
            Query<
                (
                    Entity,
                    &WalkerAnimationState,
                    &CitizenAnimationState,
                    Option<Mut<CitizenPresentationState>>,
                ),
                Or<(
                    Changed<WalkerAnimationState>,
                    Changed<CitizenAnimationState>,
                )>,
            >,
        )> = SystemState::new(&mut world);
        let (commands, query) = system_state.get_mut(&mut world);
        sync_citizen_presentation_states(commands, query);
        system_state.apply(&mut world);

        let state = world
            .get::<CitizenPresentationState>(entity)
            .copied()
            .unwrap();
        assert!((state.motion.locomotion.root_yaw - 1.25).abs() < f32::EPSILON);
        assert!((state.motion.locomotion.locomotion_blend - 0.6).abs() < f32::EPSILON);
        assert!((state.motion.locomotion.gait_phase - 2.5).abs() < f32::EPSILON);
        assert!((state.motion.activity.work_blend - 1.0).abs() < f32::EPSILON);
        assert!((state.motion.activity.activity_phase - 0.75).abs() < f32::EPSILON);
    }
}
