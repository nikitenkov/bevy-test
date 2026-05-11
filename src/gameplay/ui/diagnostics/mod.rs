use crate::gameplay::settlement::ResourceId;
use crate::prelude::*;

mod cards;

pub mod formatting;

pub use self::cards::compact_unlock_label;
#[cfg(test)]
pub use self::cards::{build_card_summary, collect_unlock_card_view, unlock_card_summary};
