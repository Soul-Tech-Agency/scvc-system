use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{hide_advances, label_ids, transaction_json};
use crate::application::ports::planting_directory::PlantingDirectory;
use crate::application::repositories::traits::transaction_repository::TransactionEntry;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::no_money_in;
use crate::application::usecases::card::used::{CardUse, UsedCard, with_card};
use crate::application::usecases::period_lock;
use crate::application::usecases::settlement::card_race;
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, load_labels, named_category, record_removed,
    refuse_hidden_pay, require_planting,
};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterTransactionRequest {
    pub account_id: Uuid,
    pub card_id: Option<Uuid>,
    /// On a credit card only: how many bills the purchase falls in, one when absent.
    pub installments: Option<i16>,
    pub direction: String,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: String,
    pub category_id: Uuid,
    pub planting_id: Option<Uuid>,
    pub retry: Option<RequestKey>,
}

impl RegisterTransactionRequest {
    fn transaction(
        &self,
        company_id: Uuid,
        direction: CashDirection,
    ) -> Result<Transaction, DomainError> {
        let mut transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: self.account_id,
            direction,
            amount: self.amount,
            occurred_on: self.occurred_on,
            description: &self.description,
            origin: TransactionOrigin::Manual(self.category_id),
        })?;
        transaction.plant(self.planting_id)?;
        Ok(transaction)
    }
}

/// Checks a new manual lançamento and answers it with the changes that save it: the caller commits
/// them, with whatever it saves together.
pub async fn prepare(
    repositories: &Repositories,
    plantings: &dyn PlantingDirectory,
    actor: &Actor,
    request: &RegisterTransactionRequest,
    attempt: Option<&Attempt>,
) -> Result<(Changes, Transaction), UseCaseError> {
    capped_money("amount", request.amount)?;

    let direction = request.direction.parse::<CashDirection>()?;
    let account = repositories
        .accounts
        .find(actor.company_id(), request.account_id)
        .await?
        .ok_or(UseCaseError::NotFound("account"))?;
    let category = named_category(repositories, actor, request.category_id).await?;
    direction.check_category(category.kind())?;
    if direction == CashDirection::In && request.card_id.is_some() {
        return Err(no_money_in());
    }
    let card = UsedCard::find(
        repositories,
        actor.company_id(),
        CardUse {
            card_id: request.card_id,
            installments: request.installments,
            account_id: account.id(),
            direction,
            on: request.occurred_on,
        },
    )
    .await?;
    account.check_date(request.occurred_on, "occurred_on")?;
    let transaction = request.transaction(actor.company_id(), direction)?;
    require_planting(plantings, actor.company_id(), request.planting_id).await?;

    let mut after = transaction_json(&transaction);
    let mut changes = Changes::default();
    if let Some(card) = card {
        with_card(&mut after, card.enter(&transaction, &mut changes)?);
    }
    let action = ActionPerformed::new(
        actor,
        "finance.transaction.register",
        "transaction",
        transaction.id(),
    )
    .after(after)
    .personal_fields(["/description"]);
    changes.actions.push(action);
    changes.idempotency = attempt.map(|attempt| (attempt.clone(), transaction.id()));
    changes.transactions.push(Stored::New(transaction.clone()));
    Ok((changes, transaction))
}

pub struct RegisterTransactionResponse {
    pub data: TransactionEntry,
    pub labels: Labels,
    /// The transaction an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
    /// The balance after the transaction is of now: a replay shows it only with
    /// `transaction:read`.
    pub hides_balance: bool,
}

pub struct RegisterTransactionUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterTransactionUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTransactionRequest,
    ) -> Result<RegisterTransactionResponse, UseCaseError> {
        actor.require("transaction:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                refuse_hidden_pay(&self.repositories, actor, id, "transaction").await?;
                let mut entry = self
                    .repositories
                    .transactions
                    .entry(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                let hides_balance = !actor.has("transaction:read");
                if hides_balance {
                    let registered =
                        request.transaction(actor.company_id(), request.direction.parse()?)?;
                    entry.transaction = entry.transaction.as_registered(registered);
                    entry.category_id = Some(request.category_id);
                }
                Ok(RegisterTransactionResponse {
                    replayed: true,
                    hides_balance,
                    ..self.respond(actor, entry).await?
                })
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterTransactionRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterTransactionResponse, UseCaseError> {
        let (changes, transaction) = prepare(
            &self.repositories,
            self.ports.plantings.as_ref(),
            actor,
            request,
            attempt,
        )
        .await?;
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(card_race)?;

        let entry = self
            .repositories
            .transactions
            .entry(actor.company_id(), transaction.id())
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        self.respond(actor, entry).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        mut entry: TransactionEntry,
    ) -> Result<RegisterTransactionResponse, UseCaseError> {
        hide_advances(actor, std::slice::from_mut(&mut entry));
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&entry)),
        )
        .await?;
        Ok(RegisterTransactionResponse {
            data: entry,
            labels,
            replayed: false,
            hides_balance: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, personal_values};
    use crate::enterprise::value_objects::calendar::today;

    fn request(account_id: Uuid, direction: &str, category_id: Uuid) -> RegisterTransactionRequest {
        RegisterTransactionRequest {
            card_id: None,
            installments: None,
            retry: None,
            account_id,
            direction: direction.to_string(),
            amount: 32_000,
            occurred_on: date("2026-03-10"),
            description: "Conta de luz".to_string(),
            category_id,
            planting_id: None,
        }
    }

    #[tokio::test]
    async fn registers_an_expense_with_the_balance_after_it() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 100_000);
        let energy = kit.expense();

        let response = RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["transaction:create"]),
                request(account.id(), "out", energy.id()),
            )
            .await
            .unwrap();

        assert_eq!(response.data.balance_after, 68_000);
        assert_eq!(response.data.category_id, Some(energy.id()));
        assert_eq!(response.labels.account(account.id()), Some("Caixa"));
        assert_eq!(kit.store.action_names(), ["finance.transaction.register"]);
    }

    #[tokio::test]
    async fn the_category_kind_follows_the_direction() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        assert!(matches!(
            RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    request(account.id(), "in", kit.expense().id())
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn no_transaction_before_the_account_opening() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        assert!(matches!(
            RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterTransactionRequest {
                        occurred_on: date("2025-12-31"),
                        ..request(account.id(), "out", kit.expense().id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "occurred_on",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn no_transaction_after_today() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        assert!(matches!(
            RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterTransactionRequest {
                        occurred_on: today() + Duration::days(1),
                        ..request(account.id(), "out", kit.expense().id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "occurred_on",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn the_account_and_the_category_belong_to_the_company() {
        let kit = Kit::new();
        let other = Kit::new();
        let account = kit.account("Caixa", 0);
        let usecase = RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    request(other.account("Outra", 0).id(), "out", kit.expense().id())
                )
                .await,
            Err(UseCaseError::NotFound("account"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    request(account.id(), "out", other.expense().id())
                )
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
    }

    #[tokio::test]
    async fn requires_transaction_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["transaction:read"]),
                    request(Uuid::now_v7(), "out", Uuid::now_v7())
                )
                .await,
            Err(UseCaseError::Forbidden("transaction:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_as_personal() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 100_000);
        let energy = kit.expense();

        RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(account.id(), "out", energy.id()))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.personal_fields, ["/description"]);
        assert_eq!(personal_values(action), ["Conta de luz"]);
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn a_manual_out_names_a_planting() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 100_000);
        let planting = kit.planting("Talhão A", false);

        let response = RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterTransactionRequest {
                    planting_id: Some(planting),
                    ..request(account.id(), "out", kit.expense().id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.transaction.planting_id(), Some(planting));
        assert_eq!(
            response.labels.planting(planting).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
        assert_eq!(
            kit.store.actions()[0].after.as_ref().unwrap()["planting_id"],
            serde_json::json!(planting)
        );
    }

    #[tokio::test]
    async fn an_in_takes_no_planting_and_the_planting_must_exist() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let usecase = RegisterTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterTransactionRequest {
                        planting_id: Some(kit.planting("Talhão A", false)),
                        ..request(account.id(), "in", kit.income().id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "planting_id",
                ..
            }))
        ));
        for missing in [
            Uuid::now_v7(),
            kit.planting("Talhão B", true),
            Kit::new().planting("Talhão C", false),
        ] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        RegisterTransactionRequest {
                            planting_id: Some(missing),
                            ..request(account.id(), "out", kit.expense().id())
                        },
                    )
                    .await,
                Err(UseCaseError::NotFound("planting"))
            ));
        }
        assert!(kit.store.actions().is_empty());
    }
}
