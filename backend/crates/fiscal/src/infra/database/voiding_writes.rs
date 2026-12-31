use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::note_writes::{caller_of, note_changed};
use super::{conflict, corrupt};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::entities::number_voiding::{
    NumberRange, NumberVoiding, VoidingProtocol, VoidingStatus,
};
use crate::enterprise::value_objects::invoice::IssueStatus;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

const TABLE: &str = "fiscal.number_voidings";

macro_rules! select_voidings {
    ($rest:literal) => {
        concat!(
            "SELECT id, company_id, environment, series, first_number, last_number, year, reason,
                    status, sent_by, sent_at, failed_queries, queried_at, code, message, protocol,
                    registered_at
             FROM fiscal.number_voidings ",
            $rest
        )
    };
}

macro_rules! live_overlap {
    () => {
        "company_id = $1 AND environment = $2 AND series = $3 AND status <> 'rejected'
           AND first_number <= $5 AND last_number >= $4"
    };
}

macro_rules! notes_of_range {
    () => {
        "FROM fiscal.invoices i
         JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
         WHERE i.company_id = $1 AND i.direction = 'issued' AND i.environment = $2
           AND i.series = $3::integer::text
           AND CASE WHEN i.direction = 'issued' THEN i.number::bigint END BETWEEN $4 AND $5"
    };
}

#[derive(sqlx::FromRow)]
struct VoidingRow {
    id: Uuid,
    company_id: Uuid,
    environment: String,
    series: i32,
    first_number: i64,
    last_number: i64,
    year: i16,
    reason: String,
    status: String,
    sent_by: Option<Uuid>,
    sent_at: DateTime<Utc>,
    failed_queries: i32,
    queried_at: Option<DateTime<Utc>>,
    code: Option<String>,
    message: Option<String>,
    protocol: Option<String>,
    registered_at: Option<DateTime<Utc>>,
}

impl VoidingRow {
    fn into_voiding(self) -> Result<NumberVoiding, RepositoryError> {
        Ok(NumberVoiding {
            id: self.id,
            company_id: self.company_id,
            range: NumberRange {
                environment: self
                    .environment
                    .parse::<NfeEnvironment>()
                    .map_err(corrupt)?,
                series: self.series,
                first: self.first_number,
                last: self.last_number,
            },
            year: self.year,
            reason: self.reason,
            status: self.status.parse::<VoidingStatus>().map_err(corrupt)?,
            sent_by: self.sent_by,
            sent_at: self.sent_at,
            failed_queries: self.failed_queries,
            queried_at: self.queried_at,
            code: self.code,
            message: self.message,
            protocol: self
                .protocol
                .zip(self.registered_at)
                .map(|(number, registered_at)| VoidingProtocol {
                    number,
                    registered_at,
                }),
        })
    }
}

fn into_voidings(rows: Vec<VoidingRow>) -> Result<Vec<NumberVoiding>, RepositoryError> {
    rows.into_iter().map(VoidingRow::into_voiding).collect()
}

pub async fn list(
    pool: &PgPool,
    company_id: Uuid,
    page: &PageRequest,
) -> Result<Page<NumberVoiding>, RepositoryError> {
    let rows = sqlx::query_as::<_, VoidingRow>(select_voidings!(
        "WHERE company_id = $1 ORDER BY sent_at DESC, id DESC LIMIT $2 OFFSET $3"
    ))
    .bind(company_id)
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(pool)
    .await?;
    let total =
        sqlx::query_scalar("SELECT count(*) FROM fiscal.number_voidings WHERE company_id = $1")
            .bind(company_id)
            .fetch_one(pool)
            .await?;
    Ok(Page {
        items: into_voidings(rows)?,
        total,
    })
}

pub async fn find(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<NumberVoiding>, RepositoryError> {
    sqlx::query_as::<_, VoidingRow>(select_voidings!("WHERE company_id = $1 AND id = $2"))
        .bind(company_id)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .map(VoidingRow::into_voiding)
        .transpose()
}

pub async fn xml(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT xml FROM fiscal.number_voidings
         WHERE company_id = $1 AND id = $2 AND xml IS NOT NULL",
    )
    .bind(company_id)
    .bind(id)
    .fetch_optional(pool)
    .await?)
}

pub async fn overlapping(
    pool: &PgPool,
    company_id: Uuid,
    range: &NumberRange,
) -> Result<Option<NumberVoiding>, RepositoryError> {
    sqlx::query_as::<_, VoidingRow>(concat!(
        select_voidings!("WHERE "),
        live_overlap!(),
        " ORDER BY first_number LIMIT 1"
    ))
    .bind(company_id)
    .bind(range.environment.as_str())
    .bind(range.series)
    .bind(range.first)
    .bind(range.last)
    .fetch_optional(pool)
    .await?
    .map(VoidingRow::into_voiding)
    .transpose()
}

pub async fn sending(
    pool: &PgPool,
    company_id: Uuid,
    sent_before: DateTime<Utc>,
) -> Result<Vec<NumberVoiding>, RepositoryError> {
    into_voidings(
        sqlx::query_as::<_, VoidingRow>(select_voidings!(
            "WHERE company_id = $1 AND status = 'sending' AND sent_at < $2 ORDER BY sent_at, id"
        ))
        .bind(company_id)
        .bind(sent_before)
        .fetch_all(pool)
        .await?,
    )
}

pub async fn number_in_use(
    pool: &PgPool,
    company_id: Uuid,
    range: &NumberRange,
) -> Result<Option<(i64, IssueStatus)>, RepositoryError> {
    sqlx::query_as::<_, (i64, String)>(concat!(
        "SELECT i.number::bigint, s.status ",
        notes_of_range!(),
        " AND s.status <> 'rejected' ORDER BY 1 LIMIT 1"
    ))
    .bind(company_id)
    .bind(range.environment.as_str())
    .bind(range.series)
    .bind(range.first)
    .bind(range.last)
    .fetch_optional(pool)
    .await?
    .map(|(number, status)| Ok((number, status.parse().map_err(corrupt)?)))
    .transpose()
}

pub async fn is_live(
    conn: &mut PgConnection,
    company_id: Uuid,
    range: &NumberRange,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(concat!(
        "SELECT EXISTS (SELECT 1 FROM fiscal.number_voidings WHERE ",
        live_overlap!(),
        ")"
    ))
    .bind(company_id)
    .bind(range.environment.as_str())
    .bind(range.series)
    .bind(range.first)
    .bind(range.last)
    .fetch_one(conn)
    .await?)
}

/// The profile's row orders a request with the issues and with the other requests, and
/// the rows of the notes order it with their retries.
pub async fn register(
    pool: &PgPool,
    voiding: &NumberVoiding,
    state: &str,
    action: &ActionPerformed,
) -> Result<(), RepositoryError> {
    let range = &voiding.range;
    let mut tx = pool.begin().await?;
    let skipped: Option<bool> = sqlx::query_scalar(
        "SELECT series = $2 AND state = $5 AND CASE WHEN $3 = 'production' THEN next_production_number
                                     ELSE next_number END > $4
         FROM fiscal.profiles WHERE company_id = $1 FOR UPDATE",
    )
    .bind(voiding.company_id)
    .bind(range.series)
    .bind(range.environment.as_str())
    .bind(range.last)
    .bind(state)
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    if skipped != Some(true) || is_live(&mut tx, voiding.company_id, range).await? {
        return Err(conflict(TABLE));
    }
    sqlx::query(concat!(
        "SELECT i.id ",
        notes_of_range!(),
        " ORDER BY i.id FOR UPDATE OF i"
    ))
    .bind(voiding.company_id)
    .bind(range.environment.as_str())
    .bind(range.series)
    .bind(range.first)
    .bind(range.last)
    .fetch_all(&mut *tx)
    .await?;
    let used: bool = sqlx::query_scalar(concat!(
        "SELECT EXISTS (SELECT 1 ",
        notes_of_range!(),
        " AND s.status <> 'rejected')"
    ))
    .bind(voiding.company_id)
    .bind(range.environment.as_str())
    .bind(range.series)
    .bind(range.first)
    .bind(range.last)
    .fetch_one(&mut *tx)
    .await?;
    if used {
        return Err(conflict(TABLE));
    }
    sqlx::query(
        "INSERT INTO fiscal.number_voidings
           (id, company_id, environment, series, first_number, last_number, year, reason, status,
            sent_by, sent_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(voiding.id)
    .bind(voiding.company_id)
    .bind(range.environment.as_str())
    .bind(range.series)
    .bind(range.first)
    .bind(range.last)
    .bind(voiding.year)
    .bind(&voiding.reason)
    .bind(voiding.status.as_str())
    .bind(voiding.sent_by)
    .bind(voiding.sent_at)
    .execute(&mut *tx)
    .await?;
    outbox::enqueue(&mut tx, action, &[]).await?;
    tx.commit().await?;
    Ok(())
}

/// Locks the notes before their issues and before the voiding, in the order of a retry and
/// of [`register`].
pub async fn save(
    pool: &PgPool,
    voiding: &NumberVoiding,
    xml: Option<&str>,
    action: Option<&ActionPerformed>,
    voided: &[(Invoice, ActionPerformed)],
) -> Result<(), RepositoryError> {
    let protocol = voiding.protocol.as_ref();
    let mut tx = pool.begin().await?;
    let notes: Vec<Uuid> = voided.iter().map(|(invoice, _)| invoice.id()).collect();
    sqlx::query(
        "SELECT id FROM fiscal.invoices WHERE company_id = $1 AND id = ANY($2)
         ORDER BY id FOR UPDATE",
    )
    .bind(voiding.company_id)
    .bind(&notes)
    .execute(&mut *tx)
    .await?;
    let saved = sqlx::query(
        "UPDATE fiscal.number_voidings SET
           status = $3, failed_queries = $4, queried_at = $5, code = $6, message = $7,
           protocol = $8, registered_at = $9, xml = $10
         WHERE id = $1 AND company_id = $2 AND status = 'sending'",
    )
    .bind(voiding.id)
    .bind(voiding.company_id)
    .bind(voiding.status.as_str())
    .bind(voiding.failed_queries)
    .bind(voiding.queried_at)
    .bind(voiding.code.as_deref())
    .bind(voiding.message.as_deref())
    .bind(protocol.map(|protocol| protocol.number.as_str()))
    .bind(protocol.map(|protocol| protocol.registered_at))
    .bind(xml.map(str::as_bytes))
    .execute(&mut *tx)
    .await?;
    if saved.rows_affected() != 1 {
        return Err(conflict(TABLE));
    }
    if let Some(action) = action {
        outbox::enqueue(&mut tx, action, &[]).await?;
    }
    for (invoice, action) in voided {
        let changed = sqlx::query(
            "UPDATE fiscal.issued_invoices s SET status = 'voided'
             FROM fiscal.invoices i
             WHERE s.invoice_id = $1 AND i.id = s.invoice_id AND i.company_id = $2
               AND s.status = 'rejected'",
        )
        .bind(invoice.id())
        .bind(voiding.company_id)
        .execute(&mut *tx)
        .await?;
        if changed.rows_affected() != 1 {
            return Err(conflict(TABLE));
        }
        let event = note_changed(
            &mut tx,
            &caller_of(action),
            voiding.company_id,
            invoice.id(),
            false,
            false,
        )
        .await?;
        outbox::enqueue(&mut tx, action, &[event]).await?;
    }
    tx.commit().await?;
    Ok(())
}
