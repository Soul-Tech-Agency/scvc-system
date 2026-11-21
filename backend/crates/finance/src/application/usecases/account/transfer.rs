use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{AccountRepository, TransactionRepository};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::rules::transaction_before_opening;
use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

pub(crate) struct TransferBetweenAccountsRequest {
    pub(crate) from_account_id: Uuid,
    pub(crate) to_account_id: Uuid,
    pub(crate) amount: i64,
    pub(crate) occurred_on: NaiveDate,
    pub(crate) description: String,
}

pub(crate) struct TransferBetweenAccountsResponse {
    pub(crate) data: Vec<Transaction>,
}

pub(crate) struct TransferBetweenAccountsUseCase {
    account_repository: Arc<dyn AccountRepository>,
    transaction_repository: Arc<dyn TransactionRepository>,
}

impl TransferBetweenAccountsUseCase {
    pub(crate) fn new(
        account_repository: Arc<dyn AccountRepository>,
        transaction_repository: Arc<dyn TransactionRepository>,
    ) -> Self {
        Self {
            account_repository,
            transaction_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: TransferBetweenAccountsRequest,
    ) -> Result<TransferBetweenAccountsResponse, UseCaseError> {
        actor.require("transaction:create")?;

        if request.from_account_id == request.to_account_id {
            return Err(DomainError::invalid(
                "to_account_id",
                "Escolha uma conta diferente da de origem.",
            )
            .into());
        }
        for id in [request.from_account_id, request.to_account_id] {
            let view = self
                .account_repository
                .find(actor.company_id(), id)
                .await?
                .ok_or(UseCaseError::NotFound("account"))?;
            if request.occurred_on < view.account.opening_on() {
                return Err(transaction_before_opening().into());
            }
        }

        let transfer_id = Uuid::now_v7();
        let now = Utc::now();
        let side = |account_id, direction| {
            Transaction::new(
                actor.company_id(),
                TransactionDraft {
                    account_id,
                    direction,
                    amount: request.amount,
                    occurred_on: request.occurred_on,
                    description: request.description.clone(),
                    origin: TransactionOrigin::Transfer(transfer_id),
                },
                now,
            )
        };
        let transactions = vec![
            side(request.from_account_id, CashDirection::Out)?,
            side(request.to_account_id, CashDirection::In)?,
        ];

        let action =
            ActionPerformed::new(actor, "finance.account.transfer", "transfer", transfer_id).after(
                serde_json::Value::Array(transactions.iter().map(snapshot::transaction).collect()),
            );
        accepted(
            self.transaction_repository
                .register(&transactions, &action)
                .await?,
        )?;

        Ok(TransferBetweenAccountsResponse { data: transactions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, is_not_found, owner, rule_code};
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;

    fn request(from: Uuid, to: Uuid, occurred_on: &str) -> TransferBetweenAccountsRequest {
        TransferBetweenAccountsRequest {
            from_account_id: from,
            to_account_id: to,
            amount: 5_000,
            occurred_on: date(occurred_on),
            description: "Depósito".into(),
        }
    }

    #[tokio::test]
    async fn creates_two_sides_with_the_same_transfer_id() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let (a, b) = (cash(company_id, "A"), cash(company_id, "B"));
        fake.add_account(a.clone());
        fake.add_account(b.clone());

        let sides = TransferBetweenAccountsUseCase::new(fake.clone(), fake.clone())
            .handle(&owner(company_id), request(a.id(), b.id(), "2026-02-01"))
            .await
            .unwrap()
            .data;

        assert_eq!(sides[0].direction(), CashDirection::Out);
        assert_eq!(sides[1].direction(), CashDirection::In);
        assert_eq!(sides[0].origin(), sides[1].origin());
        assert_eq!(fake.transactions().len(), 2);
    }

    #[tokio::test]
    async fn refuses_the_same_account_a_date_before_opening_and_an_unknown_account() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let (a, b) = (cash(company_id, "A"), cash(company_id, "B"));
        fake.add_account(a.clone());
        fake.add_account(b.clone());
        let usecase = TransferBetweenAccountsUseCase::new(fake.clone(), fake.clone());

        let same = usecase
            .handle(&owner(company_id), request(a.id(), a.id(), "2026-02-01"))
            .await;
        let early = usecase
            .handle(&owner(company_id), request(a.id(), b.id(), "2025-12-31"))
            .await;
        let unknown = usecase
            .handle(
                &owner(company_id),
                request(a.id(), Uuid::now_v7(), "2026-02-01"),
            )
            .await;

        assert_eq!(invalid_field(&same), Some("to_account_id"));
        assert_eq!(rule_code(&early), Some("transaction_before_opening"));
        assert!(is_not_found(&unknown));
    }
}
