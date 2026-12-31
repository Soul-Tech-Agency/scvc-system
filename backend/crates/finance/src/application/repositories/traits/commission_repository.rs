use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::usecases::broker_debit::BROKER_DEBIT_ACTIVE;
use crate::enterprise::entities::broker_debit::{BrokerDebit, BrokerDebitEvent};
use crate::enterprise::entities::commission::{Commission, CommissionLoad, CommissionMark};
use crate::enterprise::value_objects::broker_debit::BrokerDebitStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommissionFilter {
    pub broker_id: Option<Uuid>,
    pub contract_id: Option<Uuid>,
    pub brokerage_id: Option<Uuid>,
    pub status: Option<CommissionStatus>,
    pub period: DatePeriod,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CommissionTotals {
    pub earned: i64,
    pub without_due_date: i64,
    pub open: i64,
    pub settled: i64,
    /// The part of `settled` an encontro de contas settled, oldest commission first.
    pub settled_by_encontro: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionPage {
    pub items: Vec<Commission>,
    pub total: i64,
    pub totals: CommissionTotals,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrokerDebitFilter {
    pub proposal_id: Option<Uuid>,
    pub broker_id: Option<Uuid>,
    pub status: Option<BrokerDebitStatus>,
    /// Only the confirmed ones whose last change waits for a person to check.
    pub to_check: bool,
}

/// A debit proposed to a broker, with the load it came from and all that happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerDebitLine {
    pub proposal_id: Uuid,
    pub status: BrokerDebitStatus,
    pub broker_id: Uuid,
    pub contract_id: Uuid,
    pub sale_id: Uuid,
    pub sold_on: NaiveDate,
    /// Grams of the load under this contract.
    pub quantity: i64,
    pub undone_on: NaiveDate,
    pub undone_reason: ReversalReason,
    pub commission_amount: i64,
    pub proposed_amount: i64,
    pub created_at: DateTime<Utc>,
    /// The oldest first.
    pub events: Vec<BrokerDebitEvent>,
}

#[async_trait]
pub trait CommissionRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<Commission>, RepositoryError>;

    async fn of_brokerages(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<Vec<Commission>, RepositoryError>;

    async fn of_deliveries(
        &self,
        company_id: Uuid,
        origins: &[CommissionOrigin],
    ) -> Result<Vec<Commission>, RepositoryError>;

    /// The commissions of these brokerages that a "Não cobrar" took back, by id.
    async fn not_charged(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError>;

    /// What became of the load of each commission of these brokerages, by the commission.
    async fn loads(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CommissionLoad>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommissionFilter,
        page: &PageRequest,
    ) -> Result<CommissionPage, RepositoryError>;

    /// When a load of the brokerage was last undone with something settled on its commission. A
    /// reversal from before that was recorded counts by its debit or, when nobody has one (he
    /// forgave all of it), by itself.
    async fn last_undone_at(
        &self,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError>;

    /// The debits proposed to the broker of the brokerage, the ones worth nothing any more included.
    async fn broker_debits(
        &self,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Vec<BrokerDebit>, RepositoryError>;

    /// Whether what a broker still holds of a load pays it when it comes back.
    fn pays_loads_with_debits(&self) -> bool {
        BROKER_DEBIT_ACTIVE
    }

    /// The debits proposed to the company's brokers, the newest first.
    async fn list_broker_debits(
        &self,
        company_id: Uuid,
        filter: &BrokerDebitFilter,
        page: &PageRequest,
    ) -> Result<Page<BrokerDebitLine>, RepositoryError>;

    async fn brokerage_of_debit(
        &self,
        company_id: Uuid,
        proposal_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError>;

    /// The marks of the live payments on these brokerages' commissions.
    async fn paid_marks(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<Vec<CommissionMark>, RepositoryError>;
}
