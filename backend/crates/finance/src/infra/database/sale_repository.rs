use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::allocations::{self, SALE_ALLOCATIONS};
use super::corrupt;
use crate::application::repositories::traits::sale_repository::{SaleFilter, SaleRepository};
use crate::enterprise::entities::sale::{Sale, SaleItem, SaleRecord};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;

macro_rules! select_sales {
    () => {
        "SELECT s.id, s.company_id, s.movement_id, s.movement_kind, s.ticket_id, s.buyer_id,
                s.product_id, s.quantity, s.sold_on, s.occurred_at, s.harvest_id, s.price_per_sack,
                s.contract_id, s.status, s.version, s.created_at, s.grain_debt_action_id
         FROM finance.sales s"
    };
}

macro_rules! filter_sales {
    () => {
        " WHERE s.company_id = $1
            AND ($2::uuid IS NULL OR s.buyer_id = $2)
            AND ($3::uuid IS NULL OR s.product_id = $3)
            AND ($4::uuid IS NULL OR s.harvest_id = $4)
            AND ($5::text IS NULL OR s.status = $5)
            AND ($6::date IS NULL OR s.sold_on >= $6)
            AND ($7::date IS NULL OR s.sold_on <= $7)
            AND ($8::uuid IS NULL OR EXISTS (
              SELECT 1 FROM finance.sale_allocations a
              WHERE a.sale_id = s.id AND a.company_id = s.company_id
                AND a.contract_id = $8 AND a.ended_at IS NULL))
            AND ($9::uuid IS NULL OR s.ticket_id = $9)
            AND ($10::uuid IS NULL OR s.movement_id = $10)
            AND ($11::boolean IS NULL OR $11 = (
              s.status <> 'canceled' AND s.movement_kind = 'exit'
              AND s.quantity > COALESCE((
                SELECT SUM(a.quantity) FROM finance.sale_allocations a
                WHERE a.sale_id = s.id AND a.company_id = s.company_id
                  AND a.ended_at IS NULL), 0)
              AND (s.status <> 'reverted' OR EXISTS (
                SELECT 1 FROM finance.sale_items i
                WHERE i.sale_id = s.id AND i.allocation_id IS NULL
                  AND i.price_per_sack IS NOT NULL))))
            AND ($12::text IS NULL OR s.movement_kind = $12)
            AND ($13::boolean IS NULL OR $13 = (
              s.status = 'pending' AND s.movement_kind = 'exit'
              AND NOT EXISTS (
                SELECT 1 FROM finance.sale_allocations a
                WHERE a.sale_id = s.id AND a.company_id = s.company_id AND a.ended_at IS NULL)
              AND EXISTS (
                SELECT 1 FROM finance.contracts c
                WHERE c.company_id = s.company_id AND c.kind = 'sale'
                  AND c.deleted_at IS NULL AND c.closed_at IS NULL
                  AND c.product_id = s.product_id AND c.harvest_id = s.harvest_id
                  AND (c.partner_id = s.buyer_id OR EXISTS (
                    SELECT 1 FROM finance.contract_buyers b
                    WHERE b.contract_id = c.id AND b.company_id = c.company_id
                      AND b.partner_id = s.buyer_id)))))"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct SaleRow {
    id: Uuid,
    company_id: Uuid,
    movement_id: Uuid,
    movement_kind: String,
    ticket_id: Option<Uuid>,
    buyer_id: Option<Uuid>,
    product_id: Uuid,
    quantity: i64,
    sold_on: NaiveDate,
    occurred_at: DateTime<Utc>,
    harvest_id: Option<Uuid>,
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
    status: String,
    version: i64,
    created_at: DateTime<Utc>,
    grain_debt_action_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct SaleItemRow {
    sale_id: Uuid,
    quantity: i64,
    price_per_sack: Option<i64>,
    fixation_id: Option<Uuid>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
    allocation_id: Option<Uuid>,
}

pub(super) async fn assemble(
    conn: &mut PgConnection,
    rows: Vec<SaleRow>,
) -> Result<Vec<Sale>, RepositoryError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut items: HashMap<Uuid, Vec<SaleItem>> = HashMap::new();
    for row in sqlx::query_as::<_, SaleItemRow>(
        "SELECT sale_id, quantity, price_per_sack, fixation_id, board_price_id, value, allocation_id
         FROM finance.sale_items WHERE sale_id = ANY($1) ORDER BY sale_id, line",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?
    {
        items.entry(row.sale_id).or_default().push(
            SaleItem::restore(
                row.quantity,
                row.price_per_sack,
                row.fixation_id,
                row.board_price_id,
                row.value,
                row.allocation_id,
            )
            .map_err(corrupt)?,
        );
    }
    let mut companies: Vec<Uuid> = rows.iter().map(|row| row.company_id).collect();
    companies.sort();
    companies.dedup();
    let mut shares = HashMap::new();
    for company_id in companies {
        shares.extend(allocations::load(conn, &SALE_ALLOCATIONS, company_id, &ids).await?);
    }
    rows.into_iter()
        .map(|row| {
            Sale::restore(SaleRecord {
                id: row.id,
                company_id: row.company_id,
                movement_id: row.movement_id,
                movement_kind: match row.movement_kind.as_str() {
                    "exit" => MovementKind::Exit,
                    "transfer" => MovementKind::Transfer,
                    _ => {
                        return Err(RepositoryError::Unexpected(
                            "invalid movement kind of a sale".into(),
                        ));
                    }
                },
                ticket_id: row.ticket_id,
                buyer_id: row.buyer_id,
                product_id: row.product_id,
                quantity: row.quantity,
                sold_on: row.sold_on,
                occurred_at: row.occurred_at,
                harvest_id: row.harvest_id,
                price_per_sack: row.price_per_sack,
                contract_id: row.contract_id,
                allocations: shares.remove(&row.id).unwrap_or_default(),
                items: items.remove(&row.id).unwrap_or_default(),
                status: row.status.parse::<CommercialStatus>().map_err(corrupt)?,
                version: row.version,
                created_at: row.created_at,
                grain_debt_action_id: row.grain_debt_action_id,
            })
            .map_err(corrupt)
        })
        .collect()
}

pub struct PgSaleRepository {
    pool: PgPool,
}

impl PgSaleRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn one(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, SaleRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(assemble(&mut conn, rows).await?.into_iter().next())
    }
}

#[async_trait]
impl SaleRepository for PgSaleRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sale>, RepositoryError> {
        self.one(
            concat!(select_sales!(), " WHERE s.company_id = $1 AND s.id = $2"),
            company_id,
            id,
        )
        .await
    }

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError> {
        self.one(
            concat!(
                select_sales!(),
                " WHERE s.company_id = $1 AND s.movement_id = $2"
            ),
            company_id,
            movement_id,
        )
        .await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SaleFilter,
        page: &PageRequest,
    ) -> Result<Page<Sale>, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, SaleRow>(concat!(
            select_sales!(),
            filter_sales!(),
            " ORDER BY s.sold_on DESC, s.created_at DESC, s.id DESC LIMIT $14 OFFSET $15"
        ))
        .bind(company_id)
        .bind(filter.buyer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.contract_id)
        .bind(filter.ticket_id)
        .bind(filter.movement_id)
        .bind(filter.unallocated)
        .bind(filter.movement_kind.map(|kind| kind.as_str()))
        .bind(filter.awaiting_contract)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.sales s",
            filter_sales!()
        ))
        .bind(company_id)
        .bind(filter.buyer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.contract_id)
        .bind(filter.ticket_id)
        .bind(filter.movement_id)
        .bind(filter.unallocated)
        .bind(filter.movement_kind.map(|kind| kind.as_str()))
        .bind(filter.awaiting_contract)
        .fetch_one(&mut *conn)
        .await?;
        let items = assemble(&mut conn, rows).await?;
        Ok(Page { items, total })
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, SaleRow>(concat!(
            select_sales!(),
            " WHERE s.company_id = $1
                AND EXISTS (
                  SELECT 1 FROM finance.sale_allocations a
                  WHERE a.sale_id = s.id AND a.company_id = s.company_id
                    AND a.contract_id = $2 AND a.ended_at IS NULL)
              ORDER BY s.sold_on, s.created_at, s.id"
        ))
        .bind(company_id)
        .bind(contract_id)
        .fetch_all(&mut *conn)
        .await?;
        assemble(&mut conn, rows).await
    }

    async fn awaiting_fixation(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, SaleRow>(concat!(
            select_sales!(),
            " WHERE s.company_id = $1 AND s.status = 'pending'
                AND EXISTS (
                  SELECT 1 FROM finance.sale_allocations a
                  JOIN finance.sale_items i ON i.allocation_id = a.id
                  WHERE a.sale_id = s.id AND a.company_id = s.company_id
                    AND a.contract_id = $2 AND a.ended_at IS NULL
                    AND i.price_per_sack IS NULL)
              ORDER BY s.sold_on, s.created_at, s.id"
        ))
        .bind(company_id)
        .bind(contract_id)
        .fetch_all(&mut *conn)
        .await?;
        assemble(&mut conn, rows).await
    }

    async fn awaiting_board_price(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, SaleRow>(concat!(
            select_sales!(),
            " WHERE s.company_id = $1 AND s.product_id = $2 AND s.occurred_at >= $3
                AND s.status = 'pending' AND s.movement_kind = 'transfer'
                AND s.price_per_sack IS NULL
                AND NOT EXISTS (
                  SELECT 1 FROM finance.sale_allocations a
                  WHERE a.sale_id = s.id AND a.company_id = s.company_id
                    AND a.ended_at IS NULL)
              ORDER BY s.occurred_at, s.id"
        ))
        .bind(company_id)
        .bind(product_id)
        .bind(since)
        .fetch_all(&mut *conn)
        .await?;
        assemble(&mut conn, rows).await
    }

    async fn awaiting_contract_lousa(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, SaleRow>(concat!(
            select_sales!(),
            " WHERE s.company_id = $1 AND s.product_id = $2 AND s.status = 'pending'
                AND s.id IN (
                  SELECT a.sale_id FROM finance.contracts c
                  JOIN finance.sale_allocations a
                    ON a.contract_id = c.id AND a.company_id = c.company_id
                   AND a.ended_at IS NULL
                  JOIN finance.sale_items i
                    ON i.allocation_id = a.id AND i.price_per_sack IS NULL
                  WHERE c.company_id = $1 AND c.product_id = $2 AND c.pricing = 'board_price')
              ORDER BY s.occurred_at, s.id"
        ))
        .bind(company_id)
        .bind(product_id)
        .fetch_all(&mut *conn)
        .await?;
        assemble(&mut conn, rows).await
    }

    async fn late_for_contract_lousa(
        &self,
        after: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, SaleRow>(concat!(
            select_sales!(),
            " WHERE s.status = 'pending'
                AND ($1::timestamptz IS NULL OR (s.occurred_at, s.id) > ($1, $2::uuid))
                AND s.id IN (
                  SELECT a.sale_id FROM finance.contracts c
                  JOIN finance.sale_allocations a
                    ON a.contract_id = c.id AND a.company_id = c.company_id
                   AND a.ended_at IS NULL
                  JOIN finance.sale_items i
                    ON i.allocation_id = a.id AND i.price_per_sack IS NULL
                  WHERE c.pricing = 'board_price')
                AND EXISTS (
                  SELECT 1 FROM finance.board_prices b
                  WHERE b.company_id = s.company_id AND b.product_id = s.product_id
                    AND b.effective_at <= s.occurred_at)
              ORDER BY s.occurred_at, s.id
              LIMIT $3"
        ))
        .bind(after.map(|(occurred_at, _)| occurred_at))
        .bind(after.map(|(_, id)| id))
        .bind(limit)
        .fetch_all(&mut *conn)
        .await?;
        assemble(&mut conn, rows).await
    }

    async fn sales_of_allocations(
        &self,
        company_id: Uuid,
        allocation_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, RepositoryError> {
        if allocation_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, sale_id FROM finance.sale_allocations
             WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(allocation_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn decided_on_ticket(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
        buyer_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.sales s
               WHERE s.company_id = $1 AND s.ticket_id = $2 AND s.buyer_id = $3
                 AND (s.price_per_sack IS NOT NULL
                   OR EXISTS (
                     SELECT 1 FROM finance.sale_allocations a
                     WHERE a.company_id = $1 AND a.sale_id = s.id
                       AND (a.ended_at IS NOT NULL OR a.quantity < s.quantity))
                   OR EXISTS (
                     SELECT 1 FROM finance.company_withdrawals w
                     WHERE w.company_id = $1 AND w.movement_id = s.movement_id)))",
        )
        .bind(company_id)
        .bind(ticket_id)
        .bind(buyer_id)
        .fetch_one(&self.pool)
        .await?)
    }
}
