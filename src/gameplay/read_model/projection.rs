use crate::gameplay::GameplayFrameSet;
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::settlement::{
    PopulationGrowthStatus, PopulationGrowthStatusCollector, Settlement,
};
use crate::prelude::*;

pub struct ReadModelProjectionPlugin;

impl Plugin for ReadModelProjectionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            refresh_population_growth_projection.in_set(GameplayFrameSet::SettlementProjection),
        );
    }
}

fn refresh_population_growth_projection(
    settlements: Query<(Entity, Option<&PopulationGrowthStatus>), With<Settlement>>,
    growth_statuses: PopulationGrowthStatusCollector,
    resource_catalog: Res<ResourceCatalog>,
    mut commands: Commands,
) {
    for (settlement, current_status) in &settlements {
        let next_status = growth_statuses.population_growth_status(settlement, &resource_catalog);
        if current_status.copied() != Some(next_status) {
            commands.entity(settlement).insert(next_status);
        }
    }
}
