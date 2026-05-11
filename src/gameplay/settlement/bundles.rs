use super::{
    BelongsToSettlement, Building, BuildingPlaceholder, Citizen, CitizenCapabilities,
    CitizenFamily, CitizenLifeStage, CitizenSex, ConstructionSite, Household, HouseholdGrowthState,
    Settlement, SettlementId, SettlementJob, StarterStash,
};
use crate::gameplay::ai::LivingMaturityStage;
use crate::gameplay::construction::prelude::BuildingContentId;
use crate::prelude::*;

#[derive(Bundle)]
pub struct SettlementBundle {
    name: Name,
    settlement: Settlement,
    settlement_id: SettlementId,
}

impl SettlementBundle {
    pub fn new(settlement_id: SettlementId, name: impl Into<String>) -> Self {
        Self {
            name: Name::new(name.into()),
            settlement: Settlement,
            settlement_id,
        }
    }
}

#[derive(Bundle)]
pub struct CitizenBundle {
    name: Name,
    citizen: Citizen,
    belongs_to_settlement: BelongsToSettlement,
    life_stage: CitizenLifeStage,
    maturity_stage: LivingMaturityStage,
    sex: CitizenSex,
    capabilities: CitizenCapabilities,
    family: CitizenFamily,
}

impl CitizenBundle {
    pub fn new(name: impl Into<String>, settlement: Entity) -> Self {
        Self::new_with_life_stage(name, settlement, CitizenLifeStage::Adult)
    }

    pub fn new_with_details(
        name: impl Into<String>,
        settlement: Entity,
        life_stage: CitizenLifeStage,
        sex: CitizenSex,
    ) -> Self {
        Self {
            name: Name::new(name.into()),
            citizen: Citizen,
            belongs_to_settlement: BelongsToSettlement(settlement),
            life_stage,
            maturity_stage: life_stage.maturity_stage(),
            sex,
            capabilities: CitizenCapabilities::for_life_stage(life_stage),
            family: CitizenFamily::default(),
        }
    }

    pub fn new_with_life_stage(
        name: impl Into<String>,
        settlement: Entity,
        life_stage: CitizenLifeStage,
    ) -> Self {
        Self::new_with_details(name, settlement, life_stage, CitizenSex::default())
    }
}

#[derive(Bundle)]
pub struct HouseholdBundle {
    household: Household,
    belongs_to_settlement: BelongsToSettlement,
    growth_state: HouseholdGrowthState,
}

impl HouseholdBundle {
    pub fn new(settlement: Entity) -> Self {
        Self {
            household: Household,
            belongs_to_settlement: BelongsToSettlement(settlement),
            growth_state: HouseholdGrowthState::default(),
        }
    }
}

#[derive(Bundle)]
pub struct SettlementJobBundle {
    name: Name,
    settlement_job: SettlementJob,
    belongs_to_settlement: BelongsToSettlement,
}

impl SettlementJobBundle {
    pub fn new(name: impl Into<String>, settlement: Entity) -> Self {
        Self {
            name: Name::new(name.into()),
            settlement_job: SettlementJob,
            belongs_to_settlement: BelongsToSettlement(settlement),
        }
    }
}

#[derive(Bundle)]
pub struct BuildingBundle {
    building: Building,
    belongs_to_settlement: BelongsToSettlement,
}

impl BuildingBundle {
    pub fn new(settlement: Entity, content_id: impl Into<BuildingContentId>) -> Self {
        Self {
            building: Building::new(content_id),
            belongs_to_settlement: BelongsToSettlement(settlement),
        }
    }
}

#[derive(Bundle)]
pub struct BuildingPlaceholderBundle {
    placeholder: BuildingPlaceholder,
    belongs_to_settlement: BelongsToSettlement,
}

impl BuildingPlaceholderBundle {
    pub const fn new(settlement: Entity) -> Self {
        Self {
            placeholder: BuildingPlaceholder,
            belongs_to_settlement: BelongsToSettlement(settlement),
        }
    }
}

#[derive(Bundle)]
pub struct ConstructionSiteBundle {
    construction_site: ConstructionSite,
    belongs_to_settlement: BelongsToSettlement,
}

impl ConstructionSiteBundle {
    pub const fn new(settlement: Entity) -> Self {
        Self {
            construction_site: ConstructionSite,
            belongs_to_settlement: BelongsToSettlement(settlement),
        }
    }
}

#[derive(Bundle)]
pub struct StarterStashBundle {
    starter_stash: StarterStash,
    belongs_to_settlement: BelongsToSettlement,
}

impl StarterStashBundle {
    pub const fn new(settlement: Entity) -> Self {
        Self {
            starter_stash: StarterStash,
            belongs_to_settlement: BelongsToSettlement(settlement),
        }
    }
}
