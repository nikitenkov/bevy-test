use crate::prelude::*;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Damageable;

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

impl Health {
    pub const DEFAULT_MAX: f32 = 100.0;

    pub const fn new(max: f32) -> Self {
        Self { current: max, max }
    }

    pub fn with_max_preserving_damage(mut self, max: f32) -> Self {
        let damage = (self.max - self.current).max(0.0);
        self.max = max;
        self.current = (max - damage).clamp(0.0, max);
        self
    }
}

impl Default for Health {
    fn default() -> Self {
        Self::new(Self::DEFAULT_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_preserves_accumulated_damage_when_max_changes() {
        let original = Health {
            current: 55.0,
            max: 80.0,
        };

        assert_eq!(
            original.with_max_preserving_damage(120.0),
            Health {
                current: 95.0,
                max: 120.0,
            }
        );
        assert_eq!(
            original.with_max_preserving_damage(40.0),
            Health {
                current: 15.0,
                max: 40.0,
            }
        );
    }

    #[test]
    fn health_retargeting_clamps_when_damage_exceeds_new_maximum() {
        let original = Health {
            current: -10.0,
            max: 80.0,
        };

        assert_eq!(
            original.with_max_preserving_damage(40.0),
            Health {
                current: 0.0,
                max: 40.0,
            }
        );
    }
}
