use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantTokenIdentity {
    pub connection_id: Uuid,
    pub user_id: Uuid,
    pub company_id: Uuid,
    pub client_id: String,
    pub scope: String,
    pub permissions: BTreeSet<String>,
    pub resource: String,
    pub expires_at: DateTime<Utc>,
}
