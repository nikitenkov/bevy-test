use super::*;

use crate::gameplay::farming::{
    CropCatalog, CropDefinition, CropWorkKind, CultivatedField, FieldCellState, FieldCellStates,
    FieldCrop, FieldFootprint, FieldHarvestState, FieldLifecycleStage, FieldSeasonalWorkState,
    project_field_aggregate_from_cells,
};
use crate::gameplay::jobs::{
    FieldWorkCell, FieldWorkStep, JobEndpoint, JobKind, JobLifecycle, JobSource,
};
use crate::gameplay::settlement::{BelongsToSettlement, SettlementJob};
use crate::gameplay::world::GridPosition;

#[cfg(test)]
use crate::gameplay::economy::ResourceCatalog;
#[cfg(test)]
use crate::gameplay::farming::CropId;
#[cfg(test)]
use crate::gameplay::settlement::{SettlementBundle, SettlementId, SettlementJobBundle};
#[cfg(test)]
use crate::gameplay::world::{GridRect, Season, WorldSeasonState};

pub fn collect_farming_invariant_violations(world: &mut World, violations: &mut Vec<String>) {
    let fallback_catalog = crate::gameplay::catalog::load_gameplay_catalogs_from_assets()
        .expect("runtime invariants should load gameplay catalogs from assets")
        .crop_catalog;
    let crop_catalog = world
        .get_resource::<CropCatalog>()
        .cloned()
        .unwrap_or(fallback_catalog);
    collect_field_invariant_violations(world, &crop_catalog, violations);
    collect_field_job_invariant_violations(world, violations);
}

fn collect_field_invariant_violations(
    world: &mut World,
    crop_catalog: &CropCatalog,
    violations: &mut Vec<String>,
) {
    let fields = {
        let mut query = world.query_filtered::<(
            Entity,
            Option<&BelongsToSettlement>,
            Option<&FieldCrop>,
            Option<&FieldFootprint>,
            Option<&FieldCellStates>,
            Option<&FieldLifecycleStage>,
            Option<&FieldSeasonalWorkState>,
            Option<&FieldHarvestState>,
        ), With<CultivatedField>>();
        query
            .iter(world)
            .map(
                |(
                    entity,
                    belongs_to,
                    crop,
                    footprint,
                    cell_states,
                    stage,
                    work_state,
                    harvest_state,
                )| {
                    (
                        entity,
                        belongs_to.map(|belongs_to| belongs_to.settlement()),
                        crop.copied(),
                        footprint.cloned(),
                        cell_states.cloned(),
                        stage.copied(),
                        work_state.cloned(),
                        harvest_state.copied(),
                    )
                },
            )
            .collect::<Vec<_>>()
    };

    let mut occupied_fields = Vec::<(Entity, Vec<GridPosition>)>::new();

    for (entity, settlement, crop, footprint, cell_states, stage, work_state, harvest_state) in
        &fields
    {
        if settlement.is_none() {
            violations.push(format!(
                "cultivated field {} is missing BelongsToSettlement",
                describe_entity(world, *entity)
            ));
        }

        let Some(footprint) = footprint else {
            violations.push(format!(
                "cultivated field {} is missing FieldFootprint",
                describe_entity(world, *entity)
            ));
            continue;
        };

        if footprint.is_empty() {
            violations.push(format!(
                "cultivated field {} has an empty footprint",
                describe_entity(world, *entity)
            ));
        } else {
            occupied_fields.push((*entity, footprint.cells()));
        }

        if let Some(cell_states) = cell_states {
            validate_field_cell_roster(world, *entity, footprint, cell_states, violations);
        } else {
            violations.push(format!(
                "cultivated field {} is missing FieldCellStates",
                describe_entity(world, *entity)
            ));
        }

        let Some(field_crop) = crop else {
            violations.push(format!(
                "cultivated field {} is missing FieldCrop",
                describe_entity(world, *entity)
            ));
            continue;
        };

        let Some(stage) = stage else {
            violations.push(format!(
                "cultivated field {} is missing FieldLifecycleStage",
                describe_entity(world, *entity)
            ));
            continue;
        };
        let Some(work_state) = work_state else {
            violations.push(format!(
                "cultivated field {} is missing FieldSeasonalWorkState",
                describe_entity(world, *entity)
            ));
            continue;
        };
        let Some(harvest_state) = harvest_state else {
            violations.push(format!(
                "cultivated field {} is missing FieldHarvestState",
                describe_entity(world, *entity)
            ));
            continue;
        };

        let Some(crop_definition) = crop_catalog.try_definition(field_crop.0) else {
            violations.push(format!(
                "cultivated field {} references unknown crop `{}`",
                describe_entity(world, *entity),
                crop_catalog.key(field_crop.0).unwrap_or("<unknown crop>")
            ));
            continue;
        };

        validate_field_runtime_state(
            world,
            *entity,
            *stage,
            work_state,
            *harvest_state,
            crop_definition,
            violations,
        );
    }

    for left in 0..occupied_fields.len() {
        for right in (left + 1)..occupied_fields.len() {
            let (left_entity, left_cells) = &occupied_fields[left];
            let (right_entity, right_cells) = &occupied_fields[right];
            if let Some(cell) = left_cells.iter().find(|cell| right_cells.contains(cell)) {
                violations.push(format!(
                    "cultivated fields {} and {} overlap at ({}, {})",
                    describe_entity(world, *left_entity),
                    describe_entity(world, *right_entity),
                    cell.0.x,
                    cell.0.y,
                ));
            }
        }
    }
}

fn validate_field_cell_roster(
    world: &mut World,
    entity: Entity,
    footprint: &FieldFootprint,
    cell_states: &FieldCellStates,
    violations: &mut Vec<String>,
) {
    let mut counts = HashMap::<GridPosition, usize>::new();

    for cell in cell_states.iter() {
        let position = cell.position();
        *counts.entry(position).or_default() += 1;
        if !footprint.contains(position) {
            violations.push(format!(
                "cultivated field {} has cell state at ({}, {}) outside its footprint",
                describe_entity(world, entity),
                position.0.x,
                position.0.y,
            ));
        }
    }

    for cell in footprint.cells_iter() {
        match counts.get(&cell).copied().unwrap_or_default() {
            0 => violations.push(format!(
                "cultivated field {} has no cell state for footprint cell ({}, {})",
                describe_entity(world, entity),
                cell.0.x,
                cell.0.y,
            )),
            1 => {}
            count => violations.push(format!(
                "cultivated field {} has {count} cell state entries for footprint cell ({}, {})",
                describe_entity(world, entity),
                cell.0.x,
                cell.0.y,
            )),
        }
    }
}

fn validate_field_runtime_state(
    world: &mut World,
    entity: Entity,
    stage: FieldLifecycleStage,
    work_state: &FieldSeasonalWorkState,
    harvest_state: FieldHarvestState,
    crop_definition: &CropDefinition,
    violations: &mut Vec<String>,
) {
    if work_state.active_step().is_none()
        && work_state.active_progress() != GameTimeDuration::default()
    {
        violations.push(format!(
            "cultivated field {} has active progress without an active work step",
            describe_entity(world, entity)
        ));
    }

    if let Some(active_step) = work_state.active_step() {
        if work_state.is_step_complete(active_step) {
            violations.push(format!(
                "cultivated field {} has active work step `{}` already recorded as completed",
                describe_entity(world, entity),
                crop_work_kind_label(active_step),
            ));
        }

        if active_step == CropWorkKind::Inactive {
            violations.push(format!(
                "cultivated field {} must not track `inactive` as an active work step",
                describe_entity(world, entity)
            ));
        }

        if Some(active_step) != active_step_allowed_for_stage(stage) {
            violations.push(format!(
                "cultivated field {} has active work step `{}` incompatible with lifecycle stage {}",
                describe_entity(world, entity),
                crop_work_kind_label(active_step),
                stage.as_ref(),
            ));
        }

        if crop_definition
            .work_step(active_step)
            .is_none_or(|work| !work.seasons.contains(&work_state.season()))
        {
            violations.push(format!(
                "cultivated field {} has active work step `{}` outside its authored season window",
                describe_entity(world, entity),
                crop_work_kind_label(active_step),
            ));
        }
    }

    for step in work_state.completed_steps().iter().copied() {
        if step == CropWorkKind::Inactive {
            violations.push(format!(
                "cultivated field {} must not record `inactive` as a completed work step",
                describe_entity(world, entity)
            ));
        }

        if !completed_steps_allowed_for_stage(stage).contains(&step) {
            violations.push(format!(
                "cultivated field {} records completed work step `{}` incompatible with lifecycle stage {}",
                describe_entity(world, entity),
                crop_work_kind_label(step),
                stage.as_ref(),
            ));
        }

        if crop_definition
            .work_step(step)
            .is_none_or(|work| !work.seasons.contains(&work_state.season()))
        {
            violations.push(format!(
                "cultivated field {} records completed work step `{}` outside its authored season window",
                describe_entity(world, entity),
                crop_work_kind_label(step),
            ));
        }
    }

    match stage {
        FieldLifecycleStage::Harvestable => {
            if harvest_state.expected_units == 0 {
                violations.push(format!(
                    "cultivated field {} is harvestable but has no recorded harvest expectation",
                    describe_entity(world, entity)
                ));
            }
            if harvest_state.is_exhausted() {
                violations.push(format!(
                    "cultivated field {} is harvestable but already reports no harvest units remaining",
                    describe_entity(world, entity)
                ));
            }
        }
        FieldLifecycleStage::Harvested => {
            if harvest_state.expected_units == 0 {
                violations.push(format!(
                    "cultivated field {} is harvested but has no recorded harvest expectation",
                    describe_entity(world, entity)
                ));
            }
            if !harvest_state.is_exhausted() {
                violations.push(format!(
                    "cultivated field {} is harvested but still has harvest units remaining",
                    describe_entity(world, entity)
                ));
            }
        }
        _ => {
            if harvest_state != FieldHarvestState::default() {
                violations.push(format!(
                    "cultivated field {} has non-default harvest state while lifecycle stage is {}",
                    describe_entity(world, entity),
                    stage.as_ref(),
                ));
            }
        }
    }

    if harvest_state.harvested_units > harvest_state.expected_units {
        violations.push(format!(
            "cultivated field {} reports harvested units above the expected total",
            describe_entity(world, entity)
        ));
    }
}

fn collect_field_job_invariant_violations(world: &mut World, violations: &mut Vec<String>) {
    let jobs = {
        let mut query = world.query_filtered::<(
            Entity,
            &BelongsToSettlement,
            &JobKind,
            Option<&JobLifecycle>,
            &JobSource,
            Option<&FieldWorkStep>,
            Option<&FieldWorkCell>,
        ), With<SettlementJob>>();
        query
            .iter(world)
            .map(
                |(entity, belongs_to, kind, lifecycle, source, step, cell)| {
                    (
                        entity,
                        belongs_to.settlement(),
                        *kind,
                        lifecycle.copied().unwrap_or_default(),
                        *source,
                        step.copied(),
                        cell.copied(),
                    )
                },
            )
            .collect::<Vec<_>>()
    };

    let mut duplicate_jobs =
        HashMap::<(Entity, Entity, FieldWorkCell, FieldWorkStep), Vec<Entity>>::new();

    for (entity, settlement, kind, lifecycle, source, step, cell) in jobs {
        if kind != JobKind::FieldWork {
            continue;
        }

        let field = match source.0 {
            JobEndpoint::Entity(field) => field,
            _ => {
                violations.push(format!(
                    "field job {} is missing a field target in JobSource",
                    describe_entity(world, entity)
                ));
                continue;
            }
        };

        let Ok(field_ref) = world.get_entity(field) else {
            continue;
        };

        if !field_ref.contains::<CultivatedField>() {
            violations.push(format!(
                "field job {} targets {} which is not a cultivated field",
                describe_entity(world, entity),
                describe_entity(world, field)
            ));
            continue;
        }

        if step.is_none() {
            violations.push(format!(
                "field job {} targeting {} is missing FieldWorkStep",
                describe_entity(world, entity),
                describe_entity(world, field)
            ));
        }

        let Some(cell) = cell else {
            violations.push(format!(
                "field job {} targeting {} is missing FieldWorkCell",
                describe_entity(world, entity),
                describe_entity(world, field)
            ));
            continue;
        };

        let Some(footprint) = world.get::<FieldFootprint>(field) else {
            continue;
        };
        if !footprint.contains(cell.grid_position()) {
            let position = cell.grid_position();
            violations.push(format!(
                "field job {} targets cell ({}, {}) outside {}",
                describe_entity(world, entity),
                position.0.x,
                position.0.y,
                describe_entity(world, field),
            ));
            continue;
        }

        let Some(step) = step else {
            continue;
        };

        if !lifecycle.is_terminal()
            && let Some(cell_states) = world.get::<FieldCellStates>(field)
            && field_cell_state_projection_matches_aggregate(world, field, cell_states)
            && let Some(cell_state) = cell_states.get(cell.grid_position())
            && !field_cell_needs_step(cell_state, step)
        {
            let position = cell.grid_position();
            violations.push(format!(
                "field job {} targets cell ({}, {}) on {} but that cell no longer needs step `{}`",
                describe_entity(world, entity),
                position.0.x,
                position.0.y,
                describe_entity(world, field),
                field_work_step_label(step),
            ));
        }

        if !lifecycle.is_terminal() {
            duplicate_jobs
                .entry((settlement, field, cell, step))
                .or_default()
                .push(entity);
        }

        if let Some(field_settlement) = world
            .get::<BelongsToSettlement>(field)
            .map(|belongs_to| belongs_to.settlement())
            && field_settlement != settlement
        {
            violations.push(format!(
                "field job {} crosses settlement boundary: job belongs to {}, field belongs to {}",
                describe_entity(world, entity),
                describe_entity(world, settlement),
                describe_entity(world, field_settlement),
            ));
        }
    }

    for ((settlement, field, cell, step), jobs) in duplicate_jobs {
        if jobs.len() <= 1 {
            continue;
        }
        let position = cell.grid_position();
        let job_labels = jobs
            .into_iter()
            .map(|job| describe_entity(world, job))
            .collect::<Vec<_>>()
            .join(", ");
        violations.push(format!(
            "duplicate open field jobs target settlement {}, field {}, cell ({}, {}), step `{}`: {}",
            describe_entity(world, settlement),
            describe_entity(world, field),
            position.0.x,
            position.0.y,
            field_work_step_label(step),
            job_labels,
        ));
    }
}

fn field_cell_state_projection_matches_aggregate(
    world: &World,
    field: Entity,
    cell_states: &FieldCellStates,
) -> bool {
    let Some(stage) = world.get::<FieldLifecycleStage>(field) else {
        return false;
    };
    let Some(work_state) = world.get::<FieldSeasonalWorkState>(field) else {
        return false;
    };
    let Some(harvest_state) = world.get::<FieldHarvestState>(field) else {
        return false;
    };

    let projection = project_field_aggregate_from_cells(cell_states, work_state.season());
    projection.stage == *stage
        && projection.work_state == *work_state
        && projection.harvest_state == *harvest_state
}

fn field_cell_needs_step(cell: &FieldCellState, step: FieldWorkStep) -> bool {
    let work_kind = crop_work_kind_for_field_step(step);
    if cell.seasonal_work_state().is_step_complete(work_kind) {
        return false;
    }

    match step {
        FieldWorkStep::Plowing => cell.lifecycle_stage() == FieldLifecycleStage::Fallow,
        FieldWorkStep::Sowing => cell.lifecycle_stage() == FieldLifecycleStage::Prepared,
        FieldWorkStep::Tending => {
            matches!(
                cell.lifecycle_stage(),
                FieldLifecycleStage::Sown | FieldLifecycleStage::Growing
            )
        }
        FieldWorkStep::Harvesting => {
            cell.lifecycle_stage() == FieldLifecycleStage::Harvestable
                && cell.harvest_state().remaining_units() > 0
        }
    }
}

fn crop_work_kind_for_field_step(step: FieldWorkStep) -> CropWorkKind {
    match step {
        FieldWorkStep::Plowing => CropWorkKind::Plowing,
        FieldWorkStep::Sowing => CropWorkKind::Sowing,
        FieldWorkStep::Tending => CropWorkKind::Tending,
        FieldWorkStep::Harvesting => CropWorkKind::Harvesting,
    }
}

fn field_work_step_label(step: FieldWorkStep) -> &'static str {
    match step {
        FieldWorkStep::Plowing => "plowing",
        FieldWorkStep::Sowing => "sowing",
        FieldWorkStep::Tending => "tending",
        FieldWorkStep::Harvesting => "harvesting",
    }
}

fn active_step_allowed_for_stage(stage: FieldLifecycleStage) -> Option<CropWorkKind> {
    match stage {
        FieldLifecycleStage::Fallow => Some(CropWorkKind::Plowing),
        FieldLifecycleStage::Prepared => Some(CropWorkKind::Sowing),
        FieldLifecycleStage::Growing => Some(CropWorkKind::Tending),
        FieldLifecycleStage::Harvestable => Some(CropWorkKind::Harvesting),
        FieldLifecycleStage::Sown | FieldLifecycleStage::Harvested => None,
    }
}

fn completed_steps_allowed_for_stage(stage: FieldLifecycleStage) -> &'static [CropWorkKind] {
    match stage {
        FieldLifecycleStage::Fallow => &[],
        FieldLifecycleStage::Prepared => &[CropWorkKind::Plowing],
        FieldLifecycleStage::Sown => &[CropWorkKind::Plowing, CropWorkKind::Sowing],
        FieldLifecycleStage::Growing => &[CropWorkKind::Tending],
        FieldLifecycleStage::Harvestable => &[],
        FieldLifecycleStage::Harvested => &[CropWorkKind::Harvesting],
    }
}

fn crop_work_kind_label(step: CropWorkKind) -> &'static str {
    match step {
        CropWorkKind::Plowing => "plowing",
        CropWorkKind::Sowing => "sowing",
        CropWorkKind::Tending => "tending",
        CropWorkKind::Harvesting => "harvesting",
        CropWorkKind::Inactive => "inactive",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_crop_catalog(world: &mut World) {
        if world.get_resource::<CropCatalog>().is_none() {
            let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
            world.insert_resource(CropCatalog::load_from_assets(&resource_catalog).unwrap());
        }
    }

    fn spawn_settlement(world: &mut World) -> Entity {
        world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id()
    }

    fn valid_prepared_work_state() -> FieldSeasonalWorkState {
        let mut work_state = FieldSeasonalWorkState::new(Season::Spring);
        work_state.begin_step(CropWorkKind::Plowing);
        work_state.complete_active_step();
        work_state
    }

    #[test]
    fn collect_farming_invariant_violations_flags_missing_field_components_and_overlap() {
        let mut world = World::new();
        test_crop_catalog(&mut world);
        world.insert_resource(WorldSeasonState::new(Season::Spring));
        let settlement = spawn_settlement(&mut world);

        world.spawn((
            Name::new("Broken field"),
            CultivatedField,
            FieldFootprint::rectangle(GridRect::new(0, 0, 0, 0)),
            FieldLifecycleStage::Fallow,
            FieldSeasonalWorkState::new(Season::Spring),
            FieldHarvestState::default(),
        ));

        world.spawn((
            Name::new("Field A"),
            CultivatedField,
            BelongsToSettlement(settlement),
            FieldCrop(CropId::from_authored_key("barley")),
            FieldFootprint::from_cells([
                GridPosition::new(1, 1),
                GridPosition::new(2, 1),
                GridPosition::new(1, 2),
                GridPosition::new(2, 2),
            ]),
            FieldLifecycleStage::Prepared,
            valid_prepared_work_state(),
            FieldHarvestState::default(),
        ));
        world.spawn((
            Name::new("Field B"),
            CultivatedField,
            BelongsToSettlement(settlement),
            FieldCrop(CropId::from_authored_key("barley")),
            FieldFootprint::from_cells([
                GridPosition::new(2, 2),
                GridPosition::new(3, 2),
                GridPosition::new(2, 3),
                GridPosition::new(3, 3),
            ]),
            FieldLifecycleStage::Fallow,
            FieldSeasonalWorkState::new(Season::Spring),
            FieldHarvestState::default(),
        ));

        let mut violations = Vec::new();
        collect_farming_invariant_violations(&mut world, &mut violations);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("missing BelongsToSettlement")),
            "expected missing settlement violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("missing FieldCrop")),
            "expected missing crop violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("empty footprint")),
            "expected empty footprint violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("overlap at (2, 2)")),
            "expected overlap violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_farming_invariant_violations_flags_invalid_stage_and_work_state_combinations() {
        let mut world = World::new();
        test_crop_catalog(&mut world);
        world.insert_resource(WorldSeasonState::new(Season::Summer));
        let settlement = spawn_settlement(&mut world);

        let mut invalid_work_state = FieldSeasonalWorkState::new(Season::Summer);
        invalid_work_state.begin_step(CropWorkKind::Sowing);

        world.spawn((
            Name::new("Broken lifecycle"),
            CultivatedField,
            BelongsToSettlement(settlement),
            FieldCrop(CropId::from_authored_key("barley")),
            FieldFootprint::from_cells([
                GridPosition::new(4, 4),
                GridPosition::new(5, 4),
                GridPosition::new(4, 5),
                GridPosition::new(5, 5),
            ]),
            FieldLifecycleStage::Growing,
            invalid_work_state,
            FieldHarvestState {
                expected_units: 2,
                harvested_units: 0,
            },
        ));

        world.spawn((
            Name::new("Broken harvest"),
            CultivatedField,
            BelongsToSettlement(settlement),
            FieldCrop(CropId::from_authored_key("barley")),
            FieldFootprint::from_cells([
                GridPosition::new(7, 7),
                GridPosition::new(8, 7),
                GridPosition::new(7, 8),
                GridPosition::new(8, 8),
            ]),
            FieldLifecycleStage::Harvested,
            FieldSeasonalWorkState::new(Season::Summer),
            FieldHarvestState {
                expected_units: 3,
                harvested_units: 1,
            },
        ));

        let mut violations = Vec::new();
        collect_farming_invariant_violations(&mut world, &mut violations);

        assert!(
            violations.iter().any(|violation| violation
                .contains("active work step `sowing` incompatible with lifecycle stage growing")),
            "expected active-step/stage violation, got {violations:?}"
        );
        assert!(
            violations.iter().any(|violation| violation
                .contains("non-default harvest state while lifecycle stage is growing")),
            "expected growing harvest-state violation, got {violations:?}"
        );
        assert!(
            violations.iter().any(|violation| violation
                .contains("is harvested but still has harvest units remaining")),
            "expected harvested-state violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_farming_invariant_violations_allows_partially_harvested_harvestable_fields() {
        let mut world = World::new();
        test_crop_catalog(&mut world);
        world.insert_resource(WorldSeasonState::new(Season::Autumn));
        let settlement = spawn_settlement(&mut world);
        let footprint = FieldFootprint::from_cells([
            GridPosition::new(1, 1),
            GridPosition::new(2, 1),
            GridPosition::new(1, 2),
            GridPosition::new(2, 2),
        ]);
        let mut cell_states = FieldCellStates::from_footprint(&footprint, Season::Autumn);
        for position in [
            GridPosition::new(1, 1),
            GridPosition::new(2, 1),
            GridPosition::new(1, 2),
        ] {
            let cell = cell_states
                .get_mut(position)
                .expect("harvestable field cell should exist");
            *cell.lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
            *cell.harvest_state_mut() = FieldHarvestState {
                expected_units: 1,
                harvested_units: 0,
            };
        }
        let harvested = cell_states
            .get_mut(GridPosition::new(2, 2))
            .expect("harvested field cell should exist");
        *harvested.lifecycle_stage_mut() = FieldLifecycleStage::Harvested;
        *harvested.harvest_state_mut() = FieldHarvestState {
            expected_units: 1,
            harvested_units: 1,
        };
        let projection = project_field_aggregate_from_cells(&cell_states, Season::Autumn);

        world.spawn((
            Name::new("Partially harvested field"),
            CultivatedField,
            BelongsToSettlement(settlement),
            FieldCrop(CropId::from_authored_key("barley")),
            footprint,
            cell_states,
            projection.stage,
            projection.work_state,
            projection.harvest_state,
        ));

        let mut violations = Vec::new();
        collect_farming_invariant_violations(&mut world, &mut violations);

        assert!(
            !violations.iter().any(|violation| violation
                .contains("is harvestable but already reports no harvest units remaining")),
            "expected partial harvest state to be allowed, got {violations:?}"
        );
    }

    #[test]
    fn collect_farming_invariant_violations_flags_field_jobs_without_targets_or_steps() {
        let mut world = World::new();
        test_crop_catalog(&mut world);
        let settlement = spawn_settlement(&mut world);
        let footprint = FieldFootprint::from_cells([
            GridPosition::new(1, 1),
            GridPosition::new(2, 1),
            GridPosition::new(1, 2),
            GridPosition::new(2, 2),
        ]);

        let field = world
            .spawn((
                Name::new("Field"),
                CultivatedField,
                BelongsToSettlement(settlement),
                FieldCrop(CropId::from_authored_key("barley")),
                footprint.clone(),
                FieldCellStates::from_footprint(&footprint, Season::Spring),
                FieldLifecycleStage::Prepared,
                valid_prepared_work_state(),
                FieldHarvestState::default(),
            ))
            .id();

        world.spawn((
            SettlementJobBundle::new("Missing field target", settlement),
            JobKind::FieldWork,
            JobSource(JobEndpoint::None),
        ));
        world.spawn((
            SettlementJobBundle::new("Missing field step", settlement),
            JobKind::FieldWork,
            JobSource(JobEndpoint::Entity(field)),
            FieldWorkCell::new(GridPosition::new(1, 1)),
        ));
        world.spawn((
            SettlementJobBundle::new("Missing field cell", settlement),
            JobKind::FieldWork,
            JobSource(JobEndpoint::Entity(field)),
            FieldWorkStep::Plowing,
        ));

        let mut violations = Vec::new();
        collect_farming_invariant_violations(&mut world, &mut violations);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("missing a field target in JobSource")),
            "expected missing field target violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("missing FieldWorkStep")),
            "expected missing field step violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("missing FieldWorkCell")),
            "expected missing field cell violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_farming_invariant_violations_flags_field_cell_roster_drift() {
        let mut world = World::new();
        test_crop_catalog(&mut world);
        let settlement = spawn_settlement(&mut world);
        let field_footprint = FieldFootprint::from_cells([
            GridPosition::new(0, 0),
            GridPosition::new(1, 0),
            GridPosition::new(0, 1),
            GridPosition::new(1, 1),
        ]);
        let stale_cell_states = FieldCellStates::from_footprint(
            &FieldFootprint::from_cells([GridPosition::new(0, 0), GridPosition::new(2, 0)]),
            Season::Spring,
        );

        world.spawn((
            Name::new("Roster drift field"),
            CultivatedField,
            BelongsToSettlement(settlement),
            FieldCrop(CropId::from_authored_key("barley")),
            field_footprint,
            stale_cell_states,
            FieldLifecycleStage::Fallow,
            FieldSeasonalWorkState::new(Season::Spring),
            FieldHarvestState::default(),
        ));

        let mut violations = Vec::new();
        collect_farming_invariant_violations(&mut world, &mut violations);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("cell state at (2, 0) outside its footprint")),
            "expected out-of-footprint field cell violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("has no cell state for footprint cell (1, 0)")),
            "expected missing footprint cell state violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_farming_invariant_violations_flags_invalid_duplicate_and_stale_field_jobs() {
        let mut world = World::new();
        test_crop_catalog(&mut world);
        let settlement = spawn_settlement(&mut world);
        let footprint = FieldFootprint::from_cells([
            GridPosition::new(4, 4),
            GridPosition::new(5, 4),
            GridPosition::new(4, 5),
            GridPosition::new(5, 5),
        ]);
        let mut cell_states = FieldCellStates::from_footprint(&footprint, Season::Spring);
        *cell_states
            .get_mut(GridPosition::new(5, 4))
            .expect("field cell should exist")
            .lifecycle_stage_mut() = FieldLifecycleStage::Prepared;

        let field = world
            .spawn((
                Name::new("Job drift field"),
                CultivatedField,
                BelongsToSettlement(settlement),
                FieldCrop(CropId::from_authored_key("barley")),
                footprint,
                cell_states,
                FieldLifecycleStage::Fallow,
                FieldSeasonalWorkState::new(Season::Spring),
                FieldHarvestState::default(),
            ))
            .id();

        world.spawn((
            SettlementJobBundle::new("Outside target", settlement),
            JobKind::FieldWork,
            JobSource(JobEndpoint::Entity(field)),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(9, 9)),
        ));
        world.spawn((
            SettlementJobBundle::new("Duplicate A", settlement),
            JobKind::FieldWork,
            JobSource(JobEndpoint::Entity(field)),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(4, 4)),
        ));
        world.spawn((
            SettlementJobBundle::new("Duplicate B", settlement),
            JobKind::FieldWork,
            JobSource(JobEndpoint::Entity(field)),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(4, 4)),
        ));
        world.spawn((
            SettlementJobBundle::new("Stale step", settlement),
            JobKind::FieldWork,
            JobSource(JobEndpoint::Entity(field)),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(5, 4)),
        ));

        let mut violations = Vec::new();
        collect_farming_invariant_violations(&mut world, &mut violations);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("targets cell (9, 9) outside")),
            "expected out-of-footprint field job violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("duplicate open field jobs target settlement")),
            "expected duplicate field job violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("cell (5, 4)")
                    && violation.contains("no longer needs step `plowing`")),
            "expected stale field job violation, got {violations:?}"
        );
    }
}
