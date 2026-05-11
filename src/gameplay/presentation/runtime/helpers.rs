use std::borrow::Cow;

// Intentionally import the presentation runtime vocabulary from the facade module.

use super::*;

pub struct VisualPieceSyncOptions<'a> {
    pub label_prefix: &'a str,
    pub selection_target: Option<WorldSelectionPickTarget>,
}

#[derive(Clone)]
pub struct OverlayVisualDescriptor {
    pub label: Cow<'static, str>,
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub transform: Transform,
    pub selection_target: Option<WorldSelectionPickTarget>,
}

impl OverlayVisualDescriptor {
    pub fn new(
        label: impl Into<Cow<'static, str>>,
        mesh: Handle<Mesh>,
        material: Handle<StandardMaterial>,
        transform: Transform,
        selection_target: Option<WorldSelectionPickTarget>,
    ) -> Self {
        Self {
            label: label.into(),
            mesh,
            material,
            transform,
            selection_target,
        }
    }

    pub fn from_piece(
        piece: LandmarkVisualPieceSpec,
        selection_target: Option<WorldSelectionPickTarget>,
    ) -> Self {
        Self::new(
            piece.label,
            piece.mesh,
            piece.material,
            piece.transform,
            selection_target,
        )
    }
}

pub fn selection_target(
    owner: Entity,
    priority: WorldSelectionPriority,
) -> WorldSelectionPickTarget {
    WorldSelectionPickTarget {
        target: owner,
        priority,
    }
}

pub fn selection_pickable(priority: WorldSelectionPriority) -> Pickable {
    if priority == WorldSelectionPriority::Job {
        Pickable {
            should_block_lower: false,
            is_hoverable: true,
        }
    } else {
        Pickable::default()
    }
}

pub const fn selection_pick_volume_pickable() -> Pickable {
    Pickable {
        should_block_lower: false,
        is_hoverable: true,
    }
}

pub fn persistent_landmark_visual_piece_specs(
    pieces: Vec<LandmarkVisualPieceSpec>,
) -> Vec<LandmarkVisualPieceSpec> {
    pieces
        .into_iter()
        .filter(|piece| piece.label != "Marker")
        .collect()
}

pub fn sync_visual_pieces(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    owner: Entity,
    options: VisualPieceSyncOptions<'_>,
    root: Option<LandmarkVisualPieceSpec>,
    pieces: Vec<LandmarkVisualPieceSpec>,
) {
    let desired_specs: Vec<LandmarkVisualPieceSpec> = if let Some(root_spec) = root {
        let mut result = vec![root_spec];
        result[0].transform = Transform::IDENTITY;
        result.extend(pieces);
        result
    } else {
        pieces
    };

    let desired: Vec<(Entity, u8, LandmarkVisualPieceSpec)> = desired_specs
        .into_iter()
        .enumerate()
        .map(|(index, spec)| {
            let slot = u8::try_from(index).expect("visual piece slot fits in u8");
            (owner, slot, spec)
        })
        .collect();

    let VisualPieceSyncOptions {
        label_prefix,
        selection_target,
    } = options;

    sync_piece_slots(
        commands,
        pieces_query,
        desired,
        |piece: &LandmarkVisualPiece| piece.owner,
        |piece: &LandmarkVisualPiece| piece.slot,
        |piece: &LandmarkVisualPiece| piece.owner == owner,
        |owner, slot, spec, ec| {
            ec.insert((LandmarkVisualPiece { owner, slot }, ChildOf(owner)));
            apply_overlay_visual(
                ec,
                label_prefix,
                OverlayVisualDescriptor::from_piece(spec, selection_target),
            );
        },
        |_, _, spec, ec| {
            ec.insert((ChildOf(owner),));
            apply_overlay_visual(
                ec,
                label_prefix,
                OverlayVisualDescriptor::from_piece(spec, selection_target),
            );
        },
    );
}

pub fn sync_landmark_visual_pieces(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    owner: Entity,
    options: VisualPieceSyncOptions<'_>,
    root: LandmarkVisualPieceSpec,
    pieces: Vec<LandmarkVisualPieceSpec>,
) {
    sync_visual_pieces(commands, pieces_query, owner, options, Some(root), pieces);
}

pub fn sync_secondary_visual_pieces(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    owner: Entity,
    options: VisualPieceSyncOptions<'_>,
    pieces: Vec<LandmarkVisualPieceSpec>,
) {
    sync_visual_pieces(commands, pieces_query, owner, options, None, pieces);
}

pub fn clear_visual_pieces(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    owner: Entity,
) {
    sync_piece_slots(
        commands,
        pieces_query,
        Vec::<(Entity, u8, ())>::new(),
        |piece: &LandmarkVisualPiece| piece.owner,
        |piece: &LandmarkVisualPiece| piece.slot,
        |piece: &LandmarkVisualPiece| piece.owner == owner,
        |_, _, _, _| unreachable!("clear_visual_pieces never spawns"),
        |_, _, _, _| unreachable!("clear_visual_pieces never updates"),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn sync_piece_slots<Piece, Key, Spec>(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &Piece)>,
    desired: Vec<(Key, u8, Spec)>,
    get_key: impl Fn(&Piece) -> Key,
    get_slot: impl Fn(&Piece) -> u8,
    is_in_scope: impl Fn(&Piece) -> bool,
    spawn_piece: impl Fn(Key, u8, Spec, &mut EntityCommands),
    update_piece: impl Fn(Key, Entity, Spec, &mut EntityCommands),
) where
    Key: Eq + std::hash::Hash + Clone,
    Piece: Component,
{
    let existing: HashMap<(Key, u8), Entity> = pieces_query
        .iter()
        .filter(|(_, piece)| is_in_scope(piece))
        .map(|(entity, piece)| {
            let key = get_key(piece);
            let slot = get_slot(piece);
            ((key, slot), entity)
        })
        .collect();

    let desired_keys: HashSet<(Key, u8)> = desired
        .iter()
        .map(|(key, slot, _)| (key.clone(), *slot))
        .collect();

    for ((key, slot), entity) in &existing {
        if !desired_keys.contains(&(key.clone(), *slot)) {
            commands.entity(*entity).try_despawn();
        }
    }

    for (key, slot, spec) in desired {
        if let Some(entity) = existing.get(&(key.clone(), slot)) {
            update_piece(key.clone(), *entity, spec, &mut commands.entity(*entity));
        } else {
            spawn_piece(key, slot, spec, &mut commands.spawn_empty());
        }
    }
}

fn overlay_visual_name(prefix: &str, label: &str) -> String {
    if label.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix} {label}")
    }
}

pub fn apply_overlay_visual(
    entity_commands: &mut EntityCommands,
    name_prefix: impl AsRef<str>,
    descriptor: OverlayVisualDescriptor,
) {
    let name = overlay_visual_name(name_prefix.as_ref(), &descriptor.label);
    entity_commands.insert((
        Name::new(name),
        Mesh3d(descriptor.mesh),
        MeshMaterial3d(descriptor.material),
        descriptor.transform,
        Visibility::Visible,
    ));
    apply_selection_target(entity_commands, descriptor.selection_target);
}

fn apply_selection_target(
    entity_commands: &mut EntityCommands,
    selection_target: Option<WorldSelectionPickTarget>,
) {
    if let Some(selection_target) = selection_target {
        entity_commands.insert((
            selection_target,
            selection_pickable(selection_target.priority),
        ));
    } else {
        entity_commands.remove::<WorldSelectionPickTarget>();
        entity_commands.insert(Pickable::IGNORE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::runtime::enable_strict_ecs_error_handler;

    #[derive(Resource)]
    struct TestOwner(Entity);

    #[derive(Component)]
    struct TestPiece {
        owner: Entity,
        slot: u8,
    }

    fn queue_piece_cleanup_overlap(
        mut commands: Commands,
        pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
        owner: Res<TestOwner>,
    ) {
        commands.entity(owner.0).despawn();
        clear_visual_pieces(&mut commands, &pieces_query, owner.0);
    }

    fn queue_piece_slot_reconcile(
        mut commands: Commands,
        pieces_query: Query<(Entity, &TestPiece)>,
        owner: Res<TestOwner>,
    ) {
        sync_piece_slots(
            &mut commands,
            &pieces_query,
            vec![(owner.0, 0, "root"), (owner.0, 2, "new")],
            |piece: &TestPiece| piece.owner,
            |piece: &TestPiece| piece.slot,
            |piece: &TestPiece| piece.owner == owner.0,
            |owner, slot, label, ec| {
                ec.insert((TestPiece { owner, slot }, Name::new(label)));
            },
            |_, entity, label, ec| {
                ec.insert(Name::new(label));
                assert_eq!(ec.id(), entity);
            },
        );
    }

    #[test]
    fn clear_visual_pieces_is_idempotent_when_owner_despawns_in_same_frame() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);

        let owner = app.world_mut().spawn(Name::new("Owner")).id();
        let piece = app
            .world_mut()
            .spawn((
                Name::new("Piece"),
                LandmarkVisualPiece { owner, slot: 0 },
                ChildOf(owner),
            ))
            .id();

        app.insert_resource(TestOwner(owner));
        app.add_systems(Update, queue_piece_cleanup_overlap);

        app.update();

        assert!(app.world().get_entity(owner).is_err());
        assert!(app.world().get_entity(piece).is_err());
    }

    #[test]
    fn sync_piece_slots_updates_existing_slots_and_despawns_removed_ones_in_linear_lookup_passes() {
        let mut app = App::new();
        let owner = app.world_mut().spawn_empty().id();
        let reused = app
            .world_mut()
            .spawn((TestPiece { owner, slot: 0 }, Name::new("stale-root")))
            .id();
        let removed = app
            .world_mut()
            .spawn((TestPiece { owner, slot: 1 }, Name::new("old-piece")))
            .id();

        app.insert_resource(TestOwner(owner));
        app.add_systems(Update, queue_piece_slot_reconcile);

        app.update();

        assert_eq!(
            app.world().get::<Name>(reused).map(Name::as_str),
            Some("root")
        );
        assert!(app.world().get_entity(removed).is_err());

        let mut query = app.world_mut().query::<(Entity, &TestPiece, &Name)>();
        let mut pieces = query
            .iter(app.world())
            .map(|(entity, piece, name)| (entity, piece.slot, name.as_str().to_string()))
            .collect::<Vec<_>>();
        pieces.sort_by_key(|(_, slot, _)| *slot);

        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0], (reused, 0, "root".to_string()));
        assert_eq!(pieces[1].1, 2);
        assert_eq!(pieces[1].2, "new");
    }
}
