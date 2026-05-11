use super::{CropCatalog, CropId, FieldFootprint};
use crate::gameplay::world::{
    GridPosition, NavigationBlocker, NavigationGrid, TerrainKind, TerrainRegistry,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedFieldPlacement {
    pub settlement: Entity,
    pub crop: CropId,
    pub footprint: FieldFootprint,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedFieldPlacement {
    pub request: ProposedFieldPlacement,
    pub interaction_cells: Vec<GridPosition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldPlacementContext<'a> {
    pub crop_catalog: &'a CropCatalog,
    pub navigation: &'a NavigationGrid,
    pub settlements: &'a [Entity],
    pub existing_fields: &'a [FieldFootprint],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldPlacementFailureReason {
    MissingSettlement,
    OutOfBounds,
    BlockedByTerrain(TerrainKind),
    BlockedByBuilding,
    BlockedByConstructionSite,
    BlockedByResourceNode,
    BlockedByExistingField,
    UnknownCrop,
    FieldTooSmall { actual: u32, min: u32 },
    FieldTooLarge { actual: u32, max: u32 },
    NoReachableInteractionFringe,
}

impl std::fmt::Display for FieldPlacementFailureReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingSettlement => f.write_str("field placement missing settlement"),
            Self::OutOfBounds => f.write_str("field placement is out of bounds"),
            Self::BlockedByTerrain(terrain) => write!(
                f,
                "field placement blocked by terrain: {}",
                TerrainRegistry::shared().display_key(*terrain)
            ),
            Self::BlockedByBuilding => f.write_str("field placement blocked by existing building"),
            Self::BlockedByConstructionSite => {
                f.write_str("field placement blocked by construction site")
            }
            Self::BlockedByResourceNode => f.write_str("field placement blocked by resource node"),
            Self::BlockedByExistingField => {
                f.write_str("field placement blocked by existing field")
            }
            Self::UnknownCrop => f.write_str("field placement crop is unknown"),
            Self::FieldTooSmall { actual, min } => {
                write!(f, "field placement has {actual} cells; minimum is {min}")
            }
            Self::FieldTooLarge { actual, max } => {
                write!(f, "field placement has {actual} cells; maximum is {max}")
            }
            Self::NoReachableInteractionFringe => {
                f.write_str("field placement has no reachable interaction fringe")
            }
        }
    }
}

impl std::error::Error for FieldPlacementFailureReason {}

pub fn validate_field_placement(
    context: &FieldPlacementContext<'_>,
    request: ProposedFieldPlacement,
) -> Result<ValidatedFieldPlacement, FieldPlacementFailureReason> {
    if !context.settlements.contains(&request.settlement) {
        return Err(FieldPlacementFailureReason::MissingSettlement);
    }

    if request.footprint.is_empty() {
        return Err(FieldPlacementFailureReason::OutOfBounds);
    }

    let crop = context
        .crop_catalog
        .try_definition(request.crop)
        .ok_or(FieldPlacementFailureReason::UnknownCrop)?;
    let area = request.footprint.area();
    if area < crop.min_field_area {
        return Err(FieldPlacementFailureReason::FieldTooSmall {
            actual: area,
            min: crop.min_field_area,
        });
    }
    if area > crop.max_field_area {
        return Err(FieldPlacementFailureReason::FieldTooLarge {
            actual: area,
            max: crop.max_field_area,
        });
    }

    for cell in request.footprint.cells_iter() {
        match context.navigation.get(cell) {
            Some(crate::gameplay::world::TerrainCell::Walkable) => {}
            Some(crate::gameplay::world::TerrainCell::Blocked(NavigationBlocker::Terrain(
                blocker,
            ))) => return Err(FieldPlacementFailureReason::BlockedByTerrain(blocker)),
            Some(crate::gameplay::world::TerrainCell::Blocked(NavigationBlocker::Building)) => {
                return Err(FieldPlacementFailureReason::BlockedByBuilding);
            }
            Some(crate::gameplay::world::TerrainCell::Blocked(
                NavigationBlocker::ConstructionSite,
            )) => return Err(FieldPlacementFailureReason::BlockedByConstructionSite),
            Some(crate::gameplay::world::TerrainCell::Blocked(NavigationBlocker::ResourceNode)) => {
                return Err(FieldPlacementFailureReason::BlockedByResourceNode);
            }
            None => return Err(FieldPlacementFailureReason::OutOfBounds),
        }
    }

    if context
        .existing_fields
        .iter()
        .any(|existing| footprints_overlap(existing, &request.footprint))
    {
        return Err(FieldPlacementFailureReason::BlockedByExistingField);
    }

    let interaction_cells = request
        .footprint
        .interaction_fringe()
        .into_iter()
        .filter(|cell| context.navigation.is_walkable(*cell))
        .collect::<Vec<_>>();

    if interaction_cells.is_empty() {
        return Err(FieldPlacementFailureReason::NoReachableInteractionFringe);
    }

    Ok(ValidatedFieldPlacement {
        request,
        interaction_cells,
    })
}

fn footprints_overlap(left: &FieldFootprint, right: &FieldFootprint) -> bool {
    let left_cells = left.cells();
    let right_cells = right.cells();
    left_cells.iter().any(|cell| right_cells.contains(cell))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::ResourceCatalog;
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::world::{DynamicBlocker, GridRect, TerrainRegistry};

    fn settlement() -> Entity {
        Entity::from_raw_u32(1).expect("valid test entity")
    }

    fn placement(footprint: FieldFootprint) -> ProposedFieldPlacement {
        ProposedFieldPlacement {
            settlement: settlement(),
            crop: CropId::from_authored_key("barley"),
            footprint,
        }
    }

    fn context<'a>(
        crop_catalog: &'a CropCatalog,
        navigation: &'a NavigationGrid,
        settlements: &'a [Entity],
        existing_fields: &'a [FieldFootprint],
    ) -> FieldPlacementContext<'a> {
        FieldPlacementContext {
            crop_catalog,
            navigation,
            settlements,
            existing_fields,
        }
    }

    fn crop_catalog() -> CropCatalog {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        CropCatalog::load_from_assets(&resource_catalog).unwrap()
    }

    #[test]
    fn validation_accepts_clear_land() {
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        let settlements = [settlement()];
        let crop_catalog = crop_catalog();

        let validated = validate_field_placement(
            &context(&crop_catalog, &navigation, &settlements, &[]),
            placement(FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2))),
        )
        .expect("clear land should accept a field placement");

        assert!(!validated.interaction_cells.is_empty());
    }

    #[test]
    fn validation_rejects_missing_settlement() {
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        let settlements = [settlement()];
        let crop_catalog = crop_catalog();
        let request = ProposedFieldPlacement {
            settlement: Entity::from_raw_u32(99).expect("valid missing settlement entity"),
            crop: CropId::from_authored_key("barley"),
            footprint: FieldFootprint::rectangle(GridRect::new(1, 1, 2, 2)),
        };

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &navigation, &settlements, &[]),
                request
            ),
            Err(FieldPlacementFailureReason::MissingSettlement)
        );
    }

    #[test]
    fn validation_rejects_out_of_bounds_and_blocked_terrain() {
        let terrain_registry = TerrainRegistry::shared();
        let crop_catalog = crop_catalog();
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
            .terrain_rect(GridRect::new(3, 3, 1, 1), terrain_registry.water())
            .build();
        let settlements = [settlement()];

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &navigation, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(5, 5, 2, 2))),
            ),
            Err(FieldPlacementFailureReason::OutOfBounds)
        );

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &navigation, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(3, 3, 2, 2))),
            ),
            Err(FieldPlacementFailureReason::BlockedByTerrain(
                terrain_registry.water()
            ))
        );
    }

    #[test]
    fn validation_rejects_building_construction_and_resource_node_overlap() {
        let settlements = [settlement()];
        let crop_catalog = crop_catalog();
        let mut building_grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
            .building_cells(&[GridPosition::new(1, 1)])
            .build();
        let mut construction_grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
            .construction_cells(&[GridPosition::new(2, 2)])
            .build();
        let mut node_grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        node_grid.apply_dynamic_cells(&[GridPosition::new(3, 3)], DynamicBlocker::ResourceNode);

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &building_grid, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(1, 1, 2, 2))),
            ),
            Err(FieldPlacementFailureReason::BlockedByBuilding)
        );
        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &construction_grid, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2))),
            ),
            Err(FieldPlacementFailureReason::BlockedByConstructionSite)
        );
        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &node_grid, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(3, 3, 2, 2))),
            ),
            Err(FieldPlacementFailureReason::BlockedByResourceNode)
        );

        building_grid.clear_dynamic_blockers();
        construction_grid.clear_dynamic_blockers();
    }

    #[test]
    fn validation_rejects_existing_field_overlap() {
        let navigation = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
        let settlements = [settlement()];
        let crop_catalog = crop_catalog();
        let existing = [FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2))];

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &navigation, &settlements, &existing),
                placement(FieldFootprint::rectangle(GridRect::new(3, 3, 2, 2))),
            ),
            Err(FieldPlacementFailureReason::BlockedByExistingField)
        );
    }

    #[test]
    fn validation_rejects_no_reachable_interaction_cells() {
        let terrain_registry = TerrainRegistry::shared();
        let navigation = NavigationGridBuilder::new(UVec2::new(4, 4), 1)
            .terrain_rect(GridRect::new(0, 0, 4, 1), terrain_registry.boundary())
            .terrain_rect(GridRect::new(0, 3, 4, 1), terrain_registry.boundary())
            .terrain_rect(GridRect::new(0, 1, 1, 2), terrain_registry.boundary())
            .terrain_rect(GridRect::new(3, 1, 1, 2), terrain_registry.boundary())
            .build();
        let settlements = [settlement()];
        let crop_catalog = crop_catalog();

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &navigation, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(1, 1, 2, 2))),
            ),
            Err(FieldPlacementFailureReason::NoReachableInteractionFringe)
        );
    }

    #[test]
    fn validation_rejects_fields_outside_authored_area_limits() {
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 8), 1).build();
        let settlements = [settlement()];
        let crop_catalog = crop_catalog();

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &navigation, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(1, 1, 1, 3))),
            ),
            Err(FieldPlacementFailureReason::FieldTooSmall { actual: 3, min: 4 })
        );

        assert_eq!(
            validate_field_placement(
                &context(&crop_catalog, &navigation, &settlements, &[]),
                placement(FieldFootprint::rectangle(GridRect::new(1, 1, 5, 5))),
            ),
            Err(FieldPlacementFailureReason::FieldTooLarge {
                actual: 25,
                max: 24
            })
        );
    }
}
