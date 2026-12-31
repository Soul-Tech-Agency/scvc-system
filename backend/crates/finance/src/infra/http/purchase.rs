use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{ContractSummaryData, DeliveryCommissionData, FinanceState, TitleSummaryData};
use super::contracts_totals::active_company_kind;
use super::title::{InstallmentBody, inputs};
use crate::application::ports::fiscal_note_reader::FiscalNoteReader;
use crate::application::usecases::Labels;
use crate::application::usecases::purchase::get::{GetPurchaseRequest, GetPurchaseUseCase};
use crate::application::usecases::purchase::late_note::LateNote;
use crate::application::usecases::purchase::list::{ListPurchasesRequest, ListPurchasesUseCase};
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::application::usecases::purchase::update::{
    UpdatePurchaseRequest, UpdatePurchaseUseCase,
};
use crate::application::usecases::purchase::{ContractInput, SpotPriceInput};
use crate::enterprise::entities::purchase::{Purchase, PurchaseNote};
use crate::enterprise::value_objects::competence::CompetenceWarning;
use crate::enterprise::value_objects::producer_note::ProducerNote;

#[derive(Clone)]
pub struct PurchaseNotes(pub Arc<dyn FiscalNoteReader>);

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct SpotPriceBody {
    board_price_id: Option<Uuid>,
    #[schema(example = 200)]
    premium: Option<i64>,
}

impl SpotPriceBody {
    fn input(self) -> SpotPriceInput {
        SpotPriceInput {
            board_price_id: self.board_price_id,
            premium: self.premium,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct ContractPriceBody {
    contract_id: Uuid,
    board_price_id: Option<Uuid>,
}

impl ContractPriceBody {
    fn input(self) -> ContractInput {
        ContractInput {
            contract_id: self.contract_id,
            board_price_id: self.board_price_id,
        }
    }
}

/// The producer's note: already here, still to come, or none, which withholds nothing
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProducerNoteData {
    WithNote,
    NoteToCome,
    WithoutNote,
}

impl From<ProducerNote> for ProducerNoteData {
    fn from(note: ProducerNote) -> Self {
        match note {
            ProducerNote::WithNote => Self::WithNote,
            ProducerNote::NoteToCome => Self::NoteToCome,
            ProducerNote::WithoutNote => Self::WithoutNote,
        }
    }
}

impl From<ProducerNoteData> for ProducerNote {
    fn from(note: ProducerNoteData) -> Self {
        match note {
            ProducerNoteData::WithNote => Self::WithNote,
            ProducerNoteData::NoteToCome => Self::NoteToCome,
            ProducerNoteData::WithoutNote => Self::WithoutNote,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPurchaseBody {
    producer_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    /// The received note it is opened from; needs `invoice:read`
    fiscal_invoice_id: Option<Uuid>,
    #[schema(example = 21_600_000)]
    quantity: i64,
    #[schema(example = "2026-03-10")]
    purchased_on: NaiveDate,
    /// When it was agreed, with an offset: on `purchased_on` in Brasília, not in the future; up to 5 minutes ahead is saved as the server's now, whose day `purchased_on` must be. Absent: time unknown
    #[schema(example = "2026-03-10T11:00:00-03:00")]
    purchased_at: Option<DateTime<Utc>>,
    /// The price typed in place of the lousa plus the premium; with `spot_price` or a contract to be fixed. With a fixed-price contract, that of the sacks above it
    #[schema(example = 11_800)]
    price_per_sack: Option<i64>,
    spot_price: Option<SpotPriceBody>,
    contract: Option<ContractPriceBody>,
    producer_note: Option<ProducerNoteData>,
    withholding_tax_ids: Option<Vec<Uuid>>,
    /// Why, at least 10 characters. Required when `withholding_tax_ids` leaves out a tax the purchase would withhold, except with `without_note`
    #[schema(example = "Produtor isento por liminar")]
    withholding_reason: Option<String>,
    installments: Option<Vec<InstallmentBody>>,
    /// Only with `spot_price` and without `installments`: the payable's due date, not before the purchase's; without it, the company's term for producers (`GET /finance/default-due`)
    due_on: Option<NaiveDate>,
    /// No longer used: accepted, and nothing changes. Above what the producer has, the purchase is refused
    #[serde(default, rename = "confirm_negative_balance")]
    _confirm_negative_balance: bool,
    /// Required (`true`) to buy above what the purchase contract still has
    #[serde(default)]
    confirm_over_contract: bool,
    /// Required with another price for the sacks above a fixed-price contract: how many grams of this purchase pass it, as shown to the person. Another figure by now answers 409
    #[schema(example = 6_000_000)]
    over_contract_quantity: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePurchaseBody {
    /// The price typed in place of the lousa plus the premium; with `spot_price` or a contract to be fixed. With a fixed-price contract, that of the sacks above it
    #[schema(example = 11_800)]
    price_per_sack: Option<i64>,
    spot_price: Option<SpotPriceBody>,
    contract: Option<ContractPriceBody>,
    producer_note: Option<ProducerNoteData>,
    withholding_tax_ids: Option<Vec<Uuid>>,
    /// Why, at least 10 characters. Required when `withholding_tax_ids` leaves out a tax the purchase would withhold, except with `without_note`
    #[schema(example = "Produtor isento por liminar")]
    withholding_reason: Option<String>,
    installments: Option<Vec<InstallmentBody>>,
    /// Only with `spot_price` and without `installments`: the payable's due date, not before the purchase's; without it, the company's term for producers (`GET /finance/default-due`)
    due_on: Option<NaiveDate>,
    /// Required (`true`) to price by a purchase contract with less left than the quantity
    #[serde(default)]
    confirm_over_contract: bool,
    /// Required with another price for the sacks above a fixed-price contract: how many grams of this purchase pass it, as shown to the person. Another figure by now answers 409
    #[schema(example = 6_000_000)]
    over_contract_quantity: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseNegativeBalanceData {
    product_id: Uuid,
    owner_id: Uuid,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    /// The projected balance after the purchase, in grams (below zero);
    /// `null` unless the caller has `stock_balance:read`.
    #[schema(example = -3_600_000, required = true)]
    quantity: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseWithholdingData {
    tax_id: Uuid,
    #[schema(example = "Funrural")]
    name: String,
    #[schema(example = "1.63")]
    rate: String,
    #[schema(required = true, example = 48_900)]
    amount: Option<i64>,
    #[schema(example = "withheld")]
    status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SpotPriceData {
    board_price_id: Uuid,
    #[schema(example = 5_900)]
    board_price: i64,
    #[schema(required = true)]
    board_price_effective_at: Option<DateTime<Utc>>,
    #[schema(example = 200)]
    premium: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseItemData {
    quantity: i64,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    board_price_id: Option<Uuid>,
    #[schema(required = true)]
    board_price: Option<i64>,
    #[schema(required = true)]
    board_price_effective_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    value: Option<i64>,
}

/// The two prices of a purchase above a fixed-price contract; the rest of the quantity and of the value is the part inside it.
#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseOverContractData {
    /// The price of the sacks inside the contract
    #[schema(example = 11_000)]
    contract_price_per_sack: i64,
    /// Grams above the contract; `null` for a caller without `contract:read`
    #[schema(example = 6_000_000, required = true)]
    quantity: Option<i64>,
    /// The price typed for the sacks above the contract
    #[schema(example = 12_000)]
    price_per_sack: i64,
    /// The value of the sacks above the contract; `null` for a caller without `contract:read`
    #[schema(example = 1_200_000, required = true)]
    value: Option<i64>,
}

/// `offer`: the producer isn't paid, so the taxes still fit; `paid`: he is, and nothing changes
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LateNoteCaseData {
    Offer,
    Paid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LateNoteTaxData {
    #[schema(example = "Funrural")]
    name: String,
    #[schema(example = "1.63")]
    rate: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LateNoteData {
    case: LateNoteCaseData,
    taxes: Vec<LateNoteTaxData>,
    /// Cents the taxes would take; `null` without a price, as the two below
    #[schema(required = true, example = 16_300)]
    withheld_total: Option<i64>,
    /// What the producer receives as it is
    #[schema(required = true, example = 1_000_000)]
    current_net_value: Option<i64>,
    /// What he would receive with the taxes
    #[schema(required = true, example = 983_700)]
    new_net_value: Option<i64>,
    /// The month closed in finance that refuses the change; `null` when none does
    #[schema(required = true, example = "2026-11-01")]
    closed_month: Option<NaiveDate>,
}

impl From<LateNote> for LateNoteData {
    fn from(note: LateNote) -> Self {
        Self {
            case: if note.paid {
                LateNoteCaseData::Paid
            } else {
                LateNoteCaseData::Offer
            },
            taxes: note
                .taxes
                .iter()
                .map(|tax| LateNoteTaxData {
                    name: tax.name().to_string(),
                    rate: tax.rate().as_decimal(),
                })
                .collect(),
            withheld_total: note.withheld,
            current_net_value: note.current_net,
            new_net_value: note.new_net,
            closed_month: note.closed_month,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseFiscalNoteData {
    invoice_id: Uuid,
    #[schema(example = "4821")]
    number: String,
}

impl From<PurchaseNote> for PurchaseFiscalNoteData {
    fn from(note: PurchaseNote) -> Self {
        Self {
            invoice_id: note.invoice_id,
            number: note.number,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseData {
    id: Uuid,
    producer_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    #[schema(required = true)]
    producer_note: Option<ProducerNoteData>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    quantity: i64,
    purchased_on: NaiveDate,
    /// The moment it was agreed; `null` when the time is unknown.
    #[schema(required = true, example = "2026-03-10T14:00:00Z")]
    purchased_at: Option<DateTime<Utc>>,
    #[schema(example = "priced")]
    status: String,
    #[schema(required = true)]
    stock_movement_id: Option<Uuid>,
    #[schema(required = true, example = "insufficient_stock")]
    rejection_code: Option<String>,
    #[schema(required = true)]
    spot_price: Option<SpotPriceData>,
    #[serde(flatten)]
    contract: ContractSummaryData,
    items: Vec<PurchaseItemData>,
    /// Absent when everything has one price; else `items` has the total, at the average price
    #[serde(skip_serializing_if = "Option::is_none")]
    over_contract: Option<PurchaseOverContractData>,
    /// The producer's note arrived late, and nothing was withheld; only in `GET /purchases/{id}`
    #[serde(skip_serializing_if = "Option::is_none")]
    late_note: Option<LateNoteData>,
    /// The note it was opened from, only in the answers of `POST /purchases` and `GET /purchases/{id}`; `null` without `invoice:read` or once the note was removed
    fiscal_note: Option<PurchaseFiscalNoteData>,
    #[schema(required = true)]
    value: Option<i64>,
    withholdings: Vec<PurchaseWithholdingData>,
    /// Why a tax left it; `null` when none did, or when it has no producer's note
    #[schema(required = true, example = "Produtor isento por liminar")]
    withholding_reason: Option<String>,
    #[schema(required = true, example = 3_000_000)]
    gross_value: Option<i64>,
    #[schema(required = true, example = 48_900)]
    withheld_value: Option<i64>,
    #[schema(required = true, example = 2_951_100)]
    net_value: Option<i64>,
    #[serde(flatten)]
    title: TitleSummaryData,
    #[schema(required = true)]
    commission: Option<DeliveryCommissionData>,
    #[schema(example = "2026-10-01")]
    competence: NaiveDate,
    #[schema(example = "fiscal_invoice")]
    competence_source: String,
    #[schema(required = true, example = "2026-11-01")]
    competence_pending: Option<NaiveDate>,
    #[schema(required = true, example = "held_leaving_settled")]
    competence_pending_reason: Option<String>,
    competence_warnings: Vec<CompetenceWarningData>,
    created_at: DateTime<Utc>,
}

/// A note about how the competence was resolved, with its pt-BR text (ADR 0028 Delta 1 §6).
#[derive(Debug, Serialize, ToSchema)]
pub struct CompetenceWarningData {
    #[schema(example = "notes_in_different_months")]
    code: String,
    months: Vec<NaiveDate>,
    #[schema(
        example = "Esta compra tem notas fiscais de meses diferentes (09/2026 e 10/2026). A competência usa a mais antiga."
    )]
    message: String,
}

impl CompetenceWarningData {
    pub fn of(warning: &CompetenceWarning) -> Self {
        Self {
            code: warning.code().as_str().to_string(),
            months: warning.months().to_vec(),
            message: warning.message(),
        }
    }
}

impl PurchaseData {
    fn new(purchase: &Purchase, labels: &Labels, actor: &Actor) -> Self {
        let reads_contracts = actor.has("contract:read");
        let item = purchase.item();
        let entry = item.board_price_id().and_then(|id| labels.board_price(id));
        Self {
            id: purchase.id(),
            producer_id: purchase.producer_id(),
            producer_name: labels.partner(purchase.producer_id()).map(str::to_string),
            producer_note: purchase.producer_note().map(ProducerNoteData::from),
            product_id: purchase.product_id(),
            product_name: labels
                .product(purchase.product_id())
                .map(|product| product.name.clone()),
            harvest_id: purchase.harvest_id(),
            harvest_name: purchase
                .harvest_id()
                .and_then(|id| labels.harvest(id))
                .map(str::to_string),
            quantity: purchase.quantity(),
            purchased_on: purchase.purchased_on(),
            purchased_at: purchase.purchased_at(),
            status: purchase.status().as_str().to_string(),
            stock_movement_id: purchase.stock_movement_id(),
            rejection_code: purchase.rejection_code().map(str::to_string),
            spot_price: purchase
                .spot_price()
                .map(|spot| SpotPriceData {
                    board_price_id: spot.board_price_id(),
                    board_price: spot.board_price(),
                    board_price_effective_at: labels
                        .board_price(spot.board_price_id())
                        .map(|entry| entry.effective_at()),
                    premium: spot.premium(),
                })
                .or_else(|| {
                    let lousa = purchase.lousa_reference()?;
                    Some(SpotPriceData {
                        board_price_id: lousa.board_price_id,
                        board_price: lousa.board_price,
                        board_price_effective_at: labels
                            .board_price(lousa.board_price_id)
                            .map(|entry| entry.effective_at()),
                        premium: item.price_per_sack()? - lousa.board_price,
                    })
                }),
            contract: ContractSummaryData::of(purchase.contract_id(), labels),
            items: vec![PurchaseItemData {
                quantity: item.quantity(),
                price_per_sack: item.price_per_sack(),
                board_price_id: item.board_price_id(),
                board_price: entry.map(|entry| entry.price_per_sack()),
                board_price_effective_at: entry.map(|entry| entry.effective_at()),
                value: item.value(),
            }],
            over_contract: purchase
                .over_contract()
                .map(|over| PurchaseOverContractData {
                    contract_price_per_sack: over.contract_price_per_sack,
                    quantity: reads_contracts.then_some(over.quantity),
                    price_per_sack: over.price_per_sack,
                    value: reads_contracts.then_some(over.value),
                }),
            late_note: None,
            fiscal_note: None,
            value: purchase.value(),
            withholdings: purchase
                .withholdings()
                .iter()
                .map(|withholding| PurchaseWithholdingData {
                    tax_id: withholding.tax_id(),
                    name: withholding.name().to_string(),
                    rate: withholding.rate().as_decimal(),
                    amount: withholding.amount(),
                    status: withholding.status().as_str().to_string(),
                })
                .collect(),
            withholding_reason: purchase.withholding_reason().map(str::to_string),
            gross_value: purchase.value(),
            withheld_value: purchase.withheld_value(),
            net_value: purchase.net_value(),
            title: TitleSummaryData::of_load(
                labels,
                purchase.id(),
                purchase.contract_id().filter(|_| !purchase.is_undone()),
            ),
            commission: DeliveryCommissionData::of(labels, purchase.id()),
            competence: purchase.competence().month(),
            competence_source: purchase.competence().source().as_str().to_string(),
            competence_pending: purchase
                .competence()
                .pending()
                .map(|pending| pending.month()),
            competence_pending_reason: purchase
                .competence()
                .pending()
                .map(|pending| pending.reason().as_str().to_string()),
            competence_warnings: purchase
                .competence()
                .warnings()
                .iter()
                .map(CompetenceWarningData::of)
                .collect(),
            created_at: purchase.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseBody {
    data: PurchaseData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisteredPurchaseBody {
    data: PurchaseData,
    /// Always empty: no purchase leaves the producer's balance below zero
    negative_balances: Vec<PurchaseNegativeBalanceData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseListBody {
    data: Vec<PurchaseData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PurchaseListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    producer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "pending")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    contract_id: Option<Uuid>,
}

#[utoipa::path(
    post,
    path = "/purchases",
    operation_id = "finance_purchase_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per purchase, sent again with every retry of the same request. For 7 days, the same key and body answer the purchase the first request saved, and save nothing")),
    request_body(
        content = RegisterPurchaseBody,
        description = "A purchase of a producer's grain he has in the warehouse, priced by `spot_price` (the last lousa entry posted, whatever the date of the purchase, plus the typed premium; an entry named in `board_price_id` must be that one or one in effect at `purchased_at` or, without it, at some moment of `purchased_on`), by `contract` (an open purchase contract of the producer for the product and the purchase's harvest: its price, or the last lousa plus the contract's premium for one a fixar), with `price_per_sack` any price above zero typed in place of the lousa (not together with `premium`; with a fixed-price contract, only the sacks above its quantity take it, and `over_contract` has the two parts of the one bill), or neither, to be priced later. `withholding_tax_ids` names the taxes withheld (possibly none); without it, the producer's: each active tax his setting withholds or, without a setting, withheld by default. A list that leaves one of those out needs `withholding_reason` (except with `without_note`, its own reason) and tells the owners in the bell. `producer_note` answers whether the purchase has the producer's note: with `with_note` (it is already here) or `note_to_come` the taxes are chosen as above; `without_note` withholds nothing, even without `withholding_tax_ids`, and refuses a tax named with it. Required when the company has an active withholding tax; in any other company, `null` or absent leaves it unanswered. A farm withholds nothing: the taxes it names are ignored, and it is asked for neither the answer nor the reason. `installments` only with a price, adding up to its net value (the value minus the taxes withheld)"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the purchase the first request saved, as it is now, with `negative_balances` always empty; nothing is saved, and `inventory` moves no other grain. For a caller without `purchase:read`, the payable's fields and `stock_movement_id` are `null` and the competence is the one of the register", body = RegisteredPurchaseBody),
        (status = 201, description = "The purchase, with its withholdings (each tax's name and rate copied) and its `gross_value`, `withheld_value`, and `net_value`; once priced, its payable to the producer is generated for the net value, and each amount withheld joins its tax's payable of the month (`{tax} retido em {mm/aaaa}`). `inventory` then moves the grain (`stock_movement_id` is set)", body = RegisteredPurchaseBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:create`, or `invoice:read` with `fiscal_invoice_id` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The producer, the product, the harvest, the contract, the lousa entry, a withholding tax, or the received note doesn't exist in the company, or the note is hidden by the payroll rule (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract, a month's withheld-tax payable, or the purchases of the same grain changed at the same time (`conflict`), or the grams above a fixed-price contract are no longer `over_contract_quantity` (`over_contract_changed`, with today's in `error.over_contract[0].excess`, omitted for a caller without `contract:read`): nothing is saved, ask the person again", body = ErrorBody),
        (status = 422, description = "A quantity above what the producer has of that product and harvest, less the purchases saved whose grain has not left his balance yet (`purchase_above_balance`, on `quantity`; its message has the figure only for a caller with `stock_balance:read`), a product outside `Grain` (`product_not_grain`), a harvest of another crop (`harvest_crop_mismatch`) or with a closing in force (`harvest_closing_in_force`, with `error.harvest_id`), no lousa posted and no `price_per_sack` (`board_price_missing`), a named entry that is neither the last one nor in effect at `purchased_at` or, without it, that day (`board_price_not_in_effect`), a contract of another partner, product, or kind (`contract_mismatch`), of another harvest (`contract_harvest_mismatch`), or closed (`contract_closed`), a quantity above what the contract still has without `confirm_over_contract: true` (`allocation_over_contract`), an inactive or removed tax (`withholding_tax_inactive`), installments that don't add up to the net value (`installments_total_mismatch`), or invalid data (`invalid`, with `field`: another price in a purchase the fixed-price contract still holds, on `price_per_sack`; another price for the sacks above it without `over_contract_quantity`, on that field; a tax named twice or rates adding up to 100% or more, or any tax with `without_note`, on `withholding_tax_ids`; no answer in a company with an active withholding tax, on `producer_note`, as any but `with_note` with `fiscal_invoice_id`; a CT-e, a note the company issued or any note in a farm, on `fiscal_invoice_id`; a tax left out without a reason of at least 10 characters, on `withholding_reason`); a note with a purchase (`invoice_has_purchase`, with `error.purchase_id` for a caller with `purchase:read`), with a bill (`invoice_has_title`, `invoice_linked_to_title`), linked to another operation (`invoice_operation_has_title`), or of an entry (`fiscal_note_is_entry`); the `Idempotency-Key` already saved a purchase with another body, or one whose price, taxes withheld or `producer_note` changed since for a caller without `purchase:read` (`idempotency_key_reused`), or that purchase was canceled or reversed since (`idempotency_record_removed`); a closed month, the purchase's, its note's or the one its payable is due in (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    company_kind: Option<Extension<CompanyKind>>,
    Extension(PurchaseNotes(notes)): Extension<PurchaseNotes>,
    IdempotentJson(body, retry): IdempotentJson<RegisterPurchaseBody>,
) -> Result<(StatusCode, Json<RegisteredPurchaseBody>), UseCaseError> {
    let farm = active_company_kind(company_kind)? == CompanyKind::Farm;
    let response =
        RegisterPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .confirming_over_contract(body.confirm_over_contract)
            .seeing_over_contract(body.over_contract_quantity)
            .typing_price(body.price_per_sack)
            .choosing_due_on(body.due_on)
            .opened_from(body.fiscal_invoice_id, notes)
            .handle(
                &actor,
                RegisterPurchaseRequest {
                    retry,
                    farm,
                    producer_id: body.producer_id,
                    product_id: body.product_id,
                    harvest_id: body.harvest_id,
                    quantity: body.quantity,
                    purchased_on: body.purchased_on,
                    purchased_at: body.purchased_at,
                    spot_price: body.spot_price.map(SpotPriceBody::input),
                    contract: body.contract.map(ContractPriceBody::input),
                    producer_note: body.producer_note.map(ProducerNote::from),
                    withholding_tax_ids: body.withholding_tax_ids,
                    withholding_reason: body.withholding_reason,
                    installments: body.installments.map(inputs),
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
        Json(RegisteredPurchaseBody {
            data: PurchaseData {
                fiscal_note: response.fiscal_note.map(PurchaseFiscalNoteData::from),
                ..PurchaseData::new(&response.data, &response.labels, &actor)
            },
            negative_balances: Vec::new(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/purchases",
    operation_id = "finance_purchase_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(PurchaseListQuery),
    responses(
        (status = 200, description = "The company's purchases, latest first (`purchased_on`, `created_at`, then `id`); `status` is `pending`, `priced`, `canceled`, or `reverted`; `from` and `to` are dates on `purchased_on`", body = PurchaseListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PurchaseListQuery>,
) -> Result<Json<PurchaseListBody>, UseCaseError> {
    let response = ListPurchasesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListPurchasesRequest {
                page: query.page,
                per_page: query.per_page,
                producer_id: query.producer_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                status: query.status,
                from: query.from,
                to: query.to,
                contract_id: query.contract_id,
            },
        )
        .await?;
    Ok(Json(PurchaseListBody {
        data: response
            .data
            .iter()
            .map(|purchase| PurchaseData::new(purchase, &response.labels, &actor))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/purchases/{id}",
    operation_id = "finance_purchase_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The purchase's id")),
    responses(
        (status = 200, description = "The purchase, with its price, its payable, the stock's answer, and its broker's `commission` (`id`, `value`, `status`), `null` without one and for a caller without `commission:read`", body = PurchaseBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such purchase in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    company_kind: Option<Extension<CompanyKind>>,
    Extension(PurchaseNotes(notes)): Extension<PurchaseNotes>,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PurchaseBody>, UseCaseError> {
    let farm = active_company_kind(company_kind)? == CompanyKind::Farm;
    let response = GetPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .reading_notes(notes)
        .handle(&actor, GetPurchaseRequest { id, farm })
        .await?;
    Ok(Json(PurchaseBody {
        data: PurchaseData {
            late_note: response.late_note.map(LateNoteData::from),
            fiscal_note: response.fiscal_note.map(PurchaseFiscalNoteData::from),
            ..PurchaseData::new(&response.data, &response.labels, &actor)
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/purchases/{id}",
    operation_id = "finance_purchase_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The purchase's id")),
    request_body(
        content = UpdatePurchaseBody,
        description = "Prices a pending purchase: `spot_price` or `contract`, chosen as in `finance_purchase_register`; the purchase's own `purchased_at`, which never changes, only limits which entry may be named. `withholding_tax_ids` sets the purchase's whole new set of taxes withheld (a tax already on it keeps its copied name and rate, even if deactivated since; a tax newly added must be active and copies its current name and rate; in a farm none is added, a new one it names is ignored), while the purchase is pending or, once priced, while its payable has no settlement: the payable takes the new net value, keeping its due date when it has one installment; with several, `installments` must come in the same request, adding up to the new net value. `producer_note` changes the answer about the producer's note under the same conditions: `without_note` takes every tax off, `with_note` or `note_to_come` over `without_note` takes the producer's taxes unless `withholding_tax_ids` names them, and otherwise keeps the ones the purchase has; one opened from a received note takes only `with_note` (`invalid`); `null` or absent keeps the answer. A tax that leaves the purchase needs `withholding_reason`, which stays on it until a tax comes in, and tells the owners in the bell; `without_note` is its own reason and tells nobody, and a farm is not asked for one. `installments` only with `withholding_tax_ids`. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The purchase; once priced, its payable is generated or revalued, and each month's withheld-tax payable grows or shrinks by the difference; allocated to a contract with a broker, it earns his commission (`commission`, `null` for a caller without `commission:read`)", body = PurchaseBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such purchase, contract, lousa entry, or withholding tax in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It, the contract, its payable, or a month's withheld-tax payable changed at the same time (`conflict`), or the grams above the contract changed since the person saw them (`over_contract_changed`, as in `finance_purchase_register`)", body = ErrorBody),
        (status = 422, description = "Not pending for a price, or canceled or reverted (`purchase_not_pending`), a payable with settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), a change that would lower a month's withheld-tax payable below what was paid on it (`withholding_month_settled`), installments that don't add up to the new net value (`installments_total_mismatch`), the tax rules of `finance_purchase_register`, or the price rules of `finance_purchase_register`; a closed month, the purchase's or the one its payable is due in (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    company_kind: Option<Extension<CompanyKind>>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePurchaseBody>,
) -> Result<Json<PurchaseBody>, UseCaseError> {
    let farm = active_company_kind(company_kind)? == CompanyKind::Farm;
    let response = UpdatePurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .confirming_over_contract(body.confirm_over_contract)
        .seeing_over_contract(body.over_contract_quantity)
        .typing_price(body.price_per_sack)
        .choosing_due_on(body.due_on)
        .handle(
            &actor,
            UpdatePurchaseRequest {
                id,
                farm,
                spot_price: body.spot_price.map(SpotPriceBody::input),
                contract: body.contract.map(ContractPriceBody::input),
                producer_note: body.producer_note.map(ProducerNote::from),
                withholding_tax_ids: body.withholding_tax_ids,
                withholding_reason: body.withholding_reason,
                installments: body.installments.map(inputs),
            },
        )
        .await?;
    Ok(Json(PurchaseBody {
        data: PurchaseData::new(&response.data, &response.labels, &actor),
    }))
}
