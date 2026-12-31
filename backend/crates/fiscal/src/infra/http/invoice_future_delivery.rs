use axum::Json;
use axum::extract::State;
use serde::Serialize;
use shared_kernel::http::{ApiPath, ErrorBody};
use shared_kernel::nfe::FutureDelivery;
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::FiscalState;
use crate::application::usecases::import::analysis::role_text;
use crate::application::usecases::invoice::future_delivery::{
    FutureDeliveryRequest, FutureDeliveryView,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct FutureDeliveryInvoiceNoteData {
    /// `null` when the company doesn't have it
    #[schema(required = true)]
    id: Option<Uuid>,
    #[schema(example = "1234")]
    number: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FutureDeliveryLinkData {
    /// `purchase` or `input_purchase`
    #[schema(example = "input_purchase")]
    kind: &'static str,
    id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FutureDeliveryData {
    /// `invoice` (sold now, delivered later), `trip` (one of its deliveries), or `null` (neither)
    #[schema(required = true)]
    kind: Option<&'static str>,
    /// By the XML: `recipient`, `issuer`, or `null` when neither is this company
    #[schema(required = true, example = "recipient")]
    company_role: Option<&'static str>,
    /// The invoice note that a trip note names
    #[schema(required = true)]
    invoice_note: Option<FutureDeliveryInvoiceNoteData>,
    /// The purchase the invoice note is in, for who may link this note, still in none
    #[schema(required = true)]
    link_suggestion: Option<FutureDeliveryLinkData>,
    /// The two notes are in different purchases of inputs
    another_input_purchase: bool,
}

impl From<FutureDeliveryView> for FutureDeliveryData {
    fn from(view: FutureDeliveryView) -> Self {
        Self {
            kind: view.notes.kind.map(FutureDelivery::code),
            company_role: view.company_role.map(role_text),
            invoice_note: view
                .notes
                .invoice_note
                .map(|note| FutureDeliveryInvoiceNoteData {
                    id: note.id,
                    number: note.number,
                }),
            link_suggestion: view.link_suggestion.map(|purchase| FutureDeliveryLinkData {
                kind: purchase.kind().as_str(),
                id: purchase.id(),
            }),
            another_input_purchase: view.another_input_purchase,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FutureDeliveryBody {
    data: FutureDeliveryData,
}

#[utoipa::path(
    get,
    path = "/invoices/{id}/future-delivery",
    operation_id = "fiscal_invoice_future_delivery",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "The sale for future delivery a received note belongs to, and the company's side, read from its XML; any other note has only the side, and one without a readable XML has nothing", body = FutureDeliveryBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "finance or the file storage could not be read (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<FutureDeliveryBody>, UseCaseError> {
    let response = usecases
        .future_delivery
        .handle(&actor, FutureDeliveryRequest { id })
        .await?;
    Ok(Json(FutureDeliveryBody {
        data: response.data.into(),
    }))
}
