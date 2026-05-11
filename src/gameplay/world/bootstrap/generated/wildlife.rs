use super::super::layout::GeneratedMacroLayout;
use super::super::owned::OwnedWildlifeSpawnSpec;
use super::super::presets::ProceduralEcologyPacingBundle;
use super::super::provenance::{
    ProceduralWildlifeDetail, ProceduralWildlifeHabitatDetail, ProceduralWildlifeSpeciesDetail,
    ProvenanceGridRect,
};
use crate::gameplay::world::WildlifeSpeciesRegistry;
use crate::prelude::*;

#[derive(Clone)]
pub struct WildlifeStageInput<'a> {
    pub ecology_pacing: &'a ProceduralEcologyPacingBundle,
    pub macro_layout: &'a GeneratedMacroLayout,
    pub stage_seed: u64,
    pub wildlife_registry: &'a WildlifeSpeciesRegistry,
    pub occupied_positions: Vec<crate::gameplay::world::GridPosition>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WildlifeStageOutput {
    pub wildlife_spawns: Vec<OwnedWildlifeSpawnSpec>,
    pub detail: ProceduralWildlifeDetail,
}

pub fn run_wildlife_stage(input: WildlifeStageInput<'_>) -> WildlifeStageOutput {
    let mut wildlife_spawns = Vec::new();
    let mut occupied_positions = input.occupied_positions;
    let mut habitat_details = Vec::new();

    for (habitat_index, habitat) in input.macro_layout.wildlife_habitat_regions().enumerate() {
        let family_id = habitat
            .wildlife_family_id()
            .expect("wildlife habitats should retain a family id");
        let family = input
            .ecology_pacing
            .wildlife
            .habitat_family(family_id)
            .unwrap_or_else(|| {
                panic!("wildlife family `{family_id}` should exist on the ecology-pacing bundle")
            });
        let mix = family.select_species_mix(input.stage_seed, habitat_index);
        let placement = input
            .macro_layout
            .wildlife_placement_for_habitat(habitat, family.lane_rule);
        let spawn_plan = family
            .generate_spawn_plan(
                mix,
                habitat.area,
                placement.spawn_lane,
                input.stage_seed ^ u64::try_from(habitat_index).unwrap_or_default(),
            )
            .expect("validated wildlife policy should produce a spawn plan");
        let mut habitat_species = BTreeMap::<Box<str>, u32>::new();

        for planned_spawn in spawn_plan.iter().copied() {
            let resolved_position = resolve_spawn_position_conflict(
                planned_spawn.position,
                placement.spawn_lane,
                placement.habitat_area,
                &occupied_positions,
            );
            let wildlife_label = input
                .wildlife_registry
                .definition(planned_spawn.species)
                .label();
            *habitat_species
                .entry(Box::<str>::from(wildlife_label))
                .or_default() += 1;
            let herd_key = generated_wildlife_herd_key(
                input.wildlife_registry,
                family_id,
                mix.mix_id.as_ref(),
                habitat_index,
                planned_spawn.species,
                planned_spawn.group_index,
            );
            wildlife_spawns.push(
                OwnedWildlifeSpawnSpec::new(
                    planned_spawn.species,
                    resolved_position,
                    placement.habitat_area,
                    placement.water_access,
                    planned_spawn.speed,
                    planned_spawn.roam_start_index,
                )
                .with_herd_key(herd_key),
            );
            occupied_positions.push(resolved_position);
        }

        habitat_details.push(ProceduralWildlifeHabitatDetail {
            habitat_name: habitat.name.clone(),
            habitat_area: ProvenanceGridRect::from(placement.habitat_area),
            spawn_lane: ProvenanceGridRect::from(placement.spawn_lane),
            water_access: ProvenanceGridRect::from(placement.water_access),
            family_id: family.family_id.clone(),
            species_mix_id: mix.mix_id.clone(),
            species: habitat_species
                .into_iter()
                .map(|(label, spawn_count)| ProceduralWildlifeSpeciesDetail { label, spawn_count })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        });
    }

    WildlifeStageOutput {
        wildlife_spawns,
        detail: ProceduralWildlifeDetail {
            habitats: habitat_details.into_boxed_slice(),
        },
    }
}

fn generated_wildlife_herd_key(
    wildlife_registry: &WildlifeSpeciesRegistry,
    family_id: &str,
    mix_id: &str,
    habitat_index: usize,
    species: crate::gameplay::world::WildlifeSpeciesId,
    group_index: usize,
) -> Box<str> {
    format!(
        "generated:{family_id}:{mix_id}:habitat-{habitat_index}:group-{group_index}:species-{}",
        wildlife_registry.key(species)
    )
    .into_boxed_str()
}

fn resolve_spawn_position_conflict(
    preferred: crate::gameplay::world::GridPosition,
    spawn_lane: crate::gameplay::world::GridRect,
    habitat_area: crate::gameplay::world::GridRect,
    occupied_positions: &[crate::gameplay::world::GridPosition],
) -> crate::gameplay::world::GridPosition {
    if !occupied_positions.contains(&preferred) {
        return preferred;
    }

    candidate_positions_for_conflict_resolution(spawn_lane, preferred)
        .into_iter()
        .chain(candidate_positions_for_conflict_resolution(
            habitat_area,
            preferred,
        ))
        .find(|position| !occupied_positions.contains(position))
        .unwrap_or(preferred)
}

fn candidate_positions_for_conflict_resolution(
    area: crate::gameplay::world::GridRect,
    preferred: crate::gameplay::world::GridPosition,
) -> Vec<crate::gameplay::world::GridPosition> {
    let mut positions = area.iter_cells().collect::<Vec<_>>();
    positions.sort_unstable_by_key(|position| {
        (
            preferred.manhattan_distance(*position),
            position.0.y.abs_diff(preferred.0.y),
            position.0.x.abs_diff(preferred.0.x),
            position.0.y,
            position.0.x,
        )
    });
    positions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::WildlifeSpeciesId;
    use crate::gameplay::world::bootstrap::{
        layout::{GeneratedTopologyAnchorKind, GeneratedWildlifeLaneRule},
        preset_ids,
    };

    #[test]
    fn wildlife_stage_places_spawns_inside_habitats_and_outside_clearing() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let provenance = preset
            .generation_provenance(0, 0)
            .expect("wildlife stage test should derive provenance");
        let macro_layout = super::super::topology::run_topology_stage(
            super::super::topology::TopologyStageInput {
                preset,
                requested_seed: provenance.request.requested_seed(),
                attempt_index: provenance.attempt_index,
                stage_seed: provenance
                    .stream_seed(
                        crate::gameplay::world::bootstrap::ProceduralGenerationStage::Topology,
                    )
                    .expect("topology stream seed should exist"),
                terrain_registry: crate::gameplay::world::TerrainRegistry::shared(),
            },
        )
        .macro_layout;
        let ecology_pacing = preset.resolved_ecology_pacing_bundle(0, 0);

        let output = run_wildlife_stage(WildlifeStageInput {
            ecology_pacing,
            macro_layout: &macro_layout,
            stage_seed: 0,
            wildlife_registry: WildlifeSpeciesRegistry::shared(),
            occupied_positions: Vec::new(),
        });

        assert!(!output.wildlife_spawns.is_empty());
        assert!(output.wildlife_spawns.iter().any(|spawn| {
            matches!(
                spawn.species,
                species if species == WildlifeSpeciesId::from_authored_key("deer")
                    || species == WildlifeSpeciesId::from_authored_key("wild_pig")
            )
        }));
        assert!(
            output
                .wildlife_spawns
                .iter()
                .all(|spawn| spawn.herd_key.is_some())
        );
        for spawn in output.wildlife_spawns.iter() {
            let habitat = macro_layout
                .wildlife_habitat_regions()
                .find(|habitat| habitat.area == spawn.habitat)
                .expect("wildlife spawn habitat should map to a generated habitat");
            let family = preset
                .resolved_ecology_pacing_bundle(0, 0)
                .wildlife
                .habitat_family(habitat.wildlife_family_id().expect("habitat family id"))
                .expect("habitat family should exist on the preset");
            let placement = macro_layout.wildlife_placement_for_habitat(habitat, family.lane_rule);
            let habitat_center =
                crate::gameplay::world::bootstrap::layout::rect_center_cell(habitat.area);
            assert!(spawn.habitat.contains(spawn.position));
            assert!(placement.spawn_lane.contains(spawn.position));
            assert!(!macro_layout.starter_clearing.contains(spawn.position));
            let shoreline_focus = macro_layout
                .nearest_topology_anchor_of_kind(
                    GeneratedTopologyAnchorKind::ShorelineFocus,
                    habitat_center,
                )
                .expect("wildlife placement should keep a shoreline focus anchor");
            assert!(
                placement.water_access.contains(shoreline_focus.position)
                    || crate::gameplay::world::bootstrap::layout::rect_center_cell(
                        placement.water_access,
                    )
                    .manhattan_distance(shoreline_focus.position)
                        <= 3
            );
            if family.lane_rule == GeneratedWildlifeLaneRule::OpenEdge {
                let clearing_focus = macro_layout
                    .nearest_topology_anchor_of_kind(
                        GeneratedTopologyAnchorKind::CorridorApproach,
                        habitat_center,
                    )
                    .or_else(|| {
                        macro_layout.nearest_topology_anchor_of_kind(
                            GeneratedTopologyAnchorKind::StarterSitingCandidate,
                            habitat_center,
                        )
                    })
                    .expect("wildlife placement should keep an opening-facing anchor");
                let lane_starts_on_left = placement.spawn_lane.min.x == habitat.area.min.x;
                assert_eq!(
                    lane_starts_on_left,
                    habitat_center.0.x >= clearing_focus.position.0.x
                );
            }
        }
    }

    #[test]
    fn wildlife_stage_keeps_forager_shore_default_seed_spawn_positions_unique() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::FORAGER_SHORE_V1)
            .expect("forager shore preset should exist");
        let seed = preset.default_seed();
        let provenance = preset
            .generation_provenance(seed, 0)
            .expect("forager shore default seed should derive provenance");
        let macro_layout = super::super::topology::run_topology_stage(
            super::super::topology::TopologyStageInput {
                preset,
                requested_seed: provenance.request.requested_seed(),
                attempt_index: provenance.attempt_index,
                stage_seed: provenance
                    .stream_seed(
                        crate::gameplay::world::bootstrap::ProceduralGenerationStage::Topology,
                    )
                    .expect("topology stream seed should exist"),
                terrain_registry: crate::gameplay::world::TerrainRegistry::shared(),
            },
        )
        .macro_layout;
        let output = run_wildlife_stage(WildlifeStageInput {
            ecology_pacing: preset.resolved_ecology_pacing_bundle(
                provenance.request.requested_seed(),
                provenance.attempt_index,
            ),
            macro_layout: &macro_layout,
            stage_seed: provenance
                .stream_seed(crate::gameplay::world::bootstrap::ProceduralGenerationStage::Wildlife)
                .expect("wildlife stream seed should exist"),
            wildlife_registry: WildlifeSpeciesRegistry::shared(),
            occupied_positions: Vec::new(),
        });
        let mut positions = output
            .wildlife_spawns
            .iter()
            .map(|spawn| spawn.position)
            .collect::<Vec<_>>();
        let unique_len = {
            positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
            positions.dedup();
            positions.len()
        };

        assert_eq!(unique_len, output.wildlife_spawns.len());
    }

    #[test]
    fn generated_wildlife_herd_keys_are_stable_and_species_specific() {
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let wild_pig = WildlifeSpeciesId::from_authored_key("wild_pig");

        let deer_key = generated_wildlife_herd_key(
            wildlife_registry,
            "forest_edge_browse_v1",
            "mixed_browse_v1",
            2,
            deer,
            0,
        );
        let matching_deer_key = generated_wildlife_herd_key(
            wildlife_registry,
            "forest_edge_browse_v1",
            "mixed_browse_v1",
            2,
            deer,
            0,
        );
        let pig_key = generated_wildlife_herd_key(
            wildlife_registry,
            "forest_edge_browse_v1",
            "mixed_browse_v1",
            2,
            wild_pig,
            0,
        );
        let second_deer_group_key = generated_wildlife_herd_key(
            wildlife_registry,
            "forest_edge_browse_v1",
            "mixed_browse_v1",
            2,
            deer,
            1,
        );

        assert_eq!(deer_key, matching_deer_key);
        assert_ne!(deer_key, pig_key);
        assert_ne!(deer_key, second_deer_group_key);
        assert!(deer_key.contains("species-deer"));
        assert!(pig_key.contains("species-wild_pig"));
    }
}
