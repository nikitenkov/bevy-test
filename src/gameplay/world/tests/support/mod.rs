pub mod bootstrap;
pub mod bounds;
pub mod layout;
pub mod layout_fixtures;
pub mod probes;
pub mod procedural;
pub mod progression;
pub mod runtime;
pub mod snapshots;
pub mod wildlife_reproduction;

pub fn building_content_id(id: &str) -> crate::gameplay::construction::prelude::BuildingContentId {
    crate::gameplay::construction::prelude::BuildingContentId::from(id)
}

pub fn building_kind(id: &str) -> crate::gameplay::construction::prelude::BuildingContentId {
    building_content_id(id)
}
