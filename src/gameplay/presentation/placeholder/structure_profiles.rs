use crate::gameplay::construction::catalog::BuildingPlaceholderFamilyId;
use crate::prelude::*;

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct StructurePlaceholderProfile {
    family: BuildingPlaceholderFamilyId,
}

impl StructurePlaceholderProfile {
    pub fn new(family: BuildingPlaceholderFamilyId) -> Self {
        Self { family }
    }

    pub fn family(&self) -> &BuildingPlaceholderFamilyId {
        &self.family
    }
}

fn resolve_structure_placeholder_profile_impl(
    construction_catalog: &ConstructionCatalog,
    content_id: &BuildingContentId,
    warn_on_missing_family: bool,
) -> Option<StructurePlaceholderProfile> {
    let definition = construction_catalog.definition(content_id)?;
    let Some(family) = definition.placeholder_family().cloned() else {
        if warn_on_missing_family {
            warn!(
                target: "presentation",
                ?content_id,
                "building has no placeholder_family; placeholder visuals will stay hidden"
            );
        }
        return None;
    };
    Some(StructurePlaceholderProfile::new(family))
}

pub fn resolve_structure_placeholder_profile(
    construction_catalog: &ConstructionCatalog,
    content_id: &BuildingContentId,
) -> Option<StructurePlaceholderProfile> {
    resolve_structure_placeholder_profile_impl(construction_catalog, content_id, true)
}

pub fn backfill_structure_placeholder_profiles(
    mut commands: Commands,
    construction_catalog: Res<ConstructionCatalog>,
    buildings: Query<(Entity, &Building), Without<StructurePlaceholderProfile>>,
    sites: Query<
        (
            Entity,
            &crate::gameplay::construction::prelude::ConstructionTarget,
        ),
        Without<StructurePlaceholderProfile>,
    >,
) {
    for (entity, building) in &buildings {
        if let Some(profile) = resolve_structure_placeholder_profile_impl(
            &construction_catalog,
            building.content_id(),
            false,
        ) {
            commands.entity(entity).insert(profile);
        }
    }
    for (entity, target) in &sites {
        if let Some(profile) =
            resolve_structure_placeholder_profile_impl(&construction_catalog, &target.0, false)
        {
            commands.entity(entity).insert(profile);
        }
    }
}

pub fn apply_structure_placeholder_profile_from_building(
    trigger: On<Insert, Building>,
    query: Query<&Building>,
    construction_catalog: Option<Res<ConstructionCatalog>>,
    mut commands: Commands,
) {
    let Some(construction_catalog) = construction_catalog else {
        return;
    };
    let Ok(building) = query.get(trigger.entity) else {
        return;
    };
    if let Some(profile) =
        resolve_structure_placeholder_profile(&construction_catalog, building.content_id())
    {
        commands.entity(trigger.entity).insert(profile);
    }
}

pub fn apply_site_placeholder_profile(
    trigger: On<Insert, crate::gameplay::construction::prelude::ConstructionTarget>,
    query: Query<&crate::gameplay::construction::prelude::ConstructionTarget>,
    construction_catalog: Option<Res<ConstructionCatalog>>,
    mut commands: Commands,
) {
    let Some(construction_catalog) = construction_catalog else {
        return;
    };
    if let Ok(target) = query.get(trigger.entity)
        && let Some(profile) =
            resolve_structure_placeholder_profile(&construction_catalog, &target.0)
    {
        commands.entity(trigger.entity).insert(profile);
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::gameplay::construction::{
        AuthoredConstructionDefinitionBuilder, insert_authored_test_construction_catalog,
    };

    #[test]
    fn resolve_structure_placeholder_profile_uses_tent_family_for_tent() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();

        assert_eq!(
            resolve_structure_placeholder_profile(
                &construction_catalog,
                &BuildingContentId::from("tent"),
            ),
            Some(StructurePlaceholderProfile::new(
                BuildingPlaceholderFamilyId::from("tent"),
            ))
        );
    }

    #[test]
    fn backfill_uses_authored_placeholder_families_for_buildings_and_sites() {
        let mut world = World::new();
        insert_authored_test_construction_catalog(
            &mut world,
            [
                AuthoredConstructionDefinitionBuilder::new("lean_to", "Lean To")
                    .with_placeholder_family("hut")
                    .build(),
                AuthoredConstructionDefinitionBuilder::new("kiln_site", "Kiln Site")
                    .with_placeholder_family("campfire")
                    .build(),
            ],
        );
        let building = world
            .spawn(Building::new(BuildingContentId::from("lean_to")))
            .id();
        let site = world
            .spawn(crate::gameplay::construction::prelude::ConstructionTarget(
                BuildingContentId::from("kiln_site"),
            ))
            .id();

        let _ = world.run_system_once(backfill_structure_placeholder_profiles);

        assert_eq!(
            world.get::<StructurePlaceholderProfile>(building),
            Some(&StructurePlaceholderProfile::new(
                BuildingPlaceholderFamilyId::from("hut"),
            ))
        );
        assert_eq!(
            world.get::<StructurePlaceholderProfile>(site),
            Some(&StructurePlaceholderProfile::new(
                BuildingPlaceholderFamilyId::from("campfire"),
            ))
        );
    }
}
