use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use shared_kernel::events::{ActionPerformed, Event, EventEnvelope, TicketStockRequested};
use shared_kernel::{Actor, RepositoryError, outbox};
use sqlx::PgConnection;
use uuid::Uuid;

use super::manual_exits::{ManualExit, ManualExits};
use crate::application::ports::note_supplies::NoteSupplies;
use crate::application::repositories::traits::ticket_repository::{
    CoveredTicket, CoveringExit, ExitChoice, NearestExits, PossibleDuplicate, Recorded,
};
use crate::enterprise::entities::ticket::{NOTE_HAS_PURCHASE, POSSIBLE_DUPLICATE, Ticket};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::do_not_post::CoveringExitKind;

const COVERING_EXITS: usize = 50;
const COVERING_EXITS_READ: i64 = 51;

pub(super) type Record<'a> = (&'a ActionPerformed, &'a [EventEnvelope]);

/// A ticket just sent that was kept out of the stock, and what tells it in the audit.
pub(super) struct Held {
    ticket: Ticket,
    action: ActionPerformed,
}

pub(super) fn recorded(records: &[Recorded]) -> Vec<Record<'_>> {
    records
        .iter()
        .map(|recorded| (&recorded.action, recorded.events.as_slice()))
        .collect()
}

/// Makes marking a ticket "Não lançar" and posting another of the same load wait
/// for each other. Taken before the ticket's own row.
pub(super) async fn hold_load(
    conn: &mut PgConnection,
    ticket: &Ticket,
) -> Result<(), RepositoryError> {
    let Some(key) = ticket.load_key() else {
        return Ok(());
    };
    sqlx::query(
        "SELECT pg_advisory_xact_lock(
                  hashtextextended('ticket-load:' || $1::text || ':' || $2::text, 0))",
    )
    .bind(ticket.company_id().to_string())
    .bind(key)
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn possible_duplicates(
    conn: &mut PgConnection,
    company_id: Uuid,
    ticket_ids: &[Uuid],
) -> Result<Vec<PossibleDuplicate>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, String, bool, bool)> = sqlx::query_as(
        "SELECT t.id, o.id, o.scale_code, ok.not_posted_at IS NOT NULL,
                EXISTS (SELECT 1 FROM weighing.ticket_scale_removals r
                        WHERE r.ticket_id = o.id
                          AND r.status IN ('open', 'reverting', 'in_review', 'excluded'))
         FROM weighing.tickets t
         JOIN weighing.ticket_stock k ON k.ticket_id = t.id
         JOIN weighing.scales s ON s.id = t.scale_id
         CROSS JOIN LATERAL (
           SELECT date_trunc('day', t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')
                    AS starts_at) bounds
         CROSS JOIN LATERAL (
           SELECT t.direction || ':' || t.tractor_plate || ':'
                    || to_char(bounds.starts_at, 'YYYY-MM-DD') AS load_key) compared
         JOIN weighing.tickets o
           ON o.company_id = t.company_id AND o.id <> t.id AND o.deleted_at IS NULL
          AND o.direction = t.direction AND o.tractor_plate = t.tractor_plate
          AND o.second_weighing_at >= (bounds.starts_at AT TIME ZONE 'America/Sao_Paulo')
          AND o.second_weighing_at
              < ((bounds.starts_at + interval '1 day') AT TIME ZONE 'America/Sao_Paulo')
         JOIN weighing.ticket_stock ok ON ok.ticket_id = o.id
         JOIN weighing.scales os ON os.id = o.scale_id
         WHERE t.company_id = $1 AND t.id = ANY($2) AND t.deleted_at IS NULL
           AND ((s.kind = 'scale' AND os.kind = 'scale'
                 AND k.not_posted_at IS NULL AND ok.not_posted_at IS NOT NULL
                 AND k.stock_status <> 'skipped'
                 AND k.posted_anyway_for IS DISTINCT FROM compared.load_key)
                OR (s.kind = 'scale' AND os.kind = 'scale'
                    AND k.not_posted_at IS NOT NULL AND ok.not_posted_at IS NULL
                    AND ok.stock_status IN ('requested', 'posted', 'reversal_requested')
                    AND ok.posted_anyway_for IS DISTINCT FROM compared.load_key)
                OR (s.kind <> os.kind AND k.not_posted_at IS NULL
                    AND k.stock_status NOT IN ('skipped', 'posted', 'reversal_requested')
                    AND ok.stock_status IN ('requested', 'posted', 'reversal_requested')
                    AND k.posted_anyway_for IS DISTINCT FROM compared.load_key
                    AND (s.kind <> 'scale'
                         OR (SELECT count(*) FILTER (WHERE rs.kind = 'scale'
                                     AND r.deleted_at > o.created_at
                                     AND rk.stock_status = 'rejected'
                                     AND rk.stock_rejection = $3
                                     AND NOT EXISTS (
                                       SELECT 1 FROM weighing.ticket_scale_removals sr
                                       WHERE sr.ticket_id = r.id AND sr.returned_at IS NULL
                                         AND sr.reason IS DISTINCT FROM 'duplicate'))
                                    < count(*) FILTER (WHERE rs.kind <> 'scale'
                                     AND r.deleted_at IS NULL
                                     AND r.created_at >= o.created_at
                                     AND rk.stock_status
                                         IN ('requested', 'posted', 'reversal_requested'))
                             FROM weighing.tickets r
                             JOIN weighing.ticket_stock rk ON rk.ticket_id = r.id
                             JOIN weighing.scales rs ON rs.id = r.scale_id
                             WHERE r.company_id = t.company_id AND r.direction = t.direction
                               AND r.tractor_plate = t.tractor_plate
                               AND r.second_weighing_at
                                   >= (bounds.starts_at AT TIME ZONE 'America/Sao_Paulo')
                               AND r.second_weighing_at
                                   < ((bounds.starts_at + interval '1 day')
                                      AT TIME ZONE 'America/Sao_Paulo')))))
         ORDER BY t.id, o.second_weighing_at, o.id",
    )
    .bind(company_id)
    .bind(ticket_ids)
    .bind(POSSIBLE_DUPLICATE)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(ticket_id, other_id, other_code, other_do_not_post, other_removed_at_scale)| {
                PossibleDuplicate {
                    ticket_id,
                    other_id,
                    other_code,
                    other_do_not_post,
                    other_removed_at_scale,
                }
            },
        )
        .collect())
}

/// Keeps a ticket just written as `Requested` out of the stock when one marked
/// "Não lançar", or a manual ticket in the stock for a scale one (and the other
/// way around), has the same load; its row already has the plate, the direction
/// and the day being saved.
pub(super) async fn hold_possible_duplicate(
    conn: &mut PgConnection,
    ticket: &Ticket,
) -> Result<Option<Held>, RepositoryError> {
    let found = possible_duplicates(conn, ticket.company_id(), &[ticket.id()]).await?;
    if found.is_empty() {
        return Ok(None);
    }
    let compared: Value = found
        .iter()
        .map(|other| json!({ "ticket_id": other.other_id, "scale_code": other.other_code }))
        .collect();
    let (code, name) = (POSSIBLE_DUPLICATE, "weighing.ticket.possible_duplicate");
    let held = hold(conn, ticket, code, name, ("possible_duplicates", compared)).await?;
    Ok(Some(held))
}

/// Keeps an entry just written as `Requested` out of the stock when the purchase of supplies of
/// its note puts the goods there. The ticket's lock comes after the ticket's own rows: whoever else
/// takes it waits for nothing of `weighing`.
pub(super) async fn hold_note_with_supplies(
    conn: &mut PgConnection,
    ticket: &Ticket,
    supplies: Option<&dyn NoteSupplies>,
) -> Result<Option<Held>, RepositoryError> {
    let Some(supplies) = supplies.filter(|_| ticket.direction() == Direction::Inbound) else {
        return Ok(None);
    };
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(supplies.lock_key(ticket.id()))
        .execute(&mut *conn)
        .await?;
    let Some(note) = supplies.note_of(ticket.company_id(), ticket.id()).await? else {
        return Ok(None);
    };
    let (code, name) = (NOTE_HAS_PURCHASE, "weighing.ticket.note_has_purchase");
    let held = hold(conn, ticket, code, name, ("invoice_id", json!(note.id))).await?;
    Ok(Some(held))
}

async fn hold(
    conn: &mut PgConnection,
    ticket: &Ticket,
    code: &str,
    name: &str,
    (key, why): (&str, Value),
) -> Result<Held, RepositoryError> {
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected', stock_rejection = $2
         WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .bind(code)
    .execute(conn)
    .await?;
    let mut held = ticket.clone();
    held.record_rejected(code);
    let mut after = json!({
        "stock_status": held.stock().status().as_str(),
        "stock_rejection": held.stock().rejection(),
    });
    after[key] = why;
    let action = ActionPerformed::new(
        &Actor::system(None, ticket.company_id()),
        name,
        "ticket",
        ticket.id(),
    )
    .before(json!({ "stock_status": ticket.stock().status().as_str(), "stock_rejection": null }))
    .after(after);
    Ok(Held {
        ticket: held,
        action,
    })
}

/// Writes the records of a save; when the ticket was held, without its request to
/// the stock and with the action that tells why. Answers the ticket as held.
pub(super) async fn enqueue(
    conn: &mut PgConnection,
    held: Option<Held>,
    records: Vec<Record<'_>>,
) -> Result<Option<Ticket>, RepositoryError> {
    let Some(mut held) = held else {
        for (action, events) in records {
            outbox::enqueue(conn, action, events).await?;
        }
        return Ok(None);
    };
    for (action, events) in records {
        held.action.request_id = held.action.request_id.or(action.request_id);
        let events: Vec<EventEnvelope> = events
            .iter()
            .filter(|event| event.event_type != TicketStockRequested::TYPE)
            .cloned()
            .collect();
        outbox::enqueue(conn, action, &events).await?;
    }
    outbox::enqueue(conn, &held.action, &[]).await?;
    Ok(Some(held.ticket))
}

type CoveredRow = (String, Uuid, Uuid, String, i64, bool, Option<String>);
type ManualTicketExit = (Uuid, String, Uuid, Option<Uuid>, DateTime<Utc>, i64);

macro_rules! select_manual_ticket_exits {
    () => {
        "SELECT t.id, t.scale_code, pa.product_id, ca.partner_id, t.second_weighing_at,
                COALESCE(k.stock_weight_grams, t.final_weight_grams)
         FROM weighing.tickets t
         JOIN weighing.manual_tickets m ON m.ticket_id = t.id
         JOIN weighing.ticket_stock k ON k.ticket_id = t.id
         JOIN weighing.ticket_products p ON p.ticket_id = t.id
         JOIN weighing.product_aliases pa ON pa.id = p.alias_id
         JOIN weighing.ticket_participants pp
           ON pp.ticket_id = t.id AND pp.partner_type = 'producer'
         JOIN weighing.participant_aliases pra ON pra.id = pp.alias_id
         LEFT JOIN weighing.ticket_participants cp
           ON cp.ticket_id = t.id AND cp.partner_type = 'customer'
         LEFT JOIN weighing.participant_aliases ca ON ca.id = cp.alias_id
         WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.direction = 'outbound'
           AND k.stock_status = 'posted' AND pra.own_stock AND pa.product_id IS NOT NULL"
    };
}

fn manual_ticket(
    (id, code, product_id, partner_id, occurred_at, quantity_grams): ManualTicketExit,
) -> CoveringExit {
    CoveringExit {
        kind: CoveringExitKind::ManualTicket,
        id,
        product_id,
        partner_id,
        occurred_at,
        quantity_grams,
        code: Some(code),
        covers: Vec::new(),
    }
}

fn movement(exit: ManualExit) -> CoveringExit {
    CoveringExit {
        kind: CoveringExitKind::Movement,
        id: exit.id,
        product_id: exit.product_id,
        partner_id: exit.partner_id,
        occurred_at: exit.occurred_at,
        quantity_grams: exit.quantity_grams,
        code: None,
        covers: Vec::new(),
    }
}

async fn with_covers(
    conn: &mut PgConnection,
    company_id: Uuid,
    mut exits: Vec<CoveringExit>,
) -> Result<Vec<CoveringExit>, RepositoryError> {
    let ids: Vec<Uuid> = exits.iter().map(|exit| exit.id).collect();
    let rows: Vec<CoveredRow> = sqlx::query_as(
        "SELECT k.covered_by, k.covered_by_id, t.id, t.scale_code, t.final_weight_grams,
                EXISTS (SELECT 1 FROM weighing.ticket_scale_removals r
                        WHERE r.ticket_id = t.id
                          AND r.status IN ('open', 'reverting', 'in_review', 'excluded')),
                t.direction || ':' || t.tractor_plate || ':'
                  || to_char(t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD')
         FROM weighing.ticket_stock k
         JOIN weighing.tickets t ON t.id = k.ticket_id
         WHERE k.covered_by_id = ANY($2) AND t.company_id = $1 AND t.deleted_at IS NULL
         ORDER BY t.second_weighing_at, t.id",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(conn)
    .await?;
    let mut covers: HashMap<(String, Uuid), Vec<CoveredTicket>> = HashMap::new();
    for (covered_by, exit_id, ticket_id, scale_code, weight_grams, removed, load_key) in rows {
        covers
            .entry((covered_by, exit_id))
            .or_default()
            .push(CoveredTicket {
                ticket_id,
                scale_code,
                weight_grams,
                removed_at_scale: removed,
                load_key,
            });
    }
    for exit in &mut exits {
        exit.covers = covers
            .remove(&(exit.kind.as_str().to_string(), exit.id))
            .unwrap_or_default();
    }
    Ok(exits)
}

/// The company's exits typed by hand of the product that are in the stock.
pub(super) async fn covering_exits(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    near: DateTime<Utc>,
    movements: Vec<ManualExit>,
) -> Result<NearestExits, RepositoryError> {
    let tickets: Vec<ManualTicketExit> = sqlx::query_as(concat!(
        select_manual_ticket_exits!(),
        " AND pa.product_id = $2
          ORDER BY abs(extract(epoch FROM t.second_weighing_at - $3)), t.id
          LIMIT $4"
    ))
    .bind(company_id)
    .bind(product_id)
    .bind(near)
    .bind(COVERING_EXITS_READ)
    .fetch_all(&mut *conn)
    .await?;
    let has_more = movements.len().max(tickets.len()) > COVERING_EXITS;
    let mut exits: Vec<CoveringExit> = movements
        .into_iter()
        .take(COVERING_EXITS)
        .map(movement)
        .chain(tickets.into_iter().take(COVERING_EXITS).map(manual_ticket))
        .collect();
    exits.sort_by_key(|exit| ((exit.occurred_at - near).abs(), exit.id));
    Ok(NearestExits {
        exits: with_covers(conn, company_id, exits).await?,
        has_more,
    })
}

/// The manual tickets of `ids` that cover, with `movements`, read before, and
/// every ticket each covers.
pub(super) async fn exits_by_ids(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
    movements: Vec<ManualExit>,
) -> Result<Vec<CoveringExit>, RepositoryError> {
    let tickets: Vec<ManualTicketExit> = sqlx::query_as(concat!(
        select_manual_ticket_exits!(),
        " AND t.id = ANY($2)"
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let exits = movements
        .into_iter()
        .map(movement)
        .chain(tickets.into_iter().map(manual_ticket))
        .collect();
    with_covers(conn, company_id, exits).await
}

pub(super) async fn movements_near(
    exits: Option<&dyn ManualExits>,
    company_id: Uuid,
    product_id: Uuid,
    near: DateTime<Utc>,
) -> Result<Vec<ManualExit>, RepositoryError> {
    match exits {
        Some(exits) => {
            exits
                .find(company_id, product_id, near, COVERING_EXITS_READ)
                .await
        }
        None => Ok(Vec::new()),
    }
}

/// Locks the exit and then reads it, with the tickets it covers. The lock is the
/// first of the transaction and a statement of its own: the next one sees every
/// mark and every reversal saved before it.
pub(super) async fn hold_exit(
    conn: &mut PgConnection,
    exits: Option<&dyn ManualExits>,
    choice: &ExitChoice,
) -> Result<Option<CoveringExit>, RepositoryError> {
    let held = match choice.kind {
        CoveringExitKind::Movement => match exits {
            Some(exits) => exits
                .hold(&mut *conn, choice.company_id, choice.id)
                .await?
                .map(movement),
            None => None,
        },
        CoveringExitKind::ManualTicket => {
            sqlx::query(
                "SELECT 1 FROM weighing.tickets WHERE id = $1 AND company_id = $2 FOR UPDATE",
            )
            .bind(choice.id)
            .bind(choice.company_id)
            .execute(&mut *conn)
            .await?;
            sqlx::query_as::<_, ManualTicketExit>(concat!(
                select_manual_ticket_exits!(),
                " AND t.id = $2"
            ))
            .bind(choice.company_id)
            .bind(choice.id)
            .fetch_optional(&mut *conn)
            .await?
            .map(manual_ticket)
        }
    };
    let Some(exit) = held else {
        return Ok(None);
    };
    Ok(with_covers(conn, choice.company_id, vec![exit])
        .await?
        .pop())
}

/// Read after the ticket's row is locked, which a return at the scale locks too.
pub(super) async fn held_at_scale(
    conn: &mut PgConnection,
    ticket_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM weighing.ticket_scale_removals
                        WHERE ticket_id = $1
                          AND status IN ('open', 'reverting', 'in_review', 'excluded'))",
    )
    .bind(ticket_id)
    .fetch_one(conn)
    .await?)
}
