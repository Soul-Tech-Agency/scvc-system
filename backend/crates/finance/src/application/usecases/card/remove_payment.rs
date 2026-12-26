use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::credit_lock;
use crate::application::repositories::traits::credit_card_repository::{
    CREDIT_IN_CHECKED_BILL, PaymentChange,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::period_lock;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::credit_card::BillPayment;
use crate::enterprise::value_objects::calendar::format_month;

pub struct RemoveCardBillPaymentRequest {
    pub id: Uuid,
}

pub struct RemoveCardBillPaymentUseCase {
    repositories: Repositories,
}

fn credit_in_checked_bill(month: NaiveDate) -> UseCaseError {
    rule(
        CREDIT_IN_CHECKED_BILL,
        &format!(
            "Desfazer este pagamento muda a fatura já conferida em {}. O dono precisa reabrir o cartão nesse mês antes.",
            format_month(month)
        ),
    )
}

fn card_removed() -> UseCaseError {
    rule(
        "card_removed",
        "O cartão desta fatura foi removido. O pagamento não pode ser desfeito.",
    )
}

impl RemoveCardBillPaymentUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCardBillPaymentRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("settlement:delete")?;

        let company_id = actor.company_id();
        let mut payment = self
            .repositories
            .credit_cards
            .payment(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card_bill_payment"))?;
        let card = self
            .repositories
            .cards
            .find(company_id, payment.card_id)
            .await?
            .ok_or_else(card_removed)?;
        let lock = credit_lock(&card);
        let account_id = card
            .credit
            .ok_or(UseCaseError::NotFound("card_bill_payment"))?
            .card
            .account_id();
        if let Some(month) = self.checked_month(company_id, account_id, &payment).await? {
            return Err(credit_in_checked_bill(month));
        }

        let mut changes = Changes::default();
        let mut before = Vec::new();
        for id in [
            Some(payment.bank_transaction_id),
            Some(payment.card_transaction_id),
            payment.interest_transaction_id,
        ]
        .into_iter()
        .flatten()
        {
            let mut transaction = self
                .repositories
                .transactions
                .find(company_id, id)
                .await?
                .ok_or(UseCaseError::NotFound("transaction"))?;
            before.push(transaction_json(&transaction));
            transaction.remove();
            changes.transactions.push(Stored::Changed(transaction));
        }
        payment.reverse();
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.card_bill.undo_payment",
                "card_bill_payment",
                payment.id,
            )
            .before(json!({
                "bill_id": payment.bill_id,
                "amount": payment.amount,
                "paid_on": payment.paid_on,
                "transactions": before,
            }))
            .after(json!({ "reversed_at": payment.reversed_at }))
            .personal_fields([
                "/transactions/0/description",
                "/transactions/1/description",
                "/transactions/2/description",
            ]),
        );
        changes.credit.locks.push(lock);
        changes
            .credit
            .payments
            .push(PaymentChange::Undone(payment.clone()));
        match period_lock::commit(&self.repositories, changes).await {
            Err(UseCaseError::Repository(RepositoryError::Conflict(code)))
                if code == CREDIT_IN_CHECKED_BILL =>
            {
                Err(self
                    .checked_month(company_id, account_id, &payment)
                    .await?
                    .map_or(
                        UseCaseError::Repository(RepositoryError::Conflict(code)),
                        credit_in_checked_bill,
                    ))
            }
            other => other.map(|_| ()),
        }
    }

    async fn checked_month(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        payment: &BillPayment,
    ) -> Result<Option<NaiveDate>, UseCaseError> {
        let checked = self
            .repositories
            .credit_cards
            .checked_months(company_id, account_id)
            .await?;
        let figures = self
            .repositories
            .credit_cards
            .figures(company_id, payment.card_id)
            .await?;
        Ok(payment.credit_undone_in(&figures, &checked))
    }
}
