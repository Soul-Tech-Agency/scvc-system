use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::credit_card_repository::company_bills;
use super::figure_rules::{
    account_balance, counted_accounts, counted_purchases, counted_sales, is_card_with_bills,
    is_own_category,
};
use super::title_repository::filtered_sql;
use crate::application::repositories::traits::title_repository::TitleFilter;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, cents, round_div};
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::title_kind::TitleKind;

type ByHarvest<V> = HashMap<Uuid, HashMap<Uuid, V>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountName {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryName {
    pub id: Uuid,
    pub name: String,
    pub kind: CategoryKind,
    pub is_payroll: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TitleAmounts {
    pub open_amount: i64,
    pub overdue_amount: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DashboardTitleTotals {
    pub receivable: TitleAmounts,
    pub payable: TitleAmounts,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractOpenQuantities {
    pub to_deliver: i64,
    pub to_receive: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TradedTotals {
    pub quantity: i128,
    pub priced_quantity: i128,
    pub priced_value: i128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HarvestTradeTotals {
    pub bought: TradedTotals,
    pub sold: TradedTotals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThirdPartyBalance {
    pub product_id: Uuid,
    pub owner_id: Uuid,
    pub quantity: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReceivingCapacityTotals {
    pub total: Option<i64>,
    pub per_product: HashMap<Uuid, i64>,
    pub missing_board_prices: Vec<Uuid>,
}

/// Why one account has no balance to show. A credit card's own account has bills instead: what the
/// card owes is `find_cards_owed_total`, already in "A pagar em aberto" (ADR 0053 D11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountProblem {
    NotFound,
    CardHasBills,
}

impl AccountProblem {
    pub(super) fn of(
        account_id: Option<Uuid>,
        accounts: i64,
        has_bills: bool,
    ) -> Result<(), AccountProblem> {
        match account_id {
            Some(_) if has_bills => Err(Self::CardHasBills),
            Some(_) if accounts == 0 => Err(Self::NotFound),
            _ => Ok(()),
        }
    }
}

const ACCOUNT_BALANCE_TOTAL: &str = concat!(
    "SELECT count(*), ",
    is_card_with_bills!("$2"),
    ", COALESCE(SUM(",
    account_balance!(),
    "), 0)::bigint
     FROM (",
    counted_accounts!(),
    ") a
     WHERE a.deleted_at IS NULL AND ($2::uuid IS NULL OR a.id = $2)"
);

const CATEGORY_NAMES: &str = concat!(
    "SELECT c.id, c.name, c.kind, c.is_payroll FROM finance.categories c
     WHERE c.company_id = $1 AND c.deleted_at IS NULL AND ",
    is_own_category!(),
    " ORDER BY c.name, c.id"
);

const TITLE_TOTALS_TAIL: &str = concat!(
    company_bills!(),
    " SELECT t.kind, SUM(f.open_amount)::bigint, SUM(f.overdue_amount)::bigint
      FROM filtered f JOIN finance.titles t ON t.id = f.id
      GROUP BY t.kind
      UNION ALL
      SELECT 'payable', COALESCE(SUM(open_amount), 0)::bigint,
             COALESCE(SUM(open_amount) FILTER (WHERE due_on < $9), 0)::bigint
      FROM bills WHERE $8::date IS NULL OR due_on <= $8"
);

const UNSIGNED_CONTRACTS: &str = "SELECT count(*) FROM finance.contracts c
     WHERE c.company_id = $1 AND c.deleted_at IS NULL
       AND NOT EXISTS (
         SELECT 1 FROM finance.contract_attachments a
         WHERE a.contract_id = c.id AND a.removed_at IS NULL)";

const CONTRACT_OPEN_QUANTITIES: &str = "WITH open_contracts AS (
       SELECT id, harvest_id, product_id, kind, quantity FROM finance.contracts
       WHERE company_id = $1 AND harvest_id = ANY($2) AND closed_at IS NULL AND deleted_at IS NULL
     ), moved AS (
       SELECT contract_id, SUM(quantity) AS quantity FROM (
         SELECT p.contract_id, i.quantity
         FROM finance.purchases p JOIN finance.purchase_items i ON i.purchase_id = p.id
         WHERE p.company_id = $1 AND p.status <> 'canceled'
           AND p.contract_id IN (SELECT id FROM open_contracts)
         UNION ALL
         SELECT a.contract_id, a.quantity
         FROM finance.sale_allocations a
         JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
         WHERE a.company_id = $1 AND a.ended_at IS NULL AND s.status <> 'canceled'
           AND a.contract_id IN (SELECT id FROM open_contracts)
       ) parts GROUP BY contract_id
     )
     SELECT c.harvest_id, c.product_id,
            COALESCE(SUM(GREATEST(c.quantity - COALESCE(m.quantity, 0), 0))
              FILTER (WHERE c.kind = 'sale'), 0)::bigint AS to_deliver,
            COALESCE(SUM(GREATEST(c.quantity - COALESCE(m.quantity, 0), 0))
              FILTER (WHERE c.kind = 'purchase'), 0)::bigint AS to_receive
     FROM open_contracts c LEFT JOIN moved m ON m.contract_id = c.id
     GROUP BY c.harvest_id, c.product_id";

const HARVEST_TRADE_TOTALS: &str = concat!(
    "WITH trades AS (
       SELECT p.harvest_id, p.product_id, true AS bought, i.quantity, i.value
       ",
    counted_purchases!(),
    " AND p.harvest_id = ANY($2)
       UNION ALL
       SELECT s.harvest_id, s.product_id, false, i.quantity, i.value
       ",
    counted_sales!(),
    " AND s.harvest_id = ANY($2)
     )
     SELECT harvest_id, product_id, bought, SUM(quantity)::bigint,
            COALESCE(SUM(quantity) FILTER (WHERE value IS NOT NULL), 0)::bigint,
            COALESCE(SUM(value), 0)::bigint
     FROM trades GROUP BY harvest_id, product_id, bought"
);

const RECEIVING_CAPACITY_TOTALS: &str = "WITH cash AS (
       SELECT COALESCE(SUM(CASE WHEN has_bills THEN LEAST(balance, 0) ELSE balance END), 0)
                AS amount
       FROM (
         SELECT k.card_id IS NOT NULL AS has_bills, a.opening_balance + COALESCE((
                  SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                  FROM finance.transactions t
                  WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0) AS balance
         FROM finance.accounts a
         LEFT JOIN finance.credit_cards k ON k.account_id = a.id
         WHERE a.company_id = $1 AND a.deleted_at IS NULL
       ) balances
     ), titles AS (
       SELECT COALESCE(SUM(CASE WHEN t.kind = 'receivable' THEN i.amount - i.settled
                                ELSE i.settled - i.amount END), 0) AS amount
       FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
       WHERE t.company_id = $1 AND t.deleted_at IS NULL
         AND (t.kind = 'receivable' AND t.origin IN ('sale', 'fixation')
              OR t.kind = 'payable' AND t.origin = 'purchase')
     ), sale_contracts AS (
       SELECT id, pricing, quantity, price_per_sack FROM finance.contracts
       WHERE company_id = $1 AND kind = 'sale' AND closed_at IS NULL AND deleted_at IS NULL
     ), to_deliver AS (
       SELECT COALESCE(SUM(div(GREATEST(quantity - moved, 0) * price_per_sack + 30000, 60000)), 0)
                AS amount
       FROM (
         SELECT c.quantity, c.price_per_sack, COALESCE((
                  SELECT SUM(a.quantity)
                  FROM finance.sale_allocations a
                  JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
                  WHERE a.contract_id = c.id AND a.company_id = $1 AND a.ended_at IS NULL
                    AND s.status <> 'canceled'), 0) AS moved
         FROM sale_contracts c WHERE c.pricing = 'fixed'
         UNION ALL
         SELECT x.quantity, x.price_per_sack, COALESCE((
                  SELECT SUM(i.quantity)
                  FROM finance.sale_items i JOIN finance.sales s ON s.id = i.sale_id
                  WHERE i.fixation_id = x.id AND s.company_id = $1
                    AND s.status <> 'canceled'), 0)
         FROM finance.fixations x JOIN sale_contracts c ON c.id = x.contract_id
         WHERE x.company_id = $1 AND c.pricing = 'to_be_fixed'
       ) parts
     ), board AS (
       SELECT DISTINCT ON (product_id) product_id, price_per_sack
       FROM finance.board_prices
       WHERE company_id = $1 AND effective_at <= $2
       ORDER BY product_id, effective_at DESC, id DESC
     ), owed AS (
       SELECT 'third_party' AS source, b.product_id, SUM(b.quantity) AS quantity
       FROM unnest($3::uuid[], $4::uuid[], $5::bigint[]) AS b (product_id, owner_id, quantity)
       WHERE b.quantity > 0
         AND NOT EXISTS (
           SELECT 1 FROM finance.settings_shareholders h
           WHERE h.company_id = $1 AND h.partner_id = b.owner_id)
         AND NOT EXISTS (
           SELECT 1 FROM finance.service_contracts v
           WHERE v.company_id = $1 AND v.partner_id = b.owner_id AND v.product_id = b.product_id
             AND v.closed_at IS NULL AND v.deleted_at IS NULL)
       GROUP BY b.product_id
       UNION ALL
       SELECT 'pending', p.product_id, SUM(i.quantity)
       FROM finance.purchases p
       JOIN finance.purchase_items i ON i.purchase_id = p.id AND i.line = 1
       WHERE p.company_id = $1 AND p.status = 'pending'
       GROUP BY p.product_id
     )
     SELECT ((SELECT amount FROM cash) + (SELECT amount FROM titles)
             + (SELECT amount FROM to_deliver)
             - (SELECT COALESCE(SUM(div(o.quantity * b.price_per_sack + 30000, 60000)), 0)
                FROM owed o JOIN board b USING (product_id)))::bigint AS capacity,
            ARRAY(SELECT DISTINCT o.product_id FROM owed o
                  WHERE o.product_id NOT IN (SELECT product_id FROM board)
                  ORDER BY o.product_id) AS missing,
            ARRAY(SELECT product_id FROM board ORDER BY product_id) AS products,
            ARRAY(SELECT price_per_sack FROM board ORDER BY product_id) AS prices";

pub async fn find_account_names(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<AccountName>, RepositoryError> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT a.id, a.name FROM finance.accounts a
         WHERE a.company_id = $1 AND a.deleted_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = a.id)
         ORDER BY a.name, a.id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| AccountName { id, name })
        .collect())
}

pub async fn find_category_names(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<CategoryName>, RepositoryError> {
    let rows: Vec<(Uuid, String, String, bool)> = sqlx::query_as(CATEGORY_NAMES)
        .bind(company_id)
        .fetch_all(pool)
        .await?;
    rows.into_iter()
        .map(|(id, name, kind, is_payroll)| {
            Ok(CategoryName {
                id,
                name,
                kind: kind.parse().map_err(corrupt)?,
                is_payroll,
            })
        })
        .collect()
}

pub async fn find_account_balance_total(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Option<Uuid>,
) -> Result<Result<i64, AccountProblem>, RepositoryError> {
    let (accounts, has_bills, balance): (i64, bool, i64) = sqlx::query_as(ACCOUNT_BALANCE_TOTAL)
        .bind(company_id)
        .bind(account_id)
        .fetch_one(conn)
        .await?;
    Ok(AccountProblem::of(account_id, accounts, has_bills).map(|()| balance))
}

/// "Total devido nos cartões" (ADR 0053 D11): card by card, never below zero.
pub async fn find_cards_owed_total(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(SUM(GREATEST(-(a.opening_balance + COALESCE((
                  SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                  FROM finance.transactions t
                  WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0)), 0)), 0)::bigint
         FROM finance.credit_cards k JOIN finance.accounts a ON a.id = k.account_id
         WHERE k.company_id = $1 AND a.deleted_at IS NULL",
    )
    .bind(company_id)
    .fetch_one(conn)
    .await?)
}

/// Whether the company has a credit card that was not removed.
pub async fn has_credit_card(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM finance.credit_cards k
                        JOIN finance.accounts a ON a.id = k.account_id
                        WHERE k.company_id = $1 AND a.deleted_at IS NULL)",
    )
    .bind(company_id)
    .fetch_one(conn)
    .await?)
}

/// The payable side has the credit cards' bills too (ADR 0053 D6).
pub async fn find_title_totals(
    conn: &mut PgConnection,
    company_id: Uuid,
    due_until: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<DashboardTitleTotals, RepositoryError> {
    let filter = TitleFilter {
        due: DatePeriod::new(None, due_until).map_err(corrupt)?,
        ..TitleFilter::default()
    };
    let rows: Vec<(String, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(filtered_sql(
        &filter,
        TITLE_TOTALS_TAIL,
        12,
    )))
    .bind(company_id)
    .bind(None::<&str>)
    .bind(None::<Uuid>)
    .bind(None::<Uuid>)
    .bind(None::<&str>)
    .bind(None::<Uuid>)
    .bind(filter.due.from())
    .bind(filter.due.to())
    .bind(today)
    .bind(None::<&str>)
    .bind(None::<Uuid>)
    .fetch_all(conn)
    .await?;
    let mut totals = DashboardTitleTotals::default();
    for (kind, open_amount, overdue_amount) in rows {
        let amounts = match kind.parse::<TitleKind>().map_err(corrupt)? {
            TitleKind::Receivable => &mut totals.receivable,
            TitleKind::Payable => &mut totals.payable,
        };
        amounts.open_amount += open_amount;
        amounts.overdue_amount += overdue_amount;
    }
    Ok(totals)
}

pub async fn find_contract_open_quantities(
    conn: &mut PgConnection,
    company_id: Uuid,
    harvest_ids: &[Uuid],
) -> Result<ByHarvest<ContractOpenQuantities>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, i64, i64)> = sqlx::query_as(CONTRACT_OPEN_QUANTITIES)
        .bind(company_id)
        .bind(harvest_ids)
        .fetch_all(conn)
        .await?;
    let mut quantities: ByHarvest<ContractOpenQuantities> = HashMap::new();
    for (harvest_id, product_id, to_deliver, to_receive) in rows {
        quantities.entry(harvest_id).or_default().insert(
            product_id,
            ContractOpenQuantities {
                to_deliver,
                to_receive,
            },
        );
    }
    Ok(quantities)
}

pub async fn count_unsigned_contracts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(UNSIGNED_CONTRACTS)
        .bind(company_id)
        .fetch_one(conn)
        .await?)
}

pub async fn find_harvest_trade_totals(
    conn: &mut PgConnection,
    company_id: Uuid,
    harvest_ids: &[Uuid],
) -> Result<ByHarvest<HarvestTradeTotals>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, bool, i64, i64, i64)> = sqlx::query_as(HARVEST_TRADE_TOTALS)
        .bind(company_id)
        .bind(harvest_ids)
        .fetch_all(conn)
        .await?;
    let mut totals: ByHarvest<HarvestTradeTotals> = HashMap::new();
    for (harvest_id, product_id, bought, quantity, priced_quantity, priced_value) in rows {
        let product = totals
            .entry(harvest_id)
            .or_default()
            .entry(product_id)
            .or_default();
        let side = if bought {
            &mut product.bought
        } else {
            &mut product.sold
        };
        *side = TradedTotals {
            quantity: quantity.into(),
            priced_quantity: priced_quantity.into(),
            priced_value: priced_value.into(),
        };
    }
    Ok(totals)
}

pub async fn find_receiving_capacity_totals(
    conn: &mut PgConnection,
    company_id: Uuid,
    third_party: &[ThirdPartyBalance],
    at: DateTime<Utc>,
) -> Result<ReceivingCapacityTotals, RepositoryError> {
    let product_ids: Vec<Uuid> = third_party.iter().map(|b| b.product_id).collect();
    let owner_ids: Vec<Uuid> = third_party.iter().map(|b| b.owner_id).collect();
    let quantities: Vec<i64> = third_party.iter().map(|b| b.quantity).collect();
    let (capacity, missing, products, prices): (i64, Vec<Uuid>, Vec<Uuid>, Vec<i64>) =
        sqlx::query_as(RECEIVING_CAPACITY_TOTALS)
            .bind(company_id)
            .bind(at)
            .bind(product_ids)
            .bind(owner_ids)
            .bind(quantities)
            .fetch_one(conn)
            .await?;
    if !missing.is_empty() {
        return Ok(ReceivingCapacityTotals {
            missing_board_prices: missing,
            ..ReceivingCapacityTotals::default()
        });
    }
    let per_product = products
        .into_iter()
        .zip(prices)
        .map(|(product_id, price)| {
            cents(round_div(
                i128::from(capacity) * GRAMS_PER_SACK,
                i128::from(price),
            ))
            .map(|quantity| (product_id, quantity))
            .map_err(corrupt)
        })
        .collect::<Result<_, _>>()?;
    Ok(ReceivingCapacityTotals {
        total: Some(capacity),
        per_product,
        missing_board_prices: missing,
    })
}
