use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::old_exit_repository::{
    OldExitRepository, OldExitStock,
};
use crate::enterprise::old_exits::{Holding, OldExit, Place};

/// The grain movements in force of these products, each on its day in Brasília.
macro_rules! standing_grain {
    ($columns:literal, $movements:literal) => {
        concat!(
            "SELECT ",
            $columns,
            ", (m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date AS day
             FROM inventory.movement_lines l
             JOIN inventory.movements m
               ON m.id = l.movement_id AND m.company_id = l.company_id AND ",
            $movements,
            " LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id
             WHERE l.company_id = $1 AND l.product_id = ANY($2) AND r.id IS NULL"
        )
    };
}

const HELD: &str = "SELECT b.product_id, b.owner_id, b.harvest_id, h.starts_on, b.quantity
     FROM inventory.stock_balances b
     JOIN inventory.products p
       ON p.id = b.product_id AND p.company_id = b.company_id AND p.category = 'grain'
     LEFT JOIN inventory.harvests h ON h.id = b.harvest_id AND h.company_id = b.company_id
     WHERE b.company_id = $1 AND h.deleted_at IS NULL
     ORDER BY h.starts_on NULLS FIRST, h.id";

pub(super) const DAYS: &str = concat!(
    standing_grain!(
        "l.product_id, l.owner_id, l.harvest_id, sum(l.quantity)::bigint AS quantity",
        "m.origin <> 'reversal'"
    ),
    " GROUP BY l.product_id, l.owner_id, l.harvest_id, day ORDER BY day"
);

pub(super) const EXITS: &str = concat!(
    standing_grain!(
        "m.origin_id AS ticket_id, m.id AS movement_id, l.product_id, l.owner_id, l.harvest_id,
         -l.quantity AS quantity",
        "m.kind = 'exit' AND m.origin = 'ticket'"
    ),
    " AND l.harvest_id IS NOT NULL
      AND NOT EXISTS (
        SELECT 1 FROM inventory.movements s
        WHERE s.origin = 'ticket' AND s.origin_id = m.origin_id
          AND s.created_at = m.created_at AND s.id <> m.id)
      ORDER BY m.occurred_at, m.created_at, m.id"
);

#[derive(sqlx::FromRow)]
struct PlaceRow {
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    starts_on: Option<NaiveDate>,
    quantity: i64,
}

#[derive(sqlx::FromRow)]
struct DayRow {
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    day: NaiveDate,
}

#[derive(sqlx::FromRow)]
struct ExitRow {
    ticket_id: Uuid,
    movement_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Uuid,
    quantity: i64,
    day: NaiveDate,
}

pub struct PgOldExitRepository {
    pool: PgPool,
}

impl PgOldExitRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl OldExitRepository for PgOldExitRepository {
    /// The balances, a small table, say which products still have older grain; only the lines of
    /// those are read.
    async fn stock(&self, company_id: Uuid) -> Result<OldExitStock, RepositoryError> {
        let mut snapshot = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        let rows: Vec<PlaceRow> = sqlx::query_as(HELD)
            .bind(company_id)
            .fetch_all(&mut *snapshot)
            .await?;
        let mut held: HashMap<Holding, Vec<PlaceRow>> = HashMap::new();
        for row in rows {
            held.entry((row.product_id, row.owner_id))
                .or_default()
                .push(row);
        }
        held.retain(|_, places| places.iter().rev().skip(1).any(|place| place.quantity > 0));
        if held.is_empty() {
            return Ok(OldExitStock::default());
        }
        let mut products: Vec<Uuid> = held.keys().map(|(product_id, _)| *product_id).collect();
        products.sort();
        products.dedup();

        let rows: Vec<DayRow> = sqlx::query_as(DAYS)
            .bind(company_id)
            .bind(&products)
            .fetch_all(&mut *snapshot)
            .await?;
        let mut days: HashMap<(Holding, Option<Uuid>), Vec<_>> = HashMap::new();
        for row in rows {
            days.entry(((row.product_id, row.owner_id), row.harvest_id))
                .or_default()
                .push((row.day, row.quantity));
        }

        let exits: Vec<ExitRow> = sqlx::query_as(EXITS)
            .bind(company_id)
            .bind(&products)
            .fetch_all(&mut *snapshot)
            .await?;
        snapshot.commit().await?;

        let mut place = |holding: Holding, row: PlaceRow| {
            let days = days.remove(&(holding, row.harvest_id));
            Place::new(
                row.harvest_id,
                row.starts_on,
                row.quantity,
                &days.unwrap_or_default(),
            )
        };
        Ok(OldExitStock {
            exits: exits
                .into_iter()
                .map(|row| OldExit {
                    ticket_id: row.ticket_id,
                    movement_id: row.movement_id,
                    day: row.day,
                    product_id: row.product_id,
                    owner_id: row.owner_id,
                    harvest_id: row.harvest_id,
                    quantity: row.quantity,
                })
                .collect(),
            places: held
                .into_iter()
                .map(|(holding, rows)| {
                    let places = rows.into_iter().map(|row| place(holding, row));
                    (holding, places.collect())
                })
                .collect(),
        })
    }
}
