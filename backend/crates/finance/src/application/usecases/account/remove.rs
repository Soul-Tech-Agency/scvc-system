use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{AccountRepository, AccountView};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::value_objects::rules::account_has_balance;

pub(crate) struct RemoveAccountRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveAccountResponse {
    pub(crate) data: AccountView,
}

pub(crate) struct RemoveAccountUseCase {
    account_repository: Arc<dyn AccountRepository>,
}

impl RemoveAccountUseCase {
    pub(crate) fn new(account_repository: Arc<dyn AccountRepository>) -> Self {
        Self { account_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAccountRequest,
    ) -> Result<RemoveAccountResponse, UseCaseError> {
        actor.require("account:delete")?;

        let AccountView {
            mut account,
            balance,
            has_transactions,
        } = self
            .account_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if balance != 0 {
            return Err(account_has_balance().into());
        }
        let before = snapshot::account(&account);
        account.remove(Utc::now());

        let action = ActionPerformed::new(actor, "finance.account.remove", "account", account.id())
            .before(before)
            .after(snapshot::account(&account));
        accepted(self.account_repository.remove(&account, &action).await?)?;

        Ok(RemoveAccountResponse {
            data: AccountView {
                account,
                balance,
                has_transactions,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner, rule_code};
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::{Account, AccountDraft};
    use crate::enterprise::value_objects::AccountKind;

    #[tokio::test]
    async fn removes_only_with_a_zero_balance() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let empty = cash(company_id, "Caixa");
        let full = Account::new(
            company_id,
            AccountDraft {
                name: "Cofre".into(),
                kind: AccountKind::Cash,
                bank: None,
                opening_balance: 100,
                opening_on: date("2026-01-01"),
            },
            Utc::now(),
        )
        .unwrap();
        fake.add_account(empty.clone());
        fake.add_account(full.clone());
        let usecase = RemoveAccountUseCase::new(fake.clone());

        let removed = usecase
            .handle(&owner(company_id), RemoveAccountRequest { id: empty.id() })
            .await;
        let again = usecase
            .handle(&owner(company_id), RemoveAccountRequest { id: empty.id() })
            .await;
        let refused = usecase
            .handle(&owner(company_id), RemoveAccountRequest { id: full.id() })
            .await;

        assert!(removed.unwrap().data.account.deleted_at().is_some());
        assert!(is_not_found(&again));
        assert_eq!(rule_code(&refused), Some("account_has_balance"));
    }

    #[tokio::test]
    async fn the_removed_account_says_whether_it_has_transactions() {
        use crate::enterprise::entities::{Transaction, TransactionDraft};
        use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let used = cash(company_id, "Banco");
        let empty = cash(company_id, "Caixa");
        fake.add_account(used.clone());
        fake.add_account(empty.clone());
        let transfer = Uuid::now_v7();
        for direction in [CashDirection::In, CashDirection::Out] {
            fake.add_transaction(
                Transaction::new(
                    company_id,
                    TransactionDraft {
                        account_id: used.id(),
                        direction,
                        amount: 10,
                        occurred_on: date("2026-02-01"),
                        description: "x".into(),
                        origin: TransactionOrigin::Transfer(transfer),
                    },
                    Utc::now(),
                )
                .unwrap(),
            );
        }
        let usecase = RemoveAccountUseCase::new(fake.clone());

        let of_used = usecase
            .handle(&owner(company_id), RemoveAccountRequest { id: used.id() })
            .await
            .unwrap()
            .data;
        let of_empty = usecase
            .handle(&owner(company_id), RemoveAccountRequest { id: empty.id() })
            .await
            .unwrap()
            .data;

        assert!(of_used.account.deleted_at().is_some());
        assert!(of_used.has_transactions);
        assert!(!of_empty.has_transactions);
    }
}
