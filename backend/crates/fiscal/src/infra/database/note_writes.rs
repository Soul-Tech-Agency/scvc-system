use std::collections::BTreeSet;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, FiscalNoteChanged};
use shared_kernel::nfe::Duplicata;
use shared_kernel::period_lock::share_periods;
use shared_kernel::value_objects::Document;
use shared_kernel::{Caller, PeriodScope, RepositoryError, UseCaseError};
use sqlx::PgConnection;
use uuid::Uuid;

use super::ticket_writes::{of_note, untie};
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::repositories::traits::import_repository::{
    FilePlace, NoteDetails, NoteFile, NoteOutcome, NoteWrite, TitleGuard, XmlChange,
};
use crate::application::usecases::invoice::today_brasilia;
use crate::enterprise::entities::invoice::ReceivedData;
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::invoice::{FileKind, InvoiceOperation};

pub const ACCESS_KEY_CONFLICT: &str = "invoices_access_key_key";

pub fn is_key_conflict(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.constraint())
        .is_some_and(|constraint| constraint == ACCESS_KEY_CONFLICT)
}

pub fn caller_of(action: &ActionPerformed) -> Caller {
    Caller::new(action.request_id, action.actor)
}

#[derive(sqlx::FromRow)]
struct ChangedRow {
    version: i64,
    access_key: Option<String>,
    direction: String,
    deleted_at: Option<DateTime<Utc>>,
    status: Option<String>,
    operation: Option<String>,
    operation_id: Option<Uuid>,
    issued_on: NaiveDate,
    number: Option<i64>,
    homologation: bool,
}

fn first_of_month(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// The month keys first (ADR 0045 D2), then the closes read under them.
async fn closed_among(
    conn: &mut PgConnection,
    closed_months: Option<&dyn ClosedMonths>,
    company_id: Uuid,
    dates: &[NaiveDate],
) -> Result<Option<NaiveDate>, RepositoryError> {
    let Some(port) = closed_months else {
        return Ok(None);
    };
    let months: Vec<NaiveDate> = dates
        .iter()
        .map(|date| first_of_month(*date))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let periods: Vec<(Uuid, NaiveDate)> = months.iter().map(|month| (company_id, *month)).collect();
    share_periods(conn, &periods).await?;
    Ok(port.closed(company_id, &months).await?.first().copied())
}

pub fn month_closed(month: NaiveDate) -> RepositoryError {
    RepositoryError::PeriodClosed {
        message: format!(
            "O mês {} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
            month.format("%m/%Y")
        ),
        scope: PeriodScope::Month,
        month,
        account_id: None,
    }
}

/// Refuses changing or removing a received note of a closed month, or moving one into it. A note
/// entered late belongs to the month it was recorded in, so the closed month of its date locks
/// nothing in it.
pub async fn refuse_closed(
    conn: &mut PgConnection,
    closed_months: Option<&dyn ClosedMonths>,
    company_id: Uuid,
    invoice_id: Uuid,
    new_date: Option<NaiveDate>,
) -> Result<(), RepositoryError> {
    let dates: Option<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT issued_on, recorded_month FROM fiscal.invoices
         WHERE id = $1 AND company_id = $2 AND direction = 'received'",
    )
    .bind(invoice_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((issued_on, recorded_month)) = dates else {
        return Ok(());
    };
    let new_date = new_date.filter(|date| {
        recorded_month.is_none() || first_of_month(*date) != first_of_month(issued_on)
    });
    let dates: Vec<NaiveDate> = std::iter::once(recorded_month.unwrap_or(issued_on))
        .chain(new_date)
        .collect();
    match closed_among(conn, closed_months, company_id, &dates).await? {
        None => Ok(()),
        Some(month) => Err(month_closed(month)),
    }
}

/// A new received note of a closed month is accepted, recorded in the current month.
pub async fn mark_late(
    conn: &mut PgConnection,
    closed_months: Option<&dyn ClosedMonths>,
    company_id: Uuid,
    invoice_id: Uuid,
    issued_on: NaiveDate,
) -> Result<(), RepositoryError> {
    let Some(month) = closed_among(conn, closed_months, company_id, &[issued_on]).await? else {
        return Ok(());
    };
    sqlx::query(
        "UPDATE fiscal.invoices SET recorded_month = $3, late_remark = $4
         WHERE id = $1 AND company_id = $2",
    )
    .bind(invoice_id)
    .bind(company_id)
    .bind(first_of_month(today_brasilia()))
    .bind(format!(
        "Nota de {} lançada depois do fechamento.",
        month.format("%m/%Y")
    ))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn note_changed(
    conn: &mut PgConnection,
    caller: &Caller,
    company_id: Uuid,
    invoice_id: Uuid,
    purged: bool,
    replay: bool,
) -> Result<EventEnvelope, RepositoryError> {
    let row = sqlx::query_as::<_, ChangedRow>(
        "UPDATE fiscal.invoices i SET version = version + 1
         WHERE i.id = $1 AND i.company_id = $2
         RETURNING i.version, i.access_key, i.direction, i.deleted_at,
                   (SELECT s.status FROM fiscal.issued_invoices s WHERE s.invoice_id = i.id),
                   (SELECT o.operation FROM fiscal.invoice_operations o WHERE o.invoice_id = i.id),
                   (SELECT o.operation_id FROM fiscal.invoice_operations o
                    WHERE o.invoice_id = i.id),
                   i.issued_on,
                   CASE WHEN i.number ~ '^[0-9]{1,18}$' THEN i.number::bigint END AS number,
                   COALESCE((SELECT s.environment = 'homologation' FROM fiscal.issued_invoices s
                             WHERE s.invoice_id = i.id), false) AS homologation",
    )
    .bind(invoice_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| RepositoryError::Conflict("fiscal.invoices".to_string()))?;
    let status = if purged {
        "purged"
    } else if row.direction == "issued" {
        if row.status.as_deref() == Some("authorized") {
            "active"
        } else {
            "inactive"
        }
    } else if row.deleted_at.is_none() {
        "active"
    } else {
        "inactive"
    };
    Ok(EventEnvelope::new(
        caller,
        &FiscalNoteChanged {
            company_id,
            invoice_id,
            access_key: row.access_key,
            direction: row.direction,
            status: status.to_string(),
            operation: row.operation,
            operation_id: row.operation_id,
            version: row.version,
            issued_on: Some(row.issued_on),
            replay,
            number: row.number,
            homologation: row.homologation,
        },
    ))
}

pub async fn insert_files(
    conn: &mut PgConnection,
    invoice_id: Uuid,
    files: &[NoteFile],
) -> Result<u64, RepositoryError> {
    let mut written = 0;
    for file in files {
        let (key, content) = match &file.place {
            FilePlace::Bucket(key) => (Some(key.as_str()), None),
            FilePlace::Inline(bytes) => (None, Some(bytes.as_slice())),
        };
        written += sqlx::query(
            "INSERT INTO fiscal.invoice_files
               (invoice_id, kind, content_type, size, sha256, content, storage_key, original_name)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (invoice_id, kind) DO NOTHING",
        )
        .bind(invoice_id)
        .bind(file.kind.as_str())
        .bind(file.kind.content_type())
        .bind(file.size)
        .bind(&file.sha256)
        .bind(content)
        .bind(key)
        .bind(file.original_name.as_deref())
        .execute(&mut *conn)
        .await?
        .rows_affected();
    }
    Ok(written)
}

pub async fn upsert_details(
    conn: &mut PgConnection,
    company_id: Uuid,
    invoice_id: Uuid,
    details: &NoteDetails,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO fiscal.received_invoice_details
           (invoice_id, company_id, company_role, source, signature, signature_problem,
            signature_kept_by, signature_kept_at, protocol_status, protocol_number, import_id,
            duplicatas, signed_digest)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         ON CONFLICT (invoice_id) DO UPDATE SET
           company_role = EXCLUDED.company_role, source = EXCLUDED.source,
           signature = EXCLUDED.signature, signature_problem = EXCLUDED.signature_problem,
           signature_kept_by = EXCLUDED.signature_kept_by,
           signature_kept_at = EXCLUDED.signature_kept_at,
           protocol_status = EXCLUDED.protocol_status, protocol_number = EXCLUDED.protocol_number,
           import_id = COALESCE(EXCLUDED.import_id, fiscal.received_invoice_details.import_id),
           duplicatas = EXCLUDED.duplicatas, signed_digest = EXCLUDED.signed_digest",
    )
    .bind(invoice_id)
    .bind(company_id)
    .bind(details.company_role)
    .bind(details.source)
    .bind(details.signature)
    .bind(details.signature_problem)
    .bind(details.signature_kept_by)
    .bind(details.signature_kept_at)
    .bind(details.protocol_status)
    .bind(details.protocol_number.as_deref())
    .bind(details.import_id)
    .bind(details.duplicatas)
    .bind(details.signed_digest.as_deref())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn replace_duplicatas(
    conn: &mut PgConnection,
    company_id: Uuid,
    invoice_id: Uuid,
    duplicatas: &[Duplicata],
) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM fiscal.invoice_duplicatas WHERE invoice_id = $1 AND company_id = $2")
        .bind(invoice_id)
        .bind(company_id)
        .execute(&mut *conn)
        .await?;
    if duplicatas.is_empty() {
        return Ok(());
    }
    let positions: Vec<i16> = duplicatas
        .iter()
        .map(|duplicata| i16::try_from(duplicata.position).unwrap_or(i16::MAX))
        .collect();
    let numbers: Vec<Option<&str>> = duplicatas
        .iter()
        .map(|duplicata| duplicata.number.as_deref())
        .collect();
    let due: Vec<_> = duplicatas
        .iter()
        .map(|duplicata| duplicata.due_on)
        .collect();
    let amounts: Vec<i64> = duplicatas
        .iter()
        .map(|duplicata| duplicata.amount)
        .collect();
    sqlx::query(
        "INSERT INTO fiscal.invoice_duplicatas (invoice_id, company_id, position, number, due_on, amount)
         SELECT $1, $2, * FROM UNNEST($3::smallint[], $4::text[], $5::date[], $6::bigint[])",
    )
    .bind(invoice_id)
    .bind(company_id)
    .bind(&positions)
    .bind(&numbers)
    .bind(&due)
    .bind(&amounts)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn link(
    conn: &mut PgConnection,
    invoice_id: Uuid,
    operation: Option<InvoiceOperation>,
) -> Result<(), RepositoryError> {
    match operation {
        Some(operation) => {
            sqlx::query(
                "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (invoice_id) DO UPDATE SET
                   operation = EXCLUDED.operation, operation_id = EXCLUDED.operation_id",
            )
            .bind(invoice_id)
            .bind(operation.kind().as_str())
            .bind(operation.id())
            .execute(&mut *conn)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM fiscal.invoice_operations WHERE invoice_id = $1")
                .bind(invoice_id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// Taken after the month and before the note's row, everywhere: whoever makes a bill or a purchase
/// from the note holds it too, and two orders would leave two writes waiting for each other.
pub async fn lock_title_link(
    conn: &mut PgConnection,
    invoice_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('nfe-title:' || $1::text, 0))")
        .bind(invoice_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn retype(
    conn: &mut PgConnection,
    company_id: Uuid,
    invoice_id: Uuid,
    data: &ReceivedData,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE fiscal.invoices SET
           kind = $3, access_key = $4, number = $5, series = $6, issuer_document = $7,
           issuer_name = $8, recipient_document = $9, issued_on = $10, total = $11
         WHERE id = $1 AND company_id = $2",
    )
    .bind(invoice_id)
    .bind(company_id)
    .bind(data.kind.as_str())
    .bind(data.access_key.as_ref().map(AccessKey::as_str))
    .bind(&data.number)
    .bind(data.series.as_deref())
    .bind(data.issuer_document.as_str())
    .bind(&data.issuer_name)
    .bind(data.recipient_document.as_ref().map(Document::as_str))
    .bind(data.issued_on)
    .bind(data.total)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn change_xml(
    conn: &mut PgConnection,
    company_id: Uuid,
    invoice_id: Uuid,
    xml: &XmlChange,
) -> Result<Option<NoteOutcome>, RepositoryError> {
    let current: Option<String> = sqlx::query_scalar(
        "SELECT sha256 FROM fiscal.invoice_files WHERE invoice_id = $1 AND kind = 'received_xml'",
    )
    .bind(invoice_id)
    .fetch_optional(&mut *conn)
    .await?;
    if current != xml.expected_xml_sha256 {
        return Ok(Some(NoteOutcome::Stale));
    }
    if current.is_some() {
        if !xml.supersede {
            return Ok(Some(NoteOutcome::Stale));
        }
        let moved = sqlx::query(
            "UPDATE fiscal.invoice_files SET kind = 'received_xml_superseded'
             WHERE invoice_id = $1 AND kind = 'received_xml'
               AND NOT EXISTS (SELECT 1 FROM fiscal.invoice_files
                               WHERE invoice_id = $1 AND kind = 'received_xml_superseded')",
        )
        .bind(invoice_id)
        .execute(&mut *conn)
        .await?;
        if moved.rows_affected() != 1 {
            return Ok(Some(NoteOutcome::Stale));
        }
    }
    retype(conn, company_id, invoice_id, &xml.data).await?;
    if insert_files(conn, invoice_id, std::slice::from_ref(&xml.file)).await? != 1 {
        return Ok(Some(NoteOutcome::Stale));
    }
    upsert_details(conn, company_id, invoice_id, &xml.details).await?;
    if !xml.keep_duplicatas {
        replace_duplicatas(conn, company_id, invoice_id, &xml.duplicatas).await?;
    }
    Ok(None)
}

pub struct Applied {
    pub outcome: NoteOutcome,
    pub event: Option<EventEnvelope>,
}

pub async fn apply(
    conn: &mut PgConnection,
    caller: &Caller,
    company_id: Uuid,
    write: &NoteWrite,
    guard: Option<&dyn TitleGuard>,
    closed_months: Option<&dyn ClosedMonths>,
) -> Result<Applied, UseCaseError> {
    apply_write(conn, caller, company_id, write, guard, closed_months).await
}

async fn apply_write(
    conn: &mut PgConnection,
    caller: &Caller,
    company_id: Uuid,
    write: &NoteWrite,
    guard: Option<&dyn TitleGuard>,
    closed_months: Option<&dyn ClosedMonths>,
) -> Result<Applied, UseCaseError> {
    match write {
        NoteWrite::Create {
            invoice,
            details,
            duplicatas,
            files,
        } => {
            sqlx::query("SAVEPOINT note_create")
                .execute(&mut *conn)
                .await
                .map_err(RepositoryError::from)?;
            let inserted = sqlx::query(
                "INSERT INTO fiscal.invoices
                   (id, company_id, direction, kind, access_key, number, series, issuer_document,
                    issuer_name, recipient_document, issued_on, total, created_at, deleted_at)
                 VALUES ($1, $2, 'received', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NULL)",
            )
            .bind(invoice.id())
            .bind(company_id)
            .bind(invoice.kind().as_str())
            .bind(invoice.access_key().map(AccessKey::as_str))
            .bind(invoice.number())
            .bind(invoice.series())
            .bind(invoice.issuer_document().as_str())
            .bind(invoice.issuer_name())
            .bind(invoice.recipient_document().map(Document::as_str))
            .bind(invoice.issued_on())
            .bind(invoice.total())
            .bind(invoice.created_at())
            .execute(&mut *conn)
            .await;
            match inserted {
                Err(error) if is_key_conflict(&error) => {
                    sqlx::query("ROLLBACK TO SAVEPOINT note_create")
                        .execute(&mut *conn)
                        .await
                        .map_err(RepositoryError::from)?;
                    return Ok(Applied {
                        outcome: NoteOutcome::KeyTaken,
                        event: None,
                    });
                }
                Err(error) => return Err(RepositoryError::from(error).into()),
                Ok(_) => {}
            }
            mark_late(
                conn,
                closed_months,
                company_id,
                invoice.id(),
                invoice.issued_on(),
            )
            .await?;
            insert_files(conn, invoice.id(), files).await?;
            upsert_details(conn, company_id, invoice.id(), details).await?;
            replace_duplicatas(conn, company_id, invoice.id(), duplicatas).await?;
            let event = note_changed(conn, caller, company_id, invoice.id(), false, false).await?;
            Ok(Applied {
                outcome: NoteOutcome::Written {
                    invoice_id: invoice.id(),
                    pdf_added: files.iter().any(|file| file.kind == FileKind::ReceivedPdf),
                },
                event: Some(event),
            })
        }
        NoteWrite::Change {
            invoice_id,
            restore,
            xml,
            details,
            pdf,
            link: operation,
        } => {
            let new_date = xml.as_ref().map(|xml| xml.data.issued_on);
            refuse_closed(conn, closed_months, company_id, *invoice_id, new_date).await?;
            if operation.is_some() {
                lock_title_link(conn, *invoice_id).await?;
            }
            let removed: Option<bool> = sqlx::query_scalar(
                "SELECT deleted_at IS NOT NULL FROM fiscal.invoices
                 WHERE id = $1 AND company_id = $2 AND direction = 'received'
                 FOR UPDATE",
            )
            .bind(invoice_id)
            .bind(company_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(RepositoryError::from)?;
            let Some(removed) = removed else {
                return Ok(Applied {
                    outcome: NoteOutcome::Gone,
                    event: None,
                });
            };
            if *restore {
                if !removed {
                    return Ok(Applied {
                        outcome: NoteOutcome::Gone,
                        event: None,
                    });
                }
                sqlx::query("SAVEPOINT note_restore")
                    .execute(&mut *conn)
                    .await
                    .map_err(RepositoryError::from)?;
                let restored = sqlx::query(
                    "UPDATE fiscal.invoices SET deleted_at = NULL
                     WHERE id = $1 AND company_id = $2 AND deleted_at IS NOT NULL",
                )
                .bind(invoice_id)
                .bind(company_id)
                .execute(&mut *conn)
                .await;
                match restored {
                    Err(error) if is_key_conflict(&error) => {
                        sqlx::query("ROLLBACK TO SAVEPOINT note_restore")
                            .execute(&mut *conn)
                            .await
                            .map_err(RepositoryError::from)?;
                        return Ok(Applied {
                            outcome: NoteOutcome::KeyTaken,
                            event: None,
                        });
                    }
                    Err(error) => return Err(RepositoryError::from(error).into()),
                    Ok(_) => {
                        untie(conn, *invoice_id).await?;
                        link(conn, *invoice_id, None).await?;
                    }
                }
            } else if removed {
                return Ok(Applied {
                    outcome: NoteOutcome::Gone,
                    event: None,
                });
            }
            if let Some(operation) = operation {
                let Some(guard) = guard else {
                    return Err(RepositoryError::Unexpected("a link needs its guard".into()).into());
                };
                let tied = of_note(&mut *conn, company_id, *invoice_id).await?;
                guard
                    .check_link(*invoice_id, Some(*operation), tied.as_ref())
                    .await?;
                link(conn, *invoice_id, Some(*operation)).await?;
            }
            if let Some(xml) = xml
                && let Some(outcome) = change_xml(conn, company_id, *invoice_id, xml).await?
            {
                return Ok(Applied {
                    outcome,
                    event: None,
                });
            }
            if let Some(details) = details {
                upsert_details(conn, company_id, *invoice_id, details).await?;
            }
            let pdf_added = match pdf {
                Some(pdf) => insert_files(conn, *invoice_id, std::slice::from_ref(pdf)).await? == 1,
                None => false,
            };
            let event = note_changed(conn, caller, company_id, *invoice_id, false, false).await?;
            Ok(Applied {
                outcome: NoteOutcome::Written {
                    invoice_id: *invoice_id,
                    pdf_added,
                },
                event: Some(event),
            })
        }
    }
}
