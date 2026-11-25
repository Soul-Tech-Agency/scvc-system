use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, latest_rejection_of, latest_state, lock_camera};
use crate::application::repositories::traits::stream_event_repository::{
    EventMark, PruneAction, PruneCount, StreamEventRepository, StreamMarker, WatchedCamera,
};
use crate::enterprise::entities::stream_event::StreamEvent;
use crate::enterprise::value_objects::stream_event_kind::{StreamEventKind, StreamEventReason};

#[derive(sqlx::FromRow)]
struct WatchedRow {
    id: Uuid,
    company_id: Uuid,
    removed: bool,
    secret_rotated_at: DateTime<Utc>,
    state_id: Option<Uuid>,
    state_kind: Option<String>,
    state_at: Option<DateTime<Utc>>,
    codec_id: Option<Uuid>,
    codec_at: Option<DateTime<Utc>>,
}

impl WatchedRow {
    fn into_watched(self) -> Result<WatchedCamera, RepositoryError> {
        let latest_state = match (self.state_id, self.state_kind, self.state_at) {
            (Some(id), Some(kind), Some(occurred_at)) => Some(EventMark {
                id,
                kind: StreamEventKind::parse(&kind).map_err(corrupt)?,
                occurred_at,
            }),
            _ => None,
        };
        let latest_codec_rejection = match (self.codec_id, self.codec_at) {
            (Some(id), Some(occurred_at)) => Some(EventMark {
                id,
                kind: StreamEventKind::Rejected,
                occurred_at,
            }),
            _ => None,
        };
        Ok(WatchedCamera {
            camera_id: self.id,
            company_id: self.company_id,
            removed: self.removed,
            secret_rotated_at: self.secret_rotated_at,
            latest_state,
            latest_codec_rejection,
        })
    }
}

async fn insert(conn: &mut PgConnection, event: &StreamEvent) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO monitoring.camera_stream_events
           (id, company_id, camera_id, kind, reason, codec, has_audio, remote_ip, occurred_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(event.id())
    .bind(event.company_id())
    .bind(event.camera_id())
    .bind(event.kind().as_str())
    .bind(event.reason().map(StreamEventReason::as_str))
    .bind(event.codec())
    .bind(event.has_audio())
    .bind(event.remote_ip())
    .bind(event.occurred_at())
    .execute(conn)
    .await?;
    Ok(())
}

async fn marker(conn: &mut PgConnection, camera_id: Uuid) -> Result<StreamMarker, RepositoryError> {
    let (latest_state, latest_codec_rejection): (Option<Uuid>, Option<Uuid>) =
        sqlx::query_as(concat!(
            "SELECT (SELECT s.id FROM (",
            latest_state!("$1"),
            ") s),
                    (SELECT r.id FROM (",
            latest_rejection_of!("$1", "codec_not_supported"),
            ") r)"
        ))
        .bind(camera_id)
        .fetch_one(conn)
        .await?;
    Ok(StreamMarker {
        latest_state,
        latest_codec_rejection,
    })
}

pub struct PgStreamEventRepository {
    pool: PgPool,
}

impl PgStreamEventRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StreamEventRepository for PgStreamEventRepository {
    async fn latest_rejection_at(
        &self,
        camera_id: Uuid,
        reason: StreamEventReason,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT occurred_at FROM monitoring.camera_stream_events
             WHERE camera_id = $1 AND kind = 'publish_rejected' AND reason = $2
             ORDER BY occurred_at DESC, id DESC LIMIT 1",
        )
        .bind(camera_id)
        .bind(reason.as_str())
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn record_rejection(
        &self,
        event: &StreamEvent,
        action: &ActionPerformed,
        unless_since: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_camera(&mut tx, event.camera_id()).await?;
        let recent: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM monitoring.camera_stream_events
               WHERE camera_id = $1 AND kind = 'publish_rejected' AND reason = $2
                 AND occurred_at > $3)",
        )
        .bind(event.camera_id())
        .bind(event.reason().map(StreamEventReason::as_str))
        .bind(unless_since)
        .fetch_one(&mut *tx)
        .await?;
        if recent {
            return Ok(false);
        }
        insert(&mut tx, event).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn live_camera_ids(&self) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(concat!(
            "SELECT c.id FROM monitoring.cameras c
             JOIN LATERAL (",
            latest_state!("c.id"),
            ") st ON true
             WHERE st.kind = 'publish_started' ORDER BY c.id"
        ))
        .fetch_all(&self.pool)
        .await?)
    }

    async fn watched(&self, ids: &[Uuid]) -> Result<Vec<WatchedCamera>, RepositoryError> {
        sqlx::query_as::<_, WatchedRow>(concat!(
            "SELECT c.id, c.company_id, c.deleted_at IS NOT NULL AS removed, c.secret_rotated_at,
                    st.id AS state_id, st.kind AS state_kind, st.occurred_at AS state_at,
                    cr.id AS codec_id, cr.occurred_at AS codec_at
             FROM monitoring.cameras c
             LEFT JOIN LATERAL (",
            latest_state!("c.id"),
            ") st ON true
             LEFT JOIN LATERAL (",
            latest_rejection_of!("c.id", "codec_not_supported"),
            ") cr ON true
             WHERE c.id = ANY($1) ORDER BY c.id"
        ))
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(WatchedRow::into_watched)
        .collect()
    }

    async fn append(
        &self,
        camera_id: Uuid,
        expected: StreamMarker,
        writes: &[(StreamEvent, ActionPerformed)],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_camera(&mut tx, camera_id).await?;
        if marker(&mut tx, camera_id).await? != expected {
            return Ok(false);
        }
        for (event, action) in writes {
            insert(&mut tx, event).await?;
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn prune(
        &self,
        cutoff: DateTime<Utc>,
        action: &PruneAction,
    ) -> Result<Vec<PruneCount>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted: Vec<(Uuid, i64)> = sqlx::query_as(concat!(
            "WITH keep AS (
               SELECT st.id FROM monitoring.cameras c
               CROSS JOIN LATERAL (",
            latest_state!("c.id"),
            ") st
               UNION ALL
               SELECT r.id FROM monitoring.cameras c
               CROSS JOIN LATERAL (",
            latest_rejection_of!("c.id", "invalid_credential"),
            ") r
               UNION ALL
               SELECT r.id FROM monitoring.cameras c
               CROSS JOIN LATERAL (",
            latest_rejection_of!("c.id", "camera_removed"),
            ") r
               UNION ALL
               SELECT r.id FROM monitoring.cameras c
               CROSS JOIN LATERAL (",
            latest_rejection_of!("c.id", "codec_not_supported"),
            ") r
             ), deleted AS (
               DELETE FROM monitoring.camera_stream_events e
               WHERE e.occurred_at < $1 AND NOT EXISTS (SELECT 1 FROM keep k WHERE k.id = e.id)
               RETURNING e.company_id
             )
             SELECT company_id, count(*) FROM deleted GROUP BY company_id"
        ))
        .bind(cutoff)
        .fetch_all(&mut *tx)
        .await?;
        let erased: Vec<(Uuid, i64)> = sqlx::query_as(
            "WITH erased AS (
               UPDATE monitoring.camera_stream_events SET remote_ip = NULL
               WHERE occurred_at < $1 AND remote_ip IS NOT NULL
               RETURNING company_id
             )
             SELECT company_id, count(*) FROM erased GROUP BY company_id",
        )
        .bind(cutoff)
        .fetch_all(&mut *tx)
        .await?;

        let mut counts: BTreeMap<Uuid, PruneCount> = BTreeMap::new();
        let empty = |company_id: Uuid| PruneCount {
            company_id,
            deleted: 0,
            ips_erased: 0,
        };
        for (company_id, count) in deleted {
            counts
                .entry(company_id)
                .or_insert_with(|| empty(company_id))
                .deleted = count;
        }
        for (company_id, count) in erased {
            counts
                .entry(company_id)
                .or_insert_with(|| empty(company_id))
                .ips_erased = count;
        }
        let counts: Vec<PruneCount> = counts.into_values().collect();
        for count in &counts {
            outbox::enqueue(&mut tx, &action(*count), &[]).await?;
        }
        tx.commit().await?;
        Ok(counts)
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use chrono::TimeDelta;
    use shared_kernel::{Actor, Caller};

    use super::*;
    use crate::application::repositories::traits::camera_repository::CameraRepository;
    use crate::enterprise::entities::camera::Camera;
    use crate::enterprise::value_objects::camera_stream::StreamState;
    use crate::enterprise::value_objects::publish_secret::PublishSecret;
    use crate::infra::database::camera_repository::PgCameraRepository;
    use crate::infra::database::testing::{migrate, outbox_actions};

    const IP: &str = "198.51.100.20";

    fn secret() -> PublishSecret {
        PublishSecret::generate(|bytes| {
            bytes.fill(4);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    async fn registered(pool: &PgPool, company_id: Uuid, name: &str) -> Camera {
        let camera = Camera::new(
            company_id,
            name,
            None,
            None,
            &secret(),
            shared_kernel::now(),
        )
        .unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "monitoring.camera.register",
            "camera",
            camera.id(),
        );
        PgCameraRepository::new(pool.clone())
            .register(&camera, &action)
            .await
            .unwrap();
        camera
    }

    fn action(event: &StreamEvent) -> ActionPerformed {
        crate::application::usecases::stream_event_action(
            &Actor::system(None, event.company_id()),
            event,
        )
    }

    async fn add(repository: &PgStreamEventRepository, event: &StreamEvent) {
        let mut tx = repository.pool.begin().await.unwrap();
        insert(&mut tx, event).await.unwrap();
        tx.commit().await.unwrap();
    }

    fn at(minutes_ago: i64) -> DateTime<Utc> {
        shared_kernel::now() - TimeDelta::minutes(minutes_ago)
    }

    fn rejected(camera: &Camera, reason: StreamEventReason, when: DateTime<Utc>) -> StreamEvent {
        StreamEvent::rejected(
            camera.company_id(),
            camera.id(),
            reason,
            None,
            Some(IP),
            when,
        )
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_camera_query_derives_status_codec_audio_and_the_last_rejection(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgStreamEventRepository::new(pool.clone());
        let cameras = PgCameraRepository::new(pool.clone());
        let camera = registered(&pool, Uuid::now_v7(), "Portaria").await;

        let fresh = cameras
            .find_by_id(camera.company_id(), camera.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(fresh.status().state, StreamState::Offline);
        assert_eq!(fresh.status().since, None);

        add(
            &repository,
            &rejected(&camera, StreamEventReason::InvalidCredential, at(30)),
        )
        .await;
        let started = StreamEvent::started(
            camera.company_id(),
            camera.id(),
            Some("H265"),
            true,
            Some(IP),
            at(20),
        );
        add(&repository, &started).await;
        add(
            &repository,
            &rejected(&camera, StreamEventReason::CameraRemoved, at(15)),
        )
        .await;
        add(
            &repository,
            &rejected(&camera, StreamEventReason::InvalidCredential, at(10)),
        )
        .await;

        let live = cameras.find_any(camera.id()).await.unwrap().unwrap();
        assert_eq!(live.status().state, StreamState::Online);
        assert_eq!(live.status().since, Some(started.occurred_at()));
        assert_eq!(live.status().codec.as_deref(), Some("H265"));
        assert!(live.audio_detected());
        let rejection = live.last_rejection().unwrap();
        assert_eq!(rejection.reason, StreamEventReason::InvalidCredential);

        let stopped = StreamEvent::stopped(camera.company_id(), camera.id(), false, at(5));
        add(&repository, &stopped).await;
        let offline = cameras.find_any(camera.id()).await.unwrap().unwrap();
        assert_eq!(offline.status().state, StreamState::Offline);
        assert_eq!(offline.status().since, Some(stopped.occurred_at()));
        assert_eq!(offline.status().codec.as_deref(), Some("H265"));
        assert!(!offline.audio_detected());

        let restarted = StreamEvent::started(
            camera.company_id(),
            camera.id(),
            Some("H264"),
            false,
            None,
            at(1),
        );
        add(&repository, &restarted).await;
        let again = cameras.find_any(camera.id()).await.unwrap().unwrap();
        assert_eq!(again.last_rejection(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn append_writes_the_events_with_their_actions_only_when_nothing_changed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgStreamEventRepository::new(pool.clone());
        let camera = registered(&pool, Uuid::now_v7(), "Portaria").await;
        let watched = repository.watched(&[camera.id()]).await.unwrap();
        assert_eq!(watched.len(), 1);
        assert!(!watched[0].is_live());
        let started = StreamEvent::started(
            camera.company_id(),
            camera.id(),
            Some("H264"),
            false,
            Some(IP),
            at(1),
        );

        assert!(
            repository
                .append(
                    camera.id(),
                    watched[0].marker(),
                    &[(started.clone(), action(&started))]
                )
                .await
                .unwrap()
        );
        let stale = StreamEvent::stopped(camera.company_id(), camera.id(), false, at(0));
        assert!(
            !repository
                .append(
                    camera.id(),
                    watched[0].marker(),
                    &[(stale.clone(), action(&stale))]
                )
                .await
                .unwrap()
        );

        assert_eq!(
            repository.live_camera_ids().await.unwrap(),
            vec![camera.id()]
        );
        let watched = repository.watched(&[camera.id()]).await.unwrap();
        assert_eq!(
            watched[0].latest_state.map(|mark| mark.id),
            Some(started.id())
        );
        let actions = outbox_actions(&pool).await;
        assert_eq!(actions.len(), 2);
        assert!(!actions.iter().any(|action| action.to_string().contains(IP)));
    }

    #[sqlx::test(migrations = false)]
    async fn record_rejection_throttles_per_reason(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgStreamEventRepository::new(pool.clone());
        let camera = registered(&pool, Uuid::now_v7(), "Portaria").await;
        let first = rejected(&camera, StreamEventReason::InvalidCredential, at(0));
        let window = first.occurred_at() - TimeDelta::minutes(1);

        assert!(
            repository
                .record_rejection(&first, &action(&first), window)
                .await
                .unwrap()
        );
        let second = rejected(&camera, StreamEventReason::InvalidCredential, at(0));
        assert!(
            !repository
                .record_rejection(&second, &action(&second), window)
                .await
                .unwrap()
        );
        let other = rejected(&camera, StreamEventReason::CameraRemoved, at(0));
        assert!(
            repository
                .record_rejection(&other, &action(&other), window)
                .await
                .unwrap()
        );
        assert_eq!(
            repository
                .latest_rejection_at(camera.id(), StreamEventReason::InvalidCredential)
                .await
                .unwrap(),
            Some(first.occurred_at())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn two_concurrent_rejections_of_one_camera_write_one_event(pool: PgPool) {
        migrate(&pool).await;
        let camera = registered(&pool, Uuid::now_v7(), "Portaria").await;
        let mut tasks = Vec::new();
        for _ in 0..8 {
            let repository = PgStreamEventRepository::new(pool.clone());
            let event = rejected(&camera, StreamEventReason::InvalidCredential, at(0));
            tasks.push(tokio::spawn(async move {
                let window = event.occurred_at() - TimeDelta::minutes(1);
                repository
                    .record_rejection(&event, &action(&event), window)
                    .await
                    .unwrap()
            }));
        }
        let mut written = 0;
        for task in tasks {
            written += usize::from(task.await.unwrap());
        }

        assert_eq!(written, 1);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM monitoring.camera_stream_events")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn prune_keeps_the_latest_state_and_rejection_per_reason_and_erases_old_ips(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgStreamEventRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let camera = registered(&pool, company_id, "Portaria").await;
        let other = registered(&pool, Uuid::now_v7(), "Silo").await;
        let days = |n: i64| shared_kernel::now() - TimeDelta::days(n);
        let old_start = StreamEvent::started(
            company_id,
            camera.id(),
            Some("H264"),
            false,
            Some(IP),
            days(200),
        );
        let latest_start = StreamEvent::started(
            company_id,
            camera.id(),
            Some("H264"),
            false,
            Some(IP),
            days(100),
        );
        let old_invalid = rejected(&camera, StreamEventReason::InvalidCredential, days(150));
        let kept_invalid = rejected(&camera, StreamEventReason::InvalidCredential, days(120));
        let recent_removed = rejected(&camera, StreamEventReason::CameraRemoved, days(3));
        let other_recent = StreamEvent::started(
            other.company_id(),
            other.id(),
            Some("H264"),
            false,
            Some(IP),
            days(1),
        );
        for event in [
            &old_start,
            &latest_start,
            &old_invalid,
            &kept_invalid,
            &recent_removed,
            &other_recent,
        ] {
            add(&repository, event).await;
        }
        let cutoff = days(90);
        let make = |count: PruneCount| {
            ActionPerformed::new(
                &Actor::system(None, count.company_id),
                "monitoring.camera_stream_event.prune",
                "company",
                count.company_id,
            )
            .after(serde_json::json!({ "deleted": count.deleted, "ips_erased": count.ips_erased }))
        };

        let counts = repository.prune(cutoff, &make).await.unwrap();

        assert_eq!(
            counts,
            vec![PruneCount {
                company_id,
                deleted: 2,
                ips_erased: 2
            }]
        );
        let rows: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT id, remote_ip FROM monitoring.camera_stream_events ORDER BY occurred_at, id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            rows,
            vec![
                (kept_invalid.id(), None),
                (latest_start.id(), None),
                (recent_removed.id(), Some(IP.to_string())),
                (other_recent.id(), Some(IP.to_string())),
            ]
        );
        assert_eq!(outbox_actions(&pool).await.len(), 3);
        assert!(repository.prune(cutoff, &make).await.unwrap().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_latest_event_probes_use_the_partial_indexes(pool: PgPool) {
        migrate(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("SET enable_seqscan = off")
            .execute(&mut *conn)
            .await
            .unwrap();
        let camera_id = Uuid::now_v7();

        for (sql, index) in [
            (
                concat!("EXPLAIN ", latest_state!("$1")),
                "camera_stream_events_state_idx",
            ),
            (
                concat!(
                    "EXPLAIN ",
                    latest_rejection_of!("$1", "codec_not_supported")
                ),
                "camera_stream_events_rejection_idx",
            ),
        ] {
            let plan: Vec<String> = sqlx::query_scalar(sql)
                .bind(camera_id)
                .fetch_all(&mut *conn)
                .await
                .unwrap();
            assert!(plan.join("\n").contains(index), "{plan:?}");
        }
    }
}
