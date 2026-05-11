use super::super::{
    AuthoredRenewalSpec, EconomyTickContext, NodeCatalog, ResourceNodeRenewal, ResourceNodeStock,
};
use crate::gameplay::world::{
    FaunaHabitat, ForestLifecycleStage, ForestStandRecoveryProfile, ForestStandRecoveryState,
    GameTime, GameTimeDuration, GridPosition, GridRect, HarvestFacet, NavigationGrid,
    PendingWholeNodeRespawn, ResourceNode, Wildlife, WorldMap,
    bootstrap::ForestStandRegenerationBias,
    runtime::{ResourceNodeSpawnOptions, spawn_forest_sapling, spawn_resource_node_with_stage},
};
use crate::prelude::*;

const MAX_WILDLIFE_BROWSE_PRESSURE: u32 = 3;
const WILDLIFE_BROWSE_SLOWDOWN_DIVISOR: u64 = 4;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingWholeNodeRegrowthProgress {
    ready: u32,
}

impl PendingWholeNodeRegrowthProgress {
    pub const fn new(ready: u32) -> Self {
        Self { ready }
    }

    pub const fn ready(self) -> u32 {
        self.ready
    }

    pub const fn set_ready(&mut self, ready: u32) {
        self.ready = ready;
    }
}

#[derive(SystemParam)]
pub struct WildlifeBrowseSources<'w, 's> {
    wildlife: Query<
        'w,
        's,
        (
            &'static FaunaHabitat,
            &'static crate::gameplay::ai::LifeState,
        ),
        With<Wildlife>,
    >,
}

impl WildlifeBrowseSources<'_, '_> {
    fn live_habitats(&self) -> Vec<GridRect> {
        self.wildlife
            .iter()
            .filter_map(|(habitat, life_state)| {
                (*life_state == crate::gameplay::ai::LifeState::Alive).then_some(habitat.0)
            })
            .collect()
    }
}

#[derive(SystemParam)]
pub struct ForestRecoveryMapContext<'w, 's> {
    map_entities: Query<'w, 's, Entity, With<WorldMap>>,
    navigation_grids: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
}

impl ForestRecoveryMapContext<'_, '_> {
    fn map_entity(&self) -> Option<Entity> {
        self.map_entities.iter().next()
    }

    fn navigation(&self) -> Option<&NavigationGrid> {
        self.navigation_grids.iter().next()
    }
}

pub fn regrow_renewable_resource_nodes(
    tick: EconomyTickContext,
    mut nodes: Query<(&mut ResourceNodeStock, &mut ResourceNodeRenewal), With<HarvestFacet>>,
) {
    let current_time = tick.current_time();
    let current_tick_delta = tick.game_time_delta();
    for (mut stock, mut renewal) in &mut nodes {
        let (updated_renewal, updated_remaining) =
            renewal.regrow_outcome(current_time, current_tick_delta, stock.remaining());
        *renewal = updated_renewal;
        stock.set_remaining(updated_remaining);
    }
}

pub fn regrow_pending_whole_node_regrowth(
    tick: EconomyTickContext,
    mut pending_nodes: Query<
        (
            &mut PendingWholeNodeRespawn,
            &mut PendingWholeNodeRegrowthProgress,
            &mut ResourceNodeRenewal,
        ),
        With<PendingWholeNodeRespawn>,
    >,
) {
    let current_time = tick.current_time();
    let current_tick_delta = tick.game_time_delta();
    for (mut pending, mut progress, mut renewal) in &mut pending_nodes {
        let (updated_renewal, updated_remaining) =
            renewal.regrow_outcome(current_time, current_tick_delta, progress.ready());
        *renewal = updated_renewal;
        progress.set_ready(updated_remaining);
        pending.set_due_time(next_pending_due_time(
            *renewal,
            current_time,
            progress.ready(),
        ));
    }
}

pub fn spawn_pending_whole_node_regrowth(
    world: &mut World,
    mut pending: PendingWholeNodeRespawn,
    current_time: GameTime,
    stage_duration: GameTimeDuration,
) -> Entity {
    let seasonal_profile = pending_whole_node_regrowth_seasonal_profile(world, &pending);
    let Some(seasonal_profile) = seasonal_profile else {
        return world.spawn(pending).id();
    };

    let authored = AuthoredRenewalSpec::new(1, 1, stage_duration);
    let mut renewal =
        authored.with_seasonal_modifier(seasonal_profile.modifier_for(current_time.season()));
    let progress = PendingWholeNodeRegrowthProgress::new(0);
    renewal.sync_with_stock(current_time, progress.ready());
    pending.set_due_time(next_pending_due_time(
        renewal,
        current_time,
        progress.ready(),
    ));

    world
        .spawn((
            pending,
            progress,
            renewal,
            authored,
            seasonal_profile,
            seasonal_profile.state_for(current_time.season()),
        ))
        .id()
}

fn pending_whole_node_regrowth_seasonal_profile(
    world: &World,
    pending: &PendingWholeNodeRespawn,
) -> Option<crate::gameplay::economy::SeasonalNodeProfile> {
    let facet_templates = pending.respawn_template().facet_templates();
    let Some(node_catalog) = world.get_resource::<NodeCatalog>() else {
        return facet_templates
            .iter()
            .find_map(|facet| facet.seasonal_profile);
    };

    let definition = pending.kind().definition(node_catalog);
    let lifecycle_seasonal_profile = facet_templates
        .iter()
        .find(|facet| {
            definition
                .forest_lifecycle_facet_for_resource(facet.stock.resource())
                .is_some()
                && facet.seasonal_profile.is_some()
        })
        .and_then(|facet| facet.seasonal_profile);
    if lifecycle_seasonal_profile.is_some() || definition.has_explicit_forest_lifecycle_facets() {
        return lifecycle_seasonal_profile;
    }

    lifecycle_seasonal_profile.or_else(|| {
        facet_templates
            .iter()
            .find_map(|facet| facet.seasonal_profile)
    })
}

pub fn respawn_pending_whole_node_regrowth(
    mut commands: Commands,
    current_time: Option<Res<GameTime>>,
    map_entities: Query<Entity, With<WorldMap>>,
    navigation_grids: Query<&NavigationGrid, With<WorldMap>>,
    pending_nodes: Query<(Entity, &crate::gameplay::world::PendingWholeNodeRespawn)>,
) {
    let current_time = current_time.map_or_else(GameTime::default, |time| *time);
    let map_entity = map_entities.iter().next();
    let navigation = navigation_grids.iter().next();
    let season = current_time.season();
    let due_respawns = pending_nodes
        .iter()
        .filter(|(_, pending)| pending.due_time() <= current_time)
        .map(|(entity, pending)| {
            (
                entity,
                navigation.is_none_or(|grid| grid.is_walkable(pending.position())),
                pending.position(),
                pending.kind(),
                pending.respawn_template().clone(),
                pending.predecessor_entity(),
                pending.respawn_forest_stage(),
                pending.due_time(),
            )
        })
        .collect::<Vec<_>>();
    if due_respawns.is_empty() {
        return;
    }

    for (entity, _, _, _, _, _, _, _) in &due_respawns {
        commands.entity(*entity).despawn();
    }

    commands.queue(move |world: &mut World| {
        for (
            _,
            should_respawn,
            position,
            kind,
            respawn_template,
            predecessor_entity,
            respawn_forest_stage,
            stump_due_time,
        ) in due_respawns
        {
            if let Some(predecessor) = predecessor_entity
                && world.get_entity(predecessor).is_ok()
            {
                world.despawn(predecessor);
            }
            if !should_respawn {
                continue;
            }
            if respawn_forest_stage == Some(ForestLifecycleStage::Sapling) {
                // Stump -> Sapling transition: spawn a non-occupying sapling and schedule
                // the sapling -> mature transition using the authored sapling_duration.
                // Anchor the sapling timer to the stump's authored due_time (not the system's
                // current_time) so the total recovery remains exactly stump_duration +
                // sapling_duration regardless of schedule lag.
                let sapling = spawn_forest_sapling(world, position, kind, map_entity);
                let sapling_duration = world
                    .get_resource::<NodeCatalog>()
                    .and_then(|catalog| kind.definition(catalog).forest_lifecycle_policy())
                    .map(|policy| policy.sapling_duration())
                    .unwrap_or_else(|| {
                        debug_assert!(
                            false,
                            "forest node {kind:?} reached Sapling respawn branch but has no \
                             ForestLifecyclePolicy; catalog validation should prevent this"
                        );
                        crate::gameplay::world::GameTimeDuration::default()
                    });
                let mature_due_time = stump_due_time.advance_by_duration(sapling_duration);
                let _ = spawn_pending_whole_node_regrowth(
                    world,
                    PendingWholeNodeRespawn::new(
                        position,
                        kind,
                        mature_due_time,
                        respawn_template,
                        Some(sapling),
                        Some(ForestLifecycleStage::Mature),
                    ),
                    stump_due_time,
                    sapling_duration,
                );
            } else {
                // Sapling -> Mature transition (or non-forest respawn): spawn the full
                // mature resource node.
                let _ = spawn_resource_node_with_stage(
                    world,
                    position,
                    kind,
                    respawn_template.facet_templates(),
                    season,
                    ResourceNodeSpawnOptions {
                        parent: map_entity,
                        whole_node_respawn: Some(respawn_template.policy()),
                        forest_stage: respawn_forest_stage,
                    },
                );
            }
        }
    });
}

pub fn apply_wildlife_browse_pressure_to_pending_saplings(
    tick: EconomyTickContext,
    wildlife: WildlifeBrowseSources,
    mut pending_nodes: Query<&mut PendingWholeNodeRespawn>,
) {
    let wildlife_habitats = wildlife.live_habitats();
    let tick_delta = tick.game_time_delta();
    if wildlife_habitats.is_empty() || tick_delta.is_zero() {
        return;
    }

    for mut pending in &mut pending_nodes {
        if pending.respawn_forest_stage() != Some(ForestLifecycleStage::Mature) {
            continue;
        }

        let browse_pressure =
            wildlife_browse_pressure_at_cell(pending.position(), &wildlife_habitats);
        if browse_pressure == 0 {
            continue;
        }

        let delayed_due_time =
            pending
                .due_time()
                .advance_by_duration(wildlife_browse_slowdown_duration(
                    tick_delta,
                    browse_pressure,
                ));
        pending.set_due_time(delayed_due_time);
    }
}

pub fn reseed_recovering_forest_stands(
    mut commands: Commands,
    current_time: Option<Res<GameTime>>,
    map: ForestRecoveryMapContext,
    mut stands: Query<(
        &GridRect,
        &ForestStandRecoveryProfile,
        &mut ForestStandRecoveryState,
    )>,
    live_nodes: Query<
        (&GridPosition, &crate::gameplay::economy::ResourceNodeKind),
        With<ResourceNode>,
    >,
    pending_nodes: Query<&PendingWholeNodeRespawn>,
    wildlife: WildlifeBrowseSources,
) {
    let current_time = current_time.map_or_else(GameTime::default, |time| *time);
    let map_entity = map.map_entity();
    let navigation = map.navigation();
    let wildlife_habitats = wildlife.live_habitats();
    let live_positions = live_nodes
        .iter()
        .map(|(position, kind)| (*position, *kind))
        .collect::<Vec<_>>();
    let pending_positions = pending_nodes
        .iter()
        .map(|pending| (pending.position(), pending.kind()))
        .collect::<Vec<_>>();
    let mut occupied_positions = live_positions
        .iter()
        .map(|(position, _)| *position)
        .collect::<HashSet<_>>();
    occupied_positions.extend(pending_positions.iter().map(|(position, _)| *position));
    let mut reseeds = Vec::new();

    for (stand_area, profile, mut state) in &mut stands {
        if state.next_attempt_time() > current_time {
            continue;
        }

        let current_tree_count = active_forest_stand_cell_count(
            *stand_area,
            profile,
            &live_positions,
            &pending_positions,
        );
        let target_tree_count = forest_stand_target_tree_count(*stand_area, profile);
        let browse_pressure =
            wildlife_browse_pressure_for_stand(profile.candidate_cells(), &wildlife_habitats);
        if current_tree_count >= target_tree_count {
            state.set_next_attempt_time(current_time.advance_by_duration(
                wildlife_browse_slowdown_duration(profile.reseed_interval(), browse_pressure),
            ));
            continue;
        }

        let Some(position) =
            next_reseed_position(*stand_area, profile, &occupied_positions, navigation)
        else {
            state.set_next_attempt_time(current_time.advance_by_duration(
                wildlife_browse_slowdown_duration(profile.reseed_interval(), browse_pressure),
            ));
            continue;
        };
        occupied_positions.insert(position);
        let remaining_deficit = target_tree_count
            .saturating_sub(current_tree_count.saturating_add(1))
            .max(1);
        let next_attempt_interval = wildlife_browse_slowdown_duration(
            scaled_reseed_interval(profile.reseed_interval(), remaining_deficit),
            browse_pressure,
        );
        state.set_next_attempt_time(current_time.advance_by_duration(next_attempt_interval));
        reseeds.push((
            position,
            profile.kind(),
            profile.respawn_template().clone(),
            profile.sapling_duration(),
        ));
    }

    if reseeds.is_empty() {
        return;
    }

    commands.queue(move |world: &mut World| {
        for (position, kind, respawn_template, sapling_duration) in reseeds {
            let sapling = spawn_forest_sapling(world, position, kind, map_entity);
            let mature_due_time = current_time.advance_by_duration(sapling_duration);
            let _ = spawn_pending_whole_node_regrowth(
                world,
                PendingWholeNodeRespawn::new(
                    position,
                    kind,
                    mature_due_time,
                    respawn_template,
                    Some(sapling),
                    Some(ForestLifecycleStage::Mature),
                ),
                current_time,
                sapling_duration,
            );
        }
    });
}

fn active_forest_stand_cell_count(
    stand_area: GridRect,
    profile: &ForestStandRecoveryProfile,
    live_positions: &[(GridPosition, crate::gameplay::economy::ResourceNodeKind)],
    pending_positions: &[(GridPosition, crate::gameplay::economy::ResourceNodeKind)],
) -> u32 {
    let mut occupied_cells = HashSet::new();
    occupied_cells.extend(
        live_positions
            .iter()
            .filter(|(position, kind)| *kind == profile.kind() && stand_area.contains(*position))
            .map(|(position, _)| *position),
    );
    occupied_cells.extend(
        pending_positions
            .iter()
            .filter(|(position, kind)| *kind == profile.kind() && stand_area.contains(*position))
            .map(|(position, _)| *position),
    );
    occupied_cells.len() as u32
}

fn forest_stand_target_tree_count(
    stand_area: GridRect,
    profile: &ForestStandRecoveryProfile,
) -> u32 {
    let area_cells = stand_area.size.x.saturating_mul(stand_area.size.y);
    let authored_target = area_cells
        .saturating_mul(u32::from(profile.target_density_per_100_cells()))
        .div_ceil(100);
    authored_target.min(profile.candidate_cells().len() as u32)
}

fn next_pending_due_time(
    renewal: ResourceNodeRenewal,
    current_time: GameTime,
    remaining: u32,
) -> GameTime {
    if !renewal.is_regrowing(remaining) {
        current_time
    } else {
        renewal
            .game_time_until_next_regrow(current_time)
            .map(|duration| current_time.advance_by_duration(duration))
            .unwrap_or(current_time)
    }
}

fn next_reseed_position(
    stand_area: GridRect,
    profile: &ForestStandRecoveryProfile,
    occupied_positions: &HashSet<GridPosition>,
    navigation: Option<&NavigationGrid>,
) -> Option<GridPosition> {
    profile
        .candidate_cells()
        .iter()
        .copied()
        .filter(|position| stand_area.contains(*position))
        .filter(|position| !occupied_positions.contains(position))
        .filter(|position| navigation.is_none_or(|grid| grid.is_walkable(*position)))
        .min_by_key(|position| forest_stand_candidate_priority(profile, stand_area, *position))
}

fn forest_stand_candidate_priority(
    profile: &ForestStandRecoveryProfile,
    stand_area: GridRect,
    position: GridPosition,
) -> (u32, u64, i32, i32) {
    let edge_distance = distance_to_stand_edge(stand_area, position);
    let stable_hash = stable_forest_stand_position_hash(profile.stand_family_id(), position);
    let bias_priority = match profile.regeneration_bias() {
        ForestStandRegenerationBias::Balanced => 0,
        ForestStandRegenerationBias::EdgeFavoring => edge_distance,
        ForestStandRegenerationBias::InteriorFavoring => u32::MAX.saturating_sub(edge_distance),
    };

    (bias_priority, stable_hash, position.0.y, position.0.x)
}

fn distance_to_stand_edge(stand_area: GridRect, position: GridPosition) -> u32 {
    let max = stand_area.max_exclusive();
    let left = position.0.x.saturating_sub(stand_area.min.x) as u32;
    let right = (max.x - 1).saturating_sub(position.0.x) as u32;
    let top = position.0.y.saturating_sub(stand_area.min.y) as u32;
    let bottom = (max.y - 1).saturating_sub(position.0.y) as u32;

    left.min(right).min(top).min(bottom)
}

fn stable_forest_stand_position_hash(stand_family_id: &str, position: GridPosition) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    let mut hash = FNV_OFFSET_BASIS;
    for byte in stand_family_id
        .as_bytes()
        .iter()
        .chain(position.0.x.to_le_bytes().iter())
        .chain(position.0.y.to_le_bytes().iter())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn scaled_reseed_interval(base_interval: GameTimeDuration, deficit: u32) -> GameTimeDuration {
    if deficit <= 1 {
        return base_interval;
    }

    GameTimeDuration::from_game_microseconds(
        (base_interval.as_game_microseconds() / u64::from(deficit))
            .max(GameTimeDuration::GAME_MICROSECONDS_PER_HOUR),
    )
}

fn wildlife_browse_pressure_at_cell(position: GridPosition, wildlife_habitats: &[GridRect]) -> u32 {
    u32::try_from(
        wildlife_habitats
            .iter()
            .filter(|habitat| habitat.contains(position))
            .count(),
    )
    .unwrap_or(u32::MAX)
}

fn wildlife_browse_pressure_for_stand(
    candidate_cells: &[GridPosition],
    wildlife_habitats: &[GridRect],
) -> u32 {
    u32::try_from(
        wildlife_habitats
            .iter()
            .filter(|habitat| {
                candidate_cells
                    .iter()
                    .any(|position| habitat.contains(*position))
            })
            .count(),
    )
    .unwrap_or(u32::MAX)
}

fn wildlife_browse_slowdown_duration(
    base_duration: GameTimeDuration,
    browse_pressure: u32,
) -> GameTimeDuration {
    if browse_pressure == 0 {
        return base_duration;
    }

    let capped_pressure = u64::from(browse_pressure.min(MAX_WILDLIFE_BROWSE_PRESSURE));
    let added_delay = base_duration
        .as_game_microseconds()
        .saturating_mul(capped_pressure)
        / WILDLIFE_BROWSE_SLOWDOWN_DIVISOR;
    base_duration.saturating_add(GameTimeDuration::from_game_microseconds(added_delay))
}
