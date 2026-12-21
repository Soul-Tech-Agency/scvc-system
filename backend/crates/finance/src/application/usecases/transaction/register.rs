use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{label_ids, transaction_json};
use crate::application::repositories::traits::transaction_repository::TransactionEntry;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::period_lock;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, require_planting};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterTransactionRequest {
    pub account_id: Uuid,
    pub direction: String,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: String,
    pub category_id: Uuid,
    pub planting_id: Option<Uuid>,
}

pub struct RegisterTransactionResponse {
    pub data: TransactionEntry,
    pub labels: Labels,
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
        capped_money("amount", request.amount)?;

        let direction = request.direction.parse::<CashDirection>()?;
        let account = self
            .repositories
            .accounts
            .find(actor.company_id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let category = self
            .repositories
            .categories
            .find(actor.company_id(), request.category_id)
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;
        direction.check_category(category.kind())?;
        account.check_date(request.occurred_on, "occurred_on")?;
        let mut transaction = Transaction::new(TransactionDraft {
            company_id: actor.company_id(),
            account_id: account.id(),
            direction,
            amount: request.amount,
            occurred_on: request.occurred_on,
            description: &request.description,
            origin: TransactionOrigin::Manual(category.id()),
        })?;
        transaction.plant(request.planting_id)?;
        require_planting(&self.ports, actor.company_id(), request.planting_id).await?;

        let action = ActionPerformed::new(
            actor,
            "finance.transaction.register",
            "transaction",
            transaction.id(),
        )
        .after(transaction_json(&transaction))
        .personal_fields(["/description"]);
        let mut changes = Changes::audited(action);
        changes.transactions.push(Stored::New(transaction.clone()));
        period_lock::commit(&self.repositories, changes).await?;

        let entry = self
            .repositories
            .transactions
            .entry(actor.company_id(), transaction.id())
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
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
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, personal_values};

    fn request(account_id: Uuid, direction: &str, category_id: Uuid) -> RegisterTransactionRequest {
        RegisterTransactionRequest {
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
