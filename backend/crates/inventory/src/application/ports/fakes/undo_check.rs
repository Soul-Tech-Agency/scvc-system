use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Detailed, DetailedStatus, PathMessage, PeriodScope, UseCaseError};
use uuid::Uuid;

use crate::application::ports::undo_check::{
    InputPurchaseHold, UnappliedCharge, UndoAccounts, UndoCheck, UndoneInputPurchase,
    UndoneOperations,
};

#[derive(Default)]
pub struct FakeUndoCheck {
    accounts: UndoAccounts,
    paid: Option<Uuid>,
    closed: Option<NaiveDate>,
    unapplied: Mutex<HashMap<(Uuid, Uuid), UnappliedCharge>>,
    asked: Mutex<Vec<UndoneOperations>>,
}

impl FakeUndoCheck {
    /// The account isn't paid, and this is its version.
    pub fn with_account(mut self, id: Uuid, version: i64) -> Self {
        self.accounts.titles.insert(id, version);
        self
    }

    /// The finance keeps this undo of an input purchase, its reason included.
    pub fn keeping(actor: &Actor, undone: UndoneInputPurchase) -> Self {
        let mut fake = Self::default();
        fake.accounts.input_purchase = Some(InputPurchaseHold {
            id: undone.id,
            version: 3,
            receipt_ids: undone.receipt_ids,
            whole: undone.whole,
            reason: undone.reason,
            action: ActionPerformed::new(
                actor,
                "finance.input_purchase.undo",
                "input_purchase",
                undone.id,
            ),
        });
        fake
    }

    pub fn paid(id: Uuid) -> Self {
        Self {
            paid: Some(id),
            ..Self::default()
        }
    }

    /// The Funrural of what it undoes is in this closed month.
    pub fn closed(month: NaiveDate) -> Self {
        Self {
            closed: Some(month),
            ..Self::default()
        }
    }

    /// The message of this company's charge, until `apply_charges`.
    pub fn with_unapplied(
        self,
        company_id: Uuid,
        movement_id: Uuid,
        charge: UnappliedCharge,
    ) -> Self {
        self.unapplied
            .lock()
            .unwrap()
            .insert((company_id, movement_id), charge);
        self
    }

    pub fn apply_charges(&self) {
        self.unapplied.lock().unwrap().clear();
    }

    pub fn accounts(&self) -> &UndoAccounts {
        &self.accounts
    }

    pub fn asked(&self) -> Vec<UndoneOperations> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl UndoCheck for FakeUndoCheck {
    async fn check(
        &self,
        _: &Actor,
        operations: &UndoneOperations,
    ) -> Result<UndoAccounts, UseCaseError> {
        self.asked.lock().unwrap().push(operations.clone());
        if let Some(month) = self.closed {
            return Err(UseCaseError::PeriodClosed {
                message: "O mês está fechado no financeiro.".to_string(),
                scope: PeriodScope::Month,
                month,
                account_id: None,
            });
        }
        match self.paid {
            Some(id) => Err(Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "title_has_settlements",
                "A conta já tem baixas. Estorne as baixas antes.",
            )
            .with_details(vec![PathMessage::new("title_id", id.to_string())])
            .into()),
            None => Ok(self.accounts.clone()),
        }
    }

    async fn unapplied_charge(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<UnappliedCharge>, UseCaseError> {
        Ok(self
            .unapplied
            .lock()
            .unwrap()
            .get(&(company_id, movement_id))
            .copied())
    }
}
