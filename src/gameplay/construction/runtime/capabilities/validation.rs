use serde::de::DeserializeOwned;

pub use super::super::super::authored_validation::AuthoredField;
use super::super::super::catalog::AuthoredBuildingCapabilityAsset;
use super::super::*;

pub fn required_authored_capability_payload<T>(
    context: &AuthoredCapabilityParseContext<'_>,
    authored: &AuthoredBuildingCapabilityAsset,
) -> Result<T, ConstructionCatalogLoadError>
where
    T: DeserializeOwned,
{
    let Some(payload) = authored.payload.clone() else {
        return Err(AuthoredField::root(context.building_id)
            .child("capabilities")
            .fail(format!("capability `{}` requires a payload", authored.id)));
    };

    payload.into_rust().map_err(|error| {
        AuthoredField::root(context.building_id)
            .child("capabilities")
            .fail(format!(
                "invalid capability payload for `{}`: {error}",
                authored.id
            ))
    })
}

pub fn reject_unexpected_authored_capability_payload(
    context: &AuthoredCapabilityParseContext<'_>,
    authored: &AuthoredBuildingCapabilityAsset,
) -> Result<(), ConstructionCatalogLoadError> {
    if authored.payload.is_some() {
        return Err(AuthoredField::root(context.building_id)
            .child("capabilities")
            .fail(format!(
                "capability `{}` does not accept a payload",
                authored.id
            )));
    }

    Ok(())
}
