use crate::gameplay::economy::{Seasonal, SeasonalNodeProfile, SeasonalRenewalModifier};

pub fn berry_bush() -> SeasonalNodeProfile {
    SeasonalNodeProfile::new(Seasonal::from_array([
        SeasonalRenewalModifier::new(100, 100, 120),
        SeasonalRenewalModifier::new(125, 100, 90),
        SeasonalRenewalModifier::new(100, 100, 100),
        SeasonalRenewalModifier::new(0, 0, 100),
    ]))
}

pub fn fishing_spot() -> SeasonalNodeProfile {
    SeasonalNodeProfile::new(Seasonal::from_array([
        SeasonalRenewalModifier::new(100, 100, 100),
        SeasonalRenewalModifier::new(110, 100, 90),
        SeasonalRenewalModifier::new(100, 100, 100),
        SeasonalRenewalModifier::new(60, 100, 150),
    ]))
}

pub fn wild_barley_patch() -> SeasonalNodeProfile {
    SeasonalNodeProfile::new(Seasonal::from_array([
        SeasonalRenewalModifier::new(0, 0, 100),
        SeasonalRenewalModifier::new(0, 0, 100),
        SeasonalRenewalModifier::new(100, 100, 100),
        SeasonalRenewalModifier::new(0, 0, 100),
    ]))
}

pub fn timber_tree_recovery() -> SeasonalNodeProfile {
    SeasonalNodeProfile::new(Seasonal::from_array([
        SeasonalRenewalModifier::new(100, 100, 100),
        SeasonalRenewalModifier::new(100, 100, 100),
        SeasonalRenewalModifier::new(100, 100, 100),
        SeasonalRenewalModifier::new(80, 100, 150),
    ]))
}
