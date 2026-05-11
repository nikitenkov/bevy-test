use super::EconomyTuning;
use crate::gameplay::catalog::vanilla_ids::resource_semantics;
use crate::gameplay::catalog::{
    EconomyPolicy, FoodComparableSpoilagePolicy, FoodConsumptionPolicy,
};
use crate::gameplay::economy::catalog::identity::FoodPreferenceTier;
use crate::prelude::*;

mod spoilage_clock;
mod stacks;

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;

pub use spoilage_clock::SpoilageClock;
use stacks::ResourceStacks;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InventoryStack {
    pub amount: u32,
    pub spoilage_time: Option<GameTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HungerFoodPreferenceKey {
    tier_rank: u8,
    has_no_spoilage_deadline: bool,
    soonest_spoilage: Option<GameTime>,
    resource: ResourceId,
}

pub fn hunger_food_preference_key(
    food_policy: Option<&FoodConsumptionPolicy>,
    catalog: &ResourceCatalog,
    inventory: &Inventory,
    resource: ResourceId,
) -> HungerFoodPreferenceKey {
    let preference_tier = hunger_food_preference_tier(catalog, resource);
    let soonest_spoilage = inventory.soonest_spoilage(resource);
    HungerFoodPreferenceKey {
        tier_rank: food_policy
            .map(|policy| policy.tier_rank(preference_tier))
            .unwrap_or_else(|| default_food_preference_rank(preference_tier)),
        has_no_spoilage_deadline: matches!(
            food_policy.map(FoodConsumptionPolicy::comparable_spoilage),
            None | Some(FoodComparableSpoilagePolicy::SoonestDeadlineFirst)
        ) && soonest_spoilage.is_none(),
        soonest_spoilage,
        resource,
    }
}

pub fn hunger_food_preference_key_from_policy(
    economy_policy: Option<&EconomyPolicy>,
    catalog: &ResourceCatalog,
    inventory: &Inventory,
    resource: ResourceId,
) -> HungerFoodPreferenceKey {
    hunger_food_preference_key(
        economy_policy.map(EconomyPolicy::food_consumption),
        catalog,
        inventory,
        resource,
    )
}

fn hunger_food_preference_tier(
    catalog: &ResourceCatalog,
    resource: ResourceId,
) -> FoodPreferenceTier {
    catalog
        .consumption_profile(resource)
        .map(|profile| profile.preference_tier)
        .or_else(|| {
            if catalog.has_semantic(resource, resource_semantics::FRESH_EDIBLE) {
                Some(FoodPreferenceTier::Fresh)
            } else if catalog.has_semantic(resource, resource_semantics::PRESERVED_EDIBLE) {
                Some(FoodPreferenceTier::Preserved)
            } else if catalog.has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE) {
                Some(FoodPreferenceTier::LastResort)
            } else {
                None
            }
        })
        .unwrap_or(FoodPreferenceTier::Fresh)
}

const fn default_food_preference_rank(tier: FoodPreferenceTier) -> u8 {
    match tier {
        FoodPreferenceTier::Fresh => 0,
        FoodPreferenceTier::Preserved => 1,
        FoodPreferenceTier::LastResort => 2,
    }
}

impl InventoryStack {
    /// Construct a stack with no spoilage metadata.
    ///
    /// This helper does not consult the [`ResourceCatalog`]. Callers that are introducing
    /// runtime-produced resources and need spoilage to advance should use [`Inventory::add`]
    /// instead.
    pub const fn new_stable(amount: u32) -> Self {
        Self {
            amount,
            spoilage_time: None,
        }
    }

    pub const fn with_spoilage_time(amount: u32, spoilage_time: Option<GameTime>) -> Self {
        Self {
            amount,
            spoilage_time,
        }
    }
}

#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Inventory {
    stacks: Vec<(ResourceId, ResourceStacks)>,
    next_spoilage_time: Option<GameTime>,
}

impl Inventory {
    fn resource_index(&self, resource: ResourceId) -> Result<usize, usize> {
        self.stacks
            .binary_search_by_key(&resource, |(resource_id, _)| *resource_id)
    }

    fn resource_stacks(&self, resource: ResourceId) -> Option<&ResourceStacks> {
        self.resource_index(resource)
            .ok()
            .map(|index| &self.stacks[index].1)
    }

    fn resource_stacks_or_insert_mut(&mut self, resource: ResourceId) -> &mut ResourceStacks {
        match self.resource_index(resource) {
            Ok(index) => &mut self.stacks[index].1,
            Err(index) => {
                self.stacks
                    .insert(index, (resource, ResourceStacks::default()));
                &mut self.stacks[index].1
            }
        }
    }

    pub fn amount<R>(&self, resource: R) -> u32
    where
        R: Into<ResourceId>,
    {
        self.resource_stacks(resource.into())
            .map_or(0, ResourceStacks::amount)
    }

    /// Insert a stack without spoilage metadata.
    ///
    /// This method does not validate whether `resource` is perishable. It is intended for
    /// fixtures, authored stable buffers, and other manual insertions where no spoilage clock
    /// should be attached. Runtime inventory gains should use [`Self::add`].
    pub fn add_stable<R>(&mut self, resource: R, amount: u32)
    where
        R: Into<ResourceId>,
    {
        self.add_stack(resource, InventoryStack::new_stable(amount));
    }

    /// Add runtime-produced inventory using the resource catalog to attach spoilage metadata when
    /// appropriate.
    pub fn add<R>(
        &mut self,
        resource: R,
        amount: u32,
        current_time: GameTime,
        _config: &GameTimeConfig,
        catalog: &ResourceCatalog,
        tuning: &EconomyTuning,
    ) where
        R: Into<ResourceId>,
    {
        let resource_id = resource.into();
        let spoilage_time =
            SpoilageClock::new(current_time, catalog, tuning).deadline_for(resource_id);
        self.add_stack(
            resource_id,
            InventoryStack::with_spoilage_time(amount, spoilage_time),
        );
    }

    pub fn add_stack<R>(&mut self, resource: R, stack: InventoryStack)
    where
        R: Into<ResourceId>,
    {
        if stack.amount == 0 {
            return;
        }

        self.resource_stacks_or_insert_mut(resource.into())
            .add_stack(stack);
        self.refresh_next_spoilage();
    }

    pub fn add_stacks<R, I>(&mut self, resource: R, stacks: I)
    where
        R: Into<ResourceId>,
        I: IntoIterator<Item = InventoryStack>,
    {
        self.resource_stacks_or_insert_mut(resource.into())
            .add_stacks(stacks);
        self.refresh_next_spoilage();
    }

    pub fn take<R>(&mut self, resource: R, amount: u32) -> Vec<InventoryStack>
    where
        R: Into<ResourceId>,
    {
        let resource = resource.into();
        let Ok(index) = self.resource_index(resource) else {
            return Vec::new();
        };

        let (taken, is_empty) = {
            let resource_stacks = &mut self.stacks[index].1;
            let taken = resource_stacks.take(amount);
            (taken, resource_stacks.is_empty())
        };

        if is_empty {
            self.stacks.remove(index);
        }

        self.refresh_next_spoilage();
        taken
    }

    pub fn remove<R>(&mut self, resource: R, amount: u32) -> u32
    where
        R: Into<ResourceId>,
    {
        let resource = resource.into();
        let Ok(index) = self.resource_index(resource) else {
            return 0;
        };

        let (removed, is_empty) = {
            let resource_stacks = &mut self.stacks[index].1;
            let removed = resource_stacks.remove(amount);
            (removed, resource_stacks.is_empty())
        };

        if is_empty {
            self.stacks.remove(index);
        }

        self.refresh_next_spoilage();
        removed
    }

    /// Returns the fewest game hours remaining before the next spoilage for the given resource.
    pub fn soonest_spoilage<R>(&self, resource: R) -> Option<GameTime>
    where
        R: Into<ResourceId>,
    {
        self.resource_stacks(resource.into())
            .and_then(ResourceStacks::soonest_spoilage)
    }

    pub const fn next_spoilage_time(&self) -> Option<GameTime> {
        self.next_spoilage_time
    }

    pub fn iter(&self) -> impl Iterator<Item = (ResourceId, u32)> + '_ {
        self.stacks
            .iter()
            .map(|(resource, stacks)| (*resource, stacks.amount()))
    }

    pub fn total_amount(&self) -> u32 {
        self.stacks.iter().map(|(_, stacks)| stacks.amount()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty()
    }

    pub fn remove_spoiled_by_resource(
        &mut self,
        current_time: GameTime,
    ) -> BTreeMap<ResourceId, u32> {
        if self
            .next_spoilage_time
            .is_none_or(|next_spoilage_time| next_spoilage_time > current_time)
        {
            return BTreeMap::new();
        }

        let mut spoiled = BTreeMap::new();

        self.stacks.retain_mut(|(resource, stacks)| {
            let removed = stacks.remove_spoiled(current_time);
            if removed > 0 {
                *spoiled.entry(*resource).or_default() += removed;
            }
            !stacks.is_empty()
        });

        self.refresh_next_spoilage();
        spoiled
    }

    pub fn rescale_spoilage_times_by_resource(
        &mut self,
        spoilage_clock: SpoilageClock<'_>,
        from_multiplier: f32,
        to_multiplier: f32,
        current_tick_delta: GameTimeDuration,
    ) -> BTreeMap<ResourceId, u32> {
        let mut spoiled = BTreeMap::new();
        for (resource, stacks) in &mut self.stacks {
            let removed = stacks.rescale_spoilage_times(
                spoilage_clock,
                from_multiplier,
                to_multiplier,
                current_tick_delta,
            );
            if removed > 0 {
                *spoiled.entry(*resource).or_default() += removed;
            }
        }
        self.stacks.retain(|(_, stacks)| !stacks.is_empty());
        self.refresh_next_spoilage();
        spoiled
    }

    pub fn take_all(&mut self) -> Self {
        std::mem::take(self)
    }

    fn refresh_next_spoilage(&mut self) {
        self.next_spoilage_time = self
            .stacks
            .iter()
            .map(|(_, stacks)| stacks)
            .filter_map(ResourceStacks::soonest_spoilage)
            .min();
    }
}
