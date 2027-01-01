//! Titles made from a fiscal note's duplicatas, and what fiscal reads of finance for received
//! notes (ADR 0018 Decisions 7 and 9, Amendment 1 M3, Amendment 2 L5/L6; ADR 0060).
use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::{AccessKey, CompanyRole};
use shared_kernel::period_lock::share_periods;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::competence::closed_among;
use super::title_repository::PgTitleRepository;
use super::unit_of_work::{PgUnitOfWork, write_title};
use crate::application::ports::fiscal_note_reader::{NoteOperationKind, NotePurchase};
use crate::application::queries::fiscal_note::{
    FiscalNotePurchase, FiscalNoteTitle, MAX_MATCHES, MatchQuery, MatchVisibility, OperationMatch,
};
use crate::application::queries::operation::OperationKind;
use crate::application::repositories::traits::fiscal_note_title_repository::{
    FiscalNoteTitleLock, FiscalNoteTitleRepository, TitleFromNote,
};
use crate::application::repositories::traits::title_repository::TitleRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::period_lock::refusal_of;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodTouch};

/// Whether the purchase `p`, of bills of `$origin`, no longer uses its note: canceled, or undone and
/// without a bill. One undone while its bill was being paid stays `reverted`, also after that
/// payment is reversed and takes the bill with it.
macro_rules! lets_its_note_go {
    ($origin:literal) => {
        concat!(
            "(p.status = 'canceled' OR (p.status = 'reverted' AND NOT EXISTS (
            SELECT 1 FROM finance.titles b
            WHERE b.origin = '",
            $origin,
            "' AND b.origin_id = p.id
              AND b.deleted_at IS NULL AND b.reversed_by_offset_id IS NULL)))"
        )
    };
}

pub(super) use lets_its_note_go;

/// The status, of grain and of supplies, of a purchase that lets its note go.
const CANCELED: &str = "canceled";

/// The unique index that keeps one live title per note (M2).
pub const TITLES_FISCAL_INVOICE_KEY: &str = "titles_fiscal_invoice_key";

async fn live_title_id(
    conn: &mut PgConnection,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM finance.titles
         WHERE company_id = $1 AND fiscal_invoice_id = $2 AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(invoice_id)
    .fetch_optional(&mut *conn)
    .await?)
}

macro_rules! purchase_of_note {
    ($purchases:literal, $notes:literal, $id:literal, $origin:literal) => {
        concat!(
            "WITH holding AS (
           SELECT n.",
            $id,
            " AS purchase_id FROM finance.",
            $notes,
            " n
           JOIN finance.",
            $purchases,
            " p ON p.id = n.",
            $id,
            "
           WHERE n.company_id = $1 AND n.invoice_id = $2 AND n.released_at IS NULL
             AND NOT ",
            lets_its_note_go!($origin),
            ")
         SELECT p.id, p.purchased_on,
                CASE WHEN ",
            lets_its_note_go!($origin),
            " THEN 'canceled' ELSE p.status END,
                EXISTS (SELECT 1 FROM finance.",
            $notes,
            " n
                        WHERE n.",
            $id,
            " = p.id AND n.invoice_id = $2)
         FROM finance.",
            $purchases,
            " p
         WHERE p.company_id = $1 AND p.id = COALESCE((SELECT purchase_id FROM holding), $3)"
        )
    };
}

const GRAIN: &str = purchase_of_note!(
    "purchases",
    "purchase_fiscal_notes",
    "purchase_id",
    "purchase"
);
const SUPPLIES: &str = purchase_of_note!(
    "input_purchases",
    "input_purchase_fiscal_notes",
    "input_purchase_id",
    "input_purchase"
);

/// `sql` is `GRAIN` or `SUPPLIES`.
async fn purchase_of_note(
    conn: &mut PgConnection,
    sql: &'static str,
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<Uuid>,
) -> Result<Option<FiscalNotePurchase>, RepositoryError> {
    let row: Option<(Uuid, NaiveDate, String, bool)> = sqlx::query_as(sql)
        .bind(company_id)
        .bind(invoice_id)
        .bind(linked)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(row.map(
        |(id, purchased_on, status, opened_from_note)| FiscalNotePurchase {
            id,
            purchased_on,
            status,
            opened_from_note,
        },
    ))
}

async fn purchase_using(
    conn: &mut PgConnection,
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<NotePurchase>,
) -> Result<Option<NotePurchase>, RepositoryError> {
    let mut found = false;
    for (kind, sql) in [
        (NoteOperationKind::Purchase, GRAIN),
        (NoteOperationKind::InputPurchase, SUPPLIES),
    ] {
        let linked = linked.filter(|linked| linked.0 == kind).map(|(_, id)| id);
        if let Some(purchase) = purchase_of_note(conn, sql, company_id, invoice_id, linked).await? {
            if purchase.status != CANCELED {
                return Ok(Some((kind, purchase.id)));
            }
            found = true;
        }
    }
    Ok(linked.filter(|_| !found))
}

pub struct PgFiscalNoteTitles {
    pool: PgPool,
}

impl PgFiscalNoteTitles {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl FiscalNoteTitleRepository for PgFiscalNoteTitles {
    async fn by_fiscal_invoice(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<Title>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let id = live_title_id(&mut conn, company_id, invoice_id).await?;
        drop(conn);
        match id {
            Some(id) => {
                PgTitleRepository::new(self.pool.clone())
                    .find(company_id, id)
                    .await
            }
            None => Ok(None),
        }
    }

    async fn matching(
        &self,
        company_id: Uuid,
        queries: &[MatchQuery],
        visibility: MatchVisibility,
    ) -> Result<Vec<OperationMatch>, RepositoryError> {
        find_matching_operations(&self.pool, company_id, queries, visibility).await
    }

    async fn purchase_using(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<NotePurchase>,
    ) -> Result<Option<NotePurchase>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        purchase_using(&mut conn, company_id, invoice_id, linked).await
    }

    async fn lock(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        periods: &[PeriodTouch],
    ) -> Result<Box<dyn FiscalNoteTitleLock>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let keys: Vec<(Uuid, NaiveDate)> = periods
            .iter()
            .filter(|touch| touch.is_month_key())
            .map(PeriodTouch::key)
            .collect();
        share_periods(&mut tx, &keys).await?;
        // The key fiscal's PATCH /invoices/{id} takes too (Amendment 2 L6).
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('nfe-title:' || $1::text, 0))")
            .bind(invoice_id)
            .execute(&mut *tx)
            .await?;
        Ok(Box::new(PgFiscalNoteTitleLock {
            pool: self.pool.clone(),
            tx,
            company_id,
            invoice_id,
        }))
    }
}

struct PgFiscalNoteTitleLock {
    pool: PgPool,
    tx: Transaction<'static, Postgres>,
    company_id: Uuid,
    invoice_id: Uuid,
}

#[async_trait]
impl FiscalNoteTitleLock for PgFiscalNoteTitleLock {
    async fn live_title(&mut self) -> Result<Option<Uuid>, RepositoryError> {
        live_title_id(&mut self.tx, self.company_id, self.invoice_id).await
    }

    async fn hold_sales(&mut self, keys: &[AccessKey]) -> Result<(), RepositoryError> {
        let keys: BTreeSet<String> = keys
            .iter()
            .map(|key| format!("nfe-sale:{}:{}", self.company_id, key.as_str()))
            .collect();
        for key in keys {
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(key)
                .execute(&mut *self.tx)
                .await?;
        }
        Ok(())
    }

    async fn purchase_using(
        &mut self,
        invoice_id: Uuid,
        linked: Option<NotePurchase>,
    ) -> Result<Option<NotePurchase>, RepositoryError> {
        purchase_using(&mut self.tx, self.company_id, invoice_id, linked).await
    }

    async fn create(
        self: Box<Self>,
        title: &Title,
        periods: &[PeriodTouch],
        action: &ActionPerformed,
    ) -> Result<TitleFromNote, RepositoryError> {
        let Self {
            pool,
            mut tx,
            company_id,
            invoice_id,
        } = *self;
        let months: BTreeSet<NaiveDate> = periods.iter().map(|touch| touch.month).collect();
        let keys: Vec<(Uuid, NaiveDate)> =
            months.iter().map(|month| (company_id, *month)).collect();
        share_periods(&mut tx, &keys).await?;
        if let Some(month) = closed_among(&mut tx, company_id, &months).await?.first() {
            return Err(refusal_of(
                ClosedPeriod::Month { month: *month },
                None,
                false,
            ));
        }
        match write_title(&mut tx, &Stored::New(title.clone()), Some(action)).await {
            Ok(()) => {}
            // L5: a concurrent create won; answer its title, never a second one.
            Err(RepositoryError::Conflict(constraint))
                if constraint == TITLES_FISCAL_INVOICE_KEY =>
            {
                tx.rollback().await?;
                let mut conn = pool.acquire().await?;
                return live_title_id(&mut conn, company_id, invoice_id)
                    .await?
                    .map(TitleFromNote::Existing)
                    .ok_or_else(|| RepositoryError::Conflict(constraint));
            }
            Err(error) => return Err(error),
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(TitleFromNote::Created)
    }

    async fn commit(self: Box<Self>, changes: Changes) -> Result<bool, RepositoryError> {
        let Self { pool, tx, .. } = *self;
        PgUnitOfWork::new(pool).commit_in(tx, changes).await
    }
}

fn role_text(role: CompanyRole) -> &'static str {
    match role {
        CompanyRole::Recipient => "recipient",
        CompanyRole::Issuer => "issuer",
    }
}

fn kind_of(text: &str) -> Result<OperationKind, RepositoryError> {
    match text {
        "purchase" => Ok(OperationKind::Purchase),
        "sale" => Ok(OperationKind::Sale),
        "input_purchase" => Ok(OperationKind::InputPurchase),
        "freight" => Ok(OperationKind::Freight),
        "title" => Ok(OperationKind::Title),
        other => Err(RepositoryError::Unexpected(
            format!("unknown operation kind {other}").into(),
        )),
    }
}

fn label(kind: OperationKind, date: NaiveDate, description: Option<String>) -> String {
    let day = date.format("%d/%m/%Y");
    match kind {
        OperationKind::Purchase => format!("Compra de {day}"),
        OperationKind::Sale => format!("Venda de {day}"),
        OperationKind::InputPurchase => format!("Compra de insumos de {day}"),
        OperationKind::Freight => format!("Frete de {day}"),
        OperationKind::Title => description.unwrap_or_else(|| format!("Conta de {day}")),
    }
}

/// ADR 0018 Decision 7, `FiscalNoteDirectory::matching_operations`: for each query, the
/// operations of exactly its partner and total that are alive (not canceled, reverted, or
/// removed), at most `MAX_MATCHES`, the closest to the note's date first.
/// - `Recipient`: purchases (producer, items' value), input purchases (supplier, items' cost),
///   freights (carrier, payment value or the informed value), and manual payables.
/// - `Issuer`: sales (buyer, items' value) and manual receivables.
///
/// A manual title needs `visibility.titles`, a payroll one also `visibility.payroll`
/// (Amendment 1 M3). A title made from a note's duplicatas is never a match: it already has its
/// note. Fiscal then leaves out the operations that have a live note.
pub async fn find_matching_operations(
    pool: &PgPool,
    company_id: Uuid,
    queries: &[MatchQuery],
    visibility: MatchVisibility,
) -> Result<Vec<OperationMatch>, RepositoryError> {
    if queries.is_empty() {
        return Ok(Vec::new());
    }
    let partners: Vec<Uuid> = queries.iter().map(|query| query.partner_id).collect();
    let totals: Vec<i64> = queries.iter().map(|query| query.total).collect();
    let roles: Vec<&str> = queries.iter().map(|query| role_text(query.role)).collect();
    let dates: Vec<NaiveDate> = queries.iter().map(|query| query.issued_on).collect();
    let rows: Vec<(i64, String, Uuid, NaiveDate, Option<String>)> = sqlx::query_as(
        "WITH q AS (
           SELECT q.n - 1 AS query, q.partner_id, q.total, q.role, q.issued_on
           FROM unnest($2::uuid[], $3::bigint[], $4::text[], $5::date[]) WITH ORDINALITY
                AS q(partner_id, total, role, issued_on, n)
         ),
         candidates AS (
           SELECT q.query, q.issued_on, 'purchase' AS kind, p.id, p.purchased_on AS date,
                  NULL::text AS description
           FROM q
           JOIN finance.purchases p
             ON p.company_id = $1 AND p.producer_id = q.partner_id AND q.role = 'recipient'
            AND p.status IN ('pending', 'priced')
           WHERE (SELECT SUM(i.value) FROM finance.purchase_items i WHERE i.purchase_id = p.id)
                 = q.total
           UNION ALL
           SELECT q.query, q.issued_on, 'input_purchase', ip.id, ip.purchased_on, NULL
           FROM q
           JOIN finance.input_purchases ip
             ON ip.company_id = $1 AND ip.supplier_id = q.partner_id AND q.role = 'recipient'
            AND ip.status = 'registered'
           WHERE (SELECT SUM(i.cost) FROM finance.input_purchase_items i
                  WHERE i.input_purchase_id = ip.id)
                 + CASE WHEN ip.freight_id IS NULL THEN COALESCE(ip.freight_value, 0) ELSE 0 END
                 = q.total
           UNION ALL
           SELECT q.query, q.issued_on, 'freight', f.id,
                  (f.created_at AT TIME ZONE 'America/Sao_Paulo')::date, NULL
           FROM q
           JOIN finance.freights f
             ON f.company_id = $1 AND f.carrier_id = q.partner_id AND q.role = 'recipient'
            AND f.deleted_at IS NULL
           LEFT JOIN finance.freight_payments fp ON fp.freight_id = f.id
           WHERE COALESCE(fp.value, f.informed_value) = q.total
           UNION ALL
           SELECT q.query, q.issued_on, 'sale', s.id, s.sold_on, NULL
           FROM q
           JOIN finance.sales s
             ON s.company_id = $1 AND s.buyer_id = q.partner_id AND q.role = 'issuer'
            AND s.status IN ('pending', 'priced')
           WHERE (SELECT SUM(i.value) FROM finance.sale_items i WHERE i.sale_id = s.id) = q.total
           UNION ALL
           SELECT q.query, q.issued_on, 'title', t.id,
                  (t.created_at AT TIME ZONE 'America/Sao_Paulo')::date, t.description
           FROM q
           JOIN finance.titles t
             ON t.company_id = $1 AND t.partner_id = q.partner_id AND t.origin = 'manual'
            AND t.deleted_at IS NULL AND t.fiscal_invoice_id IS NULL
            AND t.kind = CASE q.role WHEN 'recipient' THEN 'payable' ELSE 'receivable' END
           WHERE $6
             AND (SELECT SUM(i.amount) FROM finance.installments i WHERE i.title_id = t.id)
                 = q.total
             AND ($7 OR NOT EXISTS (
                   SELECT 1 FROM finance.payroll_titles pt
                   WHERE pt.company_id = $1 AND pt.title_id = t.id))
         ),
         ranked AS (
           SELECT c.query, c.kind, c.id, c.date, c.description,
                  row_number() OVER (
                    PARTITION BY c.query ORDER BY abs(c.date - c.issued_on), c.kind, c.id
                  ) AS rank
           FROM candidates c
         )
         SELECT query, kind, id, date, description FROM ranked WHERE rank <= $8
         ORDER BY query, rank",
    )
    .bind(company_id)
    .bind(&partners)
    .bind(&totals)
    .bind(&roles)
    .bind(&dates)
    .bind(visibility.titles)
    .bind(visibility.payroll)
    .bind(i64::try_from(MAX_MATCHES).unwrap_or(i64::MAX))
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|(query, kind, id, date, description)| {
            let kind = kind_of(&kind)?;
            Ok(OperationMatch {
                query: usize::try_from(query)
                    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?,
                kind,
                id,
                date,
                label: label(kind, date, description),
            })
        })
        .collect()
}

/// ADR 0018 Decision 9, `FinanceDirectory::title_by_fiscal_invoice`: the live title made from
/// the note's duplicatas, for fiscal's `invoice_has_title` and the note's `title` field.
pub async fn find_title_by_fiscal_invoice(
    pool: &PgPool,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<FiscalNoteTitle>, RepositoryError> {
    let row: Option<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT t.id, t.kind, t.description,
                EXISTS (SELECT 1 FROM finance.payroll_titles p
                        WHERE p.company_id = t.company_id AND p.title_id = t.id)
         FROM finance.titles t
         WHERE t.company_id = $1 AND t.fiscal_invoice_id = $2 AND t.deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(invoice_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, kind, description, payroll)| FiscalNoteTitle {
        id,
        kind,
        description,
        payroll,
    }))
}

/// `FinanceDirectory::purchase_of_note`: the purchase of a received note, `linked` being the one it
/// is linked to. First the one that holds the note (opened from it and not canceled), then
/// `linked` in any status, `opened_from_note` when it was opened from this note.
pub async fn find_purchase_of_note(
    pool: &PgPool,
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<Uuid>,
) -> Result<Option<FiscalNotePurchase>, RepositoryError> {
    let mut conn = pool.acquire().await?;
    purchase_of_note(&mut conn, GRAIN, company_id, invoice_id, linked).await
}

/// `find_purchase_of_note`, for the purchases of supplies (#184).
pub async fn find_input_purchase_of_note(
    pool: &PgPool,
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<Uuid>,
) -> Result<Option<FiscalNotePurchase>, RepositoryError> {
    let mut conn = pool.acquire().await?;
    purchase_of_note(&mut conn, SUPPLIES, company_id, invoice_id, linked).await
}
