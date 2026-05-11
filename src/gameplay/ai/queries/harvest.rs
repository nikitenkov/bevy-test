use super::super::*;
use super::reservations::ReservationQueries;

#[derive(SystemParam)]
pub struct HarvestQueries<'w, 's> {
    pub exploration: Option<Res<'w, world::WorldExplorationState>>,
    pub navigation: Query<'w, 's, &'static world::NavigationGrid, With<world::WorldMap>>,
    pub harvest_roots: Query<
        'w,
        's,
        (&'static world::GridPosition, &'static world::HarvestFacets),
        With<world::ResourceNode>,
    >,
    pub harvest_facets: Query<
        'w,
        's,
        (
            &'static economy::ResourceNodeStock,
            Option<&'static economy::HarvestWorkProfile>,
            &'static world::HarvestFacetOf,
        ),
        With<world::HarvestFacet>,
    >,
    pub harvest_work_profiles: Query<'w, 's, &'static economy::HarvestWorkProfile>,
}

impl<'w, 's> HarvestQueries<'w, 's> {
    pub fn exploration_read(&self) -> Option<world::WorldExplorationRead<'_>> {
        if let Some(exploration) = self.exploration.as_deref() {
            return Some(world::WorldExplorationRead::from_state(exploration));
        }

        self.navigation.single().ok().map(|navigation| {
            world::WorldExplorationRead::legacy_full_visibility_for_tests(navigation.dimensions())
        })
    }

    fn harvest_root_is_known(&self, root: Entity) -> bool {
        let Some(exploration) = self.exploration_read() else {
            return true;
        };
        self.harvest_roots
            .get(root)
            .ok()
            .is_some_and(|(position, _)| exploration.static_source_is_known(*position))
    }

    pub fn harvest_work_profile(&self, entity: Entity) -> Option<economy::HarvestWorkProfile> {
        if let Ok(profile) = self.harvest_work_profiles.get(entity) {
            return Some(*profile);
        }
        if let Ok((_, harvest_work, _)) = self.harvest_facets.get(entity) {
            return harvest_work.copied();
        }

        self.harvest_roots.get(entity).ok().and_then(|(_, facets)| {
            facets.iter().find_map(|facet| {
                self.harvest_facets
                    .get(facet)
                    .ok()
                    .and_then(|(_, harvest_work, _)| harvest_work.copied())
            })
        })
    }

    pub fn harvest_source_for_resource(
        &self,
        entity: Entity,
        resource: settlement::ResourceId,
    ) -> Option<HarvestPlanningSource> {
        if let Ok((stock, harvest_work, owner)) = self.harvest_facets.get(entity) {
            if !self.harvest_root_is_known(owner.owner()) {
                return None;
            }
            return stock
                .is_resource(resource)
                .then_some(HarvestPlanningSource {
                    root: owner.owner(),
                    facet: entity,
                    remaining: stock.remaining(),
                    harvest_work: harvest_work.copied(),
                });
        }

        let (_, facets) = self.harvest_roots.get(entity).ok()?;
        if !self.harvest_root_is_known(entity) {
            return None;
        }
        facets.iter().find_map(|facet| {
            let (stock, harvest_work, owner) = self.harvest_facets.get(facet).ok()?;
            stock
                .is_resource(resource)
                .then_some(HarvestPlanningSource {
                    root: owner.owner(),
                    facet,
                    remaining: stock.remaining(),
                    harvest_work: harvest_work.copied(),
                })
        })
    }

    pub fn available_node_amount(
        &self,
        reservations: &ReservationQueries,
        entity: Entity,
        resource: settlement::ResourceId,
    ) -> Option<u32> {
        let source = self.harvest_source_for_resource(entity, resource)?;
        let reserved = reservations.reserved_amount(
            source.facet,
            Some(resource),
            economy::ReservationKind::Source,
            &[reservation_purposes::HARVEST_SOURCE],
        );
        Some(source.remaining.saturating_sub(reserved))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestPlanningSource {
    pub root: Entity,
    pub facet: Entity,
    pub remaining: u32,
    pub harvest_work: Option<economy::HarvestWorkProfile>,
}
