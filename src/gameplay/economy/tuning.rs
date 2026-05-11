use serde::Deserialize;

use super::catalog::loading::{CatalogLoadError, load_ron_from_assets};
use super::{Seasonal, SeasonalAsset};
use crate::gameplay::world::Season;
use crate::prelude::*;

pub const ECONOMY_TUNING_ASSET_PATH: &str = "data/economy/tuning.ron";

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct EconomyTuning {
    seasonal_spoilage: SeasonalSpoilageTuning,
    recent_loss_window_ticks: u16,
}

impl EconomyTuning {
    pub fn load_from_assets() -> Result<Self, CatalogLoadError> {
        let asset = load_ron_from_assets::<EconomyTuningAsset>(ECONOMY_TUNING_ASSET_PATH)?;
        asset.into_runtime()
    }

    pub fn fallback() -> &'static Self {
        static FALLBACK: OnceLock<EconomyTuning> = OnceLock::new();

        FALLBACK.get_or_init(|| {
            EconomyTuning::load_from_assets()
                .expect("economy tuning fallback should load from assets")
        })
    }

    pub fn seasonal_spoilage_multiplier(&self, season: Season) -> f32 {
        self.seasonal_spoilage.multiplier(season)
    }

    pub const fn recent_loss_window_ticks(&self) -> u16 {
        self.recent_loss_window_ticks
    }
}

impl FromWorld for EconomyTuning {
    fn from_world(_world: &mut World) -> Self {
        Self::load_from_assets().expect("economy tuning should load from assets")
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SeasonalSpoilageTuning {
    multipliers: Seasonal<f32>,
}

impl SeasonalSpoilageTuning {
    fn multiplier(&self, season: Season) -> f32 {
        *self.multipliers.get(season)
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self
            .multipliers
            .iter()
            .any(|(_, multiplier)| *multiplier <= 0.0)
        {
            return Err("seasonal spoilage multipliers must be greater than zero");
        }

        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct EconomyTuningAsset {
    seasonal_spoilage: SeasonalSpoilageTuningAsset,
    settlement_spoilage: SettlementSpoilageTuningAsset,
}

impl EconomyTuningAsset {
    fn into_runtime(self) -> Result<EconomyTuning, CatalogLoadError> {
        let seasonal_spoilage = SeasonalSpoilageTuning {
            multipliers: self.seasonal_spoilage.into_runtime(),
        };
        seasonal_spoilage
            .validate()
            .map_err(|reason| CatalogLoadError::InvalidDefinition {
                id: String::from("economy_tuning").into_boxed_str(),
                reason: reason.into(),
            })?;

        if self.settlement_spoilage.recent_loss_window_ticks == 0 {
            return Err(CatalogLoadError::InvalidDefinition {
                id: String::from("economy_tuning").into_boxed_str(),
                reason: "settlement spoilage recent loss window must be greater than zero".into(),
            });
        }

        Ok(EconomyTuning {
            seasonal_spoilage,
            recent_loss_window_ticks: self.settlement_spoilage.recent_loss_window_ticks,
        })
    }
}

type SeasonalSpoilageTuningAsset = SeasonalAsset<f32>;

#[derive(Debug, Deserialize)]
struct SettlementSpoilageTuningAsset {
    recent_loss_window_ticks: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn economy_tuning_loads_expected_defaults() {
        let tuning = EconomyTuning::load_from_assets().unwrap();

        assert!((tuning.seasonal_spoilage_multiplier(Season::Spring) - 1.0).abs() < f32::EPSILON);
        assert!((tuning.seasonal_spoilage_multiplier(Season::Summer) - 1.5).abs() < f32::EPSILON);
        assert!((tuning.seasonal_spoilage_multiplier(Season::Autumn) - 1.0).abs() < f32::EPSILON);
        assert!((tuning.seasonal_spoilage_multiplier(Season::Winter) - 0.5).abs() < f32::EPSILON);
        assert_eq!(tuning.recent_loss_window_ticks(), 30);
    }

    #[test]
    fn seasonal_spoilage_asset_preserves_named_season_fields_in_ron() {
        let asset: SeasonalSpoilageTuningAsset = ron::from_str(
            "(spring: 1.0, summer: 1.5, autumn: 1.0, winter: 0.5)",
        )
        .expect("seasonal spoilage tuning asset should deserialize from named seasonal fields");

        let runtime = asset.into_runtime();
        assert_eq!(*runtime.get(Season::Spring), 1.0);
        assert_eq!(*runtime.get(Season::Summer), 1.5);
        assert_eq!(*runtime.get(Season::Autumn), 1.0);
        assert_eq!(*runtime.get(Season::Winter), 0.5);
    }
}
