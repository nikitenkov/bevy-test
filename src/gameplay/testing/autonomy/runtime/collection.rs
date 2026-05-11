use super::*;
use crate::gameplay::catalog::vanilla_ids::resource_semantics;
use crate::gameplay::construction::prelude::ConstructionTarget;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog, ResourceNodeKind};
use crate::gameplay::farming::{
    CropWorkKind, CultivatedField, FieldCellStates, FieldHarvestState, FieldLifecycleStage,
    FieldSeasonalWorkState,
};
use crate::gameplay::jobs::{ClaimedByWorker, FieldWorkCell, FieldWorkStep, JobKind, JobSource};
use crate::gameplay::testing::autonomy::trace::{
    AutonomyClaimedFieldWork, AutonomyFieldState, AutonomyProgressionSite,
    AutonomyProgressionTrace, AutonomyRaisedResourceTarget,
};
use crate::gameplay::world::bootstrap::ScenarioProgressionState;
use crate::gameplay::world::{
    ForestLifecycleStage, GridPosition, HarvestSourceFacetsState, HarvestSourceResolver,
    PendingWholeNodeRespawn, WildlifeSpeciesId, WildlifeSpeciesRegistry,
};
use crate::prelude::FieldFootprint;
use crate::prelude::{DeathRecord, death_reason_ids};
use crate::prelude::{LivingMaturityStage, ReservationState};

#[derive(Debug, Default)]
pub struct AutonomyStepState {
    pub total_citizens: usize,
    pub alive_citizens: usize,
    pub citizen_move_targets: usize,
    pub citizen_routes: usize,
    pub max_hunger: u32,
    pub starvation_deaths: usize,
    pub shortages: Vec<AutonomyResourceShortage>,
    pub unfinished_sites: usize,
    pub non_terminal_jobs: usize,
    pub open_jobs: usize,
    pub claimed_jobs: usize,
    pub blocked_jobs: usize,
    pub blocked_workstation_output_jobs: usize,
    pub suspended_jobs: usize,
    pub active_job_counts: Vec<AutonomyJobCount>,
    pub active_hunt_jobs: usize,
    pub busy_workers: usize,
    pub claimed_non_recipe_jobs: usize,
    pub live_hunt_target_reservations: usize,
    pub remaining_huntable_wildlife: usize,
    pub carcass_nodes: usize,
    pub passive_unattended_workbench_slots: usize,
    pub ready_to_unload_unattended_workbench_slots: usize,
    pub active_unattended_workstation_workers: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyForestLifecycleStock {
    pub label: String,
    pub stage: Option<ForestLifecycleStage>,
    pub pending_transition: Option<ForestLifecycleStage>,
}

#[derive(Debug)]
pub struct AutonomyProbeRuntime {
    pub renewable_food_stock: BTreeMap<Entity, AutonomyRenewableFoodStock>,
    pub forest_lifecycle_stock: BTreeMap<String, AutonomyForestLifecycleStock>,
    pub stone_pressure_stock: BTreeMap<Entity, AutonomyPressureNodeStock>,
    pub field_states: BTreeMap<Entity, AutonomyFieldState>,
    pub huntable_wildlife: BTreeSet<Entity>,
    pub reservations: BTreeSet<Entity>,
    pub barley_sheaf_owned: u32,
    pub completed_thresh_recipe_jobs: usize,
    pub idle_deficit_streak: u32,
    catalog_ids: AutonomyCatalogIds,
    progression: Option<AutonomyProgressionSnapshot>,
}

impl AutonomyProbeRuntime {
    pub fn new(world: &mut World, settlement: Entity) -> Self {
        let catalog_ids = AutonomyCatalogIds::from_world(world);

        Self {
            renewable_food_stock: snapshot_renewable_food_stock(world),
            forest_lifecycle_stock: snapshot_forest_lifecycle_stock(world),
            stone_pressure_stock: snapshot_stone_pressure_stock(world),
            field_states: snapshot_settlement_fields(world, settlement),
            huntable_wildlife: snapshot_huntable_wildlife(world),
            reservations: snapshot_settlement_reservations(world, settlement),
            barley_sheaf_owned: settlement_owned_resource_amount(
                world,
                settlement,
                catalog_ids.barley_sheaf,
            ),
            completed_thresh_recipe_jobs: settlement_completed_recipe_count(
                world,
                settlement,
                catalog_ids.thresh_barley_sheaves,
            ),
            idle_deficit_streak: 0,
            catalog_ids,
            progression: snapshot_progression(world, settlement),
        }
    }

    pub const fn catalog_ids(&self) -> &AutonomyCatalogIds {
        &self.catalog_ids
    }

    pub fn progression_trace(
        &mut self,
        world: &mut World,
        settlement: Entity,
    ) -> Option<AutonomyProgressionTrace> {
        let current = snapshot_progression(world, settlement);
        let trace = autonomy_progression_trace(
            self.progression.as_ref(),
            current.as_ref(),
            world.resource::<ResourceCatalog>(),
        );
        self.progression = current;
        trace
    }
}

pub fn collect_autonomy_step_state(world: &mut World, settlement: Entity) -> AutonomyStepState {
    let resource_catalog = crate::gameplay::economy::ResourceCatalog::load_from_assets().unwrap();
    world.insert_resource(resource_catalog);
    let resource_catalog = world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .clone();
    let storage = world
        .get::<SettlementStorageSummary>(settlement)
        .cloned()
        .unwrap_or_default();
    let (fresh_food_owned, preserved_food_owned) =
        collect_food_storage_amounts(&storage, &resource_catalog);

    let job_state = collect_job_state(world, settlement);
    let citizen_state = collect_citizen_state(world, settlement);
    let unattended_workstation_state = collect_unattended_workstation_state(world, settlement);
    let unfinished_sites = count_unfinished_construction_sites(world, settlement);
    let live_hunt_target_reservations = count_live_hunt_target_reservations(world);
    let remaining_huntable_wildlife = snapshot_huntable_wildlife(world).len();
    let carcass_nodes = count_carcass_nodes(world);

    let shortages = collect_settlement_shortages(
        world,
        settlement,
        fresh_food_owned,
        preserved_food_owned,
        u32::try_from(citizen_state.alive_citizens).unwrap_or_default(),
    );

    AutonomyStepState {
        total_citizens: citizen_state.total_citizens,
        alive_citizens: citizen_state.alive_citizens,
        citizen_move_targets: citizen_state.citizen_move_targets,
        citizen_routes: citizen_state.citizen_routes,
        max_hunger: citizen_state.max_hunger,
        starvation_deaths: citizen_state.starvation_deaths,
        shortages,
        unfinished_sites,
        non_terminal_jobs: job_state.non_terminal_jobs,
        open_jobs: job_state.open_jobs,
        claimed_jobs: job_state.claimed_jobs,
        blocked_jobs: job_state.blocked_jobs,
        blocked_workstation_output_jobs: job_state.blocked_workstation_output_jobs,
        suspended_jobs: job_state.suspended_jobs,
        active_job_counts: autonomy_job_counts_from_totals(job_state.active_job_counts),
        active_hunt_jobs: job_state.active_hunt_jobs,
        busy_workers: citizen_state.busy_workers,
        claimed_non_recipe_jobs: job_state.claimed_non_recipe_jobs,
        live_hunt_target_reservations,
        remaining_huntable_wildlife,
        carcass_nodes,
        passive_unattended_workbench_slots: unattended_workstation_state.passive_slots,
        ready_to_unload_unattended_workbench_slots: unattended_workstation_state
            .ready_to_unload_slots,
        active_unattended_workstation_workers: unattended_workstation_state.active_workers,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AutonomyProgressionSnapshot {
    completed_once: Vec<&'static str>,
    active_repeatable: Vec<&'static str>,
    queued_sites: Vec<AutonomyProgressionSite>,
    resource_targets: BTreeMap<crate::gameplay::settlement::ResourceId, u32>,
}

fn snapshot_progression(
    world: &mut World,
    settlement: Entity,
) -> Option<AutonomyProgressionSnapshot> {
    let state = world.get::<ScenarioProgressionState>(settlement)?;
    let completed_once = state.completed_once().collect::<Vec<_>>();
    let active_repeatable = state.active_repeatable().collect::<Vec<_>>();
    let resource_targets = world
        .get::<SettlementResourceTargets>(settlement)
        .map(|targets| targets.iter().collect())
        .unwrap_or_default();
    let mut queued_sites = world
        .query_filtered::<(
            &BelongsToSettlement,
            &ConstructionTarget,
            &ConstructionState,
            &GridPosition,
        ), With<ConstructionSite>>()
        .iter(world)
        .filter_map(|(belongs_to, target, _state, position)| {
            (belongs_to.settlement() == settlement).then_some(AutonomyProgressionSite {
                building: target.0.as_str().to_string(),
                position: *position,
            })
        })
        .collect::<Vec<_>>();
    queued_sites
        .sort_unstable_by_key(|site| (site.building.clone(), site.position.0.y, site.position.0.x));

    Some(AutonomyProgressionSnapshot {
        completed_once,
        active_repeatable,
        queued_sites,
        resource_targets,
    })
}

fn autonomy_progression_trace(
    previous: Option<&AutonomyProgressionSnapshot>,
    current: Option<&AutonomyProgressionSnapshot>,
    resource_catalog: &ResourceCatalog,
) -> Option<AutonomyProgressionTrace> {
    let current = current?;
    let Some(previous) = previous else {
        return Some(AutonomyProgressionTrace {
            completed_once: current.completed_once.clone(),
            active_repeatable: current.active_repeatable.clone(),
            newly_completed: Vec::new(),
            newly_queued_sites: Vec::new(),
            raised_targets: Vec::new(),
        });
    };

    Some(AutonomyProgressionTrace {
        completed_once: current.completed_once.clone(),
        active_repeatable: current.active_repeatable.clone(),
        newly_completed: current
            .completed_once
            .iter()
            .copied()
            .filter(|stage_id| !previous.completed_once.contains(stage_id))
            .collect(),
        newly_queued_sites: current
            .queued_sites
            .iter()
            .filter(|site| !previous.queued_sites.contains(site))
            .cloned()
            .collect(),
        raised_targets: current
            .resource_targets
            .iter()
            .filter_map(|(resource, current_amount)| {
                let previous_amount = previous
                    .resource_targets
                    .get(resource)
                    .copied()
                    .unwrap_or(0);
                (*current_amount > previous_amount).then_some(AutonomyRaisedResourceTarget {
                    resource: resource_catalog.key(*resource).to_string(),
                    previous_amount,
                    current_amount: *current_amount,
                })
            })
            .collect(),
    })
}

fn collect_food_storage_amounts(
    storage: &SettlementStorageSummary,
    resource_catalog: &crate::gameplay::economy::ResourceCatalog,
) -> (u32, u32) {
    let fresh_food_owned: u32 = storage
        .iter()
        .filter(|(resource, _summary)| {
            resource_catalog.has_semantic(*resource, resource_semantics::FRESH_EDIBLE)
        })
        .map(|(_resource, summary)| summary.total_owned)
        .sum();
    let preserved_food_owned: u32 = storage
        .iter()
        .filter(|(resource, _summary)| {
            resource_catalog.has_semantic(*resource, resource_semantics::PRESERVED_EDIBLE)
        })
        .map(|(_resource, summary)| summary.total_owned)
        .sum();
    (fresh_food_owned, preserved_food_owned)
}

#[derive(Debug, Default)]
struct JobState {
    non_terminal_jobs: usize,
    open_jobs: usize,
    claimed_jobs: usize,
    claimed_non_recipe_jobs: usize,
    blocked_jobs: usize,
    blocked_workstation_output_jobs: usize,
    suspended_jobs: usize,
    active_job_counts: [usize; 10],
    active_hunt_jobs: usize,
}

#[derive(Debug, Default)]
struct UnattendedWorkstationState {
    passive_slots: usize,
    ready_to_unload_slots: usize,
    active_workers: usize,
}

fn collect_job_state(world: &mut World, settlement: Entity) -> JobState {
    let mut state = JobState::default();

    for (belongs_to, kind, lifecycle) in world
        .query_filtered::<(&BelongsToSettlement, &JobKind, &JobLifecycle), With<SettlementJob>>()
        .iter(world)
    {
        if belongs_to.settlement() != settlement {
            continue;
        }

        match lifecycle {
            JobLifecycle::Open => state.open_jobs += 1,
            JobLifecycle::Claimed => {
                state.claimed_jobs += 1;
                if *kind != JobKind::RecipeExecution {
                    state.claimed_non_recipe_jobs += 1;
                }
            }
            JobLifecycle::Blocked => {
                state.blocked_jobs += 1;
                if *kind == JobKind::HaulWorkstationOutputToStorage {
                    state.blocked_workstation_output_jobs += 1;
                }
            }
            JobLifecycle::Suspended => state.suspended_jobs += 1,
            JobLifecycle::Completed | JobLifecycle::Cancelled => {}
        }
        if lifecycle.is_terminal() {
            continue;
        }

        state.non_terminal_jobs += 1;
        increment_autonomy_job_count(&mut state.active_job_counts, *kind);
    }

    state.active_hunt_jobs = state.active_job_counts[1];
    state
}

fn collect_unattended_workstation_state(
    world: &mut World,
    settlement: Entity,
) -> UnattendedWorkstationState {
    let Some(recipe_catalog) = world
        .get_resource::<crate::gameplay::crafting::RecipeCatalog>()
        .cloned()
    else {
        return UnattendedWorkstationState::default();
    };

    let mut state = UnattendedWorkstationState::default();
    for (belongs_to, workbenches, active_workers) in world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::construction::workstation::WorkstationWorkbenchEntities,
            Option<&crate::gameplay::construction::components::ActiveWorkstationWorkers>,
        )>()
        .iter(world)
    {
        if belongs_to.settlement() != settlement {
            continue;
        }

        let mut has_unattended_assignment = false;
        for workbench in workbenches.iter() {
            let Some(assignment) = world
                .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment>(
                    workbench,
                )
                .copied()
            else {
                continue;
            };
            if assignment
                .recipe
                .definition(&recipe_catalog)
                .workstation_execution_mode()
                != crate::gameplay::crafting::WorkstationRecipeExecutionMode::Unattended
            {
                continue;
            }
            has_unattended_assignment = true;

            let Some(lifecycle) = world
                .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle>(
                    workbench,
                )
                .copied()
            else {
                continue;
            };
            if lifecycle.is_passive_processing() {
                state.passive_slots += 1;
            }
            if lifecycle.is_ready_to_unload() {
                state.ready_to_unload_slots += 1;
            }
        }

        if has_unattended_assignment {
            state.active_workers = state
                .active_workers
                .saturating_add(active_workers.copied().unwrap_or_default().0 as usize);
        }
    }

    state
}

#[derive(Debug, Default)]
struct CitizenState {
    total_citizens: usize,
    alive_citizens: usize,
    busy_workers: usize,
    citizen_move_targets: usize,
    citizen_routes: usize,
    max_hunger: u32,
    starvation_deaths: usize,
}

fn collect_citizen_state(world: &mut World, settlement: Entity) -> CitizenState {
    let mut state = CitizenState::default();

    for (belongs_to, life_state, death_record, needs, intention, has_move_target, has_route) in
        world
            .query_filtered::<(
                &BelongsToSettlement,
                &LifeState,
                Option<&DeathRecord>,
                Option<&Needs>,
                &CurrentIntention,
                Has<MoveToTarget>,
                Has<crate::gameplay::ai::NavigationRoute>,
            ), With<Citizen>>()
            .iter(world)
    {
        if belongs_to.settlement() != settlement {
            continue;
        }
        state.total_citizens += 1;
        if death_record.is_some_and(|record| record.reason == death_reason_ids::STARVATION) {
            state.starvation_deaths += 1;
        }
        if *life_state != LifeState::Alive {
            continue;
        }

        state.alive_citizens += 1;
        if let Some(needs) = needs {
            state.max_hunger = state
                .max_hunger
                .max(needs.get(need_ids::HUNGER).current.max(0.0).round() as u32);
        }
        if *intention != CurrentIntention::Idle {
            state.busy_workers += 1;
        }
        if has_move_target {
            state.citizen_move_targets += 1;
        }
        if has_route {
            state.citizen_routes += 1;
        }
    }

    state
}

fn count_unfinished_construction_sites(world: &mut World, settlement: Entity) -> usize {
    world
        .query_filtered::<(&BelongsToSettlement, &ConstructionState), With<ConstructionSite>>()
        .iter(world)
        .filter(|(belongs_to, state)| {
            belongs_to.settlement() == settlement && **state != ConstructionState::Completed
        })
        .count()
}

fn count_live_hunt_target_reservations(world: &mut World) -> usize {
    world
        .query_filtered::<(&Reservation, &ReservationState), With<ResourceReservation>>()
        .iter(world)
        .filter(|(reservation, state)| {
            state.is_active() && reservation.purpose == reservation_purposes::HUNT_TARGET
        })
        .count()
}

fn count_carcass_nodes(world: &mut World) -> usize {
    world
        .query_filtered::<Entity, With<Carcass>>()
        .iter(world)
        .count()
}

pub fn settlement_owned_resource_amount(
    world: &mut World,
    settlement: Entity,
    resource: crate::gameplay::settlement::ResourceId,
) -> u32 {
    world
        .query::<(&BelongsToSettlement, &Inventory)>()
        .iter(world)
        .filter(|(belongs_to, _inventory)| belongs_to.settlement() == settlement)
        .fold(0, |total, (_belongs_to, inventory)| {
            total.saturating_add(inventory.amount(resource))
        })
}

pub fn settlement_completed_recipe(
    world: &mut World,
    settlement: Entity,
    recipe: RecipeId,
) -> bool {
    settlement_completed_recipe_count(world, settlement, recipe) > 0
}

pub fn settlement_completed_recipe_count(
    world: &mut World,
    settlement: Entity,
    recipe: RecipeId,
) -> usize {
    world
        .query_filtered::<(
            &BelongsToSettlement,
            &JobKind,
            &JobLifecycle,
            Option<&JobRecipe>,
        ), With<SettlementJob>>()
        .iter(world)
        .filter(|(belongs_to, kind, lifecycle, job_recipe)| {
            belongs_to.settlement() == settlement
                && **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Completed
                && job_recipe.is_some_and(|job_recipe| *job_recipe == JobRecipe(recipe))
        })
        .count()
}

pub fn settlement_completed_job_kind(world: &mut World, settlement: Entity, kind: JobKind) -> bool {
    world
        .query_filtered::<(&BelongsToSettlement, &JobKind, &JobLifecycle), With<SettlementJob>>()
        .iter(world)
        .any(|(belongs_to, job_kind, lifecycle)| {
            belongs_to.settlement() == settlement
                && *job_kind == kind
                && *lifecycle == JobLifecycle::Completed
        })
}

pub fn snapshot_renewable_food_stock(
    world: &mut World,
) -> BTreeMap<Entity, AutonomyRenewableFoodStock> {
    let resource_catalog = crate::gameplay::economy::ResourceCatalog::load_from_assets().unwrap();
    world.insert_resource(resource_catalog.clone());
    let mut stock = BTreeMap::new();
    let roots = world
        .query_filtered::<Entity, With<ResourceNode>>()
        .iter(world)
        .collect::<Vec<_>>();
    let mut system_state = SystemState::<HarvestSourceResolver>::new(world);
    let resolver = system_state.get(world);
    let exploration = resolver.exploration_read();
    for root in roots {
        let Some(source) = resolver.harvest_source_facets_state(root) else {
            continue;
        };
        if exploration.is_some_and(|exploration| !source.is_known(exploration)) {
            continue;
        }
        for resource in source.resources().into_iter().filter(|resource| {
            resource_catalog.has_semantic(*resource, resource_semantics::RENEWABLE_FOOD)
        }) {
            let Some(resource_state) = source.resource_state(resource) else {
                continue;
            };
            if !resource_state
                .facets()
                .iter()
                .any(|facet| facet.renewal().is_some())
            {
                continue;
            }

            let Some(key) = resource_state.facets().first().map(|facet| facet.entity()) else {
                continue;
            };
            stock.insert(
                key,
                AutonomyRenewableFoodStock {
                    label: renewable_food_probe_label(&source, resource, &resource_catalog),
                    remaining: resource_state.total_remaining(),
                },
            );
        }
    }
    stock
}

pub fn snapshot_huntable_wildlife(world: &mut World) -> BTreeSet<Entity> {
    let wildlife_registry = world.resource::<WildlifeSpeciesRegistry>().clone();
    world
        .query_filtered::<(
            Entity,
            &WildlifeSpeciesId,
            &LifeState,
            Option<&LivingMaturityStage>,
        ), With<Wildlife>>()
        .iter(world)
        .filter_map(|(entity, species, life_state, maturity_stage)| {
            (*life_state == LifeState::Alive
                && wildlife_registry.is_huntable_at_stage(*species, maturity_stage.copied()))
            .then_some(entity)
        })
        .collect()
}

pub fn snapshot_settlement_reservations(world: &mut World, settlement: Entity) -> BTreeSet<Entity> {
    world
        .query_filtered::<(Entity, &BelongsToSettlement, &ReservationState), With<ResourceReservation>>()
        .iter(world)
        .filter_map(|(entity, belongs_to, state)| {
            (state.is_active() && belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect()
}

pub fn snapshot_settlement_fields(
    world: &mut World,
    settlement: Entity,
) -> BTreeMap<Entity, AutonomyFieldState> {
    world
        .query_filtered::<(
            Entity,
            &BelongsToSettlement,
            Option<&Name>,
            &FieldFootprint,
            &FieldLifecycleStage,
            &FieldSeasonalWorkState,
            &FieldHarvestState,
            Option<&FieldCellStates>,
        ), With<CultivatedField>>()
        .iter(world)
        .filter_map(
            |(
                entity,
                belongs_to,
                name,
                footprint,
                stage,
                work_state,
                harvest_state,
                field_cells,
            ): (
                Entity,
                &BelongsToSettlement,
                Option<&Name>,
                &FieldFootprint,
                &FieldLifecycleStage,
                &FieldSeasonalWorkState,
                &FieldHarvestState,
                Option<&FieldCellStates>,
            )| {
                let total_cells = u32::try_from(footprint.cells().len()).unwrap_or(u32::MAX);
                let plowed_cells = field_cells.map_or_else(
                    || u32::from(!matches!(*stage, FieldLifecycleStage::Fallow)) * total_cells,
                    |cells| cells.count_cells_with_completed_work_step(CropWorkKind::Plowing),
                );
                let prepared_cells = field_cells.map_or_else(
                    || u32::from(*stage == FieldLifecycleStage::Prepared) * total_cells,
                    |cells| cells.count_cells_in_stage(FieldLifecycleStage::Prepared),
                );
                let sown_cells = field_cells.map_or_else(
                    || {
                        u32::from(matches!(
                            *stage,
                            FieldLifecycleStage::Sown
                                | FieldLifecycleStage::Growing
                                | FieldLifecycleStage::Harvestable
                                | FieldLifecycleStage::Harvested
                        )) * total_cells
                    },
                    |cells| {
                        cells.count_cells_in_stage(FieldLifecycleStage::Sown)
                            + cells.count_cells_in_stage(FieldLifecycleStage::Growing)
                            + cells.count_cells_in_stage(FieldLifecycleStage::Harvestable)
                            + cells.count_cells_in_stage(FieldLifecycleStage::Harvested)
                    },
                );
                let tending_complete_cells = field_cells.map_or_else(
                    || u32::from(work_state.is_step_complete(CropWorkKind::Tending)) * total_cells,
                    |cells| cells.count_cells_with_completed_work_step(CropWorkKind::Tending),
                );
                let harvestable_cells = field_cells.map_or_else(
                    || {
                        u32::from(matches!(
                            *stage,
                            FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
                        )) * total_cells
                    },
                    |cells| {
                        cells.count_cells_in_stage(FieldLifecycleStage::Harvestable)
                            + cells.count_cells_in_stage(FieldLifecycleStage::Harvested)
                    },
                );
                let harvested_cells = field_cells.map_or_else(
                    || {
                        u32::from(
                            *stage == FieldLifecycleStage::Harvested
                                || harvest_state.harvested_units > 0,
                        ) * total_cells
                    },
                    |cells| cells.count_cells_in_stage(FieldLifecycleStage::Harvested),
                );
                (belongs_to.settlement() == settlement).then_some((
                    entity,
                    AutonomyFieldState {
                        label: name.map_or_else(
                            || format!("Field {entity:?}"),
                            |name| name.as_str().to_string(),
                        ),
                        stage: *stage,
                        total_cells,
                        plowed_cells,
                        prepared_cells,
                        sown_cells,
                        tending_complete_cells,
                        harvestable_cells,
                        harvested_cells,
                        plowed: plowed_cells > 0,
                        sown: sown_cells > 0,
                        harvest_ready: harvestable_cells > 0,
                        tending_complete: tending_complete_cells > 0,
                        harvested: harvested_cells > 0,
                    },
                ))
            },
        )
        .collect()
}

pub fn snapshot_claimed_field_work(
    world: &mut World,
    settlement: Entity,
) -> Vec<AutonomyClaimedFieldWork> {
    let mut claims = world
        .query_filtered::<(
            &BelongsToSettlement,
            &JobKind,
            &ClaimedByWorker,
            &JobSource,
            &FieldWorkStep,
            &FieldWorkCell,
        ), With<SettlementJob>>()
        .iter(world)
        .filter_map(|(belongs_to, kind, claimed_by, source, step, cell)| {
            if belongs_to.settlement() != settlement || *kind != JobKind::FieldWork {
                return None;
            }
            let field = match source.0 {
                crate::gameplay::jobs::JobEndpoint::Entity(field) => field,
                _ => return None,
            };
            Some(AutonomyClaimedFieldWork {
                field_label: world.get::<Name>(field).map_or_else(
                    || format!("Field {field:?}"),
                    |name| name.as_str().to_string(),
                ),
                worker_label: world.get::<Name>(claimed_by.worker()).map_or_else(
                    || format!("Worker {:?}", claimed_by.worker()),
                    |name| name.as_str().to_string(),
                ),
                step: *step,
                target_cell: cell.grid_position(),
            })
        })
        .collect::<Vec<_>>();

    claims.sort_by(|left, right| {
        (
            left.field_label.as_str(),
            left.step,
            left.target_cell.0.y,
            left.target_cell.0.x,
            left.worker_label.as_str(),
        )
            .cmp(&(
                right.field_label.as_str(),
                right.step,
                right.target_cell.0.y,
                right.target_cell.0.x,
                right.worker_label.as_str(),
            ))
    });
    claims
}

fn collect_settlement_shortages(
    world: &World,
    settlement: Entity,
    fresh_food_owned: u32,
    preserved_food_owned: u32,
    living_population: u32,
) -> Vec<AutonomyResourceShortage> {
    let Some(targets) = world.get::<SettlementResourceTargets>(settlement) else {
        return Vec::new();
    };
    let resource_catalog = world.resource::<crate::gameplay::economy::ResourceCatalog>();

    let mut shortages = targets
        .iter()
        .filter_map(|(resource, target)| {
            let owned = world
                .get::<SettlementStorageSummary>(settlement)
                .and_then(|summary| summary.get(resource))
                .map_or(0, |summary| summary.total_owned);
            let amount = target.saturating_sub(owned);
            (amount > 0).then_some(AutonomyResourceShortage { resource, amount })
        })
        .collect::<Vec<_>>();
    let food_plan = derive_food_reserve_plan(targets, living_population);
    let fresh_gap = food_plan
        .fresh_edible_target
        .saturating_sub(fresh_food_owned);
    if fresh_gap > 0 {
        shortages.push(AutonomyResourceShortage {
            resource: resource_catalog.resolve("berries").unwrap(),
            amount: fresh_gap,
        });
    }
    let preserved_gap = food_plan
        .preserved_edible_target
        .saturating_sub(preserved_food_owned);
    if preserved_gap > 0 {
        shortages.push(AutonomyResourceShortage {
            resource: resource_catalog.resolve("dried_fish").unwrap(),
            amount: preserved_gap,
        });
    }
    shortages.sort_by(|left, right| {
        right
            .amount
            .cmp(&left.amount)
            .then_with(|| left.resource.raw().cmp(&right.resource.raw()))
    });
    shortages
}

fn increment_autonomy_job_count(counts: &mut [usize; 10], kind: JobKind) {
    let index = match kind {
        JobKind::Harvest => 0,
        JobKind::Hunt => 1,
        JobKind::ForestryWork => 2,
        JobKind::FieldWork => 3,
        JobKind::HaulToPublicStorage => 4,
        JobKind::HaulToConstruction => 5,
        JobKind::ConstructionWork => 6,
        JobKind::HaulToWorkstationInput => 7,
        JobKind::RecipeExecution => 8,
        JobKind::HaulWorkstationOutputToStorage => 9,
    };
    counts[index] += 1;
}

fn autonomy_job_counts_from_totals(counts: [usize; 10]) -> Vec<AutonomyJobCount> {
    [
        JobKind::Harvest,
        JobKind::Hunt,
        JobKind::ForestryWork,
        JobKind::FieldWork,
        JobKind::HaulToPublicStorage,
        JobKind::HaulToConstruction,
        JobKind::ConstructionWork,
        JobKind::HaulToWorkstationInput,
        JobKind::RecipeExecution,
        JobKind::HaulWorkstationOutputToStorage,
    ]
    .into_iter()
    .zip(counts)
    .filter_map(|(kind, count)| (count > 0).then_some(AutonomyJobCount { kind, count }))
    .collect()
}

pub fn renewable_food_trace(
    stock: &BTreeMap<Entity, AutonomyRenewableFoodStock>,
) -> Vec<AutonomyRenewableFoodStock> {
    let mut trace = stock.values().cloned().collect::<Vec<_>>();
    trace.sort();
    trace
}

pub fn snapshot_forest_lifecycle_stock(
    world: &mut World,
) -> BTreeMap<String, AutonomyForestLifecycleStock> {
    let resource_catalog = world
        .get_resource::<ResourceCatalog>()
        .cloned()
        .unwrap_or_else(|| {
            ResourceCatalog::load_from_assets()
                .expect("autonomy runtime probes should load the resource catalog")
        });
    let node_catalog = world
        .get_resource::<NodeCatalog>()
        .cloned()
        .unwrap_or_else(|| {
            NodeCatalog::load_from_assets(&resource_catalog)
                .expect("autonomy runtime probes should load the node catalog")
        });
    let mut stock = BTreeMap::new();

    for (kind, position, stage) in world
        .query::<(&ResourceNodeKind, &GridPosition, &ForestLifecycleStage)>()
        .iter(world)
    {
        if kind
            .definition(&node_catalog)
            .forest_lifecycle_policy()
            .is_none()
        {
            continue;
        }
        let label = resource_node_probe_label_with_catalog(&node_catalog, *kind, *position);
        stock.insert(
            label.clone(),
            AutonomyForestLifecycleStock {
                label,
                stage: Some(*stage),
                pending_transition: None,
            },
        );
    }

    for pending in world.query::<&PendingWholeNodeRespawn>().iter(world) {
        let Some(next_stage) = pending.respawn_forest_stage() else {
            continue;
        };
        if pending
            .kind()
            .definition(&node_catalog)
            .forest_lifecycle_policy()
            .is_none()
        {
            continue;
        }
        let label = resource_node_probe_label_with_catalog(
            &node_catalog,
            pending.kind(),
            pending.position(),
        );
        stock
            .entry(label.clone())
            .and_modify(|entry| entry.pending_transition = Some(next_stage))
            .or_insert(AutonomyForestLifecycleStock {
                label,
                stage: None,
                pending_transition: Some(next_stage),
            });
    }

    stock
}

const STONE_PRESSURE_NODE_NAMES: [&str; 2] = ["East Stone Outcrop", "Far Stone Outcrop"];

fn resource_node_probe_label(kind: ResourceNodeKind, position: GridPosition) -> String {
    let resource_catalog = crate::gameplay::economy::ResourceCatalog::load_from_assets().unwrap();
    let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)
        .expect("autonomy runtime labels should load the node catalog");
    resource_node_probe_label_with_catalog(&node_catalog, kind, position)
}

fn resource_node_probe_label_with_catalog(
    node_catalog: &NodeCatalog,
    kind: ResourceNodeKind,
    position: GridPosition,
) -> String {
    format!(
        "{} ({}, {})",
        kind.label(node_catalog),
        position.0.x,
        position.0.y
    )
}

fn renewable_food_probe_label(
    source: &HarvestSourceFacetsState,
    resource: crate::gameplay::settlement::ResourceId,
    resource_catalog: &crate::gameplay::economy::ResourceCatalog,
) -> String {
    let label = resource_node_probe_label(source.kind(), source.position());
    let renewable_resource_count = source
        .resources()
        .into_iter()
        .filter(|candidate| {
            resource_catalog.has_semantic(*candidate, resource_semantics::RENEWABLE_FOOD)
        })
        .count();
    if renewable_resource_count > 1 {
        format!("{label} [{}]", resource_catalog.label(resource))
    } else {
        label
    }
}

fn stone_pressure_node_label(position: GridPosition) -> Option<&'static str> {
    match (position.0.x, position.0.y) {
        (32, 18) => Some(STONE_PRESSURE_NODE_NAMES[0]),
        (36, 19) => Some(STONE_PRESSURE_NODE_NAMES[1]),
        _ => None,
    }
}

pub fn snapshot_stone_pressure_stock(
    world: &mut World,
) -> BTreeMap<Entity, AutonomyPressureNodeStock> {
    let mut stock = BTreeMap::new();
    let resource_catalog = world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .clone();
    let stone = resource_catalog.resolve("stone").unwrap();
    let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)
        .expect("autonomy runtime probes should load the node catalog");
    let stone_outcrop = node_catalog
        .resolve("stone_outcrop_harvest")
        .expect("autonomy runtime probes should resolve the authored stone outcrop node");
    let roots = world
        .query_filtered::<Entity, With<ResourceNode>>()
        .iter(world)
        .collect::<Vec<_>>();
    let mut system_state = SystemState::<HarvestSourceResolver>::new(world);
    let resolver = system_state.get(world);
    for root in roots {
        let Some(source) = resolver.harvest_source_facets_state(root) else {
            continue;
        };
        let Some(label) = stone_pressure_node_label(source.position()) else {
            continue;
        };
        let Some(resource_state) = source.resource_state(stone) else {
            continue;
        };
        if source.kind() != stone_outcrop {
            continue;
        }

        stock.insert(
            source.root(),
            AutonomyPressureNodeStock {
                label: label.to_string(),
                remaining: resource_state.total_remaining(),
            },
        );
    }
    stock
}

pub fn stone_pressure_trace(
    stock: &BTreeMap<Entity, AutonomyPressureNodeStock>,
) -> Vec<AutonomyPressureNodeStock> {
    let mut trace = stock.values().cloned().collect::<Vec<_>>();
    trace.sort();
    trace
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::catalog::vanilla_ids::node_kinds;
    use crate::gameplay::economy::test_support::test_node_kind;
    use crate::gameplay::economy::{
        AuthoredRenewalSpec, NodeCatalog, ResourceCatalog, ResourceNodeRenewal, ResourceNodeStock,
        test_id,
    };
    use crate::gameplay::world::{
        ForestLifecycleStage, GameTime, GameTimeDuration, HarvestFacetSeed, NavigationGrid,
        PendingWholeNodeRespawn, ResourceNodeRootBundle, WholeNodeRespawnTemplate, WorldMap,
    };

    #[test]
    fn renewable_food_snapshot_tracks_multiple_resources_on_one_root() {
        let mut world = World::new();
        let berry_renewal = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(24));
        let root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 2),
                node_kinds::LOOSE_PILE,
            ),))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 4),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(berry_renewal),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    berry_renewal.max_ready(),
                    berry_renewal.regrow_amount(),
                    berry_renewal.regrow_interval(),
                )),
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        let fish_renewal = ResourceNodeRenewal::new(4, 1, GameTimeDuration::from_hours(16));
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("raw_fish"), 2),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(fish_renewal),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    fish_renewal.max_ready(),
                    fish_renewal.regrow_amount(),
                    fish_renewal.regrow_interval(),
                )),
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );

        let stock = snapshot_renewable_food_stock(&mut world);
        let labels = renewable_food_trace(&stock)
            .into_iter()
            .map(|entry| (entry.label, entry.remaining))
            .collect::<Vec<_>>();

        assert_eq!(
            labels,
            vec![
                ("Loose Pile (2, 2) [Berries]".to_string(), 4),
                ("Loose Pile (2, 2) [Raw Fish]".to_string(), 2),
            ]
        );
    }

    #[test]
    fn renewable_food_snapshot_filters_undiscovered_fishing_spots() {
        let mut world = World::new();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(12, 12), 1)));
        let berry_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(2, 2),
                test_node_kind("berry_bush"),
            ),))
            .id();
        let berry_renewal = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(24));
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            berry_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("berries"), 4),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(berry_renewal),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    berry_renewal.max_ready(),
                    berry_renewal.regrow_amount(),
                    berry_renewal.regrow_interval(),
                )),
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        let fishing_root = world
            .spawn((ResourceNodeRootBundle::new(
                GridPosition::new(8, 8),
                test_node_kind("fishing_spot"),
            ),))
            .id();
        let fishing_renewal = ResourceNodeRenewal::new(4, 1, GameTimeDuration::from_hours(16));
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            &mut world,
            fishing_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("raw_fish"), 2),
                access: crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank"),
                renewal: Some(fishing_renewal),
                authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                    fishing_renewal.max_ready(),
                    fishing_renewal.regrow_amount(),
                    fishing_renewal.regrow_interval(),
                )),
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            &mut world,
            [GridPosition::new(2, 2)],
        );

        let stock = snapshot_renewable_food_stock(&mut world);
        let labels = renewable_food_trace(&stock)
            .into_iter()
            .map(|entry| (entry.label, entry.remaining))
            .collect::<Vec<_>>();

        assert_eq!(labels, vec![("Berry Bush (2, 2)".to_string(), 4)]);

        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            &mut world,
            [GridPosition::new(2, 2), GridPosition::new(8, 8)],
        );

        let stock = snapshot_renewable_food_stock(&mut world);
        let labels = renewable_food_trace(&stock)
            .into_iter()
            .map(|entry| (entry.label, entry.remaining))
            .collect::<Vec<_>>();

        assert_eq!(
            labels,
            vec![
                ("Berry Bush (2, 2)".to_string(), 4),
                ("Fishing Spot (8, 8)".to_string(), 2),
            ]
        );
    }

    #[test]
    fn forest_lifecycle_snapshot_tracks_live_stage_and_pending_transition_by_slot() {
        let mut world = World::new();
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        world.insert_resource(resource_catalog);
        world.insert_resource(node_catalog.clone());

        let apple_tree = test_node_kind("apple_tree");
        let stump = world
            .spawn((
                ResourceNodeRootBundle::new(GridPosition::new(4, 4), apple_tree),
                ForestLifecycleStage::Stump,
            ))
            .id();
        world.spawn(PendingWholeNodeRespawn::new(
            GridPosition::new(4, 4),
            apple_tree,
            GameTime::default(),
            WholeNodeRespawnTemplate::new(
                apple_tree
                    .definition(&node_catalog)
                    .whole_node_respawn_policy()
                    .unwrap(),
                vec![HarvestFacetSeed {
                    stock: ResourceNodeStock::new(test_id("sticks"), 4),
                    access: crate::gameplay::economy::test_harvest_access_requirement(
                        "adjacent_walkable",
                    ),
                    renewal: None,
                    authored_renewal_profile: None,
                    seasonal_profile: None,
                    seasonal_state: None,
                    annual_restock: None,
                    harvest_work: None,
                }],
            ),
            Some(stump),
            Some(ForestLifecycleStage::Sapling),
        ));

        let stock = snapshot_forest_lifecycle_stock(&mut world);
        let entry = stock
            .get("Apple Tree (4, 4)")
            .expect("snapshot should label the authored apple tree slot");

        assert_eq!(entry.stage, Some(ForestLifecycleStage::Stump));
        assert_eq!(
            entry.pending_transition,
            Some(ForestLifecycleStage::Sapling)
        );
    }

    #[test]
    fn autonomy_progression_trace_reports_completed_stages_sites_and_targets() {
        let resource_catalog = crate::gameplay::economy::test_support::test_resource_catalog();
        let previous = AutonomyProgressionSnapshot {
            completed_once: vec![],
            active_repeatable: vec![],
            queued_sites: vec![],
            resource_targets: BTreeMap::from([(test_id("sticks"), 24)]),
        };
        let queued_site = AutonomyProgressionSite {
            building: "storage_hut".to_string(),
            position: GridPosition::new(5, 7),
        };
        let current = AutonomyProgressionSnapshot {
            completed_once: vec!["second_wave"],
            active_repeatable: vec![],
            queued_sites: vec![queued_site.clone()],
            resource_targets: BTreeMap::from([(test_id("sticks"), 176), (test_id("stone"), 96)]),
        };

        let trace =
            autonomy_progression_trace(Some(&previous), Some(&current), &resource_catalog).unwrap();
        let mut raised_targets = trace.raised_targets.clone();
        raised_targets.sort_unstable_by(|left, right| left.resource.cmp(&right.resource));

        assert_eq!(trace.completed_once, vec!["second_wave"]);
        assert_eq!(trace.newly_completed, vec!["second_wave"]);
        assert_eq!(trace.newly_queued_sites, vec![queued_site]);
        assert_eq!(
            raised_targets,
            vec![
                AutonomyRaisedResourceTarget {
                    resource: "sticks".to_string(),
                    previous_amount: 24,
                    current_amount: 176,
                },
                AutonomyRaisedResourceTarget {
                    resource: "stone".to_string(),
                    previous_amount: 0,
                    current_amount: 96,
                },
            ]
        );
    }
}
