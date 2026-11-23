use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{BankFields, draft};
use crate::application::repositories::{AccountRepository, AccountView};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Account;

pub(crate) struct RegisterAccountRequest {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) bank: Option<BankFields>,
    pub(crate) opening_balance: i64,
    pub(crate) opening_on: NaiveDate,
}

pub(crate) struct RegisterAccountResponse {
    pub(crate) data: AccountView,
}

pub(crate) struct RegisterAccountUseCase {
    account_repository: Arc<dyn AccountRepository>,
}

impl RegisterAccountUseCase {
    pub(crate) fn new(account_repository: Arc<dyn AccountRepository>) -> Self {
        Self { account_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAccountRequest,
    ) -> Result<RegisterAccountResponse, UseCaseError> {
        actor.require("account:create")?;

        let account = Account::new(
            actor.company_id(),
            draft(
                request.name,
                &request.kind,
                request.bank,
                request.opening_balance,
                request.opening_on,
            )?,
            Utc::now(),
        )?;
        let action =
            ActionPerformed::new(actor, "finance.account.register", "account", account.id())
                .after(snapshot::account(&account));
        accepted(self.account_repository.register(&account, &action).await?)?;

        let balance = account.opening_balance();
        Ok(RegisterAccountResponse {
            data: AccountView {
                account,
                balance,
                has_transactions: false,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{
        invalid_field, is_forbidden, owner, restricted, rule_code,
    };
    use crate::enterprise::entities::tests::date;

    fn request(name: &str, kind: &str, bank: bool) -> RegisterAccountRequest {
        RegisterAccountRequest {
            name: name.into(),
            kind: kind.into(),
            bank: bank.then(|| BankFields {
                bank_code: "001".into(),
                branch: "1234".into(),
                number: "9-9".into(),
            }),
            opening_balance: 10_000,
            opening_on: date("2026-01-01"),
        }
    }

    #[tokio::test]
    async fn registers_an_account_with_its_opening_balance() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();

        let view = RegisterAccountUseCase::new(fake.clone())
            .handle(
                &restricted(company_id, &["account:create"]),
                request("BB", "bank", true),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.balance, 10_000);
        assert!(!view.has_transactions);
        assert_eq!(fake.actions()[0].action, "finance.account.register");
    }

    #[tokio::test]
    async fn refuses_a_name_in_use_bad_bank_details_and_a_missing_permission() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let usecase = RegisterAccountUseCase::new(fake.clone());
        usecase
            .handle(&owner(company_id), request("Caixa", "cash", false))
            .await
            .unwrap();

        let taken = usecase
            .handle(&owner(company_id), request("Caixa", "cash", false))
            .await;
        let bank = usecase
            .handle(&owner(company_id), request("BB", "bank", false))
            .await;
        let kind = usecase
            .handle(&owner(company_id), request("X", "safe", false))
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company_id, &["account:read"]),
                request("Y", "cash", false),
            )
            .await;

        assert_eq!(rule_code(&taken), Some("name_in_use"));
        assert_eq!(invalid_field(&bank), Some("bank"));
        assert_eq!(invalid_field(&kind), Some("kind"));
        assert!(is_forbidden(&forbidden));
    }
}
