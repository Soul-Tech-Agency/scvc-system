use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::Attempt;
use shared_kernel::{PeriodScope, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::bank_statement_repository::NewMatch;
use crate::application::repositories::traits::credit_card_repository::CreditChanges;
use crate::application::repositories::traits::document_repository::RefundFile;
use crate::application::repositories::traits::paid_by_other_repository::PaidByOtherChanges;
use crate::application::repositories::traits::service_contract_repository::ServiceChanges;
use crate::application::repositories::traits::shareholder_repository::ShareholderChanges;
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::bank_statement::BankStatement;
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::broker_debit::BrokerDebitEvent;
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::commission::CommissionMark;
use crate::enterprise::entities::commission_reversal::{BrokerDebitProposal, CommissionReversal};
use crate::enterprise::entities::company_withdrawal::CompanyWithdrawal;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_advance::{ContractAdvance, ContractAdvanceMove};
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::freight::Freight;
use crate::enterprise::entities::harvest_closing::HarvestClosing;
use crate::enterprise::entities::input_delivery::{InputPurchaseClosing, InputReceipt, InputUndo};
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::intercompany_payment::IntercompanyPayment;
use crate::enterprise::entities::intercompany_refund::IntercompanyRefund;
use crate::enterprise::entities::intercompany_settlement::IntercompanySettlement;
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::partner_contract::Stamp;
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;
use crate::enterprise::entities::partner_credit::{PartnerCredit, PartnerCreditMove};
use crate::enterprise::entities::producer_withholding::ProducerWithholding;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::quality_standard::{ContractQuality, QualityStandard};
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::sharing_link::SharingLink;
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::entities::withholding_notice::WithholdingNotice;
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodTouch};
use crate::enterprise::value_objects::producer_grain::ProducerGrain;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthPayable {
    pub description: String,
    pub category_id: uuid::Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthlyWithholdingChange {
    /// Whose amount enters or leaves the month.
    pub purchase_id: Uuid,
    pub month: MonthlyWithholding,
    pub delta: i64,
    pub payable: Option<MonthPayable>,
    /// How a negative `delta` leaves its guide; without it the guide shrinks in place.
    pub exit: Option<GuideExit>,
}

/// What leaves a guide by a reversal, whose amount stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideExit {
    pub guide_id: Uuid,
    pub offset: Offset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored<T> {
    New(T),
    Changed(T),
}

impl<T> Stored<T> {
    pub fn entity(&self) -> &T {
        match self {
            Stored::New(entity) | Stored::Changed(entity) => entity,
        }
    }
}

/// A use of an account offered to the paying company (ADR 0025 Decision 3): the commit locks the
/// link, then the offer, `FOR SHARE` at its top and refuses (conflict `OFFER_GONE`) when either is
/// no longer live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfferUse {
    pub link_id: Uuid,
    pub offer_id: Uuid,
    pub offered_to_company_id: Uuid,
}

/// The conflict a commit answers when the offer or its link stopped being live before it.
pub const OFFER_GONE: &str = "finance.account_offers.gone";
/// The conflict a payment's reversal answers when, under its lock, a refund of it stands.
pub const PAYMENT_REFUNDED: &str = "finance.intercompany_payments.refunded";
/// The conflict a refund's reversal answers when, under its payment's lock, it is reversed.
pub const INTERCOMPANY_REFUND_GONE: &str = "finance.intercompany_refunds.gone";
/// The conflict a reversal's commit answers when the payment row, locked, is already reversed.
pub const PAYMENT_GONE: &str = "finance.intercompany_payments.gone";
/// The conflict a commit answers when the settlement between two companies, locked, is already
/// reversed or lost a side.
pub const INTERCOMPANY_SETTLEMENT_GONE: &str = "finance.intercompany_settlements.gone";
/// The conflict a reversal's commit answers when an inter-company title, locked, has a live
/// settlement.
pub const PAYMENT_SETTLED: &str = "finance.intercompany_payments.settled";

/// The conflict a commit returns when the salary month it was decided on changed before the
/// unit of work took the month's lock (ADR 0015 Delta A.1). Not an HTTP code: the use case reads
/// and decides again.
pub const SALARY_MONTH_CHANGED: &str = "finance.salary_month_changed";

/// ADR 0048 D3.4: a single title's purge refused under the title lock because one of its
/// settlements, live or reversed, belongs to a non-barter offset.
pub const TITLE_HAS_OFFSET_HISTORY: &str = "finance.title_has_offset_history";

/// ADR 0053 D5: a payroll title's purge refused under the title lock because a card's bill had a
/// purchase of it, reversed or not: the purchase is what keeps the bill's lines and documents
/// restricted.
pub const TITLE_HAS_CARD_HISTORY: &str = "finance.title_has_card_history";

/// The conflict a commit answers when, under the lock of the purchase request a new expense names,
/// another live expense already names it.
pub const PURCHASE_REQUEST_HAS_EXPENSE: &str = "finance.purchase_request_has_expense";

/// The conflict a commit answers when, under the harvest's lock, a new purchase names a harvest
/// with a closing in force.
pub const HARVEST_CLOSED: &str = "finance.harvest_closed";

/// The conflict a commit answers when, under the lock of one producer's grain, another purchase of
/// it was saved after the use case read them. Not an HTTP code: the use case decides again.
pub const PRODUCER_GRAIN_CHANGED: &str = "finance.producer_grain_changed";

/// The conflicts a commit with a `statement_match` answers when, under the statement's lock, the
/// line is no longer in it, or another match took the line.
pub const STATEMENT_LINE_GONE: &str = "finance.statement_line_gone";
pub const STATEMENT_LINE_MATCHED: &str = "finance.statement_line_matched";

/// ADR 0045 D3: inside the unit of work, a refused period travels as this conflict, followed by
/// the trigger's detail (`:account:<account id>:<yyyy-mm>` or `:month:<yyyy-mm>`). `commit` turns
/// it into `RepositoryError::PeriodClosed` before answering.
pub const PERIOD_CLOSED: &str = "finance.period_closed";

pub fn period_closed_conflict(closed: ClosedPeriod) -> RepositoryError {
    RepositoryError::Conflict(match closed {
        ClosedPeriod::Account { account_id, month } => {
            format!(
                "{PERIOD_CLOSED}:account:{account_id}:{}",
                month.format("%Y-%m")
            )
        }
        ClosedPeriod::Month { month } => format!("{PERIOD_CLOSED}:month:{}", month.format("%Y-%m")),
    })
}

fn month_of(text: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(&format!("{text}-01"), "%Y-%m-%d").ok()
}

/// The refused period of a commit's error: the internal conflict or the answered refusal.
pub fn closed_period_of(error: &RepositoryError) -> Option<ClosedPeriod> {
    match error {
        RepositoryError::Conflict(code) => {
            let detail = code.strip_prefix(PERIOD_CLOSED)?.strip_prefix(':')?;
            if let Some(month) = detail.strip_prefix("month:") {
                return Some(ClosedPeriod::Month {
                    month: month_of(month)?,
                });
            }
            let (account_id, month) = detail.strip_prefix("account:")?.rsplit_once(':')?;
            Some(ClosedPeriod::Account {
                account_id: account_id.parse().ok()?,
                month: month_of(month)?,
            })
        }
        RepositoryError::PeriodClosed {
            scope: PeriodScope::Account,
            month,
            account_id: Some(account_id),
            ..
        } => Some(ClosedPeriod::Account {
            account_id: *account_id,
            month: *month,
        }),
        RepositoryError::PeriodClosed { month, .. } => Some(ClosedPeriod::Month { month: *month }),
        RepositoryError::Unexpected(_) => None,
    }
}

/// ADR 0053 D2: another account or card of the company took the name before this commit.
pub const ACCOUNT_NAME_IN_USE: &str = "finance.account_name_in_use";
/// ADR 0053 D2: a card not removed debits the account being removed or changed to another kind.
pub const ACCOUNT_HAS_CARD: &str = "finance.account_has_card";
/// ADR 0053 D3: the payment's card was removed before this commit.
pub const CARD_GONE: &str = "finance.cards.gone";
/// ADR 0053 D3: the payment's card debits another account since the use case read it.
pub const CARD_ACCOUNT_CHANGED: &str = "finance.cards.account_changed";
/// ADR 0053 D2: the bank account of the card being written is gone or no longer a bank's.
pub const CARD_ACCOUNT_GONE: &str = "finance.cards.account_gone";

/// ADR 0053 D3: the card a payment's transaction is marked with, or `None` to clear the mark. The
/// mark keeps the account it was made for, which is the transaction's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardMark {
    pub transaction_id: Uuid,
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub card_id: Option<Uuid>,
}

/// What a use case that creates a Salário payment, or takes an advance off one, saw of that employee's reference month. The
/// unit of work takes the month's advisory lock first, re-reads these facts and refuses the commit
/// with `SALARY_MONTH_CHANGED` if they differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryMonthGuard {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub reference_month: chrono::NaiveDate,
    /// `(id, version)` of the registered `scheduled_salary` Salário payments, ordered by id.
    pub scheduled: Vec<(Uuid, i64)>,
    /// `(id, version)` of the registered advances, ordered by id.
    pub advances: Vec<(Uuid, i64)>,
    pub manual_registered: bool,
}

impl SalaryMonthGuard {
    /// From the registered Salário payments and advances of the month.
    pub fn new(
        company_id: Uuid,
        employee_id: Uuid,
        reference_month: chrono::NaiveDate,
        registered: &[EmployeePayment],
    ) -> Self {
        let versions = |wanted: fn(&EmployeePayment) -> bool| {
            let mut found: Vec<(Uuid, i64)> = registered
                .iter()
                .filter(|payment| wanted(payment))
                .map(|payment| (payment.id(), payment.version()))
                .collect();
            found.sort();
            found
        };
        Self {
            company_id,
            employee_id,
            reference_month,
            scheduled: versions(EmployeePayment::is_scheduled_salary),
            advances: versions(|payment| payment.kind() == EmployeePaymentKind::Advance),
            manual_registered: registered.iter().any(|payment| {
                payment.kind() == EmployeePaymentKind::Salary && !payment.is_scheduled_salary()
            }),
        }
    }
}

pub fn launches_salary(changes: &Changes) -> bool {
    changes
        .employee_payments
        .iter()
        .any(|change| matches!(change, Stored::New(payment) if payment.is_scheduled_salary()))
}

/// The employee's repeating lines a decision was made on. The unit of work takes their lock before
/// the salary month's and refuses the commit with `SALARY_MONTH_CHANGED` when they are no longer
/// at `version` (`None`: the employee had none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatingLinesGuard {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub version: Option<i64>,
    pub change: Option<RepeatingLinesChange>,
}

/// What each salary takes from the advances that go on (#183), decided on every registered Salário
/// and advance of the employee. The unit of work takes the employee's lock, the one of the repeating
/// lines, before the salary month's and refuses the commit with `SALARY_MONTH_CHANGED` when they, or
/// the bills of the automatic ones, are no longer these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceCarryChange {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    /// `(id, version)`, ordered by id.
    pub payments: Vec<(Uuid, i64)>,
    /// `(id, version)` of the live bills of the automatic salaries, ordered by id.
    pub titles: Vec<(Uuid, i64)>,
    /// By salary, every `(advance, amount)` it takes from advances of other months.
    pub parts: Vec<(Uuid, Vec<(Uuid, i64)>)>,
}

/// The new repeating lines. A salary launched meanwhile from `first_month` on, not in `launched`,
/// refuses the commit too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatingLinesChange {
    pub lines: RepeatingSalaryLines,
    pub first_month: chrono::NaiveDate,
    /// The registered automatic salaries seen, ordered by id.
    pub launched: Vec<Uuid>,
}

/// A tax whose due day or adjustment changed, with the months and the live month payables its
/// update read and recalculated from. The unit of work checks them under the tax's row lock: a
/// month or a month payable of that tax committed meanwhile, still on the old rule, makes the
/// commit a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecalculatedTax {
    pub company_id: Uuid,
    pub tax_id: Uuid,
    pub month_ids: Vec<Uuid>,
    pub title_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsettledTitles {
    pub company_id: Uuid,
    pub title_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsChange {
    pub before: Settings,
    pub after: Settings,
}

/// Sets or, with no stamp, takes back the tolerated difference of a contract.
#[derive(Debug, Clone, Copy)]
pub struct ContractTolerance {
    pub company_id: Uuid,
    pub contract_id: Uuid,
    /// Who and when, with the difference accepted.
    pub tolerated: Option<(Stamp, i64)>,
}

#[derive(Debug, Clone, Copy)]
pub struct TolerancePercent {
    pub company_id: Uuid,
    pub contract_id: Uuid,
    pub hundredths: Option<i32>,
}

/// A closed contract opened again; `contract` already is as it stays.
#[derive(Debug, Clone)]
pub struct ContractReopening {
    pub contract: Contract,
    pub by: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub enum ContractMark {
    /// Nobody in `by` when an integration key removed it.
    Removed {
        by: Option<Uuid>,
        reason: String,
    },
    RemovalSeen,
    /// Grams above the contract, or outside its period, that someone already saw.
    OverSeen(i64),
    OutsideSeen(i64),
}

#[derive(Debug, Clone)]
pub struct ContractNoticeMark {
    pub company_id: Uuid,
    pub contract_id: Uuid,
    pub mark: ContractMark,
}

/// A receipt undone by the system, refused as a conflict when it already was.
#[derive(Debug, Clone)]
pub struct UndoneReceipt {
    pub company_id: Uuid,
    pub input_purchase_id: Uuid,
    pub id: Uuid,
    pub reason: &'static str,
}

/// A receipt of a purchase that waits, just saved.
#[derive(Debug, Clone)]
pub struct NewInputReceipt {
    pub company_id: Uuid,
    pub input_purchase_id: Uuid,
    pub receipt: InputReceipt,
}

/// What is missing of a purchase that waits, closed or reopened.
#[derive(Debug, Clone)]
pub enum InputRestChange {
    Closed {
        company_id: Uuid,
        input_purchase_id: Uuid,
        closings: Vec<InputPurchaseClosing>,
    },
    Reopened {
        company_id: Uuid,
        input_purchase_id: Uuid,
        closing_id: Uuid,
        reopened: InputUndo,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Changes {
    /// The request's `Idempotency-Key` and the record it saves: claimed first, before any lock.
    pub idempotency: Option<(Attempt, Uuid)>,
    /// ADR 0045 D3: the months this commit touches besides its transaction rows, whose old and
    /// new months the unit of work adds itself. Locked first (step -1) and checked under the lock.
    pub periods: Vec<PeriodTouch>,
    /// ADR 0025: written first in the commit (link, then offers), before any account row. A
    /// `Changed` link is a removal and withdraws its live offers in the same statement order.
    pub sharing_links: Vec<Stored<SharingLink>>,
    /// A `New` offer is inserted from its link (target computed in SQL, link `FOR SHARE`); a
    /// `Changed` one is a withdrawal (link `FOR SHARE`, then the offer).
    pub account_offers: Vec<Stored<AccountOffer>>,
    /// Locked right after a reversed payment's row, before any other write.
    pub offer_uses: Vec<OfferUse>,
    /// A `New` payment is inserted before the settlements (their FK points to it); a `Changed` one
    /// is a reversal: its row is locked `FOR UPDATE` at the very top of the commit, then the
    /// `titles` of these changes in id order, and it is marked reversed last.
    pub intercompany_payments: Vec<Stored<IntercompanyPayment>>,
    /// ADR 0053 D10: each one's payment is locked `FOR UPDATE` where a reversal locks its own, and
    /// what was refunded is read after it.
    pub intercompany_refunds: Vec<Stored<IntercompanyRefund>>,
    /// #140 A3.3: the payments whose two titles this commit closes, locked `FOR SHARE` before any
    /// title, each still live and with both companies.
    pub held_payments: Vec<Uuid>,
    /// A `New` one is inserted before the offsets (their FK points to it); a `Changed` one is a
    /// reversal, its row locked `FOR UPDATE` before any title.
    pub intercompany_settlements: Vec<Stored<IntercompanySettlement>>,
    pub accounts: Vec<Stored<Account>>,
    /// An owner confirmed removing an account with closed months; otherwise the commit refuses a
    /// removal when a close appeared before the account's row lock.
    pub closed_months_confirmed: bool,
    pub purged_accounts: Vec<Account>,
    /// ADR 0053 D4, step 4 of the lock order: after the name key, before any other row.
    pub cards: Vec<Stored<Card>>,
    /// Written after the transactions; their cards are locked `FOR SHARE` at the same step.
    pub card_marks: Vec<CardMark>,
    /// ADR 0053 D4: the credit cards' rows, locked at the same step.
    pub credit: CreditChanges,
    /// ADR 0053 D9: the labels of other people's cards and what is owed to who paid.
    pub paid_by_other: PaidByOtherChanges,
    pub transactions: Vec<Stored<Transaction>>,
    /// The match of a statement's line with one of the new `transactions`, written after them.
    pub statement_match: Option<(BankStatement, NewMatch)>,
    pub categories: Vec<Stored<Category>>,
    pub titles: Vec<Stored<Title>>,
    /// Written after the settlements they belong to.
    pub commission_marks: Vec<CommissionMark>,
    pub purged_titles: Vec<Title>,
    /// The document links of `purged_titles` the use case audited (DBA L-4): only these are
    /// deleted; any other link committed meanwhile makes the purge a conflict.
    pub purged_title_links: Vec<Uuid>,
    /// ADR 0042 D8.5: the unmarked shareholder marks of `purged_titles` the use case audited; a
    /// live mark refuses the purge (`TITLE_HAS_SHAREHOLDER_MARK`), any other mark is a conflict.
    pub purged_title_marks: Vec<Uuid>,
    pub settlements: Vec<Stored<Settlement>>,
    pub refund_proofs: Vec<HeldRefundProof>,
    /// Insert only, each after the reversal of the payment it came from.
    pub partner_credits: Vec<PartnerCredit>,
    /// Written under their credit's lock, which refuses what passes of its balance and a proof
    /// another return already used.
    pub partner_credit_moves: Vec<Stored<PartnerCreditMove>>,
    /// A new one goes with its contract in `touched_contracts`, which refuses it on a contract
    /// closed, removed or given a broker meanwhile.
    pub contract_advances: Vec<Stored<ContractAdvance>>,
    /// Written under their advance's lock, which refuses one that is not live anymore and what
    /// passes of its balance.
    pub contract_advance_moves: Vec<Stored<ContractAdvanceMove>>,
    /// The entry a new advance links, as the use case read it: it only gets a new version, so of
    /// linking it and changing it at the same time one is refused.
    pub linked_entry: Option<Transaction>,
    pub offsets: Vec<Stored<Offset>>,
    pub board_prices: Vec<BoardPrice>,
    pub deleted_board_prices: Vec<BoardPrice>,
    pub settings: Option<SettingsChange>,
    pub contracts: Vec<Stored<Contract>>,
    pub tolerances: Vec<ContractTolerance>,
    pub reopenings: Vec<ContractReopening>,
    pub contract_marks: Vec<ContractNoticeMark>,
    pub tolerance_percents: Vec<TolerancePercent>,
    pub suggested_numbers: Vec<uuid::Uuid>,
    pub touched_contracts: Vec<Contract>,
    pub removed_partner_attachments: Vec<PartnerContractAttachment>,
    pub fixations: Vec<Fixation>,
    pub deleted_fixations: Vec<Fixation>,
    pub links: Vec<Stored<ContractLink>>,
    pub deleted_links: Vec<ContractLink>,
    pub purchases: Vec<Stored<Purchase>>,
    /// The grain a new purchase buys from and how many purchases of it the use case read: locked
    /// after the harvest, another count refuses the commit (`PRODUCER_GRAIN_CHANGED`).
    pub grain_bought: Option<(ProducerGrain, i64)>,
    pub sales: Vec<Stored<Sale>>,
    /// Written right after the sales: a sale's cancel and what stands of its grain are one commit.
    pub company_withdrawals: Vec<Stored<CompanyWithdrawal>>,
    pub unsettled_titles: Option<UnsettledTitles>,
    pub withdrawals: Vec<Stored<Withdrawal>>,
    pub input_purchases: Vec<Stored<InputPurchase>>,
    /// Each goes with its purchase in `input_purchases`, whose version goes up with it.
    pub undone_receipts: Vec<UndoneReceipt>,
    /// As `undone_receipts`.
    pub new_receipts: Vec<NewInputReceipt>,
    /// As `undone_receipts`.
    pub input_rest: Vec<InputRestChange>,
    pub employee_payments: Vec<Stored<EmployeePayment>>,
    pub freights: Vec<Stored<Freight>>,
    pub withholding_taxes: Vec<Stored<WithholdingTax>>,
    /// The stored copies of the `Changed` taxes the use case read: the unit of work locks each
    /// row `FOR UPDATE` and refuses the commit as a conflict when it differs from its copy.
    pub withholding_taxes_read: Vec<WithholdingTax>,
    pub withholding_notices: Vec<WithholdingNotice>,
    pub producer_withholdings: Vec<ProducerWithholding>,
    pub cleared_producer_withholdings: Vec<ProducerWithholding>,
    pub monthly_withholdings: Vec<MonthlyWithholdingChange>,
    pub month_due_dates: Vec<MonthlyWithholding>,
    pub recalculated_tax: Option<RecalculatedTax>,
    pub brokerages: Vec<Stored<Brokerage>>,
    pub deleted_brokerages: Vec<Brokerage>,
    pub commissions: Vec<Stored<Commission>>,
    pub deleted_commissions: Vec<Commission>,
    /// ADR 0037 R2 14.3: inserted before the commissions they mark `reversed`.
    pub commission_reversals: Vec<CommissionReversal>,
    /// Inserted after the reversals they name.
    pub broker_debit_proposals: Vec<BrokerDebitProposal>,
    /// Inserted after the bills.
    pub broker_debit_events: Vec<BrokerDebitEvent>,
    pub quality_standards: Vec<QualityStandard>,
    pub contract_qualities: Vec<ContractQuality>,
    pub harvest_closings: Vec<Stored<HarvestClosing>>,
    pub partner_contracts: Vec<Stored<PartnerContract>>,
    pub suggested_partner_numbers: Vec<uuid::Uuid>,
    /// ADR 0034: the service contracts' writes.
    pub service: ServiceChanges,
    /// ADR 0042 D8.2: the sócio's reference prices (insert only) and bill marks.
    pub shareholder: ShareholderChanges,
    /// ADR 0048 D9.1: `(company, partner)` whose reasons of encontros, and of payments reversed
    /// into a credit, are replaced; text only, so no
    /// month is touched.
    pub forgotten_encontros: Option<(Uuid, Uuid)>,
    pub actions: Vec<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
    pub inbox: Option<InboxEntry>,
    pub salary_month: Option<SalaryMonthGuard>,
    pub repeating_lines: Option<RepeatingLinesGuard>,
    pub advance_carry: Option<AdvanceCarryChange>,
}

impl Changes {
    /// The #78 parts of a commit that take their own locks in the unit of work before any write:
    /// the reversal prefix (`intercompany_payments`), the offer locks (`offer_uses`) and the
    /// sharing writes (`sharing_links`, `account_offers`, `purged_accounts`). Settlements and
    /// transactions are not among them: a Salário paid at registration carries both.
    fn intercompany_locked_parts(&self) -> Vec<&'static str> {
        [
            (
                "intercompany_payments",
                self.intercompany_payments.is_empty(),
            ),
            ("intercompany_refunds", self.intercompany_refunds.is_empty()),
            ("held_payments", self.held_payments.is_empty()),
            (
                "intercompany_settlements",
                self.intercompany_settlements.is_empty(),
            ),
            ("offer_uses", self.offer_uses.is_empty()),
            ("sharing_links", self.sharing_links.is_empty()),
            ("account_offers", self.account_offers.is_empty()),
            ("purged_accounts", self.purged_accounts.is_empty()),
        ]
        .into_iter()
        .filter(|(_, empty)| !empty)
        .map(|(name, _)| name)
        .collect()
    }

    /// The salary-month guard and the #78 lock prefixes never share a transaction (DBA M1 on the
    /// #74 S1b + #78 merge). Their lock orders conflict both ways (guard: payment, then payable;
    /// reversal: inter-company payment, then titles), so no order of the two in `apply` would be
    /// safe. Only the writers of a Salário and of an advance set the guard and none sets a #78 part; a
    /// commit that combines them is a programming error, refused before any lock or write.
    pub fn check_salary_month_disjoint(&self) -> Result<(), RepositoryError> {
        if self.salary_month.is_none() && self.advance_carry.is_none() {
            return Ok(());
        }
        let parts = self.intercompany_locked_parts();
        if parts.is_empty() {
            return Ok(());
        }
        Err(RepositoryError::Unexpected(
            format!(
                "a salary-month commit must not carry {}: its locks would conflict with the \
                 guard's (ADR 0015 Delta A.1, DBA M1)",
                parts.join(", ")
            )
            .into(),
        ))
    }

    /// The (company, purchase request) pairs the new input purchases and titles name, sorted: the
    /// unit of work locks each one and refuses the commit (`PURCHASE_REQUEST_HAS_EXPENSE`) when a
    /// live expense already names it.
    pub fn named_purchase_requests(&self) -> Vec<(Uuid, Uuid)> {
        let purchases = self
            .input_purchases
            .iter()
            .filter_map(|change| match change {
                Stored::New(purchase) => {
                    Some((purchase.company_id(), purchase.purchase_request_id()?))
                }
                Stored::Changed(_) => None,
            });
        let titles = self.titles.iter().filter_map(|change| match change {
            Stored::New(title) => Some((title.company_id(), title.purchase_request_id()?)),
            Stored::Changed(_) => None,
        });
        let mut named: Vec<(Uuid, Uuid)> = purchases.chain(titles).collect();
        named.sort();
        named.dedup();
        named
    }

    /// The (company, harvest) pairs of the new purchases, sorted: the unit of work refuses the
    /// commit (`HARVEST_CLOSED`) when one has a closing in force.
    pub fn harvests_bought(&self) -> Vec<(Uuid, Uuid)> {
        let mut bought: Vec<(Uuid, Uuid)> = self
            .purchases
            .iter()
            .filter_map(|change| match change {
                Stored::New(purchase) => Some((purchase.company_id(), purchase.harvest_id()?)),
                Stored::Changed(_) => None,
            })
            .collect();
        bought.sort();
        bought.dedup();
        bought
    }

    /// The companies whose rows this commit writes or whose periods it touches, sorted.
    pub fn companies(&self) -> Vec<Uuid> {
        let mut companies: Vec<Uuid> = self
            .transactions
            .iter()
            .map(|change| change.entity().company_id())
            .chain(
                self.accounts
                    .iter()
                    .map(|change| change.entity().company_id()),
            )
            .chain(self.cards.iter().map(|change| change.entity().company_id()))
            .chain(self.periods.iter().map(|touch| touch.company_id))
            .chain(
                self.titles
                    .iter()
                    .map(|change| change.entity().company_id()),
            )
            .chain(
                self.settlements
                    .iter()
                    .map(|change| change.entity().company_id()),
            )
            .collect();
        companies.sort();
        companies.dedup();
        companies
    }

    pub fn audited(action: ActionPerformed) -> Self {
        Self {
            actions: vec![action],
            ..Self::default()
        }
    }

    pub fn received(inbox: InboxEntry) -> Self {
        Self {
            inbox: Some(inbox),
            ..Self::default()
        }
    }
}

/// The files a settlement is reversed on: the commit refuses when they are no longer the same.
#[derive(Debug, Clone)]
pub struct HeldRefundProof {
    pub company_id: Uuid,
    pub settlement_id: Uuid,
    pub files: Vec<RefundFile>,
}

#[async_trait]
pub trait UnitOfWork: Send + Sync {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError>;
}

#[cfg(test)]
mod salary_month_disjoint_tests {
    use chrono::{NaiveDate, Utc};

    use super::*;
    use crate::enterprise::entities::intercompany_payment::{
        IntercompanyPaymentData, PaymentSnapshots,
    };
    use crate::enterprise::entities::settlement::SettlementDraft;
    use crate::enterprise::entities::sharing_link::SharingLink;
    use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
    use crate::enterprise::value_objects::account_kind::AccountKind;
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn guarded() -> Changes {
        Changes {
            salary_month: Some(SalaryMonthGuard::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                date("2026-11-01"),
                &[],
            )),
            ..Changes::default()
        }
    }

    fn account() -> Account {
        Account::new(
            Uuid::now_v7(),
            "Cartão SCVC",
            AccountKind::Card,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap()
    }

    fn link() -> SharingLink {
        SharingLink::new(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7(), Utc::now()).unwrap()
    }

    fn intercompany_payment() -> IntercompanyPayment {
        IntercompanyPayment::new(IntercompanyPaymentData {
            id: Uuid::now_v7(),
            link_id: None,
            expense: None,
            account: None,
            snapshots: PaymentSnapshots {
                expense_company_name: "Cerealista Pioneiro".to_string(),
                account_company_name: "Fazenda São Carlos".to_string(),
                account_name: "Cartão SCVC".to_string(),
                description: "Salário de novembro".to_string(),
            },
            net_amount: 250_000,
            settled_on: date("2026-11-07"),
            payroll: Some(false),
            created_by: Uuid::now_v7(),
            created_at: Utc::now(),
            reversal: None,
        })
    }

    /// One commit per #78 part, each also carrying the salary-month guard.
    fn each_intercompany_part() -> Vec<(&'static str, Changes)> {
        let link = link();
        let offer = AccountOffer::new(
            &link,
            link.low_company_id(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Utc::now(),
        )
        .unwrap();
        vec![
            (
                "intercompany_payments",
                Changes {
                    intercompany_payments: vec![Stored::Changed(intercompany_payment())],
                    ..guarded()
                },
            ),
            (
                "held_payments",
                Changes {
                    held_payments: vec![Uuid::now_v7()],
                    ..guarded()
                },
            ),
            (
                "offer_uses",
                Changes {
                    offer_uses: vec![OfferUse {
                        link_id: Uuid::now_v7(),
                        offer_id: Uuid::now_v7(),
                        offered_to_company_id: Uuid::now_v7(),
                    }],
                    ..guarded()
                },
            ),
            (
                "sharing_links",
                Changes {
                    sharing_links: vec![Stored::New(link)],
                    ..guarded()
                },
            ),
            (
                "account_offers",
                Changes {
                    account_offers: vec![Stored::New(offer)],
                    ..guarded()
                },
            ),
            (
                "purged_accounts",
                Changes {
                    purged_accounts: vec![account()],
                    ..guarded()
                },
            ),
        ]
    }

    #[test]
    fn a_salary_month_commit_with_any_intercompany_lock_part_is_refused_naming_it() {
        for (part, changes) in each_intercompany_part() {
            let error = changes.check_salary_month_disjoint().unwrap_err();

            assert!(
                matches!(&error, RepositoryError::Unexpected(source) if source.to_string().contains(part)),
                "{part}: {error:?}"
            );
        }
    }

    #[test]
    fn the_same_parts_without_the_guard_pass() {
        for (part, mut changes) in each_intercompany_part() {
            changes.salary_month = None;

            assert!(changes.check_salary_month_disjoint().is_ok(), "{part}");
        }
    }

    #[test]
    fn a_salary_paid_at_registration_keeps_its_settlement_and_transaction() {
        let company_id = Uuid::now_v7();
        let settlement = Settlement::new(SettlementDraft {
            company_id,
            title_id: Uuid::now_v7(),
            installment_number: 1,
            account_id: Uuid::now_v7(),
            amount: 250_000,
            interest: 0,
            discount: 0,
            settled_on: date("2026-11-07"),
        })
        .unwrap();
        let transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: Uuid::now_v7(),
            direction: CashDirection::Out,
            amount: 250_000,
            occurred_on: date("2026-11-07"),
            description: "Salário de novembro",
            origin: TransactionOrigin::Settlement(settlement.id()),
        })
        .unwrap();
        let changes = Changes {
            settlements: vec![Stored::New(settlement)],
            transactions: vec![Stored::New(transaction)],
            ..guarded()
        };

        assert!(changes.check_salary_month_disjoint().is_ok());
        assert!(guarded().check_salary_month_disjoint().is_ok());
    }
}

#[cfg(test)]
mod period_closed_tests {
    use chrono::NaiveDate;

    use super::*;

    fn october() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
    }

    #[test]
    fn the_account_conflict_carries_the_account_and_the_month() {
        let closed = ClosedPeriod::Account {
            account_id: Uuid::now_v7(),
            month: october(),
        };

        assert_eq!(
            closed_period_of(&period_closed_conflict(closed)),
            Some(closed)
        );
    }

    #[test]
    fn the_month_conflict_carries_the_month() {
        let closed = ClosedPeriod::Month { month: october() };
        let error = period_closed_conflict(closed);

        assert!(
            matches!(&error, RepositoryError::Conflict(code) if code == "finance.period_closed:month:2026-10")
        );
        assert_eq!(closed_period_of(&error), Some(closed));
    }

    #[test]
    fn an_answered_refusal_is_a_closed_period_too() {
        let error = RepositoryError::PeriodClosed {
            message: "O mês 10/2026 está fechado no financeiro.".to_string(),
            scope: PeriodScope::Intercompany,
            month: october(),
            account_id: None,
        };

        assert_eq!(
            closed_period_of(&error),
            Some(ClosedPeriod::Month { month: october() })
        );
    }

    #[test]
    fn other_conflicts_are_no_closed_period() {
        for code in [
            "finance.transactions",
            "finance.period_closed",
            "finance.period_closed:month:oct",
            "finance.period_closed:account:not-a-uuid:2026-10",
        ] {
            assert_eq!(
                closed_period_of(&RepositoryError::Conflict(code.to_string())),
                None,
                "{code}"
            );
        }
    }
}
