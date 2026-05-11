use crate::gameplay::world::wildlife::collect_fauna_reproduction_statuses;
use crate::gameplay::world::{FaunaHerdCapacity, WildlifeSpeciesRegistry};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeciesReproductionReadiness {
    pub adult_males: usize,
    pub adult_females: usize,
    pub juveniles: usize,
    pub pregnancies: usize,
    pub capacity: FaunaHerdCapacity,
}

impl SpeciesReproductionReadiness {
    const fn new(capacity: FaunaHerdCapacity) -> Self {
        Self {
            adult_males: 0,
            adult_females: 0,
            juveniles: 0,
            pregnancies: 0,
            capacity,
        }
    }

    pub const fn active_adults(self) -> usize {
        self.adult_males + self.adult_females
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WildlifeReproductionReadinessSummary {
    pub herd_keys: Vec<String>,
    pub species: BTreeMap<String, SpeciesReproductionReadiness>,
    pub reproduction_capable_herds: usize,
}

impl WildlifeReproductionReadinessSummary {
    pub fn herd_count(&self) -> usize {
        self.herd_keys.len()
    }

    pub fn active_adults(&self) -> usize {
        self.species
            .values()
            .map(|species| species.active_adults())
            .sum()
    }

    pub fn adult_males(&self) -> usize {
        self.species
            .values()
            .map(|species| species.adult_males)
            .sum()
    }

    pub fn adult_females(&self) -> usize {
        self.species
            .values()
            .map(|species| species.adult_females)
            .sum()
    }
}

pub fn assert_wildlife_reproduction_readiness(
    world: &mut World,
    context: &str,
) -> WildlifeReproductionReadinessSummary {
    let registry = world
        .get_resource::<WildlifeSpeciesRegistry>()
        .cloned()
        .unwrap_or_else(|| WildlifeSpeciesRegistry::shared().clone());
    let mut statuses = collect_fauna_reproduction_statuses(world);
    statuses.sort_by(|left, right| left.herd_key.cmp(&right.herd_key));

    assert!(!statuses.is_empty(), "{context} should seed fauna herds");

    let mut summary = WildlifeReproductionReadinessSummary {
        herd_keys: Vec::with_capacity(statuses.len()),
        species: BTreeMap::new(),
        reproduction_capable_herds: 0,
    };

    for status in statuses {
        let species_key = registry.key(status.species).to_string();
        let reproduction_profile = registry
            .reproduction_profile(status.species)
            .unwrap_or_else(|| panic!("{context} species `{species_key}` should reproduce"));
        assert!(
            reproduction_profile.enabled(),
            "{context} species `{species_key}` should have enabled reproduction"
        );

        let expected_capacity =
            FaunaHerdCapacity::from_hints(reproduction_profile.capacity_hints());
        assert_eq!(
            status.capacity, expected_capacity,
            "{context} herd `{}` should use species capacity hints",
            status.herd_key
        );
        assert!(
            status.active_counts.total_active_members()
                <= usize::from(status.capacity.target_population()),
            "{context} herd `{}` should start at or below target capacity: {:?}",
            status.herd_key,
            status.active_counts
        );
        assert_eq!(
            status.juvenile_count, 0,
            "{context} herd `{}` should start with adult wildlife",
            status.herd_key
        );
        assert_eq!(
            status.pregnancy_count, 0,
            "{context} herd `{}` should not start pregnant",
            status.herd_key
        );

        if status.active_counts.adult_males() > 0
            && status.active_counts.adult_females() > 0
            && status.active_counts.total_active_members()
                < usize::from(status.capacity.target_population())
        {
            summary.reproduction_capable_herds += 1;
        }

        let species = summary
            .species
            .entry(species_key)
            .or_insert_with(|| SpeciesReproductionReadiness::new(expected_capacity));
        assert_eq!(
            species.capacity, expected_capacity,
            "{context} should use one reproduction capacity per species"
        );
        species.adult_males += status.active_counts.adult_males();
        species.adult_females += status.active_counts.adult_females();
        species.juveniles += status.active_counts.juveniles();
        species.pregnancies += status.pregnancy_count;
        summary.herd_keys.push(status.herd_key);
    }

    assert!(
        summary.adult_males() > 0,
        "{context} should seed adult male wildlife"
    );
    assert!(
        summary.adult_females() > 0,
        "{context} should seed adult female wildlife"
    );

    summary
}
