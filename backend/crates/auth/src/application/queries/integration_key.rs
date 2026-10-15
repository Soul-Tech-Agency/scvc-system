use std::collections::BTreeSet;

use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyIdentity {
    pub key_id: Uuid,
    pub company_id: Uuid,
    pub permissions: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationKeySummary {
    pub id: Uuid,
    pub name: String,
}
