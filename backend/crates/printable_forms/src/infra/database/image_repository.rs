use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, contention, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::application::repositories::image_repository::{Added, ImageRepository};
use crate::enterprise::entities::template_image::{MAX_IMAGES, TemplateImage};

pub struct PgImageRepository {
    pool: PgPool,
    lock_timeout_ms: u64,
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
        }
    }

    #[cfg(test)]
    pub(crate) fn with_lock_timeout(mut self, milliseconds: u64) -> Self {
        self.lock_timeout_ms = milliseconds;
        self
    }

    /// A transaction that holds the lock of the company's images (ADR 0035 A3.5). It is READ
    /// COMMITTED, so the statements after the lock see what was committed during the wait.
    async fn locked(
        &self,
        company_id: Uuid,
    ) -> Result<Transaction<'static, Postgres>, RepositoryError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        sqlx::query("SELECT set_config('lock_timeout', $1, true)")
            .bind(format!("{}ms", self.lock_timeout_ms))
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(
               hashtextextended('printable_forms.logos:' || $1::text, 0))",
        )
        .bind(company_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?;
        Ok(tx)
    }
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
        let mut tx = self.locked(company_id).await?;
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
        let mut tx = self.locked(image.company_id).await?;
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
}
