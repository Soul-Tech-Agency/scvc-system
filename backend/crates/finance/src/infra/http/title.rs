use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, present};
use super::contract_advance::TitleContractAdvanceData;
use super::intercompany_both_sides::{OneSide, Switch, one_side_refused, payment_on};
use super::intercompany_not_charged::{OwnerDirectoryHandle, Owners};
use super::settlement::SettlementData;
use crate::application::ports::partner_directory::PartnerPaymentAccount;
use crate::application::repositories::traits::purchase_withholding_repository::WaitingGuide;
use crate::application::repositories::traits::title_repository::TitleAuthor;
use crate::application::usecases::Labels;
use crate::application::usecases::document::summary::{SettlementBlock, TitleDocumentsSummary};
use crate::application::usecases::encontro::TitleEncontro;
use crate::application::usecases::intercompany::both_sides::{
    OneSidePayment, can_settle_both_sides, one_side_payment,
};
use crate::application::usecases::intercompany::not_charged::can_not_charge_pair;
use crate::application::usecases::partner_credit::NamedPartnerCredit;
use crate::application::usecases::payment_load::PaymentLoad;
use crate::application::usecases::title::get::{
    GetTitleRequest, GetTitleUseCase, NamedAuthor, TitleReversal,
};
use crate::application::usecases::title::list::{
    ListTitlesRequest, ListTitlesUseCase, TitleTotals,
};
use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};
use crate::application::usecases::title::register::{RegisterTitleRequest, RegisterTitleUseCase};
use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};
use crate::application::usecases::title::update::{
    TitleUpdateWarning, UpdateTitleRequest, UpdateTitleUseCase,
};
use crate::application::usecases::title::{InstallmentInput, TitleView};
use crate::application::usecases::withholding::{GUIDE_REVERSAL_ACTIVE, SECOND_GUIDE_ACTIVE};
use crate::enterprise::entities::partner_credit::CreditMoveTarget;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{Title, installment_status, title_status};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct InstallmentBody {
    #[schema(example = "2026-04-10")]
    pub due_on: NaiveDate,
    #[schema(example = 1_098_000)]
    pub amount: i64,
}

impl InstallmentBody {
    pub fn input(self) -> InstallmentInput {
        InstallmentInput {
            due_on: self.due_on,
            amount: self.amount,
        }
    }
}

pub fn inputs(installments: Vec<InstallmentBody>) -> Vec<InstallmentInput> {
    installments
        .into_iter()
        .map(InstallmentBody::input)
        .collect()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterTitleBody {
    #[schema(example = "payable")]
    kind: String,
    partner_id: Option<Uuid>,
    #[schema(example = "Energia de março")]
    description: String,
    category_id: Uuid,
    installments: Vec<InstallmentBody>,
    planting_id: Option<Uuid>,
    machine_id: Option<Uuid>,
    /// Only on a payable: the bought purchase request it is the expense of
    purchase_request_id: Option<Uuid>,
    /// That purchase request's version the caller saw; refused if it is another now
    purchase_request_version: Option<i64>,
    /// `true`: the person saw the titles of `possible_duplicate_title` and saves anyway
    #[serde(default)]
    confirm_duplicate: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTitleBody {
    #[schema(example = 0)]
    version: Option<i64>,
    description: Option<String>,
    category_id: Option<Uuid>,
    installments: Option<Vec<InstallmentBody>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    planting_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    machine_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    partner_id: Option<Option<Uuid>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InstallmentData {
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    /// Every live settlement, "Não cobrar" included (the stored truth; `open` = `amount` − `settled`)
    settled: i64,
    /// The money part of `settled` (display)
    settled_money: i64,
    /// The live "Não cobrar" part of `settled` (display, #140)
    not_charged: i64,
    /// The part of `settled` a reversal took back ("Estornado"): neither money nor "Não cobrado"
    reversed: i64,
    open: i64,
    /// `open`, `partial`, `settled`, or `reversed` (closed only by a reversal)
    #[schema(example = "open")]
    status: String,
    overdue: bool,
    /// Who paid it and will be paid back: `open` is owed to them (ADR 0053)
    reimbursement: Option<InstallmentReimbursementData>,
    /// The part of `settled_money` settled by an encontro de contas
    #[schema(required = false)]
    encontro: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InstallmentReimbursementData {
    partner_id: Uuid,
    #[schema(required = true, example = "Pessoa Exemplo")]
    partner_name: Option<String>,
    /// The day the person paid
    paid_on: NaiveDate,
}

/// ADR 0016 Decision 3: derived, computed over every document (Folha-restricted included).
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct TitleIndicatorsData {
    /// "Sem comprovante": an active payment has no receipt
    missing_receipt: bool,
    /// "Sem nota fiscal": no nota fiscal attached, issued or imported for it
    missing_invoice: bool,
    /// "Divergência": a receipt's amount differs from what its active payments total
    receipt_mismatch: bool,
}

/// What a title in the list and the get carries about its documents (ADR 0016).
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct TitleDocumentsData {
    /// A payroll title: its documents follow the Folha permission
    payroll: bool,
    /// The caller may not see some of its documents (no Folha): the count and the settlements'
    /// blocks are `null`, the indicators stay correct
    documents_restricted: bool,
    indicators: TitleIndicatorsData,
    /// Documents on the title and its settlements; `null` when `documents_restricted`
    #[schema(required = true)]
    documents_count: Option<i64>,
}

impl TitleDocumentsData {
    pub fn of(summary: &TitleDocumentsSummary) -> Self {
        Self {
            payroll: summary.payroll,
            documents_restricted: summary.documents_restricted,
            indicators: TitleIndicatorsData {
                missing_receipt: summary.missing_receipt,
                missing_invoice: summary.missing_invoice,
                receipt_mismatch: summary.receipt_mismatch,
            },
            documents_count: summary.documents_count,
        }
    }
}

/// What took back the title, or a part of it: "Estorno da conta", no payment
#[derive(Debug, Serialize, ToSchema)]
pub struct TitleReversalData {
    #[schema(example = "Venda cancelada")]
    reason: String,
    /// `null` when the system did it, or when the member is no longer found
    #[schema(required = true, example = "Maria")]
    by_name: Option<String>,
}

impl TitleReversalData {
    fn of(settlement: &Settlement, labels: &Labels) -> Option<Self> {
        let offset = labels
            .offset(settlement.offset_id()?)
            .filter(|offset| offset.is_reversal())?;
        Some(Self {
            reason: offset.reason()?.to_string(),
            by_name: offset
                .created_by()
                .and_then(|id| labels.member(id))
                .map(str::to_string),
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleSettlementData {
    #[serde(flatten)]
    settlement: SettlementData,
    /// Only in `GET /titles/{id}`: the documents on this settlement; `null` when the title's
    /// documents are restricted for the caller or it lacks `settlement:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<i64>)]
    documents_count: Option<Option<i64>>,
    /// Only in `GET /titles/{id}`: an active payment with no receipt; `null` as above
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<bool>)]
    receipt_missing: Option<Option<bool>>,
    /// Only in `GET /titles/{id}`, and only `true`: reversing this payment needs the proof that the money came back, and there is none yet. Send it with `POST /documents`, `refund=true`, before the reversal
    #[serde(skip_serializing_if = "Option::is_none")]
    refund_proof_required: Option<bool>,
    /// Only in `GET /titles/{id}`, and only `true`: the caller may reverse this payment with `keep_as_credit`
    #[serde(skip_serializing_if = "Option::is_none")]
    can_keep_as_credit: Option<bool>,
    /// Only with `offset_purpose` `reversal`: why the title was reversed, and by whom
    #[serde(skip_serializing_if = "Option::is_none")]
    reversal: Option<TitleReversalData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleData {
    id: Uuid,
    #[schema(example = "payable")]
    kind: String,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "Posto Estrada")]
    partner_name: Option<String>,
    /// Origins `intercompany_receivable`/`intercompany_payable` (ADR 0025) and `intercompany_refund_receivable`/`intercompany_refund_payable` (ADR 0053) only: the other company's name as it was at the payment; `partner_id` is then `null`
    #[schema(required = true, example = "Fazenda São Carlos")]
    counterpart_company_name: Option<String>,
    /// The same origins only: the payment to open with `GET /intercompany-payments/{id}`; for a refund's titles, the payment it refunds
    #[schema(required = true)]
    intercompany_payment_id: Option<Uuid>,
    description: String,
    category_id: Uuid,
    #[schema(required = true, example = "Energia")]
    category_name: Option<String>,
    #[schema(required = true)]
    category_system_key: Option<String>,
    #[schema(example = "manual")]
    origin: String,
    #[schema(required = true)]
    origin_id: Option<Uuid>,
    #[schema(required = true)]
    origin_sale_id: Option<Uuid>,
    #[schema(required = true, example = "priced")]
    origin_status: Option<String>,
    #[schema(required = true)]
    planting_id: Option<Uuid>,
    #[schema(required = true, example = "Talhão A · Soja 2025/26")]
    planting_name: Option<String>,
    #[schema(required = true)]
    machine_id: Option<Uuid>,
    #[schema(required = true, example = "Trator azul")]
    machine_name: Option<String>,
    /// The purchase request this manual payable is the expense of
    #[schema(required = true)]
    purchase_request_id: Option<Uuid>,
    #[schema(required = true, example = "012/2026")]
    purchase_request_number: Option<String>,
    amount: i64,
    /// What was settled with money (payments, inter-company, barter): every live settlement but
    /// the "Não cobrar" ones and the reversed share
    settled_amount: i64,
    /// The live "Não cobrado" / "Perdoado pelo credor" (#140)
    not_charged_amount: i64,
    /// The part of `settled_amount` settled by an encontro de contas
    #[schema(required = false)]
    encontro_amount: i64,
    /// "Estornado": what a reversal took back, in part or in full. `amount` = `settled_amount` +
    /// `not_charged_amount` + `reversed_amount` + `open_amount`
    reversed_amount: i64,
    open_amount: i64,
    /// Of a month's withheld-tax payable: the part of it that left its purchases after a payment
    #[schema(example = 48_900)]
    difference_amount: Option<i64>,
    /// `open`, `partial`, `settled`, `not_charged` (closed only by "Não cobrar", #140 W-8 (a)), or
    /// `reversed` ("Estornado": closed only by a reversal, ADR 0042 D2.R 1)
    #[schema(example = "partial")]
    status: String,
    overdue: bool,
    has_settlements: bool,
    #[schema(required = true)]
    next_due_on: Option<NaiveDate>,
    /// Only on the bill of an operation undone after a payment: what was left of it, which nobody owes any more; `open_amount` is then zero
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = 60_000)]
    no_longer_owed_amount: Option<i64>,
    version: i64,
    installments: Vec<InstallmentData>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    /// Only in the list and the get
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    documents: Option<TitleDocumentsData>,
}

impl TitleData {
    pub fn with_documents(mut self, summary: Option<&TitleDocumentsSummary>) -> Self {
        self.documents = summary.map(TitleDocumentsData::of);
        self
    }

    pub fn new(title: &Title, labels: &Labels) -> Self {
        let today = today();
        let category = labels.category(title.category_id());
        let not_charged = labels.not_charged_share(title.id(), None);
        let reversed = labels.reversed_share(title.id(), None);
        let status = title_status(title, not_charged, reversed);
        let undone = labels.is_undone_bill(title.id());
        let owed = |open: i64| if undone { 0 } else { open };
        Self {
            id: title.id(),
            kind: title.kind().as_str().to_string(),
            partner_id: title.partner_id(),
            counterpart_company_name: labels.title_company(title.origin()).map(str::to_string),
            intercompany_payment_id: labels.title_payment(title.origin()),
            partner_name: title
                .partner_id()
                .and_then(|id| labels.partner(id))
                .map(str::to_string),
            description: title.description().to_string(),
            category_id: title.category_id(),
            category_name: category.map(|category| category.name().to_string()),
            category_system_key: category
                .and_then(|category| category.system_key())
                .map(|key| key.as_str().to_string()),
            origin: title.origin().kind().as_str().to_string(),
            origin_id: title.origin().id(),
            origin_sale_id: match title.origin() {
                TitleOrigin::SaleAllocation(id) => labels.sale_of_allocation(id),
                _ => None,
            },
            origin_status: title
                .origin()
                .id()
                .and_then(|id| labels.origin_status(id))
                .map(str::to_string),
            planting_id: title.planting_id(),
            planting_name: title.planting_id().and_then(|id| labels.planting(id)),
            machine_id: title.machine_id(),
            machine_name: title
                .machine_id()
                .and_then(|id| labels.machine(id))
                .map(str::to_string),
            purchase_request_id: title.purchase_request_id(),
            purchase_request_number: title
                .purchase_request_id()
                .and_then(|id| labels.purchase_request_number(id))
                .map(str::to_string),
            amount: title.amount(),
            settled_amount: title.settled() - not_charged - reversed,
            not_charged_amount: not_charged,
            encontro_amount: labels.encontro_share(title.id(), None),
            reversed_amount: reversed,
            open_amount: owed(title.open_amount()),
            difference_amount: labels.guide(title.id()).map(|guide| guide.difference),
            status: status.to_string(),
            overdue: !undone && title.is_overdue(today),
            has_settlements: title.counts_settled(reversed),
            next_due_on: title.next_due_on().filter(|_| !undone),
            no_longer_owed_amount: undone.then(|| title.open_amount()),
            version: title.version(),
            installments: title
                .installments()
                .iter()
                .map(|installment| {
                    let not_charged =
                        labels.not_charged_share(title.id(), Some(installment.number()));
                    let reversed = labels.reversed_share(title.id(), Some(installment.number()));
                    InstallmentData {
                        number: installment.number(),
                        due_on: installment.due_on(),
                        amount: installment.amount(),
                        settled: installment.settled(),
                        settled_money: installment.settled() - not_charged - reversed,
                        not_charged,
                        encontro: labels.encontro_share(title.id(), Some(installment.number())),
                        reversed,
                        open: owed(installment.open()),
                        status: installment_status(installment, reversed).to_string(),
                        overdue: !undone && installment.is_overdue(today),
                        reimbursement: installment.reimbursement().map(|owed| {
                            InstallmentReimbursementData {
                                partner_id: owed.partner_id,
                                partner_name: labels.partner(owed.partner_id).map(str::to_string),
                                paid_on: owed.paid_on,
                            }
                        }),
                    }
                })
                .collect(),
            created_at: title.created_at(),
            deleted_at: title.deleted_at(),
            documents: None,
        }
    }
}

/// Who reversed a "Não cobrar", when, and why
#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedReversalData {
    #[schema(required = true, example = "Maria")]
    by_name: Option<String>,
    at: DateTime<Utc>,
    #[schema(required = true, example = "Lançado na conta errada.")]
    reason: Option<String>,
}

/// A "Não cobrar" on the title, live or reversed (#140 A2.6): "Não cobrado: {valor} · {motivo} ·
/// {quem}, {data}"; the reason is answered to whoever reads the title
#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedData {
    offset_id: Uuid,
    /// `not_charged`, `creditor_forgave`, or `intercompany_not_charged`
    #[schema(example = "not_charged")]
    purpose: String,
    /// The pair between the two companies, for `intercompany_not_charged`
    #[schema(required = true)]
    intercompany_settlement_id: Option<Uuid>,
    /// What it closed on this title
    #[schema(example = 120_000)]
    amount: i64,
    settled_on: NaiveDate,
    #[schema(
        required = true,
        example = "Combinado com o dono: este serviço não será cobrado."
    )]
    reason: Option<String>,
    /// `null` when the member is no longer found
    #[schema(required = true, example = "João")]
    created_by_name: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    reversed: Option<NotChargedReversalData>,
    /// The broker's commission was reversed with it, and stays reversed when this is undone
    commission_reversed: bool,
}

impl NotChargedData {
    fn of(title_id: Uuid, labels: &Labels) -> Vec<Self> {
        labels
            .not_charged_of(title_id)
            .iter()
            .map(|entry| {
                let offset = &entry.offset;
                Self {
                    offset_id: offset.id(),
                    purpose: offset.purpose().as_str().to_string(),
                    intercompany_settlement_id: offset.intercompany_settlement_id(),
                    amount: entry
                        .settlements
                        .iter()
                        .map(|settlement| settlement.amount())
                        .sum(),
                    settled_on: offset.settled_on(),
                    reason: offset.reason().map(str::to_string),
                    created_by_name: offset
                        .created_by()
                        .and_then(|id| labels.member(id))
                        .map(str::to_string),
                    created_at: offset.created_at(),
                    reversed: offset.deleted_at().map(|at| NotChargedReversalData {
                        by_name: offset
                            .reversed_by()
                            .and_then(|id| labels.member(id))
                            .map(str::to_string),
                        at,
                        reason: offset.reversal_reason().map(str::to_string),
                    }),
                    commission_reversed: entry.commission_reversed,
                }
            })
            .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleDetailData {
    #[serde(flatten)]
    title: TitleData,
    settlements: Vec<TitleSettlementData>,
    /// Every "Não cobrar" on the title, live and reversed, oldest first (#140)
    not_charged: Vec<NotChargedData>,
    /// Only in `GET /titles/{id}`: whether the caller may "Não cobrar" this title now (an owner, an
    /// open title of an allowed origin); the screen hides the action
    /// otherwise, the server still checks
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<bool>)]
    can_not_charge: Option<bool>,
    /// Only in `GET /titles/{id}`: whether the caller may "Não cobrar" this inter-company title now
    /// in both companies at once (an owner of both, an open title, the other company not deleted);
    /// the server still checks
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<bool>)]
    can_not_charge_pair: Option<bool>,
    /// Only in `GET /titles/{id}`: whether the caller may pay this inter-company title now in both
    /// companies at once (`settlement:create` and `account:read` in both, an open title, and in the
    /// other company an account that isn't a credit card's); the server still checks
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<bool>)]
    can_settle_both_sides: Option<bool>,
    /// Only in `GET /titles/{id}`, on an open inter-company title for who may pay it, and absent while
    /// the server doesn't refuse one side alone. `refused`: `POST /settlements` answers
    /// `settlement_one_side_only`, except with interest, a discount, a credit card or a date before the
    /// accounts. `alone`: it goes through, and the other company's side doesn't change
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "refused")]
    one_side_settlement: Option<String>,
}

impl TitleDetailData {
    pub fn with_can_not_charge(mut self, can: bool) -> Self {
        self.can_not_charge = Some(can);
        self
    }

    fn with_can_not_charge_pair(mut self, can: bool) -> Self {
        self.can_not_charge_pair = Some(can);
        self
    }

    fn with_can_settle_both_sides(mut self, can: bool) -> Self {
        self.can_settle_both_sides = Some(can);
        self
    }

    fn with_one_side_settlement(mut self, payment: Option<OneSidePayment>) -> Self {
        self.one_side_settlement = payment.map(|payment| {
            match payment {
                OneSidePayment::Alone => "alone",
                OneSidePayment::Both(_) | OneSidePayment::OnScreen => "refused",
            }
            .to_string()
        });
        self
    }

    pub(super) fn new(view: &TitleView, labels: &Labels) -> Self {
        Self {
            not_charged: NotChargedData::of(view.title.id(), labels),
            can_not_charge: None,
            can_not_charge_pair: None,
            can_settle_both_sides: None,
            one_side_settlement: None,
            title: TitleData::new(&view.title, labels),
            settlements: view
                .settlements
                .iter()
                .map(|settlement| TitleSettlementData {
                    settlement: SettlementData::new(settlement, labels),
                    documents_count: None,
                    receipt_missing: None,
                    refund_proof_required: None,
                    can_keep_as_credit: None,
                    reversal: TitleReversalData::of(settlement, labels),
                })
                .collect(),
        }
    }

    fn with_documents(
        mut self,
        summary: Option<&TitleDocumentsSummary>,
        blocks: &HashMap<Uuid, Option<SettlementBlock>>,
    ) -> Self {
        self.title = self.title.with_documents(summary);
        for settlement in &mut self.settlements {
            let block = blocks.get(&settlement.settlement.id()).copied().flatten();
            settlement.documents_count = Some(block.map(|block| block.documents_count));
            settlement.receipt_missing = Some(block.map(|block| block.receipt_missing));
        }
        self
    }
}

impl TitleDetailData {
    fn with_refund_proofs_missing(mut self, missing: &[Uuid]) -> Self {
        for settlement in &mut self.settlements {
            settlement.refund_proof_required = missing
                .contains(&settlement.settlement.id())
                .then_some(true);
        }
        self
    }

    fn with_can_keep_as_credit(mut self, allowed: &[Uuid]) -> Self {
        for settlement in &mut self.settlements {
            settlement.can_keep_as_credit = allowed
                .contains(&settlement.settlement.id())
                .then_some(true);
        }
        self
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleBody {
    data: TitleDetailData,
}

/// #140 A16.2, A16.6: a forgiven payable ("Perdoado pelo credor") moved into the withheld-taxes or
/// a payroll category. Informational: the update is never refused
#[derive(Debug, Serialize, ToSchema)]
pub struct TitleUpdateWarningData {
    /// `forgiven_moved_to_withheld_tax` or `forgiven_moved_to_payroll`
    code: &'static str,
    /// The title's live `creditor_forgave` amount after the update, in cents
    amount: i64,
    /// The new category
    category_id: Uuid,
    /// The new category's current name
    category_name: String,
    /// The text to show, in pt-BR
    message: String,
}

impl From<TitleUpdateWarning> for TitleUpdateWarningData {
    fn from(warning: TitleUpdateWarning) -> Self {
        Self {
            code: warning.code.as_str(),
            amount: warning.amount,
            category_id: warning.category_id,
            category_name: warning.category_name,
            message: warning.message,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleUpdateData {
    #[serde(flatten)]
    title: TitleDetailData,
    /// Always present, `[]` when none (#140 A16.2)
    warnings: Vec<TitleUpdateWarningData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleUpdateBody {
    data: TitleUpdateData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitlePaymentAccountPixData {
    #[schema(example = "document")]
    key_type: String,
    #[schema(example = "52998224725")]
    key: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitlePaymentAccountBankData {
    #[schema(example = "001")]
    bank_code: String,
    #[schema(example = "1234-5")]
    branch: String,
    #[schema(example = "12345-6")]
    number: String,
    #[schema(example = "checking")]
    kind: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitlePaymentAccountHolderData {
    #[schema(example = "Maria da Silva")]
    name: String,
    #[schema(example = "11144477735")]
    document: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitlePaymentAccountData {
    #[schema(example = "pix")]
    method: String,
    #[schema(required = true)]
    pix: Option<TitlePaymentAccountPixData>,
    #[schema(required = true)]
    bank_account: Option<TitlePaymentAccountBankData>,
    #[schema(required = true)]
    holder: Option<TitlePaymentAccountHolderData>,
    #[schema(required = true, example = "o boleto chega por e-mail")]
    notes: Option<String>,
}

impl From<PartnerPaymentAccount> for TitlePaymentAccountData {
    fn from(account: PartnerPaymentAccount) -> Self {
        Self {
            method: account.method,
            pix: account.pix.map(|pix| TitlePaymentAccountPixData {
                key_type: pix.key_type,
                key: pix.key,
            }),
            bank_account: account
                .bank_account
                .map(|bank| TitlePaymentAccountBankData {
                    bank_code: bank.bank_code,
                    branch: bank.branch,
                    number: bank.number,
                    kind: bank.kind,
                }),
            holder: account.holder.map(|holder| TitlePaymentAccountHolderData {
                name: holder.name,
                document: holder.document,
            }),
            notes: account.notes,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleEncontroData {
    offset_id: Uuid,
    installment_number: i16,
    amount: i64,
    settled_on: NaiveDate,
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true)]
    counterpart: Option<TitleEncontroCounterpartData>,
    #[schema(required = true)]
    reversed: Option<TitleEncontroReversalData>,
    /// The partner's data was erased: a reversal won't keep the typed reason
    partner_purged: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleEncontroCounterpartData {
    title_id: Uuid,
    #[schema(example = "receivable")]
    kind: &'static str,
    /// `null` on a payroll title for who can't see it
    #[schema(required = true)]
    description: Option<String>,
    installment_number: i16,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleEncontroReversalData {
    #[schema(required = true)]
    by_name: Option<String>,
    at: DateTime<Utc>,
    #[schema(required = true)]
    reason: Option<String>,
}

impl From<TitleEncontro> for TitleEncontroData {
    fn from(encontro: TitleEncontro) -> Self {
        Self {
            offset_id: encontro.offset_id,
            installment_number: encontro.installment_number,
            amount: encontro.amount,
            settled_on: encontro.settled_on,
            reason: encontro.reason,
            counterpart: encontro
                .counterpart
                .map(|other| TitleEncontroCounterpartData {
                    title_id: other.title_id,
                    kind: other.kind.as_str(),
                    description: other.description,
                    installment_number: other.installment_number,
                }),
            reversed: encontro.reversed.map(|reversal| TitleEncontroReversalData {
                by_name: reversal.by_name,
                at: reversal.at,
                reason: reversal.reason,
            }),
            partner_purged: encontro.partner_purged,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleWithPaymentAccountData {
    #[serde(flatten)]
    title: TitleDetailData,
    #[schema(required = true)]
    partner_payment_account: Option<TitlePaymentAccountData>,
    #[schema(required = true)]
    shareholder_mark: Option<TitleShareholderMarkData>,
    /// Whether the caller may record an "Encontro de contas" from this title now; the server still
    /// checks
    can_encontro: bool,
    /// Every "Encontro de contas" of the title, live and reversed, oldest first
    encontros: Vec<TitleEncontroData>,
    /// Who created the title; absent on a payroll one for who lacks `payroll:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<TitleAuthorData>)]
    author: Option<TitleAuthorData>,
    /// Only on a broker's payable of a sale contract, for who has `sale:read`: what the buyers of
    /// the contract's sales still owe, in cents
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<i64>)]
    contract_sales_open_amount: Option<i64>,
    /// On a receivable, the customer's credits, from any bill; absent without one
    #[serde(skip_serializing_if = "Vec::is_empty")]
    customer_credits: Vec<TitleCustomerCreditData>,
    /// On a fixation's receivable more than one load shares, one of them undone: whose payment is
    /// reversed is chosen among them (`load_sale_id`); absent otherwise
    #[serde(skip_serializing_if = "Vec::is_empty")]
    payment_loads: Vec<TitlePaymentLoadData>,
    /// What reversals took from the title, the oldest first, each once whatever the installments it
    /// moved; its lines in `settlements` have `reversal`. Absent without one
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reversals: Vec<TitleReversalLineData>,
    /// The payments that were reversed, the first reversed first; absent without one
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reversed_payments: Vec<TitleReversedPaymentData>,
    /// Only on a month's withheld-tax payable with purchases still without the producer's note
    #[serde(skip_serializing_if = "Option::is_none")]
    waiting_for_note: Option<TitleWaitingForNoteData>,
    /// Only on a month's withheld-tax payable: what leaves it is a reversal and its amount stays;
    /// while `false`, it shrinks
    #[serde(skip_serializing_if = "Option::is_none")]
    guide_reversal_active: Option<bool>,
    /// Only on a month's withheld-tax payable: once it has a payment, a new purchase of the month
    /// opens another payable; while `false`, it grows
    #[serde(skip_serializing_if = "Option::is_none")]
    second_guide_active: Option<bool>,
    /// The part of `settled_amount` deducted from a contract's advance, in cents; absent at zero,
    /// or without `contract:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    advance_amount: Option<i64>,
    /// On the open bill of a contract's load, for who has `contract:read`, while the contract has a
    /// balance in advance
    #[serde(skip_serializing_if = "Option::is_none")]
    contract_advance: Option<TitleContractAdvanceData>,
}

/// A reversal of the title, or of a part of it: no payment
#[derive(Debug, Serialize, ToSchema)]
pub struct TitleReversalLineData {
    on: NaiveDate,
    /// Cents
    #[schema(example = 16_300)]
    amount: i64,
    #[schema(example = "Retenção saiu do mês")]
    reason: String,
    /// `null` when the system did it, or when the member is no longer found
    #[schema(required = true, example = "Maria")]
    by_name: Option<String>,
    /// The purchase whose tax left a month's withheld-tax payable; `null` on any other reversal, as
    /// the next two
    #[schema(required = true)]
    purchase_id: Option<Uuid>,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    purchased_on: Option<NaiveDate>,
}

impl TitleReversalLineData {
    fn new(reversal: TitleReversal, labels: &Labels) -> Self {
        let TitleReversal { offset, purchase } = reversal;
        Self {
            on: offset.settled_on(),
            amount: offset.amount(),
            reason: offset.reason().unwrap_or_default().to_string(),
            by_name: offset
                .created_by()
                .and_then(|id| labels.member(id))
                .map(str::to_string),
            purchase_id: purchase.as_ref().map(|purchase| purchase.id),
            purchased_on: purchase.as_ref().map(|purchase| purchase.purchased_on),
            product_name: purchase.and_then(|purchase| purchase.product_name),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleWaitingForNoteData {
    #[schema(example = 3)]
    purchases_count: i64,
    /// Cents of tax withheld from them
    #[schema(example = 58_680)]
    amount: i64,
}

impl From<WaitingGuide> for TitleWaitingForNoteData {
    fn from(guide: WaitingGuide) -> Self {
        Self {
            purchases_count: guide.purchase_ids.len() as i64,
            amount: guide.amount,
        }
    }
}

/// A payment that was reversed: the installment owes it again
#[derive(Debug, Serialize, ToSchema)]
pub struct TitleReversedPaymentData {
    id: Uuid,
    #[schema(example = 1)]
    installment_number: i16,
    /// `null` when it was paid with another company's account
    #[schema(required = true, example = "Caixa")]
    account_name: Option<String>,
    /// Cents that had left or entered the account
    #[schema(example = 1000000)]
    net: i64,
    settled_on: NaiveDate,
    reversed_at: DateTime<Utc>,
    /// `null` without `change_record:read`, and when nobody said
    #[schema(required = true)]
    reason: Option<String>,
    /// Who reversed it stated that it was typed by mistake: no money had left or entered
    no_money_moved: bool,
}

/// A load a fixation's receivable charges
#[derive(Debug, Serialize, ToSchema)]
pub struct TitlePaymentLoadData {
    sale_id: Uuid,
    sold_on: NaiveDate,
    /// Grams of it priced by the fixation
    #[schema(example = 30000000)]
    quantity: i64,
    /// Cents of it in the receivable
    #[schema(example = 6000000)]
    value: i64,
    /// Its exit was reversed: it leaves the contract once its payments are reversed
    undone: bool,
}

impl From<PaymentLoad> for TitlePaymentLoadData {
    fn from(load: PaymentLoad) -> Self {
        Self {
            sale_id: load.sale_id,
            sold_on: load.sold_on,
            quantity: load.quantity,
            value: load.value,
            undone: load.undone,
        }
    }
}

/// Money of a reversed payment the customer left as a credit
#[derive(Debug, Serialize, ToSchema)]
pub struct TitleCustomerCreditData {
    id: Uuid,
    amount: i64,
    /// What is left of it, after what was used and returned
    balance: i64,
    /// The reversed payment it came from: the proof of a return is attached to it
    #[schema(required = true)]
    settlement_id: Option<Uuid>,
    /// The bill it had paid
    title_id: Uuid,
    title_description: String,
    /// The day the money came in
    settled_on: NaiveDate,
    /// `null` without `change_record:read`, as `created_by_name`
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true)]
    created_by_name: Option<String>,
    created_at: DateTime<Utc>,
    /// Whether the caller may use it on this bill now; the server still checks
    can_use: bool,
    /// Whether the caller may give it back now; the server still checks
    can_return: bool,
    /// What was used and returned of it, oldest first, undone ones included; the returns only with
    /// `transaction:read`
    moves: Vec<TitleCustomerCreditMoveData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleCustomerCreditMoveData {
    id: Uuid,
    /// `use`, on a bill, or `return`, of the money
    #[schema(example = "use")]
    kind: &'static str,
    amount: i64,
    moved_on: NaiveDate,
    /// The bill it paid; `null` of a return
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true)]
    title_description: Option<String>,
    /// The proof of a return
    document_ids: Vec<Uuid>,
    #[schema(required = true)]
    created_by_name: Option<String>,
    #[schema(required = true)]
    undone: Option<TitleCustomerCreditUndoneData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleCustomerCreditUndoneData {
    at: DateTime<Utc>,
    #[schema(required = true)]
    by_name: Option<String>,
    #[schema(required = true)]
    reason: Option<String>,
}

impl From<NamedPartnerCredit> for TitleCustomerCreditData {
    fn from(named: NamedPartnerCredit) -> Self {
        let line = named.line;
        let name = |id: &Uuid| named.names.get(id).cloned();
        Self {
            id: line.credit.id,
            amount: line.credit.amount,
            balance: line.balance(),
            settlement_id: line.credit.settlement_id,
            title_id: line.title_id,
            title_description: line.title_description,
            settled_on: line.settled_on,
            reason: line.reason,
            created_by_name: name(&line.credit.created_by),
            created_at: line.credit.created_at,
            can_use: named.can_use,
            can_return: named.can_return,
            moves: line
                .moves
                .into_iter()
                .filter(|used| {
                    named.sees_returns
                        || !matches!(used.entry.target, CreditMoveTarget::Return { .. })
                })
                .map(|used| {
                    let document_ids = used.entry.document_ids().to_vec();
                    let (title_id, title_description) = used.title.unzip();
                    TitleCustomerCreditMoveData {
                        id: used.entry.id,
                        kind: match used.entry.target {
                            CreditMoveTarget::Use { .. } => "use",
                            CreditMoveTarget::Return { .. } => "return",
                        },
                        amount: used.entry.amount,
                        moved_on: used.entry.moved_on,
                        title_id,
                        title_description,
                        document_ids,
                        created_by_name: name(&used.entry.created_by),
                        undone: used
                            .entry
                            .undone
                            .map(|undone| TitleCustomerCreditUndoneData {
                                at: undone.at,
                                by_name: name(&undone.by),
                                reason: undone.reason,
                            }),
                    }
                })
                .collect(),
        }
    }
}

/// "Pago em nome do sócio" (ADR 0042 D8.4): the title's live mark, for an owner or a caller with
/// `shareholder_account:read`; `null` otherwise.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = TitleShareholderMark)]
pub struct TitleShareholderMarkData {
    id: Uuid,
    partner_id: Uuid,
    #[schema(required = true, example = "Magno Antônio Moreira Lemos")]
    partner_name: Option<String>,
    marked_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = TitleAuthor)]
pub struct TitleAuthorData {
    /// `user`, `assistant`, `integration`, or `unknown` (written before this, or by the system)
    #[schema(example = "assistant")]
    kind: &'static str,
    /// The member, or who asked the assistant; `null` when not a current member of this company,
    /// or for the other kinds
    #[schema(required = true, example = "João")]
    name: Option<String>,
}

impl From<NamedAuthor> for TitleAuthorData {
    fn from(named: NamedAuthor) -> Self {
        Self {
            kind: match named.author {
                Some(TitleAuthor::User(_)) => "user",
                Some(TitleAuthor::Assistant(_)) => "assistant",
                Some(TitleAuthor::Integration) => "integration",
                None => "unknown",
            },
            name: named.name,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleWithPaymentAccountBody {
    data: TitleWithPaymentAccountData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleTotalsData {
    #[schema(example = 2_500_000)]
    open_amount: i64,
    #[schema(example = 1_000_000)]
    overdue_amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleListMeta {
    page: u32,
    per_page: u32,
    total: i64,
    totals: TitleTotalsData,
}

impl TitleListMeta {
    pub(super) fn new(meta: &PageMeta, totals: TitleTotals) -> Self {
        Self {
            page: meta.page,
            per_page: meta.per_page,
            total: meta.total,
            totals: TitleTotalsData {
                open_amount: totals.open_amount,
                overdue_amount: totals.overdue_amount,
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleListBody {
    data: Vec<TitleData>,
    meta: TitleListMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RemovedTitleBody {
    data: TitleData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TitleListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "payable")]
    kind: Option<String>,
    partner_id: Option<Uuid>,
    category_id: Option<Uuid>,
    #[param(example = "open")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    #[param(example = "purchase")]
    origin: Option<String>,
    origin_id: Option<Uuid>,
    planting_id: Option<Uuid>,
    machine_id: Option<Uuid>,
    /// `with`: every active payment has a receipt; `without`: some has none (a title without payments: neither)
    #[param(example = "without")]
    receipt: Option<String>,
    /// `with` or `without` a nota fiscal (attached, issued for the sale, or imported)
    #[param(example = "without")]
    invoice: Option<String>,
    /// `true`: a receipt's amount differs from its active payments
    mismatch: Option<bool>,
    /// `false` leaves payroll accounts out
    payroll: Option<bool>,
    /// Searches the description, case-insensitively
    #[param(example = "energia")]
    q: Option<String>,
    /// `true`: only the titles with a live "Não cobrado" or "Perdoado pelo credor" (#140)
    not_charged: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/titles",
    operation_id = "finance_title_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per title, sent again with every retry of the same request. For 7 days, the same key and body answer the title the first request saved, and save nothing")),
    request_body = RegisterTitleBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the title the first request saved, as it is now, with `settlements` and `not_charged` always empty, and its amounts as if nothing was settled for a caller without `title:read`; nothing is saved", body = TitleBody),
        (status = 201, description = "The manual title, its installments numbered by due date", body = TitleBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The partner (when sent), the category, the plantio (`planting_id`, removed or of another company), the machine (`machine_id`), or the purchase request (`purchase_request_id`) doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The category was removed at the same time, or another expense of the same purchase request is being registered (`conflict`); a live title of the same kind, partner, total and first due date exists and `confirm_duplicate` was not sent (`possible_duplicate_title`, with `duplicates`; never without a partner), and nothing is saved", body = ErrorBody),
        (status = 422, description = "An income category on a payable or an expense one on a receivable (`category_kind_mismatch`), a purchase request not bought yet (`purchase_request_not_bought`), changed since the version sent (`purchase_request_changed`), or that already has an expense (`purchase_request_has_expense`), or invalid data (`invalid`, with `field`), such as a plantio (`planting_id`), a machine (`machine_id`) or a purchase request (`purchase_request_id`) on a receivable, an inactive machine or a missing partner (`partner_id`; `partner_id` is optional only on a manual payable); the `Idempotency-Key` already saved a title with another body (`idempotency_key_reused`), or that title was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterTitleBody>,
) -> Result<(StatusCode, Json<TitleBody>), UseCaseError> {
    let response = RegisterTitleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            RegisterTitleRequest {
                kind: body.kind,
                partner_id: body.partner_id,
                description: body.description,
                category_id: body.category_id,
                installments: inputs(body.installments),
                planting_id: body.planting_id,
                machine_id: body.machine_id,
                retry,
                purchase_request_id: body.purchase_request_id,
                purchase_request_version: body.purchase_request_version,
                confirm_duplicate: body.confirm_duplicate,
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
        Json(TitleBody {
            data: TitleDetailData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/titles",
    operation_id = "finance_title_list",
    tag = "finance",
    description = "The titles only. What the company owes, credit cards' bills included, is `GET /payables` (`finance_payable_list`).",
    security(("session" = []), ("integration_key" = [])),
    params(TitleListQuery),
    responses(
        (status = 200, description = "The company's titles not removed, by the next open due date (settled ones last), then latest first. `status`: `open` (anything left to settle, partial and overdue included), `overdue`, `settled`, `not_charged` (closed only by \"Não cobrar\", never in `settled`), or `reversed` (\"Estornado\": closed only by a reversal); `not_charged=true` keeps the titles with a live \"Não cobrar\"; `from` and `to` keep the titles with an installment due in the period; `origin` is `manual`, `purchase`, `sale` (with the receivables of its allocations), `sale_allocation`, `fixation`, `withdrawal`, `freight`, `input_purchase`, `brokerage`, `monthly_withholding`, or another origin a title answers. `origin_id` matches the title's own: a sale's id finds its `sale` receivable, not those of its allocations (read them on the sale's `allocations`). `origin_sale_id` is the sale of a `sale_allocation` title. `meta.totals` sums what is left to settle in the whole filtered set, and the overdue part of it", body = TitleListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, kind, status, origin, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TitleListQuery>,
) -> Result<Json<TitleListBody>, UseCaseError> {
    let response = ListTitlesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListTitlesRequest {
                page: query.page,
                per_page: query.per_page,
                kind: query.kind,
                partner_id: query.partner_id,
                category_id: query.category_id,
                status: query.status,
                from: query.from,
                to: query.to,
                origin: query.origin,
                origin_id: query.origin_id,
                planting_id: query.planting_id,
                machine_id: query.machine_id,
                receipt: query.receipt,
                invoice: query.invoice,
                mismatch: query.mismatch,
                payroll: query.payroll,
                q: query.q,
                not_charged: query.not_charged,
            },
        )
        .await?;
    Ok(Json(TitleListBody {
        data: response
            .data
            .iter()
            .map(|title| {
                TitleData::new(title, &response.labels)
                    .with_documents(response.documents.get(&title.id()))
            })
            .collect(),
        meta: TitleListMeta::new(&response.meta, response.totals),
    }))
}

#[utoipa::path(
    get,
    path = "/titles/{id}",
    operation_id = "finance_title_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The title's id")),
    responses(
        (status = 200, description = "The title, with its installments and its settlements not removed, and `partner_payment_account`: on a payable, the partner's primary payment account, `null` when he has none or when the caller lacks `partner_payment_account:read`; always `null` on a receivable; and `shareholder_mark`: the live \"Pago em nome do sócio\" mark, `null` when there is none or the caller is neither an owner nor holds `shareholder_account:read`", body = TitleWithPaymentAccountBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    owners: Owners,
    switch: Switch,
    one_side: OneSide,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TitleWithPaymentAccountBody>, UseCaseError> {
    let response = GetTitleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetTitleRequest { id })
        .await?;
    let (can_not_charge_pair, can_settle_both_sides, one_side) = match owners {
        Some(Extension(OwnerDirectoryHandle(owners))) => {
            let (repositories, title) = (&finance.repositories, &response.data.title);
            (
                can_not_charge_pair(repositories, owners.as_ref(), &actor, title).await?,
                payment_on(switch)
                    && can_settle_both_sides(repositories, owners.as_ref(), &actor, title).await?,
                if one_side_refused(one_side) {
                    one_side_payment(repositories, owners.as_ref(), &actor, title, None).await?
                } else {
                    None
                },
            )
        }
        None => (false, false, None),
    };
    let is_guide = matches!(
        response.data.title.origin(),
        TitleOrigin::MonthlyWithholding(_)
    );
    Ok(Json(TitleWithPaymentAccountBody {
        data: TitleWithPaymentAccountData {
            title: TitleDetailData::new(&response.data, &response.labels)
                .with_documents(response.documents.as_ref(), &response.settlement_documents)
                .with_refund_proofs_missing(&response.refund_proofs_missing)
                .with_can_keep_as_credit(&response.can_keep_as_credit)
                .with_can_not_charge(response.can_not_charge)
                .with_can_not_charge_pair(can_not_charge_pair)
                .with_can_settle_both_sides(can_settle_both_sides)
                .with_one_side_settlement(one_side),
            contract_sales_open_amount: response.contract_sales_open_amount,
            advance_amount: Some(response.labels.advance_share(response.data.title.id()))
                .filter(|amount| *amount > 0),
            contract_advance: response
                .contract_advance
                .as_ref()
                .map(TitleContractAdvanceData::from),
            customer_credits: response
                .customer_credits
                .into_iter()
                .map(TitleCustomerCreditData::from)
                .collect(),
            payment_loads: response
                .payment_loads
                .into_iter()
                .map(TitlePaymentLoadData::from)
                .collect(),
            reversals: response
                .reversals
                .into_iter()
                .map(|reversal| TitleReversalLineData::new(reversal, &response.labels))
                .collect(),
            reversed_payments: response
                .reversed_payments
                .iter()
                .filter_map(|settlement| {
                    Some(TitleReversedPaymentData {
                        id: settlement.id(),
                        installment_number: settlement.installment_number(),
                        account_name: settlement
                            .account_id()
                            .and_then(|id| response.labels.account(id))
                            .map(str::to_string),
                        net: settlement.net(),
                        settled_on: settlement.settled_on(),
                        reversed_at: settlement.deleted_at()?,
                        reason: settlement
                            .reversal_reason()
                            .filter(|_| response.reads_reasons)
                            .map(str::to_string),
                        no_money_moved: settlement.no_money_moved(),
                    })
                })
                .collect(),
            partner_payment_account: response
                .partner_payment_account
                .map(TitlePaymentAccountData::from),
            shareholder_mark: response
                .shareholder_mark
                .map(|named| TitleShareholderMarkData {
                    id: named.mark.id(),
                    partner_id: named.mark.partner_id(),
                    partner_name: named.partner_name,
                    marked_at: named.mark.marked_at(),
                }),
            author: response.author.map(TitleAuthorData::from),
            waiting_for_note: response.waiting_for_note.map(TitleWaitingForNoteData::from),
            guide_reversal_active: is_guide.then_some(GUIDE_REVERSAL_ACTIVE),
            second_guide_active: is_guide.then_some(SECOND_GUIDE_ACTIVE),
            can_encontro: response.can_encontro,
            encontros: response
                .encontros
                .into_iter()
                .map(TitleEncontroData::from)
                .collect(),
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/titles/{id}",
    operation_id = "finance_title_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The title's id")),
    request_body(
        content = UpdateTitleBody,
        description = "Only the fields that change: the description, the category, a manual payable's plantio (`planting_id`, `null` clears it) or machine (`machine_id`, the same), a manual payable's payee (`partner_id`; `null` clears it, and a change replaces it, only while the title has no settlements; any other title keeps its partner), and the whole list of installments (only while none has a settlement; a generated title keeps its total; a broker's payable keeps its installments, whose date comes from the contract's brokerage). `version`, when sent, must be the title's current one"
    ),
    responses(
        (status = 200, description = "The title with the changes, and `warnings` (always present, `[]` when none): a payable with a live \"Perdoado pelo credor\" moved into the withheld-taxes category (`forgiven_moved_to_withheld_tax`) or from a non-payroll into a payroll category (`forgiven_moved_to_payroll`), with the live forgiven `amount`, the new category and the `message` to show; the move is never refused (#140 A16.2, A16.6)", body = TitleUpdateBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title, category, plantio (removed or of another company), machine, or partner (when sent) in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since `version`, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Installments with a settlement (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), a generated title's total (`title_total_fixed`), the category of an inter-company title (`title_category_fixed`), a category of the other kind (`category_kind_mismatch`), or invalid data (`invalid`, with `field`), such as other installments for a broker's payable (`installments`) or a plantio or machine on a title that isn't a manual payable (`planting_id`, `machine_id`), an inactive machine (`machine_id`), or a partner change on a title that isn't a manual payable (`partner_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateTitleBody>,
) -> Result<Json<TitleUpdateBody>, UseCaseError> {
    let response = UpdateTitleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdateTitleRequest {
                id,
                version: body.version,
                description: body.description,
                category_id: body.category_id,
                installments: body.installments.map(inputs),
                planting_id: body.planting_id,
                machine_id: body.machine_id,
                partner_id: body.partner_id,
            },
        )
        .await?;
    Ok(Json(TitleUpdateBody {
        data: TitleUpdateData {
            title: TitleDetailData::new(&response.data, &response.labels),
            warnings: response.warnings.into_iter().map(Into::into).collect(),
        },
    }))
}

#[utoipa::path(
    delete,
    path = "/titles/{id}",
    operation_id = "finance_title_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The title's id")),
    responses(
        (status = 200, description = "The title, removed; the names are null", body = RemovedTitleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A title generated by an operation (`title_generated`), one with settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), or one marked to be paid back to who paid it (`title_marked_for_reimbursement`, with the person's name only for who reads partners)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<RemovedTitleBody>, UseCaseError> {
    let response = RemoveTitleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, RemoveTitleRequest { id })
        .await?;
    Ok(Json(RemovedTitleBody {
        data: TitleData::new(&response.data, &Labels::default()),
    }))
}

#[utoipa::path(
    post,
    path = "/titles/{id}/purge",
    operation_id = "finance_title_purge",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The title's id, removed or not")),
    responses(
        (status = 200, description = "The title as it was before it was erased; the names are null", body = RemovedTitleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A settlement was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A generated title (`title_generated`), one with settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), one marked to be paid back to who paid it (`title_marked_for_reimbursement`), one with a shareholder mark (`title_has_shareholder_mark`), one with a settlement, live or reversed, of a non-barter offset (`title_has_offset_history`), or a payroll one ever paid with a credit card (`title_has_card_history`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<RemovedTitleBody>, UseCaseError> {
    let response = PurgeTitleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, PurgeTitleRequest { id })
        .await?;
    Ok(Json(RemovedTitleBody {
        data: TitleData::new(&response.data, &Labels::default()),
    }))
}

#[cfg(test)]
mod undone_bill_tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::load_labels;
    use crate::application::usecases::title::label_ids;
    use crate::application::usecases::undone_bill_tests::undone_bill;

    #[tokio::test]
    async fn the_bill_of_an_undone_operation_shows_what_was_paid_and_nothing_left_to_pay() {
        let kit = Kit::new();
        let bill = undone_bill(&kit);
        let mut shown = Vec::new();
        for undone_left_zero in [false, true] {
            kit.store
                .seed(|state| state.undone_left_zero = undone_left_zero);
            let ids = label_ids(std::iter::once(&bill), &[]);
            let labels = load_labels(&kit.repositories, &kit.ports, kit.company_id, ids)
                .await
                .unwrap();
            shown.push(TitleData::new(&bill, &labels));
        }

        let [today, on] = shown.as_slice() else {
            panic!("two answers");
        };
        assert_eq!(
            (today.open_amount, today.no_longer_owed_amount),
            (600, None)
        );
        assert!(today.overdue && today.next_due_on.is_some());
        assert_eq!((on.open_amount, on.no_longer_owed_amount), (0, Some(600)));
        assert_eq!((on.amount, on.settled_amount), (1_000, 400));
        assert_eq!(on.installments[0].open, 0);
        assert!(!on.overdue && !on.installments[0].overdue && on.next_due_on.is_none());
    }
}

#[cfg(test)]
mod customer_credit_tests {
    use std::collections::HashMap;

    use super::*;
    use crate::application::repositories::traits::settlement_repository::{
        CreditMoveLine, PartnerCreditLine,
    };
    use crate::enterprise::entities::partner_credit::{PartnerCredit, PartnerCreditMove};

    fn shown(sees_returns: bool) -> TitleCustomerCreditData {
        let (company_id, credit_id, by) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let day = NaiveDate::from_ymd_opt(2026, 4, 20).unwrap();
        let entry = |target, amount| CreditMoveLine {
            entry: PartnerCreditMove {
                id: Uuid::now_v7(),
                company_id,
                credit_id,
                target,
                amount,
                moved_on: day,
                created_by: by,
                created_at: shared_kernel::now(),
                undone: None,
            },
            title: None,
        };
        let used = CreditMoveTarget::Use {
            offset_id: Uuid::now_v7(),
        };
        let returned = CreditMoveTarget::Return {
            transaction_id: Uuid::now_v7(),
            document_ids: vec![Uuid::now_v7()],
        };
        TitleCustomerCreditData::from(NamedPartnerCredit {
            line: PartnerCreditLine {
                credit: PartnerCredit {
                    id: credit_id,
                    company_id,
                    partner_id: Uuid::now_v7(),
                    settlement_id: Some(Uuid::now_v7()),
                    amount: 1_000,
                    created_by: by,
                    created_at: shared_kernel::now(),
                },
                title_id: Uuid::now_v7(),
                title_description: "Venda de milho".to_string(),
                settled_on: day,
                reason: None,
                moves: vec![entry(used, 300), entry(returned, 200)],
            },
            names: HashMap::new(),
            can_use: false,
            can_return: false,
            sees_returns,
        })
    }

    #[test]
    fn a_return_is_shown_only_to_who_reads_transactions_and_the_balance_counts_it() {
        let (all, without) = (shown(true), shown(false));

        let kinds: Vec<&str> = all.moves.iter().map(|used| used.kind).collect();
        assert_eq!(kinds, ["use", "return"]);
        assert_eq!(all.moves[1].document_ids.len(), 1);
        let kinds: Vec<&str> = without.moves.iter().map(|used| used.kind).collect();
        assert_eq!(kinds, ["use"]);
        assert_eq!((all.balance, without.balance), (500, 500));
    }
}
