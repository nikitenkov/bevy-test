use super::*;

#[derive(Clone)]
pub struct HarvestNodeDemandInput {
    pub entity: Entity,
    pub source_position: GridPosition,
    pub name: String,
    pub resource: ResourceId,
    pub remaining: u32,
    pub required_tool: Option<ResourceId>,
    pub source_blocker: Option<JobBlocker>,
}

#[derive(Clone)]
pub struct HuntPreyCandidateInput {
    pub entity: Entity,
    pub name: String,
    pub position: Option<GridPosition>,
    pub life_state: LifeState,
    pub huntable: bool,
    pub source_blocker: Option<JobBlocker>,
}

pub fn group_harvest_node_demands(
    inputs: impl IntoIterator<Item = HarvestNodeDemandInput>,
) -> BTreeMap<ResourceId, Vec<NodeDemand>> {
    let mut nodes_by_resource = BTreeMap::<ResourceId, Vec<NodeDemand>>::new();

    for input in inputs {
        nodes_by_resource
            .entry(input.resource)
            .or_default()
            .push(NodeDemand {
                entity: input.entity,
                source_position: input.source_position,
                name: input.name,
                remaining: input.remaining,
                required_tool: input.required_tool,
                source_blocker: input.source_blocker,
            });
    }

    for node_list in nodes_by_resource.values_mut() {
        node_list.sort_by_key(|node| node.entity.index());
    }

    nodes_by_resource
}

pub fn hunt_prey_candidates_from_inputs(
    inputs: impl IntoIterator<Item = HuntPreyCandidateInput>,
) -> Vec<HuntPreyCandidate> {
    let mut prey = inputs
        .into_iter()
        .filter(|input| input.life_state == LifeState::Alive)
        .filter(|input| input.huntable)
        .filter_map(|input| {
            input.position.map(|position| HuntPreyCandidate {
                entity: input.entity,
                name: input.name,
                position,
                source_blocker: input.source_blocker,
            })
        })
        .collect::<Vec<_>>();

    prey.sort_by_key(|candidate| candidate.entity.index());
    prey
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_harvest_node_demands_keeps_blocked_nodes_and_groups_by_resource() {
        let nodes = group_harvest_node_demands([
            HarvestNodeDemandInput {
                entity: Entity::from_raw_u32(4).unwrap(),
                source_position: GridPosition::new(4, 0),
                name: "Blocked Sticks".to_string(),
                resource: test_id("sticks"),
                remaining: 8,
                required_tool: None,
                source_blocker: Some(JobBlocker::RouteUnavailable {
                    source: JobEndpoint::Entity(Entity::from_raw_u32(4).unwrap()),
                    destination: JobEndpoint::AnyPublicStorage,
                }),
            },
            HarvestNodeDemandInput {
                entity: Entity::from_raw_u32(9).unwrap(),
                source_position: GridPosition::new(9, 0),
                name: "Stone Shelf".to_string(),
                resource: test_id("stone"),
                remaining: 6,
                required_tool: None,
                source_blocker: None,
            },
            HarvestNodeDemandInput {
                entity: Entity::from_raw_u32(2).unwrap(),
                source_position: GridPosition::new(2, 0),
                name: "Stick Scrub".to_string(),
                resource: test_id("sticks"),
                remaining: 5,
                required_tool: None,
                source_blocker: None,
            },
            HarvestNodeDemandInput {
                entity: Entity::from_raw_u32(1).unwrap(),
                source_position: GridPosition::new(1, 0),
                name: "Loose Sticks".to_string(),
                resource: test_id("sticks"),
                remaining: 3,
                required_tool: None,
                source_blocker: None,
            },
        ]);

        assert_eq!(
            nodes
                .get(&test_id("sticks"))
                .unwrap()
                .iter()
                .map(|node| node.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Loose Sticks", "Stick Scrub", "Blocked Sticks"]
        );
        assert_eq!(
            nodes
                .get(&test_id("stone"))
                .unwrap()
                .iter()
                .map(|node| node.remaining)
                .collect::<Vec<_>>(),
            vec![6]
        );
        assert!(
            nodes
                .values()
                .flatten()
                .any(|node| node.name == "Blocked Sticks"
                    && node.source_blocker
                        == Some(JobBlocker::RouteUnavailable {
                            source: JobEndpoint::Entity(Entity::from_raw_u32(4).unwrap()),
                            destination: JobEndpoint::AnyPublicStorage,
                        }))
        );
    }

    #[test]
    fn hunt_prey_candidates_keep_alive_huntable_entries_and_preserve_route_blockers() {
        let prey = hunt_prey_candidates_from_inputs([
            HuntPreyCandidateInput {
                entity: Entity::from_raw_u32(8).unwrap(),
                name: "No Cells".to_string(),
                position: Some(GridPosition::new(4, 4)),
                life_state: LifeState::Alive,
                huntable: true,
                source_blocker: Some(JobBlocker::RouteUnavailable {
                    source: JobEndpoint::Entity(Entity::from_raw_u32(8).unwrap()),
                    destination: JobEndpoint::AnyPublicStorage,
                }),
            },
            HuntPreyCandidateInput {
                entity: Entity::from_raw_u32(3).unwrap(),
                name: "Dead Deer".to_string(),
                position: Some(GridPosition::new(2, 2)),
                life_state: LifeState::Dead,
                huntable: true,
                source_blocker: None,
            },
            HuntPreyCandidateInput {
                entity: Entity::from_raw_u32(1).unwrap(),
                name: "Live Deer".to_string(),
                position: Some(GridPosition::new(1, 1)),
                life_state: LifeState::Alive,
                huntable: true,
                source_blocker: None,
            },
            HuntPreyCandidateInput {
                entity: Entity::from_raw_u32(2).unwrap(),
                name: "Live Pig".to_string(),
                position: Some(GridPosition::new(3, 3)),
                life_state: LifeState::Alive,
                huntable: true,
                source_blocker: None,
            },
        ]);

        assert_eq!(
            prey.iter()
                .map(|candidate| candidate.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Live Deer", "Live Pig", "No Cells"]
        );
        assert_eq!(
            prey[2].source_blocker,
            Some(JobBlocker::RouteUnavailable {
                source: JobEndpoint::Entity(Entity::from_raw_u32(8).unwrap()),
                destination: JobEndpoint::AnyPublicStorage,
            })
        );
    }
}
