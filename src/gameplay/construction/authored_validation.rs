use std::borrow::Cow;
use std::hash::Hash;

use super::catalog::ConstructionCatalogLoadError;
use crate::prelude::*;

#[derive(Clone)]
pub struct AuthoredField<'a> {
    building_id: &'a str,
    field: Cow<'a, str>,
}

impl<'a> AuthoredField<'a> {
    pub fn root(building_id: &'a str) -> Self {
        Self {
            building_id,
            field: "".into(),
        }
    }

    pub fn new(building_id: &'a str, field: impl Into<Cow<'a, str>>) -> Self {
        Self {
            building_id,
            field: field.into(),
        }
    }

    pub fn child(&self, name: &str) -> Self {
        if self.field.is_empty() {
            Self::new(self.building_id, name.to_string())
        } else {
            Self::new(self.building_id, format!("{}.{}", self.field, name))
        }
    }

    pub fn indexed(&self, index: usize) -> Self {
        Self::new(self.building_id, format!("{}[{index}]", self.field))
    }

    pub fn fail(&self, reason: impl Into<String>) -> ConstructionCatalogLoadError {
        ConstructionCatalogLoadError::InvalidDefinition {
            id: self.building_id.to_string().into_boxed_str(),
            reason: reason.into().into_boxed_str(),
        }
    }

    pub fn require_non_empty_text(&self, value: &str) -> Result<(), ConstructionCatalogLoadError> {
        if value.trim().is_empty() {
            return Err(self.fail(format!("{} must not be empty", self.field)));
        }
        Ok(())
    }

    pub fn non_empty_text(&self, value: &str) -> Result<Box<str>, ConstructionCatalogLoadError> {
        self.require_non_empty_text(value)?;
        Ok(value.to_string().into_boxed_str())
    }

    pub fn require_nonzero<T>(&self, value: T) -> Result<(), ConstructionCatalogLoadError>
    where
        T: PartialEq + Default + Copy,
    {
        if value == T::default() {
            return Err(self.fail(format!("{} must be greater than zero", self.field)));
        }
        Ok(())
    }

    pub fn nonzero_value<T>(&self, value: T) -> Result<T, ConstructionCatalogLoadError>
    where
        T: PartialEq + Default + Copy,
    {
        self.require_nonzero(value)?;
        Ok(value)
    }

    pub fn require_non_empty<T>(&self, values: &[T]) -> Result<(), ConstructionCatalogLoadError> {
        if values.is_empty() {
            return Err(self.fail(format!("{} must not be empty", self.field)));
        }
        Ok(())
    }

    pub fn validate_footprint(
        &self,
        value: bevy::math::UVec2,
    ) -> Result<bevy::math::UVec2, ConstructionCatalogLoadError> {
        if value.x == 0 || value.y == 0 {
            return Err(self.fail(format!(
                "{} dimensions must be greater than zero",
                self.field
            )));
        }
        Ok(value)
    }

    pub fn validate_visual_scale(
        &self,
        value: bevy::math::Vec3,
    ) -> Result<bevy::math::Vec3, ConstructionCatalogLoadError> {
        if !value.is_finite() || value.x <= 0.0 || value.y <= 0.0 || value.z <= 0.0 {
            return Err(self.fail(format!(
                "{} must be finite and all axes greater than zero",
                self.field
            )));
        }
        Ok(value)
    }

    pub fn validate_unique_items<T, K, R, E>(
        &self,
        items: &[T],
        mut validator: impl FnMut(AuthoredField<'_>, &T) -> Result<R, ConstructionCatalogLoadError>,
        mut key_extractor: impl FnMut(&R) -> K,
        mut duplicate_error: impl FnMut(&R) -> E,
    ) -> Result<Vec<R>, ConstructionCatalogLoadError>
    where
        K: Hash + Eq,
        E: Into<String>,
    {
        let mut seen_keys = HashSet::with_capacity(items.len());
        let mut validated_items = Vec::with_capacity(items.len());

        for (index, item) in items.iter().enumerate() {
            let item_field = self.indexed(index);
            let validated = validator(item_field.clone(), item)?;
            let key = key_extractor(&validated);

            if !seen_keys.insert(key) {
                return Err(item_field.fail(duplicate_error(&validated)));
            }

            validated_items.push(validated);
        }

        Ok(validated_items)
    }
}
