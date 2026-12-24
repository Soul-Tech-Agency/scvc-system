use std::collections::BTreeMap;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use uuid::Uuid;

use super::document_definition::{DataSource, FreeFieldId, FreeFieldTypeKey};
use super::variable_key::VariableKey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FreeValue {
    Text(String),
    Number(Decimal),
    Money(i64),
    Date(NaiveDate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedVariable {
    pub group: String,
    pub label: String,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordRef {
    pub source: DataSource,
    pub id: Uuid,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrozenFreeField {
    pub label: String,
    pub field_type: FreeFieldTypeKey,
    pub value: Option<FreeValue>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentValues {
    pub record: Option<RecordRef>,
    pub today: NaiveDate,
    pub variables: BTreeMap<VariableKey, ResolvedVariable>,
    pub free_fields: BTreeMap<FreeFieldId, FrozenFreeField>,
}
