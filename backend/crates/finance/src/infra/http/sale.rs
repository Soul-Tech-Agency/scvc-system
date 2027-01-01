use std::sync::Arc;

use axum::extract::State;
use axum::{Extension, Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{
    ContractSummaryData, DeliveryCommissionData, FinanceState, TitleSummaryData,
    fixation_offset_only, fixation_title_status,
};
use super::purchase::PurchaseNotes;
use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::ports::fiscal_note_reader::FiscalNoteReader;
use crate::application::usecases::Labels;
use crate::application::usecases::company_withdrawal::TypedAnswer;
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::application::usecases::sale::get::{GetSaleRequest, GetSaleUseCase};
use crate::application::usecases::sale::list::{ListSalesRequest, ListSalesUseCase};
use crate::application::usecases::sale::reallocation::LineRequest;
use crate::application::usecases::sale::set_allocations::{
    SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
};
use crate::application::usecases::sale::suggestion::{
    SuggestAllocationsRequest, SuggestAllocationsUseCase, SuggestionCandidate,
};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::enterprise::entities::sale::{Sale, SaleItem};
use crate::enterprise::value_objects::allocation::AllocationLine;

/// Why the grain left, when it was no sale. With none of the fields, the grain waits for it in
/// `GET /company-withdrawals`
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CancelSaleBody {
    /// `own_use`, `donation`, `sample` or `other`
    #[schema(example = "donation")]
    purpose: Option<String>,
    /// Up to 200 characters
    #[schema(example = "Festa da comunidade")]
    reason: Option<String>,
    /// Who received it, a partner of the company
    recipient_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSaleBody {
    buyer_id: Option<Uuid>,
    #[schema(example = 6_500)]
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
    /// Only with `price_per_sack`: the receivable's due date, not before the sale's; without it, the date of the receivable it replaces or, with none, the company's term for buyers (`GET /finance/default-due`)
    due_on: Option<NaiveDate>,
    #[schema(example = 3)]
    version: Option<i64>,
    confirm_end_allocations: Option<bool>,
    confirm_over_contract: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AllocationLineBody {
    contract_id: Uuid,
    #[schema(example = 19_219_800)]
    quantity: i64,
}

#[derive(Clone)]
pub struct SaleNotes(pub Arc<dyn FiscalNoteDirectory>);

/// `app` hands in the ports the split and a fixation's removal read a sale's NF-e through, and a
/// purchase the note it is opened from; without them the routes answer an error, never a write that
/// ignores the note.
pub fn with_fiscal_notes(
    router: Router,
    notes: Arc<dyn FiscalNoteDirectory>,
    reader: Arc<dyn FiscalNoteReader>,
) -> Router {
    router
        .layer(Extension(SaleNotes(notes)))
        .layer(Extension(PurchaseNotes(reader)))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaleCorrectionBody {
    #[schema(example = "Contrato trocado na digitação")]
    note: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSaleAllocationsBody {
    #[schema(example = 3)]
    version: i64,
    allocations: Vec<AllocationLineBody>,
    #[schema(example = 6_500)]
    remainder_price_per_sack: Option<i64>,
    confirm_over_contract: Option<bool>,
    confirm_end_allocations: Option<bool>,
    correction: Option<SaleCorrectionBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SuggestionCandidateData {
    contract_id: Uuid,
    #[schema(required = true, example = "008/2026")]
    number: Option<String>,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    partner_name: Option<String>,
    delivery_from: NaiveDate,
    quantity: i64,
    delivered: i64,
    remaining: i64,
    complete: bool,
    over_delivered: bool,
    #[schema(example = "fixed")]
    pricing: String,
    #[schema(required = true, example = 13_000)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    premium: Option<i64>,
    #[schema(example = "open")]
    status: String,
    #[schema(example = "term")]
    payment_modality: String,
    #[schema(required = true, example = 30)]
    payment_term_days: Option<i32>,
    #[schema(required = true)]
    payment_due_on: Option<NaiveDate>,
    has_brokerage: bool,
    has_barter: bool,
}

impl SuggestionCandidateData {
    fn new(candidate: &SuggestionCandidate, labels: &Labels) -> Self {
        let contract = &candidate.contract;
        let payment = contract.payment();
        Self {
            contract_id: contract.id(),
            number: contract.number().map(|number| number.as_str().to_string()),
            partner_name: labels.partner(contract.partner_id()).map(str::to_string),
            delivery_from: contract.delivery_from(),
            quantity: candidate.quantity,
            delivered: candidate.delivered,
            remaining: candidate.remaining,
            complete: candidate.complete,
            over_delivered: candidate.over_delivered,
            pricing: contract.pricing().as_str().to_string(),
            price_per_sack: contract.pricing().price_per_sack(),
            premium: contract.premium(),
            status: if contract.closed_at().is_some() {
                "closed".to_string()
            } else {
                "open".to_string()
            },
            payment_modality: payment.modality().as_str().to_string(),
            payment_term_days: payment.term_days(),
            payment_due_on: payment.due_on(),
            has_brokerage: candidate.has_brokerage,
            has_barter: !contract.barter_purchase_ids().is_empty(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SuggestionLineData {
    contract_id: Uuid,
    quantity: i64,
}

impl From<&AllocationLine> for SuggestionLineData {
    fn from(line: &AllocationLine) -> Self {
        Self {
            contract_id: line.target_id,
            quantity: line.quantity,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AllocationSuggestionData {
    candidates: Vec<SuggestionCandidateData>,
    lines: Vec<SuggestionLineData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AllocationSuggestionBody {
    data: AllocationSuggestionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleItemData {
    quantity: i64,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    value: Option<i64>,
    #[schema(required = true)]
    fixation_id: Option<Uuid>,
    #[schema(required = true)]
    fixation_fixed_on: Option<NaiveDate>,
    #[schema(required = true)]
    fixation_receivable_id: Option<Uuid>,
    #[schema(required = true)]
    fixation_receivable_amount: Option<i64>,
    #[schema(required = true, example = "open")]
    fixation_receivable_status: Option<String>,
    /// The fixation's receivable is closed with no money, only by an encontro de contas
    #[schema(required = false)]
    fixation_receivable_offset_only: bool,
    /// What an encontro de contas settled of the fixation's receivable
    #[schema(required = false)]
    fixation_receivable_encontro_amount: i64,
    #[schema(required = true)]
    board_price_id: Option<Uuid>,
    #[schema(required = true)]
    board_price: Option<i64>,
    #[schema(required = true)]
    board_price_effective_at: Option<DateTime<Utc>>,
}

impl SaleItemData {
    fn new(item: &SaleItem, labels: &Labels) -> Self {
        let fixation = item.fixation_id().and_then(|id| labels.fixation(id));
        let receivable = item.fixation_id().and_then(|id| labels.title_of(id));
        let entry = item.board_price_id().and_then(|id| labels.board_price(id));
        Self {
            quantity: item.quantity(),
            price_per_sack: item.price_per_sack(),
            value: item.value(),
            fixation_id: item.fixation_id(),
            fixation_fixed_on: fixation.map(|fixation| fixation.fixed_on()),
            fixation_receivable_id: receivable.map(|title| title.id()),
            fixation_receivable_amount: receivable
                .map(|title| title.amount() - labels.reversed_share(title.id(), None)),
            fixation_receivable_status: receivable
                .map(|title| fixation_title_status(title, labels).to_string()),
            fixation_receivable_encontro_amount: receivable
                .map_or(0, |title| labels.encontro_share(title.id(), None)),
            fixation_receivable_offset_only: receivable
                .is_some_and(|title| fixation_offset_only(title, labels)),
            board_price_id: item.board_price_id(),
            board_price: entry.map(|entry| entry.price_per_sack()),
            board_price_effective_at: entry.map(|entry| entry.effective_at()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleAllocationData {
    id: Uuid,
    contract_id: Uuid,
    #[schema(required = true, example = "007/2026")]
    contract_number: Option<String>,
    /// The partner `contract_partner_name` names.
    contract_partner_id: Option<Uuid>,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    contract_partner_name: Option<String>,
    #[schema(required = true, example = "fixed")]
    contract_pricing: Option<String>,
    #[schema(required = true, example = 13_000)]
    contract_price_per_sack: Option<i64>,
    #[schema(required = true, example = "open")]
    contract_status: Option<String>,
    over_contract: bool,
    #[schema(example = 19_219_800)]
    quantity: i64,
    #[schema(example = 1)]
    position: i16,
    #[schema(required = true)]
    value: Option<i64>,
    unpriced_quantity: i64,
    #[serde(flatten)]
    title: TitleSummaryData,
    #[schema(required = true)]
    commission: Option<DeliveryCommissionData>,
}

impl SaleAllocationData {
    fn all(sale: &Sale, labels: &Labels) -> Vec<Self> {
        sale.allocations()
            .active()
            .iter()
            .map(|allocation| {
                let contract = labels.contract(allocation.target_id());
                Self {
                    id: allocation.id(),
                    contract_id: allocation.target_id(),
                    contract_number: contract
                        .and_then(|contract| contract.number())
                        .map(|number| number.as_str().to_string()),
                    contract_partner_id: contract
                        .map(|contract| contract.partner_id())
                        .filter(|partner| labels.partner(*partner).is_some()),
                    contract_partner_name: contract
                        .and_then(|contract| labels.partner(contract.partner_id()))
                        .map(str::to_string),
                    contract_pricing: contract
                        .map(|contract| contract.pricing().as_str().to_string()),
                    contract_price_per_sack: contract
                        .and_then(|contract| contract.pricing().price_per_sack()),
                    contract_status: contract.map(|contract| {
                        if contract.closed_at().is_some() {
                            "closed".to_string()
                        } else {
                            "open".to_string()
                        }
                    }),
                    over_contract: labels
                        .contract_over_delivered(allocation.target_id())
                        .unwrap_or(false),
                    quantity: allocation.quantity(),
                    position: allocation.position(),
                    value: sale.allocation_value(allocation.id()),
                    unpriced_quantity: sale
                        .allocation_items(allocation.id())
                        .filter(|item| !item.is_priced())
                        .map(SaleItem::quantity)
                        .sum(),
                    title: allocation_title(sale, allocation.id(), labels),
                    commission: allocation_commission(sale, allocation.id(), labels),
                }
            })
            .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleData {
    id: Uuid,
    movement_id: Uuid,
    #[schema(example = "exit")]
    movement_kind: String,
    /// Charges a grain debt: undone only in the debts' history, never here
    #[schema(required = false)]
    grain_debt_charge: bool,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "000123")]
    ticket_scale_code: Option<String>,
    #[schema(required = true)]
    buyer_id: Option<Uuid>,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    buyer_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    quantity: i64,
    sold_on: NaiveDate,
    #[schema(example = "pending")]
    status: String,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[serde(flatten)]
    contract: ContractSummaryData,
    allocations: Vec<SaleAllocationData>,
    unallocated_quantity: i64,
    items: Vec<SaleItemData>,
    unpriced_quantity: i64,
    #[schema(required = true)]
    value: Option<i64>,
    #[serde(flatten)]
    title: TitleSummaryData,
    #[schema(required = true)]
    commission: Option<DeliveryCommissionData>,
    #[schema(example = 3)]
    version: i64,
    created_at: DateTime<Utc>,
}

/// The ids a share's receivable and commission may be found under in the labels.
fn money_ids(sale: &Sale, allocation_id: Uuid) -> impl Iterator<Item = Uuid> {
    let legacy = sale.holds_legacy_money(allocation_id).then_some(sale.id());
    std::iter::once(allocation_id).chain(legacy)
}

fn allocation_title(sale: &Sale, allocation_id: Uuid, labels: &Labels) -> TitleSummaryData {
    let contract_id = sale
        .allocations()
        .active()
        .iter()
        .find(|allocation| allocation.id() == allocation_id && !sale.is_undone())
        .map(|allocation| allocation.target_id());
    money_ids(sale, allocation_id)
        .find(|id| labels.title_of(*id).is_some())
        .map_or_else(
            || TitleSummaryData::of(None, 0, 0, 0),
            |id| TitleSummaryData::of_load(labels, id, contract_id),
        )
}

fn allocation_commission(
    sale: &Sale,
    allocation_id: Uuid,
    labels: &Labels,
) -> Option<DeliveryCommissionData> {
    money_ids(sale, allocation_id).find_map(|id| DeliveryCommissionData::of(labels, id))
}

impl SaleData {
    fn new(sale: &Sale, labels: &Labels) -> Self {
        Self {
            id: sale.id(),
            movement_id: sale.movement_id(),
            movement_kind: sale.movement_kind().as_str().to_string(),
            grain_debt_charge: sale.grain_debt_action_id().is_some(),
            ticket_id: sale.ticket_id(),
            ticket_scale_code: sale
                .ticket_id()
                .and_then(|id| labels.ticket(id))
                .map(str::to_string),
            buyer_id: sale.buyer_id(),
            buyer_name: sale
                .buyer_id()
                .and_then(|id| labels.partner(id))
                .map(str::to_string),
            product_id: sale.product_id(),
            product_name: labels
                .product(sale.product_id())
                .map(|product| product.name.clone()),
            harvest_id: sale.harvest_id(),
            harvest_name: sale
                .harvest_id()
                .and_then(|id| labels.harvest(id))
                .map(str::to_string),
            quantity: sale.quantity(),
            sold_on: sale.sold_on(),
            status: sale.status().as_str().to_string(),
            price_per_sack: sale.price_per_sack(),
            contract: ContractSummaryData::of(
                sale.whole_allocation().map(|whole| whole.target_id()),
                labels,
            ),
            allocations: SaleAllocationData::all(sale, labels),
            unallocated_quantity: sale.unallocated_quantity(),
            items: sale
                .items()
                .iter()
                .map(|item| SaleItemData::new(item, labels))
                .collect(),
            unpriced_quantity: sale.unpriced_quantity(),
            value: sale.value(),
            title: match sale.whole_allocation_id() {
                Some(id) => allocation_title(sale, id, labels),
                None => TitleSummaryData::of_load(labels, sale.id(), None),
            },
            commission: match sale.whole_allocation_id() {
                Some(id) => allocation_commission(sale, id, labels),
                None => DeliveryCommissionData::of(labels, sale.id()),
            },
            version: sale.version(),
            created_at: sale.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleBody {
    data: SaleData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleListBody {
    data: Vec<SaleData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SaleListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    buyer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "pending")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    contract_id: Option<Uuid>,
    ticket_id: Option<Uuid>,
    movement_id: Option<Uuid>,
    #[param(value_type = Option<bool>, example = true)]
    unallocated: Option<String>,
    #[param(value_type = Option<bool>, example = true)]
    awaiting_contract: Option<String>,
    /// `exit` (a sale from the company's stock) or `transfer` (a sale to a producer,
    /// "Vendas a produtores")
    #[param(example = "transfer")]
    movement_kind: Option<String>,
}

#[utoipa::path(
    get,
    path = "/sales",
    operation_id = "finance_sale_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(SaleListQuery),
    responses(
        (status = 200, description = "The company's sales (they follow the stock's exits from the company's own stock and its sale transfers), latest first (`sold_on`, `created_at`, then `id`); `from` and `to` are dates on `sold_on`; `contract_id` keeps the sales with an active allocation to that contract; `unallocated=true` keeps the sales not canceled, other than sales to producers, with a quantity no contract takes (`unallocated_quantity` above 0, \"Com saldo não alocado\"), `unallocated=false` the others, before the page is cut; `awaiting_contract=true` keeps the loads a person must put in a contract (from the company's stock, without a price and in no contract, whose buyer has an open sale contract of their product and harvest), `awaiting_contract=false` the others, also before the page, and `meta.total` counts them; `movement_kind` is `exit` (sales from the company's stock) or `transfer` (sales to producers, \"Vendas a produtores\"), also before the page. Each one carries its `allocations` and `unallocated_quantity`, as in `finance_sale_get`", body = SaleListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:read`, or, with `awaiting_contract`, `sale:update` or `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, period, `unallocated`, `awaiting_contract`, or `movement_kind` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SaleListQuery>,
) -> Result<Json<SaleListBody>, UseCaseError> {
    let response = ListSalesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListSalesRequest {
                page: query.page,
                per_page: query.per_page,
                buyer_id: query.buyer_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                status: query.status,
                from: query.from,
                to: query.to,
                contract_id: query.contract_id,
                ticket_id: query.ticket_id,
                movement_id: query.movement_id,
                unallocated: query.unallocated,
                movement_kind: query.movement_kind,
                awaiting_contract: query.awaiting_contract,
            },
        )
        .await?;
    Ok(Json(SaleListBody {
        data: response
            .data
            .iter()
            .map(|sale| SaleData::new(sale, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/sales/{id}",
    operation_id = "finance_sale_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    responses(
        (status = 200, description = "The sale, with its priced items and its receivable, and its broker's `commission` (`id`, `value`, `status`), `null` without one and for a caller without `commission:read`. `allocations` lists its active shares by contract, in `position` order (contract number, buyer, pricing, `contract_price_per_sack` (the `fixed` price, `null` a fixar), `contract_status` (`open` or `closed`), `over_contract` (the contract's `delivered` passes its quantity, \"Acima do contrato\"), quantity, `position`, value, unpriced quantity, its own receivable (`sale_allocation` origin) as `title_id`, `title_status`, `title_next_due_on`, `title_overdue` and the other `title_*` fields, all `null` for a part a fixar, whose money is in the fixations' receivables, and its commission, `null` without `commission:read`), and `unallocated_quantity` what no contract takes; the flat `contract_*` fields are filled only when one allocation takes the whole quantity, and the flat `title_*` and `commission` then show that allocation's, otherwise the sale's own (the remainder's)", body = SaleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SaleBody>, UseCaseError> {
    let response = GetSaleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetSaleRequest { id })
        .await?;
    Ok(Json(SaleBody {
        data: SaleData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/sales/{id}",
    operation_id = "finance_sale_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    request_body(
        content = UpdateSaleBody,
        description = "Prices a pending sale: the buyer, and either the buyer's typed price or a sale contract of the buyer for the product and the sale's harvest. `contract_id` is one allocation of the whole quantity (it replaces any split, as `finance_sale_allocations_set` with one line of the sale's quantity); `price_per_sack` prices the whole sale with no allocation. When the sale is split (it has allocations, none of the whole quantity), a `price_per_sack` or a `contract_id` ends the split: it is refused while a part's own receivable, or a fixation receivable a part a fixar feeds, has a settlement or an offset (`sale_split_locked`), and otherwise needs `confirm_end_allocations: true` with the sale's `version` (the list of what it undoes is the sale's `allocations`). The whole load on one contract is no split: it needs neither field. Split or not, a `contract_id` that takes the contract past its quantity needs `confirm_over_contract: true` (`allocation_over_contract` without it, nothing saved); the contract that already has the whole sale is not checked again. `version`, when sent, must be the sale's current one. A new buyer is re-checked against every allocated contract, and an allocation with a receivable of its own ends and is created again for him; on a split sale that needs the same `confirm_end_allocations: true` and `version`. Nothing is removed: a receivable undone is reversed (\"Estornado\"). With a buyer and every item priced, the sale is priced and its receivables are generated (for a contract a fixar, its items' values join their fixations' receivables)"
    ),
    responses(
        (status = 200, description = "The sale; allocated to a contract with a broker, it earns his commission (`commission`, `null` for a caller without `commission:read`), and leaving a contract undoes the commission it earned there", body = SaleBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale, buyer, or contract in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "`version` is not the sale's current one, or it or a contract changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not pending (`sale_not_pending`); a sale whose stored items don't add up to its allocations (`sale_split_mismatch`); an edit that ends the sale's split while a part's receivable or a fixation receivable it feeds has a settlement or an offset (`sale_split_locked` on `price_per_sack` or `contract_id`, with `contract_id` and `title_id`; with \"Estorne o Não cobrado antes.\" when that title has a live Não cobrado), or that edit, or a new buyer of a split sale, without `confirm_end_allocations: true` (`sale_split_confirmation_required` on `confirm_end_allocations`), or confirmed without `version` (`invalid` on `version`), a `contract_id` that takes the contract past its quantity without `confirm_over_contract: true` (`allocation_over_contract`, with `over_contract`, or only `contract_id` without `contract:read`), a contract the sale's buyer is not a buyer of (the principal or an additional buyer), or of another product or kind (`contract_mismatch`), of another harvest (`contract_harvest_mismatch`), or closed (`contract_closed`), a fixation receivable already settled (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), or an ended allocation's receivable with a settlement or its broker's payable paid (`title_has_settlements`, with `title_id` and `contract_id`), or invalid data (`invalid`, with `field`); a closed month, the sale's or the one a receivable is due in (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateSaleBody>,
) -> Result<Json<SaleBody>, UseCaseError> {
    let response = UpdateSaleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdateSaleRequest {
                id,
                buyer_id: body.buyer_id,
                price_per_sack: body.price_per_sack,
                contract_id: body.contract_id,
                due_on: body.due_on,
                version: body.version,
                confirm_end_allocations: body.confirm_end_allocations,
                confirm_over_contract: body.confirm_over_contract,
            },
        )
        .await?;
    Ok(Json(SaleBody {
        data: SaleData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    put,
    path = "/sales/{id}/allocations",
    operation_id = "finance_sale_allocations_set",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    request_body(
        content = SetSaleAllocationsBody,
        description = "Replaces the sale's whole list of allocations, under its `version`: each line a sale contract and a quantity in grams above 0, at most 20 lines, each contract on one line only; `[]` removes every allocation. A line unchanged (same contract and quantity) keeps its allocation, receivable and commission; a changed or removed one is ended and its receivable and commission reversed (\"Estornado\"), a new one is priced by its contract (a `fixed` contract's price, or that contract's fixations, oldest first) and gets its own receivable (a `fixed` contract, due by its terms) and its broker's commission. `remainder_price_per_sack` prices what no contract takes (\"venda avulsa\", one receivable that keeps the due date of the one it replaces, the remainder's or the only one among the contracts that leave the sale; with none, the company's term for buyers, `GET /finance/default-due`); without it a remainder of the same grams keeps its price and its receivable, and one whose grams change stays unpriced, with no receivable (the old one is reversed). `confirm_over_contract: true` saves lines that take a contract past its quantity. A priced sale changes too, with `confirm_end_allocations: true`; a part whose receivable has a settlement never does. While the sale has an NF-e processing or authorized, a change is a correction: `correction.note` gives the reason (at most 500 characters), and neither the sale's value nor the installments may change. A change of a part a fixar whose fixation receivable has a settlement or an offset needs the reason too, and never takes that receivable below what was settled on it"
    ),
    responses(
        (status = 200, description = "The sale with its new `allocations`, `unallocated_quantity` and `version`, as in `finance_sale_get`; a list equal to the saved one changes nothing", body = SaleBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale, or a contract not found in the company or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The sale's `version` is not the current one, or it, a contract, or a receivable it would undo changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "More than 20 lines (`invalid` on `allocations`); a quantity of 0 or less (`invalid` on `allocations[i].quantity`); a contract the sale's buyer is not a buyer of, of another product or kind (`contract_mismatch`), of another harvest (`contract_harvest_mismatch`), or closed (`contract_closed`; a line kept unchanged is not re-checked for it), on `allocations[i].contract_id`; a contract repeated on a later line (`invalid` on that line's `allocations[i].contract_id`, with `contract_id`); lines above the sale's quantity (`allocation_exceeds_sale`); a sale to a producer, which is never allocated (`invalid` on `allocations`); a remainder price with nothing left without contract, or of 0 or less (`invalid` on `remainder_price_per_sack`); lines that take contracts past their quantity without `confirm_over_contract: true` (`allocation_over_contract`, with `over_contract`: `[{ contract_id, number, excess }]`, `excess` in grams, and `field` on the first such line's `allocations[i].quantity`; without `contract:read`, `over_contract` is omitted and the first contract is in `contract_id`); a receivable that would be reversed and has a settlement or an offset, a fixation receivable with less open than what leaves it, or a commission already paid (`title_has_settlements`, with `title_id`, the allocation's `contract_id`, and `field` on its line's `allocations[i].quantity`, or `allocations` when the line was removed, or `remainder_price_per_sack` for the remainder's receivable); a change of a priced sale, or one that leaves the remainder without its typed price, without `confirm_end_allocations: true` (`sale_split_confirmation_required` on `confirm_end_allocations`); a change of a sale with an NF-e processing or authorized, or of a part a fixar whose fixation receivable has a settlement or an offset, without `correction` (`sale_allocation_locked`), of its value (`sale_invoiced_value_change`), or of its receivables' installments (`sale_invoiced_terms_change`); a `correction` without a note, empty, or too long (`invalid` on `correction`); a canceled or undone sale (`sale_not_pending`); a sale whose stored items don't add up to its allocations (`sale_split_mismatch`); a closed month, the sale's or the one a receivable is due in (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_allocations(
    State(finance): FinanceState,
    Extension(SaleNotes(notes)): Extension<SaleNotes>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<SetSaleAllocationsBody>,
) -> Result<Json<SaleBody>, UseCaseError> {
    let response =
        SetSaleAllocationsUseCase::new(finance.repositories.clone(), finance.ports.clone(), notes)
            .handle(
                &actor,
                SetSaleAllocationsRequest {
                    id,
                    version: body.version,
                    allocations: body
                        .allocations
                        .iter()
                        .map(|line| LineRequest {
                            contract_id: line.contract_id,
                            quantity: line.quantity,
                        })
                        .collect(),
                    remainder_price_per_sack: body.remainder_price_per_sack,
                    confirm_over_contract: body.confirm_over_contract.unwrap_or(false),
                    confirm_end_allocations: body.confirm_end_allocations.unwrap_or(false),
                    correction: body.correction.map(|correction| correction.note),
                },
            )
            .await?;
    Ok(Json(SaleBody {
        data: SaleData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    get,
    path = "/sales/{id}/allocation-suggestion",
    operation_id = "finance_sale_allocation_suggestion",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    responses(
        (status = 200, description = "A read, nothing saved. `candidates`: the open sale contracts of the sale's product and harvest of which the sale's buyer is a buyer (the principal or an additional one), oldest first (`delivery_from`, then registration); each with `delivered` and `remaining` (`quantity` − `delivered`, at least 0) leaving this sale's own allocations out, `complete` (`delivered` reaches `quantity`, \"Contrato completo\") and `over_delivered` on the same `delivered`, its pricing and payment terms, `has_brokerage` (a current broker) and `has_barter`. `lines`: the sale's quantity filled in that order, each contract up to its `remaining`, a complete one never; what is left is not in `lines`. No candidates for a sale without buyer or harvest, or a sale to a producer", body = AllocationSuggestionBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:read` or `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn allocation_suggestion(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<AllocationSuggestionBody>, UseCaseError> {
    let response =
        SuggestAllocationsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, SuggestAllocationsRequest { id })
            .await?;
    Ok(Json(AllocationSuggestionBody {
        data: AllocationSuggestionData {
            candidates: response
                .candidates
                .iter()
                .map(|candidate| SuggestionCandidateData::new(candidate, &response.labels))
                .collect(),
            lines: response
                .lines
                .iter()
                .map(SuggestionLineData::from)
                .collect(),
        },
    }))
}

#[utoipa::path(
    post,
    path = "/sales/{id}/cancel",
    operation_id = "finance_sale_cancel",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    request_body(
        content = Option<CancelSaleBody>,
        description = "Optional: why the grain left. No body, an empty body, `null` and `{}` cancel as before; a non-empty body needs `Content-Type: application/json`, otherwise 400 `bad_request`"
    ),
    responses(
        (status = 200, description = "The sale, canceled: a pending exit that isn't a sale; the names are null", body = SaleBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale or recipient in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not pending (`sale_not_pending`), an answer without `purpose` or `reason`, or on a sale to a producer (`invalid`, with `field`), or a fixation receivable already settled (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<Option<CancelSaleBody>>>,
) -> Result<Json<SaleBody>, UseCaseError> {
    let CancelSaleBody {
        purpose,
        reason,
        recipient_id,
    } = body.and_then(|ApiJson(body)| body).unwrap_or_default();
    let mut usecase = CancelSaleUseCase::new(finance.repositories.clone());
    if purpose.is_some() || reason.is_some() || recipient_id.is_some() {
        usecase = usecase.answering(
            finance.ports.clone(),
            TypedAnswer {
                purpose,
                reason,
                recipient_id,
            },
        );
    }
    let response = usecase.handle(&actor, CancelSaleRequest { id }).await?;
    Ok(Json(SaleBody {
        data: SaleData::new(&response.data, &Labels::default()),
    }))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;
    use uuid::Uuid;

    use super::SaleData;
    use crate::application::usecases::Labels;
    use crate::enterprise::entities::sale::{Sale, SaleDraft, SaleItem, SaleRecord};
    use crate::enterprise::value_objects::allocation::Allocation;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;

    fn draft() -> SaleDraft {
        SaleDraft {
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(Uuid::now_v7()),
            product_id: Uuid::now_v7(),
            quantity: 76_500_000,
            occurred_at: Utc::now(),
            harvest_id: None,
        }
    }

    #[test]
    fn only_the_sale_of_a_grain_debt_charge_says_so() {
        let mut sale = Sale::new(SaleDraft {
            movement_kind: MovementKind::Transfer,
            ..draft()
        })
        .unwrap();
        let answer =
            |sale: &Sale| serde_json::to_value(SaleData::new(sale, &Labels::default())).unwrap();
        assert_eq!(answer(&sale)["grain_debt_charge"], false);

        sale.mark_grain_debt_charge(Uuid::now_v7());

        assert_eq!(answer(&sale)["grain_debt_charge"], true);
    }

    #[test]
    fn a_whole_allocation_is_answered_with_the_flat_contract_and_its_figures() {
        let mut sale = Sale::new(draft()).unwrap();
        let contract_id = Uuid::now_v7();
        sale.price_by_fixed_contract(contract_id, 13_000, None)
            .unwrap();

        let data = serde_json::to_value(SaleData::new(&sale, &Labels::default())).unwrap();

        assert_eq!(data["contract_id"], contract_id.to_string());
        assert_eq!(data["unallocated_quantity"], 0);
        let allocations = data["allocations"].as_array().unwrap();
        assert_eq!(allocations.len(), 1);
        assert_eq!(allocations[0]["contract_id"], contract_id.to_string());
        assert_eq!(allocations[0]["quantity"], 76_500_000);
        assert_eq!(allocations[0]["position"], 1);
        assert_eq!(allocations[0]["value"], sale.value().unwrap());
        assert_eq!(allocations[0]["unpriced_quantity"], 0);
        assert!(allocations[0]["commission"].is_null());
        assert!(allocations[0]["title_id"].is_null());
        assert!(allocations[0]["contract_status"].is_null());
        assert_eq!(allocations[0]["over_contract"], false);
    }

    #[tokio::test]
    async fn each_share_carries_its_contracts_price_status_and_over_contract_flag() {
        use crate::application::usecases::fixtures::Kit;
        use crate::application::usecases::sale::get::{GetSaleRequest, GetSaleUseCase};
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let fixed = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let to_be_fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let mut over = kit.sale(kit.buyer, 150, "2026-03-10T15:00:00Z");
        over.price_by_fixed_contract(fixed.id(), 6_500, None)
            .unwrap();
        kit.store_sale(&over);
        let mut short = kit.sale(kit.buyer, 10, "2026-03-10T15:00:00Z");
        short.allocate_to_be_fixed(to_be_fixed.id(), None).unwrap();
        kit.store_sale(&short);
        let usecase = GetSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let answer = |id| {
            let usecase = &usecase;
            let owner = kit.owner();
            async move {
                let response = usecase.handle(&owner, GetSaleRequest { id }).await.unwrap();
                serde_json::to_value(SaleData::new(&response.data, &response.labels)).unwrap()
            }
        };

        let over_data = answer(over.id()).await;
        let short_data = answer(short.id()).await;

        let share = &over_data["allocations"][0];
        assert_eq!(share["position"], 1);
        assert_eq!(share["contract_price_per_sack"], 6_500);
        assert_eq!(share["contract_status"], "open");
        assert_eq!(share["contract_pricing"], "fixed");
        assert_eq!(share["over_contract"], true);
        let share = &short_data["allocations"][0];
        assert!(share["contract_price_per_sack"].is_null());
        assert_eq!(share["contract_status"], "open");
        assert_eq!(share["over_contract"], false);
        assert_eq!(share["unpriced_quantity"], 600_000);
    }

    #[tokio::test]
    async fn a_legacy_whole_sale_answers_its_receivable_and_commission_kept_under_origin_sale() {
        use crate::application::usecases::commercial::{GeneratedTitle, generated};
        use crate::application::usecases::fixtures::Kit;
        use crate::application::usecases::sale::get::{GetSaleRequest, GetSaleUseCase};
        use crate::enterprise::entities::commission::{Commission, Delivery};
        use crate::enterprise::entities::title::InstallmentDraft;
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;
        use crate::enterprise::value_objects::title_kind::TitleKind;
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), None);
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_by_fixed_contract(contract.id(), 6_500, None)
            .unwrap();
        kit.store_sale(&sale);
        let legacy = generated(GeneratedTitle {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: kit.buyer,
            description: "Venda de Soja em 10/03/2026",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::Sale(sale.id()),
            installments: vec![InstallmentDraft {
                due_on: sale.sold_on(),
                amount: sale.value().unwrap(),
            }],
        })
        .unwrap();
        kit.store_title(&legacy);
        let commission = Commission::on_delivery(
            &brokerage,
            &Delivery {
                origin: CommissionOrigin::Sale(sale.id()),
                date: sale.sold_on(),
                quantity: sale.quantity(),
                gross: sale.value(),
                alternate: None,
                withheld: 0,
                load: None,
            },
        )
        .unwrap()
        .unwrap();
        kit.store
            .seed(|state| state.commissions.push(commission.clone()));

        let response = GetSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetSaleRequest { id: sale.id() })
            .await
            .unwrap();
        let data = serde_json::to_value(SaleData::new(&response.data, &response.labels)).unwrap();

        assert_eq!(data["title_id"], legacy.id().to_string());
        assert_eq!(data["commission"]["id"], commission.id().to_string());
        assert_eq!(data["allocations"][0]["title_id"], legacy.id().to_string());
        assert_eq!(
            data["allocations"][0]["commission"]["id"],
            commission.id().to_string()
        );
    }

    #[tokio::test]
    async fn each_share_carries_its_own_receivable_and_a_share_a_fixar_none() {
        use crate::application::usecases::fixtures::Kit;
        use crate::application::usecases::sale::get::{GetSaleRequest, GetSaleUseCase};
        use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        let kit = Kit::new();
        let fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let to_be_fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let priced = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let waiting = kit.sale(kit.buyer, 10, "2026-03-10T15:00:00Z");
        let update = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        for (sale, contract) in [(&priced, &fixed), (&waiting, &to_be_fixed)] {
            update
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: sale.id(),
                        buyer_id: None,
                        price_per_sack: None,
                        contract_id: Some(contract.id()),
                        version: None,
                        confirm_end_allocations: None,
                        confirm_over_contract: None,
                        due_on: None,
                    },
                )
                .await
                .unwrap();
        }
        let usecase = GetSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let answer = |id| {
            let usecase = &usecase;
            let owner = kit.owner();
            async move {
                let response = usecase.handle(&owner, GetSaleRequest { id }).await.unwrap();
                let allocation_id = response.data.whole_allocation_id().unwrap();
                (
                    allocation_id,
                    serde_json::to_value(SaleData::new(&response.data, &response.labels)).unwrap(),
                )
            }
        };

        let (allocation_id, priced_data) = answer(priced.id()).await;
        let (_, waiting_data) = answer(waiting.id()).await;

        let receivable = kit
            .store
            .titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::SaleAllocation(allocation_id))
            .unwrap();
        let share = &priced_data["allocations"][0];
        assert_eq!(share["title_id"], receivable.id().to_string());
        assert_eq!(share["title_status"], "open");
        assert_eq!(share["title_next_due_on"], "2026-04-09");
        assert_eq!(
            share["title_overdue"],
            receivable.is_overdue(crate::enterprise::value_objects::calendar::today())
        );
        assert_eq!(priced_data["title_id"], receivable.id().to_string());
        let share = &waiting_data["allocations"][0];
        assert!(share["title_id"].is_null());
        assert!(share["title_status"].is_null());
        assert!(share["title_next_due_on"].is_null());
        assert!(share["title_overdue"].is_null());
    }

    #[tokio::test]
    async fn a_share_whose_receivable_is_fully_not_charged_answers_the_not_charged_status_and_the_other_stays_open()
     {
        use crate::application::usecases::fixtures::{Kit, sacks};
        use crate::application::usecases::not_charged::origin_guard::testing::not_charge;
        use crate::application::usecases::sale::get::{GetSaleRequest, GetSaleUseCase};
        use crate::application::usecases::sale::reallocation::LineRequest;
        use crate::application::usecases::sale::set_allocations::{
            SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
        };
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        let kit = Kit::new();
        let contracts: Vec<_> = (0..2)
            .map(|_| {
                kit.contract(
                    ContractKind::Sale,
                    1_000,
                    Pricing::Fixed(6_500),
                    PaymentModality::OnDelivery,
                    None,
                    None,
                )
            })
            .collect();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = SetSaleAllocationsUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            SetSaleAllocationsRequest {
                id: sale.id(),
                version: sale.version(),
                allocations: contracts
                    .iter()
                    .map(|contract| LineRequest {
                        contract_id: contract.id(),
                        quantity: sacks(40),
                    })
                    .collect(),
                remainder_price_per_sack: None,
                confirm_over_contract: false,
                confirm_end_allocations: false,
                correction: None,
            },
        )
        .await
        .unwrap()
        .data;
        let forgiven_id = split.allocation_of(contracts[0].id()).unwrap().id();
        let forgiven = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::SaleAllocation(forgiven_id))
            .unwrap();
        not_charge(&kit, &forgiven, forgiven.amount()).await;

        let response = GetSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetSaleRequest { id: sale.id() })
            .await
            .unwrap();
        let data = serde_json::to_value(SaleData::new(&response.data, &response.labels)).unwrap();

        let shares = data["allocations"].as_array().unwrap();
        let status_of = |contract_id: Uuid| {
            shares
                .iter()
                .find(|share| share["contract_id"] == contract_id.to_string())
                .unwrap()["title_status"]
                .clone()
        };
        assert_eq!(status_of(contracts[0].id()), "not_charged");
        assert_eq!(status_of(contracts[1].id()), "open");
    }

    #[test]
    fn a_split_sale_answers_each_share_and_its_remainder_without_a_flat_contract() {
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();
        let share = |target_id, quantity, position| {
            Allocation::restore(
                Uuid::now_v7(),
                target_id,
                quantity,
                position,
                Utc::now(),
                None,
            )
        };
        let shares = vec![share(second, 57_280_200, 2), share(first, 19_000_000, 1)];
        let item = |quantity, allocation_id| {
            SaleItem::restore(quantity, None, None, None, None, allocation_id).unwrap()
        };
        let items = vec![
            item(19_000_000, Some(shares[1].id())),
            item(57_280_200, Some(shares[0].id())),
            item(76_500_000 - 19_000_000 - 57_280_200, None),
        ];
        let base = draft();
        let sale = Sale::restore(SaleRecord {
            id: Uuid::now_v7(),
            company_id: base.company_id,
            movement_id: base.movement_id,
            movement_kind: base.movement_kind,
            ticket_id: None,
            buyer_id: base.buyer_id,
            product_id: base.product_id,
            quantity: base.quantity,
            sold_on: "2026-03-10".parse().unwrap(),
            occurred_at: base.occurred_at,
            harvest_id: None,
            price_per_sack: None,
            contract_id: None,
            allocations: shares,
            items,
            status: CommercialStatus::Pending,
            version: 3,
            created_at: Utc::now(),
            grain_debt_action_id: None,
        })
        .unwrap();

        let data = serde_json::to_value(SaleData::new(&sale, &Labels::default())).unwrap();

        assert!(data["contract_id"].is_null());
        assert_eq!(
            data["unallocated_quantity"],
            76_500_000 - 19_000_000 - 57_280_200
        );
        let allocations = data["allocations"].as_array().unwrap();
        assert_eq!(allocations.len(), 2);
        assert_eq!(allocations[0]["contract_id"], first.to_string());
        assert_eq!(allocations[0]["quantity"], 19_000_000);
        assert_eq!(allocations[1]["contract_id"], second.to_string());
        assert_eq!(allocations[1]["quantity"], 57_280_200);
        assert!(allocations[1]["value"].is_null());
        assert_eq!(allocations[1]["unpriced_quantity"], 57_280_200);
    }
}
