use super::*;
use crate::gameplay::world::wildlife::{
    FaunaBirthCooldownTimer, FaunaGestationTimer, FaunaPregnancy,
};

pub fn cleanup_dead_wildlife(world: &mut World) {
    let dead_wildlife = {
        let mut query = world.query_filtered::<(
            Entity,
            &LifeState,
            Option<&crate::gameplay::ai::DeathRecord>,
        ), With<Wildlife>>();
        query
            .iter(world)
            .filter_map(|(entity, life_state, death_record)| {
                (*life_state != LifeState::Alive)
                    .then_some((entity, death_record.map(|death_record| death_record.reason)))
            })
            .collect::<Vec<_>>()
    };

    for (entity, death_reason) in dead_wildlife {
        match death_reason {
            Some(death_reason_ids::DAMAGE) => {
                let _ = crate::gameplay::world::wildlife::convert_wildlife_entity_to_carcass(
                    world, entity,
                );
            }
            Some(_) => {
                let _ = world.despawn(entity);
            }
            None => {}
        }
    }
}

pub fn collect_dead_wildlife_cleanup_violations(world: &mut World, violations: &mut Vec<String>) {
    let wildlife = {
        let mut query = world.query_filtered::<(Entity, Option<&LifeState>), With<Wildlife>>();
        query
            .iter(world)
            .map(|(entity, life_state)| (entity, life_state.copied()))
            .collect::<Vec<_>>()
    };

    for (entity, life_state) in wildlife {
        if life_state != Some(LifeState::Alive) {
            let death_reason = world
                .get::<crate::gameplay::ai::DeathRecord>(entity)
                .map(|record| format!(", reason: {:?}", record.reason))
                .unwrap_or_default();
            violations.push(format!(
                "wildlife {} is not alive after post-probe cleanup ({life_state:?}{death_reason})",
                describe_entity(world, entity),
            ));
        }
    }
}

pub fn collect_carcass_transition_invariant_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let carcasses = {
        let mut query = world.query_filtered::<Entity, With<Carcass>>();
        query.iter(world).collect::<Vec<_>>()
    };

    for entity in carcasses {
        let carcass = world.entity(entity);
        let leaked_components: Vec<&str> = [
            (carcass.contains::<Wildlife>(), "Wildlife"),
            (carcass.contains::<CurrentIntention>(), "CurrentIntention"),
            (carcass.contains::<Needs>(), "Needs"),
            (carcass.contains::<MoveToTarget>(), "MoveToTarget"),
            (
                carcass.contains::<NavigationLocomotion>(),
                "NavigationLocomotion",
            ),
            (carcass.contains::<LifeState>(), "LifeState"),
            (carcass.contains::<LivingAgent>(), "LivingAgent"),
            (
                carcass.contains::<LivingMaturityStage>(),
                "LivingMaturityStage",
            ),
            (
                carcass.contains::<LivingMaturationTimer>(),
                "LivingMaturationTimer",
            ),
            (carcass.contains::<FaunaAgent>(), "FaunaAgent"),
            (carcass.contains::<FaunaHabitat>(), "FaunaHabitat"),
            (carcass.contains::<FaunaWaterAccess>(), "FaunaWaterAccess"),
            (carcass.contains::<FaunaRoamState>(), "FaunaRoamState"),
            (carcass.contains::<BelongsToHerd>(), "BelongsToHerd"),
            (carcass.contains::<FaunaPregnancy>(), "FaunaPregnancy"),
            (
                carcass.contains::<FaunaGestationTimer>(),
                "FaunaGestationTimer",
            ),
            (
                carcass.contains::<FaunaBirthCooldownTimer>(),
                "FaunaBirthCooldownTimer",
            ),
        ]
        .into_iter()
        .filter_map(|(present, label)| present.then_some(label))
        .collect();
        if leaked_components.is_empty() {
            continue;
        }

        violations.push(format!(
            "carcass {} retained living-wildlife components: {}",
            describe_entity(world, entity),
            leaked_components.join(", ")
        ));
    }
}

pub fn collect_herd_membership_invariant_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let memberships = {
        let mut query = world.query::<(
            Entity,
            &BelongsToHerd,
            Has<Wildlife>,
            Has<Carcass>,
            Option<&LifeState>,
            Option<&WildlifeSpeciesId>,
        )>();
        query
            .iter(world)
            .map(
                |(entity, belongs_to, wildlife, carcass, life_state, species)| {
                    (
                        entity,
                        *belongs_to,
                        wildlife,
                        carcass,
                        life_state.copied(),
                        species.copied(),
                    )
                },
            )
            .collect::<Vec<_>>()
    };

    for (entity, belongs_to, wildlife, carcass, life_state, species) in memberships {
        let herd = world.get::<FaunaHerd>(belongs_to.herd());
        let herd_label = herd
            .map(|herd| herd.key().to_string())
            .unwrap_or_else(|| format!("missing herd {:?}", belongs_to.herd()));

        if herd.is_none() {
            violations.push(format!(
                "herd member {} references missing herd {:?}",
                describe_entity(world, entity),
                belongs_to.herd()
            ));
        }

        if !is_active_herd_member(wildlife, carcass, life_state.as_ref()) {
            violations.push(format!(
                "herd member {} is inactive but still belongs to herd `{herd_label}` (wildlife: {wildlife}, carcass: {carcass}, life_state: {life_state:?})",
                describe_entity(world, entity),
            ));
        }

        match (herd, species) {
            (Some(herd), Some(species)) if !herd.accepts_species(species) => {
                violations.push(format!(
                    "herd member {} has species {:?} but belongs to {} herd `{}`",
                    describe_entity(world, entity),
                    species,
                    herd.species().raw(),
                    herd.key()
                ));
            }
            (Some(herd), None) => {
                violations.push(format!(
                    "herd member {} belongs to herd `{}` but has no WildlifeSpeciesId",
                    describe_entity(world, entity),
                    herd.key()
                ));
            }
            _ => {}
        }
    }
}

pub fn collect_reproduction_lifecycle_invariant_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    collect_pregnancy_invariant_violations(world, violations);
    collect_juvenile_maturation_invariant_violations(world, violations);
}

fn collect_pregnancy_invariant_violations(world: &mut World, violations: &mut Vec<String>) {
    let pregnancies = {
        let mut query = world.query::<(
            Entity,
            &FaunaPregnancy,
            Has<Wildlife>,
            Has<Carcass>,
            Option<&LifeState>,
            Option<&WildlifeSpeciesId>,
            Option<&LivingSex>,
            Option<&LivingMaturityStage>,
            Option<&BelongsToHerd>,
            Has<FaunaGestationTimer>,
        )>();
        query
            .iter(world)
            .map(
                |(
                    entity,
                    pregnancy,
                    wildlife,
                    carcass,
                    life_state,
                    species,
                    sex,
                    maturity,
                    belongs_to,
                    gestation,
                )| {
                    (
                        entity,
                        pregnancy.mother(),
                        pregnancy.herd(),
                        pregnancy.species(),
                        wildlife,
                        carcass,
                        life_state.copied(),
                        species.copied(),
                        sex.copied(),
                        maturity.copied(),
                        belongs_to.copied(),
                        gestation,
                    )
                },
            )
            .collect::<Vec<_>>()
    };

    for (
        entity,
        mother,
        pregnancy_herd,
        pregnancy_species,
        wildlife,
        carcass,
        life_state,
        species,
        sex,
        maturity,
        belongs_to,
        gestation,
    ) in pregnancies
    {
        if mother != entity {
            violations.push(format!(
                "pregnant fauna {} stores mother {:?} instead of its own entity",
                describe_entity(world, entity),
                mother
            ));
        }
        if !is_active_herd_member(wildlife, carcass, life_state.as_ref()) {
            violations.push(format!(
                "pregnant fauna {} is not an alive wildlife mother (wildlife: {wildlife}, carcass: {carcass}, life_state: {life_state:?})",
                describe_entity(world, entity),
            ));
        }
        if species != Some(pregnancy_species) {
            violations.push(format!(
                "pregnant fauna {} has species {species:?} but pregnancy records {pregnancy_species:?}",
                describe_entity(world, entity),
            ));
        }
        if sex != Some(LivingSex::Female) {
            violations.push(format!(
                "pregnant fauna {} has sex {sex:?}; pregnancy requires LivingSex::Female",
                describe_entity(world, entity),
            ));
        }
        if maturity != Some(LivingMaturityStage::Adult) {
            violations.push(format!(
                "pregnant fauna {} has maturity {maturity:?}; pregnancy requires LivingMaturityStage::Adult",
                describe_entity(world, entity),
            ));
        }
        if belongs_to.map(BelongsToHerd::herd) != Some(pregnancy_herd) {
            violations.push(format!(
                "pregnant fauna {} is not in pregnancy herd {:?} (BelongsToHerd: {belongs_to:?})",
                describe_entity(world, entity),
                pregnancy_herd
            ));
        }
        if !gestation {
            violations.push(format!(
                "pregnant fauna {} has FaunaPregnancy without FaunaGestationTimer",
                describe_entity(world, entity),
            ));
        }
    }
}

fn collect_juvenile_maturation_invariant_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let fauna = {
        let mut query = world.query::<(
            Entity,
            Has<Wildlife>,
            Has<Carcass>,
            Option<&LifeState>,
            Option<&LivingMaturityStage>,
            Has<LivingMaturationTimer>,
            Option<&BelongsToHerd>,
        )>();
        query
            .iter(world)
            .map(
                |(entity, wildlife, carcass, life_state, maturity, maturation, belongs_to)| {
                    (
                        entity,
                        wildlife,
                        carcass,
                        life_state.copied(),
                        maturity.copied(),
                        maturation,
                        belongs_to.copied(),
                    )
                },
            )
            .collect::<Vec<_>>()
    };

    for (entity, wildlife, carcass, life_state, maturity, maturation, belongs_to) in fauna {
        if !is_active_herd_member(wildlife, carcass, life_state.as_ref()) {
            continue;
        }

        if maturity == Some(LivingMaturityStage::Juvenile) {
            if maturation && belongs_to.is_none() {
                violations.push(format!(
                    "juvenile wildlife {} has no herd membership",
                    describe_entity(world, entity),
                ));
            }
            if belongs_to.is_some() && !maturation {
                violations.push(format!(
                    "juvenile wildlife {} has no LivingMaturationTimer",
                    describe_entity(world, entity),
                ));
            }
        } else if maturation {
            violations.push(format!(
                "wildlife {} has LivingMaturationTimer but maturity is {maturity:?}",
                describe_entity(world, entity),
            ));
        }
    }
}
