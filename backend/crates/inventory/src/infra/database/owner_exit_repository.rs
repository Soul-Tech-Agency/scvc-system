use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::owner_exit_repository::{
    OwnerExit, OwnerExitRepository,
};
use crate::enterprise::value_objects::period::Period;

macro_rules! exits_of_owner {
    () => {
        " FROM inventory.movement_lines l
          JOIN inventory.movements m
            ON m.id = l.movement_id AND m.company_id = l.company_id AND m.kind = 'exit'
          JOIN inventory.products p
            ON p.id = l.product_id AND p.company_id = l.company_id AND p.category = 'grain'
          LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id
          WHERE l.company_id = $1 AND l.owner_id = $2"
    };
}

#[derive(sqlx::FromRow)]
struct OwnerExitRow {
    occurred_at: DateTime<Utc>,
    product_name: String,
    ticket_id: Option<Uuid>,
    quantity: i64,
    undone: bool,
}

pub struct PgOwnerExitRepository {
    pool: PgPool,
}

impl PgOwnerExitRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The exits of one posting of a ticket share `created_at` (ADR 0055 D2), and a ticket posted again
/// has another: the ticket with that moment is one exit.
#[async_trait]
impl OwnerExitRepository for PgOwnerExitRepository {
    async fn list(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        period: &Period,
        limit: u8,
    ) -> Result<Vec<OwnerExit>, RepositoryError> {
        let rows: Vec<OwnerExitRow> = sqlx::query_as(concat!(
            "SELECT m.occurred_at, p.name AS product_name,
                    CASE WHEN m.origin = 'ticket' THEN m.origin_id END AS ticket_id,
                    (-sum(l.quantity))::bigint AS quantity,
                    bool_and(r.id IS NOT NULL) AS undone",
            exits_of_owner!(),
            " AND ($3::timestamptz IS NULL OR m.occurred_at >= $3)
              AND ($4::timestamptz IS NULL OR m.occurred_at <= $4)
              GROUP BY coalesce(m.origin_id, m.id), m.origin, m.origin_id, m.created_at,
                       m.occurred_at, p.name
              ORDER BY m.occurred_at DESC, m.created_at DESC, coalesce(m.origin_id, m.id)
              LIMIT $5"
        ))
        .bind(company_id)
        .bind(owner_id)
        .bind(period.from())
        .bind(period.to())
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| OwnerExit {
                occurred_at: row.occurred_at,
                product_name: row.product_name,
                ticket_id: row.ticket_id,
                quantity: row.quantity,
                undone: row.undone,
            })
            .collect())
    }

    async fn count_since(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(concat!(
            "SELECT count(DISTINCT (coalesce(m.origin_id, m.id), m.created_at))",
            exits_of_owner!(),
            " AND m.created_at >= $3 AND r.id IS NULL"
        ))
        .bind(company_id)
        .bind(owner_id)
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }
}
