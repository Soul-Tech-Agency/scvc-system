use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::invoice::ticket::{
    TicketView, TieTicketRequest, TieTicketUseCase, UntieTicketRequest, UntieTicketUseCase,
};

pub struct TicketUseCases {
    pub tie: TieTicketUseCase,
    pub untie: UntieTicketUseCase,
}

type TicketState = State<Arc<TicketUseCases>>;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TieTicketBody {
    ticket_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceTicketData {
    id: Uuid,
    #[schema(example = "48213")]
    code: String,
    #[schema(required = true)]
    day: Option<NaiveDate>,
    #[schema(required = true, example = "29700")]
    weight_kg: Option<String>,
    /// `false` when the ticket was corrected to an exit after the tie; null when it was removed
    #[schema(required = true)]
    inbound: Option<bool>,
    removed: bool,
}

impl From<TicketView> for InvoiceTicketData {
    fn from(ticket: TicketView) -> Self {
        Self {
            id: ticket.id,
            code: ticket.code,
            day: ticket.day,
            weight_kg: ticket.weight_grams.map(|grams| decimal(grams, 3)),
            inbound: ticket.inbound,
            removed: ticket.removed,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceTicketBody {
    data: InvoiceTicketData,
}

/// An amount counted in its last decimal place, without zeros to spare.
pub(super) fn decimal(amount: i64, places: u32) -> String {
    let unit = 10_i64.pow(places);
    let width = places as usize;
    format!("{}.{:0width$}", amount / unit, amount % unit)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

#[utoipa::path(
    put,
    path = "/invoices/{id}/ticket",
    operation_id = "fiscal_invoice_ticket_set",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    request_body = TieTicketBody,
    responses(
        (status = 200, description = "The note's ticket, in the place of the one it had; no stock, purchase or bill changes", body = InvoiceTicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` or `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note or ticket in the company, or it was removed (`not_found`); always in a farm", body = ErrorBody),
        (status = 409, description = "The note or its ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "An outbound ticket, a CT-e or a note the company itself issued (`invalid`, with `field`), a ticket of another note (`ticket_has_invoice`), a note whose purchase of supplies puts the goods in the stock (`invoice_has_purchase`, with `input_purchase_id` for who may read it), or a note of a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set(
    State(usecases): TicketState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<TieTicketBody>,
) -> Result<Json<InvoiceTicketBody>, UseCaseError> {
    let response = usecases
        .tie
        .handle(
            &actor,
            TieTicketRequest {
                id,
                ticket_id: body.ticket_id,
            },
        )
        .await?;
    Ok(Json(InvoiceTicketBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    delete,
    path = "/invoices/{id}/ticket",
    operation_id = "fiscal_invoice_ticket_remove",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 204, description = "The note has no ticket (also when it had none)"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` or `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or it was removed (`not_found`); always in a farm", body = ErrorBody),
        (status = 409, description = "The note or its ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A note of a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): TicketState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .untie
        .handle(&actor, UntieTicketRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_goes_with_its_decimals_and_without_zeros_to_spare() {
        for (amount, places, text) in [
            (29_700_000, 3, "29700"),
            (17_459_500, 3, "17459.5"),
            (17_459_050, 3, "17459.05"),
            (0, 3, "0"),
            (300_000_000, 4, "30000"),
            (10_333_000_000, 10, "1.0333"),
            (333, 10, "0.0000000333"),
        ] {
            assert_eq!(decimal(amount, places), text);
        }
    }
}
