use crate::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Resource, Serialize, Deserialize)]
pub struct WorkSessionCapPolicy {
    pub max_jobs: u32,
    pub max_field_cells: u32,
    pub max_carried_input_units: u32,
    pub max_output_units: u32,
    pub max_route_steps: u32,
    pub max_planned_duration: GameTimeDuration,
}

impl Default for WorkSessionCapPolicy {
    fn default() -> Self {
        Self {
            max_jobs: 4,
            max_field_cells: 4,
            max_carried_input_units: 4,
            max_output_units: 24,
            max_route_steps: 16,
            max_planned_duration: GameTimeDuration::from_hours(4),
        }
    }
}

impl WorkSessionCapPolicy {
    pub fn permits(self, cost: WorkSessionCost) -> bool {
        self.first_exceeded_cap(cost).is_none()
    }

    pub fn first_exceeded_cap(self, cost: WorkSessionCost) -> Option<WorkSessionCap> {
        if cost.jobs > self.max_jobs {
            return Some(WorkSessionCap::Jobs);
        }
        if cost.field_cells > self.max_field_cells {
            return Some(WorkSessionCap::FieldCells);
        }
        if cost.carried_input_units > self.max_carried_input_units {
            return Some(WorkSessionCap::CarriedInputUnits);
        }
        if cost.output_units > self.max_output_units {
            return Some(WorkSessionCap::OutputUnits);
        }
        if cost.route_steps > self.max_route_steps {
            return Some(WorkSessionCap::RouteSteps);
        }
        if cost.planned_duration > self.max_planned_duration {
            return Some(WorkSessionCap::PlannedDuration);
        }
        None
    }

    pub fn extend(
        self,
        current: WorkSessionCost,
        addition: WorkSessionCost,
    ) -> Result<WorkSessionCost, WorkSessionCap> {
        let proposed = current.saturating_add(addition);
        match self.first_exceeded_cap(proposed) {
            Some(cap) => Err(cap),
            None => Ok(proposed),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Reflect)]
pub enum WorkSessionCap {
    Jobs,
    FieldCells,
    CarriedInputUnits,
    OutputUnits,
    RouteSteps,
    PlannedDuration,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Reflect)]
pub struct WorkSessionCost {
    pub jobs: u32,
    pub field_cells: u32,
    pub carried_input_units: u32,
    pub output_units: u32,
    pub route_steps: u32,
    pub planned_duration: GameTimeDuration,
}

impl WorkSessionCost {
    pub fn saturating_add(self, other: Self) -> Self {
        Self {
            jobs: self.jobs.saturating_add(other.jobs),
            field_cells: self.field_cells.saturating_add(other.field_cells),
            carried_input_units: self
                .carried_input_units
                .saturating_add(other.carried_input_units),
            output_units: self.output_units.saturating_add(other.output_units),
            route_steps: self.route_steps.saturating_add(other.route_steps),
            planned_duration: self.planned_duration.saturating_add(other.planned_duration),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_caps_allow_a_small_four_cell_field_session() {
        let policy = WorkSessionCapPolicy::default();

        assert!(policy.permits(WorkSessionCost {
            jobs: 4,
            field_cells: 4,
            carried_input_units: 4,
            output_units: 24,
            route_steps: 16,
            planned_duration: GameTimeDuration::from_hours(4),
        }));
    }

    #[test]
    fn default_caps_reject_each_individual_overflow() {
        let policy = WorkSessionCapPolicy::default();

        let cases = [
            (
                WorkSessionCost {
                    jobs: 5,
                    ..WorkSessionCost::default()
                },
                WorkSessionCap::Jobs,
            ),
            (
                WorkSessionCost {
                    field_cells: 5,
                    ..WorkSessionCost::default()
                },
                WorkSessionCap::FieldCells,
            ),
            (
                WorkSessionCost {
                    carried_input_units: 5,
                    ..WorkSessionCost::default()
                },
                WorkSessionCap::CarriedInputUnits,
            ),
            (
                WorkSessionCost {
                    output_units: 25,
                    ..WorkSessionCost::default()
                },
                WorkSessionCap::OutputUnits,
            ),
            (
                WorkSessionCost {
                    route_steps: 17,
                    ..WorkSessionCost::default()
                },
                WorkSessionCap::RouteSteps,
            ),
            (
                WorkSessionCost {
                    planned_duration: GameTimeDuration::from_hours_f32(4.25),
                    ..WorkSessionCost::default()
                },
                WorkSessionCap::PlannedDuration,
            ),
        ];

        for (cost, expected) in cases {
            assert_eq!(policy.first_exceeded_cap(cost), Some(expected));
            assert!(!policy.permits(cost));
        }
    }

    #[test]
    fn extending_a_session_accumulates_costs_and_stops_at_the_first_exceeded_cap() {
        let policy = WorkSessionCapPolicy::default();
        let current = WorkSessionCost {
            jobs: 3,
            field_cells: 3,
            carried_input_units: 3,
            output_units: 18,
            route_steps: 12,
            planned_duration: GameTimeDuration::from_hours(3),
        };
        let final_cell = WorkSessionCost {
            jobs: 1,
            field_cells: 1,
            carried_input_units: 1,
            output_units: 6,
            route_steps: 4,
            planned_duration: GameTimeDuration::from_hours(1),
        };

        assert_eq!(
            policy.extend(current, final_cell),
            Ok(WorkSessionCost {
                jobs: 4,
                field_cells: 4,
                carried_input_units: 4,
                output_units: 24,
                route_steps: 16,
                planned_duration: GameTimeDuration::from_hours(4),
            })
        );

        assert_eq!(
            policy.extend(
                current,
                WorkSessionCost {
                    planned_duration: GameTimeDuration::from_hours_f32(1.25),
                    ..final_cell
                }
            ),
            Err(WorkSessionCap::PlannedDuration)
        );
    }
}
