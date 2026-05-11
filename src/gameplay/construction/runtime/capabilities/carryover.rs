use super::super::super::catalog::{BuildingCapabilityId, BuildingCapabilityView};
use super::errors::ConstructionCapabilityRuntimeError;
use super::payloads::StoredCapabilityPayload;
use crate::prelude::*;

#[derive(Default)]
pub struct ConstructionSitePromotionCarryover {
    payloads: HashMap<BuildingCapabilityId, StoredCapabilityPayload>,
}

impl std::fmt::Debug for ConstructionSitePromotionCarryover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let capability_ids = self
            .payloads
            .keys()
            .map(|capability_id| capability_id.as_str())
            .collect::<Vec<_>>();
        f.debug_struct("ConstructionSitePromotionCarryover")
            .field("capability_ids", &capability_ids)
            .finish()
    }
}

impl ConstructionSitePromotionCarryover {
    pub fn insert_payload<T>(
        &mut self,
        capability: BuildingCapabilityView<'_>,
        payload: T,
    ) -> Result<(), ConstructionCapabilityRuntimeError>
    where
        T: Send + Sync + 'static,
    {
        let capability_id = capability.id().clone();
        if self
            .payloads
            .insert(capability_id.clone(), StoredCapabilityPayload::new(payload))
            .is_some()
        {
            return Err(
                ConstructionCapabilityRuntimeError::DuplicatePromotionCarryover { capability_id },
            );
        }
        Ok(())
    }

    pub fn take_payload<T>(
        &mut self,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<Option<T>, ConstructionCapabilityRuntimeError>
    where
        T: Send + Sync + 'static,
    {
        let Some(payload) = self.payloads.remove(capability.id()) else {
            return Ok(None);
        };
        let actual_type = payload.type_name();
        let expected_type = std::any::type_name::<T>();
        let payload = payload.into_value().downcast::<T>().map_err(|_| {
            ConstructionCapabilityRuntimeError::UnexpectedPromotionCarryoverType {
                capability_id: capability.id().clone(),
                expected_type,
                actual_type,
            }
        })?;
        Ok(Some(*payload))
    }

    pub fn is_empty(&self) -> bool {
        self.payloads.is_empty()
    }

    pub fn unconsumed_capability_ids(&self) -> Vec<BuildingCapabilityId> {
        let mut capability_ids = self.payloads.keys().cloned().collect::<Vec<_>>();
        capability_ids.sort();
        capability_ids
    }

    #[cfg(test)]
    pub fn payload<T>(&self, capability: BuildingCapabilityView<'_>) -> Option<&T>
    where
        T: Send + Sync + 'static,
    {
        self.payloads.get(capability.id())?.downcast_ref::<T>()
    }
}
