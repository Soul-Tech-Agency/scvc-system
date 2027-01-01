use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use shared_kernel::http::{ApiPath, ErrorBody};
use shared_kernel::nfe::{FutureDelivery, NoteItem, NoteItems};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::invoice_ticket::decimal;
use crate::application::usecases::invoice::InvoiceLabels;
use crate::application::usecases::invoice::purchase_draft::{
    PurchaseDraft, PurchaseDraftRequest, PurchaseDraftUseCase, XmlFacts,
};
use crate::enterprise::entities::invoice::Invoice;

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseDraftNoteData {
    id: Uuid,
    #[schema(example = "4821")]
    number: String,
    #[schema(example = "2026-10-28")]
    issued_on: NaiveDate,
    /// `null` when the company has only its PDF
    #[schema(required = true, example = "2026-10-28T12:30:00Z")]
    issued_at: Option<DateTime<Utc>>,
    #[schema(example = 3000000)]
    total: i64,
    #[schema(required = true, example = "VENDA DE PRODUCAO DO ESTABELECIMENTO")]
    nature: Option<String>,
    #[schema(required = true, example = "xml")]
    source: Option<String>,
    #[schema(required = true, example = "valid")]
    signature: Option<String>,
    /// Recorded after its month was closed: the purchase opens with today
    late: bool,
}

impl PurchaseDraftNoteData {
    pub(super) fn new(invoice: &Invoice, labels: &InvoiceLabels, xml: &XmlFacts) -> Self {
        Self {
            id: invoice.id(),
            number: invoice.number().to_string(),
            issued_on: invoice.issued_on(),
            issued_at: xml.issued_at,
            total: invoice.total(),
            nature: xml.nature.clone(),
            source: labels.source(invoice).map(str::to_string),
            signature: labels.signature(invoice).map(str::to_string),
            late: labels.late_remark(invoice).is_some(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseDraftChoiceData {
    pub(super) id: Uuid,
    #[schema(example = "Milho")]
    pub(super) name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseDraftItemData {
    #[schema(example = "MILHO EM GRAOS")]
    description: String,
    #[schema(required = true, example = "10059010")]
    ncm: Option<String>,
    #[schema(example = "KG")]
    unit: String,
    /// In `unit`, up to 4 decimals
    #[schema(example = "30000")]
    quantity: String,
    /// In reais, up to 10 decimals
    #[schema(example = "1.0333")]
    unit_price: String,
}

impl From<NoteItem> for PurchaseDraftItemData {
    fn from(item: NoteItem) -> Self {
        Self {
            description: item.description,
            ncm: item.ncm,
            unit: item.unit,
            quantity: decimal(item.quantity, 4),
            unit_price: decimal(item.unit_price, 10),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseDraftData {
    note: PurchaseDraftNoteData,
    #[schema(example = "João Exemplo")]
    issuer_name: String,
    /// The partner with the issuer's document
    #[schema(required = true)]
    producer: Option<PurchaseDraftChoiceData>,
    /// The only grain product with the item's NCM
    #[schema(required = true)]
    product: Option<PurchaseDraftChoiceData>,
    /// Grams; `null` with several items or a unit that isn't KG, TON, or SC of 60 kg
    #[schema(required = true, example = 30000000)]
    quantity: Option<i64>,
    /// Cents; `null` as `quantity`
    #[schema(required = true, example = 6200)]
    price_per_sack: Option<i64>,
    /// `read`, `unreadable`, or `none` (no XML)
    #[schema(example = "read")]
    items_state: &'static str,
    items: Vec<PurchaseDraftItemData>,
    /// `invoice` (sold now, delivered later) or `trip` (one of its deliveries)
    #[schema(required = true)]
    future_delivery: Option<&'static str>,
    /// The ticket the note is tied to; `null` without `ticket:read`
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
}

impl From<PurchaseDraft> for PurchaseDraftData {
    fn from(draft: PurchaseDraft) -> Self {
        let PurchaseDraft {
            invoice,
            labels,
            xml,
            producer,
            product,
            quantity_grams,
            price_per_sack,
            ticket_id,
        } = draft;
        let note = PurchaseDraftNoteData::new(&invoice, &labels, &xml);
        let (items_state, items) = match xml.items {
            NoteItems::None => ("none", Vec::new()),
            NoteItems::Unreadable => ("unreadable", Vec::new()),
            NoteItems::Read(items) => ("read", items),
        };
        Self {
            note,
            issuer_name: invoice.issuer_name().to_string(),
            producer: producer.map(|partner| PurchaseDraftChoiceData {
                id: partner.id,
                name: partner.name,
            }),
            product: product.map(|product| PurchaseDraftChoiceData {
                id: product.id,
                name: product.name,
            }),
            quantity: quantity_grams,
            price_per_sack,
            items_state,
            items: items.into_iter().map(Into::into).collect(),
            future_delivery: xml.future_delivery.map(FutureDelivery::code),
            ticket_id,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseDraftBody {
    data: PurchaseDraftData,
}

#[utoipa::path(
    get,
    path = "/invoices/{id}/purchase-draft",
    operation_id = "fiscal_invoice_purchase_draft",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "What a received note fills in the purchase of its grain; it writes nothing", body = PurchaseDraftBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:create` or `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or the company is a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "The note has a purchase (`invoice_has_purchase`, with `purchase_id` or `input_purchase_id` for who may read it), made a bill (`invoice_has_title`), is linked to a bill (`invoice_linked_to_title`) or to another operation (`invoice_operation_has_title`), its month is closed (`period_closed`), it is another company's entry note (`fiscal_note_is_entry`), or it is a CT-e or the company's own (`invalid` on `fiscal_invoice_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "party, finance, inventory, weighing, or the file storage could not be read (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecase): State<Arc<PurchaseDraftUseCase>>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PurchaseDraftBody>, UseCaseError> {
    let response = usecase.handle(&actor, PurchaseDraftRequest { id }).await?;
    Ok(Json(PurchaseDraftBody {
        data: response.data.into(),
    }))
}
