use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::document_repository::is_payroll_payment;
use super::figure_rules::{
    is_open, is_past_due, open_amount, owed_mark, reversed_shares, still_owed, undone_bills,
};
use super::payroll_records::is_intercompany_payroll_title;
use super::queries::find_payroll_among;
use crate::application::repositories::traits::title_repository::{
    Presence, TitleAuthor, TitleFilter, TitlePage, TitleRepository, TitleStatusFilter,
};
use crate::application::usecases::document::PAYROLL_LINE;
use crate::application::usecases::reversal::UNDONE_LEFT_ZERO_ACTIVE;
use crate::enterprise::entities::monthly_withholding::MonthGuide;
use crate::enterprise::entities::title::{Installment, Reimbursement, Title, TitleRecord};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

macro_rules! select_titles {
    () => {
        "SELECT t.id, t.company_id, t.kind, t.partner_id, t.description, t.category_id, t.origin,
                t.origin_id, t.planting_id, t.machine_id, t.purchase_request_id,
                t.fiscal_invoice_id, t.version, t.created_at, t.deleted_at, t.origin_seq,
                t.reversed_by_offset_id
         FROM finance.titles t"
    };
}

macro_rules! filtered_titles {
    () => {
        concat!(
            "WITH summary AS (
           SELECT t.id,
                  SUM(",
            open_amount!(),
            ") AS open_amount,
                  SUM(i.settled) AS settled_amount,
                  t.reversed_by_offset_id IS NOT NULL AS retired,
                  MIN(i.due_on) FILTER (WHERE ",
            is_open!(),
            ") AS next_due_on,
                  COALESCE(SUM(",
            open_amount!(),
            ")
                    FILTER (WHERE ",
            is_open!(),
            " AND ",
            is_past_due!("$9"),
            owed_mark!(),
            "), 0) AS overdue_amount,
                  COALESCE(SUM(",
            open_amount!(),
            ")
                    FILTER (WHERE ($3::uuid IS NULL
                      OR COALESCE(r.partner_id, t.partner_id) = $3)",
            owed_mark!(),
            "), 0) AS owed_amount,
                  COALESCE(SUM(",
            open_amount!(),
            ")
                    FILTER (WHERE ",
            is_open!(),
            " AND ",
            is_past_due!("$9"),
            " AND ($3::uuid IS NULL
                      OR COALESCE(r.partner_id, t.partner_id) = $3)",
            owed_mark!(),
            "), 0) AS owed_overdue,
                  BOOL_OR(($7::date IS NULL OR i.due_on >= $7)
                      AND ($8::date IS NULL OR i.due_on <= $8)) AS due_in_period
           FROM finance.titles t
           JOIN finance.installments i ON i.title_id = t.id
           LEFT JOIN finance.title_reimbursements r
             ON r.title_id = i.title_id AND r.installment_number = i.number
                AND r.undone_at IS NULL
           WHERE t.company_id = $1 AND t.deleted_at IS NULL
             AND ($2::text IS NULL OR t.kind = $2)
             AND ($4::uuid IS NULL OR t.category_id = $4)
             AND ($5::text IS NULL OR t.origin = $5 OR ($5 = 'sale' AND t.origin = 'sale_allocation'))
             AND ($6::uuid IS NULL OR t.origin_id = $6)
             AND ($11::uuid IS NULL OR t.planting_id = $11)
             AND ($12::uuid IS NULL OR t.machine_id = $12)
           GROUP BY t.id
         ), filtered AS (
           SELECT summary.* FROM summary
           CROSS JOIN LATERAL (
             SELECT COALESCE(SUM(s.amount) FILTER (WHERE o.purpose <> 'reversal'), 0)
                      AS not_charged,
                    COALESCE(SUM(s.amount) FILTER (WHERE o.purpose = 'reversal'), 0) AS reversed
             FROM finance.settlements s
             JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
             WHERE $10::text IN ('settled', 'not_charged', 'reversed')
               AND summary.open_amount = 0
               AND s.company_id = $1 AND s.title_id = summary.id
               AND s.deleted_at IS NULL AND o.deleted_at IS NULL
               AND o.purpose IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged',
                                 'reversal')
           ) apart
           WHERE due_in_period
             AND ($10::text IS NULL
               OR ($10 = 'open' AND open_amount > 0)
               OR ($10 = 'overdue' AND overdue_amount > 0)
               OR ($10 = 'settled' AND open_amount = 0 AND NOT retired
                    AND settled_amount > not_charged + reversed)
               OR ($10 = 'not_charged' AND open_amount = 0 AND NOT retired AND not_charged > 0
                    AND settled_amount = not_charged + reversed)
               OR ($10 = 'reversed' AND open_amount = 0
                    AND (retired OR (reversed > 0 AND settled_amount = reversed))))
         )"
        )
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
    machine_id: Option<Uuid>,
    purchase_request_id: Option<Uuid>,
    fiscal_invoice_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    origin_seq: i16,
    reversed_by_offset_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct InstallmentRow {
    title_id: Uuid,
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
    reimbursement_id: Option<Uuid>,
    reimbursed_partner_id: Option<Uuid>,
    paid_on: Option<NaiveDate>,
    marked_at: Option<DateTime<Utc>>,
}

impl InstallmentRow {
    fn reimbursement(&self) -> Option<Reimbursement> {
        Some(Reimbursement {
            id: self.reimbursement_id?,
            partner_id: self.reimbursed_partner_id?,
            paid_on: self.paid_on?,
            created_at: self.marked_at?,
        })
    }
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
        "SELECT i.title_id, i.number, i.due_on, i.amount, i.settled, r.id AS reimbursement_id,
                r.partner_id AS reimbursed_partner_id, r.paid_on, r.created_at AS marked_at
         FROM finance.installments i
         LEFT JOIN finance.title_reimbursements r
           ON r.title_id = i.title_id AND r.installment_number = i.number AND r.undone_at IS NULL
         WHERE i.title_id = ANY($1) ORDER BY i.title_id, i.number",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?
    {
        let reimbursement = row.reimbursement();
        installments.entry(row.title_id).or_default().push(
            Installment::restore(
                row.number,
                row.due_on,
                row.amount,
                row.settled,
                reimbursement,
            )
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
                machine_id: row.machine_id,
                purchase_request_id: row.purchase_request_id,
                fiscal_invoice_id: row.fiscal_invoice_id,
                installments: installments.remove(&row.id).unwrap_or_default(),
                version: row.version,
                created_at: row.created_at,
                deleted_at: row.deleted_at,
                origin_seq: row.origin_seq,
                reversed_by_offset_id: row.reversed_by_offset_id,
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
        // The title row and its installments are two reads: one snapshot, or a commit between
        // them pairs the old `version` with the new `settled` (ADR 0025 AC-13: the late payment
        // then answers 422 instead of the 409 `check_version` owes it).
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_as::<_, TitleRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        let titles = assemble(&mut tx, rows).await?;
        tx.commit().await?;
        Ok(titles.into_iter().next())
    }
}

/// The documents filters (ADR 0016 Decision 3, M4): each clause is appended only when its
/// parameter is set, as a hashed semi- or anti-join on a set-shaped view filtered by the
/// company ($1). No extra bind parameter is needed.
pub(super) fn document_clauses(filter: &TitleFilter, q_param: usize) -> String {
    let mut clauses = String::new();
    if filter.partner_id.is_some() {
        clauses.push_str(
            " AND t.id IN (SELECT id FROM finance.titles WHERE partner_id = $3
                          UNION ALL
                          SELECT title_id FROM finance.title_reimbursements
                          WHERE company_id = $1 AND partner_id = $3 AND undone_at IS NULL)",
        );
    }
    match filter.receipt {
        Some(Presence::Without) => clauses.push_str(
            " AND t.id IN (SELECT title_id FROM finance.titles_missing_receipt WHERE company_id = $1)",
        ),
        Some(Presence::With) => clauses.push_str(
            " AND t.id IN (SELECT title_id FROM finance.settlements
                          WHERE company_id = $1 AND deleted_at IS NULL AND kind IN ('payment', 'intercompany'))
              AND t.id NOT IN (SELECT title_id FROM finance.titles_missing_receipt WHERE company_id = $1)",
        ),
        None => {}
    }
    match filter.invoice {
        Some(Presence::Without) => clauses.push_str(
            " AND t.id IN (SELECT title_id FROM finance.titles_missing_invoice WHERE company_id = $1)",
        ),
        Some(Presence::With) => clauses.push_str(
            " AND t.id NOT IN (SELECT title_id FROM finance.titles_missing_invoice WHERE company_id = $1)",
        ),
        None => {}
    }
    if filter.mismatch {
        clauses.push_str(
            " AND t.id IN (SELECT title_id FROM finance.titles_receipt_mismatch WHERE company_id = $1)",
        );
    }
    match filter.payroll {
        Some(true) => clauses.push_str(
            " AND t.id IN (SELECT title_id FROM finance.payroll_titles WHERE company_id = $1)",
        ),
        Some(false) => clauses.push_str(
            " AND t.id NOT IN (SELECT title_id FROM finance.payroll_titles WHERE company_id = $1)",
        ),
        None => {}
    }
    if filter.hide_pay {
        clauses.push_str(concat!(
            " AND t.id NOT IN (SELECT title_id FROM finance.payroll_titles WHERE company_id = $1
                          UNION ALL
                          SELECT b.id FROM finance.titles b
                          WHERE b.company_id = $1
                            AND b.origin IN ('intercompany_receivable', 'intercompany_payable',
                                             'intercompany_refund_receivable',
                                             'intercompany_refund_payable')
                            AND ",
            is_intercompany_payroll_title!("b"),
            ")"
        ));
    }
    if filter.not_charged {
        clauses.push_str(
            " AND t.id IN (SELECT s.title_id FROM finance.settlements s
                          JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
                          WHERE s.company_id = $1 AND s.deleted_at IS NULL AND o.deleted_at IS NULL
                            AND o.purpose IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged'))",
        );
    }
    if filter.q.is_some() {
        let read = if filter.hide_payroll {
            format!(
                "CASE WHEN {} THEN '{PAYROLL_LINE}' ELSE t.description END",
                is_intercompany_payroll_title!("t")
            )
        } else {
            "t.description".to_string()
        };
        clauses.push_str(&format!(" AND {read} ILIKE ${q_param} ESCAPE '\\'"));
    }
    clauses
}

const OFFSETTABLE: &str = concat!(
    owed_mark!(),
    "
             AND t.origin NOT IN ('employee_payment', 'monthly_withholding',
                                  'intercompany_receivable', 'intercompany_payable',
                                  'intercompany_refund_receivable', 'intercompany_refund_payable')
             AND NOT EXISTS (SELECT 1 FROM finance.categories c
                             WHERE c.id = t.category_id AND c.company_id = t.company_id
                               AND (c.is_payroll OR c.system_key = 'withheld_tax'))
             AND EXISTS (SELECT 1 FROM finance.installments oi
                         LEFT JOIN finance.title_reimbursements m
                           ON m.title_id = oi.title_id AND m.installment_number = oi.number
                             AND m.undone_at IS NULL
                         WHERE oi.title_id = t.id AND oi.settled < oi.amount
                           AND COALESCE(m.partner_id, t.partner_id) = $3)
             AND NOT EXISTS (SELECT 1 FROM finance.shareholder_bill_marks k
                             WHERE k.title_id = t.id AND k.company_id = t.company_id
                               AND k.unmarked_at IS NULL)"
);

pub(super) const UNDONE_AMONG: &str = concat!(undone_bills!(), " AND b.id = ANY($2)");

/// The list's CTE with the documents clauses spliced into its `WHERE`.
pub(super) fn filtered_sql(filter: &TitleFilter, tail: &str, q_param: usize) -> String {
    let base = filtered_titles!();
    let mut clauses = document_clauses(filter, q_param);
    if filter.offsettable {
        clauses.push_str(OFFSETTABLE);
    }
    format!(
        "{}{tail}",
        base.replacen(
            "GROUP BY t.id",
            &format!("{clauses}\n           GROUP BY t.id"),
            1
        )
    )
}

/// `%q%` with `\`, `%` and `_` escaped, so the search text is never a pattern.
pub(super) fn like_pattern(q: Option<&str>) -> Option<String> {
    let q = q?.trim();
    if q.is_empty() {
        return None;
    }
    let escaped: String = q
        .chars()
        .flat_map(|character| match character {
            '\\' | '%' | '_' => vec!['\\', character],
            other => vec![other],
        })
        .collect();
    Some(format!("%{escaped}%"))
}

pub(super) fn status_text(status: TitleStatusFilter) -> &'static str {
    match status {
        TitleStatusFilter::Open => "open",
        TitleStatusFilter::Overdue => "overdue",
        TitleStatusFilter::Settled => "settled",
        TitleStatusFilter::NotCharged => "not_charged",
        TitleStatusFilter::Reversed => "reversed",
    }
}

/// The month's payables to the government (guias), the reversed ones too, from the first to the
/// newest.
pub(super) async fn month_guides(
    conn: &mut PgConnection,
    company_id: Uuid,
    month_id: Uuid,
) -> Result<Vec<MonthGuide>, RepositoryError> {
    let rows = sqlx::query_as::<_, TitleRow>(concat!(
        select_titles!(),
        " WHERE t.company_id = $1 AND t.origin = 'monthly_withholding' AND t.origin_id = $2
            AND t.deleted_at IS NULL
          ORDER BY t.origin_seq"
    ))
    .bind(company_id)
    .bind(month_id)
    .fetch_all(&mut *conn)
    .await?;
    let titles = assemble(conn, rows).await?;
    let ids: Vec<Uuid> = titles.iter().map(Title::id).collect();
    let reversed: HashMap<Uuid, i64> = sqlx::query_as::<_, (Uuid, i64)>(concat!(
        "SELECT r.title_id, SUM(r.amount)::bigint FROM ",
        reversed_shares!(),
        " r WHERE r.title_id = ANY($2) GROUP BY r.title_id"
    ))
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    Ok(titles
        .into_iter()
        .map(|title| MonthGuide {
            reversed: reversed.get(&title.id()).copied().unwrap_or(0),
            title,
        })
        .collect())
}

pub(super) async fn titles_by_id(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Title>, RepositoryError> {
    let rows = sqlx::query_as::<_, TitleRow>(concat!(
        select_titles!(),
        " WHERE t.company_id = $1 AND t.id = ANY($2)"
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    Ok(assemble(conn, rows)
        .await?
        .into_iter()
        .map(|title| (title.id(), title))
        .collect())
}

fn author_of(kind: Option<&str>, user: Option<Uuid>) -> Option<TitleAuthor> {
    match (kind?, user) {
        ("user", Some(user)) => Some(TitleAuthor::User(user)),
        ("assistant", Some(user)) => Some(TitleAuthor::Assistant(user)),
        ("integration", _) => Some(TitleAuthor::Integration),
        _ => None,
    }
}

#[async_trait]
impl TitleRepository for PgTitleRepository {
    async fn author(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TitleAuthor>, RepositoryError> {
        let row: Option<(Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT created_by_kind, created_by FROM finance.titles
             WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.and_then(|(kind, user)| author_of(kind.as_deref(), user)))
    }

    async fn authors(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, TitleAuthor>, RepositoryError> {
        let rows: Vec<(Uuid, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, created_by_kind, created_by FROM finance.titles
             WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, kind, user)| Some((id, author_of(kind.as_deref(), user)?)))
            .collect())
    }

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
            " WHERE t.company_id = $1 AND t.origin_id = ANY($2) AND t.deleted_at IS NULL
              AND t.reversed_by_offset_id IS NULL"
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

    async fn by_origins_with_history(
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
            " WHERE t.company_id = $1 AND t.origin_id = ANY($2) AND t.deleted_at IS NULL
              ORDER BY t.origin_seq, t.id"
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
        let rows = sqlx::query_as::<_, TitleRow>(sqlx::AssertSqlSafe(still_owed(&filtered_sql(
            filter,
            " SELECT t.id, t.company_id, t.kind, t.partner_id, t.description, t.category_id,
                     t.origin, t.origin_id, t.planting_id, t.machine_id, t.purchase_request_id,
                     t.fiscal_invoice_id, t.version, t.created_at,
                     t.deleted_at, t.origin_seq, t.reversed_by_offset_id
              FROM filtered f JOIN finance.titles t ON t.id = f.id
              ORDER BY f.next_due_on ASC NULLS LAST, t.created_at DESC, t.id DESC
              LIMIT $13 OFFSET $14",
            15,
        ))))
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
        .bind(filter.machine_id)
        .bind(page.limit())
        .bind(page.offset());
        let rows = match like_pattern(filter.q.as_deref()) {
            Some(pattern) => rows.bind(pattern),
            None => rows,
        }
        .fetch_all(&mut *conn)
        .await?;
        let totals =
            sqlx::query_as::<_, (i64, i64, i64)>(sqlx::AssertSqlSafe(still_owed(&filtered_sql(
                filter,
                " SELECT count(*), COALESCE(SUM(owed_amount), 0)::bigint,
                     COALESCE(SUM(owed_overdue), 0)::bigint
              FROM filtered",
                13,
            ))))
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
            .bind(filter.machine_id);
        let (total, open_amount, overdue_amount): (i64, i64, i64) =
            match like_pattern(filter.q.as_deref()) {
                Some(pattern) => totals.bind(pattern),
                None => totals,
            }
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

    async fn payroll_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        find_payroll_among(&self.pool, company_id, ids).await
    }

    async fn undone_bills(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        if !UNDONE_LEFT_ZERO_ACTIVE || ids.is_empty() {
            return Ok(HashSet::new());
        }
        let undone: Vec<Uuid> = sqlx::query_scalar(UNDONE_AMONG)
            .bind(company_id)
            .bind(ids)
            .fetch_all(&self.pool)
            .await?;
        Ok(undone.into_iter().collect())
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
            (
                TitleOriginKind::ServiceStatement,
                "SELECT id, status FROM finance.service_statements WHERE company_id = $1 AND id = ANY($2)",
            ),
            (
                TitleOriginKind::WaiverShortfallCharge,
                "SELECT id, status FROM finance.waiver_shortfall_charges WHERE company_id = $1 AND id = ANY($2)",
            ),
            (
                TitleOriginKind::SaleAllocation,
                "SELECT a.id, s.status FROM finance.sale_allocations a
                 JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
                 WHERE a.company_id = $1 AND a.id = ANY($2)",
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
