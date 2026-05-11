use super::super::{citizen_anchor, prelude::*};

pub struct CitizenCtx {
    pub citizen: Entity,
    pub ai_profile_identity: AiProfileIdentity,
    pub settlement: Entity,
    pub capabilities: CitizenCapabilities,
    pub needs: Needs,
    pub needs_public_storage_hauling: bool,
    pub suppress_public_storage_haul_jobs: bool,
    pub carried_inventory: Inventory,
    pub anchor: Vec2,
    pub claimed_jobs: Vec<Entity>,
    pub has_current_plan: bool,
    pub current_intention: CurrentIntention,
}

#[allow(clippy::too_many_arguments)]
pub fn build_citizen_ctx(
    citizen: Entity,
    ai_profile_identity: &AiProfileIdentity,
    belongs_to: &BelongsToSettlement,
    capabilities: &CitizenCapabilities,
    needs: &Needs,
    needs_public_storage_hauling: bool,
    suppress_public_storage_haul_jobs: bool,
    carried_inventory_opt: Option<&Inventory>,
    citizen_grid: Option<&GridPosition>,
    citizen_position: Option<&PhysicalPosition>,
    claimed_jobs_opt: Option<&ClaimedSettlementJobs>,
    has_current_plan: bool,
    current_intention: &CurrentIntention,
) -> CitizenCtx {
    let carried_inventory = carried_inventory_opt.cloned().unwrap_or_default();
    let mut claimed_jobs = claimed_jobs_opt.map_or_else(Vec::new, |jobs| jobs.iter().collect());
    claimed_jobs.sort_by_key(|entity| entity.index());

    CitizenCtx {
        citizen,
        ai_profile_identity: *ai_profile_identity,
        settlement: belongs_to.settlement(),
        capabilities: *capabilities,
        needs: needs.clone(),
        needs_public_storage_hauling,
        suppress_public_storage_haul_jobs,
        carried_inventory,
        anchor: citizen_anchor(citizen_grid.copied(), citizen_position.copied()),
        claimed_jobs,
        has_current_plan,
        current_intention: *current_intention,
    }
}
