macro_rules! impl_entity_collection {
    ($name:ident, $storage:tt) => {
        impl $name {
            pub fn contains(&self, entity: Entity) -> bool {
                self.$storage.contains(&entity)
            }

            pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
                self.$storage.iter().copied()
            }

            pub fn len(&self) -> usize {
                self.$storage.len()
            }

            pub fn is_empty(&self) -> bool {
                self.$storage.is_empty()
            }
        }
    };
}

macro_rules! impl_enum_map_get_set_iter {
    ($name:ident, $map:ident, $key:ty, $value:ty) => {
        impl $name {
            pub fn get(&self, key: $key) -> Option<$value>
            where
                $value: Copy,
            {
                self.$map.get(&key).copied()
            }

            pub fn set(&mut self, key: $key, value: $value) {
                self.$map.insert(key, value);
            }

            pub fn iter(&self) -> impl Iterator<Item = ($key, $value)> + '_
            where
                $value: Copy,
            {
                self.$map.iter().map(|(&k, &v)| (k, v))
            }
        }
    };
}

pub(crate) use impl_entity_collection;
pub(crate) use impl_enum_map_get_set_iter;
