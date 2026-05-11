use bevy::ecs::world::EntityWorldMut;

use crate::gameplay::ai;
use crate::gameplay::economy;
use crate::gameplay::world::bootstrap::ForestStandRegenerationBias;
use crate::prelude::*;

pub trait InsertOptional {
    fn insert_optional<T: Component + Copy>(&mut self, component: Option<T>);
}

impl InsertOptional for EntityWorldMut<'_> {
    fn insert_optional<T: Component + Copy>(&mut self, component: Option<T>) {
        if let Some(c) = component {
            self.insert(c);
        }
    }
}

impl InsertOptional for EntityCommands<'_> {
    fn insert_optional<T: Component + Copy>(&mut self, component: Option<T>) {
        if let Some(c) = component {
            self.insert(c);
        }
    }
}

use super::super::game_time::GameTime;
use super::super::map::{GridPosition, GridRect};
use super::super::season::Season;
use super::super::wildlife::{WildlifeSpeciesId, WildlifeSpeciesRegistry};

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaunaHabitat(pub GridRect);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaunaWaterAccess(pub GridRect);

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NeutralOwnership;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(NeutralOwnership)]
pub struct ResourceNode;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HarvestFacet;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = HarvestFacets)]
pub struct HarvestFacetOf(pub Entity);

impl HarvestFacetOf {
    pub const fn owner(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = HarvestFacetOf)]
pub struct HarvestFacets(Vec<Entity>);

impl HarvestFacets {
    pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.0.iter().copied()
    }

    pub fn first(&self) -> Option<Entity> {
        self.0.first().copied()
    }

    pub const fn len(&self) -> usize {
        self.0.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HarvestFacetSeed {
    pub stock: economy::ResourceNodeStock,
    pub access: economy::HarvestAccessRequirement,
    pub renewal: Option<economy::ResourceNodeRenewal>,
    pub authored_renewal_profile: Option<economy::AuthoredRenewalSpec>,
    pub seasonal_profile: Option<economy::SeasonalNodeProfile>,
    pub seasonal_state: Option<economy::SeasonalNodeState>,
    pub annual_restock: Option<economy::AnnualRestockState>,
    pub harvest_work: Option<economy::HarvestWorkProfile>,
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct WholeNodeRespawnTemplate {
    policy: economy::WholeNodeRespawnPolicy,
    facet_templates: Arc<[HarvestFacetSeed]>,
}

impl WholeNodeRespawnTemplate {
    pub fn new(
        policy: economy::WholeNodeRespawnPolicy,
        facet_templates: impl Into<Arc<[HarvestFacetSeed]>>,
    ) -> Self {
        Self {
            policy,
            facet_templates: facet_templates.into(),
        }
    }

    pub const fn policy(&self) -> economy::WholeNodeRespawnPolicy {
        self.policy
    }

    pub fn facet_templates(&self) -> &[HarvestFacetSeed] {
        &self.facet_templates
    }

    pub fn cloned_facet_templates(&self) -> Arc<[HarvestFacetSeed]> {
        Arc::clone(&self.facet_templates)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForestStandRecoverySchedule {
    reseed_interval: GameTimeDuration,
    sapling_duration: GameTimeDuration,
}

impl ForestStandRecoverySchedule {
    pub const fn new(
        reseed_interval: GameTimeDuration,
        sapling_duration: GameTimeDuration,
    ) -> Self {
        Self {
            reseed_interval,
            sapling_duration,
        }
    }

    pub const fn reseed_interval(self) -> GameTimeDuration {
        self.reseed_interval
    }

    pub const fn sapling_duration(self) -> GameTimeDuration {
        self.sapling_duration
    }
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct ForestStandRecoveryProfile {
    kind: economy::ResourceNodeKind,
    stand_family_id: Box<str>,
    target_density_per_100_cells: u16,
    regeneration_bias: ForestStandRegenerationBias,
    schedule: ForestStandRecoverySchedule,
    candidate_cells: Box<[GridPosition]>,
    respawn_template: WholeNodeRespawnTemplate,
}

impl ForestStandRecoveryProfile {
    pub fn new(
        kind: economy::ResourceNodeKind,
        stand_family_id: impl Into<Box<str>>,
        target_density_per_100_cells: u16,
        regeneration_bias: ForestStandRegenerationBias,
        schedule: ForestStandRecoverySchedule,
        candidate_cells: impl Into<Box<[GridPosition]>>,
        respawn_template: WholeNodeRespawnTemplate,
    ) -> Self {
        Self {
            kind,
            stand_family_id: stand_family_id.into(),
            target_density_per_100_cells,
            regeneration_bias,
            schedule,
            candidate_cells: candidate_cells.into(),
            respawn_template,
        }
    }

    pub const fn kind(&self) -> economy::ResourceNodeKind {
        self.kind
    }

    pub fn stand_family_id(&self) -> &str {
        &self.stand_family_id
    }

    pub const fn target_density_per_100_cells(&self) -> u16 {
        self.target_density_per_100_cells
    }

    pub const fn regeneration_bias(&self) -> ForestStandRegenerationBias {
        self.regeneration_bias
    }

    pub const fn reseed_interval(&self) -> GameTimeDuration {
        self.schedule.reseed_interval()
    }

    pub const fn sapling_duration(&self) -> GameTimeDuration {
        self.schedule.sapling_duration()
    }

    pub fn candidate_cells(&self) -> &[GridPosition] {
        &self.candidate_cells
    }

    pub fn respawn_template(&self) -> &WholeNodeRespawnTemplate {
        &self.respawn_template
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForestStandRecoveryState {
    next_attempt_time: GameTime,
}

impl ForestStandRecoveryState {
    pub const fn new(next_attempt_time: GameTime) -> Self {
        Self { next_attempt_time }
    }

    pub const fn next_attempt_time(&self) -> GameTime {
        self.next_attempt_time
    }

    pub fn set_next_attempt_time(&mut self, next_attempt_time: GameTime) {
        self.next_attempt_time = next_attempt_time;
    }
}

/// Canonical forest lifecycle stage for tree-type resource nodes.
///
/// `Mature` trees occupy their cell and expose harvest facets.
/// `Stump` and `Sapling` trees are non-occupying and non-harvestable.
/// Stage transitions are authored in `ForestLifecyclePolicy` and driven by task 11.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForestLifecycleStage {
    /// Normal harvestable standing tree. Occupies its cell, exposes harvest facets.
    Mature,
    /// Immediate post-harvest recovery state. Non-occupying, no harvest facets.
    Stump,
    /// Juvenile regrowth state before harvestability is restored. Non-occupying, no harvest facets.
    Sapling,
}

impl ForestLifecycleStage {
    /// Returns `true` if this stage occupies its navigation cell as a blocker.
    pub const fn occupies_cell(self) -> bool {
        matches!(self, Self::Mature)
    }

    /// Returns `true` if this stage exposes harvest facets and accepts harvest jobs.
    pub const fn is_harvestable(self) -> bool {
        matches!(self, Self::Mature)
    }
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct PendingWholeNodeRespawn {
    position: GridPosition,
    kind: economy::ResourceNodeKind,
    due_time: GameTime,
    respawn_template: WholeNodeRespawnTemplate,
    /// The live non-mature entity (stump or sapling) that should be despawned when this
    /// pending transition fires. May carry either a `Stump` or `Sapling` entity depending
    /// on which phase of the forest lifecycle is pending.
    predecessor_entity: Option<Entity>,
    respawn_forest_stage: Option<ForestLifecycleStage>,
}

impl PendingWholeNodeRespawn {
    pub fn new(
        position: GridPosition,
        kind: economy::ResourceNodeKind,
        due_time: GameTime,
        respawn_template: WholeNodeRespawnTemplate,
        predecessor_entity: Option<Entity>,
        respawn_forest_stage: Option<ForestLifecycleStage>,
    ) -> Self {
        Self {
            position,
            kind,
            due_time,
            respawn_template,
            predecessor_entity,
            respawn_forest_stage,
        }
    }

    pub const fn position(&self) -> GridPosition {
        self.position
    }

    pub const fn kind(&self) -> economy::ResourceNodeKind {
        self.kind
    }

    pub const fn due_time(&self) -> GameTime {
        self.due_time
    }

    pub fn set_due_time(&mut self, due_time: GameTime) {
        self.due_time = due_time;
    }

    pub fn respawn_template(&self) -> &WholeNodeRespawnTemplate {
        &self.respawn_template
    }

    /// Returns the live non-mature entity (stump or sapling) that should be despawned when
    /// this pending transition fires. The entity type depends on the current lifecycle phase:
    /// - During the Stump→Sapling phase: this is a stump entity.
    /// - During the Sapling→Mature phase: this is a sapling entity.
    ///
    /// Callers that need to distinguish the stage should also check `respawn_forest_stage()`.
    pub const fn predecessor_entity(&self) -> Option<Entity> {
        self.predecessor_entity
    }

    /// Alias for [`predecessor_entity`] retained for call-site clarity when the context
    /// is known to be the initial stump phase. Prefer `predecessor_entity` for generic code.
    pub const fn predecessor_stump(&self) -> Option<Entity> {
        self.predecessor_entity
    }

    pub const fn respawn_forest_stage(&self) -> Option<ForestLifecycleStage> {
        self.respawn_forest_stage
    }
}

#[derive(Bundle)]
pub struct ResourceNodeRootBundle {
    resource_node: ResourceNode,
    position: GridPosition,
    kind: economy::ResourceNodeKind,
}

impl ResourceNodeRootBundle {
    pub const fn new(position: GridPosition, kind: economy::ResourceNodeKind) -> Self {
        Self {
            resource_node: ResourceNode,
            position,
            kind,
        }
    }
}

#[derive(Bundle)]
pub struct HarvestFacetBundle {
    harvest_facet: HarvestFacet,
    harvest_facet_of: HarvestFacetOf,
    stock: economy::ResourceNodeStock,
    access: economy::HarvestAccessRequirement,
}

impl HarvestFacetBundle {
    pub const fn new(owner: Entity, facet: HarvestFacetSeed) -> Self {
        Self {
            harvest_facet: HarvestFacet,
            harvest_facet_of: HarvestFacetOf(owner),
            stock: facet.stock,
            access: facet.access,
        }
    }
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(NeutralOwnership)]
pub struct TerrainFixture;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(NeutralOwnership)]
pub struct SpawnRegion;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(NeutralOwnership)]
pub struct StarterClearing;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(
    NeutralOwnership,
    ai::FaunaAgent,
    crate::gameplay::presentation::runtime::animation::WalkerPresentation
)]
pub struct Wildlife;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarcassDrop {
    yield_amount: u32,
    kind: economy::ResourceNodeKind,
}

impl CarcassDrop {
    pub const fn new(yield_amount: u32, kind: economy::ResourceNodeKind) -> Self {
        Self { yield_amount, kind }
    }

    pub fn for_species(species: WildlifeSpeciesId) -> Option<Self> {
        Self::for_species_in(WildlifeSpeciesRegistry::shared(), species)
    }

    pub fn for_species_in(
        registry: &WildlifeSpeciesRegistry,
        species: WildlifeSpeciesId,
    ) -> Option<Self> {
        let hunt_profile = registry.hunt_profile(species)?;
        Some(Self::new(
            hunt_profile.yield_amount(),
            hunt_profile.carcass_kind(),
        ))
    }

    pub fn for_species_stage(
        species: WildlifeSpeciesId,
        maturity_stage: Option<ai::LivingMaturityStage>,
    ) -> Option<Self> {
        Self::for_species_stage_in(WildlifeSpeciesRegistry::shared(), species, maturity_stage)
    }

    pub fn for_species_stage_in(
        registry: &WildlifeSpeciesRegistry,
        species: WildlifeSpeciesId,
        maturity_stage: Option<ai::LivingMaturityStage>,
    ) -> Option<Self> {
        let hunt_profile = registry.hunt_profile_for_stage(species, maturity_stage)?;
        Some(Self::new(
            hunt_profile.yield_amount(),
            hunt_profile.carcass_kind(),
        ))
    }

    pub const fn yield_amount(self) -> u32 {
        self.yield_amount
    }

    pub const fn kind(self) -> economy::ResourceNodeKind {
        self.kind
    }
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(ResourceNode)]
pub struct Carcass;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreshCarcassDanger {
    remaining_ticks: u16,
}

impl FreshCarcassDanger {
    const DEFAULT_TICKS: u16 = 20;

    pub const fn new(remaining_ticks: u16) -> Self {
        Self { remaining_ticks }
    }

    pub const fn remaining_ticks(self) -> u16 {
        self.remaining_ticks
    }

    pub const fn tick(self) -> Option<Self> {
        if self.remaining_ticks <= 1 {
            None
        } else {
            Some(Self::new(self.remaining_ticks - 1))
        }
    }
}

impl Default for FreshCarcassDanger {
    fn default() -> Self {
        Self::new(Self::DEFAULT_TICKS)
    }
}

fn apply_harvest_facet_seed(entity: &mut EntityWorldMut<'_>, seed: HarvestFacetSeed) {
    entity.insert((seed.stock, seed.access));
    entity.insert_optional(seed.renewal);
    entity.insert_optional(seed.authored_renewal_profile);
    entity.insert_optional(seed.seasonal_profile);
    entity.insert_optional(seed.seasonal_state);
    entity.insert_optional(seed.annual_restock);
    entity.insert_optional(seed.harvest_work);
}

fn materialize_harvest_facet_template(
    template: HarvestFacetSeed,
    season: Season,
) -> HarvestFacetSeed {
    let stock = template
        .seasonal_profile
        .map_or(template.stock, |seasonal_profile| {
            let seasonal_max_ready = template
                .authored_renewal_profile
                .map(|authored| {
                    authored
                        .with_seasonal_modifier(seasonal_profile.modifier_for(season))
                        .max_ready()
                })
                .or_else(|| {
                    template.annual_restock.map(|annual_restock| {
                        seasonal_profile
                            .max_remaining_for_stock(season, annual_restock.full_stock())
                    })
                })
                .unwrap_or(template.stock.remaining());
            let mut stock = template.stock;
            stock.set_remaining(seasonal_profile.remaining_after_sync(
                season,
                stock.remaining(),
                seasonal_max_ready,
            ));
            stock
        });

    HarvestFacetSeed {
        stock,
        seasonal_state: template.seasonal_state.or_else(|| {
            template.seasonal_profile.map(|seasonal_profile| {
                economy::SeasonalNodeState::new(
                    seasonal_profile.status_for(season),
                    seasonal_profile.next_active_season_after(season),
                )
            })
        }),
        ..template
    }
}

fn default_forest_lifecycle_stage(
    world: &World,
    kind: economy::ResourceNodeKind,
) -> Option<ForestLifecycleStage> {
    world
        .get_resource::<NodeCatalog>()
        .and_then(|node_catalog| kind.definition(node_catalog).forest_lifecycle_policy())
        .map(|_| ForestLifecycleStage::Mature)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResourceNodeSpawnOptions {
    pub parent: Option<Entity>,
    pub whole_node_respawn: Option<economy::WholeNodeRespawnPolicy>,
    pub forest_stage: Option<ForestLifecycleStage>,
}

// Approved World seam: resource-node materialization mutates an entity hierarchy directly and is not a scheduled system.
pub fn spawn_resource_node(
    world: &mut World,
    position: GridPosition,
    kind: economy::ResourceNodeKind,
    facet_templates: &[HarvestFacetSeed],
    season: Season,
    parent: Option<Entity>,
    whole_node_respawn: Option<economy::WholeNodeRespawnPolicy>,
) -> Entity {
    spawn_resource_node_with_stage(
        world,
        position,
        kind,
        facet_templates,
        season,
        ResourceNodeSpawnOptions {
            parent,
            whole_node_respawn,
            forest_stage: default_forest_lifecycle_stage(world, kind),
        },
    )
}

// Approved World seam: resource-node materialization mutates an entity hierarchy directly and is not a scheduled system.
pub fn spawn_resource_node_with_stage(
    world: &mut World,
    position: GridPosition,
    kind: economy::ResourceNodeKind,
    facet_templates: &[HarvestFacetSeed],
    season: Season,
    options: ResourceNodeSpawnOptions,
) -> Entity {
    assert!(
        !facet_templates.is_empty(),
        "resource node materialization requires at least one harvest facet template"
    );

    let mut root = world.spawn(ResourceNodeRootBundle::new(position, kind));
    if let Some(parent) = options.parent {
        root.insert(ChildOf(parent));
    }
    root.insert_optional(options.forest_stage);
    if let Some(policy) = options.whole_node_respawn {
        root.insert(WholeNodeRespawnTemplate::new(
            policy,
            Arc::from(facet_templates),
        ));
    }
    let root = root.id();

    for &facet_template in facet_templates {
        let _ = spawn_harvest_facet(
            world,
            root,
            materialize_harvest_facet_template(facet_template, season),
        );
    }

    root
}

// Approved World seam: resource-node materialization mutates an entity hierarchy directly and is not a scheduled system.
pub fn spawn_harvest_facet(world: &mut World, root: Entity, seed: HarvestFacetSeed) -> Entity {
    let mut seed = seed;
    let current_time = world
        .get_resource::<GameTime>()
        .copied()
        .unwrap_or_default();
    if let Some(mut renewal) = seed.renewal {
        renewal.sync_with_stock(current_time, seed.stock.remaining());
        seed.renewal = Some(renewal);
    }
    if let Some(annual_restock) = seed.annual_restock {
        seed.annual_restock =
            Some(annual_restock.initialize_for_spawn(current_time, seed.stock.remaining()));
    }

    let mut facet = world.spawn(HarvestFacetBundle::new(root, seed));
    apply_harvest_facet_seed(&mut facet, seed);
    facet.id()
}

/// Spawns a non-occupying, non-harvestable stump entity at the given position.
/// The stump shares the same `ResourceNodeKind` as the tree that was harvested
/// (species identity is stable across stages) but carries no harvest facets.
///
/// Approved World seam: stump materialization mutates the world directly.
pub fn spawn_forest_stump(
    world: &mut World,
    position: GridPosition,
    kind: economy::ResourceNodeKind,
    parent: Option<Entity>,
) -> Entity {
    let mut stump = world.spawn((ResourceNode, position, kind, ForestLifecycleStage::Stump));
    if let Some(parent) = parent {
        stump.insert(ChildOf(parent));
    }
    stump.id()
}

/// Spawns a non-occupying, non-harvestable sapling entity at the given position.
/// The sapling shares the same `ResourceNodeKind` as the tree that was harvested
/// (species identity is stable across stages) but carries no harvest facets.
///
/// Approved World seam: sapling materialization mutates the world directly.
pub fn spawn_forest_sapling(
    world: &mut World,
    position: GridPosition,
    kind: economy::ResourceNodeKind,
    parent: Option<Entity>,
) -> Entity {
    let mut sapling = world.spawn((ResourceNode, position, kind, ForestLifecycleStage::Sapling));
    if let Some(parent) = parent {
        sapling.insert(ChildOf(parent));
    }
    sapling.id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::test_support::{
        berry_bush as test_berry_bush, test_harvest_access_requirement, test_id, test_node_kind,
    };
    use crate::gameplay::world::GameTimeDuration;

    #[test]
    fn spawn_resource_node_materializes_templates_and_preserves_respawn_payload() {
        let mut world = World::new();
        world.insert_resource(GameTime::default());

        let seasonal_profile = test_berry_bush();
        let template = HarvestFacetSeed {
            stock: economy::ResourceNodeStock::new(test_id("berries"), 6),
            access: test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(economy::ResourceNodeRenewal::new(
                6,
                2,
                GameTimeDuration::from_hours(48),
            )),
            authored_renewal_profile: Some(economy::AuthoredRenewalSpec::new(
                6,
                2,
                GameTimeDuration::from_hours(48),
            )),
            seasonal_profile: Some(seasonal_profile),
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        };
        let policy = economy::WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(168));

        let node = spawn_resource_node(
            &mut world,
            GridPosition::new(2, 3),
            test_node_kind("timber_tree"),
            &[template],
            Season::Winter,
            None,
            Some(policy),
        );

        let root = world.entity(node);
        let respawn_template = root
            .get::<WholeNodeRespawnTemplate>()
            .expect("respawnable nodes should preserve their authored respawn template");
        assert_eq!(respawn_template.policy(), policy);
        assert_eq!(respawn_template.facet_templates(), [template].as_slice());

        let facets = root
            .get::<HarvestFacets>()
            .expect("spawned nodes should own harvest facets");
        assert_eq!(facets.len(), 1);
        let facet = world.entity(
            facets
                .first()
                .expect("spawned node should keep the materialized facet"),
        );
        assert_eq!(
            facet.get::<economy::SeasonalNodeState>(),
            Some(&economy::SeasonalNodeState::new(
                seasonal_profile.status_for(Season::Winter),
                seasonal_profile.next_active_season_after(Season::Winter),
            ))
        );
    }
}
