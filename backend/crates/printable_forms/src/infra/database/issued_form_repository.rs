use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::text::normalize_for_search;
use shared_kernel::{Page, PageRequest, RepositoryError, contention, inbox, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::image_lock;
use crate::application::repositories::issued_form_repository::{
    IssueSession, IssuedFilter, IssuedForm, IssuedFormRepository, LockedTemplate, PurgedCounts,
    REQUEST_REPEATED,
};
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::template_kind::TemplateKind;

const INBOX: &str = "printable_forms.inbox";
const COLUMNS: &str = "id, company_id, template_id, template_version, kind, data_source, \
     record_id, number, template_name, field_values, search_text, file_id, file_sha256, \
     file_size, page_count, logo_sha256, request_id, issued_by, issued_at";

fn unexpected(message: &str) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(std::io::Error::other(message.to_string())))
}

#[derive(sqlx::FromRow)]
struct IssuedRow {
    id: Uuid,
    company_id: Uuid,
    template_id: Uuid,
    template_version: i32,
    kind: String,
    data_source: Option<String>,
    record_id: Option<Uuid>,
    number: i64,
    template_name: String,
    field_values: Value,
    search_text: String,
    file_id: Uuid,
    file_sha256: Vec<u8>,
    file_size: i32,
    page_count: i16,
    logo_sha256: Option<Vec<u8>>,
    request_id: Uuid,
    issued_by: Uuid,
    issued_at: DateTime<Utc>,
}

impl TryFrom<IssuedRow> for IssuedForm {
    type Error = RepositoryError;

    fn try_from(row: IssuedRow) -> Result<Self, Self::Error> {
        Ok(IssuedForm {
            id: row.id,
            company_id: row.company_id,
            template_id: row.template_id,
            template_version: row.template_version,
            kind: TemplateKind::parse(&row.kind).ok_or_else(|| unexpected("issued kind"))?,
            data_source: row.data_source.as_deref().and_then(DataSource::parse),
            record_id: row.record_id,
            number: row.number,
            template_name: row.template_name,
            field_values: row.field_values,
            search_text: row.search_text,
            file_id: row.file_id,
            file_sha256: row.file_sha256,
            file_size: row.file_size.into(),
            page_count: row.page_count.into(),
            logo_sha256: row.logo_sha256,
            request_id: row.request_id,
            issued_by: row.issued_by,
            issued_at: row.issued_at,
        })
    }
}

fn like_pattern(search: &str) -> String {
    let escaped = normalize_for_search(search)
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub struct PgIssuedFormRepository {
    pool: PgPool,
    lock_timeout_ms: u64,
}

impl PgIssuedFormRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            lock_timeout_ms: 15_000,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_lock_timeout(mut self, milliseconds: u64) -> Self {
        self.lock_timeout_ms = milliseconds;
        self
    }
}

struct PgIssueSession {
    tx: Transaction<'static, Postgres>,
    company_id: Uuid,
    template_id: Uuid,
}

#[async_trait]
impl IssueSession for PgIssueSession {
    async fn lock_template(&mut self) -> Result<Option<LockedTemplate>, RepositoryError> {
        self.locked_template().await.map_err(contention)
    }

    async fn next_number(&mut self) -> Result<i64, RepositoryError> {
        self.counter().await.map_err(contention)
    }

    async fn insert(
        mut self: Box<Self>,
        form: &IssuedForm,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.store(form, action).await.map_err(contention)
    }
}

impl PgIssueSession {
    async fn locked_template(&mut self) -> Result<Option<LockedTemplate>, RepositoryError> {
        let row: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT name, archived_at FROM printable_forms.templates
             WHERE company_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(self.company_id)
        .bind(self.template_id)
        .fetch_optional(&mut *self.tx)
        .await?;
        let Some((name, archived_at)) = row else {
            return Ok(None);
        };
        let newest_published: Option<i32> = sqlx::query_scalar(
            "SELECT max(number) FROM printable_forms.template_versions
             WHERE company_id = $1 AND template_id = $2 AND status = 'published'",
        )
        .bind(self.company_id)
        .bind(self.template_id)
        .fetch_one(&mut *self.tx)
        .await?;
        Ok(Some(LockedTemplate {
            name,
            archived: archived_at.is_some(),
            newest_published,
        }))
    }

    async fn counter(&mut self) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO printable_forms.form_counters (company_id, template_id, last_number)
             VALUES ($1, $2, 1)
             ON CONFLICT (company_id, template_id)
             DO UPDATE SET last_number = printable_forms.form_counters.last_number + 1
             RETURNING last_number",
        )
        .bind(self.company_id)
        .bind(self.template_id)
        .fetch_one(&mut *self.tx)
        .await?)
    }

    async fn store(
        mut self: Box<Self>,
        form: &IssuedForm,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let inserted = sqlx::query(
            "INSERT INTO printable_forms.issued_forms
               (id, company_id, template_id, template_version, kind, data_source, record_id,
                number, template_name, field_values, search_text, file_id, file_sha256,
                file_size, page_count, request_id, issued_by, issued_at, logo_sha256)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                     $17, $18, $19)",
        )
        .bind(form.id)
        .bind(form.company_id)
        .bind(form.template_id)
        .bind(form.template_version)
        .bind(form.kind.as_str())
        .bind(form.data_source.map(DataSource::as_str))
        .bind(form.record_id)
        .bind(form.number)
        .bind(&form.template_name)
        .bind(&form.field_values)
        .bind(&form.search_text)
        .bind(form.file_id)
        .bind(&form.file_sha256)
        .bind(i32::try_from(form.file_size).map_err(|_| unexpected("file size"))?)
        .bind(i16::try_from(form.page_count).map_err(|_| unexpected("page count"))?)
        .bind(form.request_id)
        .bind(form.issued_by)
        .bind(form.issued_at)
        .bind(&form.logo_sha256)
        .execute(&mut *self.tx)
        .await;
        if let Err(sqlx::Error::Database(error)) = &inserted
            && error.constraint() == Some("issued_forms_request_key")
        {
            return Err(RepositoryError::Conflict(REQUEST_REPEATED.to_string()));
        }
        inserted?;
        outbox::enqueue(&mut self.tx, action, &[]).await?;
        self.tx.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl IssuedFormRepository for PgIssuedFormRepository {
    async fn find_by_request(
        &self,
        company_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<IssuedForm>, RepositoryError> {
        let row: Option<IssuedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM printable_forms.issued_forms
             WHERE company_id = $1 AND request_id = $2"
        )))
        .bind(company_id)
        .bind(request_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(IssuedForm::try_from).transpose()
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IssuedForm>, RepositoryError> {
        let row: Option<IssuedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM printable_forms.issued_forms WHERE company_id = $1 AND id = $2"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(IssuedForm::try_from).transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &IssuedFilter,
        page: &PageRequest,
    ) -> Result<Page<IssuedForm>, RepositoryError> {
        let search = filter.search.as_deref().map(like_pattern);
        let kind = filter.kind.map(TemplateKind::as_str);
        let filters = "WHERE company_id = $1
               AND ($2::uuid IS NULL OR template_id = $2)
               AND ($3::bigint IS NULL OR number = $3)
               AND ($4::text IS NULL OR kind = $4)
               AND ($5::text IS NULL OR search_text LIKE $5 ESCAPE '\\')
               AND ($6::date IS NULL
                    OR issued_at >= ($6::date::timestamp AT TIME ZONE 'America/Sao_Paulo'))
               AND ($7::date IS NULL
                    OR issued_at < (($7::date + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo'))
               AND ($8::uuid IS NULL OR issued_by = $8)";
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM printable_forms.issued_forms {filters}"
        )))
        .bind(company_id)
        .bind(filter.template_id)
        .bind(filter.number)
        .bind(kind)
        .bind(search.as_deref())
        .bind(filter.issued_from)
        .bind(filter.issued_to)
        .bind(filter.issued_by)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<IssuedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM printable_forms.issued_forms {filters}
             ORDER BY issued_at DESC, id DESC LIMIT $9 OFFSET $10"
        )))
        .bind(company_id)
        .bind(filter.template_id)
        .bind(filter.number)
        .bind(kind)
        .bind(search.as_deref())
        .bind(filter.issued_from)
        .bind(filter.issued_to)
        .bind(filter.issued_by)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(IssuedForm::try_from)
                .collect::<Result<Vec<_>, _>>()?,
            total,
        })
    }

    async fn begin_issue(
        &self,
        company_id: Uuid,
        template_id: Uuid,
    ) -> Result<Box<dyn IssueSession>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SET LOCAL lock_timeout = '{}ms'",
            self.lock_timeout_ms
        )))
        .execute(&mut *tx)
        .await?;
        sqlx::query("SET LOCAL statement_timeout = '20s'")
            .execute(&mut *tx)
            .await?;
        Ok(Box::new(PgIssueSession {
            tx,
            company_id,
            template_id,
        }))
    }

    async fn purge_company(
        &self,
        company_id: Uuid,
        entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<Option<PurgedCounts>, RepositoryError> {
        let mut tx = image_lock::begin(&self.pool, 5_000).await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        image_lock::exclusive(&mut tx, company_id).await?;
        sqlx::query(
            "SELECT set_config('printable_forms.purging_company', $1 || ':' || txid_current()::text, true)",
        )
        .bind(company_id.to_string())
        .execute(&mut *tx)
        .await?;
        let issued_forms =
            sqlx::query("DELETE FROM printable_forms.issued_forms WHERE company_id = $1")
                .bind(company_id)
                .execute(&mut *tx)
                .await?
                .rows_affected();
        for table in ["form_counters", "template_versions"] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM printable_forms.{table} WHERE company_id = $1"
            )))
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "UPDATE printable_forms.templates SET copied_from_id = NULL
             WHERE company_id = $1 AND copied_from_id IS NOT NULL",
        )
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
        let templates = sqlx::query("DELETE FROM printable_forms.templates WHERE company_id = $1")
            .bind(company_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        sqlx::query("DELETE FROM printable_forms.logos WHERE company_id = $1")
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Some(PurgedCounts {
            templates,
            issued_forms,
        }))
    }
}
