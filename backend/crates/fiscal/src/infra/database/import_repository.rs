use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::AccessKey;
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError, outbox};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use std::sync::Arc;
use uuid::Uuid;

use super::corrupt;
use super::note_writes::{apply, caller_of};
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::repositories::traits::import_repository::{
    BatchChange, BatchChanges, ClaimOutcome, CreateOutcome, IdempotencyEntry, ImportRepository,
    ItemCommit, ItemOutcome, KeyedNote, PendingDeletion, idempotency_reused,
};
use crate::enterprise::entities::invoice_import::{Analysis, Decision, ImportBatch, ImportRow};
use crate::enterprise::value_objects::import::{
    Creator, EXPAND_AGAIN_AFTER, ImportMedia, ImportStatus, MAX_OPEN_PER_COMPANY, MAX_OPEN_PER_KEY,
    MAX_OPEN_PER_MEMBER, ResultCode, RowStatus,
};
use crate::enterprise::value_objects::invoice::InvoiceDirection;

macro_rules! select_batch {
    () => {
        "SELECT id, company_id, created_by_kind, created_by, assistant_connection_id, status,
                created_at, expires_at, confirm_started_at, confirmed_at, confirmed_by_kind,
                confirmed_by, discarded_at
         FROM fiscal.invoice_imports b"
    };
}

macro_rules! select_row {
    () => {
        "SELECT id, company_id, import_id, parent_file_id, media, size_bytes, sha256,
                original_name, status, result_code, access_key, analysis, decision, duplicate_of,
                paired_with, invoice_id, object_deleted_at, created_at
         FROM fiscal.invoice_import_files"
    };
}

#[derive(Clone, Copy)]
enum Lock {
    Update,
    Share,
}

#[derive(sqlx::FromRow)]
struct BatchRow {
    id: Uuid,
    company_id: Uuid,
    created_by_kind: String,
    created_by: Uuid,
    assistant_connection_id: Option<Uuid>,
    status: String,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    confirm_started_at: Option<DateTime<Utc>>,
    confirmed_at: Option<DateTime<Utc>>,
    confirmed_by_kind: Option<String>,
    confirmed_by: Option<Uuid>,
    discarded_at: Option<DateTime<Utc>>,
}

impl BatchRow {
    fn into_batch(self) -> Result<ImportBatch, RepositoryError> {
        Ok(ImportBatch {
            id: self.id,
            company_id: self.company_id,
            created_by: Creator {
                kind: self.created_by_kind.parse().map_err(corrupt)?,
                id: self.created_by,
            },
            assistant_connection_id: self.assistant_connection_id,
            status: self.status.parse().map_err(corrupt)?,
            created_at: self.created_at,
            expires_at: self.expires_at,
            confirm_started_at: self.confirm_started_at,
            confirmed_at: self.confirmed_at,
            confirmed_by: match (self.confirmed_by_kind, self.confirmed_by) {
                (Some(kind), Some(id)) => Some(Creator {
                    kind: kind.parse().map_err(corrupt)?,
                    id,
                }),
                _ => None,
            },
            discarded_at: self.discarded_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct FileRow {
    id: Uuid,
    company_id: Uuid,
    import_id: Uuid,
    parent_file_id: Option<Uuid>,
    media: String,
    size_bytes: Option<i64>,
    sha256: Option<String>,
    original_name: Option<String>,
    status: String,
    result_code: Option<String>,
    access_key: Option<String>,
    analysis: Option<Json<Analysis>>,
    decision: Option<Json<Decision>>,
    duplicate_of: Option<Uuid>,
    paired_with: Option<Uuid>,
    invoice_id: Option<Uuid>,
    object_deleted_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl FileRow {
    fn into_row(self) -> Result<ImportRow, RepositoryError> {
        Ok(ImportRow {
            id: self.id,
            company_id: self.company_id,
            import_id: self.import_id,
            parent_file_id: self.parent_file_id,
            media: self.media.parse::<ImportMedia>().map_err(corrupt)?,
            size_bytes: self.size_bytes,
            sha256: self.sha256,
            original_name: self.original_name,
            status: self.status.parse::<RowStatus>().map_err(corrupt)?,
            result_code: self
                .result_code
                .as_deref()
                .map(str::parse::<ResultCode>)
                .transpose()
                .map_err(corrupt)?,
            access_key: self
                .access_key
                .as_deref()
                .map(AccessKey::new)
                .transpose()
                .map_err(corrupt)?,
            analysis: self.analysis.map(|json| json.0).unwrap_or_default(),
            decision: self.decision.map(|json| json.0),
            duplicate_of: self.duplicate_of,
            paired_with: self.paired_with,
            invoice_id: self.invoice_id,
            object_deleted_at: self.object_deleted_at,
            created_at: self.created_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct KeyedRow {
    invoice_id: Uuid,
    access_key: String,
    direction: String,
    deleted_at: Option<DateTime<Utc>>,
    xml_sha256: Option<String>,
    has_superseded: bool,
    has_pdf: bool,
    signature: Option<String>,
    signed_digest: Option<String>,
    source: Option<String>,
    purchase_id: Option<Uuid>,
}

pub(crate) async fn keyed_notes(
    pool: &PgPool,
    company_id: Uuid,
    keys: &[AccessKey],
) -> Result<Vec<KeyedNote>, RepositoryError> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let texts: Vec<&str> = keys.iter().map(AccessKey::as_str).collect();
    sqlx::query_as::<_, KeyedRow>(
        "SELECT i.id AS invoice_id, i.access_key, i.direction, i.deleted_at,
                    (SELECT f.sha256 FROM fiscal.invoice_files f
                     WHERE f.invoice_id = i.id AND f.kind = 'received_xml') AS xml_sha256,
                    EXISTS (SELECT 1 FROM fiscal.invoice_files f
                            WHERE f.invoice_id = i.id AND f.kind = 'received_xml_superseded')
                      AS has_superseded,
                    EXISTS (SELECT 1 FROM fiscal.invoice_files f
                            WHERE f.invoice_id = i.id AND f.kind = 'received_pdf') AS has_pdf,
                    d.signature, d.signed_digest, d.source,
                    (SELECT o.operation_id FROM fiscal.invoice_operations o
                     WHERE o.invoice_id = i.id AND o.operation = 'purchase') AS purchase_id
             FROM fiscal.invoices i
             LEFT JOIN fiscal.received_invoice_details d ON d.invoice_id = i.id
             WHERE i.company_id = $1 AND i.access_key = ANY($2)
             ORDER BY i.deleted_at DESC NULLS FIRST, i.id DESC",
    )
    .bind(company_id)
    .bind(&texts)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| {
        Ok(KeyedNote {
            invoice_id: row.invoice_id,
            access_key: AccessKey::new(&row.access_key).map_err(corrupt)?,
            direction: row.direction.parse::<InvoiceDirection>().map_err(corrupt)?,
            deleted_at: row.deleted_at,
            xml_sha256: row.xml_sha256,
            has_superseded: row.has_superseded,
            has_pdf: row.has_pdf,
            signature: row.signature,
            signed_digest: row.signed_digest,
            source: row.source,
            purchase_id: row.purchase_id,
        })
    })
    .collect()
}

pub struct PgImportRepository {
    pool: PgPool,
    closed_months: Option<Arc<dyn ClosedMonths>>,
}

impl PgImportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            closed_months: None,
        }
    }

    pub fn with_closed_months(mut self, closed_months: Arc<dyn ClosedMonths>) -> Self {
        self.closed_months = Some(closed_months);
        self
    }
}

async fn lock_batch(
    conn: &mut PgConnection,
    company_id: Uuid,
    import_id: Uuid,
    mode: Lock,
) -> Result<Option<ImportBatch>, RepositoryError> {
    let query = match mode {
        Lock::Update => concat!(
            select_batch!(),
            " WHERE id = $1 AND company_id = $2 FOR UPDATE"
        ),
        Lock::Share => concat!(
            select_batch!(),
            " WHERE id = $1 AND company_id = $2 FOR SHARE"
        ),
    };
    sqlx::query_as::<_, BatchRow>(query)
        .bind(import_id)
        .bind(company_id)
        .fetch_optional(&mut *conn)
        .await?
        .map(BatchRow::into_batch)
        .transpose()
}

async fn load_rows(
    conn: &mut PgConnection,
    company_id: Uuid,
    import_id: Uuid,
) -> Result<Vec<ImportRow>, RepositoryError> {
    sqlx::query_as::<_, FileRow>(concat!(
        select_row!(),
        " WHERE import_id = $1 AND company_id = $2 ORDER BY created_at, id"
    ))
    .bind(import_id)
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(FileRow::into_row)
    .collect()
}

async fn write_batch(conn: &mut PgConnection, batch: &ImportBatch) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE fiscal.invoice_imports SET status = $3, confirm_started_at = $4,
           confirmed_at = $5, confirmed_by_kind = $6, confirmed_by = $7, discarded_at = $8
         WHERE id = $1 AND company_id = $2",
    )
    .bind(batch.id)
    .bind(batch.company_id)
    .bind(batch.status.as_str())
    .bind(batch.confirm_started_at)
    .bind(batch.confirmed_at)
    .bind(batch.confirmed_by.map(|creator| creator.kind.as_str()))
    .bind(batch.confirmed_by.map(|creator| creator.id))
    .bind(batch.discarded_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_row(conn: &mut PgConnection, row: &ImportRow) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO fiscal.invoice_import_files
           (id, company_id, import_id, parent_file_id, media, size_bytes, sha256, original_name,
            status, result_code, access_key, analysis, decision, duplicate_of, paired_with,
            invoice_id, object_deleted_at, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(row.id)
    .bind(row.company_id)
    .bind(row.import_id)
    .bind(row.parent_file_id)
    .bind(row.media.as_str())
    .bind(row.size_bytes)
    .bind(row.sha256.as_deref())
    .bind(row.original_name.as_deref())
    .bind(row.status.as_str())
    .bind(row.result_code.map(|code| code.as_str()))
    .bind(row.access_key.as_ref().map(AccessKey::as_str))
    .bind(Json(&row.analysis))
    .bind(row.decision.map(Json))
    .bind(row.duplicate_of)
    .bind(row.paired_with)
    .bind(row.invoice_id)
    .bind(row.object_deleted_at)
    .bind(row.created_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn update_row(conn: &mut PgConnection, row: &ImportRow) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE fiscal.invoice_import_files SET status = $3, result_code = $4, access_key = $5,
           analysis = $6, decision = $7, duplicate_of = $8, paired_with = $9, invoice_id = $10,
           object_deleted_at = $11
         WHERE id = $1 AND import_id = $2",
    )
    .bind(row.id)
    .bind(row.import_id)
    .bind(row.status.as_str())
    .bind(row.result_code.map(|code| code.as_str()))
    .bind(row.access_key.as_ref().map(AccessKey::as_str))
    .bind(Json(&row.analysis))
    .bind(row.decision.map(Json))
    .bind(row.duplicate_of)
    .bind(row.paired_with)
    .bind(row.invoice_id)
    .bind(row.object_deleted_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn tombstone(
    conn: &mut PgConnection,
    company_id: Uuid,
    keys: &[String],
    reason: &str,
    import_id: Option<Uuid>,
) -> Result<(), RepositoryError> {
    if keys.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO fiscal.pending_object_deletions (storage_key, company_id, reason, import_id, created_at)
         SELECT key, $2, $3, $4, now() FROM UNNEST($1::text[]) AS key
         WHERE NOT EXISTS (SELECT 1 FROM fiscal.invoice_files f WHERE f.storage_key = key)
         ON CONFLICT (storage_key) DO NOTHING",
    )
    .bind(keys)
    .bind(company_id)
    .bind(reason)
    .bind(import_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[async_trait]
impl ImportRepository for PgImportRepository {
    async fn create(
        &self,
        batch: &ImportBatch,
        action: &ActionPerformed,
    ) -> Result<CreateOutcome, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('fiscal-import:' || $1::text, 0))",
        )
        .bind(batch.company_id)
        .execute(&mut *tx)
        .await?;
        let (mine, company): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE created_by_kind = $2 AND created_by = $3), count(*)
             FROM fiscal.invoice_imports
             WHERE company_id = $1 AND status = 'open' AND expires_at > now()",
        )
        .bind(batch.company_id)
        .bind(batch.created_by.kind.as_str())
        .bind(batch.created_by.id)
        .fetch_one(&mut *tx)
        .await?;
        let cap = if batch.created_by.is_integration() {
            MAX_OPEN_PER_KEY
        } else {
            MAX_OPEN_PER_MEMBER
        };
        if mine >= cap {
            return Ok(CreateOutcome::MemberLimit);
        }
        if company >= MAX_OPEN_PER_COMPANY {
            return Ok(CreateOutcome::CompanyLimit);
        }
        let inserted = sqlx::query(
            "INSERT INTO fiscal.invoice_imports
               (id, company_id, created_by_kind, created_by, assistant_connection_id, status,
                created_at, expires_at)
             VALUES ($1, $2, $3, $4, $5, 'open', $6, $7)",
        )
        .bind(batch.id)
        .bind(batch.company_id)
        .bind(batch.created_by.kind.as_str())
        .bind(batch.created_by.id)
        .bind(batch.assistant_connection_id)
        .bind(batch.created_at)
        .bind(batch.expires_at)
        .execute(&mut *tx)
        .await;
        match inserted {
            Err(sqlx::Error::Database(error))
                if error.constraint() == Some("invoice_imports_one_open_per_key") =>
            {
                return Ok(CreateOutcome::MemberLimit);
            }
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(CreateOutcome::Created)
    }

    async fn find(
        &self,
        company_id: Uuid,
        created_by: &Creator,
        id: Uuid,
    ) -> Result<Option<ImportBatch>, RepositoryError> {
        sqlx::query_as::<_, BatchRow>(concat!(
            select_batch!(),
            " WHERE id = $1 AND company_id = $2 AND created_by_kind = $3 AND created_by = $4"
        ))
        .bind(id)
        .bind(company_id)
        .bind(created_by.kind.as_str())
        .bind(created_by.id)
        .fetch_optional(&self.pool)
        .await?
        .map(BatchRow::into_batch)
        .transpose()
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ImportBatch>, RepositoryError> {
        sqlx::query_as::<_, BatchRow>(concat!(
            select_batch!(),
            " WHERE id = $1 AND company_id = $2"
        ))
        .bind(id)
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?
        .map(BatchRow::into_batch)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        created_by: &Creator,
        status: Option<ImportStatus>,
        page: &PageRequest,
    ) -> Result<Page<ImportBatch>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.invoice_imports
             WHERE company_id = $1 AND created_by_kind = $2 AND created_by = $3
               AND ($4::text IS NULL OR status = $4)",
        )
        .bind(company_id)
        .bind(created_by.kind.as_str())
        .bind(created_by.id)
        .bind(status.map(|status| status.as_str()))
        .fetch_one(&self.pool)
        .await?;
        let items = sqlx::query_as::<_, BatchRow>(concat!(
            select_batch!(),
            " WHERE company_id = $1 AND created_by_kind = $2 AND created_by = $3
               AND ($4::text IS NULL OR status = $4)
             ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6"
        ))
        .bind(company_id)
        .bind(created_by.kind.as_str())
        .bind(created_by.id)
        .bind(status.map(|status| status.as_str()))
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(BatchRow::into_batch)
        .collect::<Result<Vec<_>, _>>()?;
        Ok(Page { items, total })
    }

    async fn rows(
        &self,
        company_id: Uuid,
        import_id: Uuid,
    ) -> Result<Vec<ImportRow>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        load_rows(&mut conn, company_id, import_id).await
    }

    async fn change(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        apply_change: BatchChange,
    ) -> Result<BatchChanges, UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        let batch = lock_batch(&mut tx, company_id, import_id, Lock::Update)
            .await?
            .ok_or(UseCaseError::NotFound("invoice_import"))?;
        let mut rows = load_rows(&mut tx, company_id, import_id).await?;
        let changes = apply_change(&batch, &mut rows)?;
        if let Some(batch) = &changes.batch {
            write_batch(&mut tx, batch).await?;
        }
        for row in &changes.inserts {
            insert_row(&mut tx, row).await?;
        }
        for row in &changes.updates {
            update_row(&mut tx, row).await?;
        }
        tombstone(
            &mut tx,
            company_id,
            &changes.tombstones,
            "batch_expiry",
            Some(import_id),
        )
        .await?;
        if let Some(entry) = &changes.idempotency {
            let kept: Option<String> = sqlx::query_scalar(
                "WITH added AS (
                   INSERT INTO fiscal.invoice_import_idempotency
                     (company_id, import_id, caller_kind, caller_id, key, request_hash, file_id,
                      created_at)
                   VALUES ($1, $2, $3, $4, $5, $6, $7, now())
                   ON CONFLICT DO NOTHING
                   RETURNING request_hash)
                 SELECT request_hash FROM added
                 UNION ALL
                 SELECT request_hash FROM fiscal.invoice_import_idempotency
                 WHERE company_id = $1 AND import_id = $2 AND caller_kind = $3
                   AND caller_id = $4 AND key = $5
                 LIMIT 1",
            )
            .bind(company_id)
            .bind(entry.import_id)
            .bind(entry.caller.kind.as_str())
            .bind(entry.caller.id)
            .bind(entry.key)
            .bind(&entry.request_hash)
            .bind(entry.file_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
            if kept.as_deref() != Some(entry.request_hash.as_str()) {
                return Err(idempotency_reused());
            }
        }
        for action in &changes.actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(changes)
    }

    async fn unrecorded_objects(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        lock_batch(&mut tx, company_id, import_id, Lock::Update).await?;
        let unrecorded = sqlx::query_scalar(
            "SELECT key FROM UNNEST($3::text[]) AS key
             WHERE NOT EXISTS (SELECT 1 FROM fiscal.invoice_import_files r
                               WHERE r.import_id = $2 AND r.company_id = $1
                                 AND 'fiscal/' || r.company_id || '/' || r.id = key)
               AND NOT EXISTS (SELECT 1 FROM fiscal.invoice_files f WHERE f.storage_key = key)
               AND NOT EXISTS (SELECT 1 FROM fiscal.pending_object_deletions p
                               WHERE p.storage_key = key)",
        )
        .bind(company_id)
        .bind(import_id)
        .bind(keys)
        .fetch_all(&mut *tx)
        .await?;
        tx.rollback().await?;
        Ok(unrecorded)
    }

    async fn notes_by_keys(
        &self,
        company_id: Uuid,
        keys: &[AccessKey],
    ) -> Result<Vec<KeyedNote>, RepositoryError> {
        keyed_notes(&self.pool, company_id, keys).await
    }

    async fn claim_confirm(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        decisions: &[(Uuid, Decision)],
        resume: bool,
    ) -> Result<ClaimOutcome, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if resume {
            let Some(batch) = lock_batch(&mut tx, company_id, import_id, Lock::Update).await?
            else {
                return Ok(ClaimOutcome::Closed);
            };
            return Ok(match batch.status {
                ImportStatus::Confirming => ClaimOutcome::Claimed(batch),
                ImportStatus::Confirmed => ClaimOutcome::Confirmed,
                _ => ClaimOutcome::Closed,
            });
        }
        let claimed = sqlx::query_as::<_, BatchRow>(
            "UPDATE fiscal.invoice_imports SET status = 'confirming', confirm_started_at = now()
             WHERE id = $1 AND company_id = $2 AND status = 'open' AND expires_at > now()
             RETURNING id, company_id, created_by_kind, created_by, assistant_connection_id,
                       status, created_at, expires_at, confirm_started_at, confirmed_at,
                       confirmed_by_kind, confirmed_by, discarded_at",
        )
        .bind(import_id)
        .bind(company_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(claimed) = claimed else {
            let status: Option<String> = sqlx::query_scalar(
                "SELECT status FROM fiscal.invoice_imports WHERE id = $1 AND company_id = $2",
            )
            .bind(import_id)
            .bind(company_id)
            .fetch_optional(&mut *tx)
            .await?;
            return Ok(match status.as_deref() {
                Some("confirming") => ClaimOutcome::InProgress,
                Some("confirmed") => ClaimOutcome::Confirmed,
                _ => ClaimOutcome::Closed,
            });
        };
        let ids: Vec<Uuid> = decisions.iter().map(|(id, _)| *id).collect();
        let values: Vec<Json<Decision>> = decisions
            .iter()
            .map(|(_, decision)| Json(*decision))
            .collect();
        sqlx::query(
            "UPDATE fiscal.invoice_import_files f SET decision = d.decision
             FROM UNNEST($1::uuid[], $2::jsonb[]) AS d(id, decision)
             WHERE f.id = d.id AND f.import_id = $3",
        )
        .bind(&ids)
        .bind(&values)
        .bind(import_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(ClaimOutcome::Claimed(claimed.into_batch()?))
    }

    async fn commit_item(&self, item: ItemCommit<'_>) -> Result<ItemOutcome, UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        let Some(batch) = lock_batch(&mut tx, item.company_id, item.import_id, Lock::Share).await?
        else {
            return Ok(ItemOutcome::NotConfirming);
        };
        if batch.status != ImportStatus::Confirming {
            return Ok(ItemOutcome::NotConfirming);
        }
        let done: Option<String> = sqlx::query_scalar(
            "SELECT status FROM fiscal.invoice_import_files WHERE id = $1 AND import_id = $2 FOR UPDATE",
        )
        .bind(item.row.id)
        .bind(item.import_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(RepositoryError::from)?;
        if done
            .as_deref()
            .and_then(RowStatus::from_text)
            .is_none_or(RowStatus::is_final)
        {
            return Ok(ItemOutcome::Skipped);
        }
        let mut row = item.row;
        let mut outcome = None;
        let mut events = Vec::new();
        if let Some(write) = &item.write {
            let caller = item
                .action
                .as_ref()
                .map(caller_of)
                .unwrap_or_else(|| shared_kernel::Caller::system(None));
            let applied = apply(
                &mut tx,
                &caller,
                item.company_id,
                write,
                item.guard,
                self.closed_months.as_deref(),
            )
            .await;
            let applied = match applied {
                Err(UseCaseError::PeriodClosed { .. }) => {
                    tx.rollback().await.map_err(RepositoryError::from)?;
                    return Ok(ItemOutcome::Committed(
                        crate::application::repositories::traits::import_repository::NoteOutcome::MonthClosed,
                    ));
                }
                other => other?,
            };
            if let crate::application::repositories::traits::import_repository::NoteOutcome::Written {
                invoice_id,
                ..
            } = applied.outcome
            {
                row.invoice_id = Some(invoice_id);
            } else {
                tx.rollback().await.map_err(RepositoryError::from)?;
                return Ok(ItemOutcome::Committed(applied.outcome));
            }
            events.extend(applied.event);
            outcome = Some(applied.outcome);
        }
        update_row(&mut tx, &row).await?;
        match &item.action {
            Some(action) => outbox::enqueue(&mut tx, action, &events).await?,
            None => outbox::enqueue_events(&mut tx, &events).await?,
        }
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(match outcome {
            Some(outcome) => ItemOutcome::Committed(outcome),
            None => ItemOutcome::Committed(
                crate::application::repositories::traits::import_repository::NoteOutcome::Gone,
            ),
        })
    }

    async fn finish_confirm(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        confirmed_by: Creator,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let finished = sqlx::query(
            "UPDATE fiscal.invoice_imports SET status = 'confirmed', confirmed_at = now(),
               confirmed_by_kind = $3, confirmed_by = $4
             WHERE id = $1 AND company_id = $2 AND status = 'confirming'",
        )
        .bind(import_id)
        .bind(company_id)
        .bind(confirmed_by.kind.as_str())
        .bind(confirmed_by.id)
        .execute(&mut *tx)
        .await?;
        if finished.rows_affected() == 1 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn expanding(&self, limit: i64) -> Result<Vec<ImportRow>, RepositoryError> {
        sqlx::query_as::<_, FileRow>(concat!(
            select_row!(),
            " WHERE status = 'expanding'
                AND COALESCE(
                    created_at + make_interval(mins => ($2::int[])[expand_attempts]) <= now(),
                    TRUE)
              ORDER BY expand_attempts, created_at, id LIMIT $1"
        ))
        .bind(limit)
        .bind(EXPAND_AGAIN_AFTER.as_slice())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(FileRow::into_row)
        .collect()
    }

    async fn expand_failed(&self, company_id: Uuid, file_id: Uuid) -> Result<i16, RepositoryError> {
        let attempts: Option<i16> = sqlx::query_scalar(
            "UPDATE fiscal.invoice_import_files
                SET expand_attempts = LEAST(expand_attempts + 1, 100)
              WHERE company_id = $1 AND id = $2 AND status = 'expanding'
              RETURNING expand_attempts",
        )
        .bind(company_id)
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(attempts.unwrap_or(0))
    }

    async fn idempotency(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        caller: &Creator,
        key: Uuid,
    ) -> Result<Vec<IdempotencyEntry>, RepositoryError> {
        let rows: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT import_id, request_hash, file_id FROM fiscal.invoice_import_idempotency
             WHERE company_id = $1 AND import_id = $2 AND caller_kind = $3 AND caller_id = $4
               AND key = $5",
        )
        .bind(company_id)
        .bind(import_id)
        .bind(caller.kind.as_str())
        .bind(caller.id)
        .bind(key)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(import_id, request_hash, file_id)| IdempotencyEntry {
                import_id,
                caller: *caller,
                key,
                request_hash,
                file_id,
            })
            .collect())
    }

    async fn key_batches(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError> {
        sqlx::query_as::<_, BatchRow>(concat!(
            select_batch!(),
            " WHERE b.created_by_kind = 'integration' AND b.status IN ('open', 'confirming')
               AND ($1::uuid IS NULL OR b.id > $1)
             ORDER BY b.id LIMIT $2"
        ))
        .bind(after)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(BatchRow::into_batch)
        .collect()
    }

    async fn due_for_expiry(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError> {
        let query = concat!(
            select_batch!(),
            " WHERE (b.status = 'open' AND b.expires_at <= $1)
                OR (b.status IN ('confirmed', 'expired', 'discarded') AND EXISTS (
                      SELECT 1 FROM fiscal.invoice_import_files r
                      WHERE r.import_id = b.id AND r.sha256 IS NOT NULL
                        AND r.object_deleted_at IS NULL
                        AND NOT EXISTS (
                          SELECT 1 FROM fiscal.invoice_files f
                          WHERE f.storage_key = 'fiscal/' || r.company_id || '/' || r.id)
                        AND NOT EXISTS (
                          SELECT 1 FROM fiscal.pending_object_deletions p
                          WHERE p.storage_key = 'fiscal/' || r.company_id || '/' || r.id)))
             ORDER BY b.expires_at, b.id LIMIT $2"
        );
        sqlx::query_as::<_, BatchRow>(query)
            .bind(now)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(BatchRow::into_batch)
            .collect()
    }

    async fn stalled_confirms(
        &self,
        started_before: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError> {
        let query = concat!(
            select_batch!(),
            " WHERE status = 'confirming' AND confirm_started_at < $1
             ORDER BY confirm_started_at, id LIMIT $2"
        );
        sqlx::query_as::<_, BatchRow>(query)
            .bind(started_before)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(BatchRow::into_batch)
            .collect()
    }

    async fn delete_old(&self, before: DateTime<Utc>, limit: i64) -> Result<u64, RepositoryError> {
        let deleted = sqlx::query(
            "DELETE FROM fiscal.invoice_imports b
             WHERE b.id IN (
               SELECT id FROM fiscal.invoice_imports
               WHERE (status = 'confirmed' AND confirmed_at < $1)
                  OR (status = 'expired' AND expires_at < $1)
                  OR (status = 'discarded' AND discarded_at < $1)
               ORDER BY id LIMIT $2)
               AND NOT EXISTS (SELECT 1 FROM fiscal.pending_object_deletions p
                               WHERE p.import_id = b.id)",
        )
        .bind(before)
        .bind(limit)
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected())
    }

    async fn pending_deletions(&self, limit: i64) -> Result<Vec<PendingDeletion>, RepositoryError> {
        let rows: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT storage_key, company_id FROM fiscal.pending_object_deletions
             ORDER BY created_at, storage_key LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(storage_key, company_id)| PendingDeletion {
                storage_key,
                company_id,
            })
            .collect())
    }

    async fn forget_deletion(&self, deletion: &PendingDeletion) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let file_id = deletion
            .storage_key
            .rsplit('/')
            .next()
            .and_then(|segment| Uuid::parse_str(segment).ok());
        if let Some(file_id) = file_id {
            sqlx::query(
                "UPDATE fiscal.invoice_import_files SET object_deleted_at = now()
                 WHERE id = $1 AND company_id = $2 AND object_deleted_at IS NULL",
            )
            .bind(file_id)
            .bind(deletion.company_id)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM fiscal.pending_object_deletions WHERE storage_key = $1")
            .bind(&deletion.storage_key)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
