use shared_kernel::print_image::ImagePurpose;
use shared_kernel::{PathMessage, RepositoryError, contention};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::enterprise::services::document_validation::{LibraryImage, refused_images};
use crate::enterprise::value_objects::document_definition::DocumentDefinition;

/// The protocol of the company's images (ADR 0035 A3.5): every transaction is READ COMMITTED and
/// takes the lock in a statement of its own, so the next one sees what was committed in the wait.
pub(super) async fn begin(
    pool: &PgPool,
    lock_timeout_ms: u64,
) -> Result<Transaction<'static, Postgres>, RepositoryError> {
    let mut tx = pool
        .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
        .await?;
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(format!("{lock_timeout_ms}ms"))
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Taken by whoever adds or deletes images.
pub(super) async fn exclusive(
    tx: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(
           hashtextextended('printable_forms.logos:' || $1::text, 0))",
    )
    .bind(company_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| contention(error.into()))?;
    Ok(())
}

/// Checks the images of a definition about to be stored and holds them until the commit: none can
/// be deleted meanwhile. Comes before any other lock of the transaction.
pub(super) async fn refused(
    tx: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    definition: &DocumentDefinition,
) -> Result<Vec<PathMessage>, RepositoryError> {
    let ids: Vec<Uuid> = definition
        .image_ids()
        .into_iter()
        .map(|(_, id, _)| id)
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query(
        "SELECT pg_advisory_xact_lock_shared(
           hashtextextended('printable_forms.logos:' || $1::text, 0))",
    )
    .bind(company_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| contention(error.into()))?;
    let rows: Vec<(Uuid, String, i32)> = sqlx::query_as(
        "SELECT id, purpose, size_bytes FROM printable_forms.logos
         WHERE company_id = $1 AND id = ANY($2) AND purpose IS NOT NULL",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?;
    let images = rows
        .into_iter()
        .filter_map(|(id, purpose, size_bytes)| {
            let image = LibraryImage {
                purpose: ImagePurpose::parse(&purpose)?,
                size_bytes: usize::try_from(size_bytes).ok()?,
            };
            Some((id, image))
        })
        .collect();
    Ok(refused_images(definition, &images))
}
