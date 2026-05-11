use crate::gameplay::construction::catalog::try_building_footprint;
use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionCatalog};
use crate::gameplay::world::{
    DynamicBlocker, NavigationGrid, RasterizedFootprint, TerrainRegistry,
};
use crate::prelude::*;

use super::loaded::LoadedScenarioManifest;

pub fn build_bootstrap_navigation_grid(
    definition: &LoadedScenarioManifest,
    construction_catalog: &ConstructionCatalog,
    terrain_registry: &TerrainRegistry,
) -> NavigationGrid {
    let mut grid = terrain_navigation_grid(definition, terrain_registry);

    for settlement in definition.settlements.iter() {
        for building in settlement.buildings.iter() {
            let Ok(footprint) = loaded_structure_footprint(
                &grid,
                construction_catalog,
                &building.kind,
                building.position,
            ) else {
                warn!(
                    target: "construction",
                    building = building.kind,
                    position = ?building.position,
                    "failed to apply building footprint while bootstrapping navigation"
                );
                continue;
            };
            grid.apply_dynamic_footprint(&footprint, DynamicBlocker::Building);
        }

        for site in settlement.sites.iter() {
            let Ok(footprint) = loaded_structure_footprint(
                &grid,
                construction_catalog,
                &site.target,
                site.position,
            ) else {
                warn!(
                    target: "construction",
                    target = site.target,
                    position = ?site.position,
                    "failed to apply construction site footprint while bootstrapping navigation"
                );
                continue;
            };
            grid.apply_dynamic_footprint(&footprint, DynamicBlocker::ConstructionSite);
        }
    }

    grid
}

pub fn terrain_navigation_grid(
    definition: &LoadedScenarioManifest,
    terrain_registry: &TerrainRegistry,
) -> NavigationGrid {
    let mut grid =
        NavigationGrid::new(definition.dimensions.cells, definition.dimensions.cell_size);

    for feature in definition.terrain_features.iter() {
        grid.set_terrain_rect(feature.footprint, feature.kind, terrain_registry);
    }

    grid
}

pub fn loaded_structure_footprint(
    grid: &NavigationGrid,
    construction_catalog: &ConstructionCatalog,
    structure_kind: &str,
    position: crate::gameplay::world::GridPosition,
) -> Result<RasterizedFootprint, crate::gameplay::construction::catalog::ConstructionLookupError> {
    let footprint = try_building_footprint(
        construction_catalog,
        BuildingContentId::from(structure_kind),
        position,
        grid.cell_size(),
    )?;

    Ok(grid.rasterize_footprint(footprint))
}
