use std::any::type_name;

use std::marker::PhantomData;

use bevy::reflect::TypePath;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::prelude::*;

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
#[reflect(opaque, no_field_bounds)]
pub struct ContentId<Tag: TypePath + Clone + Send + Sync + 'static>(
    String,
    #[reflect(ignore)] PhantomData<fn() -> Tag>,
);

impl<Tag: TypePath + Clone + Send + Sync + 'static> ContentId<Tag> {
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into(), PhantomData)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<Tag: TypePath + Clone + Send + Sync + 'static> AsRef<str> for ContentId<Tag> {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl<Tag: TypePath + Clone + Send + Sync + 'static> From<&str> for ContentId<Tag> {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl<Tag: TypePath + Clone + Send + Sync + 'static> From<String> for ContentId<Tag> {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl<Tag: TypePath + Clone + Send + Sync + 'static> From<&ContentId<Tag>> for ContentId<Tag> {
    fn from(value: &ContentId<Tag>) -> Self {
        value.clone()
    }
}

impl<Tag: TypePath + Clone + Send + Sync + 'static> fmt::Debug for ContentId<Tag> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tag_name = type_name::<Tag>()
            .rsplit("::")
            .next()
            .unwrap_or("ContentId");
        let type_name = tag_name.strip_suffix("Tag").unwrap_or(tag_name);
        f.debug_tuple(type_name).field(&self.0).finish()
    }
}

impl<Tag: TypePath + Clone + Send + Sync + 'static> fmt::Display for ContentId<Tag> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<Tag: TypePath + Clone + Send + Sync + 'static> Serialize for ContentId<Tag> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de, Tag> Deserialize<'de> for ContentId<Tag>
where
    Tag: TypePath + Clone + Send + Sync + 'static,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(Self::new(String::deserialize(deserializer)?))
    }
}
