use strum::{EnumCount, EnumIter};

use super::super::map::NavigationBlocker;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumCount, EnumIter)]
#[repr(u8)]
pub enum DynamicBlocker {
    Building,
    ConstructionSite,
    ResourceNode,
}

impl DynamicBlocker {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn navigation_blocker(self) -> NavigationBlocker {
        match self {
            Self::Building => NavigationBlocker::Building,
            Self::ConstructionSite => NavigationBlocker::ConstructionSite,
            Self::ResourceNode => NavigationBlocker::ResourceNode,
        }
    }
}

const _: [NavigationBlocker; DynamicBlocker::COUNT] = [
    DynamicBlocker::Building.navigation_blocker(),
    DynamicBlocker::ConstructionSite.navigation_blocker(),
    DynamicBlocker::ResourceNode.navigation_blocker(),
];
