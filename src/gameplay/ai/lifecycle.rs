use super::{
    AI_INTENTIONS_METRIC_GROUP, AiProfileIdentity, FaunaAgent, FaunaDangerMemory, InsideBuilding,
    LifeState, LivingAgent, NeedProfile, NeedProfiles, Needs, PhysicalPosition,
    PreviousPhysicalPosition, ai_perf_scope, record_ai_perf_counter, reserved_as_hunt_target,
};
use crate::gameplay::testing::performance::AppPerformanceCollector;
use crate::gameplay::world::GameTickContext;
use crate::gameplay::{catalog, economy, settlement, threats, world};
use crate::prelude::*;

#[derive(SystemParam)]
pub struct NeedTickParams<'w> {
    tick: GameTickContext<'w>,
    profiles: Res<'w, NeedProfiles>,
}

impl NeedTickParams<'_> {
    pub fn game_hours(&self) -> f32 {
        self.tick.game_hours()
    }

    pub fn profile_for(&self, identity: AiProfileIdentity) -> &NeedProfile {
        self.profiles
            .get_explicit(identity.need_profile())
            .unwrap_or_else(|| {
                panic!(
                    "missing need profile for AI profile identity {:#x}",
                    identity.need_profile().raw()
                )
            })
    }
}

pub fn validate_living_agent_profile_identities(
    missing_identities: Query<
        (Entity, Option<&Name>),
        (With<LivingAgent>, Without<AiProfileIdentity>),
    >,
    identities: Query<(Entity, &AiProfileIdentity, Option<&Name>), With<LivingAgent>>,
    profiles: Res<NeedProfiles>,
) {
    let mut violations = Vec::new();

    for (entity, name) in &missing_identities {
        violations.push(format!(
            "living agent {} is missing AiProfileIdentity",
            describe_identity_entity(entity, name)
        ));
    }

    for (entity, identity, name) in &identities {
        if !profiles.contains(identity.need_profile()) {
            violations.push(format!(
                "living agent {} references unknown AI need profile {:#x}",
                describe_identity_entity(entity, name),
                identity.need_profile().raw()
            ));
        }
    }

    if !violations.is_empty() {
        panic!(
            "AI profile identity validation failed:\n{}",
            violations.join("\n")
        );
    }
}

fn describe_identity_entity(entity: Entity, name: Option<&Name>) -> String {
    if let Some(name) = name {
        format!("{entity:?} ({})", name.as_str())
    } else {
        format!("{entity:?}")
    }
}

pub fn initialize_living_agent_positions(
    navigation: Query<&world::NavigationGrid, With<world::WorldMap>>,
    mut agents: Query<
        (
            &mut world::GridPosition,
            &mut PhysicalPosition,
            &mut PreviousPhysicalPosition,
            Has<InsideBuilding>,
        ),
        (
            With<LivingAgent>,
            Or<(Added<LivingAgent>, Added<world::GridPosition>)>,
        ),
    >,
) {
    let Ok(navigation) = navigation.single() else {
        return;
    };

    for (mut grid_position, mut position, mut previous_position, inside_building) in &mut agents {
        let resolved_cell =
            normalize_living_agent_start_cell(navigation, *grid_position, inside_building);
        *grid_position = resolved_cell;

        let world_position = navigation.cell_center(resolved_cell);
        position.0 = world_position;
        previous_position.0 = world_position;
    }
}

fn normalize_living_agent_start_cell(
    navigation: &world::NavigationGrid,
    grid_position: world::GridPosition,
    inside_building: bool,
) -> world::GridPosition {
    if inside_building || navigation.is_walkable(grid_position) {
        return grid_position;
    }

    nearest_walkable_start_cell(navigation, grid_position).unwrap_or(grid_position)
}

fn nearest_walkable_start_cell(
    navigation: &world::NavigationGrid,
    start: world::GridPosition,
) -> Option<world::GridPosition> {
    let dimensions = navigation.dimensions();
    let max_x = i32::try_from(dimensions.x)
        .unwrap_or_default()
        .saturating_sub(1);
    let max_y = i32::try_from(dimensions.y)
        .unwrap_or_default()
        .saturating_sub(1);
    let max_radius = [
        world::GridPosition::new(0, 0),
        world::GridPosition::new(max_x, 0),
        world::GridPosition::new(0, max_y),
        world::GridPosition::new(max_x, max_y),
    ]
    .into_iter()
    .map(|corner| {
        start
            .0
            .x
            .abs_diff(corner.0.x)
            .max(start.0.y.abs_diff(corner.0.y))
    })
    .max()
    .unwrap_or_default();

    for radius in 1..=max_radius {
        let radius = i32::try_from(radius).unwrap_or_default();
        let mut best = None;

        for y in start.0.y - radius..=start.0.y + radius {
            for x in start.0.x - radius..=start.0.x + radius {
                let cell = world::GridPosition::new(x, y);
                let chebyshev = x.abs_diff(start.0.x).max(y.abs_diff(start.0.y));
                if chebyshev != radius as u32 || !navigation.is_walkable(cell) {
                    continue;
                }

                let sort_key = (cell.manhattan_distance(start), cell.0.y, cell.0.x);
                if best
                    .as_ref()
                    .is_none_or(|(best_key, _)| sort_key < *best_key)
                {
                    best = Some((sort_key, cell));
                }
            }
        }

        if let Some((_, cell)) = best {
            return Some(cell);
        }
    }

    None
}

pub fn advance_living_agent_needs(
    params: NeedTickParams,
    mut agents: Query<(&AiProfileIdentity, &LifeState, &mut Needs), With<LivingAgent>>,
) {
    let game_hours = params.game_hours();
    for (identity, life_state, mut needs) in &mut agents {
        if *life_state != LifeState::Alive {
            continue;
        }

        let profile = params.profile_for(*identity);
        needs.ensure_from_profile(profile);

        for (need, per_need) in profile.iter() {
            needs
                .get_mut(need)
                .increase(per_need.gain_per_hour * game_hours);
        }
    }
}

pub fn apply_critical_need_health_pressure(
    params: NeedTickParams,
    mut agents: Query<
        (&AiProfileIdentity, &LifeState, &Needs, &mut threats::Health),
        With<LivingAgent>,
    >,
) {
    let game_hours = params.game_hours();
    for (identity, life_state, needs, mut health) in &mut agents {
        if *life_state != LifeState::Alive {
            continue;
        }

        let profile = params.profile_for(*identity);
        for (need, per_need) in profile.iter() {
            let Some(state) = needs.maybe_get(need) else {
                continue;
            };
            if state.current >= state.max {
                health.current = per_need
                    .damage_per_hour
                    .mul_add(-game_hours, health.current)
                    .max(0.0);
            }
        }
    }
}

pub fn age_fresh_carcass_danger_markers(
    mut commands: Commands,
    carcasses: Query<(Entity, &world::FreshCarcassDanger), With<world::Carcass>>,
) {
    for (entity, marker) in &carcasses {
        if let Some(next) = marker.tick() {
            commands.entity(entity).insert(next);
        } else {
            commands
                .entity(entity)
                .remove::<world::FreshCarcassDanger>();
        }
    }
}

#[derive(SystemParam)]
pub struct FaunaDangerWorldQueries<'w, 's> {
    pub navigation: Query<'w, 's, &'static world::NavigationGrid, With<world::WorldMap>>,
    pub spatial_index: Res<'w, world::SpatialIndex>,
    pub reservations: Query<
        'w,
        's,
        (
            &'static economy::Reservation,
            &'static economy::ReservationState,
        ),
        With<economy::ResourceReservation>,
    >,
    pub fauna: Query<
        'w,
        's,
        (
            Entity,
            &'static LifeState,
            Option<&'static PhysicalPosition>,
            Option<&'static world::GridPosition>,
            Option<&'static economy::TargetedByReservations>,
            Option<&'static FaunaDangerMemory>,
        ),
        With<FaunaAgent>,
    >,
    pub citizens: Query<
        'w,
        's,
        (
            Entity,
            &'static LifeState,
            Option<&'static PhysicalPosition>,
            Option<&'static world::GridPosition>,
            Option<&'static economy::Inventory>,
        ),
        With<settlement::Citizen>,
    >,
    pub carcasses: Query<
        'w,
        's,
        (
            Entity,
            &'static world::GridPosition,
            &'static world::FreshCarcassDanger,
        ),
        With<world::Carcass>,
    >,
}

pub fn refresh_fauna_danger_memory(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    economy_policy: Option<Res<catalog::EconomyPolicy>>,
    world: FaunaDangerWorldQueries,
) {
    const HUNTER_DANGER_RADIUS: u32 = 4;
    const CARCASS_DANGER_RADIUS: u32 = 3;

    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "refresh_fauna_danger_memory",
    );

    let Ok(navigation) = world.navigation.single() else {
        return;
    };
    let Some(economy_policy) = economy_policy else {
        return;
    };
    let hunting_tool =
        economy_policy.expect_resource(catalog::economy_policy_selectors::HUNTING_TOOL);

    let armed_hunters: HashMap<Entity, world::GridPosition> = world
        .citizens
        .iter()
        .filter(|(_, life_state, ..)| **life_state == LifeState::Alive)
        .filter_map(|(entity, _life_state, physical, grid, inventory)| {
            let inventory = inventory?;
            if inventory.amount(hunting_tool) == 0 {
                return None;
            }

            super::planning::world_cell_from_components(
                navigation,
                physical.copied(),
                grid.copied(),
            )
            .map(|pos| (entity, pos))
        })
        .collect();
    let fresh_carcasses: HashMap<Entity, world::GridPosition> = world
        .carcasses
        .iter()
        .map(|(entity, position, _marker)| (entity, *position))
        .collect();

    let mut fauna_total = 0u64;
    let mut nearby_entities_total = 0u64;
    let mut danger_memory_changes_total = 0u64;

    for (fauna, life_state, physical, grid, targeted_by, current_memory) in &world.fauna {
        fauna_total = fauna_total.saturating_add(1);
        if *life_state != LifeState::Alive {
            if current_memory.is_some() {
                commands.entity(fauna).remove::<FaunaDangerMemory>();
                danger_memory_changes_total = danger_memory_changes_total.saturating_add(1);
            }
            continue;
        }

        let Some(current_cell) = super::planning::world_cell_from_components(
            navigation,
            physical.copied(),
            grid.copied(),
        ) else {
            continue;
        };

        let reserved_as_hunt_target = reserved_as_hunt_target(targeted_by, &world.reservations);

        let next_memory = if reserved_as_hunt_target {
            None
        } else {
            let max_radius = HUNTER_DANGER_RADIUS.max(CARCASS_DANGER_RADIUS);
            let nearby_entities: Vec<_> = world
                .spatial_index
                .query_range(current_cell.coords(), max_radius)
                .collect();
            nearby_entities_total = nearby_entities_total
                .saturating_add(u64::try_from(nearby_entities.len()).unwrap_or_default());

            let nearby_hunters = nearby_entities
                .iter()
                .filter_map(|entity| armed_hunters.get(entity).copied());
            let nearby_carcasses = nearby_entities
                .iter()
                .filter_map(|entity| fresh_carcasses.get(entity).copied());

            super::planning::nearest_fauna_danger_source(
                current_cell,
                nearby_hunters,
                HUNTER_DANGER_RADIUS,
                nearby_carcasses,
                CARCASS_DANGER_RADIUS,
            )
            .map(FaunaDangerMemory::refreshed)
            .or_else(|| current_memory.and_then(|memory| memory.tick()))
        };

        match next_memory {
            Some(memory) => {
                if current_memory.copied() != Some(memory) {
                    commands.entity(fauna).insert(memory);
                    danger_memory_changes_total = danger_memory_changes_total.saturating_add(1);
                }
            }
            None => {
                if current_memory.is_some() {
                    commands.entity(fauna).remove::<FaunaDangerMemory>();
                    danger_memory_changes_total = danger_memory_changes_total.saturating_add(1);
                }
            }
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "fauna_danger_refreshes_total",
        fauna_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "fauna_danger_nearby_entities_total",
        nearby_entities_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "fauna_danger_memory_changes_total",
        danger_memory_changes_total,
    );
}
