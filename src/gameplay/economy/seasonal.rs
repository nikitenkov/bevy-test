use crate::gameplay::world::Season;
use serde::Deserialize;
use strum::{EnumCount, IntoEnumIterator};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Seasonal<T>([T; Season::COUNT]);

impl<T> Seasonal<T> {
    pub const fn from_array(values: [T; Season::COUNT]) -> Self {
        Self(values)
    }

    pub fn get(&self, season: Season) -> &T {
        &self.0[season.index()]
    }

    pub fn iter(&self) -> impl Iterator<Item = (Season, &T)> + '_ {
        Season::iter().zip(self.0.iter())
    }

    pub fn try_from_fn<E>(mut f: impl FnMut(Season) -> Result<T, E>) -> Result<Self, E> {
        let mut values = std::array::from_fn(|_| None);
        for (index, season) in Season::iter().enumerate() {
            values[index] = Some(f(season)?);
        }

        Ok(Self(values.map(|value| {
            value.expect("Season::iter should yield exactly Season::COUNT values")
        })))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct SeasonalAsset<T> {
    pub spring: T,
    pub summer: T,
    pub autumn: T,
    pub winter: T,
}

impl<T> SeasonalAsset<T> {
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> SeasonalAsset<U> {
        SeasonalAsset {
            spring: f(self.spring),
            summer: f(self.summer),
            autumn: f(self.autumn),
            winter: f(self.winter),
        }
    }

    pub fn into_runtime(self) -> Seasonal<T> {
        Seasonal::from_array([self.spring, self.summer, self.autumn, self.winter])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasonal_helpers_cover_get_iter_and_try_from_fn() {
        let seasonal = Seasonal::try_from_fn(|season| Ok::<u8, ()>(season.index() as u8)).unwrap();

        assert_eq!(*seasonal.get(Season::Autumn), 2);
        assert_eq!(
            seasonal.iter().collect::<Vec<_>>(),
            vec![
                (Season::Spring, &0),
                (Season::Summer, &1),
                (Season::Autumn, &2),
                (Season::Winter, &3),
            ]
        );
    }

    #[test]
    fn seasonal_asset_maps_authored_fields_to_matching_runtime_seasons() {
        let seasonal = SeasonalAsset {
            spring: 10,
            summer: 20,
            autumn: 30,
            winter: 40,
        }
        .into_runtime();

        assert_eq!(*seasonal.get(Season::Spring), 10);
        assert_eq!(*seasonal.get(Season::Summer), 20);
        assert_eq!(*seasonal.get(Season::Autumn), 30);
        assert_eq!(*seasonal.get(Season::Winter), 40);
    }

    #[test]
    fn seasonal_asset_map_preserves_season_order() {
        let seasonal = SeasonalAsset {
            spring: 1,
            summer: 2,
            autumn: 3,
            winter: 4,
        }
        .map(|value| value * 10)
        .into_runtime();

        assert_eq!(
            seasonal.iter().collect::<Vec<_>>(),
            vec![
                (Season::Spring, &10),
                (Season::Summer, &20),
                (Season::Autumn, &30),
                (Season::Winter, &40),
            ]
        );
    }
}
