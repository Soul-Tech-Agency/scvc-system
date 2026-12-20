use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use super::{
    PURGE_ACTION, PURGE_BATCH, PURGE_BUDGET, PurgeExpiredStatementsRequest,
    PurgeExpiredStatementsUseCase,
};
use crate::application::repositories::fakes::statement_retention_repository::FakeStatementRetentionRepository;
use crate::application::repositories::traits::statement_retention_repository::PurgedStatement;
use crate::application::usecases::fixtures::{member, owner};

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn statement(company_id: Uuid, retain_until: NaiveDate) -> PurgedStatement {
    PurgedStatement {
        id: Uuid::now_v7(),
        company_id,
        account_id: Uuid::now_v7(),
        month: day("2020-08-01"),
        sha256: vec![0xab; 32],
        line_count: 55,
        retain_until,
    }
}

fn expired(count: usize) -> Vec<PurgedStatement> {
    let company_id = Uuid::now_v7();
    (0..count)
        .map(|_| statement(company_id, day("2025-12-31")))
        .collect()
}

fn system() -> Actor {
    Actor::system(Some(Uuid::now_v7()), Uuid::nil())
}

async fn run(
    repository: &Arc<FakeStatementRetentionRepository>,
    actor: &Actor,
    budget: Duration,
) -> Result<super::StatementsPurgeReport, UseCaseError> {
    PurgeExpiredStatementsUseCase::new(repository.clone(), budget)
        .handle(
            actor,
            PurgeExpiredStatementsRequest {
                today: day("2026-01-01"),
            },
        )
        .await
        .map(|response| response.data)
}

#[tokio::test]
async fn purges_every_expired_statement_in_batches_of_100() {
    let repository = Arc::new(FakeStatementRetentionRepository::with(expired(250)));

    let report = run(&repository, &system(), PURGE_BUDGET).await.unwrap();

    assert_eq!(report.purged, 250);
    assert!(!report.more_left);
    let state = repository.state();
    assert!(state.statements.is_empty());
    assert_eq!(state.calls, vec![PURGE_BATCH; 3]);
}

#[tokio::test]
async fn asks_once_more_after_a_full_batch_and_stops_on_an_empty_one() {
    let repository = Arc::new(FakeStatementRetentionRepository::with(expired(100)));

    let report = run(&repository, &system(), PURGE_BUDGET).await.unwrap();

    assert_eq!(report.purged, 100);
    assert!(!report.more_left);
    assert_eq!(repository.state().calls.len(), 2);
}

#[tokio::test]
async fn keeps_a_statement_retained_through_today() {
    let company_id = Uuid::now_v7();
    let last_day = statement(company_id, day("2026-01-01"));
    let gone = statement(company_id, day("2025-12-31"));
    let repository = Arc::new(FakeStatementRetentionRepository::with(vec![
        last_day.clone(),
        gone,
    ]));

    let report = run(&repository, &system(), PURGE_BUDGET).await.unwrap();

    assert_eq!(report.purged, 1);
    assert_eq!(repository.state().statements, vec![last_day]);
}

#[tokio::test]
async fn stops_when_the_budget_is_spent_and_says_more_are_left() {
    let repository = Arc::new(FakeStatementRetentionRepository::with(expired(250)));

    let report = run(&repository, &system(), Duration::ZERO).await.unwrap();

    assert_eq!(report.purged, PURGE_BATCH);
    assert!(report.more_left);
    let state = repository.state();
    assert_eq!(state.calls.len(), 1);
    assert_eq!(state.statements.len(), 150);
}

#[tokio::test]
async fn nothing_expired_purges_nothing() {
    let repository = Arc::new(FakeStatementRetentionRepository::default());

    let report = run(&repository, &system(), PURGE_BUDGET).await.unwrap();

    assert_eq!(report.purged, 0);
    assert!(!report.more_left);
    assert!(repository.state().actions.is_empty());
}

#[tokio::test]
async fn refuses_an_owner_or_a_member() {
    let company_id = Uuid::now_v7();
    let repository = Arc::new(FakeStatementRetentionRepository::with(expired(3)));

    for actor in [
        owner(company_id),
        member(company_id, &["bank_statement:create"]),
    ] {
        let error = run(&repository, &actor, PURGE_BUDGET).await.unwrap_err();
        assert!(matches!(error, UseCaseError::Forbidden(_)), "{error:?}");
    }
    let state = repository.state();
    assert!(state.calls.is_empty());
    assert_eq!(state.statements.len(), 3);
}

#[tokio::test]
async fn audits_each_purge_as_the_system_of_the_statements_company_without_personal_data() {
    let first = statement(Uuid::now_v7(), day("2025-12-30"));
    let second = statement(Uuid::now_v7(), day("2025-12-31"));
    let repository = Arc::new(FakeStatementRetentionRepository::with(vec![
        first.clone(),
        second.clone(),
    ]));
    let actor = system();

    run(&repository, &actor, PURGE_BUDGET).await.unwrap();

    let state = repository.state();
    assert_eq!(state.actions.len(), 2);
    for (action, purged) in state.actions.iter().zip([&first, &second]) {
        assert_eq!(action.action, PURGE_ACTION);
        assert_eq!(action.entity, "bank_statement");
        assert_eq!(action.entity_id, purged.id);
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(action.company_id, Some(purged.company_id));
        assert_eq!(action.request_id, actor.caller().request_id());
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
        assert_eq!(action.after, None);
        assert_eq!(
            action.before,
            Some(json!({
                "account_id": purged.account_id,
                "month": "2020-08",
                "sha256": "ab".repeat(32),
                "line_count": 55,
                "retain_until": purged.retain_until.to_string(),
            }))
        );
    }
}

#[tokio::test]
async fn a_failed_batch_answers_the_error() {
    let repository = Arc::new(FakeStatementRetentionRepository::with(expired(3)));
    repository.state().fail = true;

    let error = run(&repository, &system(), PURGE_BUDGET).await.unwrap_err();

    assert!(matches!(error, UseCaseError::Repository(_)), "{error:?}");
}

#[tokio::test]
async fn a_failed_batch_stops_the_run_and_keeps_the_batches_already_purged() {
    let repository = Arc::new(FakeStatementRetentionRepository::with(expired(250)));
    repository.state().fail_on_call = Some(2);

    let error = run(&repository, &system(), PURGE_BUDGET).await.unwrap_err();

    assert!(matches!(error, UseCaseError::Repository(_)), "{error:?}");
    let state = repository.state();
    assert_eq!(state.calls, vec![PURGE_BATCH; 2]);
    assert_eq!(state.statements.len(), 150);
    assert_eq!(state.actions.len(), 100);
}

#[tokio::test]
async fn a_lock_timeout_ends_the_run_early_with_more_left() {
    let repository = Arc::new(FakeStatementRetentionRepository::with(expired(250)));
    repository.state().lock_timeout_on_call = Some(2);

    let report = run(&repository, &system(), PURGE_BUDGET).await.unwrap();

    assert_eq!(report.purged, PURGE_BATCH);
    assert!(report.more_left);
    let state = repository.state();
    assert_eq!(state.calls.len(), 2);
    assert_eq!(state.statements.len(), 150);
    assert_eq!(state.actions.len(), 100);
}
