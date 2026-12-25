use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::document_repository::insert_document;
use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::application::usecases::import::problems_json;
use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::import::{Import, Mapping, Problem};
use crate::enterprise::value_objects::competence::Competence;

pub struct PgImportRepository {
    pool: PgPool,
}

impl PgImportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ImportRow {
    id: Uuid,
    company_id: Uuid,
    format: String,
    file_id: Uuid,
    mapping_id: Option<Uuid>,
    mapping_snapshot: Value,
    run_type: String,
    competence: NaiveDate,
    status: String,
    problems: Option<Value>,
    validated_at: DateTime<Utc>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "imports",
        message: message.to_string(),
    }
}

fn mapping_of(value: Value) -> Result<Mapping, DomainError> {
    let columns: BTreeMap<String, String> =
        serde_json::from_value(value).map_err(|_| invalid("mapping_snapshot"))?;
    Mapping::new(columns)
}

fn problems_of(value: Option<Value>) -> Result<Vec<Problem>, DomainError> {
    let Some(Value::Array(items)) = value else {
        return Ok(Vec::new());
    };
    items
        .into_iter()
        .map(|item| {
            let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_string);
            Ok(Problem {
                row: item
                    .get("row")
                    .and_then(Value::as_u64)
                    .and_then(|row| u32::try_from(row).ok()),
                column: text("column"),
                code: text("code").ok_or_else(|| invalid("problems"))?,
                severity: text("severity")
                    .ok_or_else(|| invalid("problems"))?
                    .parse()?,
                message: text("message").ok_or_else(|| invalid("problems"))?,
            })
        })
        .collect()
}

impl ImportRow {
    fn into_import(self) -> Result<Import, DomainError> {
        Ok(Import::restore(
            self.id,
            self.company_id,
            self.format.parse()?,
            self.file_id,
            self.mapping_id,
            mapping_of(self.mapping_snapshot)?,
            self.run_type.parse()?,
            Competence::new("competence", self.competence)?,
            self.status.parse()?,
            problems_of(self.problems)?,
            self.validated_at,
            self.created_by,
            self.created_at,
        ))
    }
}

/// An import has no older row to lock, so its save and `is_saved` meet on the file's id.
async fn lock_file(conn: &mut PgConnection, document_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("payroll.imports/{document_id}"))
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[async_trait]
impl ImportRepository for PgImportRepository {
    async fn add(
        &self,
        document: &Document,
        import: &Import,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_file(&mut tx, document.id()).await?;
        insert_document(&mut tx, document).await?;
        let problems = (!import.problems().is_empty()).then(|| problems_json(import.problems()));
        let mapping = serde_json::to_value(import.mapping().to_columns())
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        sqlx::query(
            "INSERT INTO payroll.imports
               (id, company_id, format, file_id, mapping_id, mapping_snapshot, run_type, competence,
                status, problems, validated_at, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(import.id())
        .bind(import.company_id())
        .bind(import.format().as_str())
        .bind(import.file_id())
        .bind(import.mapping_id())
        .bind(mapping)
        .bind(import.run_type().as_str())
        .bind(import.competence().first_day())
        .bind(import.status().as_str())
        .bind(problems)
        .bind(import.validated_at())
        .bind(import.created_by())
        .bind(import.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn is_saved(&self, company_id: Uuid, document_id: Uuid) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        lock_file(&mut tx, document_id).await?;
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

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Import>, RepositoryError> {
        let row: Option<ImportRow> = sqlx::query_as(
            "SELECT id, company_id, format, file_id, mapping_id, mapping_snapshot, run_type,
                    competence, status, problems, validated_at, created_by, created_at
             FROM payroll.imports WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_import().map_err(corrupt))
            .transpose()
    }

    async fn find_mapping(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Mapping>, RepositoryError> {
        let columns: Option<Value> = sqlx::query_scalar(
            "SELECT columns FROM payroll.import_mappings
             WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        columns
            .map(|columns| mapping_of(columns).map_err(corrupt))
            .transpose()
    }

    async fn recorded_version(
        &self,
        company_id: Uuid,
        import_id: Uuid,
    ) -> Result<Option<(Uuid, i32)>, RepositoryError> {
        Ok(sqlx::query_as(
            "SELECT run_id, number FROM payroll.run_versions WHERE company_id = $1 AND import_id = $2",
        )
        .bind(company_id)
        .bind(import_id)
        .fetch_optional(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::usecases::document::unsaved::{Record, Unsaved};
    use crate::enterprise::entities::document::NewDocument;
    use crate::enterprise::entities::import::NewImport;
    use crate::enterprise::value_objects::kinds::{DocumentPurpose, ImportFormat, RunType};
    use crate::infra::database::testing::{action, migrate};

    fn import_file() -> (Document, Import) {
        let company_id = Uuid::now_v7();
        let document = Document::new(NewDocument {
            company_id,
            purpose: DocumentPurpose::ImportFile,
            media_type: "text/csv",
            size_bytes: 3,
            sha256: &"a".repeat(64),
            document_date: None,
            uploaded_by: company_id,
            now: Utc::now(),
        })
        .unwrap();
        let import = Import::new(NewImport {
            company_id,
            format: ImportFormat::Csv,
            file_id: document.id(),
            mapping_id: None,
            mapping: Mapping::default(),
            run_type: RunType::Monthly,
            competence: Competence::new("competence", "2026-10-01".parse().unwrap()).unwrap(),
            problems: Vec::new(),
            created_by: company_id,
            now: Utc::now(),
        });
        (document, import)
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_in_progress_is_waited_for_before_its_file_is_judged(pool: PgPool) {
        migrate(&pool).await;
        for commits in [true, false] {
            let (document, import) = import_file();
            let key = document.storage_key();
            let storage = Arc::new(InMemoryFileStorage::with(&key, b"csv"));
            let unsaved = Unsaved::new(
                Record::Import(Arc::new(PgImportRepository::new(pool.clone()))),
                storage.clone(),
                &document,
                None,
            );
            let mut holder = pool.begin().await.unwrap();
            sqlx::query("LOCK TABLE outbox.events IN ACCESS EXCLUSIVE MODE")
                .execute(&mut *holder)
                .await
                .unwrap();
            let repository = PgImportRepository::new(pool.clone());
            let save = tokio::spawn(async move {
                repository
                    .add(&document, &import, &action(import.id()))
                    .await
            });
            tokio::time::sleep(Duration::from_millis(300)).await;
            let confirmation = tokio::spawn(unsaved.confirm());
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(!save.is_finished() && !confirmation.is_finished());

            if !commits {
                save.abort();
                assert!(save.await.unwrap_err().is_cancelled());
                holder.rollback().await.unwrap();
            } else {
                holder.rollback().await.unwrap();
                save.await.unwrap().unwrap();
            }

            assert_eq!(confirmation.await.unwrap(), commits);
            assert_eq!(storage.object(&key).is_some(), commits);
        }
    }
}
