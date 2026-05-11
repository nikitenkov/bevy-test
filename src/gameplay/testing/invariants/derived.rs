use super::*;
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationBufferOwner, WorkstationOutputBuffer,
    WorkstationStationStock,
};
#[cfg(test)]
use crate::gameplay::presentation::runtime::WorldSelectionPriority;
use crate::gameplay::presentation::runtime::{
    LandmarkVisualPiece, WorldSelectionPickTarget, WorldSelectionPickVolume,
};

pub fn collect_cleanup_ownership_violations(world: &mut World, violations: &mut Vec<String>) {
    collect_workstation_buffer_cleanup_ownership_violations(world, violations);
    collect_selection_pick_volume_cleanup_ownership_violations(world, violations);
    collect_landmark_visual_piece_cleanup_ownership_violations(world, violations);
}

fn collect_workstation_buffer_cleanup_ownership_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let owners = {
        let mut query = world.query::<(Entity, &WorkstationBufferEntities)>();
        query
            .iter(world)
            .map(|(owner, buffers)| (owner, *buffers))
            .collect::<Vec<_>>()
    };

    for (owner, buffers) in owners {
        if buffers.input() == buffers.output() {
            violations.push(format!(
                "workstation owner {} reuses the same entity for input and output buffers",
                describe_entity(world, owner)
            ));
        }

        collect_expected_workstation_buffer_slot(
            world,
            violations,
            owner,
            buffers.input(),
            "input",
            |world, entity| world.get::<WorkstationStationStock>(entity).is_some(),
        );
        collect_expected_workstation_buffer_slot(
            world,
            violations,
            owner,
            buffers.output(),
            "output",
            |world, entity| world.get::<WorkstationOutputBuffer>(entity).is_some(),
        );
    }

    let inputs = {
        let mut query = world
            .query_filtered::<(Entity, &WorkstationBufferOwner), With<WorkstationStationStock>>();
        query
            .iter(world)
            .map(|(entity, owner)| (entity, owner.workstation(), "input"))
            .collect::<Vec<_>>()
    };
    let outputs = {
        let mut query = world
            .query_filtered::<(Entity, &WorkstationBufferOwner), With<WorkstationOutputBuffer>>();
        query
            .iter(world)
            .map(|(entity, owner)| (entity, owner.workstation(), "output"))
            .collect::<Vec<_>>()
    };

    for (entity, owner, slot) in inputs.into_iter().chain(outputs) {
        if world.get_entity(owner).is_err() {
            violations.push(format!(
                "workstation {slot} buffer {} references missing owner {owner:?}",
                describe_entity(world, entity)
            ));
            continue;
        }

        let Some(buffer_entities) = world.get::<WorkstationBufferEntities>(owner).copied() else {
            violations.push(format!(
                "workstation {slot} buffer {} outlives owner {} without WorkstationBufferEntities",
                describe_entity(world, entity),
                describe_entity(world, owner)
            ));
            continue;
        };

        let expected = match slot {
            "input" => buffer_entities.input(),
            "output" => buffer_entities.output(),
            _ => unreachable!("unknown workstation buffer slot"),
        };
        if expected != entity {
            violations.push(format!(
                "workstation {slot} buffer {} is not the buffer recorded on owner {}",
                describe_entity(world, entity),
                describe_entity(world, owner)
            ));
        }
    }
}

fn collect_expected_workstation_buffer_slot(
    world: &World,
    violations: &mut Vec<String>,
    owner: Entity,
    buffer: Entity,
    slot: &str,
    has_slot_marker: impl Fn(&World, Entity) -> bool,
) {
    if world.get_entity(buffer).is_err() {
        violations.push(format!(
            "workstation owner {} points at missing {slot} buffer {buffer:?}",
            describe_entity(world, owner)
        ));
        return;
    }

    if !has_slot_marker(world, buffer) {
        violations.push(format!(
            "workstation owner {} points at {slot} buffer {} without the {slot} marker",
            describe_entity(world, owner),
            describe_entity(world, buffer)
        ));
    }

    let Some(buffer_owner) = world.get::<WorkstationBufferOwner>(buffer) else {
        violations.push(format!(
            "workstation owner {} points at {slot} buffer {} without WorkstationBufferOwner",
            describe_entity(world, owner),
            describe_entity(world, buffer)
        ));
        return;
    };

    if buffer_owner.workstation() != owner {
        violations.push(format!(
            "workstation owner {} points at {slot} buffer {}, but that buffer belongs to {}",
            describe_entity(world, owner),
            describe_entity(world, buffer),
            describe_entity(world, buffer_owner.workstation())
        ));
        return;
    }

    if world.get::<BelongsToSettlement>(buffer) != world.get::<BelongsToSettlement>(owner) {
        violations.push(format!(
            "workstation owner {} and {slot} buffer {} disagree about settlement membership",
            describe_entity(world, owner),
            describe_entity(world, buffer)
        ));
    }
}

fn collect_selection_pick_volume_cleanup_ownership_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let volumes = {
        let mut query = world.query::<(
            Entity,
            &WorldSelectionPickVolume,
            Option<&WorldSelectionPickTarget>,
        )>();
        query
            .iter(world)
            .map(|(entity, volume, target)| (entity, volume.owner, target.copied()))
            .collect::<Vec<_>>()
    };

    let mut seen_by_owner = HashMap::<Entity, Entity>::new();

    for (entity, owner, target) in volumes {
        if world.get_entity(owner).is_err() {
            violations.push(format!(
                "selection pick volume {} references missing owner {owner:?}",
                describe_entity(world, entity)
            ));
            continue;
        }

        if let Some(existing) = seen_by_owner.insert(owner, entity) {
            violations.push(format!(
                "owner {} has multiple selection pick volumes: {} and {}",
                describe_entity(world, owner),
                describe_entity(world, existing),
                describe_entity(world, entity)
            ));
        }

        if target.is_none() {
            violations.push(format!(
                "selection pick volume {} has owner {} but no WorldSelectionPickTarget",
                describe_entity(world, entity),
                describe_entity(world, owner)
            ));
            continue;
        }

        if let Some(target) = target
            && target.target != owner
        {
            violations.push(format!(
                "selection pick volume {} targets {} instead of its owner {}",
                describe_entity(world, entity),
                describe_entity(world, target.target),
                describe_entity(world, owner)
            ));
        }
    }
}

fn collect_landmark_visual_piece_cleanup_ownership_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let pieces = {
        let mut query = world.query::<(Entity, &LandmarkVisualPiece, Option<&ChildOf>)>();
        query
            .iter(world)
            .map(|(entity, piece, parent)| (entity, *piece, parent.map(ChildOf::parent)))
            .collect::<Vec<_>>()
    };

    let mut seen_slots = HashMap::<(Entity, u8), Entity>::new();

    for (entity, piece, parent) in pieces {
        if world.get_entity(piece.owner).is_err() {
            violations.push(format!(
                "landmark visual piece {} references missing owner {:?}",
                describe_entity(world, entity),
                piece.owner
            ));
            continue;
        }

        if let Some(existing) = seen_slots.insert((piece.owner, piece.slot), entity) {
            violations.push(format!(
                "landmark owner {} has multiple visual pieces in slot {}: {} and {}",
                describe_entity(world, piece.owner),
                piece.slot,
                describe_entity(world, existing),
                describe_entity(world, entity)
            ));
        }

        if parent != Some(piece.owner) {
            violations.push(format!(
                "landmark visual piece {} should be childed to owner {}",
                describe_entity(world, entity),
                describe_entity(world, piece.owner)
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_cleanup_ownership_violations_passes_for_valid_derived_entities() {
        let mut world = World::new();
        let owner = world.spawn(Name::new("Campfire")).id();
        let input = world
            .spawn((
                Name::new("Input Buffer"),
                Inventory::default(),
                WorkstationStationStock,
                WorkstationBufferOwner(owner),
            ))
            .id();
        let output = world
            .spawn((
                Name::new("Output Buffer"),
                Inventory::default(),
                WorkstationOutputBuffer,
                WorkstationBufferOwner(owner),
            ))
            .id();
        world
            .entity_mut(owner)
            .insert(WorkstationBufferEntities::new(input, output));
        world.spawn((
            Name::new("Selection Volume"),
            WorldSelectionPickVolume { owner },
            WorldSelectionPickTarget {
                target: owner,
                priority: WorldSelectionPriority::Building,
            },
        ));
        world.spawn((
            Name::new("Landmark Piece"),
            LandmarkVisualPiece { owner, slot: 0 },
            ChildOf(owner),
        ));

        let mut violations = Vec::new();
        collect_cleanup_ownership_violations(&mut world, &mut violations);

        assert!(
            violations.is_empty(),
            "expected no cleanup ownership violations, got {violations:?}"
        );
    }

    #[test]
    fn collect_cleanup_ownership_violations_flags_stale_workstation_buffers() {
        let mut world = World::new();
        let owner = world.spawn(Name::new("Broken Campfire")).id();
        let wrong_owner = world.spawn(Name::new("Other Campfire")).id();
        let input = world
            .spawn((
                Name::new("Wrong Input"),
                Inventory::default(),
                WorkstationStationStock,
                WorkstationBufferOwner(wrong_owner),
            ))
            .id();
        let output = world
            .spawn((
                Name::new("Output Buffer"),
                Inventory::default(),
                WorkstationOutputBuffer,
                WorkstationBufferOwner(owner),
            ))
            .id();
        world
            .entity_mut(owner)
            .insert(WorkstationBufferEntities::new(input, output));

        let stale_owner = world.spawn(Name::new("Gone Campfire")).id();
        world.despawn(stale_owner);
        world.spawn((
            Name::new("Orphan Input"),
            Inventory::default(),
            WorkstationStationStock,
            WorkstationBufferOwner(stale_owner),
        ));

        let violations = super::super::cleanup_ownership_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("but that buffer belongs to")),
            "expected mismatched workstation buffer ownership violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("references missing owner")),
            "expected orphaned workstation buffer violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_cleanup_ownership_violations_flags_forward_workstation_buffer_contract_breaks() {
        let mut world = World::new();
        let owner = world.spawn(Name::new("Forward Broken Campfire")).id();
        let loose_input = world.spawn(Name::new("Loose Input")).id();
        let missing_output = world.spawn(Name::new("Missing Output")).id();
        world.despawn(missing_output);
        world
            .entity_mut(owner)
            .insert(WorkstationBufferEntities::new(loose_input, missing_output));

        let owner_without_handle = world.spawn(Name::new("Handleless Campfire")).id();
        world.spawn((
            Name::new("Lingering Output"),
            Inventory::default(),
            WorkstationOutputBuffer,
            WorkstationBufferOwner(owner_without_handle),
        ));

        let violations = super::super::cleanup_ownership_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("points at missing output buffer")),
            "expected missing workstation buffer violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("without the input marker")),
            "expected missing workstation slot marker violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("without WorkstationBufferOwner")),
            "expected missing workstation back-reference violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("outlives owner")
                    && violation.contains("without WorkstationBufferEntities")),
            "expected handleless owner workstation buffer violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_cleanup_ownership_violations_flags_workstation_buffer_membership_drift() {
        let mut world = World::new();
        let settlement_a = world.spawn(Name::new("Alpha")).id();
        let settlement_b = world.spawn(Name::new("Beta")).id();
        let owner = world
            .spawn((
                Name::new("Settlement Campfire"),
                BelongsToSettlement(settlement_a),
            ))
            .id();
        let input = world
            .spawn((
                Name::new("Input Buffer"),
                Inventory::default(),
                WorkstationStationStock,
                WorkstationBufferOwner(owner),
                BelongsToSettlement(settlement_b),
            ))
            .id();
        let output = world
            .spawn((
                Name::new("Output Buffer"),
                Inventory::default(),
                WorkstationOutputBuffer,
                WorkstationBufferOwner(owner),
            ))
            .id();
        world
            .entity_mut(owner)
            .insert(WorkstationBufferEntities::new(input, output));

        let violations = super::super::cleanup_ownership_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("disagree about settlement membership")),
            "expected workstation buffer membership violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_cleanup_ownership_violations_flags_stale_selection_helpers() {
        let mut world = World::new();
        let owner = world.spawn(Name::new("Storage Hut")).id();
        let other = world.spawn(Name::new("Crafter Hut")).id();
        world.spawn((
            Name::new("Selection Volume A"),
            WorldSelectionPickVolume { owner },
            WorldSelectionPickTarget {
                target: owner,
                priority: WorldSelectionPriority::Building,
            },
        ));
        world.spawn((
            Name::new("Selection Volume B"),
            WorldSelectionPickVolume { owner },
            WorldSelectionPickTarget {
                target: other,
                priority: WorldSelectionPriority::Building,
            },
        ));

        let stale_owner = world.spawn(Name::new("Gone Site")).id();
        world.despawn(stale_owner);
        world.spawn((
            Name::new("Stale Volume"),
            WorldSelectionPickVolume { owner: stale_owner },
        ));
        world.spawn((
            Name::new("Targetless Volume"),
            WorldSelectionPickVolume { owner: other },
        ));

        let violations = super::super::cleanup_ownership_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("multiple selection pick volumes")),
            "expected duplicate selection pick volume violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("targets")
                    && violation.contains("instead of its owner")),
            "expected mismatched selection target violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("references missing owner")),
            "expected stale selection volume violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("no WorldSelectionPickTarget")),
            "expected missing selection pick target violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_cleanup_ownership_violations_flags_landmark_pieces_outside_owner_hierarchy() {
        let mut world = World::new();
        let owner = world.spawn(Name::new("Starter Stash")).id();
        let other = world.spawn(Name::new("Other Root")).id();
        world.spawn((
            Name::new("Primary Piece"),
            LandmarkVisualPiece { owner, slot: 0 },
            ChildOf(other),
        ));
        world.spawn((
            Name::new("Duplicate Piece"),
            LandmarkVisualPiece { owner, slot: 0 },
            ChildOf(owner),
        ));

        let violations = super::super::cleanup_ownership_invariant_violations(&mut world);

        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("multiple visual pieces in slot 0")),
            "expected duplicate landmark visual slot violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("should be childed to owner")),
            "expected landmark child ownership violation, got {violations:?}"
        );
    }

    #[test]
    #[should_panic(expected = "cleanup ownership invariant violations")]
    fn cleanup_ownership_assertion_helper_panics_with_context() {
        let mut world = World::new();
        let stale_owner = world.spawn(Name::new("Gone Owner")).id();
        world.despawn(stale_owner);
        world.spawn((
            Name::new("Stale Volume"),
            WorldSelectionPickVolume { owner: stale_owner },
        ));

        super::super::assert_cleanup_ownership_invariants_with_context(
            &mut world,
            "targeted cleanup ownership assertion",
        );
    }
}
