use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::entities::employee_payment::{EmployeePayment, EmployeePaymentOrigin};
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::freight::Freight;
use crate::enterprise::entities::harvest_closing::HarvestClosing;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::intercompany_payment::IntercompanyPayment;
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;
use crate::enterprise::entities::producer_withholding::ProducerWithholding;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::quality_standard::{ContractQuality, QualityStandard};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::sharing_link::SharingLink;
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::entities::withholding_tax::WithholdingTax;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthPayable {
    pub description: String,
    pub category_id: uuid::Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthlyWithholdingChange {
    pub month: MonthlyWithholding,
    pub delta: i64,
    pub payable: Option<MonthPayable>,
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
/// The conflict a reversal's commit answers when the payment row, locked, is already reversed.
pub const PAYMENT_GONE: &str = "finance.intercompany_payments.gone";
/// The conflict a reversal's commit answers when an inter-company title, locked, has a live
/// settlement.
pub const PAYMENT_SETTLED: &str = "finance.intercompany_payments.settled";

/// The conflict a commit returns when the salary month it was decided on changed before the
/// unit of work took the month's lock (ADR 0015 Delta A.1). Not an HTTP code: the use case reads
/// and decides again.
pub const SALARY_MONTH_CHANGED: &str = "finance.salary_month_changed";

/// What a use case that creates a Salário payment saw of that employee's reference month. The
/// unit of work takes the month's advisory lock first, re-reads these facts and refuses the commit
/// with `SALARY_MONTH_CHANGED` if they differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryMonthGuard {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub reference_month: chrono::NaiveDate,
    /// `(id, version)` of the registered `scheduled_salary` Salário payments, ordered by id.
    pub scheduled: Vec<(Uuid, i64)>,
    pub manual_registered: bool,
}

impl SalaryMonthGuard {
    /// From the registered Salário payments of the month.
    pub fn new(
        company_id: Uuid,
        employee_id: Uuid,
        reference_month: chrono::NaiveDate,
        registered: &[EmployeePayment],
    ) -> Self {
        let mut scheduled: Vec<(Uuid, i64)> = registered
            .iter()
            .filter(|payment| matches!(payment.origin(), EmployeePaymentOrigin::ScheduledSalary(_)))
            .map(|payment| (payment.id(), payment.version()))
            .collect();
        scheduled.sort();
        Self {
            company_id,
            employee_id,
            reference_month,
            scheduled,
            manual_registered: registered
                .iter()
                .any(|payment| matches!(payment.origin(), EmployeePaymentOrigin::Manual)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsChange {
    pub before: Settings,
    pub after: Settings,
}

#[derive(Debug, Clone, Default)]
pub struct Changes {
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
    pub accounts: Vec<Stored<Account>>,
    pub purged_accounts: Vec<Account>,
    pub transactions: Vec<Stored<Transaction>>,
    pub categories: Vec<Stored<Category>>,
    pub titles: Vec<Stored<Title>>,
    pub purged_titles: Vec<Title>,
    /// The document links of `purged_titles` the use case audited (DBA L-4): only these are
    /// deleted; any other link committed meanwhile makes the purge a conflict.
    pub purged_title_links: Vec<Uuid>,
    pub settlements: Vec<Stored<Settlement>>,
    pub offsets: Vec<Stored<Offset>>,
    pub board_prices: Vec<BoardPrice>,
    pub deleted_board_prices: Vec<BoardPrice>,
    pub settings: Option<SettingsChange>,
    pub contracts: Vec<Stored<Contract>>,
    pub suggested_numbers: Vec<uuid::Uuid>,
    pub touched_contracts: Vec<Contract>,
    pub removed_attachments: Vec<ContractAttachment>,
    pub removed_partner_attachments: Vec<PartnerContractAttachment>,
    pub fixations: Vec<Fixation>,
    pub deleted_fixations: Vec<Fixation>,
    pub links: Vec<Stored<ContractLink>>,
    pub deleted_links: Vec<ContractLink>,
    pub purchases: Vec<Stored<Purchase>>,
    pub sales: Vec<Stored<Sale>>,
    pub withdrawals: Vec<Stored<Withdrawal>>,
    pub input_purchases: Vec<Stored<InputPurchase>>,
    pub employee_payments: Vec<Stored<EmployeePayment>>,
    pub freights: Vec<Stored<Freight>>,
    pub withholding_taxes: Vec<Stored<WithholdingTax>>,
    pub producer_withholdings: Vec<ProducerWithholding>,
    pub cleared_producer_withholdings: Vec<ProducerWithholding>,
    pub monthly_withholdings: Vec<MonthlyWithholdingChange>,
    pub brokerages: Vec<Stored<Brokerage>>,
    pub deleted_brokerages: Vec<Brokerage>,
    pub commissions: Vec<Stored<Commission>>,
    pub deleted_commissions: Vec<Commission>,
    pub quality_standards: Vec<QualityStandard>,
    pub contract_qualities: Vec<ContractQuality>,
    pub harvest_closings: Vec<Stored<HarvestClosing>>,
    pub partner_contracts: Vec<Stored<PartnerContract>>,
    pub suggested_partner_numbers: Vec<uuid::Uuid>,
    pub actions: Vec<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
    pub inbox: Option<InboxEntry>,
    pub salary_month: Option<SalaryMonthGuard>,
}

impl Changes {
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

#[async_trait]
pub trait UnitOfWork: Send + Sync {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError>;
}
