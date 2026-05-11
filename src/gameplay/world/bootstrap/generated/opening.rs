use super::super::assets::ScenarioLoadError;
use super::super::owned::OwnedScenarioSettlementDefinition;
use super::super::provenance::stable_seed_hash;
use super::super::spec::ScenarioSettlementControlKind;
use super::super::start_policies::ProceduralStartPolicy;
use super::super::starter_templates::{
    StarterSettlementPlacementProfile, StarterSettlementPlacementVariant,
    StarterSettlementTemplateRegistry,
};
use crate::gameplay::settlement::SettlementId;
use crate::gameplay::world::{GridPosition, GridRect, SettlementSpawnSlot};
use crate::prelude::*;

pub struct OpeningSynthesisInput<'a> {
    pub preset_id: &'a str,
    pub scenario_path: &'a str,
    pub start_policy: &'a ProceduralStartPolicy,
    pub starter_template_registry: &'a StarterSettlementTemplateRegistry,
    pub settlement_position: GridPosition,
    pub placement_variant: StarterSettlementPlacementVariant,
}

pub struct BootstrapSettlementSynthesisInput<'a> {
    pub scenario_id: &'a str,
    pub scenario_path: &'a str,
    pub start_policy: &'a ProceduralStartPolicy,
    pub starter_template_registry: &'a StarterSettlementTemplateRegistry,
    pub settlement_id: SettlementId,
    pub settlement_name: &'a str,
    pub control: ScenarioSettlementControlKind,
    pub preferred_anchor: GridPosition,
    pub placement_region: GridRect,
    pub spawn_slot: SettlementSpawnSlot,
    pub placement_seed_key: &'a str,
}

pub fn synthesize_opening_settlement(
    input: OpeningSynthesisInput<'_>,
) -> Result<OwnedScenarioSettlementDefinition, ScenarioLoadError> {
    let starter_template = starter_template_from_policy(
        input.preset_id,
        input.scenario_path,
        input.start_policy,
        input.starter_template_registry,
    )?;

    Ok(starter_template.instantiate_owned_with_variant(
        SettlementId::new(1),
        "Player Settlement",
        ScenarioSettlementControlKind::PlayerControlled,
        input.settlement_position,
        SettlementSpawnSlot(0),
        input.placement_variant,
    ))
}

pub fn synthesize_bootstrap_settlement(
    input: BootstrapSettlementSynthesisInput<'_>,
) -> Result<OwnedScenarioSettlementDefinition, ScenarioLoadError> {
    let starter_template = starter_template_from_policy(
        input.scenario_id,
        input.scenario_path,
        input.start_policy,
        input.starter_template_registry,
    )?;
    let placement_variant = choose_bootstrap_variant(
        input.start_policy.placement_profile(),
        input.placement_region,
        input.scenario_id,
        input.scenario_path,
        input.start_policy,
    )?;
    let placement_seed = stable_seed_hash(input.placement_seed_key);
    let settlement_position = input
        .start_policy
        .placement_profile()
        .jittered_anchor_in_region(
            input.preferred_anchor,
            input.placement_region,
            placement_variant,
            placement_seed ^ placement_variant.stable_hash(),
        );
    let mut settlement = starter_template.instantiate_owned_with_variant(
        input.settlement_id,
        input.settlement_name,
        input.control,
        settlement_position,
        input.spawn_slot,
        placement_variant,
    );
    if input.control != ScenarioSettlementControlKind::PlayerControlled {
        for anchor in Arc::make_mut(&mut settlement.storage_anchors).iter_mut() {
            anchor.starter_stash = false;
        }
    }
    Ok(settlement)
}

fn choose_bootstrap_variant(
    placement_profile: &StarterSettlementPlacementProfile,
    placement_region: GridRect,
    scenario_id: &str,
    scenario_path: &str,
    start_policy: &ProceduralStartPolicy,
) -> Result<StarterSettlementPlacementVariant, ScenarioLoadError> {
    placement_profile
        .variants()
        .iter()
        .map(|placement| placement.variant())
        .find(|variant| {
            placement_profile
                .occupied_area_for_variant(*variant)
                .is_some_and(|area| {
                    area.size.x <= placement_region.size.x && area.size.y <= placement_region.size.y
                })
        })
        .ok_or_else(|| ScenarioLoadError::InvalidDefinition {
            scenario_id: scenario_id.into(),
            path: scenario_path.into(),
            reason: format!(
                "start policy `{}` has no placement variant that fits region {:?}",
                start_policy.id(),
                placement_region,
            )
            .into_boxed_str(),
        })
}

fn starter_template_from_policy<'a>(
    scenario_id: &str,
    scenario_path: &str,
    start_policy: &'a ProceduralStartPolicy,
    starter_template_registry: &'a StarterSettlementTemplateRegistry,
) -> Result<&'a super::super::starter_templates::StarterSettlementTemplate, ScenarioLoadError> {
    let starter_template_id =
        start_policy
            .starter_template_id()
            .ok_or_else(|| ScenarioLoadError::InvalidDefinition {
                scenario_id: scenario_id.into(),
                path: scenario_path.into(),
                reason: format!(
                    "start policy `{}` does not declare a starter settlement template",
                    start_policy.id()
                )
                .into_boxed_str(),
            })?;
    starter_template_registry
        .template(starter_template_id)
        .ok_or_else(|| ScenarioLoadError::InvalidDefinition {
            scenario_id: scenario_id.into(),
            path: scenario_path.into(),
            reason: format!("unknown starter settlement template `{starter_template_id}`")
                .into_boxed_str(),
        })
}
