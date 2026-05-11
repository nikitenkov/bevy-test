use crate::gameplay::world::ForestLifecycleStage;
use crate::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ResourceNodeVisualFacetSummary {
    stock: ResourceNodeStock,
}

impl ResourceNodeVisualFacetSummary {
    const fn new(stock: ResourceNodeStock) -> Self {
        Self { stock }
    }

    const fn stock(self) -> ResourceNodeStock {
        self.stock
    }

    fn resource(self) -> ResourceId {
        self.stock.resource()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceNodeVisualSummary {
    kind: ResourceNodeKind,
    facets: Vec<ResourceNodeVisualFacetSummary>,
    forest_stage: Option<ForestLifecycleStage>,
}

impl ResourceNodeVisualSummary {
    pub fn single(kind: ResourceNodeKind, stock: ResourceNodeStock) -> Self {
        Self {
            kind,
            facets: vec![ResourceNodeVisualFacetSummary::new(stock)],
            forest_stage: None,
        }
    }

    pub fn try_from_stocks(
        kind: ResourceNodeKind,
        stocks: impl IntoIterator<Item = ResourceNodeStock>,
    ) -> Option<Self> {
        let facets = stocks
            .into_iter()
            .map(ResourceNodeVisualFacetSummary::new)
            .collect::<Vec<_>>();
        if facets.is_empty() {
            return None;
        }

        Some(Self {
            kind,
            facets,
            forest_stage: None,
        })
    }

    pub const fn kind(&self) -> ResourceNodeKind {
        self.kind
    }

    pub fn with_forest_stage(mut self, stage: ForestLifecycleStage) -> Self {
        self.forest_stage = Some(stage);
        self
    }

    pub const fn forest_stage(&self) -> Option<ForestLifecycleStage> {
        self.forest_stage
    }

    pub fn primary_stock(&self) -> ResourceNodeStock {
        self.facets
            .first()
            .copied()
            .map(ResourceNodeVisualFacetSummary::stock)
            .expect("resource-node visual summaries should always include a primary facet")
    }

    pub fn resources(&self) -> Vec<ResourceId> {
        let mut seen = HashSet::new();
        let mut resources = Vec::new();
        for facet in &self.facets {
            let resource = facet.resource();
            if seen.insert(resource) {
                resources.push(resource);
            }
        }
        resources
    }
}

#[cfg(test)]
mod tests {
    use super::ResourceNodeVisualSummary;
    use crate::gameplay::catalog::vanilla_ids::node_kinds;
    use crate::gameplay::economy::{ResourceNodeStock, test_id};

    fn apples() -> crate::gameplay::settlement::ResourceId {
        test_id("apples")
    }

    fn sticks() -> crate::gameplay::settlement::ResourceId {
        test_id("sticks")
    }

    #[test]
    fn visual_summary_rejects_empty_stock_lists() {
        assert!(ResourceNodeVisualSummary::try_from_stocks(node_kinds::APPLE_TREE, []).is_none());
    }

    #[test]
    fn visual_summary_uses_first_stock_as_primary_and_deduplicates_resources() {
        let summary = ResourceNodeVisualSummary::try_from_stocks(
            node_kinds::APPLE_TREE,
            [
                ResourceNodeStock::new(apples(), 6),
                ResourceNodeStock::new(sticks(), 4),
                ResourceNodeStock::new(apples(), 2),
            ],
        )
        .expect("stock lists with entries should produce a summary");

        assert_eq!(summary.primary_stock(), ResourceNodeStock::new(apples(), 6));
        assert_eq!(summary.resources(), vec![apples(), sticks()]);
    }
}
