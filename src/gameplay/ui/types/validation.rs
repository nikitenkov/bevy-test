pub trait UiAssetValidationError: Sized {
    fn validation(path: &str, message: Box<str>) -> Self;
}

pub fn validation_error<E: UiAssetValidationError>(path: &str, message: impl Into<Box<str>>) -> E {
    E::validation(path, message.into())
}

pub fn require_positive<E: UiAssetValidationError>(
    path: &str,
    label: &str,
    value: f32,
) -> Result<(), E> {
    if value > 0.0 {
        Ok(())
    } else {
        Err(validation_error(
            path,
            format!("{label} must be greater than zero"),
        ))
    }
}

pub fn require_non_negative<E: UiAssetValidationError>(
    path: &str,
    label: &str,
    value: f32,
) -> Result<(), E> {
    if value >= 0.0 {
        Ok(())
    } else {
        Err(validation_error(
            path,
            format!("{label} must be greater than or equal to zero"),
        ))
    }
}

pub fn require_finite<E: UiAssetValidationError>(
    path: &str,
    label: &str,
    value: f32,
) -> Result<(), E> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(validation_error(path, format!("{label} must be finite")))
    }
}
