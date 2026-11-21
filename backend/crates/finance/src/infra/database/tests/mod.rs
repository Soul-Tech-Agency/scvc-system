mod accounts;
mod operations;
mod reads;
mod titles;

use chrono::{NaiveDate, Utc};
use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{PgAccountRepository, PgCategoryRepository, PgSettingsRepository, PgTitleRepository};
use crate::application::repositories::{
    AccountRepository, CategoryRepository, Outcome, Refusal, SettingsRepository, TitleChange,
    TitleRepository,
};
use crate::application::usecases::system_category;
use crate::enterprise::entities::{Account, AccountDraft, Category, Settings, Title, TitleDraft};
use crate::enterprise::value_objects::{AccountKind, SystemCategory, TitleKind, TitleOrigin};

pub(super) async fn settings_read(pool: &PgPool, company_id: Uuid) -> Option<Settings> {
    Some(
        PgSettingsRepository::new(pool.clone())
            .get(company_id, &action(company_id))
            .await
            .unwrap(),
    )
}

pub(super) fn action(entity_id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "finance.test", "test", entity_id)
}

pub(super) fn date(value: &str) -> NaiveDate {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap()
}

pub(super) fn done<T>(outcome: Result<Outcome<T>, RepositoryError>) -> T {
    match outcome {
        Ok(Outcome::Done(value)) => value,
        Ok(Outcome::Refused(refusal)) => panic!("refused: {refusal:?}"),
        Err(error) => panic!("failed: {error}"),
    }
}

pub(super) fn refusal<T>(outcome: Result<Outcome<T>, RepositoryError>) -> Option<Refusal> {
    match outcome {
        Ok(Outcome::Refused(refusal)) => Some(refusal),
        _ => None,
    }
}

pub(super) fn conflict<T>(outcome: Result<T, RepositoryError>) -> bool {
    matches!(outcome, Err(RepositoryError::Conflict(_)))
}

pub(super) async fn outbox_types(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY created_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

pub(super) async fn account(
    pool: &PgPool,
    company_id: Uuid,
    name: &str,
    opening_balance: i64,
) -> Account {
    let account = Account::new(
        company_id,
        AccountDraft {
            name: name.into(),
            kind: AccountKind::Cash,
            bank: None,
            opening_balance,
            opening_on: date("2026-01-01"),
        },
        Utc::now(),
    )
    .unwrap();
    done(
        PgAccountRepository::new(pool.clone())
            .register(&account, &action(account.id()))
            .await,
    );
    account
}

pub(super) async fn category(pool: &PgPool, company_id: Uuid, key: SystemCategory) -> Uuid {
    let repository = PgCategoryRepository::new(pool.clone());
    match system_category(
        &repository,
        &shared_kernel::Actor::system(None, company_id),
        key,
    )
    .await
    {
        Ok(id) => id,
        Err(UseCaseError::Repository(error)) => panic!("failed: {error}"),
        Err(_) => panic!("no category"),
    }
}

pub(super) async fn named_category(pool: &PgPool, company_id: Uuid, name: &str) -> Category {
    category(pool, company_id, SystemCategory::Freight).await;
    let id: Uuid =
        sqlx::query_scalar("SELECT id FROM finance.categories WHERE company_id = $1 AND name = $2")
            .bind(company_id)
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap();
    PgCategoryRepository::new(pool.clone())
        .find(company_id, id)
        .await
        .unwrap()
        .unwrap()
}

pub(super) async fn title(
    pool: &PgPool,
    company_id: Uuid,
    origin: TitleOrigin,
    installments: &[(&str, i64)],
) -> Title {
    let category_id = category(pool, company_id, SystemCategory::Freight).await;
    let title = Title::new(
        company_id,
        TitleDraft {
            kind: TitleKind::Payable,
            partner_id: Uuid::now_v7(),
            description: "Frete".into(),
            category_id,
            origin,
            installments: installments.iter().map(|(d, a)| (date(d), *a)).collect(),
        },
        Utc::now(),
    )
    .unwrap();
    let repository = PgTitleRepository::new(pool.clone());
    done(
        repository
            .save(&TitleChange::Insert(title.clone()), &action(title.id()))
            .await,
    );
    repository
        .find(company_id, title.id())
        .await
        .unwrap()
        .unwrap()
}
