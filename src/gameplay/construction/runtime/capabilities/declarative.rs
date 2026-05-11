use std::marker::PhantomData;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::super::super::catalog::{
    AuthoredBuildingCapabilityAsset, BuildingCapability, BuildingCapabilityId,
    BuildingCapabilityView, TypedBuildingCapabilityId,
};
use super::super::*;
use super::contract::{
    AuthoredCapabilityParseContext, BuildingCapabilityHandler, BuildingDefinitionMaterialization,
};
use super::errors::ConstructionCapabilityRuntimeError;
use super::validation::{
    reject_unexpected_authored_capability_payload, required_authored_capability_payload,
};
use crate::gameplay::construction::components::RestQuality;

pub const BUILTIN_BUILDING_CAPABILITY_REGISTRATION_ASSET_PATH: &str =
    "data/construction/capabilities.ron";

pub const ENTERABLE_CAPABILITY_ID: &str = "enterable";
pub const SHELTER_CAPABILITY_ID: &str = "shelter";
pub const REST_QUALITY_CAPABILITY_ID: &str = "rest_quality";
pub const REST_SPOTS_CAPABILITY_ID: &str = "rest_spots";

pub fn enterable_capability_id() -> BuildingCapabilityId {
    BuildingCapabilityId::from(ENTERABLE_CAPABILITY_ID)
}

pub fn shelter_capability_id() -> TypedBuildingCapabilityId<ShelterCapacity> {
    TypedBuildingCapabilityId::new(SHELTER_CAPABILITY_ID)
}

pub fn rest_quality_capability_id() -> TypedBuildingCapabilityId<RestQuality> {
    TypedBuildingCapabilityId::new(REST_QUALITY_CAPABILITY_ID)
}

pub fn rest_spots_capability_id()
-> TypedBuildingCapabilityId<crate::gameplay::construction::components::RestSpotDefinitions> {
    TypedBuildingCapabilityId::new(REST_SPOTS_CAPABILITY_ID)
}

pub const CUSTOM_PUBLIC_STORAGE_HANDLER: &str = "public_storage";
pub const CUSTOM_WORKSTATION_HANDLER: &str = "workstation";

static DEFAULT_BUILTIN_BUILDING_CAPABILITY_HANDLER_CATALOG: OnceLock<
    BuiltinBuildingCapabilityHandlerCatalog,
> = OnceLock::new();

#[derive(Debug, Clone, Deserialize)]
struct BuiltinBuildingCapabilityHandlerAsset {
    capabilities: Vec<AuthoredBuiltinBuildingCapabilityHandlerAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct AuthoredBuiltinBuildingCapabilityHandlerAsset {
    id: String,
    registration: AuthoredBuiltinBuildingCapabilityHandlerRegistrationAsset,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum AuthoredBuiltinBuildingCapabilityHandlerRegistrationAsset {
    DeclarativeMarker {
        component: String,
    },
    DeclarativeDataCopy {
        authored_payload: String,
        component: String,
    },
    Custom {
        handler: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BuiltinBuildingCapabilityHandlerCatalogLoadError {
    #[error("failed to read built-in building capability registrations at {path}: {message}")]
    ReadFailed { path: Box<str>, message: Box<str> },
    #[error("failed to parse built-in building capability registrations at {path}: {message}")]
    ParseFailed { path: Box<str>, message: Box<str> },
    #[error("duplicate built-in building capability registration `{id}`")]
    DuplicateId { id: Box<str> },
    #[error("invalid built-in building capability registration for `{id}`: {reason}")]
    InvalidDefinition { id: Box<str>, reason: Box<str> },
}

#[derive(Debug, Clone)]
pub struct BuiltinBuildingCapabilityHandlerCatalog {
    definitions: Box<[BuiltinBuildingCapabilityHandlerDefinition]>,
}

impl BuiltinBuildingCapabilityHandlerCatalog {
    pub fn load_from_assets() -> Result<Self, BuiltinBuildingCapabilityHandlerCatalogLoadError> {
        let resolved_path = crate::gameplay::construction::assets::authored_asset_path(
            BUILTIN_BUILDING_CAPABILITY_REGISTRATION_ASSET_PATH,
        );
        let bytes = std::fs::read(&resolved_path).map_err(|error| {
            BuiltinBuildingCapabilityHandlerCatalogLoadError::ReadFailed {
                path: resolved_path.display().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            }
        })?;
        parse_builtin_building_capability_handler_asset_bytes(
            &bytes,
            &resolved_path.display().to_string(),
        )
    }

    fn from_asset(
        asset: BuiltinBuildingCapabilityHandlerAsset,
    ) -> Result<Self, BuiltinBuildingCapabilityHandlerCatalogLoadError> {
        let mut seen_ids = HashSet::with_capacity(asset.capabilities.len());
        let mut definitions = Vec::with_capacity(asset.capabilities.len());
        for authored in asset.capabilities {
            let capability_id = authored.id.trim();
            if capability_id.is_empty() {
                return Err(invalid_builtin_building_capability_registration(
                    authored.id,
                    "id must not be empty",
                ));
            }
            if !seen_ids.insert(capability_id.to_string()) {
                return Err(
                    BuiltinBuildingCapabilityHandlerCatalogLoadError::DuplicateId {
                        id: capability_id.to_string().into_boxed_str(),
                    },
                );
            }

            let definition = BuiltinBuildingCapabilityHandlerDefinition {
                capability_id: BuildingCapabilityId::from(capability_id),
                registration: validate_builtin_building_capability_registration(
                    capability_id,
                    authored.registration,
                )?,
            };
            validate_registered_handler_definition(&definition)?;
            definitions.push(definition);
        }

        Ok(Self {
            definitions: definitions.into_boxed_slice(),
        })
    }

    pub fn definitions(&self) -> impl Iterator<Item = &BuiltinBuildingCapabilityHandlerDefinition> {
        self.definitions.iter()
    }
}

#[derive(Debug, Clone)]
pub struct BuiltinBuildingCapabilityHandlerDefinition {
    capability_id: BuildingCapabilityId,
    registration: BuiltinBuildingCapabilityHandlerRegistration,
}

impl BuiltinBuildingCapabilityHandlerDefinition {
    pub fn capability_id(&self) -> &BuildingCapabilityId {
        &self.capability_id
    }

    pub fn registration(&self) -> &BuiltinBuildingCapabilityHandlerRegistration {
        &self.registration
    }
}

#[derive(Debug, Clone)]
pub enum BuiltinBuildingCapabilityHandlerRegistration {
    DeclarativeMarker {
        component: Box<str>,
    },
    DeclarativeDataCopy {
        authored_payload: Box<str>,
        component: Box<str>,
    },
    Custom {
        handler: Box<str>,
    },
}

pub fn default_builtin_building_capability_handler_catalog()
-> &'static BuiltinBuildingCapabilityHandlerCatalog {
    DEFAULT_BUILTIN_BUILDING_CAPABILITY_HANDLER_CATALOG.get_or_init(|| {
        BuiltinBuildingCapabilityHandlerCatalog::load_from_assets().unwrap_or_else(|error| {
            panic!(
                "built-in building capability registrations should load from authored assets: {error}"
            )
        })
    })
}

pub struct DeclarativeCapabilityHandler {
    capability_id: BuildingCapabilityId,
    adapter: Box<dyn DeclarativeCapabilityAdapter>,
}

impl DeclarativeCapabilityHandler {
    fn new(
        capability_id: BuildingCapabilityId,
        adapter: Box<dyn DeclarativeCapabilityAdapter>,
    ) -> Self {
        Self {
            capability_id,
            adapter,
        }
    }
}

impl BuildingCapabilityHandler for DeclarativeCapabilityHandler {
    fn capability_id(&self) -> BuildingCapabilityId {
        self.capability_id.clone()
    }

    fn parse_authored(
        &self,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
        self.adapter
            .parse_authored(&self.capability_id, context, authored)
    }

    fn materialize_on_building(
        &self,
        entity_commands: &mut EntityCommands,
        _materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        self.adapter
            .materialize_on_building(&self.capability_id, entity_commands, capability)
    }

    fn clear_components(&self, entity_commands: &mut EntityCommands) {
        self.adapter.clear_components(entity_commands);
    }

    fn clear_from_building(&self, entity_commands: &mut EntityCommands) {
        self.clear_components(entity_commands);
    }

    fn clear_from_site(&self, entity_commands: &mut EntityCommands) {
        self.clear_components(entity_commands);
    }
}

pub struct DeclarativeComponentRegistry {
    markers:
        HashMap<Box<str>, Box<dyn Fn() -> Box<dyn DeclarativeCapabilityAdapter> + Send + Sync>>,
    data_copies: HashMap<
        (Box<str>, Box<str>),
        Box<dyn Fn() -> Box<dyn DeclarativeCapabilityAdapter> + Send + Sync>,
    >,
}

impl DeclarativeComponentRegistry {
    pub fn new() -> Self {
        Self {
            markers: HashMap::new(),
            data_copies: HashMap::new(),
        }
    }

    pub fn with_builtin_adapters() -> Self {
        let mut registry = Self::new();
        registry.register_marker_component::<Enterable>("enterable");
        registry.register_data_copy_component::<ShelterCapacity>("shelter", "shelter_capacity");
        // Rest quality remains authored/catalog-backed for AI planning without touching live
        // building entities, which keeps existing presentation-driven test scenarios stable.
        registry.register_catalog_only_data_copy_component::<RestQuality>(
            "rest_quality",
            "rest_quality",
        );
        registry.register_data_copy_component::<crate::gameplay::construction::components::RestSpotDefinitions>(
            "rest_spots",
            "rest_spots",
        );
        registry
    }

    pub fn register_marker_component<T>(&mut self, component: impl Into<Box<str>>)
    where
        T: Component + Default + Send + Sync + 'static,
    {
        self.register_marker(component, || {
            Box::new(MarkerCapabilityAdapter::<T>::default())
        });
    }

    pub fn register_data_copy_component<T>(
        &mut self,
        authored_payload: impl Into<Box<str>>,
        component: impl Into<Box<str>>,
    ) where
        T: Component + DeserializeOwned + Clone + Send + Sync + 'static,
    {
        self.register_data_copy(authored_payload, component, || {
            Box::new(DirectDeserializeCapabilityAdapter::<T>::default())
        });
    }

    pub fn register_catalog_only_data_copy_component<T>(
        &mut self,
        authored_payload: impl Into<Box<str>>,
        component: impl Into<Box<str>>,
    ) where
        T: Component + DeserializeOwned + Clone + Send + Sync + 'static,
    {
        self.register_data_copy(authored_payload, component, || {
            Box::new(CatalogOnlyCapabilityAdapter::<T>::default())
        });
    }

    pub fn register_marker(
        &mut self,
        component: impl Into<Box<str>>,
        builder: impl Fn() -> Box<dyn DeclarativeCapabilityAdapter> + Send + Sync + 'static,
    ) {
        self.markers.insert(component.into(), Box::new(builder));
    }

    pub fn register_data_copy(
        &mut self,
        authored_payload: impl Into<Box<str>>,
        component: impl Into<Box<str>>,
        builder: impl Fn() -> Box<dyn DeclarativeCapabilityAdapter> + Send + Sync + 'static,
    ) {
        self.data_copies.insert(
            (authored_payload.into(), component.into()),
            Box::new(builder),
        );
    }

    pub fn build_marker_adapter(
        &self,
        component: &str,
        capability_id: &BuildingCapabilityId,
    ) -> Result<
        Box<dyn DeclarativeCapabilityAdapter>,
        BuiltinBuildingCapabilityHandlerCatalogLoadError,
    > {
        self.markers
            .get(component)
            .map(|builder| builder())
            .ok_or_else(|| {
                invalid_builtin_building_capability_registration(
                    capability_id.as_str(),
                    format!("unknown declarative marker component `{component}`"),
                )
            })
    }

    pub fn build_data_copy_adapter(
        &self,
        authored_payload: &str,
        component: &str,
        capability_id: &BuildingCapabilityId,
    ) -> Result<
        Box<dyn DeclarativeCapabilityAdapter>,
        BuiltinBuildingCapabilityHandlerCatalogLoadError,
    > {
        self.data_copies
            .get(&(authored_payload.into(), component.into()))
            .map(|builder| builder())
            .ok_or_else(|| {
                invalid_builtin_building_capability_registration(
                    capability_id.as_str(),
                    format!(
                        "unknown declarative data-copy registration payload `{authored_payload}` to component `{component}`"
                    ),
                )
            })
    }
}

pub fn build_declarative_capability_handler(
    registry: &DeclarativeComponentRegistry,
    definition: &BuiltinBuildingCapabilityHandlerDefinition,
) -> Result<DeclarativeCapabilityHandler, BuiltinBuildingCapabilityHandlerCatalogLoadError> {
    let capability_id = definition.capability_id.clone();
    match definition.registration() {
        BuiltinBuildingCapabilityHandlerRegistration::DeclarativeMarker { component } => {
            Ok(DeclarativeCapabilityHandler::new(
                capability_id,
                registry.build_marker_adapter(component.as_ref(), &definition.capability_id)?,
            ))
        }
        BuiltinBuildingCapabilityHandlerRegistration::DeclarativeDataCopy {
            authored_payload,
            component,
        } => Ok(DeclarativeCapabilityHandler::new(
            capability_id,
            registry.build_data_copy_adapter(
                authored_payload.as_ref(),
                component.as_ref(),
                &definition.capability_id,
            )?,
        )),
        BuiltinBuildingCapabilityHandlerRegistration::Custom { .. } => {
            Err(invalid_builtin_building_capability_registration(
                definition.capability_id.as_str(),
                "custom registrations do not build declarative handlers",
            ))
        }
    }
}

pub trait DeclarativeCapabilityAdapter: Send + Sync {
    fn parse_authored(
        &self,
        capability_id: &BuildingCapabilityId,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError>;

    fn materialize_on_building(
        &self,
        capability_id: &BuildingCapabilityId,
        entity_commands: &mut EntityCommands,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError>;

    fn clear_components(&self, entity_commands: &mut EntityCommands);
}

struct MarkerCapabilityAdapter<T> {
    marker: PhantomData<fn() -> T>,
}

impl<T> Default for MarkerCapabilityAdapter<T> {
    fn default() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<T> DeclarativeCapabilityAdapter for MarkerCapabilityAdapter<T>
where
    T: Component + Default + Send + Sync + 'static,
{
    fn parse_authored(
        &self,
        capability_id: &BuildingCapabilityId,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
        reject_unexpected_authored_capability_payload(context, authored)?;
        Ok(BuildingCapability::without_payload(capability_id.clone()))
    }

    fn materialize_on_building(
        &self,
        _capability_id: &BuildingCapabilityId,
        entity_commands: &mut EntityCommands,
        _capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        entity_commands.insert(T::default());
        Ok(())
    }

    fn clear_components(&self, entity_commands: &mut EntityCommands) {
        entity_commands.remove::<T>();
    }
}

struct DirectDeserializeCapabilityAdapter<T> {
    marker: PhantomData<fn() -> T>,
}

impl<T> Default for DirectDeserializeCapabilityAdapter<T> {
    fn default() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<T> DeclarativeCapabilityAdapter for DirectDeserializeCapabilityAdapter<T>
where
    T: Component + DeserializeOwned + Clone + Send + Sync + 'static,
{
    fn parse_authored(
        &self,
        capability_id: &BuildingCapabilityId,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
        let component: T = required_authored_capability_payload(context, authored)?;
        let payload = authored
            .payload
            .clone()
            .expect("validated payload should exist");
        Ok(BuildingCapability::with_payload(
            capability_id.clone(),
            payload,
            component,
        ))
    }

    fn materialize_on_building(
        &self,
        _capability_id: &BuildingCapabilityId,
        entity_commands: &mut EntityCommands,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        let component = capability.try_runtime_payload::<T>()?.clone();
        entity_commands.insert(component);
        Ok(())
    }

    fn clear_components(&self, entity_commands: &mut EntityCommands) {
        entity_commands.remove::<T>();
    }
}

struct CatalogOnlyCapabilityAdapter<T> {
    marker: PhantomData<fn() -> T>,
}

impl<T> Default for CatalogOnlyCapabilityAdapter<T> {
    fn default() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<T> DeclarativeCapabilityAdapter for CatalogOnlyCapabilityAdapter<T>
where
    T: Component + DeserializeOwned + Clone + Send + Sync + 'static,
{
    fn parse_authored(
        &self,
        capability_id: &BuildingCapabilityId,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
        let component: T = required_authored_capability_payload(context, authored)?;
        let payload = authored
            .payload
            .clone()
            .expect("validated payload should exist");
        Ok(BuildingCapability::with_payload(
            capability_id.clone(),
            payload,
            component,
        ))
    }

    fn materialize_on_building(
        &self,
        _capability_id: &BuildingCapabilityId,
        _entity_commands: &mut EntityCommands,
        _capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        Ok(())
    }

    fn clear_components(&self, entity_commands: &mut EntityCommands) {
        entity_commands.remove::<T>();
    }
}

fn parse_builtin_building_capability_handler_asset_bytes(
    bytes: &[u8],
    path: &str,
) -> Result<BuiltinBuildingCapabilityHandlerCatalog, BuiltinBuildingCapabilityHandlerCatalogLoadError>
{
    let asset = crate::gameplay::construction::assets::parse_authored_asset_bytes(bytes).map_err(
        |error| BuiltinBuildingCapabilityHandlerCatalogLoadError::ParseFailed {
            path: path.to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        },
    )?;
    BuiltinBuildingCapabilityHandlerCatalog::from_asset(asset)
}

fn invalid_builtin_building_capability_registration(
    id: impl Into<Box<str>>,
    reason: impl Into<Box<str>>,
) -> BuiltinBuildingCapabilityHandlerCatalogLoadError {
    BuiltinBuildingCapabilityHandlerCatalogLoadError::InvalidDefinition {
        id: id.into(),
        reason: reason.into(),
    }
}

fn validate_builtin_building_capability_registration(
    capability_id: &str,
    registration: AuthoredBuiltinBuildingCapabilityHandlerRegistrationAsset,
) -> Result<
    BuiltinBuildingCapabilityHandlerRegistration,
    BuiltinBuildingCapabilityHandlerCatalogLoadError,
> {
    match registration {
        AuthoredBuiltinBuildingCapabilityHandlerRegistrationAsset::DeclarativeMarker {
            component,
        } => {
            let component = component.trim();
            if component.is_empty() {
                return Err(invalid_builtin_building_capability_registration(
                    capability_id,
                    "declarative marker component must not be empty",
                ));
            }
            Ok(
                BuiltinBuildingCapabilityHandlerRegistration::DeclarativeMarker {
                    component: component.into(),
                },
            )
        }
        AuthoredBuiltinBuildingCapabilityHandlerRegistrationAsset::DeclarativeDataCopy {
            authored_payload,
            component,
        } => {
            let authored_payload = authored_payload.trim();
            if authored_payload.is_empty() {
                return Err(invalid_builtin_building_capability_registration(
                    capability_id,
                    "declarative data-copy authored_payload must not be empty",
                ));
            }
            let component = component.trim();
            if component.is_empty() {
                return Err(invalid_builtin_building_capability_registration(
                    capability_id,
                    "declarative data-copy component must not be empty",
                ));
            }
            Ok(
                BuiltinBuildingCapabilityHandlerRegistration::DeclarativeDataCopy {
                    authored_payload: authored_payload.into(),
                    component: component.into(),
                },
            )
        }
        AuthoredBuiltinBuildingCapabilityHandlerRegistrationAsset::Custom { handler } => {
            let handler = handler.trim();
            if handler.is_empty() {
                return Err(invalid_builtin_building_capability_registration(
                    capability_id,
                    "custom handler must not be empty",
                ));
            }
            Ok(BuiltinBuildingCapabilityHandlerRegistration::Custom {
                handler: handler.into(),
            })
        }
    }
}

fn validate_registered_handler_definition(
    definition: &BuiltinBuildingCapabilityHandlerDefinition,
) -> Result<(), BuiltinBuildingCapabilityHandlerCatalogLoadError> {
    match definition.registration() {
        BuiltinBuildingCapabilityHandlerRegistration::Custom { .. } => Ok(()),
        _ => build_declarative_capability_handler(
            &DeclarativeComponentRegistry::with_builtin_adapters(),
            definition,
        )
        .map(|_| ()),
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::world::CommandQueue;

    use super::*;

    fn authored_payload(raw: &str) -> ron::value::Value {
        ron::de::from_str(raw).expect("test payload should parse")
    }

    fn materialize_capability_on_building(
        handler: &dyn BuildingCapabilityHandler,
        capability: BuildingCapability,
    ) -> (World, Entity) {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let mut queue = CommandQueue::default();
        let capability_id = handler.capability_id();
        let capabilities =
            crate::gameplay::construction::BuildingCapabilities::new(vec![capability]);
        let capability_view = capabilities
            .capability(&capability_id)
            .expect("capability view should exist");
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut entity_commands = commands.entity(entity);
            handler
                .materialize_on_building(
                    &mut entity_commands,
                    &mut BuildingDefinitionMaterialization::new(
                        BuildingContentId::from("hut"),
                        None,
                    ),
                    capability_view,
                )
                .expect("materialization should succeed");
        }
        queue.apply(&mut world);
        (world, entity)
    }

    #[test]
    fn builtin_catalog_loads_authored_registration_order() {
        let catalog = default_builtin_building_capability_handler_catalog();

        assert_eq!(
            catalog
                .definitions()
                .map(|definition| definition.capability_id().as_str())
                .collect::<Vec<_>>(),
            vec![
                "shelter",
                "public_storage",
                "workstation",
                "enterable",
                "rest_quality",
                "rest_spots",
            ]
        );
    }

    #[test]
    fn declarative_marker_handler_supports_data_only_capability_ids() {
        let handler = build_declarative_capability_handler(
            &DeclarativeComponentRegistry::with_builtin_adapters(),
            &BuiltinBuildingCapabilityHandlerDefinition {
                capability_id: BuildingCapabilityId::from("indoors"),
                registration: BuiltinBuildingCapabilityHandlerRegistration::DeclarativeMarker {
                    component: "enterable".into(),
                },
            },
        )
        .expect("marker registration should build");
        let authored = AuthoredBuildingCapabilityAsset {
            id: "indoors".into(),
            payload: None,
        };

        let capability = handler
            .parse_authored(
                &AuthoredCapabilityParseContext::new(
                    "hut",
                    &crate::prelude::test_recipe_catalog(),
                    &crate::prelude::test_resource_catalog(),
                ),
                &authored,
            )
            .expect("marker payload should parse");
        assert_eq!(capability.id(), &BuildingCapabilityId::from("indoors"));

        let (mut world, entity) = materialize_capability_on_building(&handler, capability);
        assert!(world.entity(entity).contains::<Enterable>());

        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut entity_commands = commands.entity(entity);
            handler.clear_from_building(&mut entity_commands);
        }
        queue.apply(&mut world);

        let components_after_clear = world.entity(entity).archetype().components().to_vec();
        assert!(
            components_after_clear.is_empty(),
            "handler left components behind: {components_after_clear:?}"
        );
    }

    #[test]
    fn declarative_data_copy_handler_supports_data_only_capability_ids() {
        let handler = build_declarative_capability_handler(
            &DeclarativeComponentRegistry::with_builtin_adapters(),
            &BuiltinBuildingCapabilityHandlerDefinition {
                capability_id: BuildingCapabilityId::from("cozy_home"),
                registration: BuiltinBuildingCapabilityHandlerRegistration::DeclarativeDataCopy {
                    authored_payload: "shelter".into(),
                    component: "shelter_capacity".into(),
                },
            },
        )
        .expect("data-copy registration should build");
        let authored = AuthoredBuildingCapabilityAsset {
            id: "cozy_home".into(),
            payload: Some(authored_payload(
                "(occupant_capacity: 6, household_capacity: 2)",
            )),
        };

        let capability = handler
            .parse_authored(
                &AuthoredCapabilityParseContext::new(
                    "hut",
                    &crate::prelude::test_recipe_catalog(),
                    &crate::prelude::test_resource_catalog(),
                ),
                &authored,
            )
            .expect("data-copy payload should parse");
        assert_eq!(capability.id(), &BuildingCapabilityId::from("cozy_home"));
        let capabilities =
            crate::gameplay::construction::BuildingCapabilities::new(vec![capability.clone()]);
        let capability_view = capabilities
            .capability(&BuildingCapabilityId::from("cozy_home"))
            .expect("capability should exist");
        assert_eq!(
            capability_view.runtime_payload::<ShelterCapacity>(),
            Some(&ShelterCapacity {
                occupant_capacity: 6,
                household_capacity: 2,
            })
        );

        let (mut world, entity) = materialize_capability_on_building(&handler, capability);
        assert_eq!(
            world.entity(entity).get::<ShelterCapacity>(),
            Some(&ShelterCapacity {
                occupant_capacity: 6,
                household_capacity: 2,
            })
        );

        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut entity_commands = commands.entity(entity);
            handler.clear_from_building(&mut entity_commands);
        }
        queue.apply(&mut world);

        let components_after_clear = world.entity(entity).archetype().components().to_vec();
        assert!(
            components_after_clear.is_empty(),
            "handler left components behind: {components_after_clear:?}"
        );
    }

    #[test]
    fn new_capability_family_registers_via_simplified_surface() {
        use serde::Deserialize;

        #[derive(Component, Default, Debug, Clone, PartialEq, Eq, Deserialize)]
        struct HearthCapacity {
            fuel_slots: u8,
            warmth_radius: u8,
        }

        let mut registry = DeclarativeComponentRegistry::new();
        registry.register_data_copy_component::<HearthCapacity>("hearth", "hearth_capacity");

        let handler = build_declarative_capability_handler(
            &registry,
            &BuiltinBuildingCapabilityHandlerDefinition {
                capability_id: BuildingCapabilityId::from("hearth"),
                registration: BuiltinBuildingCapabilityHandlerRegistration::DeclarativeDataCopy {
                    authored_payload: "hearth".into(),
                    component: "hearth_capacity".into(),
                },
            },
        )
        .expect("new capability registration should build");

        let authored = AuthoredBuildingCapabilityAsset {
            id: "hearth".into(),
            payload: Some(authored_payload("(fuel_slots: 3, warmth_radius: 5)")),
        };

        let capability = handler
            .parse_authored(
                &AuthoredCapabilityParseContext::new(
                    "firepit",
                    &crate::prelude::test_recipe_catalog(),
                    &crate::prelude::test_resource_catalog(),
                ),
                &authored,
            )
            .expect("new capability should parse");

        let (mut world, entity) = materialize_capability_on_building(&handler, capability);
        assert_eq!(
            world.entity(entity).get::<HearthCapacity>(),
            Some(&HearthCapacity {
                fuel_slots: 3,
                warmth_radius: 5,
            })
        );

        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut entity_commands = commands.entity(entity);
            handler.clear_from_building(&mut entity_commands);
        }
        queue.apply(&mut world);

        let components_after_clear = world.entity(entity).archetype().components().to_vec();
        assert!(
            components_after_clear.is_empty(),
            "handler left components behind: {components_after_clear:?}"
        );
    }
}
