use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    Counterparties, OnTheirCard, audit_readers, may_refund, may_refund_now, refund_side_purged,
    title_has_settlements,
};
use crate::application::repositories::traits::credit_card_repository::RefundChange;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::{bill_touches, purchase_to_undo};
use crate::application::usecases::refuse_hidden_pay;
use crate::application::usecases::sharing::{Sharing, both_companies};
use crate::enterprise::entities::intercompany_payment::PaymentSide;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct RemoveIntercompanyRefundRequest {
    pub id: Uuid,
}

pub struct RemoveIntercompanyRefundUseCase {
    sharing: Sharing,
}

impl RemoveIntercompanyRefundUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// Takes back every part of a refund in one commit (ADR 0053 D10, AC-36b), by who may record
    /// one, with `settlement:delete`; refused once A paid any of what the refund made it owe.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveIntercompanyRefundRequest,
    ) -> Result<(), UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if may_refund(actor, "settlement:delete").is_err() {
            actor.require_owner()?;
        }
        let company_id = actor.company_id();
        let repositories = &self.sharing.repositories;
        refuse_hidden_pay(repositories, actor, request.id, "intercompany_refund").await?;
        let not_found = || UseCaseError::NotFound("intercompany_refund");
        let mut refund = repositories
            .sharing
            .intercompany_refund(company_id, request.id)
            .await?
            .filter(|refund| !refund.is_reversed())
            .ok_or_else(not_found)?;
        let side = refund.side_of(company_id).ok_or_else(not_found)?;
        match side {
            PaymentSide::Expense => may_refund(actor, "settlement:delete")?,
            PaymentSide::Account => actor.require_owner()?,
        }
        let payment = repositories
            .sharing
            .intercompany_payment(company_id, refund.payment_id)
            .await?
            .ok_or_else(not_found)?;
        let (Some(expense), Some(account), Some(paid_with)) =
            (refund.expense, refund.account, payment.account())
        else {
            return Err(refund_side_purged());
        };
        let offer_use = may_refund_now(
            &self.sharing,
            actor,
            side,
            expense.company_id,
            account.company_id,
            paid_with.account_id,
        )
        .await?;

        let mut changes = Changes {
            offer_uses: offer_use.into_iter().collect(),
            periods: vec![PeriodTouch::month(expense.company_id, refund.refunded_on)],
            ..Changes::default()
        };
        for (company_id, title_id) in [
            (expense.company_id, expense.receivable_id),
            (account.company_id, account.payable_id),
        ] {
            let Some(title_id) = title_id else { continue };
            let mut title = repositories
                .titles
                .find_any(company_id, title_id)
                .await?
                .ok_or(UseCaseError::NotFound("title"))?;
            if title.has_settlements() {
                return Err(title_has_settlements());
            }
            title.remove();
            changes.titles.push(Stored::Changed(title));
        }

        let snapshots = payment.snapshots();
        let counterparties = Counterparties {
            account_company_id: account.company_id,
            account_company_name: &snapshots.account_company_name,
            expense_company_name: &snapshots.expense_company_name,
            card: Some(OnTheirCard::RefundReversal),
            by_account_side: side == PaymentSide::Account,
        };
        counterparties.check_months(repositories, &changes).await?;

        for (company_id, offset_id) in [
            (expense.company_id, expense.reduction_id),
            (account.company_id, account.reduction_id),
        ] {
            let Some(offset_id) = offset_id else {
                continue;
            };
            let mut offset = repositories
                .settlements
                .offset(company_id, offset_id)
                .await?
                .ok_or(UseCaseError::NotFound("settlement"))?;
            let settlements = repositories
                .settlements
                .of_offset(company_id, offset_id)
                .await?;
            let title_id = settlements
                .first()
                .map(|settlement| settlement.title_id())
                .ok_or(UseCaseError::NotFound("settlement"))?;
            let mut title = repositories
                .titles
                .find_any(company_id, title_id)
                .await?
                .ok_or(UseCaseError::NotFound("title"))?;
            for mut settlement in settlements {
                title.unsettle(settlement.installment_number(), settlement.amount())?;
                settlement.remove("O reembolso entre as companhias foi desfeito.");
                changes.settlements.push(Stored::Changed(settlement));
            }
            offset.undo_refund(user_id);
            changes.offsets.push(Stored::Changed(offset));
            changes.titles.push(Stored::Changed(title));
        }

        let mut transaction = repositories
            .transactions
            .find(account.company_id, account.transaction_id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        let (lock, card, mut entry) =
            purchase_to_undo(repositories, account.company_id, transaction.id())
                .await
                .map_err(|refused| counterparties.on_card(refused))?
                .ok_or(UseCaseError::NotFound("card_entry"))?;
        transaction.remove();
        entry.reverse();
        refund.reverse(user_id);
        if let Some(reversal) = refund.reversal {
            changes.credit.refunds.push(RefundChange::Reversed {
                id: expense.refund_id,
                company_id: expense.company_id,
                reversed_at: reversal.reversed_at,
            });
        }

        let copy = |own_side: PaymentSide| {
            ActionPerformed::new(
                actor,
                "finance.intercompany_refund.remove",
                "intercompany_refund",
                refund.id,
            )
            .after(json!({
                "payment_id": refund.payment_id,
                "side": side.as_str(),
                "other_company_name": payment.other_company_name(own_side),
                "amount": refund.amount,
                "refunded_on": refund.refunded_on,
            }))
            .personal_fields(["/amount"])
            .read_permission(audit_readers(payment.payroll()))
        };
        changes.actions = match side {
            PaymentSide::Expense => both_companies(
                actor,
                account.company_id,
                copy(PaymentSide::Expense),
                copy(PaymentSide::Account),
            ),
            PaymentSide::Account => both_companies(
                actor,
                expense.company_id,
                copy(PaymentSide::Account),
                copy(PaymentSide::Expense),
            ),
        };
        changes.periods.extend(bill_touches(&card, &entry));
        changes.credit.locks.push(lock);
        changes.credit.entries.push(Stored::Changed(entry));
        changes.transactions.push(Stored::Changed(transaction));
        changes.intercompany_refunds.push(Stored::Changed(refund));
        counterparties.check(repositories, &changes).await?;
        counterparties.commit(repositories, changes).await?;
        Ok(())
    }
}
