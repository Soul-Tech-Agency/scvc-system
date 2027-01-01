use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::Serialize;
use shared_kernel::http::{ApiPath, ErrorBody};
use shared_kernel::nfe::{FutureDelivery, NoteItems};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::FiscalState;
use super::invoice_purchase_draft::{PurchaseDraftChoiceData, PurchaseDraftNoteData};
use super::invoice_ticket::decimal;
use crate::application::usecases::invoice::input_purchase_draft::{
    DraftLine, InputPurchaseDraft, InputPurchaseDraftRequest, TripInPurchase,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseDraftProductData {
    id: Uuid,
    #[schema(example = "Fertilizante 04-14-08")]
    name: String,
    /// `kilogram`, `liter`, or `unit`
    #[schema(example = "kilogram")]
    unit: String,
}

/// What the item brings to the stock, by the unit of the product chosen
#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseDraftQuantitiesData {
    /// Grams; `null` when the note doesn't say the kilograms
    #[schema(required = true, example = 10000000)]
    kilogram: Option<i64>,
    /// Milliliters; `null` for an item that isn't in L
    #[schema(required = true)]
    liter: Option<i64>,
    /// `null` for an item that isn't in UN
    #[schema(required = true)]
    unit: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseDraftItemData {
    #[schema(example = "FERTILIZANTE 04-14-08")]
    description: String,
    #[schema(required = true, example = "31052000")]
    ncm: Option<String>,
    #[schema(example = "TON")]
    unit: String,
    /// In `unit`, up to 4 decimals
    #[schema(example = "10")]
    quantity: String,
    /// In reais, up to 10 decimals
    #[schema(example = "2500")]
    unit_price: String,
    /// Its NCM is only of grain products, which a purchase of supplies doesn't take
    is_grain: bool,
    /// The only product outside grain with its NCM
    #[schema(required = true)]
    product: Option<InputPurchaseDraftProductData>,
    quantities: InputPurchaseDraftQuantitiesData,
    /// Cents: the quantity times the price, rounded half up; `null` when it is zero
    #[schema(required = true, example = 2500000)]
    cost: Option<i64>,
}

impl From<DraftLine> for InputPurchaseDraftItemData {
    fn from(line: DraftLine) -> Self {
        Self {
            description: line.item.description,
            ncm: line.item.ncm,
            unit: line.item.unit,
            quantity: decimal(line.item.quantity, 4),
            unit_price: decimal(line.item.unit_price, 10),
            is_grain: line.is_grain,
            product: line.product.map(|product| InputPurchaseDraftProductData {
                id: product.id,
                name: product.name,
                unit: product.unit,
            }),
            quantities: InputPurchaseDraftQuantitiesData {
                kilogram: line.quantities.kilogram,
                liter: line.quantities.liter,
                unit: line.quantities.unit,
            },
            cost: line.cost,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseDraftInstallmentData {
    #[schema(example = "2026-12-12")]
    due_on: NaiveDate,
    /// Cents
    #[schema(example = 1550000)]
    amount: i64,
}

/// A delivery of this sale, by the note that names this one, already in a purchase in force
#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseDraftTripData {
    #[schema(example = "1301")]
    note_number: String,
    /// `input_purchase`, or `purchase` of grain
    #[schema(example = "input_purchase")]
    purchase_kind: &'static str,
    /// `null` for who can't read its kind
    #[schema(required = true)]
    purchase_id: Option<Uuid>,
    #[schema(example = "2026-10-02")]
    purchased_on: NaiveDate,
}

impl From<TripInPurchase> for InputPurchaseDraftTripData {
    fn from(trip: TripInPurchase) -> Self {
        Self {
            note_number: trip.note_number,
            purchase_kind: trip.kind.as_str(),
            purchase_id: trip.purchase_id,
            purchased_on: trip.purchased_on,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseDraftData {
    note: PurchaseDraftNoteData,
    #[schema(example = "Fornecedor Exemplo")]
    issuer_name: String,
    /// The partner with the issuer's document
    #[schema(required = true)]
    supplier: Option<PurchaseDraftChoiceData>,
    /// `read`, `unreadable`, or `none` (no XML)
    #[schema(example = "read")]
    items_state: &'static str,
    items: Vec<InputPurchaseDraftItemData>,
    /// The note's duplicatas; empty when it has none or they can't be read
    installments: Vec<InputPurchaseDraftInstallmentData>,
    /// `invoice` (sold now, delivered later) or `trip` (one of its deliveries)
    #[schema(required = true)]
    future_delivery: Option<&'static str>,
    /// Of an `invoice` note: registering it asks first (`possible_duplicate_title`)
    #[schema(required = false)]
    trips_in_purchases: Vec<InputPurchaseDraftTripData>,
}

impl From<InputPurchaseDraft> for InputPurchaseDraftData {
    fn from(draft: InputPurchaseDraft) -> Self {
        Self {
            note: PurchaseDraftNoteData::new(&draft.invoice, &draft.labels, &draft.xml),
            issuer_name: draft.invoice.issuer_name().to_string(),
            supplier: draft.supplier.map(|partner| PurchaseDraftChoiceData {
                id: partner.id,
                name: partner.name,
            }),
            items_state: match draft.xml.items {
                NoteItems::None => "none",
                NoteItems::Unreadable => "unreadable",
                NoteItems::Read(_) => "read",
            },
            items: draft.lines.into_iter().map(Into::into).collect(),
            installments: draft
                .installments
                .into_iter()
                .map(|installment| InputPurchaseDraftInstallmentData {
                    due_on: installment.due_on,
                    amount: installment.amount,
                })
                .collect(),
            future_delivery: draft.xml.future_delivery.map(FutureDelivery::code),
            trips_in_purchases: draft
                .trips_in_purchases
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseDraftBody {
    data: InputPurchaseDraftData,
}

#[utoipa::path(
    get,
    path = "/invoices/{id}/input-purchase-draft",
    operation_id = "fiscal_invoice_input_purchase_draft",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "What a supplier's note fills in the purchase of supplies; it writes nothing", body = InputPurchaseDraftBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `input_purchase:create` or `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or one that the caller can't see (`not_found`)", body = ErrorBody),
        (status = 422, description = "The note has a purchase in force (`invoice_has_purchase`, with `purchase_id` or `input_purchase_id` for who may read it), made a bill (`invoice_has_title`), is linked to a bill (`invoice_linked_to_title`) or to another operation (`invoice_operation_has_title`), is tied to a scale ticket (`invoice_has_ticket`, with `ticket_id` for who may read it), its month is closed (`period_closed`), it is another company's entry note (`fiscal_note_is_entry`), it is a trip of a sale whose note is in a purchase in force (`invoice_sale_has_purchase`), or it is a CT-e or the company's own (`invalid` on `fiscal_invoice_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "party, finance, inventory, or the file storage could not be read (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<InputPurchaseDraftBody>, UseCaseError> {
    let response = usecases
        .input_purchase_draft
        .handle(&actor, InputPurchaseDraftRequest { id })
        .await?;
    Ok(Json(InputPurchaseDraftBody {
        data: response.data.into(),
    }))
}
