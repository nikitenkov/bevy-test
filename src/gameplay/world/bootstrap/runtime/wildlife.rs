use bevy::ecs::relationship::RelatedSpawnerCommands;

use super::super::loaded::{LoadedScenarioManifest, LoadedWildlifeSpawn};
use crate::gameplay::ai;
use crate::gameplay::world::{
    BelongsToHerd, CarcassDrop, FaunaHabitat, FaunaHerd, FaunaHerdCapacity, FaunaWaterAccess,
    GridRect, JuvenilePredatorFollowAdultCandidate, JuvenilePredatorFollowTarget, Wildlife,
    WildlifeSexRatio, WildlifeSpeciesId, WildlifeSpeciesRegistry,
    requires_juvenile_predator_follow_target, select_juvenile_predator_follow_adult,
};
use crate::prelude::*;

const DEMOGRAPHIC_HASH_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const DEMOGRAPHIC_HASH_PRIME: u64 = 0x100000001b3;

pub(super) struct WorldBootstrapWildlifePlugin;

impl Plugin for WorldBootstrapWildlifePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            build_bootstrap_wildlife.in_set(super::WorldBootstrapStartupSet::Wildlife),
        );
    }
}

fn build_bootstrap_wildlife(
    mut commands: Commands,
    bootstrap_state: Option<Res<super::WorldBootstrapRuntimeResource>>,
    wildlife_registry: Res<WildlifeSpeciesRegistry>,
) {
    let Some(bootstrap_state) =
        super::world_bootstrap_state(bootstrap_state.as_deref(), "build bootstrap wildlife")
    else {
        return;
    };
    let Some(map_entity) =
        super::world_bootstrap_map_entity(bootstrap_state, "build bootstrap wildlife")
    else {
        return;
    };
    let loaded_manifest = bootstrap_state.loaded_manifest();
    commands
        .entity(map_entity)
        .with_related_entities::<ChildOf>(|map_children| {
            spawn_wildlife(map_children, loaded_manifest, &wildlife_registry);
        });
}

pub(super) fn spawn_wildlife(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    definition: &LoadedScenarioManifest,
    wildlife_registry: &WildlifeSpeciesRegistry,
) {
    spawn_wildlife_spawns(
        map_children,
        definition.wildlife_spawns.as_ref(),
        wildlife_registry,
    );
}

fn spawn_wildlife_spawns(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    wildlife_spawns: &[LoadedWildlifeSpawn],
    wildlife_registry: &WildlifeSpeciesRegistry,
) {
    let herd_member_counts = herd_member_counts(wildlife_spawns);
    let mut herd_entities = BTreeMap::new();
    let mut herd_member_indices = BTreeMap::new();
    let mut spawned_members_by_herd =
        BTreeMap::<BootstrapHerdIdentity, Vec<SpawnedWildlifeMember>>::new();

    for wildlife in wildlife_spawns {
        let herd_identity = BootstrapHerdIdentity::from_spawn(wildlife);
        let herd_entity = if let Some(herd_entity) = herd_entities.get(&herd_identity).copied() {
            herd_entity
        } else {
            let member_count = herd_member_counts.get(&herd_identity).copied().unwrap_or(1);
            let herd_entity = spawn_herd(map_children, wildlife_registry, wildlife, member_count);
            herd_entities.insert(herd_identity.clone(), herd_entity);
            herd_entity
        };
        let herd_member_index = next_herd_member_index(&mut herd_member_indices, &herd_identity);
        let (sex, maturity_stage) =
            wildlife_demographics(wildlife_registry, wildlife, herd_member_index);

        let mut entity = map_children.spawn((
            Wildlife,
            wildlife.species,
            ai::AiProfileIdentity::from_wildlife_species(wildlife.species),
            BelongsToHerd::new(herd_entity),
            sex,
            maturity_stage,
            FaunaHabitat(wildlife.habitat),
            FaunaWaterAccess(wildlife.water_access),
            ai::FaunaRoamState::with_start_index(
                wildlife.roam_start_index,
                ai::AiMovementConfig::default().fauna_roam_anchor_count,
            ),
            wildlife.position,
            ai::NavigationLocomotion {
                speed: wildlife.speed,
            },
        ));
        if let Some(carcass_drop) = CarcassDrop::for_species_in(wildlife_registry, wildlife.species)
        {
            entity.insert(carcass_drop);
        }
        spawned_members_by_herd
            .entry(herd_identity)
            .or_default()
            .push(SpawnedWildlifeMember {
                entity: entity.id(),
                herd: herd_entity,
                species: wildlife.species,
                maturity_stage,
            });
    }

    assign_bootstrap_juvenile_predator_followers(map_children, &spawned_members_by_herd);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SpawnedWildlifeMember {
    entity: Entity,
    herd: Entity,
    species: WildlifeSpeciesId,
    maturity_stage: ai::LivingMaturityStage,
}

fn assign_bootstrap_juvenile_predator_followers(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    spawned_members_by_herd: &BTreeMap<BootstrapHerdIdentity, Vec<SpawnedWildlifeMember>>,
) {
    for (juvenile, adult) in
        bootstrap_juvenile_predator_follower_assignments(spawned_members_by_herd)
    {
        map_children
            .commands()
            .entity(juvenile)
            .insert(JuvenilePredatorFollowTarget::new(adult));
    }
}

fn bootstrap_juvenile_predator_follower_assignments(
    spawned_members_by_herd: &BTreeMap<BootstrapHerdIdentity, Vec<SpawnedWildlifeMember>>,
) -> Vec<(Entity, Entity)> {
    let mut assignments = Vec::new();

    for members in spawned_members_by_herd.values() {
        let adult = select_juvenile_predator_follow_adult(
            members
                .iter()
                .map(|member| JuvenilePredatorFollowAdultCandidate {
                    entity: member.entity,
                    herd: member.herd,
                    species: member.species,
                    maturity_stage: member.maturity_stage,
                    active: true,
                }),
            members[0].herd,
            members[0].species,
            None,
        );

        let Some(adult) = adult else {
            continue;
        };

        assignments.extend(
            members
                .iter()
                .filter(|member| {
                    requires_juvenile_predator_follow_target(member.species, member.maturity_stage)
                })
                .map(|juvenile| (juvenile.entity, adult)),
        );
    }

    assignments
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BootstrapHerdIdentity {
    key: Box<str>,
    species: WildlifeSpeciesId,
    habitat_min_x: i32,
    habitat_min_y: i32,
    habitat_width: u32,
    habitat_height: u32,
}

impl BootstrapHerdIdentity {
    fn from_spawn(wildlife: &LoadedWildlifeSpawn) -> Self {
        Self::new(
            wildlife.herd_key_or_default(),
            wildlife.species,
            wildlife.habitat,
        )
    }

    fn new(key: Box<str>, species: WildlifeSpeciesId, habitat: GridRect) -> Self {
        Self {
            key,
            species,
            habitat_min_x: habitat.min.x,
            habitat_min_y: habitat.min.y,
            habitat_width: habitat.size.x,
            habitat_height: habitat.size.y,
        }
    }
}

fn herd_member_counts(
    wildlife_spawns: &[LoadedWildlifeSpawn],
) -> BTreeMap<BootstrapHerdIdentity, usize> {
    let mut counts = BTreeMap::new();
    for wildlife in wildlife_spawns {
        *counts
            .entry(BootstrapHerdIdentity::from_spawn(wildlife))
            .or_insert(0) += 1;
    }
    counts
}

fn next_herd_member_index(
    herd_member_indices: &mut BTreeMap<BootstrapHerdIdentity, usize>,
    herd_identity: &BootstrapHerdIdentity,
) -> usize {
    let member_index = herd_member_indices
        .entry(herd_identity.clone())
        .or_insert(0);
    let current_index = *member_index;
    *member_index += 1;
    current_index
}

fn wildlife_demographics(
    wildlife_registry: &WildlifeSpeciesRegistry,
    wildlife: &LoadedWildlifeSpawn,
    herd_member_index: usize,
) -> (ai::LivingSex, ai::LivingMaturityStage) {
    let sex = wildlife.sex.unwrap_or_else(|| {
        deterministic_wildlife_sex(wildlife_registry, wildlife, herd_member_index)
    });
    let maturity_stage = wildlife
        .maturity_stage
        .unwrap_or(ai::LivingMaturityStage::Adult);
    (sex, maturity_stage)
}

fn deterministic_wildlife_sex(
    wildlife_registry: &WildlifeSpeciesRegistry,
    wildlife: &LoadedWildlifeSpawn,
    herd_member_index: usize,
) -> ai::LivingSex {
    let seed = wildlife_demographic_seed(wildlife);
    wildlife_registry
        .reproduction_profile(wildlife.species)
        .map(|profile| weighted_cycle_sex(profile.sex_ratio(), seed, herd_member_index))
        .unwrap_or_else(|| seeded_parity_sex(seed))
}

fn weighted_cycle_sex(
    sex_ratio: WildlifeSexRatio,
    seed: u64,
    herd_member_index: usize,
) -> ai::LivingSex {
    let male_weight = usize::from(sex_ratio.male_weight());
    let total_weight = male_weight + usize::from(sex_ratio.female_weight());
    let cycle_slot = (seed as usize + herd_member_index) % total_weight;
    if cycle_slot < male_weight {
        ai::LivingSex::Male
    } else {
        ai::LivingSex::Female
    }
}

fn seeded_parity_sex(seed: u64) -> ai::LivingSex {
    if seed.is_multiple_of(2) {
        ai::LivingSex::Male
    } else {
        ai::LivingSex::Female
    }
}

fn wildlife_demographic_seed(wildlife: &LoadedWildlifeSpawn) -> u64 {
    let mut hash = DEMOGRAPHIC_HASH_OFFSET_BASIS;
    hash = hash_u64(hash, wildlife.species.raw());
    hash = hash_bytes(hash, wildlife.herd_key_or_default().as_bytes());
    hash = hash_i32(hash, wildlife.position.0.x);
    hash = hash_i32(hash, wildlife.position.0.y);
    hash = hash_i32(hash, wildlife.habitat.min.x);
    hash = hash_i32(hash, wildlife.habitat.min.y);
    hash = hash_u32(hash, wildlife.habitat.size.x);
    hash_u32(hash, wildlife.habitat.size.y)
}

fn hash_i32(hash: u64, value: i32) -> u64 {
    hash_bytes(hash, &value.to_le_bytes())
}

fn hash_u32(hash: u64, value: u32) -> u64 {
    hash_bytes(hash, &value.to_le_bytes())
}

fn hash_u64(hash: u64, value: u64) -> u64 {
    hash_bytes(hash, &value.to_le_bytes())
}

fn hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(DEMOGRAPHIC_HASH_PRIME);
    }
    hash
}

fn spawn_herd(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    wildlife_registry: &WildlifeSpeciesRegistry,
    wildlife: &LoadedWildlifeSpawn,
    member_count: usize,
) -> Entity {
    let herd_key = wildlife.herd_key_or_default();
    let capacity = herd_capacity(wildlife_registry, wildlife.species, member_count);
    map_children
        .spawn((
            Name::new(format!(
                "{} herd {}",
                wildlife_registry.label(wildlife.species),
                herd_key
            )),
            FaunaHerd::new(
                herd_key,
                wildlife.species,
                wildlife.habitat,
                wildlife.water_access,
                capacity,
            ),
        ))
        .id()
}

fn herd_capacity(
    wildlife_registry: &WildlifeSpeciesRegistry,
    species: WildlifeSpeciesId,
    member_count: usize,
) -> FaunaHerdCapacity {
    wildlife_registry
        .reproduction_profile(species)
        .map(|profile| FaunaHerdCapacity::from_hints(profile.capacity_hints()))
        .unwrap_or_else(|| {
            let count = u16::try_from(member_count).unwrap_or(u16::MAX).max(1);
            FaunaHerdCapacity::new(count, count)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::GridPosition;

    fn test_spawn(
        species: WildlifeSpeciesId,
        herd_key: &'static str,
        sex: Option<ai::LivingSex>,
        maturity_stage: Option<ai::LivingMaturityStage>,
    ) -> LoadedWildlifeSpawn {
        LoadedWildlifeSpawn {
            species,
            herd_key: Some(herd_key.into()),
            sex,
            maturity_stage,
            position: GridPosition::new(12, 18),
            habitat: GridRect::new(10, 16, 5, 4),
            water_access: GridRect::new(13, 17, 1, 1),
            speed: 1.0,
            roam_start_index: 0,
        }
    }

    #[test]
    fn wildlife_demographics_respect_explicit_authored_metadata() {
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let wildlife = test_spawn(
            deer,
            "north_deer",
            Some(ai::LivingSex::Female),
            Some(ai::LivingMaturityStage::Juvenile),
        );

        assert_eq!(
            wildlife_demographics(wildlife_registry, &wildlife, 0),
            (ai::LivingSex::Female, ai::LivingMaturityStage::Juvenile)
        );
    }

    #[test]
    fn default_wildlife_demographics_are_deterministic_adults_with_mixed_balanced_groups() {
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let wildlife = test_spawn(deer, "balanced_deer", None, None);

        let sexes = (0..4)
            .map(|herd_member_index| {
                wildlife_demographics(wildlife_registry, &wildlife, herd_member_index)
            })
            .collect::<Vec<_>>();
        let repeated_sexes = (0..4)
            .map(|herd_member_index| {
                wildlife_demographics(wildlife_registry, &wildlife, herd_member_index)
            })
            .collect::<Vec<_>>();

        assert_eq!(sexes, repeated_sexes);
        assert!(sexes.iter().any(|(sex, _)| *sex == ai::LivingSex::Male));
        assert!(sexes.iter().any(|(sex, _)| *sex == ai::LivingSex::Female));
        assert!(
            sexes
                .iter()
                .all(|(_, maturity_stage)| *maturity_stage == ai::LivingMaturityStage::Adult)
        );
    }

    #[test]
    fn authored_juvenile_wolves_follow_a_deterministic_same_herd_adult() {
        let wolf = WildlifeSpeciesId::from_authored_key("wolf");
        let herd = Entity::from_raw_u32(42).expect("raw entity should build in tests");
        let adult = Entity::from_raw_u32(3).expect("raw entity should build in tests");
        let later_adult = Entity::from_raw_u32(9).expect("raw entity should build in tests");
        let cub = Entity::from_raw_u32(12).expect("raw entity should build in tests");
        let habitat = test_spawn(
            wolf,
            "authored_wolf_pack",
            Some(ai::LivingSex::Female),
            Some(ai::LivingMaturityStage::Adult),
        )
        .habitat;
        let spawned_members_by_herd = BTreeMap::from([(
            BootstrapHerdIdentity::new("authored_wolf_pack".into(), wolf, habitat),
            vec![
                SpawnedWildlifeMember {
                    entity: later_adult,
                    herd,
                    species: wolf,
                    maturity_stage: ai::LivingMaturityStage::Adult,
                },
                SpawnedWildlifeMember {
                    entity: adult,
                    herd,
                    species: wolf,
                    maturity_stage: ai::LivingMaturityStage::Adult,
                },
                SpawnedWildlifeMember {
                    entity: cub,
                    herd,
                    species: wolf,
                    maturity_stage: ai::LivingMaturityStage::Juvenile,
                },
            ],
        )]);

        assert_eq!(
            bootstrap_juvenile_predator_follower_assignments(&spawned_members_by_herd),
            vec![(cub, adult)]
        );
    }
}
