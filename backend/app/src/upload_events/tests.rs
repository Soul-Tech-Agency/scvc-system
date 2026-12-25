use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use shared_kernel::storage::{ByteStream, InMemoryFileStorage, StoredFile};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::*;

const LIVE: [&str; 3] = ["open", "complete", "claimed"];

async fn insert(
    pool: &PgPool,
    (user_id, company_id): (Uuid, Uuid),
    state: &str,
    created_at: DateTime<Utc>,
    cleaned: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO upload.sessions
           (id, company_id, user_id, purpose, target_key, size_bytes, sha256, part_size, parts_total,
            media_type, state, created_at, expires_at, lease_id, leased_until, ended_at, cleaned_at)
         VALUES ($1, $2, $3, 'finance_document', decode(md5($1::text) || md5($1::text), 'hex'),
                 100, $4, 1048576, 1, 'application/pdf', $5, $6, now() + interval '1 hour',
                 CASE WHEN $5 = 'claimed' THEN gen_random_uuid() END,
                 CASE WHEN $5 = 'claimed' THEN now() + interval '1 hour' END,
                 CASE WHEN $5 IN ('settled', 'canceled') THEN now() END,
                 CASE WHEN $7 THEN now() END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(user_id)
    .bind(&[1_u8; 32][..])
    .bind(state)
    .bind(created_at)
    .bind(cleaned)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn state(pool: &PgPool, id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT state FROM upload.sessions WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
}

async fn deliver<E: Event>(pool: &PgPool, storage: Arc<dyn FileStorage>, event: &EventEnvelope) {
    let subscribers = subscribers(pool.clone(), storage);
    let subscriber = subscribers
        .iter()
        .find(|subscriber| subscriber.event_type() == E::TYPE)
        .unwrap();
    subscriber.handle(event).await.unwrap();
}

fn storage() -> Arc<InMemoryFileStorage> {
    Arc::new(InMemoryFileStorage::default())
}

#[sqlx::test]
async fn a_removed_member_loses_the_live_uploads_opened_until_the_removal(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let removed_at = Utc::now() - Duration::minutes(10);
    let member = (Uuid::now_v7(), Uuid::now_v7());
    let mut lost = Vec::new();
    for state in LIVE {
        lost.push(insert(&pool, member, state, removed_at, false).await);
    }
    let clocks_apart = removed_at + Duration::seconds(5);
    lost.push(insert(&pool, member, "open", clocks_apart, false).await);
    let added_back = removed_at + Duration::seconds(6);
    let elsewhere = (member.0, Uuid::now_v7());
    let colleague = (Uuid::now_v7(), member.1);
    let kept = [
        insert(&pool, member, "open", added_back, false).await,
        insert(&pool, elsewhere, "open", removed_at, false).await,
        insert(&pool, colleague, "open", removed_at, false).await,
    ];
    let settled = insert(&pool, member, "settled", removed_at, false).await;
    let event = EventEnvelope::new(
        &Actor::system(None, Uuid::nil()),
        &MemberRemoved {
            company_id: member.1,
            user_id: member.0,
            removed_at,
        },
    );

    deliver::<MemberRemoved>(&pool, storage(), &event).await;

    for id in lost {
        assert_eq!(state(&pool, id).await.as_deref(), Some("canceled"));
    }
    for id in kept {
        assert_eq!(state(&pool, id).await.as_deref(), Some("open"));
    }
    assert_eq!(state(&pool, settled).await.as_deref(), Some("settled"));

    let after = insert(&pool, member, "open", removed_at, false).await;
    deliver::<MemberRemoved>(&pool, storage(), &event).await;
    assert_eq!(state(&pool, after).await.as_deref(), Some("open"));
}

#[sqlx::test]
async fn a_purged_users_uploads_are_canceled_and_the_cleaned_ones_forgotten(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let user_id = Uuid::now_v7();
    let of_user = || (user_id, Uuid::now_v7());
    let mut live = Vec::new();
    for state in LIVE {
        live.push(insert(&pool, of_user(), state, Utc::now(), false).await);
    }
    let waiting = insert(&pool, of_user(), "settled", Utc::now(), false).await;
    let cleaned = insert(&pool, of_user(), "settled", Utc::now(), true).await;
    let another = (Uuid::now_v7(), Uuid::now_v7());
    let others = insert(&pool, another, "open", Utc::now(), false).await;
    let others_cleaned = insert(&pool, another, "canceled", Utc::now(), true).await;
    let event = EventEnvelope::new(&Actor::system(None, Uuid::nil()), &UserPurged { user_id });

    for _ in 0..2 {
        deliver::<UserPurged>(&pool, storage(), &event).await;

        for id in &live {
            assert_eq!(state(&pool, *id).await.as_deref(), Some("canceled"));
        }
        assert_eq!(state(&pool, waiting).await.as_deref(), Some("settled"));
        assert_eq!(state(&pool, cleaned).await, None);
        assert_eq!(state(&pool, others).await.as_deref(), Some("open"));
        assert!(state(&pool, others_cleaned).await.is_some());
    }
}

/// A storage that writes `late` after each `delete_prefix`, as a part in flight would, and tells
/// how many rows were left at each one.
struct Racing {
    files: InMemoryFileStorage,
    pool: PgPool,
    late: Mutex<Option<String>>,
    rows: Mutex<Vec<i64>>,
}

#[async_trait]
impl FileStorage for Racing {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
        self.files.put(key, body).await
    }

    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
        self.files.get(key).await
    }

    async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
        self.files.delete(key).await
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        let deleted = self.files.delete_prefix(prefix).await?;
        let rows = sqlx::query_scalar("SELECT count(*) FROM upload.sessions")
            .fetch_one(&self.pool)
            .await
            .unwrap();
        self.rows.lock().unwrap().push(rows);
        if let Some(late) = self.late.lock().unwrap().take() {
            self.files.insert(&late, b"late");
        }
        Ok(deleted)
    }
}

#[sqlx::test]
async fn a_purged_companys_objects_go_before_its_rows_and_once_more_at_the_end(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let company_id = Uuid::now_v7();
    let neighbor = Uuid::now_v7();
    insert(
        &pool,
        (Uuid::now_v7(), company_id),
        "open",
        Utc::now(),
        false,
    )
    .await;
    insert(
        &pool,
        (Uuid::now_v7(), company_id),
        "settled",
        Utc::now(),
        true,
    )
    .await;
    let kept = insert(&pool, (Uuid::now_v7(), neighbor), "open", Utc::now(), false).await;
    let files = InMemoryFileStorage::default();
    files.insert(&format!("upload/{company_id}/a.1"), b"part");
    let theirs = format!("upload/{neighbor}/b.1");
    files.insert(&theirs, b"part");
    let storage = Arc::new(Racing {
        files,
        pool: pool.clone(),
        late: Mutex::new(Some(format!("upload/{company_id}/a.2"))),
        rows: Mutex::default(),
    });
    let event = EventEnvelope::new(
        &Actor::system(None, Uuid::nil()),
        &CompanyPurged { company_id },
    );

    for _ in 0..2 {
        deliver::<CompanyPurged>(&pool, storage.clone(), &event).await;

        assert_eq!(storage.files.keys(), std::slice::from_ref(&theirs));
        assert_eq!(state(&pool, kept).await.as_deref(), Some("open"));
    }
    assert_eq!(*storage.rows.lock().unwrap(), [3, 1, 1, 1]);
}

#[sqlx::test]
async fn a_storage_failure_keeps_the_rows_for_the_next_delivery(pool: PgPool) {
    sqlx::migrate!().run(&pool).await.unwrap();
    let company_id = Uuid::now_v7();
    let id = insert(
        &pool,
        (Uuid::now_v7(), company_id),
        "open",
        Utc::now(),
        false,
    )
    .await;
    let files = storage();
    files.insert(&format!("upload/{company_id}/a.1"), b"part");
    files.fail_deletes(true);
    let event = EventEnvelope::new(
        &Actor::system(None, Uuid::nil()),
        &CompanyPurged { company_id },
    );
    let subscriber = CompanyPurgedSubscriber {
        pool: pool.clone(),
        file_storage: files.clone(),
    };

    assert!(subscriber.handle(&event).await.is_err());
    assert!(state(&pool, id).await.is_some());

    files.fail_deletes(false);
    subscriber.handle(&event).await.unwrap();
    assert_eq!(state(&pool, id).await, None);
    assert!(files.keys().is_empty());
}
