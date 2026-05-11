use strum::EnumString;

use crate::gameplay::economy::catalog::HarvestAccessRequirementId;
use crate::gameplay::economy::{AnnualRestockSpec, AuthoredRenewalSpec, SeasonalNodeProfile};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestToolProfile {
    pub resource: ResourceId,
    pub required: bool,
    pub work_duration_with_tool: GameTimeDuration,
}

impl HarvestToolProfile {
    pub const fn new(
        resource: ResourceId,
        required: bool,
        work_duration_with_tool: GameTimeDuration,
    ) -> Self {
        Self {
            resource,
            required,
            work_duration_with_tool,
        }
    }

    pub const fn work_duration(self) -> GameTimeDuration {
        self.work_duration_with_tool
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestWorkProfile {
    pub base_work_duration: GameTimeDuration,
    pub tool: Option<HarvestToolProfile>,
}

impl HarvestWorkProfile {
    pub const fn new(base_work_duration: GameTimeDuration) -> Self {
        Self {
            base_work_duration,
            tool: None,
        }
    }

    pub const fn with_tool(mut self, tool: HarvestToolProfile) -> Self {
        self.tool = Some(tool);
        self
    }

    pub const fn work_duration(self, using_tool: bool) -> GameTimeDuration {
        if using_tool && let Some(tool) = self.tool {
            return tool.work_duration();
        }

        self.base_work_duration
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResourceSelector {
    #[default]
    Any,
    Exact(ResourceId),
}

impl ResourceSelector {
    pub fn accepts(self, resource: ResourceId) -> bool {
        match self {
            Self::Any => true,
            Self::Exact(expected) => expected == resource,
        }
    }

    pub const fn resource(self) -> Option<ResourceId> {
        match self {
            Self::Any => None,
            Self::Exact(key) => Some(key),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceNodeFacetDefinition {
    pub resource: ResourceSelector,
    pub access: HarvestAccessRequirementId,
    pub renewal_spec: Option<AuthoredRenewalSpec>,
    pub seasonal_profile: Option<SeasonalNodeProfile>,
    pub annual_restock: Option<AnnualRestockSpec>,
    pub harvest_work: Option<HarvestWorkProfile>,
    pub drives_forest_lifecycle: bool,
}

impl ResourceNodeFacetDefinition {
    pub const fn resource(self) -> ResourceSelector {
        self.resource
    }

    pub const fn resource_key(self) -> Option<ResourceId> {
        self.resource.resource()
    }

    pub const fn access(self) -> HarvestAccessRequirementId {
        self.access
    }

    pub const fn renewal_spec(self) -> Option<AuthoredRenewalSpec> {
        self.renewal_spec
    }

    pub const fn seasonal_profile(self) -> Option<SeasonalNodeProfile> {
        self.seasonal_profile
    }

    pub const fn annual_restock_spec(self) -> Option<AnnualRestockSpec> {
        self.annual_restock
    }

    pub const fn harvest_work(self) -> Option<HarvestWorkProfile> {
        self.harvest_work
    }

    pub const fn drives_forest_lifecycle(self) -> bool {
        self.drives_forest_lifecycle
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WholeNodeRespawnPolicy {
    pub respawn_delay: GameTimeDuration,
}

impl WholeNodeRespawnPolicy {
    pub const fn new(respawn_delay: GameTimeDuration) -> Self {
        Self { respawn_delay }
    }

    pub const fn respawn_delay(self) -> GameTimeDuration {
        self.respawn_delay
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Authored staged lifecycle durations for a forest tree node.
///
/// `stump_duration` + `sapling_duration` should equal the total recovery time.
/// For `timber_tree`, these sum to 168 h, preserving the season-neutral baseline.
///
/// These durations are stored in authored data, validated at catalog load time, and
/// consumed by the staged forest lifecycle runtime to drive timed
/// Stump → Sapling → Mature transitions on the live entity.
pub struct ForestLifecyclePolicy {
    stump_duration: GameTimeDuration,
    sapling_duration: GameTimeDuration,
}

impl ForestLifecyclePolicy {
    pub const fn new(stump_duration: GameTimeDuration, sapling_duration: GameTimeDuration) -> Self {
        Self {
            stump_duration,
            sapling_duration,
        }
    }

    /// Duration of the `Stump` stage before transitioning to `Sapling`.
    pub const fn stump_duration(self) -> GameTimeDuration {
        self.stump_duration
    }

    /// Duration of the `Sapling` stage before transitioning back to `Mature`.
    pub const fn sapling_duration(self) -> GameTimeDuration {
        self.sapling_duration
    }

    /// Total authored recovery duration across `Stump` and `Sapling` stages.
    pub fn total_duration(self) -> GameTimeDuration {
        self.stump_duration.saturating_add(self.sapling_duration)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum ForestWoodLifecycleLayer {
    LivingTree,
    FallenTimber,
    StickScrub,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForestWoodLifecycleMembership {
    family_id: Box<str>,
    layer: ForestWoodLifecycleLayer,
}

impl ForestWoodLifecycleMembership {
    pub fn new(family_id: impl Into<Box<str>>, layer: ForestWoodLifecycleLayer) -> Self {
        Self {
            family_id: family_id.into(),
            layer,
        }
    }

    pub fn family_id(&self) -> &str {
        &self.family_id
    }

    pub const fn layer(&self) -> ForestWoodLifecycleLayer {
        self.layer
    }

    pub const fn is_living_tree(&self) -> bool {
        matches!(self.layer, ForestWoodLifecycleLayer::LivingTree)
    }

    pub const fn is_low_tech_salvage(&self) -> bool {
        matches!(
            self.layer,
            ForestWoodLifecycleLayer::FallenTimber | ForestWoodLifecycleLayer::StickScrub
        )
    }
}

pub type HarvestAccessRequirement = HarvestAccessRequirementId;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harvest_work_profile_returns_base_duration_without_tool() {
        let profile = HarvestWorkProfile::new(GameTimeDuration::from_hours(1));

        assert_eq!(
            profile.work_duration(false),
            GameTimeDuration::from_hours(1)
        );
    }

    #[test]
    fn harvest_work_profile_uses_tool_duration_when_requested() {
        let profile = HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.875)).with_tool(
            HarvestToolProfile::new(
                test_id("sticks"),
                false,
                GameTimeDuration::from_hours_f32(0.75),
            ),
        );

        assert_eq!(
            profile.work_duration(true),
            GameTimeDuration::from_hours_f32(0.75)
        );
        assert_eq!(
            profile.work_duration(false),
            GameTimeDuration::from_hours_f32(1.875)
        );
    }
}
