use std::any::Any;
use std::collections::hash_map::Entry;
use std::fmt::Debug;
use std::hash::Hash;
use std::marker::PhantomData;

use bevy::reflect::TypePath;

use super::identity::AuthoredId;
use super::loading::CatalogLoadError;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GroupIndexKey<GroupId> {
    slot: usize,
    marker: PhantomData<fn() -> GroupId>,
}

impl<GroupId> GroupIndexKey<GroupId> {
    fn new(slot: usize) -> Self {
        Self {
            slot,
            marker: PhantomData,
        }
    }
}

pub trait GroupRegistrySlot<Id>: Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn clone_box(&self) -> Box<dyn GroupRegistrySlot<Id>>;
    fn eq_box(&self, other: &dyn GroupRegistrySlot<Id>) -> bool;
}

pub trait DisplayableAuthoredId {
    fn raw(&self) -> u64;
}

impl<Tag> DisplayableAuthoredId for AuthoredId<Tag>
where
    Tag: TypePath + Send + Sync + 'static,
{
    fn raw(&self) -> u64 {
        self.raw()
    }
}

impl<Id> Clone for Box<dyn GroupRegistrySlot<Id>> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

#[derive(Debug, Clone)]
pub struct StableIdRegistry<Id, Definition> {
    ids: Box<[Id]>,
    keys: Box<[String]>,
    definitions: Box<[Definition]>,
    by_id: HashMap<String, Id>,
    index_by_id: HashMap<Id, usize>,
    groups: Vec<Box<dyn GroupRegistrySlot<Id>>>,
}

impl<Id, Definition> PartialEq for StableIdRegistry<Id, Definition>
where
    Id: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    Definition: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.ids == other.ids
            && self.keys == other.keys
            && self.definitions == other.definitions
            && self.by_id == other.by_id
            && self.index_by_id == other.index_by_id
            && self.groups.len() == other.groups.len()
            && self
                .groups
                .iter()
                .zip(other.groups.iter())
                .all(|(left, right)| left.eq_box(right.as_ref()))
    }
}

impl<Id, Definition> Eq for StableIdRegistry<Id, Definition>
where
    Id: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    Definition: Eq,
{
}

impl<Id, Definition> StableIdRegistry<Id, Definition>
where
    Id: Copy + Eq + Hash + Debug + Send + Sync + 'static,
{
    pub fn definition(&self, id: Id) -> Option<&Definition> {
        self.index_by_id
            .get(&id)
            .copied()
            .map(|index| &self.definitions[index])
    }

    pub fn key(&self, id: Id) -> Option<&str> {
        self.index_by_id
            .get(&id)
            .copied()
            .map(|index| self.keys[index].as_str())
    }

    pub fn resolve(&self, id: &str) -> Result<Id, String> {
        self.by_id
            .get(id)
            .copied()
            .ok_or_else(|| format!("Unknown id: {id}"))
    }

    pub fn display(&self, id: Id, kind: &str) -> String
    where
        Id: DisplayableAuthoredId,
    {
        display_or_unknown(self.key(id), id.raw(), kind)
    }

    pub fn iter(&self) -> impl Iterator<Item = Id> + '_ {
        self.ids.iter().copied()
    }

    pub fn entries(&self) -> impl Iterator<Item = (Id, &Definition)> + '_ {
        self.ids.iter().copied().zip(self.definitions.iter())
    }

    pub fn group_values<GroupId>(&self, slot: GroupIndexKey<GroupId>, grouped_id: GroupId) -> &[Id]
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.group(slot).values(grouped_id)
    }

    pub fn group_members<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        grouped_id: GroupId,
    ) -> impl Iterator<Item = Id> + '_
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.group_values(slot, grouped_id).iter().copied()
    }

    pub fn group_key<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        grouped_id: GroupId,
    ) -> Option<&str>
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.group(slot).key(grouped_id)
    }

    pub fn resolve_group_key<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        key: &str,
        label: &str,
    ) -> Result<GroupId, String>
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.group(slot)
            .resolve(key)
            .ok_or_else(|| format!("Unknown {label}: {key}"))
    }

    pub fn display_group<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        grouped_id: GroupId,
        kind: &str,
    ) -> String
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + DisplayableAuthoredId + 'static,
    {
        display_or_unknown(self.group_key(slot, grouped_id), grouped_id.raw(), kind)
    }

    fn group<GroupId>(&self, slot: GroupIndexKey<GroupId>) -> &GroupedRegistry<GroupId, Id>
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.groups[slot.slot]
            .as_any()
            .downcast_ref::<GroupedRegistry<GroupId, Id>>()
            .expect("group registry slot type should match the registered key")
    }
}

pub trait StableIdCatalog {
    type Id: Copy + Eq + Hash + Debug + DisplayableAuthoredId + Send + Sync + 'static;
    type Definition;

    fn registry(&self) -> &StableIdRegistry<Self::Id, Self::Definition>;
    fn missing_id_label(&self) -> &'static str;
    fn active_catalog_label(&self) -> &'static str;

    fn display_key_label(&self) -> &'static str {
        self.missing_id_label()
    }

    fn try_definition(&self, id: Self::Id) -> Option<&Self::Definition> {
        self.registry().definition(id)
    }

    fn definition(&self, id: Self::Id) -> &Self::Definition {
        self.try_definition(id).unwrap_or_else(|| {
            panic!(
                "unknown {} id {:?}; resolve ids through the active {}",
                self.missing_id_label(),
                id,
                self.active_catalog_label(),
            )
        })
    }

    fn try_key(&self, id: Self::Id) -> Option<&str> {
        self.registry().key(id)
    }

    fn key(&self, id: Self::Id) -> &str {
        self.try_key(id).unwrap_or_else(|| {
            panic!(
                "unknown {} id {:?}; resolve ids through the active {}",
                self.missing_id_label(),
                id,
                self.active_catalog_label(),
            )
        })
    }

    fn display_key(&self, id: Self::Id) -> String {
        self.registry().display(id, self.display_key_label())
    }

    fn iter(&self) -> impl Iterator<Item = Self::Id> + '_ {
        self.registry().iter()
    }

    fn entries(&self) -> impl Iterator<Item = (Self::Id, &Self::Definition)> + '_ {
        self.registry().entries()
    }

    fn group_access<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        label: &'static str,
    ) -> StableIdGroupAccess<'_, Self, GroupId>
    where
        Self: Sized,
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        StableIdGroupAccess {
            catalog: self,
            slot,
            label,
        }
    }

    fn group_contains_member<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        grouped_id: GroupId,
        id: Self::Id,
    ) -> bool
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.registry().group_values(slot, grouped_id).contains(&id)
    }

    fn group_members<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        grouped_id: GroupId,
    ) -> impl Iterator<Item = Self::Id> + '_
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.registry().group_members(slot, grouped_id)
    }

    fn group_key<GroupId>(&self, slot: GroupIndexKey<GroupId>, grouped_id: GroupId) -> Option<&str>
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.registry().group_key(slot, grouped_id)
    }

    fn resolve_group_key<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        key: &str,
        label: &str,
    ) -> Result<GroupId, String>
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.registry().resolve_group_key(slot, key, label)
    }

    fn display_group<GroupId>(
        &self,
        slot: GroupIndexKey<GroupId>,
        grouped_id: GroupId,
        label: &str,
    ) -> String
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + DisplayableAuthoredId + 'static,
    {
        self.registry().display_group(slot, grouped_id, label)
    }
}

#[derive(Clone, Copy)]
pub struct StableIdGroupAccess<'a, Catalog, GroupId> {
    catalog: &'a Catalog,
    slot: GroupIndexKey<GroupId>,
    label: &'static str,
}

impl<'a, Catalog, GroupId> StableIdGroupAccess<'a, Catalog, GroupId>
where
    Catalog: StableIdCatalog,
    GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
{
    pub fn contains_member(self, grouped_id: GroupId, id: Catalog::Id) -> bool {
        self.catalog
            .group_contains_member(self.slot, grouped_id, id)
    }

    pub fn values(self, grouped_id: GroupId) -> &'a [Catalog::Id] {
        self.catalog.registry().group_values(self.slot, grouped_id)
    }

    pub fn members(self, grouped_id: GroupId) -> impl Iterator<Item = Catalog::Id> + 'a {
        self.catalog.group_members(self.slot, grouped_id)
    }

    pub fn key(self, grouped_id: GroupId) -> Option<&'a str> {
        self.catalog.group_key(self.slot, grouped_id)
    }

    pub fn display(self, grouped_id: GroupId) -> String
    where
        GroupId: DisplayableAuthoredId,
    {
        self.catalog
            .display_group(self.slot, grouped_id, self.label)
    }

    pub fn resolve(self, key: &str) -> Result<GroupId, String> {
        self.catalog.resolve_group_key(self.slot, key, self.label)
    }
}

fn display_or_unknown(key: Option<&str>, raw: u64, kind: &str) -> String {
    key.map(str::to_string)
        .unwrap_or_else(|| format!("unknown {kind} {raw}"))
}

pub struct CatalogCoreBuilder<Id, Definition> {
    seen_authored_ids: HashSet<String>,
    seen_runtime_ids: HashMap<Id, String>,
    ids: Vec<Id>,
    keys: Vec<String>,
    definitions: Vec<Definition>,
    by_id: HashMap<String, Id>,
    index_by_id: HashMap<Id, usize>,
    groups: Vec<Box<dyn GroupRegistrySlot<Id>>>,
}

impl<Id, Definition> CatalogCoreBuilder<Id, Definition>
where
    Id: Copy + Eq + Hash + Debug + Send + Sync + 'static,
{
    pub fn new(capacity: usize) -> Self {
        Self {
            seen_authored_ids: HashSet::with_capacity(capacity),
            seen_runtime_ids: HashMap::with_capacity(capacity),
            ids: Vec::with_capacity(capacity),
            keys: Vec::with_capacity(capacity),
            definitions: Vec::with_capacity(capacity),
            by_id: HashMap::with_capacity(capacity),
            index_by_id: HashMap::with_capacity(capacity),
            groups: Vec::new(),
        }
    }

    pub fn register_group<GroupId>(&mut self) -> GroupIndexKey<GroupId>
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        let slot = self.groups.len();
        self.groups
            .push(Box::new(GroupedRegistry::<GroupId, Id>::new()));
        GroupIndexKey::new(slot)
    }

    pub fn group_mut<GroupId>(
        &mut self,
        slot: GroupIndexKey<GroupId>,
    ) -> &mut GroupedRegistry<GroupId, Id>
    where
        GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    {
        self.groups[slot.slot]
            .as_any_mut()
            .downcast_mut::<GroupedRegistry<GroupId, Id>>()
            .expect("group registry slot type should match the registered key")
    }

    pub fn prepare_key(
        &mut self,
        authored_id: String,
        runtime_id: Id,
        collision_error: impl FnOnce(String, String) -> CatalogLoadError,
    ) -> Result<String, CatalogLoadError> {
        if !self.seen_authored_ids.insert(authored_id.clone()) {
            return Err(CatalogLoadError::DuplicateId {
                id: authored_id.into_boxed_str(),
            });
        }

        if let Some(existing) = self
            .seen_runtime_ids
            .insert(runtime_id, authored_id.clone())
        {
            return Err(collision_error(authored_id, existing));
        }

        Ok(authored_id)
    }

    pub fn push(&mut self, runtime_id: Id, key: String, definition: Definition) {
        self.index_by_id.insert(runtime_id, self.ids.len());
        self.ids.push(runtime_id);
        self.keys.push(key.clone());
        self.definitions.push(definition);
        self.by_id.insert(key, runtime_id);
    }

    pub fn finish(self) -> StableIdRegistry<Id, Definition> {
        StableIdRegistry {
            ids: self.ids.into_boxed_slice(),
            keys: self.keys.into_boxed_slice(),
            definitions: self.definitions.into_boxed_slice(),
            by_id: self.by_id,
            index_by_id: self.index_by_id,
            groups: self.groups,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupedRegistry<Id: Copy + Eq + Hash, Value> {
    members: HashMap<Id, Vec<Value>>,
    keys: HashMap<Id, String>,
    ids_by_key: HashMap<String, Id>,
}

impl<RuntimeId, GroupId> GroupRegistrySlot<RuntimeId> for GroupedRegistry<GroupId, RuntimeId>
where
    RuntimeId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
    GroupId: Copy + Eq + Hash + Debug + Send + Sync + 'static,
{
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn clone_box(&self) -> Box<dyn GroupRegistrySlot<RuntimeId>> {
        Box::new(self.clone())
    }

    fn eq_box(&self, other: &dyn GroupRegistrySlot<RuntimeId>) -> bool {
        other.as_any().downcast_ref::<Self>() == Some(self)
    }
}

impl<Id, Value> Default for GroupedRegistry<Id, Value>
where
    Id: Copy + Eq + Hash,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<Id, Value> GroupedRegistry<Id, Value>
where
    Id: Copy + Eq + Hash,
{
    pub fn new() -> Self {
        Self {
            members: HashMap::new(),
            keys: HashMap::new(),
            ids_by_key: HashMap::new(),
        }
    }

    pub fn register(
        &mut self,
        owner_key: &str,
        authored_key: &str,
        grouped_id: Id,
        value: Value,
        collision_label: &str,
    ) -> Result<(), CatalogLoadError> {
        match self.ids_by_key.entry(authored_key.to_string()) {
            Entry::Vacant(entry) => {
                entry.insert(grouped_id);
            }
            Entry::Occupied(entry) if *entry.get() == grouped_id => {}
            Entry::Occupied(entry) => {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: owner_key.into(),
                    reason: format!(
                        "{collision_label} id collision between `{authored_key}` and `{}`",
                        self.keys
                            .get(entry.get())
                            .expect("reverse group key map should match the forward key map")
                    )
                    .into_boxed_str(),
                });
            }
        }

        match self.keys.entry(grouped_id) {
            Entry::Vacant(entry) => {
                entry.insert(authored_key.to_string());
            }
            Entry::Occupied(entry) if entry.get() == authored_key => {}
            Entry::Occupied(entry) => {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: owner_key.into(),
                    reason: format!(
                        "{collision_label} id collision between `{authored_key}` and `{}`",
                        entry.get()
                    )
                    .into_boxed_str(),
                });
            }
        }

        self.members.entry(grouped_id).or_default().push(value);
        Ok(())
    }

    pub fn values(&self, grouped_id: Id) -> &[Value] {
        self.members
            .get(&grouped_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn key(&self, grouped_id: Id) -> Option<&str> {
        self.keys.get(&grouped_id).map(String::as_str)
    }

    pub fn resolve(&self, key: &str) -> Option<Id> {
        self.ids_by_key.get(key).copied()
    }
}
