use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::owner_exit_repository::{
    OwnerExit, OwnerExitCount, OwnerExitRepository, OwnerExitTotal, OwnerExits,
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

/// The exits of one posting of a ticket share `created_at` (ADR 0055 D2), and a ticket posted again
/// has another: the ticket with that moment is one exit.
macro_rules! exits_in_period {
    () => {
        concat!(
            "SELECT m.occurred_at, p.name AS product_name,
                    CASE WHEN m.origin = 'ticket' THEN m.origin_id END AS ticket_id,
                    (-sum(l.quantity))::bigint AS quantity,
                    bool_and(r.id IS NOT NULL) AS undone",
            exits_of_owner!(),
            " AND ($3::timestamptz IS NULL OR m.occurred_at >= $3)
              AND ($4::timestamptz IS NULL OR m.occurred_at <= $4)
              GROUP BY coalesce(m.origin_id, m.id), m.origin, m.origin_id, m.created_at,
                       m.occurred_at, p.name"
        )
    };
}

pub(super) const COUNT: &str = concat!(
    "SELECT count(DISTINCT (coalesce(m.origin_id, m.id), m.created_at))
              FILTER (WHERE m.created_at >= $3),
            count(DISTINCT (coalesce(m.origin_id, m.id), m.created_at))",
    exits_of_owner!(),
    " AND r.id IS NULL"
);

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

#[async_trait]
impl OwnerExitRepository for PgOwnerExitRepository {
    /// Both reads in one snapshot, so the totals are the sum of the lines when all of them fit.
    async fn in_period(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        period: &Period,
        limit: u8,
    ) -> Result<OwnerExits, RepositoryError> {
        let mut snapshot = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        let newest: Vec<OwnerExitRow> = sqlx::query_as(concat!(
            exits_in_period!(),
            " ORDER BY m.occurred_at DESC, m.created_at DESC, coalesce(m.origin_id, m.id)
              LIMIT $5"
        ))
        .bind(company_id)
        .bind(owner_id)
        .bind(period.from())
        .bind(period.to())
        .bind(i64::from(limit))
        .fetch_all(&mut *snapshot)
        .await?;
        let totals: Vec<(String, i64)> = sqlx::query_as(concat!(
            "SELECT product_name, sum(quantity)::bigint FROM (",
            exits_in_period!(),
            ") exits WHERE NOT undone GROUP BY product_name ORDER BY product_name"
        ))
        .bind(company_id)
        .bind(owner_id)
        .bind(period.from())
        .bind(period.to())
        .fetch_all(&mut *snapshot)
        .await?;
        snapshot.commit().await?;
        Ok(OwnerExits {
            newest: newest
                .into_iter()
                .map(|row| OwnerExit {
                    occurred_at: row.occurred_at,
                    product_name: row.product_name,
                    ticket_id: row.ticket_id,
                    quantity: row.quantity,
                    undone: row.undone,
                })
                .collect(),
            totals: totals
                .into_iter()
                .map(|(product_name, quantity)| OwnerExitTotal {
                    product_name,
                    quantity,
                })
                .collect(),
        })
    }

    async fn count(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<OwnerExitCount, RepositoryError> {
        let (recent, standing): (i64, i64) = sqlx::query_as(COUNT)
            .bind(company_id)
            .bind(owner_id)
            .bind(since)
            .fetch_one(&self.pool)
            .await?;
        Ok(OwnerExitCount { recent, standing })
    }
}
