use crate::prelude::*;

const NAMES: &[&str] = &[
    "Arne", "Birka", "Crina", "Diera", "Eira", "Freyr", "Gerda", "Hilda", "Inga", "Juna", "Kari",
    "Linnea", "Mirka", "Nils", "Odell", "Pella", "Quira", "Runa", "Signe", "Tova", "Una", "Vera",
    "Wendel", "Xandra", "Ylva", "Zora",
];

pub fn deterministic_citizen_name(household: Entity, child_index: usize) -> &'static str {
    const CHILD_NAME_SALT: u64 = 0x6368_696c_645f_6e61;

    let mixed = splitmix64(
        household.to_bits()
            ^ CHILD_NAME_SALT
            ^ (child_index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
    );

    NAMES[(mixed as usize) % NAMES.len()]
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_inputs_produce_same_name() {
        for raw in [1, 39, 1009, 65535] {
            let entity = Entity::from_raw_u32(raw).unwrap();
            for child_index in [1, 2, 3, 5, 10] {
                let first = deterministic_citizen_name(entity, child_index);
                let second = deterministic_citizen_name(entity, child_index);
                assert_eq!(
                    first, second,
                    "deterministic_citizen_name({raw}, {child_index}) should be stable"
                );
            }
        }
    }

    #[test]
    fn different_inputs_distribute_across_the_name_pool() {
        let mut seen = HashSet::new();
        let sample_count = 200;

        for raw in 1000..(1000 + sample_count) {
            let entity = Entity::from_raw_u32(raw as u32).unwrap();
            let name = deterministic_citizen_name(entity, 1);
            seen.insert(name);
        }

        assert!(
            seen.len() >= 10,
            "expected at least 10 distinct names from {sample_count} entity inputs, got {}",
            seen.len()
        );
    }

    #[test]
    fn reasonable_child_indices_for_same_household_produce_diverse_names() {
        let entity = Entity::from_raw_u32(42).unwrap();
        let mut seen = HashSet::new();

        for child_index in 1..=10 {
            let name = deterministic_citizen_name(entity, child_index);
            seen.insert(name);
        }
        assert!(
            seen.len() >= 7,
            "same household should produce at least 7 distinct names across first 10 children, got {}",
            seen.len()
        );
    }

    #[test]
    fn produced_names_are_all_from_the_curated_list() {
        for raw in 0..500u32 {
            let entity = Entity::from_raw_u32(raw).unwrap();
            for child_index in [1, 2, 3, 5, 10] {
                let name = deterministic_citizen_name(entity, child_index);
                assert!(
                    NAMES.contains(&name),
                    "deterministic_citizen_name produced '{name}' which is not in NAMES"
                );
            }
        }
    }
}
