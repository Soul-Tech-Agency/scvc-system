use std::collections::BTreeSet;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::json;
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, CallerKind};
use uuid::Uuid;

use crate::enterprise::entities::change_record::{ChangeRecord, ChangeRecordFields};
use crate::enterprise::entities::request_record::{RequestRecord, RequestRecordFields};

pub fn inbox() -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "audit.Test",
    }
}

pub fn owner_of(company_id: Uuid) -> Actor {
    Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new())
}

pub fn restricted_in(company_id: Uuid, permissions: &[&str]) -> Actor {
    Actor::user(
        None,
        Uuid::now_v7(),
        company_id,
        false,
        permissions
            .iter()
            .map(|permission| permission.to_string())
            .collect(),
    )
}

pub fn minutes_ago(minutes: i64) -> DateTime<Utc> {
    Utc::now() - TimeDelta::minutes(minutes)
}

pub fn request_record_fields(
    company_id: Option<Uuid>,
    actor: CallerKind,
    occurred_at: DateTime<Utc>,
) -> RequestRecordFields {
    RequestRecordFields {
        id: Uuid::now_v7(),
        request_id: Uuid::now_v7(),
        company_id,
        actor,
        method: "GET".to_string(),
        route: "/partners".to_string(),
        params: json!({ "path": {}, "query": { "page": "1" } }),
        status: 200,
        duration_ms: 12,
        ip: Some("203.0.113.7".to_string()),
        user_agent: Some("Mozilla/5.0".to_string()),
        occurred_at,
    }
}

pub fn request_record(
    company_id: Option<Uuid>,
    actor: CallerKind,
    occurred_at: DateTime<Utc>,
) -> RequestRecord {
    RequestRecord::new(request_record_fields(company_id, actor, occurred_at)).unwrap()
}

pub fn change_record_fields(
    company_id: Option<Uuid>,
    actor: CallerKind,
    occurred_at: DateTime<Utc>,
) -> ChangeRecordFields {
    ChangeRecordFields {
        id: Uuid::now_v7(),
        request_id: Some(Uuid::now_v7()),
        company_id,
        actor,
        action: "party.partner.update".to_string(),
        entity: "partner".to_string(),
        entity_id: Uuid::now_v7(),
        before: Some(json!({ "name": "João", "types": ["producer"] })),
        after: Some(json!({ "name": "João Silva", "types": ["producer"] })),
        personal_fields: vec!["/name".to_string()],
        subject_ids: Vec::new(),
        occurred_at,
    }
}

pub fn change_record(
    company_id: Option<Uuid>,
    actor: CallerKind,
    occurred_at: DateTime<Utc>,
) -> ChangeRecord {
    ChangeRecord::new(change_record_fields(company_id, actor, occurred_at)).unwrap()
}
