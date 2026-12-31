use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{credit_of, require_person};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::payment_load::PaidLoad;
use crate::application::usecases::reversal::retire_undone;
use crate::application::usecases::{Repositories, period_lock, rule};
use crate::enterprise::entities::partner_credit::{CreditMoveTarget, PartnerCreditMove};
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct UndoCreditMoveRequest {
    pub credit_id: Uuid,
    pub move_id: Uuid,
    pub reason: String,
}

/// Takes back a use or a return: the credit has that amount again. It works with the credit turned
/// off, so nothing that was done stays without a way back.
pub struct UndoCreditMoveUseCase {
    repositories: Repositories,
    load: Option<Uuid>,
}

impl UndoCreditMoveUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            load: None,
        }
    }

    /// The load it was for, on a fixation's bill more than one load shares.
    pub fn of_load(mut self, sale_id: Option<Uuid>) -> Self {
        self.load = sale_id;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoCreditMoveRequest,
    ) -> Result<PartnerCreditMove, UseCaseError> {
        let user_id = require_person(actor, "settlement:delete")?;
        let reason = NotChargedReason::parse_reversal(&request.reason)?;
        let line = credit_of(&self.repositories, actor, request.credit_id).await?;
        let mut entry = line
            .moves
            .iter()
            .find(|used| used.entry.id == request.move_id)
            .map(|used| used.entry.clone())
            .ok_or(UseCaseError::NotFound("customer_credit"))?;
        if !entry.is_live() {
            return Err(rule(
                "customer_credit_move_undone",
                "Isto já foi desfeito. Recarregue a página.",
            ));
        }
        entry.undo(user_id, reason.as_str());

        let mut changes = Changes::default();
        let readers = match entry.target {
            CreditMoveTarget::Use { offset_id } => {
                self.reopen(&entry, offset_id, user_id, reason.as_str(), &mut changes)
                    .await?;
                "title:read"
            }
            CreditMoveTarget::Return { transaction_id, .. } => {
                let mut transaction = self
                    .repositories
                    .transactions
                    .find(entry.company_id, transaction_id)
                    .await?
                    .ok_or(UseCaseError::NotFound("transaction"))?;
                transaction.remove();
                changes.transactions.push(Stored::Changed(transaction));
                "transaction:read"
            }
        };
        let action = ActionPerformed::new(
            actor,
            "finance.partner_credit.undo",
            "partner_credit",
            line.credit.id,
        )
        .after(json!({
            "move_id": entry.id,
            "title_ids": changes.titles.iter().map(|title| title.entity().id()).collect::<Vec<_>>(),
            "transaction_ids": changes
                .transactions
                .iter()
                .map(|transaction| transaction.entity().id())
                .collect::<Vec<_>>(),
            "amount": entry.amount,
            "reversal_reason": reason.as_str(),
            "balance_before": line.balance(),
            "balance_after": line.balance() + entry.amount,
        }))
        .personal_fields(["/reversal_reason"])
        .read_permission(readers)
        .subject_ids([line.credit.partner_id]);
        changes.actions.push(action);
        changes
            .partner_credit_moves
            .push(Stored::Changed(entry.clone()));
        retire_undone(
            &self.repositories,
            actor,
            PaidLoad::Named(self.load),
            &mut changes,
        )
        .await?;
        period_lock::commit(&self.repositories, changes).await?;
        Ok(entry)
    }

    /// The bill the credit paid is open again.
    async fn reopen(
        &self,
        entry: &PartnerCreditMove,
        offset_id: Uuid,
        user_id: Uuid,
        reason: &str,
        changes: &mut Changes,
    ) -> Result<(), UseCaseError> {
        let mut offset = self
            .repositories
            .settlements
            .offset(entry.company_id, offset_id)
            .await?
            .ok_or(UseCaseError::NotFound("offset"))?;
        let mut settlements = self
            .repositories
            .settlements
            .of_offset(entry.company_id, offset_id)
            .await?;
        let title_id = settlements
            .first()
            .map(|settlement| settlement.title_id())
            .ok_or(UseCaseError::NotFound("title"))?;
        let mut title = self
            .repositories
            .titles
            .find_any(entry.company_id, title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        for settlement in &mut settlements {
            title.unsettle(settlement.installment_number(), settlement.amount())?;
            settlement.remove(reason);
        }
        offset.undo_credit_use(user_id, reason);
        changes
            .periods
            .push(PeriodTouch::month(entry.company_id, entry.moved_on));
        changes.titles.push(Stored::Changed(title));
        changes.offsets.push(Stored::Changed(offset));
        changes
            .settlements
            .extend(settlements.into_iter().map(Stored::Changed));
        Ok(())
    }
}
