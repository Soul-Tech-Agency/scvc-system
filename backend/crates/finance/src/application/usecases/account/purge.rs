use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{AccountRepository, AccountView};
use crate::application::usecases::{accepted, snapshot};

pub(crate) struct PurgeAccountRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgeAccountResponse {
    pub(crate) data: AccountView,
}

pub(crate) struct PurgeAccountUseCase {
    account_repository: Arc<dyn AccountRepository>,
}

impl PurgeAccountUseCase {
    pub(crate) fn new(account_repository: Arc<dyn AccountRepository>) -> Self {
        Self { account_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgeAccountRequest,
    ) -> Result<PurgeAccountResponse, UseCaseError> {
        actor.require_owner()?;

        let view = self
            .account_repository
            .find_including_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;

        let action =
            ActionPerformed::new(actor, "finance.account.purge", "account", view.account.id())
                .before(snapshot::account(&view.account));
        accepted(
            self.account_repository
                .purge(&view.account, &action)
                .await?,
        )?;

        Ok(PurgeAccountResponse { data: view })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::{Transaction, TransactionDraft};
    use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

    #[tokio::test]
    async fn purges_an_account_without_transactions_for_the_owner_only() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let empty = cash(company_id, "Caixa");
        let used = cash(company_id, "Cofre");
        fake.add_account(empty.clone());
        fake.add_account(used.clone());
        let mut removed = Transaction::new(
            company_id,
            TransactionDraft {
                account_id: used.id(),
                direction: CashDirection::In,
                amount: 1,
                occurred_on: date("2026-02-01"),
                description: "x".into(),
                origin: TransactionOrigin::Transfer(Uuid::now_v7()),
            },
            Utc::now(),
        )
        .unwrap();
        removed.remove(Utc::now());
        fake.add_transaction(removed);
        let usecase = PurgeAccountUseCase::new(fake.clone());

        let forbidden = usecase
            .handle(
                &restricted(company_id, &["account:delete"]),
                PurgeAccountRequest { id: empty.id() },
            )
            .await;
        let purged = usecase
            .handle(&owner(company_id), PurgeAccountRequest { id: empty.id() })
            .await;
        let refused = usecase
            .handle(&owner(company_id), PurgeAccountRequest { id: used.id() })
            .await;

        assert!(is_forbidden(&forbidden));
        assert!(purged.is_ok());
        assert_eq!(rule_code(&refused), Some("account_has_transactions"));
    }
}
