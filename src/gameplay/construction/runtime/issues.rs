use strum::Display;

use super::super::*;
use super::capabilities::ConstructionRuntimeError;

#[derive(Debug, Display, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[strum(serialize_all = "snake_case")]
pub enum ConstructionRuntimeIssuePhase {
    BuildingMaterialization,
    SiteMaterialization,
    SiteLifecycle,
    SitePromotion,
}

#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct ConstructionRuntimeIssues {
    by_phase: BTreeMap<ConstructionRuntimeIssuePhase, ConstructionRuntimeError>,
}

impl ConstructionRuntimeIssues {
    pub fn is_empty(&self) -> bool {
        self.by_phase.is_empty()
    }

    pub fn get(&self, phase: ConstructionRuntimeIssuePhase) -> Option<&ConstructionRuntimeError> {
        self.by_phase.get(&phase)
    }

    pub fn iter(
        &self,
    ) -> impl Iterator<Item = (ConstructionRuntimeIssuePhase, &ConstructionRuntimeError)> + '_ {
        self.by_phase.iter().map(|(phase, error)| (*phase, error))
    }

    pub fn record(
        &mut self,
        phase: ConstructionRuntimeIssuePhase,
        error: ConstructionRuntimeError,
    ) {
        self.by_phase.insert(phase, error);
    }

    pub fn clear(
        &mut self,
        phase: ConstructionRuntimeIssuePhase,
    ) -> Option<ConstructionRuntimeError> {
        self.by_phase.remove(&phase)
    }
}

impl fmt::Display for ConstructionRuntimeIssues {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut issues = self.iter();
        let Some((phase, error)) = issues.next() else {
            return write!(f, "no construction runtime issues");
        };
        write!(f, "{phase}: {error}")?;
        for (phase, error) in issues {
            write!(f, ", {phase}: {error}")?;
        }
        Ok(())
    }
}

/// Record a construction runtime issue for a specific phase, emitting a Command
/// to update the entity if the issue state changed.
///
/// This API updates the provided `issue_state` in-place, allowing systems that
/// manage multiple issue phases (like site runtime) to track updates across
/// multiple calls without redundant lookups.
pub fn record_construction_runtime_issue(
    commands: &mut Commands,
    entity: Entity,
    issue_state: &mut Option<ConstructionRuntimeIssues>,
    phase: ConstructionRuntimeIssuePhase,
    error: ConstructionRuntimeError,
) {
    let mut updated = issue_state.clone().unwrap_or_default();
    updated.record(phase, error);

    if Some(&updated) != issue_state.as_ref() {
        commands.entity(entity).insert(updated.clone());
        *issue_state = Some(updated);
    }
}

/// Clear a construction runtime issue for a specific phase, emitting a Command
/// to update or remove the `ConstructionRuntimeIssues` component if it changed.
///
/// This API updates the provided `issue_state` in-place.
pub fn clear_construction_runtime_issue(
    commands: &mut Commands,
    entity: Entity,
    issue_state: &mut Option<ConstructionRuntimeIssues>,
    phase: ConstructionRuntimeIssuePhase,
) {
    let Some(existing) = issue_state.as_mut() else {
        return;
    };

    if existing.clear(phase).is_some() {
        let mut entity_commands = commands.entity(entity);
        if existing.is_empty() {
            *issue_state = None;
            entity_commands.remove::<ConstructionRuntimeIssues>();
        } else {
            entity_commands.insert(existing.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::catalog::ConstructionLookupError;

    #[test]
    fn issues_display_formatting() {
        let mut issues = ConstructionRuntimeIssues::default();
        assert_eq!(issues.to_string(), "no construction runtime issues");

        let error =
            ConstructionRuntimeError::Lookup(ConstructionLookupError::MissingBuildingData {
                content_id: BuildingContentId::from("bogus"),
            });

        issues.record(ConstructionRuntimeIssuePhase::SiteLifecycle, error.clone());
        assert_eq!(
            issues.to_string(),
            "site_lifecycle: missing authored construction data for `bogus`"
        );

        issues.record(ConstructionRuntimeIssuePhase::SitePromotion, error.clone());
        // BTreeMap order: SiteLifecycle comes before SitePromotion in the enum (PartialOrd)
        assert_eq!(
            issues.to_string(),
            "site_lifecycle: missing authored construction data for `bogus`, site_promotion: missing authored construction data for `bogus`"
        );
    }

    #[test]
    fn record_and_clear_semantics() {
        use bevy::ecs::world::CommandQueue;

        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let mut queue = CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);

        let mut issue_state: Option<ConstructionRuntimeIssues> = None;

        let error1 =
            ConstructionRuntimeError::Lookup(ConstructionLookupError::MissingBuildingData {
                content_id: BuildingContentId::from("bogus1"),
            });
        let error2 =
            ConstructionRuntimeError::Lookup(ConstructionLookupError::MissingBuildingData {
                content_id: BuildingContentId::from("bogus2"),
            });

        // Record first issue
        record_construction_runtime_issue(
            &mut commands,
            entity,
            &mut issue_state,
            ConstructionRuntimeIssuePhase::SiteLifecycle,
            error1.clone(),
        );

        assert!(issue_state.is_some());
        assert_eq!(
            issue_state
                .as_ref()
                .unwrap()
                .get(ConstructionRuntimeIssuePhase::SiteLifecycle),
            Some(&error1)
        );

        // Record second issue (should update state and queue another command)
        record_construction_runtime_issue(
            &mut commands,
            entity,
            &mut issue_state,
            ConstructionRuntimeIssuePhase::SitePromotion,
            error2.clone(),
        );

        assert_eq!(
            issue_state
                .as_ref()
                .unwrap()
                .get(ConstructionRuntimeIssuePhase::SitePromotion),
            Some(&error2)
        );

        // Clear one issue
        clear_construction_runtime_issue(
            &mut commands,
            entity,
            &mut issue_state,
            ConstructionRuntimeIssuePhase::SiteLifecycle,
        );

        assert!(issue_state.is_some());
        assert!(
            issue_state
                .as_ref()
                .unwrap()
                .get(ConstructionRuntimeIssuePhase::SiteLifecycle)
                .is_none()
        );
        assert!(
            issue_state
                .as_ref()
                .unwrap()
                .get(ConstructionRuntimeIssuePhase::SitePromotion)
                .is_some()
        );

        // Clear remaining issue
        clear_construction_runtime_issue(
            &mut commands,
            entity,
            &mut issue_state,
            ConstructionRuntimeIssuePhase::SitePromotion,
        );

        assert!(issue_state.is_none());
    }
}
