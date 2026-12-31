use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::credit_card_repository::company_bills;
use super::figure_rules::{
    account_balance, counted_accounts, counted_purchases, counted_sales, is_card_with_bills,
    is_open, is_own_category, is_past_due, is_payroll_title, left_value, open_amount, open_credits,
    owed_mark, still_owed,
};
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, cents, round_div};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::value_left::ValueLeft;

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct InterestAndDiscountTotals {
    pub interest_paid: i64,
    pub interest_received: i64,
    pub discount_obtained: i64,
    pub discount_given: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractOpenQuantities {
    pub to_deliver: i64,
    pub to_receive: i64,
    /// What is left of the contracts by value, in no quantity above.
    pub to_deliver_by_value: ValueLeft,
    pub to_receive_by_value: ValueLeft,
}

#[derive(sqlx::FromRow)]
struct ContractOpenRow {
    harvest_id: Uuid,
    product_id: Uuid,
    to_deliver: i64,
    to_receive: i64,
    sales_by_value: i64,
    sales_left: i64,
    purchases_by_value: i64,
    purchases_left: i64,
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

pub(super) const TITLE_TOTALS: &str = concat!(
    "WITH owed AS (
       SELECT t.kind, ",
    open_amount!(),
    " AS amount, ",
    is_past_due!("$3"),
    " AS overdue
       FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
       WHERE t.company_id = $1 AND t.deleted_at IS NULL AND ",
    is_open!(),
    owed_mark!(),
    "
         AND ($2::date IS NULL OR EXISTS (
           SELECT 1 FROM finance.installments d WHERE d.title_id = t.id AND d.due_on <= $2))
     )",
    company_bills!(),
    " SELECT kind, SUM(amount)::bigint, COALESCE(SUM(amount) FILTER (WHERE overdue), 0)::bigint
      FROM owed GROUP BY kind
      UNION ALL
      SELECT 'payable', COALESCE(SUM(open_amount), 0)::bigint,
             COALESCE(SUM(open_amount) FILTER (WHERE due_on < $3), 0)::bigint
      FROM bills WHERE $2::date IS NULL OR due_on <= $2"
);

const INTEREST_AND_DISCOUNTS: &str = concat!(
    "SELECT COALESCE(SUM(s.interest) FILTER (WHERE t.kind = 'payable'), 0)::bigint
              AS interest_paid,
            COALESCE(SUM(s.interest) FILTER (WHERE t.kind = 'receivable'), 0)::bigint
              AS interest_received,
            COALESCE(SUM(s.discount) FILTER (WHERE t.kind = 'payable'), 0)::bigint
              AS discount_obtained,
            COALESCE(SUM(s.discount) FILTER (WHERE t.kind = 'receivable'), 0)::bigint
              AS discount_given
     FROM finance.settlements s
     JOIN finance.titles t ON t.id = s.title_id
     JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
     WHERE s.company_id = $1 AND s.deleted_at IS NULL
       AND t.company_id = $1 AND t.deleted_at IS NULL
       AND s.settled_on >= $2 AND s.settled_on < $3
       AND ($4 OR NOT ",
    is_payroll_title!(),
    ")"
);

const UNSIGNED_CONTRACTS: &str = "SELECT count(*) FROM finance.contracts c
     WHERE c.company_id = $1 AND c.deleted_at IS NULL
       AND NOT EXISTS (
         SELECT 1 FROM finance.contract_attachments a
         WHERE a.contract_id = c.id AND a.removed_at IS NULL)";

const CONTRACT_OPEN_QUANTITIES: &str = concat!(
    "WITH open_contracts AS (
       SELECT c.id, c.harvest_id, c.product_id, c.kind, c.quantity, ",
    left_value!("c"),
    " AS left_value
       FROM finance.contracts c
       WHERE c.company_id = $1 AND c.harvest_id = ANY($2) AND c.closed_at IS NULL
         AND c.deleted_at IS NULL
     ), moved AS (
       SELECT contract_id, SUM(quantity) AS quantity FROM (
         SELECT p.contract_id, i.quantity
         FROM finance.purchases p JOIN finance.purchase_items i ON i.purchase_id = p.id
         WHERE p.company_id = $1 AND p.status NOT IN ('canceled', 'reverted')
           AND p.contract_id IN (SELECT id FROM open_contracts)
         UNION ALL
         SELECT a.contract_id, a.quantity
         FROM finance.sale_allocations a
         JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
         WHERE a.company_id = $1 AND a.ended_at IS NULL AND s.status <> 'canceled'
           AND (s.status <> 'reverted' OR a.quantity < s.quantity)
           AND a.contract_id IN (SELECT id FROM open_contracts)
       ) parts GROUP BY contract_id
     )
     SELECT c.harvest_id, c.product_id,
            COALESCE(SUM(GREATEST(c.quantity - COALESCE(m.quantity, 0), 0))
              FILTER (WHERE c.kind = 'sale'), 0)::bigint AS to_deliver,
            COALESCE(SUM(GREATEST(c.quantity - COALESCE(m.quantity, 0), 0))
              FILTER (WHERE c.kind = 'purchase'), 0)::bigint AS to_receive,
            COUNT(*) FILTER (WHERE c.kind = 'sale' AND c.left_value > 0) AS sales_by_value,
            COALESCE(SUM(c.left_value) FILTER (WHERE c.kind = 'sale'), 0)::bigint AS sales_left,
            COUNT(*) FILTER (WHERE c.kind = 'purchase' AND c.left_value > 0) AS purchases_by_value,
            COALESCE(SUM(c.left_value) FILTER (WHERE c.kind = 'purchase'), 0)::bigint
              AS purchases_left
     FROM open_contracts c LEFT JOIN moved m ON m.contract_id = c.id
     GROUP BY c.harvest_id, c.product_id"
);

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

pub(super) const RECEIVING_CAPACITY_TOTALS: &str = concat!(
    "WITH cash AS (
       SELECT COALESCE($6::bigint, (
                SELECT SUM(",
    account_balance!(),
    ") FROM (",
    counted_accounts!(),
    ") a WHERE a.deleted_at IS NULL), 0)
              + COALESCE((
                SELECT SUM(LEAST(",
    account_balance!(),
    ", 0))
                FROM finance.credit_cards k JOIN finance.accounts a ON a.id = k.account_id
                WHERE a.company_id = $1 AND a.deleted_at IS NULL), 0) AS amount
     ), titles AS (
       SELECT COALESCE(SUM(CASE WHEN t.kind = 'receivable' THEN i.amount - i.settled
                                ELSE i.settled - i.amount END), 0) AS amount
       FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
       WHERE t.company_id = $1 AND t.deleted_at IS NULL
         AND (t.kind = 'receivable' AND t.origin IN ('sale', 'sale_allocation', 'fixation')
              OR t.kind = 'payable' AND t.origin = 'purchase')",
    owed_mark!(),
    "
     ), sale_contracts AS (
       SELECT c.id, c.pricing, c.quantity, c.price_per_sack, ",
    left_value!("c"),
    " AS left_value
       FROM finance.contracts c
       WHERE c.company_id = $1 AND c.kind = 'sale' AND c.closed_at IS NULL
         AND c.deleted_at IS NULL
     ), to_deliver AS (
       SELECT COALESCE(SUM(div(GREATEST(quantity - moved, 0) * price_per_sack + 30000, 60000)), 0)
                + (SELECT COALESCE(SUM(left_value), 0) FROM sale_contracts) AS amount
       FROM (
         SELECT c.quantity, c.price_per_sack, COALESCE((
                  SELECT SUM(a.quantity)
                  FROM finance.sale_allocations a
                  JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
                  WHERE a.contract_id = c.id AND a.company_id = $1 AND a.ended_at IS NULL
                    AND s.status <> 'canceled'
                    AND (s.status <> 'reverted' OR a.quantity < s.quantity)), 0) AS moved
         FROM sale_contracts c WHERE c.pricing = 'fixed'
         UNION ALL
         SELECT GREATEST(LEAST(free, cap - COALESCE(SUM(free) OVER (
                  PARTITION BY contract_id ORDER BY fixed_on, created_at, id
                  ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0)), 0),
                price_per_sack, 0
         FROM (
           SELECT x.id, x.contract_id, x.fixed_on, x.created_at, x.price_per_sack,
                  GREATEST(x.quantity - COALESCE((
                    SELECT SUM(i.quantity)
                    FROM finance.sale_items i JOIN finance.sales s ON s.id = i.sale_id
                    WHERE i.fixation_id = x.id AND s.company_id = $1
                      AND s.status <> 'canceled'
                      AND (s.status <> 'reverted' OR EXISTS (
                        SELECT 1 FROM finance.sale_allocations a
                        WHERE a.id = i.allocation_id AND a.ended_at IS NULL AND a.quantity < s.quantity))), 0), 0) AS free,
                  c.quantity - COALESCE((
                    SELECT SUM(a.quantity)
                    FROM finance.sale_allocations a
                    JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
                    WHERE a.contract_id = c.id AND a.company_id = $1 AND a.ended_at IS NULL
                      AND s.status <> 'canceled'
                      AND (s.status <> 'reverted' OR a.quantity < s.quantity)), 0) AS cap
           FROM finance.fixations x JOIN sale_contracts c ON c.id = x.contract_id
           WHERE x.company_id = $1 AND c.pricing = 'to_be_fixed'
         ) fixed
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
             + (SELECT amount FROM to_deliver) - ",
    open_credits!(),
    "
             - (SELECT COALESCE(SUM(div(o.quantity * b.price_per_sack + 30000, 60000)), 0)
                FROM owed o JOIN board b USING (product_id)))::bigint AS capacity,
            ARRAY(SELECT DISTINCT o.product_id FROM owed o
                  WHERE o.product_id NOT IN (SELECT product_id FROM board)
                  ORDER BY o.product_id) AS missing,
            ARRAY(SELECT product_id FROM board ORDER BY product_id) AS products,
            ARRAY(SELECT price_per_sack FROM board ORDER BY product_id) AS prices"
);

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

/// The interest and the discounts of the payments not undone, settled from `from` up to `until`,
/// not included. The bill keeps them in its own category: the reports already have them there.
/// Those of payroll titles only `with_payroll`.
pub async fn find_interest_and_discounts(
    conn: &mut PgConnection,
    company_id: Uuid,
    from: NaiveDate,
    until: NaiveDate,
    with_payroll: bool,
) -> Result<InterestAndDiscountTotals, RepositoryError> {
    Ok(sqlx::query_as(INTEREST_AND_DISCOUNTS)
        .bind(company_id)
        .bind(from)
        .bind(until)
        .bind(with_payroll)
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
    let rows: Vec<(String, i64, i64)> =
        sqlx::query_as(sqlx::AssertSqlSafe(still_owed(TITLE_TOTALS)))
            .bind(company_id)
            .bind(due_until)
            .bind(today)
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
    let rows: Vec<ContractOpenRow> = sqlx::query_as(CONTRACT_OPEN_QUANTITIES)
        .bind(company_id)
        .bind(harvest_ids)
        .fetch_all(conn)
        .await?;
    let mut quantities: ByHarvest<ContractOpenQuantities> = HashMap::new();
    for row in rows {
        quantities.entry(row.harvest_id).or_default().insert(
            row.product_id,
            ContractOpenQuantities {
                to_deliver: row.to_deliver,
                to_receive: row.to_receive,
                to_deliver_by_value: ValueLeft {
                    contracts: row.sales_by_value,
                    value: row.sales_left,
                },
                to_receive_by_value: ValueLeft {
                    contracts: row.purchases_by_value,
                    value: row.purchases_left,
                },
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

/// `accounts_balance` is `find_account_balance_total` of every account when the caller has it from
/// the same snapshot; without it, it is read here.
pub async fn find_receiving_capacity_totals(
    conn: &mut PgConnection,
    company_id: Uuid,
    accounts_balance: Option<i64>,
    third_party: &[ThirdPartyBalance],
    at: DateTime<Utc>,
) -> Result<ReceivingCapacityTotals, RepositoryError> {
    let product_ids: Vec<Uuid> = third_party.iter().map(|b| b.product_id).collect();
    let owner_ids: Vec<Uuid> = third_party.iter().map(|b| b.owner_id).collect();
    let quantities: Vec<i64> = third_party.iter().map(|b| b.quantity).collect();
    let (capacity, missing, products, prices): (i64, Vec<Uuid>, Vec<Uuid>, Vec<i64>) =
        sqlx::query_as(sqlx::AssertSqlSafe(still_owed(RECEIVING_CAPACITY_TOTALS)))
            .bind(company_id)
            .bind(at)
            .bind(product_ids)
            .bind(owner_ids)
            .bind(quantities)
            .bind(accounts_balance)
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
