use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::nfe::ContentDigest;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::document_repository::{bill_has_payroll, is_payroll_payment};
use super::expense_refunds::{expense_refunds, is_payroll_refund, refunded_by_category};
use super::figure_rules::{
    due_amount, entry_amount, is_advance_return, is_charged, is_outside, is_own_category,
    is_payroll_title, reversed_shares, still_owed, title_adjustments,
};
use super::payroll_records::{payroll_record_titles, restricted_documents};
use super::sale_repository::{SaleRow, assemble};
use crate::application::queries::board_price::BoardPriceInEffect;
use crate::application::queries::category::{CategoryExpense, CategorySummary};
use crate::application::queries::operation::OperationKind;
use crate::application::queries::partner_open_items::PartnerOpenItems;
use crate::application::queries::payable_payment::{PayableExpense, PayablePayment};
use crate::application::queries::planting::PlantingExpense;
use crate::application::queries::sale::{
    SaleSummary, SaleSummaryFreight, SaleSummaryInstallment, SaleSummaryItem,
};
use crate::application::queries::scheduled_salary::{SalaryPayment, ScheduledSalaryPayment};
use crate::application::queries::settings::SettingsSummary;
use crate::application::usecases::broker_debit::BROKER_DEBIT_ACTIVE;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::installment_status::InstallmentStatus;

/// Takes the sale as it was read at `version`, for whoever acts on it outside this module: the
/// stock movement it came from, or `None` when it changed since. Whoever read that version and saves
/// the sale later gets a conflict.
pub async fn claim_sale_version(
    pool: &PgPool,
    company_id: Uuid,
    sale_id: Uuid,
    version: i64,
) -> Result<Option<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "UPDATE finance.sales SET version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $3
         RETURNING movement_id",
    )
    .bind(sale_id)
    .bind(company_id)
    .bind(version)
    .fetch_optional(pool)
    .await?)
}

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
                s.contract_id, s.status, s.version, s.created_at, s.grain_debt_action_id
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
        "SELECT sale_id, due_on, amount FROM (
           SELECT t.origin_id AS sale_id, 0::smallint AS position, t.origin_id AS title_origin,
                  i.number, i.due_on, i.amount
           FROM finance.titles t
           JOIN finance.installments i ON i.title_id = t.id
           WHERE t.company_id = $1 AND t.origin = 'sale' AND t.origin_id = ANY($2)
             AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL
           UNION ALL
           SELECT a.sale_id, a.position, t.origin_id, i.number, i.due_on, i.amount
           FROM finance.sale_allocations a
           JOIN finance.titles t
             ON t.origin = 'sale_allocation' AND t.origin_id = a.id AND t.company_id = a.company_id
           JOIN finance.installments i ON i.title_id = t.id
           WHERE a.company_id = $1 AND a.sale_id = ANY($2) AND a.ended_at IS NULL
             AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL
         ) parts
         ORDER BY sale_id, position, title_origin, number",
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

    let contract_ids: Vec<Uuid> = sales
        .iter()
        .flat_map(|sale| sale.allocated_contract_ids())
        .collect();
    let contract_buyers: HashMap<Uuid, Vec<Uuid>> = if contract_ids.is_empty() {
        HashMap::new()
    } else {
        let rows: Vec<(Uuid, Uuid, Vec<Uuid>)> = sqlx::query_as(
            "SELECT c.id, c.partner_id,
                    ARRAY(SELECT cb.partner_id FROM finance.contract_buyers cb
                          WHERE cb.contract_id = c.id AND cb.company_id = c.company_id
                          ORDER BY cb.partner_id)
             FROM finance.contracts c
             WHERE c.company_id = $1 AND c.id = ANY($2)",
        )
        .bind(company_id)
        .bind(&contract_ids)
        .fetch_all(&mut *conn)
        .await?;
        rows.into_iter()
            .map(|(id, principal, additional)| {
                (id, std::iter::once(principal).chain(additional).collect())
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
            let mut installments_of = installments.remove(&sale.id()).unwrap_or_default();
            installments_of.extend(fixation_installments);
            SaleSummary {
                id: sale.id(),
                version: sale.version(),
                buyer_id: sale.buyer_id(),
                product_id: sale.product_id(),
                quantity: sale.quantity(),
                sold_on: sale.sold_on(),
                ticket_id: sale.ticket_id(),
                status: sale.status().as_str().to_string(),
                fully_priced: sale.is_fully_priced(),
                value: items.iter().map(|item| item.value).sum(),
                items,
                installments: installments_of,
                freight: sale
                    .ticket_id()
                    .and_then(|ticket_id| freights.get(&ticket_id).cloned()),
                contract_buyer_ids: common_buyers(&sale, &contract_buyers),
            }
        })
        .collect())
}

fn common_buyers(sale: &Sale, contract_buyers: &HashMap<Uuid, Vec<Uuid>>) -> Vec<Uuid> {
    let mut lists = sale
        .allocated_contract_ids()
        .map(|id| contract_buyers.get(&id).cloned().unwrap_or_default());
    let Some(first) = lists.next() else {
        return Vec::new();
    };
    lists.fold(first, |common, buyers| {
        common
            .into_iter()
            .filter(|buyer| buyers.contains(buyer))
            .collect()
    })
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
            "SELECT id FROM finance.input_purchases
             WHERE company_id = $1 AND id = ANY($2) AND status = 'registered' ORDER BY id"
        }
        OperationKind::Freight => {
            "SELECT id FROM finance.freights
             WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL ORDER BY id"
        }
        OperationKind::Title => {
            "SELECT id FROM finance.titles
             WHERE company_id = $1 AND id = ANY($2) AND origin = 'manual' AND deleted_at IS NULL
               AND fiscal_invoice_id IS NULL
             ORDER BY id"
        }
    };
    Ok(sqlx::query_scalar(query)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?)
}

pub async fn find_categories(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<CategorySummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, kind FROM finance.categories
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL
         ORDER BY name, id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, kind)| CategorySummary { id, name, kind })
        .collect())
}

pub async fn find_category_expenses(
    pool: &PgPool,
    company_id: Uuid,
    category_ids: &[Uuid],
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<CategoryExpense>, RepositoryError> {
    category_expenses(pool, company_id, category_ids, from, to, false).await
}

/// The same without the payroll: its categories have no line, and what an employee was paid in any
/// other one isn't counted.
pub async fn find_category_expenses_without_payroll(
    pool: &PgPool,
    company_id: Uuid,
    category_ids: &[Uuid],
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<CategoryExpense>, RepositoryError> {
    category_expenses(pool, company_id, category_ids, from, to, true).await
}

pub(super) const CATEGORY_EXPENSES: &str = concat!(
    "WITH ",
    expense_refunds!(),
    ", ",
    refunded_by_category!("$3", "$4", "$5"),
    ", due AS MATERIALIZED (
           SELECT t.category_id, SUM(",
    due_amount!(),
    ") - COALESCE(SUM(v.amount), 0) AS amount
           FROM finance.titles t
           JOIN finance.installments i ON i.title_id = t.id
           LEFT JOIN ",
    reversed_shares!(),
    " v ON v.title_id = i.title_id AND v.installment_number = i.number
           WHERE t.company_id = $1 AND t.category_id = ANY($2) AND t.deleted_at IS NULL
             AND NOT ($5 AND t.origin = 'employee_payment')
             AND t.reversed_by_offset_id IS NULL AND i.due_on BETWEEN $3 AND $4
           GROUP BY t.category_id
         ), manual AS MATERIALIZED (
           SELECT x.category_id, SUM(",
    entry_amount!(),
    ") AS amount
           FROM finance.transactions x
           WHERE x.company_id = $1 AND x.category_id = ANY($2) AND x.deleted_at IS NULL
             AND x.origin = 'manual' AND (x.direction = 'out' OR ",
    is_advance_return!(),
    ")
             AND x.occurred_on BETWEEN $3 AND $4
           GROUP BY x.category_id
         )
         SELECT c.id,
                (COALESCE(due.amount, 0) + COALESCE(manual.amount, 0)
                 - COALESCE(refunded.amount, 0))::bigint
         FROM finance.categories c
         LEFT JOIN due ON due.category_id = c.id
         LEFT JOIN manual ON manual.category_id = c.id
         LEFT JOIN refunded ON refunded.category_id = c.id
         WHERE c.company_id = $1 AND c.id = ANY($2) AND c.deleted_at IS NULL
           AND NOT ($5 AND c.is_payroll)
         ORDER BY c.id"
);

async fn category_expenses(
    pool: &PgPool,
    company_id: Uuid,
    category_ids: &[Uuid],
    from: NaiveDate,
    to: NaiveDate,
    without_payroll: bool,
) -> Result<Vec<CategoryExpense>, RepositoryError> {
    if category_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(still_owed(CATEGORY_EXPENSES)))
        .bind(company_id)
        .bind(category_ids)
        .bind(from)
        .bind(to)
        .bind(without_payroll)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(category_id, amount)| CategoryExpense {
            category_id,
            amount,
        })
        .collect())
}

type PlantingExpenseRow = (
    Uuid,
    String,
    Uuid,
    String,
    Option<String>,
    NaiveDate,
    i64,
    bool,
    i64,
);

/// A title counts at what it costs (user, 2026-12-30): its total less the discounts and what was
/// never charged, with the interest apart.
pub async fn find_planting_expenses(
    pool: &PgPool,
    company_id: Uuid,
    planting_ids: &[Uuid],
) -> Result<Vec<PlantingExpense>, RepositoryError> {
    if planting_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<PlantingExpenseRow> = sqlx::query_as(concat!(
        "WITH ",
        expense_refunds!(),
        "
         SELECT t.planting_id, 'title', t.id, t.description, c.name,
                MIN(i.due_on), (SUM(i.amount) - adjusted.taken_off)::bigint, COALESCE(",
        is_payroll_title!(),
        ", false), adjusted.interest::bigint
         FROM finance.titles t
         JOIN finance.installments i ON i.title_id = t.id
         LEFT JOIN finance.categories c ON c.id = t.category_id
         ",
        title_adjustments!(),
        "
         WHERE t.company_id = $1 AND t.planting_id = ANY($2) AND t.deleted_at IS NULL
         GROUP BY t.planting_id, t.id, c.name, c.is_payroll, adjusted.taken_off, adjusted.interest
         UNION ALL
         SELECT x.planting_id, 'transaction', x.id, x.description, c.name, x.occurred_on, x.amount,
                COALESCE(c.is_payroll, false), 0
         FROM finance.transactions x
         LEFT JOIN finance.categories c ON c.id = x.category_id
         WHERE x.company_id = $1 AND x.planting_id = ANY($2) AND x.deleted_at IS NULL
           AND x.origin = 'manual'
         UNION ALL
         SELECT r.planting_id, 'transaction', COALESCE(x.id, r.id),
                COALESCE(x.description, 'Reembolso no cartão'), c.name, r.refunded_on, -r.amount,
                COALESCE(",
        is_payroll_refund!(),
        ", false), 0
         FROM refunds r
         LEFT JOIN finance.transactions x
           ON x.origin = 'card_refund' AND x.origin_id = r.id AND x.company_id = $1
         LEFT JOIN finance.categories c ON c.id = r.category_id
         WHERE r.planting_id = ANY($2) AND r.reversed_at IS NULL
         ORDER BY 6, 3"
    ))
    .bind(company_id)
    .bind(planting_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                planting_id,
                kind,
                id,
                description,
                category_name,
                date,
                amount,
                payroll,
                interest,
            )| {
                PlantingExpense {
                    planting_id,
                    kind,
                    id,
                    description,
                    category_name,
                    date,
                    amount,
                    interest,
                    payroll,
                }
            },
        )
        .collect())
}

/// The cents the company spent from `from` to `to` that belong to no plantio (user, 2026-12-29):
/// the installments due and the manual lançamentos made, less the card refunds. Without payroll,
/// for everyone, and without the input purchases, whose products are in the stock; of an undone
/// one, only what was paid.
pub async fn find_general_expenses(
    pool: &PgPool,
    company_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(concat!(
        "WITH ",
        expense_refunds!(),
        ", input_titles AS (
           SELECT t.id, n.status = 'registered' AS in_the_stock
           FROM finance.titles t
           JOIN finance.input_purchases n ON n.company_id = $1 AND n.id = t.origin_id
           WHERE t.company_id = $1 AND t.origin = 'input_purchase'
           UNION ALL
           SELECT t.id, n.status = 'registered'
           FROM finance.titles t
           JOIN finance.input_purchases n ON n.company_id = $1 AND n.freight_id = t.origin_id
           WHERE t.company_id = $1 AND t.origin = 'freight'
         ),
         left_out AS (
           SELECT t.id FROM finance.titles t
           WHERE t.company_id = $1
             AND (t.origin = 'employee_payment'
                  OR EXISTS (SELECT 1 FROM input_titles n WHERE n.id = t.id AND n.in_the_stock)
                  OR EXISTS (SELECT 1 FROM finance.shareholder_bill_marks m
                             WHERE m.title_id = t.id AND m.unmarked_at IS NULL))
         )
         SELECT COALESCE(SUM(spent.amount), 0)::bigint
         FROM (
           SELECT t.category_id,
                  CASE WHEN EXISTS (SELECT 1 FROM input_titles n WHERE n.id = t.id)
                       THEN i.settled - COALESCE((
                         SELECT SUM(s.amount) FROM finance.settlements s
                         JOIN finance.offsets o ON o.id = s.offset_id
                         WHERE s.title_id = i.title_id AND s.installment_number = i.number
                           AND s.deleted_at IS NULL AND NOT (",
        is_charged!(),
        ")), 0)
                       ELSE i.amount END AS amount
           FROM finance.titles t
           JOIN finance.installments i ON i.title_id = t.id
           WHERE t.company_id = $1 AND t.kind = 'payable' AND t.planting_id IS NULL
             AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL
             AND i.due_on BETWEEN $2 AND $3
             AND NOT EXISTS (SELECT 1 FROM left_out l WHERE l.id = t.id)
           UNION ALL
           SELECT x.category_id, ",
        entry_amount!(),
        "
           FROM finance.transactions x
           WHERE x.company_id = $1 AND x.origin = 'manual' AND (x.direction = 'out' OR ",
        is_advance_return!(),
        ")
             AND x.planting_id IS NULL AND x.deleted_at IS NULL
             AND x.occurred_on BETWEEN $2 AND $3
           UNION ALL
           SELECT r.category_id, -r.amount
           FROM refunds r
           WHERE r.planting_id IS NULL AND r.reversed_at IS NULL
             AND r.refunded_on BETWEEN $2 AND $3
             AND NOT EXISTS (SELECT 1 FROM left_out l WHERE l.id = r.title_id)
         ) spent
         JOIN finance.categories c ON c.id = spent.category_id AND c.company_id = $1
         WHERE c.kind = 'expense' AND NOT c.is_payroll AND NOT ",
        is_outside!(),
        " AND ",
        is_own_category!(),
    ))
    .bind(company_id)
    .bind(from)
    .bind(to)
    .fetch_one(pool)
    .await?)
}

pub async fn find_settings(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<SettingsSummary, RepositoryError> {
    let fee: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT drying_cleaning_fee_per_sack FROM finance.settings WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_optional(pool)
    .await?;
    Ok(SettingsSummary {
        drying_cleaning_fee_per_sack: fee.flatten(),
    })
}

pub async fn find_employee_payment_partner_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT employee_id FROM finance.employee_payments WHERE company_id = $1
         UNION
         SELECT partner_id FROM finance.titles
         WHERE company_id = $1 AND origin = 'employee_payment' AND partner_id IS NOT NULL
         ORDER BY 1",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?)
}

/// The (partner, reference month) pairs, among `partner_ids` and `months`, that have a
/// `Registered` `Salary` employee payment in the company, of any origin (a clerk's or the
/// system's). Canceled payments and other kinds do not count. Read-only.
pub async fn find_salary_payment_months(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
    months: &[NaiveDate],
) -> Result<HashSet<(Uuid, NaiveDate)>, RepositoryError> {
    if partner_ids.is_empty() || months.is_empty() {
        return Ok(HashSet::new());
    }
    let rows: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT DISTINCT employee_id, reference_month FROM finance.employee_payments
         WHERE company_id = $1 AND employee_id = ANY($2) AND reference_month = ANY($3)
           AND kind = 'salary' AND status = 'registered'",
    )
    .bind(company_id)
    .bind(partner_ids)
    .bind(months)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// The registered `Salary` payments of one employee (`partner_id`) in the company with a reference
/// month from `from_reference_month` on, of any origin, oldest first; canceled payments and other
/// kinds are left out; the amount is the one before the advances (ADR 0015 C1-S3, `FinanceDirectory::salary_payments_since`). Read-only.
pub async fn find_salary_payments_since(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    from_reference_month: NaiveDate,
) -> Result<Vec<SalaryPayment>, RepositoryError> {
    let rows: Vec<(NaiveDate, String, i64, bool)> = sqlx::query_as(
        "SELECT p.reference_month, p.origin, COALESCE(p.gross_amount, p.amount),
                EXISTS (
                    SELECT 1 FROM finance.titles t
                    JOIN finance.settlements s ON s.title_id = t.id AND s.deleted_at IS NULL
                    WHERE t.company_id = p.company_id AND t.origin = 'employee_payment'
                      AND t.origin_id = p.id
                )
         FROM finance.employee_payments p
         WHERE p.company_id = $1 AND p.employee_id = $2 AND p.reference_month >= $3
           AND p.kind = 'salary' AND p.status = 'registered'
         ORDER BY p.reference_month, p.id",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(from_reference_month)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(reference_month, origin, amount, has_settlement)| SalaryPayment {
                reference_month,
                origin,
                amount,
                has_settlement,
            },
        )
        .collect())
}

/// ADR 0032 D3.4 (inventory's `HarvestClosingDirectory`): the harvests among
/// `harvest_ids` with a closing in force, not reopened, partial ones included
/// (the same rule as `HarvestClosingRepository::in_force`).
pub async fn find_harvests_with_closing_in_force(
    pool: &PgPool,
    company_id: Uuid,
    harvest_ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT harvest_id FROM finance.harvest_closings
         WHERE company_id = $1 AND harvest_id = ANY($2) AND reopened_at IS NULL",
    )
    .bind(company_id)
    .bind(harvest_ids)
    .fetch_all(pool)
    .await?)
}

/// Every harvest of the company with a closing in force, by the same rule: the
/// ones that no longer raise warnings.
pub async fn find_closed_harvest_ids(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT harvest_id FROM finance.harvest_closings
         WHERE company_id = $1 AND reopened_at IS NULL",
    )
    .bind(company_id)
    .fetch_all(executor)
    .await?)
}

pub(super) const PAYABLE_PAYMENTS: &str = "WITH expenses AS (
       SELECT t.id AS title_id, t.id AS expense_id, false AS by_input_purchase
       FROM finance.titles t
       WHERE t.company_id = $1 AND t.id = ANY($2)
         AND t.kind = 'payable' AND t.deleted_at IS NULL
       UNION ALL
       SELECT t.id, t.origin_id, true
       FROM finance.titles t
       WHERE t.company_id = $1 AND t.origin = 'input_purchase' AND t.origin_id = ANY($3)
         AND t.kind = 'payable' AND t.deleted_at IS NULL
     )
     SELECT e.expense_id, e.by_input_purchase, i.amount,
            i.settled - n.amount AS settled_amount
     FROM expenses e
     CROSS JOIN LATERAL (
       SELECT SUM(amount)::bigint AS amount, SUM(settled)::bigint AS settled
       FROM finance.installments
       WHERE title_id = e.title_id
       HAVING COUNT(*) > 0
     ) i
     CROSS JOIN LATERAL (
       SELECT COALESCE(SUM(s.amount), 0)::bigint AS amount
       FROM finance.settlements s
       JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
       WHERE s.company_id = $1 AND s.title_id = e.title_id
         AND s.deleted_at IS NULL AND o.deleted_at IS NULL
         AND o.purpose IN
           ('not_charged', 'creditor_forgave', 'intercompany_not_charged', 'reversal')
     ) n";

pub async fn find_payable_payments(
    pool: &PgPool,
    company_id: Uuid,
    expenses: &[PayableExpense],
) -> Result<HashMap<PayableExpense, PayablePayment>, RepositoryError> {
    if expenses.is_empty() {
        return Ok(HashMap::new());
    }
    let (mut title_ids, mut input_purchase_ids) = (Vec::new(), Vec::new());
    for expense in expenses {
        match expense {
            PayableExpense::Title(id) => title_ids.push(*id),
            PayableExpense::InputPurchase(id) => input_purchase_ids.push(*id),
        }
    }
    let rows: Vec<(Uuid, bool, i64, i64)> = sqlx::query_as(PAYABLE_PAYMENTS)
        .bind(company_id)
        .bind(&title_ids)
        .bind(&input_purchase_ids)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, by_input_purchase, amount, settled_amount)| {
            let expense = if by_input_purchase {
                PayableExpense::InputPurchase(id)
            } else {
                PayableExpense::Title(id)
            };
            (expense, PayablePayment::of(amount, settled_amount))
        })
        .collect())
}

pub async fn find_partner_open_items(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<PartnerOpenItems, RepositoryError> {
    partner_open_items(pool, company_id, partner_id, BROKER_DEBIT_ACTIVE).await
}

/// With `debits`, one proposed to the broker and still to be decided is something open.
pub(super) async fn partner_open_items(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    debits: bool,
) -> Result<PartnerOpenItems, RepositoryError> {
    let (title, contract): (bool, bool) = sqlx::query_as(
        "SELECT
           EXISTS (SELECT 1 FROM finance.titles t
                   JOIN finance.installments i ON i.title_id = t.id
                   WHERE t.company_id = $1 AND t.partner_id = $2 AND t.deleted_at IS NULL
                     AND i.settled < i.amount)
           OR EXISTS (SELECT 1 FROM finance.title_reimbursements r
                      JOIN finance.titles t ON t.id = r.title_id AND t.company_id = r.company_id
                      JOIN finance.installments i
                        ON i.title_id = r.title_id AND i.number = r.installment_number
                      WHERE r.company_id = $1 AND r.partner_id = $2 AND r.undone_at IS NULL
                        AND t.deleted_at IS NULL AND i.settled < i.amount)
           OR EXISTS (SELECT 1 FROM finance.brokerages b
                      JOIN finance.commissions k
                        ON k.brokerage_id = b.id AND k.company_id = b.company_id
                      WHERE b.company_id = $1 AND b.broker_id = $2
                        AND (k.status = 'pending'
                             OR (b.due_on IS NULL AND k.status IN ('earned', 'reverted')
                                 AND k.value > 0)))
           OR ($3::boolean AND EXISTS (
                SELECT 1 FROM finance.broker_debit_proposals p
                WHERE p.company_id = $1 AND p.broker_id = $2
                  AND (SELECT e.kind FROM finance.broker_debit_events e
                       WHERE e.proposal_id = p.id AND e.company_id = p.company_id
                       ORDER BY e.seq DESC LIMIT 1) IS DISTINCT FROM 'canceled'
                  AND COALESCE((SELECT e.kind FROM finance.broker_debit_events e
                                WHERE e.proposal_id = p.id AND e.company_id = p.company_id
                                  AND e.kind IN ('confirmed', 'declined', 'reopened')
                                ORDER BY e.seq DESC LIMIT 1), 'reopened') = 'reopened')),
           EXISTS (SELECT 1 FROM finance.contracts c
                   WHERE c.company_id = $1 AND c.closed_at IS NULL AND c.deleted_at IS NULL
                     AND (c.partner_id = $2
                          OR EXISTS (SELECT 1 FROM finance.contract_buyers b
                                     WHERE b.contract_id = c.id AND b.company_id = $1
                                       AND b.partner_id = $2)))
           OR EXISTS (SELECT 1 FROM finance.partner_contracts c
                      WHERE c.company_id = $1 AND c.closed_at IS NULL AND c.removed_at IS NULL
                        AND $2 IN (c.seller_id, c.buyer_id))
           OR EXISTS (SELECT 1 FROM finance.service_contracts c
                      WHERE c.company_id = $1 AND c.partner_id = $2
                        AND c.closed_at IS NULL AND c.deleted_at IS NULL)
           OR EXISTS (SELECT 1 FROM finance.brokerages b
                      JOIN finance.contracts c
                        ON c.id = b.contract_id AND c.company_id = b.company_id
                      WHERE b.company_id = $1 AND b.broker_id = $2 AND b.rate_kind <> 'fixed'
                        AND b.leftover IS NULL
                        AND c.closed_at IS NULL AND c.deleted_at IS NULL)",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(debits)
    .fetch_one(pool)
    .await?;
    Ok(PartnerOpenItems { title, contract })
}

pub async fn find_title_partner_id(
    pool: &PgPool,
    company_id: Uuid,
    title_id: Uuid,
) -> Result<Option<(Option<Uuid>, String)>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT partner_id, origin FROM finance.titles WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(title_id)
    .fetch_optional(pool)
    .await?)
}

/// The title a settlement of the company belongs to, removed settlements included, for the
/// assistant's employee check (#111, AC-8c).
pub async fn find_settlement_title_id(
    pool: &PgPool,
    company_id: Uuid,
    settlement_id: Uuid,
) -> Result<Option<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT title_id FROM finance.settlements WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(settlement_id)
    .fetch_optional(pool)
    .await?)
}

/// The query of `find_payroll_record_ids`, one column.
macro_rules! payroll_records {
    () => {
        concat!(
            "WITH ",
            restricted_documents!("'{}'"),
            ", ",
            expense_refunds!(),
            "
         SELECT title_id FROM payroll_record_titles
         UNION ALL
         SELECT t.origin_id FROM finance.titles t
         JOIN finance.payroll_titles p ON p.title_id = t.id AND p.company_id = t.company_id
         WHERE t.company_id = $1 AND t.origin = 'input_purchase'
         UNION ALL
         SELECT s.id FROM finance.settlements s
         JOIN payroll_record_titles t ON t.title_id = s.title_id
         WHERE s.company_id = $1
         UNION ALL
         SELECT e.id FROM finance.card_entries e
         JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'settlement'
         JOIN finance.settlements s ON s.id = x.origin_id AND s.company_id = e.company_id
         JOIN payroll_record_titles p ON p.title_id = s.title_id
         WHERE e.company_id = $1
         UNION ALL
         SELECT unnest(ARRAY[r.id, x.id, e.id]) FROM finance.expense_refunds r
         JOIN finance.settlements s ON s.id = r.origin_id AND s.company_id = r.company_id
         JOIN payroll_record_titles p ON p.title_id = s.title_id
         JOIN finance.transactions x
           ON x.origin = 'card_refund' AND x.origin_id = r.id AND x.company_id = $1
         JOIN finance.card_entries e ON e.transaction_id = x.id
         WHERE r.company_id = $1 AND r.origin = 'settlement'
         UNION ALL
         SELECT l.id FROM finance.document_links l
         JOIN restricted_documents r ON r.document_id = l.document_id
         WHERE l.company_id = $1 AND l.card_bill_payment_id IS NOT NULL
         UNION ALL
         SELECT unnest(ARRAY[r.id, x.id, e.id]) FROM refunds r
         JOIN finance.categories c ON c.id = r.category_id
         JOIN finance.transactions x
           ON x.origin = 'card_refund' AND x.origin_id = r.id AND x.company_id = $1
         JOIN finance.card_entries e ON e.transaction_id = x.id
         WHERE r.employee_payment OR c.is_payroll
         UNION ALL
         SELECT x.id FROM finance.transactions x
         JOIN finance.categories c ON c.id = x.category_id
         WHERE x.company_id = $1 AND x.origin = 'manual' AND c.is_payroll
         UNION ALL
         SELECT e.id FROM finance.card_entries e
         JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'manual'
         JOIN finance.categories c ON c.id = x.category_id
         WHERE e.company_id = $1 AND c.is_payroll
         UNION
         SELECT found.id FROM finance.intercompany_payments pay
         LEFT JOIN LATERAL (
           SELECT r.* FROM finance.intercompany_refunds r WHERE r.payment_id = pay.id
         ) r ON true
         CROSS JOIN LATERAL (
           SELECT unnest(ARRAY[pay.id, r.id]) AS id
           UNION ALL
           SELECT unnest(ARRAY[pay.payable_title_id, r.expense_refund_id, r.expense_receivable_id])
           WHERE pay.expense_company_id = $1
           UNION ALL
           SELECT s.id FROM finance.settlements s
           WHERE pay.expense_company_id = $1 AND s.company_id = $1
             AND s.title_id IN (pay.payable_title_id, r.expense_receivable_id)
           UNION ALL
           SELECT unnest(ARRAY[pay.transaction_id, pay.receivable_title_id,
                               r.account_transaction_id, r.account_payable_id])
           WHERE pay.account_company_id = $1
           UNION ALL
           SELECT s.id FROM finance.settlements s
           WHERE pay.account_company_id = $1 AND s.company_id = $1
             AND s.title_id IN (pay.receivable_title_id, r.account_payable_id)
           UNION ALL
           SELECT e.id FROM finance.card_entries e
           WHERE pay.account_company_id = $1 AND e.company_id = $1
             AND e.transaction_id IN (pay.transaction_id, r.account_transaction_id)
         ) found
         WHERE (pay.expense_company_id = $1 OR pay.account_company_id = $1)
           AND found.id IS NOT NULL AND ",
            is_payroll_payment!()
        )
    };
}

/// The company's payroll titles (`finance.payroll_titles`: an employee's pay or a payroll
/// category), the input purchases that generated them, their settlements, the manual lançamentos
/// of a payroll category, the entries of a credit card that paid them, both sides of what another
/// company paid or was refunded of one, and the links of the restricted documents to the bills'
/// payments, removed ones included, for the assistant (#111, AC-8c; ADR 0053).
pub async fn find_payroll_record_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(payroll_records!())
        .bind(company_id)
        .fetch_all(pool)
        .await?)
}

/// The query of `find_payroll_among`, one column, before its ids are chosen.
macro_rules! pay_records {
    () => {
        concat!(
            payroll_records!(),
            "
         UNION ALL
         SELECT x.id FROM finance.transactions x
         JOIN finance.settlements s ON s.id = x.origin_id AND s.company_id = x.company_id
         JOIN payroll_record_titles t ON t.title_id = s.title_id
         WHERE x.company_id = $1 AND x.origin = 'settlement'
         UNION ALL
         SELECT id FROM finance.employee_payments WHERE company_id = $1
         UNION ALL
         SELECT id FROM finance.categories WHERE company_id = $1 AND is_payroll"
        )
    };
}

/// Of these ids of the company's records, the ones that show a person's pay (#158): those of
/// `find_payroll_record_ids`, the entries of their settlements, the payments to employees and the
/// payroll categories.
pub async fn find_payroll_among(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar::<_, Uuid>(concat!(
        "SELECT listed.id FROM (",
        pay_records!(),
        ") listed (id)
         WHERE listed.id = ANY($2)"
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect())
}

/// Of the ids in the company's history (#158), the ones of a person's pay: those of
/// `find_payroll_among`, the documents of the bills with their links, and the fiscal notes of
/// either. `bills` are the ids that the history gives to a bill, a settlement, an entry or a
/// document: one that no company has anymore, and the entry of a settlement purged with its bill,
/// come too, because nothing says any longer whether it was pay. So does the note of such a bill.
pub async fn find_pay_in_history(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
    bills: &[Uuid],
) -> Result<HashSet<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar::<_, Uuid>(concat!(
        "SELECT listed.id FROM (",
        pay_records!(),
        "
         UNION ALL
         SELECT document_id FROM restricted_documents
         UNION ALL
         SELECT l.id FROM finance.document_links l
         JOIN restricted_documents r ON r.document_id = l.document_id
         WHERE l.company_id = $1
         UNION ALL
         SELECT i.fiscal_invoice_id FROM finance.document_invoices i
         JOIN restricted_documents r ON r.document_id = i.document_id
         UNION ALL
         SELECT t.fiscal_invoice_id FROM finance.titles t
         JOIN payroll_record_titles p ON p.title_id = t.id
         WHERE t.company_id = $1
         UNION ALL
         SELECT n.invoice_id FROM finance.fiscal_notes n
         WHERE n.company_id = $1 AND n.title_id IS NOT NULL
           AND (n.title_id IN (SELECT title_id FROM payroll_record_titles)
                OR NOT EXISTS (SELECT 1 FROM finance.titles t WHERE t.id = n.title_id))
         ) listed (id)
         WHERE listed.id = ANY($2)
         UNION
         SELECT bill.id FROM unnest($3::uuid[]) bill (id)
         WHERE NOT EXISTS (SELECT 1 FROM finance.titles t WHERE t.id = bill.id)
           AND NOT EXISTS (SELECT 1 FROM finance.settlements s WHERE s.id = bill.id)
           AND NOT EXISTS (SELECT 1 FROM finance.documents d WHERE d.id = bill.id)
           AND NOT EXISTS (SELECT 1 FROM finance.transactions x
                           WHERE x.id = bill.id
                             AND (x.origin <> 'settlement'
                                  OR EXISTS (SELECT 1 FROM finance.settlements s
                                             WHERE s.id = x.origin_id)))"
    ))
    .bind(company_id)
    .bind(ids)
    .bind(bills)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect())
}

/// Whether `find_payroll_record_ids` holds a title of the company, for the assistant (#111, AC-8c).
pub async fn has_payroll_titles(pool: &PgPool, company_id: Uuid) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(concat!(
        "WITH ",
        payroll_record_titles!(),
        " SELECT EXISTS (SELECT 1 FROM payroll_record_titles)"
    ))
    .bind(company_id)
    .fetch_one(pool)
    .await?)
}

/// The company's payroll categories (`is_payroll`), removed ones included, for the assistant
/// (#111, AC-8c).
pub async fn find_payroll_category_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(
        sqlx::query_scalar(
            "SELECT id FROM finance.categories WHERE company_id = $1 AND is_payroll",
        )
        .bind(company_id)
        .fetch_all(pool)
        .await?,
    )
}

/// ADR 0016 Amendment 4 `DocumentDirectory::by_access_key`: the finance nota fiscal holding a
/// key, for fiscal's import ("Já anexada"); `restricted` follows Decision 9.
#[derive(Debug, Clone)]
pub struct DocumentNoteRef {
    pub document_id: Uuid,
    pub restricted: bool,
    /// `valid`, `valid_unchained`, `invalid` or `absent`; `None` for a note typed or from a PDF.
    pub signature: Option<String>,
    pub content_digest: Option<ContentDigest>,
    /// The current version's SHA-256 when its media is XML.
    pub xml_sha256: Option<String>,
}

pub async fn find_document_by_access_key(
    pool: &PgPool,
    company_id: Uuid,
    access_key: &str,
) -> Result<Option<DocumentNoteRef>, RepositoryError> {
    use crate::application::repositories::traits::document_repository::DocumentRepository;

    Ok(
        super::document_repository::PgDocumentRepository::new(pool.clone())
            .by_access_key(company_id, access_key, &[])
            .await?
            .map(|holder| DocumentNoteRef {
                document_id: holder.document_id,
                restricted: holder.restricted,
                signature: holder
                    .signature
                    .map(|signature| signature.as_str().to_string()),
                content_digest: holder.content_digest,
                xml_sha256: holder.xml_sha256,
            }),
    )
}

/// ADR 0016 Decision 9 / ADR 0018 `FinanceDirectory::payroll_titles`: which of the titles are
/// payroll ones (`finance.payroll_titles`).
pub async fn find_payroll_title_ids(
    pool: &PgPool,
    company_id: Uuid,
    title_ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT title_id FROM finance.payroll_titles WHERE company_id = $1 AND title_id = ANY($2)",
    )
    .bind(company_id)
    .bind(title_ids)
    .fetch_all(pool)
    .await?)
}

/// The payments created for these scheduled-salary launches (canceled ones included) with
/// the state of their payables; installments due before `today` count as overdue.
pub async fn find_scheduled_salary_payment_states(
    pool: &PgPool,
    company_id: Uuid,
    launch_ids: &[Uuid],
    today: NaiveDate,
) -> Result<Vec<ScheduledSalaryPayment>, RepositoryError> {
    if launch_ids.is_empty() {
        return Ok(Vec::new());
    }
    type Row = (
        Uuid,
        Uuid,
        String,
        Option<Uuid>,
        Option<i64>,
        Option<i64>,
        Option<NaiveDate>,
        Option<bool>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT p.origin_id, p.id, p.status, t.id,
                SUM(i.amount - i.settled)::bigint, SUM(i.amount)::bigint,
                MIN(i.due_on) FILTER (WHERE i.settled < i.amount),
                BOOL_OR(i.settled < i.amount AND i.due_on < $3)
         FROM finance.employee_payments p
         LEFT JOIN finance.titles t ON t.company_id = p.company_id
              AND t.origin = 'employee_payment' AND t.origin_id = p.id AND t.deleted_at IS NULL
         LEFT JOIN finance.installments i ON i.title_id = t.id
         WHERE p.company_id = $1 AND p.origin = 'scheduled_salary' AND p.origin_id = ANY($2)
         GROUP BY p.origin_id, p.id, p.status, t.id
         ORDER BY p.origin_id, p.id",
    )
    .bind(company_id)
    .bind(launch_ids)
    .bind(today)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                launch_id,
                payment_id,
                payment_status,
                title_id,
                open,
                total,
                next_due_on,
                overdue,
            )| {
                let title_status = match (title_id, open, total) {
                    (Some(_), Some(0), _) => Some(InstallmentStatus::Settled),
                    (Some(_), Some(open), Some(total)) if open < total => {
                        Some(InstallmentStatus::Partial)
                    }
                    (Some(_), Some(_), _) => Some(InstallmentStatus::Open),
                    _ => None,
                }
                .map(|status| status.as_str().to_owned());
                ScheduledSalaryPayment {
                    launch_id,
                    payment_id,
                    payment_status,
                    title_id,
                    title_status,
                    open_amount: open,
                    next_due_on,
                    overdue: title_id.map(|_| overdue.unwrap_or(false)),
                }
            },
        )
        .collect())
}

/// The company's sócios (Settings `shareholder_ids`), for `inventory`'s `ShareholderDirectory`
/// (ADR 0046 D3.10).
pub async fn find_shareholder_ids(
    executor: impl sqlx::PgExecutor<'_>,
    company_id: Uuid,
) -> Result<HashSet<Uuid>, RepositoryError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT partner_id FROM finance.settings_shareholders WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_all(executor)
    .await?;
    Ok(ids.into_iter().collect())
}

/// The lousa in effect at `at` for each of the products that has one, for `inventory`'s
/// `BoardPriceDirectory` (ADR 0046 D3.10): the latest entry with `effective_at <= at`, ties by
/// id, as the sale's pricing reads it.
pub async fn find_board_prices_in_effect(
    executor: impl sqlx::PgExecutor<'_>,
    company_id: Uuid,
    product_ids: &[Uuid],
    at: chrono::DateTime<chrono::Utc>,
) -> Result<HashMap<Uuid, BoardPriceInEffect>, RepositoryError> {
    if product_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
        "SELECT DISTINCT ON (product_id) product_id, id, price_per_sack
         FROM finance.board_prices
         WHERE company_id = $1 AND product_id = ANY($2) AND effective_at <= $3
         ORDER BY product_id, effective_at DESC, id DESC",
    )
    .bind(company_id)
    .bind(product_ids)
    .bind(at)
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(product_id, board_price_id, price_per_sack)| {
            (
                product_id,
                BoardPriceInEffect {
                    board_price_id,
                    price_per_sack,
                },
            )
        })
        .collect())
}

/// The live receivable of the sale each movement created (`sales.movement_id`), for
/// `inventory`'s `SaleDirectory` (ADR 0046 D3.10, R2.7); a movement without a sale or without a
/// live receivable (removed or reversed) is absent. A grain-debt charge keeps its reversed one, so
/// the debt's history still leads to it.
pub async fn find_sale_titles_by_movement(
    pool: &PgPool,
    company_id: Uuid,
    movement_ids: &[Uuid],
) -> Result<HashMap<Uuid, Uuid>, RepositoryError> {
    if movement_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT ON (s.movement_id) s.movement_id, t.id
         FROM finance.sales s
         CROSS JOIN LATERAL (
           SELECT 'sale' AS origin, s.id AS origin_id
           UNION ALL
           SELECT 'sale_allocation', a.id FROM finance.sale_allocations a
           WHERE a.company_id = s.company_id AND a.sale_id = s.id AND a.ended_at IS NULL
         ) o
         JOIN finance.titles t
           ON t.company_id = s.company_id AND t.origin = o.origin AND t.origin_id = o.origin_id
         WHERE s.company_id = $1 AND s.movement_id = ANY($2) AND t.deleted_at IS NULL
           AND (t.reversed_by_offset_id IS NULL OR s.grain_debt_action_id IS NOT NULL)
         ORDER BY s.movement_id, t.created_at DESC, t.id DESC",
    )
    .bind(company_id)
    .bind(movement_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::traits::category_repository::CategoryTotals;
    use crate::infra::database::repositories;
    use crate::infra::database::testing::migrate;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    async fn category(pool: &PgPool, company_id: Uuid, name: &str, kind: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(company_id)
        .bind(name)
        .bind(kind)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn remove_category(pool: &PgPool, id: Uuid) {
        sqlx::query("UPDATE finance.categories SET deleted_at = $2 WHERE id = $1")
            .bind(id)
            .bind(Utc::now())
            .execute(pool)
            .await
            .unwrap();
    }

    async fn payable(
        pool: &PgPool,
        company_id: Uuid,
        category_id: Uuid,
        installments: &[(&str, i64)],
        removed: bool,
    ) {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at,
                deleted_at)
             VALUES ($1, $2, 'payable', $3, 'Conta', $4, 'manual', $5, $6)",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(category_id)
        .bind(Utc::now())
        .bind(removed.then(Utc::now))
        .execute(pool)
        .await
        .unwrap();
        for (number, (due_on, amount)) in installments.iter().enumerate() {
            sqlx::query(
                "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
                 VALUES ($1, $5, $2, $3, $4, 0)",
            )
            .bind(id)
            .bind(number as i16 + 1)
            .bind(date(due_on))
            .bind(amount)
            .bind(company_id)
            .execute(pool)
            .await
            .unwrap();
        }
    }

    async fn transaction(
        pool: &PgPool,
        company_id: Uuid,
        category_id: Uuid,
        direction: &str,
        occurred_on: &str,
        amount: i64,
        removed: bool,
    ) {
        let account_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ($1, $2, $3, 'cash', 0, '2026-01-01', $4)",
        )
        .bind(account_id)
        .bind(company_id)
        .bind(account_id.to_string())
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, 'Lançamento', 'manual', $7, $8, $9)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(account_id)
        .bind(direction)
        .bind(amount)
        .bind(date(occurred_on))
        .bind(category_id)
        .bind(Utc::now())
        .bind(removed.then(Utc::now))
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn find_categories_answers_the_company_categories_not_removed(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let firewood = category(&pool, company_id, "Lenha", "expense").await;
        let fee = category(&pool, company_id, "Taxa", "income").await;
        let removed = category(&pool, company_id, "Antiga", "expense").await;
        remove_category(&pool, removed).await;
        let other = category(&pool, Uuid::now_v7(), "Energia", "expense").await;

        let found = find_categories(
            &pool,
            company_id,
            &[firewood, fee, removed, other, Uuid::now_v7()],
        )
        .await
        .unwrap();

        assert_eq!(
            found,
            [
                CategorySummary {
                    id: firewood,
                    name: "Lenha".to_string(),
                    kind: "expense".to_string(),
                },
                CategorySummary {
                    id: fee,
                    name: "Taxa".to_string(),
                    kind: "income".to_string(),
                },
            ]
        );
        assert!(
            find_categories(&pool, company_id, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_category_expenses_sums_installments_due_and_manual_outgoing_in_the_period(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let firewood = category(&pool, company_id, "Lenha", "expense").await;
        let energy = category(&pool, company_id, "Energia", "expense").await;
        payable(
            &pool,
            company_id,
            firewood,
            &[
                ("2026-01-31", 1_000),
                ("2026-02-01", 20_000),
                ("2026-05-01", 4_000),
            ],
            false,
        )
        .await;
        payable(
            &pool,
            company_id,
            firewood,
            &[("2026-04-30", 30_000)],
            false,
        )
        .await;
        payable(&pool, company_id, firewood, &[("2026-03-10", 7_000)], true).await;
        transaction(&pool, company_id, firewood, "out", "2026-03-01", 500, false).await;
        transaction(&pool, company_id, firewood, "out", "2026-03-02", 800, true).await;
        transaction(&pool, company_id, firewood, "in", "2026-03-03", 900, false).await;
        transaction(&pool, company_id, firewood, "out", "2026-05-01", 600, false).await;

        let mut found = find_category_expenses(
            &pool,
            company_id,
            &[firewood, energy],
            date("2026-02-01"),
            date("2026-04-30"),
        )
        .await
        .unwrap();
        found.sort_by_key(|expense| expense.amount);

        assert_eq!(
            found,
            [
                CategoryExpense {
                    category_id: energy,
                    amount: 0,
                },
                CategoryExpense {
                    category_id: firewood,
                    amount: 50_500,
                },
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_category_expenses_never_counts_another_company_or_a_removed_category(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        let firewood = category(&pool, company_id, "Lenha", "expense").await;
        let removed = category(&pool, company_id, "Antiga", "expense").await;
        let other = category(&pool, other_company, "Lenha", "expense").await;
        payable(&pool, company_id, firewood, &[("2026-03-10", 1_000)], false).await;
        payable(&pool, company_id, removed, &[("2026-03-10", 2_000)], false).await;
        remove_category(&pool, removed).await;
        payable(&pool, other_company, other, &[("2026-03-10", 3_000)], false).await;
        transaction(
            &pool,
            other_company,
            other,
            "out",
            "2026-03-10",
            4_000,
            false,
        )
        .await;

        let found = find_category_expenses(
            &pool,
            company_id,
            &[firewood, removed, other],
            date("2026-03-01"),
            date("2026-03-31"),
        )
        .await
        .unwrap();
        let theirs = find_category_expenses(
            &pool,
            other_company,
            &[firewood, other],
            date("2026-03-01"),
            date("2026-03-31"),
        )
        .await
        .unwrap();

        assert_eq!(
            found,
            [CategoryExpense {
                category_id: firewood,
                amount: 1_000,
            }]
        );
        assert_eq!(
            theirs,
            [CategoryExpense {
                category_id: other,
                amount: 7_000,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn without_the_payroll_no_category_figure_counts_an_employees_pay(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let salaries = category(&pool, company_id, "Salários", "expense").await;
        let maintenance = category(&pool, company_id, "Manutenção", "expense").await;
        sqlx::query("UPDATE finance.categories SET is_payroll = true WHERE id = $1")
            .bind(salaries)
            .execute(&pool)
            .await
            .unwrap();
        payable(
            &pool,
            company_id,
            maintenance,
            &[("2026-11-05", 700)],
            false,
        )
        .await;
        let pay: Uuid = sqlx::query_scalar(
            "UPDATE finance.titles SET origin = 'employee_payment', origin_id = gen_random_uuid()
             RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        payable(
            &pool,
            company_id,
            maintenance,
            &[("2026-11-05", 300)],
            false,
        )
        .await;
        payable(&pool, company_id, salaries, &[("2026-11-05", 5_000)], false).await;
        transaction(&pool, company_id, salaries, "out", "2026-11-05", 900, false).await;
        let account_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.accounts")
            .fetch_one(&pool)
            .await
            .unwrap();
        let settlement_id = settle(&pool, company_id, pay, account_id).await;
        sqlx::query(
            "INSERT INTO finance.expense_refunds
               (id, company_id, origin, origin_id, amount, refunded_on, created_at)
             VALUES (gen_random_uuid(), $1, 'settlement', $2, 40, '2026-11-05', now())",
        )
        .bind(company_id)
        .bind(settlement_id)
        .execute(&pool)
        .await
        .unwrap();
        let day = date("2026-11-05");
        let ids = [salaries, maintenance];
        let expense = |category_id: Uuid, amount: i64| CategoryExpense {
            category_id,
            amount,
        };

        let mut all = find_category_expenses(&pool, company_id, &ids, day, day)
            .await
            .unwrap();
        all.sort_by_key(|expense| expense.amount);
        assert_eq!(all, [expense(maintenance, 960), expense(salaries, 5_900)]);
        assert_eq!(
            find_category_expenses_without_payroll(&pool, company_id, &ids, day, day)
                .await
                .unwrap(),
            [expense(maintenance, 300)]
        );

        let categories = repositories(&pool).categories;
        let all = categories.report(company_id, day, day).await.unwrap();
        let rest = categories
            .report_without_payroll(company_id, day, day)
            .await
            .unwrap();
        let figures = |totals: Vec<CategoryTotals>| -> Vec<(Uuid, i64, i64)> {
            totals
                .iter()
                .map(|line| (line.category_id, line.due, line.done))
                .collect()
        };
        assert_eq!(
            figures(all),
            [(maintenance, 1_000, 60), (salaries, 5_000, 900)]
        );
        assert_eq!(figures(rest), [(maintenance, 300, 0)]);
    }

    #[sqlx::test(migrations = false)]
    async fn find_category_expenses_counts_the_installment_amount_even_when_partially_paid(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let firewood = category(&pool, company_id, "Lenha", "expense").await;
        payable(&pool, company_id, firewood, &[("2026-03-10", 1_000)], false).await;
        sqlx::query("UPDATE finance.installments SET settled = 400")
            .execute(&pool)
            .await
            .unwrap();

        let found = find_category_expenses(
            &pool,
            company_id,
            &[firewood],
            date("2026-03-10"),
            date("2026-03-10"),
        )
        .await
        .unwrap();

        assert_eq!(found[0].amount, 1_000);
    }

    #[sqlx::test(migrations = false)]
    async fn category_figures_ignore_titles_and_transactions_of_another_company_in_the_category(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        let firewood = category(&pool, company_id, "Lenha", "expense").await;
        payable(
            &pool,
            other_company,
            firewood,
            &[("2026-03-10", 9_000)],
            false,
        )
        .await;
        transaction(
            &pool,
            other_company,
            firewood,
            "out",
            "2026-03-10",
            8_000,
            false,
        )
        .await;

        let found = find_category_expenses(
            &pool,
            company_id,
            &[firewood],
            date("2026-03-10"),
            date("2026-03-10"),
        )
        .await
        .unwrap();

        assert_eq!(found[0].amount, 0);
        let totals = repositories(&pool)
            .categories
            .report(company_id, date("2026-03-10"), date("2026-03-10"))
            .await
            .unwrap();
        assert_eq!((totals.len(), totals[0].due, totals[0].done), (1, 0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn find_category_expenses_fails_instead_of_wrapping_when_the_sum_overflows(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let firewood = category(&pool, company_id, "Lenha", "expense").await;
        payable(
            &pool,
            company_id,
            firewood,
            &[("2026-03-10", i64::MAX), ("2026-03-11", i64::MAX)],
            false,
        )
        .await;

        let result = find_category_expenses(
            &pool,
            company_id,
            &[firewood],
            date("2026-03-01"),
            date("2026-03-31"),
        )
        .await;

        assert!(result.is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn find_settings_answers_the_company_fee_and_none_while_not_set(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let unset = Uuid::now_v7();
        let never_saved = Uuid::now_v7();
        for (id, fee) in [(company_id, Some(120)), (unset, None)] {
            sqlx::query(
                "INSERT INTO finance.settings
                   (company_id, withdrawal_markup_per_sack, drying_cleaning_fee_per_sack)
                 VALUES ($1, 0, $2)",
            )
            .bind(id)
            .bind(fee)
            .execute(&pool)
            .await
            .unwrap();
        }

        let fee = |id| find_settings(&pool, id);

        assert_eq!(
            fee(company_id).await.unwrap().drying_cleaning_fee_per_sack,
            Some(120)
        );
        assert_eq!(fee(unset).await.unwrap().drying_cleaning_fee_per_sack, None);
        assert_eq!(
            fee(never_saved).await.unwrap().drying_cleaning_fee_per_sack,
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_salary_months_paid_in_the_company_by_any_origin(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (jose, maria) = (Uuid::now_v7(), Uuid::now_v7());
        let category_id = category(&pool, company, "Folha", "expense").await;
        let other_category = category(&pool, elsewhere, "Folha", "expense").await;
        let month = |text: &str| text.parse::<NaiveDate>().unwrap();
        // (company, category, partner, kind, month, status, origin_id)
        let rows = [
            (
                company,
                category_id,
                jose,
                "salary",
                "2026-09-01",
                "registered",
                None,
            ),
            (
                company,
                category_id,
                jose,
                "salary",
                "2026-10-01",
                "registered",
                Some(Uuid::now_v7()),
            ),
            (
                company,
                category_id,
                jose,
                "salary",
                "2026-11-01",
                "canceled",
                None,
            ),
            (
                company,
                category_id,
                jose,
                "advance",
                "2026-12-01",
                "registered",
                None,
            ),
            (
                company,
                category_id,
                maria,
                "salary",
                "2026-09-01",
                "registered",
                None,
            ),
            (
                elsewhere,
                other_category,
                jose,
                "salary",
                "2026-08-01",
                "registered",
                None,
            ),
        ];
        for (company_id, category_id, partner, kind, reference, status, origin_id) in rows {
            sqlx::query(
                "INSERT INTO finance.employee_payments
                   (id, company_id, employee_id, kind, reference_month, amount, due_on,
                    category_id, status, created_at, origin, origin_id)
                 VALUES ($1, $2, $3, $4, $5, 100, '2026-10-05', $6, $7, $8, $9, $10)",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(partner)
            .bind(kind)
            .bind(month(reference))
            .bind(category_id)
            .bind(status)
            .bind(Utc::now())
            .bind(if origin_id.is_some() {
                "scheduled_salary"
            } else {
                "manual"
            })
            .bind(origin_id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let months = [
            "2026-08-01",
            "2026-09-01",
            "2026-10-01",
            "2026-11-01",
            "2026-12-01",
        ]
        .map(month);

        // manual and scheduled count; canceled, other kinds and other companies do not
        assert_eq!(
            find_salary_payment_months(&pool, company, &[jose], &months)
                .await
                .unwrap(),
            HashSet::from([(jose, month("2026-09-01")), (jose, month("2026-10-01"))])
        );
        assert_eq!(
            find_salary_payment_months(&pool, company, &[jose, maria], &months[1..2])
                .await
                .unwrap(),
            HashSet::from([(jose, month("2026-09-01")), (maria, month("2026-09-01"))])
        );
        assert_eq!(
            find_salary_payment_months(&pool, elsewhere, &[jose], &months)
                .await
                .unwrap(),
            HashSet::from([(jose, month("2026-08-01"))])
        );
        assert!(
            find_salary_payment_months(&pool, company, &[], &months)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_partners_with_employee_payments_of_the_company_only(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (paid, titled, supplier, other) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let category_id = category(&pool, company, "Folha", "expense").await;
        let other_category = category(&pool, elsewhere, "Folha", "expense").await;
        for (company_id, employee_id, category_id, status) in [
            (company, paid, category_id, "canceled"),
            (elsewhere, other, other_category, "registered"),
        ] {
            sqlx::query(
                "INSERT INTO finance.employee_payments
                   (id, company_id, employee_id, kind, reference_month, amount, due_on,
                    category_id, status, created_at)
                 VALUES ($1, $2, $3, 'salary', '2026-09-01', 100, '2026-10-05', $4, $5, $6)",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(employee_id)
            .bind(category_id)
            .bind(status)
            .bind(Utc::now())
            .execute(&pool)
            .await
            .unwrap();
        }
        for (partner_id, origin) in [(titled, "employee_payment"), (supplier, "purchase")] {
            sqlx::query(
                "INSERT INTO finance.titles
                   (id, company_id, kind, partner_id, description, category_id, origin,
                    origin_id, created_at, deleted_at)
                 VALUES ($1, $2, 'payable', $3, 'Conta', $4, $5, $6, $7, $7)",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(partner_id)
            .bind(category_id)
            .bind(origin)
            .bind(Uuid::now_v7())
            .bind(Utc::now())
            .execute(&pool)
            .await
            .unwrap();
        }

        let mut expected = vec![paid, titled];
        expected.sort();

        assert_eq!(
            find_employee_payment_partner_ids(&pool, company)
                .await
                .unwrap(),
            expected
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_title_partner_id_answers_only_the_company_s_title(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let other_company_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        let title_id = Uuid::now_v7();
        let category_id = category(&pool, company_id, "Energia", "expense").await;
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at,
                deleted_at)
             VALUES ($1, $2, 'payable', $3, 'Conta', $4, 'manual', $5, $5)",
        )
        .bind(title_id)
        .bind(company_id)
        .bind(partner_id)
        .bind(category_id)
        .bind(Utc::now())
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            find_title_partner_id(&pool, company_id, title_id)
                .await
                .unwrap(),
            Some((Some(partner_id), "manual".to_string()))
        );
        assert_eq!(
            find_title_partner_id(&pool, other_company_id, title_id)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            find_title_partner_id(&pool, company_id, Uuid::now_v7())
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_settlement_title_id_answers_only_the_company_s_settlement(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let category_id = category(&pool, company_id, "Energia", "expense").await;
        payable(
            &pool,
            company_id,
            category_id,
            &[("2026-11-05", 100)],
            false,
        )
        .await;
        let title_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.titles")
            .fetch_one(&pool)
            .await
            .unwrap();
        let account_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ($1, $2, 'Caixa', 'cash', 0, '2026-01-01', $3)",
        )
        .bind(account_id)
        .bind(company_id)
        .bind(Utc::now())
        .execute(&pool)
        .await
        .unwrap();
        let settlement_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, account_id, amount, interest,
                discount, settled_on, created_at, deleted_at)
             VALUES ($1, $2, $3, 1, $4, 100, 0, 0, '2026-11-05', $5, $5)",
        )
        .bind(settlement_id)
        .bind(company_id)
        .bind(title_id)
        .bind(account_id)
        .bind(Utc::now())
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            find_settlement_title_id(&pool, company_id, settlement_id)
                .await
                .unwrap(),
            Some(title_id)
        );
        assert_eq!(
            find_settlement_title_id(&pool, Uuid::now_v7(), settlement_id)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            find_settlement_title_id(&pool, company_id, Uuid::now_v7())
                .await
                .unwrap(),
            None
        );
    }

    async fn settle(pool: &PgPool, company_id: Uuid, title_id: Uuid, account_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, account_id, amount, interest,
                discount, settled_on, created_at)
             VALUES ($1, $2, $3, 1, $4, 100, 0, 0, '2026-11-05', $5)",
        )
        .bind(id)
        .bind(company_id)
        .bind(title_id)
        .bind(account_id)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_company_s_payroll_titles_their_settlements_and_payroll_categories(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let energy = category(&pool, company_id, "Energia", "expense").await;
        let salaries = category(&pool, company_id, "Salários", "expense").await;
        sqlx::query("UPDATE finance.categories SET is_payroll = true WHERE id = $1")
            .bind(salaries)
            .execute(&pool)
            .await
            .unwrap();
        payable(&pool, company_id, energy, &[("2026-11-05", 100)], false).await;
        payable(&pool, company_id, salaries, &[("2026-11-05", 100)], true).await;
        let title_of = |category_id: Uuid| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, Uuid>(
                    "SELECT id FROM finance.titles WHERE category_id = $1",
                )
                .bind(category_id)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let (energy_title, payroll_title) = (title_of(energy).await, title_of(salaries).await);
        let account_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ($1, $2, 'Caixa', 'cash', 0, '2026-01-01', $3)",
        )
        .bind(account_id)
        .bind(company_id)
        .bind(Utc::now())
        .execute(&pool)
        .await
        .unwrap();
        settle(&pool, company_id, energy_title, account_id).await;
        let payroll_settlement = settle(&pool, company_id, payroll_title, account_id).await;

        let (payroll_entry, removed_entry) = (Uuid::now_v7(), Uuid::now_v7());
        for (id, category_id, removed) in [
            (payroll_entry, salaries, false),
            (removed_entry, salaries, true),
            (Uuid::now_v7(), energy, false),
        ] {
            sqlx::query(
                "INSERT INTO finance.transactions
                   (id, company_id, account_id, direction, amount, occurred_on, description,
                    origin, category_id, created_at, deleted_at)
                 VALUES ($1, $2, $3, 'out', 100, '2026-11-05', 'Lançamento', 'manual', $4, now(),
                         CASE WHEN $5 THEN now() END)",
            )
            .bind(id)
            .bind(company_id)
            .bind(account_id)
            .bind(category_id)
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        }

        let payroll_purchase = Uuid::now_v7();
        let energy_purchase = Uuid::now_v7();
        for (title_id, purchase) in [
            (payroll_title, payroll_purchase),
            (energy_title, energy_purchase),
        ] {
            sqlx::query(
                "UPDATE finance.titles SET origin = 'input_purchase', origin_id = $2 WHERE id = $1",
            )
            .bind(title_id)
            .bind(purchase)
            .execute(&pool)
            .await
            .unwrap();
        }

        let mut found = find_payroll_record_ids(&pool, company_id).await.unwrap();
        found.sort();
        let mut expected = vec![
            payroll_title,
            payroll_purchase,
            payroll_settlement,
            payroll_entry,
            removed_entry,
        ];
        expected.sort();
        assert_eq!(found, expected);
        assert!(has_payroll_titles(&pool, company_id).await.unwrap());
        assert!(!has_payroll_titles(&pool, Uuid::now_v7()).await.unwrap());
        assert_eq!(
            find_payroll_category_ids(&pool, company_id).await.unwrap(),
            vec![salaries]
        );
        assert!(
            find_payroll_record_ids(&pool, Uuid::now_v7())
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            find_payroll_category_ids(&pool, Uuid::now_v7())
                .await
                .unwrap()
                .is_empty()
        );
    }
}
