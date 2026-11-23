use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::BankFields;
use crate::application::repositories::{AccountRepository, AccountView};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::BankDetails;
use crate::enterprise::value_objects::AccountKind;

pub(crate) struct UpdateAccountRequest {
    pub(crate) id: Uuid,
    pub(crate) name: Option<String>,
    pub(crate) kind: Option<String>,
    pub(crate) bank: Option<Option<BankFields>>,
    pub(crate) opening_balance: Option<i64>,
    pub(crate) opening_on: Option<NaiveDate>,
}

pub(crate) struct UpdateAccountResponse {
    pub(crate) data: AccountView,
}

pub(crate) struct UpdateAccountUseCase {
    account_repository: Arc<dyn AccountRepository>,
}

impl UpdateAccountUseCase {
    pub(crate) fn new(account_repository: Arc<dyn AccountRepository>) -> Self {
        Self { account_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateAccountRequest,
    ) -> Result<UpdateAccountResponse, UseCaseError> {
        actor.require("account:update")?;

        let AccountView {
            mut account,
            balance,
            has_transactions,
        } = self
            .account_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let before = snapshot::account(&account);

        let mut draft = account.draft();
        if let Some(name) = request.name {
            draft.name = name;
        }
        if let Some(kind) = request.kind {
            draft.kind = AccountKind::parse(&kind)?;
        }
        if let Some(bank) = request.bank {
            draft.bank = bank
                .map(|b| BankDetails::new(&b.bank_code, &b.branch, &b.number))
                .transpose()?;
        }
        if let Some(opening_balance) = request.opening_balance {
            draft.opening_balance = opening_balance;
        }
        if let Some(opening_on) = request.opening_on {
            draft.opening_on = opening_on;
        }
        let opening_changed = account.opening_changed(&draft);
        let balance = balance - account.opening_balance() + draft.opening_balance;
        account.update(draft)?;

        let action = ActionPerformed::new(actor, "finance.account.update", "account", account.id())
            .before(before)
            .after(snapshot::account(&account));
        accepted(
            self.account_repository
                .update(&account, opening_changed, &action)
                .await?,
        )?;

        Ok(UpdateAccountResponse {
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
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::{Transaction, TransactionDraft};
    use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

    fn request(id: Uuid) -> UpdateAccountRequest {
        UpdateAccountRequest {
            id,
            name: Some("Caixa novo".into()),
            kind: None,
            bank: None,
            opening_balance: None,
            opening_on: None,
        }
    }

    #[tokio::test]
    async fn renames_and_changes_the_opening_before_the_first_transaction() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());

        let view = UpdateAccountUseCase::new(fake.clone())
            .handle(
                &owner(company_id),
                UpdateAccountRequest {
                    opening_balance: Some(500),
                    ..request(account.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.account.name(), "Caixa novo");
        assert_eq!(view.balance, 500);
    }

    #[tokio::test]
    async fn keeps_the_opening_once_there_is_a_transaction() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());
        fake.add_transaction(
            Transaction::new(
                company_id,
                TransactionDraft {
                    account_id: account.id(),
                    direction: CashDirection::In,
                    amount: 10,
                    occurred_on: date("2026-02-01"),
                    description: "x".into(),
                    origin: TransactionOrigin::Transfer(Uuid::now_v7()),
                },
                Utc::now(),
            )
            .unwrap(),
        );
        let usecase = UpdateAccountUseCase::new(fake.clone());

        let locked = usecase
            .handle(
                &owner(company_id),
                UpdateAccountRequest {
                    opening_on: Some(date("2025-01-01")),
                    ..request(account.id())
                },
            )
            .await;
        let renamed = usecase
            .handle(&owner(company_id), request(account.id()))
            .await;

        assert_eq!(rule_code(&locked), Some("account_has_transactions"));
        assert_eq!(renamed.unwrap().data.balance, 10);
    }

    #[tokio::test]
    async fn the_response_says_whether_the_account_has_transactions_removed_ones_included() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let empty = cash(company_id, "Caixa");
        let used = cash(company_id, "Banco");
        fake.add_account(empty.clone());
        fake.add_account(used.clone());
        let mut removed = Transaction::new(
            company_id,
            TransactionDraft {
                account_id: used.id(),
                direction: CashDirection::In,
                amount: 10,
                occurred_on: date("2026-02-01"),
                description: "x".into(),
                origin: TransactionOrigin::Transfer(Uuid::now_v7()),
            },
            Utc::now(),
        )
        .unwrap();
        removed.remove(Utc::now());
        fake.add_transaction(removed);
        let usecase = UpdateAccountUseCase::new(fake.clone());

        let of_empty = usecase
            .handle(&owner(company_id), request(empty.id()))
            .await
            .unwrap()
            .data;
        let of_used = usecase
            .handle(
                &owner(company_id),
                UpdateAccountRequest {
                    name: Some("Banco novo".into()),
                    ..request(used.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert!(!of_empty.has_transactions);
        assert!(of_used.has_transactions);
        assert_eq!(of_used.balance, 0);
    }
}
