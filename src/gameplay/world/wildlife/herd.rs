use crate::gameplay::ai::{LifeState, LivingMaturityStage, LivingSex};
use crate::gameplay::world::GridRect;
use crate::gameplay::world::runtime::{Carcass, Wildlife};
use crate::prelude::*;

use super::{WildlifeCarryingCapacityHints, WildlifeSpeciesId, stable_wildlife_key_hash};

const FNV_PRIME: u64 = 0x100000001b3;

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
#[repr(transparent)]
pub struct FaunaHerdId(u64);

impl FaunaHerdId {
    pub const fn from_species_key(species: WildlifeSpeciesId, key: &str) -> Self {
        let mut hash = stable_wildlife_key_hash(key);
        hash ^= species.raw();
        hash = hash.wrapping_mul(FNV_PRIME);
        Self(hash)
    }

    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl fmt::Debug for FaunaHerdId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("FaunaHerdId({})", self.raw()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FaunaHerdKey(Box<str>);

impl FaunaHerdKey {
    pub fn new(key: impl Into<Box<str>>) -> Self {
        let key = key.into();
        assert!(!key.trim().is_empty(), "fauna herd key must not be empty");
        Self(key)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for FaunaHerdKey {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaunaHerdCapacity {
    target_population: u16,
    max_population: u16,
}

impl FaunaHerdCapacity {
    pub const fn new(target_population: u16, max_population: u16) -> Self {
        assert!(target_population > 0, "fauna herd target must be positive");
        assert!(
            max_population >= target_population,
            "fauna herd max must be at least the target"
        );
        Self {
            target_population,
            max_population,
        }
    }

    pub const fn from_hints(hints: WildlifeCarryingCapacityHints) -> Self {
        Self::new(hints.target_population(), hints.max_population())
    }

    pub const fn target_population(self) -> u16 {
        self.target_population
    }

    pub const fn max_population(self) -> u16 {
        self.max_population
    }
}

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct FaunaHerd {
    id: FaunaHerdId,
    key: FaunaHerdKey,
    species: WildlifeSpeciesId,
    habitat: GridRect,
    water_access: GridRect,
    capacity: FaunaHerdCapacity,
}

impl FaunaHerd {
    pub fn new(
        key: impl Into<Box<str>>,
        species: WildlifeSpeciesId,
        habitat: GridRect,
        water_access: GridRect,
        capacity: FaunaHerdCapacity,
    ) -> Self {
        let key = FaunaHerdKey::new(key);
        let id = FaunaHerdId::from_species_key(species, key.as_str());
        Self {
            id,
            key,
            species,
            habitat,
            water_access,
            capacity,
        }
    }

    pub const fn id(&self) -> FaunaHerdId {
        self.id
    }

    pub fn key(&self) -> &str {
        self.key.as_str()
    }

    pub const fn species(&self) -> WildlifeSpeciesId {
        self.species
    }

    pub const fn habitat(&self) -> GridRect {
        self.habitat
    }

    pub const fn water_access(&self) -> GridRect {
        self.water_access
    }

    pub const fn capacity(&self) -> FaunaHerdCapacity {
        self.capacity
    }

    pub const fn target_population(&self) -> u16 {
        self.capacity.target_population()
    }

    pub const fn max_population(&self) -> u16 {
        self.capacity.max_population()
    }

    pub const fn accepts_species(&self, species: WildlifeSpeciesId) -> bool {
        self.species.raw() == species.raw()
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = FaunaHerdMembers)]
pub struct BelongsToHerd(pub Entity);

impl BelongsToHerd {
    pub const fn new(herd: Entity) -> Self {
        Self(herd)
    }

    pub const fn herd(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = BelongsToHerd)]
pub struct FaunaHerdMembers(Vec<Entity>);

impl FaunaHerdMembers {
    pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.0.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FaunaHerdActiveCounts {
    total_active_members: usize,
    adult_males: usize,
    adult_females: usize,
    juveniles: usize,
    pregnant_females: usize,
}

impl FaunaHerdActiveCounts {
    pub const fn new(
        total_active_members: usize,
        adult_males: usize,
        adult_females: usize,
        juveniles: usize,
        pregnant_females: usize,
    ) -> Self {
        Self {
            total_active_members,
            adult_males,
            adult_females,
            juveniles,
            pregnant_females,
        }
    }

    pub const fn total_active_members(self) -> usize {
        self.total_active_members
    }

    pub const fn adult_males(self) -> usize {
        self.adult_males
    }

    pub const fn adult_females(self) -> usize {
        self.adult_females
    }

    pub const fn juveniles(self) -> usize {
        self.juveniles
    }

    pub const fn pregnant_females(self) -> usize {
        self.pregnant_females
    }
}

#[derive(Component)]
struct NoFaunaPregnancyMarker;

pub fn active_herd_counts(world: &mut World, herd: Entity) -> FaunaHerdActiveCounts {
    active_herd_counts_with_pregnancy::<NoFaunaPregnancyMarker>(world, herd)
}

pub fn active_herd_counts_with_pregnancy<P: Component>(
    world: &mut World,
    herd: Entity,
) -> FaunaHerdActiveCounts {
    let mut counts = FaunaHerdActiveCounts::default();
    let mut query = world.query::<(
        &BelongsToHerd,
        Has<Wildlife>,
        Has<Carcass>,
        Option<&LifeState>,
        Option<&LivingSex>,
        Option<&LivingMaturityStage>,
        Has<P>,
    )>();

    for (belongs_to, wildlife, carcass, life_state, sex, maturity, pregnant) in query.iter(world) {
        if belongs_to.herd() != herd || !is_active_herd_member(wildlife, carcass, life_state) {
            continue;
        }

        counts.total_active_members += 1;
        match maturity.copied() {
            Some(LivingMaturityStage::Juvenile) => counts.juveniles += 1,
            Some(LivingMaturityStage::Adult) => match sex.copied() {
                Some(LivingSex::Male) => counts.adult_males += 1,
                Some(LivingSex::Female) => {
                    counts.adult_females += 1;
                    if pregnant {
                        counts.pregnant_females += 1;
                    }
                }
                None => {}
            },
            None => {}
        }
    }

    counts
}

pub fn cleanup_inactive_herd_memberships(world: &mut World) -> usize {
    let inactive_members = {
        let mut query = world.query::<(
            Entity,
            &BelongsToHerd,
            Has<Wildlife>,
            Has<Carcass>,
            Option<&LifeState>,
        )>();
        query
            .iter(world)
            .filter_map(|(entity, _, wildlife, carcass, life_state)| {
                (!is_active_herd_member(wildlife, carcass, life_state)).then_some(entity)
            })
            .collect::<Vec<_>>()
    };

    let removed = inactive_members.len();
    for entity in inactive_members {
        if let Ok(mut entity_mut) = world.get_entity_mut(entity) {
            entity_mut.remove::<BelongsToHerd>();
        }
    }
    removed
}

pub fn is_active_herd_member(
    has_wildlife: bool,
    has_carcass: bool,
    life_state: Option<&LifeState>,
) -> bool {
    has_wildlife && !has_carcass && life_state == Some(&LifeState::Alive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::wildlife::wildlife_visual_families;

    #[derive(Component)]
    struct TestPregnancy;

    #[test]
    fn herd_id_is_species_scoped_and_stable_for_authored_key() {
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let wild_pig = WildlifeSpeciesId::from_authored_key("wild_pig");

        let first = FaunaHerdId::from_species_key(deer, "north_woods");
        let second = FaunaHerdId::from_species_key(deer, "north_woods");
        let other_species = FaunaHerdId::from_species_key(wild_pig, "north_woods");

        assert_eq!(first, second);
        assert_ne!(first, other_species);
    }

    #[test]
    fn fauna_herd_records_species_habitat_water_and_capacity() {
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let habitat = GridRect::new(2, 3, 6, 7);
        let water_access = GridRect::new(1, 8, 3, 2);
        let herd = FaunaHerd::new(
            format!("{}:north_woods", wildlife_visual_families::DEER),
            species,
            habitat,
            water_access,
            FaunaHerdCapacity::new(12, 18),
        );

        assert_eq!(herd.key(), "wildlife:deer:north_woods");
        assert_eq!(
            herd.id(),
            FaunaHerdId::from_species_key(species, "wildlife:deer:north_woods")
        );
        assert_eq!(herd.species(), species);
        assert_eq!(herd.habitat(), habitat);
        assert_eq!(herd.water_access(), water_access);
        assert_eq!(herd.target_population(), 12);
        assert_eq!(herd.max_population(), 18);
        assert!(herd.accepts_species(species));
        assert!(!herd.accepts_species(WildlifeSpeciesId::from_authored_key("wild_pig")));
    }

    #[test]
    fn fauna_herd_membership_links_members_to_herd_entity() {
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let habitat = GridRect::new(0, 0, 4, 4);
        let water_access = GridRect::new(0, 3, 4, 1);
        let mut world = World::new();
        let herd = world
            .spawn(FaunaHerd::new(
                "deer:north_woods",
                species,
                habitat,
                water_access,
                FaunaHerdCapacity::new(4, 8),
            ))
            .id();

        let first_member = world.spawn((species, BelongsToHerd::new(herd))).id();
        let second_member = world.spawn((species, BelongsToHerd::new(herd))).id();

        assert_eq!(
            world.get::<BelongsToHerd>(first_member).unwrap().herd(),
            herd
        );
        let members = world.get::<FaunaHerdMembers>(herd).unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(
            members.iter().collect::<Vec<_>>(),
            vec![first_member, second_member]
        );
    }

    #[test]
    fn active_herd_counts_only_living_wildlife_members() {
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let other_species = WildlifeSpeciesId::from_authored_key("wild_pig");
        let mut world = World::new();
        let herd = world
            .spawn(FaunaHerd::new(
                "deer:north_woods",
                species,
                GridRect::new(0, 0, 4, 4),
                GridRect::new(0, 3, 4, 1),
                FaunaHerdCapacity::new(4, 8),
            ))
            .id();
        let other_herd = world
            .spawn(FaunaHerd::new(
                "wild_pig:north_woods",
                other_species,
                GridRect::new(0, 0, 4, 4),
                GridRect::new(0, 3, 4, 1),
                FaunaHerdCapacity::new(4, 8),
            ))
            .id();

        world.spawn((
            Wildlife,
            LifeState::Alive,
            species,
            LivingSex::Male,
            LivingMaturityStage::Adult,
            BelongsToHerd::new(herd),
        ));
        world.spawn((
            Wildlife,
            LifeState::Alive,
            species,
            LivingSex::Female,
            LivingMaturityStage::Adult,
            TestPregnancy,
            BelongsToHerd::new(herd),
        ));
        world.spawn((
            Wildlife,
            LifeState::Alive,
            species,
            LivingSex::Female,
            LivingMaturityStage::Juvenile,
            BelongsToHerd::new(herd),
        ));
        world.spawn((
            Wildlife,
            LifeState::Dead,
            species,
            LivingSex::Female,
            LivingMaturityStage::Adult,
            TestPregnancy,
            BelongsToHerd::new(herd),
        ));
        world.spawn((
            Carcass,
            Wildlife,
            LifeState::Alive,
            species,
            LivingSex::Male,
            LivingMaturityStage::Adult,
            BelongsToHerd::new(herd),
        ));
        world.spawn((
            Wildlife,
            LifeState::Alive,
            other_species,
            LivingSex::Male,
            LivingMaturityStage::Adult,
            BelongsToHerd::new(other_herd),
        ));

        let counts = active_herd_counts_with_pregnancy::<TestPregnancy>(&mut world, herd);

        assert_eq!(counts.total_active_members(), 3);
        assert_eq!(counts.adult_males(), 1);
        assert_eq!(counts.adult_females(), 1);
        assert_eq!(counts.juveniles(), 1);
        assert_eq!(counts.pregnant_females(), 1);
    }

    #[test]
    fn cleanup_inactive_herd_memberships_removes_dead_and_carcass_members() {
        let species = WildlifeSpeciesId::from_authored_key("deer");
        let mut world = World::new();
        let herd = world
            .spawn(FaunaHerd::new(
                "deer:north_woods",
                species,
                GridRect::new(0, 0, 4, 4),
                GridRect::new(0, 3, 4, 1),
                FaunaHerdCapacity::new(4, 8),
            ))
            .id();
        let alive = world
            .spawn((
                Wildlife,
                LifeState::Alive,
                species,
                LivingMaturityStage::Adult,
                BelongsToHerd::new(herd),
            ))
            .id();
        let dead = world
            .spawn((
                Wildlife,
                LifeState::Dead,
                species,
                LivingMaturityStage::Adult,
                BelongsToHerd::new(herd),
            ))
            .id();
        let carcass = world
            .spawn((Carcass, species, BelongsToHerd::new(herd)))
            .id();

        assert_eq!(cleanup_inactive_herd_memberships(&mut world), 2);

        assert!(world.get::<BelongsToHerd>(alive).is_some());
        assert!(world.get::<BelongsToHerd>(dead).is_none());
        assert!(world.get::<BelongsToHerd>(carcass).is_none());
        assert_eq!(world.get::<FaunaHerdMembers>(herd).unwrap().len(), 1);
    }
}
