use super::*;
use crate::gameplay::ai::queries::SpatialQueries;
use crate::gameplay::world::{ForestLifecycleStage, PendingWholeNodeRespawn};

const FORESTRY_TEND_WORK_TICKS: u16 = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
struct TendableSapling {
    entity: Entity,
    name: String,
    actionability: JobActionability,
}

#[derive(SystemParam)]
pub struct ForestrySourceQueries<'w, 's> {
    pending_nodes: Query<'w, 's, &'static PendingWholeNodeRespawn>,
    saplings:
        Query<'w, 's, (Option<&'static Name>, &'static ForestLifecycleStage), With<ResourceNode>>,
}

#[derive(SystemParam)]
pub struct ForestryJobCatalogs<'w> {
    node_catalog: Res<'w, NodeCatalog>,
    resource_catalog: Res<'w, ResourceCatalog>,
    recipe_catalog: Option<Res<'w, RecipeCatalog>>,
}

impl ForestryJobCatalogs<'_> {
    fn owned_recipe_catalog(
        &self,
        perf_collector: Option<&PerformanceCollector>,
        metric_group: &str,
    ) -> RecipeCatalog {
        clone_or_load_recipe_catalog(
            self.recipe_catalog.as_deref(),
            &self.resource_catalog,
            perf_collector,
            metric_group,
            "forestry sync should be able to load the recipe catalog",
        )
    }
}

impl ForestrySourceQueries<'_, '_> {
    fn collect_tendable_saplings(&self, node_catalog: &NodeCatalog) -> Vec<TendableSapling> {
        self.pending_nodes
            .iter()
            .filter(|pending| pending.respawn_forest_stage() == Some(ForestLifecycleStage::Mature))
            .filter_map(|pending| {
                let sapling = pending.predecessor_entity()?;
                let Ok((name, stage)) = self.saplings.get(sapling) else {
                    return None;
                };
                if *stage != ForestLifecycleStage::Sapling {
                    return None;
                }

                let sapling_name = name.map_or_else(
                    || format!("{} sapling", node_catalog.display_label(pending.kind())),
                    ToString::to_string,
                );
                Some(TendableSapling {
                    entity: sapling,
                    name: sapling_name,
                    actionability: JobActionability::Actionable,
                })
            })
            .collect()
    }
}

pub fn mark_dirty_forestry_jobs_from_world_changes(
    planning: Res<JobsPlanningSnapshot>,
    blocked_jobs: BlockedPlannerManagedJobWakeupQuery<'_, '_>,
    mut dirty_jobs: ResMut<DirtySettlementJobFamilies>,
    added_pending: Query<Entity, Added<PendingWholeNodeRespawn>>,
    changed_saplings: Query<
        Entity,
        (
            With<ResourceNode>,
            With<ForestLifecycleStage>,
            Or<(Added<ForestLifecycleStage>, Changed<ForestLifecycleStage>)>,
        ),
    >,
    mut removed_pending: RemovedComponents<PendingWholeNodeRespawn>,
    mut removed_saplings: RemovedComponents<ForestLifecycleStage>,
) {
    let changed_saplings = changed_saplings.iter().collect::<BTreeSet<_>>();
    let removed_saplings = removed_saplings.read().collect::<BTreeSet<_>>();
    let pending_changed = !added_pending.is_empty() || removed_pending.read().count() > 0;
    let saplings_changed = !changed_saplings.is_empty() || !removed_saplings.is_empty();
    if !pending_changed && !saplings_changed {
        return;
    }

    if !changed_saplings.is_empty() || !removed_saplings.is_empty() {
        let mut changed_entities = changed_saplings;
        changed_entities.extend(removed_saplings);
        extend_dirty_families_for_woken_blocked_jobs(&blocked_jobs, &mut dirty_jobs, |wakeups| {
            changed_entities
                .iter()
                .copied()
                .any(|entity| wakeups.matches_entity_change(entity))
        });
    }

    dirty_jobs.extend(
        JobsPlanningDirtyFamily::Forestry,
        planning.settlements.keys().copied(),
    );
}

fn plan_forestry_jobs_for_settlement(
    planning: &SettlementPlanningInput<'_>,
    labor_priority: i32,
    saplings: &[TendableSapling],
) -> HashMap<ForestryJobIdentity, DesiredForestryJob> {
    let total_saplings = u32::try_from(saplings.len()).unwrap_or(u32::MAX);
    saplings
        .iter()
        .map(|sapling| {
            let desired = DesiredForestryJob {
                core: DesiredJobCore::new(planning.settlement, labor_priority, total_saplings),
                sapling: sapling.entity,
                sapling_name: sapling.name.clone(),
                work_amount: FORESTRY_TEND_WORK_TICKS,
                actionability: sapling.actionability,
            };
            (desired.identity(), desired)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn sync_forestry_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    spatial: SpatialQueries,
    construction_catalog: Res<ConstructionCatalog>,
    sources: ForestrySourceQueries,
    catalogs: ForestryJobCatalogs,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut forestry_jobs: NonTransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::Forestry);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_FORESTRY_SYNC_GROUP,
        "sync_forestry_jobs",
    );

    let mut saplings = sources.collect_tendable_saplings(&catalogs.node_catalog);
    for sapling in &mut saplings {
        if spatial
            .navigation_grid()
            .zip(spatial.entity_grid_rect(sapling.entity))
            .is_some_and(|(navigation, rect)| navigation.interaction_cells(rect).is_empty())
        {
            sapling.actionability = JobActionability::Blocked(JobBlocker::RouteUnavailable {
                source: JobEndpoint::Entity(sapling.entity),
                destination: JobEndpoint::None,
            });
        }
    }
    let owned_recipe_catalog =
        catalogs.owned_recipe_catalog(perf_collector, JOBS_FORESTRY_SYNC_GROUP);
    let mut desired_jobs = HashMap::<ForestryJobIdentity, DesiredForestryJob>::new();

    for (_settlement, settlement_plan) in planning
        .iter_settlements(&construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        if settlement_plan.living_workers == 0 {
            continue;
        }

        let labor_priority = settlement_plan.labor_priority_for(WorkCategory::Forestry);
        desired_jobs.extend(plan_forestry_jobs_for_settlement(
            &settlement_plan,
            labor_priority,
            &saplings,
        ));
    }
    record_job_sync_run(
        perf_collector,
        JOBS_FORESTRY_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );

    reconcile::sync_non_transfer_job_family_for_settlements::<ForestryJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_FORESTRY_SYNC_GROUP,
        &mut forestry_jobs,
        desired_jobs,
        dirty_settlements,
        true,
        &catalogs.resource_catalog,
        &catalogs.node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::jobs::workstations::planner::TestSettlementPlanningInputBuilder;

    #[test]
    fn plan_forestry_jobs_creates_one_job_per_tendable_sapling() {
        let settlement = Entity::from_raw_u32(11).unwrap();
        let builder = TestSettlementPlanningInputBuilder::new(settlement);
        let planning = builder.build();
        let saplings = vec![
            TendableSapling {
                entity: Entity::from_raw_u32(101).unwrap(),
                name: "Oak sapling".to_string(),
                actionability: JobActionability::Actionable,
            },
            TendableSapling {
                entity: Entity::from_raw_u32(102).unwrap(),
                name: "Birch sapling".to_string(),
                actionability: JobActionability::Blocked(JobBlocker::RouteUnavailable {
                    source: JobEndpoint::Entity(Entity::from_raw_u32(102).unwrap()),
                    destination: JobEndpoint::None,
                }),
            },
        ];

        let jobs = plan_forestry_jobs_for_settlement(&planning, 3, &saplings);

        assert_eq!(jobs.len(), 2);
        let oak = jobs
            .get(&ForestryJobIdentity {
                settlement,
                sapling: Entity::from_raw_u32(101).unwrap(),
            })
            .expect("oak sapling job should exist");
        assert_eq!(oak.sapling_name, "Oak sapling");
        assert_eq!(oak.work_amount, FORESTRY_TEND_WORK_TICKS);
        assert_eq!(oak.core.labor_priority, 3);
        assert_eq!(oak.core.priority_deficit, 2);
        assert_eq!(oak.actionability, JobActionability::Actionable);
        let birch = jobs
            .get(&ForestryJobIdentity {
                settlement,
                sapling: Entity::from_raw_u32(102).unwrap(),
            })
            .expect("birch sapling job should exist");
        assert_eq!(
            birch.actionability,
            JobActionability::Blocked(JobBlocker::RouteUnavailable {
                source: JobEndpoint::Entity(Entity::from_raw_u32(102).unwrap()),
                destination: JobEndpoint::None,
            })
        );
    }
}
