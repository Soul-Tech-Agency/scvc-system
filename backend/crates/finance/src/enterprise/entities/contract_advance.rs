use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::contract::Contract;
use super::transaction::Transaction;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::text::NOTES;

/// Money that moved on a contract before the bill it pays exists: one entry of an own account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractAdvance {
    pub id: Uuid,
    pub company_id: Uuid,
    pub contract_id: Uuid,
    pub transaction_id: Uuid,
    pub amount: i64,
    /// The entry already existed and was linked: undoing leaves it in the account.
    pub linked: bool,
    pub notes: Option<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub reversed: Option<AdvanceReversal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceReversal {
    pub by: Uuid,
    pub at: DateTime<Utc>,
    pub reason: String,
}

/// The company pays the producer on a purchase, and is paid by the buyer on a sale.
pub fn advance_direction(kind: ContractKind) -> CashDirection {
    match kind {
        ContractKind::Purchase => CashDirection::Out,
        ContractKind::Sale => CashDirection::In,
    }
}

/// What is left goes back the way it came.
pub fn return_direction(kind: ContractKind) -> CashDirection {
    match advance_direction(kind) {
        CashDirection::Out => CashDirection::In,
        CashDirection::In => CashDirection::Out,
    }
}

impl ContractAdvance {
    pub fn register(
        contract: &Contract,
        transaction: &Transaction,
        notes: Option<&str>,
        created_by: Uuid,
    ) -> Result<Self, DomainError> {
        contract.check_open()?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: contract.company_id(),
            contract_id: contract.id(),
            transaction_id: transaction.id(),
            amount: transaction.amount(),
            linked: false,
            notes: NOTES.optional(notes)?,
            created_by,
            created_at: shared_kernel::now(),
            reversed: None,
        })
    }

    /// An entry that already moved the money: the whole of it, and nothing of it changes.
    pub fn link(
        contract: &Contract,
        transaction: &Transaction,
        created_by: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            linked: true,
            ..Self::register(contract, transaction, None, created_by)?
        })
    }

    pub fn is_live(&self) -> bool {
        self.reversed.is_none()
    }

    pub fn reverse(&mut self, by: Uuid, reason: &str) {
        if self.is_live() {
            self.reversed = Some(AdvanceReversal {
                by,
                at: shared_kernel::now(),
                reason: reason.to_string(),
            });
        }
    }
}

/// What a person did with an advance: a part taken off a bill, or given back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractAdvanceMove {
    pub id: Uuid,
    pub company_id: Uuid,
    pub advance_id: Uuid,
    pub target: AdvanceMoveTarget,
    pub amount: i64,
    pub moved_on: NaiveDate,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub reversed: Option<AdvanceReversal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceMoveTarget {
    Deduction { offset_id: Uuid },
    Return { transaction_id: Uuid },
}

impl ContractAdvanceMove {
    pub fn is_live(&self) -> bool {
        self.reversed.is_none()
    }

    pub fn reverse(&mut self, by: Uuid, reason: &str) {
        if self.is_live() {
            self.reversed = Some(AdvanceReversal {
                by,
                at: shared_kernel::now(),
                reason: reason.to_string(),
            });
        }
    }

    pub fn takes(&self, offset: Uuid) -> bool {
        matches!(self.target, AdvanceMoveTarget::Deduction { offset_id } if offset_id == offset)
    }

    pub fn is_return(&self) -> bool {
        matches!(self.target, AdvanceMoveTarget::Return { .. })
    }
}
