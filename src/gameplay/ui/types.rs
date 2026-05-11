// Shared UI-local constants, descriptors, and components are split into focused
// submodules so the root stays as a stable re-export surface for the UI family.
pub mod camera;
mod controls;
mod geometry;
mod interaction_state;
mod layout;
pub mod management;
pub mod resource_icons;
pub mod theme;
mod validation;

pub use controls::*;
pub use geometry::*;
pub use interaction_state::*;
pub use layout::*;
pub use management::*;
