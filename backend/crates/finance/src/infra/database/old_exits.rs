//! What `inventory` asks for its list of old exits (#175): the company's figures with some of its loads
//! in another harvest, and the grain its harvest closings keep.
use std::collections::HashMap;

use shared_kernel::{DomainError, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::dashboard_queries::{HarvestTradeTotals, TradedTotals, find_harvest_trade_totals};
use super::figure_rules::counted_sales;
use crate::enterprise::value_objects::harvest_position::{HarvestPosition, Traded};
use crate::enterprise::value_objects::money::cents;

/// The products of the company's own loads, whatever became of each: the only ones asked for.
macro_rules! loaded_products {
    () => {
        "SELECT product_id FROM finance.sales WHERE company_id = $1
         UNION
         SELECT product_id FROM finance.company_withdrawals WHERE company_id = $1"
    };
}

const MOVED_SALES: &str = concat!(
    "SELECT s.movement_id, s.harvest_id, s.product_id, SUM(i.quantity)::bigint AS quantity,
            COALESCE(SUM(i.quantity) FILTER (WHERE i.value IS NOT NULL), 0)::bigint
              AS priced_quantity,
            COALESCE(SUM(i.value), 0)::bigint AS priced_value
     ",
    counted_sales!(),
    " AND s.movement_id = ANY($2)
     GROUP BY s.id"
);

const CLOSING_STOCKS: &str = concat!(
    "SELECT c.harvest_id, l.product_id, COALESCE(p.company_stock, 0)
     FROM finance.harvest_closings c
     CROSS JOIN (",
    loaded_products!(),
    ") l
     LEFT JOIN finance.harvest_closing_products p
       ON p.closing_id = c.id AND p.product_id = l.product_id
     WHERE c.company_id = $1 AND c.harvest_id = ANY($2) AND c.reopened_at IS NULL"
);

/// What the company sold of a product in a harvest, in grams, and its gross result, in cents, now
/// and with the loads moved. A result is `None` without a priced purchase and a priced sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestSales {
    pub sold_before: i64,
    pub sold_after: i64,
    pub gross_result_before: Option<i64>,
    pub gross_result_after: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct MovedSale {
    movement_id: Uuid,
    harvest_id: Option<Uuid>,
    product_id: Uuid,
    quantity: i64,
    priced_quantity: i64,
    priced_value: i64,
}

/// "Vendido" and "Resultado bruto" of the harvest position, by harvest and product, as they are and
/// as if the sale of each movement in `moved` were of the harvest beside it, `None` for sem safra.
/// Each of `harvest_ids` has every product the company ever loaded, 0 without a sale.
pub async fn find_results_with_sales_moved(
    pool: &PgPool,
    company_id: Uuid,
    harvest_ids: &[Uuid],
    moved: &[(Uuid, Option<Uuid>)],
) -> Result<HashMap<(Uuid, Uuid), HarvestSales>, RepositoryError> {
    let movement_ids: Vec<Uuid> = moved.iter().map(|(movement_id, _)| *movement_id).collect();
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let products: Vec<Uuid> = sqlx::query_scalar(loaded_products!())
        .bind(company_id)
        .fetch_all(&mut *tx)
        .await?;
    let trades = find_harvest_trade_totals(&mut tx, company_id, harvest_ids).await?;
    let sales: Vec<MovedSale> = sqlx::query_as(MOVED_SALES)
        .bind(company_id)
        .bind(&movement_ids)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;

    let mut places: HashMap<(Uuid, Uuid), [HarvestTradeTotals; 2]> = HashMap::new();
    for harvest_id in harvest_ids {
        let traded = trades.get(harvest_id);
        for product_id in &products {
            let now = traded.and_then(|by_product| by_product.get(product_id));
            let now = now.copied().unwrap_or_default();
            places.insert((*harvest_id, *product_id), [now, now]);
        }
    }
    let sales: HashMap<Uuid, MovedSale> = sales
        .into_iter()
        .map(|sale| (sale.movement_id, sale))
        .collect();
    for (movement_id, target) in moved {
        let Some(sale) = sales.get(movement_id) else {
            continue;
        };
        for (harvest_id, sign) in [(sale.harvest_id, -1_i128), (*target, 1)] {
            if let Some(harvest_id) = harvest_id
                && let Some([_, after]) = places.get_mut(&(harvest_id, sale.product_id))
            {
                after.sold.quantity += sign * i128::from(sale.quantity);
                after.sold.priced_quantity += sign * i128::from(sale.priced_quantity);
                after.sold.priced_value += sign * i128::from(sale.priced_value);
            }
        }
    }
    places
        .into_iter()
        .map(|(place, [before, after])| {
            let (sold_before, gross_result_before) = figures(before)?;
            let (sold_after, gross_result_after) = figures(after)?;
            Ok((
                place,
                HarvestSales {
                    sold_before,
                    sold_after,
                    gross_result_before,
                    gross_result_after,
                },
            ))
        })
        .collect::<Result<_, DomainError>>()
        .map_err(corrupt)
}

fn figures(totals: HarvestTradeTotals) -> Result<(i64, Option<i64>), DomainError> {
    let position = HarvestPosition {
        bought: traded(totals.bought)?,
        sold: traded(totals.sold)?,
        ..HarvestPosition::default()
    };
    Ok((position.sold.quantity(), position.gross_result()))
}

fn traded(totals: TradedTotals) -> Result<Traded, DomainError> {
    let mut traded = Traded::default();
    traded.add(
        cents(totals.priced_quantity)?,
        Some(cents(totals.priced_value)?),
    )?;
    traded.add(cents(totals.quantity - totals.priced_quantity)?, None)?;
    Ok(traded)
}

/// The company's own grain the closing in force of each of `harvest_ids` keeps, in grams, by
/// harvest and product the company ever loaded: 0 for one the closing doesn't list. A harvest
/// without a closing in force is absent.
pub async fn find_closing_stocks(
    pool: &PgPool,
    company_id: Uuid,
    harvest_ids: &[Uuid],
) -> Result<HashMap<(Uuid, Uuid), i64>, RepositoryError> {
    let stocks: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(CLOSING_STOCKS)
        .bind(company_id)
        .bind(harvest_ids)
        .fetch_all(pool)
        .await?;
    Ok(stocks
        .into_iter()
        .map(|(harvest_id, product_id, stock)| ((harvest_id, product_id), stock))
        .collect())
}
