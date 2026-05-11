use super::super::*;
use super::ConstructionSiteSnapshot;
use super::views::ConstructionSiteComponents;

type ConstructionSiteSnapshotRow<'a> = (
    Entity,
    Option<&'a BelongsToSettlement>,
    Option<&'a GridPosition>,
    Option<&'a ConstructionTarget>,
    Option<&'a ConstructionMaterialRequirements>,
    Option<&'a Inventory>,
    Option<&'a RemainingConstructionWork>,
    Option<&'a ActiveBuilderLimit>,
    Option<&'a ActiveBuilders>,
    Option<&'a Name>,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstructionSiteRuntimeComponent {
    Settlement,
    Target,
    MaterialRequirements,
    Inventory,
    RemainingWork,
    ActiveBuilderLimit,
    ActiveBuilders,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionSiteSnapshotError {
    #[error("failed to build construction site snapshot for {site:?}: {error}")]
    InvalidSite {
        site: Entity,
        error: ConstructionLookupError,
    },
    #[error(
        "construction site {site:?} is missing required runtime components: {missing_components:?}"
    )]
    IncompleteSite {
        site: Entity,
        missing_components: Vec<ConstructionSiteRuntimeComponent>,
    },
    #[error("construction site {site:?} has runtime issues: {issues}")]
    RuntimeIssue {
        site: Entity,
        issues: ConstructionRuntimeIssues,
    },
}

#[derive(SystemParam)]
pub struct ConstructionSiteSnapshotCollector<'w, 's> {
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    snapshot_sites: Query<'w, 's, ConstructionSiteSnapshotRow<'static>, With<ConstructionSite>>,
    issues: Query<'w, 's, &'static ConstructionRuntimeIssues, With<ConstructionSite>>,
}

impl<'w, 's> ConstructionSiteSnapshotCollector<'w, 's> {
    #[cfg(test)]
    pub fn snapshot(&self, site: Entity) -> Option<ConstructionSiteSnapshot> {
        self.try_collect_snapshot(site, SnapshotCollectionMode::PermissiveTest)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    pub fn try_snapshot(
        &self,
        site: Entity,
    ) -> Result<Option<ConstructionSiteSnapshot>, ConstructionSiteSnapshotError> {
        self.try_collect_snapshot(site, SnapshotCollectionMode::StrictRuntime)
    }

    pub fn try_snapshots(
        &self,
    ) -> impl Iterator<Item = Result<ConstructionSiteSnapshot, ConstructionSiteSnapshotError>> + '_
    {
        self.snapshot_sites.iter().filter_map(move |row| {
            self.try_collect_snapshot_from_row(row, SnapshotCollectionMode::StrictRuntime)
                .transpose()
        })
    }

    #[cfg(test)]
    pub fn snapshots(&self) -> impl Iterator<Item = ConstructionSiteSnapshot> + '_ {
        self.snapshot_sites.iter().filter_map(move |row| {
            self.try_collect_snapshot_from_row(row, SnapshotCollectionMode::PermissiveTest)
                .unwrap_or_else(|error| panic!("{error}"))
        })
    }

    fn try_collect_snapshot(
        &self,
        site: Entity,
        mode: SnapshotCollectionMode,
    ) -> Result<Option<ConstructionSiteSnapshot>, ConstructionSiteSnapshotError> {
        let Ok(row) = self.snapshot_sites.get(site) else {
            return Ok(None);
        };
        self.try_collect_snapshot_from_row(row, mode)
    }

    fn try_collect_snapshot_from_row(
        &self,
        row: ConstructionSiteSnapshotRow<'_>,
        mode: SnapshotCollectionMode,
    ) -> Result<Option<ConstructionSiteSnapshot>, ConstructionSiteSnapshotError> {
        let site = row.0;
        if let Ok(issues) = self.issues.get(site) {
            return Err(ConstructionSiteSnapshotError::RuntimeIssue {
                site,
                issues: issues.clone(),
            });
        }
        let Some(construction_catalog) = self.construction_catalog.as_deref() else {
            return Ok(None);
        };
        let components = match snapshot_components_from_row(row, mode) {
            Ok(components) => components,
            Err(missing_components) => {
                return match mode {
                    SnapshotCollectionMode::StrictRuntime => {
                        Err(ConstructionSiteSnapshotError::IncompleteSite {
                            site,
                            missing_components,
                        })
                    }
                    #[cfg(test)]
                    SnapshotCollectionMode::PermissiveTest => Ok(None),
                };
            }
        };
        ConstructionSiteSnapshot::try_from_components(construction_catalog, components)
            .map(Some)
            .map_err(|error| ConstructionSiteSnapshotError::InvalidSite { site, error })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SnapshotCollectionMode {
    StrictRuntime,
    #[cfg(test)]
    PermissiveTest,
}

fn snapshot_components_from_row<'a>(
    (
        site,
        belongs_to,
        position,
        target,
        requirements,
        inventory,
        remaining_work,
        active_builder_limit,
        active_builders,
        name,
    ): ConstructionSiteSnapshotRow<'a>,
    mode: SnapshotCollectionMode,
) -> Result<ConstructionSiteComponents<'a>, Vec<ConstructionSiteRuntimeComponent>> {
    let mut missing_components = Vec::new();
    let belongs_to = record_missing_snapshot_component(
        belongs_to,
        ConstructionSiteRuntimeComponent::Settlement,
        &mut missing_components,
    );
    let target = record_missing_snapshot_component(
        target,
        ConstructionSiteRuntimeComponent::Target,
        &mut missing_components,
    );
    let requirements = record_missing_snapshot_component(
        requirements,
        ConstructionSiteRuntimeComponent::MaterialRequirements,
        &mut missing_components,
    );
    let inventory = record_missing_snapshot_component(
        inventory,
        ConstructionSiteRuntimeComponent::Inventory,
        &mut missing_components,
    );
    let remaining_work = record_missing_snapshot_component(
        remaining_work,
        ConstructionSiteRuntimeComponent::RemainingWork,
        &mut missing_components,
    );

    if mode == SnapshotCollectionMode::StrictRuntime {
        record_missing_snapshot_component(
            active_builder_limit,
            ConstructionSiteRuntimeComponent::ActiveBuilderLimit,
            &mut missing_components,
        );
        record_missing_snapshot_component(
            active_builders,
            ConstructionSiteRuntimeComponent::ActiveBuilders,
            &mut missing_components,
        );
    }
    if !missing_components.is_empty() {
        return Err(missing_components);
    }

    let Some(belongs_to) = belongs_to else {
        unreachable!("missing settlement should return diagnostics before build");
    };
    let Some(target) = target else {
        unreachable!("missing target should return diagnostics before build");
    };
    let Some(requirements) = requirements else {
        unreachable!("missing material requirements should return diagnostics before build");
    };
    let Some(inventory) = inventory else {
        unreachable!("missing inventory should return diagnostics before build");
    };
    let Some(remaining_work) = remaining_work else {
        unreachable!("missing remaining work should return diagnostics before build");
    };

    Ok(ConstructionSiteComponents {
        site,
        settlement: belongs_to.settlement(),
        position: position.copied(),
        target: target.0.clone(),
        requirements,
        inventory,
        remaining_work: *remaining_work,
        active_builder_limit: active_builder_limit.copied(),
        active_builders: active_builders.copied(),
        name,
    })
}

fn record_missing_snapshot_component<T>(
    component: Option<T>,
    missing_component: ConstructionSiteRuntimeComponent,
    missing_components: &mut Vec<ConstructionSiteRuntimeComponent>,
) -> Option<T> {
    if component.is_none() {
        missing_components.push(missing_component);
    }
    component
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::construction::{building_requirements, test_construction_catalog};

    #[test]
    fn collector_builds_owned_site_snapshots() {
        let mut world = World::new();
        world.insert_resource(test_construction_catalog());
        let settlement = world.spawn_empty().id();
        let target = BuildingContentId::from("campfire");
        let site = world
            .spawn((
                ConstructionSite,
                BelongsToSettlement(settlement),
                GridPosition::new(4, 7),
                ConstructionTarget(target.clone()),
                building_requirements(&target),
                Inventory::default(),
                RemainingConstructionWork(20),
                ActiveBuilderLimit(2),
                ActiveBuilders(1),
                Name::new("North Campfire"),
            ))
            .id();
        let mut system_state = SystemState::<ConstructionSiteSnapshotCollector>::new(&mut world);
        let collector = system_state.get(&world);

        let snapshot = collector
            .snapshot(site)
            .expect("collector should build a snapshot");
        assert_eq!(snapshot.site, site);
        assert_eq!(snapshot.settlement, settlement);
        assert_eq!(snapshot.position, Some(GridPosition::new(4, 7)));
        assert_eq!(snapshot.target, target);
        assert_eq!(snapshot.state(), ConstructionState::Planned);
        assert_eq!(
            snapshot.definition(),
            world
                .resource::<ConstructionCatalog>()
                .lookup_definition(&target)
                .expect("campfire should remain in the test catalog")
        );
        assert_eq!(
            snapshot.name.as_ref().map(Name::as_str),
            Some("North Campfire")
        );
    }

    #[test]
    fn collector_returns_none_when_required_site_components_are_missing() {
        let mut world = World::new();
        world.insert_resource(test_construction_catalog());
        let settlement = world.spawn_empty().id();
        let site = world
            .spawn((
                ConstructionSite,
                BelongsToSettlement(settlement),
                GridPosition::new(1, 2),
                ConstructionTarget(BuildingContentId::from("campfire")),
            ))
            .id();
        let mut system_state = SystemState::<ConstructionSiteSnapshotCollector>::new(&mut world);
        let collector = system_state.get(&world);

        assert_eq!(
            collector.try_snapshot(site),
            Err(ConstructionSiteSnapshotError::IncompleteSite {
                site,
                missing_components: vec![
                    ConstructionSiteRuntimeComponent::MaterialRequirements,
                    ConstructionSiteRuntimeComponent::RemainingWork,
                    ConstructionSiteRuntimeComponent::ActiveBuilderLimit,
                ],
            })
        );
        assert_eq!(
            collector.try_snapshots().collect::<Vec<_>>(),
            vec![Err(ConstructionSiteSnapshotError::IncompleteSite {
                site,
                missing_components: vec![
                    ConstructionSiteRuntimeComponent::MaterialRequirements,
                    ConstructionSiteRuntimeComponent::RemainingWork,
                    ConstructionSiteRuntimeComponent::ActiveBuilderLimit,
                ],
            })]
        );
        assert!(collector.snapshot(site).is_none());
        assert_eq!(collector.snapshots().count(), 0);
    }

    #[test]
    fn collector_snapshot_defaults_missing_optional_runtime_fields_in_test_mode() {
        let mut world = World::new();
        world.insert_resource(test_construction_catalog());
        let settlement = world.spawn_empty().id();
        let target = BuildingContentId::from("campfire");
        let site = world
            .spawn((
                ConstructionSite,
                BelongsToSettlement(settlement),
                GridPosition::new(4, 7),
                ConstructionTarget(target.clone()),
                building_requirements(&target),
                Inventory::default(),
                RemainingConstructionWork(20),
            ))
            .id();
        let mut system_state = SystemState::<ConstructionSiteSnapshotCollector>::new(&mut world);
        let collector = system_state.get(&world);

        assert_eq!(
            collector.try_snapshot(site),
            Err(ConstructionSiteSnapshotError::IncompleteSite {
                site,
                missing_components: vec![ConstructionSiteRuntimeComponent::ActiveBuilderLimit],
            })
        );

        let snapshot = collector
            .snapshot(site)
            .expect("test snapshots should default optional runtime fields");
        assert_eq!(snapshot.active_builder_limit, ActiveBuilderLimit(0));
        assert_eq!(snapshot.active_builders, ActiveBuilders(0));
    }

    #[test]
    fn collector_try_snapshot_surfaces_unknown_target_errors() {
        let mut world = World::new();
        world.insert_resource(test_construction_catalog());
        let settlement = world.spawn_empty().id();
        let site = world
            .spawn((
                ConstructionSite,
                BelongsToSettlement(settlement),
                GridPosition::new(2, 3),
                ConstructionTarget(BuildingContentId::from("bogus_building")),
                ConstructionMaterialRequirements::new(Vec::new()),
                Inventory::default(),
                RemainingConstructionWork(0),
                ActiveBuilderLimit(1),
                ActiveBuilders(0),
            ))
            .id();
        let mut system_state = SystemState::<ConstructionSiteSnapshotCollector>::new(&mut world);
        let collector = system_state.get(&world);

        assert_eq!(
            collector.try_snapshot(site),
            Err(ConstructionSiteSnapshotError::InvalidSite {
                site,
                error: ConstructionLookupError::MissingBuildingData {
                    content_id: BuildingContentId::from("bogus_building"),
                },
            })
        );
    }

    #[test]
    fn collector_surfaces_runtime_issues_for_sites_missing_snapshot_components() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let site = world
            .spawn((
                ConstructionSite,
                BelongsToSettlement(settlement),
                ConstructionTarget(BuildingContentId::from("bogus_building")),
                {
                    let mut issues = ConstructionRuntimeIssues::default();
                    issues.record(
                        ConstructionRuntimeIssuePhase::SiteMaterialization,
                        ConstructionRuntimeError::Lookup(
                            ConstructionLookupError::MissingBuildingData {
                                content_id: BuildingContentId::from("bogus_building"),
                            },
                        ),
                    );
                    issues
                },
            ))
            .id();
        let mut system_state = SystemState::<ConstructionSiteSnapshotCollector>::new(&mut world);
        let collector = system_state.get(&world);

        assert_eq!(
            collector.try_snapshot(site),
            Err(ConstructionSiteSnapshotError::RuntimeIssue {
                site,
                issues: {
                    let mut issues = ConstructionRuntimeIssues::default();
                    issues.record(
                        ConstructionRuntimeIssuePhase::SiteMaterialization,
                        ConstructionRuntimeError::Lookup(
                            ConstructionLookupError::MissingBuildingData {
                                content_id: BuildingContentId::from("bogus_building"),
                            },
                        ),
                    );
                    issues
                },
            })
        );
        assert_eq!(collector.try_snapshots().count(), 1);
    }
}
