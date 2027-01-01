use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, UseCaseError, outbox};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::conflict;
use super::note_writes::{lock_title_link, refuse_closed};
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::repositories::traits::import_repository::TitleGuard;
use crate::application::repositories::traits::invoice_repository::{
    NoteTicket, ticket_has_invoice,
};
use crate::enterprise::entities::invoice::Invoice;

const TABLE: &str = "fiscal.invoice_tickets";

pub async fn of_note(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<NoteTicket>, RepositoryError> {
    let tied: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT ticket_id, ticket_code FROM fiscal.invoice_tickets
         WHERE invoice_id = $1 AND company_id = $2",
    )
    .bind(invoice_id)
    .bind(company_id)
    .fetch_optional(executor)
    .await?;
    Ok(tied.map(|(id, code)| NoteTicket { id, code }))
}

async fn linked_supplies(
    conn: &mut PgConnection,
    invoice_id: Uuid,
) -> Result<Option<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT operation_id FROM fiscal.invoice_operations
         WHERE invoice_id = $1 AND operation = 'input_purchase'",
    )
    .bind(invoice_id)
    .fetch_optional(conn)
    .await?)
}

pub async fn untie(conn: &mut PgConnection, invoice_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM fiscal.invoice_tickets WHERE invoice_id = $1")
        .bind(invoice_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// The advisory lock of a scale ticket, taken after the note's (`lock_title_link`) and held until the
/// commit: who ties the ticket to a note, who links its note to a purchase and, in `weighing`, who
/// sends it to the stock read what the others saved (#184, AC-12).
pub fn invoice_ticket_key(ticket_id: Uuid) -> String {
    format!("invoice-ticket:{ticket_id}")
}

pub async fn hold_ticket(conn: &mut PgConnection, ticket_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(invoice_ticket_key(ticket_id))
        .execute(conn)
        .await?;
    Ok(())
}

/// The number of the other note that has the ticket, read under the ticket's key: of two notes tied
/// to it at once, the second finds the first.
async fn other_note(
    conn: &mut PgConnection,
    invoice: &Invoice,
    ticket_id: Uuid,
) -> Result<Option<String>, RepositoryError> {
    hold_ticket(conn, ticket_id).await?;
    Ok(sqlx::query_scalar(
        "SELECT i.number FROM fiscal.invoice_tickets t
         JOIN fiscal.invoices i ON i.id = t.invoice_id
         WHERE t.company_id = $1 AND t.ticket_id = $2 AND t.invoice_id <> $3
           AND i.deleted_at IS NULL
         LIMIT 1",
    )
    .bind(invoice.company_id())
    .bind(ticket_id)
    .bind(invoice.id())
    .fetch_optional(&mut *conn)
    .await?)
}

async fn insert(
    conn: &mut PgConnection,
    invoice: &Invoice,
    ticket: &NoteTicket,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO fiscal.invoice_tickets
           (invoice_id, ticket_id, company_id, ticket_code, created_at)
         VALUES ($1, $2, $3, $4, now())",
    )
    .bind(invoice.id())
    .bind(ticket.id)
    .bind(invoice.company_id())
    .bind(&ticket.code)
    .execute(conn)
    .await?;
    Ok(())
}

/// The ticket of a live received note, read with the note's row held.
async fn held(conn: &mut PgConnection, invoice: &Invoice) -> Result<Option<Uuid>, RepositoryError> {
    let live: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM fiscal.invoices
         WHERE id = $1 AND company_id = $2 AND direction = 'received' AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(invoice.id())
    .bind(invoice.company_id())
    .fetch_optional(&mut *conn)
    .await?;
    if live.is_none() {
        return Err(conflict(TABLE));
    }
    Ok(
        sqlx::query_scalar("SELECT ticket_id FROM fiscal.invoice_tickets WHERE invoice_id = $1")
            .bind(invoice.id())
            .fetch_optional(&mut *conn)
            .await?,
    )
}

pub async fn save(
    pool: &PgPool,
    closed_months: Option<&dyn ClosedMonths>,
    invoice: &Invoice,
    previous: Option<Uuid>,
    ticket: Option<&NoteTicket>,
    guard: Option<&dyn TitleGuard>,
    action: &ActionPerformed,
) -> Result<(), UseCaseError> {
    let mut tx = pool.begin().await.map_err(RepositoryError::from)?;
    refuse_closed(
        &mut tx,
        closed_months,
        invoice.company_id(),
        invoice.id(),
        None,
    )
    .await?;
    if let (Some(ticket), Some(guard)) = (ticket, guard) {
        lock_title_link(&mut tx, invoice.id()).await?;
        hold_ticket(&mut tx, ticket.id).await?;
        let linked = linked_supplies(&mut tx, invoice.id()).await?;
        guard.check_tie(invoice.id(), ticket.id, linked).await?;
    }
    if held(&mut tx, invoice).await? != previous {
        return Err(conflict(TABLE).into());
    }
    if let Some(ticket) = ticket
        && let Some(number) = other_note(&mut tx, invoice, ticket.id).await?
    {
        return Err(ticket_has_invoice(&number));
    }
    untie(&mut tx, invoice.id()).await?;
    if let Some(ticket) = ticket {
        insert(&mut tx, invoice, ticket).await?;
    }
    outbox::enqueue(&mut tx, action, &[]).await?;
    tx.commit().await.map_err(RepositoryError::from)?;
    Ok(())
}
