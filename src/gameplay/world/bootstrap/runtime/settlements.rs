use bevy::ecs::relationship::RelatedSpawnerCommands;

use super::super::loaded::{
    LoadedScenarioCitizen, LoadedScenarioHousehold, LoadedScenarioResourceAmount,
    LoadedScenarioSettlement, LoadedWorkstationBufferSeed,
};
use super::super::spec::{LaborPrioritySpec, ScenarioSettlementControlKind};
use super::clock::BootstrapClockContext;
use super::progression::ScenarioProgressionState;
use crate::gameplay::ai;
use crate::gameplay::construction::prelude::BuildingContentId;
use crate::gameplay::economy::{self};
use crate::gameplay::settlement::{self};
use crate::gameplay::world::{GameTime, GameTimeConfig, GridPosition};
use crate::prelude::*;

pub(super) struct WorldBootstrapSettlementsPlugin;

impl Plugin for WorldBootstrapSettlementsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            build_bootstrap_settlements.in_set(super::WorldBootstrapStartupSet::Settlements),
        );
    }
}

fn build_bootstrap_settlements(
    mut commands: Commands,
    bootstrap_state: Option<Res<super::WorldBootstrapRuntimeResource>>,
    resource_catalog: Res<economy::ResourceCatalog>,
) {
    let Some(bootstrap_state) =
        super::world_bootstrap_state(bootstrap_state.as_deref(), "build bootstrap settlements")
    else {
        return;
    };
    let Some(map_entity) =
        super::world_bootstrap_map_entity(bootstrap_state, "build bootstrap settlements")
    else {
        return;
    };
    let loaded_manifest = bootstrap_state.loaded_manifest();
    let economy_tuning = bootstrap_state.economy_tuning();
    commands
        .entity(map_entity)
        .with_related_entities::<ChildOf>(|map_children| {
            spawn_settlements(
                map_children,
                loaded_manifest.settlements.as_ref(),
                &resource_catalog,
                &economy_tuning,
                bootstrap_state.bootstrap_clock(),
            );
        });
}

pub(super) fn spawn_settlements(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    settlements: &[LoadedScenarioSettlement],
    resource_catalog: &economy::ResourceCatalog,
    economy_tuning: &economy::EconomyTuning,
    clock: BootstrapClockContext,
) {
    for settlement_definition in settlements {
        spawn_settlement(
            map_children,
            settlement_definition,
            resource_catalog,
            economy_tuning,
            clock,
        );
    }
}

fn spawn_settlement(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    definition: &LoadedScenarioSettlement,
    resource_catalog: &economy::ResourceCatalog,
    economy_tuning: &economy::EconomyTuning,
    clock: BootstrapClockContext,
) {
    let game_time = clock.game_time();
    let game_time_config = clock.game_time_config();
    let resource_targets = build_resource_targets(
        definition.control,
        &definition.resource_targets,
        resource_catalog,
    );

    let mut settlement_entity = map_children.spawn((
        settlement::SettlementBundle::new(definition.id, definition.settlement_name.to_string()),
        resource_targets,
        build_unlock_state(&definition.unlocks),
        definition.position,
        definition.spawn_slot,
    ));
    match definition.control {
        ScenarioSettlementControlKind::PlayerControlled => {
            settlement_entity.insert(settlement::PlayerControlledSettlement);
        }
        ScenarioSettlementControlKind::AiControlled => {
            settlement_entity.insert(settlement::AiControlledSettlement);
        }
    }
    let settlement = settlement_entity.id();

    if let Some(priorities) = build_labor_priorities(&definition.labor_priorities) {
        map_children
            .commands()
            .entity(settlement)
            .insert(priorities);
    }
    if !definition.progression_stages.is_empty() {
        map_children
            .commands()
            .entity(settlement)
            .insert(ScenarioProgressionState::default());
    }

    let mut build_queue = settlement::SettlementBuildQueue::default();
    for site in definition.sites.iter() {
        let site_entity = map_children
            .spawn((
                settlement::ConstructionSiteBundle::new(settlement),
                site.position,
                crate::gameplay::construction::prelude::ConstructionTarget(
                    site.target.as_ref().into(),
                ),
                site.state,
            ))
            .id();
        build_queue.push(settlement::QueuedBuildOrder {
            building: site.target.as_ref().into(),
            site: site_entity,
        });
    }

    let mut building_entities = Vec::with_capacity(definition.buildings.len());
    for building in definition.buildings.iter() {
        let building_entity = map_children
            .spawn((
                settlement::BuildingBundle::new(
                    settlement,
                    BuildingContentId::from(building.kind.as_ref()),
                ),
                building.position,
            ))
            .id();
        building_entities.push(building_entity);
        if let Some(buffers) = build_workstation_buffers(
            &definition.workstation_buffer_seeds,
            building.position,
            game_time,
            &game_time_config,
            resource_catalog,
            economy_tuning,
        ) {
            map_children.commands().entity(building_entity).insert(
                crate::gameplay::construction::workstation::InitialWorkstationBuffers(buffers),
            );
        }
    }

    spawn_storage_anchors(
        map_children,
        settlement,
        definition,
        game_time,
        &game_time_config,
        resource_catalog,
        economy_tuning,
    );
    spawn_seeded_households(
        map_children,
        settlement,
        &definition.households,
        &building_entities,
        definition.needs.clone(),
    );

    map_children
        .commands()
        .entity(settlement)
        .insert(build_queue);
}

fn spawn_storage_anchors(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    settlement: Entity,
    definition: &LoadedScenarioSettlement,
    game_time: GameTime,
    game_time_config: &GameTimeConfig,
    resource_catalog: &economy::ResourceCatalog,
    economy_tuning: &economy::EconomyTuning,
) {
    for anchor in definition.storage_anchors.iter() {
        let inventory = build_inventory(
            &anchor.contents,
            game_time,
            game_time_config,
            resource_catalog,
            economy_tuning,
        );
        if anchor.starter_stash {
            map_children.spawn((
                settlement::StarterStashBundle::new(settlement),
                anchor.position,
                inventory,
                anchor.access,
            ));
        } else {
            map_children.spawn((
                settlement::BelongsToSettlement(settlement),
                inventory,
                anchor.access,
                anchor.position,
            ));
        }
    }
}

fn spawn_seeded_households(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    settlement: Entity,
    households: &[LoadedScenarioHousehold],
    buildings: &[Entity],
    shared_needs: Option<ai::Needs>,
) {
    for household_spec in households {
        let household = map_children
            .spawn(settlement::HouseholdBundle::new(settlement))
            .id();
        if let Some(residence_building_index) = household_spec.residence_building_index {
            let residence = buildings[residence_building_index];
            map_children
                .commands()
                .entity(household)
                .insert(settlement::HouseholdResidence(residence));
        }

        let citizen_entities = spawn_household_citizens(
            map_children,
            settlement,
            household,
            &household_spec.citizens,
            shared_needs.clone(),
        );
        apply_household_family_links(map_children, household, household_spec, &citizen_entities);
    }
}

fn spawn_household_citizens(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    settlement: Entity,
    household: Entity,
    citizens: &[LoadedScenarioCitizen],
    shared_needs: Option<ai::Needs>,
) -> Vec<Entity> {
    let mut citizen_entities = Vec::with_capacity(citizens.len());

    for citizen in citizens {
        let mut citizen_entity = map_children.spawn((
            settlement::CitizenBundle::new_with_details(
                citizen.name.to_string(),
                settlement,
                citizen.life_stage,
                citizen.sex,
            ),
            settlement::BelongsToHousehold(household),
            citizen.position,
        ));
        if let Some(needs) = &shared_needs {
            citizen_entity.insert(needs.clone());
        }
        if citizen.life_stage == settlement::CitizenLifeStage::Child {
            citizen_entity.insert(settlement::ChildMaturation::new(
                settlement::DEFAULT_CHILD_MATURATION_DURATION,
            ));
        }
        let citizen_entity = citizen_entity.id();
        citizen_entities.push(citizen_entity);
    }

    citizen_entities
}

fn apply_household_family_links(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    household: Entity,
    household_spec: &LoadedScenarioHousehold,
    citizen_entities: &[Entity],
) {
    let mut family_updates = BTreeMap::<Entity, settlement::CitizenFamily>::new();

    if let Some(couple_spec) = household_spec.birth_couple {
        let first_parent = citizen_entities[couple_spec.first_parent_index];
        let second_parent = citizen_entities[couple_spec.second_parent_index];
        family_updates
            .entry(first_parent)
            .or_default()
            .set_partner(Some(second_parent));
        family_updates
            .entry(second_parent)
            .or_default()
            .set_partner(Some(first_parent));
        map_children.commands().entity(household).insert(
            settlement::HouseholdGrowthState::default().with_couple(
                settlement::HouseholdCouple::new(first_parent, second_parent),
            ),
        );
    }

    for (index, citizen) in household_spec.citizens.iter().enumerate() {
        if citizen.parent_indices.iter().all(Option::is_none) {
            continue;
        }

        let citizen_entity = citizen_entities[index];
        let mut parent_slots = [None, None];
        for (slot, parent_index) in citizen.parent_indices.iter().enumerate() {
            parent_slots[slot] = parent_index.map(|parent_index| citizen_entities[parent_index]);
        }
        family_updates
            .entry(citizen_entity)
            .or_default()
            .set_parents(parent_slots);
    }

    for (citizen, family) in family_updates {
        map_children.commands().entity(citizen).insert(family);
    }
}

fn build_resource_targets(
    control: ScenarioSettlementControlKind,
    targets_to_set: &[LoadedScenarioResourceAmount],
    resource_catalog: &economy::ResourceCatalog,
) -> settlement::SettlementResourceTargets {
    let mut targets = default_resource_targets(control, resource_catalog);

    for target in targets_to_set {
        targets.set(target.resource, target.amount);
    }

    targets
}

fn build_unlock_state(unlocks: &[Unlock]) -> settlement::SettlementUnlockState {
    let mut unlock_state = settlement::SettlementUnlockState::default();

    for unlock in unlocks {
        unlock_state.unlock(unlock);
    }

    unlock_state
}

fn build_inventory(
    supplies: &[LoadedScenarioResourceAmount],
    current_time: GameTime,
    game_time_config: &GameTimeConfig,
    resource_catalog: &economy::ResourceCatalog,
    economy_tuning: &economy::EconomyTuning,
) -> economy::Inventory {
    let mut inventory = economy::Inventory::default();

    for supply in supplies {
        inventory.add(
            supply.resource,
            supply.amount,
            current_time,
            game_time_config,
            resource_catalog,
            economy_tuning,
        );
    }

    inventory
}

fn default_resource_targets(
    control: ScenarioSettlementControlKind,
    resource_catalog: &economy::ResourceCatalog,
) -> settlement::SettlementResourceTargets {
    match control {
        ScenarioSettlementControlKind::PlayerControlled => {
            settlement::SettlementResourceTargets::from_catalog(resource_catalog)
        }
        ScenarioSettlementControlKind::AiControlled => {
            settlement::SettlementResourceTargets::dormant_outpost(resource_catalog)
        }
    }
}

fn build_labor_priorities(
    priorities_to_set: &[LaborPrioritySpec],
) -> Option<settlement::SettlementLaborPriorities> {
    if priorities_to_set.is_empty() {
        return None;
    }

    let mut priorities = settlement::SettlementLaborPriorities::default();
    for priority in priorities_to_set {
        priorities.set(priority.category, priority.priority);
    }

    Some(priorities)
}

fn build_workstation_buffers(
    seeds: &[LoadedWorkstationBufferSeed],
    building_position: GridPosition,
    current_time: GameTime,
    game_time_config: &GameTimeConfig,
    resource_catalog: &economy::ResourceCatalog,
    economy_tuning: &economy::EconomyTuning,
) -> Option<crate::gameplay::construction::workstation::WorkstationBuffers> {
    let seed = seeds
        .iter()
        .find(|seed| seed.building_position == building_position)?;
    let mut buffers = crate::gameplay::construction::workstation::WorkstationBuffers::default();

    for input in seed.inputs.iter() {
        buffers.input_mut().add(
            input.resource,
            input.amount,
            current_time,
            game_time_config,
            resource_catalog,
            economy_tuning,
        );
    }

    Some(buffers)
}

#[cfg(test)]
mod tests {

    use bevy::ecs::world::CommandQueue;

    use super::*;
    use crate::gameplay::catalog::install_gameplay_catalogs;
    use crate::gameplay::settlement::{
        AiControlledSettlement, PlayerControlledSettlement, Settlement, StarterStash,
    };
    use crate::gameplay::world::bootstrap::loaded::LoadedScenarioStorageAnchor;
    use crate::gameplay::world::{Season, SettlementSpawnSlot};

    fn synthetic_loaded_settlement(
        id: u64,
        control: ScenarioSettlementControlKind,
        spawn_slot: u8,
        starter_stash: bool,
    ) -> LoadedScenarioSettlement {
        LoadedScenarioSettlement {
            id: settlement::SettlementId::new(id),
            settlement_name: format!("Synthetic Settlement {id}").into_boxed_str(),
            control,
            bootstrap_policy: None,
            position: GridPosition::new(id as i32, id as i32),
            spawn_slot: SettlementSpawnSlot(spawn_slot),
            citizen_count: 0,
            household_count: 0,
            households: Arc::from([]),
            buildings: Arc::from([]),
            sites: Arc::from([]),
            storage_anchors: Arc::from([LoadedScenarioStorageAnchor {
                position: GridPosition::new(id as i32, id as i32),
                access: economy::StorageAccess::Public,
                contents: Arc::from([]),
                starter_stash,
            }]),
            resource_targets: Arc::from([]),
            unlocks: Arc::from([]),
            needs: None,
            labor_priorities: Arc::from([]),
            workstation_buffer_seeds: Arc::from([]),
            progression_stages: Arc::from([]),
        }
    }

    fn spawn_synthetic_settlements(settlements: &[LoadedScenarioSettlement]) -> World {
        let mut world = World::default();
        install_gameplay_catalogs(&mut world)
            .expect("test worlds should install gameplay catalogs before settlement spawning");
        let parent = world.spawn_empty().id();
        let resource_catalog = world.resource::<economy::ResourceCatalog>().clone();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            commands
                .entity(parent)
                .with_related_entities::<ChildOf>(|map_children| {
                    spawn_settlements(
                        map_children,
                        settlements,
                        &resource_catalog,
                        economy::EconomyTuning::fallback(),
                        BootstrapClockContext::new(Season::Spring, GameTimeConfig::default(), None),
                    );
                });
        }
        queue.apply(&mut world);
        world
    }

    #[test]
    fn spawn_settlements_supports_single_player_worlds() {
        let mut world = spawn_synthetic_settlements(&[synthetic_loaded_settlement(
            1,
            ScenarioSettlementControlKind::PlayerControlled,
            0,
            true,
        )]);

        assert_eq!(
            world
                .query_filtered::<Entity, With<Settlement>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<PlayerControlledSettlement>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<AiControlledSettlement>>()
                .iter(&world)
                .count(),
            0
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<StarterStash>>()
                .iter(&world)
                .count(),
            1
        );
        let (id, slot) = world
            .query_filtered::<(&settlement::SettlementId, &SettlementSpawnSlot), With<Settlement>>()
            .single(&world)
            .expect("single-settlement bootstrap should expose one settlement entity");
        assert_eq!(id.raw(), 1);
        assert_eq!(slot.0, 0);
    }
}
