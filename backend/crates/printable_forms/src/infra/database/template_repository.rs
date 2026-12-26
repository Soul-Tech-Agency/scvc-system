use std::collections::{BTreeMap, HashMap};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::events::ActionPerformed;
use shared_kernel::text::normalize_for_search;
use shared_kernel::{Page, PageRequest, RepositoryError, contention, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::image_lock;
use crate::application::definition::json::{
    document_definition_json, is_newer_format, parse_accepted_definition,
};
use crate::application::repositories::template_repository::{
    DRAFT_CHANGED, MakeAction, NAME_TAKEN, NEWER_FORMAT, Publication, PublishedTemplate,
    Reactivation, ShownTemplate, StatusFilter, TemplateFilter, TemplateRepository, TemplateSummary,
    TemplateTexts, Written,
};
use crate::enterprise::entities::template::{
    DraftIdentity, Template, TemplateName, TemplateRecord, TemplateState, TemplateVersion,
    VersionStatus,
};
use crate::enterprise::value_objects::document_definition::{DataSource, DocumentDefinition};
use crate::enterprise::value_objects::template_kind::TemplateKind;

const PARTNER_BEYOND_NAME: &str = r#"$.**.key ? (@ starts with "partner." && @ != "partner.name")"#;

fn unexpected(message: &str) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(std::io::Error::other(message.to_string())))
}

fn conflict(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
}

fn mapped(error: sqlx::Error) -> RepositoryError {
    if let sqlx::Error::Database(database) = &error {
        match database.constraint() {
            Some("templates_name_key") => return conflict(NAME_TAKEN),
            Some("template_versions_draft_key" | "template_versions_pkey") => {
                return conflict(DRAFT_CHANGED);
            }
            _ => {}
        }
    }
    error.into()
}

fn like_pattern(search: &str) -> String {
    let escaped = normalize_for_search(search)
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

fn definition(value: &Value, designed_format: bool) -> Result<DocumentDefinition, RepositoryError> {
    if is_newer_format(value, designed_format) {
        return Err(conflict(NEWER_FORMAT));
    }
    parse_accepted_definition(value, designed_format)
        .map_err(|_| unexpected("stored definition unreadable"))
}

#[derive(sqlx::FromRow)]
struct TemplateRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    name: String,
    archived_at: Option<DateTime<Utc>>,
    copied_from_id: Option<Uuid>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

impl TemplateRow {
    fn into_template(self) -> Result<Template, RepositoryError> {
        Ok(Template::restore(TemplateRecord {
            id: self.id,
            company_id: self.company_id,
            kind: TemplateKind::parse(&self.kind).ok_or_else(|| unexpected("template kind"))?,
            name: TemplateName::new(&self.name).map_err(|_| unexpected("template name"))?,
            archived_at: self.archived_at,
            copied_from_id: self.copied_from_id,
            created_by: self.created_by,
            created_at: self.created_at,
        }))
    }
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    number: i32,
    status: String,
    definition: Value,
    layout_revision: Option<i32>,
    published_at: Option<DateTime<Utc>>,
    published_by: Option<Uuid>,
    row_version: i64,
    updated_at: DateTime<Utc>,
    updated_by: Uuid,
    edited_by_assistant: bool,
    definition_hash: String,
}

impl VersionRow {
    fn into_version(self, designed_format: bool) -> Result<TemplateVersion, RepositoryError> {
        Ok(TemplateVersion {
            number: self.number,
            status: if self.status == "published" {
                VersionStatus::Published
            } else {
                VersionStatus::Draft
            },
            definition: definition(&self.definition, designed_format)?,
            layout_revision: self.layout_revision,
            published_at: self.published_at,
            published_by: self.published_by,
            row_version: self.row_version,
            updated_at: self.updated_at,
            updated_by: self.updated_by,
            edited_by_assistant: self.edited_by_assistant,
            definition_hash: Some(self.definition_hash),
        })
    }
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: Uuid,
    name: String,
    kind: String,
    published_version: Option<i32>,
    published_data_source: Option<String>,
    draft_data_source: Option<String>,
    beyond_name: Option<bool>,
    has_draft: bool,
    archived: bool,
    issued_count: i64,
}

const VERSION_COLUMNS: &str = "number, status, definition, layout_revision, published_at, \
     published_by, row_version, updated_at, updated_by, edited_by_assistant, \
     encode(sha256(convert_to(definition::text, 'UTF8')), 'hex') AS definition_hash";

const SUMMARY_FROM: &str = "
  FROM printable_forms.templates t
  LEFT JOIN LATERAL (
    SELECT v.number, v.data_source, v.definition FROM printable_forms.template_versions v
    WHERE v.company_id = t.company_id AND v.template_id = t.id AND v.status = 'published'
    ORDER BY v.number DESC LIMIT 1
  ) p ON true
  LEFT JOIN printable_forms.template_versions d
    ON d.company_id = t.company_id AND d.template_id = t.id AND d.status = 'draft'
  WHERE t.company_id = $1
    AND ($2::text IS NULL
         OR ($2 = 'archived' AND t.archived_at IS NOT NULL)
         OR ($2 = 'published' AND t.archived_at IS NULL AND p.number IS NOT NULL)
         OR ($2 = 'draft' AND t.archived_at IS NULL AND p.number IS NULL))
    AND (NOT $3 OR (p.number IS NOT NULL AND t.archived_at IS NULL))
    AND ($4::text IS NULL OR t.kind = $4)
    AND ($5::text IS NULL OR p.data_source = $5)
    AND ($6::text IS NULL OR t.name_key LIKE $6 ESCAPE '\\')";

pub struct PgTemplateRepository {
    pool: PgPool,
    designed_format: bool,
    lock_timeout_ms: u64,
}

impl PgTemplateRepository {
    pub fn new(pool: PgPool, designed_format: bool) -> Self {
        Self {
            pool,
            designed_format,
            lock_timeout_ms: 5_000,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_lock_timeout(mut self, milliseconds: u64) -> Self {
        self.lock_timeout_ms = milliseconds;
        self
    }

    async fn template(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Template>, RepositoryError> {
        let row: Option<TemplateRow> = sqlx::query_as(
            "SELECT id, company_id, kind, name, archived_at, copied_from_id, created_by, created_at
             FROM printable_forms.templates WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(TemplateRow::into_template).transpose()
    }

    async fn lock(
        tx: &mut Transaction<'_, Postgres>,
        company_id: Uuid,
        template_id: Uuid,
    ) -> Result<(), RepositoryError> {
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM printable_forms.templates
             WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(company_id)
        .bind(template_id)
        .fetch_optional(&mut **tx)
        .await?;
        locked.map(|_| ()).ok_or_else(|| conflict("template"))
    }

    async fn locked(
        tx: &mut Transaction<'_, Postgres>,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Template>, RepositoryError> {
        let row: Option<TemplateRow> = sqlx::query_as(
            "SELECT id, company_id, kind, name, archived_at, copied_from_id, created_by, created_at
             FROM printable_forms.templates WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?;
        row.map(TemplateRow::into_template).transpose()
    }

    async fn insert_version(
        tx: &mut Transaction<'_, Postgres>,
        company_id: Uuid,
        template_id: Uuid,
        kind: TemplateKind,
        version: &TemplateVersion,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO printable_forms.template_versions
               (company_id, template_id, number, kind, status, definition, row_version,
                updated_at, updated_by, edited_by_assistant)
             VALUES ($1, $2, $3, $4, 'draft', $5, $6, $7, $8, $9)",
        )
        .bind(company_id)
        .bind(template_id)
        .bind(version.number)
        .bind(kind.as_str())
        .bind(document_definition_json(&version.definition))
        .bind(version.row_version)
        .bind(version.updated_at)
        .bind(version.updated_by)
        .bind(version.edited_by_assistant)
        .execute(&mut **tx)
        .await
        .map_err(mapped)?;
        Ok(())
    }
}

#[async_trait]
impl TemplateRepository for PgTemplateRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TemplateState>, RepositoryError> {
        match self.find_to_show(company_id, id).await? {
            Some(shown) if shown.draft_newer => Err(conflict(NEWER_FORMAT)),
            Some(shown) if shown.draft_unreadable => {
                Err(unexpected("stored definition unreadable"))
            }
            shown => Ok(shown.map(|shown| shown.state)),
        }
    }

    async fn find_to_issue(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PublishedTemplate>, RepositoryError> {
        let Some(template) = self.template(company_id, id).await? else {
            return Ok(None);
        };
        let published: Option<VersionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {VERSION_COLUMNS} FROM printable_forms.template_versions
             WHERE company_id = $1 AND template_id = $2 AND status = 'published'
             ORDER BY number DESC LIMIT 1"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(Some(PublishedTemplate {
            template,
            published: published
                .map(|row| row.into_version(self.designed_format))
                .transpose()?,
        }))
    }

    async fn find_to_show(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShownTemplate>, RepositoryError> {
        let Some(template) = self.template(company_id, id).await? else {
            return Ok(None);
        };
        let versions: Vec<VersionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {VERSION_COLUMNS} FROM printable_forms.template_versions
             WHERE company_id = $1 AND template_id = $2
               AND (status = 'draft' OR number = (
                 SELECT max(number) FROM printable_forms.template_versions
                 WHERE company_id = $1 AND template_id = $2 AND status = 'published'))"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let issued_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM printable_forms.issued_forms
             WHERE company_id = $1 AND template_id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        let mut published = None;
        let mut draft = None;
        let mut draft_unreadable = false;
        let mut draft_newer = false;
        for row in versions {
            let is_draft = row.status == "draft";
            match row.into_version(self.designed_format) {
                Ok(version) if is_draft => draft = Some(version),
                Ok(version) => published = Some(version),
                Err(error) if is_draft => {
                    tracing::warn!(%company_id, template_id = %id, "the stored draft can't be read");
                    draft_unreadable = true;
                    draft_newer =
                        matches!(error, RepositoryError::Conflict(what) if what == NEWER_FORMAT);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(Some(ShownTemplate {
            state: TemplateState {
                template,
                published,
                draft,
                issued_count,
            },
            draft_unreadable,
            draft_newer,
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TemplateFilter,
        page: &PageRequest,
    ) -> Result<Page<TemplateSummary>, RepositoryError> {
        let status = filter.status.map(|status| match status {
            StatusFilter::Draft => "draft",
            StatusFilter::Published => "published",
            StatusFilter::Archived => "archived",
        });
        let kind = filter.kind.map(TemplateKind::as_str);
        let source = filter.data_source.map(DataSource::as_str);
        let search = filter.search.as_deref().map(like_pattern);
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) {SUMMARY_FROM}"
        )))
        .bind(company_id)
        .bind(status)
        .bind(filter.usable_only)
        .bind(kind)
        .bind(source)
        .bind(search.as_deref())
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.id, t.name, t.kind, p.number AS published_version,
                    p.data_source AS published_data_source, d.data_source AS draft_data_source,
                    jsonb_path_exists(p.definition, '{PARTNER_BEYOND_NAME}') AS beyond_name,
                    d.number IS NOT NULL AS has_draft, t.archived_at IS NOT NULL AS archived,
                    (SELECT count(*) FROM printable_forms.issued_forms i
                     WHERE i.company_id = t.company_id AND i.template_id = t.id) AS issued_count
             {SUMMARY_FROM}
             ORDER BY t.name_key, t.id
             LIMIT $7 OFFSET $8"
        )))
        .bind(company_id)
        .bind(status)
        .bind(filter.usable_only)
        .bind(kind)
        .bind(source)
        .bind(search.as_deref())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = rows
            .into_iter()
            .map(|row| {
                let published_data_source = row
                    .published_data_source
                    .as_deref()
                    .and_then(DataSource::parse);
                Ok(TemplateSummary {
                    id: row.id,
                    name: row.name,
                    kind: TemplateKind::parse(&row.kind)
                        .ok_or_else(|| unexpected("template kind"))?,
                    data_source: published_data_source
                        .or_else(|| row.draft_data_source.as_deref().and_then(DataSource::parse)),
                    published_data_source,
                    prints_partner_beyond_name: row.beyond_name.unwrap_or(false),
                    published_version: row.published_version,
                    has_draft: row.has_draft,
                    archived: row.archived,
                    issued_count: row.issued_count,
                })
            })
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        Ok(Page { items, total })
    }

    async fn find_published(
        &self,
        company_id: Uuid,
        id: Uuid,
        number: i32,
    ) -> Result<Option<TemplateVersion>, RepositoryError> {
        let row: Option<VersionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {VERSION_COLUMNS} FROM printable_forms.template_versions
             WHERE company_id = $1 AND template_id = $2 AND number = $3 AND status = 'published'"
        )))
        .bind(company_id)
        .bind(id)
        .bind(number)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_version(self.designed_format))
            .transpose()
    }

    async fn published_definitions(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<DocumentDefinition>, RepositoryError> {
        let values: Vec<Value> = sqlx::query_scalar(
            "SELECT definition FROM printable_forms.template_versions
             WHERE company_id = $1 AND template_id = $2 AND status = 'published'
             ORDER BY number",
        )
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        values
            .iter()
            .map(|value| definition(value, self.designed_format))
            .collect()
    }

    async fn texts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TemplateTexts>, RepositoryError> {
        let rows: Vec<(Uuid, String, Value)> = sqlx::query_as(
            "SELECT t.id, t.name, v.definition
             FROM printable_forms.templates t
             JOIN printable_forms.template_versions v
               ON v.company_id = t.company_id AND v.template_id = t.id
             WHERE t.company_id = $1 AND t.id = ANY($2) AND t.kind = 'document'
               AND (v.status = 'draft' OR v.number = (
                 SELECT max(p.number) FROM printable_forms.template_versions p
                 WHERE p.company_id = t.company_id AND p.template_id = t.id
                   AND p.status = 'published'))",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let mut found: BTreeMap<Uuid, Option<TemplateTexts>> = BTreeMap::new();
        for (id, name, value) in rows {
            let read = definition(&value, self.designed_format).ok();
            let template = found.entry(id).or_insert_with(|| {
                Some(TemplateTexts {
                    id,
                    name,
                    definitions: Vec::new(),
                    image_names: Vec::new(),
                })
            });
            match (template.as_mut(), read) {
                (Some(template), Some(read)) => template.definitions.push(read),
                _ => *template = None,
            }
        }
        let used: Vec<Uuid> = found
            .values()
            .flatten()
            .flat_map(|template| &template.definitions)
            .flat_map(|definition| definition.image_ids())
            .map(|(_, id, _)| id)
            .collect();
        let names: HashMap<Uuid, Option<String>> = sqlx::query_as(
            "SELECT id, name FROM printable_forms.logos WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(&used)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect();
        Ok(found
            .into_values()
            .flatten()
            .filter_map(|template| {
                let image_names = template
                    .definitions
                    .iter()
                    .flat_map(|definition| definition.image_ids())
                    .map(|(_, id, _)| names.get(&id).cloned().flatten())
                    .collect::<Option<Vec<_>>>()?;
                Some(TemplateTexts {
                    image_names,
                    ..template
                })
            })
            .collect())
    }

    async fn documents_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM printable_forms.templates
             WHERE company_id = $1 AND id = ANY($2) AND kind = 'document'
             ORDER BY id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn active_name_holder(
        &self,
        company_id: Uuid,
        name_key: &str,
        except: Option<Uuid>,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM printable_forms.templates
             WHERE company_id = $1 AND name_key = $2 AND archived_at IS NULL
               AND ($3::uuid IS NULL OR id <> $3)
             LIMIT 1",
        )
        .bind(company_id)
        .bind(name_key)
        .bind(except)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn create(
        &self,
        template: &Template,
        draft: &TemplateVersion,
        action: &ActionPerformed,
    ) -> Result<Written, RepositoryError> {
        let mut tx = image_lock::begin(&self.pool, self.lock_timeout_ms).await?;
        let refused =
            image_lock::refused(&mut tx, template.company_id(), &draft.definition).await?;
        if !refused.is_empty() {
            return Ok(Written::ImagesRefused(refused));
        }
        sqlx::query(
            "INSERT INTO printable_forms.templates
               (id, company_id, kind, name, name_key, archived_at, copied_from_id, created_by,
                created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(template.id())
        .bind(template.company_id())
        .bind(template.kind().as_str())
        .bind(template.name().as_str())
        .bind(template.name().key())
        .bind(template.archived_at())
        .bind(template.copied_from_id())
        .bind(template.created_by())
        .bind(template.created_at())
        .execute(&mut *tx)
        .await
        .map_err(|error| contention(mapped(error)))?;
        Self::insert_version(
            &mut tx,
            template.company_id(),
            template.id(),
            template.kind(),
            draft,
        )
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Written::Saved)
    }

    async fn rename(
        &self,
        company_id: Uuid,
        id: Uuid,
        name: &TemplateName,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Template>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let Some(before) = Self::locked(&mut tx, company_id, id).await? else {
            return Ok(None);
        };
        let mut after = before.clone();
        after.rename(name.clone());
        sqlx::query(
            "UPDATE printable_forms.templates SET name = $3, name_key = $4
             WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .bind(name.as_str())
        .bind(name.key())
        .execute(&mut *tx)
        .await
        .map_err(mapped)?;
        outbox::enqueue(&mut tx, &make_action(&before, &after), &[]).await?;
        tx.commit().await?;
        Ok(Some(after))
    }

    async fn archive(
        &self,
        company_id: Uuid,
        id: Uuid,
        at: DateTime<Utc>,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Template>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let Some(before) = Self::locked(&mut tx, company_id, id).await? else {
            return Ok(None);
        };
        if before.is_archived() {
            return Ok(Some(before));
        }
        let mut after = before.clone();
        after.archive(at);
        sqlx::query(
            "UPDATE printable_forms.templates SET archived_at = $3
             WHERE company_id = $1 AND id = $2 AND archived_at IS NULL",
        )
        .bind(company_id)
        .bind(id)
        .bind(at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &make_action(&before, &after), &[]).await?;
        tx.commit().await?;
        Ok(Some(after))
    }

    async fn reactivate(
        &self,
        company_id: Uuid,
        id: Uuid,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Reactivation>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let Some(before) = Self::locked(&mut tx, company_id, id).await? else {
            return Ok(None);
        };
        if !before.is_archived() {
            return Ok(Some(Reactivation::AlreadyActive(before)));
        }
        let holder: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM printable_forms.templates
             WHERE company_id = $1 AND name_key = $2 AND archived_at IS NULL AND id <> $3
             LIMIT 1",
        )
        .bind(company_id)
        .bind(before.name().key())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(holder) = holder {
            return Ok(Some(Reactivation::NameTaken(holder)));
        }
        let mut after = before.clone();
        after.reactivate();
        sqlx::query(
            "UPDATE printable_forms.templates SET archived_at = NULL
             WHERE company_id = $1 AND id = $2 AND archived_at IS NOT NULL",
        )
        .bind(company_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(mapped)?;
        outbox::enqueue(&mut tx, &make_action(&before, &after), &[]).await?;
        tx.commit().await?;
        Ok(Some(Reactivation::Reactivated(after)))
    }

    async fn save_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        expected_row_version: i64,
    ) -> Result<Written, RepositoryError> {
        let mut tx = image_lock::begin(&self.pool, self.lock_timeout_ms).await?;
        let refused = image_lock::refused(&mut tx, company_id, &draft.definition).await?;
        if !refused.is_empty() {
            return Ok(Written::ImagesRefused(refused));
        }
        let updated = sqlx::query(
            "UPDATE printable_forms.template_versions
             SET definition = $4, row_version = row_version + 1, updated_at = $5, updated_by = $6
             WHERE company_id = $1 AND template_id = $2 AND number = $3 AND status = 'draft'
               AND row_version = $7",
        )
        .bind(company_id)
        .bind(template_id)
        .bind(draft.number)
        .bind(document_definition_json(&draft.definition))
        .bind(draft.updated_at)
        .bind(draft.updated_by)
        .bind(expected_row_version)
        .execute(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?;
        if updated.rows_affected() == 0 {
            return Err(conflict(DRAFT_CHANGED));
        }
        tx.commit().await?;
        Ok(Written::Saved)
    }

    async fn edit_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        expected: &DraftIdentity,
        action: &ActionPerformed,
    ) -> Result<Written, RepositoryError> {
        let mut tx = image_lock::begin(&self.pool, self.lock_timeout_ms).await?;
        let refused = image_lock::refused(&mut tx, company_id, &draft.definition).await?;
        if !refused.is_empty() {
            return Ok(Written::ImagesRefused(refused));
        }
        let updated = sqlx::query(
            "UPDATE printable_forms.template_versions
             SET definition = $4, row_version = row_version + 1, updated_at = $5, updated_by = $6,
                 edited_by_assistant = true
             WHERE company_id = $1 AND template_id = $2 AND number = $3 AND status = 'draft'
               AND row_version = $7
               AND encode(sha256(convert_to(definition::text, 'UTF8')), 'hex') = $8",
        )
        .bind(company_id)
        .bind(template_id)
        .bind(expected.number)
        .bind(document_definition_json(&draft.definition))
        .bind(draft.updated_at)
        .bind(draft.updated_by)
        .bind(expected.row_version)
        .bind(&expected.definition_hash)
        .execute(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?;
        if updated.rows_affected() == 0 {
            return Err(conflict(DRAFT_CHANGED));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Written::Saved)
    }

    async fn start_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        Self::lock(&mut tx, company_id, template_id).await?;
        let kind: String = sqlx::query_scalar(
            "SELECT kind FROM printable_forms.templates WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        let kind = TemplateKind::parse(&kind).ok_or_else(|| unexpected("template kind"))?;
        Self::insert_version(&mut tx, company_id, template_id, kind, draft).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn discard_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        number: i32,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query(
            "DELETE FROM printable_forms.template_versions
             WHERE company_id = $1 AND template_id = $2 AND number = $3 AND status = 'draft'",
        )
        .bind(company_id)
        .bind(template_id)
        .bind(number)
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() == 0 {
            return Err(conflict(DRAFT_CHANGED));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn publish(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        publication: &Publication,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        Self::lock(&mut tx, company_id, template_id).await?;
        let updated = sqlx::query(
            "UPDATE printable_forms.template_versions
             SET status = 'published', layout_revision = $5, published_at = $6, published_by = $7
             WHERE company_id = $1 AND template_id = $2 AND number = $3 AND status = 'draft'
               AND row_version = $4
               AND encode(sha256(convert_to(definition::text, 'UTF8')), 'hex') = $8",
        )
        .bind(company_id)
        .bind(template_id)
        .bind(publication.number)
        .bind(publication.expected_row_version)
        .bind(publication.layout_revision)
        .bind(publication.published_at)
        .bind(publication.published_by)
        .bind(publication.expected_hash.as_deref())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict(DRAFT_CHANGED));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn delete(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        Self::lock(&mut tx, company_id, template_id).await?;
        let used: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM printable_forms.template_versions
                            WHERE company_id = $1 AND template_id = $2 AND status = 'published')
                 OR EXISTS (SELECT 1 FROM printable_forms.issued_forms
                            WHERE company_id = $1 AND template_id = $2)",
        )
        .bind(company_id)
        .bind(template_id)
        .fetch_one(&mut *tx)
        .await?;
        if used {
            return Ok(false);
        }
        sqlx::query(
            "DELETE FROM printable_forms.template_versions WHERE company_id = $1 AND template_id = $2",
        )
        .bind(company_id)
        .bind(template_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM printable_forms.templates WHERE company_id = $1 AND id = $2")
            .bind(company_id)
            .bind(template_id)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
