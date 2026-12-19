use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::reconciliation::{ReconciliationReader, ReconciliationView, sees_reconciliation};
use super::{RECONCILE, UPLOAD, require_person, written};
use crate::enterprise::entities::bank_statement::{BankStatement, first_day};

pub struct SetStatementBalanceRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub balance_cents: i64,
}

#[derive(Debug)]
pub struct SetStatementBalanceResponse {
    pub data: Option<ReconciliationView>,
}

pub struct SetStatementBalanceUseCase {
    reader: Arc<ReconciliationReader>,
}

fn typed_state(statement: &BankStatement) -> serde_json::Value {
    json!({
        "account_id": statement.account_id(),
        "month": statement.month().format("%Y-%m").to_string(),
        "typed_balance": statement.typed().map(|typed| typed.amount),
    })
}

impl SetStatementBalanceUseCase {
    pub fn new(reader: Arc<ReconciliationReader>) -> Self {
        Self { reader }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetStatementBalanceRequest,
    ) -> Result<SetStatementBalanceResponse, UseCaseError> {
        let typed_by = require_person(actor)?;
        if !actor.has(UPLOAD) && !actor.has(RECONCILE) {
            return Err(UseCaseError::Forbidden(UPLOAD));
        }
        let month = first_day(request.month);
        let statements = self.reader.statements();
        let found = statements
            .account(actor.company_id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let current = statements
            .find(actor.company_id(), request.account_id, month)
            .await?
            .ok_or(UseCaseError::NotFound("bank_statement"))?;
        let mut statement = current.clone();
        statement.type_balance(request.balance_cents, typed_by, shared_kernel::now())?;
        let action = ActionPerformed::new(
            actor,
            "finance.bank_statement.balance",
            "bank_statement",
            statement.id(),
        )
        .before(typed_state(&current))
        .after(typed_state(&statement));
        let write = statements.save_balance(&statement, &action).await?;
        written(write, &found.account, &statement)?;
        let data = if sees_reconciliation(actor) {
            self.reader
                .read_after_write(actor.company_id(), &found, month)
                .await?
        } else {
            None
        };
        Ok(SetStatementBalanceResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::bank_statement::upload::tests::Bench;

    #[tokio::test]
    async fn types_the_balance_when_the_file_has_none_of_the_last_day() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        let response = bench
            .set_balance(&bench.member(&[UPLOAD]), 11_880_000)
            .await
            .unwrap();
        assert!(response.data.is_none());
        assert_eq!(bench.stored().version(), 1);
        let stored = bench.stored();
        assert_eq!(stored.typed().unwrap().amount, 11_880_000);
        let action = bench.last_action();
        assert_eq!(action.action, "finance.bank_statement.balance");
        assert_eq!(action.after.as_ref().unwrap()["typed_balance"], 11_880_000);
    }

    #[tokio::test]
    async fn a_reconciler_may_type_the_balance() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        assert!(
            bench
                .set_balance(&bench.member(&[RECONCILE]), 5)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn refuses_a_member_without_statement_permissions() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        let refused = bench
            .set_balance(&bench.member(&["account:read"]), 5)
            .await
            .unwrap_err();
        assert!(matches!(refused, UseCaseError::Forbidden(_)));
        assert_eq!(bench.writes(), 1);
    }

    #[tokio::test]
    async fn refuses_an_integration_key_and_the_assistant() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        for actor in [bench.integration(&[UPLOAD]), bench.assistant()] {
            let refused = bench.set_balance(&actor, 5).await.unwrap_err();
            assert!(matches!(refused, UseCaseError::Forbidden(_)));
        }
    }

    #[tokio::test]
    async fn refuses_the_balance_when_the_file_has_the_last_day() {
        let bench = Bench::new();
        bench.upload_sample(&bench.owner()).await.unwrap();
        let refused = bench.set_balance(&bench.owner(), 5).await.unwrap_err();
        assert!(matches!(
            refused,
            UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "balance_cents",
                ..
            })
        ));
        assert_eq!(bench.writes(), 1);
    }

    #[tokio::test]
    async fn answers_not_found_without_a_statement_or_in_another_company() {
        let bench = Bench::new();
        let refused = bench.set_balance(&bench.owner(), 5).await.unwrap_err();
        assert!(matches!(refused, UseCaseError::NotFound("bank_statement")));
        bench.stored_without_ledger().await;
        let other = Bench::new();
        let refused = bench
            .set_balance(
                &crate::application::usecases::fixtures::owner(other.company_id),
                5,
            )
            .await
            .unwrap_err();
        assert!(matches!(refused, UseCaseError::NotFound("account")));
    }

    #[tokio::test]
    async fn refuses_a_closed_period() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        bench.close_month("2026-07-01");
        let refused = bench.set_balance(&bench.owner(), 5).await.unwrap_err();
        assert!(matches!(
            refused,
            UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "period_closed",
                ..
            })
        ));
        assert_eq!(bench.writes(), 1);
    }

    #[tokio::test]
    async fn refuses_a_balance_above_the_money_cap_writing_nothing() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        let refused = bench
            .set_balance(&bench.owner(), 100_000_000_001 * 100)
            .await
            .unwrap_err();
        assert!(matches!(
            refused,
            UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "balance_cents",
                ..
            })
        ));
        assert_eq!(bench.writes(), 1);
        assert_eq!(bench.stored().typed(), None);
    }

    #[tokio::test]
    async fn audits_the_typed_balance_with_before_and_after_and_no_file_content() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        bench.set_balance(&bench.owner(), 100).await.unwrap();
        bench.set_balance(&bench.owner(), 250).await.unwrap();
        let action = bench.last_action();
        assert_eq!(action.action, "finance.bank_statement.balance");
        assert_eq!(action.before.as_ref().unwrap()["typed_balance"], 100);
        assert_eq!(action.after.as_ref().unwrap()["typed_balance"], 250);
        let json = serde_json::to_string(&action).unwrap();
        for secret in ["CESTA", "22948916623", "101234567"] {
            assert!(!json.contains(secret), "{secret}");
        }
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn records_who_typed_the_balance() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        let actor = bench.member(&[UPLOAD]);
        bench.set_balance(&actor, 5).await.unwrap();
        assert_eq!(
            Some(bench.stored().typed().unwrap().by),
            actor.caller().user_id()
        );
    }
}
