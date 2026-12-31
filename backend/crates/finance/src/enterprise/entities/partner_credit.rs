use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::settlement::Settlement;
use super::title::Title;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const CREDIT_NOT_ALLOWED: &str = "Só o valor recebido de uma venda, em uma conta da companhia, pode ficar como crédito do cliente.";

/// Money a partner paid and the company owes him back. It is no income, no expense and no bill:
/// the payment it came from is reversed, and its money stays in the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerCredit {
    pub id: Uuid,
    pub company_id: Uuid,
    pub partner_id: Uuid,
    pub settlement_id: Option<Uuid>,
    pub amount: i64,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

/// Whose credit this payment may become: the buyer's, of money received for a sale in an own
/// account.
fn creditor(title: &Title, settlement: &Settlement) -> Option<Uuid> {
    let received = title.kind() == TitleKind::Receivable
        && matches!(
            title.origin(),
            TitleOrigin::Sale(_) | TitleOrigin::SaleAllocation(_)
        )
        && settlement.title_id() == title.id()
        && settlement.account_id().is_some();
    title.partner_id().filter(|_| received)
}

impl PartnerCredit {
    pub fn can_keep(title: &Title, settlement: &Settlement) -> bool {
        creditor(title, settlement).is_some()
    }

    /// The whole payment: what entered the account, interest in and discount out.
    pub fn keep(
        title: &Title,
        settlement: &Settlement,
        created_by: Uuid,
    ) -> Result<Self, DomainError> {
        let partner_id = creditor(title, settlement).ok_or_else(not_allowed)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: settlement.company_id(),
            partner_id,
            settlement_id: Some(settlement.id()),
            amount: settlement.net(),
            created_by,
            created_at: shared_kernel::now(),
        })
    }
}

/// What a person did with a credit. The balance of a credit is its amount less its moves not
/// undone; it is never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerCreditMove {
    pub id: Uuid,
    pub company_id: Uuid,
    pub credit_id: Uuid,
    pub target: CreditMoveTarget,
    pub amount: i64,
    pub moved_on: NaiveDate,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub undone: Option<CreditMoveUndone>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreditMoveTarget {
    /// Used on a bill of the same customer.
    Use { offset_id: Uuid },
    /// Given back to him, with the proofs that it was.
    Return {
        transaction_id: Uuid,
        document_ids: Vec<Uuid>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditMoveUndone {
    pub by: Uuid,
    pub at: DateTime<Utc>,
    /// `None` only to who doesn't see it.
    pub reason: Option<String>,
}

impl PartnerCreditMove {
    pub fn is_live(&self) -> bool {
        self.undone.is_none()
    }

    pub fn document_ids(&self) -> &[Uuid] {
        match &self.target {
            CreditMoveTarget::Use { .. } => &[],
            CreditMoveTarget::Return { document_ids, .. } => document_ids,
        }
    }

    pub fn undo(&mut self, by: Uuid, reason: &str) {
        self.undone = Some(CreditMoveUndone {
            by,
            at: shared_kernel::now(),
            reason: Some(reason.to_string()),
        });
    }
}

pub fn not_allowed() -> DomainError {
    DomainError::Rule {
        code: "customer_credit_not_allowed",
        message: CREDIT_NOT_ALLOWED.to_string(),
    }
}
