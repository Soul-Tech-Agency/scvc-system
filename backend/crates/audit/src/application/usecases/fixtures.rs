use std::collections::BTreeSet;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, CallerKind};
use uuid::Uuid;

use crate::enterprise::entities::change_record::{ChangeRecord, ChangeRecordFields};
use crate::enterprise::entities::request_record::{RequestRecord, RequestRecordFields};

/// Given beside `title:read`: a reader who sees the bills and not each person's pay, as
/// `title_without_salary:read` alone will make them.
pub const WITHOUT_PAY: &str = "test:without_pay";

pub fn hides_pay(actor: &Actor) -> bool {
    actor.hides_pay() || (!actor.is_owner() && actor.has(WITHOUT_PAY))
}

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
        assistant_connection_id: None,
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
        read_permission: None,
        assistant_connection_id: None,
        occurred_at,
    }
}

pub fn payment_account_record(company_id: Uuid, read_permission: Option<&str>) -> ChangeRecord {
    let mut fields = change_record_fields(
        Some(company_id),
        CallerKind::User(Uuid::now_v7()),
        minutes_ago(1),
    );
    fields.action = "party.partner_payment_account.update".to_string();
    fields.entity = "partner_payment_account".to_string();
    fields.before = Some(json!({
        "method": "pix",
        "pix_key_type": "document",
        "pix_key": "52998224725",
        "bank_code": null,
        "holder": { "name": "Maria da Silva", "document": "11144477735" },
        "notes": null,
        "primary": true,
    }));
    fields.after = Some(json!({
        "method": "pix",
        "pix_key_type": "email",
        "pix_key": "joao@example.com",
        "bank_code": null,
        "holder": null,
        "notes": "chave nova",
        "primary": true,
    }));
    fields.personal_fields = [
        "/pix_key",
        "/bank_code",
        "/branch",
        "/number",
        "/holder/name",
        "/holder/document",
        "/notes",
    ]
    .map(String::from)
    .to_vec();
    fields.subject_ids = vec![Uuid::now_v7()];
    fields.read_permission = read_permission.map(String::from);
    ChangeRecord::new(fields).unwrap()
}

pub fn movement_line(company_id: Uuid) -> Value {
    json!({
        "company_id": company_id,
        "product_id": Uuid::now_v7(),
        "owner_id": Uuid::now_v7(),
        "harvest_id": Uuid::now_v7(),
        "quantity": 400,
        "cost": 0,
    })
}

pub fn movement_record(company_id: Uuid, lines: Value, occurred_at: DateTime<Utc>) -> ChangeRecord {
    let mut fields = change_record_fields(
        Some(company_id),
        CallerKind::User(Uuid::now_v7()),
        occurred_at,
    );
    fields.action = "inventory.movement.register".to_string();
    fields.entity = "movement".to_string();
    fields.before = Some(json!({ "lines": lines }));
    fields.after = Some(json!({ "company_id": company_id, "kind": "transfer", "lines": lines }));
    fields.personal_fields = vec!["/reason".to_string()];
    ChangeRecord::new(fields).unwrap()
}

pub fn change_record(
    company_id: Option<Uuid>,
    actor: CallerKind,
    occurred_at: DateTime<Utc>,
) -> ChangeRecord {
    ChangeRecord::new(change_record_fields(company_id, actor, occurred_at)).unwrap()
}
