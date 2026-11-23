use async_trait::async_trait;
use sea_orm::ActiveValue;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Patch<T> {
    #[default]
    Unchanged,
    Null,
    Set(T),
}

impl<T> Patch<T> {
    pub fn is_unchanged(&self) -> bool {
        matches!(self, Self::Unchanged)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Option::<T>::deserialize(deserializer)? {
            Some(value) => Ok(Self::Set(value)),
            None => Ok(Self::Null),
        }
    }
}

impl<T: Serialize> Serialize for Patch<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Unchanged | Self::Null => serializer.serialize_none(),
            Self::Set(value) => value.serialize(serializer),
        }
    }
}

pub trait IntoActiveValue<ColumnType: Into<sea_orm::Value>> {
    fn into_active_value(
        self,
        field_name: &'static str,
    ) -> Result<ActiveValue<ColumnType>, ValidationErrors>;
}

impl<T> IntoActiveValue<T> for Patch<T>
where
    T: Into<sea_orm::Value>,
{
    fn into_active_value(
        self,
        field_name: &'static str,
    ) -> Result<ActiveValue<T>, ValidationErrors> {
        match self {
            Self::Unchanged => Ok(ActiveValue::NotSet),
            Self::Set(value) => Ok(ActiveValue::Set(value)),
            Self::Null => Err(ValidationErrors::single(
                field_name,
                "Ce champ est obligatoire et ne peut pas être null",
            )),
        }
    }
}

impl<T> IntoActiveValue<Option<T>> for Patch<T>
where
    T: Into<sea_orm::Value>,
    Option<T>: Into<sea_orm::Value>,
{
    fn into_active_value(
        self,
        _field_name: &'static str,
    ) -> Result<ActiveValue<Option<T>>, ValidationErrors> {
        match self {
            Self::Unchanged => Ok(ActiveValue::NotSet),
            Self::Null => Ok(ActiveValue::Set(None)),
            Self::Set(value) => Ok(ActiveValue::Set(Some(value))),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ValidationErrors {
    pub errors: BTreeMap<String, Vec<String>>,
}

impl ValidationErrors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn single(field: impl Into<String>, message: impl Into<String>) -> Self {
        let mut errors = Self::new();
        errors.add(field, message);
        errors
    }

    pub fn add(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.errors
            .entry(field.into())
            .or_default()
            .push(message.into());
    }

    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

#[async_trait]
pub trait MvcDtoCheck<Connection: Sync>: Send + Sync {
    async fn check(&self, db: &Connection) -> Result<(), ValidationErrors>;
}
