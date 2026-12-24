use std::collections::BTreeSet;

use shared_kernel::storage::InMemoryFileStorage;

use super::*;
use crate::jobs::{Outcome, run_once};

struct Row {
    state: &'static str,
    expires: &'static str,
    leased: Option<&'static str>,
    ended: Option<&'static str>,
    cleaned: Option<&'static str>,
}

const COMPLETE: Row = Row {
    state: "complete",
    expires: "1 hour",
    leased: None,
    ended: None,
    cleaned: None,
};

const ENDED: Row = Row {
    state: "canceled",
    expires: "1 hour",
    leased: None,
    ended: Some("-3 minutes"),
    cleaned: None,
};

async fn insert(pool: &PgPool, company_id: Uuid, row: &Row) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO upload.sessions
           (id, company_id, user_id, purpose, target_key, size_bytes, sha256, part_size, parts_total,
            media_type, state, created_at, expires_at, lease_id, leased_until, ended_at, cleaned_at)
         VALUES ($1, $2, $1, 'finance_document', $3, 2097153, $3, 1048576, 3, 'application/pdf',
                 $4, now(), now() + $5::interval,
                 CASE WHEN $6::text IS NOT NULL THEN gen_random_uuid() END, now() + $6::interval,
                 now() + $7::interval, now() + $8::interval)",
    )
    .bind(id)
    .bind(company_id)
    .bind(&[1_u8; 32][..])
    .bind(row.state)
    .bind(row.expires)
    .bind(row.leased)
    .bind(row.ended)
    .bind(row.cleaned)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn state(pool: &PgPool, id: Uuid) -> Option<(String, bool, bool)> {
    sqlx::query_as(
        "SELECT state, ended_at IS NOT NULL, cleaned_at IS NOT NULL
         FROM upload.sessions WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .unwrap()
}

fn is(state: &str, ended: bool, cleaned: bool) -> Option<(String, bool, bool)> {
    Some((state.to_string(), ended, cleaned))
}

#[sqlx::test]
async fn the_sweep_ends_leases_and_expires_what_is_overdue(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = InMemoryFileStorage::default();
    let company_id = Uuid::now_v7();
    let claimed = |expires, leased| Row {
        state: "claimed",
        expires,
        leased: Some(leased),
        ..COMPLETE
    };
    let kept = insert(&pool, company_id, &COMPLETE).await;
    let open = insert(
        &pool,
        company_id,
        &Row {
            state: "open",
            expires: "-1 second",
            ..COMPLETE
        },
    )
    .await;
    let complete = insert(
        &pool,
        company_id,
        &Row {
            expires: "-1 second",
            ..COMPLETE
        },
    )
    .await;
    let held = insert(&pool, company_id, &claimed("-1 second", "1 minute")).await;
    let lapsed = insert(&pool, company_id, &claimed("1 hour", "-1 second")).await;
    let both = insert(&pool, company_id, &claimed("-1 second", "-1 second")).await;

    let swept = sweep(&pool, &storage, 200).await.unwrap();

    assert_eq!(
        swept,
        Swept {
            leases: 2,
            expired: 3,
            cleaned: 0,
            forgotten: 0
        }
    );
    assert_eq!(state(&pool, kept).await, is("complete", false, false));
    assert_eq!(state(&pool, held).await, is("claimed", false, false));
    assert_eq!(state(&pool, lapsed).await, is("complete", false, false));
    for id in [open, complete, both] {
        assert_eq!(state(&pool, id).await, is("expired", true, false));
    }
}

#[sqlx::test]
async fn the_sweep_deletes_the_parts_of_ended_uploads_after_two_minutes(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = InMemoryFileStorage::default();
    let company_id = Uuid::now_v7();
    let live = insert(&pool, company_id, &COMPLETE).await;
    let recent = insert(
        &pool,
        company_id,
        &Row {
            ended: Some("-1 minute"),
            ..ENDED
        },
    )
    .await;
    let mut ended = Vec::new();
    for state in ["settled", "expired", "canceled", "failed"] {
        ended.push(insert(&pool, company_id, &Row { state, ..ENDED }).await);
    }
    sqlx::query(
        "INSERT INTO upload.parts (session_id, number, size_bytes, sha256, received_at)
         VALUES ($1, 1, 1048576, $2, now())",
    )
    .bind(ended[0])
    .bind(&[1_u8; 32][..])
    .execute(&pool)
    .await
    .unwrap();
    for id in ended.iter().chain([&live, &recent]) {
        for number in [1, 3] {
            storage.insert(&part_key(company_id, *id, number), b"part");
        }
    }

    let swept = sweep(&pool, &storage, 200).await.unwrap();

    assert_eq!(swept.cleaned, 4);
    let kept: BTreeSet<String> = storage.keys().into_iter().collect();
    let expected: BTreeSet<String> = [live, recent]
        .iter()
        .flat_map(|id| [1, 3].map(|number| part_key(company_id, *id, number)))
        .collect();
    assert_eq!(kept, expected);
    assert_eq!(state(&pool, ended[0]).await, is("settled", true, true));
    assert_eq!(sweep(&pool, &storage, 200).await.unwrap(), Swept::default());
}

#[sqlx::test]
async fn a_storage_error_keeps_one_upload_for_the_next_run_and_cleans_the_others(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = InMemoryFileStorage::default();
    let company_id = Uuid::now_v7();
    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(insert(&pool, company_id, &ENDED).await);
    }
    let stuck = part_key(company_id, ids[0], 2);
    storage.fail_deletes_of(&stuck, true);

    assert_eq!(sweep(&pool, &storage, 1).await.unwrap().cleaned, 4);
    assert_eq!(state(&pool, ids[0]).await, is("canceled", true, false));

    storage.fail_deletes_of(&stuck, false);
    assert_eq!(sweep(&pool, &storage, 1).await.unwrap().cleaned, 1);
    assert_eq!(state(&pool, ids[0]).await, is("canceled", true, true));
}

#[sqlx::test]
async fn the_sweep_forgets_what_was_cleaned_a_week_ago_with_its_parts(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = InMemoryFileStorage::default();
    let company_id = Uuid::now_v7();
    let cleaned = |cleaned| Row {
        ended: Some("-8 days"),
        cleaned: Some(cleaned),
        ..ENDED
    };
    let old = insert(&pool, company_id, &cleaned("-7 days -1 minute")).await;
    let recent = insert(&pool, company_id, &cleaned("-6 days")).await;
    sqlx::query(
        "INSERT INTO upload.parts (session_id, number, size_bytes, sha256, received_at)
         VALUES ($1, 1, 5, $2, now())",
    )
    .bind(old)
    .bind(&[1_u8; 32][..])
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(sweep(&pool, &storage, 200).await.unwrap().forgotten, 1);

    assert_eq!(state(&pool, old).await, None);
    assert!(state(&pool, recent).await.is_some());
    let parts: i64 = sqlx::query_scalar("SELECT count(*) FROM upload.parts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(parts, 0);
}

#[sqlx::test]
async fn every_batch_is_swept_in_one_run(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = InMemoryFileStorage::default();
    let company_id = Uuid::now_v7();
    for _ in 0..5 {
        let overdue = Row {
            expires: "-1 second",
            ..COMPLETE
        };
        insert(&pool, company_id, &overdue).await;
        insert(&pool, company_id, &ENDED).await;
    }

    let swept = sweep(&pool, &storage, 2).await.unwrap();

    assert_eq!((swept.expired, swept.cleaned), (5, 5));
}

#[sqlx::test]
async fn a_row_held_by_a_request_is_skipped_without_waiting(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = InMemoryFileStorage::default();
    let company_id = Uuid::now_v7();
    let overdue = Row {
        expires: "-1 second",
        ..COMPLETE
    };
    let held = insert(&pool, company_id, &overdue).await;
    let free = insert(&pool, company_id, &overdue).await;
    let mut request = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM upload.sessions WHERE id = $1 FOR NO KEY UPDATE")
        .bind(held)
        .execute(&mut *request)
        .await
        .unwrap();

    let swept = tokio::time::timeout(Duration::from_secs(5), sweep(&pool, &storage, 200))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(swept.expired, 1);
    assert_eq!(state(&pool, held).await, is("complete", false, false));
    assert_eq!(state(&pool, free).await, is("expired", true, false));
    request.rollback().await.unwrap();
    assert_eq!(sweep(&pool, &storage, 200).await.unwrap().expired, 1);
}

#[sqlx::test]
async fn the_job_sweeps_every_five_minutes(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let job = job(Arc::new(InMemoryFileStorage::default()));
    insert(&pool, Uuid::now_v7(), &ENDED).await;

    assert_eq!(job.every, Duration::from_secs(5 * 60));
    assert_eq!(run_once(&pool, &job).await, Outcome::Ran(1));
    assert_eq!(run_once(&pool, &job).await, Outcome::Ran(0));
}
