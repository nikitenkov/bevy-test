use super::super::validation::UiAssetValidationError;
use crate::gameplay::ui::authored_data::UiAssetReadParseError;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiCameraTuningLoadError {
    ReadParse(UiAssetReadParseError),
    Validation { path: Box<str>, message: Box<str> },
}

impl fmt::Display for UiCameraTuningLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadParse(error) => write!(f, "{error}"),
            Self::Validation { path, message } => {
                write!(f, "invalid ui camera tuning at {path}: {message}")
            }
        }
    }
}

impl std::error::Error for UiCameraTuningLoadError {}

impl UiAssetValidationError for UiCameraTuningLoadError {
    fn validation(path: &str, message: Box<str>) -> Self {
        Self::Validation {
            path: path.into(),
            message,
        }
    }
}
