use super::super::cards::resource_summary_label;
use super::*;
use crate::prelude::{MaterialCost, ResourceCatalog};

pub fn format_material_costs(costs: &[MaterialCost], resource_catalog: &ResourceCatalog) -> String {
    costs
        .iter()
        .map(|cost| {
            format!(
                "{} {}",
                cost.amount,
                resource_summary_label(cost.resource, resource_catalog)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn format_unlock_payload(view: &UnlockPayloadView) -> String {
    let buildings = view.buildings.to_vec();
    let recipes = view.recipes.to_vec();

    match (buildings.is_empty(), recipes.is_empty()) {
        (false, true) => format!("Adds {}", buildings.join(", ")),
        (true, false) => format!("Adds {}", recipes.join(", ")),
        (false, false) => format!("Adds {} + {}", buildings.join(", "), recipes.join(", ")),
        (true, true) => "No payload".to_string(),
    }
}

pub fn format_unlock_prerequisites(prerequisites: &[Unlock]) -> String {
    let labels = prerequisites
        .iter()
        .map(|unlock| compact_unlock_label(unlock.clone()))
        .collect::<Vec<_>>();

    match labels.as_slice() {
        [] => "Open".to_string(),
        [label] => format!("Needs {label}"),
        _ => format!("Needs {}", labels.join(" + ")),
    }
}
