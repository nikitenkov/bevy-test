use super::{
    PlaceholderAssets, PlaceholderConfigs, PlaceholderVisualRequest, PlaceholderVisualResolver,
    PlaceholderVisualSpec, initialize_placeholder_assets, placeholder_visual_spec,
};
use crate::gameplay::construction::prelude::ConstructionCatalog;
use crate::prelude::*;

pub fn assert_has_piece(spec: &PlaceholderVisualSpec, label: &str) {
    assert!(
        spec.pieces.iter().any(|piece| piece.label == label),
        "expected a piece labeled `{label}` but found: {:?}",
        spec.pieces
            .iter()
            .map(|piece| piece.label.as_ref())
            .collect::<Vec<_>>()
    );
}

pub fn placeholder_test_world(include_images: bool) -> World {
    let mut world = World::new();
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    world.insert_resource(Assets::<Mesh>::default());
    world.insert_resource(Assets::<StandardMaterial>::default());
    let placeholder_configs = {
        let construction_catalog = world.resource::<ConstructionCatalog>();
        PlaceholderConfigs::load_from_assets(construction_catalog)
            .expect("test worlds should load validated placeholder configs")
    };
    world.insert_resource(placeholder_configs);
    if include_images {
        world.insert_resource(Assets::<Image>::default());
    }

    if include_images {
        let mut system_state = SystemState::<(
            Commands,
            ResMut<Assets<Mesh>>,
            ResMut<Assets<StandardMaterial>>,
            ResMut<Assets<Image>>,
            Res<PlaceholderConfigs>,
            Option<Res<PlaceholderAssets>>,
        )>::new(&mut world);
        {
            let (mut commands, meshes, materials, images, configs, existing) =
                system_state.get_mut(&mut world);
            initialize_placeholder_assets(
                commands.reborrow(),
                Some(meshes),
                Some(materials),
                Some(images),
                Some(configs),
                existing,
            );
        }
        system_state.apply(&mut world);
    } else {
        let mut system_state = SystemState::<(
            Commands,
            ResMut<Assets<Mesh>>,
            ResMut<Assets<StandardMaterial>>,
            Res<PlaceholderConfigs>,
            Option<Res<PlaceholderAssets>>,
        )>::new(&mut world);
        {
            let (mut commands, meshes, materials, configs, existing) =
                system_state.get_mut(&mut world);
            initialize_placeholder_assets(
                commands.reborrow(),
                Some(meshes),
                Some(materials),
                None,
                Some(configs),
                existing,
            );
        }
        system_state.apply(&mut world);
    }

    world
}

pub fn placeholder_spec_for_test<Request: PlaceholderVisualRequest>(
    request: Request,
) -> (World, PlaceholderVisualSpec) {
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    placeholder_spec_for_test_with_catalog(request, &construction_catalog)
}

pub fn placeholder_spec_for_test_with_catalog<Request: PlaceholderVisualRequest>(
    request: Request,
    construction_catalog: &ConstructionCatalog,
) -> (World, PlaceholderVisualSpec) {
    let world = placeholder_test_world(false);
    let spec = {
        let assets = world.resource::<PlaceholderAssets>();
        let configs = world.resource::<super::configs::PlaceholderConfigs>();
        let resource_catalog = world.resource::<crate::gameplay::economy::ResourceCatalog>();
        let node_catalog = world.resource::<crate::gameplay::economy::NodeCatalog>();
        let presentation_registry =
            world.resource::<crate::gameplay::catalog::ResourceNodePresentationRegistry>();
        let wildlife_registry = world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let resolver = PlaceholderVisualResolver::new(
            construction_catalog,
            assets,
            configs,
            resource_catalog,
            node_catalog,
            presentation_registry,
            wildlife_registry,
        );
        placeholder_visual_spec(&request, &resolver).expect("placeholder request should resolve")
    };
    (world, spec)
}
