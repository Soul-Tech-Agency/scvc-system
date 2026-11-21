use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{Outcome, Refusal, ScaleRepository};
use crate::enterprise::entities::Scale;

#[derive(FromRow)]
struct ScaleRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    responsible_user_id: Uuid,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl ScaleRow {
    fn into_scale(self) -> Result<Scale, RepositoryError> {
        Scale::restore(
            self.id,
            self.company_id,
            &self.name,
            self.responsible_user_id,
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

macro_rules! columns {
    () => {
        "SELECT id, company_id, name, responsible_user_id, created_at, deleted_at FROM weighing.scales "
    };
}

const FIND: &str = concat!(
    columns!(),
    "WHERE company_id = $1 AND id = $2 AND ($3 OR deleted_at IS NULL)"
);

const LIST: &str = concat!(
    columns!(),
    "WHERE company_id = $1 AND deleted_at IS NULL ORDER BY name, id LIMIT $2 OFFSET $3"
);

const COUNT: &str =
    "SELECT count(*) FROM weighing.scales WHERE company_id = $1 AND deleted_at IS NULL";

const INSERT: &str = "
INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6)";

const UPDATE: &str = "
UPDATE weighing.scales SET name = $3, responsible_user_id = $4, deleted_at = $5
WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL";

const LOCK: &str = "SELECT id FROM weighing.scales WHERE id = $1 AND company_id = $2 FOR UPDATE";

const HAS_TICKETS: &str =
    "SELECT EXISTS (SELECT 1 FROM weighing.tickets WHERE company_id = $2 AND scale_id = $1)";

const DELETE_PARTICIPANT_ALIASES: &str =
    "DELETE FROM weighing.participant_aliases WHERE company_id = $2 AND scale_id = $1";

const DELETE_PRODUCT_ALIASES: &str =
    "DELETE FROM weighing.product_aliases WHERE company_id = $2 AND scale_id = $1";

const DELETE_DISCOUNT_ALIASES: &str =
    "DELETE FROM weighing.discount_aliases WHERE company_id = $2 AND scale_id = $1";

const DELETE: &str = "DELETE FROM weighing.scales WHERE id = $1 AND company_id = $2";

const NAME_KEY: &str = "scales_company_name_key";

fn name_in_use(error: RepositoryError) -> Result<Outcome<()>, RepositoryError> {
    match error {
        RepositoryError::Conflict(name) if name == NAME_KEY => {
            Ok(Outcome::Refused(Refusal::ScaleNameInUse))
        }
        other => Err(other),
    }
}

pub(crate) struct PgScaleRepository {
    pool: PgPool,
}

impl PgScaleRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
        include_removed: bool,
    ) -> Result<Option<Scale>, RepositoryError> {
        sqlx::query_as::<_, ScaleRow>(FIND)
            .bind(company_id)
            .bind(id)
            .bind(include_removed)
            .fetch_optional(&self.pool)
            .await?
            .map(ScaleRow::into_scale)
            .transpose()
    }
}

#[async_trait]
impl ScaleRepository for PgScaleRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError> {
        self.find(company_id, id, false).await
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError> {
        self.find(company_id, id, true).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Scale>, RepositoryError> {
        let rows = sqlx::query_as::<_, ScaleRow>(LIST)
            .bind(company_id)
            .bind(page.limit())
            .bind(page.offset())
            .persistent(false)
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .persistent(false)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(ScaleRow::into_scale)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(INSERT)
            .bind(scale.id())
            .bind(scale.company_id())
            .bind(scale.name())
            .bind(scale.responsible_user_id())
            .bind(scale.created_at())
            .bind(scale.deleted_at())
            .execute(&mut *tx)
            .await;
        if let Err(error) = inserted {
            return name_in_use(error.into());
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(UPDATE)
            .bind(scale.id())
            .bind(scale.company_id())
            .bind(scale.name())
            .bind(scale.responsible_user_id())
            .bind(scale.deleted_at())
            .execute(&mut *tx)
            .await;
        match updated {
            Err(error) => return name_in_use(error.into()),
            Ok(result) if result.rows_affected() == 0 => {
                return Ok(Outcome::Refused(Refusal::ScaleNotFound));
            }
            Ok(_) => {}
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(LOCK)
            .bind(scale.id())
            .bind(scale.company_id())
            .fetch_optional(&mut *tx)
            .await?;
        if locked.is_none() {
            return Ok(Outcome::Refused(Refusal::ScaleNotFound));
        }
        let has_tickets: bool = sqlx::query_scalar(HAS_TICKETS)
            .bind(scale.id())
            .bind(scale.company_id())
            .fetch_one(&mut *tx)
            .await?;
        if has_tickets {
            return Ok(Outcome::Refused(Refusal::ScaleHasTickets));
        }
        for statement in [
            DELETE_PARTICIPANT_ALIASES,
            DELETE_PRODUCT_ALIASES,
            DELETE_DISCOUNT_ALIASES,
            DELETE,
        ] {
            sqlx::query(statement)
                .bind(scale.id())
                .bind(scale.company_id())
                .execute(&mut *tx)
                .await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }
}
