use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::enterprise::entities::charge_profile::Stamp;
use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run_document::RunDocument;

pub struct PgDocumentRepository {
    pool: PgPool,
}

impl PgDocumentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
pub(super) struct DocumentRow {
    id: Uuid,
    company_id: Uuid,
    purpose: String,
    media_type: String,
    size_bytes: i64,
    sha256: String,
    document_date: Option<NaiveDate>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    purged_at: Option<DateTime<Utc>>,
}

impl DocumentRow {
    pub(super) fn into_document(self) -> Result<Document, DomainError> {
        Ok(Document::restore(
            self.id,
            self.company_id,
            self.purpose.parse()?,
            self.media_type,
            self.size_bytes,
            self.sha256,
            self.document_date,
            self.uploaded_by,
            self.uploaded_at,
            self.purged_at,
        ))
    }
}

pub(super) const DOCUMENT_COLUMNS: &str =
    "d.id, d.company_id, d.purpose, d.media_type, d.size_bytes,
       d.sha256, d.document_date, d.uploaded_by, d.uploaded_at, d.purged_at";

#[derive(sqlx::FromRow)]
struct LinkRow {
    link_id: Uuid,
    run_id: Uuid,
    attached_by: Uuid,
    attached_at: DateTime<Utc>,
    detached_at: Option<DateTime<Utc>>,
    detached_by: Option<Uuid>,
    #[sqlx(flatten)]
    document: DocumentRow,
}

pub(super) async fn insert_document(
    conn: &mut PgConnection,
    document: &Document,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO payroll.documents
           (id, company_id, purpose, storage_key, media_type, size_bytes, sha256, document_date,
            uploaded_by, uploaded_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(document.id())
    .bind(document.company_id())
    .bind(document.purpose().as_str())
    .bind(document.storage_key())
    .bind(document.media_type())
    .bind(document.size_bytes())
    .bind(document.sha256())
    .bind(document.document_date())
    .bind(document.uploaded_by())
    .bind(document.uploaded_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_link(conn: &mut PgConnection, link: &RunDocument) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO payroll.run_documents (id, company_id, run_id, document_id, attached_by, attached_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(link.id())
    .bind(link.company_id())
    .bind(link.run_id())
    .bind(link.document_id())
    .bind(link.attached_by())
    .bind(link.attached_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

impl LinkRow {
    fn into_pair(self, company_id: Uuid) -> Result<(RunDocument, Document), RepositoryError> {
        let document = self.document.into_document().map_err(corrupt)?;
        let link = RunDocument::restore(
            self.link_id,
            company_id,
            self.run_id,
            document.id(),
            self.attached_by,
            self.attached_at,
            self.detached_at
                .zip(self.detached_by)
                .map(|(at, by)| Stamp { at, by }),
        );
        Ok((link, document))
    }
}

#[async_trait]
impl DocumentRepository for PgDocumentRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Document>, RepositoryError> {
        let row: Option<DocumentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {DOCUMENT_COLUMNS} FROM payroll.documents d WHERE d.company_id = $1 AND d.id = $2"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_document().map_err(corrupt))
            .transpose()
    }

    async fn run_documents(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<(RunDocument, Document)>, RepositoryError> {
        let rows: Vec<LinkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT l.id AS link_id, l.run_id, l.attached_by, l.attached_at, l.detached_at,
                    l.detached_by, {DOCUMENT_COLUMNS}
             FROM payroll.run_documents l
             JOIN payroll.documents d ON d.company_id = l.company_id AND d.id = l.document_id
             WHERE l.company_id = $1 AND l.run_id = $2 AND l.detached_at IS NULL
             ORDER BY l.attached_at, l.id"
        )))
        .bind(company_id)
        .bind(run_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| row.into_pair(company_id))
            .collect()
    }

    async fn attach(
        &self,
        document: &Document,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        insert_document(&mut tx, document).await?;
        insert_link(&mut tx, link).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn attach_once(
        &self,
        document: &Document,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<Option<(RunDocument, Document)>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT 1 FROM payroll.runs WHERE company_id = $1 AND id = $2 FOR NO KEY UPDATE",
        )
        .bind(link.company_id())
        .bind(link.run_id())
        .execute(&mut *tx)
        .await?;
        let attached: Option<LinkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT l.id AS link_id, l.run_id, l.attached_by, l.attached_at, l.detached_at,
                    l.detached_by, {DOCUMENT_COLUMNS}
             FROM payroll.run_documents l
             JOIN payroll.documents d ON d.company_id = l.company_id AND d.id = l.document_id
             WHERE l.company_id = $1 AND l.run_id = $2 AND l.detached_at IS NULL
               AND d.sha256 = $3 AND d.purged_at IS NULL
             ORDER BY l.attached_at, l.id
             LIMIT 1"
        )))
        .bind(link.company_id())
        .bind(link.run_id())
        .bind(document.sha256())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(attached) = attached {
            tx.rollback().await?;
            return attached.into_pair(link.company_id()).map(Some);
        }
        insert_document(&mut tx, document).await?;
        insert_link(&mut tx, link).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(None)
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        run_id: Uuid,
        document_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query("SELECT 1 FROM payroll.runs WHERE company_id = $1 AND id = $2 FOR UPDATE")
            .bind(company_id)
            .bind(run_id)
            .execute(&mut *tx)
            .await?;
        let saved = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM payroll.documents WHERE company_id = $1 AND id = $2)",
        )
        .bind(company_id)
        .bind(document_id)
        .fetch_one(&mut *tx)
        .await?;
        tx.rollback().await?;
        Ok(saved)
    }

    async fn detach(
        &self,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let Some(detached) = link.detached() else {
            return Err(conflict("payroll.run_documents"));
        };
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE payroll.run_documents SET detached_at = $3, detached_by = $4
             WHERE company_id = $1 AND id = $2 AND detached_at IS NULL",
        )
        .bind(link.company_id())
        .bind(link.id())
        .bind(detached.at)
        .bind(detached.by)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("payroll.run_documents"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use shared_kernel::storage::{FileStorage, InMemoryFileStorage};
    use sqlx::{Postgres, Transaction};

    use super::*;
    use crate::application::usecases::document::unsaved::{Record, Unsaved};
    use crate::enterprise::entities::document::NewDocument;
    use crate::enterprise::value_objects::kinds::DocumentPurpose;
    use crate::infra::database::testing::migrate;

    struct InFlight {
        attach: Transaction<'static, Postgres>,
        storage: Arc<InMemoryFileStorage>,
        key: String,
        unsaved: Unsaved,
    }

    async fn in_flight(pool: &PgPool, staged: bool) -> InFlight {
        let (company_id, run_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO payroll.runs (id, company_id, competence, run_type, created_by, created_at)
             VALUES ($1, $2, '2026-10-01', 'monthly', $2, now())",
        )
        .bind(run_id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        let document = Document::new(NewDocument {
            company_id,
            purpose: DocumentPurpose::AccountantReport,
            media_type: "application/pdf",
            size_bytes: 3,
            sha256: &"a".repeat(64),
            document_date: None,
            uploaded_by: company_id,
            now: Utc::now(),
        })
        .unwrap();
        let link = RunDocument::new(company_id, run_id, document.id(), company_id, Utc::now());
        let mut attach = pool.begin().await.unwrap();
        if staged {
            sqlx::query("SELECT 1 FROM payroll.runs WHERE id = $1 FOR NO KEY UPDATE")
                .bind(run_id)
                .execute(&mut *attach)
                .await
                .unwrap();
        }
        insert_document(&mut attach, &document).await.unwrap();
        insert_link(&mut attach, &link).await.unwrap();
        let key = document.storage_key();
        let storage = Arc::new(InMemoryFileStorage::with(&key, b"pdf"));
        let files: Arc<dyn FileStorage> = storage.clone();
        InFlight {
            attach,
            unsaved: Unsaved::new(
                Record::RunDocument {
                    repository: Arc::new(PgDocumentRepository::new(pool.clone())),
                    run_id,
                },
                files,
                &document,
                None,
            ),
            storage,
            key,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_commit_in_progress_is_waited_for_before_its_file_is_judged(pool: PgPool) {
        migrate(&pool).await;
        for staged in [true, false] {
            for commits in [true, false] {
                let flight = in_flight(&pool, staged).await;
                let confirmation = tokio::spawn(flight.unsaved.confirm());
                tokio::time::sleep(Duration::from_millis(300)).await;
                assert!(!confirmation.is_finished(), "staged: {staged}");

                if commits {
                    flight.attach.commit().await.unwrap();
                } else {
                    flight.attach.rollback().await.unwrap();
                }

                assert_eq!(confirmation.await.unwrap(), commits, "staged: {staged}");
                assert_eq!(flight.storage.object(&flight.key).is_some(), commits);
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_commit_that_outlasts_the_wait_keeps_the_file(pool: PgPool) {
        migrate(&pool).await;
        let flight = in_flight(&pool, true).await;

        assert!(!flight.unsaved.confirm().await);

        flight.attach.commit().await.unwrap();
        assert!(flight.storage.object(&flight.key).is_some());
    }
}
