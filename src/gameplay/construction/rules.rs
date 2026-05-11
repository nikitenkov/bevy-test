use super::placement::{PlacementFailureReason, ValidatedPlacement};
use super::*;
use crate::gameplay::economy::stack_amount;

/// Validate that a building footprint can be placed on the authored navigation grid.
pub fn validate_building_placement(
    navigation: &NavigationGrid,
    footprint: WorldFootprint,
) -> Result<ValidatedPlacement, PlacementFailureReason> {
    let rasterized = navigation.rasterize_footprint(footprint);
    if rasterized.touches_out_of_bounds || rasterized.cells().is_empty() {
        return Err(PlacementFailureReason::OutOfBounds);
    }

    for cell in rasterized.iter() {
        match navigation.get(cell) {
            Some(TerrainCell::Walkable) => {}
            Some(TerrainCell::Blocked(NavigationBlocker::Terrain(blocker))) => {
                return Err(PlacementFailureReason::BlockedByTerrain(blocker));
            }
            Some(TerrainCell::Blocked(NavigationBlocker::Building)) => {
                return Err(PlacementFailureReason::BlockedByBuilding);
            }
            Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite)) => {
                return Err(PlacementFailureReason::BlockedByConstructionSite);
            }
            Some(TerrainCell::Blocked(NavigationBlocker::ResourceNode)) => {
                return Err(PlacementFailureReason::BlockedByResourceNode);
            }
            None => return Err(PlacementFailureReason::OutOfBounds),
        }
    }

    let interaction_cells = navigation.interaction_cells_for_rasterized(&rasterized);
    if interaction_cells.is_empty() {
        return Err(PlacementFailureReason::NoReachableInteractionFringe);
    }

    Ok(ValidatedPlacement {
        footprint: rasterized,
        interaction_cells,
    })
}

pub fn deliver_construction_material(
    requirements: &ConstructionMaterialRequirements,
    inventory: &mut Inventory,
    resource: ResourceId,
    stacks: Vec<InventoryStack>,
) -> (u32, Vec<InventoryStack>) {
    let amount = stacks.iter().map(|stack| stack.amount).sum();
    let accepted = requirements
        .outstanding_amount(inventory, resource)
        .min(amount);
    if accepted > 0 {
        let (accepted_stacks, leftover_stacks) = split_inventory_stacks(stacks, accepted);
        inventory.add_stacks(resource, accepted_stacks);
        (accepted, leftover_stacks)
    } else {
        (accepted, stacks)
    }
}

fn split_inventory_stacks(
    stacks: Vec<InventoryStack>,
    accepted_amount: u32,
) -> (Vec<InventoryStack>, Vec<InventoryStack>) {
    let mut remaining = accepted_amount;
    let mut accepted = Vec::new();
    let mut leftovers = Vec::new();

    for stack in stacks {
        if remaining == 0 {
            leftovers.push(stack);
            continue;
        }

        let accepted_from_stack = stack.amount.min(remaining);
        if accepted_from_stack > 0 {
            accepted.push(InventoryStack::with_spoilage_time(
                accepted_from_stack,
                stack.spoilage_time,
            ));
            remaining -= accepted_from_stack;
        }

        let leftover = stack.amount.saturating_sub(accepted_from_stack);
        if leftover > 0 {
            leftovers.push(InventoryStack::with_spoilage_time(
                leftover,
                stack.spoilage_time,
            ));
        }
    }

    (accepted, leftovers)
}

pub fn apply_construction_work(
    requirements: &ConstructionMaterialRequirements,
    inventory: &Inventory,
    remaining_work: &mut RemainingConstructionWork,
    work: u16,
) -> u16 {
    if !requirements.is_satisfied_by(inventory) || remaining_work.0 == 0 {
        return 0;
    }

    let applied = remaining_work.0.min(work);
    remaining_work.0 -= applied;
    applied
}

pub struct ConstructionDepositSiteState<'a> {
    pub requirements: &'a ConstructionMaterialRequirements,
    pub inventory: &'a mut Inventory,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionDepositMutation {
    pub accepted: u32,
    pub leftover_stacks: Vec<InventoryStack>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConstructionDepositOutcome {
    NothingRemovedFromWorker,
    InvalidDestinationRole {
        returned_stacks: Vec<InventoryStack>,
    },
    MissingSiteState {
        returned_stacks: Vec<InventoryStack>,
    },
    ZeroAcceptedMaterial {
        returned_stacks: Vec<InventoryStack>,
    },
    Delivered(ConstructionDepositMutation),
}

pub fn execute_construction_deposit_operation(
    resource: ResourceId,
    removed_stacks: Vec<InventoryStack>,
    destination_has_construction_buffer_role: bool,
    site_state: Option<ConstructionDepositSiteState<'_>>,
) -> ConstructionDepositOutcome {
    if stack_amount(&removed_stacks) == 0 {
        return ConstructionDepositOutcome::NothingRemovedFromWorker;
    }
    if !destination_has_construction_buffer_role {
        return ConstructionDepositOutcome::InvalidDestinationRole {
            returned_stacks: removed_stacks,
        };
    }
    let Some(site_state) = site_state else {
        return ConstructionDepositOutcome::MissingSiteState {
            returned_stacks: removed_stacks,
        };
    };

    let (accepted, leftover_stacks) = deliver_construction_material(
        site_state.requirements,
        site_state.inventory,
        resource,
        removed_stacks,
    );
    if accepted == 0 {
        return ConstructionDepositOutcome::ZeroAcceptedMaterial {
            returned_stacks: leftover_stacks,
        };
    }

    ConstructionDepositOutcome::Delivered(ConstructionDepositMutation {
        accepted,
        leftover_stacks,
    })
}

pub struct ConstructionWorkSiteState<'a> {
    pub requirements: &'a ConstructionMaterialRequirements,
    pub inventory: &'a Inventory,
    pub remaining_work: &'a mut RemainingConstructionWork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionWorkMutation {
    pub applied: u16,
    pub remaining_work: RemainingConstructionWork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstructionWorkOutcome {
    InvalidDestinationRole,
    MissingSiteState,
    ZeroAcceptedWork,
    Applied(ConstructionWorkMutation),
}

pub fn execute_construction_work_operation(
    amount: u16,
    destination_has_construction_buffer_role: bool,
    site_state: Option<ConstructionWorkSiteState<'_>>,
) -> ConstructionWorkOutcome {
    if !destination_has_construction_buffer_role {
        return ConstructionWorkOutcome::InvalidDestinationRole;
    }
    let Some(site_state) = site_state else {
        return ConstructionWorkOutcome::MissingSiteState;
    };

    let applied = apply_construction_work(
        site_state.requirements,
        site_state.inventory,
        site_state.remaining_work,
        amount,
    );
    if applied == 0 {
        return ConstructionWorkOutcome::ZeroAcceptedWork;
    }

    ConstructionWorkOutcome::Applied(ConstructionWorkMutation {
        applied,
        remaining_work: *site_state.remaining_work,
    })
}

#[cfg(test)]
pub fn reclaim_delivered_materials(inventory: &mut Inventory) -> Inventory {
    inventory.take_all()
}
