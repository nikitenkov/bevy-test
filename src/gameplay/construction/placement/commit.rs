use super::planning::{
    build_runtime_building_placement_plan, prepare_regular_runtime_building_placement,
    prepare_scripted_runtime_building_placement,
};
use super::types::*;
use crate::gameplay::construction::ConstructionSitePlaced;
use crate::prelude::*;

#[derive(SystemParam)]
struct FootprintOccupantCollector<'w, 's> {
    living_agents: Query<'w, 's, (Entity, &'static PhysicalPosition), With<LivingAgent>>,
}

impl FootprintOccupantCollector<'_, '_> {
    fn collect_footprint_occupants(
        &self,
        navigation: &NavigationGrid,
        validated: &ValidatedPlacement,
    ) -> Vec<(Entity, GridPosition)> {
        let footprint_cells: HashSet<GridPosition> =
            validated.footprint.cells().iter().copied().collect();

        self.living_agents
            .iter()
            // Keep the runtime query seam explicit here while the downstream
            // displacement helper still treats footprint membership as the
            // authoritative cell-based filter.
            .filter_map(|(entity, pos)| {
                let cell = navigation.world_to_cell(pos.0)?;
                footprint_cells.contains(&cell).then_some((entity, cell))
            })
            .collect()
    }
}

#[derive(SystemParam)]
pub struct RuntimeBuildingPlacementPlanCollector<'w, 's> {
    construction_catalog: Res<'w, ConstructionCatalog>,
    footprint_occupants: FootprintOccupantCollector<'w, 's>,
    settlement_unlocks: Query<'w, 's, &'static SettlementUnlockState>,
}

impl RuntimeBuildingPlacementPlanCollector<'_, '_> {
    pub fn plan_scripted_placement(
        &self,
        navigation: &NavigationGrid,
        request: ScriptedBuildingPlacement,
    ) -> Result<RuntimeBuildingPlacementPlan, RuntimeBuildingPlacementError> {
        let placement = prepare_scripted_runtime_building_placement(
            &self.construction_catalog,
            navigation,
            request,
        )
        .map_err(RuntimeBuildingPlacementError::InvalidPlacement)?;

        Ok(self.build_plan(navigation, placement))
    }

    pub fn plan_regular_placement(
        &self,
        navigation: &NavigationGrid,
        request: RuntimeBuildingPlacement,
    ) -> Result<RuntimeBuildingPlacementPlan, RuntimeBuildingPlacementError> {
        let settlement_unlocks = self
            .settlement_unlocks
            .get(request.settlement)
            .map_err(|_| RuntimeBuildingPlacementError::MissingSettlementUnlockState)?;
        let placement = prepare_regular_runtime_building_placement(
            &self.construction_catalog,
            settlement_unlocks,
            navigation,
            request,
        )
        .map_err(RuntimeBuildingPlacementError::InvalidPlacement)?;

        Ok(self.build_plan(navigation, placement))
    }

    fn build_plan(
        &self,
        navigation: &NavigationGrid,
        placement: ValidatedRuntimeBuildingPlacement,
    ) -> RuntimeBuildingPlacementPlan {
        let footprint_occupants = self
            .footprint_occupants
            .collect_footprint_occupants(navigation, &placement.validated);

        build_runtime_building_placement_plan(navigation, placement, &footprint_occupants)
    }
}

#[derive(SystemParam)]
pub struct ConstructionSitePlacementCommitter<'w, 's> {
    commands: Commands<'w, 's>,
    placed_sites: Option<MessageWriter<'w, ConstructionSitePlaced>>,
}

impl<'w, 's> ConstructionSitePlacementCommitter<'w, 's> {
    pub fn place_construction_site(
        &mut self,
        navigation: &mut NavigationGrid,
        plan: &RuntimeBuildingPlacementPlan,
    ) -> Entity {
        commit_placement_plan(
            &mut self.commands,
            self.placed_sites.as_mut(),
            navigation,
            plan,
        )
    }
}

#[derive(SystemParam)]
pub struct RuntimeBuildingPlacementContext<'w, 's> {
    navigation: Query<'w, 's, &'static mut NavigationGrid, With<WorldMap>>,
    planner: RuntimeBuildingPlacementPlanCollector<'w, 's>,
    committer: ConstructionSitePlacementCommitter<'w, 's>,
}

impl<'w, 's> RuntimeBuildingPlacementContext<'w, 's> {
    pub fn plan_scripted_placement(
        &mut self,
        request: ScriptedBuildingPlacement,
    ) -> Result<RuntimeBuildingPlacementPlan, RuntimeBuildingPlacementError> {
        let (navigation_query, planner) = (&mut self.navigation, &self.planner);
        let navigation = navigation_query
            .single_mut()
            .map_err(|_| RuntimeBuildingPlacementError::MissingNavigationGrid)?;

        planner.plan_scripted_placement(&navigation, request)
    }

    pub fn plan_regular_placement(
        &mut self,
        request: RuntimeBuildingPlacement,
    ) -> Result<RuntimeBuildingPlacementPlan, RuntimeBuildingPlacementError> {
        let (navigation_query, planner) = (&mut self.navigation, &self.planner);
        let navigation = navigation_query
            .single_mut()
            .map_err(|_| RuntimeBuildingPlacementError::MissingNavigationGrid)?;

        planner.plan_regular_placement(&navigation, request)
    }

    pub fn place_construction_site(
        &mut self,
        plan: &RuntimeBuildingPlacementPlan,
    ) -> Result<Entity, RuntimeBuildingPlacementError> {
        let (navigation_query, committer) = (&mut self.navigation, &mut self.committer);
        let mut navigation = navigation_query
            .single_mut()
            .map_err(|_| RuntimeBuildingPlacementError::MissingNavigationGrid)?;

        Ok(committer.place_construction_site(&mut navigation, plan))
    }
}

fn spawn_queued_construction_site(
    commands: &mut Commands,
    placed_sites: Option<&mut MessageWriter<ConstructionSitePlaced>>,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
) -> Entity {
    let site = commands
        .spawn((
            ConstructionSiteBundle::new(settlement),
            anchor,
            ConstructionTarget(building.clone()),
            ConstructionState::Planned,
        ))
        .id();

    if let Some(placed_sites) = placed_sites {
        placed_sites.write(ConstructionSitePlaced {
            entity: site,
            settlement,
            building,
        });
    }

    site
}

fn commit_placement_plan(
    commands: &mut Commands,
    placed_sites: Option<&mut MessageWriter<ConstructionSitePlaced>>,
    navigation: &mut NavigationGrid,
    plan: &RuntimeBuildingPlacementPlan,
) -> Entity {
    let site = spawn_queued_construction_site(
        commands,
        placed_sites,
        plan.placement.request.settlement,
        plan.placement.request.building.clone(),
        plan.placement.request.anchor,
    );

    navigation.apply_dynamic_footprint(
        &plan.placement.validated.footprint,
        DynamicBlocker::ConstructionSite,
    );
    commands
        .entity(site)
        .insert(PendingDynamicNavigationBlocker::new(
            DynamicBlocker::ConstructionSite,
        ));

    for displacement in &plan.displaced_agents {
        commands.entity(displacement.entity).insert((
            PhysicalPosition(displacement.target_world),
            PreviousPhysicalPosition(displacement.target_world),
        ));
        commands
            .entity(displacement.entity)
            .remove::<(NavigationRoute, MoveToTarget)>();
    }

    site
}

/// Player-facing runtime placement: validate content, unlock state, and
/// geometry before mutating the world.
pub fn place_regular_building_order(
    context: &mut RuntimeBuildingPlacementContext,
    request: RuntimeBuildingPlacement,
) -> Result<Entity, RuntimeBuildingPlacementError> {
    let plan = context.plan_regular_placement(request)?;
    context.place_construction_site(&plan)
}

/// Privileged scripted/bootstrap placement that validates geometry only before
/// mutating the world.
pub fn place_scripted_building_order(
    context: &mut RuntimeBuildingPlacementContext,
    request: ScriptedBuildingPlacement,
) -> Result<Entity, RuntimeBuildingPlacementError> {
    let plan = context.plan_scripted_placement(request)?;
    context.place_construction_site(&plan)
}
