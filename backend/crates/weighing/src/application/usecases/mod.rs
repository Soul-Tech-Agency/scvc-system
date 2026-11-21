pub(crate) mod alert;
pub(crate) mod discount_alias;
pub(crate) mod participant_alias;
pub(crate) mod product_alias;
pub(crate) mod scale;
pub(crate) mod stock;
pub(crate) mod ticket;

use serde_json::{Value, json};
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, TicketStockRequested, TicketStockReversalRequested,
};
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};

use crate::application::repositories::{Outcome, Refusal};
use crate::enterprise::entities::{StockDecision, StockLinks, StockRequest, Ticket};
use crate::enterprise::value_objects::rules;

pub(crate) fn accepted<T>(outcome: Outcome<T>) -> Result<T, UseCaseError> {
    match outcome {
        Outcome::Done(value) => Ok(value),
        Outcome::Refused(Refusal::ScaleNotFound) => Err(UseCaseError::NotFound("scale")),
        Outcome::Refused(Refusal::ScaleNameInUse) => Err(rules::scale_name_in_use().into()),
        Outcome::Refused(Refusal::ScaleHasTickets) => Err(rules::scale_has_tickets().into()),
        Outcome::Refused(Refusal::TicketNotFound) => Err(UseCaseError::NotFound("ticket")),
        Outcome::Refused(Refusal::TicketInStock) => Err(rules::ticket_in_stock().into()),
    }
}

pub(crate) fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    match caller.kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

pub(crate) fn ticket_snapshot(ticket: &Ticket) -> Value {
    json!({
        "scale_id": ticket.scale_id(),
        "external_id": ticket.external_id(),
        "scale_code": ticket.scale_code(),
        "direction": ticket.direction().as_str(),
        "tare_weight_kg": ticket.tare_weight_kg(),
        "gross_weight_kg": ticket.gross_weight_kg(),
        "first_weighing_at": ticket.first_weighing_at(),
        "second_weighing_at": ticket.second_weighing_at(),
        "tractor_plate": ticket.tractor_plate().map(|p| p.as_str()),
        "trailer_plates": ticket.trailer_plates().iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        "product": ticket.product().map(|p| json!({ "name": p.name, "alias_id": p.alias_id })),
        "participants": ticket.participants().iter().map(|p| json!({
            "partner_type": p.partner_type.as_str(),
            "name": p.name,
            "alias_id": p.alias_id,
        })).collect::<Vec<_>>(),
        "discounts": ticket.discounts().iter().map(|d| json!({
            "name": d.name,
            "alias_id": d.alias_id,
            "measured_value": d.measured_value.map(|v| v.to_string()),
            "discount_percentage": d.discount_percentage.map(|v| v.to_string()),
            "weight_kg": d.weight_kg,
        })).collect::<Vec<_>>(),
        "third_party": ticket.third_party(),
        "stock": stock_snapshot(ticket),
        "deleted_at": ticket.deleted_at(),
    })
}

pub(crate) fn stock_snapshot(ticket: &Ticket) -> Value {
    let stock = ticket.stock();
    json!({
        "stock_status": stock.status.as_str(),
        "stock_movement_id": stock.movement_id,
        "stock_rejection": stock.rejection,
        "harvest_id": stock.harvest_id,
        "alerted_at": stock.alerted_at,
    })
}

pub(crate) fn ticket_personal_fields(ticket: &Ticket) -> Vec<String> {
    let mut fields: Vec<String> = (0..ticket.participants().len())
        .map(|i| format!("/participants/{i}/name"))
        .collect();
    if ticket.tractor_plate().is_some() {
        fields.push("/tractor_plate".into());
    }
    fields.extend((0..ticket.trailer_plates().len()).map(|i| format!("/trailer_plates/{i}")));
    fields
}

pub(crate) fn ticket_action(
    actor: &Actor,
    usecase: &str,
    ticket: &Ticket,
    links: &StockLinks,
) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        &format!("weighing.ticket.{usecase}"),
        "ticket",
        ticket.id(),
    )
    .subject_ids(links.partner_ids())
}

pub(crate) fn stock_requested(
    actor: &Actor,
    ticket: &Ticket,
    request: &StockRequest,
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &TicketStockRequested {
            ticket_id: ticket.id(),
            company_id: ticket.company_id(),
            kind: request.kind,
            product_id: request.product_id,
            owner_id: request.owner_id,
            counterparty_id: request.counterparty_id,
            harvest_id: request.harvest_id,
            quantity_grams: request.quantity_grams,
            occurred_at: request.occurred_at,
        },
    )
}

pub(crate) fn decision_events(
    actor: &Actor,
    ticket: &Ticket,
    decision: &StockDecision,
) -> Vec<EventEnvelope> {
    match decision {
        StockDecision::Requested(request) => vec![stock_requested(actor, ticket, request)],
        StockDecision::Skipped | StockDecision::AwaitingLinks => vec![],
    }
}

pub(crate) fn reversal_requested(
    actor: &Actor,
    ticket: &Ticket,
    movement_id: uuid::Uuid,
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &TicketStockReversalRequested {
            ticket_id: ticket.id(),
            company_id: ticket.company_id(),
            movement_id,
        },
    )
}

#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;

    use shared_kernel::{Actor, DomainError, UseCaseError};
    use uuid::Uuid;

    pub(crate) fn owner(company_id: Uuid) -> Actor {
        Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new())
    }

    pub(crate) fn restricted(company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    pub(crate) fn integration(company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::integration(
            None,
            Uuid::now_v7(),
            company_id,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    pub(crate) fn is_forbidden<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(_)))
    }

    pub(crate) fn not_found<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::NotFound(entity)) => Some(entity),
            _ => None,
        }
    }

    pub(crate) fn rule_code<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
            _ => None,
        }
    }

    pub(crate) fn invalid_field<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => Some(field),
            _ => None,
        }
    }
}
