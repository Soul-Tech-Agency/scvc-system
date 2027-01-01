use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use super::intercompany_not_charged::OwnerDirectoryHandle;
use super::settings::ShareholderData;
use super::withdrawal::required_nullable;
use crate::application::usecases::shareholder::farm_debts::{FarmDebt, FarmNotLinked};
use crate::application::usecases::shareholder::get_position::{
    GetShareholderPositionRequest, GetShareholderPositionUseCase, ShareholderPosition,
};
use crate::application::usecases::shareholder::list_farms::{
    ListShareholderFarmsRequest, ListShareholderFarmsUseCase, ShareholderFarm,
};
use crate::application::usecases::shareholder::list_positions::{
    ListShareholderPositionsRequest, ListShareholderPositionsUseCase, ShareholderPositionSummary,
};
use crate::application::usecases::shareholder::register_bill_mark::{
    NamedMark, RegisterShareholderBillMarkRequest, RegisterShareholderBillMarkUseCase,
};
use crate::application::usecases::shareholder::set_farm::{
    SetShareholderFarmRequest, SetShareholderFarmUseCase,
};
use crate::application::usecases::shareholder::set_reference_price::{
    SetShareholderReferencePriceRequest, SetShareholderReferencePriceUseCase,
};
use crate::application::usecases::shareholder::unmark_bill_mark::{
    UnmarkShareholderBillMarkRequest, UnmarkShareholderBillMarkUseCase,
};
use crate::application::usecases::shareholder::{
    GrainDebt, PaidBill, PositionAdvance, PositionReturn, PositionTitleLine, Section,
};

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ShareholderPositionSummary)]
pub struct PositionSummaryData {
    partner_id: Uuid,
    #[schema(required = true, example = "Magno Antônio Moreira Lemos")]
    partner_name: Option<String>,
    #[schema(example = 15_000_000)]
    company_owes_total: i64,
    #[schema(example = 23_405_980)]
    shareholder_owes_total: i64,
    /// > 0 a favor do sócio; < 0 a favor da empresa; 0 zerado
    #[schema(example = -8_405_980)]
    net: i64,
    grain_value_missing: bool,
}

impl From<ShareholderPositionSummary> for PositionSummaryData {
    fn from(summary: ShareholderPositionSummary) -> Self {
        Self {
            partner_id: summary.partner_id,
            partner_name: Some(summary.partner_name),
            company_owes_total: summary.company_owes_total,
            shareholder_owes_total: summary.shareholder_owes_total,
            net: summary.net,
            grain_value_missing: summary.grain_value_missing,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareholderPositionListBody {
    data: Vec<PositionSummaryData>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = TitleLine)]
pub struct TitleLineData {
    title_id: Uuid,
    #[schema(example = "Compra de milho 16/09/2026")]
    description: String,
    #[schema(example = "manual")]
    origin: String,
    #[schema(required = true, example = "Compra de grão")]
    category_name: Option<String>,
    #[schema(required = true)]
    next_due_on: Option<NaiveDate>,
    amount: i64,
    /// Without what a reversal took back
    settled_amount: i64,
    /// The part of `settled_amount` settled by an encontro de contas
    #[schema(required = false)]
    encontro_amount: i64,
    /// "Estornado": what a reversal took back; `amount` = settled + reversed + open
    reversed_amount: i64,
    open_amount: i64,
}

impl TitleLineData {
    fn new(line: &PositionTitleLine) -> Self {
        Self {
            title_id: line.title_id,
            description: line.description.clone(),
            origin: line.origin.as_str().to_string(),
            category_name: line.category_name.clone(),
            next_due_on: line.next_due_on,
            amount: line.amount,
            settled_amount: line.settled_amount,
            encontro_amount: line.encontro_amount,
            reversed_amount: line.reversed_amount,
            open_amount: line.open_amount,
        }
    }
}

/// Only for origin `purchase` (AC-29): the gross value, the taxes withheld as registered, and the
/// net that counts.
#[derive(Debug, Serialize, ToSchema)]
pub struct PayablePurchaseData {
    purchase_id: Uuid,
    occurred_on: NaiveDate,
    #[schema(example = 15_248_550)]
    gross_value: i64,
    #[schema(example = 248_550)]
    withheld: i64,
    #[schema(example = 15_000_000)]
    net_value: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PayableLine)]
pub struct PayableLineData {
    #[serde(flatten)]
    line: TitleLineData,
    #[schema(required = true)]
    purchase: Option<PayablePurchaseData>,
}

impl PayableLineData {
    fn new(line: &PositionTitleLine) -> Self {
        Self {
            line: TitleLineData::new(line),
            purchase: line.purchase.as_ref().map(|purchase| PayablePurchaseData {
                purchase_id: purchase.purchase_id,
                occurred_on: purchase.occurred_on,
                gross_value: purchase.gross_value,
                withheld: purchase.withheld,
                net_value: purchase.net_value,
            }),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PaidBillLine)]
pub struct PaidBillLineData {
    mark_id: Uuid,
    title_id: Uuid,
    #[schema(required = true)]
    payee_id: Option<Uuid>,
    /// `null` = Sem favorecido
    #[schema(required = true, example = "Copel")]
    payee_name: Option<String>,
    #[schema(example = "Energia fazenda")]
    description: String,
    #[schema(required = true)]
    last_settled_on: Option<NaiveDate>,
    #[schema(example = 4_000_000)]
    paid_amount: i64,
    #[schema(required = true, example = "Lauro")]
    marked_by_name: Option<String>,
    marked_at: DateTime<Utc>,
}

impl PaidBillLineData {
    fn new(bill: &PaidBill) -> Self {
        Self {
            mark_id: bill.line.mark_id,
            title_id: bill.line.title_id,
            payee_id: bill.line.payee_id.filter(|_| bill.payee_name.is_some()),
            payee_name: bill.payee_name.clone(),
            description: bill.line.description.clone(),
            last_settled_on: bill.line.last_settled_on,
            paid_amount: bill.paid_amount,
            marked_by_name: bill.marked_by_name.clone(),
            marked_at: bill.line.marked_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainReferencePriceData {
    #[schema(example = 6_000)]
    price_per_sack: i64,
    #[schema(required = true)]
    set_by_name: Option<String>,
    set_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = GrainDebtLine)]
pub struct GrainDebtLineData {
    product_id: Uuid,
    #[schema(required = true, example = "Milho")]
    product_name: Option<String>,
    /// `null` = sem safra
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho safrinha 2026")]
    harvest_name: Option<String>,
    /// The debt, positive
    #[schema(example = 194_059_800)]
    quantity_grams: i64,
    #[schema(required = true)]
    reference_price: Option<GrainReferencePriceData>,
    /// quantity_grams × price_per_sack / 60000, half up
    #[schema(required = true, example = 19_405_980)]
    reference_value: Option<i64>,
}

impl GrainDebtLineData {
    fn new(debt: &GrainDebt) -> Self {
        Self {
            product_id: debt.product_id,
            product_name: debt.product_name.clone(),
            harvest_id: debt.harvest_id,
            harvest_name: debt.harvest_name.clone(),
            quantity_grams: debt.quantity_grams,
            reference_price: debt
                .reference_price
                .as_ref()
                .map(|price| GrainReferencePriceData {
                    price_per_sack: price.price_per_sack,
                    set_by_name: price.set_by_name.clone(),
                    set_at: price.set_at,
                }),
            reference_value: debt.reference_value,
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NotChargedKind {
    Title,
    GrainDebt,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = NotChargedLine)]
pub struct NotChargedLineData {
    kind: NotChargedKind,
    #[schema(required = true)]
    amount: Option<i64>,
    #[schema(required = true)]
    quantity_grams: Option<i64>,
    reason: String,
    #[schema(required = true)]
    decided_by_name: Option<String>,
    decided_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PositionReturnLine)]
pub struct ReturnLineData {
    title_id: Uuid,
    #[schema(example = "Compra de milho 16/09/2026")]
    description: String,
    /// The last payment to be returned
    last_settled_on: NaiveDate,
    #[schema(example = 40_000)]
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PositionReturns)]
pub struct ReturnsData {
    total: i64,
    truncated: bool,
    #[schema(max_items = 500)]
    items: Vec<ReturnLineData>,
}

impl ReturnsData {
    fn of(returns: Section<PositionReturn>) -> Option<Self> {
        (!returns.items.is_empty()).then(|| Self {
            total: returns.total,
            truncated: returns.truncated,
            items: returns
                .items
                .into_iter()
                .map(|line| ReturnLineData {
                    title_id: line.title_id,
                    description: line.description,
                    last_settled_on: line.last_settled_on,
                    amount: line.amount,
                })
                .collect(),
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyOwesData {
    /// Over every line, not only the returned ones
    total: i64,
    /// `null` until #128 S1
    #[schema(required = true)]
    ledger_balance: Option<i64>,
    #[schema(max_items = 500)]
    open_payables: Vec<PayableLineData>,
    /// True when the sócio has more than 500 open payables
    open_payables_truncated: bool,
    /// What he paid of undone operations, still to be returned to him; in `total`. Absent when none
    #[serde(skip_serializing_if = "Option::is_none")]
    to_return: Option<ReturnsData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaidBillsData {
    total: i64,
    truncated: bool,
    #[schema(max_items = 500)]
    items: Vec<PaidBillLineData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpenReceivablesData {
    total: i64,
    truncated: bool,
    #[schema(max_items = 500)]
    items: Vec<TitleLineData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtsData {
    /// Sum of the non-null reference values, over every line
    total_value: i64,
    truncated: bool,
    #[schema(max_items = 500)]
    items: Vec<GrainDebtLineData>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ShareholderAdvanceLine)]
pub struct AdvanceLineData {
    /// `null` without `contract:read` and `title:read`
    #[schema(required = true)]
    contract_id: Option<Uuid>,
    /// `null` without `contract:read` and `title:read`, or for a contract without a number
    #[schema(required = true, example = "012/2027")]
    contract_number: Option<String>,
    /// The contract's: `open` or `closed`
    #[schema(example = "open")]
    status: String,
    #[schema(example = 2_000_000)]
    balance: i64,
}

impl AdvanceLineData {
    fn new(line: &PositionAdvance) -> Self {
        Self {
            contract_id: line.contract_id,
            contract_number: line.contract_number.clone(),
            status: if line.closed { "closed" } else { "open" }.to_string(),
            balance: line.balance,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ShareholderAdvances)]
pub struct AdvancesOwedData {
    total: i64,
    truncated: bool,
    #[schema(max_items = 500)]
    items: Vec<AdvanceLineData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareholderOwesData {
    total: i64,
    paid_bills: PaidBillsData,
    open_receivables: OpenReceivablesData,
    #[schema(required = false)]
    advances: AdvancesOwedData,
    grain_debts: GrainDebtsData,
    /// What he was paid of undone operations, still to be returned by him; in `total`. Absent when none
    #[serde(skip_serializing_if = "Option::is_none")]
    to_return: Option<ReturnsData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PositionNetData {
    #[schema(example = -8_405_980)]
    amount: i64,
    grain_value_missing: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = FarmDebtLine)]
pub struct FarmDebtLineData {
    #[schema(example = "Fazenda Exemplo")]
    farm_name: String,
    #[schema(example = 1_250_000)]
    open_amount: i64,
}

impl From<FarmDebt> for FarmDebtLineData {
    fn from(debt: FarmDebt) -> Self {
        Self {
            farm_name: debt.farm_name,
            open_amount: debt.open_amount,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = FarmNotLinked)]
pub struct FarmNotLinkedData {
    #[schema(example = "Fazenda Exemplo")]
    farm_name: String,
    /// `other_cpf`: no sócio has its CPF; `several_partners` or `other_partner`: a sócio has it, and
    /// the farm's own Settings name more than one sócio, or one with another CPF
    #[schema(example = "other_cpf")]
    reason: String,
}

impl From<FarmNotLinked> for FarmNotLinkedData {
    fn from(farm: FarmNotLinked) -> Self {
        Self {
            farm_name: farm.farm_name,
            reason: farm.reason.as_str().to_string(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ShareholderPosition)]
pub struct PositionData {
    partner_id: Uuid,
    #[schema(required = true, example = "Magno Antônio Moreira Lemos")]
    partner_name: Option<String>,
    as_of: NaiveDate,
    company_owes: CompanyOwesData,
    shareholder_owes: ShareholderOwesData,
    net: PositionNetData,
    /// Empty until the waiver slices ship
    #[schema(max_items = 500)]
    not_charged: Vec<NotChargedLineData>,
    not_charged_truncated: bool,
    /// What each farm with the sócio's CPF owes this company in bills; in no total
    #[schema(required = false)]
    farm_debts: Vec<FarmDebtLineData>,
    /// Farms that owe this company and are linked to no sócio; for the screen, not for his paper
    #[schema(required = false)]
    farms_not_linked: Vec<FarmNotLinkedData>,
}

impl From<ShareholderPosition> for PositionData {
    fn from(position: ShareholderPosition) -> Self {
        let detail = position.detail;
        Self {
            partner_id: position.partner_id,
            partner_name: Some(position.partner_name),
            as_of: position.as_of,
            company_owes: CompanyOwesData {
                total: detail.totals.company_owes,
                ledger_balance: None,
                open_payables: detail
                    .open_payables
                    .items
                    .iter()
                    .map(PayableLineData::new)
                    .collect(),
                open_payables_truncated: detail.open_payables.truncated,
                to_return: ReturnsData::of(detail.returns_to_him),
            },
            shareholder_owes: ShareholderOwesData {
                total: detail.totals.shareholder_owes,
                paid_bills: PaidBillsData {
                    total: detail.paid_bills.total,
                    truncated: detail.paid_bills.truncated,
                    items: detail
                        .paid_bills
                        .items
                        .iter()
                        .map(PaidBillLineData::new)
                        .collect(),
                },
                open_receivables: OpenReceivablesData {
                    total: detail.open_receivables.total,
                    truncated: detail.open_receivables.truncated,
                    items: detail
                        .open_receivables
                        .items
                        .iter()
                        .map(TitleLineData::new)
                        .collect(),
                },
                advances: AdvancesOwedData {
                    total: detail.advances.total,
                    truncated: detail.advances.truncated,
                    items: detail
                        .advances
                        .items
                        .iter()
                        .map(AdvanceLineData::new)
                        .collect(),
                },
                grain_debts: GrainDebtsData {
                    total_value: detail.grain_debts.total,
                    truncated: detail.grain_debts.truncated,
                    items: detail
                        .grain_debts
                        .items
                        .iter()
                        .map(GrainDebtLineData::new)
                        .collect(),
                },
                to_return: ReturnsData::of(detail.returns_from_him),
            },
            net: PositionNetData {
                amount: detail.totals.net,
                grain_value_missing: detail.totals.grain_value_missing,
            },
            not_charged: Vec::new(),
            not_charged_truncated: false,
            farm_debts: position
                .farms
                .of_partner
                .into_iter()
                .map(Into::into)
                .collect(),
            farms_not_linked: position
                .farms
                .not_linked
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareholderPositionBody {
    data: PositionData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ReferencePriceInput)]
pub struct ReferencePriceBody {
    partner_id: Uuid,
    product_id: Uuid,
    #[schema(minimum = 1, maximum = 10_000_000_000_000_i64, example = 6_000)]
    price_per_sack: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ReferencePrice)]
pub struct ReferencePriceData {
    id: Uuid,
    partner_id: Uuid,
    product_id: Uuid,
    #[schema(example = 6_000)]
    price_per_sack: i64,
    #[schema(required = true, example = "Magno Antônio Moreira Lemos")]
    set_by_name: Option<String>,
    set_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReferencePriceResponseBody {
    data: ReferencePriceData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = BillMarkInput)]
pub struct BillMarkBody {
    title_id: Uuid,
    partner_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UnmarkBillMarkBody {
    #[schema(
        min_length = 1,
        max_length = 200,
        example = "Conta era da empresa, marcada por engano"
    )]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = BillMark)]
pub struct BillMarkData {
    id: Uuid,
    title_id: Uuid,
    partner_id: Uuid,
    #[schema(required = true, example = "Magno Antônio Moreira Lemos")]
    partner_name: Option<String>,
    #[schema(required = true, example = "Lauro")]
    marked_by_name: Option<String>,
    marked_at: DateTime<Utc>,
    #[schema(required = true)]
    unmarked_by_name: Option<String>,
    #[schema(required = true)]
    unmarked_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    unmark_reason: Option<String>,
}

impl From<NamedMark> for BillMarkData {
    fn from(named: NamedMark) -> Self {
        let unmarking = named.mark.unmarking().cloned();
        Self {
            id: named.mark.id(),
            title_id: named.mark.title_id(),
            partner_id: named.mark.partner_id(),
            partner_name: named.partner_name,
            marked_by_name: named.marked_by_name,
            marked_at: named.mark.marked_at(),
            unmarked_by_name: named.unmarked_by_name,
            unmarked_at: unmarking.as_ref().map(|unmarking| unmarking.at),
            unmark_reason: unmarking.map(|unmarking| unmarking.reason),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BillMarkResponseBody {
    data: BillMarkData,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ShareholderFarmChoice)]
pub struct ShareholderFarmChoiceData {
    partner_id: Uuid,
    #[schema(required = true, example = "Maria")]
    partner_name: Option<String>,
    /// `false` while he is off the Settings' list or his record is removed: the CPF decides again
    in_force: bool,
    #[schema(required = true, example = "Ana")]
    linked_by_name: Option<String>,
    linked_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ShareholderFarm)]
pub struct ShareholderFarmData {
    farm_company_id: Uuid,
    #[schema(example = "Fazenda Exemplo")]
    farm_name: String,
    #[schema(required = true)]
    by_cpf: Option<ShareholderData>,
    /// Why the CPF links it to nobody, as in `farms_not_linked`; `null` when it links
    #[schema(required = true, example = "other_cpf")]
    by_cpf_reason: Option<String>,
    #[schema(required = true)]
    choice: Option<ShareholderFarmChoiceData>,
}

impl From<ShareholderFarm> for ShareholderFarmData {
    fn from(named: ShareholderFarm) -> Self {
        let ShareholderFarm {
            farm,
            linked_by_name,
        } = named;
        Self {
            farm_company_id: farm.company_id,
            farm_name: farm.farm_name,
            by_cpf: farm.by_cpf.as_ref().ok().map(ShareholderData::from),
            by_cpf_reason: farm.by_cpf.err().map(|reason| reason.as_str().to_string()),
            choice: farm.choice.map(|choice| ShareholderFarmChoiceData {
                partner_id: choice.shareholder.partner_id,
                partner_name: choice.shareholder.partner_name,
                in_force: choice.in_force,
                linked_by_name,
                linked_at: choice.linked_at,
            }),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareholderFarmListBody {
    data: Vec<ShareholderFarmData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareholderFarmBody {
    data: ShareholderFarmData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ShareholderFarmInput {
    farm_company_id: Uuid,
    /// `null` goes back to the CPF
    #[schema(required = true)]
    #[serde(deserialize_with = "required_nullable")]
    partner_id: Option<Uuid>,
    /// The choice the client saw, `null` when there was none. A different stored choice answers 409
    #[schema(required = true)]
    #[serde(deserialize_with = "required_nullable")]
    current_partner_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/shareholder-farms",
    operation_id = "finance_shareholder_farm_list",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every farm in which the caller may read bills now, ordered by name: the sócio its CPF points to and the owner's choice", body = ShareholderFarmListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The active company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_farms(
    State(finance): FinanceState,
    Extension(OwnerDirectoryHandle(owners)): Extension<OwnerDirectoryHandle>,
    actor: Actor,
) -> Result<Json<ShareholderFarmListBody>, UseCaseError> {
    let response = ListShareholderFarmsUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
        owners,
    )
    .handle(&actor, ListShareholderFarmsRequest)
    .await?;
    Ok(Json(ShareholderFarmListBody {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/shareholder-farms",
    operation_id = "finance_shareholder_farm_set",
    tag = "finance",
    security(("session" = [])),
    request_body(
        content = ShareholderFarmInput,
        description = "The sócio the owner chooses for the farm, or `null` to go back to the CPF. Changes only the line of the farm in the position"
    ),
    responses(
        (status = 200, description = "The farm as it is now. Asking for the choice already in place changes nothing and audits nothing", body = ShareholderFarmBody),
        (status = 400, description = "Malformed request, a missing or unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; a farm in which he can't read bills, one of others or removed; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The id is of a company that isn't a farm, or the active company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "The stored choice is not `current_partner_id` (`conflict`)", body = ErrorBody),
        (status = 422, description = "The partner is not a current sócio (`not_a_shareholder`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_farm(
    State(finance): FinanceState,
    Extension(OwnerDirectoryHandle(owners)): Extension<OwnerDirectoryHandle>,
    actor: Actor,
    ApiJson(body): ApiJson<ShareholderFarmInput>,
) -> Result<Json<ShareholderFarmBody>, UseCaseError> {
    let response =
        SetShareholderFarmUseCase::new(finance.repositories.clone(), finance.ports.clone(), owners)
            .handle(
                &actor,
                SetShareholderFarmRequest {
                    farm_company_id: body.farm_company_id,
                    partner_id: body.partner_id,
                    current_partner_id: body.current_partner_id,
                },
            )
            .await?;
    Ok(Json(ShareholderFarmBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/shareholder-positions",
    operation_id = "finance_shareholder_position_list",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "One row per current sócio of the active company (Settings `shareholder_ids`, partner not removed), ordered by name; empty when there is none. Computed at the request; posts nothing", body = ShareholderPositionListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither an owner nor holding `shareholder_account:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The active company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "A sum passes the largest amount (`invalid`, field `position`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<ShareholderPositionListBody>, UseCaseError> {
    let response =
        ListShareholderPositionsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, ListShareholderPositionsRequest)
            .await?;
    Ok(Json(ShareholderPositionListBody {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/shareholder-positions/{partner_id}",
    operation_id = "finance_shareholder_position_get",
    tag = "finance",
    security(("session" = [])),
    params(("partner_id" = Uuid, Path, description = "The sócio's partner id")),
    responses(
        (status = 200, description = "The sócio's position, computed at the request; posts nothing. Each list answers at most 500 lines with a truncated flag; totals and net always cover every line", body = ShareholderPositionBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither an owner nor holding `shareholder_account:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not a current sócio of the active company: a removed partner, a former sócio or another company's partner alike (`not_found`); or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "A sum passes the largest amount (`invalid`, field `position`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    Extension(OwnerDirectoryHandle(owners)): Extension<OwnerDirectoryHandle>,
    actor: Actor,
    ApiPath(partner_id): ApiPath<Uuid>,
) -> Result<Json<ShareholderPositionBody>, UseCaseError> {
    let response = GetShareholderPositionUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
        owners,
    )
    .handle(&actor, GetShareholderPositionRequest { partner_id })
    .await?;
    Ok(Json(ShareholderPositionBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/shareholder-reference-prices",
    operation_id = "finance_shareholder_reference_price_set",
    tag = "finance",
    security(("session" = [])),
    request_body(
        content = ReferencePriceBody,
        description = "A new reference price for the sócio and grain product (append-only; the latest is current). Shown only: posts nothing"
    ),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per price, sent again with every retry of the same request. For 7 days, the same key and body answer the price the first request saved, and save nothing")),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the price the first request saved; nothing is saved", body = ReferencePriceResponseBody),
        (status = 201, description = "The stored price", body = ReferencePriceResponseBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The product doesn't exist in the company (`not_found`), or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "A price of zero or above the money cap (`invalid`, field `price_per_sack`), a partner who is not a current sócio (`not_a_shareholder`), or a product outside `Grain` (`product_not_grain`); the `Idempotency-Key` already saved a price with another body (`idempotency_key_reused`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_reference_price(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<ReferencePriceBody>,
) -> Result<(StatusCode, Json<ReferencePriceResponseBody>), UseCaseError> {
    let response = SetShareholderReferencePriceUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
    )
    .handle(
        &actor,
        SetShareholderReferencePriceRequest {
            retry,
            partner_id: body.partner_id,
            product_id: body.product_id,
            price_per_sack: body.price_per_sack,
        },
    )
    .await?;
    let price = response.data;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(ReferencePriceResponseBody {
            data: ReferencePriceData {
                id: price.id(),
                partner_id: price.partner_id(),
                product_id: price.product_id(),
                price_per_sack: price.price_per_sack(),
                set_by_name: response.set_by_name,
                set_at: price.created_at(),
            },
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/shareholder-bill-marks",
    operation_id = "finance_shareholder_bill_mark_register",
    tag = "finance",
    security(("session" = [])),
    request_body(
        content = BillMarkBody,
        description = "No longer offered: always refused. The marks that exist stay and can be unmarked"
    ),
    responses(
        (status = 201, description = "The mark", body = BillMarkResponseBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither an owner nor holding `shareholder_account:read`, `shareholder_account:post` and `title:read` together (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, or it was removed (`not_found`); or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title is already marked for a sócio (`shareholder_bill_already_marked`)", body = ErrorBody),
        (status = 422, description = "New marks are no longer made: every well formed request of who may mark answers `shareholder_bill_mark_closed`. The codes that follow are not reached: not a current sócio (`not_a_shareholder`); not a payable, or a tax month's or an inter-company payable (`shareholder_bill_not_payable`); a salary (`shareholder_bill_salary`); a payable to the sócio himself (`shareholder_bill_own_payable`); nothing paid on it (`shareholder_bill_unpaid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register_bill_mark(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<BillMarkBody>,
) -> Result<(StatusCode, Json<BillMarkResponseBody>), UseCaseError> {
    let response = RegisterShareholderBillMarkUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
    )
    .handle(
        &actor,
        RegisterShareholderBillMarkRequest {
            title_id: body.title_id,
            partner_id: body.partner_id,
        },
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(BillMarkResponseBody {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/shareholder-bill-marks/{id}/unmark",
    operation_id = "finance_shareholder_bill_mark_unmark",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The mark's id")),
    request_body(
        content = UnmarkBillMarkBody,
        description = "Unmarks with a required reason (1 to 200 characters, no control character); the mark stays as history"
    ),
    responses(
        (status = 200, description = "The mark, unmarked", body = BillMarkResponseBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither an owner nor holding `shareholder_account:read`, `shareholder_account:post` and `title:read` together (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not a live mark of the company (`not_found`), or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "A missing or invalid reason (`invalid`, field `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn unmark_bill_mark(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UnmarkBillMarkBody>,
) -> Result<Json<BillMarkResponseBody>, UseCaseError> {
    let response =
        UnmarkShareholderBillMarkUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UnmarkShareholderBillMarkRequest {
                    id,
                    reason: body.reason,
                },
            )
            .await?;
    Ok(Json(BillMarkResponseBody {
        data: response.data.into(),
    }))
}
