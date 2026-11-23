use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::{AccountRepository, AccountView};

pub(crate) struct ListAccountsRequest {
    pub(crate) page: PageRequest,
}

pub(crate) struct ListAccountsResponse {
    pub(crate) data: Vec<AccountView>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListAccountsUseCase {
    account_repository: Arc<dyn AccountRepository>,
}

impl ListAccountsUseCase {
    pub(crate) fn new(account_repository: Arc<dyn AccountRepository>) -> Self {
        Self { account_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListAccountsRequest,
    ) -> Result<ListAccountsResponse, UseCaseError> {
        actor.require("account:read")?;

        let page = self
            .account_repository
            .list(actor.company_id(), &request.page)
            .await?;

        Ok(ListAccountsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::account::purge::{PurgeAccountRequest, PurgeAccountUseCase};
    use crate::application::usecases::support::owner;
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::{Transaction, TransactionDraft};
    use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

    #[tokio::test]
    async fn lists_by_name() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        fake.add_account(cash(company_id, "Caixa B"));
        fake.add_account(cash(company_id, "Caixa A"));
        fake.add_account(cash(Uuid::now_v7(), "Outra"));

        let response = ListAccountsUseCase::new(fake)
            .handle(
                &owner(company_id),
                ListAccountsRequest {
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();

        let names: Vec<_> = response
            .data
            .iter()
            .map(|v| v.account.name().to_string())
            .collect();
        assert_eq!(names, vec!["Caixa A", "Caixa B"]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn has_transactions_follows_the_purge_rule_removed_transactions_included() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let empty = cash(company_id, "Caixa A");
        let used = cash(company_id, "Caixa B");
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

        let listed = ListAccountsUseCase::new(fake.clone())
            .handle(
                &owner(company_id),
                ListAccountsRequest {
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();
        let flags: Vec<_> = listed
            .data
            .iter()
            .map(|v| (v.account.id(), v.balance, v.has_transactions))
            .collect();
        let purge = PurgeAccountUseCase::new(fake.clone());
        let used_purge = purge
            .handle(&owner(company_id), PurgeAccountRequest { id: used.id() })
            .await;
        let empty_purge = purge
            .handle(&owner(company_id), PurgeAccountRequest { id: empty.id() })
            .await;

        assert_eq!(flags, vec![(empty.id(), 0, false), (used.id(), 0, true)]);
        assert!(used_purge.is_err());
        assert!(empty_purge.is_ok());
    }
}
