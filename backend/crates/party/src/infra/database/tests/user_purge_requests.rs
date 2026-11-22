use chrono::{Duration, SubsecRound, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{EventEnvelope, InboxEntry, UserPurgeRequested};
use shared_kernel::value_objects::Channel;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, ana, bia, caller, create_outbox, outbox_types};
use crate::application::repositories::{UserPurgeRequestRepository, UserRepository};
use crate::enterprise::entities::UserPurgeRequest;
use crate::enterprise::entities::user_purge_request::tests::scheduled;
use crate::enterprise::value_objects::UserPurgeStatus;
use crate::infra::database::{PgUserPurgeRequestRepository, PgUserRepository};

fn requested(request: &UserPurgeRequest) -> EventEnvelope {
    EventEnvelope::new(
        &caller(),
        &UserPurgeRequested {
            purge_request_id: request.id(),
            user_id: request.user_id(),
            channel: request.channel(),
            destination: "ana@example.com".into(),
        },
    )
}

fn entry() -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "party.UserPurgeConfirmed",
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn register_saves_the_request_with_its_event(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let user = ana(&pool).await;
    let request = UserPurgeRequest::new(user.id(), Channel::WhatsApp);

    repository
        .register(
            &request,
            None,
            &action(request.id()),
            &[requested(&request)],
        )
        .await
        .unwrap();

    assert_eq!(
        repository.find_open(user.id()).await.unwrap(),
        Some(request.clone())
    );
    assert_eq!(
        repository.find_by_id(request.id()).await.unwrap(),
        Some(request)
    );
    let types = outbox_types(&pool).await;
    assert!(types.contains(&"UserPurgeRequested".to_string()));
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn register_replaces_the_request_awaiting_the_code(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let user = ana(&pool).await;
    let first = UserPurgeRequest::new(user.id(), Channel::Email);
    repository
        .register(&first, None, &action(first.id()), &[])
        .await
        .unwrap();
    let second = UserPurgeRequest::new(user.id(), Channel::WhatsApp);

    repository
        .register(&second, Some(first.id()), &action(second.id()), &[])
        .await
        .unwrap();

    assert!(repository.find_by_id(first.id()).await.unwrap().is_none());
    assert_eq!(repository.find_open(user.id()).await.unwrap(), Some(second));
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_user_has_at_most_one_open_request(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let user = ana(&pool).await;
    let open = scheduled(user.id(), Utc::now() + Duration::hours(3));
    repository
        .register(&open, None, &action(open.id()), &[])
        .await
        .unwrap();
    let another = UserPurgeRequest::new(user.id(), Channel::Email);

    let result = repository
        .register(&another, Some(open.id()), &action(another.id()), &[])
        .await;

    assert!(matches!(
        result,
        Err(RepositoryError::Conflict(constraint)) if constraint == "user_purge_requests_open_user_key"
    ));
    assert_eq!(repository.find_open(user.id()).await.unwrap(), Some(open));
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_canceled_request_does_not_block_a_new_one(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let user = ana(&pool).await;
    let mut old = UserPurgeRequest::new(user.id(), Channel::Email);
    repository
        .register(&old, None, &action(old.id()), &[])
        .await
        .unwrap();
    old.cancel();
    repository
        .update(&old, UserPurgeStatus::AwaitingCode, &action(old.id()), None)
        .await
        .unwrap();
    let new = UserPurgeRequest::new(user.id(), Channel::Email);

    repository
        .register(&new, None, &action(new.id()), &[])
        .await
        .unwrap();

    assert_eq!(repository.find_open(user.id()).await.unwrap(), Some(new));
    assert_eq!(
        repository
            .find_by_id(old.id())
            .await
            .unwrap()
            .unwrap()
            .status(),
        UserPurgeStatus::Canceled
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn update_schedules_once_per_event(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let user = ana(&pool).await;
    let mut request = UserPurgeRequest::new(user.id(), Channel::Email);
    repository
        .register(&request, None, &action(request.id()), &[])
        .await
        .unwrap();
    request.schedule(Utc::now().trunc_subsecs(6));
    let entry = entry();

    assert!(
        repository
            .update(
                &request,
                UserPurgeStatus::AwaitingCode,
                &action(request.id()),
                Some(&entry)
            )
            .await
            .unwrap()
    );
    assert!(
        !repository
            .update(
                &request,
                UserPurgeStatus::AwaitingCode,
                &action(request.id()),
                Some(&entry)
            )
            .await
            .unwrap()
    );

    assert_eq!(
        repository.find_by_id(request.id()).await.unwrap(),
        Some(request)
    );
    assert_eq!(outbox_types(&pool).await.len(), 3);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn update_conflicts_when_the_status_changed_meanwhile(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let user = ana(&pool).await;
    let mut request = scheduled(user.id(), Utc::now() + Duration::hours(1));
    repository
        .register(&request, None, &action(request.id()), &[])
        .await
        .unwrap();
    request.cancel();

    let result = repository
        .update(
            &request,
            UserPurgeStatus::AwaitingCode,
            &action(request.id()),
            None,
        )
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    assert_eq!(
        repository
            .find_by_id(request.id())
            .await
            .unwrap()
            .unwrap()
            .status(),
        UserPurgeStatus::Scheduled
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_due_returns_only_scheduled_requests_whose_time_has_passed(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let ana = ana(&pool).await;
    let bia = bia(&pool).await;
    let due = scheduled(ana.id(), Utc::now() - Duration::minutes(1));
    let later = scheduled(bia.id(), Utc::now() + Duration::hours(1));
    for request in [&due, &later] {
        repository
            .register(request, None, &action(request.id()), &[])
            .await
            .unwrap();
    }

    let found = repository.find_due(Utc::now()).await.unwrap();

    assert_eq!(found, vec![due]);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_table_ties_purge_at_to_the_status(pool: PgPool) {
    create_outbox(&pool).await;
    let user = ana(&pool).await;
    let insert = |status: &'static str, purge_at: Option<chrono::DateTime<Utc>>| {
        sqlx::query(
            "INSERT INTO party.user_purge_requests (id, user_id, channel, status, purge_at, created_at)
             VALUES ($1, $2, 'email', $3, $4, now())",
        )
        .bind(Uuid::now_v7())
        .bind(user.id())
        .bind(status)
        .bind(purge_at)
    };

    assert!(insert("scheduled", None).execute(&pool).await.is_err());
    assert!(
        insert("awaiting_code", Some(Utc::now()))
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(insert("exporting", None).execute(&pool).await.is_err());
    assert!(
        insert("canceled", Some(Utc::now()))
            .execute(&pool)
            .await
            .is_ok()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn requests_are_deleted_with_the_user(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool.clone());
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let user = ana(&pool).await;
    let mut canceled = UserPurgeRequest::new(user.id(), Channel::Email);
    repository
        .register(&canceled, None, &action(canceled.id()), &[])
        .await
        .unwrap();
    canceled.cancel();
    repository
        .update(
            &canceled,
            UserPurgeStatus::AwaitingCode,
            &action(canceled.id()),
            None,
        )
        .await
        .unwrap();
    let request = scheduled(user.id(), Utc::now() - Duration::minutes(1));
    repository
        .register(&request, None, &action(request.id()), &[])
        .await
        .unwrap();

    assert!(
        users
            .purge(&user, &[], request.id(), &action(user.id()), &[])
            .await
            .unwrap()
    );

    assert!(
        repository
            .find_by_id(canceled.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(repository.find_by_id(request.id()).await.unwrap().is_none());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn record_inbox_writes_once(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserPurgeRequestRepository::new(pool);
    let entry = entry();

    assert!(repository.record_inbox(&entry).await.unwrap());
    assert!(!repository.record_inbox(&entry).await.unwrap());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_job_purges_a_user_removed_while_the_purge_was_scheduled(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = ana(&pool).await;
    let request = super::scheduled_purge(&pool, user.id()).await;
    user.remove(Utc::now());
    users.update(&user, &action(user.id())).await.unwrap();
    assert!(
        users
            .find_by_id_including_removed(user.id())
            .await
            .unwrap()
            .is_some()
    );

    let response = crate::start_scheduled_user_purges_usecase(pool.clone(), super::catalog())
        .handle(
            &shared_kernel::Caller::system(None),
            crate::StartScheduledUserPurgesRequest,
        )
        .await
        .unwrap();

    assert_eq!(response.purged, 1);
    assert!(
        users
            .find_by_id_including_removed(user.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        PgUserPurgeRequestRepository::new(pool.clone())
            .find_by_id(request.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        outbox_types(&pool)
            .await
            .contains(&"UserPurged".to_string())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_due_takes_at_most_100_requests_per_run(pool: PgPool) {
    sqlx::raw_sql(
        "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at)
         SELECT gen_random_uuid(), 'Usuário', 'u' || n || '@example.com', '+55149' || lpad(n::text, 8, '0'),
                lpad(n::text, 11, '0'), now(), now()
         FROM generate_series(1, 101) AS n;
         INSERT INTO party.user_purge_requests (id, user_id, channel, status, purge_at, created_at)
         SELECT gen_random_uuid(), id, 'email', 'scheduled', now() - interval '1 minute', now()
         FROM party.users;",
    )
    .execute(&pool)
    .await
    .unwrap();

    let due = PgUserPurgeRequestRepository::new(pool)
        .find_due(Utc::now())
        .await
        .unwrap();

    assert_eq!(due.len(), 100);
}
