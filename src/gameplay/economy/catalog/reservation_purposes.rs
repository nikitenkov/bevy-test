use super::assets::ReservationPurposeCatalogAsset;
use super::loading::{
    CatalogLoadError, RESERVATION_PURPOSE_CATALOG_ASSET_PATH, load_ron_from_assets,
};
use crate::gameplay::economy::{
    ReservationPurposeDescriptor, ReservationPurposeId, ReservationPurposeRegistry,
    ReservationValidationRuleId, ReservationValidationRules,
};

impl ReservationPurposeRegistry {
    pub fn load_from_assets(
        validation_rules: &impl ReservationValidationRules,
    ) -> Result<Self, CatalogLoadError> {
        load_reservation_purpose_registry_from_assets(validation_rules)
    }

    pub fn vanilla() -> Self {
        Self::load_from_assets(&crate::gameplay::ai::ReservationValidationRuleRegistry::vanilla())
            .expect("vanilla reservation purposes must load from authored assets")
    }
}

pub fn load_reservation_purpose_registry_from_assets(
    validation_rules: &impl ReservationValidationRules,
) -> Result<ReservationPurposeRegistry, CatalogLoadError> {
    from_asset(
        load_ron_from_assets::<ReservationPurposeCatalogAsset>(
            RESERVATION_PURPOSE_CATALOG_ASSET_PATH,
        )?,
        validation_rules,
    )
}

fn from_asset(
    asset: ReservationPurposeCatalogAsset,
    validation_rules: &impl ReservationValidationRules,
) -> Result<ReservationPurposeRegistry, CatalogLoadError> {
    let mut descriptors = Vec::with_capacity(asset.purposes.len());

    for purpose in asset.purposes {
        let validation_rule =
            ReservationValidationRuleId::from_authored_key(&purpose.validation_rule);
        if !validation_rules.contains(validation_rule) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: purpose.key.into_boxed_str(),
                reason: format!(
                    "unknown reservation validation rule `{}`",
                    purpose.validation_rule
                )
                .into_boxed_str(),
            });
        }

        descriptors.push(ReservationPurposeDescriptor {
            id: ReservationPurposeId::from_authored_key(&purpose.key),
            key: purpose.key,
            trace_label: purpose.trace_label,
            kind: purpose.kind,
            validation_rule,
        });
    }

    ReservationPurposeRegistry::from_descriptors(descriptors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::ReservationValidationRuleRegistry;
    use crate::gameplay::economy::ReservationKind;

    #[test]
    fn registry_asset_rejects_unknown_validation_rules() {
        let error = from_asset(
            ReservationPurposeCatalogAsset {
                purposes: vec![super::super::assets::ReservationPurposeAsset {
                    key: "broken".to_string(),
                    trace_label: "Broken".to_string(),
                    kind: ReservationKind::Source,
                    validation_rule: "unknown_rule".to_string(),
                }],
            },
            &ReservationValidationRuleRegistry::vanilla(),
        )
        .expect_err("unknown validation rules should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "broken".into(),
                reason: "unknown reservation validation rule `unknown_rule`".into(),
            }
        );
    }

    #[test]
    fn registry_asset_rejects_duplicate_purpose_ids() {
        let error = from_asset(
            ReservationPurposeCatalogAsset {
                purposes: vec![
                    super::super::assets::ReservationPurposeAsset {
                        key: "duplicate".to_string(),
                        trace_label: "DuplicateA".to_string(),
                        kind: ReservationKind::Source,
                        validation_rule: "inventory_source".to_string(),
                    },
                    super::super::assets::ReservationPurposeAsset {
                        key: "duplicate".to_string(),
                        trace_label: "DuplicateB".to_string(),
                        kind: ReservationKind::Destination,
                        validation_rule: "public_storage_capacity".to_string(),
                    },
                ],
            },
            &ReservationValidationRuleRegistry::vanilla(),
        )
        .expect_err("duplicate purpose ids should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::DuplicateId {
                id: "duplicate".into(),
            }
        );
    }
}
