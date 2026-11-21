pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod post_ticket_stock;
pub(crate) mod register;
pub(crate) mod register_input_purchase_entries;
pub(crate) mod register_purchase_transfer;
pub(crate) mod reverse;
pub(crate) mod reverse_ticket_stock;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::events::{BalanceChange, EventEnvelope, MovementRegistered};
use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::Movement;
use crate::enterprise::value_objects::MovementOrigin;

fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    if matches!(actor.caller().kind(), CallerKind::System) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("system"))
    }
}

fn not_after_now(at: DateTime<Utc>, now: DateTime<Utc>) -> DateTime<Utc> {
    at.min(now)
}

fn brasilia_date(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
}

fn snapshot(movement: &Movement) -> Value {
    json!({
        "id": movement.id(),
        "company_id": movement.company_id(),
        "kind": movement.kind().as_str(),
        "origin": movement.origin().as_str(),
        "origin_id": movement.origin().id(),
        "transfer_purpose": movement.transfer_purpose().map(|p| p.as_str()),
        "reason": movement.reason(),
        "counterparty_id": movement.counterparty_id(),
        "used_in_harvest_id": movement.used_in_harvest_id(),
        "occurred_at": movement.occurred_at(),
        "lines": movement.lines().iter().map(|l| json!({
            "line": l.line,
            "company_id": l.company_id,
            "product_id": l.product_id,
            "owner_id": l.owner_id,
            "harvest_id": l.harvest_id,
            "quantity": l.quantity,
            "cost": l.cost,
        })).collect::<Vec<_>>(),
    })
}

fn subject_ids(movement: &Movement) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = movement
        .lines()
        .iter()
        .filter_map(|l| l.owner_id)
        .chain(movement.counterparty_id())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

fn registered(
    actor: &Actor,
    movement: &Movement,
    category: &str,
    reversed: Option<&Movement>,
) -> EventEnvelope {
    let source = reversed.map_or(movement.origin(), Movement::origin);
    let id_of = |wanted: fn(MovementOrigin) -> Option<Uuid>| wanted(source);
    let first = &movement.lines()[0];
    EventEnvelope::new(
        actor,
        &MovementRegistered {
            movement_id: movement.id(),
            company_id: movement.company_id(),
            product_id: first.product_id,
            category: category.to_string(),
            kind: movement.kind(),
            transfer_purpose: movement.transfer_purpose(),
            counterparty_id: movement.counterparty_id(),
            source_ticket_id: id_of(|o| match o {
                MovementOrigin::Ticket(id) => Some(id),
                _ => None,
            }),
            input_purchase_id: id_of(|o| match o {
                MovementOrigin::InputPurchase(id) => Some(id),
                _ => None,
            }),
            purchase_id: id_of(|o| match o {
                MovementOrigin::Purchase(id) => Some(id),
                _ => None,
            }),
            reverses_id: match movement.origin() {
                MovementOrigin::Reversal(id) => Some(id),
                _ => None,
            },
            reversed_kind: reversed.map(Movement::kind),
            reversed_transfer_purpose: reversed.and_then(Movement::transfer_purpose),
            occurred_at: movement.occurred_at(),
            changes: movement
                .lines()
                .iter()
                .map(|l| BalanceChange {
                    company_id: l.company_id,
                    product_id: l.product_id,
                    owner_id: l.owner_id,
                    harvest_id: l.harvest_id,
                    delta: l.quantity,
                })
                .collect(),
        },
    )
}
