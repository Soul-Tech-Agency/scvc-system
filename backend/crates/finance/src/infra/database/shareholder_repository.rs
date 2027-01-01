use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::figure_rules::{encontro_shares, owed_mark, reversed_shares, still_owed, undone_bills};
use super::{conflict, corrupt, write_error};
use crate::application::repositories::traits::shareholder_repository::{
    AdvanceLine, FarmChoice, Lines, PaidBillLine, PartnerLines, PositionSnapshot,
    PurchaseBreakdown, ReturnLine, ShareholderChanges, ShareholderRepository,
    TITLE_HAS_SHAREHOLDER_MARK, TitleLine,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::application::usecases::reversal::UNDONE_LEFT_ZERO_ACTIVE;
use crate::enterprise::entities::shareholder_bill_mark::{
    ShareholderBillMark, ShareholderBillMarkRecord, Unmarking,
};
use crate::enterprise::entities::shareholder_reference_price::{
    ShareholderReferencePrice, ShareholderReferencePriceRecord,
};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;

pub(super) const TITLE_LINES: &str = concat!(
    "WITH lines AS (
   SELECT t.id, COALESCE(r.partner_id, t.partner_id) AS partner_id,
          t.partner_id AS store_id, t.kind, t.description, t.origin, t.origin_id,
          c.name AS category_name,
          SUM(i.amount::numeric) AS amount,
          SUM(i.settled::numeric - COALESCE(v.amount, 0)) AS settled_amount,
          SUM(COALESCE(v.amount, 0)) AS reversed_amount,
          SUM(COALESCE(x.amount, 0)) AS encontro_amount,
          SUM(i.amount::numeric - i.settled::numeric) AS open_amount,
          MIN(i.due_on) FILTER (WHERE i.settled < i.amount) AS next_due_on
   FROM finance.titles t
   JOIN finance.installments i ON i.title_id = t.id
   LEFT JOIN finance.title_reimbursements r
     ON r.title_id = i.title_id AND r.installment_number = i.number AND r.undone_at IS NULL
   LEFT JOIN ",
    reversed_shares!(),
    " v ON v.title_id = i.title_id AND v.installment_number = i.number
   LEFT JOIN ",
    encontro_shares!(),
    " x ON x.title_id = i.title_id AND x.installment_number = i.number
   LEFT JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
   WHERE t.company_id = $1 AND t.deleted_at IS NULL
     AND t.id IN (
            SELECT id FROM finance.titles WHERE partner_id = ANY($2)
            UNION ALL
            SELECT title_id FROM finance.title_reimbursements
            WHERE company_id = $1 AND partner_id = ANY($2) AND undone_at IS NULL)
     AND COALESCE(r.partner_id, t.partner_id) = ANY($2)
     AND ((t.kind = 'payable' AND t.origin <> 'employee_payment')
       OR (t.kind = 'receivable'
           AND t.origin NOT IN ('withdrawal', 'service_statement', 'waiver_shortfall_charge')))",
    owed_mark!(),
    "
   GROUP BY t.id, r.partner_id, c.name
   HAVING SUM(i.amount - i.settled) > 0
 )"
);

const PAID_BILLS: &str = "WITH bills AS (
   SELECT m.id AS mark_id, m.title_id, m.partner_id, t.partner_id AS payee_id, t.description,
          m.marked_by, m.marked_at,
          MAX(s.settled_on) AS last_settled_on,
          COALESCE(SUM(s.amount::numeric + s.interest::numeric - s.discount::numeric
            - COALESCE((SELECT SUM(r.amount) FROM finance.expense_refunds r
                        WHERE r.company_id = $1 AND r.origin = 'settlement' AND r.origin_id = s.id
                          AND r.reversed_at IS NULL), 0)), 0)
            AS paid_amount
   FROM finance.shareholder_bill_marks m
   JOIN finance.titles t ON t.id = m.title_id AND t.company_id = m.company_id
                        AND t.deleted_at IS NULL
   LEFT JOIN finance.settlements s ON s.title_id = t.id AND s.deleted_at IS NULL
                                  AND s.kind IN ('payment', 'intercompany')
   WHERE m.company_id = $1 AND m.partner_id = ANY($2) AND m.unmarked_at IS NULL
   GROUP BY m.id, t.id
 )";

/// The first line of a partner always comes: it carries his count and his total.
const ADVANCES: &str = "WITH advances AS (
   SELECT c.id, c.partner_id, c.number, c.closed_at IS NOT NULL AS closed, c.created_at,
          SUM(v.amount::numeric - COALESCE(m.amount, 0)) AS balance
   FROM finance.contracts c
   JOIN finance.contract_advances v
     ON v.company_id = c.company_id AND v.contract_id = c.id AND v.reversed_at IS NULL
   LEFT JOIN (SELECT contract_advance_id, SUM(amount::numeric) AS amount
              FROM finance.contract_advance_moves
              WHERE company_id = $1 AND reversed_at IS NULL
              GROUP BY contract_advance_id) m ON m.contract_advance_id = v.id
   WHERE c.company_id = $1 AND c.kind = 'purchase' AND c.partner_id = ANY($2)
   GROUP BY c.id
   HAVING SUM(v.amount::numeric - COALESCE(m.amount, 0)) > 0
 ), ranked AS (
   SELECT advances.*,
          ROW_NUMBER() OVER (PARTITION BY partner_id ORDER BY created_at, id) AS position,
          COUNT(*) OVER (PARTITION BY partner_id) AS lines,
          SUM(balance) OVER (PARTITION BY partner_id) AS total
   FROM advances
 )
 SELECT partner_id, id, number, closed, balance, lines, total
 FROM ranked
 WHERE position <= GREATEST($3, 1)
 ORDER BY partner_id, position";

/// The money paid on the bills of undone operations, less its refunds, and what an advance paid of
/// them, as it is money too; as in `ADVANCES`, the first
/// line of a partner and kind always comes.
pub(super) const RETURNS: &str = concat!(
    "WITH returns AS (
   SELECT t.id, t.partner_id, t.kind, t.description, MAX(s.settled_on) AS last_settled_on,
          SUM(s.amount::numeric + s.interest::numeric - s.discount::numeric
            - COALESCE((SELECT SUM(r.amount) FROM finance.expense_refunds r
                        WHERE r.company_id = $1 AND r.origin = 'settlement' AND r.origin_id = s.id
                          AND r.reversed_at IS NULL), 0)) AS amount
   FROM finance.titles t
   JOIN finance.settlements s ON s.title_id = t.id AND s.deleted_at IS NULL
   LEFT JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
   WHERE t.company_id = $1 AND t.partner_id = ANY($2) AND t.origin <> 'withdrawal'
     AND (s.kind IN ('payment', 'intercompany') OR o.purpose = 'contract_advance')
     AND t.id IN (",
    undone_bills!(),
    ")
   GROUP BY t.id
 ), ranked AS (
   SELECT returns.*,
          ROW_NUMBER() OVER (PARTITION BY partner_id, kind ORDER BY last_settled_on, id) AS position,
          COUNT(*) OVER (PARTITION BY partner_id, kind) AS lines,
          SUM(amount) OVER (PARTITION BY partner_id, kind) AS total
   FROM returns
   WHERE amount > 0
 )
 SELECT partner_id, kind, id, description,
        EXISTS (SELECT 1 FROM finance.payroll_titles y
                WHERE y.company_id = $1 AND y.title_id = ranked.id) AS payroll,
        last_settled_on, amount, lines, total
 FROM ranked
 WHERE position <= GREATEST($3, 1)
 ORDER BY partner_id, kind, position"
);

const OWED_BY_COMPANIES: &str = "SELECT o.company_id,
        SUM(i.amount::numeric - i.settled::numeric) AS open_amount
 FROM (SELECT receivable_title_id AS title_id, expense_company_id AS company_id
       FROM finance.intercompany_payments
       WHERE account_company_id = $1 AND deleted_at IS NULL
       UNION ALL
       SELECT expense_receivable_id, account_company_id
       FROM finance.intercompany_refunds
       WHERE expense_company_id = $1 AND reversed_at IS NULL) o
 JOIN finance.titles t ON t.id = o.title_id AND t.company_id = $1 AND t.deleted_at IS NULL
 JOIN finance.installments i ON i.title_id = t.id
 WHERE o.company_id IS NOT NULL
 GROUP BY o.company_id
 HAVING SUM(i.amount::numeric - i.settled::numeric) > 0
 ORDER BY o.company_id";

const SELECT_MARKS: &str = "SELECT id, company_id, title_id, partner_id, marked_by, marked_at,
        unmarked_by, unmarked_at, unmark_reason
 FROM finance.shareholder_bill_marks";

const SELECT_PRICES: &str = "SELECT id, company_id, partner_id, product_id, price_per_sack,
        created_by, created_at
 FROM finance.shareholder_reference_prices";

#[derive(sqlx::FromRow)]
struct TitleLineRow {
    id: Uuid,
    partner_id: Uuid,
    kind: String,
    description: String,
    origin: String,
    category_name: Option<String>,
    payroll: bool,
    amount: Decimal,
    settled_amount: Decimal,
    encontro_amount: Decimal,
    reversed_amount: Decimal,
    open_amount: Decimal,
    next_due_on: Option<NaiveDate>,
    purchase_id: Option<Uuid>,
    purchased_on: Option<NaiveDate>,
    gross_value: Option<Decimal>,
    withheld: Option<Decimal>,
}

#[derive(sqlx::FromRow)]
struct PaidBillRow {
    mark_id: Uuid,
    title_id: Uuid,
    partner_id: Uuid,
    payee_id: Option<Uuid>,
    description: String,
    payroll: bool,
    marked_by: Uuid,
    marked_at: DateTime<Utc>,
    last_settled_on: Option<NaiveDate>,
    paid_amount: Decimal,
}

type TotalRow = (Uuid, String, i64, Decimal);

type MarkRow = (
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    DateTime<Utc>,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<String>,
);

type AdvanceRow = (Uuid, Uuid, Option<String>, bool, Decimal, i64, Decimal);

pub(super) type ReturnRow = (
    Uuid,
    String,
    Uuid,
    String,
    bool,
    NaiveDate,
    Decimal,
    i64,
    Decimal,
);

type PriceRow = (Uuid, Uuid, Uuid, Uuid, i64, Uuid, DateTime<Utc>);

fn wide(value: Decimal) -> Result<i128, RepositoryError> {
    i128::try_from(value.trunc()).map_err(|error| RepositoryError::Unexpected(Box::new(error)))
}

fn mark_of(row: MarkRow) -> Result<ShareholderBillMark, RepositoryError> {
    let (id, company_id, title_id, partner_id, marked_by, marked_at, by, at, reason) = row;
    let unmarking = match (by, at, reason) {
        (None, None, None) => None,
        (Some(by), Some(at), Some(reason)) => Some(Unmarking { by, at, reason }),
        _ => {
            return Err(corrupt(DomainError::Invalid {
                field: "unmarked_at",
                message: "Marcação com o desmarcar incompleto.".to_string(),
            }));
        }
    };
    Ok(ShareholderBillMark::restore(ShareholderBillMarkRecord {
        id,
        company_id,
        title_id,
        partner_id,
        marked_by,
        marked_at,
        unmarking,
    }))
}

fn price_of(row: PriceRow) -> Result<ShareholderReferencePrice, RepositoryError> {
    let (id, company_id, partner_id, product_id, price_per_sack, created_by, created_at) = row;
    ShareholderReferencePrice::restore(ShareholderReferencePriceRecord {
        id,
        company_id,
        partner_id,
        product_id,
        price_per_sack,
        created_by,
        created_at,
    })
    .map_err(corrupt)
}

fn title_line(row: TitleLineRow) -> Result<TitleLine, RepositoryError> {
    let purchase = match (row.purchase_id, row.purchased_on) {
        (Some(purchase_id), Some(occurred_on)) => Some(PurchaseBreakdown {
            purchase_id,
            occurred_on,
            gross_value: row.gross_value.map(wide).transpose()?.unwrap_or(0),
            withheld: row.withheld.map(wide).transpose()?.unwrap_or(0),
        }),
        _ => None,
    };
    Ok(TitleLine {
        title_id: row.id,
        partner_id: row.partner_id,
        description: row.description,
        origin: row.origin.parse::<TitleOriginKind>().map_err(corrupt)?,
        category_name: row.category_name,
        payroll: row.payroll,
        next_due_on: row.next_due_on,
        amount: wide(row.amount)?,
        settled_amount: wide(row.settled_amount)?,
        encontro_amount: wide(row.encontro_amount)?,
        reversed_amount: wide(row.reversed_amount)?,
        open_amount: wide(row.open_amount)?,
        purchase,
    })
}

pub struct PgShareholderRepository {
    pool: PgPool,
}

impl PgShareholderRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn title_lines(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_ids: &[Uuid],
    limit: i64,
) -> Result<Vec<TitleLineRow>, RepositoryError> {
    let query = format!(
        "{TITLE_LINES}, ranked AS (
           SELECT lines.*, ROW_NUMBER() OVER (
             PARTITION BY partner_id, kind ORDER BY next_due_on NULLS LAST, id) AS position
           FROM lines
         )
         SELECT r.id, r.partner_id, r.kind, r.description, r.origin, r.category_name, r.amount,
                r.settled_amount, r.encontro_amount, r.reversed_amount, r.open_amount, r.next_due_on,
                EXISTS (SELECT 1 FROM finance.payroll_titles y
                        WHERE y.company_id = $1 AND y.title_id = r.id) AS payroll,
                p.id AS purchase_id, p.purchased_on,
                (SELECT COALESCE(SUM(pi.value::numeric), 0) FROM finance.purchase_items pi
                 WHERE pi.purchase_id = p.id) AS gross_value,
                (SELECT COALESCE(SUM(pw.amount::numeric), 0) FROM finance.purchase_withholdings pw
                 WHERE pw.purchase_id = p.id AND pw.status = 'withheld') AS withheld
         FROM ranked r
         LEFT JOIN finance.purchases p
           ON r.origin = 'purchase' AND r.partner_id = r.store_id
              AND p.id = r.origin_id AND p.company_id = $1
         WHERE r.position <= $3
         ORDER BY r.partner_id, r.kind, r.position"
    );
    Ok(
        sqlx::query_as::<_, TitleLineRow>(sqlx::AssertSqlSafe(still_owed(&query)))
            .bind(company_id)
            .bind(partner_ids)
            .bind(limit)
            .fetch_all(&mut *conn)
            .await?,
    )
}

async fn title_totals(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_ids: &[Uuid],
) -> Result<Vec<TotalRow>, RepositoryError> {
    let query = format!(
        "{TITLE_LINES}
         SELECT partner_id, kind, COUNT(*), COALESCE(SUM(open_amount), 0)::numeric
         FROM lines GROUP BY partner_id, kind"
    );
    Ok(
        sqlx::query_as::<_, TotalRow>(sqlx::AssertSqlSafe(still_owed(&query)))
            .bind(company_id)
            .bind(partner_ids)
            .fetch_all(&mut *conn)
            .await?,
    )
}

async fn paid_bills(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_ids: &[Uuid],
    limit: i64,
) -> Result<Vec<PaidBillRow>, RepositoryError> {
    let query = format!(
        "{PAID_BILLS}, ranked AS (
           SELECT bills.*, ROW_NUMBER() OVER (
             PARTITION BY partner_id ORDER BY last_settled_on NULLS LAST, mark_id) AS position
           FROM bills
         )
         SELECT mark_id, title_id, partner_id, payee_id, description, marked_by, marked_at,
                last_settled_on, EXISTS (SELECT 1 FROM finance.payroll_titles y
                        WHERE y.company_id = $1 AND y.title_id = ranked.title_id) AS payroll,
                paid_amount
         FROM ranked WHERE position <= $3
         ORDER BY partner_id, position"
    );
    Ok(sqlx::query_as::<_, PaidBillRow>(sqlx::AssertSqlSafe(query))
        .bind(company_id)
        .bind(partner_ids)
        .bind(limit)
        .fetch_all(&mut *conn)
        .await?)
}

async fn paid_totals(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_ids: &[Uuid],
) -> Result<Vec<(Uuid, i64, Decimal)>, RepositoryError> {
    let query = format!(
        "{PAID_BILLS}
         SELECT partner_id, COUNT(*), COALESCE(SUM(paid_amount), 0)::numeric
         FROM bills GROUP BY partner_id"
    );
    Ok(
        sqlx::query_as::<_, (Uuid, i64, Decimal)>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(partner_ids)
            .fetch_all(&mut *conn)
            .await?,
    )
}

fn lines_of_kind<'a>(lines: &'a mut PartnerLines, kind: &str) -> Option<&'a mut Lines<TitleLine>> {
    match kind {
        "payable" => Some(&mut lines.open_payables),
        "receivable" => Some(&mut lines.open_receivables),
        _ => None,
    }
}

fn unknown_kind(kind: &str) -> RepositoryError {
    corrupt(DomainError::Invalid {
        field: "kind",
        message: format!("Tipo de conta desconhecido: {kind}."),
    })
}

#[async_trait]
impl ShareholderRepository for PgShareholderRepository {
    async fn position(
        &self,
        company_id: Uuid,
        partner_id: Option<Uuid>,
        limit: usize,
    ) -> Result<PositionSnapshot, RepositoryError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let shareholder_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT partner_id FROM finance.settings_shareholders
             WHERE company_id = $1 AND ($2::uuid IS NULL OR partner_id = $2)
             ORDER BY partner_id",
        )
        .bind(company_id)
        .bind(partner_id)
        .fetch_all(&mut *tx)
        .await?;
        let mut lines: HashMap<Uuid, PartnerLines> = shareholder_ids
            .iter()
            .map(|id| (*id, PartnerLines::default()))
            .collect();
        if shareholder_ids.is_empty() {
            tx.commit().await?;
            return Ok(PositionSnapshot::default());
        }
        for (partner, kind, count, total) in
            title_totals(&mut tx, company_id, &shareholder_ids).await?
        {
            let entry = lines.entry(partner).or_default();
            let target = lines_of_kind(entry, &kind).ok_or_else(|| unknown_kind(&kind))?;
            target.count = count;
            target.total = wide(total)?;
        }
        if limit > 0 {
            for row in title_lines(&mut tx, company_id, &shareholder_ids, limit).await? {
                let kind = row.kind.clone();
                let line = title_line(row)?;
                let entry = lines.entry(line.partner_id).or_default();
                lines_of_kind(entry, &kind)
                    .ok_or_else(|| unknown_kind(&kind))?
                    .items
                    .push(line);
            }
        }
        for (partner, count, total) in paid_totals(&mut tx, company_id, &shareholder_ids).await? {
            let bills = &mut lines.entry(partner).or_default().paid_bills;
            bills.count = count;
            bills.total = wide(total)?;
        }
        if limit > 0 {
            for row in paid_bills(&mut tx, company_id, &shareholder_ids, limit).await? {
                let line = PaidBillLine {
                    mark_id: row.mark_id,
                    title_id: row.title_id,
                    partner_id: row.partner_id,
                    payee_id: row.payee_id,
                    description: row.description,
                    payroll: row.payroll,
                    last_settled_on: row.last_settled_on,
                    paid_amount: wide(row.paid_amount)?,
                    marked_by: row.marked_by,
                    marked_at: row.marked_at,
                };
                lines
                    .entry(line.partner_id)
                    .or_default()
                    .paid_bills
                    .items
                    .push(line);
            }
        }
        let advances = sqlx::query_as::<_, AdvanceRow>(ADVANCES)
            .bind(company_id)
            .bind(&shareholder_ids)
            .bind(limit)
            .fetch_all(&mut *tx)
            .await?;
        for (partner, contract_id, contract_number, closed, balance, count, total) in advances {
            let advances = &mut lines.entry(partner).or_default().advances;
            advances.count = count;
            advances.total = wide(total)?;
            if limit > 0 {
                advances.items.push(AdvanceLine {
                    contract_id: Some(contract_id),
                    contract_number,
                    closed,
                    balance: wide(balance)?,
                });
            }
        }
        if UNDONE_LEFT_ZERO_ACTIVE {
            let returns = sqlx::query_as::<_, ReturnRow>(RETURNS)
                .bind(company_id)
                .bind(&shareholder_ids)
                .bind(limit)
                .fetch_all(&mut *tx)
                .await?;
            for row in returns {
                let (partner, kind, title_id, description, payroll, on, amount, count, total) = row;
                let entry = lines.entry(partner).or_default();
                let returns = match kind.as_str() {
                    "payable" => &mut entry.returns_from_him,
                    "receivable" => &mut entry.returns_to_him,
                    _ => return Err(unknown_kind(&kind)),
                };
                returns.count = count;
                returns.total = wide(total)?;
                if limit > 0 {
                    returns.items.push(ReturnLine {
                        title_id,
                        description,
                        payroll,
                        last_settled_on: on,
                        amount: wide(amount)?,
                    });
                }
            }
        }
        let prices = sqlx::query_as::<_, PriceRow>(
            "SELECT DISTINCT ON (partner_id, product_id) id, company_id, partner_id, product_id,
                    price_per_sack, created_by, created_at
             FROM finance.shareholder_reference_prices
             WHERE company_id = $1 AND partner_id = ANY($2)
             ORDER BY partner_id, product_id, created_at DESC, id DESC",
        )
        .bind(company_id)
        .bind(&shareholder_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(price_of)
        .collect::<Result<Vec<_>, _>>()?;
        tx.commit().await?;
        Ok(PositionSnapshot {
            shareholder_ids,
            lines,
            prices,
        })
    }

    async fn owed_by_companies(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, i128)>, RepositoryError> {
        sqlx::query_as::<_, (Uuid, Decimal)>(OWED_BY_COMPANIES)
            .bind(company_id)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|(other, open)| Ok((other, wide(open)?)))
            .collect()
    }

    async fn farm_choices(&self, company_id: Uuid) -> Result<Vec<FarmChoice>, RepositoryError> {
        Ok(sqlx::query_as::<_, (Uuid, Uuid, Uuid, DateTime<Utc>)>(
            "SELECT farm_company_id, partner_id, linked_by, linked_at
             FROM finance.shareholder_farms
             WHERE company_id = $1
             ORDER BY farm_company_id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(
            |(farm_company_id, partner_id, linked_by, linked_at)| FarmChoice {
                farm_company_id,
                partner_id,
                linked_by,
                linked_at,
            },
        )
        .collect())
    }

    async fn price(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShareholderReferencePrice>, RepositoryError> {
        let query = format!("{SELECT_PRICES} WHERE company_id = $1 AND id = $2");
        sqlx::query_as::<_, PriceRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(price_of)
            .transpose()
    }

    async fn current_price(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<ShareholderReferencePrice>, RepositoryError> {
        let query = format!(
            "{SELECT_PRICES}
             WHERE company_id = $1 AND partner_id = $2 AND product_id = $3
             ORDER BY created_at DESC, id DESC LIMIT 1"
        );
        sqlx::query_as::<_, PriceRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(partner_id)
            .bind(product_id)
            .fetch_optional(&self.pool)
            .await?
            .map(price_of)
            .transpose()
    }

    async fn live_mark(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShareholderBillMark>, RepositoryError> {
        let query =
            format!("{SELECT_MARKS} WHERE company_id = $1 AND id = $2 AND unmarked_at IS NULL");
        sqlx::query_as::<_, MarkRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(mark_of)
            .transpose()
    }

    async fn marks_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<ShareholderBillMark>, RepositoryError> {
        let query = format!(
            "{SELECT_MARKS} WHERE company_id = $1 AND title_id = $2 ORDER BY marked_at, id"
        );
        sqlx::query_as::<_, MarkRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(title_id)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(mark_of)
            .collect()
    }

    async fn live_mark_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Option<ShareholderBillMark>, RepositoryError> {
        let query = format!(
            "{SELECT_MARKS} WHERE company_id = $1 AND title_id = $2 AND unmarked_at IS NULL"
        );
        sqlx::query_as::<_, MarkRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(title_id)
            .fetch_optional(&self.pool)
            .await?
            .map(mark_of)
            .transpose()
    }
}

pub(super) async fn write_shareholder(
    conn: &mut PgConnection,
    changes: &ShareholderChanges,
) -> Result<(), RepositoryError> {
    for price in &changes.reference_prices {
        sqlx::query(
            "INSERT INTO finance.shareholder_reference_prices
               (id, company_id, partner_id, product_id, price_per_sack, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(price.id())
        .bind(price.company_id())
        .bind(price.partner_id())
        .bind(price.product_id())
        .bind(price.price_per_sack())
        .bind(price.created_by())
        .bind(price.created_at())
        .execute(&mut *conn)
        .await?;
    }
    for change in &changes.bill_marks {
        match change {
            Stored::New(mark) => {
                sqlx::query(
                    "INSERT INTO finance.shareholder_bill_marks
                       (id, company_id, title_id, partner_id, marked_by, marked_at)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(mark.id())
                .bind(mark.company_id())
                .bind(mark.title_id())
                .bind(mark.partner_id())
                .bind(mark.marked_by())
                .bind(mark.marked_at())
                .execute(&mut *conn)
                .await
                .map_err(write_error)?;
            }
            Stored::Changed(mark) => {
                let Some(unmarking) = mark.unmarking() else {
                    return Err(conflict("shareholder_bill_marks"));
                };
                let updated = sqlx::query(
                    "UPDATE finance.shareholder_bill_marks
                     SET unmarked_by = $3, unmarked_at = $4, unmark_reason = $5
                     WHERE company_id = $1 AND id = $2 AND unmarked_at IS NULL",
                )
                .bind(mark.company_id())
                .bind(mark.id())
                .bind(unmarking.by)
                .bind(unmarking.at)
                .bind(&unmarking.reason)
                .execute(&mut *conn)
                .await?;
                if updated.rows_affected() != 1 {
                    return Err(conflict("shareholder_bill_marks"));
                }
            }
        }
    }
    for change in &changes.farm_choices {
        let written = match (change.seen, change.partner_id) {
            (None, None) => continue,
            (None, Some(partner_id)) => {
                sqlx::query(
                    "INSERT INTO finance.shareholder_farms
                       (company_id, farm_company_id, partner_id, linked_by, linked_at)
                     VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT DO NOTHING",
                )
                .bind(change.company_id)
                .bind(change.farm_company_id)
                .bind(partner_id)
                .bind(change.linked_by)
                .bind(change.linked_at)
                .execute(&mut *conn)
                .await?
            }
            (Some(seen), Some(partner_id)) => {
                sqlx::query(
                    "UPDATE finance.shareholder_farms
                     SET partner_id = $3, linked_by = $4, linked_at = $5
                     WHERE company_id = $1 AND farm_company_id = $2 AND partner_id = $6",
                )
                .bind(change.company_id)
                .bind(change.farm_company_id)
                .bind(partner_id)
                .bind(change.linked_by)
                .bind(change.linked_at)
                .bind(seen)
                .execute(&mut *conn)
                .await?
            }
            (Some(seen), None) => {
                sqlx::query(
                    "DELETE FROM finance.shareholder_farms
                     WHERE company_id = $1 AND farm_company_id = $2 AND partner_id = $3",
                )
                .bind(change.company_id)
                .bind(change.farm_company_id)
                .bind(seen)
                .execute(&mut *conn)
                .await?
            }
        };
        if written.rows_affected() != 1 {
            return Err(conflict("shareholder_farms"));
        }
    }
    Ok(())
}

pub(super) async fn purge_title_marks(
    conn: &mut PgConnection,
    title: &Title,
    audited: &[Uuid],
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT id FROM finance.titles WHERE id = $1 AND company_id = $2 FOR UPDATE")
        .bind(title.id())
        .bind(title.company_id())
        .fetch_optional(&mut *conn)
        .await?;
    let marks: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, unmarked_at IS NULL FROM finance.shareholder_bill_marks
         WHERE title_id = $1 AND company_id = $2",
    )
    .bind(title.id())
    .bind(title.company_id())
    .fetch_all(&mut *conn)
    .await?;
    if marks.iter().any(|(_, live)| *live) {
        return Err(RepositoryError::Conflict(
            TITLE_HAS_SHAREHOLDER_MARK.to_string(),
        ));
    }
    if marks.iter().any(|(id, _)| !audited.contains(id)) {
        return Err(conflict("shareholder_bill_marks"));
    }
    if !marks.is_empty() {
        sqlx::query(
            "DELETE FROM finance.shareholder_bill_marks
             WHERE title_id = $1 AND company_id = $2 AND unmarked_at IS NOT NULL",
        )
        .bind(title.id())
        .bind(title.company_id())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
