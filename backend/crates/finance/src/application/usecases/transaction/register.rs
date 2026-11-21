use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{
    AccountRepository, CategoryRepository, TransactionRepository,
};
use crate::application::usecases::{accepted, checked_category, snapshot};
use crate::enterprise::entities::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::rules::transaction_before_opening;
use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

pub(crate) struct RegisterTransactionRequest {
    pub(crate) account_id: Uuid,
    pub(crate) direction: String,
    pub(crate) amount: i64,
    pub(crate) occurred_on: NaiveDate,
    pub(crate) description: String,
    pub(crate) category_id: Uuid,
}

pub(crate) struct RegisterTransactionResponse {
    pub(crate) data: Transaction,
}

pub(crate) struct RegisterTransactionUseCase {
    transaction_repository: Arc<dyn TransactionRepository>,
    account_repository: Arc<dyn AccountRepository>,
    category_repository: Arc<dyn CategoryRepository>,
}

impl RegisterTransactionUseCase {
    pub(crate) fn new(
        transaction_repository: Arc<dyn TransactionRepository>,
        account_repository: Arc<dyn AccountRepository>,
        category_repository: Arc<dyn CategoryRepository>,
    ) -> Self {
        Self {
            transaction_repository,
            account_repository,
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTransactionRequest,
    ) -> Result<RegisterTransactionResponse, UseCaseError> {
        actor.require("transaction:create")?;

        let direction = CashDirection::parse(&request.direction)?;
        let transaction = Transaction::new(
            actor.company_id(),
            TransactionDraft {
                account_id: request.account_id,
                direction,
                amount: request.amount,
                occurred_on: request.occurred_on,
                description: request.description,
                origin: TransactionOrigin::Manual(request.category_id),
            },
            Utc::now(),
        )?;
        let account = self
            .account_repository
            .find(actor.company_id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if transaction.occurred_on() < account.account.opening_on() {
            return Err(transaction_before_opening().into());
        }
        checked_category(
            self.category_repository.as_ref(),
            actor,
            request.category_id,
            direction.category_kind(),
        )
        .await?;

        let action = ActionPerformed::new(
            actor,
            "finance.transaction.register",
            "transaction",
            transaction.id(),
        )
        .after(snapshot::transaction(&transaction));
        accepted(
            self.transaction_repository
                .register(std::slice::from_ref(&transaction), &action)
                .await?,
        )?;

        Ok(RegisterTransactionResponse { data: transaction })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::ensure_categories;
    use crate::application::usecases::support::{is_not_found, owner, rule_code};
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::SystemCategory;

    async fn category(fake: &FakeFinance, company_id: Uuid, key: SystemCategory) -> Uuid {
        ensure_categories(fake, &shared_kernel::Actor::system(None, company_id))
            .await
            .unwrap();
        fake.state()
            .categories
            .iter()
            .find(|c| c.company_id() == company_id && c.system_key() == Some(key))
            .unwrap()
            .id()
    }

    fn request(
        account_id: Uuid,
        direction: &str,
        category_id: Uuid,
        on: &str,
    ) -> RegisterTransactionRequest {
        RegisterTransactionRequest {
            account_id,
            direction: direction.into(),
            amount: 1_500,
            occurred_on: date(on),
            description: "Conta de luz".into(),
            category_id,
        }
    }

    #[tokio::test]
    async fn registers_a_manual_transaction_with_a_category_of_its_kind() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());
        let freight = category(&fake, company_id, SystemCategory::Freight).await;
        let usecase = RegisterTransactionUseCase::new(fake.clone(), fake.clone(), fake.clone());

        let out = usecase
            .handle(
                &owner(company_id),
                request(account.id(), "out", freight, "2026-02-01"),
            )
            .await;
        let mismatch = usecase
            .handle(
                &owner(company_id),
                request(account.id(), "in", freight, "2026-02-01"),
            )
            .await;
        let early = usecase
            .handle(
                &owner(company_id),
                request(account.id(), "out", freight, "2025-12-31"),
            )
            .await;
        let unknown = usecase
            .handle(
                &owner(company_id),
                request(account.id(), "out", Uuid::now_v7(), "2026-02-01"),
            )
            .await;

        assert_eq!(
            out.unwrap().data.origin(),
            TransactionOrigin::Manual(freight)
        );
        assert_eq!(rule_code(&mismatch), Some("category_kind_mismatch"));
        assert_eq!(rule_code(&early), Some("transaction_before_opening"));
        assert!(is_not_found(&unknown));
        assert_eq!(fake.transactions().len(), 1);
    }
}
