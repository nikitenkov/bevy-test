use super::super::*;
use super::inventory::ResolvedHungerFoodSource;
use super::reservations::ReservationQueries;
use crate::gameplay::construction::components::{
    Building, Enterable, RestQuality, RestSpotDefinitions, ShelterCapacity, WorkstationCapacity,
};
use crate::gameplay::construction::lifecycle::{
    ConstructionSiteSnapshot, ConstructionSiteSnapshotCollector, ConstructionSiteSnapshotError,
    ConstructionSiteView,
};
use crate::gameplay::construction::prelude::ConstructionCatalog;
use crate::gameplay::construction::runtime::capabilities::rest_quality_capability_id;
use crate::gameplay::construction::workstation::WorkstationSemanticsQueries;
use crate::gameplay::crafting::WorkstationRecipeExecutionMode;

#[derive(SystemParam)]
pub struct ConstructionQueries<'w, 's> {
    pub construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    pub recipe_catalog: Option<Res<'w, RecipeCatalog>>,
    pub construction_site_snapshots: ConstructionSiteSnapshotCollector<'w, 's>,
    pub workstation_semantics: WorkstationSemanticsQueries<'w, 's>,
    pub workbench_owners: Query<
        'w,
        's,
        &'static crate::gameplay::construction::workstation::WorkstationWorkbenchOwner,
    >,
    pub workstations: Query<
        'w,
        's,
        (
            Entity,
            &'static settlement::BelongsToSettlement,
            Option<&'static world::GridPosition>,
        ),
        (
            With<WorkstationCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    pub shelters: Query<
        'w,
        's,
        (
            Entity,
            &'static settlement::BelongsToSettlement,
            Option<&'static world::GridPosition>,
            &'static ShelterCapacity,
        ),
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    pub enterables: Query<
        'w,
        's,
        (),
        (
            With<Enterable>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
    active_sleepers: Option<Res<'w, ShelterSleepOccupancy>>,
    sleep_slot_claims: Option<Res<'w, ShelterSleepSlotClaims>>,
    rest_spot_claims: Option<Res<'w, ShelterRestSpotClaims>>,
    rest_spot_definitions: Query<
        'w,
        's,
        &'static RestSpotDefinitions,
        Without<construction::ConstructionRuntimeIssues>,
    >,
    shelter_buildings: Query<
        'w,
        's,
        &'static Building,
        (
            With<ShelterCapacity>,
            Without<construction::ConstructionRuntimeIssues>,
        ),
    >,
}

impl<'w, 's> ConstructionQueries<'w, 's> {
    fn assigned_workbench_snapshot(
        &self,
        workbench: Entity,
    ) -> Option<crate::gameplay::construction::workstation::WorkstationWorkbenchSnapshot> {
        let snapshot = self.workstation_semantics.workbench_snapshot(workbench)?;
        snapshot.assignment?;
        Some(snapshot)
    }

    fn workbench_input_requirement(
        &self,
        workbench: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let recipe_catalog = self.recipe_catalog.as_deref()?;
        let recipe = self
            .assigned_workbench_snapshot(workbench)?
            .assignment?
            .recipe;
        recipe_catalog
            .recipe_definition(recipe)?
            .inputs
            .iter()
            .find(|input| input.resource == resource)
            .map(|input| input.amount)
    }

    fn assigned_workbench_recipe_definition(
        &self,
        workbench: Entity,
    ) -> Option<&'static RecipeDefinition> {
        let recipe_catalog = self.recipe_catalog.as_deref()?;
        let recipe = self
            .assigned_workbench_snapshot(workbench)?
            .assignment?
            .recipe;
        recipe_catalog.recipe_definition(recipe)
    }

    pub fn workbench_owner(&self, workbench: Entity) -> Option<Entity> {
        Some(self.workbench_owners.get(workbench).ok()?.workstation())
    }

    pub fn workbench_can_accept_inputs(&self, workbench: Entity) -> Option<bool> {
        self.assigned_workbench_snapshot(workbench)?;
        self.workstation_semantics
            .workbench_can_accept_inputs(workbench)
    }

    pub fn workbench_can_start_unattended_processing(&self, workbench: Entity) -> Option<bool> {
        let recipe = self.assigned_workbench_recipe_definition(workbench)?;
        let snapshot = self.assigned_workbench_snapshot(workbench)?;
        Some(
            recipe.workstation_execution_mode() == WorkstationRecipeExecutionMode::Unattended
                && snapshot.lifecycle.is_ready_for_attended_execution()
                && snapshot.unattended_process.is_none(),
        )
    }

    pub fn workbench_is_unattended_processing(&self, workbench: Entity) -> Option<bool> {
        self.assigned_workbench_snapshot(workbench)?;
        self.workstation_semantics
            .workbench_is_unattended_processing(workbench)
    }

    pub fn workbench_is_ready_to_unload(&self, workbench: Entity) -> Option<bool> {
        self.assigned_workbench_snapshot(workbench)?;
        self.workstation_semantics
            .workbench_is_ready_to_unload(workbench)
    }

    pub fn ready_to_unload_workbench_output_resource(
        &self,
        workbench: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        self.assigned_workbench_snapshot(workbench)?;
        self.workstation_semantics
            .ready_to_unload_workbench_resource_amount(workbench, resource)
    }

    pub fn workbench_unattended_progress_fraction(&self, workbench: Entity) -> Option<f32> {
        self.assigned_workbench_snapshot(workbench)?;
        self.workstation_semantics
            .workbench_unattended_progress_fraction(workbench)
    }

    pub fn workbench_unattended_remaining_duration(
        &self,
        workbench: Entity,
    ) -> Option<GameTimeDuration> {
        self.assigned_workbench_snapshot(workbench)?;
        self.workstation_semantics
            .workbench_unattended_remaining_duration(workbench)
    }

    pub fn workstation_workbench_at_slot(&self, workstation: Entity, slot: u8) -> Option<Entity> {
        self.workstation_semantics
            .workbench_entities(workstation)?
            .iter()
            .find(|workbench| {
                self.workstation_semantics
                    .workbench_snapshot(*workbench)
                    .is_some_and(|snapshot| snapshot.slot == slot)
            })
    }

    fn reserved_work_order_output_capacity(
        &self,
        reservations: &ReservationQueries,
        workstation: Entity,
    ) -> Option<u32> {
        Some(
            self.workstation_semantics
                .workbench_entities(workstation)?
                .iter()
                .map(|bench| {
                    reservations.reserved_amount(
                        bench,
                        None,
                        economy::ReservationKind::Destination,
                        &[reservation_purposes::WORK_ORDER_OUTPUT_CAPACITY],
                    )
                })
                .sum(),
        )
    }

    pub fn is_enterable(&self, entity: Entity) -> bool {
        self.enterables.get(entity).is_ok()
    }

    pub fn shelter_rest_quality(&self, shelter: Entity) -> Option<RestQuality> {
        let construction_catalog = self.construction_catalog.as_deref()?;
        let building = self.shelter_buildings.get(shelter).ok()?;
        let definition = construction_catalog.definition(building.content_id())?;
        definition
            .try_capability(&rest_quality_capability_id())
            .ok()
            .flatten()
            .copied()
    }

    pub fn shelter_rest_spots(&self, shelter: Entity) -> Option<&RestSpotDefinitions> {
        self.rest_spot_definitions.get(shelter).ok()
    }

    pub fn shelter_rest_spot_quality(&self, shelter: Entity, slot: u8) -> Option<f32> {
        Some(
            self.shelter_rest_spots(shelter)?
                .get(slot)?
                .quality_multiplier,
        )
    }

    pub fn is_rest_spot_claimed(&self, shelter: Entity, slot: u8) -> bool {
        self.rest_spot_claims
            .as_deref()
            .is_some_and(|claims| claims.is_claimed(shelter, slot))
    }

    pub fn available_rest_spot_slots(&self, shelter: Entity) -> Option<Vec<u8>> {
        let spots = self.shelter_rest_spots(shelter)?;
        Some(
            spots
                .iter()
                .map(|(slot, _)| slot)
                .filter(|slot| !self.is_rest_spot_claimed(shelter, *slot))
                .collect(),
        )
    }

    pub fn active_sleepers(&self, shelter: Entity) -> Option<u8> {
        self.shelter_capacity(shelter)?;
        Some(
            self.active_sleepers
                .as_deref()
                .map_or(0, |occupancy| occupancy.active_sleepers(shelter)),
        )
    }

    pub fn claimed_sleep_slots(&self, shelter: Entity) -> Option<u8> {
        self.shelter_capacity(shelter)?;
        Some(
            self.sleep_slot_claims
                .as_deref()
                .map_or(0, |claims| claims.claimed_slots(shelter)),
        )
    }

    pub fn available_sleep_slots(&self, shelter: Entity) -> Option<u8> {
        let capacity = self.shelter_capacity(shelter)?;
        let active = self.active_sleepers(shelter)?;
        let claimed = self.claimed_sleep_slots(shelter)?;
        Some(capacity.available_sleep_slots(active.max(claimed)))
    }

    pub fn available_claimable_sleep_slots(&self, shelter: Entity) -> Option<u8> {
        let capacity = self.shelter_capacity(shelter)?;
        Some(capacity.available_sleep_slots(self.claimed_sleep_slots(shelter)?))
    }

    pub fn shelter_sleep_slot_capacity(&self, shelter: Entity) -> Option<u8> {
        Some(self.shelter_capacity(shelter)?.sleep_slot_capacity())
    }

    pub fn shelter_capacity(&self, shelter: Entity) -> Option<ShelterCapacity> {
        self.shelters
            .get(shelter)
            .ok()
            .map(|(_, _, _, capacity)| *capacity)
    }

    pub fn available_workstation_input_capacity(
        &self,
        reservations: &ReservationQueries,
        workstation: Entity,
    ) -> Option<u32> {
        let remaining_capacity = self
            .workstation_semantics
            .remaining_input_capacity(workstation)?;
        let reserved = reservations.reserved_amount(
            workstation,
            None,
            economy::ReservationKind::Destination,
            &[reservation_purposes::WORKSTATION_INPUT_DEMAND],
        );
        Some(remaining_capacity.saturating_sub(reserved))
    }

    pub fn available_workstation_input_resource(
        &self,
        reservations: &ReservationQueries,
        workstation: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let stored = self
            .workstation_semantics
            .input_resource_amount(workstation, resource)?;
        let reserved = reservations.reserved_amount(
            workstation,
            Some(resource),
            economy::ReservationKind::Source,
            &[reservation_purposes::RECIPE_INPUT_SOURCE],
        );
        Some(stored.saturating_sub(reserved))
    }

    pub fn available_workstation_output_capacity(
        &self,
        reservations: &ReservationQueries,
        workstation: Entity,
    ) -> Option<u32> {
        let remaining_capacity = self
            .workstation_semantics
            .remaining_output_capacity(workstation)?;
        let reserved = reservations.reserved_amount(
            workstation,
            None,
            economy::ReservationKind::Destination,
            &[
                reservation_purposes::RECIPE_OUTPUT_CAPACITY,
                reservation_purposes::WORKBENCH_UNLOAD_OUTPUT_CAPACITY,
            ],
        );
        let work_order_reserved =
            self.reserved_work_order_output_capacity(reservations, workstation)?;
        Some(
            remaining_capacity
                .saturating_sub(reserved)
                .saturating_sub(work_order_reserved),
        )
    }

    pub fn available_workstation_output_resource(
        &self,
        reservations: &ReservationQueries,
        workstation: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let stored = self
            .workstation_semantics
            .output_resource_amount(workstation, resource)?;
        let reserved = reservations.reserved_amount(
            workstation,
            Some(resource),
            economy::ReservationKind::Source,
            &[reservation_purposes::WORKSTATION_OUTPUT_SOURCE],
        );
        Some(stored.saturating_sub(reserved))
    }

    pub fn edible_workstation_output_hunger_sources(
        &self,
        reservations: &ReservationQueries,
        settlement: Entity,
        resource_catalog: &ResourceCatalog,
        taxonomy_queries: &ResourceTaxonomyQueryService,
    ) -> Vec<ResolvedHungerFoodSource> {
        let mut candidates = self
            .workstations
            .iter()
            .filter(|(_, belongs_to, _)| belongs_to.settlement() == settlement)
            .flat_map(|(workstation, _, _)| {
                self.workstation_semantics
                    .output_inventory(workstation)
                    .into_iter()
                    .flat_map(move |inventory| {
                        inventory.iter().filter_map(move |(resource, _)| {
                            taxonomy_queries
                                .is_consumable_food(resource_catalog, resource)
                                .then(|| {
                                    self.available_workstation_output_resource(
                                        reservations,
                                        workstation,
                                        resource,
                                    )
                                })
                                .flatten()
                                .filter(|available| *available > 0)
                                .map(|available| {
                                    ResolvedHungerFoodSource::workstation_output(
                                        workstation,
                                        resource,
                                        available,
                                    )
                                })
                        })
                    })
            })
            .collect::<Vec<_>>();
        candidates.sort_by_key(|candidate| (candidate.source.index(), candidate.resource));
        candidates
    }

    pub fn available_workbench_input_demand(
        &self,
        reservations: &ReservationQueries,
        workbench: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let snapshot = self.assigned_workbench_snapshot(workbench)?;
        if !self.workbench_can_accept_inputs(workbench)? {
            return None;
        }

        let required = self.workbench_input_requirement(workbench, resource)?;
        let reserved = reservations.reserved_amount(
            workbench,
            Some(resource),
            economy::ReservationKind::Destination,
            &[reservation_purposes::WORKBENCH_INPUT_DEMAND],
        );
        Some(required.saturating_sub(snapshot.inventory.amount(resource).saturating_add(reserved)))
    }

    pub fn available_workbench_input_resource(
        &self,
        reservations: &ReservationQueries,
        workbench: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let snapshot = self.assigned_workbench_snapshot(workbench)?;
        if !snapshot.lifecycle.is_ready_for_attended_execution() {
            return None;
        }
        self.workbench_input_requirement(workbench, resource)?;
        let stored = self
            .workstation_semantics
            .workbench_resource_amount(workbench, resource)?;
        let reserved = reservations.reserved_amount(
            workbench,
            Some(resource),
            economy::ReservationKind::Source,
            &[reservation_purposes::WORKBENCH_INPUT_SOURCE],
        );
        Some(stored.saturating_sub(reserved))
    }

    pub fn available_completed_workbench_output_resource(
        &self,
        reservations: &ReservationQueries,
        workbench: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let snapshot = self.assigned_workbench_snapshot(workbench)?;
        if !snapshot.lifecycle.is_ready_to_unload() {
            return None;
        }

        let stored = self.ready_to_unload_workbench_output_resource(workbench, resource)?;
        let reserved = reservations.reserved_amount(
            workbench,
            Some(resource),
            economy::ReservationKind::Source,
            &[reservation_purposes::COMPLETED_WORKBENCH_OUTPUT_SOURCE],
        );
        Some(stored.saturating_sub(reserved))
    }

    pub fn available_work_order_output_capacity(
        &self,
        reservations: &ReservationQueries,
        workbench: Entity,
    ) -> Option<u32> {
        let snapshot = self.assigned_workbench_snapshot(workbench)?;
        if !snapshot.lifecycle.is_ready_for_attended_execution() {
            return None;
        }
        let workstation = self.workbench_owner(workbench)?;
        self.available_workstation_output_capacity(reservations, workstation)
    }

    pub fn available_workstation_input_demand(
        &self,
        reservations: &ReservationQueries,
        workstation: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let recipe_catalog = self.recipe_catalog.as_deref()?;
        let supported_demand = self.workstation_semantics.supported_input_demand(
            recipe_catalog,
            workstation,
            resource,
        )?;
        let available_capacity =
            self.available_workstation_input_capacity(reservations, workstation)?;
        Some(supported_demand.min(available_capacity))
    }

    pub fn outstanding_construction_demand(
        &self,
        site: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        self.construction_site_snapshot(site)?
            .outstanding_amount(resource)
    }

    pub fn construction_site_snapshot(&self, site: Entity) -> Option<ConstructionSiteSnapshot> {
        match self.construction_site_snapshots.try_snapshot(site) {
            Ok(snapshot) => snapshot,
            Err(ConstructionSiteSnapshotError::RuntimeIssue { .. }) => None,
            Err(ConstructionSiteSnapshotError::IncompleteSite {
                missing_components, ..
            }) => {
                warn!(
                    target: "construction",
                    ?site,
                    "construction site is missing runtime components: {missing_components:?}"
                );
                None
            }
            Err(ConstructionSiteSnapshotError::InvalidSite { error, .. }) => {
                warn!(
                    target: "construction",
                    ?site,
                    "failed to collect construction site snapshot: {error}"
                );
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::lifecycle::ConstructionMaterialProgress;
    use crate::gameplay::construction::{building_requirements, test_construction_catalog};
    use crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs;
    use crate::prelude::*;

    fn sticks() -> ResourceId {
        test_id("sticks")
    }

    fn stone() -> ResourceId {
        test_id("stone")
    }

    fn inventory_with(resources: &[(ResourceId, u32)]) -> Inventory {
        let mut inventory = Inventory::default();
        for (resource, amount) in resources {
            inventory.add_stable(*resource, *amount);
        }
        inventory
    }

    #[test]
    fn site_snapshot_and_outstanding_demand_share_construction_logic() {
        let mut world = World::default();
        world.insert_resource(test_construction_catalog());
        let settlement = world.spawn_empty().id();
        let site = world
            .spawn((
                crate::gameplay::construction::prelude::ConstructionSite,
                settlement::BelongsToSettlement(settlement),
                world::GridPosition::new(4, 7),
                crate::gameplay::construction::prelude::ConstructionTarget(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                building_requirements(
                    &crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                inventory_with(&[(sticks(), 4), (stone(), 3)]),
                crate::gameplay::construction::components::RemainingConstructionWork(20),
                crate::gameplay::construction::components::ActiveBuilderLimit(2),
                crate::gameplay::construction::components::ActiveBuilders(1),
            ))
            .id();

        let mut state = SystemState::<ConstructionQueries>::new(&mut world);
        let queries = state.get(&mut world);
        let snapshot = queries
            .construction_site_snapshot(site)
            .expect("construction site snapshot should exist");

        assert_eq!(
            snapshot.state(),
            crate::gameplay::construction::prelude::ConstructionState::Planned
        );
        assert_eq!(snapshot.completed_work(), 15);
        assert_eq!(snapshot.available_builder_slots(), 1);
        assert_eq!(snapshot.outstanding_amount(sticks()), Some(8));
        assert_eq!(
            snapshot.material_progress().collect::<Vec<_>>(),
            vec![
                ConstructionMaterialProgress {
                    resource: sticks(),
                    delivered: 4,
                    required: 12,
                },
                ConstructionMaterialProgress {
                    resource: stone(),
                    delivered: 3,
                    required: 8,
                },
            ]
        );
        assert_eq!(
            queries.outstanding_construction_demand(site, sticks()),
            Some(8)
        );
    }

    #[test]
    fn workstation_queries_share_construction_semantics_and_subtract_reservations() {
        let mut world = World::default();
        ensure_test_gameplay_catalogs(&mut world);
        let settlement = world.spawn_empty().id();
        let owner = world.spawn_empty().id();
        let workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
                crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from("cooking"),
                ]),
            ))
            .id();
        let primitive_workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 5,
                    output_buffer_capacity: 5,
                },
                crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from(
                        "primitive_crafting",
                    ),
                ]),
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::new(
                inventory_with(&[(sticks(), 2)]),
                inventory_with(&[(stone(), 3)]),
            ),
        );
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            primitive_workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        );
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workstation),
            economy::Reservation {
                resource: sticks(),
                amount: 1,
                kind: economy::ReservationKind::Source,
                purpose: reservation_purposes::RECIPE_INPUT_SOURCE,
            },
        ));
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workstation),
            economy::Reservation {
                resource: sticks(),
                amount: 1,
                kind: economy::ReservationKind::Destination,
                purpose: reservation_purposes::WORKSTATION_INPUT_DEMAND,
            },
        ));
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workstation),
            economy::Reservation {
                resource: stone(),
                amount: 2,
                kind: economy::ReservationKind::Source,
                purpose: reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
            },
        ));
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workstation),
            economy::Reservation {
                resource: stone(),
                amount: 1,
                kind: economy::ReservationKind::Destination,
                purpose: reservation_purposes::RECIPE_OUTPUT_CAPACITY,
            },
        ));

        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (queries, reservations) = state.get(&mut world);

        assert_eq!(
            queries.available_workstation_input_capacity(&reservations, workstation),
            Some(1)
        );
        assert_eq!(
            queries.available_workstation_input_resource(&reservations, workstation, sticks()),
            Some(1)
        );
        assert_eq!(
            queries.available_workstation_input_demand(
                &reservations,
                workstation,
                test_id("raw_fish")
            ),
            Some(1)
        );
        assert_eq!(
            queries.available_workstation_input_demand(
                &reservations,
                primitive_workstation,
                sticks()
            ),
            Some(3)
        );
        assert_eq!(
            queries.available_workstation_output_capacity(&reservations, workstation),
            Some(1)
        );
        assert_eq!(
            queries.available_workstation_output_resource(&reservations, workstation, stone()),
            Some(1)
        );
    }

    #[test]
    fn edible_workstation_output_hunger_sources_return_available_output_food() {
        let mut world = World::default();
        ensure_test_gameplay_catalogs(&mut world);
        let settlement = world.spawn_empty().id();
        let workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::new(
                inventory_with(&[(test_id("dried_fish"), 4)]),
                inventory_with(&[(test_id("cooked_fish"), 3)]),
            ),
        );
        let resource_catalog = world.resource::<ResourceCatalog>().clone();
        let taxonomy_queries = world.resource::<ResourceTaxonomyQueryService>().clone();
        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (queries, reservations) = state.get(&mut world);

        assert_eq!(
            queries.edible_workstation_output_hunger_sources(
                &reservations,
                settlement,
                &resource_catalog,
                &taxonomy_queries,
            ),
            vec![ResolvedHungerFoodSource::workstation_output(
                workstation,
                test_id("cooked_fish"),
                3,
            )]
        );
    }

    #[test]
    fn edible_workstation_output_hunger_sources_subtract_reserved_output() {
        let mut world = World::default();
        ensure_test_gameplay_catalogs(&mut world);
        let settlement = world.spawn_empty().id();
        let owner = world.spawn_empty().id();
        let workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::new(
                Inventory::default(),
                inventory_with(&[(test_id("cooked_fish"), 3)]),
            ),
        );
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workstation),
            economy::Reservation {
                resource: test_id("cooked_fish"),
                amount: 1,
                kind: economy::ReservationKind::Source,
                purpose: reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
            },
        ));
        let resource_catalog = world.resource::<ResourceCatalog>().clone();
        let taxonomy_queries = world.resource::<ResourceTaxonomyQueryService>().clone();
        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (queries, reservations) = state.get(&mut world);

        assert_eq!(
            queries.edible_workstation_output_hunger_sources(
                &reservations,
                settlement,
                &resource_catalog,
                &taxonomy_queries,
            ),
            vec![ResolvedHungerFoodSource::workstation_output(
                workstation,
                test_id("cooked_fish"),
                2,
            )]
        );
    }

    #[test]
    fn edible_workstation_output_hunger_sources_ignore_raw_other_settlement_and_ready_to_unload_food()
     {
        let mut world = World::default();
        ensure_test_gameplay_catalogs(&mut world);
        let settlement = world.spawn_empty().id();
        let other_settlement = world.spawn_empty().id();
        let raw_only_workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        let other_workstation = world
            .spawn((
                settlement::BelongsToSettlement(other_settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        let ready_to_unload_workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            raw_only_workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::new(
                inventory_with(&[(test_id("cooked_fish"), 2)]),
                inventory_with(&[(test_id("raw_fish"), 1)]),
            ),
        );
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            other_workstation,
            Some(settlement::BelongsToSettlement(other_settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::new(
                Inventory::default(),
                inventory_with(&[(test_id("cooked_fish"), 2)]),
            ),
        );
        crate::gameplay::construction::install_workstation_storage_entities(
            &mut world,
            ready_to_unload_workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::default(),
            vec![crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: inventory_with(&[(test_id("dried_fish"), 1)]),
                unattended_process: Some(
                    crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
                        crate::gameplay::crafting::DRY_FISH,
                        GameTimer::new(GameTimeDuration::from_hours(1))
                            .with_elapsed(GameTimeDuration::from_hours(1)),
                        vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                    ),
                ),
            }],
        );
        let resource_catalog = world.resource::<ResourceCatalog>().clone();
        let taxonomy_queries = world.resource::<ResourceTaxonomyQueryService>().clone();
        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (queries, reservations) = state.get(&mut world);

        assert!(
            queries
                .edible_workstation_output_hunger_sources(
                    &reservations,
                    settlement,
                    &resource_catalog,
                    &taxonomy_queries,
                )
                .is_empty()
        );
    }

    #[test]
    fn workbench_queries_validate_assignment_scoped_inputs_and_output_capacity() {
        let mut world = World::default();
        world.insert_resource(crate::prelude::test_recipe_catalog());
        let settlement = world.spawn_empty().id();
        let owner = world.spawn_empty().id();
        let workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 2,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            &mut world,
            workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::new(
                Inventory::default(),
                inventory_with(&[(stone(), 2)]),
            ),
            vec![
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle:
                        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::AwaitingInputs,
                    assignment: Some(
                        crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                            recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                        },
                    ),
                    inventory: inventory_with(&[(sticks(), 1)]),
                    unattended_process: None,
                },
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle:
                        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                    assignment: Some(
                        crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                            recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                        },
                    ),
                    inventory: inventory_with(&[(sticks(), 1), (stone(), 1)]),
                    unattended_process: None,
                },
            ],
        );
        let bench_a = workbenches.as_slice()[0];
        let bench_b = workbenches.as_slice()[1];
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(bench_a),
            economy::Reservation {
                resource: stone(),
                amount: 1,
                kind: economy::ReservationKind::Destination,
                purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
            },
        ));
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(bench_b),
            economy::Reservation {
                resource: sticks(),
                amount: 1,
                kind: economy::ReservationKind::Source,
                purpose: reservation_purposes::WORKBENCH_INPUT_SOURCE,
            },
        ));
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workstation),
            economy::Reservation {
                resource: stone(),
                amount: 1,
                kind: economy::ReservationKind::Destination,
                purpose: reservation_purposes::RECIPE_OUTPUT_CAPACITY,
            },
        ));
        world.spawn((
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(bench_b),
            economy::Reservation {
                resource: stone(),
                amount: 1,
                kind: economy::ReservationKind::Destination,
                purpose: reservation_purposes::WORK_ORDER_OUTPUT_CAPACITY,
            },
        ));

        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (queries, reservations) = state.get(&mut world);

        assert_eq!(
            queries.available_workbench_input_demand(&reservations, bench_a, stone()),
            Some(0)
        );
        assert_eq!(
            queries.available_workbench_input_demand(&reservations, bench_a, sticks()),
            Some(0)
        );
        assert_eq!(
            queries.available_workbench_input_demand(&reservations, bench_a, test_id("raw_fish")),
            None
        );
        assert_eq!(
            queries.available_workbench_input_resource(&reservations, bench_a, sticks()),
            None
        );
        assert_eq!(
            queries.available_workbench_input_resource(&reservations, bench_b, sticks()),
            Some(0)
        );
        assert_eq!(
            queries.available_work_order_output_capacity(&reservations, bench_a),
            None
        );
        assert_eq!(
            queries.available_work_order_output_capacity(&reservations, bench_b),
            Some(1)
        );
        assert_eq!(
            queries.available_workstation_output_capacity(&reservations, workstation),
            Some(1)
        );
    }

    #[test]
    fn unattended_workbench_queries_report_mode_progress_and_completed_outputs() {
        let mut world = World::default();
        world.insert_resource(crate::prelude::test_recipe_catalog());
        let settlement = world.spawn_empty().id();
        let workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                crate::gameplay::construction::components::WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 4,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        let duration = GameTimeDuration::from_hours(12);
        let processing = crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
            crate::gameplay::crafting::DRY_FISH,
            GameTimer::new(duration).with_elapsed(GameTimeDuration::from_hours(6)),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
        let completed = crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
            crate::gameplay::crafting::DRY_FISH,
            GameTimer::new(duration).with_elapsed(duration),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            &mut world,
            workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::default(),
            vec![
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle:
                        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::AwaitingInputs,
                    assignment: Some(
                        crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                            recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                        },
                    ),
                    inventory: inventory_with(&[(sticks(), 1)]),
                    unattended_process: None,
                },
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle:
                        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                    assignment: Some(
                        crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                            recipe: crate::gameplay::crafting::DRY_FISH,
                        },
                    ),
                    inventory: inventory_with(&[(test_id("raw_fish"), 1)]),
                    unattended_process: None,
                },
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle:
                        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing,
                    assignment: Some(
                        crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                            recipe: crate::gameplay::crafting::DRY_FISH,
                        },
                    ),
                    inventory: inventory_with(&[(test_id("raw_fish"), 1)]),
                    unattended_process: Some(processing),
                },
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle:
                        crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                    assignment: Some(
                        crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                            recipe: crate::gameplay::crafting::DRY_FISH,
                        },
                    ),
                    inventory: inventory_with(&[(test_id("dried_fish"), 1)]),
                    unattended_process: Some(completed),
                },
            ],
        );
        let awaiting = workbenches.as_slice()[0];
        let ready = workbenches.as_slice()[1];
        let active = workbenches.as_slice()[2];
        let finished = workbenches.as_slice()[3];
        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (queries, reservations) = state.get(&mut world);

        assert_eq!(queries.workbench_can_accept_inputs(awaiting), Some(true));
        assert_eq!(
            queries.workbench_can_start_unattended_processing(awaiting),
            Some(false)
        );
        assert_eq!(
            queries.workbench_can_start_unattended_processing(ready),
            Some(true)
        );
        assert_eq!(
            queries.workbench_is_unattended_processing(active),
            Some(true)
        );
        assert_eq!(queries.workbench_is_ready_to_unload(finished), Some(true));
        assert_eq!(
            queries.ready_to_unload_workbench_output_resource(finished, test_id("dried_fish")),
            Some(1)
        );
        assert_eq!(
            queries.workbench_unattended_progress_fraction(active),
            Some(0.5)
        );
        assert_eq!(
            queries.workbench_unattended_remaining_duration(active),
            Some(GameTimeDuration::from_hours(6))
        );
        assert_eq!(
            queries.available_workbench_input_demand(&reservations, active, test_id("raw_fish")),
            None
        );
        assert_eq!(
            queries.available_workbench_input_demand(&reservations, finished, test_id("raw_fish")),
            None
        );
        assert_eq!(
            queries.available_workbench_input_resource(&reservations, active, test_id("raw_fish")),
            None
        );
        assert_eq!(
            queries.available_work_order_output_capacity(&reservations, active),
            None
        );
        assert_eq!(
            queries.available_work_order_output_capacity(&reservations, finished),
            None
        );
        assert_eq!(
            queries.available_completed_workbench_output_resource(
                &reservations,
                finished,
                test_id("dried_fish"),
            ),
            Some(1)
        );
    }
}
