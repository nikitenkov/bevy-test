use std::borrow::Borrow;
use std::fmt::{self, Display, Formatter};

#[cfg(test)]
pub const MANAGEMENT_PANEL_BUILD: &str = "build";
#[cfg(test)]
pub const MANAGEMENT_PANEL_TECH: &str = "tech";
#[cfg(test)]
pub const MANAGEMENT_PANEL_PRIORITIES: &str = "priorities";
#[cfg(test)]
pub const MANAGEMENT_PANEL_TARGETS: &str = "targets";

macro_rules! boxed_str_id {
    (@impl $name:ident $(#[$as_str_attr:meta])*) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(Box<str>);

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.into())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value.into_boxed_str())
            }
        }

        impl From<Box<str>> for $name {
            fn from(value: Box<str>) -> Self {
                Self(value)
            }
        }

        impl $name {
            $(#[$as_str_attr])*
            pub fn as_str(&self) -> &str {
                self.as_ref()
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                self.as_ref()
            }
        }

        impl Display for $name {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_ref())
            }
        }
    };
    ($name:ident) => {
        boxed_str_id!(@impl $name);
    };
    ($name:ident, allow_dead_code) => {
        boxed_str_id!(@impl $name #[allow(dead_code)]);
    };
    ($name:ident, eq_str) => {
        boxed_str_id!(@impl $name);

        impl PartialEq<&str> for $name {
            fn eq(&self, other: &&str) -> bool {
                self.as_ref() == *other
            }
        }
    };
    ($name:ident, eq_str, allow_dead_code) => {
        boxed_str_id!(@impl $name #[allow(dead_code)]);

        impl PartialEq<&str> for $name {
            fn eq(&self, other: &&str) -> bool {
                self.as_ref() == *other
            }
        }
    };
}

boxed_str_id!(UiTextBindingId, allow_dead_code);
boxed_str_id!(UiSurfaceId, eq_str, allow_dead_code);
boxed_str_id!(ManagementPanelId, eq_str);
boxed_str_id!(ManagementWidgetId, eq_str);
boxed_str_id!(ManagementWidgetFamilyId, eq_str, allow_dead_code);
