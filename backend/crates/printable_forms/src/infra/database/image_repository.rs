use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::print_image::{ImagePurpose, PrintFormat};
use shared_kernel::{Page, PageRequest, RepositoryError, contention, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::image_lock;
use crate::application::repositories::image_repository::{
    Added, Deletion, ImageRepository, MakeDeletion,
};
use crate::enterprise::entities::template_image::{ImageName, MAX_IMAGES, TemplateImage};

pub struct PgImageRepository {
    pool: PgPool,
    lock_timeout_ms: u64,
    delete_timeout_ms: u64,
}

fn int(value: impl TryInto<i32>) -> Result<i32, RepositoryError> {
    value
        .try_into()
        .map_err(|_| RepositoryError::Unexpected("a number of an image is too large".into()))
}

impl PgImageRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            lock_timeout_ms: 5_000,
            delete_timeout_ms: 2_000,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_lock_timeout(mut self, milliseconds: u64) -> Self {
        self.lock_timeout_ms = milliseconds;
        self.delete_timeout_ms = milliseconds;
        self
    }

    /// Holds the lock of the company's images until the transaction ends.
    async fn locked(
        &self,
        company_id: Uuid,
        lock_timeout_ms: u64,
    ) -> Result<Transaction<'static, Postgres>, RepositoryError> {
        let mut tx = image_lock::begin(&self.pool, lock_timeout_ms).await?;
        image_lock::exclusive(&mut tx, company_id).await?;
        Ok(tx)
    }
}

#[derive(sqlx::FromRow)]
struct ImageRow {
    id: Uuid,
    company_id: Uuid,
    file_id: Uuid,
    name: String,
    purpose: String,
    media_type: String,
    width_px: i32,
    height_px: i32,
    size_bytes: i32,
    sha256: Vec<u8>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
}

const COLUMNS: &str = "id, company_id, file_id, name, purpose, media_type, width_px, height_px,
    size_bytes, sha256, uploaded_by, uploaded_at";

fn unreadable() -> RepositoryError {
    RepositoryError::Unexpected("a stored image is unreadable".into())
}

impl TryFrom<ImageRow> for TemplateImage {
    type Error = RepositoryError;

    fn try_from(row: ImageRow) -> Result<Self, RepositoryError> {
        let format = [PrintFormat::Png, PrintFormat::Jpeg]
            .into_iter()
            .find(|format| format.mime() == row.media_type);
        Ok(Self {
            id: row.id,
            company_id: row.company_id,
            file_id: row.file_id,
            name: ImageName::new(&row.name).map_err(|_| unreadable())?,
            purpose: ImagePurpose::parse(&row.purpose).ok_or_else(unreadable)?,
            format: format.ok_or_else(unreadable)?,
            width_px: row.width_px.try_into().map_err(|_| unreadable())?,
            height_px: row.height_px.try_into().map_err(|_| unreadable())?,
            size_bytes: row.size_bytes.try_into().map_err(|_| unreadable())?,
            sha256: row.sha256,
            uploaded_by: row.uploaded_by,
            uploaded_at: row.uploaded_at,
        })
    }
}

async fn find<'e>(
    db: impl sqlx::PgExecutor<'e>,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<TemplateImage>, RepositoryError> {
    let row: Option<ImageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM printable_forms.logos WHERE company_id = $1 AND id = $2"
    )))
    .bind(company_id)
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.map(TemplateImage::try_from).transpose()
}

async fn count<'e>(
    db: impl sqlx::PgExecutor<'e>,
    company_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM printable_forms.logos WHERE company_id = $1")
            .bind(company_id)
            .fetch_one(db)
            .await?,
    )
}

#[async_trait]
impl ImageRepository for PgImageRepository {
    async fn count(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        count(&self.pool, company_id).await
    }

    async fn is_saved(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        let mut tx = self.locked(company_id, self.lock_timeout_ms).await?;
        let saved = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM printable_forms.logos WHERE company_id = $1 AND id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(saved)
    }

    async fn add(
        &self,
        image: &TemplateImage,
        action: &ActionPerformed,
    ) -> Result<Added, RepositoryError> {
        let mut tx = self.locked(image.company_id, self.lock_timeout_ms).await?;
        let same: Option<(Uuid, Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, file_id, uploaded_by, uploaded_at FROM printable_forms.logos
             WHERE company_id = $1 AND sha256 = $2 AND purpose = $3 AND name = $4
             ORDER BY uploaded_at, id LIMIT 1",
        )
        .bind(image.company_id)
        .bind(&image.sha256)
        .bind(image.purpose.as_str())
        .bind(image.name.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((id, file_id, uploaded_by, uploaded_at)) = same {
            return Ok(Added::Same(TemplateImage {
                id,
                file_id,
                uploaded_by,
                uploaded_at,
                ..image.clone()
            }));
        }
        if count(&mut *tx, image.company_id).await? >= MAX_IMAGES {
            return Ok(Added::Full);
        }
        sqlx::query(
            "INSERT INTO printable_forms.logos
               (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
                uploaded_by, uploaded_at, name, purpose)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(image.id)
        .bind(image.company_id)
        .bind(image.file_id)
        .bind(image.format.mime())
        .bind(int(image.width_px)?)
        .bind(int(image.height_px)?)
        .bind(int(image.size_bytes)?)
        .bind(&image.sha256)
        .bind(image.uploaded_by)
        .bind(image.uploaded_at)
        .bind(image.name.as_str())
        .bind(image.purpose.as_str())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Added::Saved)
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TemplateImage>, RepositoryError> {
        find(&self.pool, company_id, id).await
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TemplateImage>, RepositoryError> {
        let rows: Vec<ImageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM printable_forms.logos
             WHERE company_id = $1 AND id = ANY($2) AND purpose IS NOT NULL"
        )))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(TemplateImage::try_from).collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        purpose: Option<ImagePurpose>,
        page: &PageRequest,
    ) -> Result<Page<TemplateImage>, RepositoryError> {
        let filters = "WHERE company_id = $1 AND ($2::text IS NULL OR purpose = $2)";
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM printable_forms.logos {filters}"
        )))
        .bind(company_id)
        .bind(purpose.map(ImagePurpose::as_str))
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<ImageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM printable_forms.logos {filters}
             ORDER BY uploaded_at DESC, id DESC LIMIT $3 OFFSET $4"
        )))
        .bind(company_id)
        .bind(purpose.map(ImagePurpose::as_str))
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(TemplateImage::try_from)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn delete(
        &self,
        company_id: Uuid,
        id: Uuid,
        make: MakeDeletion<'_>,
    ) -> Result<Deletion, RepositoryError> {
        let mut tx = self.locked(company_id, self.delete_timeout_ms).await?;
        let Some(image) = find(&mut *tx, company_id, id).await? else {
            return Ok(Deletion::NotFound);
        };
        let in_use: bool = sqlx::query_scalar("SELECT printable_forms.image_in_use($1, $2)")
            .bind(company_id)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if in_use {
            return Ok(Deletion::InUse);
        }
        sqlx::query(
            "SELECT set_config('printable_forms.deleting_logo',
                               $1::text || ':' || $2::text || ':' || txid_current()::text, true)",
        )
        .bind(company_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM printable_forms.logos WHERE company_id = $1 AND id = $2")
            .bind(company_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| contention(error.into()))?;
        let (action, event) = make(&image);
        outbox::enqueue(&mut tx, &action, &[event]).await?;
        tx.commit().await?;
        Ok(Deletion::Deleted)
    }
}
