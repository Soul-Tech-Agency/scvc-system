use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::title_repository::{
    TitleFilter, TitlePage, TitleRepository, TitleStatusFilter,
};
use crate::enterprise::entities::title::{Installment, Title, TitleRecord};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

macro_rules! select_titles {
    () => {
        "SELECT t.id, t.company_id, t.kind, t.partner_id, t.description, t.category_id, t.origin,
                t.origin_id, t.planting_id, t.version, t.created_at, t.deleted_at
         FROM finance.titles t"
    };
}

macro_rules! filtered_titles {
    () => {
        "WITH summary AS (
           SELECT t.id,
                  SUM(i.amount - i.settled) AS open_amount,
                  MIN(i.due_on) FILTER (WHERE i.settled < i.amount) AS next_due_on,
                  COALESCE(SUM(i.amount - i.settled)
                    FILTER (WHERE i.settled < i.amount AND i.due_on < $9), 0) AS overdue_amount,
                  BOOL_OR(($7::date IS NULL OR i.due_on >= $7)
                      AND ($8::date IS NULL OR i.due_on <= $8)) AS due_in_period
           FROM finance.titles t
           JOIN finance.installments i ON i.title_id = t.id
           WHERE t.company_id = $1 AND t.deleted_at IS NULL
             AND ($2::text IS NULL OR t.kind = $2)
             AND ($3::uuid IS NULL OR t.partner_id = $3)
             AND ($4::uuid IS NULL OR t.category_id = $4)
             AND ($5::text IS NULL OR t.origin = $5)
             AND ($6::uuid IS NULL OR t.origin_id = $6)
             AND ($11::uuid IS NULL OR t.planting_id = $11)
           GROUP BY t.id
         ), filtered AS (
           SELECT * FROM summary
           WHERE due_in_period
             AND ($10::text IS NULL
               OR ($10 = 'open' AND open_amount > 0)
               OR ($10 = 'overdue' AND overdue_amount > 0)
               OR ($10 = 'settled' AND open_amount = 0))
         )"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct TitleRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    partner_id: Option<Uuid>,
    description: String,
    category_id: Uuid,
    origin: String,
    origin_id: Option<Uuid>,
    planting_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct InstallmentRow {
    title_id: Uuid,
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
}

pub(super) async fn assemble(
    conn: &mut PgConnection,
    rows: Vec<TitleRow>,
) -> Result<Vec<Title>, RepositoryError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut installments: HashMap<Uuid, Vec<Installment>> = HashMap::new();
    for row in sqlx::query_as::<_, InstallmentRow>(
        "SELECT title_id, number, due_on, amount, settled FROM finance.installments
         WHERE title_id = ANY($1) ORDER BY title_id, number",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?
    {
        installments.entry(row.title_id).or_default().push(
            Installment::restore(row.number, row.due_on, row.amount, row.settled)
                .map_err(corrupt)?,
        );
    }
    rows.into_iter()
        .map(|row| {
            Title::restore(TitleRecord {
                id: row.id,
                company_id: row.company_id,
                kind: row.kind.parse::<TitleKind>().map_err(corrupt)?,
                partner_id: row.partner_id,
                description: row.description,
                category_id: row.category_id,
                origin: TitleOrigin::new(
                    row.origin.parse::<TitleOriginKind>().map_err(corrupt)?,
                    row.origin_id,
                )
                .map_err(corrupt)?,
                planting_id: row.planting_id,
                installments: installments.remove(&row.id).unwrap_or_default(),
                version: row.version,
                created_at: row.created_at,
                deleted_at: row.deleted_at,
            })
            .map_err(corrupt)
        })
        .collect()
}

pub struct PgTitleRepository {
    pool: PgPool,
}

impl PgTitleRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn load(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Title>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TitleRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(assemble(&mut conn, rows).await?.into_iter().next())
    }
}

fn status_text(status: TitleStatusFilter) -> &'static str {
    match status {
        TitleStatusFilter::Open => "open",
        TitleStatusFilter::Overdue => "overdue",
        TitleStatusFilter::Settled => "settled",
    }
}

#[async_trait]
impl TitleRepository for PgTitleRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError> {
        self.load(
            concat!(
                select_titles!(),
                " WHERE t.company_id = $1 AND t.id = $2 AND t.deleted_at IS NULL"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn find_any(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError> {
        self.load(
            concat!(select_titles!(), " WHERE t.company_id = $1 AND t.id = $2"),
            company_id,
            id,
        )
        .await
    }

    async fn find_employee_payment_title_any(
        &self,
        company_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<Title>, RepositoryError> {
        self.load(
            concat!(
                select_titles!(),
                " WHERE t.company_id = $1 AND t.origin = 'employee_payment' AND t.origin_id = $2"
            ),
            company_id,
            payment_id,
        )
        .await
    }

    async fn by_origins(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<Vec<Title>, RepositoryError> {
        let ids: Vec<Uuid> = origins.iter().filter_map(TitleOrigin::id).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TitleRow>(concat!(
            select_titles!(),
            " WHERE t.company_id = $1 AND t.origin_id = ANY($2) AND t.deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
        Ok(assemble(&mut conn, rows)
            .await?
            .into_iter()
            .filter(|title| origins.contains(&title.origin()))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<TitlePage, RepositoryError> {
        let kind = filter.kind.map(|kind| kind.as_str());
        let origin = filter.origin.map(|origin| origin.as_str());
        let status = filter.status.map(status_text);
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TitleRow>(concat!(
            filtered_titles!(),
            " SELECT t.id, t.company_id, t.kind, t.partner_id, t.description, t.category_id,
                     t.origin, t.origin_id, t.planting_id, t.version, t.created_at, t.deleted_at
              FROM filtered f JOIN finance.titles t ON t.id = f.id
              ORDER BY f.next_due_on ASC NULLS LAST, t.created_at DESC, t.id DESC
              LIMIT $12 OFFSET $13"
        ))
        .bind(company_id)
        .bind(kind)
        .bind(filter.partner_id)
        .bind(filter.category_id)
        .bind(origin)
        .bind(filter.origin_id)
        .bind(filter.due.from())
        .bind(filter.due.to())
        .bind(today)
        .bind(status)
        .bind(filter.planting_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let (total, open_amount, overdue_amount): (i64, i64, i64) = sqlx::query_as(concat!(
            filtered_titles!(),
            " SELECT count(*), COALESCE(SUM(open_amount), 0)::bigint,
                     COALESCE(SUM(overdue_amount), 0)::bigint
              FROM filtered"
        ))
        .bind(company_id)
        .bind(kind)
        .bind(filter.partner_id)
        .bind(filter.category_id)
        .bind(origin)
        .bind(filter.origin_id)
        .bind(filter.due.from())
        .bind(filter.due.to())
        .bind(today)
        .bind(status)
        .bind(filter.planting_id)
        .fetch_one(&mut *conn)
        .await?;
        let items = assemble(&mut conn, rows).await?;
        Ok(TitlePage {
            items,
            total,
            open_amount,
            overdue_amount,
        })
    }

    async fn origin_statuses(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        let ids_of = |kind: TitleOriginKind| -> Vec<Uuid> {
            origins
                .iter()
                .filter(|origin| origin.kind() == kind)
                .filter_map(TitleOrigin::id)
                .collect()
        };
        let mut statuses = HashMap::new();
        for (kind, query) in [
            (
                TitleOriginKind::Purchase,
                "SELECT id, status FROM finance.purchases WHERE company_id = $1 AND id = ANY($2)",
            ),
            (
                TitleOriginKind::Sale,
                "SELECT id, status FROM finance.sales WHERE company_id = $1 AND id = ANY($2)",
            ),
            (
                TitleOriginKind::Withdrawal,
                "SELECT id, status FROM finance.withdrawals WHERE company_id = $1 AND id = ANY($2)",
            ),
            (
                TitleOriginKind::InputPurchase,
                "SELECT id, status FROM finance.input_purchases WHERE company_id = $1 AND id = ANY($2)",
            ),
        ] {
            let ids = ids_of(kind);
            if ids.is_empty() {
                continue;
            }
            let rows: Vec<(Uuid, String)> = sqlx::query_as(query)
                .bind(company_id)
                .bind(&ids)
                .fetch_all(&self.pool)
                .await?;
            statuses.extend(rows);
        }
        Ok(statuses)
    }
}
