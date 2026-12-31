use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;

/// What took a whole commission back (ADR 0037 R2 12.2): written once, never changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionReversal {
    id: Uuid,
    company_id: Uuid,
    commission_id: Uuid,
    amount: i64,
    reason_code: ReversalReason,
    reason: String,
    reversed_on: NaiveDate,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    offset_id: Option<Uuid>,
    had_payment: bool,
}

impl CommissionReversal {
    pub(super) fn new(commission: &Commission, amount: i64, cause: ReversalCause) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id: commission.company_id(),
            commission_id: commission.id(),
            amount,
            reason_code: cause.reason,
            reason: cause.text(),
            reversed_on: cause.settled_on,
            created_by: cause.created_by,
            created_at: Utc::now(),
            offset_id: cause.offset_id,
            had_payment: false,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn commission_id(&self) -> Uuid {
        self.commission_id
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn reason_code(&self) -> ReversalReason {
        self.reason_code
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn reversed_on(&self) -> NaiveDate {
        self.reversed_on
    }

    pub fn created_by(&self) -> Option<Uuid> {
        self.created_by
    }

    /// The "Não cobrar" that took the commission back.
    pub fn offset_id(&self) -> Option<Uuid> {
        self.offset_id
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// Whether the broker's bill had something settled, paid or forgiven, that no other commission
    /// covered any more.
    pub fn had_payment(&self) -> bool {
        self.had_payment
    }

    pub fn mark_paid(&mut self) {
        self.had_payment = true;
    }
}

/// The part of a reversed commission the broker was already paid (ADR 0037 R2 12.3). It proposes a
/// debit and creates none: only a member's confirmation does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerDebitProposal {
    id: Uuid,
    company_id: Uuid,
    broker_id: Uuid,
    brokerage_id: Uuid,
    commission_id: Uuid,
    commission_reversal_id: Uuid,
    amount: i64,
    created_at: DateTime<Utc>,
}

impl BrokerDebitProposal {
    pub fn new(brokerage: &Brokerage, reversal: &CommissionReversal, amount: i64) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id: reversal.company_id,
            broker_id: brokerage.broker_id(),
            brokerage_id: brokerage.id(),
            commission_id: reversal.commission_id,
            commission_reversal_id: reversal.id,
            amount,
            created_at: Utc::now(),
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn broker_id(&self) -> Uuid {
        self.broker_id
    }

    pub fn brokerage_id(&self) -> Uuid {
        self.brokerage_id
    }

    pub fn commission_id(&self) -> Uuid {
        self.commission_id
    }

    pub fn commission_reversal_id(&self) -> Uuid {
        self.commission_reversal_id
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}
