use super::super::*;
use super::spatial::SpatialQueries;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaunaAiProfile {
    species: Option<world::WildlifeSpeciesId>,
    herd: Option<Entity>,
    sex: Option<LivingSex>,
    maturity_stage: LivingMaturityStage,
    pregnant: bool,
    juvenile_movement_multiplier: Option<f32>,
    capabilities: FaunaAiCapabilities,
}

impl FaunaAiProfile {
    pub const fn species(self) -> Option<world::WildlifeSpeciesId> {
        self.species
    }

    pub const fn herd(self) -> Option<Entity> {
        self.herd
    }

    pub const fn sex(self) -> Option<LivingSex> {
        self.sex
    }

    pub const fn maturity_stage(self) -> LivingMaturityStage {
        self.maturity_stage
    }

    pub const fn is_pregnant(self) -> bool {
        self.pregnant
    }

    pub const fn juvenile_movement_multiplier(self) -> Option<f32> {
        self.juvenile_movement_multiplier
    }

    pub const fn capabilities(self) -> FaunaAiCapabilities {
        self.capabilities
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaunaAiCapabilities {
    can_roam: bool,
    can_satisfy_basic_needs: bool,
    can_be_selected_for_mating: bool,
    movement_speed_multiplier: f32,
}

impl FaunaAiCapabilities {
    fn from_profile(
        life_state: LifeState,
        sex: Option<LivingSex>,
        maturity_stage: LivingMaturityStage,
        pregnant: bool,
        reproduction_profile: Option<world::WildlifeReproductionProfile>,
    ) -> Self {
        let alive = life_state == LifeState::Alive;
        let reproduction_enabled = reproduction_profile.is_some_and(|profile| profile.enabled());
        let movement_speed_multiplier = match maturity_stage {
            LivingMaturityStage::Juvenile => {
                reproduction_profile.map_or(1.0, |profile| profile.juvenile_movement_multiplier())
            }
            LivingMaturityStage::Adult => 1.0,
        };

        Self {
            can_roam: alive,
            can_satisfy_basic_needs: alive,
            can_be_selected_for_mating: alive
                && reproduction_enabled
                && maturity_stage == LivingMaturityStage::Adult
                && sex.is_some()
                && !pregnant,
            movement_speed_multiplier,
        }
    }

    pub const fn can_roam(self) -> bool {
        self.can_roam
    }

    pub const fn can_satisfy_basic_needs(self) -> bool {
        self.can_satisfy_basic_needs
    }

    pub const fn can_be_selected_for_mating(self) -> bool {
        self.can_be_selected_for_mating
    }

    pub const fn movement_speed_multiplier(self) -> f32 {
        self.movement_speed_multiplier
    }
}

#[derive(SystemParam)]
pub struct FaunaQueries<'w, 's> {
    pub wildlife_markers: Query<'w, 's, (), With<world::Wildlife>>,
    pub fauna_species: Query<'w, 's, &'static world::WildlifeSpeciesId>,
    pub fauna_herds: Query<'w, 's, &'static world::BelongsToHerd>,
    pub fauna_sexes: Query<'w, 's, &'static LivingSex>,
    pub fauna_maturity_stages: Query<'w, 's, &'static LivingMaturityStage>,
    pub fauna_pregnancies: Query<'w, 's, (), With<world::wildlife::FaunaPregnancy>>,
    pub life_states: Query<'w, 's, &'static LifeState>,
    pub fauna_habitats: Query<'w, 's, &'static world::FaunaHabitat>,
    pub fauna_roam_states: Query<'w, 's, &'static FaunaRoamState>,
    pub fauna_dangers: Query<'w, 's, &'static FaunaDangerMemory>,
    pub fauna_water_access: Query<'w, 's, &'static world::FaunaWaterAccess>,
    wildlife_registry: Res<'w, world::WildlifeSpeciesRegistry>,
}

impl<'w, 's> FaunaQueries<'w, 's> {
    pub fn fauna_habitat(&self, entity: Entity) -> Option<world::GridRect> {
        self.fauna_habitats
            .get(entity)
            .ok()
            .map(|habitat| habitat.0)
    }

    pub fn fauna_species(&self, entity: Entity) -> Option<world::WildlifeSpeciesId> {
        self.fauna_species.get(entity).ok().copied()
    }

    pub fn fauna_herd(&self, entity: Entity) -> Option<Entity> {
        self.fauna_herds
            .get(entity)
            .ok()
            .map(|belongs_to| belongs_to.herd())
    }

    pub fn fauna_sex(&self, entity: Entity) -> Option<LivingSex> {
        self.fauna_sexes.get(entity).ok().copied()
    }

    pub fn fauna_maturity_stage(&self, entity: Entity) -> Option<LivingMaturityStage> {
        self.fauna_maturity_stages.get(entity).ok().copied()
    }

    pub fn fauna_is_pregnant(&self, entity: Entity) -> bool {
        self.fauna_pregnancies.get(entity).is_ok()
    }

    pub fn fauna_profile(&self, entity: Entity) -> Option<FaunaAiProfile> {
        let life_state = self.life_states.get(entity).ok().copied()?;
        let species = self.fauna_species(entity);
        let reproduction_profile = species.and_then(|species| {
            self.wildlife_registry
                .try_definition(species)
                .and_then(|definition| definition.reproduction())
        });
        let maturity_stage = self
            .fauna_maturity_stage(entity)
            .unwrap_or(LivingMaturityStage::Adult);
        let sex = self.fauna_sex(entity);
        let pregnant = self.fauna_is_pregnant(entity);
        let juvenile_movement_multiplier = if maturity_stage == LivingMaturityStage::Juvenile {
            reproduction_profile.map(|profile| profile.juvenile_movement_multiplier())
        } else {
            None
        };
        let capabilities = FaunaAiCapabilities::from_profile(
            life_state,
            sex,
            maturity_stage,
            pregnant,
            reproduction_profile,
        );

        Some(FaunaAiProfile {
            species,
            herd: self.fauna_herd(entity),
            sex,
            maturity_stage,
            pregnant,
            juvenile_movement_multiplier,
            capabilities,
        })
    }

    pub fn fauna_capabilities(&self, entity: Entity) -> Option<FaunaAiCapabilities> {
        self.fauna_profile(entity).map(FaunaAiProfile::capabilities)
    }

    pub fn fauna_roam_state(&self, entity: Entity) -> Option<FaunaRoamState> {
        self.fauna_roam_states.get(entity).ok().copied()
    }

    pub fn fauna_danger(&self, entity: Entity) -> Option<FaunaDangerMemory> {
        self.fauna_dangers.get(entity).ok().copied()
    }

    pub fn fauna_water_access(&self, entity: Entity) -> Option<world::FaunaWaterAccess> {
        self.fauna_water_access.get(entity).ok().copied()
    }

    pub fn hunt_target_is_visible(&self, spatial: &SpatialQueries, target: Entity) -> bool {
        let Some(exploration) = spatial.exploration_read() else {
            return false;
        };
        spatial
            .living_agent_grid_cell(target)
            .is_some_and(|cell| exploration.dynamic_entity_is_visible(cell))
    }

    pub fn hunt_target_is_valid(&self, spatial: &SpatialQueries, target: Entity) -> bool {
        self.wildlife_markers.get(target).is_ok()
            && self.hunt_target_is_visible(spatial, target)
            && self
                .fauna_species
                .get(target)
                .ok()
                .copied()
                .is_some_and(|species| {
                    self.wildlife_registry
                        .is_huntable_at_stage(species, self.fauna_maturity_stage(target))
                })
            && self
                .life_states
                .get(target)
                .is_ok_and(|life_state| *life_state == LifeState::Alive)
            && spatial.entity_grid_rect(target).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunt_target_visibility_tracks_spatial_exploration_visibility() {
        let mut world = World::new();
        world.insert_resource(crate::gameplay::construction::test_construction_catalog());
        world.init_resource::<world::WildlifeSpeciesRegistry>();
        world.spawn((
            world::WorldMap,
            world::NavigationGrid::new(UVec2::new(6, 6), 1),
        ));
        let wildlife = world
            .spawn((
                world::Wildlife,
                LifeState::Alive,
                world::GridPosition::new(2, 2),
                PhysicalPosition(Vec2::new(2.5, 2.5)),
            ))
            .id();
        let mut exploration = world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(6, 6));
        world.insert_resource(exploration);
        let mut system_state = SystemState::<(SpatialQueries, FaunaQueries)>::new(&mut world);
        let (spatial, fauna) = system_state.get(&world);

        assert!(!fauna.hunt_target_is_visible(&spatial, wildlife));

        drop((spatial, fauna));
        world
            .resource_mut::<world::WorldExplorationState>()
            .reveal_radius(world::GridPosition::new(2, 2), 0);
        let (spatial, fauna) = system_state.get(&world);
        assert!(fauna.hunt_target_is_visible(&spatial, wildlife));
    }

    #[test]
    fn hunt_target_validity_requires_current_visibility_when_exploration_exists() {
        let mut world = World::new();
        world.insert_resource(crate::gameplay::construction::test_construction_catalog());
        world.init_resource::<world::WildlifeSpeciesRegistry>();
        world.spawn((
            world::WorldMap,
            world::NavigationGrid::new(UVec2::new(6, 6), 1),
        ));
        let wildlife = world
            .spawn((
                world::Wildlife,
                world::WildlifeSpeciesId::from_authored_key("deer"),
                LifeState::Alive,
                LivingMaturityStage::Adult,
                world::GridPosition::new(2, 2),
                PhysicalPosition(Vec2::new(2.5, 2.5)),
            ))
            .id();
        let mut exploration = world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(6, 6));
        world.insert_resource(exploration);
        let mut system_state = SystemState::<(SpatialQueries, FaunaQueries)>::new(&mut world);
        let (spatial, fauna) = system_state.get(&world);

        assert!(!fauna.hunt_target_is_valid(&spatial, wildlife));

        drop((spatial, fauna));
        world
            .resource_mut::<world::WorldExplorationState>()
            .rebuild_visible_from_cells([world::GridPosition::new(2, 2)]);
        let (spatial, fauna) = system_state.get(&world);

        assert!(fauna.hunt_target_is_valid(&spatial, wildlife));
    }
}
