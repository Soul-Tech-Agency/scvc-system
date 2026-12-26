use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, PeriodScope, UseCaseError};
use uuid::Uuid;

use super::{
    BankInput, NAME_IN_USE, PERSONAL_FIELDS, account_json, check_new_kind, check_without_card,
    has_card, name_in_use,
};
use crate::application::repositories::traits::account_repository::{AccountCloseView, AccountView};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::account_of_card;
use crate::application::usecases::period_lock;
use crate::application::usecases::{Repositories, conflict};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::statement_mode::StatementMode;

const OWNER_ONLY: &str =
    "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos.";

pub struct UpdateAccountRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub bank: Option<Option<BankInput>>,
    pub opening_balance: Option<i64>,
    pub opening_on: Option<NaiveDate>,
}

pub struct UpdateAccountResponse {
    pub data: AccountView,
    pub first_transaction_on: Option<NaiveDate>,
}

pub struct UpdateAccountUseCase {
    repositories: Repositories,
}

impl UpdateAccountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateAccountRequest,
    ) -> Result<UpdateAccountResponse, UseCaseError> {
        actor.require("account:update")?;

        let view = self
            .repositories
            .accounts
            .view(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if view.has_bills {
            return Err(account_of_card());
        }
        let mut account = view.account.clone();

        if let Some(name) = &request.name {
            account.rename(name)?;
            if account.name() != view.account.name()
                && self
                    .repositories
                    .accounts
                    .name_taken(actor.company_id(), account.name(), Some(account.id()))
                    .await?
            {
                return Err(conflict("account_name_in_use", NAME_IN_USE));
            }
        }
        let kind = match &request.kind {
            Some(kind) => kind.parse::<AccountKind>()?,
            None => account.kind(),
        };
        if kind != account.kind() {
            check_new_kind(kind)?;
        }
        let bank = match &request.bank {
            Some(bank) => bank.as_ref().map(BankInput::details).transpose()?,
            None => account.bank().cloned(),
        };
        let opening_balance = request.opening_balance.unwrap_or(account.opening_balance());
        let opening_on = request.opening_on.unwrap_or(account.opening_on());
        let first_transaction_on = self
            .repositories
            .accounts
            .first_transaction_on(actor.company_id(), account.id())
            .await?;
        if view.has_transactions {
            account
                .check_kind_kept(kind)
                .map_err(|error| UseCaseError::from(error).on_field("kind"))?;
        }
        let opening_changed =
            opening_balance != account.opening_balance() || opening_on != account.opening_on();
        if view.has_transactions && opening_changed && !actor.is_owner() {
            return Err(UseCaseError::ForbiddenBecause {
                permission: "owner",
                message: OWNER_ONLY.to_string(),
            });
        }
        if opening_changed
            && let Some(last) = self
                .repositories
                .accounts
                .closed_through(actor.company_id(), &[account.id()])
                .await?
                .get(&account.id())
        {
            return Err(period_lock::opening_account_closed(account.id(), *last));
        }
        capped_money("opening_balance", opening_balance)?;
        account.reshape(kind, bank, opening_balance, opening_on)?;
        if view.has_transactions {
            account
                .check_opening_before(&view.account, first_transaction_on)
                .map_err(|error| UseCaseError::from(error).on_field("opening_on"))?;
        }
        if account.kind() != view.account.kind() {
            check_without_card(&self.repositories, actor.company_id(), account.id(), false).await?;
        }
        if account == view.account {
            return Ok(UpdateAccountResponse {
                data: view,
                first_transaction_on,
            });
        }

        let action = ActionPerformed::new(actor, "finance.account.update", "account", account.id())
            .before(account_json(&view.account))
            .after(account_json(&account))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.accounts.push(Stored::Changed(account.clone()));
        if opening_changed {
            changes.periods.extend([
                PeriodTouch::account(actor.company_id(), account.id(), view.account.opening_on()),
                PeriodTouch::account(actor.company_id(), account.id(), account.opening_on()),
            ]);
            let from = view.account.opening_on().min(account.opening_on());
            match period_lock::commit_opening(&self.repositories, actor.company_id(), from, changes)
                .await
            {
                Err(UseCaseError::PeriodClosed {
                    scope: PeriodScope::Account,
                    month,
                    ..
                }) => {
                    let last = self
                        .repositories
                        .accounts
                        .closed_through(actor.company_id(), &[account.id()])
                        .await?
                        .get(&account.id())
                        .copied()
                        .unwrap_or(month);
                    return Err(period_lock::opening_account_closed(account.id(), last));
                }
                other => other.map_err(name_in_use)?,
            };
        } else {
            if let Err(error) = period_lock::commit(&self.repositories, changes).await {
                return Err(has_card(
                    &self.repositories,
                    actor.company_id(),
                    account.id(),
                    name_in_use(error),
                )
                .await);
            }
        }

        Ok(UpdateAccountResponse {
            data: AccountView {
                balance: view.balance - view.account.opening_balance() + account.opening_balance(),
                has_transactions: view.has_transactions,
                has_bills: view.has_bills,
                close: AccountCloseView {
                    statement_mode: StatementMode::of(account.kind(), view.close.setting),
                    ..view.close.clone()
                },
                account,
            },
            first_transaction_on,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    fn request(id: Uuid) -> UpdateAccountRequest {
        UpdateAccountRequest {
            id,
            name: None,
            kind: None,
            bank: None,
            opening_balance: None,
            opening_on: None,
        }
    }

    #[tokio::test]
    async fn renames_and_turns_a_cash_account_into_a_bank_one_before_any_transaction() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        let view = UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["account:update"]),
                UpdateAccountRequest {
                    name: Some("Sicredi".to_string()),
                    kind: Some("bank".to_string()),
                    bank: Some(Some(BankInput {
                        bank_code: "748".to_string(),
                        branch: "0101".to_string(),
                        number: "12345-6".to_string(),
                    })),
                    opening_balance: Some(5_000),
                    opening_on: Some(date("2026-02-01")),
                    ..request(account.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.account.name(), "Sicredi");
        assert_eq!(view.account.kind(), AccountKind::Bank);
        assert_eq!(view.balance, 5_000);
        assert_eq!(kit.store.action_names(), ["finance.account.update"]);
    }

    #[tokio::test]
    async fn ac_25_the_owner_corrects_the_opening_balance_and_every_balance_follows() {
        let kit = Kit::new();
        let account = kit.account("Sicredi PJ", 94_500_000);
        for day in 1..=175 {
            kit.manual_transaction(
                &account,
                CashDirection::Out,
                100,
                &format!("2026-{:02}-{:02}", 1 + (day - 1) / 28, 1 + (day - 1) % 28),
            );
        }
        let before = kit.store.state().transactions.clone();

        let response = UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    opening_balance: Some(39_500),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.balance, 39_500 - 17_500);
        assert_eq!(response.first_transaction_on, Some(date("2026-01-01")));
        assert_eq!(kit.store.state().transactions, before);
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.account.update");
        assert_eq!(
            action.before.as_ref().unwrap()["opening_balance"],
            94_500_000
        );
        assert_eq!(action.after.as_ref().unwrap()["opening_balance"], 39_500);
    }

    #[tokio::test]
    async fn no_account_becomes_a_card_and_one_that_is_keeps_being_edited() {
        let kit = Kit::new();
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());
        let as_card = |id| UpdateAccountRequest {
            name: Some("Cartão da loja".to_string()),
            kind: Some("card".to_string()),
            ..request(id)
        };
        let cash = kit.account("Caixa", 0);
        let card = kit.card_account("Cartão Visa", 0);

        let refused = usecase.handle(&kit.owner(), as_card(cash.id())).await;
        assert!(matches!(
            refused.err(),
            Some(UseCaseError::Domain(DomainError::Invalid {
                field: "kind",
                ..
            }))
        ));
        assert!(kit.store.actions().is_empty());

        let edited = usecase
            .handle(&kit.owner(), as_card(card.id()))
            .await
            .unwrap();
        assert_eq!(edited.data.account.name(), "Cartão da loja");
        assert_eq!(edited.data.account.kind(), AccountKind::Card);
    }

    #[tokio::test]
    async fn ac_17_a_card_keeps_its_kind_once_it_has_an_entry() {
        let kit = Kit::new();
        let card = kit.card_account("Cartão Visa", 0);
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());
        let to_cash = |id| UpdateAccountRequest {
            kind: Some("cash".to_string()),
            ..request(id)
        };

        assert_eq!(
            usecase
                .handle(&kit.owner(), to_cash(card.id()))
                .await
                .unwrap()
                .data
                .account
                .kind(),
            AccountKind::Cash
        );
        let card = kit.card_account("Cartão Elo", 0);
        kit.manual_transaction(&card, CashDirection::Out, 100, "2026-02-01");

        match usecase.handle(&kit.owner(), to_cash(card.id())).await {
            Err(UseCaseError::FieldRule { code, field, .. }) => {
                assert_eq!(code, "account_has_transactions");
                assert_eq!(field, "kind");
            }
            Err(other) => panic!("expected account_has_transactions, got {other:?}"),
            Ok(_) => panic!("expected account_has_transactions"),
        }
    }

    #[tokio::test]
    async fn ac_26_the_opening_date_moves_up_to_the_first_live_transaction_and_the_kind_stays() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let mut early = kit.manual_transaction(&account, CashDirection::In, 100, "2026-02-01");
        kit.manual_transaction(&account, CashDirection::In, 100, "2026-10-10");
        early.remove();
        kit.store.seed(|state| {
            state
                .transactions
                .retain(|stored| stored.id() != early.id());
            state.transactions.push(early.clone());
        });
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());

        match usecase
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    opening_on: Some(date("2026-10-11")),
                    ..request(account.id())
                },
            )
            .await
        {
            Err(UseCaseError::FieldRule {
                code,
                field,
                message,
            }) => {
                assert_eq!(code, "account_has_transactions");
                assert!(["kind", "opening_on"].contains(&field));
                assert_eq!(
                    message,
                    "A data de abertura não pode ficar depois do primeiro lançamento (10/10/2026)."
                );
            }
            Err(other) => panic!("expected account_has_transactions, got {other:?}"),
            Ok(_) => panic!("expected account_has_transactions"),
        }
        match usecase
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    kind: Some("bank".to_string()),
                    bank: Some(Some(BankInput {
                        bank_code: "748".to_string(),
                        branch: "0101".to_string(),
                        number: "12345-6".to_string(),
                    })),
                    ..request(account.id())
                },
            )
            .await
        {
            Err(UseCaseError::FieldRule {
                code,
                field,
                message,
            }) => {
                assert_eq!(code, "account_has_transactions");
                assert!(["kind", "opening_on"].contains(&field));
                assert_eq!(
                    message,
                    "O tipo da conta não pode mudar depois do primeiro lançamento."
                );
            }
            Err(other) => panic!("expected account_has_transactions, got {other:?}"),
            Ok(_) => panic!("expected account_has_transactions"),
        }
        assert_eq!(kit.store.commits(), 0);

        let response = usecase
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    opening_on: Some(date("2026-10-10")),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(response.data.account.opening_on(), date("2026-10-10"));
        assert_eq!(response.first_transaction_on, Some(date("2026-10-10")));
    }

    #[tokio::test]
    async fn ac_27_only_the_owner_corrects_the_opening_once_there_are_transactions() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let fresh = kit.account("Nova", 0);
        kit.manual_transaction(&account, CashDirection::In, 100, "2026-02-01");
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());
        let member = kit.member(&["account:update"]);

        for change in [
            UpdateAccountRequest {
                opening_balance: Some(1),
                ..request(account.id())
            },
            UpdateAccountRequest {
                opening_on: Some(date("2026-01-15")),
                ..request(account.id())
            },
            UpdateAccountRequest {
                opening_balance: Some(10_000_000_000_001),
                ..request(account.id())
            },
        ] {
            assert!(matches!(
                usecase.handle(&member, change).await,
                Err(UseCaseError::ForbiddenBecause {
                    permission: "owner",
                    ..
                })
            ));
        }
        let renamed = usecase
            .handle(
                &member,
                UpdateAccountRequest {
                    name: Some("Caixa da loja".to_string()),
                    opening_balance: Some(0),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(renamed.data.balance, 100);
        let reshaped = usecase
            .handle(
                &member,
                UpdateAccountRequest {
                    opening_balance: Some(5_000),
                    opening_on: Some(date("2026-03-01")),
                    ..request(fresh.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(reshaped.data.balance, 5_000);
        assert_eq!(reshaped.first_transaction_on, None);
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateAccountRequest {
                        opening_balance: Some(10_000_000_000_001),
                        ..request(account.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "opening_balance",
                ..
            }))
        ));
        usecase
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    opening_balance: Some(-50_000),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_name_of_another_account_conflicts_and_nothing_changed_writes_nothing() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.account("Sicredi", 0);
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateAccountRequest {
                        name: Some("Sicredi".to_string()),
                        ..request(account.id())
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "account_name_in_use",
                ..
            })
        ));
        usecase
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    name: Some("Caixa".to_string()),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn requires_account_update_and_an_account_of_the_company() {
        let kit = Kit::new();
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());
        let other = Kit::new().account("Outra", 0);

        assert!(matches!(
            usecase
                .handle(&kit.member(&["account:read"]), request(other.id()))
                .await,
            Err(UseCaseError::Forbidden("account:update"))
        ));
        assert!(matches!(
            usecase.handle(&kit.owner(), request(other.id())).await,
            Err(UseCaseError::NotFound("account"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_and_the_bank_details_before_and_after() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);

        UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    name: Some("Sicredi".to_string()),
                    bank: Some(Some(BankInput {
                        bank_code: "748".to_string(),
                        branch: "0101".to_string(),
                        number: "12345-6".to_string(),
                    })),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(
            action,
            &[
                "Banco do Brasil",
                "001",
                "1234",
                "98765-0",
                "Sicredi",
                "748",
                "0101",
                "12345-6",
            ],
        );
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn the_audit_marks_the_bank_details_a_cash_account_gains() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    kind: Some("bank".to_string()),
                    bank: Some(Some(BankInput {
                        bank_code: "748".to_string(),
                        branch: "0101".to_string(),
                        number: "12345-6".to_string(),
                    })),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.before.as_ref().unwrap()["bank"].is_null());
        assert_typed_text_is_personal(action, &["Caixa", "748", "0101", "12345-6"]);
    }

    #[tokio::test]
    async fn the_audit_marks_the_bank_details_a_bank_account_loses() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);

        UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    kind: Some("cash".to_string()),
                    bank: Some(None),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.after.as_ref().unwrap()["bank"].is_null());
        assert_typed_text_is_personal(action, &["Banco do Brasil", "001", "1234", "98765-0"]);
    }
}
