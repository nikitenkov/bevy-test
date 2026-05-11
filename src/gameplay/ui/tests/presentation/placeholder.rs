use super::support::*;
use crate::gameplay::economy::test_support::test_node_presentation_family;

fn insert_test_walker_state(
    world: &mut World,
    entity: Entity,
    facing: Vec2,
    root_yaw: f32,
    locomotion: crate::gameplay::presentation::runtime::animation::WalkerLocomotionState,
    gait_phase: f32,
    locomotion_blend: f32,
) {
    world.entity_mut(entity).insert(
        crate::gameplay::presentation::runtime::animation::WalkerAnimationState {
            facing,
            root_yaw,
            locomotion,
            gait_phase,
            locomotion_blend,
        },
    );
}

#[test]
fn starter_stash_visual_transform_marks_the_stash_as_a_low_profile_landmark() {
    let transform = starter_stash_visual_transform(GridPosition::new(12, 11));

    assert_eq!(transform.translation, Vec3::new(12.5, 0.52, 11.5));
    assert_eq!(transform.scale, Vec3::new(1.96, 1.04, 1.56));
}

#[test]
fn citizen_visual_transform_reads_as_an_upright_marker() {
    let transform =
        crate::gameplay::presentation::placeholder::citizen_visual_transform(Vec2::new(12.5, 11.5));

    assert_eq!(transform.translation, Vec3::new(12.5, 0.40, 11.5));
    assert_eq!(transform.scale, Vec3::new(0.40, 0.64, 0.30));
}

#[test]
fn starter_hut_visual_transform_stays_compact_enough_for_the_opening_shot() {
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let transform = building_visual_transform(
        &construction_catalog,
        &crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
        GridPosition::new(9, 10),
    )
    .unwrap();

    assert_eq!(transform.translation, Vec3::new(10.0, 0.98, 11.0));
    assert_eq!(transform.scale, Vec3::new(2.40, 1.96, 2.16));
}

#[test]
fn campfire_foundation_visual_transform_reads_as_a_flat_landmark() {
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let transform = construction_site_visual_transform(
        &construction_catalog,
        ConstructionTarget(building_content_id("campfire")),
        GridPosition::new(13, 12),
    )
    .unwrap();

    assert_eq!(transform.translation, Vec3::new(13.5, 0.09, 12.5));
    assert_eq!(transform.scale, Vec3::new(1.62, 0.18, 1.62));
}

#[test]
fn nearby_resource_visual_transform_reads_as_a_compact_scrub_at_startup() {
    let summary = ResourceNodeVisualSummary::single(
        node_kinds::STICK_SCRUB,
        ResourceNodeStock::new(test_id("sticks"), 40),
    );
    let transform = resource_node_visual_transform(GridPosition::new(15, 11), &summary);
    let expected_width = u32_to_f32(40).mul_add(0.006, 1.02).clamp(1.02, 1.24);
    let expected_height = u32_to_f32(40).mul_add(0.0035, 0.50).clamp(0.50, 0.72);

    assert_eq!(
        transform.translation,
        Vec3::new(15.5, expected_height / 2.0, 11.5)
    );
    assert_eq!(
        transform.scale,
        Vec3::new(expected_width, expected_height, expected_width * 0.90)
    );
}

#[test]
fn bootstrapped_landmarks_receive_multi_part_owner_keyed_helpers_immediately() {
    let mut fixture = VisualGameplayFixture::new();
    let hut = fixture.starter_hut();
    let stash = fixture.starter_stash();
    let campfire_site = fixture.campfire_site();
    let nearby_resource = fixture.nearest_opening_resource();
    let citizen = fixture.first_citizen();
    let world = fixture.world_mut();
    assert_bootstrapped_landmark_piece_labels(
        world,
        hut,
        stash,
        campfire_site,
        nearby_resource,
        citizen,
    );
    assert_citizen_visual_matches_shared_spec(world, citizen);
}

#[test]
fn completed_campfire_sites_swap_to_building_visuals_and_selection() {
    let mut fixture = VisualGameplayFixture::new();
    fixture.run_update_step();
    let campfire_site = fixture.campfire_site();

    {
        let world = fixture.world_mut();
        let mut site = world.entity_mut(campfire_site);
        site.get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 12);
        site.get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 8);
        *site
            .get_mut::<crate::gameplay::construction::components::RemainingConstructionWork>()
            .unwrap() = crate::gameplay::construction::components::RemainingConstructionWork(0);
    }

    run_fixed_steps(fixture.app_mut(), 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
    fixture.run_update_step().run_update_step();

    let world = fixture.world_mut();
    let position = *world.get::<GridPosition>(campfire_site).unwrap();
    let assets = world.resource::<PlaceholderAssets>().clone();
    let configs = world
        .resource::<crate::gameplay::presentation::placeholder::PlaceholderConfigs>()
        .clone();
    let construction_catalog =
        world.resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
    let resolver = crate::gameplay::presentation::placeholder::PlaceholderVisualResolver::new(
        construction_catalog,
        &assets,
        &configs,
        world.resource::<crate::gameplay::economy::ResourceCatalog>(),
        world.resource::<crate::gameplay::economy::NodeCatalog>(),
        world.resource::<crate::gameplay::catalog::ResourceNodePresentationRegistry>(),
        world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>(),
    );
    let expected = crate::gameplay::presentation::placeholder::placeholder_visual_spec(
        &crate::gameplay::presentation::placeholder::BuildingPlaceholderVisualRequest {
            content_id: crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            position,
        },
        &resolver,
    )
    .unwrap();
    let expected_labels = std::iter::once(format!("Building {}", expected.root_label))
        .chain(
            expected
                .pieces
                .iter()
                .map(|piece| format!("Building {}", piece.label)),
        )
        .collect::<Vec<_>>();

    assert!(world.entity(campfire_site).contains::<Building>());
    assert!(!world.entity(campfire_site).contains::<ConstructionSite>());
    assert_eq!(
        crate::gameplay::presentation::support::classify_inspectable_entity(world, campfire_site),
        Some(crate::gameplay::presentation::support::InspectableEntity::Building(campfire_site,))
    );
    assert_eq!(
        world.get::<Visibility>(campfire_site),
        Some(&Visibility::Visible)
    );
    assert_eq!(
        landmark_visual_piece_labels(world, campfire_site),
        expected_labels
    );
}

#[test]
fn bootstrapped_citizens_switch_to_the_carrying_variant_when_inventory_is_nonempty() {
    let mut fixture = VisualGameplayFixture::new();
    let citizen = fixture.first_citizen();
    {
        let world = fixture.world_mut();
        let mut inventory = world.get::<Inventory>(citizen).cloned().unwrap_or_default();
        add_inventory_resource(&mut inventory, test_id("sticks"), 3);
        world.entity_mut(citizen).insert(inventory);
    }

    fixture.run_update_step();

    let world = fixture.world_mut();
    let animation_state = world
        .get::<crate::gameplay::presentation::runtime::animation::CitizenAnimationState>(citizen)
        .copied()
        .unwrap();

    assert_eq!(
        animation_state.activity,
        crate::gameplay::presentation::runtime::animation::CitizenAnimationIntent::CarryWalk
    );
    assert!(animation_state.carry_blend > 0.0);
    assert_citizen_visual_matches_shared_spec(world, citizen);
    let piece_labels = landmark_visual_piece_labels(world, citizen);
    let satchel_labels = [
        "Citizen GroundContact",
        "Citizen Head",
        "Citizen Shoulders",
        "Citizen LeftArm",
        "Citizen RightArm",
        "Citizen WaistBand",
        "Citizen Satchel",
        "Citizen SatchelStrap",
        "Citizen LeftLeg",
        "Citizen RightLeg",
    ];
    let bundle_labels = [
        "Citizen GroundContact",
        "Citizen Head",
        "Citizen Shoulders",
        "Citizen LeftArm",
        "Citizen RightArm",
        "Citizen WaistBand",
        "Citizen CarryBundle",
        "Citizen CarryStrap",
        "Citizen LeftLeg",
        "Citizen RightLeg",
    ];

    assert!(
        piece_labels
            == satchel_labels
                .iter()
                .map(|label| (*label).to_string())
                .collect::<Vec<_>>()
            || piece_labels
                == bundle_labels
                    .iter()
                    .map(|label| (*label).to_string())
                    .collect::<Vec<_>>()
    );
}

#[test]
fn bootstrapped_citizens_render_working_visuals_from_animation_state() {
    let mut fixture = VisualGameplayFixture::new();
    let citizen = fixture.first_citizen();
    {
        let world = fixture.world_mut();
        world.entity_mut(citizen).insert(
            crate::gameplay::presentation::runtime::animation::CitizenAnimationState {
                activity:
                    crate::gameplay::presentation::runtime::animation::CitizenAnimationIntent::Work,
                activity_phase: std::f32::consts::FRAC_PI_2,
                carry_blend: 0.0,
                work_blend: 1.0,
                death_blend: 0.0,
            },
        );
    }

    fixture.sync_presentation();

    let world = fixture.world_mut();
    let animation_state = world
        .get::<crate::gameplay::presentation::runtime::animation::CitizenAnimationState>(citizen)
        .copied()
        .unwrap();

    assert_eq!(
        animation_state.activity,
        crate::gameplay::presentation::runtime::animation::CitizenAnimationIntent::Work
    );
    assert!(animation_state.work_blend > 0.0);
    assert_citizen_visual_matches_shared_spec(world, citizen);
    assert_landmark_visual_piece_labels(
        world,
        citizen,
        &[
            "Citizen GroundContact",
            "Citizen Head",
            "Citizen Shoulders",
            "Citizen LeftArm",
            "Citizen RightArm",
            "Citizen WaistBand",
            "Citizen WorkApron",
            "Citizen ToolBlank",
            "Citizen LeftLeg",
            "Citizen RightLeg",
        ],
    );
}

#[test]
fn bootstrapped_citizens_receive_presentation_owned_animation_state() {
    let mut fixture = VisualGameplayFixture::new();
    fixture.run_update_step();

    let world = fixture.world_mut();
    let mut query = world.query_filtered::<(
        Entity,
        &crate::gameplay::presentation::runtime::animation::WalkerAnimationState,
        &crate::gameplay::presentation::runtime::animation::CitizenAnimationState,
    ), With<Citizen>>();
    let states = query.iter(world).collect::<Vec<_>>();

    assert!(!states.is_empty());
    for (_entity, walker_state, citizen_state) in states {
        assert!(walker_state.facing.length_squared() > 0.0);
        assert!(citizen_state.death_blend.abs() <= f32::EPSILON);
    }
}

#[test]
fn bootstrapped_citizens_turn_and_pose_from_recent_locomotion() {
    let mut fixture = VisualGameplayFixture::new();
    fixture.run_update_step();

    let citizen = fixture.first_citizen();
    let initial_root = {
        let world = fixture.world_mut();
        *world.get::<Transform>(citizen).unwrap()
    };
    let initial_piece_transforms = {
        let world = fixture.world_mut();
        landmark_visual_piece_transforms(world, citizen)
            .into_iter()
            .collect::<HashMap<_, _>>()
    };

    {
        let world = fixture.world_mut();
        insert_test_walker_state(
            world,
            citizen,
            Vec2::X,
            std::f32::consts::FRAC_PI_2,
            crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Moving,
            std::f32::consts::FRAC_PI_2,
            1.0,
        );
        world.entity_mut(citizen).insert(
            crate::gameplay::presentation::runtime::animation::CitizenAnimationState {
                activity:
                    crate::gameplay::presentation::runtime::animation::CitizenAnimationIntent::Walk,
                activity_phase: 0.0,
                carry_blend: 0.0,
                work_blend: 0.0,
                death_blend: 0.0,
            },
        );
        crate::gameplay::presentation::runtime::run_all_presentation_sync(world);
    }

    let world = fixture.world_mut();
    let animation_state = world
        .get::<crate::gameplay::presentation::runtime::animation::WalkerAnimationState>(citizen)
        .copied()
        .unwrap();

    assert_eq!(animation_state.facing, Vec2::X);
    assert_eq!(
        animation_state.locomotion,
        crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Moving
    );
    assert!(animation_state.root_yaw.abs() > 0.0);
    assert!(animation_state.locomotion_blend > 0.0);

    let current_root = *world.get::<Transform>(citizen).unwrap();
    let current_piece_transforms = landmark_visual_piece_transforms(world, citizen)
        .into_iter()
        .collect::<HashMap<_, _>>();
    let initial_left_arm = initial_piece_transforms["Citizen LeftArm"];
    let initial_left_leg = initial_piece_transforms["Citizen LeftLeg"];
    let current_left_arm = current_piece_transforms["Citizen LeftArm"];
    let current_left_leg = current_piece_transforms["Citizen LeftLeg"];
    let current_right_leg = current_piece_transforms["Citizen RightLeg"];
    let initial_ground_contact = initial_piece_transforms["Citizen GroundContact"];
    let current_ground_contact = current_piece_transforms["Citizen GroundContact"];

    assert_ne!(current_root.rotation, initial_root.rotation);
    assert!(current_root.scale.x > initial_root.scale.x);
    assert_ne!(current_left_arm.rotation, initial_left_arm.rotation);
    assert_ne!(current_left_leg.rotation, initial_left_leg.rotation);
    assert_ne!(current_left_leg.rotation, current_right_leg.rotation);
    assert!(current_ground_contact.scale.x > initial_ground_contact.scale.x);
    assert!(current_ground_contact.scale.z > initial_ground_contact.scale.z);
    assert_citizen_visual_matches_shared_spec(world, citizen);
}

#[test]
fn bootstrapped_citizens_drop_step_motion_when_recent_locomotion_stops() {
    let mut fixture = VisualGameplayFixture::new();
    fixture.run_update_step();

    let citizen = fixture.first_citizen();

    {
        let world = fixture.world_mut();
        insert_test_walker_state(
            world,
            citizen,
            Vec2::X,
            std::f32::consts::FRAC_PI_2,
            crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Moving,
            std::f32::consts::FRAC_PI_2,
            1.0,
        );
        world.entity_mut(citizen).insert(
            crate::gameplay::presentation::runtime::animation::CitizenAnimationState {
                activity:
                    crate::gameplay::presentation::runtime::animation::CitizenAnimationIntent::Walk,
                activity_phase: 0.0,
                carry_blend: 0.0,
                work_blend: 0.0,
                death_blend: 0.0,
            },
        );
        crate::gameplay::presentation::runtime::run_all_presentation_sync(world);
    }

    let moving_piece_transforms = {
        let world = fixture.world_mut();
        landmark_visual_piece_transforms(world, citizen)
            .into_iter()
            .collect::<HashMap<_, _>>()
    };

    {
        let world = fixture.world_mut();
        insert_test_walker_state(
            world,
            citizen,
            Vec2::X,
            std::f32::consts::FRAC_PI_2,
            crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Idle,
            std::f32::consts::FRAC_PI_2,
            0.0,
        );
        world.entity_mut(citizen).insert(
            crate::gameplay::presentation::runtime::animation::CitizenAnimationState {
                activity:
                    crate::gameplay::presentation::runtime::animation::CitizenAnimationIntent::Idle,
                activity_phase: 0.0,
                carry_blend: 0.0,
                work_blend: 0.0,
                death_blend: 0.0,
            },
        );
        crate::gameplay::presentation::runtime::run_all_presentation_sync(world);
    }

    let world = fixture.world_mut();
    let animation_state = world
        .get::<crate::gameplay::presentation::runtime::animation::WalkerAnimationState>(citizen)
        .copied()
        .unwrap();
    let stopped_piece_transforms = landmark_visual_piece_transforms(world, citizen)
        .into_iter()
        .collect::<HashMap<_, _>>();
    let moving_ground_contact = moving_piece_transforms["Citizen GroundContact"];
    let stopped_ground_contact = stopped_piece_transforms["Citizen GroundContact"];

    assert_eq!(
        animation_state.locomotion,
        crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Idle
    );
    assert!(animation_state.locomotion_blend.abs() <= f32::EPSILON);
    assert!(stopped_ground_contact.scale.x < moving_ground_contact.scale.x);
    assert!(stopped_ground_contact.scale.z < moving_ground_contact.scale.z);
    assert_citizen_visual_matches_shared_spec(world, citizen);
}

#[test]
fn bootstrapped_citizens_keep_residual_carry_bias_planted_after_stopping() {
    let mut fixture = VisualGameplayFixture::new();
    let citizen = fixture.first_citizen();

    {
        let world = fixture.world_mut();
        insert_test_walker_state(
            world,
            citizen,
            Vec2::X,
            std::f32::consts::FRAC_PI_2,
            crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Idle,
            std::f32::consts::FRAC_PI_2,
            0.0,
        );
        world.entity_mut(citizen).insert(
            crate::gameplay::presentation::runtime::animation::CitizenAnimationState {
                activity:
                    crate::gameplay::presentation::runtime::animation::CitizenAnimationIntent::Idle,
                activity_phase: 0.0,
                carry_blend: 0.6,
                work_blend: 0.0,
                death_blend: 0.0,
            },
        );
        crate::gameplay::presentation::runtime::run_all_presentation_sync(world);
    }

    let world = fixture.world_mut();
    let piece_transforms = landmark_visual_piece_transforms(world, citizen)
        .into_iter()
        .collect::<HashMap<_, _>>();
    let left_leg = piece_transforms["Citizen LeftLeg"];
    let right_leg = piece_transforms["Citizen RightLeg"];
    let (left_pitch, _left_yaw, _left_roll) = left_leg.rotation.to_euler(EulerRot::XYZ);
    let (right_pitch, _right_yaw, _right_roll) = right_leg.rotation.to_euler(EulerRot::XYZ);

    assert!((left_pitch - right_pitch).abs() < 0.05);
    assert_citizen_visual_matches_shared_spec(world, citizen);
}

#[test]
fn bootstrapped_wildlife_receive_species_specific_placeholder_visuals() {
    let mut fixture = VisualGameplayFixture::new();
    let deer = fixture.wildlife_of_species(WildlifeSpeciesId::from_authored_key("deer"));
    let pig = fixture.wildlife_of_species(WildlifeSpeciesId::from_authored_key("wild_pig"));
    let world = fixture.world_mut();

    assert_wildlife_visual_matches_shared_spec(world, deer);
    assert_wildlife_visual_matches_shared_spec(world, pig);
    assert_landmark_visual_piece_labels(
        world,
        deer,
        &[
            "Wildlife GroundContact",
            "Wildlife Neck",
            "Wildlife Head",
            "Wildlife LeftFrontLeg",
            "Wildlife RightFrontLeg",
            "Wildlife LeftRearLeg",
            "Wildlife RightRearLeg",
            "Wildlife Tail",
            "Wildlife LeftAntler",
            "Wildlife RightAntler",
        ],
    );
    assert_landmark_visual_piece_labels(
        world,
        pig,
        &[
            "Wildlife GroundContact",
            "Wildlife Head",
            "Wildlife Snout",
            "Wildlife LeftEar",
            "Wildlife RightEar",
            "Wildlife BackRidge",
            "Wildlife LeftFrontLeg",
            "Wildlife RightFrontLeg",
            "Wildlife LeftRearLeg",
            "Wildlife RightRearLeg",
            "Wildlife Tail",
        ],
    );
}

#[test]
fn bootstrapped_wildlife_turn_and_pose_from_recent_locomotion() {
    let mut fixture = VisualGameplayFixture::new();
    fixture.run_update_step();
    let deer = fixture.wildlife_of_species(WildlifeSpeciesId::from_authored_key("deer"));
    let initial_root = {
        let world = fixture.world_mut();
        *world.get::<Transform>(deer).unwrap()
    };

    {
        let world = fixture.world_mut();
        insert_test_walker_state(
            world,
            deer,
            Vec2::X,
            std::f32::consts::FRAC_PI_2,
            crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Moving,
            std::f32::consts::FRAC_PI_2,
            1.0,
        );
        crate::gameplay::presentation::runtime::run_all_presentation_sync(world);
    }

    let world = fixture.world_mut();
    let walker_state = world
        .get::<crate::gameplay::presentation::runtime::animation::WalkerAnimationState>(deer)
        .copied()
        .unwrap();
    let current_root = *world.get::<Transform>(deer).unwrap();
    let piece_transforms = landmark_visual_piece_transforms(world, deer)
        .into_iter()
        .collect::<HashMap<_, _>>();
    let head = piece_transforms["Wildlife Head"];
    let left_front_leg = piece_transforms["Wildlife LeftFrontLeg"];
    let right_front_leg = piece_transforms["Wildlife RightFrontLeg"];
    let head_delta = head.translation - current_root.translation;
    let actual_forward = Vec2::new(head_delta.x, head_delta.z).normalize();

    assert_eq!(walker_state.facing, Vec2::X);
    assert_eq!(
        walker_state.locomotion,
        crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Moving
    );
    assert_ne!(current_root.rotation, initial_root.rotation);
    assert_ne!(left_front_leg.rotation, right_front_leg.rotation);
    assert!(actual_forward.distance(Vec2::X) < 0.0001);
    assert_wildlife_visual_matches_shared_spec(world, deer);
}

#[test]
fn bootstrapped_wildlife_keep_last_facing_when_locomotion_stops() {
    let mut fixture = VisualGameplayFixture::new();
    let deer = fixture.wildlife_of_species(WildlifeSpeciesId::from_authored_key("deer"));

    {
        let world = fixture.world_mut();
        insert_test_walker_state(
            world,
            deer,
            Vec2::X,
            std::f32::consts::FRAC_PI_2,
            crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Idle,
            std::f32::consts::FRAC_PI_2,
            0.0,
        );
        crate::gameplay::presentation::runtime::run_all_presentation_sync(world);
    }

    let world = fixture.world_mut();
    let walker_state = world
        .get::<crate::gameplay::presentation::runtime::animation::WalkerAnimationState>(deer)
        .copied()
        .unwrap();
    let root = *world.get::<Transform>(deer).unwrap();
    let piece_transforms = landmark_visual_piece_transforms(world, deer)
        .into_iter()
        .collect::<HashMap<_, _>>();
    let head = piece_transforms["Wildlife Head"];
    let head_delta = head.translation - root.translation;
    let actual_forward = Vec2::new(head_delta.x, head_delta.z).normalize();
    let expected_forward = Vec2::new(walker_state.root_yaw.sin(), walker_state.root_yaw.cos());

    assert_eq!(
        walker_state.locomotion,
        crate::gameplay::presentation::runtime::animation::WalkerLocomotionState::Idle
    );
    assert!(actual_forward.distance(expected_forward) < 0.0001);
    assert_wildlife_visual_matches_shared_spec(world, deer);
}

#[test]
fn bootstrapped_world_presentation_entities_all_emit_visual_output_immediately() {
    let mut app = bootstrapped_visual_gameplay_app();
    let world = app.world_mut();
    let piece_counts = {
        let mut counts = HashMap::new();
        let mut query = world.query::<&LandmarkVisualPiece>();
        for piece in query.iter(world) {
            *counts.entry(piece.owner).or_insert(0) += 1;
        }
        counts
    };
    let citizens_and_wildlife = world
        .query_filtered::<Entity, Or<(With<Citizen>, With<Wildlife>)>>()
        .iter(world)
        .collect::<Vec<_>>();
    let buildings_and_resources = world
        .query_filtered::<Entity, Or<(
            With<Building>,
            With<StarterStash>,
            With<ConstructionSite>,
            With<ResourceNode>,
        )>>()
        .iter(world)
        .collect::<Vec<_>>();
    let jobs = world
        .query_filtered::<Entity, With<crate::gameplay::settlement::SettlementJob>>()
        .iter(world)
        .collect::<Vec<_>>();

    assert!(!citizens_and_wildlife.is_empty());

    for entity in citizens_and_wildlife {
        let entity_ref = world.entity(entity);
        assert_eq!(entity_ref.get::<Visibility>(), Some(&Visibility::Visible));
        assert!(entity_ref.contains::<Transform>());
        assert!(entity_ref.contains::<Mesh3d>());
        assert!(entity_ref.contains::<MeshMaterial3d<StandardMaterial>>());
        assert!(piece_counts.contains_key(&entity));
    }

    for entity in buildings_and_resources {
        let entity_ref = world.entity(entity);
        assert_eq!(entity_ref.get::<Visibility>(), Some(&Visibility::Visible));
        assert!(entity_ref.contains::<Transform>());
        assert!(piece_counts.get(&entity).copied().unwrap_or_default() > 0);
    }

    for entity in jobs {
        let entity_ref = world.entity(entity);
        let visibility = entity_ref.get::<Visibility>().copied();
        assert!(visibility.is_some());
        if visibility == Some(Visibility::Visible) {
            assert!(entity_ref.contains::<Transform>());
            assert!(entity_ref.contains::<Mesh3d>());
            assert!(entity_ref.contains::<MeshMaterial3d<StandardMaterial>>());
        }
    }
}

#[test]
fn bootstrapped_routine_jobs_render_open_markers_immediately() {
    let mut app = bootstrapped_visual_gameplay_app();
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    run_update_step_with_runtime_invariants(&mut app);
    let world = app.world_mut();
    let assets = world.resource::<PlaceholderAssets>().clone();
    let mut query = world.query_filtered::<(
        &JobLifecycle,
        &Visibility,
        &MeshMaterial3d<StandardMaterial>,
    ), With<crate::gameplay::settlement::SettlementJob>>();
    let routine_jobs = query
        .iter(world)
        .filter(|(lifecycle, _visibility, _material)| {
            !matches!(
                lifecycle,
                JobLifecycle::Blocked | JobLifecycle::Suspended | JobLifecycle::Completed
            )
        })
        .map(|(lifecycle, visibility, material)| (*lifecycle, *visibility, material.0.clone()))
        .collect::<Vec<_>>();

    assert!(!routine_jobs.is_empty());
    assert!(
        routine_jobs
            .iter()
            .all(|(_, visibility, _)| *visibility == Visibility::Visible)
    );
    assert!(
        routine_jobs
            .iter()
            .filter(|(lifecycle, _, _)| *lifecycle == JobLifecycle::Open)
            .all(|(_, _, material)| *material == assets.job_open_material)
    );
}

#[test]
fn claimed_routine_job_markers_match_inspection_worker_assignment() {
    let mut app = bootstrapped_visual_gameplay_app();
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    run_update_step_with_runtime_invariants(&mut app);
    let (assets, claimed_job, worker_name) = {
        let world = app.world_mut();
        let assets = world.resource::<PlaceholderAssets>().clone();
        let claimed_job = world
            .query_filtered::<
                (Entity, &JobLifecycle),
                With<crate::gameplay::settlement::SettlementJob>,
            >()
            .iter(world)
            .find_map(|(entity, lifecycle)| (*lifecycle == JobLifecycle::Open).then_some(entity))
            .unwrap();
        let settlement = world
            .get::<BelongsToSettlement>(claimed_job)
            .expect("job should belong to a settlement")
            .settlement();
        let worker = world
            .query_filtered::<(Entity, &BelongsToSettlement), With<Citizen>>()
            .iter(world)
            .find_map(|(entity, belongs_to)| {
                (belongs_to.settlement() == settlement).then_some(entity)
            })
            .expect("claimed job marker test should have a worker in the same settlement");
        let worker_name = world
            .get::<Name>(worker)
            .map(|name| name.to_string())
            .expect("claimed job marker test worker should have a name");
        world
            .entity_mut(claimed_job)
            .insert((JobLifecycle::Claimed, ClaimedByWorker(worker)));
        world.resource_mut::<UiState>().selected_entity = Some(claimed_job);
        (assets, claimed_job, worker_name)
    };

    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert_eq!(
        world.get::<Visibility>(claimed_job),
        Some(&Visibility::Visible)
    );
    assert_eq!(
        world
            .get::<MeshMaterial3d<StandardMaterial>>(claimed_job)
            .map(|material| material.0.clone()),
        Some(assets.job_claimed_material.clone())
    );

    let mut query = world.query_filtered::<(
        &JobLifecycle,
        &Visibility,
        &MeshMaterial3d<StandardMaterial>,
    ), With<crate::gameplay::settlement::SettlementJob>>();
    let open_job_materials = query
        .iter(world)
        .filter(|(lifecycle, visibility, _material)| {
            **lifecycle == JobLifecycle::Open && *visibility == Visibility::Visible
        })
        .map(|(_lifecycle, _visibility, material)| material.0.clone())
        .collect::<Vec<_>>();

    assert!(
        open_job_materials
            .iter()
            .all(|material| *material == assets.job_open_material)
    );
    assert!(
        super::super::inspection::inspection_panel_texts(world)
            .iter()
            .any(|line| line == &format!("Assigned Worker: {worker_name}"))
    );
}

#[test]
fn landmark_visual_helpers_despawn_with_their_owner_under_strict_handler() {
    let mut app = bootstrapped_visual_gameplay_app();
    let (hut, piece_entities) = {
        let world = app.world_mut();
        let hut = world
            .query::<(Entity, &Building)>()
            .iter(world)
            .find_map(|(entity, building)| {
                (*building.content_id() == building_content_id("hut")).then_some(entity)
            })
            .unwrap();
        let piece_entities = world
            .query::<(Entity, &LandmarkVisualPiece)>()
            .iter(world)
            .filter_map(|(entity, piece)| (piece.owner == hut).then_some(entity))
            .collect::<Vec<_>>();
        (hut, piece_entities)
    };

    assert!(!piece_entities.is_empty());

    app.world_mut().despawn(hut);

    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    assert!(world.get_entity(hut).is_err());
    assert!(
        piece_entities
            .iter()
            .all(|entity| world.get_entity(*entity).is_err())
    );
    assert!(
        world
            .query::<&LandmarkVisualPiece>()
            .iter(world)
            .all(|piece| piece.owner != hut)
    );
}

#[test]
fn bootstrapped_landmark_visual_helpers_are_children_of_their_owner_entities() {
    let mut app = bootstrapped_visual_gameplay_app();
    let world = app.world_mut();
    let pieces = world
        .query::<(&LandmarkVisualPiece, &ChildOf)>()
        .iter(world)
        .map(|(piece, parent)| (*piece, parent.parent()))
        .collect::<Vec<_>>();

    assert!(!pieces.is_empty());
    assert!(pieces.iter().all(|(piece, parent)| piece.owner == *parent));
}

#[test]
fn bootstrapped_forest_readability_comes_from_timber_tree_resource_nodes() {
    let mut app = bootstrapped_visual_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let terrain_pieces = world
        .query::<(&LandmarkVisualPiece, &Name)>()
        .iter(world)
        .filter(|(_piece, name)| name.starts_with("TerrainFeature"))
        .map(|(_piece, name)| name.to_string())
        .collect::<Vec<_>>();
    let timber_trees = world
        .query_filtered::<(Entity, &ResourceNodeKind), With<ResourceNode>>()
        .iter(world)
        .filter_map(|(entity, kind)| (*kind == node_kinds::TIMBER_TREE).then_some(entity))
        .collect::<Vec<_>>();

    assert!(
        terrain_pieces
            .iter()
            .all(|name| !name.contains("ForestCluster"))
    );
    assert!(terrain_pieces.iter().all(|name| matches!(
        name.as_str(),
        "TerrainFeature StoneClusterPrimary" | "TerrainFeature StoneClusterSecondary"
    )));
    assert!(!timber_trees.is_empty());
    for timber_tree in timber_trees {
        assert_resource_node_visual_matches_shared_spec(world, timber_tree);
    }
}

#[test]
fn sandbox_apple_tree_visual_matches_the_multi_facet_placeholder_spec() {
    let mut fixture = VisualGameplayFixture::with_authored_start(scenario_ids::SANDBOX);
    let world = fixture.world_mut();
    let node_catalog = world.resource::<NodeCatalog>().clone();
    let apple_trees = world
        .query::<(Entity, &ResourceNodeKind, &GridPosition)>()
        .iter(world)
        .filter_map(|(entity, kind, position)| {
            (kind.definition(&node_catalog).presentation_family()
                == test_node_presentation_family("apple_tree"))
            .then_some((entity, *position))
        })
        .collect::<Vec<_>>();

    assert_eq!(apple_trees.len(), 1);
    assert_eq!(apple_trees[0].1, GridPosition::new(30, 16));
    assert_resource_node_visual_matches_shared_spec(world, apple_trees[0].0);
}

#[test]
fn stockless_stump_and_sapling_entities_render_live_placeholder_visuals() {
    let mut fixture = VisualGameplayFixture::new();
    fixture.run_update_step();
    let (stump, sapling) = {
        let world = fixture.world_mut();
        let stump = world
            .spawn((
                crate::gameplay::world::ResourceNodeRootBundle::new(
                    GridPosition::new(22, 18),
                    node_kinds::TIMBER_TREE,
                ),
                crate::gameplay::world::ForestLifecycleStage::Stump,
            ))
            .id();
        let sapling = world
            .spawn((
                crate::gameplay::world::ResourceNodeRootBundle::new(
                    GridPosition::new(24, 18),
                    node_kinds::TIMBER_TREE,
                ),
                crate::gameplay::world::ForestLifecycleStage::Sapling,
            ))
            .id();
        (stump, sapling)
    };

    fixture.run_update_step();

    let world = fixture.world_mut();
    assert_resource_node_visual_matches_shared_spec(world, stump);
    assert_resource_node_visual_matches_shared_spec(world, sapling);
    let stump_labels = landmark_visual_piece_labels(world, stump);
    let sapling_labels = landmark_visual_piece_labels(world, sapling);
    assert!(
        stump_labels
            .iter()
            .any(|label| label == "ResourceNode CutFace")
    );
    assert!(
        sapling_labels
            .iter()
            .any(|label| label == "ResourceNode LeafTop")
    );
}

#[test]
fn clearing_and_terrain_roots_stay_hidden_when_the_surface_mesh_is_active() {
    let mut app = bootstrapped_visual_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let clearings = world
        .query_filtered::<(&Visibility, Option<&Mesh3d>), With<StarterClearing>>()
        .iter(world)
        .collect::<Vec<_>>();
    assert_eq!(clearings.len(), 1);
    assert!(
        clearings
            .iter()
            .all(|(visibility, mesh)| **visibility == Visibility::Hidden && mesh.is_none())
    );

    let terrain = world
        .query::<(&TerrainKind, &Visibility, Option<&Mesh3d>)>()
        .iter(world)
        .collect::<Vec<_>>();
    assert!(
        terrain.iter().all(|(_kind, visibility, mesh)| {
            *visibility == Visibility::Hidden && mesh.is_none()
        })
    );
}

#[test]
fn boundary_terrain_visuals_are_hidden_to_keep_the_opening_frame_clear() {
    let mut app = bootstrapped_visual_gameplay_app();
    let world = app.world_mut();
    let boundary = TerrainRegistry::shared().boundary();
    let boundaries = world
        .query::<(&TerrainKind, Option<&Mesh3d>, Option<&Visibility>)>()
        .iter(world)
        .filter_map(|(kind, mesh, visibility)| {
            (*kind == boundary).then_some((mesh.is_none(), visibility.copied()))
        })
        .collect::<Vec<_>>();

    assert_eq!(boundaries.len(), 4);
    assert!(boundaries.iter().all(|(mesh_missing, _)| *mesh_missing));
}
