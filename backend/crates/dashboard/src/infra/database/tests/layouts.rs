use std::sync::Arc;

use chrono::{Duration, SubsecRound, Utc};
use shared_kernel::events::{CompanyPurged, EventEnvelope, MemberRemoved, UserPurged};
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::{outbox_actions, repository};
use crate::application::document::tests::sample;
use crate::application::repositories::{LayoutRepository, Saved};
use crate::application::usecases::layout::save::{SaveDashboardRequest, SaveDashboardUseCase};
use crate::application::usecases::support::{layout, member};
use crate::enterprise::value_objects::Scope;
use crate::infra::events::subscribers;

async fn save(pool: &PgPool, company_id: Uuid, scope: Scope, version: Option<i32>) -> Saved {
    repository(pool)
        .save(
            company_id,
            scope,
            layout(),
            version,
            Utc::now().trunc_subsecs(6),
            Box::new(move |_, saved| {
                shared_kernel::events::ActionPerformed::new(
                    &Caller::system(None),
                    "dashboard.test",
                    "layout",
                    saved.id(),
                )
            }),
        )
        .await
        .unwrap()
}

async fn count(pool: &PgPool) -> (i64, i64) {
    let members = sqlx::query_scalar("SELECT count(*) FROM dashboard.member_layouts")
        .fetch_one(pool)
        .await
        .unwrap();
    let companies = sqlx::query_scalar("SELECT count(*) FROM dashboard.company_layouts")
        .fetch_one(pool)
        .await
        .unwrap();
    (members, companies)
}

async fn deliver(pool: &PgPool, envelope: &EventEnvelope) {
    let subscriber = subscribers(pool.clone())
        .into_iter()
        .find(|s| s.event_type() == envelope.event_type)
        .unwrap();
    subscriber.handle(envelope).await.unwrap();
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn saves_reads_back_and_replaces_by_version(pool: PgPool) {
    let (company, user) = (Uuid::now_v7(), Uuid::now_v7());

    let Saved::Done(first) = save(&pool, company, Scope::Member(user), None).await else {
        panic!("not saved");
    };
    let found = repository(&pool)
        .find(company, Scope::Member(user))
        .await
        .unwrap();
    let Saved::Done(second) = save(&pool, company, Scope::Member(user), Some(1)).await else {
        panic!("not replaced");
    };
    let stale = save(&pool, company, Scope::Member(user), Some(1)).await;
    let again = save(&pool, company, Scope::Member(user), None).await;
    let Saved::Done(default) = save(&pool, company, Scope::Company, None).await else {
        panic!("default not saved");
    };

    assert_eq!(found, Some(first.clone()));
    assert_eq!(second.version(), 2);
    assert_eq!(second.id(), first.id());
    assert_eq!(stale, Saved::Changed);
    assert_eq!(again, Saved::Changed);
    assert_eq!(default.version(), 1);
    assert_eq!(count(&pool).await, (1, 1));
    assert_eq!(outbox_actions(&pool).await.len(), 3);
    let stored: serde_json::Value =
        sqlx::query_scalar("SELECT layout FROM dashboard.member_layouts")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, sample());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_layout_is_invisible_to_another_member_and_another_company(pool: PgPool) {
    let (company, other_company, user, colleague) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    save(&pool, company, Scope::Member(user), None).await;
    save(&pool, company, Scope::Company, None).await;
    let repository = repository(&pool);

    assert!(
        repository
            .find(company, Scope::Member(colleague))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .find(other_company, Scope::Member(user))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .find(other_company, Scope::Company)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn two_tabs_saving_the_same_version_store_only_one(pool: PgPool) {
    let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
    save(&pool, company, Scope::Member(user), None).await;
    let usecase = Arc::new(SaveDashboardUseCase::new(repository(&pool)));
    let barrier = Arc::new(Barrier::new(2));
    let tab = || {
        let (usecase, barrier) = (usecase.clone(), barrier.clone());
        tokio::spawn(async move {
            barrier.wait().await;
            usecase
                .handle(
                    &member(company, user),
                    SaveDashboardRequest {
                        layout: sample(),
                        version: Some(1),
                    },
                )
                .await
                .is_ok()
        })
    };

    let (a, b) = (tab(), tab());
    let results = [a.await.unwrap(), b.await.unwrap()];

    assert_eq!(results.iter().filter(|ok| **ok).count(), 1);
    let version: i32 = sqlx::query_scalar("SELECT version FROM dashboard.member_layouts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version, 2);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn two_first_saves_at_once_store_only_one(pool: PgPool) {
    let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
    let barrier = Arc::new(Barrier::new(2));
    let tab = || {
        let (pool, barrier) = (pool.clone(), barrier.clone());
        tokio::spawn(async move {
            barrier.wait().await;
            save(&pool, company, Scope::Member(user), None).await
        })
    };

    let (a, b) = (tab(), tab());
    let results = [a.await.unwrap(), b.await.unwrap()];

    assert_eq!(results.iter().filter(|r| **r == Saved::Changed).count(), 1);
    assert_eq!(count(&pool).await, (1, 0));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn reset_deletes_and_records_only_when_there_is_a_row(pool: PgPool) {
    let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
    save(&pool, company, Scope::Member(user), None).await;
    let audit = || -> crate::application::repositories::ResetAudit {
        Box::new(|removed| {
            shared_kernel::events::ActionPerformed::new(
                &Caller::system(None),
                "dashboard.test_reset",
                "layout",
                removed.id(),
            )
        })
    };
    let repository = repository(&pool);

    let removed = repository
        .reset(company, Scope::Member(user), audit())
        .await
        .unwrap();
    let nothing = repository
        .reset(company, Scope::Member(user), audit())
        .await
        .unwrap();

    assert!(removed.is_some());
    assert!(nothing.is_none());
    assert_eq!(count(&pool).await, (0, 0));
    assert_eq!(
        outbox_actions(&pool).await,
        ["dashboard.test", "dashboard.test_reset"]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn member_removed_deletes_that_membership_layout_once_and_keeps_a_later_one(pool: PgPool) {
    let (company, other_company, user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    save(&pool, company, Scope::Member(user), None).await;
    save(&pool, company, Scope::Member(Uuid::now_v7()), None).await;
    save(&pool, company, Scope::Company, None).await;
    save(&pool, other_company, Scope::Member(user), None).await;
    let event = EventEnvelope::new(
        &Actor::system(None, company),
        &MemberRemoved {
            company_id: company,
            user_id: user,
        },
    );

    deliver(&pool, &event).await;
    deliver(&pool, &event).await;

    assert_eq!(count(&pool).await, (2, 1));
    assert_eq!(
        outbox_actions(&pool)
            .await
            .iter()
            .filter(|a| *a == "dashboard.member_removed")
            .count(),
        1
    );

    save(&pool, company, Scope::Member(user), None).await;
    let mut late = EventEnvelope::new(
        &Actor::system(None, company),
        &MemberRemoved {
            company_id: company,
            user_id: user,
        },
    );
    late.occurred_at = Utc::now() - Duration::minutes(10);
    deliver(&pool, &late).await;

    assert!(
        repository(&pool)
            .find(company, Scope::Member(user))
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn user_purged_and_company_purged_delete_their_layouts(pool: PgPool) {
    let (company, other_company, user, colleague) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    save(&pool, company, Scope::Member(user), None).await;
    save(&pool, other_company, Scope::Member(user), None).await;
    save(&pool, company, Scope::Member(colleague), None).await;
    save(&pool, other_company, Scope::Member(colleague), None).await;
    save(&pool, company, Scope::Company, None).await;
    save(&pool, other_company, Scope::Company, None).await;

    deliver(
        &pool,
        &EventEnvelope::new(&Caller::system(None), &UserPurged { user_id: user }),
    )
    .await;
    assert_eq!(count(&pool).await, (2, 2));

    deliver(
        &pool,
        &EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: company,
            },
        ),
    )
    .await;
    assert_eq!(count(&pool).await, (1, 1));
    assert!(
        repository(&pool)
            .find(other_company, Scope::Member(colleague))
            .await
            .unwrap()
            .is_some()
    );
    let actions = outbox_actions(&pool).await;
    assert!(actions.contains(&"dashboard.user_purged".to_string()));
    assert!(actions.contains(&"dashboard.company_purged".to_string()));
}

#[tokio::test]
async fn the_subscribers_have_the_contract_names_and_event_types() {
    let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();

    let subscribers: Vec<(&str, &str)> = subscribers(pool)
        .iter()
        .map(|s| (s.name(), s.event_type()))
        .collect();

    assert_eq!(
        subscribers,
        [
            ("dashboard.MemberRemoved", "MemberRemoved"),
            ("dashboard.UserPurged", "UserPurged"),
            ("dashboard.CompanyPurged", "CompanyPurged"),
        ]
    );
}
