use super::{
    CropDefinition, CropWorkKind, CultivatedField, FieldCellState, FieldCellStates, FieldCrop,
    FieldFootprint, FieldHarvestState, FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::farming::CropCatalog;
use crate::gameplay::settlement::{
    BelongsToSettlement, SettlementSimulationDirtyReason, SettlementSimulationDirtying,
};
use crate::gameplay::world::{Season, WORLD_CALENDAR, WorldSeasonState};
use crate::prelude::*;

const ORDERED_FIELD_WORK_KINDS: [CropWorkKind; 4] = [
    CropWorkKind::Plowing,
    CropWorkKind::Sowing,
    CropWorkKind::Tending,
    CropWorkKind::Harvesting,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldAggregateProjection {
    fallow_cells: u32,
    prepared_cells: u32,
    sown_cells: u32,
    growing_cells: u32,
    harvestable_cells: u32,
    harvested_cells: u32,
    plowing_completed_cells: u32,
    sowing_completed_cells: u32,
    tending_completed_cells: u32,
    harvesting_completed_cells: u32,
    pub stage: FieldLifecycleStage,
    pub work_state: FieldSeasonalWorkState,
    pub harvest_state: FieldHarvestState,
    pub next_pending_work: Option<CropWorkKind>,
}

impl FieldAggregateProjection {
    pub fn count_cells_in_stage(&self, stage: FieldLifecycleStage) -> u32 {
        match stage {
            FieldLifecycleStage::Fallow => self.fallow_cells,
            FieldLifecycleStage::Prepared => self.prepared_cells,
            FieldLifecycleStage::Sown => self.sown_cells,
            FieldLifecycleStage::Growing => self.growing_cells,
            FieldLifecycleStage::Harvestable => self.harvestable_cells,
            FieldLifecycleStage::Harvested => self.harvested_cells,
        }
    }

    pub fn count_cells_with_completed_work_step(&self, step: CropWorkKind) -> u32 {
        match step {
            CropWorkKind::Plowing => self.plowing_completed_cells,
            CropWorkKind::Sowing => self.sowing_completed_cells,
            CropWorkKind::Tending => self.tending_completed_cells,
            CropWorkKind::Harvesting => self.harvesting_completed_cells,
            CropWorkKind::Inactive => 0,
        }
    }

    pub fn completed_steps(&self) -> Vec<CropWorkKind> {
        ORDERED_FIELD_WORK_KINDS
            .iter()
            .copied()
            .filter(|step| self.count_cells_with_completed_work_step(*step) > 0)
            .collect()
    }
}

pub fn next_field_work_step(
    stage: FieldLifecycleStage,
    work_state: &FieldSeasonalWorkState,
    crop: &CropDefinition,
    season: Season,
) -> Option<CropWorkKind> {
    next_work_step_for_state(stage, work_state, crop, season)
}

pub fn next_pending_field_work_kind(
    stage: FieldLifecycleStage,
    work_state: &FieldSeasonalWorkState,
) -> Option<CropWorkKind> {
    let kind = match stage {
        FieldLifecycleStage::Fallow => CropWorkKind::Plowing,
        FieldLifecycleStage::Prepared => CropWorkKind::Sowing,
        FieldLifecycleStage::Sown | FieldLifecycleStage::Growing => CropWorkKind::Tending,
        FieldLifecycleStage::Harvestable => CropWorkKind::Harvesting,
        FieldLifecycleStage::Harvested => return None,
    };

    (!work_state.is_step_complete(kind)).then_some(kind)
}

pub fn next_pending_field_cell_work_kind(cell: &FieldCellState) -> Option<CropWorkKind> {
    let next_kind =
        next_pending_field_work_kind(cell.lifecycle_stage(), cell.seasonal_work_state());
    match next_kind {
        Some(CropWorkKind::Harvesting) if cell.harvest_state().remaining_units() == 0 => None,
        other => other,
    }
}

pub fn project_field_aggregate_from_cells(
    field_cells: &FieldCellStates,
    season: Season,
) -> FieldAggregateProjection {
    let mut projection = FieldAggregateProjection {
        fallow_cells: 0,
        prepared_cells: 0,
        sown_cells: 0,
        growing_cells: 0,
        harvestable_cells: 0,
        harvested_cells: 0,
        plowing_completed_cells: 0,
        sowing_completed_cells: 0,
        tending_completed_cells: 0,
        harvesting_completed_cells: 0,
        stage: FieldLifecycleStage::Fallow,
        work_state: FieldSeasonalWorkState::new(season),
        harvest_state: FieldHarvestState::default(),
        next_pending_work: None,
    };
    let mut stage_for_next_pending_work = None;

    for cell in field_cells.iter() {
        match cell.lifecycle_stage() {
            FieldLifecycleStage::Fallow => projection.fallow_cells += 1,
            FieldLifecycleStage::Prepared => projection.prepared_cells += 1,
            FieldLifecycleStage::Sown => projection.sown_cells += 1,
            FieldLifecycleStage::Growing => projection.growing_cells += 1,
            FieldLifecycleStage::Harvestable => projection.harvestable_cells += 1,
            FieldLifecycleStage::Harvested => projection.harvested_cells += 1,
        }

        for step in cell.seasonal_work_state().completed_steps().iter().copied() {
            match step {
                CropWorkKind::Plowing => projection.plowing_completed_cells += 1,
                CropWorkKind::Sowing => projection.sowing_completed_cells += 1,
                CropWorkKind::Tending => projection.tending_completed_cells += 1,
                CropWorkKind::Harvesting => projection.harvesting_completed_cells += 1,
                CropWorkKind::Inactive => {}
            }
        }

        projection.harvest_state.expected_units = projection
            .harvest_state
            .expected_units
            .saturating_add(cell.harvest_state().expected_units);
        projection.harvest_state.harvested_units = projection
            .harvest_state
            .harvested_units
            .saturating_add(cell.harvest_state().harvested_units);

        let cell_pending_work = next_pending_field_cell_work_kind(cell);
        if pending_work_priority(cell_pending_work)
            < pending_work_priority(projection.next_pending_work)
        {
            projection.next_pending_work = cell_pending_work;
            stage_for_next_pending_work = Some(cell.lifecycle_stage());
        } else if cell_pending_work == projection.next_pending_work
            && stage_rank(cell.lifecycle_stage())
                < stage_for_next_pending_work.map_or(u8::MAX, stage_rank)
        {
            stage_for_next_pending_work = Some(cell.lifecycle_stage());
        }
    }

    projection.stage = stage_for_next_pending_work
        .or_else(|| representative_stage_without_pending_work(&projection))
        .unwrap_or(FieldLifecycleStage::Fallow);
    if !matches!(
        projection.stage,
        FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
    ) {
        projection.harvest_state = FieldHarvestState::default();
    }
    projection.work_state =
        projected_aggregate_work_state(projection.stage, projection.next_pending_work, season);

    projection
}

pub fn field_aggregate_projection_has_meaningful_progress(
    projection: &FieldAggregateProjection,
) -> bool {
    projection.stage != FieldLifecycleStage::Fallow
        || projection.harvest_state != FieldHarvestState::default()
        || !projection.completed_steps().is_empty()
}

pub fn next_field_cell_work_step(
    cell: &FieldCellState,
    crop: &CropDefinition,
    season: Season,
) -> Option<CropWorkKind> {
    next_work_step_for_state(
        cell.lifecycle_stage(),
        cell.seasonal_work_state(),
        crop,
        season,
    )
}

fn next_work_step_for_state(
    stage: FieldLifecycleStage,
    work_state: &FieldSeasonalWorkState,
    crop: &CropDefinition,
    season: Season,
) -> Option<CropWorkKind> {
    let step = match stage {
        FieldLifecycleStage::Fallow => CropWorkKind::Plowing,
        FieldLifecycleStage::Prepared => CropWorkKind::Sowing,
        FieldLifecycleStage::Sown | FieldLifecycleStage::Growing => CropWorkKind::Tending,
        FieldLifecycleStage::Harvestable => CropWorkKind::Harvesting,
        FieldLifecycleStage::Harvested => return None,
    };

    if work_state.is_step_complete(step) || !crop_work_available(crop, step, season) {
        return None;
    }

    Some(step)
}

pub fn field_cell_stage_after_season_start(
    cell: &FieldCellState,
    crop: &CropDefinition,
    season: Season,
) -> FieldLifecycleStage {
    field_stage_after_season_start_for_stage(cell.lifecycle_stage(), crop, season)
}

fn field_stage_after_season_start_for_stage(
    stage: FieldLifecycleStage,
    crop: &CropDefinition,
    season: Season,
) -> FieldLifecycleStage {
    if stage == FieldLifecycleStage::Sown
        && crop_work_available(crop, CropWorkKind::Tending, season)
    {
        return FieldLifecycleStage::Growing;
    }

    if stage == FieldLifecycleStage::Growing
        && crop_work_available(crop, CropWorkKind::Harvesting, season)
    {
        return FieldLifecycleStage::Harvestable;
    }

    if crop_work_available(crop, CropWorkKind::Inactive, season)
        || crop_work_available(crop, CropWorkKind::Plowing, season)
    {
        return match stage {
            FieldLifecycleStage::Fallow => FieldLifecycleStage::Fallow,
            FieldLifecycleStage::Prepared
            | FieldLifecycleStage::Sown
            | FieldLifecycleStage::Growing
            | FieldLifecycleStage::Harvestable
            | FieldLifecycleStage::Harvested => FieldLifecycleStage::Fallow,
        };
    }

    stage
}

pub fn field_cell_harvest_state_after_season_start(
    cell: &FieldCellState,
    crop: &CropDefinition,
    season: Season,
) -> FieldHarvestState {
    let next_stage = field_cell_stage_after_season_start(cell, crop, season);
    harvest_state_for_stage(next_stage, expected_field_cell_harvest_units(cell, crop))
}

pub fn expected_field_cell_harvest_units(cell: &FieldCellState, crop: &CropDefinition) -> u16 {
    if !cell
        .seasonal_work_state()
        .is_step_complete(CropWorkKind::Tending)
    {
        return u32::from(crop.yield_per_cell)
            .saturating_mul(u32::from(crop.untended_yield_percent))
            .div_ceil(100)
            .min(u32::from(u16::MAX)) as u16;
    }

    crop.yield_per_cell
}

pub fn sync_field_lifecycle_to_season(
    season_state: Option<Res<WorldSeasonState>>,
    crop_catalog: Option<Res<CropCatalog>>,
    mut dirtying: SettlementSimulationDirtying,
    mut fields: Query<
        (
            &BelongsToSettlement,
            &FieldCrop,
            &FieldFootprint,
            &mut FieldLifecycleStage,
            &mut FieldSeasonalWorkState,
            &mut FieldHarvestState,
            &mut FieldCellStates,
        ),
        With<CultivatedField>,
    >,
) {
    let season = season_state
        .as_ref()
        .map(|season_state| season_state.current())
        .unwrap_or_else(|| WORLD_CALENDAR.default_start_season());
    let mut changed_settlements = BTreeSet::new();

    for (
        belongs_to,
        field_crop,
        _footprint,
        mut stage,
        mut work_state,
        mut harvest_state,
        mut field_cells,
    ) in &mut fields
    {
        let definition = crop_catalog
            .as_ref()
            .and_then(|catalog| catalog.try_definition(field_crop.0));
        let cells_changed = sync_field_cells_to_season(&mut field_cells, definition, season);
        let projection = project_field_aggregate_from_cells(&field_cells, season);
        let previous_stage = *stage;
        let previous_work_state = work_state.clone();
        let previous_harvest_state = *harvest_state;

        // Field-level lifecycle components remain temporary compatibility projections.
        *stage = projection.stage;
        *work_state = projection.work_state.clone();
        *harvest_state = projection.harvest_state;

        let field_changed = previous_stage != *stage
            || previous_work_state != *work_state
            || previous_harvest_state != *harvest_state;

        if cells_changed || field_changed {
            changed_settlements.insert(belongs_to.settlement());
        }
    }

    if changed_settlements.is_empty() {
        return;
    }

    for settlement in changed_settlements.iter().copied() {
        dirtying.mark_settlement_dirty(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );
    }
}

fn crop_work_available(crop: &CropDefinition, step: CropWorkKind, season: Season) -> bool {
    crop.work_step(step)
        .is_some_and(|work| work.seasons.contains(&season))
}

fn harvest_state_for_stage(stage: FieldLifecycleStage, expected_units: u16) -> FieldHarvestState {
    if stage != FieldLifecycleStage::Harvestable {
        return FieldHarvestState::default();
    }

    FieldHarvestState {
        expected_units,
        harvested_units: 0,
    }
}

fn sync_field_cells_to_season(
    field_cells: &mut FieldCellStates,
    crop: Option<&CropDefinition>,
    season: Season,
) -> bool {
    let mut changed = false;

    for cell in field_cells.iter_mut() {
        if cell.seasonal_work_state().season() == season {
            continue;
        }

        let previous_cell = cell.clone();
        let next_stage = crop.map_or(cell.lifecycle_stage(), |crop| {
            field_cell_stage_after_season_start(cell, crop, season)
        });
        let next_harvest_state = crop.map_or(cell.harvest_state(), |crop| {
            field_cell_harvest_state_after_season_start(cell, crop, season)
        });

        cell.seasonal_work_state_mut().reset_for_season(season);
        *cell.lifecycle_stage_mut() = next_stage;
        *cell.harvest_state_mut() = next_harvest_state;

        changed |= *cell != previous_cell;
    }

    changed
}

fn pending_work_priority(kind: Option<CropWorkKind>) -> u8 {
    match kind {
        Some(CropWorkKind::Plowing) => 0,
        Some(CropWorkKind::Sowing) => 1,
        Some(CropWorkKind::Tending) => 2,
        Some(CropWorkKind::Harvesting) => 3,
        Some(CropWorkKind::Inactive) | None => 4,
    }
}

fn representative_stage_without_pending_work(
    projection: &FieldAggregateProjection,
) -> Option<FieldLifecycleStage> {
    [
        FieldLifecycleStage::Harvested,
        FieldLifecycleStage::Harvestable,
        FieldLifecycleStage::Growing,
        FieldLifecycleStage::Sown,
        FieldLifecycleStage::Prepared,
        FieldLifecycleStage::Fallow,
    ]
    .into_iter()
    .max_by_key(|stage| {
        (
            projection.count_cells_in_stage(*stage),
            u32::from(stage_rank(*stage)),
        )
    })
    .filter(|stage| projection.count_cells_in_stage(*stage) > 0)
}

fn projected_aggregate_work_state(
    stage: FieldLifecycleStage,
    next_pending_work: Option<CropWorkKind>,
    season: Season,
) -> FieldSeasonalWorkState {
    let mut work_state = FieldSeasonalWorkState::new(season);
    if next_pending_work.is_some() {
        return work_state;
    }

    match stage {
        FieldLifecycleStage::Growing => {
            work_state.begin_step(CropWorkKind::Tending);
            work_state.complete_active_step();
        }
        FieldLifecycleStage::Harvested => {
            work_state.begin_step(CropWorkKind::Harvesting);
            work_state.complete_active_step();
        }
        _ => {}
    }

    work_state
}

fn stage_rank(stage: FieldLifecycleStage) -> u8 {
    match stage {
        FieldLifecycleStage::Fallow => 0,
        FieldLifecycleStage::Prepared => 1,
        FieldLifecycleStage::Sown => 2,
        FieldLifecycleStage::Growing => 3,
        FieldLifecycleStage::Harvestable => 4,
        FieldLifecycleStage::Harvested => 5,
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::gameplay::economy::ResourceCatalog;
    use crate::gameplay::settlement::{
        JobsPlanningInputDirtySettlements, PendingJobsPlanningInputDirtySettlements,
        SettlementBundle, SettlementId, SettlementSimulationDirtyFlags,
    };
    use crate::gameplay::world::{GridPosition, GridRect};

    fn test_crop_catalog() -> CropCatalog {
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("resource catalog should load from authored assets");
        CropCatalog::load_from_assets(&resource_catalog)
            .expect("crop catalog should load from authored assets")
    }

    fn barley_definition(catalog: &CropCatalog) -> (super::super::CropId, &CropDefinition) {
        let barley = catalog
            .resolve("barley")
            .expect("barley crop should resolve from authored assets");
        (barley, catalog.definition(barley))
    }

    fn lifecycle_app(season: Season) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(WorldSeasonState::new(season))
            .insert_resource(test_crop_catalog());
        app.world_mut()
            .init_resource::<SettlementSimulationDirtyFlags>();
        app.world_mut()
            .init_resource::<JobsPlanningInputDirtySettlements>();
        app.world_mut()
            .init_resource::<PendingJobsPlanningInputDirtySettlements>();
        app
    }

    fn spawn_settlement(app: &mut App) -> Entity {
        app.world_mut()
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id()
    }

    fn spawn_field(
        app: &mut App,
        settlement: Entity,
        crop: super::super::CropId,
        stage: FieldLifecycleStage,
        work_season: Season,
    ) -> Entity {
        let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
        let mut field_cells = FieldCellStates::from_footprint(&footprint, work_season);
        for cell in field_cells.iter_mut() {
            *cell.lifecycle_stage_mut() = stage;
            if matches!(
                stage,
                FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
            ) {
                *cell.harvest_state_mut() = FieldHarvestState {
                    expected_units: 6,
                    harvested_units: u16::from(stage == FieldLifecycleStage::Harvested) * 6,
                };
            }
        }

        let harvest_state = if matches!(
            stage,
            FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
        ) {
            FieldHarvestState {
                expected_units: 24,
                harvested_units: if stage == FieldLifecycleStage::Harvested {
                    24
                } else {
                    0
                },
            }
        } else {
            FieldHarvestState::default()
        };

        app.world_mut()
            .spawn((
                CultivatedField,
                BelongsToSettlement(settlement),
                FieldCrop(crop),
                footprint,
                field_cells,
                stage,
                FieldSeasonalWorkState::new(work_season),
                harvest_state,
            ))
            .id()
    }

    fn spawn_field_with_cells(
        app: &mut App,
        settlement: Entity,
        crop: super::super::CropId,
        stage: FieldLifecycleStage,
        work_season: Season,
    ) -> Entity {
        let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
        app.world_mut()
            .spawn((
                CultivatedField,
                BelongsToSettlement(settlement),
                FieldCrop(crop),
                footprint.clone(),
                FieldCellStates::from_footprint(&footprint, work_season),
                stage,
                FieldSeasonalWorkState::new(work_season),
                FieldHarvestState::default(),
            ))
            .id()
    }

    fn set_season(app: &mut App, season: Season) {
        *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(season);
    }

    fn run_lifecycle_sync(app: &mut App) {
        app.world_mut()
            .run_system_once(sync_field_lifecycle_to_season)
            .unwrap();
    }

    #[test]
    fn next_work_step_uses_stage_and_authored_season_windows() {
        let catalog = test_crop_catalog();
        let (_, barley) = barley_definition(&catalog);
        let spring_work = FieldSeasonalWorkState::new(Season::Spring);
        let summer_work = FieldSeasonalWorkState::new(Season::Summer);
        let autumn_work = FieldSeasonalWorkState::new(Season::Autumn);
        let winter_work = FieldSeasonalWorkState::new(Season::Winter);

        assert_eq!(
            next_field_work_step(
                FieldLifecycleStage::Fallow,
                &spring_work,
                barley,
                Season::Spring
            ),
            Some(CropWorkKind::Plowing)
        );
        assert_eq!(
            next_field_work_step(
                FieldLifecycleStage::Prepared,
                &spring_work,
                barley,
                Season::Spring,
            ),
            Some(CropWorkKind::Sowing)
        );
        assert_eq!(
            next_field_work_step(
                FieldLifecycleStage::Growing,
                &summer_work,
                barley,
                Season::Summer,
            ),
            Some(CropWorkKind::Tending)
        );
        assert_eq!(
            next_field_work_step(
                FieldLifecycleStage::Harvestable,
                &autumn_work,
                barley,
                Season::Autumn,
            ),
            Some(CropWorkKind::Harvesting)
        );
        let mut tended_summer_work = FieldSeasonalWorkState::new(Season::Summer);
        tended_summer_work.begin_step(CropWorkKind::Tending);
        tended_summer_work.complete_active_step();
        assert_eq!(
            next_field_work_step(
                FieldLifecycleStage::Growing,
                &tended_summer_work,
                barley,
                Season::Summer,
            ),
            None
        );
        assert_eq!(
            next_field_work_step(
                FieldLifecycleStage::Fallow,
                &winter_work,
                barley,
                Season::Winter
            ),
            None
        );
    }

    #[test]
    fn cell_helpers_allow_different_next_work_for_cells_in_same_field() {
        let catalog = test_crop_catalog();
        let (_, barley) = barley_definition(&catalog);
        let mut fallow_cell = FieldCellState::new(GridPosition::new(4, 6), Season::Spring);
        let mut prepared_cell = FieldCellState::new(GridPosition::new(5, 6), Season::Spring);

        *fallow_cell.lifecycle_stage_mut() = FieldLifecycleStage::Fallow;
        *prepared_cell.lifecycle_stage_mut() = FieldLifecycleStage::Prepared;

        assert_eq!(
            next_field_cell_work_step(&fallow_cell, barley, Season::Spring),
            Some(CropWorkKind::Plowing)
        );
        assert_eq!(
            next_field_cell_work_step(&prepared_cell, barley, Season::Spring),
            Some(CropWorkKind::Sowing)
        );
    }

    #[test]
    fn cell_harvest_helpers_use_cell_tending_completion() {
        let catalog = test_crop_catalog();
        let (_, barley) = barley_definition(&catalog);
        let mut untended_cell = FieldCellState::new(GridPosition::new(4, 6), Season::Summer);
        let mut tended_cell = FieldCellState::new(GridPosition::new(5, 6), Season::Summer);

        *untended_cell.lifecycle_stage_mut() = FieldLifecycleStage::Growing;
        *tended_cell.lifecycle_stage_mut() = FieldLifecycleStage::Growing;
        tended_cell
            .seasonal_work_state_mut()
            .begin_step(CropWorkKind::Tending);
        tended_cell.seasonal_work_state_mut().complete_active_step();

        assert_eq!(
            field_cell_stage_after_season_start(&untended_cell, barley, Season::Autumn),
            FieldLifecycleStage::Harvestable
        );
        assert_eq!(
            field_cell_harvest_state_after_season_start(&untended_cell, barley, Season::Autumn),
            FieldHarvestState {
                expected_units: 5,
                harvested_units: 0,
            }
        );
        assert_eq!(expected_field_cell_harvest_units(&tended_cell, barley), 6);
        assert_eq!(
            field_cell_harvest_state_after_season_start(&tended_cell, barley, Season::Autumn),
            FieldHarvestState {
                expected_units: 6,
                harvested_units: 0,
            }
        );
    }

    #[test]
    fn season_sync_updates_mixed_cells_independently_across_seasons() {
        let mut app = lifecycle_app(Season::Summer);
        let (barley, _) = barley_definition(app.world().resource::<CropCatalog>());
        let settlement = spawn_settlement(&mut app);
        let field = spawn_field_with_cells(
            &mut app,
            settlement,
            barley,
            FieldLifecycleStage::Prepared,
            Season::Spring,
        );
        let prepared_position = GridPosition::new(2, 2);
        let sown_position = GridPosition::new(3, 2);
        let untended_growing_position = GridPosition::new(2, 3);

        {
            let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
            *field_cells
                .get_mut(prepared_position)
                .expect("prepared cell should exist")
                .lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
            *field_cells
                .get_mut(sown_position)
                .expect("sown cell should exist")
                .lifecycle_stage_mut() = FieldLifecycleStage::Sown;
            *field_cells
                .get_mut(untended_growing_position)
                .expect("growing cell should exist")
                .lifecycle_stage_mut() = FieldLifecycleStage::Growing;
        }

        run_lifecycle_sync(&mut app);

        {
            let field_cells = app.world().get::<FieldCellStates>(field).unwrap();
            let prepared_cell = field_cells.get(prepared_position).unwrap();
            let sown_cell = field_cells.get(sown_position).unwrap();
            let growing_cell = field_cells.get(untended_growing_position).unwrap();

            assert_eq!(
                prepared_cell.lifecycle_stage(),
                FieldLifecycleStage::Prepared
            );
            assert_eq!(prepared_cell.seasonal_work_state().season(), Season::Summer);
            assert_eq!(sown_cell.lifecycle_stage(), FieldLifecycleStage::Growing);
            assert_eq!(sown_cell.seasonal_work_state().season(), Season::Summer);
            assert_eq!(growing_cell.lifecycle_stage(), FieldLifecycleStage::Growing);
            assert_eq!(growing_cell.seasonal_work_state().season(), Season::Summer);
        }

        {
            let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
            let sown_cell = field_cells.get_mut(sown_position).unwrap();
            sown_cell
                .seasonal_work_state_mut()
                .begin_step(CropWorkKind::Tending);
            sown_cell.seasonal_work_state_mut().complete_active_step();
        }

        set_season(&mut app, Season::Autumn);
        run_lifecycle_sync(&mut app);

        {
            let field_cells = app.world().get::<FieldCellStates>(field).unwrap();
            let prepared_cell = field_cells.get(prepared_position).unwrap();
            let tended_cell = field_cells.get(sown_position).unwrap();
            let untended_cell = field_cells.get(untended_growing_position).unwrap();

            assert_eq!(
                prepared_cell.lifecycle_stage(),
                FieldLifecycleStage::Prepared
            );
            assert_eq!(prepared_cell.seasonal_work_state().season(), Season::Autumn);
            assert_eq!(
                tended_cell.lifecycle_stage(),
                FieldLifecycleStage::Harvestable
            );
            assert_eq!(tended_cell.harvest_state().expected_units, 6);
            assert_eq!(
                untended_cell.lifecycle_stage(),
                FieldLifecycleStage::Harvestable
            );
            assert_eq!(untended_cell.harvest_state().expected_units, 5);
        }

        set_season(&mut app, Season::Winter);
        run_lifecycle_sync(&mut app);

        {
            let field_cells = app.world().get::<FieldCellStates>(field).unwrap();
            assert_eq!(
                field_cells
                    .get(prepared_position)
                    .unwrap()
                    .lifecycle_stage(),
                FieldLifecycleStage::Fallow
            );
            assert_eq!(
                field_cells.get(sown_position).unwrap().lifecycle_stage(),
                FieldLifecycleStage::Fallow
            );
            assert_eq!(
                field_cells
                    .get(untended_growing_position)
                    .unwrap()
                    .lifecycle_stage(),
                FieldLifecycleStage::Fallow
            );
            assert_eq!(
                field_cells.get(sown_position).unwrap().harvest_state(),
                FieldHarvestState::default()
            );
        }

        assert!(
            app.world()
                .resource::<SettlementSimulationDirtyFlags>()
                .is_dirty(
                    settlement,
                    SettlementSimulationDirtyReason::JobsPlanningInputs
                )
        );
    }

    #[test]
    fn field_aggregate_projection_prefers_earliest_pending_work_and_sums_cell_harvest() {
        let mut cells = FieldCellStates::from_footprint(
            &FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2)),
            Season::Autumn,
        );
        let prepared = GridPosition::new(2, 2);
        let sown = GridPosition::new(3, 2);
        let harvestable = GridPosition::new(2, 3);

        *cells.get_mut(prepared).unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        *cells.get_mut(sown).unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Sown;
        *cells.get_mut(harvestable).unwrap().lifecycle_stage_mut() =
            FieldLifecycleStage::Harvestable;
        *cells.get_mut(harvestable).unwrap().harvest_state_mut() = FieldHarvestState {
            expected_units: 5,
            harvested_units: 1,
        };

        let projection = project_field_aggregate_from_cells(&cells, Season::Autumn);

        assert_eq!(projection.next_pending_work, Some(CropWorkKind::Plowing));
        assert_eq!(projection.stage, FieldLifecycleStage::Fallow);
        assert_eq!(
            projection.count_cells_in_stage(FieldLifecycleStage::Fallow),
            1
        );
        assert_eq!(
            projection.count_cells_in_stage(FieldLifecycleStage::Prepared),
            1
        );
        assert_eq!(
            projection.count_cells_in_stage(FieldLifecycleStage::Sown),
            1
        );
        assert_eq!(
            projection.count_cells_in_stage(FieldLifecycleStage::Harvestable),
            1
        );
        assert_eq!(projection.harvest_state, FieldHarvestState::default());
    }

    #[test]
    fn field_aggregate_projection_updates_when_single_cell_changes() {
        let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
        let mut cells = FieldCellStates::from_footprint(&footprint, Season::Autumn);

        let initial = project_field_aggregate_from_cells(&cells, Season::Autumn);
        assert_eq!(initial.count_cells_in_stage(FieldLifecycleStage::Fallow), 4);
        assert_eq!(initial.next_pending_work, Some(CropWorkKind::Plowing));
        assert_eq!(initial.harvest_state, FieldHarvestState::default());

        let target = GridPosition::new(2, 2);
        *cells.get_mut(target).unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
        *cells.get_mut(target).unwrap().harvest_state_mut() = FieldHarvestState {
            expected_units: 5,
            harvested_units: 1,
        };

        let updated = project_field_aggregate_from_cells(&cells, Season::Autumn);
        assert_eq!(updated.count_cells_in_stage(FieldLifecycleStage::Fallow), 3);
        assert_eq!(
            updated.count_cells_in_stage(FieldLifecycleStage::Harvestable),
            1
        );
        assert_eq!(updated.next_pending_work, Some(CropWorkKind::Plowing));
        assert_eq!(updated.harvest_state, FieldHarvestState::default());
    }

    #[test]
    fn normal_year_progression_makes_sown_barley_grow_and_mature() {
        let mut app = lifecycle_app(Season::Summer);
        let (barley, _) = barley_definition(app.world().resource::<CropCatalog>());
        let settlement = spawn_settlement(&mut app);
        let field = spawn_field(
            &mut app,
            settlement,
            barley,
            FieldLifecycleStage::Sown,
            Season::Spring,
        );

        run_lifecycle_sync(&mut app);

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Growing)
        );
        {
            let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
            for cell in field_cells.iter_mut() {
                cell.seasonal_work_state_mut()
                    .begin_step(CropWorkKind::Tending);
                cell.seasonal_work_state_mut().complete_active_step();
            }
        }

        set_season(&mut app, Season::Autumn);
        run_lifecycle_sync(&mut app);

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Harvestable)
        );
        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState {
                expected_units: 24,
                harvested_units: 0,
            })
        );
        assert!(
            app.world()
                .resource::<SettlementSimulationDirtyFlags>()
                .is_dirty(
                    settlement,
                    SettlementSimulationDirtyReason::JobsPlanningInputs
                )
        );
    }

    #[test]
    fn missing_summer_tending_reduces_expected_harvest_yield() {
        let mut app = lifecycle_app(Season::Autumn);
        let (barley, _) = barley_definition(app.world().resource::<CropCatalog>());
        let settlement = spawn_settlement(&mut app);
        let field = spawn_field(
            &mut app,
            settlement,
            barley,
            FieldLifecycleStage::Growing,
            Season::Summer,
        );

        run_lifecycle_sync(&mut app);

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Harvestable)
        );
        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState {
                expected_units: 20,
                harvested_units: 0,
            })
        );
    }

    #[test]
    fn completed_summer_tending_preserves_full_expected_harvest_yield() {
        let mut app = lifecycle_app(Season::Autumn);
        let (barley, _) = barley_definition(app.world().resource::<CropCatalog>());
        let settlement = spawn_settlement(&mut app);
        let field = spawn_field(
            &mut app,
            settlement,
            barley,
            FieldLifecycleStage::Growing,
            Season::Summer,
        );
        {
            let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
            for cell in field_cells.iter_mut() {
                cell.seasonal_work_state_mut()
                    .begin_step(CropWorkKind::Tending);
                cell.seasonal_work_state_mut().complete_active_step();
            }
        }

        run_lifecycle_sync(&mut app);

        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState {
                expected_units: 24,
                harvested_units: 0,
            })
        );
    }

    #[test]
    fn missed_sowing_window_never_turns_prepared_field_into_a_crop() {
        let mut app = lifecycle_app(Season::Summer);
        let (barley, _) = barley_definition(app.world().resource::<CropCatalog>());
        let settlement = spawn_settlement(&mut app);
        let field = spawn_field(
            &mut app,
            settlement,
            barley,
            FieldLifecycleStage::Prepared,
            Season::Spring,
        );

        run_lifecycle_sync(&mut app);
        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Prepared)
        );

        set_season(&mut app, Season::Autumn);
        run_lifecycle_sync(&mut app);
        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Prepared)
        );

        set_season(&mut app, Season::Winter);
        run_lifecycle_sync(&mut app);
        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Fallow)
        );
    }

    #[test]
    fn missed_harvest_window_resets_harvestable_field_for_winter() {
        let mut app = lifecycle_app(Season::Winter);
        let (barley, _) = barley_definition(app.world().resource::<CropCatalog>());
        let settlement = spawn_settlement(&mut app);
        let field = spawn_field(
            &mut app,
            settlement,
            barley,
            FieldLifecycleStage::Harvestable,
            Season::Autumn,
        );
        *app.world_mut().get_mut::<FieldHarvestState>(field).unwrap() = FieldHarvestState {
            expected_units: 24,
            harvested_units: 0,
        };

        run_lifecycle_sync(&mut app);

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Fallow)
        );
        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState::default())
        );
    }

    #[test]
    fn harvested_fields_reset_cleanly_for_the_next_spring() {
        let mut app = lifecycle_app(Season::Winter);
        let (barley, _) = barley_definition(app.world().resource::<CropCatalog>());
        let settlement = spawn_settlement(&mut app);
        let field = spawn_field(
            &mut app,
            settlement,
            barley,
            FieldLifecycleStage::Harvested,
            Season::Autumn,
        );

        run_lifecycle_sync(&mut app);
        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Fallow)
        );

        set_season(&mut app, Season::Spring);
        run_lifecycle_sync(&mut app);
        let work_state = app.world().get::<FieldSeasonalWorkState>(field).unwrap();
        let definition = app.world().resource::<CropCatalog>().definition(barley);
        assert_eq!(work_state.season(), Season::Spring);
        assert_eq!(
            next_field_work_step(
                FieldLifecycleStage::Fallow,
                work_state,
                definition,
                Season::Spring
            ),
            Some(CropWorkKind::Plowing)
        );
    }
}
