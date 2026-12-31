use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::attachment_repository::{
    Added, AttachmentRepository,
};
use crate::enterprise::entities::attachment::{Attachment, AttachmentRecord, Removal};

macro_rules! attachment_select {
    () => {
        "SELECT id, company_id, observation_id, kind, content_type, size_bytes, sha256,
                uploaded_by, uploaded_at, removed_by, removed_at
         FROM tasks.attachments "
    };
}

#[derive(sqlx::FromRow)]
struct AttachmentRow {
    id: Uuid,
    company_id: Uuid,
    observation_id: Uuid,
    kind: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

impl AttachmentRow {
    fn into_attachment(self) -> Result<Attachment, RepositoryError> {
        Attachment::restore(AttachmentRecord {
            id: self.id,
            company_id: self.company_id,
            observation_id: self.observation_id,
            kind: self.kind.parse().map_err(corrupt)?,
            content_type: self.content_type,
            size_bytes: self.size_bytes,
            sha256: self.sha256,
            uploaded_by: self.uploaded_by,
            uploaded_at: self.uploaded_at,
            removal: self
                .removed_by
                .zip(self.removed_at)
                .map(|(removed_by, removed_at)| Removal {
                    removed_by,
                    removed_at,
                }),
        })
        .map_err(corrupt)
    }
}

pub struct PgAttachmentRepository {
    pool: PgPool,
}

impl PgAttachmentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn insert(
        &self,
        attachment: &Attachment,
        action: &ActionPerformed,
        once: bool,
    ) -> Result<Added, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM tasks.observations WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(attachment.company_id())
        .bind(attachment.observation_id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(RepositoryError::Conflict("observation".to_string()));
        }
        if once {
            let same: Option<AttachmentRow> = sqlx::query_as(concat!(
                attachment_select!(),
                "WHERE company_id = $1 AND observation_id = $2 AND sha256 = $3
                   AND removed_at IS NULL
                 ORDER BY uploaded_at, id LIMIT 1"
            ))
            .bind(attachment.company_id())
            .bind(attachment.observation_id())
            .bind(attachment.sha256())
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(same) = same {
                return Ok(Added::Same(same.into_attachment()?));
            }
        }
        let taken: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks.attachments
             WHERE observation_id = $1 AND kind = $2 AND removed_at IS NULL",
        )
        .bind(attachment.observation_id())
        .bind(attachment.kind().as_str())
        .fetch_one(&mut *tx)
        .await?;
        if usize::try_from(taken).unwrap_or(usize::MAX) >= attachment.kind().limit() {
            return Ok(Added::Full);
        }
        sqlx::query(
            "INSERT INTO tasks.attachments
               (id, company_id, observation_id, kind, content_type, size_bytes, sha256,
                uploaded_by, uploaded_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(attachment.id())
        .bind(attachment.company_id())
        .bind(attachment.observation_id())
        .bind(attachment.kind().as_str())
        .bind(attachment.content_type())
        .bind(attachment.size_bytes())
        .bind(attachment.sha256())
        .bind(attachment.uploaded_by())
        .bind(attachment.uploaded_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Added::Saved)
    }
}

#[async_trait]
impl AttachmentRepository for PgAttachmentRepository {
    async fn find(
        &self,
        company_id: Uuid,
        observation_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Attachment>, RepositoryError> {
        let row: Option<AttachmentRow> = sqlx::query_as(concat!(
            attachment_select!(),
            "WHERE company_id = $1 AND observation_id = $2 AND id = $3"
        ))
        .bind(company_id)
        .bind(observation_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(AttachmentRow::into_attachment).transpose()
    }

    async fn of_observations(
        &self,
        company_id: Uuid,
        observation_ids: &[Uuid],
    ) -> Result<Vec<Attachment>, RepositoryError> {
        let rows: Vec<AttachmentRow> = sqlx::query_as(concat!(
            attachment_select!(),
            "WHERE company_id = $1 AND observation_id = ANY($2) ORDER BY uploaded_at, id"
        ))
        .bind(company_id)
        .bind(observation_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(AttachmentRow::into_attachment)
            .collect()
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        observation_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "SELECT id FROM tasks.observations WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(company_id)
        .bind(observation_id)
        .execute(&mut *tx)
        .await?;
        let saved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM tasks.attachments
             WHERE company_id = $1 AND observation_id = $2 AND id = $3)",
        )
        .bind(company_id)
        .bind(observation_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(saved)
    }

    async fn add(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        Ok(self.insert(attachment, &action, false).await? == Added::Saved)
    }

    async fn add_once(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<Added, RepositoryError> {
        self.insert(attachment, &action, true).await
    }

    async fn mark_removed(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let Some(removal) = attachment.removal() else {
            return Ok(false);
        };
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE tasks.attachments SET removed_by = $3, removed_at = $4
             WHERE company_id = $1 AND id = $2 AND removed_at IS NULL",
        )
        .bind(attachment.company_id())
        .bind(attachment.id())
        .bind(removal.removed_by)
        .bind(removal.removed_at)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::MediaType;

    use super::*;
    use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
    use crate::application::usecases::fixtures::integration;
    use crate::enterprise::entities::area::Area;
    use crate::enterprise::entities::attachment::AttachmentUpload;
    use crate::enterprise::entities::observation::{NewObservation, Observation};
    use crate::enterprise::entities::sector::{NewSector, Sector};
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;
    use crate::enterprise::value_objects::record_of::RecordOf;
    use crate::infra::database::testing::{actions, migrate};
    use crate::infra::database::unit_of_work::PgUnitOfWork;

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    async fn observation(pool: &PgPool, company_id: Uuid) -> Observation {
        let area = Area::new(company_id, "Barracão").unwrap();
        let sector = Sector::new(NewSector {
            company_id,
            area_id: area.id(),
            name: "Oficina",
            rules: &crate::enterprise::value_objects::people::CARETAKERS,
            caretakers: &[],
            what_to_look_at: None,
            frequency_days: Some(7),
        })
        .unwrap();
        let observation = Observation::new(
            NewObservation {
                company_id,
                date: None,
                record_of: RecordOf::Inspection,
                sector_id: Some(sector.id()),
                point: None,
                text: "Goteira",
                situation: ObservationSituation::Ok,
                author_id: Uuid::now_v7(),
            },
            today(),
        )
        .unwrap();
        PgUnitOfWork::new(pool.clone())
            .commit(Changes {
                areas: vec![Stored::New(area)],
                sectors: vec![Stored::New(sector)],
                observations: vec![Stored::New(observation.clone())],
                ..Changes::default()
            })
            .await
            .unwrap();
        observation
    }

    fn attachment(observation: &Observation, media: MediaType) -> Attachment {
        AttachmentUpload::new(
            observation.company_id(),
            observation.id(),
            media,
            Uuid::now_v7(),
        )
        .unwrap()
        .stored(4, SHA.to_string())
        .unwrap()
    }

    fn action(attachment: &Attachment) -> ActionPerformed {
        ActionPerformed::new(
            &integration(attachment.company_id(), &[]),
            "tasks.attachment.send",
            "attachment",
            attachment.id(),
        )
    }

    #[sqlx::test(migrations = false)]
    async fn adds_up_to_the_kinds_limit_and_reads_them_back_in_order(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let repository = PgAttachmentRepository::new(pool.clone());
        let mut added = Vec::new();
        for _ in 0..3 {
            let video = attachment(&observation, MediaType::Mp4);
            assert!(repository.add(&video, action(&video)).await.unwrap());
            added.push(video);
        }

        let fourth = attachment(&observation, MediaType::Webm);
        let refused = repository.add(&fourth, action(&fourth)).await.unwrap();
        let photo = attachment(&observation, MediaType::Png);
        let photo_added = repository.add(&photo, action(&photo)).await.unwrap();
        let read = repository
            .of_observations(observation.company_id(), &[observation.id()])
            .await
            .unwrap();
        let elsewhere = repository
            .find(Uuid::now_v7(), observation.id(), photo.id())
            .await
            .unwrap();

        assert!(!refused);
        assert!(photo_added);
        added.push(photo);
        assert_eq!(read.len(), 4);
        assert_eq!(
            read.iter().map(Attachment::id).collect::<Vec<_>>(),
            added.iter().map(Attachment::id).collect::<Vec<_>>()
        );
        assert_eq!(read[3].sha256(), SHA);
        assert!(elsewhere.is_none());
        assert_eq!(actions(&pool).await.len(), 4);
    }

    #[sqlx::test(migrations = false)]
    async fn is_saved_waits_for_an_insert_in_flight_and_sees_its_outcome(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let repository = PgAttachmentRepository::new(pool.clone());
        let saved = attachment(&observation, MediaType::Png);
        let unsaved = attachment(&observation, MediaType::Png);
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM tasks.observations WHERE id = $1 FOR UPDATE")
            .bind(observation.id())
            .execute(&mut *tx)
            .await
            .unwrap();
        let checking = tokio::spawn({
            let repository = PgAttachmentRepository::new(pool.clone());
            let (company_id, observation_id, id) =
                (observation.company_id(), observation.id(), saved.id());
            async move { repository.is_saved(company_id, observation_id, id).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!checking.is_finished());
        tx.rollback().await.unwrap();
        assert!(!checking.await.unwrap().unwrap());

        repository.add(&saved, action(&saved)).await.unwrap();

        assert!(
            repository
                .is_saved(observation.company_id(), observation.id(), saved.id())
                .await
                .unwrap()
        );
        assert!(
            !repository
                .is_saved(observation.company_id(), observation.id(), unsaved.id())
                .await
                .unwrap()
        );
        assert!(
            !repository
                .is_saved(Uuid::now_v7(), observation.id(), saved.id())
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn is_saved_waits_for_an_insert_in_flight_and_sees_it_once_committed(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let saved = attachment(&observation, MediaType::Png);
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM tasks.observations WHERE id = $1 FOR UPDATE")
            .bind(observation.id())
            .execute(&mut *tx)
            .await
            .unwrap();
        let checking = tokio::spawn({
            let repository = PgAttachmentRepository::new(pool.clone());
            let (company_id, observation_id, id) =
                (observation.company_id(), observation.id(), saved.id());
            async move { repository.is_saved(company_id, observation_id, id).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        sqlx::query(
            "INSERT INTO tasks.attachments
               (id, company_id, observation_id, kind, content_type, size_bytes, sha256,
                uploaded_by, uploaded_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(saved.id())
        .bind(saved.company_id())
        .bind(saved.observation_id())
        .bind(saved.kind().as_str())
        .bind(saved.content_type())
        .bind(saved.size_bytes())
        .bind(saved.sha256())
        .bind(saved.uploaded_by())
        .bind(saved.uploaded_at())
        .execute(&mut *tx)
        .await
        .unwrap();
        assert!(!checking.is_finished());

        tx.commit().await.unwrap();

        assert!(checking.await.unwrap().unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn is_saved_gives_up_with_an_error_when_the_observation_stays_locked(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let repository = PgAttachmentRepository::new(pool.clone());
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM tasks.observations WHERE id = $1 FOR UPDATE")
            .bind(observation.id())
            .execute(&mut *tx)
            .await
            .unwrap();

        let result = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            repository.is_saved(observation.company_id(), observation.id(), Uuid::now_v7()),
        )
        .await;

        assert!(matches!(result, Ok(Err(_))));
        tx.rollback().await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_attachment_frees_its_place_and_is_removed_once(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let repository = PgAttachmentRepository::new(pool.clone());
        let mut video = attachment(&observation, MediaType::Mp4);
        repository.add(&video, action(&video)).await.unwrap();
        for _ in 0..2 {
            let other = attachment(&observation, MediaType::Mp4);
            repository.add(&other, action(&other)).await.unwrap();
        }
        video.remove(Uuid::now_v7());

        let first = repository
            .mark_removed(&video, action(&video))
            .await
            .unwrap();
        let again = repository
            .mark_removed(&video, action(&video))
            .await
            .unwrap();
        let another = attachment(&observation, MediaType::Mp4);
        let freed = repository.add(&another, action(&another)).await.unwrap();
        let found = repository
            .find(observation.company_id(), observation.id(), video.id())
            .await
            .unwrap()
            .unwrap();

        assert!(first);
        assert!(!again);
        assert!(freed);
        assert_eq!(
            found.removal(),
            video.removal().map(|removal| Removal {
                removed_at: found.removal().unwrap().removed_at,
                ..removal
            })
        );
    }

    #[sqlx::test(migrations = false)]
    async fn concurrent_adds_never_pass_the_kinds_limit(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let repository = std::sync::Arc::new(PgAttachmentRepository::new(pool.clone()));
        let adds = (0..8).map(|_| {
            let repository = repository.clone();
            let video = attachment(&observation, MediaType::Mp4);
            tokio::spawn(async move { repository.add(&video, action(&video)).await.unwrap() })
        });

        let results = futures_util::future::join_all(adds).await;

        let added = results
            .into_iter()
            .filter(|result| *result.as_ref().unwrap())
            .count();
        assert_eq!(added, 3);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.attachments")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 3);
        assert_eq!(actions(&pool).await.len(), 3);
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_bytes_are_added_once_until_they_are_removed(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let repository = PgAttachmentRepository::new(pool.clone());
        let mut kept = Vec::new();
        for _ in 0..3 {
            let video = attachment(&observation, MediaType::Mp4);
            repository.add(&video, action(&video)).await.unwrap();
            kept.push(video);
        }
        let again = attachment(&observation, MediaType::Mp4);

        let same = repository.add_once(&again, action(&again)).await.unwrap();
        for video in &mut kept {
            video.remove(Uuid::now_v7());
            repository.mark_removed(video, action(video)).await.unwrap();
        }
        let removed = repository.add_once(&again, action(&again)).await.unwrap();

        assert!(matches!(same, Added::Same(found) if found.id() == kept[0].id()));
        assert_eq!(removed, Added::Saved);
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_bytes_added_at_once_are_saved_once(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let repository = std::sync::Arc::new(PgAttachmentRepository::new(pool.clone()));
        let adds = (0..6).map(|_| {
            let repository = repository.clone();
            let video = attachment(&observation, MediaType::Mp4);
            tokio::spawn(async move { repository.add_once(&video, action(&video)).await.unwrap() })
        });

        let results = futures_util::future::join_all(adds).await;

        let saved = results
            .into_iter()
            .filter(|result| *result.as_ref().unwrap() == Added::Saved)
            .count();
        assert_eq!(saved, 1);
        assert_eq!(actions(&pool).await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_refuses_a_half_removal_and_a_kind_of_another_type(pool: PgPool) {
        migrate(&pool).await;
        let observation = observation(&pool, Uuid::now_v7()).await;
        let insert = |kind: &str, content_type: &str, removed_by: &str| {
            format!(
                "INSERT INTO tasks.attachments
                   (id, company_id, observation_id, kind, content_type, size_bytes, sha256,
                    uploaded_by, uploaded_at, removed_by)
                 VALUES ('{}', '{}', '{}', '{kind}', '{content_type}', 4, '{SHA}', '{}', now(), {removed_by})",
                Uuid::now_v7(),
                observation.company_id(),
                observation.id(),
                Uuid::now_v7(),
            )
        };

        for (statement, constraint) in [
            (
                insert("photo", "video/mp4", "NULL"),
                "attachments_kind_content_type_check",
            ),
            (
                insert("photo", "image/gif", "NULL"),
                "attachments_content_type_check",
            ),
            (
                insert("video", "video/mp4", &format!("'{}'", Uuid::now_v7())),
                "attachments_removal_check",
            ),
        ] {
            let error = sqlx::raw_sql(sqlx::AssertSqlSafe(statement))
                .execute(&pool)
                .await
                .unwrap_err();
            let sqlx::Error::Database(error) = error else {
                panic!("expected a constraint");
            };
            assert_eq!(error.constraint(), Some(constraint));
        }
    }
}
