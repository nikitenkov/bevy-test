use std::any::Any;
use std::marker::PhantomData;

use bevy::reflect::TypePath;
use ron::value::Value;
use thiserror::Error;

use super::super::asset::WorkstationRouteId;
use crate::gameplay::construction::ConstructionCapabilityRuntimeError;
use crate::gameplay::content_id::ContentId;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BuildingCapabilitiesError {
    #[error("duplicate building capability `{0}`")]
    DuplicateCapability(BuildingCapabilityId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicStorageDefinition {
    pub capacity: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkstationStationStockTarget {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkstationDefinition {
    pub worker_slots: u8,
    pub workbench_slots: u8,
    pub input_buffer_capacity: u32,
    pub output_buffer_capacity: u32,
    pub allowed_routes: Vec<WorkstationRouteId>,
    pub station_stock_targets: Vec<WorkstationStationStockTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct BuildingCapabilityIdTag;

pub type BuildingCapabilityId = ContentId<BuildingCapabilityIdTag>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypedBuildingCapabilityId<T> {
    id: BuildingCapabilityId,
    marker: PhantomData<fn() -> T>,
}

impl<T> TypedBuildingCapabilityId<T> {
    pub fn new(id: impl Into<BuildingCapabilityId>) -> Self {
        Self {
            id: id.into(),
            marker: PhantomData,
        }
    }

    pub fn id(&self) -> &BuildingCapabilityId {
        &self.id
    }

    pub fn into_id(self) -> BuildingCapabilityId {
        self.id
    }
}

#[derive(Clone)]
pub struct BuildingCapability {
    id: BuildingCapabilityId,
    inspection_payload: Option<Value>,
    runtime_payload: BuildingCapabilityRuntimePayload,
}

impl BuildingCapability {
    pub fn with_payload<T>(
        id: impl Into<BuildingCapabilityId>,
        inspection_payload: Value,
        runtime_payload: T,
    ) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self {
            id: id.into(),
            inspection_payload: Some(inspection_payload),
            runtime_payload: BuildingCapabilityRuntimePayload::new(runtime_payload),
        }
    }

    /// Stores typed runtime data without a generic inspection payload.
    ///
    /// This is primarily useful for payload-less capabilities and focused test fixtures.
    pub fn with_runtime_payload<T>(id: impl Into<BuildingCapabilityId>, runtime_payload: T) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self {
            id: id.into(),
            inspection_payload: None,
            runtime_payload: BuildingCapabilityRuntimePayload::new(runtime_payload),
        }
    }

    pub fn without_payload(id: impl Into<BuildingCapabilityId>) -> Self {
        Self {
            id: id.into(),
            inspection_payload: None,
            runtime_payload: BuildingCapabilityRuntimePayload::none(),
        }
    }

    pub fn id(&self) -> &BuildingCapabilityId {
        &self.id
    }

    pub fn payload(&self) -> Option<&Value> {
        self.inspection_payload.as_ref()
    }

    pub fn runtime_payload<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        self.runtime_payload.downcast_ref::<T>()
    }

    pub fn runtime_payload_type_name(&self) -> Option<&'static str> {
        self.runtime_payload.type_name()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BuildingCapabilityView<'a> {
    capability: &'a BuildingCapability,
}

impl<'a> BuildingCapabilityView<'a> {
    const fn new(capability: &'a BuildingCapability) -> Self {
        Self { capability }
    }

    pub fn id(self) -> &'a BuildingCapabilityId {
        self.capability.id()
    }

    pub fn payload(self) -> Option<&'a Value> {
        self.capability.payload()
    }

    pub fn runtime_payload<T>(self) -> Option<&'a T>
    where
        T: 'static,
    {
        self.capability.runtime_payload::<T>()
    }

    pub fn try_runtime_payload<T>(self) -> Result<&'a T, ConstructionCapabilityRuntimeError>
    where
        T: 'static,
    {
        let expected = std::any::type_name::<T>();
        let Some(payload) = self.capability.runtime_payload::<T>() else {
            return Err(match self.capability.runtime_payload_type_name() {
                Some(found) => ConstructionCapabilityRuntimeError::UnexpectedPayloadType {
                    capability_id: self.capability.id().clone(),
                    expected,
                    found,
                    building_id: None,
                },
                None => ConstructionCapabilityRuntimeError::MissingPayload {
                    capability_id: self.capability.id().clone(),
                    building_id: None,
                },
            });
        };
        Ok(payload)
    }

    pub fn runtime_payload_type_name(self) -> Option<&'static str> {
        self.capability.runtime_payload_type_name()
    }
}

#[derive(Clone)]
pub struct BuildingCapabilities(Arc<BuildingCapabilitiesInner>);

struct BuildingCapabilitiesInner {
    capabilities: Box<[BuildingCapability]>,
    index: HashMap<BuildingCapabilityId, usize>,
}

impl BuildingCapabilities {
    pub fn new(capabilities: impl Into<Vec<BuildingCapability>>) -> Self {
        Self::try_new(capabilities).unwrap()
    }

    pub fn try_new(
        capabilities: impl Into<Vec<BuildingCapability>>,
    ) -> Result<Self, BuildingCapabilitiesError> {
        let capabilities = capabilities.into();
        let mut index = HashMap::with_capacity(capabilities.len());

        for (i, capability) in capabilities.iter().enumerate() {
            if index.insert(capability.id().clone(), i).is_some() {
                return Err(BuildingCapabilitiesError::DuplicateCapability(
                    capability.id().clone(),
                ));
            }
        }

        Ok(Self(Arc::new(BuildingCapabilitiesInner {
            capabilities: capabilities.into_boxed_slice(),
            index,
        })))
    }

    pub fn iter(&self) -> impl Iterator<Item = BuildingCapabilityView<'_>> + '_ {
        self.0.capabilities.iter().map(BuildingCapabilityView::new)
    }

    pub fn capability(
        &self,
        capability_id: &BuildingCapabilityId,
    ) -> Option<BuildingCapabilityView<'_>> {
        self.stored_capability(capability_id)
            .map(BuildingCapabilityView::new)
    }

    pub fn contains(&self, capability_id: &BuildingCapabilityId) -> bool {
        self.0.index.contains_key(capability_id)
    }

    pub fn try_capability<T>(
        &self,
        capability_id: &TypedBuildingCapabilityId<T>,
    ) -> Result<Option<&T>, ConstructionCapabilityRuntimeError>
    where
        T: 'static,
    {
        self.capability_payload::<T>(capability_id.id().clone())
    }

    pub fn capability_payload<T>(
        &self,
        capability_id: impl Into<BuildingCapabilityId>,
    ) -> Result<Option<&T>, ConstructionCapabilityRuntimeError>
    where
        T: 'static,
    {
        self.capability(&capability_id.into())
            .map(BuildingCapabilityView::try_runtime_payload::<T>)
            .transpose()
    }

    fn stored_capability(
        &self,
        capability_id: &BuildingCapabilityId,
    ) -> Option<&BuildingCapability> {
        self.0
            .index
            .get(capability_id)
            .map(|&index| &self.0.capabilities[index])
    }
}

impl PartialEq for BuildingCapabilities {
    fn eq(&self, other: &Self) -> bool {
        self.0.capabilities == other.0.capabilities
    }
}

impl std::fmt::Debug for BuildingCapabilities {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("BuildingCapabilities")
            .field(&self.0.capabilities)
            .finish()
    }
}

impl PartialEq for BuildingCapability {
    fn eq(&self, other: &Self) -> bool {
        // Runtime payloads are derived from the authored inspection payload during catalog build,
        // so matching ids plus authored payloads is the stable semantic equality contract here.
        self.id == other.id && self.inspection_payload == other.inspection_payload
    }
}

impl std::fmt::Debug for BuildingCapability {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BuildingCapability")
            .field("id", &self.id)
            .field("inspection_payload", &self.inspection_payload)
            .field("runtime_payload_type", &self.runtime_payload.type_name())
            .finish()
    }
}

#[derive(Clone)]
enum BuildingCapabilityRuntimePayload {
    None,
    Present(StoredBuildingCapabilityPayload),
}

impl BuildingCapabilityRuntimePayload {
    fn none() -> Self {
        Self::None
    }

    fn new<T>(payload: T) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self::Present(StoredBuildingCapabilityPayload::new(payload))
    }

    fn downcast_ref<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        match self {
            Self::None => None,
            Self::Present(payload) => payload.downcast_ref::<T>(),
        }
    }

    fn type_name(&self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Present(payload) => Some(payload.type_name),
        }
    }
}

impl std::fmt::Debug for BuildingCapabilityRuntimePayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BuildingCapabilityRuntimePayload")
            .field("type_name", &self.type_name())
            .finish()
    }
}

#[derive(Clone)]
struct StoredBuildingCapabilityPayload {
    value: Arc<dyn Any + Send + Sync>,
    type_name: &'static str,
}

impl StoredBuildingCapabilityPayload {
    fn new<T>(payload: T) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self {
            value: Arc::new(payload),
            type_name: std::any::type_name::<T>(),
        }
    }

    fn downcast_ref<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        self.value.as_ref().downcast_ref::<T>()
    }
}

impl std::fmt::Debug for StoredBuildingCapabilityPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredBuildingCapabilityPayload")
            .field("type_name", &self.type_name)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn building_capabilities_lookup_is_indexed() {
        let enterable = BuildingCapability::without_payload("enterable");
        let shelter = BuildingCapability::with_runtime_payload(
            "shelter",
            PublicStorageDefinition { capacity: 16 },
        );

        let capabilities = BuildingCapabilities::new(vec![enterable.clone(), shelter.clone()]);

        assert!(capabilities.contains(&BuildingCapabilityId::from("enterable")));
        assert!(capabilities.contains(&BuildingCapabilityId::from("shelter")));
        assert!(!capabilities.contains(&BuildingCapabilityId::from("public_storage")));

        assert_eq!(
            capabilities
                .capability(&BuildingCapabilityId::from("enterable"))
                .unwrap()
                .id(),
            enterable.id()
        );
        assert_eq!(
            capabilities
                .capability(&BuildingCapabilityId::from("shelter"))
                .unwrap()
                .id(),
            shelter.id()
        );
    }

    #[test]
    fn building_capabilities_rejects_duplicates() {
        let enterable = BuildingCapability::without_payload("enterable");
        let duplicate = BuildingCapability::without_payload("enterable");

        let result = BuildingCapabilities::try_new(vec![enterable, duplicate]);

        assert!(matches!(
            result,
            Err(BuildingCapabilitiesError::DuplicateCapability(_))
        ));

        if let Err(BuildingCapabilitiesError::DuplicateCapability(id)) = result {
            assert_eq!(id, BuildingCapabilityId::from("enterable"));
        }
    }

    #[test]
    fn building_capabilities_preserves_order_for_iteration() {
        let enterable = BuildingCapability::without_payload("enterable");
        let shelter = BuildingCapability::without_payload("shelter");
        let public_storage = BuildingCapability::without_payload("public_storage");

        let capabilities = BuildingCapabilities::new(vec![
            enterable.clone(),
            shelter.clone(),
            public_storage.clone(),
        ]);

        let iterated_ids: Vec<_> = capabilities.iter().map(|view| view.id().clone()).collect();

        assert_eq!(
            iterated_ids,
            vec![
                BuildingCapabilityId::from("enterable"),
                BuildingCapabilityId::from("shelter"),
                BuildingCapabilityId::from("public_storage"),
            ]
        );
    }
}
