use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt, latest_rejection_of, latest_state};
use crate::application::repositories::traits::camera_repository::{
    CameraCredential, CameraRepository, CompanyCounts, CompanyRemovedAction,
};
use crate::enterprise::entities::camera::{Camera, CameraRecord};
use crate::enterprise::value_objects::camera_stream::{
    CameraStream, LastRejection, LatestStart, LatestState,
};
use crate::enterprise::value_objects::publish_secret::PublishSecretHash;
use crate::enterprise::value_objects::stream_event_kind::StreamEventReason;

macro_rules! select_cameras {
    () => {
        concat!(
            "SELECT c.id, c.company_id, c.name, c.location, c.retention_days,
                    c.publish_secret_hash, c.secret_rotated_at, c.created_at, c.deleted_at,
                    st.kind AS state_kind, st.occurred_at AS state_at,
                    ss.occurred_at AS start_at, ss.codec AS start_codec,
                    ss.has_audio AS start_audio,
                    rj.reason AS rejection_reason, rj.codec AS rejection_codec,
                    rj.occurred_at AS rejection_at
             FROM monitoring.cameras c
             LEFT JOIN LATERAL (",
            latest_state!("c.id"),
            ") st ON true
             LEFT JOIN LATERAL (
               SELECT e.occurred_at, e.codec, e.has_audio
               FROM monitoring.camera_stream_events e
               WHERE e.camera_id = c.id AND e.kind = 'publish_started'
               ORDER BY e.occurred_at DESC, e.id DESC LIMIT 1
             ) ss ON true
             LEFT JOIN LATERAL (
               SELECT r.reason, r.codec, r.occurred_at FROM (
                 (",
            latest_rejection_of!("c.id", "invalid_credential"),
            ")
                 UNION ALL (",
            latest_rejection_of!("c.id", "camera_removed"),
            ")
                 UNION ALL (",
            latest_rejection_of!("c.id", "codec_not_supported"),
            ")
               ) r ORDER BY r.occurred_at DESC, r.id DESC LIMIT 1
             ) rj ON true"
        )
    };
}

#[derive(sqlx::FromRow)]
struct CameraRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    location: Option<String>,
    retention_days: i16,
    publish_secret_hash: String,
    secret_rotated_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    state_kind: Option<String>,
    state_at: Option<DateTime<Utc>>,
    start_at: Option<DateTime<Utc>>,
    start_codec: Option<String>,
    start_audio: Option<bool>,
    rejection_reason: Option<String>,
    rejection_codec: Option<String>,
    rejection_at: Option<DateTime<Utc>>,
}

impl CameraRow {
    fn into_camera(self) -> Result<Camera, RepositoryError> {
        let latest_state = match (self.state_kind.as_deref(), self.state_at) {
            (Some("publish_started"), Some(_)) => Some(LatestState::Started),
            (Some(_), Some(occurred_at)) => Some(LatestState::Stopped { occurred_at }),
            _ => None,
        };
        let latest_start = self.start_at.map(|occurred_at| LatestStart {
            occurred_at,
            codec: self.start_codec,
            has_audio: self.start_audio.unwrap_or(false),
        });
        let latest_rejection = match (self.rejection_reason, self.rejection_at) {
            (Some(reason), Some(occurred_at)) => Some(LastRejection {
                reason: StreamEventReason::parse(&reason).map_err(corrupt)?,
                codec: self.rejection_codec,
                occurred_at,
            }),
            _ => None,
        };
        Camera::restore(CameraRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            location: self.location,
            retention_days: self.retention_days,
            publish_secret_hash: PublishSecretHash::restore(&self.publish_secret_hash)
                .map_err(corrupt)?,
            secret_rotated_at: self.secret_rotated_at,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            stream: CameraStream::new(latest_state, latest_start, latest_rejection),
        })
        .map_err(corrupt)
    }
}

async fn finish(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    rows_affected: u64,
    action: &ActionPerformed,
) -> Result<(), RepositoryError> {
    if rows_affected != 1 {
        return Err(RepositoryError::Conflict("monitoring.cameras".to_string()));
    }
    outbox::enqueue(&mut tx, action, &[]).await?;
    tx.commit().await?;
    Ok(())
}

pub struct PgCameraRepository {
    pool: PgPool,
}

impl PgCameraRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CameraRepository for PgCameraRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Camera>, RepositoryError> {
        sqlx::query_as::<_, CameraRow>(concat!(
            select_cameras!(),
            " WHERE c.company_id = $1 AND c.id = $2 AND c.deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(CameraRow::into_camera)
        .transpose()
    }

    async fn find_credential(&self, id: Uuid) -> Result<Option<CameraCredential>, RepositoryError> {
        let row: Option<(Uuid, Uuid, String, bool)> = sqlx::query_as(
            "SELECT id, company_id, publish_secret_hash, deleted_at IS NOT NULL
             FROM monitoring.cameras WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(id, company_id, hash, removed)| {
            Ok(CameraCredential {
                id,
                company_id,
                publish_secret_hash: PublishSecretHash::restore(&hash).map_err(corrupt)?,
                removed,
            })
        })
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Camera>, RepositoryError> {
        let items = sqlx::query_as::<_, CameraRow>(concat!(
            select_cameras!(),
            " WHERE c.company_id = $1 AND c.deleted_at IS NULL
              ORDER BY c.created_at DESC, c.id DESC LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(CameraRow::into_camera)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM monitoring.cameras WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM monitoring.cameras
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO monitoring.cameras
               (id, company_id, name, location, retention_days, publish_secret_hash,
                secret_rotated_at, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(camera.id())
        .bind(camera.company_id())
        .bind(camera.name())
        .bind(camera.location())
        .bind(camera.retention_days())
        .bind(camera.publish_secret_hash().as_str())
        .bind(camera.secret_rotated_at())
        .bind(camera.created_at())
        .bind(camera.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE monitoring.cameras SET name = $3, location = $4, retention_days = $5
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        )
        .bind(camera.id())
        .bind(camera.company_id())
        .bind(camera.name())
        .bind(camera.location())
        .bind(camera.retention_days())
        .execute(&mut *tx)
        .await?;
        finish(tx, updated.rows_affected(), action).await
    }

    async fn rotate_key(
        &self,
        camera: &Camera,
        previous_hash: &PublishSecretHash,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE monitoring.cameras SET publish_secret_hash = $3, secret_rotated_at = $4
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
               AND publish_secret_hash = $5",
        )
        .bind(camera.id())
        .bind(camera.company_id())
        .bind(camera.publish_secret_hash().as_str())
        .bind(camera.secret_rotated_at())
        .bind(previous_hash.as_str())
        .execute(&mut *tx)
        .await?;
        finish(tx, updated.rows_affected(), action).await
    }

    async fn remove(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE monitoring.cameras SET deleted_at = $3
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        )
        .bind(camera.id())
        .bind(camera.company_id())
        .bind(camera.deleted_at())
        .execute(&mut *tx)
        .await?;
        finish(tx, updated.rows_affected(), action).await
    }

    async fn active_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM monitoring.cameras
             WHERE company_id = $1 AND deleted_at IS NULL ORDER BY id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn remove_all(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        removed_at: DateTime<Utc>,
        action: &CompanyRemovedAction<'_>,
        entry: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        let removed = sqlx::query(
            "UPDATE monitoring.cameras SET deleted_at = $3
             WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
        )
        .bind(company_id)
        .bind(ids)
        .bind(removed_at)
        .execute(&mut *tx)
        .await?;
        let removed = removed.rows_affected();
        if removed > 0 {
            outbox::enqueue(&mut tx, &action(removed), &[]).await?;
        }
        tx.commit().await?;
        Ok(Some(removed))
    }

    async fn counts_of_company(&self, company_id: Uuid) -> Result<CompanyCounts, RepositoryError> {
        let (cameras, stream_events): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM monitoring.cameras WHERE company_id = $1),
                    (SELECT count(*) FROM monitoring.camera_stream_events WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyCounts {
            cameras,
            stream_events,
        })
    }

    async fn purge_company(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let events =
            sqlx::query("DELETE FROM monitoring.camera_stream_events WHERE company_id = $1")
                .bind(company_id)
                .execute(&mut *tx)
                .await?;
        let cameras = sqlx::query("DELETE FROM monitoring.cameras WHERE company_id = $1")
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        if events.rows_affected() + cameras.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use chrono::TimeDelta;
    use shared_kernel::Caller;

    use super::*;
    use crate::enterprise::value_objects::publish_secret::PublishSecret;
    use crate::infra::database::export::export_company;
    use crate::infra::database::testing::{migrate, outbox_actions};

    fn secret(byte: u8) -> PublishSecret {
        PublishSecret::generate(|bytes| {
            bytes.fill(byte);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    fn camera(company_id: Uuid, name: &str, created_at: DateTime<Utc>) -> Camera {
        Camera::new(
            company_id,
            name,
            Some("Silo 2"),
            Some(14),
            &secret(5),
            created_at,
        )
        .unwrap()
    }

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "monitoring.camera.test",
            "camera",
            id,
        )
    }

    fn entry(subscriber: &'static str) -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_reads_a_camera_only_inside_its_company(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria", shared_kernel::now());

        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        assert_eq!(
            repository
                .find_by_id(company_id, stored.id())
                .await
                .unwrap(),
            Some(stored.clone())
        );
        assert_eq!(
            repository
                .find_by_id(Uuid::now_v7(), stored.id())
                .await
                .unwrap(),
            None
        );
        let credential = repository
            .find_credential(stored.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(credential.company_id, company_id);
        assert!(!credential.removed);
        assert!(credential.matches(secret(5).as_str()));
        assert_eq!(outbox_actions(&pool).await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_cameras_not_removed_newest_first(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let now = shared_kernel::now();
        let older = camera(company_id, "A", now - TimeDelta::hours(1));
        let newer = camera(company_id, "B", now);
        let mut removed = camera(company_id, "C", now);
        let foreign = camera(Uuid::now_v7(), "D", now);
        for stored in [&older, &newer, &removed, &foreign] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        removed.remove(now);
        repository
            .remove(&removed, &action(removed.id()))
            .await
            .unwrap();

        let page = repository
            .list(company_id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();

        assert_eq!(page.total, 2);
        assert_eq!(page.items, vec![newer, older]);
        assert_eq!(
            repository
                .find_by_id(company_id, removed.id())
                .await
                .unwrap(),
            None
        );
        assert!(
            repository
                .find_credential(removed.id())
                .await
                .unwrap()
                .unwrap()
                .removed
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_name_is_unique_among_the_company_cameras_not_removed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut first = camera(company_id, "Portaria", shared_kernel::now());
        repository
            .register(&first, &action(first.id()))
            .await
            .unwrap();

        assert!(
            repository
                .name_taken(company_id, "Portaria", None)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .name_taken(company_id, "Portaria", Some(first.id()))
                .await
                .unwrap()
        );
        let duplicate = camera(company_id, "Portaria", shared_kernel::now());
        assert!(matches!(
            repository
                .register(&duplicate, &action(duplicate.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        let elsewhere = camera(Uuid::now_v7(), "Portaria", shared_kernel::now());
        repository
            .register(&elsewhere, &action(elsewhere.id()))
            .await
            .unwrap();

        first.remove(shared_kernel::now());
        repository
            .remove(&first, &action(first.id()))
            .await
            .unwrap();
        assert!(
            !repository
                .name_taken(company_id, "Portaria", None)
                .await
                .unwrap()
        );
        repository
            .register(&duplicate, &action(duplicate.id()))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn update_changes_only_the_names_location_and_retention(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = camera(company_id, "Portaria", shared_kernel::now());
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        stored.rename("Entrada").unwrap();
        stored.relocate(None).unwrap();
        stored.keep_recordings_for(3).unwrap();

        repository
            .update(&stored, &action(stored.id()))
            .await
            .unwrap();

        let saved = repository
            .find_by_id(company_id, stored.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved, stored);
        assert!(saved.credential_matches(secret(5).as_str()));
    }

    #[sqlx::test(migrations = false)]
    async fn a_stale_update_after_a_rotation_does_not_revert_the_secret(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria", shared_kernel::now());
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let mut stale = repository
            .find_by_id(company_id, stored.id())
            .await
            .unwrap()
            .unwrap();
        let mut rotated = stale.clone();
        let rotated_at = shared_kernel::now() + TimeDelta::seconds(1);
        rotated.rotate_key(&secret(6), rotated_at);
        repository
            .rotate_key(&rotated, stored.publish_secret_hash(), &action(stored.id()))
            .await
            .unwrap();
        stale.rename("Entrada").unwrap();

        repository
            .update(&stale, &action(stored.id()))
            .await
            .unwrap();

        let saved = repository
            .find_by_id(company_id, stored.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.name(), "Entrada");
        assert!(saved.credential_matches(secret(6).as_str()));
        assert!(!saved.credential_matches(secret(5).as_str()));
        assert_eq!(saved.secret_rotated_at(), rotated_at);
    }

    #[sqlx::test(migrations = false)]
    async fn of_two_rotations_from_the_same_read_only_the_first_wins(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria", shared_kernel::now());
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let mut first = stored.clone();
        first.rotate_key(&secret(6), shared_kernel::now());
        let mut second = stored.clone();
        second.rotate_key(&secret(7), shared_kernel::now());

        let (first_action, second_action) = (action(stored.id()), action(stored.id()));
        let (one, two) = tokio::join!(
            repository.rotate_key(&first, stored.publish_secret_hash(), &first_action),
            repository.rotate_key(&second, stored.publish_secret_hash(), &second_action),
        );

        assert_eq!(
            [one.is_ok(), two.is_ok()].iter().filter(|ok| **ok).count(),
            1
        );
        assert!(matches!(
            one.err().or(two.err()),
            Some(RepositoryError::Conflict(_))
        ));
        let saved = repository
            .find_credential(stored.id())
            .await
            .unwrap()
            .unwrap();
        assert!(saved.matches(secret(6).as_str()) != saved.matches(secret(7).as_str()));
        assert_eq!(outbox_actions(&pool).await.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn writes_touch_only_a_camera_not_removed_of_its_company(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = camera(company_id, "Portaria", shared_kernel::now());
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let foreign = Camera::restore(CameraRecord {
            id: stored.id(),
            company_id: Uuid::now_v7(),
            name: "Fora".to_string(),
            location: None,
            retention_days: 7,
            publish_secret_hash: stored.publish_secret_hash().clone(),
            secret_rotated_at: stored.secret_rotated_at(),
            created_at: stored.created_at(),
            deleted_at: None,
            stream: CameraStream::default(),
        })
        .unwrap();
        assert!(matches!(
            repository.update(&foreign, &action(stored.id())).await,
            Err(RepositoryError::Conflict(_))
        ));

        stored.remove(shared_kernel::now());
        repository
            .remove(&stored, &action(stored.id()))
            .await
            .unwrap();
        for result in [
            repository.remove(&stored, &action(stored.id())).await,
            repository.update(&stored, &action(stored.id())).await,
            repository
                .rotate_key(&stored, stored.publish_secret_hash(), &action(stored.id()))
                .await,
        ] {
            assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn remove_all_records_the_inbox_entry_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria", shared_kernel::now());
        let foreign = camera(Uuid::now_v7(), "Portaria", shared_kernel::now());
        for camera in [&stored, &foreign] {
            repository
                .register(camera, &action(camera.id()))
                .await
                .unwrap();
        }
        let inbox = entry("monitoring.CompanyRemoved");
        let ids = repository.active_ids(company_id).await.unwrap();

        let removal = |_: u64| action(company_id);
        let foreign_id = foreign.id();
        assert_eq!(
            repository
                .remove_all(
                    company_id,
                    &[ids[0], foreign_id],
                    shared_kernel::now(),
                    &removal,
                    &inbox
                )
                .await
                .unwrap(),
            Some(1)
        );
        assert_eq!(
            repository
                .remove_all(company_id, &ids, shared_kernel::now(), &removal, &inbox)
                .await
                .unwrap(),
            None
        );

        assert_eq!(ids, vec![stored.id()]);
        assert!(repository.active_ids(company_id).await.unwrap().is_empty());
        assert_eq!(
            repository.active_ids(foreign.company_id()).await.unwrap(),
            vec![foreign.id()]
        );
        assert_eq!(outbox_actions(&pool).await.len(), 3);
    }

    #[sqlx::test(migrations = false)]
    async fn remove_all_hands_the_rows_actually_removed_to_the_action_and_skips_it_for_none(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let first = camera(company_id, "Portaria", shared_kernel::now());
        let second = camera(company_id, "Silo", shared_kernel::now());
        for camera in [&first, &second] {
            repository
                .register(camera, &action(camera.id()))
                .await
                .unwrap();
        }
        let seen = std::sync::Mutex::new(Vec::new());
        let removal = |removed: u64| {
            seen.lock().unwrap().push(removed);
            action(company_id)
        };
        let before = outbox_actions(&pool).await.len();

        let first_run = repository
            .remove_all(
                company_id,
                &[first.id(), Uuid::now_v7()],
                shared_kernel::now(),
                &removal,
                &entry("monitoring.CompanyRemoved"),
            )
            .await
            .unwrap();
        let empty_run = repository
            .remove_all(
                company_id,
                &[first.id()],
                shared_kernel::now(),
                &removal,
                &entry("monitoring.CompanyRemoved"),
            )
            .await
            .unwrap();

        assert_eq!(first_run, Some(1));
        assert_eq!(empty_run, Some(0));
        assert_eq!(*seen.lock().unwrap(), vec![1]);
        assert_eq!(outbox_actions(&pool).await.len(), before + 1);
    }

    #[sqlx::test(migrations = false)]
    async fn purging_deletes_the_company_events_and_cameras_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria", shared_kernel::now());
        let foreign = camera(Uuid::now_v7(), "Portaria", shared_kernel::now());
        for camera in [&stored, &foreign] {
            repository
                .register(camera, &action(camera.id()))
                .await
                .unwrap();
        }
        sqlx::query(
            "INSERT INTO monitoring.camera_stream_events
               (id, company_id, camera_id, kind, has_audio, remote_ip, occurred_at)
             VALUES ($1, $2, $3, 'publish_started', false, '198.51.100.20', now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(stored.id())
        .execute(&pool)
        .await
        .unwrap();
        let inbox = entry("monitoring.CompanyPurged");

        assert_eq!(
            repository.counts_of_company(company_id).await.unwrap(),
            CompanyCounts {
                cameras: 1,
                stream_events: 1
            }
        );
        assert!(
            repository
                .purge_company(company_id, &action(company_id), &inbox)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .purge_company(company_id, &action(company_id), &inbox)
                .await
                .unwrap()
        );

        assert_eq!(
            repository.counts_of_company(company_id).await.unwrap(),
            CompanyCounts::default()
        );
        assert_eq!(
            repository
                .counts_of_company(foreign.company_id())
                .await
                .unwrap()
                .cameras,
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_export_lists_the_company_cameras_without_secret_nor_events(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCameraRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria", shared_kernel::now());
        let foreign = camera(Uuid::now_v7(), "Alheia", shared_kernel::now());
        for camera in [&stored, &foreign] {
            repository
                .register(camera, &action(camera.id()))
                .await
                .unwrap();
        }

        let files = export_company(&pool, company_id).await.unwrap();
        let none = export_company(&pool, Uuid::now_v7()).await.unwrap();

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path(), "cameras/cameras.csv");
        let text = String::from_utf8_lossy(files[0].bytes()).to_string();
        assert!(text.contains("Portaria"));
        assert!(text.contains("Silo 2"));
        assert!(!text.contains("Alheia"));
        assert!(!text.contains(stored.publish_secret_hash().as_str()));
        assert!(none.is_empty());
    }
}
