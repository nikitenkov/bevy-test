use crate::gameplay::ai::{LifeState, LivingMaturityStage};
use crate::prelude::*;

use super::WildlifeSpeciesId;

const WOLF_SPECIES_ID: WildlifeSpeciesId = WildlifeSpeciesId::from_authored_key("wolf");

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JuvenilePredatorFollowTarget(Entity);

impl JuvenilePredatorFollowTarget {
    pub const fn new(adult: Entity) -> Self {
        Self(adult)
    }

    pub const fn adult(&self) -> Entity {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JuvenilePredatorFollowAdultCandidate {
    pub entity: Entity,
    pub herd: Entity,
    pub species: WildlifeSpeciesId,
    pub maturity_stage: LivingMaturityStage,
    pub active: bool,
}

pub const fn requires_juvenile_predator_follow_target(
    species: WildlifeSpeciesId,
    maturity_stage: LivingMaturityStage,
) -> bool {
    species.raw() == WOLF_SPECIES_ID.raw()
        && matches!(maturity_stage, LivingMaturityStage::Juvenile)
}

pub fn is_active_adult_fauna_member(
    has_wildlife: bool,
    has_carcass: bool,
    life_state: Option<&LifeState>,
    maturity_stage: Option<&LivingMaturityStage>,
) -> bool {
    super::is_active_herd_member(has_wildlife, has_carcass, life_state)
        && maturity_stage == Some(&LivingMaturityStage::Adult)
}

pub fn select_juvenile_predator_follow_adult<I>(
    candidates: I,
    herd: Entity,
    species: WildlifeSpeciesId,
    exclude: Option<Entity>,
) -> Option<Entity>
where
    I: IntoIterator<Item = JuvenilePredatorFollowAdultCandidate>,
{
    candidates
        .into_iter()
        .filter(|candidate| candidate.herd == herd)
        .filter(|candidate| candidate.species == species)
        .filter(|candidate| candidate.active)
        .filter(|candidate| candidate.maturity_stage == LivingMaturityStage::Adult)
        .filter(|candidate| Some(candidate.entity) != exclude)
        .map(|candidate| candidate.entity)
        .min_by_key(|entity| entity.index())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_target_lifecycle_is_limited_to_juvenile_wolves() {
        let wolf = WildlifeSpeciesId::from_authored_key("wolf");
        let deer = WildlifeSpeciesId::from_authored_key("deer");

        assert!(requires_juvenile_predator_follow_target(
            wolf,
            LivingMaturityStage::Juvenile
        ));
        assert!(!requires_juvenile_predator_follow_target(
            wolf,
            LivingMaturityStage::Adult
        ));
        assert!(!requires_juvenile_predator_follow_target(
            deer,
            LivingMaturityStage::Juvenile
        ));
    }

    #[test]
    fn deterministic_follow_adult_selection_uses_lowest_matching_entity() {
        let wolf = WildlifeSpeciesId::from_authored_key("wolf");
        let herd = Entity::from_raw_u32(1).expect("raw entity should build in tests");
        let earlier = Entity::from_raw_u32(3).expect("raw entity should build in tests");
        let later = Entity::from_raw_u32(7).expect("raw entity should build in tests");

        let selected = select_juvenile_predator_follow_adult(
            [
                JuvenilePredatorFollowAdultCandidate {
                    entity: later,
                    herd,
                    species: wolf,
                    maturity_stage: LivingMaturityStage::Adult,
                    active: true,
                },
                JuvenilePredatorFollowAdultCandidate {
                    entity: earlier,
                    herd,
                    species: wolf,
                    maturity_stage: LivingMaturityStage::Adult,
                    active: true,
                },
            ],
            herd,
            wolf,
            None,
        );

        assert_eq!(selected, Some(earlier));
    }
}
