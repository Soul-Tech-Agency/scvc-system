use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::discount_alias_repository::DiscountAliasRow;
use super::scale_repository::ensure_manual;
use super::{corrupt, foreign_key_conflict};
use crate::application::repositories::traits::manual_discount_kind_repository::{
    ApplyKind, AuditRemoval, BuildKind, KindRemoval, KindUpdate, KindWrite,
    ManualDiscountKindFilter, ManualDiscountKindRepository, ManualDiscountKindView,
};
use crate::enterprise::entities::discount_alias::{DiscountAlias, DiscountAliasRecord};

const KIND_FKEY: &str = "ticket_discounts_alias_id_fkey";

macro_rules! select_kinds {
    () => {
        "SELECT k.id, k.company_id, k.scale_id, k.external_id, k.name, k.moisture, k.unit,
                k.created_at,
                EXISTS (SELECT 1 FROM weighing.ticket_discounts d WHERE d.alias_id = k.id)
                  AS in_use
         FROM weighing.discount_aliases k
         JOIN weighing.scales s ON s.id = k.scale_id AND s.company_id = $1 AND s.kind = 'manual'
         WHERE k.company_id = $1"
    };
}

macro_rules! filter_kinds {
    () => {
        " AND ($2::boolean IS NULL OR k.moisture = $2)
          AND ($3::text IS NULL OR k.normalized_name LIKE '%' || $3 || '%')"
    };
}

#[derive(sqlx::FromRow)]
struct KindRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    moisture: bool,
    unit: Option<String>,
    created_at: DateTime<Utc>,
    in_use: bool,
}

impl KindRow {
    fn into_view(self) -> Result<ManualDiscountKindView, RepositoryError> {
        Ok(ManualDiscountKindView {
            kind: DiscountAlias::restore(DiscountAliasRecord {
                id: self.id,
                company_id: self.company_id,
                scale_id: self.scale_id,
                external_id: self.external_id,
                name: self.name,
                moisture: self.moisture,
                unit: self.unit,
                created_at: self.created_at,
            })
            .map_err(corrupt)?,
            in_use: self.in_use,
        })
    }
}

async fn hold_manual_scale(
    conn: &mut PgConnection,
    company_id: Uuid,
    scale_id: Uuid,
) -> Result<(), RepositoryError> {
    let held: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM weighing.scales
         WHERE id = $1 AND company_id = $2 AND kind = 'manual'
         FOR NO KEY UPDATE",
    )
    .bind(scale_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    held.map(|_| ())
        .ok_or_else(|| RepositoryError::Conflict("weighing.scales".to_string()))
}

async fn name_taken(
    conn: &mut PgConnection,
    kind: &DiscountAlias,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM weighing.discount_aliases
           WHERE company_id = $1 AND scale_id = $2 AND normalized_name = $3 AND id <> $4
         )",
    )
    .bind(kind.company_id())
    .bind(kind.scale_id())
    .bind(kind.normalized_name().as_str())
    .bind(kind.id())
    .fetch_one(&mut *conn)
    .await?)
}

async fn hold_company_manual_scale(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Option<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM weighing.scales
         WHERE company_id = $1 AND kind = 'manual'
         FOR NO KEY UPDATE",
    )
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?)
}

async fn lock_kind(
    conn: &mut PgConnection,
    company_id: Uuid,
    scale_id: Uuid,
    id: Uuid,
) -> Result<Option<DiscountAlias>, RepositoryError> {
    sqlx::query_as::<_, DiscountAliasRow>(
        "SELECT id, company_id, scale_id, external_id, name, moisture, unit, created_at
         FROM weighing.discount_aliases
         WHERE id = $1 AND company_id = $2 AND scale_id = $3
         FOR UPDATE",
    )
    .bind(id)
    .bind(company_id)
    .bind(scale_id)
    .fetch_optional(&mut *conn)
    .await?
    .map(DiscountAliasRow::into_alias)
    .transpose()
}

pub struct PgManualDiscountKindRepository {
    pool: PgPool,
}

impl PgManualDiscountKindRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ManualDiscountKindRepository for PgManualDiscountKindRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ManualDiscountKindView>, RepositoryError> {
        sqlx::query_as::<_, KindRow>(concat!(select_kinds!(), " AND k.id = $2"))
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(KindRow::into_view)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ManualDiscountKindFilter,
        page: &PageRequest,
    ) -> Result<Page<ManualDiscountKindView>, RepositoryError> {
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, KindRow>(concat!(
            select_kinds!(),
            filter_kinds!(),
            " ORDER BY k.normalized_name, k.id LIMIT $4 OFFSET $5"
        ))
        .bind(company_id)
        .bind(filter.moisture)
        .bind(search)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(KindRow::into_view)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM weighing.discount_aliases k
             JOIN weighing.scales s
               ON s.id = k.scale_id AND s.company_id = $1 AND s.kind = 'manual'
             WHERE k.company_id = $1",
            filter_kinds!()
        ))
        .bind(company_id)
        .bind(filter.moisture)
        .bind(search)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn register(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        build: &BuildKind<'_>,
    ) -> Result<KindWrite, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let scale = ensure_manual(&mut tx, company_id, user_id).await?;
        hold_manual_scale(&mut tx, company_id, scale.id()).await?;
        let (kind, action) = build(&scale).map_err(corrupt)?;
        if name_taken(&mut tx, &kind).await? {
            return Ok(KindWrite::NameInUse);
        }
        sqlx::query(
            "INSERT INTO weighing.discount_aliases
               (id, company_id, scale_id, external_id, name, normalized_name, moisture, unit,
                created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(kind.id())
        .bind(kind.company_id())
        .bind(kind.scale_id())
        .bind(kind.external_id())
        .bind(kind.name())
        .bind(kind.normalized_name().as_str())
        .bind(kind.moisture())
        .bind(kind.unit())
        .bind(kind.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(KindWrite::Saved(kind))
    }

    async fn update(
        &self,
        company_id: Uuid,
        id: Uuid,
        apply: &ApplyKind<'_>,
    ) -> Result<KindUpdate, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let Some(scale_id) = hold_company_manual_scale(&mut tx, company_id).await? else {
            return Ok(KindUpdate::NotFound);
        };
        let Some(current) = lock_kind(&mut tx, company_id, scale_id, id).await? else {
            return Ok(KindUpdate::NotFound);
        };
        let Some((kind, action)) = apply(&current).map_err(corrupt)? else {
            return Ok(KindUpdate::Unchanged(current));
        };
        if name_taken(&mut tx, &kind).await? {
            return Ok(KindUpdate::NameInUse);
        }
        sqlx::query(
            "UPDATE weighing.discount_aliases
             SET name = $4, normalized_name = $5, moisture = $6, unit = $7
             WHERE id = $1 AND company_id = $2 AND scale_id = $3",
        )
        .bind(kind.id())
        .bind(kind.company_id())
        .bind(kind.scale_id())
        .bind(kind.name())
        .bind(kind.normalized_name().as_str())
        .bind(kind.moisture())
        .bind(kind.unit())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(KindUpdate::Saved(kind))
    }

    async fn remove(
        &self,
        company_id: Uuid,
        id: Uuid,
        audit: &AuditRemoval<'_>,
    ) -> Result<KindRemoval, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let Some(scale_id) = hold_company_manual_scale(&mut tx, company_id).await? else {
            return Ok(KindRemoval::NotFound);
        };
        let Some(kind) = lock_kind(&mut tx, company_id, scale_id, id).await? else {
            return Ok(KindRemoval::NotFound);
        };
        let in_use: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM weighing.ticket_discounts WHERE alias_id = $1)",
        )
        .bind(kind.id())
        .fetch_one(&mut *tx)
        .await?;
        if in_use {
            return Ok(KindRemoval::InUse);
        }
        let deleted = sqlx::query(
            "DELETE FROM weighing.discount_aliases
             WHERE id = $1 AND company_id = $2 AND scale_id = $3",
        )
        .bind(kind.id())
        .bind(kind.company_id())
        .bind(kind.scale_id())
        .execute(&mut *tx)
        .await
        .map_err(|error| foreign_key_conflict(error.into()));
        match deleted {
            Err(RepositoryError::Conflict(constraint)) if constraint == KIND_FKEY => {
                return Ok(KindRemoval::InUse);
            }
            Err(error) => return Err(error),
            Ok(_) => {}
        }
        outbox::enqueue(&mut tx, &audit(&kind), &[]).await?;
        tx.commit().await?;
        Ok(KindRemoval::Removed(kind))
    }
}
