use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::postgres::PgArguments;
use sqlx::query::QueryAs;
use sqlx::{PgConnection, PgPool, Postgres};
use uuid::Uuid;

use super::quote_file_repository::delete_of_quote;
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{INBOX, corrupt};
use crate::application::repositories::traits::purchase_request_repository::{
    Audit, FilesAudit, PurchaseRequestFilter, PurchaseRequestRepository,
};
use crate::enterprise::entities::purchase_request::{PurchaseRequest, RestoredPurchaseRequest};
use crate::enterprise::entities::quote::{Quote, RestoredQuote};
use crate::enterprise::entities::quote_file::QuoteFile;
use crate::enterprise::value_objects::approval::{Approval, RestoredApproval};
use crate::enterprise::value_objects::bought::Bought;
use crate::enterprise::value_objects::cancellation::Cancellation;
use crate::enterprise::value_objects::choice::Choice;
use crate::enterprise::value_objects::expense_link::ExpenseLink;
use crate::enterprise::value_objects::mark::Mark;
use crate::enterprise::value_objects::quantity::Quantity;
use crate::enterprise::value_objects::request_number::RequestNumber;

macro_rules! list_filter {
    () => {
        "WHERE r.company_id = $1
           AND ($2::text[] IS NULL OR r.status = ANY($2))
           AND ($3::boolean IS NULL OR (r.status = 'bought' AND NOT EXISTS (
                 SELECT 1 FROM procurement.request_expenses e
                 WHERE e.request_id = r.id AND e.recorded)) = $3)
           AND ($4::date IS NULL OR r.requested_on >= $4)
           AND ($5::date IS NULL OR r.requested_on <= $5)
           AND ($6::text IS NULL OR r.requested_by = $6)
           AND ($7::uuid IS NULL OR r.product_id = $7)
           AND ($8::text IS NULL
                OR strpos(procurement.fold(r.item), procurement.fold($8)) > 0
                OR (r.year = $9 AND r.sequence = $10))"
    };
}

macro_rules! request_columns {
    () => {
        "r.id, r.company_id, r.task_id, r.year, r.sequence, r.requested_on, r.item, r.product_id,
         r.quantity, r.unit, r.requested_by, r.notes, r.status, r.version, r.created_at,
         r.approval_refused"
    };
}

const LIST: &str = concat!(
    "SELECT ",
    request_columns!(),
    " FROM procurement.purchase_requests r ",
    list_filter!(),
    " ORDER BY r.year DESC, r.sequence DESC LIMIT $11 OFFSET $12"
);

pub(super) const LIST_OF_TASK: &str = concat!(
    "SELECT ",
    request_columns!(),
    " FROM procurement.purchase_requests r ",
    list_filter!(),
    " AND r.task_id = $11 ORDER BY r.year, r.sequence LIMIT $12 OFFSET $13"
);

pub(super) const COUNT_OF_TASK: &str = concat!(
    "SELECT COUNT(*) FROM procurement.purchase_requests r ",
    list_filter!(),
    " AND r.task_id = $11"
);

const COUNT: &str = concat!(
    "SELECT COUNT(*) FROM procurement.purchase_requests r ",
    list_filter!()
);

const FIND: &str = concat!(
    "SELECT ",
    request_columns!(),
    " FROM procurement.purchase_requests r WHERE r.company_id = $1 AND r.id = $2"
);

const ALL: &str = concat!(
    "SELECT ",
    request_columns!(),
    " FROM procurement.purchase_requests r WHERE r.company_id = $1
      ORDER BY r.year, r.sequence"
);

#[derive(sqlx::FromRow)]
pub(super) struct RequestRow {
    id: Uuid,
    company_id: Uuid,
    task_id: Option<Uuid>,
    year: i32,
    sequence: i32,
    requested_on: NaiveDate,
    item: String,
    product_id: Option<Uuid>,
    quantity: Decimal,
    unit: String,
    requested_by: String,
    notes: Option<String>,
    status: String,
    version: i64,
    created_at: DateTime<Utc>,
    approval_refused: bool,
}

#[derive(sqlx::FromRow)]
struct QuoteRow {
    id: Uuid,
    request_id: Uuid,
    store_name: String,
    product_unit_price: i64,
    service_unit_price: i64,
    link: Option<String>,
    model: Option<String>,
    quantity: Option<Decimal>,
    freight: i64,
    notes: Option<String>,
    registered_by: Option<Uuid>,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct MarkRow {
    request_id: Uuid,
    quote_id: Uuid,
    reason: Option<String>,
    marked_by: Option<Uuid>,
    marked_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ChoiceRow {
    request_id: Uuid,
    quote_id: Option<Uuid>,
    store_name: String,
    amount: i64,
    reason: Option<String>,
    chosen_by: Option<Uuid>,
    chosen_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ApprovalRow {
    request_id: Uuid,
    decision: String,
    quote_id: Option<Uuid>,
    store_name: String,
    amount: i64,
    note: Option<String>,
    decided_by: Uuid,
    decided_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct BuyRow {
    request_id: Uuid,
    bought_on: NaiveDate,
    bought_by: String,
}

#[derive(sqlx::FromRow)]
struct CancellationRow {
    request_id: Uuid,
    reason: String,
    canceled_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ExpenseRow {
    request_id: Uuid,
    origin: String,
    origin_id: Uuid,
    amount: i64,
    recorded: bool,
    changed_at: DateTime<Utc>,
}

pub(super) async fn load_company(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<PurchaseRequest>, RepositoryError> {
    let rows: Vec<RequestRow> = sqlx::query_as(ALL)
        .bind(company_id)
        .fetch_all(&mut *conn)
        .await?;
    load(conn, rows).await
}

async fn load(
    conn: &mut PgConnection,
    rows: Vec<RequestRow>,
) -> Result<Vec<PurchaseRequest>, RepositoryError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let quotes: Vec<QuoteRow> = sqlx::query_as(
        "SELECT id, request_id, store_name, product_unit_price, service_unit_price, link, model,
                quantity, freight, notes, registered_by, created_at
         FROM procurement.quotes WHERE request_id = ANY($1)
         ORDER BY created_at, id",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let marks: Vec<MarkRow> = sqlx::query_as(
        "SELECT request_id, quote_id, reason, marked_by, marked_at
         FROM procurement.request_marks WHERE request_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let choices: Vec<ChoiceRow> = sqlx::query_as(
        "SELECT request_id, quote_id, store_name, amount, reason, chosen_by, chosen_at
         FROM procurement.request_choices WHERE request_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let approvals: Vec<ApprovalRow> = sqlx::query_as(
        "SELECT request_id, decision, quote_id, store_name, amount, note, decided_by, decided_at
         FROM procurement.request_approvals WHERE request_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let buys: Vec<BuyRow> = sqlx::query_as(
        "SELECT request_id, bought_on, bought_by
         FROM procurement.request_buys WHERE request_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let cancellations: Vec<CancellationRow> = sqlx::query_as(
        "SELECT request_id, reason, canceled_at
         FROM procurement.request_cancellations WHERE request_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let expenses: Vec<ExpenseRow> = sqlx::query_as(
        "SELECT request_id, origin, origin_id, amount, recorded, changed_at
         FROM procurement.request_expenses WHERE request_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;

    let mut quotes_of: HashMap<Uuid, Vec<Quote>> = HashMap::new();
    for row in quotes {
        quotes_of.entry(row.request_id).or_default().push(
            Quote::restore(RestoredQuote {
                id: row.id,
                store_name: row.store_name,
                product_unit_price: row.product_unit_price,
                service_unit_price: row.service_unit_price,
                link: row.link,
                model: row.model,
                quantity: row.quantity,
                freight: row.freight,
                notes: row.notes,
                registered_by: row.registered_by,
                created_at: row.created_at,
            })
            .map_err(corrupt)?,
        );
    }
    let mut mark_of: HashMap<Uuid, Mark> = marks
        .into_iter()
        .map(|row| {
            (
                row.request_id,
                Mark::new(row.quote_id, row.reason, row.marked_by, row.marked_at),
            )
        })
        .collect();
    let mut choice_of = HashMap::new();
    for row in choices {
        choice_of.insert(
            row.request_id,
            Choice::new(
                row.quote_id,
                row.store_name,
                row.amount,
                row.reason,
                row.chosen_by,
                row.chosen_at,
            )
            .map_err(corrupt)?,
        );
    }
    let mut approval_of = HashMap::new();
    for row in approvals {
        approval_of.insert(
            row.request_id,
            Approval::restore(RestoredApproval {
                decision: row.decision.parse().map_err(corrupt)?,
                quote_id: row.quote_id,
                store_name: row.store_name,
                amount: row.amount,
                note: row.note,
                decided_by: row.decided_by,
                decided_at: row.decided_at,
            }),
        );
    }
    let mut bought_of: HashMap<Uuid, Bought> = buys
        .into_iter()
        .map(|row| (row.request_id, Bought::new(row.bought_on, row.bought_by)))
        .collect();
    let mut cancellation_of: HashMap<Uuid, Cancellation> = cancellations
        .into_iter()
        .map(|row| {
            (
                row.request_id,
                Cancellation::new(row.reason, row.canceled_at),
            )
        })
        .collect();
    let mut expense_of = HashMap::new();
    for row in expenses {
        expense_of.insert(
            row.request_id,
            ExpenseLink::new(
                row.origin.parse().map_err(corrupt)?,
                row.origin_id,
                row.amount,
                row.recorded,
                row.changed_at,
            ),
        );
    }

    rows.into_iter()
        .map(|row| -> Result<PurchaseRequest, DomainError> {
            let quotes = quotes_of.remove(&row.id).unwrap_or_default();
            let mark = mark_of
                .remove(&row.id)
                .filter(|mark| quotes.iter().any(|quote| quote.id() == mark.quote_id()));
            PurchaseRequest::restore(RestoredPurchaseRequest {
                id: row.id,
                company_id: row.company_id,
                task_id: row.task_id,
                number: RequestNumber::new(row.year, row.sequence)?,
                requested_on: row.requested_on,
                item: row.item,
                product_id: row.product_id,
                quantity: row.quantity,
                unit: row.unit.parse()?,
                requested_by: row.requested_by,
                notes: row.notes,
                status: row.status.parse()?,
                quotes,
                mark,
                choice: choice_of.remove(&row.id),
                approval: approval_of.remove(&row.id),
                approval_refused: row.approval_refused,
                bought: bought_of.remove(&row.id),
                cancellation: cancellation_of.remove(&row.id),
                expense: expense_of.remove(&row.id),
                version: row.version,
                created_at: row.created_at,
            })
        })
        .map(|restored| restored.map_err(corrupt))
        .collect()
}

async fn insert_request(
    conn: &mut PgConnection,
    request: &PurchaseRequest,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO procurement.purchase_requests
           (id, company_id, year, sequence, requested_on, item, product_id, quantity, unit,
            requested_by, notes, status, version, created_at, task_id, approval_refused)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(request.id())
    .bind(request.company_id())
    .bind(request.number().year())
    .bind(request.number().sequence())
    .bind(request.requested_on())
    .bind(request.item())
    .bind(request.product_id())
    .bind(request.quantity().value())
    .bind(request.unit().as_str())
    .bind(request.requested_by())
    .bind(request.notes())
    .bind(request.status().as_str())
    .bind(request.version())
    .bind(request.created_at())
    .bind(request.task_id())
    .bind(request.approval_refused())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn update_request(
    conn: &mut PgConnection,
    request: &PurchaseRequest,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE procurement.purchase_requests SET
           requested_on = $4, item = $5, product_id = $6, quantity = $7, unit = $8,
           requested_by = $9, notes = $10, status = $11, approval_refused = $12,
           version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $3",
    )
    .bind(request.id())
    .bind(request.company_id())
    .bind(request.version())
    .bind(request.requested_on())
    .bind(request.item())
    .bind(request.product_id())
    .bind(request.quantity().value())
    .bind(request.unit().as_str())
    .bind(request.requested_by())
    .bind(request.notes())
    .bind(request.status().as_str())
    .bind(request.approval_refused())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(RepositoryError::Conflict(
            "procurement.purchase_requests".to_string(),
        ));
    }
    Ok(())
}

async fn write_parts(
    conn: &mut PgConnection,
    request: &PurchaseRequest,
) -> Result<(), RepositoryError> {
    for statement in [
        "DELETE FROM procurement.request_marks WHERE request_id = $1",
        "DELETE FROM procurement.request_choices WHERE request_id = $1",
        "DELETE FROM procurement.request_approvals WHERE request_id = $1",
        "DELETE FROM procurement.request_buys WHERE request_id = $1",
        "DELETE FROM procurement.request_cancellations WHERE request_id = $1",
        "DELETE FROM procurement.request_expenses WHERE request_id = $1",
    ] {
        sqlx::query(statement)
            .bind(request.id())
            .execute(&mut *conn)
            .await?;
    }
    let quotes = request.quotes();
    let quote_ids: Vec<Uuid> = quotes.iter().map(Quote::id).collect();
    sqlx::query("DELETE FROM procurement.quotes WHERE request_id = $1 AND NOT (id = ANY($2))")
        .bind(request.id())
        .bind(&quote_ids)
        .execute(&mut *conn)
        .await?;
    if !quotes.is_empty() {
        sqlx::query(
            "INSERT INTO procurement.quotes
               (id, request_id, company_id, store_name, product_unit_price, service_unit_price,
                created_at, link, model, quantity, freight, notes, registered_by)
             SELECT quote.id, $2, $3, quote.store_name, quote.product_unit_price,
                    quote.service_unit_price, quote.created_at, quote.link, quote.model,
                    quote.quantity, quote.freight, quote.notes, quote.registered_by
             FROM UNNEST($1::uuid[], $4::text[], $5::bigint[], $6::bigint[], $7::timestamptz[],
                         $8::text[], $9::text[], $10::numeric[], $11::bigint[], $12::text[],
                         $13::uuid[])
                  AS quote (id, store_name, product_unit_price, service_unit_price, created_at,
                            link, model, quantity, freight, notes, registered_by)
             ON CONFLICT (id) DO UPDATE SET
               store_name = EXCLUDED.store_name,
               product_unit_price = EXCLUDED.product_unit_price,
               service_unit_price = EXCLUDED.service_unit_price,
               link = EXCLUDED.link,
               model = EXCLUDED.model,
               quantity = EXCLUDED.quantity,
               freight = EXCLUDED.freight,
               notes = EXCLUDED.notes
             WHERE procurement.quotes.request_id = EXCLUDED.request_id",
        )
        .bind(&quote_ids)
        .bind(request.id())
        .bind(request.company_id())
        .bind(
            quotes
                .iter()
                .map(|quote| quote.store_name().to_string())
                .collect::<Vec<_>>(),
        )
        .bind(
            quotes
                .iter()
                .map(Quote::product_unit_price)
                .collect::<Vec<_>>(),
        )
        .bind(
            quotes
                .iter()
                .map(Quote::service_unit_price)
                .collect::<Vec<_>>(),
        )
        .bind(quotes.iter().map(Quote::created_at).collect::<Vec<_>>())
        .bind(quotes.iter().map(Quote::link).collect::<Vec<_>>())
        .bind(quotes.iter().map(Quote::model).collect::<Vec<_>>())
        .bind(
            quotes
                .iter()
                .map(|quote| quote.quantity().map(Quantity::value))
                .collect::<Vec<_>>(),
        )
        .bind(quotes.iter().map(Quote::freight).collect::<Vec<_>>())
        .bind(quotes.iter().map(Quote::notes).collect::<Vec<_>>())
        .bind(quotes.iter().map(Quote::registered_by).collect::<Vec<_>>())
        .execute(&mut *conn)
        .await?;
    }
    if let Some(mark) = request.mark() {
        sqlx::query(
            "INSERT INTO procurement.request_marks
               (request_id, quote_id, reason, marked_by, marked_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(request.id())
        .bind(mark.quote_id())
        .bind(mark.reason())
        .bind(mark.marked_by())
        .bind(mark.marked_at())
        .execute(&mut *conn)
        .await?;
    }
    if let Some(choice) = request.choice() {
        sqlx::query(
            "INSERT INTO procurement.request_choices
               (request_id, quote_id, store_name, amount, reason, chosen_by, chosen_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(request.id())
        .bind(choice.quote_id())
        .bind(choice.store_name())
        .bind(choice.amount())
        .bind(choice.reason())
        .bind(choice.chosen_by())
        .bind(choice.chosen_at())
        .execute(&mut *conn)
        .await?;
    }
    if let Some(approval) = request.approval() {
        sqlx::query(
            "INSERT INTO procurement.request_approvals
               (request_id, decision, quote_id, store_name, amount, note, decided_by, decided_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(request.id())
        .bind(approval.decision().as_str())
        .bind(approval.quote_id())
        .bind(approval.store_name())
        .bind(approval.amount())
        .bind(approval.note())
        .bind(approval.decided_by())
        .bind(approval.decided_at())
        .execute(&mut *conn)
        .await?;
    }
    if let Some(bought) = request.bought() {
        sqlx::query(
            "INSERT INTO procurement.request_buys (request_id, bought_on, bought_by)
             VALUES ($1, $2, $3)",
        )
        .bind(request.id())
        .bind(bought.bought_on())
        .bind(bought.bought_by())
        .execute(&mut *conn)
        .await?;
    }
    if let Some(cancellation) = request.cancellation() {
        sqlx::query(
            "INSERT INTO procurement.request_cancellations (request_id, reason, canceled_at)
             VALUES ($1, $2, $3)",
        )
        .bind(request.id())
        .bind(cancellation.reason())
        .bind(cancellation.canceled_at())
        .execute(&mut *conn)
        .await?;
    }
    if let Some(expense) = request.expense() {
        sqlx::query(
            "INSERT INTO procurement.request_expenses
               (request_id, origin, origin_id, amount, recorded, changed_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(request.id())
        .bind(expense.origin().as_str())
        .bind(expense.origin_id())
        .bind(expense.amount())
        .bind(expense.recorded())
        .bind(expense.changed_at())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn highest(
    conn: &mut PgConnection,
    company_id: Uuid,
    year: i32,
) -> Result<i32, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(MAX(sequence), 0) FROM procurement.purchase_requests
         WHERE company_id = $1 AND year = $2",
    )
    .bind(company_id)
    .bind(year)
    .fetch_one(&mut *conn)
    .await?)
}

struct Binds<'a> {
    company_id: Uuid,
    statuses: Option<Vec<&'static str>>,
    filter: &'a PurchaseRequestFilter,
}

impl<'a> Binds<'a> {
    fn of(company_id: Uuid, filter: &'a PurchaseRequestFilter) -> Self {
        Self {
            company_id,
            statuses: (!filter.statuses.is_empty()).then(|| {
                filter
                    .statuses
                    .iter()
                    .map(|status| status.as_str())
                    .collect()
            }),
            filter,
        }
    }

    fn bind<'q, O>(
        &'q self,
        query: QueryAs<'q, Postgres, O, PgArguments>,
    ) -> QueryAs<'q, Postgres, O, PgArguments> {
        let search = self.filter.search.as_ref();
        let number = search.and_then(|search| search.number);
        query
            .bind(self.company_id)
            .bind(&self.statuses)
            .bind(self.filter.pending_expense)
            .bind(self.filter.from)
            .bind(self.filter.to)
            .bind(self.filter.requested_by.as_deref())
            .bind(self.filter.product_id)
            .bind(search.map(|search| search.text.as_str()))
            .bind(number.map(|number| number.year()))
            .bind(number.map(|number| number.sequence()))
    }
}

async fn requests_of_task(
    conn: &mut PgConnection,
    company_id: Uuid,
    task_id: Uuid,
) -> Result<i64, RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "procurement.purchase_requests:{company_id}:task:{task_id}"
        ))
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM procurement.purchase_requests
         WHERE company_id = $1 AND task_id = $2",
    )
    .bind(company_id)
    .bind(task_id)
    .fetch_one(&mut *conn)
    .await?)
}

pub struct PgPurchaseRequestRepository {
    pool: PgPool,
}

impl PgPurchaseRequestRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn insert(
        &self,
        request: &PurchaseRequest,
        task_limit: Option<i64>,
        audit: &Audit<'_>,
        attempt: Option<&Attempt>,
    ) -> Result<Option<PurchaseRequest>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, request.id()).await?;
        }
        let year = request.number().year();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "procurement.purchase_requests:{}:{year}",
                request.company_id()
            ))
            .execute(&mut *tx)
            .await?;
        if let (Some(task_id), Some(limit)) = (request.task_id(), task_limit)
            && requests_of_task(&mut tx, request.company_id(), task_id).await? >= limit
        {
            return Ok(None);
        }
        let highest = highest(&mut tx, request.company_id(), year).await?;
        let mut numbered = request.clone();
        numbered.renumber(RequestNumber::following(highest, year));
        insert_request(&mut tx, &numbered).await?;
        write_parts(&mut tx, &numbered).await?;
        outbox::enqueue(&mut tx, &audit(&numbered), &[]).await?;
        tx.commit().await?;
        Ok(Some(numbered))
    }
}

#[async_trait]
impl PurchaseRequestRepository for PgPurchaseRequestRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PurchaseRequest>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let row: Option<RequestRow> = sqlx::query_as(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
        Ok(load(&mut conn, row.into_iter().collect())
            .await?
            .into_iter()
            .next())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseRequestFilter,
        page: &PageRequest,
    ) -> Result<Page<PurchaseRequest>, RepositoryError> {
        let binds = Binds::of(company_id, filter);
        let mut conn = self.pool.acquire().await?;
        let (total,): (i64,) = binds
            .bind(sqlx::query_as(COUNT))
            .fetch_one(&mut *conn)
            .await?;
        let rows: Vec<RequestRow> = binds
            .bind(sqlx::query_as(LIST))
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        Ok(Page {
            items: load(&mut conn, rows).await?,
            total,
        })
    }

    async fn list_of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        filter: &PurchaseRequestFilter,
        page: &PageRequest,
    ) -> Result<Page<PurchaseRequest>, RepositoryError> {
        let binds = Binds::of(company_id, filter);
        let mut conn = self.pool.acquire().await?;
        let (total,): (i64,) = binds
            .bind(sqlx::query_as(COUNT_OF_TASK))
            .bind(task_id)
            .fetch_one(&mut *conn)
            .await?;
        let rows: Vec<RequestRow> = binds
            .bind(sqlx::query_as(LIST_OF_TASK))
            .bind(task_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        Ok(Page {
            items: load(&mut conn, rows).await?,
            total,
        })
    }

    async fn register(
        &self,
        request: &PurchaseRequest,
        task_limit: Option<i64>,
        audit: &Audit<'_>,
    ) -> Result<Option<PurchaseRequest>, RepositoryError> {
        self.insert(request, task_limit, audit, None).await
    }

    async fn register_attempt(
        &self,
        request: &PurchaseRequest,
        task_limit: Option<i64>,
        audit: &Audit<'_>,
        attempt: &Attempt,
    ) -> Result<Option<PurchaseRequest>, RepositoryError> {
        self.insert(request, task_limit, audit, Some(attempt)).await
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn save(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        update_request(&mut tx, request).await?;
        write_parts(&mut tx, request).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save_attempt(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        attempt: &Attempt,
        quote_id: Uuid,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, quote_id).await?;
        update_request(&mut tx, request).await?;
        write_parts(&mut tx, request).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save_without_quote(
        &self,
        request: &PurchaseRequest,
        quote_id: Uuid,
        audit: &FilesAudit<'_>,
    ) -> Result<Vec<QuoteFile>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        update_request(&mut tx, request).await?;
        let files = delete_of_quote(&mut tx, request.company_id(), quote_id).await?;
        write_parts(&mut tx, request).await?;
        outbox::enqueue(&mut tx, &audit(&files), &[]).await?;
        tx.commit().await?;
        Ok(files)
    }

    async fn save_received(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        inbox_entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, inbox_entry).await? {
            return Ok(false);
        }
        update_request(&mut tx, request).await?;
        write_parts(&mut tx, request).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn receive(&self, inbox_entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let recorded = inbox::record(&mut tx, INBOX, inbox_entry).await?;
        tx.commit().await?;
        Ok(recorded)
    }

    async fn store_names(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        limit: i64,
    ) -> Result<Vec<String>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT name FROM (
               SELECT DISTINCT name FROM (
                 SELECT q.store_name AS name FROM procurement.quotes q WHERE q.company_id = $1
                 UNION ALL
                 SELECT c.store_name FROM procurement.request_choices c
                 JOIN procurement.purchase_requests r ON r.id = c.request_id
                 WHERE r.company_id = $1 AND c.quote_id IS NULL
               ) names
               WHERE $2::text IS NULL OR strpos(procurement.fold(name), procurement.fold($2)) > 0
             ) found
             ORDER BY procurement.fold(name), name
             LIMIT $3",
        )
        .bind(company_id)
        .bind(search)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn person_names(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        limit: i64,
    ) -> Result<Vec<String>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT name FROM (
               SELECT DISTINCT name FROM (
                 SELECT r.requested_by AS name FROM procurement.purchase_requests r
                 WHERE r.company_id = $1
                 UNION ALL
                 SELECT b.bought_by FROM procurement.request_buys b
                 JOIN procurement.purchase_requests r ON r.id = b.request_id
                 WHERE r.company_id = $1
               ) names
               WHERE $2::text IS NULL OR strpos(procurement.fold(name), procurement.fold($2)) > 0
             ) found
             ORDER BY procurement.fold(name), name
             LIMIT $3",
        )
        .bind(company_id)
        .bind(search)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }
}
