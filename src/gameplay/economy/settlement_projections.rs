use bevy::reflect::TypePath;

use super::catalog::AuthoredId;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResourceSummary {
    pub total_owned: u32,
    pub fetchable_public: u32,
    pub reserved_or_committed: u32,
}

#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct SettlementStorageSummary {
    by_resource: BTreeMap<ResourceId, ResourceSummary>,
}

impl SettlementStorageSummary {
    pub fn get<R>(&self, resource: R) -> Option<&ResourceSummary>
    where
        R: Into<ResourceId>,
    {
        self.by_resource.get(&resource.into())
    }

    pub fn get_mut<R>(&mut self, resource: R) -> Option<&mut ResourceSummary>
    where
        R: Into<ResourceId>,
    {
        self.by_resource.get_mut(&resource.into())
    }

    pub fn get_or_default_mut<R>(&mut self, resource: R) -> &mut ResourceSummary
    where
        R: Into<ResourceId>,
    {
        self.by_resource.entry(resource.into()).or_default()
    }

    pub fn clear(&mut self) {
        self.by_resource.clear();
    }

    pub fn set<R>(&mut self, resource: R, summary: ResourceSummary)
    where
        R: Into<ResourceId>,
    {
        self.by_resource.insert(resource.into(), summary);
    }

    pub fn iter_ids(&self) -> impl Iterator<Item = (ResourceId, &ResourceSummary)> + '_ {
        self.by_resource
            .iter()
            .map(|(resource, summary)| (*resource, summary))
    }

    pub fn iter(&self) -> impl Iterator<Item = (ResourceId, &ResourceSummary)> + '_ {
        self.iter_ids()
    }

    pub fn fetchable_public_amounts(&self) -> BTreeMap<ResourceId, u32> {
        self.iter()
            .filter_map(|(resource, summary)| {
                (summary.fetchable_public > 0).then_some((resource, summary.fetchable_public))
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct SettlementSpoilageLossCategoryIdTag;

pub type SettlementSpoilageLossCategoryId = AuthoredId<SettlementSpoilageLossCategoryIdTag>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SettlementSpoilageLossWindow {
    recent_loss: u32,
    stale_after_ticks: u16,
}

#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct SettlementSpoilageLossTracker {
    recent_losses: BTreeMap<SettlementSpoilageLossCategoryId, SettlementSpoilageLossWindow>,
}

impl SettlementSpoilageLossTracker {
    pub fn recent_loss(&self, category: SettlementSpoilageLossCategoryId) -> u32 {
        self.recent_losses
            .get(&category)
            .map_or(0, |window| window.recent_loss)
    }

    pub fn record_loss(
        &mut self,
        category: SettlementSpoilageLossCategoryId,
        amount: u32,
        recent_loss_window_ticks: u16,
    ) {
        if amount == 0 {
            return;
        }

        let window = self.recent_losses.entry(category).or_default();
        window.recent_loss = window.recent_loss.saturating_add(amount);
        window.stale_after_ticks = recent_loss_window_ticks;
    }

    pub fn advance_window(&mut self) {
        for window in self.recent_losses.values_mut() {
            if window.stale_after_ticks > 0 {
                window.stale_after_ticks -= 1;
            }
            if window.stale_after_ticks == 0 {
                window.recent_loss = 0;
            }
        }
        self.recent_losses
            .retain(|_, window| window.recent_loss > 0 || window.stale_after_ticks > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoilage_loss_tracker_tracks_multiple_categories_independently() {
        let food = SettlementSpoilageLossCategoryId::from_authored_key("food");
        let herbs = SettlementSpoilageLossCategoryId::from_authored_key("herbs");
        let mut tracker = SettlementSpoilageLossTracker::default();

        tracker.record_loss(food, 3, 2);
        tracker.record_loss(herbs, 1, 1);

        assert_eq!(tracker.recent_loss(food), 3);
        assert_eq!(tracker.recent_loss(herbs), 1);

        tracker.advance_window();

        assert_eq!(tracker.recent_loss(food), 3);
        assert_eq!(tracker.recent_loss(herbs), 0);

        tracker.advance_window();

        assert_eq!(tracker.recent_loss(food), 0);
        assert_eq!(tracker.recent_loss(herbs), 0);
    }
}
