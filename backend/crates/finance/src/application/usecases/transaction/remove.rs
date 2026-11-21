use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::TransactionRepository;
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Transaction;
use crate::enterprise::value_objects::TransactionOrigin;
use crate::enterprise::value_objects::rules::transaction_from_settlement;

pub(crate) struct RemoveTransactionRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveTransactionResponse {
    pub(crate) data: Transaction,
}

pub(crate) struct RemoveTransactionUseCase {
    transaction_repository: Arc<dyn TransactionRepository>,
}

impl RemoveTransactionUseCase {
    pub(crate) fn new(transaction_repository: Arc<dyn TransactionRepository>) -> Self {
        Self {
            transaction_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTransactionRequest,
    ) -> Result<RemoveTransactionResponse, UseCaseError> {
        actor.require("transaction:delete")?;

        let transaction = self
            .transaction_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        let mut removing = match transaction.origin() {
            TransactionOrigin::Settlement(_) => return Err(transaction_from_settlement().into()),
            TransactionOrigin::Manual(_) => vec![transaction.clone()],
            TransactionOrigin::Transfer(_) => {
                self.transaction_repository
                    .find_by_origin(actor.company_id(), transaction.origin())
                    .await?
            }
        };
        let before: Vec<_> = removing.iter().map(snapshot::transaction).collect();
        let now = Utc::now();
        removing.iter_mut().for_each(|t| t.remove(now));

        let action = ActionPerformed::new(
            actor,
            "finance.transaction.remove",
            "transaction",
            transaction.id(),
        )
        .before(serde_json::Value::Array(before))
        .after(serde_json::Value::Array(
            removing.iter().map(snapshot::transaction).collect(),
        ));
        accepted(
            self.transaction_repository
                .remove(&removing, &action)
                .await?,
        )?;

        let data = removing
            .into_iter()
            .find(|t| t.id() == transaction.id())
            .ok_or(UseCaseError::NotFound("transaction"))?;
        Ok(RemoveTransactionResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::enterprise::entities::TransactionDraft;
    use crate::enterprise::value_objects::CashDirection;

    fn transaction(
        company_id: Uuid,
        direction: CashDirection,
        origin: TransactionOrigin,
    ) -> Transaction {
        Transaction::new(
            company_id,
            TransactionDraft {
                account_id: Uuid::now_v7(),
                direction,
                amount: 100,
                occurred_on: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
                description: "x".into(),
                origin,
            },
            Utc::now(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn removing_a_side_of_a_transfer_removes_both() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let transfer = TransactionOrigin::Transfer(Uuid::now_v7());
        let out = transaction(company_id, CashDirection::Out, transfer);
        fake.add_transaction(out.clone());
        fake.add_transaction(transaction(company_id, CashDirection::In, transfer));

        RemoveTransactionUseCase::new(fake.clone())
            .handle(
                &owner(company_id),
                RemoveTransactionRequest { id: out.id() },
            )
            .await
            .unwrap();

        assert!(fake.transactions().iter().all(|t| t.deleted_at().is_some()));
    }

    #[tokio::test]
    async fn a_settlement_transaction_is_removed_only_with_its_settlement() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let paid = transaction(
            company_id,
            CashDirection::Out,
            TransactionOrigin::Settlement(Uuid::now_v7()),
        );
        fake.add_transaction(paid.clone());

        let result = RemoveTransactionUseCase::new(fake.clone())
            .handle(
                &owner(company_id),
                RemoveTransactionRequest { id: paid.id() },
            )
            .await;

        assert_eq!(rule_code(&result), Some("transaction_from_settlement"));
    }
}
