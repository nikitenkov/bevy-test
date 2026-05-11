mod operations;
mod spoilage;
mod stacks;

use super::stacks::ResourceStacks;
use super::*;
use crate::gameplay::economy::test_support::{
    EconomyTestContext, ResourceDefinitionAssetTestExt, TestResourceCatalogAssetBuilder,
    resource_asset,
};
use crate::gameplay::world::{GameTime, GameTimeConfig, GameTimeDuration, Season};

#[derive(Debug, Clone)]
struct InventoryFixture {
    context: EconomyTestContext,
    kindling_bundle: crate::gameplay::economy::ResourceId,
    river_stone: crate::gameplay::economy::ResourceId,
    fresh_meat: crate::gameplay::economy::ResourceId,
    cured_meat: crate::gameplay::economy::ResourceId,
    fresh_fish: crate::gameplay::economy::ResourceId,
    barley_sheaf: crate::gameplay::economy::ResourceId,
}

fn inventory_fixture() -> InventoryFixture {
    let context = EconomyTestContext::from_resource_catalog_asset(
        TestResourceCatalogAssetBuilder::new()
            .with_resource(resource_asset(
                "kindling_bundle",
                "Kindling Bundle",
                crate::gameplay::economy::ResourceFamily::from_authored_key("material"),
            ))
            .with_resource(resource_asset(
                "river_stone",
                "River Stone",
                crate::gameplay::economy::ResourceFamily::from_authored_key("material"),
            ))
            .with_resource(
                resource_asset(
                    "fresh_meat",
                    "Fresh Meat",
                    crate::gameplay::economy::ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["fresh_edible"])
                .with_spoilage_hours(240),
            )
            .with_resource(
                resource_asset(
                    "cured_meat",
                    "Cured Meat",
                    crate::gameplay::economy::ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["preserved_edible"]),
            )
            .with_resource(
                resource_asset(
                    "fresh_fish",
                    "Fresh Fish",
                    crate::gameplay::economy::ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["fresh_edible"])
                .with_spoilage_hours(240),
            )
            .with_resource(
                resource_asset(
                    "barley_sheaf",
                    "Barley Sheaf",
                    crate::gameplay::economy::ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["last_resort_edible"])
                .with_spoilage_hours(1_000),
            )
            .build(),
    )
    .expect("inventory tests should compile their local economy fixture");

    InventoryFixture {
        kindling_bundle: context.resource("kindling_bundle"),
        river_stone: context.resource("river_stone"),
        fresh_meat: context.resource("fresh_meat"),
        cured_meat: context.resource("cured_meat"),
        fresh_fish: context.resource("fresh_fish"),
        barley_sheaf: context.resource("barley_sheaf"),
        context,
    }
}

fn test_config() -> GameTimeConfig {
    GameTimeConfig::default()
}

fn base_time() -> GameTime {
    GameTime::new(1, Season::Autumn, 1, 0)
}

fn spoilage_time(hours: f32) -> GameTime {
    base_time().advance_by_duration(GameTimeDuration::from_hours_f32(hours))
}
