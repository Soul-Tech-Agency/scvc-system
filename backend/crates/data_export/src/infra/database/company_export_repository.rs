use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::{CompanyExport, CompanyExportRecord};
use crate::enterprise::value_objects::company_export::export_file::ExportFile;
use crate::enterprise::value_objects::company_export::refusal::Refusal;

macro_rules! select_exports {
    ($rest:literal) => {
        concat!(
            "SELECT e.id, e.company_id, e.purge_request_id, e.company_name, e.requested_by,
                    e.owner_ids, e.other_downloader_ids, e.status, e.attempts,
                    e.last_error, e.next_attempt_at,
                    e.ready_at, e.expires_at, e.requester_purged_at, e.created_at,
                    f.key AS file_key, f.name AS file_name, f.size_bytes AS file_size_bytes,
                    f.sha256 AS file_sha256
             FROM data_export.company_exports e
             LEFT JOIN data_export.export_files f ON f.export_id = e.id ",
            $rest
        )
    };
}

#[derive(sqlx::FromRow)]
struct CompanyExportRow {
    id: Uuid,
    company_id: Uuid,
    purge_request_id: Uuid,
    company_name: String,
    requested_by: Uuid,
    owner_ids: Vec<Uuid>,
    other_downloader_ids: Vec<Uuid>,
    status: String,
    attempts: i32,
    last_error: Option<String>,
    next_attempt_at: Option<DateTime<Utc>>,
    ready_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
    requester_purged_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    file_key: Option<String>,
    file_name: Option<String>,
    file_size_bytes: Option<i64>,
    file_sha256: Option<String>,
}

impl CompanyExportRow {
    fn into_export(self) -> Result<CompanyExport, RepositoryError> {
        let file = match (
            self.file_key,
            self.file_name,
            self.file_size_bytes,
            self.file_sha256,
        ) {
            (Some(key), Some(name), Some(size_bytes), Some(sha256)) => {
                Some(ExportFile::new(key, name, size_bytes, sha256).map_err(corrupt)?)
            }
            _ => None,
        };

        CompanyExport::restore(CompanyExportRecord {
            id: self.id,
            company_id: self.company_id,
            purge_request_id: self.purge_request_id,
            company_name: self.company_name,
            requested_by: self.requested_by,
            owner_ids: self.owner_ids,
            other_downloader_ids: self.other_downloader_ids,
            status: self.status.parse().map_err(corrupt)?,
            attempts: self.attempts,
            last_error: self.last_error,
            next_attempt_at: self.next_attempt_at,
            file,
            ready_at: self.ready_at,
            expires_at: self.expires_at,
            requester_purged_at: self.requester_purged_at,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

fn exports(rows: Vec<CompanyExportRow>) -> Result<Vec<CompanyExport>, RepositoryError> {
    rows.into_iter()
        .map(CompanyExportRow::into_export)
        .collect()
}

fn status_changed() -> RepositoryError {
    RepositoryError::Conflict("company_exports_status".to_string())
}

async fn transition(
    conn: &mut PgConnection,
    export: &CompanyExport,
    from: &str,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE data_export.company_exports
         SET status = $3, attempts = $4, last_error = $5, next_attempt_at = $6,
             ready_at = $7, expires_at = $8
         WHERE id = $1 AND status = $2",
    )
    .bind(export.id())
    .bind(from)
    .bind(export.status().as_str())
    .bind(export.attempts())
    .bind(export.last_error())
    .bind(export.next_attempt_at())
    .bind(export.ready_at())
    .bind(export.expires_at())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(status_changed());
    }
    Ok(())
}

pub struct PgCompanyExportRepository {
    pool: PgPool,
}

impl PgCompanyExportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyExportRepository for PgCompanyExportRepository {
    async fn register(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        let inserted = sqlx::query(
            "INSERT INTO data_export.company_exports
               (id, company_id, purge_request_id, company_name, requested_by, owner_ids,
                status, attempts, created_at, other_downloader_ids)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (purge_request_id) DO NOTHING",
        )
        .bind(export.id())
        .bind(export.company_id())
        .bind(export.purge_request_id())
        .bind(export.company_name())
        .bind(export.requested_by())
        .bind(export.owner_ids())
        .bind(export.status().as_str())
        .bind(export.attempts())
        .bind(export.created_at())
        .bind(export.other_downloader_ids())
        .execute(&mut *tx)
        .await?;
        let registered = inserted.rows_affected() > 0;
        if registered {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(registered)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }

    async fn list_due_for_build(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<CompanyExport>, RepositoryError> {
        exports(
            sqlx::query_as(select_exports!(
                "WHERE e.status = 'building'
                   AND (e.next_attempt_at IS NULL OR e.next_attempt_at <= $1)
                   AND COALESCE(e.last_error, '') <> ALL($2)
                 ORDER BY e.created_at, e.id"
            ))
            .bind(now)
            .bind(Refusal::ALL.map(Refusal::key).to_vec())
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn list_due_for_expiry(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<CompanyExport>, RepositoryError> {
        exports(
            sqlx::query_as(select_exports!(
                "WHERE e.status = 'ready'
                   AND (e.expires_at <= $1
                        OR (e.requester_purged_at IS NOT NULL
                            AND cardinality(e.other_downloader_ids) = 0))
                 ORDER BY e.expires_at, e.id"
            ))
            .bind(now)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn list_of_downloader(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyExport>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM data_export.company_exports
             WHERE requested_by = $1 OR $1 = ANY(other_downloader_ids)",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        let items = exports(
            sqlx::query_as(select_exports!(
                "WHERE e.requested_by = $1 OR $1 = ANY(e.other_downloader_ids)
                 ORDER BY e.created_at DESC, e.id DESC
                 LIMIT $2 OFFSET $3"
            ))
            .bind(user_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?,
        )?;
        Ok(Page { items, total })
    }

    async fn find_of_downloader(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyExport>, RepositoryError> {
        sqlx::query_as::<_, CompanyExportRow>(select_exports!(
            "WHERE e.id = $1 AND (e.requested_by = $2 OR $2 = ANY(e.other_downloader_ids))"
        ))
        .bind(id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?
        .map(CompanyExportRow::into_export)
        .transpose()
    }

    async fn list_active_of_downloader(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<CompanyExport>, RepositoryError> {
        exports(
            sqlx::query_as(select_exports!(
                "WHERE (e.requested_by = $1 OR $1 = ANY(e.other_downloader_ids))
                   AND e.status IN ('building', 'ready')
                 ORDER BY e.created_at, e.id"
            ))
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn save_ready(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let file = export.file().ok_or_else(status_changed)?;
        let mut tx = self.pool.begin().await?;
        transition(&mut tx, export, "building").await?;
        sqlx::query(
            "INSERT INTO data_export.export_files (export_id, key, name, size_bytes, sha256)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(export.id())
        .bind(file.key())
        .bind(file.name())
        .bind(file.size_bytes())
        .bind(file.sha256())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save_failure(
        &self,
        export: &CompanyExport,
        action: Option<&ActionPerformed>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        transition(&mut tx, export, "building").await?;
        if let Some(action) = action {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn save_expired(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        transition(&mut tx, export, "ready").await?;
        sqlx::query("DELETE FROM data_export.export_files WHERE export_id = $1")
            .bind(export.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        expired: &[Uuid],
        purged_at: DateTime<Utc>,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        sqlx::query(
            "UPDATE data_export.company_exports SET requester_purged_at = $2
             WHERE requested_by = $1 AND status <> 'expired' AND requester_purged_at IS NULL",
        )
        .bind(user_id)
        .bind(purged_at)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE data_export.company_exports
             SET other_downloader_ids = array_remove(other_downloader_ids, $1)
             WHERE $1 = ANY(other_downloader_ids) AND status <> 'expired'",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE data_export.company_exports SET status = 'expired'
             WHERE id = ANY($1) AND status = 'ready'
               AND requester_purged_at IS NOT NULL AND cardinality(other_downloader_ids) = 0",
        )
        .bind(expired)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM data_export.export_files f
             USING data_export.company_exports e
             WHERE f.export_id = e.id AND e.id = ANY($1) AND e.status = 'expired'",
        )
        .bind(expired)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::events::CompanyExportReady;
    use shared_kernel::{Actor, Caller};

    use super::*;
    use crate::enterprise::entities::company_export::NewCompanyExport;
    use crate::enterprise::entities::company_export::tests::file_of;
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;
    use crate::infra::database::testing::{migrate, outbox_types};

    fn new_export(requested_by: Uuid) -> CompanyExport {
        new_export_of(&[requested_by])
    }

    fn new_export_of(owner_ids: &[Uuid]) -> CompanyExport {
        CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: owner_ids[0],
            owner_ids: owner_ids.to_vec(),
        })
        .unwrap()
    }

    fn action(export: &CompanyExport, name: &str) -> ActionPerformed {
        ActionPerformed::new(
            &Actor::system(None, export.company_id()),
            name,
            "company_export",
            export.id(),
        )
    }

    fn entry(subscriber: &'static str) -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber,
        }
    }

    fn broke_a_rule<T>(result: Result<T, sqlx::Error>) -> bool {
        matches!(
            result,
            Err(sqlx::Error::Database(error))
                if error.is_check_violation()
                    || error.is_unique_violation()
                    || error.is_foreign_key_violation()
        )
    }

    async fn registered(repository: &PgCompanyExportRepository, export: &CompanyExport) {
        assert!(
            repository
                .register(
                    export,
                    &action(export, "data_export.company_export.register"),
                    &entry("data_export.CompanyExportRequested"),
                )
                .await
                .unwrap()
        );
    }

    async fn made_ready(
        repository: &PgCompanyExportRepository,
        export: &mut CompanyExport,
        ready_at: DateTime<Utc>,
    ) {
        let file = file_of(export);
        export.mark_ready(file, ready_at).unwrap();
        repository
            .save_ready(
                export,
                &action(export, "data_export.company_export.build"),
                &[],
            )
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn registers_an_export_and_reads_it_back(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let requested_by = Uuid::now_v7();
        let export = new_export(requested_by);

        registered(&repository, &export).await;

        let found = repository
            .find_of_downloader(requested_by, export.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id(), export.id());
        assert_eq!(found.company_id(), export.company_id());
        assert_eq!(found.purge_request_id(), export.purge_request_id());
        assert_eq!(found.company_name(), "Fazenda Santa Rita");
        assert_eq!(found.owner_ids(), export.owner_ids());
        assert_eq!(found.status(), ExportStatus::Building);
        assert_eq!(found.attempts(), 0);
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_export_of_the_same_purge_request_is_not_created(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        let again = CompanyExport::new(NewCompanyExport {
            company_id: export.company_id(),
            purge_request_id: export.purge_request_id(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: export.requested_by(),
            owner_ids: Vec::new(),
        })
        .unwrap();
        let second = entry("data_export.CompanyExportRequested");

        let created = repository
            .register(&again, &action(&again, "x"), &second)
            .await
            .unwrap();

        assert!(!created);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM data_export.company_exports")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
        let mut conn = pool.acquire().await.unwrap();
        assert!(inbox::contains(&mut conn, INBOX, &second).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_event_twice_is_registered_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let export = new_export(Uuid::now_v7());
        let event = entry("data_export.CompanyExportRequested");
        let action = action(&export, "data_export.company_export.register");

        assert!(repository.register(&export, &action, &event).await.unwrap());
        assert!(!repository.register(&export, &action, &event).await.unwrap());
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
    }

    #[sqlx::test(migrations = false)]
    async fn saves_a_ready_export_with_its_file_and_its_events_in_one_transaction(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let mut export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        let file = file_of(&export);
        export.mark_ready(file.clone(), Utc::now()).unwrap();
        let ready = EventEnvelope::new(
            &Caller::system(None),
            &CompanyExportReady {
                export_id: export.id(),
                company_id: export.company_id(),
                company_name: export.company_name().to_string(),
                requested_by: export.requested_by(),
                owner_ids: export.owner_ids().to_vec(),
                expires_at: export.expires_at().unwrap(),
                owners_can_download: false,
            },
        );

        repository
            .save_ready(&export, &action(&export, "build"), &[ready])
            .await
            .unwrap();

        let found = repository
            .find_of_downloader(export.requested_by(), export.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.status(), ExportStatus::Ready);
        assert_eq!(found.file(), Some(&file));
        assert_eq!(
            found.ready_at().map(|at| at.timestamp_micros()),
            export.ready_at().map(|at| at.timestamp_micros())
        );
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed", "CompanyExportReady"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_export_no_longer_building_is_not_saved_ready_twice(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let mut export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        made_ready(&repository, &mut export, Utc::now()).await;

        let again = repository
            .save_ready(&export, &action(&export, "build"), &[])
            .await;

        assert!(matches!(again, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn saves_a_failure_with_its_error_and_when_to_try_again(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let mut export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        let failed_at = Utc::now() - TimeDelta::minutes(5);
        export
            .record_failure("storage/gateway:file_storage", failed_at)
            .unwrap();

        repository
            .save_failure(&export, Some(&action(&export, "build")))
            .await
            .unwrap();

        let found = repository
            .find_of_downloader(export.requested_by(), export.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.attempts(), 1);
        assert_eq!(found.last_error(), Some("storage/gateway:file_storage"));
        assert_eq!(
            found.next_attempt_at().map(|at| at.timestamp_micros()),
            export.next_attempt_at().map(|at| at.timestamp_micros())
        );
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_failure_without_an_action_enqueues_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let mut export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        export
            .record_failure("archive/unexpected", Utc::now())
            .unwrap();

        repository.save_failure(&export, None).await.unwrap();

        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
        let attempts: i32 =
            sqlx::query_scalar("SELECT attempts FROM data_export.company_exports WHERE id = $1")
                .bind(export.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(attempts, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_building_exports_due_oldest_first(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (older, newer, mut waiting, mut waited, mut ready) = (
            new_export(Uuid::now_v7()),
            new_export(Uuid::now_v7()),
            new_export(Uuid::now_v7()),
            new_export(Uuid::now_v7()),
            new_export(Uuid::now_v7()),
        );
        for export in [&newer, &older, &waiting, &waited, &ready] {
            registered(&repository, export).await;
        }
        made_ready(&repository, &mut ready, Utc::now()).await;
        let now = Utc::now();
        waiting.record_failure("archive/unexpected", now).unwrap();
        waited
            .record_failure("archive/unexpected", now - TimeDelta::minutes(2))
            .unwrap();
        for export in [&waiting, &waited] {
            repository.save_failure(export, None).await.unwrap();
        }

        let due: Vec<Uuid> = repository
            .list_due_for_build(now)
            .await
            .unwrap()
            .iter()
            .map(CompanyExport::id)
            .collect();

        assert_eq!(due, [older.id(), newer.id(), waited.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_refused_export_is_due_again_only_under_another_ceiling(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let long_ago = Utc::now() - TimeDelta::days(30);
        let mut ids = Vec::new();
        for error in [
            Refusal::TooLarge.key(),
            Refusal::Interrupted.key(),
            "refused_at_1/too_large".to_string(),
        ] {
            let mut export = new_export(Uuid::now_v7());
            registered(&repository, &export).await;
            export.record_failure(&error, long_ago).unwrap();
            repository.save_failure(&export, None).await.unwrap();
            ids.push(export.id());
        }

        let due = repository.list_due_for_build(Utc::now()).await.unwrap();

        assert_eq!(
            due.iter().map(CompanyExport::id).collect::<Vec<_>>(),
            ids[2..]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_table_refuses_a_wait_without_its_error(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;

        let refused = sqlx::query(
            "UPDATE data_export.company_exports SET next_attempt_at = now() WHERE id = $1",
        )
        .bind(export.id())
        .execute(&pool)
        .await;

        assert!(refused.is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn expiring_removes_the_file_row_and_keeps_the_export(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let mut export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        made_ready(&repository, &mut export, Utc::now() - TimeDelta::days(31)).await;
        export.expire().unwrap();

        repository
            .save_expired(&export, &action(&export, "expire"))
            .await
            .unwrap();

        let found = repository
            .find_of_downloader(export.requested_by(), export.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.status(), ExportStatus::Expired);
        assert_eq!(found.file(), None);
        assert!(found.ready_at().is_some());
        let files: i64 = sqlx::query_scalar("SELECT count(*) FROM data_export.export_files")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(files, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_ready_exports_due_for_expiry(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let now = Utc::now();
        let (mut old, mut recent, mut purged, waiting) = (
            new_export(Uuid::now_v7()),
            new_export(Uuid::now_v7()),
            new_export(Uuid::now_v7()),
            new_export(Uuid::now_v7()),
        );
        for export in [&old, &recent, &purged, &waiting] {
            registered(&repository, export).await;
        }
        made_ready(&repository, &mut old, now - TimeDelta::days(31)).await;
        made_ready(&repository, &mut recent, now - TimeDelta::days(29)).await;
        made_ready(&repository, &mut purged, now).await;
        repository
            .purge_user(
                purged.requested_by(),
                &[],
                now,
                &action(&purged, "data_export.user_purged"),
                &entry("data_export.UserPurged"),
            )
            .await
            .unwrap();

        let due: Vec<Uuid> = repository
            .list_due_for_expiry(now)
            .await
            .unwrap()
            .iter()
            .map(CompanyExport::id)
            .collect();

        assert_eq!(due, [old.id(), purged.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_only_the_requester_exports_newest_first_by_page(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let exports = [
            new_export(ana),
            new_export(bruno),
            new_export(ana),
            new_export(ana),
        ];
        for export in &exports {
            registered(&repository, export).await;
        }

        let first = repository
            .list_of_downloader(ana, &PageRequest::new(Some(1), Some(2)).unwrap())
            .await
            .unwrap();
        let second = repository
            .list_of_downloader(ana, &PageRequest::new(Some(2), Some(2)).unwrap())
            .await
            .unwrap();

        assert_eq!(first.total, 3);
        assert_eq!(
            first
                .items
                .iter()
                .map(CompanyExport::id)
                .collect::<Vec<_>>(),
            [exports[3].id(), exports[2].id()]
        );
        assert_eq!(
            second
                .items
                .iter()
                .map(CompanyExport::id)
                .collect::<Vec<_>>(),
            [exports[0].id()]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn another_user_does_not_find_the_export(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;

        let found = repository
            .find_of_downloader(Uuid::now_v7(), export.id())
            .await
            .unwrap();

        assert!(found.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn the_tables_refuse_rows_that_break_their_rules(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let mut export = new_export(Uuid::now_v7());
        let other = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        registered(&repository, &other).await;
        made_ready(&repository, &mut export, Utc::now()).await;
        let waiting = new_export(Uuid::now_v7());
        registered(&repository, &waiting).await;

        let on_building = [
            "UPDATE data_export.company_exports SET ready_at = now() WHERE id = $1",
            "UPDATE data_export.company_exports SET status = 'ready' WHERE id = $1",
            "UPDATE data_export.company_exports SET status = 'canceled' WHERE id = $1",
            "UPDATE data_export.company_exports SET attempts = -1 WHERE id = $1",
            "UPDATE data_export.company_exports SET last_error = 'archive/unexpected' WHERE id = $1",
        ];
        for statement in on_building {
            let result = sqlx::query(statement)
                .bind(waiting.id())
                .execute(&pool)
                .await;
            assert!(broke_a_rule(result), "{statement}");
        }
        let same_purge_request = sqlx::query(
            "UPDATE data_export.company_exports
             SET purge_request_id = (
                 SELECT purge_request_id FROM data_export.company_exports WHERE id = $2)
             WHERE id = $1",
        )
        .bind(waiting.id())
        .bind(other.id())
        .execute(&pool)
        .await;
        assert!(broke_a_rule(same_purge_request));
        let on_ready = [
            "UPDATE data_export.company_exports
             SET last_error = 'archive/unexpected', next_attempt_at = now() WHERE id = $1",
            "UPDATE data_export.company_exports SET expires_at = NULL WHERE id = $1",
            "UPDATE data_export.company_exports SET status = 'building' WHERE id = $1",
        ];
        for statement in on_ready {
            let result = sqlx::query(statement)
                .bind(export.id())
                .execute(&pool)
                .await;
            assert!(broke_a_rule(result), "{statement}");
        }
        let insert =
            "INSERT INTO data_export.export_files (export_id, key, name, size_bytes, sha256)";
        let files = [
            (export.id(), "-1, repeat('a', 64)"),
            (waiting.id(), "-1, repeat('a', 64)"),
            (waiting.id(), "1, repeat('A', 64)"),
            (waiting.id(), "1, repeat('a', 63)"),
            (export.id(), "1, repeat('a', 64)"),
            (Uuid::now_v7(), "1, repeat('a', 64)"),
        ];
        for (export_id, values) in files {
            let statement = format!("{insert} VALUES ($1, 'k', 'n.zip', {values})");
            let result = sqlx::query(sqlx::AssertSqlSafe(statement.clone()))
                .bind(export_id)
                .execute(&pool)
                .await;
            assert!(broke_a_rule(result), "{statement}");
        }
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM data_export.company_exports")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 3);
    }

    #[sqlx::test(migrations = false)]
    async fn saving_it_ready_keeps_a_purge_of_the_requester_that_happened_while_it_was_built(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let mut export = new_export(user_id);
        registered(&repository, &export).await;
        let purged_at = Utc::now();
        repository
            .purge_user(
                user_id,
                &[],
                purged_at,
                &action(&export, "data_export.user_purged"),
                &entry("data_export.UserPurged"),
            )
            .await
            .unwrap();
        assert_eq!(export.requester_purged_at(), None);

        made_ready(&repository, &mut export, Utc::now()).await;

        let found = repository
            .find_of_downloader(user_id, export.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.status(), ExportStatus::Ready);
        assert_eq!(
            found.requester_purged_at().map(|at| at.timestamp_micros()),
            Some(purged_at.timestamp_micros())
        );
        let due: Vec<Uuid> = repository
            .list_due_for_expiry(Utc::now())
            .await
            .unwrap()
            .iter()
            .map(CompanyExport::id)
            .collect();
        assert_eq!(due, [export.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_failure_or_an_expiry_over_an_export_in_another_status_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (mut ready, waiting) = (new_export(Uuid::now_v7()), new_export(Uuid::now_v7()));
        registered(&repository, &ready).await;
        registered(&repository, &waiting).await;
        let mut failed_while_ready = ready.clone();
        failed_while_ready
            .record_failure("archive/unexpected", Utc::now())
            .unwrap();
        made_ready(&repository, &mut ready, Utc::now()).await;
        let mut expired_while_building = waiting.clone();
        let file = file_of(&expired_while_building);
        expired_while_building.mark_ready(file, Utc::now()).unwrap();
        expired_while_building.expire().unwrap();
        let before = outbox_types(&pool).await;

        let late_failure = repository
            .save_failure(
                &failed_while_ready,
                Some(&action(&failed_while_ready, "build")),
            )
            .await;
        let early_expiry = repository
            .save_expired(
                &expired_while_building,
                &action(&expired_while_building, "expire"),
            )
            .await;

        assert!(matches!(late_failure, Err(RepositoryError::Conflict(_))));
        assert!(matches!(early_expiry, Err(RepositoryError::Conflict(_))));
        assert_eq!(outbox_types(&pool).await, before);
        let still_ready = repository
            .find_of_downloader(ready.requested_by(), ready.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_ready.status(), ExportStatus::Ready);
        assert_eq!(still_ready.attempts(), 0);
        let still_waiting = repository
            .find_of_downloader(waiting.requested_by(), waiting.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_waiting.status(), ExportStatus::Building);
        assert_eq!(still_waiting.file(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_user_never_expires_the_export_of_another_user(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (user_id, other_id) = (Uuid::now_v7(), Uuid::now_v7());
        let (mut mine, mut theirs) = (new_export(user_id), new_export(other_id));
        registered(&repository, &mine).await;
        registered(&repository, &theirs).await;
        made_ready(&repository, &mut mine, Utc::now()).await;
        made_ready(&repository, &mut theirs, Utc::now()).await;

        repository
            .purge_user(
                user_id,
                &[mine.id(), theirs.id()],
                Utc::now(),
                &action(&mine, "data_export.user_purged"),
                &entry("data_export.UserPurged"),
            )
            .await
            .unwrap();

        let kept = repository
            .find_of_downloader(other_id, theirs.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.status(), ExportStatus::Ready);
        assert!(kept.file().is_some());
        assert_eq!(kept.requester_purged_at(), None);
        let files: i64 = sqlx::query_scalar("SELECT count(*) FROM data_export.export_files")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(files, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_active_exports_of_a_user_oldest_first(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let (mut ready, waiting, mut gone, other) = (
            new_export(ana),
            new_export(ana),
            new_export(ana),
            new_export(bruno),
        );
        for export in [&ready, &waiting, &gone, &other] {
            registered(&repository, export).await;
        }
        made_ready(&repository, &mut ready, Utc::now()).await;
        made_ready(&repository, &mut gone, Utc::now() - TimeDelta::days(31)).await;
        gone.expire().unwrap();
        repository
            .save_expired(&gone, &action(&gone, "expire"))
            .await
            .unwrap();

        let active: Vec<Uuid> = repository
            .list_active_of_downloader(ana)
            .await
            .unwrap()
            .iter()
            .map(CompanyExport::id)
            .collect();

        assert_eq!(active, [ready.id(), waiting.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn recording_an_inbox_entry_changes_no_export(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        let event = entry("data_export.UserPurged");

        repository.record_inbox(&event).await.unwrap();
        repository.record_inbox(&event).await.unwrap();

        let mut conn = pool.acquire().await.unwrap();
        assert!(inbox::contains(&mut conn, INBOX, &event).await.unwrap());
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
        let found = repository
            .find_of_downloader(export.requested_by(), export.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found, export);
    }

    #[sqlx::test(migrations = false)]
    async fn a_ready_row_without_its_file_is_reported_as_an_unexpected_error(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let export = new_export(Uuid::now_v7());
        registered(&repository, &export).await;
        sqlx::query(
            "UPDATE data_export.company_exports
             SET status = 'ready', ready_at = now(), expires_at = now() + interval '30 days'
             WHERE id = $1",
        )
        .bind(export.id())
        .execute(&pool)
        .await
        .unwrap();

        let found = repository
            .find_of_downloader(export.requested_by(), export.id())
            .await;

        assert!(matches!(found, Err(RepositoryError::Unexpected(_))));
    }

    #[sqlx::test(migrations = false)]
    async fn the_other_owners_reach_the_export_until_each_one_is_purged(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (ana, bruno, carla) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let mut export = new_export_of(&[ana, bruno]);
        let other_company = new_export_of(&[ana, carla]);
        registered(&repository, &export).await;
        registered(&repository, &other_company).await;
        made_ready(&repository, &mut export, Utc::now()).await;
        let page = PageRequest::new(None, None).unwrap();

        let of_bruno = repository.list_of_downloader(bruno, &page).await.unwrap();
        assert_eq!(of_bruno.total, 1);
        assert_eq!(of_bruno.items[0].id(), export.id());
        assert!(
            repository
                .find_of_downloader(bruno, other_company.id())
                .await
                .unwrap()
                .is_none()
        );

        for (user_id, status) in [(ana, ExportStatus::Ready), (bruno, ExportStatus::Expired)] {
            repository
                .purge_user(
                    user_id,
                    &[export.id()],
                    Utc::now(),
                    &action(&export, "data_export.user_purged"),
                    &entry("data_export.UserPurged"),
                )
                .await
                .unwrap();

            let found = repository
                .find_of_downloader(ana, export.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(found.status(), status);
            assert!(!found.is_downloadable_by(user_id, Utc::now()));
            assert_eq!(found.owner_ids(), [ana, bruno]);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_last_purge_leaves_a_ready_export_due_for_expiry(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let mut export = new_export_of(&[ana, bruno]);
        registered(&repository, &export).await;
        made_ready(&repository, &mut export, Utc::now()).await;

        for (user_id, due) in [(ana, 0), (bruno, 1)] {
            repository
                .purge_user(
                    user_id,
                    &[],
                    Utc::now(),
                    &action(&export, "data_export.user_purged"),
                    &entry("data_export.UserPurged"),
                )
                .await
                .unwrap();

            let listed = repository.list_due_for_expiry(Utc::now()).await.unwrap();
            assert_eq!(listed.len(), due);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_row_written_before_the_rule_stays_with_the_requester_only(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let (ana, bruno, id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO data_export.company_exports
               (id, company_id, purge_request_id, company_name, requested_by, owner_ids,
                status, created_at)
             VALUES ($1, $2, $3, 'Fazenda Santa Rita', $4, $5, 'building', now())",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(ana)
        .bind(vec![ana, bruno])
        .execute(&pool)
        .await
        .unwrap();

        let find = |user_id| repository.find_of_downloader(user_id, id);
        assert!(find(ana).await.unwrap().is_some());
        assert!(find(bruno).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_user_expires_the_given_exports_and_marks_the_others(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let (mut ready, waiting, other) = (
            new_export(user_id),
            new_export(user_id),
            new_export(Uuid::now_v7()),
        );
        for export in [&ready, &waiting, &other] {
            registered(&repository, export).await;
        }
        made_ready(&repository, &mut ready, Utc::now()).await;
        let event = entry("data_export.UserPurged");
        let action = action(&ready, "data_export.user_purged");

        let purged = repository
            .purge_user(user_id, &[ready.id()], Utc::now(), &action, &event)
            .await
            .unwrap();
        let again = repository
            .purge_user(user_id, &[ready.id()], Utc::now(), &action, &event)
            .await
            .unwrap();

        assert!(purged);
        assert!(!again);
        let find = |id| repository.find_of_downloader(user_id, id);
        let expired = find(ready.id()).await.unwrap().unwrap();
        assert_eq!(expired.status(), ExportStatus::Expired);
        assert_eq!(expired.file(), None);
        assert!(expired.requester_purged_at().is_some());
        let marked = find(waiting.id()).await.unwrap().unwrap();
        assert_eq!(marked.status(), ExportStatus::Building);
        assert!(marked.requester_purged_at().is_some());
        let untouched = repository
            .find_of_downloader(other.requested_by(), other.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(untouched.requester_purged_at(), None);
        let actions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE payload->'payload'->>'action' = 'data_export.user_purged'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(actions, 1);
    }
}
