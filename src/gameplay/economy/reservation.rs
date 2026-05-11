use bevy::reflect::TypePath;
use serde::Deserialize;
use strum::{AsRefStr, EnumString, IntoStaticStr};

use super::super::settlement::impl_entity_collection;
use super::catalog::pipeline::{CatalogCoreBuilder, StableIdRegistry};
use super::catalog::{AuthoredId, CatalogLoadError};
use crate::prelude::*;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(ReservationState)]
pub struct ResourceReservation;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ReservationState {
    #[default]
    Active,
    Inactive,
}

impl ReservationState {
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = HeldReservations)]
pub struct HeldByReservationOwner(pub Entity);

impl HeldByReservationOwner {
    pub const fn owner(self) -> Entity {
        self.0
    }
}

/// When the owner entity is despawned, the Bevy relationship machinery automatically
/// despawns every reservation that points at it via `linked_spawn`. This makes the
/// relationship itself the single authority for owner-driven reservation teardown:
/// no observer is needed to react to `Remove<HeldByReservationOwner>`, which is what
/// previously produced duplicate structural teardown when reservations were despawned
/// through other code paths.
#[derive(Component, Debug, Default)]
#[relationship_target(relationship = HeldByReservationOwner, linked_spawn)]
pub struct HeldReservations(Vec<Entity>);

impl_entity_collection!(HeldReservations, 0);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[relationship(relationship_target = TargetedByReservations)]
pub struct ReservesTarget(pub Entity);

impl ReservesTarget {
    pub const fn target(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = ReservesTarget)]
pub struct TargetedByReservations(Vec<Entity>);

impl_entity_collection!(TargetedByReservations, 0);

#[derive(
    Component, Debug, Clone, Copy, PartialEq, Eq, EnumString, AsRefStr, IntoStaticStr, Deserialize,
)]
pub enum ReservationKind {
    Source,
    Destination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ReservationPurposeIdTag;

pub type ReservationPurposeId = AuthoredId<ReservationPurposeIdTag>;

/// Stable hash-backed id for a validation rule registered in `ReservationValidationRuleRegistry`.
/// Multiple reservation purposes can share the same validation rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ReservationValidationRuleIdTag;

pub type ReservationValidationRuleId = AuthoredId<ReservationValidationRuleIdTag>;

impl fmt::Display for ReservationValidationRuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rule_{:#x}", self.raw())
    }
}

pub trait ReservationValidationRules {
    fn contains(&self, rule_id: ReservationValidationRuleId) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReservationPurposeDescriptor {
    pub id: ReservationPurposeId,
    pub key: String,
    pub trace_label: String,
    pub kind: ReservationKind,
    pub validation_rule: ReservationValidationRuleId,
}

/// Runtime registry of reservation purpose descriptors. Loaded from authored data at bootstrap.
/// Downstream code (AI, diagnostics) resolves descriptors from this resource instead of a
/// compiled-in static table.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ReservationPurposeRegistry {
    registry: StableIdRegistry<ReservationPurposeId, ReservationPurposeDescriptor>,
}

impl ReservationPurposeRegistry {
    pub fn from_descriptors(
        descriptors: impl IntoIterator<Item = ReservationPurposeDescriptor>,
    ) -> Result<Self, CatalogLoadError> {
        let descriptors = descriptors.into_iter().collect::<Vec<_>>();
        let mut registry = CatalogCoreBuilder::new(descriptors.len());

        for descriptor in descriptors {
            let key = registry.prepare_key(
                descriptor.key.clone(),
                descriptor.id,
                |id, collides_with| CatalogLoadError::InvalidDefinition {
                    id: id.into_boxed_str(),
                    reason: format!(
                        "reservation purpose id collides with authored id `{collides_with}`"
                    )
                    .into_boxed_str(),
                },
            )?;
            registry.push(descriptor.id, key, descriptor);
        }

        Ok(Self {
            registry: registry.finish(),
        })
    }

    pub fn lookup(&self, id: ReservationPurposeId) -> Option<&ReservationPurposeDescriptor> {
        self.registry.definition(id)
    }

    pub fn resolve(&self, key: &str) -> Result<ReservationPurposeId, String> {
        self.registry.resolve(key)
    }

    pub fn all(&self) -> impl Iterator<Item = &ReservationPurposeDescriptor> {
        self.registry.entries().map(|(_, descriptor)| descriptor)
    }
}

impl fmt::Display for ReservationPurposeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "purpose_{:#x}", self.raw())
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    pub resource: ResourceId,
    pub amount: u32,
    pub kind: ReservationKind,
    pub purpose: ReservationPurposeId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::catalog::vanilla_ids::reservation_purposes;

    #[test]
    fn vanilla_registry_preserves_keys_and_trace_labels() {
        let registry = ReservationPurposeRegistry::vanilla();
        let descriptor = registry
            .lookup(reservation_purposes::HARVEST_SOURCE)
            .expect("harvest source should have a descriptor");
        let seed_descriptor = registry
            .lookup(reservation_purposes::SEED_SOURCE)
            .expect("seed source should have a descriptor");

        assert_eq!(descriptor.key, "harvest_source");
        assert_eq!(descriptor.trace_label, "HarvestSource");
        assert_eq!(descriptor.kind, ReservationKind::Source);
        assert_eq!(seed_descriptor.key, "seed_source");
        assert_eq!(seed_descriptor.trace_label, "SeedSource");
        assert_eq!(seed_descriptor.kind, ReservationKind::Source);
        assert_eq!(
            registry
                .lookup(reservation_purposes::PUBLIC_STORAGE_CAPACITY)
                .expect("public storage capacity should have a descriptor")
                .key,
            "public_storage_capacity"
        );
    }

    #[test]
    fn vanilla_registry_contains_all_seventeen_purposes() {
        let registry = ReservationPurposeRegistry::vanilla();
        assert_eq!(registry.all().count(), 17);
    }
}
