use std::sync::Arc;

use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::PageMeta;
use shared_kernel::storage::{FileStorage, StagedUploads};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::ports::expense_payment_directory::ExpensePayment;
use crate::application::usecases::quote_file::QuoteFiles;
use crate::application::usecases::{Labels, Ports, Repositories};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct Procurement {
    pub repositories: Repositories,
    pub ports: Ports,
    pub quote_files: QuoteFiles,
    pub file_storage: Arc<dyn FileStorage>,
    pub uploads: Arc<dyn StagedUploads>,
}

pub type ProcurementState = State<Arc<Procurement>>;

pub fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteData {
    id: Uuid,
    #[schema(example = "Casa do Construtor")]
    store_name: String,
    #[schema(example = 3_800)]
    product_unit_price: i64,
    #[schema(example = 500)]
    service_unit_price: i64,
    #[schema(required = true, example = "https://loja-a.example/modelo-1")]
    link: Option<String>,
    #[schema(required = true, max_length = 200, example = "Modelo 1")]
    model: Option<String>,
    #[schema(required = true, example = "2")]
    quantity: Option<String>,
    #[schema(minimum = 0, example = 8_000)]
    freight: i64,
    #[schema(required = true, max_length = 10_000)]
    notes: Option<String>,
    #[schema(example = 43_000)]
    total: i64,
    lowest: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskRef {
    id: Uuid,
    #[schema(example = 12)]
    number: i64,
    #[schema(required = true, example = "Cotação das câmeras")]
    title: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MarkData {
    quote_id: Uuid,
    #[schema(required = true, example = "Entrega no mesmo dia")]
    reason: Option<String>,
    #[schema(required = true)]
    marked_by: Option<Uuid>,
    #[schema(required = true, example = "Ana")]
    marked_by_name: Option<String>,
    marked_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChoiceData {
    #[schema(required = true)]
    quote_id: Option<Uuid>,
    #[schema(example = "Loja B")]
    store_name: String,
    #[schema(example = 41_000)]
    amount: i64,
    #[schema(required = true)]
    lowest: Option<bool>,
    #[schema(required = true, example = "Entrega no mesmo dia")]
    reason: Option<String>,
    #[schema(required = true)]
    chosen_by: Option<Uuid>,
    #[schema(required = true, example = "Ana")]
    chosen_by_name: Option<String>,
    chosen_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApprovalData {
    #[schema(example = "rejected")]
    decision: String,
    #[schema(required = true)]
    quote_id: Option<Uuid>,
    #[schema(example = "Loja C")]
    store_name: String,
    #[schema(example = 44_500)]
    amount: i64,
    #[schema(required = true, example = "Compre na Loja B")]
    note: Option<String>,
    decided_by: Uuid,
    #[schema(required = true, example = "Magno")]
    decided_by_name: Option<String>,
    decided_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BoughtData {
    bought_on: NaiveDate,
    #[schema(example = "Marcelino")]
    bought_by: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CancellationData {
    #[schema(example = "Não precisa mais")]
    reason: String,
    canceled_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExpensePaymentData {
    Open,
    Partial,
    Paid,
}

impl From<ExpensePayment> for ExpensePaymentData {
    fn from(payment: ExpensePayment) -> Self {
        match payment {
            ExpensePayment::Open => Self::Open,
            ExpensePayment::Partial => Self::Partial,
            ExpensePayment::Paid => Self::Paid,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseData {
    #[schema(example = "title")]
    origin: String,
    origin_id: Uuid,
    #[schema(example = 41_000)]
    amount: i64,
    recorded: bool,
    #[schema(required = true, inline)]
    payment: Option<ExpensePaymentData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseRequestData {
    id: Uuid,
    #[schema(required = true)]
    task: Option<TaskRef>,
    #[schema(example = "012/2026")]
    number: String,
    requested_on: NaiveDate,
    #[schema(example = "Cimento CP-II 50 kg")]
    item: String,
    #[schema(required = true)]
    product_id: Option<Uuid>,
    #[schema(required = true, example = "Óleo 15W40")]
    product_name: Option<String>,
    #[schema(example = "10")]
    quantity: String,
    #[schema(example = "bag")]
    unit: String,
    #[schema(example = "Zé (oficina)")]
    requested_by: String,
    #[schema(required = true)]
    notes: Option<String>,
    #[schema(example = "quoting")]
    status: String,
    pending_expense: bool,
    approval_refused: bool,
    #[schema(required = true)]
    quotes: Option<Vec<QuoteData>>,
    #[schema(required = true, example = 41_000)]
    lowest_total: Option<i64>,
    #[schema(required = true)]
    mark: Option<MarkData>,
    #[schema(required = true)]
    choice: Option<ChoiceData>,
    #[schema(required = true)]
    approval: Option<ApprovalData>,
    #[schema(required = true)]
    bought: Option<BoughtData>,
    #[schema(required = true)]
    cancellation: Option<CancellationData>,
    #[schema(required = true)]
    expense: Option<ExpenseData>,
    version: i64,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseRequestListItemData {
    id: Uuid,
    #[schema(required = true)]
    task: Option<TaskRef>,
    #[schema(example = "012/2026")]
    number: String,
    requested_on: NaiveDate,
    #[schema(example = "Cimento CP-II 50 kg")]
    item: String,
    #[schema(required = true)]
    product_id: Option<Uuid>,
    #[schema(required = true, example = "Óleo 15W40")]
    product_name: Option<String>,
    #[schema(example = "10")]
    quantity: String,
    #[schema(example = "bag")]
    unit: String,
    #[schema(example = "Zé (oficina)")]
    requested_by: String,
    #[schema(required = true)]
    notes: Option<String>,
    #[schema(example = "quoting")]
    status: String,
    pending_expense: bool,
    approval_refused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Vec<QuoteData>>, required = false)]
    quotes: Option<Option<Vec<QuoteData>>>,
    #[schema(required = true, example = 3)]
    quotes_count: Option<usize>,
    #[schema(required = true, example = 41_000)]
    lowest_total: Option<i64>,
    #[schema(required = true)]
    mark: Option<MarkData>,
    #[schema(required = true)]
    choice: Option<ChoiceData>,
    #[schema(required = true)]
    approval: Option<ApprovalData>,
    #[schema(required = true)]
    bought: Option<BoughtData>,
    #[schema(required = true)]
    cancellation: Option<CancellationData>,
    #[schema(required = true)]
    expense: Option<ExpenseData>,
    version: i64,
    created_at: DateTime<Utc>,
}

fn task_ref(request: &PurchaseRequest, labels: &Labels) -> Option<TaskRef> {
    let id = request.task_id()?;
    labels.task(id).map(|task| TaskRef {
        id,
        number: task.number(),
        title: task.title().map(str::to_string),
    })
}

fn quotes_data(request: &PurchaseRequest) -> Vec<QuoteData> {
    request
        .quote_totals()
        .map(|(quote, total)| QuoteData {
            id: quote.id(),
            store_name: quote.store_name().to_string(),
            product_unit_price: quote.product_unit_price(),
            service_unit_price: quote.service_unit_price(),
            link: quote.link().map(str::to_string),
            model: quote.model().map(str::to_string),
            quantity: quote
                .quantity()
                .map(|quantity| quantity.value().to_string()),
            freight: quote.freight(),
            notes: quote.notes().map(str::to_string),
            total,
            lowest: request.lowest_total() == Some(total),
        })
        .collect()
}

fn mark_data(request: &PurchaseRequest, labels: &Labels) -> Option<MarkData> {
    request.mark().map(|mark| MarkData {
        quote_id: mark.quote_id(),
        reason: mark.reason().map(str::to_string),
        marked_by: mark.marked_by(),
        marked_by_name: mark
            .marked_by()
            .and_then(|id| labels.user(id))
            .map(str::to_string),
        marked_at: mark.marked_at(),
    })
}

fn choice_data(request: &PurchaseRequest, labels: &Labels) -> Option<ChoiceData> {
    request.choice().map(|choice| ChoiceData {
        quote_id: choice.quote_id(),
        store_name: choice.store_name().to_string(),
        amount: choice.amount(),
        lowest: request.choice_is_lowest(),
        reason: choice.reason().map(str::to_string),
        chosen_by: choice.chosen_by(),
        chosen_by_name: choice
            .chosen_by()
            .and_then(|id| labels.user(id))
            .map(str::to_string),
        chosen_at: choice.chosen_at(),
    })
}

fn approval_data(request: &PurchaseRequest, labels: &Labels) -> Option<ApprovalData> {
    request.approval().map(|approval| ApprovalData {
        decision: approval.decision().as_str().to_string(),
        quote_id: approval.quote_id(),
        store_name: approval.store_name().to_string(),
        amount: approval.amount(),
        note: approval.note().map(str::to_string),
        decided_by: approval.decided_by(),
        decided_by_name: labels.user(approval.decided_by()).map(str::to_string),
        decided_at: approval.decided_at(),
    })
}

fn expense_data(request: &PurchaseRequest, labels: &Labels) -> Option<ExpenseData> {
    request.expense().map(|expense| ExpenseData {
        origin: expense.origin().as_str().to_string(),
        origin_id: expense.origin_id(),
        amount: expense.amount(),
        recorded: expense.recorded(),
        payment: labels.expense_payment(request).map(Into::into),
    })
}

fn bought_data(request: &PurchaseRequest) -> Option<BoughtData> {
    request.bought().map(|bought| BoughtData {
        bought_on: bought.bought_on(),
        bought_by: bought.bought_by().to_string(),
    })
}

fn cancellation_data(request: &PurchaseRequest) -> Option<CancellationData> {
    request.cancellation().map(|cancellation| CancellationData {
        reason: cancellation.reason().to_string(),
        canceled_at: cancellation.canceled_at(),
    })
}

impl PurchaseRequestData {
    pub fn new(request: &PurchaseRequest, labels: &Labels) -> Self {
        let prices = labels.shows_prices(request);
        Self {
            id: request.id(),
            task: task_ref(request, labels),
            number: request.number().to_string(),
            requested_on: request.requested_on(),
            item: request.item().to_string(),
            product_id: request.product_id(),
            product_name: request
                .product_id()
                .and_then(|id| labels.product(id))
                .map(str::to_string),
            quantity: request.quantity().value().to_string(),
            unit: request.unit().as_str().to_string(),
            requested_by: request.requested_by().to_string(),
            notes: request.notes().map(str::to_string),
            status: request.status().as_str().to_string(),
            pending_expense: request.pending_expense(),
            approval_refused: request.approval_refused(),
            quotes: prices.then(|| quotes_data(request)),
            lowest_total: request.lowest_total().filter(|_| prices),
            mark: mark_data(request, labels).filter(|_| prices),
            choice: choice_data(request, labels).filter(|_| prices),
            approval: approval_data(request, labels).filter(|_| prices),
            bought: bought_data(request),
            cancellation: cancellation_data(request),
            expense: expense_data(request, labels).filter(|_| prices),
            version: request.version(),
            created_at: request.created_at(),
        }
    }
}

impl PurchaseRequestListItemData {
    pub fn new(request: &PurchaseRequest, labels: &Labels, with_quotes: bool) -> Self {
        let prices = labels.shows_prices(request);
        Self {
            id: request.id(),
            task: task_ref(request, labels),
            number: request.number().to_string(),
            requested_on: request.requested_on(),
            item: request.item().to_string(),
            product_id: request.product_id(),
            product_name: request
                .product_id()
                .and_then(|id| labels.product(id))
                .map(str::to_string),
            quantity: request.quantity().value().to_string(),
            unit: request.unit().as_str().to_string(),
            requested_by: request.requested_by().to_string(),
            notes: request.notes().map(str::to_string),
            status: request.status().as_str().to_string(),
            pending_expense: request.pending_expense(),
            approval_refused: request.approval_refused(),
            quotes: with_quotes.then(|| prices.then(|| quotes_data(request))),
            quotes_count: prices.then(|| request.quotes().len()),
            lowest_total: request.lowest_total().filter(|_| prices),
            mark: mark_data(request, labels).filter(|_| prices),
            choice: choice_data(request, labels).filter(|_| prices),
            approval: approval_data(request, labels).filter(|_| prices),
            bought: bought_data(request),
            cancellation: cancellation_data(request),
            expense: expense_data(request, labels).filter(|_| prices),
            version: request.version(),
            created_at: request.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseRequestBody {
    pub data: PurchaseRequestData,
}

impl PurchaseRequestBody {
    pub fn new(request: &PurchaseRequest, labels: &Labels) -> Self {
        Self {
            data: PurchaseRequestData::new(request, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseRequestListBody {
    pub data: Vec<PurchaseRequestListItemData>,
    pub meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NamesBody {
    pub data: Vec<String>,
}

pub const REQUEST: &str = "The whole request: `task` (the task it was born in, `null` without one; its `title` is `null` for who can't open the task), `number` (`NNN/AAAA`), `quantity` (a decimal string), `status`, `pending_expense` (bought without an expense recorded, or whose expense was undone), its `quotes` in the order they were registered (each with its `link`, `model`, `quantity` (`null` for the request's), `freight`, `notes`, its `total`, the quantity (the quote's own, or the request's) times both unit prices, rounded half up to the cent, plus the freight, and `lowest` for the lowest total of the request, any model, every tie marked), `lowest_total` (`null` without quotes), `mark` (the quote marked \"Escolhida\", `null` without one; `marked_by` is `null` for an integration key), `choice` (`quote_id` and `lowest` `null` for a store and value typed without a quote), `approval`, `bought`, `cancellation`, and `expense` (its `payment`, read from the account to pay each time, is `open` with nothing paid, `partial`, or `paid` only when it is fully settled; what was not charged or forgiven doesn't count as paid, what was settled in a barter does; `null` when the expense was undone or its account isn't found). For a caller without `quote:read` who isn't, now, a responsible of its task, `quotes`, `lowest_total`, `mark`, `choice`, `approval`, and `expense` come `null`. `product_name`, `marked_by_name`, `chosen_by_name`, and `decided_by_name` are `null` when the other module no longer finds them";
