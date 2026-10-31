use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantTokenCompany {
    pub row_id: Uuid,
    pub company_id: Uuid,
    pub scope: String,
    pub permissions: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantTokenIdentity {
    pub connection_id: Uuid,
    pub user_id: Uuid,
    pub client_id: String,
    pub resource: String,
    pub expires_at: DateTime<Utc>,
    pub ever_multi_company: bool,
    pub companies: Vec<AssistantTokenCompany>,
}
