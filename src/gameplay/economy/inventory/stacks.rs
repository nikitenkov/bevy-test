use super::{InventoryStack, SpoilageClock};
use crate::prelude::*;

/// Internal helper that owns per-resource stack operations:
/// - FEFO (First Expired, First Out) ordering
/// - Stack normalization (merging stacks with same spoilage)
/// - Amount aggregation
/// - Soonest-spoilage queries
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResourceStacks(Vec<InventoryStack>);

impl ResourceStacks {
    /// Total amount across all stacks for this resource.
    pub fn amount(&self) -> u32 {
        self.0.iter().map(|stack| stack.amount).sum()
    }

    pub fn soonest_spoilage(&self) -> Option<GameTime> {
        self.0.iter().find_map(|stack| stack.spoilage_time)
    }

    /// Iterator over all stacks (in FEFO order).
    #[cfg(test)]
    pub fn iter(&self) -> impl Iterator<Item = &InventoryStack> + '_ {
        self.0.iter()
    }

    /// Add a stack, normalizing by merging with existing stacks that have the same spoilage.
    /// Maintains FEFO ordering.
    pub fn add_stack(&mut self, stack: InventoryStack) {
        if self.merge_one(stack) {
            self.sort();
        }
        debug_assert_fefo_order(&self.0);
    }

    /// Add multiple stacks.
    pub fn add_stacks<I>(&mut self, stacks: I)
    where
        I: IntoIterator<Item = InventoryStack>,
    {
        let added_any = stacks
            .into_iter()
            .fold(false, |acc, s| self.merge_one(s) || acc);
        if added_any {
            self.sort();
        }
        debug_assert_fefo_order(&self.0);
    }

    /// Merge a single stack into existing stacks or push as new.
    /// Returns true if a new distinct stack was pushed (triggering a sort).
    fn merge_one(&mut self, stack: InventoryStack) -> bool {
        if stack.amount == 0 {
            return false;
        }

        if let Some(existing) = self
            .0
            .iter_mut()
            .find(|existing| existing.spoilage_time == stack.spoilage_time)
        {
            existing.amount = existing.amount.saturating_add(stack.amount);
            false
        } else {
            self.0.push(stack);
            true
        }
    }

    /// Take up to `amount` from the stacks, returning the taken stacks.
    /// Takes from soonest-to-expire first (FEFO order).
    pub fn take(&mut self, amount: u32) -> Vec<InventoryStack> {
        let mut remaining = amount;
        let mut taken = Vec::new();
        let mut fully_removed_count = 0;

        for stack in self.0.iter_mut() {
            if remaining == 0 {
                break;
            }

            let removed = stack.amount.min(remaining);
            if removed > 0 {
                taken.push(InventoryStack::with_spoilage_time(
                    removed,
                    stack.spoilage_time,
                ));
                remaining -= removed;
                stack.amount -= removed;
            }

            if stack.amount == 0 {
                fully_removed_count += 1;
            } else {
                break;
            }
        }

        if fully_removed_count > 0 {
            self.0.drain(..fully_removed_count);
        }

        debug_assert_fefo_order(&self.0);
        taken
    }

    pub fn remove(&mut self, amount: u32) -> u32 {
        let mut remaining = amount;
        let mut fully_removed_count = 0;

        for stack in self.0.iter_mut() {
            if remaining == 0 {
                break;
            }

            let removed = stack.amount.min(remaining);
            remaining -= removed;
            stack.amount -= removed;

            if stack.amount == 0 {
                fully_removed_count += 1;
            } else {
                break;
            }
        }

        if fully_removed_count > 0 {
            self.0.drain(..fully_removed_count);
        }

        debug_assert_fefo_order(&self.0);
        amount.saturating_sub(remaining)
    }

    pub fn remove_spoiled(&mut self, current_time: GameTime) -> u32 {
        let spoiled_count = self
            .0
            .iter()
            .take_while(|stack| {
                stack
                    .spoilage_time
                    .is_some_and(|spoilage_time| spoilage_time <= current_time)
            })
            .count();

        let spoiled = self
            .0
            .iter()
            .take(spoiled_count)
            .map(|stack| stack.amount)
            .sum();
        self.0.drain(..spoiled_count);
        debug_assert_fefo_order(&self.0);
        spoiled
    }

    pub fn rescale_spoilage_times(
        &mut self,
        spoilage_clock: SpoilageClock<'_>,
        from_multiplier: f32,
        to_multiplier: f32,
        current_tick_delta: GameTimeDuration,
    ) -> u32 {
        if (from_multiplier - to_multiplier).abs() < f32::EPSILON {
            debug_assert_fefo_order(&self.0);
            return 0;
        }

        let mut normalized = Self::default();
        let mut spoiled = 0;
        for mut stack in self.0.drain(..) {
            if spoilage_clock.rescale_stack(
                &mut stack,
                from_multiplier,
                to_multiplier,
                current_tick_delta,
            ) {
                spoiled += stack.amount;
                continue;
            }
            normalized.add_stack(stack);
        }
        *self = normalized;
        debug_assert_fefo_order(&self.0);
        spoiled
    }

    /// Returns true if there are no stacks.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Sort stacks into FEFO order so perishable stacks are consumed by earliest spoilage time first and non-perishable reserves remain last.
    fn sort(&mut self) {
        self.0.sort_by_key(stack_sort_key);
    }
}

fn stack_sort_key(stack: &InventoryStack) -> (bool, Option<GameTime>) {
    (stack.spoilage_time.is_none(), stack.spoilage_time)
}

#[cfg(debug_assertions)]
fn debug_assert_fefo_order(stacks: &[InventoryStack]) {
    let mut last_perishable = None;
    let mut seen_stable = false;

    for stack in stacks {
        match stack.spoilage_time {
            Some(current) => {
                debug_assert!(
                    !seen_stable,
                    "FEFO invariant violated: perishable stack after stable stack"
                );
                if let Some(previous) = last_perishable {
                    debug_assert!(
                        previous <= current,
                        "FEFO invariant violated: stack spoilage times out of order"
                    );
                }
                last_perishable = Some(current);
            }
            None => {
                seen_stable = true;
            }
        }
    }
}

#[cfg(not(debug_assertions))]
fn debug_assert_fefo_order(_stacks: &[InventoryStack]) {}
