use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::input_purchase_repository::{
    InputPurchaseFilter, InputPurchaseRepository,
};
use crate::enterprise::entities::input_delivery::{
    Deliveries, InputPurchaseClosing, InputReceipt, InputReceiptItem, InputUndo,
};
use crate::enterprise::entities::input_purchase::{
    InputPurchase, InputPurchaseItem, InputPurchaseRecord,
};
use crate::enterprise::entities::offset::FORGOTTEN_REASON;
use crate::enterprise::entities::purchase::PurchaseNote;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;

macro_rules! select_input_purchases {
    () => {
        "SELECT p.id, p.company_id, p.supplier_id, p.invoice_number, p.purchased_on,
                p.category_id, p.status, p.purchase_request_id, p.freight_value, p.freight_id,
                p.version, p.created_at, p.awaits_delivery, p.undone_at, p.undone_by, p.undo_reason,
                fn.invoice_id AS note_invoice_id, fn.number AS note_number
         FROM finance.input_purchases p
         LEFT JOIN finance.input_purchase_fiscal_notes fn ON fn.input_purchase_id = p.id"
    };
}

/// Whether something of the purchase `p` is still to come: `Delivered::of`, in SQL.
macro_rules! is_delivery_pending {
    () => {
        "(p.awaits_delivery AND p.status = 'registered' AND p.undone_at IS NULL AND EXISTS (
           SELECT 1 FROM finance.input_purchase_items i
           WHERE i.input_purchase_id = p.id AND i.quantity >
             COALESCE((SELECT SUM(ri.quantity - ri.excess) FROM finance.input_receipt_items ri
                       JOIN finance.input_receipts r ON r.id = ri.input_receipt_id
                       WHERE ri.input_purchase_id = p.id AND ri.line = i.line
                         AND r.undone_at IS NULL), 0)
           + COALESCE((SELECT SUM(c.quantity) FROM finance.input_purchase_closings c
                       WHERE c.input_purchase_id = p.id AND c.line = i.line
                         AND c.reopened_at IS NULL), 0)))"
    };
}

macro_rules! filter_input_purchases {
    () => {
        concat!(
            " WHERE p.company_id = $1
            AND ($2::uuid IS NULL OR p.supplier_id = $2)
            AND ($3::uuid IS NULL OR EXISTS (
              SELECT 1 FROM finance.input_purchase_items i
              WHERE i.input_purchase_id = p.id AND i.product_id = $3))
            AND ($4::text IS NULL OR p.status = $4)
            AND ($5::date IS NULL OR p.purchased_on >= $5)
            AND ($6::date IS NULL OR p.purchased_on <= $6)
            AND ($7::boolean IS NULL OR EXISTS (
              SELECT 1 FROM finance.barter_purchases b WHERE b.input_purchase_id = p.id) = $7)
            AND (($8::uuid IS NULL AND $9::uuid IS NULL)
              OR p.supplier_id = $8 OR p.category_id = $9)
            AND ($10::boolean IS NULL OR ",
            is_delivery_pending!(),
            " = $10)"
        )
    };
}

#[derive(sqlx::FromRow)]
struct InputPurchaseRow {
    id: Uuid,
    company_id: Uuid,
    supplier_id: Uuid,
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    category_id: Uuid,
    status: String,
    purchase_request_id: Option<Uuid>,
    freight_value: Option<i64>,
    freight_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    awaits_delivery: bool,
    undone_at: Option<DateTime<Utc>>,
    undone_by: Option<Uuid>,
    undo_reason: Option<String>,
    note_invoice_id: Option<Uuid>,
    note_number: Option<String>,
}

#[derive(sqlx::FromRow)]
struct ReceivedLineRow {
    input_purchase_id: Uuid,
    id: Uuid,
    received_on: NaiveDate,
    received_by: Uuid,
    created_at: DateTime<Utc>,
    excess_reason: Option<String>,
    undone_at: Option<DateTime<Utc>>,
    undone_by: Option<Uuid>,
    undo_reason: Option<String>,
    line: i16,
    quantity: i64,
    excess: i64,
    cost: i64,
}

#[derive(sqlx::FromRow)]
struct ClosingRow {
    input_purchase_id: Uuid,
    id: Uuid,
    line: i16,
    quantity: i64,
    cost: i64,
    reason: String,
    closed_by: Uuid,
    closed_at: DateTime<Utc>,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by: Option<Uuid>,
    reopen_reason: Option<String>,
}

async fn assemble(
    conn: &mut PgConnection,
    rows: Vec<InputPurchaseRow>,
) -> Result<Vec<InputPurchase>, RepositoryError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut items: HashMap<Uuid, Vec<InputPurchaseItem>> = HashMap::new();
    let item_rows: Vec<(Uuid, Uuid, i64, i64, Option<i64>)> = sqlx::query_as(
        "SELECT input_purchase_id, product_id, quantity, cost, package_grams
         FROM finance.input_purchase_items
         WHERE input_purchase_id = ANY($1) ORDER BY input_purchase_id, line",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    for (purchase_id, product_id, quantity, cost, package_grams) in item_rows {
        let item = InputPurchaseItem::new(product_id, quantity, cost).map_err(corrupt)?;
        items
            .entry(purchase_id)
            .or_default()
            .push(item.in_packages_of(package_grams));
    }
    rows.into_iter()
        .map(|row| {
            let fiscal_note = row
                .note_invoice_id
                .zip(row.note_number)
                .map(|(invoice_id, number)| PurchaseNote { invoice_id, number });
            InputPurchase::restore(InputPurchaseRecord {
                id: row.id,
                company_id: row.company_id,
                supplier_id: row.supplier_id,
                invoice_number: row.invoice_number,
                purchased_on: row.purchased_on,
                category_id: row.category_id,
                items: items.remove(&row.id).unwrap_or_default(),
                status: row.status.parse::<InputPurchaseStatus>().map_err(corrupt)?,
                purchase_request_id: row.purchase_request_id,
                freight_value: row.freight_value,
                freight_id: row.freight_id,
                awaits_delivery: row.awaits_delivery,
                undone: row.undone_at.map(|at| InputUndo {
                    at,
                    by: row.undone_by,
                    reason: row.undo_reason,
                }),
                version: row.version,
                created_at: row.created_at,
            })
            .map(|purchase| purchase.with_fiscal_note(fiscal_note))
            .map_err(corrupt)
        })
        .collect()
}

/// The supplier was forgotten: every reason typed in his purchases goes with him, and nothing else.
pub(super) async fn forget_reasons(
    conn: &mut PgConnection,
    company_id: Uuid,
    supplier_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "WITH theirs AS (
           SELECT id FROM finance.input_purchases WHERE company_id = $1 AND supplier_id = $2
         ), undone AS (
           UPDATE finance.input_purchases p SET undo_reason = $3
           FROM theirs WHERE p.id = theirs.id AND p.undo_reason IS NOT NULL
         ), received AS (
           UPDATE finance.input_receipts r
           SET excess_reason = CASE WHEN r.excess_reason IS NOT NULL THEN $3 END,
               undo_reason = CASE WHEN r.undo_reason IS NOT NULL THEN $3 END
           FROM theirs
           WHERE r.input_purchase_id = theirs.id AND r.company_id = $1
             AND num_nonnulls(r.excess_reason, r.undo_reason) > 0
         )
         UPDATE finance.input_purchase_closings c
         SET reason = $3, reopen_reason = CASE WHEN c.reopen_reason IS NOT NULL THEN $3 END
         FROM theirs
         WHERE c.input_purchase_id = theirs.id AND c.company_id = $1",
    )
    .bind(company_id)
    .bind(supplier_id)
    .bind(FORGOTTEN_REASON)
    .execute(conn)
    .await?;
    Ok(())
}

pub struct PgInputPurchaseRepository {
    pool: PgPool,
}

impl PgInputPurchaseRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl InputPurchaseRepository for PgInputPurchaseRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<InputPurchase>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, InputPurchaseRow>(concat!(
            select_input_purchases!(),
            " WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        Ok(assemble(&mut conn, rows).await?.into_iter().next())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<InputPurchase>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, InputPurchaseRow>(concat!(
            select_input_purchases!(),
            " WHERE p.company_id = $1 AND p.id = ANY($2) ORDER BY p.id"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&mut *conn)
        .await?;
        assemble(&mut conn, rows).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, InputPurchaseRow>(concat!(
            select_input_purchases!(),
            filter_input_purchases!(),
            " ORDER BY p.purchased_on DESC, p.created_at DESC, p.id DESC LIMIT $11 OFFSET $12"
        ))
        .bind(company_id)
        .bind(filter.supplier_id)
        .bind(filter.product_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.in_barter)
        .bind(filter.alike_supplier_id)
        .bind(filter.alike_category_id)
        .bind(filter.pending_delivery)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.input_purchases p",
            filter_input_purchases!()
        ))
        .bind(company_id)
        .bind(filter.supplier_id)
        .bind(filter.product_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.in_barter)
        .bind(filter.alike_supplier_id)
        .bind(filter.alike_category_id)
        .bind(filter.pending_delivery)
        .fetch_one(&mut *conn)
        .await?;
        let items = assemble(&mut conn, rows).await?;
        Ok(Page { items, total })
    }

    async fn has_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.input_purchases
             WHERE company_id = $1 AND freight_id = $2 AND status = 'registered')",
        )
        .bind(company_id)
        .bind(freight_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn has_undone_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.input_purchases
             WHERE company_id = $1 AND freight_id = $2 AND status <> 'registered')",
        )
        .bind(company_id)
        .bind(freight_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn barter_contracts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT input_purchase_id, contract_id FROM finance.barter_purchases
             WHERE company_id = $1 AND input_purchase_id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn deliveries(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Deliveries>, RepositoryError> {
        let received = sqlx::query_as::<_, ReceivedLineRow>(
            "SELECT r.input_purchase_id, r.id, r.received_on, r.received_by, r.created_at,
                    r.excess_reason, r.undone_at, r.undone_by, r.undo_reason,
                    i.line, i.quantity, i.excess, i.cost
             FROM finance.input_receipts r
             JOIN finance.input_receipt_items i ON i.input_receipt_id = r.id
             WHERE r.company_id = $1 AND r.input_purchase_id = ANY($2)
             ORDER BY r.received_on, r.created_at, r.id, i.line",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let closed = sqlx::query_as::<_, ClosingRow>(
            "SELECT input_purchase_id, id, line, quantity, cost, reason, closed_by, closed_at,
                    reopened_at, reopened_by, reopen_reason
             FROM finance.input_purchase_closings
             WHERE company_id = $1 AND input_purchase_id = ANY($2)
             ORDER BY closed_at, id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;

        let mut deliveries: HashMap<Uuid, Deliveries> = HashMap::new();
        for row in received {
            let item = InputReceiptItem {
                line: row.line,
                quantity: row.quantity,
                excess: row.excess,
                cost: row.cost,
            };
            let receipts = &mut deliveries
                .entry(row.input_purchase_id)
                .or_default()
                .receipts;
            match receipts.last_mut() {
                Some(receipt) if receipt.id == row.id => receipt.items.push(item),
                _ => receipts.push(InputReceipt {
                    id: row.id,
                    received_on: row.received_on,
                    received_by: row.received_by,
                    created_at: row.created_at,
                    excess_reason: row.excess_reason,
                    items: vec![item],
                    undone: row.undone_at.map(|at| InputUndo {
                        at,
                        by: row.undone_by,
                        reason: row.undo_reason,
                    }),
                }),
            }
        }
        for row in closed {
            deliveries
                .entry(row.input_purchase_id)
                .or_default()
                .closings
                .push(InputPurchaseClosing {
                    id: row.id,
                    line: row.line,
                    quantity: row.quantity,
                    cost: row.cost,
                    reason: Some(row.reason),
                    closed_by: row.closed_by,
                    closed_at: row.closed_at,
                    reopened: row.reopened_at.map(|at| InputUndo {
                        at,
                        by: row.reopened_by,
                        reason: row.reopen_reason,
                    }),
                });
        }
        Ok(deliveries)
    }
}
