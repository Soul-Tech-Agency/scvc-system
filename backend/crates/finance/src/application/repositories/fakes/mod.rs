pub mod account_repository;
pub mod bank_statement_repository;
pub mod board_price_repository;
pub mod brokerage_repository;
pub mod card_repository;
pub mod category_repository;
pub mod commission_repository;
pub mod company_data_repository;
pub mod company_withdrawal_repository;
pub mod competence_mover;
pub mod competence_reader;
pub mod contract_attachment_repository;
pub mod contract_link_repository;
pub mod contract_repository;
pub mod credit_card_repository;
pub mod document_repository;
pub mod employee_payment_repository;
pub mod expense_report_repository;
pub mod fiscal_note_title_repository;
pub mod fixation_repository;
pub mod freight_repository;
pub mod harvest_closing_repository;
pub mod input_purchase_repository;
pub mod month_close_repository;
pub mod monthly_withholding_repository;
pub mod paid_by_other_repository;
pub mod partner_contract_attachment_repository;
pub mod partner_contract_repository;
pub mod period_close_repository;
pub mod purchase_repository;
pub mod purchase_withholding_repository;
pub mod quality_standard_repository;
pub mod sale_repository;
pub mod service_contract_repository;
pub mod settings_repository;
pub mod settlement_repository;
pub mod shareholder_repository;
pub mod sharing_repository;
pub mod statement_retention_repository;
pub mod title_repository;
pub mod transaction_repository;
pub mod unit_of_work;
pub mod withdrawal_repository;
pub mod withholding_tax_repository;
pub mod write_idempotency_repository;

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};

use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest};
use uuid::Uuid;

use crate::application::repositories::traits::contract_repository::RemovalNote;
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::broker_debit::BrokerDebitEvent;
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::commission_reversal::{BrokerDebitProposal, CommissionReversal};
use crate::enterprise::entities::company_withdrawal::CompanyWithdrawal;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::freight::Freight;
use crate::enterprise::entities::harvest_closing::HarvestClosing;
use crate::enterprise::entities::input_delivery::Deliveries;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;
use crate::enterprise::entities::partner_credit::{PartnerCredit, PartnerCreditMove};
use crate::enterprise::entities::producer_withholding::ProducerWithholding;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::quality_standard::{ContractQuality, QualityStandard};
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::entities::withholding_notice::WithholdingNotice;
use crate::enterprise::entities::withholding_tax::WithholdingTax;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FakeClose {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub month: chrono::NaiveDate,
}

#[derive(Debug, Clone, Default)]
pub struct ContractMarks {
    pub removal: Option<RemovalNote>,
    pub removal_seen: bool,
    pub over_seen: i64,
    pub outside_seen: i64,
}

#[derive(Default)]
pub struct State {
    /// As a release that has `UNDONE_LEFT_ZERO_ACTIVE` on.
    pub undone_left_zero: bool,
    /// ADR 0045: the live account closes.
    pub period_closes: Vec<FakeClose>,
    /// ADR 0045 R9.3: the live month closes, (company, 1st of the month).
    pub month_closes: Vec<(Uuid, chrono::NaiveDate)>,
    pub title_authors: std::collections::HashMap<
        Uuid,
        crate::application::repositories::traits::title_repository::TitleAuthor,
    >,
    pub accounts: Vec<Account>,
    pub cards: Vec<Card>,
    /// The marks of ADR 0053 D3, one by transaction.
    pub card_marks: Vec<crate::application::repositories::traits::unit_of_work::CardMark>,
    pub person_card_labels: Vec<crate::enterprise::entities::person_card_label::PersonCardLabel>,
    pub label_uses:
        Vec<crate::application::repositories::traits::paid_by_other_repository::LabelUse>,
    pub transactions: Vec<Transaction>,
    pub categories: Vec<Category>,
    pub titles: Vec<Title>,
    pub settlements: Vec<Settlement>,
    pub partner_credits: Vec<PartnerCredit>,
    pub partner_credit_moves: Vec<PartnerCreditMove>,
    pub contract_advances: Vec<crate::enterprise::entities::contract_advance::ContractAdvance>,
    pub contract_advance_moves:
        Vec<crate::enterprise::entities::contract_advance::ContractAdvanceMove>,
    pub commission_marks: Vec<crate::enterprise::entities::commission::CommissionMark>,
    pub offsets: Vec<Offset>,
    pub board_prices: Vec<BoardPrice>,
    pub settings: Vec<Settings>,
    pub contracts: Vec<Contract>,
    pub contract_marks: std::collections::HashMap<Uuid, ContractMarks>,
    /// `former_partner_ids`: the contract and who left it without a row.
    pub former_partners: Vec<(Uuid, Uuid)>,
    pub tolerance_percents: std::collections::HashMap<Uuid, i32>,
    pub tolerances: std::collections::HashMap<
        Uuid,
        (crate::enterprise::entities::partner_contract::Stamp, i64),
    >,
    pub contract_attachments: Vec<ContractAttachment>,
    pub fixations: Vec<Fixation>,
    pub links: Vec<ContractLink>,
    pub purchases: Vec<Purchase>,
    pub sales: Vec<Sale>,
    pub allocation_sales: std::collections::HashMap<Uuid, Uuid>,
    pub company_withdrawals: Vec<CompanyWithdrawal>,
    pub withdrawals: Vec<Withdrawal>,
    pub input_purchases: Vec<InputPurchase>,
    /// By purchase.
    pub input_deliveries: std::collections::HashMap<Uuid, Deliveries>,
    pub employee_payments: Vec<EmployeePayment>,
    pub repeating_salary_lines: Vec<RepeatingSalaryLines>,
    pub freights: Vec<Freight>,
    pub withholding_taxes: Vec<WithholdingTax>,
    pub withholding_notices: Vec<WithholdingNotice>,
    pub producer_withholdings: Vec<ProducerWithholding>,
    pub monthly_withholdings: Vec<MonthlyWithholding>,
    pub brokerages: Vec<Brokerage>,
    pub commissions: Vec<Commission>,
    pub commission_reversals: Vec<CommissionReversal>,
    pub broker_debit_proposals: Vec<BrokerDebitProposal>,
    pub broker_debit_events: Vec<BrokerDebitEvent>,
    /// Lets the tests pay a load that comes back with its debit while a release has it off.
    pub pays_loads_with_debits: bool,
    pub quality_standards: Vec<QualityStandard>,
    pub contract_qualities: Vec<ContractQuality>,
    pub harvest_closings: Vec<HarvestClosing>,
    pub partner_contracts: Vec<PartnerContract>,
    pub partner_contract_attachments: Vec<PartnerContractAttachment>,
    pub service_contracts: Vec<crate::enterprise::entities::service_contract::ServiceContract>,
    pub service_links: Vec<crate::enterprise::entities::service_ticket_link::ServiceTicketLink>,
    pub service_statements: Vec<crate::enterprise::entities::service_statement::ServiceStatement>,
    pub service_contract_attachments: Vec<ContractAttachment>,
    pub shortfall_charges:
        Vec<crate::enterprise::entities::waiver_shortfall_charge::WaiverShortfallCharge>,
    pub shortfall_reductions:
        Vec<crate::enterprise::entities::waiver_shortfall_charge::ShortfallReduction>,
    /// Service contracts another request commits just before the next commit that registers one
    /// (a race on the number).
    pub service_contract_race: Vec<crate::enterprise::entities::service_contract::ServiceContract>,
    /// Purchases another person commits, one at each commit that buys a producer's grain, just
    /// before it.
    pub purchase_race: Vec<Purchase>,
    pub sharing_links: Vec<crate::enterprise::entities::sharing_link::SharingLink>,
    pub account_offers: Vec<crate::enterprise::entities::account_offer::AccountOffer>,
    pub intercompany_payments:
        Vec<crate::enterprise::entities::intercompany_payment::IntercompanyPayment>,
    pub intercompany_refunds:
        Vec<crate::enterprise::entities::intercompany_refund::IntercompanyRefund>,
    pub intercompany_settlements:
        Vec<crate::enterprise::entities::intercompany_settlement::IntercompanySettlement>,
    pub shareholder_prices:
        Vec<crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice>,
    pub shareholder_marks:
        Vec<crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark>,
    /// Each with the company that chose.
    pub shareholder_farms: Vec<(
        Uuid,
        crate::application::repositories::traits::shareholder_repository::FarmChoice,
    )>,
    pub competence_sources: std::collections::HashMap<
        Uuid,
        (
            Vec<crate::enterprise::value_objects::competence::FiscalDate>,
            Vec<crate::enterprise::value_objects::competence::DocumentKeys>,
        ),
    >,
    pub inbox: HashSet<(Uuid, String)>,
    pub write_idempotency: Vec<(shared_kernel::idempotency::Attempt, Uuid)>,
    pub actions: Vec<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
    /// Commits with a salary-month guard to refuse before checking it, as if the month changed.
    pub salary_month_conflicts: usize,
    pub commits: usize,
}

#[derive(Default)]
pub struct FakeFinance {
    state: Mutex<State>,
}

/// Whether the entry gave back what was left of a contract's advance.
fn gives_an_advance_back(state: &State, transaction_id: Uuid) -> bool {
    state.contract_advance_moves.iter().any(|entry| {
        entry.is_live()
            && entry.target
                == crate::enterprise::entities::contract_advance::AdvanceMoveTarget::Return {
                    transaction_id,
                }
    })
}

impl FakeFinance {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn seed(&self, apply: impl FnOnce(&mut State)) {
        apply(&mut self.state());
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.state().actions.clone()
    }

    pub fn action_names(&self) -> Vec<String> {
        self.state()
            .actions
            .iter()
            .map(|action| action.action.clone())
            .collect()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.state().events.clone()
    }

    pub fn commits(&self) -> usize {
        self.state().commits
    }

    pub fn titles(&self) -> Vec<Title> {
        self.state().titles.clone()
    }

    pub fn close_period(&self, company_id: Uuid, account_id: Uuid, month: chrono::NaiveDate) {
        self.state().period_closes.push(FakeClose {
            company_id,
            account_id,
            month: crate::enterprise::value_objects::calendar::first_of_month(month),
        });
    }

    pub fn close_month(&self, company_id: Uuid, month: chrono::NaiveDate) {
        self.state().month_closes.push((
            company_id,
            crate::enterprise::value_objects::calendar::first_of_month(month),
        ));
    }

    pub fn live_titles(&self) -> Vec<Title> {
        self.titles()
            .into_iter()
            .filter(|title| !title.is_removed())
            .collect()
    }

    /// Neither removed nor reversed.
    pub fn active_titles(&self) -> Vec<Title> {
        self.live_titles()
            .into_iter()
            .filter(|title| !title.is_reversed())
            .collect()
    }
}

pub fn paginate<T>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let offset = usize::try_from(page.offset()).unwrap();
    let limit = usize::try_from(page.limit()).unwrap();

    Page {
        items: items.into_iter().skip(offset).take(limit).collect(),
        total,
    }
}

pub fn average(pairs: impl Iterator<Item = (i64, i64)>) -> (i64, Option<i64>) {
    let (quantity, amount) = pairs.fold((0_i128, 0_i128), |(quantity, amount), (q, p)| {
        (
            quantity + i128::from(q),
            amount + i128::from(q) * i128::from(p),
        )
    });
    if quantity == 0 {
        return (0, None);
    }
    (
        i64::try_from(quantity).unwrap(),
        Some(
            i64::try_from(crate::enterprise::value_objects::money::round_div(
                amount, quantity,
            ))
            .unwrap(),
        ),
    )
}
