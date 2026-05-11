use serde::Deserialize;
use strum::{Display, EnumIter};

use crate::gameplay::world::{GridPosition, GridRect, MapDimensions, SettlementSpawnSlot};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedSpawnRegionKind {
    SettlementStart { slot: SettlementSpawnSlot },
    WildlifeHabitat { family_id: &'static str },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, EnumIter, Display,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum GeneratedResourceBandKind {
    NearbySticks,
    NearbyFallenTimber,
    NearbyBerries,
    NearbyBarley,
    NearbyFishing,
    FartherSticks,
    FartherFallenTimber,
    FartherBerries,
    FartherBarley,
    FartherFishing,
    FrontierFallenTimber,
    FrontierBerries,
    FrontierBarley,
    FrontierFishing,
    FarStoneRidge,
}

impl GeneratedResourceBandKind {
    pub const fn node_id(self) -> &'static str {
        match self {
            Self::NearbySticks | Self::FartherSticks => "stick_scrub",
            Self::NearbyFallenTimber | Self::FartherFallenTimber | Self::FrontierFallenTimber => {
                "fallen_timber"
            }
            Self::NearbyBerries | Self::FartherBerries | Self::FrontierBerries => "berry_bush",
            Self::NearbyBarley | Self::FartherBarley | Self::FrontierBarley => "wild_barley_patch",
            Self::NearbyFishing | Self::FartherFishing | Self::FrontierFishing => "fishing_spot",
            Self::FarStoneRidge => "stone_outcrop_harvest",
        }
    }
}

pub const BOUNDED_WATERCOURSE_FAMILY_ID: &str = "bounded_watercourses_v1";
pub const SHORELINE_SHELF_WATERCOURSE_FAMILY_ID: &str = "shoreline_shelf_watercourses_v1";
pub const CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID: &str = "center_left_seeded_camp_v1";
pub const SHORELINE_SHELF_SEEDED_CAMP_CLEARING_FAMILY_ID: &str = "shoreline_shelf_seeded_camp_v1";
pub const SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID: &str = "split_forest_edges_v1";
pub const LATERAL_APPROACH_TRAVERSAL_CORRIDOR_FAMILY_ID: &str = "lateral_approach_corridors_v1";
pub const GENERATED_MINERAL_RIDGE_FAMILY_ID: &str = "generated_mineral_ridges_v1";
pub const PASS_SHELF_HIGHLAND_FAMILY_ID: &str = "pass_shelf_highlands_v1";
pub const FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID: &str = "forest_edge_browse_v1";
pub const WATERING_LANE_WILDLIFE_HABITAT_FAMILY_ID: &str = "watering_lane_cover_v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
pub enum GeneratedLayoutFamilyRole {
    #[strum(serialize = "watercourse")]
    Watercourse,
    #[strum(serialize = "starter clearing")]
    StarterClearing,
    #[strum(serialize = "traversal corridor")]
    TraversalCorridor,
    #[strum(serialize = "landmark")]
    Landmark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneratedLayoutFamilyRegistration {
    pub family_id: &'static str,
    pub role: GeneratedLayoutFamilyRole,
}

impl GeneratedLayoutFamilyRegistration {
    const fn new(family_id: &'static str, role: GeneratedLayoutFamilyRole) -> Self {
        Self { family_id, role }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratedLayoutFamilyRoleError {
    Unknown {
        family_id: Box<str>,
        expected_role: GeneratedLayoutFamilyRole,
    },
    WrongRole {
        family_id: Box<str>,
        expected_role: GeneratedLayoutFamilyRole,
        actual_role: GeneratedLayoutFamilyRole,
    },
}

impl fmt::Display for GeneratedLayoutFamilyRoleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown {
                family_id,
                expected_role,
            } => write!(f, "unknown {expected_role} family id `{family_id}`"),
            Self::WrongRole {
                family_id,
                expected_role,
                actual_role,
            } => write!(
                f,
                "layout family id `{family_id}` is registered as {actual_role}, expected {expected_role}"
            ),
        }
    }
}

impl std::error::Error for GeneratedLayoutFamilyRoleError {}

pub fn generated_layout_family_registration(
    family_id: &str,
) -> Option<GeneratedLayoutFamilyRegistration> {
    find_watercourse_family_registration(family_id)
        .map(|registration| registration.layout_registration())
        .or_else(|| {
            find_starter_clearing_family_registration(family_id)
                .map(|registration| registration.layout_registration())
        })
        .or_else(|| {
            find_traversal_corridor_family_registration(family_id)
                .map(|registration| registration.layout_registration())
        })
        .or_else(|| {
            find_mineral_ridge_family_registration(family_id)
                .map(|registration| registration.layout_registration())
        })
}

pub fn require_generated_layout_family_role(
    family_id: &str,
    expected_role: GeneratedLayoutFamilyRole,
) -> Result<GeneratedLayoutFamilyRegistration, GeneratedLayoutFamilyRoleError> {
    match generated_layout_family_registration(family_id) {
        Some(registration) if registration.role == expected_role => Ok(registration),
        Some(registration) => Err(GeneratedLayoutFamilyRoleError::WrongRole {
            family_id: family_id.into(),
            expected_role,
            actual_role: registration.role,
        }),
        None => Err(GeneratedLayoutFamilyRoleError::Unknown {
            family_id: family_id.into(),
            expected_role,
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneratedTopologyLayoutPolicy<'a> {
    pub watercourse_family_id: &'a str,
    pub starter_clearing_family_id: &'a str,
    pub traversal_corridor_family_id: &'a str,
    pub mineral_ridge_family_id: &'a str,
}

impl<'a> GeneratedTopologyLayoutPolicy<'a> {
    pub const fn new(
        watercourse_family_id: &'a str,
        starter_clearing_family_id: &'a str,
        traversal_corridor_family_id: &'a str,
        mineral_ridge_family_id: &'a str,
    ) -> Self {
        Self {
            watercourse_family_id,
            starter_clearing_family_id,
            traversal_corridor_family_id,
            mineral_ridge_family_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, EnumIter)]
#[serde(rename_all = "snake_case")]
pub enum GeneratedWildlifeLaneRule {
    OpenEdge,
    WateringLane,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWaterRegionLayout {
    pub name: Box<str>,
    pub terrain_id: Box<str>,
    pub footprint: GridRect,
}

impl GeneratedWaterRegionLayout {
    fn new(
        name: impl Into<Box<str>>,
        terrain_id: impl Into<Box<str>>,
        footprint: GridRect,
    ) -> Self {
        Self {
            name: name.into(),
            terrain_id: terrain_id.into(),
            footprint,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWatercourseLayout {
    pub family_id: Box<str>,
    pub archetype_id: Box<str>,
    pub regions: Box<[GeneratedWaterRegionLayout]>,
}

impl GeneratedWatercourseLayout {
    fn new(
        family_id: impl Into<Box<str>>,
        archetype_id: impl Into<Box<str>>,
        regions: impl Into<Box<[GeneratedWaterRegionLayout]>>,
    ) -> Self {
        Self {
            family_id: family_id.into(),
            archetype_id: archetype_id.into(),
            regions: regions.into(),
        }
    }

    pub fn footprints(&self) -> impl Iterator<Item = GridRect> + '_ {
        self.regions.iter().map(|region| region.footprint)
    }

    fn eastmost_x(&self) -> i32 {
        self.footprints()
            .map(|region| region.max_exclusive().x)
            .max()
            .unwrap_or_default()
    }

    fn nearest_region_to(&self, reference: GridPosition) -> GridRect {
        self.footprints()
            .min_by_key(|region| {
                let center = rect_center_cell(*region);
                (
                    center.manhattan_distance(reference),
                    center.0.y.abs_diff(reference.0.y),
                    center.0.x.abs_diff(reference.0.x),
                    region.min.y,
                    region.min.x,
                )
            })
            .expect("generated watercourse should include at least one region")
    }

    fn shoreline_candidates(&self, reference: GridPosition) -> Vec<GridPosition> {
        let mut positions = self
            .footprints()
            .flat_map(|region| shoreline_cells_for_region(region, reference))
            .collect::<Vec<_>>();
        positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        positions.dedup();
        positions
    }
}

pub fn default_mineral_ridge_family_for_traversal_corridor(
    traversal_corridor_family_id: &str,
) -> Option<&'static str> {
    find_traversal_corridor_family_registration(traversal_corridor_family_id)
        .map(|registration| registration.default_mineral_ridge_family_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedSpawnRegionLayout {
    pub name: Box<str>,
    pub area: GridRect,
    pub kind: GeneratedSpawnRegionKind,
}

impl GeneratedSpawnRegionLayout {
    pub fn settlement(
        name: impl Into<Box<str>>,
        area: GridRect,
        slot: SettlementSpawnSlot,
    ) -> Self {
        Self {
            name: name.into(),
            area,
            kind: GeneratedSpawnRegionKind::SettlementStart { slot },
        }
    }

    pub fn wildlife(name: impl Into<Box<str>>, area: GridRect, family_id: &'static str) -> Self {
        Self {
            name: name.into(),
            area,
            kind: GeneratedSpawnRegionKind::WildlifeHabitat { family_id },
        }
    }

    pub fn slot(&self) -> Option<SettlementSpawnSlot> {
        match self.kind {
            GeneratedSpawnRegionKind::SettlementStart { slot } => Some(slot),
            GeneratedSpawnRegionKind::WildlifeHabitat { .. } => None,
        }
    }

    pub fn is_wildlife_habitat(&self) -> bool {
        matches!(self.kind, GeneratedSpawnRegionKind::WildlifeHabitat { .. })
    }

    pub fn wildlife_family_id(&self) -> Option<&'static str> {
        match self.kind {
            GeneratedSpawnRegionKind::WildlifeHabitat { family_id } => Some(family_id),
            GeneratedSpawnRegionKind::SettlementStart { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedResourceBandLayout {
    pub kind: GeneratedResourceBandKind,
    pub positions: Box<[GridPosition]>,
}

impl GeneratedResourceBandLayout {
    pub fn new(kind: GeneratedResourceBandKind, positions: impl Into<Box<[GridPosition]>>) -> Self {
        Self {
            kind,
            positions: positions.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedForestMassRole {
    NorthEdge,
    NorthInterior,
    SouthEdge,
    SouthInterior,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedTimberStandComposition {
    Balanced,
    NorthDominant,
    SouthDominant,
}

impl GeneratedTimberStandComposition {
    fn for_seed(seed: u64) -> Self {
        match seed % 3 {
            0 => Self::Balanced,
            1 => Self::NorthDominant,
            _ => Self::SouthDominant,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Balanced => "balanced_split_v1",
            Self::NorthDominant => "north_dominant_v1",
            Self::SouthDominant => "south_dominant_v1",
        }
    }

    fn shrink_insets(self, role: GeneratedForestMassRole) -> (u32, u32, u32, u32) {
        match (self, role) {
            (Self::Balanced, GeneratedForestMassRole::NorthInterior)
            | (Self::Balanced, GeneratedForestMassRole::SouthInterior) => (1, 1, 1, 1),
            (Self::NorthDominant, GeneratedForestMassRole::NorthInterior) => (0, 1, 0, 1),
            (Self::NorthDominant, GeneratedForestMassRole::SouthInterior) => (2, 1, 1, 2),
            (Self::SouthDominant, GeneratedForestMassRole::NorthInterior) => (2, 1, 1, 2),
            (Self::SouthDominant, GeneratedForestMassRole::SouthInterior) => (0, 1, 0, 1),
            (_, _) => (1, 1, 1, 1),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedForestMassLayout {
    pub name: Box<str>,
    pub role: GeneratedForestMassRole,
    pub scenic_area: GridRect,
    pub timber_stand_area: Option<GridRect>,
}

impl GeneratedForestMassLayout {
    fn new(
        name: impl Into<Box<str>>,
        role: GeneratedForestMassRole,
        scenic_area: GridRect,
        timber_stand_area: Option<GridRect>,
    ) -> Self {
        Self {
            name: name.into(),
            role,
            scenic_area,
            timber_stand_area,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedTraversalCorridorLayout {
    pub name: Box<str>,
    pub area: GridRect,
}

impl GeneratedTraversalCorridorLayout {
    fn new(name: impl Into<Box<str>>, area: GridRect) -> Self {
        Self {
            name: name.into(),
            area,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
#[strum(serialize_all = "snake_case")]
pub enum GeneratedRegionCorridorKind {
    Compatibility,
    OpeningAccess,
    TraversalSpine,
    ResourceRoute,
    LandmarkRoute,
    BoundaryTransition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedRegionCorridorLayout {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: GeneratedRegionCorridorKind,
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub area: GridRect,
    pub chokepoint: GridPosition,
    pub tags: Box<[Box<str>]>,
}

impl GeneratedRegionCorridorLayout {
    pub fn new(
        name: impl Into<Box<str>>,
        kind: GeneratedRegionCorridorKind,
        from_region_id: impl Into<Box<str>>,
        to_region_id: impl Into<Box<str>>,
        area: GridRect,
        chokepoint: GridPosition,
    ) -> Self {
        let name = name.into();
        Self {
            id: stable_layout_id("region_corridor", name.as_ref()).into_boxed_str(),
            name,
            kind,
            from_region_id: from_region_id.into(),
            to_region_id: to_region_id.into(),
            area,
            chokepoint,
            tags: Box::default(),
        }
    }

    pub fn with_tags(mut self, tags: Box<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
#[strum(serialize_all = "snake_case")]
pub enum GeneratedBoundaryBarrierKind {
    WorldEdge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedBoundaryBarrierLayout {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: GeneratedBoundaryBarrierKind,
    pub region_id: Box<str>,
    pub area: GridRect,
    pub tags: Box<[Box<str>]>,
}

impl GeneratedBoundaryBarrierLayout {
    pub fn new(
        name: impl Into<Box<str>>,
        kind: GeneratedBoundaryBarrierKind,
        region_id: impl Into<Box<str>>,
        area: GridRect,
    ) -> Self {
        let name = name.into();
        Self {
            id: stable_layout_id("boundary_barrier", name.as_ref()).into_boxed_str(),
            name,
            kind,
            region_id: region_id.into(),
            area,
            tags: Box::default(),
        }
    }

    pub fn with_tags(mut self, tags: Box<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedLandmarkAnchorKind {
    PrimaryMaterialNode,
    SecondaryMaterialAnchor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedLandmarkAnchorLayout {
    pub name: Box<str>,
    pub kind: GeneratedLandmarkAnchorKind,
    pub position: GridPosition,
}

impl GeneratedLandmarkAnchorLayout {
    fn new(
        name: impl Into<Box<str>>,
        kind: GeneratedLandmarkAnchorKind,
        position: GridPosition,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            position,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedLandmarkRegionLayout {
    pub name: Box<str>,
    pub terrain_id: Box<str>,
    pub footprint: GridRect,
}

impl GeneratedLandmarkRegionLayout {
    fn new(
        name: impl Into<Box<str>>,
        terrain_id: impl Into<Box<str>>,
        footprint: GridRect,
    ) -> Self {
        Self {
            name: name.into(),
            terrain_id: terrain_id.into(),
            footprint,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedLandmarkFamilyLayout {
    pub family_id: Box<str>,
    pub archetype_id: Box<str>,
    pub name: Box<str>,
    pub regions: Box<[GeneratedLandmarkRegionLayout]>,
    pub anchors: Box<[GeneratedLandmarkAnchorLayout]>,
}

impl GeneratedLandmarkFamilyLayout {
    fn new(
        family_id: impl Into<Box<str>>,
        archetype_id: impl Into<Box<str>>,
        name: impl Into<Box<str>>,
        regions: impl Into<Box<[GeneratedLandmarkRegionLayout]>>,
        anchors: impl Into<Box<[GeneratedLandmarkAnchorLayout]>>,
    ) -> Self {
        Self {
            family_id: family_id.into(),
            archetype_id: archetype_id.into(),
            name: name.into(),
            regions: regions.into(),
            anchors: anchors.into(),
        }
    }

    pub fn footprints(&self) -> impl Iterator<Item = GridRect> + '_ {
        self.regions.iter().map(|region| region.footprint)
    }

    pub fn anchors_of_kind(
        &self,
        kind: GeneratedLandmarkAnchorKind,
    ) -> impl Iterator<Item = &GeneratedLandmarkAnchorLayout> {
        self.anchors
            .iter()
            .filter(move |anchor| anchor.kind == kind)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedBuildablePlateauLayout {
    pub name: Box<str>,
    pub area: GridRect,
}

impl GeneratedBuildablePlateauLayout {
    fn new(name: impl Into<Box<str>>, area: GridRect) -> Self {
        Self {
            name: name.into(),
            area,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
#[strum(serialize_all = "snake_case")]
pub enum GeneratedTopologyAnchorKind {
    StarterSitingCandidate,
    ShorelineFocus,
    CorridorApproach,
    LandmarkPull,
    ProtectedBasinFocus,
    FrontierBandFocus,
    RegionCorridorApproach,
    RegionCorridorChokepoint,
    WaterAccessLane,
    BoundaryGate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedTopologyAnchorLayout {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: GeneratedTopologyAnchorKind,
    pub position: GridPosition,
    pub region_id: Option<Box<str>>,
    pub related_region_id: Option<Box<str>>,
    pub tags: Box<[Box<str>]>,
}

impl GeneratedTopologyAnchorLayout {
    pub fn new(
        name: impl Into<Box<str>>,
        kind: GeneratedTopologyAnchorKind,
        position: GridPosition,
    ) -> Self {
        let name = name.into();
        Self {
            id: stable_layout_id("topology_anchor", name.as_ref()).into_boxed_str(),
            name,
            kind,
            position,
            region_id: None,
            related_region_id: None,
            tags: Box::default(),
        }
    }

    pub fn with_region(mut self, region_id: impl Into<Box<str>>) -> Self {
        self.region_id = Some(region_id.into());
        self
    }

    pub fn with_related_region(mut self, region_id: impl Into<Box<str>>) -> Self {
        self.related_region_id = Some(region_id.into());
        self
    }

    pub fn with_tags(mut self, tags: Box<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
#[strum(serialize_all = "snake_case")]
pub enum GeneratedTopologyRegionKind {
    FirstWaveBuildPlateau,
    ProtectedBasin,
    FrontierBand,
    WaterAccessLane,
    BoundaryBarrier,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedTopologyRegionLayout {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: GeneratedTopologyRegionKind,
    pub area: GridRect,
    pub region_id: Option<Box<str>>,
    pub tags: Box<[Box<str>]>,
}

impl GeneratedTopologyRegionLayout {
    pub fn new(
        name: impl Into<Box<str>>,
        kind: GeneratedTopologyRegionKind,
        area: GridRect,
    ) -> Self {
        let name = name.into();
        Self {
            id: stable_layout_id("topology_region", name.as_ref()).into_boxed_str(),
            name,
            kind,
            area,
            region_id: None,
            tags: Box::default(),
        }
    }

    pub fn with_region(mut self, region_id: impl Into<Box<str>>) -> Self {
        self.region_id = Some(region_id.into());
        self
    }

    pub fn with_tags(mut self, tags: Box<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedMacroLayout {
    pub map_dimensions: MapDimensions,
    pub starter_clearing: GridRect,
    pub starter_clearing_family_id: Box<str>,
    pub starter_clearing_variant_id: Box<str>,
    pub buildable_plateaus: Box<[GeneratedBuildablePlateauLayout]>,
    pub topology_anchors: Box<[GeneratedTopologyAnchorLayout]>,
    pub topology_regions: Box<[GeneratedTopologyRegionLayout]>,
    pub watercourse: GeneratedWatercourseLayout,
    pub forest_masses: Box<[GeneratedForestMassLayout]>,
    pub traversal_corridors: Box<[GeneratedTraversalCorridorLayout]>,
    pub region_corridors: Box<[GeneratedRegionCorridorLayout]>,
    pub boundary_barriers: Box<[GeneratedBoundaryBarrierLayout]>,
    pub timber_stand_composition: GeneratedTimberStandComposition,
    pub north_forest: GridRect,
    pub south_forest: GridRect,
    pub mineral_landmarks: Box<[GeneratedLandmarkFamilyLayout]>,
    pub spawn_regions: Box<[GeneratedSpawnRegionLayout]>,
    pub resource_bands: Box<[GeneratedResourceBandLayout]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneratedWildlifePlacement {
    pub habitat_area: GridRect,
    pub spawn_lane: GridRect,
    pub water_access: GridRect,
}

impl GeneratedMacroLayout {
    pub fn topology_anchors_of_kind(
        &self,
        kind: GeneratedTopologyAnchorKind,
    ) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors
            .iter()
            .filter(move |anchor| anchor.kind == kind)
    }

    pub fn topology_regions_of_kind(
        &self,
        kind: GeneratedTopologyRegionKind,
    ) -> impl Iterator<Item = &GeneratedTopologyRegionLayout> {
        self.topology_regions
            .iter()
            .filter(move |region| region.kind == kind)
    }

    pub fn starter_siting_candidate_anchors(
        &self,
    ) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(GeneratedTopologyAnchorKind::StarterSitingCandidate)
    }

    pub fn starter_siting_anchor_for_plateau(
        &self,
        plateau: GridRect,
    ) -> Option<&GeneratedTopologyAnchorLayout> {
        self.starter_siting_candidate_anchors()
            .find(|anchor| plateau.contains(anchor.position))
    }

    pub fn nearest_topology_anchor_of_kind(
        &self,
        kind: GeneratedTopologyAnchorKind,
        reference: GridPosition,
    ) -> Option<&GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(kind)
            .min_by_key(|anchor| anchor.position.manhattan_distance(reference))
    }

    pub fn shoreline_focus_anchors(&self) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(GeneratedTopologyAnchorKind::ShorelineFocus)
    }

    pub fn corridor_approach_anchors(
        &self,
    ) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(GeneratedTopologyAnchorKind::CorridorApproach)
    }

    pub fn frontier_band_focus_anchors(
        &self,
    ) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(GeneratedTopologyAnchorKind::FrontierBandFocus)
    }

    pub fn region_corridor_chokepoint_anchors(
        &self,
    ) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(GeneratedTopologyAnchorKind::RegionCorridorChokepoint)
    }

    pub fn boundary_gate_anchors(&self) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(GeneratedTopologyAnchorKind::BoundaryGate)
    }

    pub fn landmark_pull_anchors(&self) -> impl Iterator<Item = &GeneratedTopologyAnchorLayout> {
        self.topology_anchors_of_kind(GeneratedTopologyAnchorKind::LandmarkPull)
    }

    pub fn first_wave_build_plateaus(
        &self,
    ) -> impl Iterator<Item = &GeneratedTopologyRegionLayout> {
        self.topology_regions_of_kind(GeneratedTopologyRegionKind::FirstWaveBuildPlateau)
    }

    pub fn protected_basin_regions(&self) -> impl Iterator<Item = &GeneratedTopologyRegionLayout> {
        self.topology_regions_of_kind(GeneratedTopologyRegionKind::ProtectedBasin)
    }

    pub fn frontier_band_regions(&self) -> impl Iterator<Item = &GeneratedTopologyRegionLayout> {
        self.topology_regions_of_kind(GeneratedTopologyRegionKind::FrontierBand)
    }

    pub fn water_access_lane_regions(
        &self,
    ) -> impl Iterator<Item = &GeneratedTopologyRegionLayout> {
        self.topology_regions_of_kind(GeneratedTopologyRegionKind::WaterAccessLane)
    }

    pub fn wildlife_habitat_regions(&self) -> impl Iterator<Item = &GeneratedSpawnRegionLayout> {
        self.spawn_regions
            .iter()
            .filter(|region| region.is_wildlife_habitat())
    }

    pub fn wildlife_placement_for_habitat(
        &self,
        habitat: &GeneratedSpawnRegionLayout,
        lane_rule: GeneratedWildlifeLaneRule,
    ) -> GeneratedWildlifePlacement {
        let habitat_area = habitat.area;
        let habitat_center = rect_center_cell(habitat_area);
        let clearing_focus = self
            .nearest_topology_anchor_of_kind(
                GeneratedTopologyAnchorKind::CorridorApproach,
                habitat_center,
            )
            .or_else(|| {
                self.nearest_topology_anchor_of_kind(
                    GeneratedTopologyAnchorKind::RegionCorridorApproach,
                    habitat_center,
                )
            })
            .or_else(|| {
                self.nearest_topology_anchor_of_kind(
                    GeneratedTopologyAnchorKind::FrontierBandFocus,
                    habitat_center,
                )
            })
            .or_else(|| {
                self.nearest_topology_anchor_of_kind(
                    GeneratedTopologyAnchorKind::StarterSitingCandidate,
                    habitat_center,
                )
            })
            .map(|anchor| anchor.position)
            .unwrap_or_else(|| rect_center_cell(self.starter_clearing));
        let shoreline_focus = self
            .nearest_topology_anchor_of_kind(
                GeneratedTopologyAnchorKind::WaterAccessLane,
                habitat_center,
            )
            .or_else(|| {
                self.nearest_topology_anchor_of_kind(
                    GeneratedTopologyAnchorKind::ShorelineFocus,
                    habitat_center,
                )
            })
            .map(|anchor| anchor.position)
            .unwrap_or(habitat_center);
        let water_access_height = habitat_area.size.y.clamp(1, 4);
        let water_region = self
            .water_regions()
            .min_by_key(|region| {
                if region.contains(shoreline_focus) {
                    0
                } else {
                    rect_center_cell(*region).manhattan_distance(shoreline_focus)
                }
            })
            .unwrap_or_else(|| self.watercourse.nearest_region_to(habitat_center));
        let water_access =
            vertical_slice_centered_on(water_region, shoreline_focus, water_access_height);
        let water_center = rect_center_cell(water_access);
        let spawn_lane = match lane_rule {
            GeneratedWildlifeLaneRule::OpenEdge => {
                let spawn_lane_width = habitat_area.size.x.clamp(1, 2);
                let spawn_lane_height = habitat_area.size.y.clamp(2, 4);
                let lane_x = if habitat_center.0.x >= clearing_focus.0.x {
                    habitat_area.min.x
                } else {
                    habitat_area.max_exclusive().x
                        - i32::try_from(spawn_lane_width).unwrap_or_default()
                };
                let lane_y = clamp_rect_axis_start(
                    habitat_center.0.y - i32::try_from(spawn_lane_height / 2).unwrap_or_default(),
                    habitat_area.min.y,
                    habitat_area.max_exclusive().y
                        - i32::try_from(spawn_lane_height).unwrap_or_default(),
                );
                GridRect::new(lane_x, lane_y, spawn_lane_width, spawn_lane_height)
            }
            GeneratedWildlifeLaneRule::WateringLane => {
                let spawn_lane_width = habitat_area.size.x.clamp(2, 4);
                let spawn_lane_height = habitat_area.size.y.clamp(1, 2);
                let lane_y = clamp_rect_axis_start(
                    shoreline_focus.0.y - i32::try_from(spawn_lane_height / 2).unwrap_or_default(),
                    habitat_area.min.y,
                    habitat_area.max_exclusive().y
                        - i32::try_from(spawn_lane_height).unwrap_or_default(),
                );
                let lane_x = if shoreline_focus.0.x <= water_center.0.x {
                    habitat_area.min.x
                } else {
                    habitat_area.max_exclusive().x
                        - i32::try_from(spawn_lane_width).unwrap_or_default()
                };
                GridRect::new(lane_x, lane_y, spawn_lane_width, spawn_lane_height)
            }
        };

        GeneratedWildlifePlacement {
            habitat_area,
            spawn_lane,
            water_access,
        }
    }

    pub fn wildlife_placements(
        &self,
        lane_rule: GeneratedWildlifeLaneRule,
    ) -> impl Iterator<Item = GeneratedWildlifePlacement> + '_ {
        self.wildlife_habitat_regions()
            .map(move |region| self.wildlife_placement_for_habitat(region, lane_rule))
    }

    pub fn resource_band(
        &self,
        kind: GeneratedResourceBandKind,
    ) -> Option<&GeneratedResourceBandLayout> {
        self.resource_bands.iter().find(|band| band.kind == kind)
    }

    pub fn water_regions(&self) -> impl Iterator<Item = GridRect> + '_ {
        self.watercourse.footprints()
    }

    pub fn forest_mass(&self, role: GeneratedForestMassRole) -> Option<&GeneratedForestMassLayout> {
        self.forest_masses.iter().find(|mass| mass.role == role)
    }

    pub fn timber_stand_areas(&self) -> impl Iterator<Item = GridRect> + '_ {
        self.forest_masses
            .iter()
            .filter_map(|mass| mass.timber_stand_area)
    }

    pub fn stone_landmark(&self) -> &GeneratedLandmarkFamilyLayout {
        self.mineral_landmarks
            .first()
            .expect("generated macro layout should expose one stone landmark family")
    }

    pub fn stone_ridge_regions(&self) -> impl Iterator<Item = GridRect> + '_ {
        self.stone_landmark().footprints()
    }

    pub fn stone_resource_positions(&self) -> impl Iterator<Item = GridPosition> + '_ {
        self.material_anchor_positions(GeneratedLandmarkAnchorKind::PrimaryMaterialNode)
    }

    pub fn material_anchor_positions(
        &self,
        kind: GeneratedLandmarkAnchorKind,
    ) -> impl Iterator<Item = GridPosition> + '_ {
        self.mineral_landmarks
            .iter()
            .flat_map(move |landmark| landmark.anchors_of_kind(kind).map(|anchor| anchor.position))
    }

    pub fn primary_buildable_plateau(&self) -> GridRect {
        self.buildable_plateaus
            .first()
            .map(|plateau| plateau.area)
            .expect("generated macro layout should expose at least one buildable plateau")
    }

    pub fn buildable_plateau_containing_rect(
        &self,
        area: GridRect,
    ) -> Option<&GeneratedBuildablePlateauLayout> {
        self.buildable_plateaus
            .iter()
            .find(|plateau| plateau.area.contains_rect(area))
    }

    pub fn buildable_cells(&self) -> impl Iterator<Item = GridPosition> {
        let mut cells = self
            .buildable_plateaus
            .iter()
            .flat_map(|plateau| plateau.area.iter_cells())
            .collect::<Vec<_>>();
        cells.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        cells.dedup();
        cells.into_iter()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectInsets {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GeneratedStarterClearingLayout {
    family_id: Box<str>,
    variant_id: Box<str>,
    scenic_area: GridRect,
    buildable_plateaus: Box<[GeneratedBuildablePlateauLayout]>,
}

impl GeneratedStarterClearingLayout {
    fn primary_plateau(&self) -> GridRect {
        self.buildable_plateaus
            .first()
            .map(|plateau| plateau.area)
            .expect("generated starter clearing should expose at least one buildable plateau")
    }
}

const LAYOUT_SEED_INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;
const LAYOUT_SEED_MIX1: u64 = 0xbf58_476d_1ce4_e5b9;
const LAYOUT_SEED_MIX2: u64 = 0x94d0_49bb_1331_11eb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GeneratedWatercourseArchetype {
    EdgeRiver,
    CentralBend,
    BasinChannel,
}

impl GeneratedWatercourseArchetype {
    fn for_seed(seed: u64) -> Self {
        match seed % 3 {
            0 => Self::EdgeRiver,
            1 => Self::CentralBend,
            _ => Self::BasinChannel,
        }
    }

    const fn id(self) -> &'static str {
        match self {
            Self::EdgeRiver => "edge_river_v1",
            Self::CentralBend => "central_bend_v1",
            Self::BasinChannel => "basin_channel_v1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GeneratedMineralRidgeArchetype {
    EastWall,
    SplitSpurs,
    ShelfAndSpur,
}

impl GeneratedMineralRidgeArchetype {
    fn for_seed(seed: u64) -> Self {
        match seed % 3 {
            0 => Self::EastWall,
            1 => Self::SplitSpurs,
            _ => Self::ShelfAndSpur,
        }
    }

    const fn id(self) -> &'static str {
        match self {
            Self::EastWall => "east_wall_ridge_v1",
            Self::SplitSpurs => "split_spurs_ridge_v1",
            Self::ShelfAndSpur => "shelf_and_spur_ridge_v1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GeneratedStarterClearingArchetype {
    BroadOval,
    RiverShelf,
    OffsetCrescent,
    SplitPlateau,
}

impl GeneratedStarterClearingArchetype {
    fn for_seed(seed: u64) -> Self {
        match seed % 4 {
            0 => Self::BroadOval,
            1 => Self::RiverShelf,
            2 => Self::OffsetCrescent,
            _ => Self::SplitPlateau,
        }
    }

    const fn id(self) -> &'static str {
        match self {
            Self::BroadOval => "broad_oval_v1",
            Self::RiverShelf => "river_shelf_v1",
            Self::OffsetCrescent => "offset_crescent_v1",
            Self::SplitPlateau => "split_plateau_v1",
        }
    }
}

pub fn generate_macro_layout(
    dimensions: MapDimensions,
    boundary_thickness: u32,
    watercourse_family_id: &str,
    starter_clearing_family_id: &str,
    traversal_corridor_family_id: &str,
    seed: u64,
) -> GeneratedMacroLayout {
    let mineral_ridge_family_id =
        default_mineral_ridge_family_for_traversal_corridor(traversal_corridor_family_id)
            .unwrap_or_else(|| {
                panic!("unsupported traversal corridor family `{traversal_corridor_family_id}`")
            });
    generate_macro_layout_from_topology_policy(
        dimensions,
        boundary_thickness,
        GeneratedTopologyLayoutPolicy::new(
            watercourse_family_id,
            starter_clearing_family_id,
            traversal_corridor_family_id,
            mineral_ridge_family_id,
        ),
        seed,
    )
}

pub fn generate_macro_layout_from_topology_policy(
    dimensions: MapDimensions,
    boundary_thickness: u32,
    topology_policy: GeneratedTopologyLayoutPolicy<'_>,
    seed: u64,
) -> GeneratedMacroLayout {
    let cells_y = dimensions.cells.y as i32;
    let boundary = boundary_thickness as i32;
    let mut seed_sampler = LayoutSeedSampler::new(seed);
    let provisional_clearing_h = jitter_u32(
        (cells_y as f32 * 0.42) as u32,
        seed_sampler.next_inclusive_i32(-1, 1),
        12,
        15,
    );
    let provisional_clearing_top = jitter_i32(8, seed_sampler.next_inclusive_i32(-1, 1), 7, 9);

    let watercourse = generate_watercourse_layout(
        topology_policy.watercourse_family_id,
        boundary,
        cells_y,
        provisional_clearing_top,
        provisional_clearing_h,
        seed,
        &mut seed_sampler,
    );
    let starter_clearing = generate_starter_clearing_layout(
        topology_policy.starter_clearing_family_id,
        &watercourse,
        dimensions,
        boundary,
        seed,
        &mut seed_sampler,
    );
    let clearing = starter_clearing.scenic_area;
    let primary_plateau = starter_clearing.primary_plateau();
    let forest_topology = generate_forest_topology_layout(
        topology_policy.traversal_corridor_family_id,
        topology_policy.mineral_ridge_family_id,
        dimensions,
        boundary,
        clearing,
        &mut seed_sampler,
    );
    let north_forest = forest_topology.north_forest;
    let south_forest = forest_topology.south_forest;
    let north_timber_stand = forest_topology.north_timber_stand;
    let south_timber_stand = forest_topology.south_timber_stand;
    let timber_stand_composition = forest_topology.timber_stand_composition;
    let stone_landmark = forest_topology.stone_landmark;
    let stone_landmark_regions = stone_landmark.footprints().collect::<Vec<_>>();
    let [north_timber_corridor, south_timber_corridor] =
        timber_approach_corridors(forest_topology.traversal_corridors.as_ref());

    let north_edge_habitat = forest_edge_wildlife_habitat(north_forest, 2);
    let south_edge_habitat = forest_edge_wildlife_habitat(south_forest, 1);
    let north_watering_habitat = watering_lane_wildlife_habitat(north_forest, &watercourse);
    let south_watering_habitat = watering_lane_wildlife_habitat(south_forest, &watercourse);

    let clearing_max = clearing.max_exclusive();
    let primary_plateau_max = primary_plateau.max_exclusive();
    let farther_berry_strip_min_x = clearing.min.x + 4;
    let stone_landmark_left = stone_landmark_regions
        .iter()
        .map(|region| region.min.x)
        .min()
        .expect("stone landmark should include at least one region");
    let farther_berry_right_edge = south_forest.min.x.min(stone_landmark_left) - 3;
    let farther_berry_strip = GridRect::new(
        farther_berry_strip_min_x,
        clearing_max.y + 1,
        u32::try_from((farther_berry_right_edge - farther_berry_strip_min_x + 1).max(2))
            .unwrap_or(2),
        4,
    );
    let nearby_berry_anchor = clamp_point_to_rect(
        primary_plateau,
        primary_plateau.min.x + 1,
        primary_plateau_max.y - 1,
    );
    let farther_berry_anchor_a = clamp_point_to_rect(
        farther_berry_strip,
        farther_berry_strip.min.x,
        farther_berry_strip.min.y + 1,
    );
    let farther_berry_anchor_b = clamp_point_to_rect(
        farther_berry_strip,
        farther_berry_strip.max_exclusive().x - 1,
        farther_berry_strip.max_exclusive().y - 1,
    );
    let [nearby_fishing, farther_fishing_a, farther_fishing_b] =
        watercourse_fishing_positions(&watercourse, primary_plateau);
    let nearby_stick_zone = [
        forest_edge_anchor(north_forest, rect_center_cell(primary_plateau), 1),
        forest_edge_anchor(south_forest, rect_center_cell(primary_plateau), 1),
    ];
    let nearby_fallen_zone = [
        corridor_anchor_near_clearing(north_timber_corridor, clearing),
        corridor_anchor_near_clearing(south_timber_corridor, clearing),
    ];
    let farther_stick_zone = [
        corridor_anchor_midway_to_stand(north_timber_corridor, north_timber_stand),
        corridor_anchor_midway_to_stand(south_timber_corridor, south_timber_stand),
    ];
    let farther_fallen_zone = [
        corridor_anchor_toward_stand(north_timber_corridor, north_timber_stand),
        corridor_anchor_toward_stand(south_timber_corridor, south_timber_stand),
    ];
    let resource_bands = Box::from([
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::NearbySticks,
            nearby_stick_zone,
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::NearbyFallenTimber,
            nearby_fallen_zone,
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::NearbyBerries,
            [nearby_berry_anchor],
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::NearbyBarley,
            [nearby_berry_anchor],
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::NearbyFishing,
            [nearby_fishing],
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FartherSticks,
            farther_stick_zone,
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FartherFallenTimber,
            farther_fallen_zone,
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FartherBerries,
            [farther_berry_anchor_a, farther_berry_anchor_b],
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FartherBarley,
            [farther_berry_anchor_a, farther_berry_anchor_b],
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FartherFishing,
            [farther_fishing_a, farther_fishing_b],
        ),
        GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FarStoneRidge,
            stone_landmark
                .anchors_of_kind(GeneratedLandmarkAnchorKind::PrimaryMaterialNode)
                .map(|anchor| anchor.position)
                .collect::<Vec<_>>(),
        ),
    ]);

    let spawn_regions = Box::from([
        GeneratedSpawnRegionLayout::wildlife(
            "Northern Forest Edge Browse Habitat",
            north_edge_habitat,
            FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID,
        ),
        GeneratedSpawnRegionLayout::wildlife(
            "Northern Watering Lane Habitat",
            north_watering_habitat,
            WATERING_LANE_WILDLIFE_HABITAT_FAMILY_ID,
        ),
        GeneratedSpawnRegionLayout::wildlife(
            "Southern Forest Edge Browse Habitat",
            south_edge_habitat,
            FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID,
        ),
        GeneratedSpawnRegionLayout::wildlife(
            "Southern Watering Lane Habitat",
            south_watering_habitat,
            WATERING_LANE_WILDLIFE_HABITAT_FAMILY_ID,
        ),
    ]);
    let topology_regions = topology_regions(starter_clearing.buildable_plateaus.as_ref());
    let topology_anchors = topology_anchors(
        starter_clearing.buildable_plateaus.as_ref(),
        [
            ("Starter Water Access Focus", nearby_fishing),
            ("Upper Far Water Access Focus", farther_fishing_a),
            ("Lower Far Water Access Focus", farther_fishing_b),
        ],
        forest_topology.traversal_corridors.as_ref(),
        clearing,
        [&stone_landmark],
    );

    GeneratedMacroLayout {
        map_dimensions: dimensions,
        starter_clearing: clearing,
        starter_clearing_family_id: starter_clearing.family_id,
        starter_clearing_variant_id: starter_clearing.variant_id,
        buildable_plateaus: starter_clearing.buildable_plateaus,
        topology_anchors,
        topology_regions,
        watercourse,
        forest_masses: forest_topology.forest_masses,
        traversal_corridors: forest_topology.traversal_corridors,
        region_corridors: Box::default(),
        boundary_barriers: Box::default(),
        timber_stand_composition,
        north_forest,
        south_forest,
        mineral_landmarks: Box::from([stone_landmark]),
        spawn_regions,
        resource_bands,
    }
}

fn topology_regions(
    buildable_plateaus: &[GeneratedBuildablePlateauLayout],
) -> Box<[GeneratedTopologyRegionLayout]> {
    buildable_plateaus
        .iter()
        .map(|plateau| {
            GeneratedTopologyRegionLayout::new(
                plateau.name.clone(),
                GeneratedTopologyRegionKind::FirstWaveBuildPlateau,
                plateau.area,
            )
        })
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

fn topology_anchors(
    buildable_plateaus: &[GeneratedBuildablePlateauLayout],
    shoreline_focuses: [(&str, GridPosition); 3],
    traversal_corridors: &[GeneratedTraversalCorridorLayout],
    clearing: GridRect,
    landmark_families: [&GeneratedLandmarkFamilyLayout; 1],
) -> Box<[GeneratedTopologyAnchorLayout]> {
    let mut anchors = buildable_plateaus
        .iter()
        .map(|plateau| {
            GeneratedTopologyAnchorLayout::new(
                format!("{} Siting Candidate", plateau.name),
                GeneratedTopologyAnchorKind::StarterSitingCandidate,
                rect_center_cell(plateau.area),
            )
        })
        .collect::<Vec<_>>();
    anchors.extend(shoreline_focuses.into_iter().map(|(name, position)| {
        GeneratedTopologyAnchorLayout::new(
            name,
            GeneratedTopologyAnchorKind::ShorelineFocus,
            position,
        )
    }));
    anchors.extend(traversal_corridors.iter().map(|corridor| {
        GeneratedTopologyAnchorLayout::new(
            format!("{} Approach Target", corridor.name),
            GeneratedTopologyAnchorKind::CorridorApproach,
            corridor_anchor_near_clearing(corridor.area, clearing),
        )
    }));
    anchors.extend(landmark_families.into_iter().flat_map(|family| {
        family
            .anchors_of_kind(GeneratedLandmarkAnchorKind::PrimaryMaterialNode)
            .map(|anchor| {
                GeneratedTopologyAnchorLayout::new(
                    format!("{} {}", family.name, anchor.name),
                    GeneratedTopologyAnchorKind::LandmarkPull,
                    anchor.position,
                )
            })
            .collect::<Vec<_>>()
    }));
    anchors.into_boxed_slice()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GeneratedForestTopologyLayout {
    forest_masses: Box<[GeneratedForestMassLayout]>,
    traversal_corridors: Box<[GeneratedTraversalCorridorLayout]>,
    timber_stand_composition: GeneratedTimberStandComposition,
    north_forest: GridRect,
    south_forest: GridRect,
    north_timber_stand: GridRect,
    south_timber_stand: GridRect,
    stone_landmark: GeneratedLandmarkFamilyLayout,
}

type TraversalCorridorLayoutBuilder =
    fn(&str, MapDimensions, i32, GridRect, &mut LayoutSeedSampler) -> GeneratedForestTopologyLayout;

#[derive(Clone, Copy)]
struct GeneratedTraversalCorridorFamilyRegistration {
    family_id: &'static str,
    default_mineral_ridge_family_id: &'static str,
    build: TraversalCorridorLayoutBuilder,
}

impl GeneratedTraversalCorridorFamilyRegistration {
    const fn layout_registration(self) -> GeneratedLayoutFamilyRegistration {
        GeneratedLayoutFamilyRegistration::new(
            self.family_id,
            GeneratedLayoutFamilyRole::TraversalCorridor,
        )
    }
}

const TRAVERSAL_CORRIDOR_FAMILY_REGISTRATIONS: &[GeneratedTraversalCorridorFamilyRegistration] = &[
    GeneratedTraversalCorridorFamilyRegistration {
        family_id: SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
        default_mineral_ridge_family_id: GENERATED_MINERAL_RIDGE_FAMILY_ID,
        build: generate_split_forest_edges_layout,
    },
    GeneratedTraversalCorridorFamilyRegistration {
        family_id: LATERAL_APPROACH_TRAVERSAL_CORRIDOR_FAMILY_ID,
        default_mineral_ridge_family_id: PASS_SHELF_HIGHLAND_FAMILY_ID,
        build: generate_lateral_approach_layout,
    },
];

fn find_traversal_corridor_family_registration(
    family_id: &str,
) -> Option<&'static GeneratedTraversalCorridorFamilyRegistration> {
    TRAVERSAL_CORRIDOR_FAMILY_REGISTRATIONS
        .iter()
        .find(|registration| registration.family_id == family_id)
}

fn generate_forest_topology_layout(
    traversal_corridor_family_id: &str,
    mineral_ridge_family_id: &str,
    dimensions: MapDimensions,
    boundary: i32,
    clearing: GridRect,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedForestTopologyLayout {
    let registration = find_traversal_corridor_family_registration(traversal_corridor_family_id)
        .unwrap_or_else(|| {
            panic!("unsupported traversal corridor family `{traversal_corridor_family_id}`")
        });
    (registration.build)(
        mineral_ridge_family_id,
        dimensions,
        boundary,
        clearing,
        seed_sampler,
    )
}

type MineralRidgeLayoutBuilder =
    fn(MineralRidgeLayoutContext, u64, &mut LayoutSeedSampler) -> GeneratedLandmarkFamilyLayout;

#[derive(Clone, Copy)]
struct GeneratedMineralRidgeFamilyRegistration {
    family_id: &'static str,
    build: MineralRidgeLayoutBuilder,
}

impl GeneratedMineralRidgeFamilyRegistration {
    const fn layout_registration(self) -> GeneratedLayoutFamilyRegistration {
        GeneratedLayoutFamilyRegistration::new(self.family_id, GeneratedLayoutFamilyRole::Landmark)
    }
}

const MINERAL_RIDGE_FAMILY_REGISTRATIONS: &[GeneratedMineralRidgeFamilyRegistration] = &[
    GeneratedMineralRidgeFamilyRegistration {
        family_id: GENERATED_MINERAL_RIDGE_FAMILY_ID,
        build: build_seeded_mineral_ridge_layout,
    },
    GeneratedMineralRidgeFamilyRegistration {
        family_id: PASS_SHELF_HIGHLAND_FAMILY_ID,
        build: build_pass_shelf_highland_family_layout,
    },
];

fn find_mineral_ridge_family_registration(
    family_id: &str,
) -> Option<&'static GeneratedMineralRidgeFamilyRegistration> {
    MINERAL_RIDGE_FAMILY_REGISTRATIONS
        .iter()
        .find(|registration| registration.family_id == family_id)
}

fn build_generated_mineral_ridge_layout(
    family_id: &str,
    context: MineralRidgeLayoutContext,
    seed: u64,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedLandmarkFamilyLayout {
    let registration = find_mineral_ridge_family_registration(family_id)
        .unwrap_or_else(|| panic!("unsupported mineral ridge family `{family_id}`"));
    (registration.build)(context, seed, seed_sampler)
}

fn build_seeded_mineral_ridge_layout(
    context: MineralRidgeLayoutContext,
    seed: u64,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedLandmarkFamilyLayout {
    match GeneratedMineralRidgeArchetype::for_seed(seed) {
        GeneratedMineralRidgeArchetype::EastWall => {
            build_east_wall_mineral_ridge_layout(context, seed_sampler)
        }
        GeneratedMineralRidgeArchetype::SplitSpurs => {
            build_split_spurs_mineral_ridge_layout(context, seed_sampler)
        }
        GeneratedMineralRidgeArchetype::ShelfAndSpur => {
            build_shelf_and_spur_mineral_ridge_layout(context, seed_sampler)
        }
    }
}

fn build_pass_shelf_highland_family_layout(
    context: MineralRidgeLayoutContext,
    _seed: u64,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedLandmarkFamilyLayout {
    build_pass_shelf_highland_layout(context, seed_sampler)
}

fn generate_split_forest_edges_layout(
    mineral_ridge_family_id: &str,
    dimensions: MapDimensions,
    boundary: i32,
    clearing: GridRect,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedForestTopologyLayout {
    let cells_x = dimensions.cells.x as i32;
    let cells_y = dimensions.cells.y as i32;
    let forest_gap = seed_sampler.next_inclusive_i32(0, 1);
    let forest_x = clearing.max_exclusive().x + forest_gap;
    let forest_right_padding = jitter_i32(5, seed_sampler.next_inclusive_i32(-1, 1), 3, 5);
    let forest_zone_width =
        u32::try_from((cells_x - forest_x - boundary - forest_right_padding).max(10)).unwrap_or(10);
    let forest_zone_height = jitter_u32(
        (cells_y as f32 * 0.25) as u32,
        seed_sampler.next_inclusive_i32(-1, 1),
        6,
        8,
    );
    let mut north_zone = GridRect::new(
        forest_x,
        jitter_i32(
            boundary + 3,
            seed_sampler.next_inclusive_i32(-1, 1),
            boundary + 2,
            boundary + 4,
        ),
        forest_zone_width,
        forest_zone_height,
    );
    let mut south_zone = GridRect::new(
        forest_x,
        cells_y
            - boundary
            - forest_zone_height as i32
            - jitter_i32(3, seed_sampler.next_inclusive_i32(-1, 1), 2, 4),
        forest_zone_width,
        forest_zone_height,
    );

    let stone_ridge_height = 7;
    ensure_forest_stone_corridor(
        &mut north_zone,
        &mut south_zone,
        boundary,
        cells_y,
        stone_ridge_height,
    );

    let (edge_width, lane_width, _) = split_forest_zone_width(forest_zone_width, seed_sampler);
    let north_forest = GridRect::new(
        north_zone.min.x,
        north_zone.min.y,
        edge_width,
        north_zone.size.y,
    );
    let south_forest = GridRect::new(
        south_zone.min.x,
        south_zone.min.y,
        edge_width,
        south_zone.size.y,
    );
    let north_interior = inset_rect(
        north_zone,
        edge_width + lane_width,
        0,
        u32::try_from(seed_sampler.next_inclusive_i32(0, 1)).unwrap_or_default(),
        u32::try_from(seed_sampler.next_inclusive_i32(0, 1)).unwrap_or_default(),
    );
    let south_interior = inset_rect(
        south_zone,
        edge_width + lane_width,
        0,
        u32::try_from(seed_sampler.next_inclusive_i32(0, 1)).unwrap_or_default(),
        u32::try_from(seed_sampler.next_inclusive_i32(0, 1)).unwrap_or_default(),
    );
    let timber_stand_composition =
        GeneratedTimberStandComposition::for_seed(seed_sampler.next_u64());
    let north_timber_stand = timber_stand_rect(
        north_interior,
        timber_stand_composition,
        GeneratedForestMassRole::NorthInterior,
    );
    let south_timber_stand = timber_stand_rect(
        south_interior,
        timber_stand_composition,
        GeneratedForestMassRole::SouthInterior,
    );

    let north_zone_max_y = north_zone.max_exclusive().y;
    let south_zone_min_y = south_zone.min.y;
    let stone_context = MineralRidgeLayoutContext {
        dimensions,
        boundary,
        north_zone_max_y,
        south_zone_min_y,
        stone_ridge_height,
    };
    let stone_landmark = build_generated_mineral_ridge_layout(
        mineral_ridge_family_id,
        stone_context,
        seed_sampler.next_u64(),
        seed_sampler,
    );
    let stone_landmark_left = stone_landmark
        .footprints()
        .map(|region| region.min.x)
        .min()
        .expect("stone landmark should expose at least one region");

    let stone_corridor_left = north_forest.max_exclusive().x;
    let stone_corridor_right = stone_landmark_left.saturating_sub(1);
    let stone_corridor_width =
        u32::try_from((stone_corridor_right - stone_corridor_left + 1).max(2)).unwrap_or(2);
    let stone_corridor_height =
        u32::try_from((south_zone_min_y - north_zone_max_y - 1).max(1)).unwrap_or(1);

    GeneratedForestTopologyLayout {
        forest_masses: Box::from([
            GeneratedForestMassLayout::new(
                "Northern Forest Edge",
                GeneratedForestMassRole::NorthEdge,
                north_forest,
                None,
            ),
            GeneratedForestMassLayout::new(
                "Northern Interior Forest Mass",
                GeneratedForestMassRole::NorthInterior,
                north_interior,
                Some(north_timber_stand),
            ),
            GeneratedForestMassLayout::new(
                "Southern Forest Edge",
                GeneratedForestMassRole::SouthEdge,
                south_forest,
                None,
            ),
            GeneratedForestMassLayout::new(
                "Southern Interior Forest Mass",
                GeneratedForestMassRole::SouthInterior,
                south_interior,
                Some(south_timber_stand),
            ),
        ]),
        traversal_corridors: Box::from([
            GeneratedTraversalCorridorLayout::new(
                "Northern Timber Approach Corridor",
                GridRect::new(
                    north_forest.max_exclusive().x,
                    north_zone.min.y,
                    lane_width,
                    north_zone.size.y,
                ),
            ),
            GeneratedTraversalCorridorLayout::new(
                "Southern Timber Approach Corridor",
                GridRect::new(
                    south_forest.max_exclusive().x,
                    south_zone.min.y,
                    lane_width,
                    south_zone.size.y,
                ),
            ),
            GeneratedTraversalCorridorLayout::new(
                "Eastern Stone Approach Corridor",
                GridRect::new(
                    stone_corridor_left,
                    north_zone_max_y + 1,
                    stone_corridor_width,
                    stone_corridor_height,
                ),
            ),
        ]),
        timber_stand_composition,
        north_forest,
        south_forest,
        north_timber_stand,
        south_timber_stand,
        stone_landmark,
    }
}

fn generate_lateral_approach_layout(
    mineral_ridge_family_id: &str,
    dimensions: MapDimensions,
    boundary: i32,
    clearing: GridRect,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedForestTopologyLayout {
    let cells_x = dimensions.cells.x as i32;
    let cells_y = dimensions.cells.y as i32;
    let forest_gap = 1;
    let forest_right_padding = 1;
    let forest_x = clearing.max_exclusive().x + forest_gap;
    let forest_zone_width =
        u32::try_from((cells_x - forest_x - boundary - forest_right_padding).max(8)).unwrap_or(8);
    let forest_zone_height = jitter_u32(
        (cells_y as f32 * 0.28) as u32,
        seed_sampler.next_inclusive_i32(-1, 1),
        7,
        9,
    );
    let mut north_zone = GridRect::new(
        forest_x,
        jitter_i32(
            boundary + 2,
            seed_sampler.next_inclusive_i32(-1, 1),
            boundary + 2,
            boundary + 4,
        ),
        forest_zone_width,
        forest_zone_height,
    );
    let mut south_zone = GridRect::new(
        forest_x,
        cells_y
            - boundary
            - forest_zone_height as i32
            - jitter_i32(2, seed_sampler.next_inclusive_i32(-1, 1), 1, 3),
        forest_zone_width,
        forest_zone_height,
    );

    let stone_ridge_height = 7;
    ensure_forest_stone_corridor(
        &mut north_zone,
        &mut south_zone,
        boundary,
        cells_y,
        stone_ridge_height,
    );

    let (edge_width, lane_width, _) =
        split_lateral_forest_zone_width(forest_zone_width, seed_sampler);
    let north_forest = GridRect::new(
        north_zone.min.x,
        north_zone.min.y,
        edge_width + 1,
        north_zone.size.y,
    );
    let south_forest = GridRect::new(
        south_zone.min.x,
        south_zone.min.y,
        edge_width + 1,
        south_zone.size.y,
    );
    let north_interior = GridRect::new(
        north_zone.min.x + i32::try_from(edge_width + lane_width).unwrap_or_default(),
        north_zone.min.y + 1,
        north_zone
            .size
            .x
            .saturating_sub(edge_width.saturating_add(lane_width)),
        north_zone.size.y.saturating_sub(1),
    );
    let south_interior = GridRect::new(
        south_zone.min.x + i32::try_from(edge_width + lane_width).unwrap_or_default(),
        south_zone.min.y,
        south_zone
            .size
            .x
            .saturating_sub(edge_width.saturating_add(lane_width)),
        south_zone.size.y.saturating_sub(1),
    );
    let north_timber_stand = shrink_rect_with_min_size(north_interior, 0, 1, 1, 1, 4, 4);
    let south_timber_stand = shrink_rect_with_min_size(south_interior, 0, 1, 1, 1, 4, 4);
    let timber_stand_composition = GeneratedTimberStandComposition::Balanced;

    let north_zone_max_y = north_zone.max_exclusive().y;
    let south_zone_min_y = south_zone.min.y;
    let stone_context = MineralRidgeLayoutContext {
        dimensions,
        boundary,
        north_zone_max_y,
        south_zone_min_y,
        stone_ridge_height,
    };
    let stone_landmark = build_generated_mineral_ridge_layout(
        mineral_ridge_family_id,
        stone_context,
        seed_sampler.next_u64(),
        seed_sampler,
    );
    let stone_landmark_left = stone_landmark
        .footprints()
        .map(|region| region.min.x)
        .min()
        .expect("stone landmark should expose at least one region");
    let stone_corridor_left = north_forest.max_exclusive().x + 1;
    let stone_corridor_right = stone_landmark_left.saturating_sub(1);
    let stone_corridor_width =
        u32::try_from((stone_corridor_right - stone_corridor_left + 1).max(3)).unwrap_or(3);
    let stone_corridor_height =
        u32::try_from((south_zone_min_y - north_zone_max_y - 1).max(1)).unwrap_or(1);

    GeneratedForestTopologyLayout {
        forest_masses: Box::from([
            GeneratedForestMassLayout::new(
                "Northern Broad Forest Edge",
                GeneratedForestMassRole::NorthEdge,
                north_forest,
                None,
            ),
            GeneratedForestMassLayout::new(
                "Northern Lateral Interior Woods",
                GeneratedForestMassRole::NorthInterior,
                north_interior,
                Some(north_timber_stand),
            ),
            GeneratedForestMassLayout::new(
                "Southern Broad Forest Edge",
                GeneratedForestMassRole::SouthEdge,
                south_forest,
                None,
            ),
            GeneratedForestMassLayout::new(
                "Southern Lateral Interior Woods",
                GeneratedForestMassRole::SouthInterior,
                south_interior,
                Some(south_timber_stand),
            ),
        ]),
        traversal_corridors: Box::from([
            GeneratedTraversalCorridorLayout::new(
                "Northern Lateral Timber Lane",
                GridRect::new(
                    north_forest.max_exclusive().x,
                    north_zone.min.y + 1,
                    lane_width,
                    north_zone.size.y.saturating_sub(1),
                ),
            ),
            GeneratedTraversalCorridorLayout::new(
                "Southern Lateral Timber Lane",
                GridRect::new(
                    south_forest.max_exclusive().x,
                    south_zone.min.y,
                    lane_width,
                    south_zone.size.y.saturating_sub(1),
                ),
            ),
            GeneratedTraversalCorridorLayout::new(
                "Highland Pass Approach Corridor",
                GridRect::new(
                    stone_corridor_left,
                    north_zone_max_y + 1,
                    stone_corridor_width,
                    stone_corridor_height,
                ),
            ),
        ]),
        timber_stand_composition,
        north_forest,
        south_forest,
        north_timber_stand,
        south_timber_stand,
        stone_landmark,
    }
}

fn build_east_wall_mineral_ridge_layout(
    context: MineralRidgeLayoutContext,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedLandmarkFamilyLayout {
    let ridge = base_mineral_ridge_rect(
        context,
        jitter_u32(7, seed_sampler.next_inclusive_i32(-1, 0), 6, 7),
        seed_sampler.next_inclusive_i32(0, 2),
        seed_sampler,
    );
    let ridge_max = ridge.max_exclusive();

    GeneratedLandmarkFamilyLayout::new(
        GENERATED_MINERAL_RIDGE_FAMILY_ID,
        GeneratedMineralRidgeArchetype::EastWall.id(),
        "Eastern Stone Ridge",
        [GeneratedLandmarkRegionLayout::new(
            "Eastern Ridge Wall",
            "ridge",
            ridge,
        )],
        [
            GeneratedLandmarkAnchorLayout::new(
                "Northern Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(ridge, ridge.min.x, ridge.min.y + 1),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Southern Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(ridge, ridge.min.x, ridge_max.y - 2),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Central Spur Reserve",
                GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor,
                clamp_point_to_rect(ridge, ridge.max_exclusive().x - 1, ridge.min.y + 3),
            ),
        ],
    )
}

fn build_split_spurs_mineral_ridge_layout(
    context: MineralRidgeLayoutContext,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedLandmarkFamilyLayout {
    let ridge = base_mineral_ridge_rect(
        context,
        7,
        seed_sampler.next_inclusive_i32(0, 1),
        seed_sampler,
    );
    let upper = GridRect::new(ridge.min.x, ridge.min.y, ridge.size.x, 3);
    let lower = GridRect::new(
        ridge.min.x + 1,
        ridge.max_exclusive().y - 3,
        ridge.size.x.saturating_sub(1),
        3,
    );

    GeneratedLandmarkFamilyLayout::new(
        GENERATED_MINERAL_RIDGE_FAMILY_ID,
        GeneratedMineralRidgeArchetype::SplitSpurs.id(),
        "Split Stone Spurs",
        [
            GeneratedLandmarkRegionLayout::new("Upper Stone Spur", "ridge", upper),
            GeneratedLandmarkRegionLayout::new("Lower Stone Spur", "ridge", lower),
        ],
        [
            GeneratedLandmarkAnchorLayout::new(
                "Upper Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(upper, upper.min.x, upper.min.y + 1),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Lower Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(lower, lower.min.x, lower.max_exclusive().y - 2),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Split Ridge Reserve",
                GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor,
                clamp_point_to_rect(upper, upper.max_exclusive().x - 1, upper.min.y + 1),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Southern Spur Reserve",
                GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor,
                clamp_point_to_rect(lower, lower.max_exclusive().x - 1, lower.min.y + 1),
            ),
        ],
    )
}

fn build_shelf_and_spur_mineral_ridge_layout(
    context: MineralRidgeLayoutContext,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedLandmarkFamilyLayout {
    let ridge = base_mineral_ridge_rect(
        context,
        7,
        seed_sampler.next_inclusive_i32(1, 2),
        seed_sampler,
    );
    let shelf = GridRect::new(ridge.min.x, ridge.min.y + 1, ridge.size.x, 3);
    let spur = GridRect::new(
        ridge.min.x + 2,
        ridge.max_exclusive().y - 2,
        ridge.size.x.saturating_sub(2),
        2,
    );

    GeneratedLandmarkFamilyLayout::new(
        GENERATED_MINERAL_RIDGE_FAMILY_ID,
        GeneratedMineralRidgeArchetype::ShelfAndSpur.id(),
        "Stone Shelf and Spur",
        [
            GeneratedLandmarkRegionLayout::new("Stone Shelf", "shelf", shelf),
            GeneratedLandmarkRegionLayout::new("Stone Spur", "ridge", spur),
        ],
        [
            GeneratedLandmarkAnchorLayout::new(
                "Shelf Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(shelf, shelf.min.x, shelf.min.y + 1),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Spur Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(spur, spur.min.x, spur.min.y),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Shelf Reserve Anchor",
                GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor,
                clamp_point_to_rect(shelf, shelf.max_exclusive().x - 1, shelf.min.y + 1),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Eastern Spur Reserve",
                GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor,
                clamp_point_to_rect(spur, spur.max_exclusive().x - 1, spur.min.y),
            ),
        ],
    )
}

fn build_pass_shelf_highland_layout(
    context: MineralRidgeLayoutContext,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedLandmarkFamilyLayout {
    let highland = base_mineral_ridge_rect(
        context,
        jitter_u32(8, seed_sampler.next_inclusive_i32(0, 1), 7, 8),
        seed_sampler.next_inclusive_i32(0, 1),
        seed_sampler,
    );
    let bluff = GridRect::new(
        highland.max_exclusive().x - 2,
        highland.min.y,
        2,
        highland.size.y,
    );
    let shelf = GridRect::new(
        highland.min.x,
        highland.min.y + 1,
        highland.size.x.saturating_sub(4),
        3,
    );
    let pass = GridRect::new(highland.min.x + 2, highland.min.y + 4, 2, 2);
    let spur = GridRect::new(
        highland.min.x + 1,
        highland.max_exclusive().y - 2,
        highland.size.x.saturating_sub(4),
        2,
    );

    GeneratedLandmarkFamilyLayout::new(
        PASS_SHELF_HIGHLAND_FAMILY_ID,
        "high_pass_shelf_v1",
        "High Pass Shelf",
        [
            GeneratedLandmarkRegionLayout::new("Boundary Bluff Wall", "boundary_bluff", bluff),
            GeneratedLandmarkRegionLayout::new("Highland Shelf", "shelf", shelf),
            GeneratedLandmarkRegionLayout::new("High Pass", "pass", pass),
            GeneratedLandmarkRegionLayout::new("Lower Spur", "ridge", spur),
        ],
        [
            GeneratedLandmarkAnchorLayout::new(
                "Shelf Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(shelf, shelf.min.x, shelf.min.y + 1),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Spur Stone Pull",
                GeneratedLandmarkAnchorKind::PrimaryMaterialNode,
                clamp_point_to_rect(spur, spur.min.x, spur.min.y),
            ),
            GeneratedLandmarkAnchorLayout::new(
                "Pass Overlook Reserve",
                GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor,
                clamp_point_to_rect(pass, pass.max_exclusive().x - 1, pass.min.y),
            ),
        ],
    )
}

fn timber_stand_rect(
    interior: GridRect,
    composition: GeneratedTimberStandComposition,
    role: GeneratedForestMassRole,
) -> GridRect {
    let (left, right, top, bottom) = composition.shrink_insets(role);
    shrink_rect_with_min_size(interior, left, right, top, bottom, 4, 4)
}

fn timber_approach_corridors(corridors: &[GeneratedTraversalCorridorLayout]) -> [GridRect; 2] {
    [
        corridors
            .first()
            .map(|corridor| corridor.area)
            .expect("generated forest layout should expose a northern timber corridor"),
        corridors
            .get(1)
            .map(|corridor| corridor.area)
            .expect("generated forest layout should expose a southern timber corridor"),
    ]
}

fn forest_edge_anchor(forest: GridRect, reference: GridPosition, x_inset: i32) -> GridPosition {
    clamp_point_to_rect(forest, forest.min.x + x_inset, reference.0.y)
}

fn corridor_anchor_near_clearing(corridor: GridRect, clearing: GridRect) -> GridPosition {
    let clearing_center = rect_center_cell(clearing);
    let y = if rect_center_cell(corridor).0.y <= clearing_center.0.y {
        corridor.max_exclusive().y - 1
    } else {
        corridor.min.y
    };
    clamp_point_to_rect(
        corridor,
        corridor.min.x + i32::try_from(corridor.size.x / 2).unwrap_or_default(),
        y,
    )
}

fn corridor_anchor_midway_to_stand(corridor: GridRect, stand: GridRect) -> GridPosition {
    let corridor_center = rect_center_cell(corridor);
    let stand_center = rect_center_cell(stand);
    clamp_point_to_rect(
        corridor,
        corridor_center.0.x,
        (corridor_center.0.y + stand_center.0.y) / 2,
    )
}

fn corridor_anchor_toward_stand(corridor: GridRect, stand: GridRect) -> GridPosition {
    clamp_point_to_rect(
        corridor,
        corridor.max_exclusive().x - 1,
        rect_center_cell(stand).0.y,
    )
}

fn base_mineral_ridge_rect(
    context: MineralRidgeLayoutContext,
    width: u32,
    east_padding: i32,
    seed_sampler: &mut LayoutSeedSampler,
) -> GridRect {
    let cells_x = context.dimensions.cells.x as i32;
    let cells_y = context.dimensions.cells.y as i32;
    let y = clamp_rect_axis_start(
        jitter_i32(
            (cells_y - context.stone_ridge_height) / 2 + 1,
            seed_sampler.next_inclusive_i32(-1, 1),
            context.north_zone_max_y + 1,
            context
                .south_zone_min_y
                .saturating_sub(context.stone_ridge_height)
                .saturating_sub(1),
        ),
        context.north_zone_max_y + 1,
        context
            .south_zone_min_y
            .saturating_sub(context.stone_ridge_height)
            .saturating_sub(1),
    );

    GridRect::new(
        cells_x - context.boundary - i32::try_from(width).unwrap_or_default() - east_padding,
        y,
        width,
        context.stone_ridge_height as u32,
    )
}

fn generate_starter_clearing_layout(
    starter_clearing_family_id: &str,
    watercourse: &GeneratedWatercourseLayout,
    dimensions: MapDimensions,
    boundary: i32,
    seed: u64,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedStarterClearingLayout {
    let registration = find_starter_clearing_family_registration(starter_clearing_family_id)
        .unwrap_or_else(|| {
            panic!("unsupported starter clearing family `{starter_clearing_family_id}`")
        });
    let mut context = StarterClearingLayoutContext {
        family_id: registration.family_id,
        watercourse,
        boundary,
        cells_x: dimensions.cells.x as i32,
        cells_y: dimensions.cells.y as i32,
        seed_sampler,
    };
    (registration.build)(&mut context, seed)
}

fn generate_watercourse_layout(
    watercourse_family_id: &str,
    boundary: i32,
    cells_y: i32,
    clearing_top: i32,
    clearing_height: u32,
    seed: u64,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedWatercourseLayout {
    let registration =
        find_watercourse_family_registration(watercourse_family_id).unwrap_or_else(|| {
            panic!("unsupported generated watercourse family `{watercourse_family_id}`")
        });
    (registration.build)(
        registration.family_id,
        boundary,
        cells_y,
        clearing_top,
        clearing_height,
        seed,
        seed_sampler,
    )
}

struct StarterClearingLayoutContext<'a> {
    family_id: &'a str,
    watercourse: &'a GeneratedWatercourseLayout,
    boundary: i32,
    cells_x: i32,
    cells_y: i32,
    seed_sampler: &'a mut LayoutSeedSampler,
}

#[derive(Clone, Copy)]
struct ScenicClearingProfile {
    width: RangeProfile<u32>,
    height: RangeProfile<u32>,
    base_top: i32,
    base_gap: i32,
}

#[derive(Clone, Copy)]
struct MineralRidgeLayoutContext {
    dimensions: MapDimensions,
    boundary: i32,
    north_zone_max_y: i32,
    south_zone_min_y: i32,
    stone_ridge_height: i32,
}

#[derive(Clone, Copy)]
struct RangeProfile<T> {
    base: T,
    min: T,
    max: T,
}

type StarterClearingLayoutBuilder =
    for<'a> fn(&mut StarterClearingLayoutContext<'a>, u64) -> GeneratedStarterClearingLayout;

#[derive(Clone, Copy)]
struct GeneratedStarterClearingFamilyRegistration {
    family_id: &'static str,
    build: StarterClearingLayoutBuilder,
}

impl GeneratedStarterClearingFamilyRegistration {
    const fn layout_registration(self) -> GeneratedLayoutFamilyRegistration {
        GeneratedLayoutFamilyRegistration::new(
            self.family_id,
            GeneratedLayoutFamilyRole::StarterClearing,
        )
    }
}

const STARTER_CLEARING_FAMILY_REGISTRATIONS: &[GeneratedStarterClearingFamilyRegistration] = &[
    GeneratedStarterClearingFamilyRegistration {
        family_id: CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
        build: build_center_left_seeded_camp_clearing_layout,
    },
    GeneratedStarterClearingFamilyRegistration {
        family_id: SHORELINE_SHELF_SEEDED_CAMP_CLEARING_FAMILY_ID,
        build: build_shoreline_shelf_seeded_camp_clearing_layout,
    },
];

fn find_starter_clearing_family_registration(
    family_id: &str,
) -> Option<&'static GeneratedStarterClearingFamilyRegistration> {
    STARTER_CLEARING_FAMILY_REGISTRATIONS
        .iter()
        .find(|registration| registration.family_id == family_id)
}

type WatercourseLayoutBuilder =
    fn(&str, i32, i32, i32, u32, u64, &mut LayoutSeedSampler) -> GeneratedWatercourseLayout;

#[derive(Clone, Copy)]
struct GeneratedWatercourseFamilyRegistration {
    family_id: &'static str,
    build: WatercourseLayoutBuilder,
}

impl GeneratedWatercourseFamilyRegistration {
    const fn layout_registration(self) -> GeneratedLayoutFamilyRegistration {
        GeneratedLayoutFamilyRegistration::new(
            self.family_id,
            GeneratedLayoutFamilyRole::Watercourse,
        )
    }
}

const WATERCOURSE_FAMILY_REGISTRATIONS: &[GeneratedWatercourseFamilyRegistration] = &[
    GeneratedWatercourseFamilyRegistration {
        family_id: BOUNDED_WATERCOURSE_FAMILY_ID,
        build: build_bounded_watercourse_family_layout,
    },
    GeneratedWatercourseFamilyRegistration {
        family_id: SHORELINE_SHELF_WATERCOURSE_FAMILY_ID,
        build: build_shoreline_shelf_watercourse_family_layout,
    },
];

fn find_watercourse_family_registration(
    family_id: &str,
) -> Option<&'static GeneratedWatercourseFamilyRegistration> {
    WATERCOURSE_FAMILY_REGISTRATIONS
        .iter()
        .find(|registration| registration.family_id == family_id)
}

impl<'a> StarterClearingLayoutContext<'a> {
    fn scenic_clearing_rect(&mut self, profile: ScenicClearingProfile) -> GridRect {
        let width = jitter_u32(
            profile.width.base,
            self.seed_sampler.next_inclusive_i32(-1, 1),
            profile.width.min,
            profile.width.max,
        );
        let height = jitter_u32(
            profile.height.base,
            self.seed_sampler.next_inclusive_i32(-1, 1),
            profile.height.min,
            profile.height.max,
        );
        let top = clamp_rect_axis_start(
            profile.base_top + self.seed_sampler.next_inclusive_i32(-1, 1),
            self.boundary + 5,
            self.cells_y - self.boundary - i32::try_from(height).unwrap_or_default() - 5,
        );
        let left = clamp_rect_axis_start(
            self.watercourse.eastmost_x()
                + profile.base_gap
                + self.seed_sampler.next_inclusive_i32(-1, 1),
            self.watercourse.eastmost_x() + 2,
            self.cells_x - self.boundary - i32::try_from(width).unwrap_or_default() - 9,
        );

        GridRect::new(left, top, width, height)
    }
}

fn build_center_left_seeded_camp_clearing_layout(
    context: &mut StarterClearingLayoutContext<'_>,
    seed: u64,
) -> GeneratedStarterClearingLayout {
    GeneratedStarterClearingArchetype::for_seed(seed).build_layout(context)
}

fn build_shoreline_shelf_seeded_camp_clearing_layout(
    context: &mut StarterClearingLayoutContext<'_>,
    _seed: u64,
) -> GeneratedStarterClearingLayout {
    build_shoreline_shelf_clearing_layout(context)
}

impl GeneratedStarterClearingArchetype {
    fn build_layout(
        self,
        context: &mut StarterClearingLayoutContext<'_>,
    ) -> GeneratedStarterClearingLayout {
        match self {
            Self::BroadOval => build_broad_oval_clearing_layout(context, self),
            Self::RiverShelf => build_river_shelf_clearing_layout(context, self),
            Self::OffsetCrescent => build_offset_crescent_clearing_layout(context, self),
            Self::SplitPlateau => build_split_plateau_clearing_layout(context, self),
        }
    }
}

fn build_bounded_watercourse_family_layout(
    watercourse_family_id: &str,
    boundary: i32,
    cells_y: i32,
    clearing_top: i32,
    clearing_height: u32,
    seed: u64,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedWatercourseLayout {
    GeneratedWatercourseArchetype::for_seed(seed).build_layout(
        watercourse_family_id,
        boundary,
        cells_y,
        clearing_top,
        clearing_height,
        seed_sampler,
    )
}

fn build_shoreline_shelf_watercourse_family_layout(
    watercourse_family_id: &str,
    boundary: i32,
    cells_y: i32,
    clearing_top: i32,
    clearing_height: u32,
    _seed: u64,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedWatercourseLayout {
    build_shoreline_shelf_watercourse_layout(
        watercourse_family_id,
        boundary,
        cells_y,
        clearing_top,
        clearing_height,
        seed_sampler,
    )
}

impl GeneratedWatercourseArchetype {
    fn build_layout(
        self,
        watercourse_family_id: &str,
        boundary: i32,
        cells_y: i32,
        clearing_top: i32,
        clearing_height: u32,
        seed_sampler: &mut LayoutSeedSampler,
    ) -> GeneratedWatercourseLayout {
        match self {
            Self::EdgeRiver => {
                build_edge_river_layout(watercourse_family_id, boundary, cells_y, seed_sampler)
            }
            Self::CentralBend => build_central_bend_layout(
                watercourse_family_id,
                boundary,
                cells_y,
                clearing_top,
                clearing_height,
                seed_sampler,
            ),
            Self::BasinChannel => build_basin_channel_layout(
                watercourse_family_id,
                boundary,
                cells_y,
                clearing_top,
                clearing_height,
                seed_sampler,
            ),
        }
    }
}

fn build_edge_river_layout(
    watercourse_family_id: &str,
    boundary: i32,
    cells_y: i32,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedWatercourseLayout {
    let river_width = jitter_u32(3, seed_sampler.next_inclusive_i32(0, 1), 3, 4);
    let river_x = boundary + seed_sampler.next_inclusive_i32(1, 2);
    let river = build_west_channel(boundary, cells_y, river_x, river_width, seed_sampler);

    GeneratedWatercourseLayout::new(
        watercourse_family_id,
        GeneratedWatercourseArchetype::EdgeRiver.id(),
        [GeneratedWaterRegionLayout::new(
            "Western Edge River",
            "water",
            river,
        )],
    )
}

fn build_central_bend_layout(
    watercourse_family_id: &str,
    boundary: i32,
    cells_y: i32,
    clearing_top: i32,
    clearing_height: u32,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedWatercourseLayout {
    let stem = build_west_channel(boundary, cells_y, boundary + 1, 3, seed_sampler);
    let bend_height = jitter_u32(3, seed_sampler.next_inclusive_i32(0, 1), 3, 4);
    let bend_width = jitter_u32(4, seed_sampler.next_inclusive_i32(0, 1), 4, 4);
    let bend_y = clamp_rect_axis_start(
        clearing_top
            + i32::try_from(clearing_height / 3).unwrap_or_default()
            + seed_sampler.next_inclusive_i32(-1, 1),
        stem.min.y + 3,
        stem.max_exclusive().y - i32::try_from(bend_height).unwrap_or_default() - 3,
    );
    let bend = GridRect::new(stem.max_exclusive().x - 1, bend_y, bend_width, bend_height);

    GeneratedWatercourseLayout::new(
        watercourse_family_id,
        GeneratedWatercourseArchetype::CentralBend.id(),
        [
            GeneratedWaterRegionLayout::new("Western River Stem", "water", stem),
            GeneratedWaterRegionLayout::new("Central Bend Reach", "pond", bend),
        ],
    )
}

fn build_basin_channel_layout(
    watercourse_family_id: &str,
    boundary: i32,
    cells_y: i32,
    clearing_top: i32,
    clearing_height: u32,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedWatercourseLayout {
    let channel = build_west_channel(boundary, cells_y, boundary + 1, 2, seed_sampler);
    let basin_height = jitter_u32(5, seed_sampler.next_inclusive_i32(0, 1), 5, 6);
    let basin_y = clamp_rect_axis_start(
        clearing_top + i32::try_from(clearing_height / 2).unwrap_or_default()
            - i32::try_from(basin_height / 2).unwrap_or_default()
            + seed_sampler.next_inclusive_i32(-1, 1),
        channel.min.y + 3,
        channel.max_exclusive().y - i32::try_from(basin_height).unwrap_or_default() - 3,
    );
    let basin = GridRect::new(channel.max_exclusive().x, basin_y, 4, basin_height);

    GeneratedWatercourseLayout::new(
        watercourse_family_id,
        GeneratedWatercourseArchetype::BasinChannel.id(),
        [
            GeneratedWaterRegionLayout::new("Western Channel", "water", channel),
            GeneratedWaterRegionLayout::new("Clearing Basin", "lake", basin),
        ],
    )
}

fn build_shoreline_shelf_watercourse_layout(
    watercourse_family_id: &str,
    boundary: i32,
    cells_y: i32,
    clearing_top: i32,
    clearing_height: u32,
    seed_sampler: &mut LayoutSeedSampler,
) -> GeneratedWatercourseLayout {
    let shoreline_width = jitter_u32(4, seed_sampler.next_inclusive_i32(0, 1), 4, 5);
    let shoreline = build_west_channel(
        boundary,
        cells_y,
        boundary + seed_sampler.next_inclusive_i32(1, 2),
        shoreline_width,
        seed_sampler,
    );
    let shelf_height = jitter_u32(5, seed_sampler.next_inclusive_i32(-1, 1), 4, 6);
    let shelf_y = clamp_rect_axis_start(
        clearing_top
            + i32::try_from(clearing_height / 3).unwrap_or_default()
            + seed_sampler.next_inclusive_i32(-1, 1),
        shoreline.min.y + 2,
        shoreline.max_exclusive().y - i32::try_from(shelf_height).unwrap_or_default() - 2,
    );
    let shelf = GridRect::new(shoreline.max_exclusive().x - 1, shelf_y, 5, shelf_height);
    let basin_height = jitter_u32(4, seed_sampler.next_inclusive_i32(0, 1), 4, 5);
    let basin_y = clamp_rect_axis_start(
        clearing_top
            + i32::try_from(clearing_height / 2).unwrap_or_default()
            + seed_sampler.next_inclusive_i32(-1, 1),
        shelf.min.y + 1,
        shoreline.max_exclusive().y - i32::try_from(basin_height).unwrap_or_default() - 1,
    );
    let basin = GridRect::new(shelf.max_exclusive().x - 2, basin_y, 4, basin_height);

    GeneratedWatercourseLayout::new(
        watercourse_family_id,
        "shoreline_shelf_v1",
        [
            GeneratedWaterRegionLayout::new("Western Shoreline", "water", shoreline),
            GeneratedWaterRegionLayout::new("Shelf Inlet", "pond", shelf),
            GeneratedWaterRegionLayout::new("Shore Basin", "lake", basin),
        ],
    )
}

fn build_broad_oval_clearing_layout(
    context: &mut StarterClearingLayoutContext<'_>,
    variant: GeneratedStarterClearingArchetype,
) -> GeneratedStarterClearingLayout {
    let scenic_area = context.scenic_clearing_rect(ScenicClearingProfile {
        width: RangeProfile {
            base: 17,
            min: 16,
            max: 18,
        },
        height: RangeProfile {
            base: 13,
            min: 12,
            max: 14,
        },
        base_top: 8,
        base_gap: 3,
    });
    let primary_plateau = inset_rect(scenic_area, 2, 2, 2, 2);

    starter_clearing_layout(
        context.family_id,
        variant.id(),
        scenic_area,
        [GeneratedBuildablePlateauLayout::new(
            "Central Buildable Plateau",
            primary_plateau,
        )],
    )
}

fn build_river_shelf_clearing_layout(
    context: &mut StarterClearingLayoutContext<'_>,
    variant: GeneratedStarterClearingArchetype,
) -> GeneratedStarterClearingLayout {
    let scenic_area = context.scenic_clearing_rect(ScenicClearingProfile {
        width: RangeProfile {
            base: 16,
            min: 15,
            max: 17,
        },
        height: RangeProfile {
            base: 12,
            min: 11,
            max: 13,
        },
        base_top: 8,
        base_gap: 2,
    });
    let primary_plateau = GridRect::new(
        scenic_area.min.x + 1,
        scenic_area.min.y + 1,
        scenic_area.size.x.saturating_sub(4),
        scenic_area.size.y.saturating_sub(3),
    );

    starter_clearing_layout(
        context.family_id,
        variant.id(),
        scenic_area,
        [GeneratedBuildablePlateauLayout::new(
            "River Shelf Plateau",
            primary_plateau,
        )],
    )
}

fn build_offset_crescent_clearing_layout(
    context: &mut StarterClearingLayoutContext<'_>,
    variant: GeneratedStarterClearingArchetype,
) -> GeneratedStarterClearingLayout {
    let scenic_area = context.scenic_clearing_rect(ScenicClearingProfile {
        width: RangeProfile {
            base: 18,
            min: 17,
            max: 19,
        },
        height: RangeProfile {
            base: 13,
            min: 12,
            max: 14,
        },
        base_top: 8,
        base_gap: 3,
    });
    let plateau_top = clamp_rect_axis_start(
        scenic_area.min.y + 2 + context.seed_sampler.next_inclusive_i32(-1, 1),
        scenic_area.min.y + 1,
        scenic_area.max_exclusive().y - 9,
    );
    let primary_plateau = GridRect::new(
        scenic_area.min.x + 2,
        plateau_top,
        scenic_area.size.x.saturating_sub(5),
        scenic_area.size.y.saturating_sub(4),
    );

    starter_clearing_layout(
        context.family_id,
        variant.id(),
        scenic_area,
        [GeneratedBuildablePlateauLayout::new(
            "Offset Crescent Plateau",
            primary_plateau,
        )],
    )
}

fn build_split_plateau_clearing_layout(
    context: &mut StarterClearingLayoutContext<'_>,
    variant: GeneratedStarterClearingArchetype,
) -> GeneratedStarterClearingLayout {
    let scenic_area = context.scenic_clearing_rect(ScenicClearingProfile {
        width: RangeProfile {
            base: 19,
            min: 19,
            max: 19,
        },
        height: RangeProfile {
            base: 14,
            min: 14,
            max: 15,
        },
        base_top: 8,
        base_gap: 3,
    });
    let primary_plateau = GridRect::new(scenic_area.min.x + 1, scenic_area.min.y + 1, 12, 9);
    let secondary_plateau = GridRect::new(
        scenic_area.max_exclusive().x - 6,
        scenic_area.max_exclusive().y - 5,
        6,
        4,
    );

    starter_clearing_layout(
        context.family_id,
        variant.id(),
        scenic_area,
        [
            GeneratedBuildablePlateauLayout::new("Primary Starter Plateau", primary_plateau),
            GeneratedBuildablePlateauLayout::new("Secondary Expansion Plateau", secondary_plateau),
        ],
    )
}

fn build_shoreline_shelf_clearing_layout(
    context: &mut StarterClearingLayoutContext<'_>,
) -> GeneratedStarterClearingLayout {
    let scenic_area = context.scenic_clearing_rect(ScenicClearingProfile {
        width: RangeProfile {
            base: 15,
            min: 14,
            max: 16,
        },
        height: RangeProfile {
            base: 12,
            min: 11,
            max: 13,
        },
        base_top: 7,
        base_gap: 1,
    });
    let upper_plateau = GridRect::new(
        scenic_area.min.x + 2,
        scenic_area.min.y + 1,
        scenic_area.size.x.saturating_sub(4),
        scenic_area.size.y.saturating_sub(7),
    );
    let lower_meadow = GridRect::new(
        scenic_area.min.x + 1,
        scenic_area.max_exclusive().y - 4,
        scenic_area.size.x.saturating_sub(6),
        3,
    );

    starter_clearing_layout(
        context.family_id,
        "shoreline_shelf_meadow_v1",
        scenic_area,
        [
            GeneratedBuildablePlateauLayout::new("Upper Shelf Plateau", upper_plateau),
            GeneratedBuildablePlateauLayout::new("Lower Shore Meadow", lower_meadow),
        ],
    )
}

fn build_west_channel(
    boundary: i32,
    cells_y: i32,
    x: i32,
    width: u32,
    seed_sampler: &mut LayoutSeedSampler,
) -> GridRect {
    let top = jitter_i32(
        boundary + 4,
        seed_sampler.next_inclusive_i32(-1, 1),
        boundary + 3,
        boundary + 5,
    );
    let bottom_padding = jitter_i32(4, seed_sampler.next_inclusive_i32(-1, 1), 3, 5);
    GridRect::new(
        x,
        top,
        width,
        u32::try_from((cells_y - top - boundary - bottom_padding).max(1)).unwrap_or(1),
    )
}

fn ensure_forest_stone_corridor(
    north_forest: &mut GridRect,
    south_forest: &mut GridRect,
    boundary: i32,
    cells_y: i32,
    stone_ridge_height: i32,
) {
    let minimum_gap = stone_ridge_height + 2;
    let current_gap = south_forest.min.y - north_forest.max_exclusive().y;
    if current_gap >= minimum_gap {
        return;
    }

    let needed_gap = minimum_gap - current_gap;
    let south_max_y = cells_y - boundary - south_forest.size.y as i32 - 2;
    let south_shift = needed_gap.min((south_max_y - south_forest.min.y).max(0));
    if south_shift > 0 {
        *south_forest = GridRect::new(
            south_forest.min.x,
            south_forest.min.y + south_shift,
            south_forest.size.x,
            south_forest.size.y,
        );
    }

    let remaining_gap = minimum_gap - (south_forest.min.y - north_forest.max_exclusive().y);
    if remaining_gap <= 0 {
        return;
    }

    let north_min_y = boundary + 2;
    let north_shift = remaining_gap.min((north_forest.min.y - north_min_y).max(0));
    if north_shift > 0 {
        *north_forest = GridRect::new(
            north_forest.min.x,
            north_forest.min.y - north_shift,
            north_forest.size.x,
            north_forest.size.y,
        );
    }
}

fn starter_clearing_layout(
    starter_clearing_family_id: &str,
    variant_id: impl Into<Box<str>>,
    scenic_area: GridRect,
    buildable_plateaus: impl Into<Box<[GeneratedBuildablePlateauLayout]>>,
) -> GeneratedStarterClearingLayout {
    GeneratedStarterClearingLayout {
        family_id: starter_clearing_family_id.into(),
        variant_id: variant_id.into(),
        scenic_area,
        buildable_plateaus: buildable_plateaus.into(),
    }
}

struct LayoutSeedSampler {
    state: u64,
}

impl LayoutSeedSampler {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(LAYOUT_SEED_INCREMENT);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(LAYOUT_SEED_MIX1);
        value = (value ^ (value >> 27)).wrapping_mul(LAYOUT_SEED_MIX2);
        value ^ (value >> 31)
    }

    fn next_inclusive_i32(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }

        let span = u64::try_from(max - min + 1).unwrap_or(1);
        min + i32::try_from(self.next_u64() % span).unwrap_or_default()
    }
}

fn jitter_i32(base: i32, delta: i32, min: i32, max: i32) -> i32 {
    clamp_rect_axis_start(base.saturating_add(delta), min, max)
}

fn jitter_u32(base: u32, delta: i32, min: u32, max: u32) -> u32 {
    if max <= min {
        return min;
    }

    let candidate = i64::from(base) + i64::from(delta);
    candidate.clamp(i64::from(min), i64::from(max)) as u32
}

fn stable_layout_id(prefix: &str, label: &str) -> String {
    let mut id = String::with_capacity(prefix.len() + label.len() + 1);
    id.push_str(prefix);
    id.push('_');
    for byte in label.bytes() {
        if byte.is_ascii_alphanumeric() {
            id.push(byte.to_ascii_lowercase() as char);
        } else if !id.ends_with('_') {
            id.push('_');
        }
    }
    id.trim_end_matches('_').to_string()
}

fn inset_rect(rect: GridRect, left: u32, right: u32, top: u32, bottom: u32) -> GridRect {
    GridRect::new(
        rect.min.x + i32::try_from(left).unwrap_or_default(),
        rect.min.y + i32::try_from(top).unwrap_or_default(),
        rect.size.x.saturating_sub(left.saturating_add(right)),
        rect.size.y.saturating_sub(top.saturating_add(bottom)),
    )
}

fn forest_edge_wildlife_habitat(forest: GridRect, top_inset: u32) -> GridRect {
    GridRect::new(
        forest.min.x + 1,
        forest.min.y + i32::try_from(top_inset).unwrap_or_default(),
        (forest.size.x as f32 * 0.8) as u32,
        (forest.size.y as f32 * 0.8) as u32,
    )
}

fn watering_lane_wildlife_habitat(
    forest: GridRect,
    watercourse: &GeneratedWatercourseLayout,
) -> GridRect {
    let habitat_width = if forest.size.x < 4 {
        forest.size.x.max(1)
    } else {
        forest.size.x.clamp(4, 6)
    };
    let habitat_height = if forest.size.y < 4 {
        forest.size.y.max(1)
    } else {
        forest.size.y.clamp(4, 6)
    };
    let water_access = vertical_slice_centered_on(
        watercourse.nearest_region_to(rect_center_cell(forest)),
        rect_center_cell(forest),
        habitat_height.min(4),
    );
    let mut top = clamp_rect_axis_start(
        rect_center_cell(water_access).0.y
            - i32::try_from(habitat_height / 2).unwrap_or_default()
            - 1,
        forest.min.y,
        forest.max_exclusive().y - i32::try_from(habitat_height).unwrap_or_default(),
    );
    let water_is_above_forest = rect_center_cell(water_access).0.y <= rect_center_cell(forest).0.y;
    if water_is_above_forest {
        top -= 1;
    } else {
        top += 1;
    }
    top = top.max(0);

    GridRect::new(forest.min.x + 1, top, habitat_width, habitat_height)
}

fn split_forest_zone_width(
    total_width: u32,
    seed_sampler: &mut LayoutSeedSampler,
) -> (u32, u32, u32) {
    let minimum_edge_width = 4;
    let minimum_interior_width = 4;
    let minimum_lane_width = 2;
    let maximum_lane_width = total_width
        .saturating_sub(minimum_edge_width + minimum_interior_width)
        .clamp(minimum_lane_width, 3);
    let lane_width = jitter_u32(
        2,
        seed_sampler.next_inclusive_i32(0, 1),
        minimum_lane_width,
        maximum_lane_width,
    );
    let maximum_edge_width = total_width
        .saturating_sub(lane_width + minimum_interior_width)
        .max(minimum_edge_width);
    let mut edge_width = jitter_u32(
        (total_width as f32 * 0.42) as u32,
        seed_sampler.next_inclusive_i32(-1, 1),
        minimum_edge_width,
        maximum_edge_width,
    );
    let mut interior_width = total_width.saturating_sub(edge_width + lane_width);
    if interior_width < minimum_interior_width {
        edge_width = total_width.saturating_sub(lane_width + minimum_interior_width);
        interior_width = minimum_interior_width;
    }

    (edge_width, lane_width, interior_width)
}

fn split_lateral_forest_zone_width(
    total_width: u32,
    seed_sampler: &mut LayoutSeedSampler,
) -> (u32, u32, u32) {
    let minimum_edge_width = 3;
    let minimum_interior_width = 4;
    let minimum_lane_width = 3;
    let maximum_lane_width = total_width
        .saturating_sub(minimum_edge_width + minimum_interior_width)
        .clamp(minimum_lane_width, 4);
    let lane_width = jitter_u32(
        3,
        seed_sampler.next_inclusive_i32(0, 1),
        minimum_lane_width,
        maximum_lane_width,
    );
    let maximum_edge_width = total_width
        .saturating_sub(lane_width + minimum_interior_width)
        .max(minimum_edge_width);
    let mut edge_width = jitter_u32(
        (total_width as f32 * 0.34) as u32,
        seed_sampler.next_inclusive_i32(-1, 1),
        minimum_edge_width,
        maximum_edge_width,
    );
    let mut interior_width = total_width.saturating_sub(edge_width + lane_width);
    if interior_width < minimum_interior_width {
        edge_width = total_width.saturating_sub(lane_width + minimum_interior_width);
        interior_width = minimum_interior_width;
    }

    (edge_width, lane_width, interior_width)
}

fn shrink_rect_with_min_size(
    rect: GridRect,
    left: u32,
    right: u32,
    top: u32,
    bottom: u32,
    minimum_width: u32,
    minimum_height: u32,
) -> GridRect {
    let horizontal_capacity = rect.size.x.saturating_sub(minimum_width);
    let applied_left = left.min(horizontal_capacity / 2);
    let applied_right = right.min(horizontal_capacity.saturating_sub(applied_left));
    let vertical_capacity = rect.size.y.saturating_sub(minimum_height);
    let applied_top = top.min(vertical_capacity / 2);
    let applied_bottom = bottom.min(vertical_capacity.saturating_sub(applied_top));

    inset_rect(
        rect,
        applied_left,
        applied_right,
        applied_top,
        applied_bottom,
    )
}

fn clamp_point_to_rect(rect: GridRect, x: i32, y: i32) -> GridPosition {
    let max = rect.max_exclusive();
    GridPosition::new(
        x.clamp(rect.min.x, max.x.saturating_sub(1)),
        y.clamp(rect.min.y, max.y.saturating_sub(1)),
    )
}

pub fn rect_center_cell(rect: GridRect) -> GridPosition {
    GridPosition::new(
        rect.min.x + i32::try_from(rect.size.x.saturating_sub(1) / 2).unwrap_or_default(),
        rect.min.y + i32::try_from(rect.size.y.saturating_sub(1) / 2).unwrap_or_default(),
    )
}

fn shoreline_cells_for_region(rect: GridRect, reference: GridPosition) -> Vec<GridPosition> {
    let shoreline_x = if rect_center_cell(rect).0.x <= reference.0.x {
        rect.max_exclusive().x - 1
    } else {
        rect.min.x
    };
    (rect.min.y..rect.max_exclusive().y)
        .map(|y| GridPosition::new(shoreline_x, y))
        .collect()
}

fn watercourse_fishing_positions(
    watercourse: &GeneratedWatercourseLayout,
    clearing: GridRect,
) -> [GridPosition; 3] {
    let clearing_center = rect_center_cell(clearing);
    let mut candidates = watercourse.shoreline_candidates(clearing_center);
    if candidates.len() < 3 {
        candidates = watercourse
            .footprints()
            .flat_map(|region| region.iter_cells())
            .collect::<Vec<_>>();
        candidates.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        candidates.dedup();
    }

    candidates.sort_unstable_by_key(|position| {
        (
            position.manhattan_distance(clearing_center),
            position.0.y.abs_diff(clearing_center.0.y),
            position.0.x.abs_diff(clearing_center.0.x),
            position.0.y,
            position.0.x,
        )
    });

    let nearby = *candidates
        .first()
        .expect("generated watercourse should provide at least one fishing candidate");
    let mut farther = candidates
        .iter()
        .copied()
        .rev()
        .filter(|position| *position != nearby)
        .take(2)
        .collect::<Vec<_>>();
    farther.sort_unstable_by_key(|position| {
        (
            position.manhattan_distance(clearing_center),
            position.0.y,
            position.0.x,
        )
    });

    [
        nearby,
        *farther
            .first()
            .expect("generated watercourse should provide a farther fishing candidate"),
        *farther
            .get(1)
            .expect("generated watercourse should provide two farther fishing candidates"),
    ]
}

fn vertical_slice_centered_on(rect: GridRect, center: GridPosition, height: u32) -> GridRect {
    let slice_height = height.min(rect.size.y).max(1);
    let max_y = rect.max_exclusive().y - i32::try_from(slice_height).unwrap_or_default();
    let min_y = clamp_rect_axis_start(
        center.0.y - i32::try_from(slice_height / 2).unwrap_or_default(),
        rect.min.y,
        max_y,
    );
    GridRect::new(rect.min.x, min_y, rect.size.x, slice_height)
}

fn clamp_rect_axis_start(value: i32, min: i32, max: i32) -> i32 {
    if max < min {
        min
    } else {
        value.clamp(min, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_family_registrations_classify_current_families() {
        assert_eq!(
            generated_layout_family_registration(BOUNDED_WATERCOURSE_FAMILY_ID),
            Some(GeneratedLayoutFamilyRegistration {
                family_id: BOUNDED_WATERCOURSE_FAMILY_ID,
                role: GeneratedLayoutFamilyRole::Watercourse,
            })
        );
        assert_eq!(
            generated_layout_family_registration(CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID),
            Some(GeneratedLayoutFamilyRegistration {
                family_id: CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
                role: GeneratedLayoutFamilyRole::StarterClearing,
            })
        );
        assert_eq!(
            generated_layout_family_registration(SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID),
            Some(GeneratedLayoutFamilyRegistration {
                family_id: SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
                role: GeneratedLayoutFamilyRole::TraversalCorridor,
            })
        );
        assert_eq!(
            generated_layout_family_registration(PASS_SHELF_HIGHLAND_FAMILY_ID),
            Some(GeneratedLayoutFamilyRegistration {
                family_id: PASS_SHELF_HIGHLAND_FAMILY_ID,
                role: GeneratedLayoutFamilyRole::Landmark,
            })
        );
        assert_eq!(
            default_mineral_ridge_family_for_traversal_corridor(
                SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID
            ),
            Some(GENERATED_MINERAL_RIDGE_FAMILY_ID)
        );
        assert_eq!(
            default_mineral_ridge_family_for_traversal_corridor(
                LATERAL_APPROACH_TRAVERSAL_CORRIDOR_FAMILY_ID
            ),
            Some(PASS_SHELF_HIGHLAND_FAMILY_ID)
        );
    }

    #[test]
    fn layout_family_role_validation_reports_missing_and_wrong_role() {
        let missing = require_generated_layout_family_role(
            "missing_family_v1",
            GeneratedLayoutFamilyRole::Watercourse,
        )
        .expect_err("missing family should fail validation");
        assert_eq!(
            missing.to_string(),
            "unknown watercourse family id `missing_family_v1`"
        );

        let wrong_role = require_generated_layout_family_role(
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            GeneratedLayoutFamilyRole::Watercourse,
        )
        .expect_err("wrong family role should fail validation");
        assert_eq!(
            wrong_role.to_string(),
            "layout family id `center_left_seeded_camp_v1` is registered as starter clearing, expected watercourse"
        );
    }

    fn assert_common_layout_invariants(layout: &GeneratedMacroLayout) {
        assert!(!layout.buildable_plateaus.is_empty());
        assert!(
            layout
                .starter_clearing
                .contains_rect(layout.primary_buildable_plateau())
        );
        assert_eq!(
            layout.first_wave_build_plateaus().count(),
            layout.buildable_plateaus.len()
        );

        let water_regions = layout.water_regions().collect::<Vec<_>>();
        assert!(!water_regions.is_empty());
        assert_eq!(layout.shoreline_focus_anchors().count(), 3);
        assert!(layout.shoreline_focus_anchors().all(|anchor| {
            water_regions
                .iter()
                .any(|water_region| water_region.contains(anchor.position))
        }));
        assert!(
            layout
                .starter_siting_candidate_anchors()
                .zip(layout.buildable_plateaus.iter())
                .all(|(anchor, plateau)| plateau.area.contains(anchor.position))
        );
        assert!(
            layout
                .wildlife_placements(GeneratedWildlifeLaneRule::WateringLane)
                .all(|placement| water_regions
                    .iter()
                    .any(|water_region| water_region.overlaps(placement.water_access)))
        );
        assert_eq!(layout.resource_bands.len(), 11);
    }

    #[test]
    fn generated_macro_layout_is_deterministic_and_valid() {
        let dimensions = MapDimensions::new(42, 30, 1);
        let layout = generate_macro_layout(
            dimensions,
            1,
            BOUNDED_WATERCOURSE_FAMILY_ID,
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
            0,
        );

        assert_common_layout_invariants(&layout);
        assert_eq!(layout.map_dimensions, dimensions);
        assert_eq!(
            layout.starter_clearing_family_id.as_ref(),
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID
        );
        assert!(!layout.buildable_plateaus.is_empty());
        assert!(
            layout
                .starter_clearing
                .contains_rect(layout.primary_buildable_plateau())
        );
        let build_plateau_regions = layout.first_wave_build_plateaus().collect::<Vec<_>>();
        assert_eq!(build_plateau_regions.len(), layout.buildable_plateaus.len());
        assert_eq!(
            build_plateau_regions
                .iter()
                .map(|region| (region.name.as_ref(), region.area))
                .collect::<Vec<_>>(),
            layout
                .buildable_plateaus
                .iter()
                .map(|plateau| (plateau.name.as_ref(), plateau.area))
                .collect::<Vec<_>>()
        );
        let siting_anchors = layout
            .starter_siting_candidate_anchors()
            .collect::<Vec<_>>();
        assert_eq!(siting_anchors.len(), layout.buildable_plateaus.len());
        for (anchor, plateau) in siting_anchors.iter().zip(layout.buildable_plateaus.iter()) {
            assert!(plateau.area.contains(anchor.position));
            assert!(anchor.name.contains(plateau.name.as_ref()));
        }

        let wildlife_habitats = layout.wildlife_habitat_regions().collect::<Vec<_>>();
        assert_eq!(
            wildlife_habitats
                .iter()
                .map(|region| {
                    (
                        region.name.as_ref(),
                        region.slot(),
                        region.wildlife_family_id(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                (
                    "Northern Forest Edge Browse Habitat",
                    None,
                    Some(FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID),
                ),
                (
                    "Northern Watering Lane Habitat",
                    None,
                    Some(WATERING_LANE_WILDLIFE_HABITAT_FAMILY_ID),
                ),
                (
                    "Southern Forest Edge Browse Habitat",
                    None,
                    Some(FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID),
                ),
                (
                    "Southern Watering Lane Habitat",
                    None,
                    Some(WATERING_LANE_WILDLIFE_HABITAT_FAMILY_ID),
                ),
            ]
        );

        assert!(
            wildlife_habitats
                .iter()
                .all(|habitat| !layout.starter_clearing.overlaps(habitat.area))
        );
        assert_eq!(
            layout
                .forest_masses
                .iter()
                .map(|mass| mass.role)
                .collect::<Vec<_>>(),
            vec![
                GeneratedForestMassRole::NorthEdge,
                GeneratedForestMassRole::NorthInterior,
                GeneratedForestMassRole::SouthEdge,
                GeneratedForestMassRole::SouthInterior,
            ]
        );
        let timber_stands = layout.timber_stand_areas().collect::<Vec<_>>();
        assert_eq!(timber_stands.len(), 2);
        assert!(layout.traversal_corridors.iter().all(|corridor| {
            timber_stands
                .iter()
                .all(|stand| !stand.overlaps(corridor.area))
        }));

        let water_regions = layout.water_regions().collect::<Vec<_>>();
        assert!(!water_regions.is_empty());
        let shoreline_focuses = layout.shoreline_focus_anchors().collect::<Vec<_>>();
        assert_eq!(shoreline_focuses.len(), 3);
        assert!(shoreline_focuses.iter().all(|anchor| {
            water_regions
                .iter()
                .copied()
                .any(|water_region| water_region.contains(anchor.position))
        }));
        let corridor_approaches = layout.corridor_approach_anchors().collect::<Vec<_>>();
        assert_eq!(corridor_approaches.len(), layout.traversal_corridors.len());
        for (anchor, corridor) in corridor_approaches
            .iter()
            .zip(layout.traversal_corridors.iter())
        {
            assert!(corridor.area.contains(anchor.position));
            assert!(anchor.name.contains(corridor.name.as_ref()));
        }
        let wildlife_placements = wildlife_habitats
            .iter()
            .map(|habitat| {
                let lane_rule = match habitat
                    .wildlife_family_id()
                    .expect("wildlife habitats should retain a family id")
                {
                    FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID => GeneratedWildlifeLaneRule::OpenEdge,
                    WATERING_LANE_WILDLIFE_HABITAT_FAMILY_ID => {
                        GeneratedWildlifeLaneRule::WateringLane
                    }
                    family_id => panic!("unexpected wildlife habitat family id `{family_id}`"),
                };
                layout.wildlife_placement_for_habitat(habitat, lane_rule)
            })
            .collect::<Vec<_>>();
        assert_eq!(wildlife_placements.len(), 4);
        for placement in wildlife_placements.iter().copied() {
            assert!(placement.habitat_area.contains_rect(placement.spawn_lane));
            assert!(
                water_regions
                    .iter()
                    .copied()
                    .any(|water_region| water_region.overlaps(placement.water_access))
            );
        }

        let nearby_sticks = layout
            .resource_band(GeneratedResourceBandKind::NearbySticks)
            .expect("nearby sticks should be generated");
        let far_sticks = layout
            .resource_band(GeneratedResourceBandKind::FartherSticks)
            .expect("farther sticks should be generated");
        let nearby_fishing = layout
            .resource_band(GeneratedResourceBandKind::NearbyFishing)
            .expect("nearby fishing should be generated");
        let far_fishing = layout
            .resource_band(GeneratedResourceBandKind::FartherFishing)
            .expect("farther fishing should be generated");
        let nearby_barley = layout
            .resource_band(GeneratedResourceBandKind::NearbyBarley)
            .expect("nearby barley should be generated");
        let far_barley = layout
            .resource_band(GeneratedResourceBandKind::FartherBarley)
            .expect("farther barley should be generated");
        let far_stone = layout
            .resource_band(GeneratedResourceBandKind::FarStoneRidge)
            .expect("stone ridge band should be generated");
        let stone_landmark = layout.stone_landmark();
        let clearing_center = GridPosition::new(
            layout.starter_clearing.min.x
                + i32::try_from(layout.starter_clearing.size.x.saturating_sub(1) / 2)
                    .unwrap_or_default(),
            layout.starter_clearing.min.y
                + i32::try_from(layout.starter_clearing.size.y.saturating_sub(1) / 2)
                    .unwrap_or_default(),
        );

        assert_eq!(layout.resource_bands.len(), 11);
        assert!(
            nearby_sticks
                .positions
                .iter()
                .map(|position| position.manhattan_distance(clearing_center))
                .min()
                .unwrap_or(u32::MAX)
                < far_sticks
                    .positions
                    .iter()
                    .map(|position| position.manhattan_distance(clearing_center))
                    .min()
                    .unwrap_or(u32::MAX)
        );
        assert!(
            nearby_fishing.positions[0].manhattan_distance(clearing_center)
                < far_fishing
                    .positions
                    .iter()
                    .map(|position| position.manhattan_distance(clearing_center))
                    .min()
                    .unwrap_or(u32::MAX)
        );
        assert!(
            nearby_barley
                .positions
                .iter()
                .map(|position| position.manhattan_distance(clearing_center))
                .min()
                .unwrap_or(u32::MAX)
                < far_barley
                    .positions
                    .iter()
                    .map(|position| position.manhattan_distance(clearing_center))
                    .min()
                    .unwrap_or(u32::MAX)
        );
        assert!(
            nearby_fishing
                .positions
                .iter()
                .chain(far_fishing.positions.iter())
                .all(|position| water_regions
                    .iter()
                    .any(|water_region| water_region.contains(*position)))
        );
        assert!(far_stone.positions.iter().all(|position| {
            stone_landmark
                .footprints()
                .any(|region| region.contains(*position))
        }));
        assert_eq!(
            far_stone.positions.as_ref(),
            layout.stone_resource_positions().collect::<Vec<_>>()
        );
        let landmark_pulls = layout.landmark_pull_anchors().collect::<Vec<_>>();
        assert_eq!(
            landmark_pulls
                .iter()
                .map(|anchor| anchor.position)
                .collect::<Vec<_>>(),
            layout.stone_resource_positions().collect::<Vec<_>>()
        );
        assert!(
            stone_landmark
                .anchors_of_kind(GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor)
                .count()
                >= 1
        );
        assert!(matches!(
            layout.timber_stand_composition,
            GeneratedTimberStandComposition::Balanced
                | GeneratedTimberStandComposition::NorthDominant
                | GeneratedTimberStandComposition::SouthDominant
        ));

        let layout2 = generate_macro_layout(
            dimensions,
            1,
            BOUNDED_WATERCOURSE_FAMILY_ID,
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
            0,
        );
        assert_eq!(layout, layout2);
    }

    #[test]
    fn shoreline_shelf_layout_family_is_deterministic_and_valid() {
        let dimensions = MapDimensions::new(42, 30, 1);
        let layout = generate_macro_layout(
            dimensions,
            1,
            SHORELINE_SHELF_WATERCOURSE_FAMILY_ID,
            SHORELINE_SHELF_SEEDED_CAMP_CLEARING_FAMILY_ID,
            SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
            7,
        );

        assert_common_layout_invariants(&layout);
        assert_eq!(layout.map_dimensions, dimensions);
        assert_eq!(
            layout.watercourse.family_id.as_ref(),
            SHORELINE_SHELF_WATERCOURSE_FAMILY_ID
        );
        assert_eq!(
            layout.starter_clearing_family_id.as_ref(),
            SHORELINE_SHELF_SEEDED_CAMP_CLEARING_FAMILY_ID
        );
        assert_eq!(
            layout.watercourse.archetype_id.as_ref(),
            "shoreline_shelf_v1"
        );
        assert_eq!(
            layout.starter_clearing_variant_id.as_ref(),
            "shoreline_shelf_meadow_v1"
        );
        assert_eq!(layout.buildable_plateaus.len(), 2);

        let layout2 = generate_macro_layout(
            dimensions,
            1,
            SHORELINE_SHELF_WATERCOURSE_FAMILY_ID,
            SHORELINE_SHELF_SEEDED_CAMP_CLEARING_FAMILY_ID,
            SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
            7,
        );
        assert_eq!(layout, layout2);
    }

    #[test]
    fn supported_opening_families_produce_distinct_silhouettes() {
        let dimensions = MapDimensions::new(42, 30, 1);
        let bounded = generate_macro_layout(
            dimensions,
            1,
            BOUNDED_WATERCOURSE_FAMILY_ID,
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
            7,
        );
        let shoreline = generate_macro_layout(
            dimensions,
            1,
            SHORELINE_SHELF_WATERCOURSE_FAMILY_ID,
            SHORELINE_SHELF_SEEDED_CAMP_CLEARING_FAMILY_ID,
            SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
            7,
        );

        assert_ne!(
            bounded.watercourse.family_id,
            shoreline.watercourse.family_id
        );
        assert_ne!(
            bounded.starter_clearing_family_id,
            shoreline.starter_clearing_family_id
        );
        assert_ne!(
            bounded.water_regions().collect::<Vec<_>>(),
            shoreline.water_regions().collect::<Vec<_>>()
        );
        assert_ne!(bounded.starter_clearing, shoreline.starter_clearing);
        assert_ne!(
            bounded
                .buildable_plateaus
                .iter()
                .map(|plateau| plateau.area)
                .collect::<Vec<_>>(),
            shoreline
                .buildable_plateaus
                .iter()
                .map(|plateau| plateau.area)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn lateral_approach_corridor_family_is_deterministic_and_valid() {
        let dimensions = MapDimensions::new(42, 30, 1);
        let layout = generate_macro_layout(
            dimensions,
            1,
            BOUNDED_WATERCOURSE_FAMILY_ID,
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            LATERAL_APPROACH_TRAVERSAL_CORRIDOR_FAMILY_ID,
            19,
        );

        assert_common_layout_invariants(&layout);
        assert_eq!(layout.map_dimensions, dimensions);
        assert_eq!(
            layout.watercourse.family_id.as_ref(),
            BOUNDED_WATERCOURSE_FAMILY_ID
        );
        assert_eq!(
            layout.starter_clearing_family_id.as_ref(),
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID
        );
        assert_eq!(
            layout.stone_landmark().family_id.as_ref(),
            PASS_SHELF_HIGHLAND_FAMILY_ID
        );
        assert_eq!(
            layout.stone_landmark().archetype_id.as_ref(),
            "high_pass_shelf_v1"
        );
        assert_eq!(layout.traversal_corridors.len(), 3);

        let layout2 = generate_macro_layout(
            dimensions,
            1,
            BOUNDED_WATERCOURSE_FAMILY_ID,
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            LATERAL_APPROACH_TRAVERSAL_CORRIDOR_FAMILY_ID,
            19,
        );
        assert_eq!(layout, layout2);
    }

    #[test]
    fn supported_corridor_families_produce_distinct_forest_and_landmark_signatures() {
        let dimensions = MapDimensions::new(42, 30, 1);
        let split = generate_macro_layout(
            dimensions,
            1,
            BOUNDED_WATERCOURSE_FAMILY_ID,
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
            19,
        );
        let lateral = generate_macro_layout(
            dimensions,
            1,
            BOUNDED_WATERCOURSE_FAMILY_ID,
            CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
            LATERAL_APPROACH_TRAVERSAL_CORRIDOR_FAMILY_ID,
            19,
        );

        assert_eq!(split.watercourse.family_id, lateral.watercourse.family_id);
        assert_eq!(
            split.starter_clearing_family_id,
            lateral.starter_clearing_family_id
        );
        assert_ne!(
            split
                .traversal_corridors
                .iter()
                .map(|corridor| corridor.area)
                .collect::<Vec<_>>(),
            lateral
                .traversal_corridors
                .iter()
                .map(|corridor| corridor.area)
                .collect::<Vec<_>>()
        );
        assert_ne!(
            split.stone_ridge_regions().collect::<Vec<_>>(),
            lateral.stone_ridge_regions().collect::<Vec<_>>()
        );
        assert_ne!(
            split.stone_landmark().family_id,
            lateral.stone_landmark().family_id
        );
    }

    #[test]
    fn generated_macro_layout_varies_across_representative_seeds() {
        let dimensions = MapDimensions::new(42, 30, 1);

        let layouts = [0, 1, 2, 7, 19, 999]
            .into_iter()
            .map(|seed| {
                generate_macro_layout(
                    dimensions,
                    1,
                    BOUNDED_WATERCOURSE_FAMILY_ID,
                    CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
                    SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
                    seed,
                )
            })
            .collect::<Vec<_>>();
        let mut unique_signatures = Vec::new();
        for layout in layouts {
            let signature = (
                layout.watercourse.archetype_id.clone(),
                layout.starter_clearing_variant_id.clone(),
                layout.water_regions().collect::<Vec<_>>(),
                layout.starter_clearing,
                layout
                    .buildable_plateaus
                    .iter()
                    .map(|plateau| plateau.area)
                    .collect::<Vec<_>>(),
                (
                    layout
                        .topology_anchors
                        .iter()
                        .map(|anchor| (anchor.kind, anchor.position))
                        .collect::<Vec<_>>(),
                    layout
                        .topology_regions
                        .iter()
                        .map(|region| (region.kind, region.area))
                        .collect::<Vec<_>>(),
                ),
                layout
                    .forest_masses
                    .iter()
                    .map(|mass| (mass.role, mass.scenic_area, mass.timber_stand_area))
                    .collect::<Vec<_>>(),
                layout.timber_stand_composition,
                layout
                    .traversal_corridors
                    .iter()
                    .map(|corridor| corridor.area)
                    .collect::<Vec<_>>(),
                layout.stone_landmark().archetype_id.clone(),
                layout.stone_ridge_regions().collect::<Vec<_>>(),
                layout
                    .stone_landmark()
                    .anchors
                    .iter()
                    .map(|anchor| (anchor.kind, anchor.position))
                    .collect::<Vec<_>>(),
            );
            if !unique_signatures.contains(&signature) {
                unique_signatures.push(signature);
            }
        }

        assert!(
            unique_signatures.len() > 1,
            "representative seeds should no longer collapse to one macro layout"
        );
    }

    #[test]
    fn generated_macro_layout_covers_all_supported_starter_clearing_variants() {
        let dimensions = MapDimensions::new(42, 30, 1);
        let variants = [0_u64, 1, 2, 3]
            .into_iter()
            .map(|seed| {
                generate_macro_layout(
                    dimensions,
                    1,
                    BOUNDED_WATERCOURSE_FAMILY_ID,
                    CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID,
                    SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID,
                    seed,
                )
                .starter_clearing_variant_id
            })
            .collect::<Vec<_>>();

        assert_eq!(
            variants,
            vec![
                Box::<str>::from("broad_oval_v1"),
                Box::<str>::from("river_shelf_v1"),
                Box::<str>::from("offset_crescent_v1"),
                Box::<str>::from("split_plateau_v1"),
            ]
        );
    }
}
