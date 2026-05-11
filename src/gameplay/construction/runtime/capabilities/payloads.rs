use std::any::Any;

#[derive(Debug)]
pub struct StoredCapabilityPayload {
    value: Box<dyn Any + Send + Sync>,
    type_name: &'static str,
}

impl StoredCapabilityPayload {
    pub fn new<T>(payload: T) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self {
            value: Box::new(payload),
            type_name: std::any::type_name::<T>(),
        }
    }

    #[cfg(test)]
    pub fn downcast_ref<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        self.value.as_ref().downcast_ref::<T>()
    }

    pub fn into_value(self) -> Box<dyn Any + Send + Sync> {
        self.value
    }

    pub fn type_name(&self) -> &'static str {
        self.type_name
    }
}
