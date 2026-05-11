// Intentionally import the diagnostics family vocabulary from the parent module.

use super::*;
use crate::gameplay::read_model::diagnostics::*;

mod cards;

mod shared;

#[cfg(test)]
pub use self::cards::*;
