use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{credit_lock, open_changed};
use crate::application::repositories::traits::credit_card_repository::{
    BILL_OPEN_CHANGED, BillPaymentView, PaymentChange,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::{hidden_partners, sees_payroll};
use crate::application::usecases::period_lock;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{
    Ports, Repositories, attempt_of, invalid, record_removed, rule,
};
use crate::enterprise::entities::credit_card::BillPayment;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::format_date;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct PayCardBillRequest {
    pub bill_id: Uuid,
    pub account_id: Uuid,
    /// Without the interest.
    pub amount: i64,
    pub paid_on: NaiveDate,
    /// What the screen showed as open.
    pub expected_open_amount: i64,
    pub interest: i64,
    pub interest_category_id: Option<Uuid>,
    pub retry: Option<RequestKey>,
}

pub struct PayCardBillResponse {
    pub data: BillPaymentView,
    /// The payment an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct PayCardBillUseCase {
    repositories: Repositories,
    ports: Ports,
}

/// Only who reads the bill, without Folha, learns that its documents are restricted.
fn warns_of_payroll(actor: &Actor) -> bool {
    actor.has("title:read") && !sees_payroll(actor)
}

impl PayCardBillUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PayCardBillRequest,
    ) -> Result<PayCardBillResponse, UseCaseError> {
        actor.require("settlement:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        let (data, replayed) = match outcome {
            Outcome::Saved(payment) => (payment, false),
            Outcome::Replayed(id) => (self.saved(actor, id).await?, true),
        };
        Ok(PayCardBillResponse { data, replayed })
    }

    /// The payment a replay shows. It never changes; only who reads the bill learns whether its
    /// receipt came since.
    async fn saved(&self, actor: &Actor, id: Uuid) -> Result<BillPaymentView, UseCaseError> {
        let repository = &self.repositories.credit_cards;
        let payment = repository
            .payment(actor.company_id(), id)
            .await?
            .ok_or_else(record_removed)?;
        let hidden_partners = hidden_partners(self.ports.partners.as_ref(), actor).await?;
        let mut view = repository
            .bill(actor.company_id(), payment.bill_id, &hidden_partners)
            .await?
            .and_then(|detail| detail.payments.into_iter().find(|view| view.id == id))
            .filter(|view| !view.reversed)
            .ok_or_else(record_removed)?;
        if !actor.has("title:read") {
            view.missing_receipt = true;
        }
        view.documents_restricted &= warns_of_payroll(actor);
        Ok(view)
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &PayCardBillRequest,
        attempt: Option<&Attempt>,
    ) -> Result<BillPaymentView, UseCaseError> {
        capped_money("amount", request.amount)?;
        capped_money("interest", request.interest)?;
        if request.amount <= 0 {
            return Err(invalid("amount", "O valor deve ser maior que zero."));
        }
        let company_id = actor.company_id();
        let detail = self
            .repositories
            .credit_cards
            .bill(company_id, request.bill_id, &[])
            .await?
            .ok_or(UseCaseError::NotFound("card_bill"))?;
        let bill = detail.bill.figures;
        let card = self
            .repositories
            .cards
            .find(company_id, bill.bill.card_id)
            .await?
            .ok_or(UseCaseError::NotFound("card_bill"))?;
        let lock = credit_lock(&card);
        let own_account_id = card
            .credit
            .ok_or(UseCaseError::NotFound("card_bill"))?
            .card
            .account_id();
        let account = self
            .repositories
            .accounts
            .find(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if account.kind() == AccountKind::Card {
            return Err(invalid(
                "account_id",
                "Escolha uma conta do tipo Banco ou Caixa.",
            ));
        }
        account.check_date(request.paid_on, "paid_on")?;
        let interest_category = self.interest_category(actor, request).await?;
        if bill.open_amount != request.expected_open_amount {
            return Err(open_changed());
        }
        if request.amount > bill.open_amount {
            return Err(rule(
                "card_bill_overpaid",
                "O valor passa do que falta pagar desta fatura.",
            ));
        }

        let payment_id = Uuid::now_v7();
        let named = format!(
            "da fatura {}, vencimento {}",
            detail.bill.card_name,
            format_date(bill.bill.due_on)
        );
        let side = |account_id, direction, amount, description: &str, origin| {
            Transaction::new(TransactionDraft {
                company_id,
                account_id,
                direction,
                amount,
                occurred_on: request.paid_on,
                description,
                origin,
            })
        };
        let paying = format!("Pagamento {named}");
        let origin = TransactionOrigin::CardBill(payment_id);
        let bank = side(
            account.id(),
            CashDirection::Out,
            request.amount,
            &paying,
            origin,
        )?;
        let on_card = side(
            own_account_id,
            CashDirection::In,
            request.amount,
            &paying,
            origin,
        )?;
        let interest = interest_category
            .map(|category_id| {
                side(
                    account.id(),
                    CashDirection::Out,
                    request.interest,
                    &format!("Juros {named}"),
                    TransactionOrigin::Manual(category_id),
                )
            })
            .transpose()?;
        let payment = BillPayment {
            id: payment_id,
            company_id,
            card_id: bill.bill.card_id,
            bill_id: bill.bill.id,
            amount: request.amount,
            paid_on: request.paid_on,
            bank_transaction_id: bank.id(),
            card_transaction_id: on_card.id(),
            interest_transaction_id: interest.as_ref().map(Transaction::id),
            created_at: Utc::now(),
            reversed_at: None,
        };

        let action = ActionPerformed::new(
            actor,
            "finance.card_bill.pay",
            "card_bill_payment",
            payment.id,
        )
        .after(json!({
            "bill_id": payment.bill_id,
            "amount": payment.amount,
            "paid_on": payment.paid_on,
            "out": transaction_json(&bank),
            "in": transaction_json(&on_card),
            "interest": interest.as_ref().map(transaction_json),
        }))
        .personal_fields([
            "/out/description",
            "/in/description",
            "/interest/description",
        ]);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), payment_id));
        changes.credit.locks.push(lock);
        changes.credit.payments.push(PaymentChange::Paid {
            payment,
            expected_open_amount: request.expected_open_amount,
        });
        changes.transactions.extend(
            [Some(bank), Some(on_card), interest]
                .into_iter()
                .flatten()
                .map(Stored::New),
        );
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(|error| match &error {
                UseCaseError::Repository(RepositoryError::Conflict(code))
                    if code == BILL_OPEN_CHANGED =>
                {
                    open_changed()
                }
                _ => error,
            })?;

        Ok(BillPaymentView {
            id: payment_id,
            amount: request.amount,
            interest: request.interest,
            paid_on: request.paid_on,
            account_id: account.id(),
            account_name: account.name().to_string(),
            reversed: false,
            missing_receipt: true,
            documents_restricted: detail.payroll && warns_of_payroll(actor),
        })
    }

    /// The interest is a manual expense of its category; `None` without interest.
    async fn interest_category(
        &self,
        actor: &Actor,
        request: &PayCardBillRequest,
    ) -> Result<Option<Uuid>, UseCaseError> {
        if request.interest < 0 {
            return Err(invalid("interest", "Os juros não podem ser negativos."));
        }
        match (request.interest, request.interest_category_id) {
            (0, None) => Ok(None),
            (0, Some(_)) => Err(invalid("interest", "Informe o valor dos juros.")),
            (_, None) => Err(invalid(
                "interest_category_id",
                "Escolha a categoria dos juros.",
            )),
            (_, Some(category_id)) => {
                let category = self
                    .repositories
                    .categories
                    .find(actor.company_id(), category_id)
                    .await?
                    .ok_or(UseCaseError::NotFound("category"))?;
                CashDirection::Out.check_category(category.kind())?;
                Ok(Some(category.id()))
            }
        }
    }
}
