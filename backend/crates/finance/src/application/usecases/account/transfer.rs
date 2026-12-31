use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::period_lock;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{Repositories, attempt_of, invalid, record_removed};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct TransferBetweenAccountsRequest {
    pub from_account_id: Uuid,
    pub to_account_id: Uuid,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: String,
    pub retry: Option<RequestKey>,
}

impl TransferBetweenAccountsRequest {
    /// The outgoing side, then the incoming one.
    fn sides(
        &self,
        company_id: Uuid,
        transfer_id: Uuid,
    ) -> Result<(Transaction, Transaction), DomainError> {
        let side = |account_id, direction| {
            Transaction::new(TransactionDraft {
                company_id,
                account_id,
                direction,
                amount: self.amount,
                occurred_on: self.occurred_on,
                description: &self.description,
                origin: TransactionOrigin::Transfer(transfer_id),
            })
        };
        Ok((
            side(self.from_account_id, CashDirection::Out)?,
            side(self.to_account_id, CashDirection::In)?,
        ))
    }
}

pub struct Transfer {
    pub transfer_id: Uuid,
    pub outgoing: Transaction,
    pub incoming: Transaction,
    /// `None` for an account purged since.
    pub from_account_name: Option<String>,
    pub to_account_name: Option<String>,
}

pub struct TransferBetweenAccountsResponse {
    pub data: Transfer,
    /// The transfer an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct TransferBetweenAccountsUseCase {
    repositories: Repositories,
}

impl TransferBetweenAccountsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: TransferBetweenAccountsRequest,
    ) -> Result<TransferBetweenAccountsResponse, UseCaseError> {
        actor.require("transaction:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        let (data, replayed) = match outcome {
            Outcome::Saved(transfer) => (transfer, false),
            Outcome::Replayed(id) => (self.saved(actor, &request, id).await?, true),
        };
        Ok(TransferBetweenAccountsResponse { data, replayed })
    }

    /// The transfer a replay shows: as it is now with `transaction:read`, and as it was
    /// registered without it.
    async fn saved(
        &self,
        actor: &Actor,
        request: &TransferBetweenAccountsRequest,
        transfer_id: Uuid,
    ) -> Result<Transfer, UseCaseError> {
        let sides = self
            .repositories
            .transactions
            .of_transfer(actor.company_id(), transfer_id)
            .await?;
        let side = |direction| {
            sides
                .iter()
                .find(|side| side.direction() == direction)
                .cloned()
                .ok_or_else(record_removed)
        };
        let mut outgoing = side(CashDirection::Out)?;
        let mut incoming = side(CashDirection::In)?;
        if !actor.has("transaction:read") {
            let registered = request.sides(actor.company_id(), transfer_id)?;
            outgoing = outgoing.as_registered(registered.0);
            incoming = incoming.as_registered(registered.1);
        }
        Ok(Transfer {
            transfer_id,
            from_account_name: self.account_name(actor, outgoing.account_id()).await?,
            to_account_name: self.account_name(actor, incoming.account_id()).await?,
            outgoing,
            incoming,
        })
    }

    async fn account_name(&self, actor: &Actor, id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(self
            .repositories
            .accounts
            .find_any(actor.company_id(), id)
            .await?
            .map(|account| account.name().to_string()))
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &TransferBetweenAccountsRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Transfer, UseCaseError> {
        capped_money("amount", request.amount)?;

        let from = self
            .repositories
            .accounts
            .find(actor.company_id(), request.from_account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if request.to_account_id == from.id() {
            return Err(invalid(
                "to_account_id",
                "Escolha uma conta de destino diferente da de origem.",
            ));
        }
        let to = self
            .repositories
            .accounts
            .find(actor.company_id(), request.to_account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        from.check_date(request.occurred_on, "occurred_on")?;
        to.check_date(request.occurred_on, "occurred_on")?;

        let transfer_id = Uuid::now_v7();
        let (outgoing, incoming) = request.sides(actor.company_id(), transfer_id)?;

        let action = ActionPerformed::new(actor, "finance.account.transfer", "account", from.id())
            .after(json!({
                "transfer_id": transfer_id,
                "out": transaction_json(&outgoing),
                "in": transaction_json(&incoming),
            }))
            .personal_fields(["/out/description", "/in/description"]);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), transfer_id));
        changes.transactions.push(Stored::New(outgoing.clone()));
        changes.transactions.push(Stored::New(incoming.clone()));
        period_lock::commit(&self.repositories, changes).await?;

        Ok(Transfer {
            transfer_id,
            outgoing,
            incoming,
            from_account_name: Some(from.name().to_string()),
            to_account_name: Some(to.name().to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, personal_values};
    use crate::enterprise::value_objects::calendar::today;

    fn request(from: Uuid, to: Uuid, occurred_on: &str) -> TransferBetweenAccountsRequest {
        TransferBetweenAccountsRequest {
            retry: None,
            from_account_id: from,
            to_account_id: to,
            amount: 50_000,
            occurred_on: date(occurred_on),
            description: "Depósito do caixa".to_string(),
        }
    }

    #[tokio::test]
    async fn moves_money_with_two_sides_of_the_same_transfer() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 100_000);
        let bank = kit.account("Sicredi", 0);

        let transfer = TransferBetweenAccountsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["transaction:create"]),
                request(cash.id(), bank.id(), "2026-03-10"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(transfer.outgoing.direction(), CashDirection::Out);
        assert_eq!(transfer.outgoing.account_id(), cash.id());
        assert_eq!(transfer.incoming.account_id(), bank.id());
        assert_eq!(
            transfer.incoming.origin(),
            TransactionOrigin::Transfer(transfer.transfer_id)
        );
        assert_eq!(kit.store.state().transactions.len(), 2);
        assert_eq!(kit.store.action_names(), ["finance.account.transfer"]);
    }

    #[tokio::test]
    async fn ac_16_paying_the_bill_is_a_transfer_from_a_bank_account_to_the_card() {
        let kit = Kit::new();
        let bank = kit.bank_account("Sicredi", 100_000);
        let card = kit.card_account("Cartão Visa", -30_000);

        TransferBetweenAccountsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["transaction:create"]),
                request(bank.id(), card.id(), "2026-03-10"),
            )
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.transactions.len(), 2);
        assert!(
            state
                .transactions
                .iter()
                .any(|t| t.account_id() == card.id()
                    && t.direction() == CashDirection::In
                    && t.amount() == 50_000)
        );
    }

    #[tokio::test]
    async fn rejects_the_same_account_a_date_before_an_opening_and_another_company() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 0);
        let bank = kit.account("Sicredi", 0);
        let other = Kit::new().account("Outra", 0);
        let usecase = TransferBetweenAccountsUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(cash.id(), cash.id(), "2026-03-10"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to_account_id",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(cash.id(), bank.id(), "2025-12-31"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "occurred_on",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(cash.id(), other.id(), "2026-03-10"))
                .await,
            Err(UseCaseError::NotFound("account"))
        ));
    }

    #[tokio::test]
    async fn no_transfer_after_today() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 0);
        let bank = kit.account("Sicredi", 0);
        let request = TransferBetweenAccountsRequest {
            occurred_on: today() + Duration::days(1),
            ..request(cash.id(), bank.id(), "2026-03-10")
        };

        assert!(matches!(
            TransferBetweenAccountsUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), request)
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "occurred_on",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn requires_transaction_create() {
        let kit = Kit::new();

        assert!(matches!(
            TransferBetweenAccountsUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["account:update"]),
                    request(Uuid::now_v7(), Uuid::now_v7(), "2026-03-10")
                )
                .await,
            Err(UseCaseError::Forbidden("transaction:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_of_both_sides_as_personal() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 100_000);
        let bank = kit.account("Sicredi", 0);

        TransferBetweenAccountsUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request(cash.id(), bank.id(), "2026-03-10"))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(
            action.personal_fields,
            ["/out/description", "/in/description"]
        );
        assert_eq!(
            personal_values(action),
            ["Depósito do caixa", "Depósito do caixa"]
        );
        assert!(action.subject_ids.is_empty());
    }
}
