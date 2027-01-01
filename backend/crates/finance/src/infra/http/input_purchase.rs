use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, TitleSummaryData};
use super::purchase::{PurchaseFiscalNoteData, PurchaseNotes};
use super::title::{InstallmentBody, inputs};
use crate::application::usecases::Labels;
use crate::application::usecases::input_purchase::INPUT_RECEIPT_ACTIVE;
use crate::application::usecases::input_purchase::alike::{
    AlikeInputPurchasesRequest, AlikeInputPurchasesUseCase,
};
use crate::application::usecases::input_purchase::close_rest::{
    CloseInputRestRequest, CloseInputRestUseCase,
};
use crate::application::usecases::input_purchase::get::{
    GetInputPurchaseRequest, GetInputPurchaseUseCase,
};
use crate::application::usecases::input_purchase::list::{
    ListInputPurchasesRequest, ListInputPurchasesUseCase,
};
use crate::application::usecases::input_purchase::receive::{
    ReceiveInputPurchaseRequest, ReceiveInputPurchaseUseCase, ReceivedItemInput,
};
use crate::application::usecases::input_purchase::register::{
    InputItemInput, PaidFromInput, PurchaseFreightInput, RegisterInputPurchaseRequest,
    RegisterInputPurchaseUseCase,
};
use crate::application::usecases::input_purchase::reopen_rest::{
    ReopenInputRestRequest, ReopenInputRestUseCase,
};
use crate::application::usecases::input_purchase::undo::{
    UndoInputPurchaseRequest, UndoInputPurchaseUseCase,
};
use crate::enterprise::entities::input_delivery::{Delivered, Deliveries, InputUndo};
use crate::enterprise::entities::input_purchase::InputPurchase;

/// Lets the tests open the purchases to who only receives while a release has the receipts off.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct InputReceiptSwitch(pub bool);

type Receipts = Option<Extension<InputReceiptSwitch>>;

fn receipts_on(switch: Receipts) -> bool {
    switch.map_or(INPUT_RECEIPT_ACTIVE, |Extension(InputReceiptSwitch(on))| on)
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct InputPurchaseItemBody {
    product_id: Uuid,
    #[schema(example = 2_000_000)]
    quantity: i64,
    #[schema(example = 1_200_000)]
    cost: i64,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct PaidFromBody {
    pub account_id: Uuid,
    /// Paid with this card; `account_id`: the bank account a debit card debits now, or the credit card's own
    pub card_id: Option<Uuid>,
    /// Credit card only: in how many bills it falls, one when absent
    #[schema(minimum = 1, maximum = 99, example = 3)]
    pub installments: Option<i16>,
    #[schema(example = "2026-03-10")]
    pub settled_on: NaiveDate,
}

impl From<PaidFromBody> for PaidFromInput {
    fn from(paid: PaidFromBody) -> Self {
        Self {
            account_id: paid.account_id,
            card_id: paid.card_id,
            installments: paid.installments,
            settled_on: paid.settled_on,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct InputPurchaseFreightBody {
    #[schema(minimum = 1, example = 100_000)]
    value: i64,
    /// Absent when the freight is in the supplier's own nota
    carrier_id: Option<Uuid>,
    /// The carrier's payable: required with `carrier_id`, else refused
    #[schema(example = "2026-04-10")]
    due_on: Option<NaiveDate>,
}

impl From<InputPurchaseFreightBody> for PurchaseFreightInput {
    fn from(freight: InputPurchaseFreightBody) -> Self {
        Self {
            value: freight.value,
            carrier_id: freight.carrier_id,
            due_on: freight.due_on,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterInputPurchaseBody {
    supplier_id: Uuid,
    #[schema(example = "4521")]
    invoice_number: Option<String>,
    #[schema(example = "2026-03-10")]
    purchased_on: NaiveDate,
    category_id: Uuid,
    items: Vec<InputPurchaseItemBody>,
    installments: Option<Vec<InstallmentBody>>,
    paid_from: Option<PaidFromBody>,
    freight: Option<InputPurchaseFreightBody>,
    /// The bought purchase request this input purchase is the expense of
    purchase_request_id: Option<Uuid>,
    /// That purchase request's version the caller saw; refused if it is another now
    purchase_request_version: Option<i64>,
    /// `true`: the goods didn't come yet; else they enter the stock now
    awaits_delivery: Option<bool>,
    /// The received note it is opened from; needs `invoice:read`, and is refused to the assistant (403)
    fiscal_invoice_id: Option<Uuid>,
    /// With `fiscal_invoice_id`, `true` saves it although the supplier already has something with that amount, or a delivery of this note's sale is already in a purchase (`possible_duplicate_title`)
    confirm_duplicate: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseItemData {
    product_id: Uuid,
    #[schema(required = true, example = "Diesel S10")]
    product_name: Option<String>,
    #[schema(required = true, example = "fuel")]
    product_category: Option<String>,
    #[schema(required = true, example = "diesel_s10")]
    product_subcategory: Option<String>,
    #[schema(required = true, example = "liter")]
    product_unit: Option<String>,
    /// It has no page any more; its name comes still, unless it was deleted for good
    #[schema(required = false, example = false)]
    product_removed: bool,
    quantity: i64,
    #[schema(required = true)]
    cost: Option<i64>,
    /// What the item enters the stock with: its cost and its share of the freight
    #[schema(required = true)]
    stock_cost: Option<i64>,
    /// Seeds in kg: grams per package, as they were when it was bought
    #[schema(required = true, example = 20_000)]
    package_grams: Option<i64>,
    /// The item's place in the purchase, from 1
    #[schema(required = false, example = 1)]
    line: i16,
    /// What came, the `excess_quantity` included; the whole `quantity` when `awaits_delivery` is `false`
    #[schema(required = false)]
    received_quantity: i64,
    /// What came beyond what was bought
    #[schema(required = false)]
    excess_quantity: i64,
    /// What was closed as not coming
    #[schema(required = false)]
    closed_quantity: i64,
    /// What is still to come
    #[schema(required = false)]
    missing_quantity: i64,
    /// The part of `stock_cost` still to come
    #[schema(required = false)]
    missing_cost: Option<i64>,
}

/// `null` for the names and the texts typed when an integration key or the assistant asks
#[derive(Debug, Serialize, ToSchema)]
pub struct InputUndoData {
    at: DateTime<Utc>,
    /// `null` also when an integration key did it
    #[schema(required = true, example = "Maria Souza")]
    by_name: Option<String>,
    #[schema(required = true)]
    reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputReceiptItemData {
    /// The item's `line`
    #[schema(example = 1)]
    line: i16,
    /// What came, the `excess` included
    quantity: i64,
    /// What came beyond what was bought
    excess: i64,
    /// What it entered the stock with
    #[schema(required = true)]
    cost: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputReceiptData {
    id: Uuid,
    received_on: NaiveDate,
    #[schema(required = true, example = "João Souza")]
    received_by_name: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    excess_reason: Option<String>,
    items: Vec<InputReceiptItemData>,
    /// Not `null`: it doesn't count
    undone: Option<InputUndoData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseClosingData {
    id: Uuid,
    /// The item's `line`
    #[schema(example = 1)]
    line: i16,
    quantity: i64,
    #[schema(required = true)]
    cost: Option<i64>,
    /// `null` when an integration key or the assistant asks
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true, example = "Maria Souza")]
    closed_by_name: Option<String>,
    closed_at: DateTime<Utc>,
    /// Not `null`: it doesn't count
    reopened: Option<InputUndoData>,
}

fn undone_data(undone: Option<&InputUndo>, labels: &Labels) -> Option<InputUndoData> {
    undone.map(|undone| InputUndoData {
        at: undone.at,
        by_name: undone
            .by
            .and_then(|id| labels.member(id))
            .map(str::to_string),
        reason: undone.reason.clone(),
    })
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseData {
    id: Uuid,
    supplier_id: Uuid,
    #[schema(required = true, example = "Posto Estrada")]
    supplier_name: Option<String>,
    #[schema(required = true)]
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    /// `null` without `input_purchase:read`
    #[schema(required = true)]
    category_id: Option<Uuid>,
    #[schema(required = true, example = "Combustível")]
    category_name: Option<String>,
    #[schema(example = "registered")]
    status: String,
    /// What the supplier is paid: the items and the freight of the same nota
    #[schema(required = true)]
    total: Option<i64>,
    /// The freight in the cost of the items, `null` without one
    #[schema(required = true, example = 100_000)]
    freight_value: Option<i64>,
    /// The freight paid to a carrier, `null` when it is in the supplier's nota
    #[schema(required = true)]
    freight_id: Option<Uuid>,
    items: Vec<InputPurchaseItemData>,
    #[serde(flatten)]
    title: TitleSummaryData,
    #[schema(required = true)]
    barter_contract_id: Option<Uuid>,
    /// The purchase request this input purchase is the expense of
    #[schema(required = true)]
    purchase_request_id: Option<Uuid>,
    #[schema(required = true, example = "012/2026")]
    purchase_request_number: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = false)]
    version: i64,
    /// The goods enter the stock at each receipt; `false` when they entered at the register
    #[schema(required = false)]
    awaits_delivery: bool,
    /// `awaiting`, `partial`, `received`, `received_with_difference`, or `not_received`; `null` when canceled, reversed, or undone
    #[schema(example = "received")]
    delivery: Option<String>,
    undone: Option<InputUndoData>,
    /// The undone ones included, by `received_on`
    #[schema(required = false)]
    receipts: Vec<InputReceiptData>,
    /// What will not come, the reopened ones included, by `closed_at`
    #[schema(required = false)]
    closings: Vec<InputPurchaseClosingData>,
    /// The note it was opened from, only in the answers of `POST /input-purchases` and `GET /input-purchases/{id}`; `null` without `invoice:read` or once the note was removed
    fiscal_note: Option<PurchaseFiscalNoteData>,
}

impl InputPurchaseData {
    fn new(
        purchase: &InputPurchase,
        labels: &Labels,
        barter_contract_id: Option<Uuid>,
        deliveries: &Deliveries,
    ) -> Self {
        let delivered = Delivered::of(purchase, deliveries);
        let name = |id: Uuid| labels.member(id).map(str::to_string);
        Self {
            id: purchase.id(),
            supplier_id: purchase.supplier_id(),
            supplier_name: labels.partner(purchase.supplier_id()).map(str::to_string),
            invoice_number: purchase.invoice_number().map(str::to_string),
            purchased_on: purchase.purchased_on(),
            category_id: Some(purchase.category_id()),
            category_name: labels
                .category(purchase.category_id())
                .map(|category| category.name().to_string()),
            status: purchase.status().as_str().to_string(),
            total: Some(purchase.total()),
            freight_value: purchase.freight_value(),
            freight_id: purchase.freight_id(),
            items: purchase
                .items()
                .iter()
                .zip(purchase.stock_costs())
                .zip((1_i16..).zip(&delivered.lines))
                .map(|((item, stock_cost), (line, delivered))| {
                    let product = labels.product(item.product_id());
                    InputPurchaseItemData {
                        product_id: item.product_id(),
                        product_name: product.map(|product| product.name.clone()),
                        product_category: product.map(|product| product.category.clone()),
                        product_subcategory: product
                            .and_then(|product| product.subcategory.clone()),
                        product_unit: product.map(|product| product.unit.clone()),
                        product_removed: labels.product_removed(item.product_id()),
                        quantity: item.quantity(),
                        cost: Some(item.cost()),
                        stock_cost: Some(stock_cost),
                        package_grams: item.package_grams(),
                        line,
                        received_quantity: delivered.received,
                        excess_quantity: delivered.excess,
                        closed_quantity: delivered.closed,
                        missing_quantity: delivered.missing,
                        missing_cost: Some(delivered.missing_cost),
                    }
                })
                .collect(),
            title: TitleSummaryData::from_labels(labels, purchase.id()),
            barter_contract_id,
            purchase_request_id: purchase.purchase_request_id(),
            purchase_request_number: purchase
                .purchase_request_id()
                .and_then(|id| labels.purchase_request_number(id))
                .map(str::to_string),
            created_at: purchase.created_at(),
            version: purchase.version(),
            awaits_delivery: purchase.awaits_delivery(),
            delivery: delivered
                .delivery
                .map(|delivery| delivery.as_str().to_string()),
            undone: undone_data(purchase.undone(), labels),
            receipts: deliveries
                .receipts
                .iter()
                .map(|receipt| InputReceiptData {
                    id: receipt.id,
                    received_on: receipt.received_on,
                    received_by_name: name(receipt.received_by),
                    created_at: receipt.created_at,
                    excess_reason: receipt.excess_reason.clone(),
                    items: receipt
                        .items
                        .iter()
                        .map(|item| InputReceiptItemData {
                            line: item.line,
                            quantity: item.quantity,
                            excess: item.excess,
                            cost: Some(item.cost),
                        })
                        .collect(),
                    undone: undone_data(receipt.undone.as_ref(), labels),
                })
                .collect(),
            closings: deliveries
                .closings
                .iter()
                .map(|closing| InputPurchaseClosingData {
                    id: closing.id,
                    line: closing.line,
                    quantity: closing.quantity,
                    cost: Some(closing.cost),
                    reason: closing.reason.clone(),
                    closed_by_name: name(closing.closed_by),
                    closed_at: closing.closed_at,
                    reopened: undone_data(closing.reopened.as_ref(), labels),
                })
                .collect(),
            fiscal_note: None,
        }
    }
}

impl InputPurchaseData {
    /// Who only receives the goods sees no price, and not what the purchase is for.
    fn seen_by(self, actor: &Actor) -> Self {
        if actor.has("input_purchase:read") {
            self
        } else {
            self.without_values()
        }
    }

    fn without_values(mut self) -> Self {
        self.total = None;
        self.freight_value = None;
        self.freight_id = None;
        self.barter_contract_id = None;
        self.category_id = None;
        self.category_name = None;
        self.purchase_request_id = None;
        self.purchase_request_number = None;
        self.fiscal_note = None;
        self.title = TitleSummaryData::of(None, 0, 0, 0);
        for item in &mut self.items {
            item.cost = None;
            item.stock_cost = None;
            item.missing_cost = None;
        }
        for item in self
            .receipts
            .iter_mut()
            .flat_map(|receipt| &mut receipt.items)
        {
            item.cost = None;
        }
        for closing in &mut self.closings {
            closing.cost = None;
        }
        self
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseBody {
    data: InputPurchaseData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InputPurchaseListBody {
    data: Vec<InputPurchaseData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct InputPurchaseListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    supplier_id: Option<Uuid>,
    product_id: Option<Uuid>,
    #[param(example = "registered")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    in_barter: Option<bool>,
    /// `true`: only with something still to come; `false`: only without
    pending_delivery: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/input-purchases",
    operation_id = "finance_input_purchase_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per purchase, sent again with every retry of the same request. For 7 days, the same key and body answer the purchase the first request saved, and save nothing")),
    request_body(
        content = RegisterInputPurchaseBody,
        description = "A purchase of supplies (no grain): the supplier, the items with their total costs, and either the payable's `installments` (adding up to the items' total, with the freight of the same nota) or `paid_from`, for one already paid (the payable is then settled on that date from that account). `freight` enters the stock's cost, shared among the items by value: without `carrier_id` it is in the supplier's nota and payable; with it, the carrier gets a payable of its own, due on `freight.due_on`, and the caller also needs `freight:create`"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the input purchase the first request saved, as it is now, with `barter_contract_id` always `null`, and the payable's fields `null` for a caller without `input_purchase:read`; nothing is saved, and `inventory` registers no other entry", body = InputPurchaseBody),
        (status = 201, description = "The input purchase and its payable; `inventory` then registers one entry per item in the company's own stock, or none yet with `awaits_delivery`", body = InputPurchaseBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `input_purchase:create`, or `freight:create` when the freight is of a carrier, or `invoice:read` with `fiscal_invoice_id` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The card, or: The supplier, the carrier, a product, the category, the account, the purchase request (`purchase_request_id`), or the received note doesn't exist in the company, or the note is hidden by the payroll rule (`not_found`)", body = ErrorBody),
        (status = 409, description = "`card_id` debits another account than `account_id`, or has another account of its own (`card_account_changed`); The category or the account was removed at the same time, or another expense of the same purchase request is being registered (`conflict`); with `fiscal_invoice_id` and without `confirm_duplicate`, the supplier already has a purchase, a freight, or an account typed by hand with the amount of the note or of this purchase, up to 30 days from the note's date, or the note is of a whole sale for future delivery and one that names it is already in a purchase (`possible_duplicate_title`, each in `error.registered` with its `reason`): nothing is saved, ask the person", body = ErrorBody),
        (status = 422, description = "The date before a credit card started (`card_before_start`), its account sent without `card_id` (`card_has_bills`), or the month of a bill already checked (`period_closed`); A grain product (`product_is_grain`), an income category (`category_kind_mismatch`), installments that don't add up (`installments_total_mismatch`), a purchase request not bought yet (`purchase_request_not_bought`), changed since the version sent (`purchase_request_changed`), or that already has an expense (`purchase_request_has_expense`), or invalid data (`invalid`, with `field`); `awaits_delivery` before it can be used (`input_receipt_unavailable`); a note with a purchase (`invoice_has_purchase`, with `error.input_purchase_id` or `error.purchase_id` for who may read it), with a bill (`invoice_has_title`, `invoice_linked_to_title`), linked to another operation (`invoice_operation_has_title`), of an entry (`fiscal_note_is_entry`), tied to a scale ticket (`invoice_has_ticket`), or of one trip of a sale whose note already has its purchase (`invoice_sale_has_purchase`); a closed month, the purchase's, its note's or the one its payable is due in (`period_closed`); the `Idempotency-Key` already saved a purchase with another body (`idempotency_key_reused`), or that purchase was canceled or reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage of the received note could not be read in time (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    Extension(PurchaseNotes(notes)): Extension<PurchaseNotes>,
    IdempotentJson(body, retry): IdempotentJson<RegisterInputPurchaseBody>,
) -> Result<(StatusCode, Json<InputPurchaseBody>), UseCaseError> {
    let response =
        RegisterInputPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .opened_from(body.fiscal_invoice_id, notes)
            .confirming_duplicate(body.confirm_duplicate.unwrap_or_default())
            .handle(
                &actor,
                RegisterInputPurchaseRequest {
                    retry,
                    supplier_id: body.supplier_id,
                    invoice_number: body.invoice_number,
                    purchased_on: body.purchased_on,
                    category_id: body.category_id,
                    items: body
                        .items
                        .iter()
                        .map(|item| InputItemInput {
                            product_id: item.product_id,
                            quantity: item.quantity,
                            cost: item.cost,
                        })
                        .collect(),
                    installments: body.installments.map(inputs),
                    paid_from: body.paid_from.map(Into::into),
                    freight: body.freight.map(Into::into),
                    purchase_request_id: body.purchase_request_id,
                    purchase_request_version: body.purchase_request_version,
                    awaits_delivery: body.awaits_delivery.unwrap_or_default(),
                },
            )
            .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(InputPurchaseBody {
            data: InputPurchaseData {
                fiscal_note: response.fiscal_note.map(PurchaseFiscalNoteData::from),
                ..InputPurchaseData::new(
                    &response.data,
                    &response.labels,
                    None,
                    &response.deliveries,
                )
            },
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/input-purchases",
    operation_id = "finance_input_purchase_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(InputPurchaseListQuery),
    responses(
        (status = 200, description = "The company's input purchases, latest first (`purchased_on`, `created_at`, then `id`); `product_id` finds the purchases with an item of that product; `from` and `to` are dates on `purchased_on`; `in_barter` finds the purchases in (`true`) or out of (`false`) a sale contract's barter part, and `barter_contract_id` names that contract; without `input_purchase:read`, the costs, the total, the freight, the payable, that contract, the category, and the purchase request come empty", body = InputPurchaseListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `input_purchase:read`, and `input_receipt:create` too while `input_receipts_active`, or with `in_barter` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    switch: Receipts,
    actor: Actor,
    ApiQuery(query): ApiQuery<InputPurchaseListQuery>,
) -> Result<Json<InputPurchaseListBody>, UseCaseError> {
    let response =
        ListInputPurchasesUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .with_receipts(receipts_on(switch))
            .handle(
                &actor,
                ListInputPurchasesRequest {
                    page: query.page,
                    per_page: query.per_page,
                    supplier_id: query.supplier_id,
                    product_id: query.product_id,
                    status: query.status,
                    from: query.from,
                    to: query.to,
                    in_barter: query.in_barter,
                    pending_delivery: query.pending_delivery,
                },
            )
            .await?;
    let none = Deliveries::default();
    Ok(Json(InputPurchaseListBody {
        data: response
            .data
            .iter()
            .map(|purchase| {
                InputPurchaseData::new(
                    purchase,
                    &response.labels,
                    response.barter_contracts.get(&purchase.id()).copied(),
                    response.deliveries.get(&purchase.id()).unwrap_or(&none),
                )
                .seen_by(&actor)
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/input-purchases/{id}",
    operation_id = "finance_input_purchase_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The input purchase's id")),
    responses(
        (status = 200, description = "The input purchase, with its items and its payable; without `input_purchase:read`, the costs, the total, the freight, the payable, `barter_contract_id`, the category, and the purchase request come empty", body = InputPurchaseBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `input_purchase:read`, and `input_receipt:create` too while `input_receipts_active` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such input purchase in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    switch: Receipts,
    actor: Actor,
    Extension(PurchaseNotes(notes)): Extension<PurchaseNotes>,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<InputPurchaseBody>, UseCaseError> {
    let response =
        GetInputPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .with_receipts(receipts_on(switch))
            .reading_notes(notes)
            .handle(&actor, GetInputPurchaseRequest { id })
            .await?;
    Ok(Json(InputPurchaseBody {
        data: InputPurchaseData {
            fiscal_note: response.fiscal_note.map(PurchaseFiscalNoteData::from),
            ..InputPurchaseData::new(
                &response.data,
                &response.labels,
                response.barter_contract_id,
                &response.deliveries,
            )
        }
        .seen_by(&actor),
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UndoInputPurchaseBody {
    /// The purchase's current `version`
    #[schema(example = 0)]
    version: i64,
    /// Why, with line breaks if wanted
    #[schema(
        example = "Pedido registrado duas vezes",
        min_length = 1,
        max_length = 10000
    )]
    reason: String,
}

#[utoipa::path(
    post,
    path = "/input-purchases/{id}/undo",
    operation_id = "finance_input_purchase_undo",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The input purchase's id")),
    request_body = UndoInputPurchaseBody,
    responses(
        (status = 200, description = "The purchase nothing came of, undone: its bills are reversed on today's date. One with goods in the stock is undone by one of its entries, in `POST /movements/{id}/reverse`", body = InputPurchaseBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `movement:create` or `input_purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such input purchase in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The purchase changed since `version`, or at the same time (`conflict`); the stock has its goods, or they are on their way (`input_purchase_awaiting_stock`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`; already undone (`input_purchase_not_waiting`); the month of the purchase, or today's, is closed (`period_closed`); one of its bills has a payment (`title_has_settlements`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn undo(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UndoInputPurchaseBody>,
) -> Result<Json<InputPurchaseBody>, UseCaseError> {
    let response =
        UndoInputPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UndoInputPurchaseRequest {
                    id,
                    version: body.version,
                    reason: body.reason,
                },
            )
            .await?;
    Ok(Json(InputPurchaseBody {
        data: InputPurchaseData::new(
            &response.data,
            &response.labels,
            response.barter_contract_id,
            &response.deliveries,
        ),
    }))
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterInputReceiptItemBody {
    /// The item's `line`
    #[schema(example = 1)]
    line: i16,
    /// All that came, in the unit of the item's `quantity`
    #[schema(minimum = 1, example = 1_000_000)]
    quantity: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterInputReceiptBody {
    /// The purchase's current `version`
    #[schema(example = 0)]
    version: i64,
    #[schema(example = "2026-03-12")]
    received_on: NaiveDate,
    /// Required, and kept, only when more came than was missing
    #[schema(example = "O fornecedor mandou a mais", max_length = 10000)]
    excess_reason: Option<String>,
    /// Only the items that came
    items: Vec<RegisterInputReceiptItemBody>,
}

#[utoipa::path(
    post,
    path = "/input-purchases/{id}/receipts",
    operation_id = "finance_input_receipt_register",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The input purchase's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per receipt, sent again with every retry of the same request. For 7 days, the same key and body answer the purchase as it is now, and save nothing"),
    ),
    request_body = RegisterInputReceiptBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the purchase as it is now; nothing is saved", body = InputPurchaseBody),
        (status = 201, description = "The purchase with the new receipt; `inventory` then registers one entry per item that came, on `received_on`. No bill changes. Without `input_purchase:read`, the values come empty, as in `GET /input-purchases/{id}`", body = InputPurchaseBody),
        (status = 400, description = "Malformed id, body or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `input_receipt:create`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such input purchase in the company, or one of the products was deleted for good (`not_found`)", body = ErrorBody),
        (status = 409, description = "The purchase changed since `version`, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The purchase entered the stock at its register, or was undone (`input_purchase_not_waiting`); `invalid` on `items` (none, zero or less, a line repeated or that the purchase doesn't have), on `received_on` (after today) or on `excess_reason`; what was missing of an item was closed (`input_item_closed`); the month of `received_on` is closed (`period_closed`); `idempotency_key_reused`; the receipt that key saved was undone since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn receive(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterInputReceiptBody>,
) -> Result<(StatusCode, Json<InputPurchaseBody>), UseCaseError> {
    let response =
        ReceiveInputPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ReceiveInputPurchaseRequest {
                    id,
                    version: body.version,
                    received_on: body.received_on,
                    excess_reason: body.excess_reason,
                    items: body
                        .items
                        .iter()
                        .map(|item| ReceivedItemInput {
                            line: item.line,
                            quantity: item.quantity,
                        })
                        .collect(),
                    retry,
                },
            )
            .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let received = response.data;
    Ok((
        status,
        Json(InputPurchaseBody {
            data: InputPurchaseData::new(
                &received.data,
                &received.labels,
                received.barter_contract_id,
                &received.deliveries,
            )
            .seen_by(&actor),
        }),
    ))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseInputRestBody {
    /// The purchase's current `version`
    #[schema(example = 0)]
    version: i64,
    /// The `line` of each item whose missing quantity won't come
    lines: Vec<i16>,
    /// Why, with line breaks if wanted
    #[schema(
        example = "O fornecedor não tem mais",
        min_length = 1,
        max_length = 10000
    )]
    reason: String,
}

#[utoipa::path(
    post,
    path = "/input-purchases/{id}/closings",
    operation_id = "finance_input_purchase_close_rest",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The input purchase's id")),
    request_body = CloseInputRestBody,
    responses(
        (status = 200, description = "The purchase, with one more closing for each line; no stock and no money moves. Without `input_purchase:read`, the values come empty, as in `GET /input-purchases/{id}`", body = InputPurchaseBody),
        (status = 400, description = "Malformed id or body, an unknown body field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `input_receipt:create`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such input purchase in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The purchase changed since `version`, or at the same time (`conflict`); nothing was written", body = ErrorBody),
        (status = 422, description = "The purchase entered the stock at its register, or was undone (`input_purchase_not_waiting`); `invalid` on `lines` (none, or one with nothing missing) or on `reason`; nothing was written", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close_rest(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CloseInputRestBody>,
) -> Result<Json<InputPurchaseBody>, UseCaseError> {
    let response = CloseInputRestUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            CloseInputRestRequest {
                id,
                lines: body.lines,
                version: body.version,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(InputPurchaseBody {
        data: InputPurchaseData::new(
            &response.data,
            &response.labels,
            response.barter_contract_id,
            &response.deliveries,
        )
        .seen_by(&actor),
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReopenInputRestBody {
    /// The purchase's current `version`
    #[schema(example = 0)]
    version: i64,
    /// Why, with line breaks if wanted
    #[schema(
        example = "O fornecedor achou o resto",
        min_length = 1,
        max_length = 10000
    )]
    reason: String,
}

#[utoipa::path(
    post,
    path = "/input-purchases/{id}/closings/{closing_id}/reopen",
    operation_id = "finance_input_purchase_reopen_rest",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The input purchase's id"),
        ("closing_id" = Uuid, Path, description = "The closing's id"),
    ),
    request_body = ReopenInputRestBody,
    responses(
        (status = 200, description = "The purchase, with the closing `reopened` and its quantity missing again. Without `input_purchase:read`, the values come empty, as in `GET /input-purchases/{id}`", body = InputPurchaseBody),
        (status = 400, description = "Malformed id or body, an unknown body field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `input_receipt:create`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such input purchase in the company, or no such closing in it (`not_found`)", body = ErrorBody),
        (status = 409, description = "The purchase changed since `version`, or at the same time (`conflict`); nothing was written", body = ErrorBody),
        (status = 422, description = "The purchase entered the stock at its register, or was undone (`input_purchase_not_waiting`); `invalid` on `reason`; nothing was written", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen_rest(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((id, closing_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<ReopenInputRestBody>,
) -> Result<Json<InputPurchaseBody>, UseCaseError> {
    let response = ReopenInputRestUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ReopenInputRestRequest {
                id,
                closing_id,
                version: body.version,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(InputPurchaseBody {
        data: InputPurchaseData::new(
            &response.data,
            &response.labels,
            response.barter_contract_id,
            &response.deliveries,
        )
        .seen_by(&actor),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AlikeInputPurchasesQuery {
    supplier_id: Option<Uuid>,
    category_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlikeInputPurchaseData {
    id: Uuid,
    purchased_on: NaiveDate,
    #[schema(required = true, example = "Posto Estrada")]
    supplier_name: Option<String>,
    #[schema(required = true, example = "Combustível")]
    category_name: Option<String>,
    total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlikeInputPurchasesData {
    total: i64,
    purchases: Vec<AlikeInputPurchaseData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlikeInputPurchasesBody {
    data: AlikeInputPurchasesData,
}

#[utoipa::path(
    get,
    path = "/input-purchases/alike",
    operation_id = "finance_input_purchase_alike",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(AlikeInputPurchasesQuery),
    responses(
        (status = 200, description = "The purchases of supplies that may already count what an expense linked to a talhão pays: `registered`, of the last 120 days, of that supplier or of that category, latest first. `total` counts them all and `purchases` lists up to 10; without `input_purchase:read`, `total` is only 0 or 1 (whether there is one) and `purchases` is empty. Without `supplier_id` and `category_id`, none", body = AlikeInputPurchasesBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "None of `title:create`, `title:update`, `transaction:create`, and `transaction:update` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn alike(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<AlikeInputPurchasesQuery>,
) -> Result<Json<AlikeInputPurchasesBody>, UseCaseError> {
    let response =
        AlikeInputPurchasesUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                AlikeInputPurchasesRequest {
                    supplier_id: query.supplier_id,
                    category_id: query.category_id,
                },
            )
            .await?;
    let labels = &response.labels;
    Ok(Json(AlikeInputPurchasesBody {
        data: AlikeInputPurchasesData {
            total: response.total,
            purchases: response
                .data
                .iter()
                .map(|purchase| AlikeInputPurchaseData {
                    id: purchase.id(),
                    purchased_on: purchase.purchased_on(),
                    supplier_name: labels.partner(purchase.supplier_id()).map(str::to_string),
                    category_name: labels
                        .category(purchase.category_id())
                        .map(|category| category.name().to_string()),
                    total: purchase.total(),
                })
                .collect(),
        },
    }))
}
