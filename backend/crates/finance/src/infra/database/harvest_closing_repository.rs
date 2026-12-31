use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::harvest_closing_repository::{
    HarvestClosingFilter, HarvestClosingRepository,
};
use crate::enterprise::entities::harvest_closing::{
    ClosingFigures, ClosingOwner, ClosingProduct, ClosingSurplus, ClosingTicket, HarvestClosing,
    HarvestClosingRecord, RefusedLoad,
};

macro_rules! select_closings {
    () => {
        "SELECT c.id, c.company_id, c.harvest_id, c.closed_at, c.closed_by, c.partial,
                c.reopened_at, c.reopened_by, c.reopen_reason, c.version
         FROM finance.harvest_closings c"
    };
}

macro_rules! filter_closings {
    () => {
        " WHERE c.company_id = $1
            AND ($2::uuid IS NULL OR c.harvest_id = $2)
            AND ($3::text IS NULL OR ($3 = 'closed') = (c.reopened_at IS NULL))"
    };
}

#[derive(sqlx::FromRow)]
struct ClosingRow {
    id: Uuid,
    company_id: Uuid,
    harvest_id: Uuid,
    closed_at: DateTime<Utc>,
    closed_by: Uuid,
    partial: bool,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by: Option<Uuid>,
    reopen_reason: Option<String>,
    version: i64,
}

#[derive(sqlx::FromRow)]
struct ProductRow {
    closing_id: Uuid,
    product_id: Uuid,
    bought: i64,
    bought_unpriced: i64,
    average_purchase_price: Option<i64>,
    sold: i64,
    sold_unpriced: i64,
    average_sale_price: Option<i64>,
    gain_per_sack: Option<i64>,
    gross_result: Option<i64>,
    to_deliver: i64,
    to_receive: i64,
    company_stock: i64,
    uncovered: i64,
    carried_surplus_quantity: i64,
    carried_surplus_value: i64,
    surplus_quantity: i64,
    surplus_price_per_sack: Option<i64>,
    surplus_value: i64,
    surplus_status: Option<String>,
    surplus_movement_id: Option<Uuid>,
    surplus_rejection_code: Option<String>,
    missing_quantity: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct OwnerRow {
    closing_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    quantity: i64,
    owner_group: String,
}

#[derive(sqlx::FromRow)]
struct TicketRow {
    closing_id: Uuid,
    ticket_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    second_weighing_at: DateTime<Utc>,
    customer_id: Option<Uuid>,
    left_out: Option<bool>,
}

async fn assemble(
    pool: &PgPool,
    rows: Vec<ClosingRow>,
) -> Result<Vec<HarvestClosing>, RepositoryError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut products: HashMap<Uuid, Vec<ClosingProduct>> = HashMap::new();
    for row in sqlx::query_as::<_, ProductRow>(
        "SELECT closing_id, product_id, bought, bought_unpriced, average_purchase_price, sold,
                sold_unpriced, average_sale_price, gain_per_sack, gross_result, to_deliver,
                to_receive, company_stock, uncovered, carried_surplus_quantity,
                carried_surplus_value, surplus_quantity, surplus_price_per_sack, surplus_value,
                surplus_status, surplus_movement_id, surplus_rejection_code, missing_quantity
         FROM finance.harvest_closing_products
         WHERE closing_id = ANY($1)
         ORDER BY closing_id, product_id",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?
    {
        products
            .entry(row.closing_id)
            .or_default()
            .push(ClosingProduct {
                product_id: row.product_id,
                figures: ClosingFigures {
                    bought: row.bought,
                    bought_unpriced: row.bought_unpriced,
                    average_purchase_price: row.average_purchase_price,
                    sold: row.sold,
                    sold_unpriced: row.sold_unpriced,
                    average_sale_price: row.average_sale_price,
                    gain_per_sack: row.gain_per_sack,
                    gross_result: row.gross_result,
                    to_deliver: row.to_deliver,
                    to_receive: row.to_receive,
                    company_stock: row.company_stock,
                    uncovered: row.uncovered,
                },
                carried_surplus_quantity: row.carried_surplus_quantity,
                carried_surplus_value: row.carried_surplus_value,
                surplus: ClosingSurplus {
                    quantity: row.surplus_quantity,
                    price_per_sack: row.surplus_price_per_sack,
                    value: row.surplus_value,
                    status: row
                        .surplus_status
                        .as_deref()
                        .map(str::parse)
                        .transpose()
                        .map_err(corrupt)?,
                    movement_id: row.surplus_movement_id,
                    rejection_code: row.surplus_rejection_code,
                },
                missing_quantity: row.missing_quantity,
            });
    }
    let mut owners: HashMap<Uuid, Vec<ClosingOwner>> = HashMap::new();
    for row in sqlx::query_as::<_, OwnerRow>(
        "SELECT closing_id, product_id, owner_id, quantity, owner_group
         FROM finance.harvest_closing_owners
         WHERE closing_id = ANY($1)
         ORDER BY closing_id, product_id, owner_id NULLS FIRST",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?
    {
        owners
            .entry(row.closing_id)
            .or_default()
            .push(ClosingOwner {
                product_id: row.product_id,
                owner_id: row.owner_id,
                quantity: row.quantity,
                group: row.owner_group.parse().map_err(corrupt)?,
            });
    }
    let mut tickets: HashMap<Uuid, Vec<ClosingTicket>> = HashMap::new();
    for row in sqlx::query_as::<_, TicketRow>(
        "SELECT closing_id, ticket_id, product_id, quantity, second_weighing_at, customer_id,
                NULL::boolean AS left_out
         FROM finance.harvest_closing_tickets
         WHERE closing_id = ANY($1)
         UNION ALL
         SELECT closing_id, ticket_id, product_id, quantity, second_weighing_at, customer_id,
                left_out
         FROM finance.harvest_closing_refused_tickets
         WHERE closing_id = ANY($1)
         ORDER BY closing_id, second_weighing_at, ticket_id",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?
    {
        tickets
            .entry(row.closing_id)
            .or_default()
            .push(ClosingTicket {
                ticket_id: row.ticket_id,
                product_id: row.product_id,
                quantity: row.quantity,
                second_weighing_at: row.second_weighing_at,
                customer_id: row.customer_id,
                refused: row.left_out.map(|left_out| {
                    if left_out {
                        RefusedLoad::LeftOut
                    } else {
                        RefusedLoad::LacksEntry
                    }
                }),
            });
    }
    Ok(rows
        .into_iter()
        .map(|row| {
            HarvestClosing::restore(HarvestClosingRecord {
                id: row.id,
                company_id: row.company_id,
                harvest_id: row.harvest_id,
                closed_at: row.closed_at,
                closed_by: row.closed_by,
                partial: row.partial,
                reopened_at: row.reopened_at,
                reopened_by: row.reopened_by,
                reopen_reason: row.reopen_reason,
                products: products.remove(&row.id).unwrap_or_default(),
                owners: owners.remove(&row.id).unwrap_or_default(),
                tickets: tickets.remove(&row.id).unwrap_or_default(),
                version: row.version,
            })
        })
        .collect())
}

pub async fn insert_closing(
    conn: &mut PgConnection,
    closing: &HarvestClosing,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.harvest_closings
           (id, company_id, harvest_id, closed_at, closed_by, partial, reopened_at, reopened_by,
            reopen_reason, version)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(closing.id())
    .bind(closing.company_id())
    .bind(closing.harvest_id())
    .bind(closing.closed_at())
    .bind(closing.closed_by())
    .bind(closing.partial())
    .bind(closing.reopened_at())
    .bind(closing.reopened_by())
    .bind(closing.reopen_reason())
    .bind(closing.version())
    .execute(&mut *conn)
    .await?;
    for product in closing.products() {
        let figures = &product.figures;
        let surplus = &product.surplus;
        sqlx::query(
            "INSERT INTO finance.harvest_closing_products
               (closing_id, product_id, bought, bought_unpriced, average_purchase_price, sold,
                sold_unpriced, average_sale_price, gain_per_sack, gross_result, to_deliver,
                to_receive, company_stock, uncovered, carried_surplus_quantity,
                carried_surplus_value, surplus_quantity, surplus_price_per_sack, surplus_value,
                surplus_status, surplus_movement_id, surplus_rejection_code, missing_quantity)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                     $18, $19, $20, $21, $22, $23)",
        )
        .bind(closing.id())
        .bind(product.product_id)
        .bind(figures.bought)
        .bind(figures.bought_unpriced)
        .bind(figures.average_purchase_price)
        .bind(figures.sold)
        .bind(figures.sold_unpriced)
        .bind(figures.average_sale_price)
        .bind(figures.gain_per_sack)
        .bind(figures.gross_result)
        .bind(figures.to_deliver)
        .bind(figures.to_receive)
        .bind(figures.company_stock)
        .bind(figures.uncovered)
        .bind(product.carried_surplus_quantity)
        .bind(product.carried_surplus_value)
        .bind(surplus.quantity)
        .bind(surplus.price_per_sack)
        .bind(surplus.value)
        .bind(surplus.status.map(|status| status.as_str()))
        .bind(surplus.movement_id)
        .bind(surplus.rejection_code.as_deref())
        .bind(product.missing_quantity)
        .execute(&mut *conn)
        .await?;
    }
    for owner in closing.owners() {
        sqlx::query(
            "INSERT INTO finance.harvest_closing_owners
               (closing_id, product_id, owner_id, quantity, owner_group)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(closing.id())
        .bind(owner.product_id)
        .bind(owner.owner_id)
        .bind(owner.quantity)
        .bind(owner.group.as_str())
        .execute(&mut *conn)
        .await?;
    }
    for ticket in closing.tickets() {
        let insert = match ticket.refused {
            None => sqlx::query(
                "INSERT INTO finance.harvest_closing_tickets
                   (closing_id, ticket_id, product_id, quantity, second_weighing_at, customer_id)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            ),
            Some(_) => sqlx::query(
                "INSERT INTO finance.harvest_closing_refused_tickets
                   (closing_id, ticket_id, product_id, quantity, second_weighing_at, customer_id,
                    left_out)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            ),
        }
        .bind(closing.id())
        .bind(ticket.ticket_id)
        .bind(ticket.product_id)
        .bind(ticket.quantity)
        .bind(ticket.second_weighing_at)
        .bind(ticket.customer_id);
        let insert = match ticket.refused {
            None => insert,
            Some(refused) => insert.bind(refused == RefusedLoad::LeftOut),
        };
        insert.execute(&mut *conn).await?;
    }
    Ok(())
}

pub async fn update_closing(
    conn: &mut PgConnection,
    closing: &HarvestClosing,
) -> Result<bool, RepositoryError> {
    let updated = sqlx::query(
        "UPDATE finance.harvest_closings
         SET reopened_at = $4, reopened_by = $5, reopen_reason = $6, version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $3",
    )
    .bind(closing.id())
    .bind(closing.company_id())
    .bind(closing.version())
    .bind(closing.reopened_at())
    .bind(closing.reopened_by())
    .bind(closing.reopen_reason())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Ok(false);
    }
    for product in closing.products() {
        sqlx::query(
            "UPDATE finance.harvest_closing_products
             SET surplus_status = $3, surplus_movement_id = $4, surplus_rejection_code = $5
             WHERE closing_id = $1 AND product_id = $2",
        )
        .bind(closing.id())
        .bind(product.product_id)
        .bind(product.surplus.status.map(|status| status.as_str()))
        .bind(product.surplus.movement_id)
        .bind(product.surplus.rejection_code.as_deref())
        .execute(&mut *conn)
        .await?;
    }
    Ok(true)
}

pub struct PgHarvestClosingRepository {
    pool: PgPool,
}

impl PgHarvestClosingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl HarvestClosingRepository for PgHarvestClosingRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<HarvestClosing>, RepositoryError> {
        let rows = sqlx::query_as::<_, ClosingRow>(concat!(
            select_closings!(),
            " WHERE c.company_id = $1 AND c.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(assemble(&self.pool, rows).await?.pop())
    }

    async fn in_force(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Option<HarvestClosing>, RepositoryError> {
        let rows = sqlx::query_as::<_, ClosingRow>(concat!(
            select_closings!(),
            " WHERE c.company_id = $1 AND c.harvest_id = $2 AND c.reopened_at IS NULL"
        ))
        .bind(company_id)
        .bind(harvest_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(assemble(&self.pool, rows).await?.pop())
    }

    async fn of_harvest(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<HarvestClosing>, RepositoryError> {
        let rows = sqlx::query_as::<_, ClosingRow>(concat!(
            select_closings!(),
            " WHERE c.company_id = $1 AND c.harvest_id = $2 ORDER BY c.closed_at DESC, c.id DESC"
        ))
        .bind(company_id)
        .bind(harvest_id)
        .fetch_all(&self.pool)
        .await?;
        assemble(&self.pool, rows).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestClosingFilter,
        page: &PageRequest,
    ) -> Result<Page<HarvestClosing>, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let rows = sqlx::query_as::<_, ClosingRow>(concat!(
            select_closings!(),
            filter_closings!(),
            " ORDER BY c.closed_at DESC, c.id DESC LIMIT $4 OFFSET $5"
        ))
        .bind(company_id)
        .bind(filter.harvest_id)
        .bind(status)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.harvest_closings c",
            filter_closings!()
        ))
        .bind(company_id)
        .bind(filter.harvest_id)
        .bind(status)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page {
            items: assemble(&self.pool, rows).await?,
            total,
        })
    }
}
