use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::sale_repository::{SaleRow, assemble};
use crate::application::queries::operation::OperationKind;
use crate::application::queries::sale::{
    SaleSummary, SaleSummaryFreight, SaleSummaryInstallment, SaleSummaryItem,
};

pub async fn find_sales(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<SaleSummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = pool.acquire().await?;
    let rows = sqlx::query_as::<_, SaleRow>(
        "SELECT s.id, s.company_id, s.movement_id, s.movement_kind, s.ticket_id, s.buyer_id,
                s.product_id, s.quantity, s.sold_on, s.occurred_at, s.harvest_id, s.price_per_sack,
                s.contract_id, s.status, s.version, s.created_at
         FROM finance.sales s
         WHERE s.company_id = $1 AND s.id = ANY($2)
         ORDER BY s.sold_on, s.id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let sales = assemble(&mut conn, rows).await?;

    let installment_rows: Vec<(Uuid, NaiveDate, i64)> = sqlx::query_as(
        "SELECT t.origin_id, i.due_on, i.amount
         FROM finance.titles t
         JOIN finance.installments i ON i.title_id = t.id
         WHERE t.company_id = $1 AND t.origin = 'sale' AND t.origin_id = ANY($2)
           AND t.deleted_at IS NULL
         ORDER BY t.origin_id, i.number",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut installments: HashMap<Uuid, Vec<SaleSummaryInstallment>> = HashMap::new();
    for (sale_id, due_on, amount) in installment_rows {
        installments
            .entry(sale_id)
            .or_default()
            .push(SaleSummaryInstallment { due_on, amount });
    }

    let fixation_ids: Vec<Uuid> = sales
        .iter()
        .flat_map(|sale| sale.fixation_items().filter_map(|item| item.fixation_id()))
        .collect();
    let fixation_due: HashMap<Uuid, NaiveDate> = if fixation_ids.is_empty() {
        HashMap::new()
    } else {
        let rows: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT t.origin_id, MIN(i.due_on)
             FROM finance.titles t
             JOIN finance.installments i ON i.title_id = t.id
             WHERE t.company_id = $1 AND t.origin = 'fixation' AND t.origin_id = ANY($2)
               AND t.deleted_at IS NULL
             GROUP BY t.origin_id",
        )
        .bind(company_id)
        .bind(&fixation_ids)
        .fetch_all(&mut *conn)
        .await?;
        rows.into_iter().collect()
    };

    let ticket_ids: Vec<Uuid> = sales.iter().filter_map(|sale| sale.ticket_id()).collect();
    let freights: HashMap<Uuid, SaleSummaryFreight> = if ticket_ids.is_empty() {
        HashMap::new()
    } else {
        let rows: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT ON (ticket_id) ticket_id, terms, carrier_id
             FROM finance.freights
             WHERE company_id = $1 AND ticket_id = ANY($2) AND deleted_at IS NULL
             ORDER BY ticket_id, created_at DESC, id DESC",
        )
        .bind(company_id)
        .bind(&ticket_ids)
        .fetch_all(&mut *conn)
        .await?;
        rows.into_iter()
            .map(|(ticket_id, terms, carrier_id)| {
                (ticket_id, SaleSummaryFreight { terms, carrier_id })
            })
            .collect()
    };

    Ok(sales
        .into_iter()
        .map(|sale| {
            let items: Vec<SaleSummaryItem> = sale
                .items()
                .iter()
                .filter_map(|item| {
                    Some(SaleSummaryItem {
                        quantity: item.quantity(),
                        price_per_sack: item.price_per_sack()?,
                        value: item.value()?,
                    })
                })
                .collect();
            let fixation_installments: Vec<SaleSummaryInstallment> = sale
                .fixation_items()
                .filter_map(|item| {
                    Some(SaleSummaryInstallment {
                        due_on: *fixation_due.get(&item.fixation_id()?)?,
                        amount: item.value()?,
                    })
                })
                .collect();
            SaleSummary {
                id: sale.id(),
                buyer_id: sale.buyer_id(),
                product_id: sale.product_id(),
                quantity: sale.quantity(),
                sold_on: sale.sold_on(),
                ticket_id: sale.ticket_id(),
                status: sale.status().as_str().to_string(),
                fully_priced: sale.is_fully_priced(),
                value: items.iter().map(|item| item.value).sum(),
                items,
                installments: if sale.is_priced_by_fixations() {
                    fixation_installments
                } else {
                    installments.remove(&sale.id()).unwrap_or_default()
                },
                freight: sale
                    .ticket_id()
                    .and_then(|ticket_id| freights.get(&ticket_id).cloned()),
            }
        })
        .collect())
}

pub async fn find_operation_ids(
    pool: &PgPool,
    company_id: Uuid,
    kind: OperationKind,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let query = match kind {
        OperationKind::Purchase => {
            "SELECT id FROM finance.purchases WHERE company_id = $1 AND id = ANY($2) ORDER BY id"
        }
        OperationKind::Sale => {
            "SELECT id FROM finance.sales WHERE company_id = $1 AND id = ANY($2) ORDER BY id"
        }
        OperationKind::InputPurchase => {
            "SELECT id FROM finance.input_purchases WHERE company_id = $1 AND id = ANY($2)
             ORDER BY id"
        }
        OperationKind::Freight => {
            "SELECT id FROM finance.freights
             WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL ORDER BY id"
        }
    };
    Ok(sqlx::query_scalar(query)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?)
}
