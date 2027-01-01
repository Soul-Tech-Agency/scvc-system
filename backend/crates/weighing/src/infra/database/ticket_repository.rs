use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{
    DomainError, Page, PageRequest, RepositoryError, UseCaseError, contention, inbox, outbox,
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::discount_alias_repository::DiscountAliasRow;
use super::do_not_post::{
    Held, covering_exits, enqueue, exits_by_ids, held_at_scale, hold_exit, hold_load,
    hold_note_with_supplies, hold_possible_duplicate, movements_near, possible_duplicates,
    recorded,
};
use super::field_changes::{changes_from_json, changes_json};
use super::manual_exits::ManualExits;
use super::manual_tickets;
use super::participant_alias_repository::ParticipantAliasRow;
use super::product_alias_repository::ProductAliasRow;
use super::scale_repository::ensure_manual;
use super::ticket_links::{links_from_json, links_json};
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{INBOX, corrupt, foreign_key_conflict, like_pattern, ticket_alerts};
use crate::application::ports::note_supplies::{NoteSupplies, TicketNote};
use crate::application::repositories::traits::ticket_repository::{
    Admission, Admit, AdmitManual, AlertBatch, ApprovalFilter, AutoReversalDigest, AwaitingScale,
    CapNotice, CoveringExit, Decide, DecideMark, DueRemoval, Duplicates, ExitChoice, HeldTicket,
    ManualChoices, ManualSlot, NearestExits, PossibleDuplicate, PresenceVerdict, REVIEW_TICKET_IDS,
    Recorded, RedoView, RedoWrite, ReversalCap, ScaleEvent, ScaleReviewSummary, StockAnswer,
    TicketAliases, TicketFilter, TicketKey, TicketRepository,
};
use crate::enterprise::entities::scale_change::{ScaleChange, ScaleChangeRecord};
use crate::enterprise::entities::scale_redo::{ScaleRedo, ScaleRedoRecord};
use crate::enterprise::entities::scale_removal::{
    ScaleRemoval, ScaleRemovalEvent, ScaleRemovalRecord,
};
use crate::enterprise::entities::ticket::{
    Discount, Participant, PresenceStep, Ticket, TicketCorrection, TicketProduct, TicketRecord,
    TicketStock,
};
use crate::enterprise::value_objects::deletion_reason::DeletionReason;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::DiscountWeight;
use crate::enterprise::value_objects::do_not_post::{CoveringExitKind, DoNotPost};
use crate::enterprise::value_objects::manual_ticket::MANUAL_GROSS_CONFIRM_FROM_KG;
use crate::enterprise::value_objects::manual_ticket::{ManualTicketData, TicketOrigin};
use crate::enterprise::value_objects::negative_balance::NegativeBalance;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::residue::{
    ResidueAnswer, TicketResidue, parse_skipped, skipped_code,
};
use crate::enterprise::value_objects::scale_review::{
    EventActor, EventActorKind, RedoMatch, RedoStatus, RemovalEventKind, RemovalOrigin,
    RemovalOutcome, ReviewReason, ScaleChangeStatus, ScaleRemovalStatus,
};
use crate::enterprise::value_objects::single_discount::SingleDiscountApproval;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::weight_check::WeightCheck;
use crate::enterprise::value_objects::weights::moment;

const MANUAL_TICKET: &str = "manual_ticket";

macro_rules! not_held_at_scale {
    () => {
        "NOT EXISTS (
           SELECT 1 FROM weighing.ticket_scale_removals r
           WHERE r.ticket_id = t.id
             AND r.status IN ('open', 'reverting', 'in_review', 'excluded'))"
    };
}

/// `ScaleChange::shows_in_review`, in SQL: the summary and the list count the same changes.
macro_rules! change_shown_in_review {
    () => {
        "(g.status = 'in_review'
          OR (g.status = 'open' AND g.detected_at < now() - interval '10 minutes'))"
    };
}

macro_rules! awaiting_month {
    () => {
        concat!(
            " FROM weighing.ticket_stock k
             JOIN weighing.tickets t ON t.id = k.ticket_id
             WHERE k.stock_status = 'rejected' AND k.stock_rejection = 'period_closed'
               AND t.deleted_at IS NULL AND ",
            not_held_at_scale!()
        )
    };
}

macro_rules! weighing_month {
    () => {
        "date_trunc('month', t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date"
    };
}

macro_rules! select_tickets {
    () => {
        "SELECT t.id, t.company_id, t.scale_id, t.external_id, t.scale_code, t.direction,
                t.tare_weight_kg, t.gross_weight_kg, t.first_weighing_at, t.second_weighing_at,
                t.tractor_plate, t.trailer_plates, t.third_party, t.sent_fingerprint,
                t.last_sent_fingerprint, t.last_presence_observed_at, t.version, t.created_at,
                t.deleted_at, t.removal_reason, t.removed_by_user_id, k.stock_status, k.stock_movement_id, k.stock_rejection,
                k.stock_rejection_title_id, k.harvest_id, k.stock_weight_grams, k.alerted_at, k.negative_balance_grams,
                k.negative_balance_harvest_id, k.repost_due, k.posted_harvest_id,
                k.posted_harvest_known, k.not_posted_at, k.not_posted_by_user_id,
                k.not_posted_reason, k.covered_by, k.covered_by_id,
                k.covered_quantity_grams, k.posted_anyway_for, k.ever_posted, k.without_harvest,
                k.residue_movement_id, k.residue_product_id, k.residue_grams, k.residue_skipped,
                t.warns_single_discount, t.warns_no_discount, t.single_discount_approved_at,
                t.single_discount_approved_by_user_id, t.single_discount_reason,
                t.warns_heavy_weight, t.weight_checked_at, t.weight_checked_by_user_id,
                t.weight_checked_kg
         FROM weighing.tickets t
         JOIN weighing.ticket_stock k ON k.ticket_id = t.id"
    };
}

/// `Ticket::discount_check_waits`, in SQL: the summary and the list count the same tickets.
/// `$products` are the ones that usually have discounts.
macro_rules! discount_check_waits {
    ($products:literal) => {
        concat!(
            "(t.direction = 'inbound'
                  AND t.single_discount_approved_at IS NULL
                  AND (t.warns_single_discount OR t.warns_no_discount)
                  AND CASE (SELECT count(*) FROM weighing.ticket_discounts d
                            WHERE d.ticket_id = t.id AND d.weight_grams > 0)
                        WHEN 1 THEN t.warns_single_discount
                        WHEN 0 THEN t.warns_no_discount AND k.stock_status <> 'skipped'
                          AND EXISTS (
                            SELECT 1 FROM weighing.ticket_products p
                            JOIN weighing.product_aliases pa ON pa.id = p.alias_id
                            WHERE p.ticket_id = t.id AND pa.product_id = ANY(",
            $products,
            "::uuid[]))
                        ELSE false END)"
        )
    };
}

macro_rules! filter_tickets {
    ($removed:literal) => {
        concat!(
            " WHERE t.company_id = $1 AND ",
            $removed,
            "
            AND ($2::uuid IS NULL OR t.scale_id = $2)
            AND ($3::timestamptz IS NULL OR t.second_weighing_at >= $3)
            AND ($4::timestamptz IS NULL OR t.second_weighing_at <= $4)
            AND ($5::text IS NULL OR t.scale_code = $5)
            AND ($6::text IS NULL OR t.direction = $6)
            AND ($7::boolean IS NULL OR t.third_party = $7)
            AND ($8::boolean IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_corrections c
                  WHERE c.ticket_id = t.id
                    AND c.source IS DISTINCT FROM 'scale_transport') = $8)
            AND ($9::text IS NULL OR k.stock_status = $9)
            AND ($10::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_products p
                  WHERE p.ticket_id = t.id AND p.alias_id = $10))
            AND ($11::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_participants tp
                  WHERE tp.ticket_id = t.id AND tp.alias_id = $11))
            AND ($12::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_products p
                  JOIN weighing.product_aliases pa ON pa.id = p.alias_id
                  WHERE p.ticket_id = t.id AND pa.product_id = $12))
            AND ($13::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_participants tp
                  JOIN weighing.participant_aliases a ON a.id = tp.alias_id
                  WHERE tp.ticket_id = t.id AND a.partner_id = $13
                    AND ($14::text IS NULL OR tp.partner_type = $14)))
            AND ($15::text IS NULL
                 OR t.scale_code ILIKE $15 ESCAPE '\\'
                 OR t.external_id ILIKE $15 ESCAPE '\\'
                 OR ($16::text IS NOT NULL AND (
                       t.tractor_plate LIKE $16
                       OR EXISTS (SELECT 1 FROM unnest(t.trailer_plates) AS plate
                                  WHERE plate LIKE $16)))
                 OR EXISTS (
                       SELECT 1 FROM weighing.ticket_participants tp
                       JOIN weighing.participant_aliases a ON a.id = tp.alias_id
                       WHERE tp.ticket_id = t.id
                         AND (tp.name ILIKE $15 ESCAPE '\\'
                              OR ($17::text IS NOT NULL AND a.normalized_name LIKE $17)))
                 OR EXISTS (
                       SELECT 1 FROM weighing.ticket_products p
                       JOIN weighing.product_aliases pa ON pa.id = p.alias_id
                       WHERE p.ticket_id = t.id
                         AND (p.name ILIKE $15 ESCAPE '\\'
                              OR ($17::text IS NOT NULL AND pa.normalized_name LIKE $17)))
                 OR (($26::text IS NOT NULL OR $27::bigint IS NOT NULL) AND EXISTS (
                       SELECT 1 FROM weighing.manual_tickets m
                       WHERE m.ticket_id = t.id
                         AND (m.source_document_key LIKE $26 OR m.number = $27)))
                 OR (cardinality($28::uuid[]) > 0 AND EXISTS (
                       SELECT 1 FROM weighing.ticket_products p
                       JOIN weighing.product_aliases pa ON pa.id = p.alias_id
                       JOIN weighing.scales s ON s.id = pa.scale_id AND s.kind = 'manual'
                       WHERE p.ticket_id = t.id AND pa.product_id = ANY($28)))
                 OR (cardinality($29::uuid[]) > 0 AND EXISTS (
                       SELECT 1 FROM weighing.ticket_participants tp
                       JOIN weighing.participant_aliases a ON a.id = tp.alias_id
                       JOIN weighing.scales s ON s.id = a.scale_id AND s.kind = 'manual'
                       WHERE tp.ticket_id = t.id AND a.partner_id = ANY($29))))
            AND ($18::boolean IS NULL OR (k.negative_balance_grams IS NOT NULL) = $18)
            AND ($19::boolean IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_scale_removals r
                  WHERE r.ticket_id = t.id AND r.returned_at IS NULL) = $19)
            AND ($20::text IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_scale_removals r
                  WHERE r.ticket_id = t.id AND r.returned_at IS NULL
                    AND (($20 = 'removal' AND r.status = 'in_review')
                         OR ($20 = 'reason_pending' AND r.reason IS NULL)))
                 OR ($20 = 'change' AND EXISTS (
                  SELECT 1 FROM weighing.ticket_scale_changes g
                  WHERE g.ticket_id = t.id AND ",
            change_shown_in_review!(),
            "))
                 OR ($20 = 'month_closed' AND k.stock_status = 'rejected'
                     AND k.stock_rejection = 'period_closed' AND NOT EXISTS (
                  SELECT 1 FROM weighing.ticket_scale_removals r
                  WHERE r.ticket_id = t.id
                    AND r.status IN ('open', 'reverting', 'in_review', 'excluded'))))
            AND ($21::boolean IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_scale_removals r
                  WHERE r.ticket_id = t.id AND r.status = 'kept') = $21)
            AND ($22::boolean IS NULL OR NOT EXISTS (
                  SELECT 1 FROM weighing.ticket_scale_removals r
                  WHERE r.ticket_id = t.id
                    AND r.status IN ('open', 'reverting', 'in_review', 'excluded')) = $22)
            AND (($2::uuid IS NULL AND $22::boolean IS NOT TRUE) OR EXISTS (
                  SELECT 1 FROM weighing.scales s WHERE s.id = t.scale_id AND s.kind = 'scale'))
            AND ($25::text IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.scales s WHERE s.id = t.scale_id AND s.kind = $25))
            AND ($30::boolean IS NULL OR (k.stock_status = 'rejected'
                  AND k.stock_rejection IS NOT DISTINCT FROM 'possible_duplicate') = $30)
            AND ($31::boolean IS NULL OR (k.not_posted_at IS NOT NULL) = $31)
            AND ($32::boolean IS NULL OR (k.stock_status = 'rejected'
                  AND k.stock_rejection IS NOT DISTINCT FROM 'period_closed') = $32)
            AND ($33::boolean IS NULL OR ",
            discount_check_waits!("$36"),
            " = $33)
            AND ($34::boolean IS NULL OR (t.warns_heavy_weight
                  AND t.gross_weight_kg >= $35
                  AND t.weight_checked_kg IS DISTINCT FROM t.gross_weight_kg
                  AND EXISTS (SELECT 1 FROM weighing.scales s
                              WHERE s.id = t.scale_id AND s.kind = 'scale')) = $34)
            AND ($37::text IS NULL OR CASE
                  WHEN k.stock_status <> 'rejected' THEN 'none'
                  WHEN k.stock_rejection = 'awaiting_approval' THEN 'waiting'
                  WHEN k.stock_rejection = 'approval_refused' THEN 'refused'
                  ELSE 'none' END = $37)
            AND ($38::boolean IS NULL OR EXISTS (
                  SELECT 1 FROM weighing.ticket_scale_removals r
                  WHERE r.ticket_id = t.id AND r.status = 'excluded') = $38)"
        )
    };
}

macro_rules! page_tickets {
    ($removed:literal) => {
        concat!(
            select_tickets!(),
            filter_tickets!($removed),
            " ORDER BY CASE WHEN $20::text = 'change' THEN (
                 SELECT g.detected_at FROM weighing.ticket_scale_changes g
                 WHERE g.ticket_id = t.id AND ",
            change_shown_in_review!(),
            ")
               WHEN $20::text IS NOT NULL THEN (
                 SELECT r.detected_at FROM weighing.ticket_scale_removals r
                 WHERE r.ticket_id = t.id AND r.returned_at IS NULL) END ASC NULLS LAST,
               CASE WHEN $20::text IS NOT NULL THEN t.id END ASC,
               t.second_weighing_at DESC, t.id DESC LIMIT $23 OFFSET $24"
        )
    };
}

macro_rules! count_tickets {
    ($removed:literal) => {
        concat!(
            "SELECT count(*) FROM weighing.tickets t
             JOIN weighing.ticket_stock k ON k.ticket_id = t.id",
            filter_tickets!($removed)
        )
    };
}

#[derive(sqlx::FromRow)]
struct TicketRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    scale_code: String,
    direction: String,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    tractor_plate: Option<String>,
    trailer_plates: Vec<String>,
    third_party: bool,
    sent_fingerprint: String,
    last_sent_fingerprint: Option<String>,
    last_presence_observed_at: Option<DateTime<Utc>>,
    version: i32,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    removal_reason: Option<String>,
    removed_by_user_id: Option<Uuid>,
    stock_status: String,
    stock_movement_id: Option<Uuid>,
    stock_rejection: Option<String>,
    stock_rejection_title_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    stock_weight_grams: Option<i64>,
    alerted_at: Option<DateTime<Utc>>,
    negative_balance_grams: Option<i64>,
    negative_balance_harvest_id: Option<Uuid>,
    repost_due: bool,
    posted_harvest_id: Option<Uuid>,
    posted_harvest_known: bool,
    not_posted_at: Option<DateTime<Utc>>,
    not_posted_by_user_id: Option<Uuid>,
    not_posted_reason: Option<String>,
    covered_by: Option<String>,
    covered_by_id: Option<Uuid>,
    covered_quantity_grams: Option<i64>,
    posted_anyway_for: Option<String>,
    ever_posted: Option<bool>,
    without_harvest: bool,
    residue_movement_id: Option<Uuid>,
    residue_product_id: Option<Uuid>,
    residue_grams: Option<i64>,
    residue_skipped: Option<String>,
    warns_single_discount: bool,
    warns_no_discount: bool,
    single_discount_approved_at: Option<DateTime<Utc>>,
    single_discount_approved_by_user_id: Option<Uuid>,
    single_discount_reason: Option<String>,
    warns_heavy_weight: bool,
    weight_checked_at: Option<DateTime<Utc>>,
    weight_checked_by_user_id: Option<Uuid>,
    weight_checked_kg: Option<i32>,
}

#[derive(sqlx::FromRow)]
struct ScaleChangeRow {
    id: Uuid,
    ticket_id: Uuid,
    event_id: Option<String>,
    fingerprint: String,
    changes: Value,
    detected_at: DateTime<Utc>,
    changed_at_scale_at: Option<DateTime<Utc>>,
    status: String,
    reasons: Vec<String>,
    automatic: bool,
    links: Value,
    links_checked_at: Option<DateTime<Utc>>,
    decision_reason: Option<String>,
    date_harvest_id: Option<Uuid>,
    date_harvest_known: bool,
    reversal_requested_at: Option<DateTime<Utc>>,
    reversed_at: Option<DateTime<Utc>>,
    applied_at: Option<DateTime<Utc>>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
    notified_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl ScaleChangeRow {
    fn into_change(self) -> Result<ScaleChange, DomainError> {
        ScaleChange::restore(ScaleChangeRecord {
            id: self.id,
            event_id: self.event_id,
            fingerprint: self.fingerprint,
            changes: changes_from_json(&self.changes)?,
            detected_at: self.detected_at,
            changed_at_scale_at: self.changed_at_scale_at,
            status: self.status.parse::<ScaleChangeStatus>()?,
            reasons: self
                .reasons
                .iter()
                .map(|reason| reason.parse::<ReviewReason>())
                .collect::<Result<_, _>>()?,
            automatic: self.automatic,
            links: links_from_json(&self.links)?,
            links_checked_at: self.links_checked_at,
            decision_reason: self.decision_reason,
            date_harvest: self.date_harvest_known.then_some(self.date_harvest_id),
            reversal_requested_at: self.reversal_requested_at,
            reversed_at: self.reversed_at,
            applied_at: self.applied_at,
            resolved_at: self.resolved_at,
            resolved_by_user_id: self.resolved_by_user_id,
            notified_at: self.notified_at,
            created_at: self.created_at,
        })
    }
}

const SELECT_CHANGES: &str = "SELECT id, ticket_id, event_id, fingerprint, changes, detected_at,
        changed_at_scale_at, status, reasons, automatic, links, date_harvest_id,
        date_harvest_known, reversal_requested_at, reversed_at, applied_at, resolved_at,
        resolved_by_user_id, notified_at, created_at, links_checked_at, decision_reason
 FROM weighing.ticket_scale_changes WHERE ticket_id = ANY($1)
 ORDER BY ticket_id, detected_at, id";

async fn write_scale_changes(
    conn: &mut PgConnection,
    ticket: &Ticket,
) -> Result<(), RepositoryError> {
    let changes = ticket.scale_changes();
    if changes.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = changes.iter().map(ScaleChange::id).collect();
    let statuses: Vec<&str> = changes
        .iter()
        .map(|change| change.status().as_str())
        .collect();
    let reasons: Vec<Value> = changes
        .iter()
        .map(|change| {
            Value::from(
                change
                    .reasons()
                    .iter()
                    .map(|reason| reason.as_str())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let fingerprints: Vec<&str> = changes.iter().map(ScaleChange::fingerprint).collect();
    let event_ids: Vec<Option<&str>> = changes.iter().map(ScaleChange::event_id).collect();
    let automatic: Vec<bool> = changes.iter().map(ScaleChange::automatic).collect();
    let links: Vec<Value> = changes
        .iter()
        .map(|change| links_json(change.links()))
        .collect();
    let reversal_requested: Vec<Option<DateTime<Utc>>> = changes
        .iter()
        .map(ScaleChange::reversal_requested_at)
        .collect();
    let reversed: Vec<Option<DateTime<Utc>>> =
        changes.iter().map(ScaleChange::reversed_at).collect();
    let applied: Vec<Option<DateTime<Utc>>> = changes.iter().map(ScaleChange::applied_at).collect();
    let resolved: Vec<Option<DateTime<Utc>>> =
        changes.iter().map(ScaleChange::resolved_at).collect();
    let resolved_by: Vec<Option<Uuid>> = changes
        .iter()
        .map(ScaleChange::resolved_by_user_id)
        .collect();
    let fields: Vec<Value> = changes
        .iter()
        .map(|change| changes_json(change.changes()))
        .collect();
    let changed_at: Vec<Option<DateTime<Utc>>> = changes
        .iter()
        .map(ScaleChange::changed_at_scale_at)
        .collect();
    let date_harvests: Vec<Option<Uuid>> = changes
        .iter()
        .map(|change| change.date_harvest().flatten())
        .collect();
    let date_known: Vec<bool> = changes
        .iter()
        .map(|change| change.date_harvest().is_some())
        .collect();
    let notified: Vec<Option<DateTime<Utc>>> =
        changes.iter().map(ScaleChange::notified_at).collect();
    let links_checked: Vec<Option<DateTime<Utc>>> =
        changes.iter().map(ScaleChange::links_checked_at).collect();
    let decision_reasons: Vec<Option<&str>> =
        changes.iter().map(ScaleChange::decision_reason).collect();
    sqlx::query(
        "UPDATE weighing.ticket_scale_changes g
         SET status = c.status, reasons = ARRAY(SELECT jsonb_array_elements_text(c.reasons)),
             fingerprint = c.fingerprint, event_id = c.event_id, automatic = c.automatic,
             links = c.links, reversal_requested_at = c.reversal_requested_at,
             reversed_at = c.reversed_at, applied_at = c.applied_at,
             resolved_at = c.resolved_at, resolved_by_user_id = c.resolved_by_user_id,
             changes = c.changes, changed_at_scale_at = c.changed_at_scale_at,
             date_harvest_id = c.date_harvest_id, date_harvest_known = c.date_harvest_known,
             notified_at = c.notified_at, links_checked_at = c.links_checked_at,
             decision_reason = c.decision_reason
         FROM UNNEST($2::uuid[], $3::text[], $4::jsonb[], $5::text[], $6::text[], $7::bool[],
                     $8::jsonb[], $9::timestamptz[], $10::timestamptz[], $11::timestamptz[],
                     $12::timestamptz[], $13::uuid[], $14::jsonb[], $15::timestamptz[],
                     $16::uuid[], $17::bool[], $18::timestamptz[], $19::timestamptz[],
                     $20::text[])
           AS c (id, status, reasons, fingerprint, event_id, automatic, links,
                 reversal_requested_at, reversed_at, applied_at, resolved_at,
                 resolved_by_user_id, changes, changed_at_scale_at, date_harvest_id,
                 date_harvest_known, notified_at, links_checked_at, decision_reason)
         WHERE g.id = c.id AND g.ticket_id = $1",
    )
    .bind(ticket.id())
    .bind(&ids)
    .bind(&statuses)
    .bind(&reasons)
    .bind(&fingerprints)
    .bind(&event_ids)
    .bind(&automatic)
    .bind(&links)
    .bind(&reversal_requested)
    .bind(&reversed)
    .bind(&applied)
    .bind(&resolved)
    .bind(&resolved_by)
    .bind(&fields)
    .bind(&changed_at)
    .bind(&date_harvests)
    .bind(&date_known)
    .bind(&notified)
    .bind(&links_checked)
    .bind(&decision_reasons)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_changes
           (id, ticket_id, status, reasons, fingerprint, event_id, automatic, links,
            reversal_requested_at, reversed_at, applied_at, resolved_at, resolved_by_user_id,
            changes, detected_at, changed_at_scale_at, date_harvest_id, date_harvest_known,
            created_at, notified_at, links_checked_at, decision_reason)
         SELECT c.id, $1, c.status, ARRAY(SELECT jsonb_array_elements_text(c.reasons)),
                c.fingerprint, c.event_id, c.automatic, c.links, c.reversal_requested_at,
                c.reversed_at, c.applied_at, c.resolved_at, c.resolved_by_user_id, c.changes,
                c.detected_at, c.changed_at_scale_at, c.date_harvest_id, c.date_harvest_known,
                c.created_at, c.notified_at, c.links_checked_at, c.decision_reason
         FROM UNNEST($2::uuid[], $3::text[], $4::jsonb[], $5::text[], $6::text[], $7::bool[],
                     $8::jsonb[], $9::timestamptz[], $10::timestamptz[], $11::timestamptz[],
                     $12::timestamptz[], $13::uuid[], $14::jsonb[], $15::timestamptz[],
                     $16::timestamptz[], $17::uuid[], $18::bool[], $19::timestamptz[],
                     $20::timestamptz[], $21::timestamptz[], $22::text[])
           AS c (id, status, reasons, fingerprint, event_id, automatic, links,
                 reversal_requested_at, reversed_at, applied_at, resolved_at,
                 resolved_by_user_id, changes, detected_at, changed_at_scale_at,
                 date_harvest_id, date_harvest_known, created_at, notified_at,
                 links_checked_at, decision_reason)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(ticket.id())
    .bind(&ids)
    .bind(&statuses)
    .bind(&reasons)
    .bind(&fingerprints)
    .bind(&event_ids)
    .bind(&automatic)
    .bind(&links)
    .bind(&reversal_requested)
    .bind(&reversed)
    .bind(&applied)
    .bind(&resolved)
    .bind(&resolved_by)
    .bind(&fields)
    .bind(
        changes
            .iter()
            .map(ScaleChange::detected_at)
            .collect::<Vec<_>>(),
    )
    .bind(&changed_at)
    .bind(&date_harvests)
    .bind(&date_known)
    .bind(
        changes
            .iter()
            .map(ScaleChange::created_at)
            .collect::<Vec<_>>(),
    )
    .bind(&notified)
    .bind(&links_checked)
    .bind(&decision_reasons)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct DiscountRow {
    ticket_id: Uuid,
    name: Option<String>,
    alias_id: Uuid,
    measured_value: Option<Decimal>,
    discount_percentage: Option<Decimal>,
    weight_grams: i64,
}

#[derive(sqlx::FromRow)]
struct CorrectionRow {
    ticket_id: Uuid,
    corrected_at: DateTime<Utc>,
    user_id: Option<Uuid>,
    reason: String,
    fields: Vec<String>,
    source: Option<String>,
    changes: Option<Value>,
    scale_change_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct ScaleRemovalRow {
    id: Uuid,
    ticket_id: Uuid,
    status: String,
    origin: String,
    outcome: String,
    reasons: Vec<String>,
    automatic: bool,
    detected_at: DateTime<Utc>,
    removed_at_scale_at: Option<DateTime<Utc>>,
    removed_by_scale_user: Option<String>,
    kept_at: Option<DateTime<Utc>>,
    kept_by_user_id: Option<Uuid>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    returned_at: Option<DateTime<Utc>>,
    reposted_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    reason_note: Option<String>,
    reason_set_at: Option<DateTime<Utc>>,
    reason_set_by_user_id: Option<Uuid>,
    links: Value,
    links_checked_at: Option<DateTime<Utc>>,
    notified_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct RemovalEventRow {
    id: Uuid,
    episode_id: Uuid,
    at: DateTime<Utc>,
    kind: String,
    actor_kind: String,
    user_id: Option<Uuid>,
    data: Option<Value>,
}

fn data_reason(
    data: Option<&Value>,
    code: &str,
    note: &str,
) -> Result<Option<DeletionReason>, DomainError> {
    let Some(code) = data.and_then(|data| data[code].as_str()) else {
        return Ok(None);
    };
    let note = data.and_then(|data| data[note].as_str());
    DeletionReason::restore(code, note).map(Some)
}

impl RemovalEventRow {
    fn into_event(self) -> Result<ScaleRemovalEvent, DomainError> {
        Ok(ScaleRemovalEvent::restore(
            self.id,
            self.at,
            self.kind.parse::<RemovalEventKind>()?,
            EventActor {
                kind: self.actor_kind.parse::<EventActorKind>()?,
                user_id: self.user_id,
            },
            data_reason(self.data.as_ref(), "reason", "reason_note")?,
            data_reason(self.data.as_ref(), "before_reason", "before_note")?,
        ))
    }
}

fn event_data(event: &ScaleRemovalEvent) -> Option<Value> {
    event.reason().map(|reason| {
        serde_json::json!({
            "reason": reason.code().as_str(),
            "reason_note": reason.note(),
            "before_reason": event.before_reason().map(|before| before.code().as_str()),
            "before_note": event.before_reason().and_then(DeletionReason::note),
        })
    })
}

impl ScaleRemovalRow {
    fn into_removal(self, events: Vec<ScaleRemovalEvent>) -> Result<ScaleRemoval, DomainError> {
        ScaleRemoval::restore(ScaleRemovalRecord {
            id: self.id,
            status: self.status.parse::<ScaleRemovalStatus>()?,
            origin: self.origin.parse::<RemovalOrigin>()?,
            outcome: self.outcome.parse::<RemovalOutcome>()?,
            reasons: self
                .reasons
                .iter()
                .map(|reason| reason.parse::<ReviewReason>())
                .collect::<Result<_, _>>()?,
            automatic: self.automatic,
            detected_at: self.detected_at,
            removed_at_scale_at: self.removed_at_scale_at,
            removed_by_scale_user: self.removed_by_scale_user,
            kept_at: self.kept_at,
            kept_by_user_id: self.kept_by_user_id,
            resolved_at: self.resolved_at,
            resolved_by_user_id: self.resolved_by_user_id,
            reversed_at: self.reversed_at,
            returned_at: self.returned_at,
            reposted_at: self.reposted_at,
            reason: self
                .reason
                .as_deref()
                .map(|code| DeletionReason::restore(code, self.reason_note.as_deref()))
                .transpose()?,
            reason_set_at: self.reason_set_at,
            reason_set_by_user_id: self.reason_set_by_user_id,
            links: links_from_json(&self.links)?,
            links_checked_at: self.links_checked_at,
            notified_at: self.notified_at,
            events,
            created_at: self.created_at,
        })
    }
}

#[derive(Default)]
struct Children {
    scale_removals: HashMap<Uuid, Vec<ScaleRemoval>>,
    scale_changes: HashMap<Uuid, Vec<ScaleChange>>,
    products: HashMap<Uuid, TicketProduct>,
    participants: HashMap<Uuid, Vec<Participant>>,
    discounts: HashMap<Uuid, Vec<Discount>>,
    corrections: HashMap<Uuid, Vec<TicketCorrection>>,
    manual: HashMap<Uuid, ManualTicketData>,
}

impl TicketRow {
    fn into_ticket(self, children: &mut Children) -> Result<Ticket, RepositoryError> {
        let plate = |field: &'static str, text: &str| -> Result<Plate, RepositoryError> {
            Plate::parse(field, text).map_err(corrupt)?.ok_or_else(|| {
                corrupt(DomainError::Invalid {
                    field,
                    message: "Placa vazia.".to_string(),
                })
            })
        };
        let mark = match (
            self.not_posted_at,
            self.not_posted_by_user_id,
            self.not_posted_reason,
            self.covered_by,
            self.covered_by_id,
        ) {
            (Some(at), Some(user_id), Some(reason), Some(covered_by), Some(covered_by_id)) => {
                Some(DoNotPost {
                    at,
                    user_id,
                    reason,
                    covered_by: covered_by.parse::<CoveringExitKind>().map_err(corrupt)?,
                    covered_by_id,
                    covered_quantity_grams: self.covered_quantity_grams,
                })
            }
            _ => None,
        };
        let residue = match (
            self.residue_movement_id,
            self.residue_product_id,
            self.residue_grams,
        ) {
            (Some(movement_id), Some(product_id), Some(grams)) => Some(ResidueAnswer::Recorded(
                TicketResidue::new(movement_id, product_id, grams).map_err(corrupt)?,
            )),
            _ => self
                .residue_skipped
                .as_deref()
                .map(parse_skipped)
                .transpose()
                .map_err(corrupt)?
                .map(ResidueAnswer::Skipped),
        };
        Ticket::restore(TicketRecord {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            external_id: self.external_id,
            scale_code: self.scale_code,
            direction: self.direction.parse::<Direction>().map_err(corrupt)?,
            tare_weight_kg: self.tare_weight_kg,
            gross_weight_kg: self.gross_weight_kg,
            first_weighing_at: self.first_weighing_at,
            second_weighing_at: self.second_weighing_at,
            tractor_plate: self
                .tractor_plate
                .as_deref()
                .map(|text| plate("tractor_plate", text))
                .transpose()?,
            trailer_plates: self
                .trailer_plates
                .iter()
                .map(|text| plate("trailer_plates", text))
                .collect::<Result<_, _>>()?,
            product: children.products.remove(&self.id),
            participants: children.participants.remove(&self.id).unwrap_or_default(),
            discounts: children.discounts.remove(&self.id).unwrap_or_default(),
            third_party: self.third_party,
            sent_fingerprint: self.sent_fingerprint,
            last_sent_fingerprint: self.last_sent_fingerprint,
            origin: children
                .manual
                .remove(&self.id)
                .map_or(TicketOrigin::Scale, |manual| {
                    TicketOrigin::Manual(Box::new(manual))
                }),
            corrections: children.corrections.remove(&self.id).unwrap_or_default(),
            stock: TicketStock::restore(
                self.stock_status.parse::<StockStatus>().map_err(corrupt)?,
                self.stock_movement_id,
                self.stock_rejection,
                self.harvest_id,
                self.stock_weight_grams,
                self.alerted_at,
            )
            .and_then(|stock| {
                stock.with_negative_balance(
                    self.negative_balance_grams
                        .map(|grams| NegativeBalance::new(self.negative_balance_harvest_id, grams))
                        .transpose()?,
                )
            })
            .map_err(corrupt)?
            .with_repost_due(self.repost_due)
            .with_posted_harvest(self.posted_harvest_known.then_some(self.posted_harvest_id))
            .with_do_not_post(mark)
            .with_posted_anyway_for(self.posted_anyway_for)
            .with_ever_posted(self.ever_posted)
            .with_rejection_title(self.stock_rejection_title_id)
            .with_without_harvest(self.without_harvest)
            .with_residue(residue),
            scale_removals: children.scale_removals.remove(&self.id).unwrap_or_default(),
            scale_changes: children.scale_changes.remove(&self.id).unwrap_or_default(),
            last_presence_observed_at: self.last_presence_observed_at,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            removal_reason: self.removal_reason,
            removed_by_user_id: self.removed_by_user_id,
            warns_single_discount: self.warns_single_discount,
            warns_no_discount: self.warns_no_discount,
            single_discount_approval: match (
                self.single_discount_approved_at,
                self.single_discount_approved_by_user_id,
                self.single_discount_reason,
            ) {
                (Some(at), Some(user_id), Some(reason)) => Some(SingleDiscountApproval {
                    at,
                    user_id,
                    reason,
                }),
                _ => None,
            },
            warns_heavy_weight: self.warns_heavy_weight,
            weight_check: match (
                self.weight_checked_at,
                self.weight_checked_by_user_id,
                self.weight_checked_kg,
            ) {
                (Some(at), Some(user_id), Some(gross_weight_kg)) => Some(WeightCheck {
                    at,
                    user_id,
                    gross_weight_kg,
                }),
                _ => None,
            },
            version: self.version,
        })
        .map_err(corrupt)
    }
}

async fn hydrate(
    conn: &mut PgConnection,
    company_id: Uuid,
    rows: Vec<TicketRow>,
) -> Result<Vec<Ticket>, RepositoryError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut children = Children {
        manual: manual_tickets::load_manual(conn, company_id, &ids).await?,
        ..Children::default()
    };

    let products: Vec<(Uuid, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT ticket_id, name, alias_id FROM weighing.ticket_products WHERE ticket_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    for (ticket_id, name, alias_id) in products {
        children.products.insert(
            ticket_id,
            TicketProduct::new(name.as_deref(), alias_id).map_err(corrupt)?,
        );
    }

    let participants: Vec<(Uuid, String, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT ticket_id, partner_type, name, alias_id FROM weighing.ticket_participants
         WHERE ticket_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    for (ticket_id, partner_type, name, alias_id) in participants {
        let partner_type = partner_type.parse::<PartnerType>().map_err(corrupt)?;
        children
            .participants
            .entry(ticket_id)
            .or_default()
            .push(Participant::new(partner_type, name.as_deref(), alias_id).map_err(corrupt)?);
    }

    let discounts: Vec<DiscountRow> = sqlx::query_as(
        "SELECT ticket_id, name, alias_id, measured_value, discount_percentage, weight_grams
         FROM weighing.ticket_discounts WHERE ticket_id = ANY($1)
         ORDER BY ticket_id, position",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    for row in discounts {
        children.discounts.entry(row.ticket_id).or_default().push(
            Discount::new(
                row.name.as_deref(),
                row.alias_id,
                row.measured_value,
                row.discount_percentage,
                DiscountWeight::from_grams(row.weight_grams).map_err(corrupt)?,
            )
            .map_err(corrupt)?,
        );
    }

    let corrections: Vec<CorrectionRow> = sqlx::query_as(
        "SELECT ticket_id, corrected_at, user_id, reason, fields, source, changes,
                scale_change_id
         FROM weighing.ticket_corrections WHERE ticket_id = ANY($1)
         ORDER BY ticket_id, corrected_at",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    for row in corrections {
        let changes = row
            .changes
            .as_ref()
            .map(changes_from_json)
            .transpose()
            .map_err(corrupt)?;
        children.corrections.entry(row.ticket_id).or_default().push(
            TicketCorrection::restore(row.corrected_at, row.user_id, &row.reason, row.fields)
                .and_then(|correction| {
                    correction.with_history(row.source.as_deref(), changes, row.scale_change_id)
                })
                .map_err(corrupt)?,
        );
    }

    let changes: Vec<ScaleChangeRow> = sqlx::query_as(SELECT_CHANGES)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
    for row in changes {
        let ticket_id = row.ticket_id;
        children
            .scale_changes
            .entry(ticket_id)
            .or_default()
            .push(row.into_change().map_err(corrupt)?);
    }

    let removals: Vec<ScaleRemovalRow> = sqlx::query_as(
        "SELECT id, ticket_id, status, origin, outcome, reasons, automatic, detected_at,
                removed_at_scale_at, removed_by_scale_user, kept_at, kept_by_user_id, resolved_at,
                resolved_by_user_id, reversed_at, returned_at, reposted_at, reason, reason_note,
                reason_set_at, reason_set_by_user_id, links, links_checked_at, notified_at,
                created_at
         FROM weighing.ticket_scale_removals WHERE ticket_id = ANY($1)
         ORDER BY ticket_id, detected_at",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let episode_ids: Vec<Uuid> = removals.iter().map(|row| row.id).collect();
    let mut events: HashMap<Uuid, Vec<ScaleRemovalEvent>> = HashMap::new();
    if !episode_ids.is_empty() {
        let rows: Vec<RemovalEventRow> = sqlx::query_as(
            "SELECT id, episode_id, at, kind, actor_kind, user_id, data
             FROM weighing.ticket_scale_removal_events WHERE episode_id = ANY($1)
             ORDER BY episode_id, at, id",
        )
        .bind(&episode_ids)
        .fetch_all(&mut *conn)
        .await?;
        for row in rows {
            events
                .entry(row.episode_id)
                .or_default()
                .push(row.into_event().map_err(corrupt)?);
        }
    }
    for row in removals {
        let history = events.remove(&row.id).unwrap_or_default();
        children
            .scale_removals
            .entry(row.ticket_id)
            .or_default()
            .push(row.into_removal(history).map_err(corrupt)?);
    }

    rows.into_iter()
        .map(|row| row.into_ticket(&mut children))
        .collect()
}

const PRESENCE_ATTEMPTS: usize = 3;
const REMOVALS_UNIQUE_KEYS: [&str; 2] = [
    "ticket_scale_removals_open_key",
    "ticket_scale_removals_detected_key",
];

fn removals_conflict() -> RepositoryError {
    RepositoryError::Conflict("weighing.ticket_scale_removals".to_string())
}

async fn mark_presence(
    conn: &mut PgConnection,
    ticket: &Ticket,
    mark: DateTime<Utc>,
    opens: bool,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE weighing.tickets
         SET last_presence_observed_at = $3,
             version = version + CASE WHEN $4 THEN 1 ELSE 0 END
         WHERE id = $1 AND company_id = $2
           AND (last_presence_observed_at IS NULL OR last_presence_observed_at < $3)",
    )
    .bind(ticket.id())
    .bind(ticket.company_id())
    .bind(mark)
    .bind(opens)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(RepositoryError::Conflict("weighing.tickets".to_string()));
    }
    sqlx::query(
        "UPDATE weighing.scales SET presence_first_accepted_at = $3
         WHERE id = $1 AND company_id = $2 AND presence_first_accepted_at IS NULL",
    )
    .bind(ticket.scale_id())
    .bind(ticket.company_id())
    .bind(moment(Utc::now()))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn reason_codes(removal: &ScaleRemoval) -> Vec<&'static str> {
    removal.reasons().iter().map(ReviewReason::as_str).collect()
}

async fn insert_removal(
    conn: &mut PgConnection,
    ticket_id: Uuid,
    removal: &ScaleRemoval,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, origin, outcome, reasons, automatic, detected_at,
            removed_at_scale_at, removed_by_scale_user, created_at, notified_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(removal.id())
    .bind(ticket_id)
    .bind(removal.status().as_str())
    .bind(removal.origin().as_str())
    .bind(removal.outcome().as_str())
    .bind(reason_codes(removal))
    .bind(removal.automatic())
    .bind(removal.detected_at())
    .bind(removal.removed_at_scale_at())
    .bind(removal.removed_by_scale_user())
    .bind(removal.created_at())
    .bind(removal.notified_at())
    .execute(&mut *conn)
    .await?;
    write_removal_events(conn, removal).await
}

async fn write_removal_events(
    conn: &mut PgConnection,
    removal: &ScaleRemoval,
) -> Result<(), RepositoryError> {
    let events = removal.events();
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removal_events
           (id, episode_id, at, kind, actor_kind, user_id, data)
         SELECT e.id, $1, e.at, e.kind, e.actor_kind, e.user_id, e.data
         FROM UNNEST($2::uuid[], $3::timestamptz[], $4::text[], $5::text[], $6::uuid[],
                     $7::jsonb[]) AS e (id, at, kind, actor_kind, user_id, data)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(removal.id())
    .bind(events.iter().map(ScaleRemovalEvent::id).collect::<Vec<_>>())
    .bind(events.iter().map(ScaleRemovalEvent::at).collect::<Vec<_>>())
    .bind(
        events
            .iter()
            .map(|event| event.kind().as_str())
            .collect::<Vec<_>>(),
    )
    .bind(
        events
            .iter()
            .map(|event| event.actor().kind.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(
        events
            .iter()
            .map(|event| event.actor().user_id)
            .collect::<Vec<_>>(),
    )
    .bind(events.iter().map(event_data).collect::<Vec<_>>())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn write_removal(
    conn: &mut PgConnection,
    ticket_id: Uuid,
    removal: &ScaleRemoval,
    was_returned: bool,
) -> Result<(), RepositoryError> {
    let written = sqlx::query(
        "UPDATE weighing.ticket_scale_removals
         SET status = $3, reasons = $4, kept_at = $5, kept_by_user_id = $6, resolved_at = $7,
             resolved_by_user_id = $8, returned_at = $9, reason = $10, reason_note = $11,
             reason_set_at = $12, reason_set_by_user_id = $13, outcome = $14,
             reversed_at = $15, reposted_at = $16, automatic = $17, links = $18,
             links_checked_at = $19, notified_at = $20
         WHERE id = $1 AND ticket_id = $2
           AND CASE WHEN $21 THEN status = 'returned' AND reposted_at IS NULL
                    ELSE returned_at IS NULL END",
    )
    .bind(removal.id())
    .bind(ticket_id)
    .bind(removal.status().as_str())
    .bind(reason_codes(removal))
    .bind(removal.kept_at())
    .bind(removal.kept_by_user_id())
    .bind(removal.resolved_at())
    .bind(removal.resolved_by_user_id())
    .bind(removal.returned_at())
    .bind(removal.reason().map(|reason| reason.code().as_str()))
    .bind(removal.reason().and_then(DeletionReason::note))
    .bind(removal.reason_set_at())
    .bind(removal.reason_set_by_user_id())
    .bind(removal.outcome().as_str())
    .bind(removal.reversed_at())
    .bind(removal.reposted_at())
    .bind(removal.automatic())
    .bind(links_json(removal.links()))
    .bind(removal.links_checked_at())
    .bind(removal.notified_at())
    .bind(was_returned)
    .execute(&mut *conn)
    .await?;
    if written.rows_affected() != 1 {
        return Err(removals_conflict());
    }
    write_removal_events(conn, removal).await
}

#[derive(sqlx::FromRow)]
struct RedoViewRow {
    id: Uuid,
    old_ticket_id: Uuid,
    new_ticket_id: Uuid,
    status: String,
    matched_on: Vec<String>,
    suggested_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
    other_scale_code: String,
    difference_grams: i64,
    viewer_id: Uuid,
    other_removed_at: Option<DateTime<Utc>>,
}

async fn redo_views(
    pool: &PgPool,
    company_id: Uuid,
    ticket_ids: &[Uuid],
    with_rejected: bool,
) -> Result<Vec<RedoView>, RepositoryError> {
    let rows: Vec<RedoViewRow> = sqlx::query_as(
        "SELECT d.id, d.old_ticket_id, d.new_ticket_id, d.status, d.matched_on,
                d.suggested_at, d.resolved_at, d.resolved_by_user_id,
                CASE WHEN d.old_ticket_id = v.id THEN n.scale_code ELSE o.scale_code END
                  AS other_scale_code,
                ((n.gross_weight_kg - n.tare_weight_kg)::bigint * 1000 - n.discount_weight_grams)
                - ((o.gross_weight_kg - o.tare_weight_kg)::bigint * 1000 - o.discount_weight_grams)
                  AS difference_grams,
                v.id AS viewer_id,
                CASE WHEN d.new_ticket_id = v.id THEN (
                  SELECT COALESCE(r.removed_at_scale_at, r.detected_at)
                  FROM weighing.ticket_scale_removals r
                  WHERE r.ticket_id = d.old_ticket_id
                  ORDER BY r.detected_at DESC LIMIT 1) END AS other_removed_at
         FROM UNNEST($2::uuid[]) AS v (id)
         JOIN weighing.ticket_scale_redos d
           ON d.old_ticket_id = v.id OR d.new_ticket_id = v.id
         JOIN weighing.tickets o ON o.id = d.old_ticket_id
         JOIN weighing.tickets n ON n.id = d.new_ticket_id
         WHERE o.company_id = $1 AND n.company_id = $1
           AND ($3 OR d.status <> 'rejected')
         ORDER BY v.id, d.suggested_at, d.id",
    )
    .bind(company_id)
    .bind(ticket_ids)
    .bind(with_rejected)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            let other_scale_code = row.other_scale_code.clone();
            let difference_grams = row.difference_grams;
            let ticket_id = row.viewer_id;
            let other_removed_at = row.other_removed_at;
            Ok(RedoView {
                ticket_id,
                redo: row.into_redo().map_err(corrupt)?,
                other_scale_code,
                difference_grams,
                other_removed_at,
            })
        })
        .collect()
}

impl RedoViewRow {
    fn into_redo(self) -> Result<ScaleRedo, DomainError> {
        ScaleRedo::restore(ScaleRedoRecord {
            id: self.id,
            old_ticket_id: self.old_ticket_id,
            new_ticket_id: self.new_ticket_id,
            status: self.status.parse::<RedoStatus>()?,
            matched_on: self
                .matched_on
                .iter()
                .map(|matched| matched.parse::<RedoMatch>())
                .collect::<Result<_, _>>()?,
            suggested_at: self.suggested_at,
            resolved_at: self.resolved_at,
            resolved_by_user_id: self.resolved_by_user_id,
        })
    }
}

async fn write_redo(
    conn: &mut PgConnection,
    company_id: Uuid,
    write: &RedoWrite,
) -> Result<(), RepositoryError> {
    let redo = &write.redo;
    let matched_on: Vec<&str> = redo.matched_on().iter().map(RedoMatch::as_str).collect();
    let written = match write.read_as {
        None => {
            sqlx::query(
                "INSERT INTO weighing.ticket_scale_redos
                   (id, old_ticket_id, new_ticket_id, status, matched_on, suggested_at,
                    resolved_at, resolved_by_user_id)
                 SELECT $1, $2, $3, $4, $5, $6, $7, $8
                 WHERE EXISTS (SELECT 1 FROM weighing.tickets WHERE id = $2 AND company_id = $9)
                   AND EXISTS (SELECT 1 FROM weighing.tickets WHERE id = $3 AND company_id = $9)",
            )
            .bind(redo.id())
            .bind(redo.old_ticket_id())
            .bind(redo.new_ticket_id())
            .bind(redo.status().as_str())
            .bind(&matched_on)
            .bind(redo.suggested_at())
            .bind(redo.resolved_at())
            .bind(redo.resolved_by_user_id())
            .bind(company_id)
            .execute(&mut *conn)
            .await
        }
        Some(read_as) => {
            sqlx::query(
                "UPDATE weighing.ticket_scale_redos d
                 SET status = $3, resolved_at = $4, resolved_by_user_id = $5
                 FROM weighing.tickets o
                 WHERE d.id = $1 AND o.id = d.old_ticket_id AND o.company_id = $2
                   AND d.status = $6",
            )
            .bind(redo.id())
            .bind(company_id)
            .bind(redo.status().as_str())
            .bind(redo.resolved_at())
            .bind(redo.resolved_by_user_id())
            .bind(read_as.as_str())
            .execute(&mut *conn)
            .await
        }
    }
    .map_err(redo_conflict)?;
    if written.rows_affected() != 1 {
        return Err(RepositoryError::Conflict(
            "weighing.ticket_scale_redos".to_string(),
        ));
    }
    Ok(())
}

fn redo_conflict(error: sqlx::Error) -> RepositoryError {
    let unique = error
        .as_database_error()
        .filter(|database| database.is_unique_violation())
        .and_then(|database| database.constraint())
        .map(str::to_string);
    match unique {
        Some(constraint) => RepositoryError::Conflict(constraint),
        None => error.into(),
    }
}

pub(super) async fn check_cap(
    conn: &mut PgConnection,
    company_id: Uuid,
    cap: ReversalCap,
    saving: Option<Uuid>,
) -> Result<(), RepositoryError> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM weighing.scales
         WHERE id = $1 AND company_id = $2 AND kind = 'scale' FOR UPDATE",
    )
    .bind(cap.scale_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    let used: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM weighing.ticket_scale_removal_events e
                 JOIN weighing.ticket_scale_removals r ON r.id = e.episode_id
                 JOIN weighing.tickets t ON t.id = r.ticket_id
                 WHERE t.company_id = $2 AND t.scale_id = $1
                   AND e.kind = 'reversal_requested' AND e.actor_kind = 'system'
                   AND e.at > $3 - interval '24 hours')
              + (SELECT count(*) FROM weighing.ticket_scale_changes g
                 JOIN weighing.tickets t ON t.id = g.ticket_id
                 WHERE t.company_id = $2 AND t.scale_id = $1 AND g.automatic
                   AND g.reversal_requested_at > $3 - interval '24 hours'
                   AND g.id IS DISTINCT FROM $4)",
    )
    .bind(cap.scale_id)
    .bind(company_id)
    .bind(cap.at)
    .bind(saving)
    .fetch_one(&mut *conn)
    .await?;
    if locked.is_none() || used >= cap.limit {
        return Err(RepositoryError::Conflict("weighing.scales".to_string()));
    }
    Ok(())
}

async fn notice_cap(
    conn: &mut PgConnection,
    company_id: Uuid,
    notice: CapNotice,
) -> Result<(), RepositoryError> {
    let noticed = sqlx::query(
        "UPDATE weighing.scales SET auto_cap_notified_at = $3
         WHERE id = $1 AND company_id = $2 AND kind = 'scale'
           AND (auto_cap_notified_at IS NULL
                OR auto_cap_notified_at <= $3 - interval '24 hours')",
    )
    .bind(notice.scale_id)
    .bind(company_id)
    .bind(notice.at)
    .execute(&mut *conn)
    .await?;
    if noticed.rows_affected() != 1 {
        return Err(RepositoryError::Conflict("weighing.scales".to_string()));
    }
    Ok(())
}

const DEADLOCK_DETECTED: &str = "40P01";

fn is_removal_key(constraint: &str) -> bool {
    REMOVALS_UNIQUE_KEYS.contains(&constraint)
}

/// Also a deadlock: the report locks the ticket's row before the load's lock,
/// the others the load first (`hold_load`).
fn is_removal_race(error: &UseCaseError) -> bool {
    match error {
        UseCaseError::Repository(RepositoryError::Conflict(name)) => is_removal_key(name),
        UseCaseError::Repository(RepositoryError::Unexpected(source)) => source
            .downcast_ref::<sqlx::Error>()
            .and_then(sqlx::Error::as_database_error)
            .is_some_and(|database| {
                database.code().as_deref() == Some(DEADLOCK_DETECTED)
                    || (database.is_unique_violation()
                        && database.constraint().is_some_and(is_removal_key))
            }),
        _ => false,
    }
}

async fn write_children(conn: &mut PgConnection, ticket: &Ticket) -> Result<(), RepositoryError> {
    sqlx::query(
        "WITH products AS (DELETE FROM weighing.ticket_products WHERE ticket_id = $1),
              participants AS (DELETE FROM weighing.ticket_participants WHERE ticket_id = $1)
         DELETE FROM weighing.ticket_discounts WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .execute(&mut *conn)
    .await?;

    if let Some(product) = ticket.product() {
        sqlx::query(
            "INSERT INTO weighing.ticket_products (ticket_id, name, alias_id) VALUES ($1, $2, $3)",
        )
        .bind(ticket.id())
        .bind(product.name())
        .bind(product.alias_id())
        .execute(&mut *conn)
        .await?;
    }

    let participants = ticket.participants();
    if !participants.is_empty() {
        sqlx::query(
            "INSERT INTO weighing.ticket_participants (ticket_id, partner_type, name, alias_id)
             SELECT $1, p.partner_type, p.name, p.alias_id
             FROM UNNEST($2::text[], $3::text[], $4::uuid[]) AS p (partner_type, name, alias_id)",
        )
        .bind(ticket.id())
        .bind(
            participants
                .iter()
                .map(|participant| participant.partner_type().as_str())
                .collect::<Vec<_>>(),
        )
        .bind(
            participants
                .iter()
                .map(Participant::name)
                .collect::<Vec<_>>(),
        )
        .bind(
            participants
                .iter()
                .map(Participant::alias_id)
                .collect::<Vec<_>>(),
        )
        .execute(&mut *conn)
        .await?;
    }

    let discounts = ticket.discounts();
    if !discounts.is_empty() {
        let positions: Vec<i16> = (0..discounts.len())
            .map(|position| i16::try_from(position).unwrap_or(i16::MAX))
            .collect();
        sqlx::query(
            "INSERT INTO weighing.ticket_discounts
               (ticket_id, alias_id, position, name, measured_value, discount_percentage,
                weight_grams)
             SELECT $1, d.alias_id, d.position, d.name, d.measured_value, d.discount_percentage,
                    d.weight_grams
             FROM UNNEST($2::uuid[], $3::int2[], $4::text[], $5::numeric[], $6::numeric[],
                         $7::int8[])
               AS d (alias_id, position, name, measured_value, discount_percentage, weight_grams)",
        )
        .bind(ticket.id())
        .bind(discounts.iter().map(Discount::alias_id).collect::<Vec<_>>())
        .bind(positions)
        .bind(discounts.iter().map(Discount::name).collect::<Vec<_>>())
        .bind(
            discounts
                .iter()
                .map(Discount::measured_value)
                .collect::<Vec<_>>(),
        )
        .bind(
            discounts
                .iter()
                .map(Discount::discount_percentage)
                .collect::<Vec<_>>(),
        )
        .bind(
            discounts
                .iter()
                .map(Discount::weight_grams)
                .collect::<Vec<_>>(),
        )
        .execute(&mut *conn)
        .await?;
    }

    let corrections = ticket.corrections();
    if !corrections.is_empty() {
        sqlx::query(
            "INSERT INTO weighing.ticket_corrections
               (ticket_id, corrected_at, user_id, reason, fields, source, changes,
                scale_change_id)
             SELECT $1, c.corrected_at, c.user_id, c.reason,
                    ARRAY(SELECT jsonb_array_elements_text(c.fields)), c.source, c.changes,
                    c.scale_change_id
             FROM UNNEST($2::timestamptz[], $3::uuid[], $4::text[], $5::jsonb[], $6::text[],
                         $7::jsonb[], $8::uuid[])
               AS c (corrected_at, user_id, reason, fields, source, changes, scale_change_id)
             ON CONFLICT (ticket_id, corrected_at) DO NOTHING",
        )
        .bind(ticket.id())
        .bind(
            corrections
                .iter()
                .map(TicketCorrection::corrected_at)
                .collect::<Vec<_>>(),
        )
        .bind(
            corrections
                .iter()
                .map(TicketCorrection::user_id)
                .collect::<Vec<_>>(),
        )
        .bind(
            corrections
                .iter()
                .map(TicketCorrection::reason)
                .collect::<Vec<_>>(),
        )
        .bind(
            corrections
                .iter()
                .map(|correction| Value::from(correction.fields().to_vec()))
                .collect::<Vec<_>>(),
        )
        .bind(
            corrections
                .iter()
                .map(|correction| correction.source().as_str())
                .collect::<Vec<_>>(),
        )
        .bind(
            corrections
                .iter()
                .map(|correction| correction.changes().map(changes_json))
                .collect::<Vec<_>>(),
        )
        .bind(
            corrections
                .iter()
                .map(TicketCorrection::scale_change_id)
                .collect::<Vec<_>>(),
        )
        .execute(&mut *conn)
        .await?;
    }
    write_scale_changes(conn, ticket).await
}

/// Whether this save compares the ticket with the others of its load (#150).
fn compares_load(ticket: &Ticket) -> bool {
    ticket.stock().status() == StockStatus::Requested || ticket.stock().do_not_post()
}

async fn insert_ticket(
    conn: &mut PgConnection,
    ticket: &Ticket,
) -> Result<Option<Held>, RepositoryError> {
    let compared = compares_load(ticket);
    if compared {
        hold_load(conn, ticket).await?;
    }
    sqlx::query(
        "INSERT INTO weighing.tickets
           (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
            gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
            tractor_plate, trailer_plates, third_party, sent_fingerprint, version, created_at,
            deleted_at, warns_single_discount, warns_heavy_weight, warns_no_discount)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18,
                 $19, $20, $21)",
    )
    .bind(ticket.id())
    .bind(ticket.company_id())
    .bind(ticket.scale_id())
    .bind(ticket.external_id())
    .bind(ticket.scale_code())
    .bind(ticket.direction().as_str())
    .bind(ticket.tare_weight_kg())
    .bind(ticket.gross_weight_kg())
    .bind(ticket.discount_weight_grams())
    .bind(ticket.first_weighing_at())
    .bind(ticket.second_weighing_at())
    .bind(ticket.tractor_plate().map(Plate::as_str))
    .bind(plates(ticket))
    .bind(ticket.third_party())
    .bind(ticket.sent_fingerprint())
    .bind(ticket.version())
    .bind(ticket.created_at())
    .bind(ticket.deleted_at())
    .bind(ticket.warns_single_discount())
    .bind(ticket.warns_heavy_weight())
    .bind(ticket.warns_no_discount())
    .execute(&mut *conn)
    .await?;
    let stock = ticket.stock();
    sqlx::query(
        "INSERT INTO weighing.ticket_stock
           (ticket_id, stock_status, stock_movement_id, stock_rejection, harvest_id,
            stock_weight_grams, alerted_at, negative_balance_grams, negative_balance_harvest_id,
            repost_due, ever_posted)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(ticket.id())
    .bind(stock.status().as_str())
    .bind(stock.movement_id())
    .bind(stock.rejection())
    .bind(stock.harvest_id())
    .bind(stock.weight_grams())
    .bind(stock.alerted_at())
    .bind(stock.negative_balance().map(|balance| balance.grams()))
    .bind(
        stock
            .negative_balance()
            .and_then(|balance| balance.harvest_id()),
    )
    .bind(stock.repost_due())
    .bind(stock.ever_posted())
    .execute(&mut *conn)
    .await?;
    write_children(conn, ticket).await?;
    if compared {
        return hold_possible_duplicate(conn, ticket).await;
    }
    Ok(None)
}

/// The code of a ticket not removed that the exit covers; `covered_by` says
/// whether `id` is a `manual_ticket` or a `movement` of inventory.
pub(super) async fn covered_ticket(
    conn: &mut PgConnection,
    company_id: Uuid,
    covered_by: &str,
    id: Uuid,
) -> Result<Option<(Uuid, String)>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.scale_code
         FROM weighing.ticket_stock k
         JOIN weighing.tickets t ON t.id = k.ticket_id
         WHERE k.covered_by_id = $2 AND k.covered_by = $3
           AND t.company_id = $1 AND t.deleted_at IS NULL
         ORDER BY t.created_at, t.id
         LIMIT 1",
    )
    .bind(company_id)
    .bind(id)
    .bind(covered_by)
    .fetch_optional(conn)
    .await?)
}

/// A manual ticket that covers a marked one is refused, read under the lock of
/// its row, which marking takes too. Every ticket sent to the stock again passes here.
async fn update_ticket(
    conn: &mut PgConnection,
    ticket: &Ticket,
    supplies: Option<&dyn NoteSupplies>,
) -> Result<Option<Held>, RepositoryError> {
    if compares_load(ticket) {
        hold_load(conn, ticket).await?;
    }
    let approval = ticket.single_discount_approval();
    let weight_check = ticket.saved_weight_check();
    let updated = sqlx::query(
        "UPDATE weighing.tickets
         SET scale_code = $3, direction = $4, tare_weight_kg = $5, gross_weight_kg = $6,
             discount_weight_grams = $7, first_weighing_at = $8, second_weighing_at = $9,
             tractor_plate = $10, trailer_plates = $11, third_party = $12, deleted_at = $13,
             last_sent_fingerprint = $15, removal_reason = $16, removed_by_user_id = $17,
             single_discount_approved_at = $18, single_discount_approved_by_user_id = $19,
             single_discount_reason = $20, warns_heavy_weight = $21, weight_checked_at = $22,
             weight_checked_by_user_id = $23, weight_checked_kg = $24,
             version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $14",
    )
    .bind(ticket.id())
    .bind(ticket.company_id())
    .bind(ticket.scale_code())
    .bind(ticket.direction().as_str())
    .bind(ticket.tare_weight_kg())
    .bind(ticket.gross_weight_kg())
    .bind(ticket.discount_weight_grams())
    .bind(ticket.first_weighing_at())
    .bind(ticket.second_weighing_at())
    .bind(ticket.tractor_plate().map(Plate::as_str))
    .bind(plates(ticket))
    .bind(ticket.third_party())
    .bind(ticket.deleted_at())
    .bind(ticket.version())
    .bind(ticket.last_sent_fingerprint())
    .bind(ticket.removal_reason())
    .bind(ticket.removed_by_user_id())
    .bind(approval.map(|approval| approval.at))
    .bind(approval.map(|approval| approval.user_id))
    .bind(approval.map(|approval| approval.reason.as_str()))
    .bind(ticket.warns_heavy_weight())
    .bind(weight_check.map(|check| check.at))
    .bind(weight_check.map(|check| check.user_id))
    .bind(weight_check.map(|check| check.gross_weight_kg))
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(RepositoryError::Conflict("weighing.tickets".to_string()));
    }
    if ticket.manual().is_some()
        && covered_ticket(conn, ticket.company_id(), MANUAL_TICKET, ticket.id())
            .await?
            .is_some()
    {
        return Err(RepositoryError::Conflict(
            "weighing.ticket_stock".to_string(),
        ));
    }
    let stock = ticket.stock();
    let mark = stock.mark();
    let residue = stock.residue();
    let sent_now = stock.status() == StockStatus::Requested
        && sqlx::query_scalar::<_, bool>(
            "SELECT stock_status <> 'requested' FROM weighing.ticket_stock WHERE ticket_id = $1",
        )
        .bind(ticket.id())
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = $2, stock_movement_id = $3, stock_rejection = $4, harvest_id = $5,
             stock_weight_grams = $6, alerted_at = $7, negative_balance_grams = $8,
             negative_balance_harvest_id = $9, repost_due = $10, posted_harvest_id = $11,
             posted_harvest_known = $12, posted_anyway_for = $13, not_posted_at = $14,
             not_posted_by_user_id = $15, not_posted_reason = $16, covered_by = $17,
             covered_by_id = $18, covered_quantity_grams = $19, ever_posted = $20,
             stock_rejection_title_id = $21, without_harvest = $22,
             residue_movement_id = $23, residue_product_id = $24, residue_grams = $25,
             residue_skipped = $26
         WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .bind(stock.status().as_str())
    .bind(stock.movement_id())
    .bind(stock.rejection())
    .bind(stock.harvest_id())
    .bind(stock.weight_grams())
    .bind(stock.alerted_at())
    .bind(stock.negative_balance().map(|balance| balance.grams()))
    .bind(
        stock
            .negative_balance()
            .and_then(|balance| balance.harvest_id()),
    )
    .bind(stock.repost_due())
    .bind(stock.posted_harvest().flatten())
    .bind(stock.posted_harvest().is_some())
    .bind(stock.posted_anyway_for())
    .bind(mark.map(|mark| mark.at))
    .bind(mark.map(|mark| mark.user_id))
    .bind(mark.map(|mark| mark.reason.as_str()))
    .bind(mark.map(|mark| mark.covered_by.as_str()))
    .bind(mark.map(|mark| mark.covered_by_id))
    .bind(mark.and_then(|mark| mark.covered_quantity_grams))
    .bind(stock.ever_posted())
    .bind(stock.rejection_title_id())
    .bind(stock.without_harvest())
    .bind(residue.map(|residue| residue.movement_id()))
    .bind(residue.map(|residue| residue.product_id()))
    .bind(residue.map(|residue| residue.grams()))
    .bind(match stock.residue_answer() {
        Some(ResidueAnswer::Skipped(skipped)) => Some(skipped_code(skipped)),
        _ => None,
    })
    .execute(&mut *conn)
    .await?;
    manual_tickets::update_manual(conn, ticket).await?;
    write_children(conn, ticket).await?;
    if sent_now {
        return match hold_possible_duplicate(conn, ticket).await? {
            Some(held) => Ok(Some(held)),
            None => hold_note_with_supplies(conn, ticket, supplies).await,
        };
    }
    Ok(None)
}

async fn insert_event(conn: &mut PgConnection, event: &ScaleEvent) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO weighing.scale_events (scale_id, event_id, ticket_id, fingerprint, received_at)
         VALUES ($1, $2, $3, $4, now())",
    )
    .bind(event.scale_id)
    .bind(&event.event_id)
    .bind(event.ticket_id)
    .bind(&event.fingerprint)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn plates(ticket: &Ticket) -> Vec<&str> {
    ticket.trailer_plates().iter().map(Plate::as_str).collect()
}

async fn resolve(
    conn: &mut PgConnection,
    candidates: &TicketAliases,
) -> Result<TicketAliases, RepositoryError> {
    let mut resolved = TicketAliases::default();
    if let Some(candidate) = &candidates.product {
        sqlx::query(
            "INSERT INTO weighing.product_aliases AS a
               (id, company_id, scale_id, external_id, name, normalized_name, product_id, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, NULL, $7)
             ON CONFLICT (scale_id, external_id) DO UPDATE
             SET name = EXCLUDED.name, normalized_name = EXCLUDED.normalized_name
             WHERE EXCLUDED.name IS NOT NULL AND a.name IS DISTINCT FROM EXCLUDED.name",
        )
        .bind(candidate.id())
        .bind(candidate.company_id())
        .bind(candidate.scale_id())
        .bind(candidate.external_id())
        .bind(candidate.name())
        .bind(candidate.normalized_name().as_str())
        .bind(candidate.created_at())
        .execute(&mut *conn)
        .await?;
        resolved.product = sqlx::query_as::<_, ProductAliasRow>(
            "SELECT id, company_id, scale_id, external_id, name, product_id, no_stock, created_at
             FROM weighing.product_aliases WHERE scale_id = $1 AND external_id = $2
             FOR SHARE",
        )
        .bind(candidate.scale_id())
        .bind(candidate.external_id())
        .fetch_optional(&mut *conn)
        .await?
        .map(ProductAliasRow::into_alias)
        .transpose()?;
    }

    if let Some(first) = candidates.participants.first() {
        let mut participants: Vec<_> = candidates.participants.iter().collect();
        participants.sort_by(|left, right| {
            (left.partner_type().as_str(), left.external_id())
                .cmp(&(right.partner_type().as_str(), right.external_id()))
        });
        let types: Vec<&str> = participants
            .iter()
            .map(|alias| alias.partner_type().as_str())
            .collect();
        let codes: Vec<&str> = participants
            .iter()
            .map(|alias| alias.external_id())
            .collect();
        sqlx::query(
            "INSERT INTO weighing.participant_aliases AS a
               (id, company_id, scale_id, partner_type, external_id, name, normalized_name,
                created_at)
             SELECT c.id, $1, $2, c.partner_type, c.external_id, c.name, c.normalized_name,
                    c.created_at
             FROM UNNEST($3::uuid[], $4::text[], $5::text[], $6::text[], $7::text[],
                         $8::timestamptz[])
               WITH ORDINALITY AS c (id, partner_type, external_id, name, normalized_name,
                                     created_at, position)
             ORDER BY c.position
             ON CONFLICT (scale_id, partner_type, external_id) DO UPDATE
             SET name = EXCLUDED.name, normalized_name = EXCLUDED.normalized_name
             WHERE EXCLUDED.name IS NOT NULL AND a.name IS DISTINCT FROM EXCLUDED.name",
        )
        .bind(first.company_id())
        .bind(first.scale_id())
        .bind(
            participants
                .iter()
                .map(|alias| alias.id())
                .collect::<Vec<_>>(),
        )
        .bind(&types)
        .bind(&codes)
        .bind(
            participants
                .iter()
                .map(|alias| alias.name())
                .collect::<Vec<_>>(),
        )
        .bind(
            participants
                .iter()
                .map(|alias| alias.normalized_name().as_str())
                .collect::<Vec<_>>(),
        )
        .bind(
            participants
                .iter()
                .map(|alias| alias.created_at())
                .collect::<Vec<_>>(),
        )
        .execute(&mut *conn)
        .await?;
        resolved.participants = sqlx::query_as::<_, ParticipantAliasRow>(
            "SELECT id, company_id, scale_id, partner_type, external_id, name, partner_id,
                    own_stock, created_at
             FROM weighing.participant_aliases
             WHERE scale_id = $1
               AND (partner_type, external_id) IN (SELECT * FROM UNNEST($2::text[], $3::text[]))",
        )
        .bind(first.scale_id())
        .bind(&types)
        .bind(&codes)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(ParticipantAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
    }

    if let Some(first) = candidates.discounts.first() {
        let mut discounts: Vec<_> = candidates.discounts.iter().collect();
        discounts.sort_by(|left, right| left.external_id().cmp(right.external_id()));
        let codes: Vec<&str> = discounts.iter().map(|alias| alias.external_id()).collect();
        sqlx::query(
            "INSERT INTO weighing.discount_aliases AS a
               (id, company_id, scale_id, external_id, name, normalized_name, created_at)
             SELECT c.id, $1, $2, c.external_id, c.name, c.normalized_name, c.created_at
             FROM UNNEST($3::uuid[], $4::text[], $5::text[], $6::text[], $7::timestamptz[])
               WITH ORDINALITY AS c (id, external_id, name, normalized_name, created_at, position)
             ORDER BY c.position
             ON CONFLICT (scale_id, external_id) DO UPDATE
             SET name = EXCLUDED.name, normalized_name = EXCLUDED.normalized_name
             WHERE EXCLUDED.name IS NOT NULL AND a.name IS DISTINCT FROM EXCLUDED.name",
        )
        .bind(first.company_id())
        .bind(first.scale_id())
        .bind(discounts.iter().map(|alias| alias.id()).collect::<Vec<_>>())
        .bind(&codes)
        .bind(
            discounts
                .iter()
                .map(|alias| alias.name())
                .collect::<Vec<_>>(),
        )
        .bind(
            discounts
                .iter()
                .map(|alias| alias.normalized_name().as_str())
                .collect::<Vec<_>>(),
        )
        .bind(
            discounts
                .iter()
                .map(|alias| alias.created_at())
                .collect::<Vec<_>>(),
        )
        .execute(&mut *conn)
        .await?;
        resolved.discounts = sqlx::query_as::<_, DiscountAliasRow>(
            "SELECT id, company_id, scale_id, external_id, name, moisture, impurity, created_at
             FROM weighing.discount_aliases
             WHERE scale_id = $1 AND external_id = ANY($2)",
        )
        .bind(first.scale_id())
        .bind(&codes)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
    }
    Ok(resolved)
}

pub struct PgTicketRepository {
    pool: PgPool,
    manual_exits: Option<Arc<dyn ManualExits>>,
    note_supplies: Option<Arc<dyn NoteSupplies>>,
}

impl PgTicketRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            manual_exits: None,
            note_supplies: None,
        }
    }

    /// What finds and holds inventory's manual exits; without it none covers a
    /// ticket.
    pub fn with_manual_exits(mut self, manual_exits: Arc<dyn ManualExits>) -> Self {
        self.manual_exits = Some(manual_exits);
        self
    }

    /// What finds the purchase of supplies of a ticket's note; without it none keeps the ticket out
    /// of the stock. Every repository that sends a ticket there needs it.
    pub fn with_note_supplies(mut self, note_supplies: Arc<dyn NoteSupplies>) -> Self {
        self.note_supplies = Some(note_supplies);
        self
    }

    async fn admit(
        &self,
        candidates: &TicketAliases,
        admit: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let resolved = resolve(&mut tx, candidates).await?;
        let admission = admit(&resolved).map_err(corrupt)?;
        let held = insert_ticket(&mut tx, &admission.ticket).await?;
        if let Some(event) = &admission.scale_event {
            insert_event(&mut tx, event).await?;
        }
        let records = vec![(&admission.action, admission.events.as_slice())];
        let held = enqueue(&mut tx, held, records).await?;
        if let Some(alert) = &admission.alert {
            ticket_alerts::record(&mut tx, alert).await?;
        }
        tx.commit().await?;
        Ok(held.unwrap_or(admission.ticket))
    }

    async fn amend(
        &self,
        candidates: &TicketAliases,
        apply: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let resolved = resolve(&mut tx, candidates).await?;
        let admission = apply(&resolved).map_err(corrupt)?;
        let held = update_ticket(&mut tx, &admission.ticket, self.note_supplies.as_deref()).await?;
        if let Some(event) = &admission.scale_event {
            insert_event(&mut tx, event).await?;
        }
        let records = vec![(&admission.action, admission.events.as_slice())];
        let held = enqueue(&mut tx, held, records).await?;
        if let Some(alert) = &admission.alert {
            ticket_alerts::record(&mut tx, alert).await?;
        }
        tx.commit().await?;
        Ok(held.unwrap_or(admission.ticket))
    }

    async fn report_once(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
        decide: &Decide<'_>,
    ) -> Result<Option<PresenceVerdict>, UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        let rows = sqlx::query_as::<_, TicketRow>(concat!(
            select_tickets!(),
            " WHERE t.company_id = $1 AND t.scale_id = $2 AND t.external_id = $3 FOR UPDATE OF t"
        ))
        .bind(company_id)
        .bind(scale_id)
        .bind(external_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(RepositoryError::from)?;
        let Some(ticket) = hydrate(&mut tx, company_id, rows).await?.pop() else {
            return Ok(None);
        };
        let verdict = decide(&ticket)?;
        match &verdict.step {
            PresenceStep::Ignored | PresenceStep::Limited => return Ok(Some(verdict)),
            PresenceStep::Moved { mark, .. } => {
                mark_presence(&mut tx, &ticket, *mark, false).await?
            }
            PresenceStep::Opened { mark, removal } => {
                mark_presence(&mut tx, &ticket, *mark, true).await?;
                insert_removal(&mut tx, ticket.id(), removal).await?;
            }
            PresenceStep::Returned { mark, after, .. } => {
                mark_presence(&mut tx, &ticket, *mark, !after.is_returned()).await?;
                write_removal(&mut tx, ticket.id(), after, false).await?;
            }
            PresenceStep::DeletedAgain { mark, after, .. } => {
                mark_presence(&mut tx, &ticket, *mark, true).await?;
                write_removal(&mut tx, ticket.id(), after, false).await?;
            }
        }
        if let Some(action) = &verdict.action {
            outbox::enqueue(&mut tx, action, &verdict.events).await?;
        }
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(Some(verdict))
    }

    async fn fetch_one(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TicketRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(hydrate(&mut conn, company_id, rows).await?.pop())
    }
}

#[async_trait]
impl TicketRepository for PgTicketRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        self.fetch_one(
            concat!(
                select_tickets!(),
                " WHERE t.company_id = $1 AND t.id = $2 AND t.deleted_at IS NULL"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        self.fetch_one(
            concat!(select_tickets!(), " WHERE t.company_id = $1 AND t.id = $2"),
            company_id,
            id,
        )
        .await
    }

    async fn find_by_external_id(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
    ) -> Result<Option<Ticket>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TicketRow>(concat!(
            select_tickets!(),
            " WHERE t.company_id = $1 AND t.scale_id = $2 AND t.external_id = $3"
        ))
        .bind(company_id)
        .bind(scale_id)
        .bind(external_id)
        .fetch_all(&mut *conn)
        .await?;
        Ok(hydrate(&mut conn, company_id, rows).await?.pop())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TicketFilter,
        page: &PageRequest,
    ) -> Result<Page<Ticket>, RepositoryError> {
        let direction = filter.direction.map(|direction| direction.as_str());
        let stock_status = filter.stock_status.map(|status| status.as_str());
        let partner_id = filter.partner.map(|partner| partner.partner_id);
        let partner_type = filter
            .partner
            .and_then(|partner| partner.partner_type)
            .map(|partner_type| partner_type.as_str());
        let text = filter
            .search
            .as_ref()
            .map(|search| like_pattern(&search.text));
        let plate = filter
            .search
            .as_ref()
            .and_then(|search| search.plate.as_deref())
            .map(|plate| format!("%{plate}%"));
        let name = filter
            .search
            .as_ref()
            .and_then(|search| search.name.as_ref())
            .map(|name| format!("%{}%", name.as_str()));
        let origin = filter.origin.map(|origin| origin.as_str());
        let document_key = filter
            .search
            .as_ref()
            .and_then(|search| search.document_key.as_deref())
            .map(|key| format!("%{key}%"));
        let manual_number = filter
            .search
            .as_ref()
            .and_then(|search| search.manual_number);
        let empty = Vec::new();
        let product_ids = filter
            .search
            .as_ref()
            .map_or(&empty, |search| &search.product_ids);
        let partner_ids = filter
            .search
            .as_ref()
            .map_or(&empty, |search| &search.partner_ids);

        let (page_sql, count_sql) = if filter.removed {
            (
                page_tickets!("t.deleted_at IS NOT NULL"),
                count_tickets!("t.deleted_at IS NOT NULL"),
            )
        } else {
            (
                page_tickets!("t.deleted_at IS NULL"),
                count_tickets!("t.deleted_at IS NULL"),
            )
        };

        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TicketRow>(page_sql)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.period.from())
            .bind(filter.period.to())
            .bind(filter.scale_code.as_deref())
            .bind(direction)
            .bind(filter.third_party)
            .bind(filter.corrected)
            .bind(stock_status)
            .bind(filter.product_alias_id)
            .bind(filter.participant_alias_id)
            .bind(filter.product_id)
            .bind(partner_id)
            .bind(partner_type)
            .bind(text.as_deref())
            .bind(plate.as_deref())
            .bind(name.as_deref())
            .bind(filter.negative_balance)
            .bind(filter.removed_at_scale)
            .bind(filter.scale_review.map(|review| review.as_str()))
            .bind(filter.scale_kept)
            .bind(filter.scale_redo_target)
            .bind(page.limit())
            .bind(page.offset())
            .bind(origin)
            .bind(document_key.as_deref())
            .bind(manual_number)
            .bind(product_ids)
            .bind(partner_ids)
            .bind(filter.possible_duplicate)
            .bind(filter.do_not_post)
            .bind(filter.awaiting_month)
            .bind(filter.single_discount_waiting)
            .bind(filter.weight_check_waiting)
            .bind(MANUAL_GROSS_CONFIRM_FROM_KG)
            .bind(&filter.discounted_product_ids)
            .bind(filter.manual_approval.map(ApprovalFilter::as_str))
            .bind(filter.scale_excluded)
            .fetch_all(&mut *conn)
            .await?;
        let total: i64 = sqlx::query_scalar(count_sql)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.period.from())
            .bind(filter.period.to())
            .bind(filter.scale_code.as_deref())
            .bind(direction)
            .bind(filter.third_party)
            .bind(filter.corrected)
            .bind(stock_status)
            .bind(filter.product_alias_id)
            .bind(filter.participant_alias_id)
            .bind(filter.product_id)
            .bind(partner_id)
            .bind(partner_type)
            .bind(text.as_deref())
            .bind(plate.as_deref())
            .bind(name.as_deref())
            .bind(filter.negative_balance)
            .bind(filter.removed_at_scale)
            .bind(filter.scale_review.map(|review| review.as_str()))
            .bind(filter.scale_kept)
            .bind(filter.scale_redo_target)
            .bind(None::<i64>)
            .bind(None::<i64>)
            .bind(origin)
            .bind(document_key.as_deref())
            .bind(manual_number)
            .bind(product_ids)
            .bind(partner_ids)
            .bind(filter.possible_duplicate)
            .bind(filter.do_not_post)
            .bind(filter.awaiting_month)
            .bind(filter.single_discount_waiting)
            .bind(filter.weight_check_waiting)
            .bind(MANUAL_GROSS_CONFIRM_FROM_KG)
            .bind(&filter.discounted_product_ids)
            .bind(filter.manual_approval.map(ApprovalFilter::as_str))
            .bind(filter.scale_excluded)
            .fetch_one(&mut *conn)
            .await?;
        let items = hydrate(&mut conn, company_id, rows).await?;
        Ok(Page { items, total })
    }

    async fn register(
        &self,
        candidates: &TicketAliases,
        admit: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        self.admit(candidates, admit)
            .await
            .map_err(foreign_key_conflict)
    }

    async fn resend(
        &self,
        candidates: &TicketAliases,
        apply: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        self.amend(candidates, apply)
            .await
            .map_err(foreign_key_conflict)
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn register_manual(
        &self,
        choices: &ManualChoices,
        claim: Option<(&Attempt, Uuid)>,
        admit: &AdmitManual<'_>,
    ) -> Result<Ticket, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some((attempt, ticket_id)) = claim {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, ticket_id).await?;
        }
        let scale = ensure_manual(&mut tx, choices.company_id, choices.user_id).await?;
        let number = manual_tickets::next_number(&mut tx, choices.company_id).await?;
        let aliases = manual_tickets::resolve_manual(&mut tx, scale.id(), choices).await?;
        let admission = admit(&ManualSlot {
            scale: &scale,
            number,
            aliases: &aliases,
        })
        .map_err(corrupt)?;
        let held = insert_ticket(&mut tx, &admission.ticket)
            .await
            .map_err(foreign_key_conflict)?;
        manual_tickets::insert_manual(&mut tx, &admission.ticket).await?;
        let records = vec![(&admission.action, admission.events.as_slice())];
        let saved = enqueue(&mut tx, held, records).await?;
        tx.commit().await?;
        Ok(saved.unwrap_or(admission.ticket))
    }

    async fn manual_aliases(
        &self,
        choices: &ManualChoices,
    ) -> Result<TicketAliases, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let scale = ensure_manual(&mut tx, choices.company_id, choices.user_id).await?;
        let aliases = manual_tickets::resolve_manual(&mut tx, scale.id(), choices).await?;
        tx.commit().await?;
        Ok(aliases)
    }

    async fn duplicates(
        &self,
        company_id: Uuid,
        direction: Direction,
        plate: &Plate,
        day: NaiveDate,
    ) -> Result<Duplicates, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        manual_tickets::duplicates(&mut conn, company_id, direction, plate, day).await
    }

    async fn possible_duplicates(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<PossibleDuplicate>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        possible_duplicates(&mut conn, company_id, ticket_ids).await
    }

    async fn covered_ticket(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Uuid, String)>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        covered_ticket(&mut conn, company_id, MANUAL_TICKET, id).await
    }

    async fn note_with_supplies(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TicketNote>, RepositoryError> {
        match &self.note_supplies {
            Some(supplies) => supplies.note_of(company_id, id).await,
            None => Ok(None),
        }
    }

    async fn covering_exits(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        near: DateTime<Utc>,
    ) -> Result<NearestExits, RepositoryError> {
        let movements =
            movements_near(self.manual_exits.as_deref(), company_id, product_id, near).await?;
        let mut conn = self.pool.acquire().await?;
        covering_exits(&mut conn, company_id, product_id, near, movements).await
    }

    async fn exits_by_ids(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CoveringExit>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let movements = match &self.manual_exits {
            Some(exits) => exits.find_by_ids(company_id, ids).await?,
            None => Vec::new(),
        };
        let mut conn = self.pool.acquire().await?;
        exits_by_ids(&mut conn, company_id, ids, movements).await
    }

    async fn mark_do_not_post(
        &self,
        choice: &ExitChoice,
        decide: &DecideMark<'_>,
    ) -> Result<Ticket, UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        let exit = hold_exit(&mut tx, self.manual_exits.as_deref(), choice).await?;
        let write = decide(exit.as_ref())?;
        update_ticket(&mut tx, &write.ticket, self.note_supplies.as_deref())
            .await
            .map_err(contention)?;
        if let Some(moved) = &write.moved_from {
            update_ticket(&mut tx, moved, self.note_supplies.as_deref())
                .await
                .map_err(contention)?;
            if !held_at_scale(&mut tx, moved.id()).await? {
                return Err(UseCaseError::Repository(removals_conflict()));
            }
        }
        for recorded in &write.records {
            outbox::enqueue(&mut tx, &recorded.action, &recorded.events).await?;
        }
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(write.ticket)
    }

    async fn find_event(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        event_id: &str,
    ) -> Result<Option<ScaleEvent>, RepositoryError> {
        let row: Option<(Uuid, String, Uuid, String)> = sqlx::query_as(
            "SELECT e.scale_id, e.event_id, e.ticket_id, e.fingerprint
             FROM weighing.scale_events e
             JOIN weighing.tickets t ON t.id = e.ticket_id
             WHERE t.company_id = $1 AND e.scale_id = $2 AND e.event_id = $3",
        )
        .bind(company_id)
        .bind(scale_id)
        .bind(event_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(
            row.map(|(scale_id, event_id, ticket_id, fingerprint)| ScaleEvent {
                scale_id,
                event_id,
                ticket_id,
                fingerprint,
            }),
        )
    }

    async fn record_event(
        &self,
        event: &ScaleEvent,
        ticket: Option<&Ticket>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        insert_event(&mut tx, event).await?;
        if let Some(ticket) = ticket {
            let held = update_ticket(&mut tx, ticket, self.note_supplies.as_deref()).await?;
            enqueue(&mut tx, held, Vec::new()).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<Option<Ticket>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let held = update_ticket(&mut tx, ticket, self.note_supplies.as_deref()).await?;
        let held = enqueue(&mut tx, held, vec![(action, events)]).await?;
        tx.commit().await?;
        Ok(held)
    }

    async fn report_presence(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
        decide: &Decide<'_>,
    ) -> Result<Option<PresenceVerdict>, UseCaseError> {
        let mut attempt = 1;
        loop {
            match self
                .report_once(company_id, scale_id, external_id, decide)
                .await
            {
                Err(error) if is_removal_race(&error) && attempt < PRESENCE_ATTEMPTS => {
                    attempt += 1
                }
                Err(error) if is_removal_race(&error) => {
                    return Err(UseCaseError::Repository(removals_conflict()));
                }
                other => return other,
            }
        }
    }

    async fn save_scale_removal(
        &self,
        ticket: &Ticket,
        removal: &ScaleRemoval,
        records: &[Recorded],
    ) -> Result<Option<Ticket>, RepositoryError> {
        self.save_scale_resolution(ticket, removal, records, None, None)
            .await
    }

    async fn save_scale_resolution(
        &self,
        ticket: &Ticket,
        removal: &ScaleRemoval,
        records: &[Recorded],
        cap_notice: Option<CapNotice>,
        reversal_cap: Option<ReversalCap>,
    ) -> Result<Option<Ticket>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let held = update_ticket(&mut tx, ticket, self.note_supplies.as_deref()).await?;
        if let Some(cap) = reversal_cap {
            check_cap(&mut tx, ticket.company_id(), cap, None).await?;
        }
        write_removal(&mut tx, ticket.id(), removal, false).await?;
        if let Some(notice) = cap_notice {
            notice_cap(&mut tx, ticket.company_id(), notice).await?;
        }
        let held = enqueue(&mut tx, held, recorded(records)).await?;
        tx.commit().await?;
        Ok(held)
    }

    async fn save_scale_change_resolution(
        &self,
        ticket: &Ticket,
        records: &[Recorded],
        cap_notice: Option<CapNotice>,
        reversal_cap: Option<ReversalCap>,
    ) -> Result<Option<Ticket>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let held = update_ticket(&mut tx, ticket, self.note_supplies.as_deref()).await?;
        if let Some(cap) = reversal_cap {
            let saving = ticket.pending_scale_change().map(ScaleChange::id);
            check_cap(&mut tx, ticket.company_id(), cap, saving).await?;
        }
        if let Some(notice) = cap_notice {
            notice_cap(&mut tx, ticket.company_id(), notice).await?;
        }
        let held = enqueue(&mut tx, held, recorded(records)).await?;
        tx.commit().await?;
        Ok(held)
    }

    async fn find_redos(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Vec<RedoView>, RepositoryError> {
        redo_views(&self.pool, company_id, &[ticket_id], true).await
    }

    async fn find_open_redos(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<RedoView>, RepositoryError> {
        if ticket_ids.is_empty() {
            return Ok(Vec::new());
        }
        redo_views(&self.pool, company_id, ticket_ids, false).await
    }

    async fn find_redo(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ScaleRedo>, RepositoryError> {
        let row: Option<RedoViewRow> = sqlx::query_as(
            "SELECT d.id, d.old_ticket_id, d.new_ticket_id, d.status, d.matched_on,
                    d.suggested_at, d.resolved_at, d.resolved_by_user_id,
                    o.scale_code AS other_scale_code, 0::bigint AS difference_grams,
                    d.old_ticket_id AS viewer_id, NULL::timestamptz AS other_removed_at
             FROM weighing.ticket_scale_redos d
             JOIN weighing.tickets o ON o.id = d.old_ticket_id
             WHERE d.id = $2 AND o.company_id = $1",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_redo().map_err(corrupt)).transpose()
    }

    async fn save_redos(
        &self,
        company_id: Uuid,
        ticket: Option<(&Ticket, &ScaleRemoval)>,
        redos: &[RedoWrite],
        records: &[Recorded],
    ) -> Result<Option<Ticket>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let mut held = None;
        if let Some((ticket, removal)) = ticket {
            held = update_ticket(&mut tx, ticket, self.note_supplies.as_deref()).await?;
            write_removal(&mut tx, ticket.id(), removal, false).await?;
        }
        for write in redos.iter().filter(|write| write.read_as.is_some()) {
            write_redo(&mut tx, company_id, write).await?;
        }
        for write in redos.iter().filter(|write| write.read_as.is_none()) {
            write_redo(&mut tx, company_id, write).await?;
        }
        let held = enqueue(&mut tx, held, recorded(records)).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(held)
    }

    async fn scale_changes_due(
        &self,
        after: Option<DueRemoval>,
        limit: i64,
    ) -> Result<Vec<DueRemoval>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, DateTime<Utc>, DateTime<Utc>, Uuid)> = sqlx::query_as(
            "SELECT t.company_id, t.id, t.second_weighing_at, g.detected_at, g.id
             FROM weighing.ticket_scale_changes g
             JOIN weighing.tickets t ON t.id = g.ticket_id
             JOIN weighing.ticket_stock k ON k.ticket_id = t.id
             WHERE t.deleted_at IS NULL
               AND ((g.status = 'open'
                     AND k.stock_status NOT IN ('requested', 'reversal_requested'))
                    OR (g.status = 'in_review' AND g.links_checked_at IS NULL))
               AND ($2::timestamptz IS NULL OR (g.detected_at, g.id) > ($2::timestamptz, $3::uuid))
             ORDER BY g.detected_at, g.id
             LIMIT $1",
        )
        .bind(limit)
        .bind(after.map(|due| due.detected_at))
        .bind(after.map(|due| due.episode_id))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(company_id, id, second_weighing_at, detected_at, episode_id)| DueRemoval {
                    key: TicketKey {
                        company_id,
                        id,
                        second_weighing_at,
                    },
                    detected_at,
                    episode_id,
                },
            )
            .collect())
    }

    async fn scale_removals_due(
        &self,
        after: Option<DueRemoval>,
        limit: i64,
    ) -> Result<Vec<DueRemoval>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, DateTime<Utc>, DateTime<Utc>, Uuid)> = sqlx::query_as(
            "SELECT t.company_id, t.id, t.second_weighing_at, r.detected_at, r.id
             FROM weighing.ticket_scale_removals r
             JOIN weighing.tickets t ON t.id = r.ticket_id
             JOIN weighing.ticket_stock k ON k.ticket_id = t.id
             WHERE t.deleted_at IS NULL
               AND ((r.status = 'open'
                     AND k.stock_status NOT IN ('requested', 'reversal_requested'))
                    OR (r.status = 'in_review' AND r.links_checked_at IS NULL)
                    OR (r.status = 'excluded' AND r.outcome = 'reversed_by_system'
                        AND r.reversed_at IS NOT NULL
                        AND (r.links_checked_at IS NULL OR r.links_checked_at < r.reversed_at)))
               AND ($2::timestamptz IS NULL OR (r.detected_at, r.id) > ($2::timestamptz, $3::uuid))
             ORDER BY r.detected_at, r.id
             LIMIT $1",
        )
        .bind(limit)
        .bind(after.map(|due| due.detected_at))
        .bind(after.map(|due| due.episode_id))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(company_id, id, second_weighing_at, detected_at, episode_id)| DueRemoval {
                    key: TicketKey {
                        company_id,
                        id,
                        second_weighing_at,
                    },
                    detected_at,
                    episode_id,
                },
            )
            .collect())
    }

    async fn auto_reversals_between(
        &self,
        day: NaiveDate,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<AutoReversalDigest>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, String, Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT s.company_id, s.id, s.name, s.responsible_user_id, t.id, t.scale_code
             FROM weighing.ticket_scale_removals r
             JOIN weighing.tickets t ON t.id = r.ticket_id
             JOIN weighing.scales s ON s.id = t.scale_id AND s.company_id = t.company_id
               AND s.kind = 'scale'
             WHERE r.automatic AND r.reversed_at >= $2 AND r.reversed_at < $3
               AND NOT EXISTS (
                 SELECT 1 FROM weighing.scale_auto_reversal_summaries m
                 WHERE m.scale_id = s.id AND m.day = $1)
             ORDER BY s.company_id, s.id, r.reversed_at, t.id",
        )
        .bind(day)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let mut digests: Vec<AutoReversalDigest> = Vec::new();
        for (company_id, scale_id, scale_name, responsible_user_id, ticket_id, code) in rows {
            match digests.last_mut() {
                Some(digest) if digest.scale_id == scale_id => {
                    digest.tickets.push((ticket_id, code))
                }
                _ => digests.push(AutoReversalDigest {
                    company_id,
                    scale_id,
                    scale_name,
                    responsible_user_id,
                    tickets: vec![(ticket_id, code)],
                }),
            }
        }
        Ok(digests)
    }

    async fn record_auto_reversal_summary(
        &self,
        scale_id: Uuid,
        day: NaiveDate,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO weighing.scale_auto_reversal_summaries (scale_id, day, sent_at)
             VALUES ($1, $2, now())
             ON CONFLICT (scale_id, day) DO NOTHING",
        )
        .bind(scale_id)
        .bind(day)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, std::slice::from_ref(event)).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn scale_review_summary(
        &self,
        company_id: Uuid,
        discounted_product_ids: &[Uuid],
    ) -> Result<ScaleReviewSummary, RepositoryError> {
        let situations: Vec<(String, i64, Vec<Uuid>)> = sqlx::query_as(concat!(
            "SELECT situation, count(*),
                    (array_agg(id ORDER BY entered_at DESC, id DESC))[1:$3]
             FROM (
               SELECT 'removals' AS situation, t.id, r.detected_at AS entered_at
               FROM weighing.ticket_scale_removals r
               JOIN weighing.tickets t ON t.id = r.ticket_id
               WHERE t.company_id = $1 AND t.deleted_at IS NULL
                 AND r.returned_at IS NULL AND r.status = 'in_review'
               UNION ALL
               SELECT 'reasons_pending', t.id, r.detected_at
               FROM weighing.ticket_scale_removals r
               JOIN weighing.tickets t ON t.id = r.ticket_id
               WHERE t.company_id = $1 AND t.deleted_at IS NULL
                 AND r.returned_at IS NULL AND r.reason IS NULL
               UNION ALL
               SELECT 'changes', t.id, g.detected_at
               FROM weighing.ticket_scale_changes g
               JOIN weighing.tickets t ON t.id = g.ticket_id
               WHERE t.company_id = $1 AND t.deleted_at IS NULL AND ",
            change_shown_in_review!(),
            " UNION ALL
               SELECT 'months_closed', t.id, t.created_at",
            awaiting_month!(),
            " AND t.company_id = $1
               UNION ALL
               SELECT CASE WHEN k.stock_status = 'awaiting_links' THEN 'awaiting_links'
                           WHEN k.stock_rejection = 'possible_duplicate' THEN 'possible_duplicates'
                           WHEN k.stock_rejection = 'awaiting_approval' THEN 'awaiting_approval'
                           WHEN EXISTS (
                             SELECT 1 FROM weighing.ticket_scale_removals r
                             WHERE r.ticket_id = t.id AND r.status = 'excluded') THEN NULL
                           ELSE 'rejected' END,
                      t.id, t.created_at
               FROM weighing.ticket_stock k
               JOIN weighing.tickets t ON t.id = k.ticket_id
               WHERE t.company_id = $1 AND t.deleted_at IS NULL
                 AND k.stock_status IN ('awaiting_links', 'rejected')
                 AND k.stock_rejection IS DISTINCT FROM 'period_closed'
                 AND k.stock_rejection IS DISTINCT FROM 'approval_refused'
               UNION ALL
               SELECT 'single_discounts', t.id, t.created_at
               FROM weighing.tickets t
               JOIN weighing.ticket_stock k ON k.ticket_id = t.id
               WHERE t.company_id = $1 AND t.deleted_at IS NULL AND ",
            discount_check_waits!("$2"),
            ") waiting
             WHERE situation IS NOT NULL
             GROUP BY situation"
        ))
        .bind(company_id)
        .bind(discounted_product_ids)
        .bind(REVIEW_TICKET_IDS as i32)
        .fetch_all(&self.pool)
        .await?;
        let mut summary = ScaleReviewSummary::default();
        let ids = &mut summary.ticket_ids;
        for (situation, total, newest) in situations {
            let (count, named) = match situation.as_str() {
                "removals" => (&mut summary.removals, &mut ids.removals),
                "changes" => (&mut summary.changes, &mut ids.changes),
                "reasons_pending" => (&mut summary.reasons_pending, &mut ids.reasons_pending),
                "months_closed" => (&mut summary.months_closed, &mut ids.months_closed),
                "awaiting_links" => (&mut summary.awaiting_links, &mut ids.awaiting_links),
                "possible_duplicates" => (
                    &mut summary.possible_duplicates,
                    &mut ids.possible_duplicates,
                ),
                "awaiting_approval" => (&mut summary.awaiting_approval, &mut ids.awaiting_approval),
                "single_discounts" => (&mut summary.single_discounts, &mut ids.single_discounts),
                _ => (&mut summary.rejected, &mut ids.rejected),
            };
            *count = total;
            *named = newest;
        }
        Ok(summary)
    }

    async fn answer(
        &self,
        entry: &InboxEntry,
        change: Option<StockAnswer<'_>>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        if let Some(change) = change {
            let held = update_ticket(&mut tx, change.ticket, self.note_supplies.as_deref()).await?;
            outbox::enqueue(&mut tx, change.action, &[]).await?;
            enqueue(&mut tx, held, recorded(change.extra)).await?;
            if let Some(removal) = change.scale_removal {
                write_removal(
                    &mut tx,
                    change.ticket.id(),
                    removal.removal,
                    removal.was_returned,
                )
                .await?;
                outbox::enqueue(&mut tx, removal.action, removal.events).await?;
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn answer_reposts(
        &self,
        entry: &InboxEntry,
        reposts: &[Admission],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        for repost in reposts {
            let held =
                update_ticket(&mut tx, &repost.ticket, self.note_supplies.as_deref()).await?;
            let records = vec![(&repost.action, repost.events.as_slice())];
            enqueue(&mut tx, held, records).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn awaiting_complete(
        &self,
        after: Option<TicketKey>,
        limit: i64,
    ) -> Result<Vec<TicketKey>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(concat!(
            "SELECT t.company_id, t.id, t.second_weighing_at
             FROM weighing.ticket_stock k
             JOIN weighing.tickets t ON t.id = k.ticket_id
             JOIN weighing.ticket_products p ON p.ticket_id = t.id
             JOIN weighing.product_aliases pa ON pa.id = p.alias_id
             JOIN weighing.ticket_participants tp
               ON tp.ticket_id = t.id AND tp.partner_type = 'producer'
             JOIN weighing.participant_aliases a ON a.id = tp.alias_id
             WHERE k.stock_status = 'awaiting_links' AND t.deleted_at IS NULL
               AND pa.product_id IS NOT NULL
               AND (a.partner_id IS NOT NULL OR a.own_stock)
               AND ($1::timestamptz IS NULL
                    OR (t.second_weighing_at, t.id) > ($1::timestamptz, $2::uuid))
               AND ",
            not_held_at_scale!(),
            " ORDER BY t.second_weighing_at, t.id
             LIMIT $3"
        ))
        .bind(after.map(|key| key.second_weighing_at))
        .bind(after.map(|key| key.id))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(company_id, id, second_weighing_at)| TicketKey {
                company_id,
                id,
                second_weighing_at,
            })
            .collect())
    }

    async fn repost_due(&self, limit: i64) -> Result<Vec<TicketKey>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(concat!(
            "SELECT t.company_id, t.id, t.second_weighing_at
                 FROM weighing.ticket_stock k
                 JOIN weighing.tickets t ON t.id = k.ticket_id
                 WHERE k.repost_due AND ",
            not_held_at_scale!(),
            " ORDER BY t.second_weighing_at, t.id
                 LIMIT $1"
        ))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(company_id, id, second_weighing_at)| TicketKey {
                company_id,
                id,
                second_weighing_at,
            })
            .collect())
    }

    async fn clear_repost_due(&self, company_id: Uuid, id: Uuid) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE weighing.ticket_stock k SET repost_due = false
             FROM weighing.tickets t
             WHERE k.ticket_id = t.id AND t.id = $2 AND t.company_id = $1 AND k.repost_due",
        )
        .bind(company_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn months_awaited(&self) -> Result<Vec<(Uuid, NaiveDate)>, RepositoryError> {
        Ok(sqlx::query_as(concat!(
            "SELECT DISTINCT t.company_id, ",
            weighing_month!(),
            " AS month",
            awaiting_month!(),
            no_old_one_in_review!(),
            " ORDER BY 1, 2"
        ))
        .fetch_all(&self.pool)
        .await?)
    }

    async fn awaiting_months(
        &self,
        months: &[(Uuid, NaiveDate)],
        after: Option<&TicketKey>,
        limit: i64,
    ) -> Result<Vec<TicketKey>, RepositoryError> {
        let (companies, months): (Vec<Uuid>, Vec<NaiveDate>) = months.iter().copied().unzip();
        let rows: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(concat!(
            "SELECT t.company_id, t.id, t.second_weighing_at",
            awaiting_month!(),
            no_old_one_in_review!(),
            " AND (t.company_id, ",
            weighing_month!(),
            ") IN (SELECT * FROM unnest($1::uuid[], $2::date[]))
               AND ($4::timestamptz IS NULL OR (t.second_weighing_at, t.id) > ($4, $5))
             ORDER BY t.second_weighing_at, t.id
             LIMIT $3"
        ))
        .bind(companies)
        .bind(months)
        .bind(limit)
        .bind(after.map(|key| key.second_weighing_at))
        .bind(after.map(|key| key.id))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(company_id, id, second_weighing_at)| TicketKey {
                company_id,
                id,
                second_weighing_at,
            })
            .collect())
    }

    async fn old_ones_in_review(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<HeldTicket>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(concat!(
            "SELECT t.id, holder.id, holder.scale_code
             FROM weighing.ticket_stock k
             JOIN weighing.tickets t ON t.id = k.ticket_id
             CROSS JOIN LATERAL (SELECT o.id, o.scale_code",
            old_one_in_review!(),
            " ORDER BY o.second_weighing_at, o.id LIMIT 1) holder
             WHERE (k.stock_status = 'rejected' AND k.stock_rejection = 'period_closed'
                    OR k.not_posted_at IS NOT NULL)
               AND t.deleted_at IS NULL AND t.company_id = $1 AND t.id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(ticket_id, old_id, old_code)| HeldTicket {
                ticket_id,
                old_id,
                old_code,
            })
            .collect())
    }

    async fn awaiting_alerts(
        &self,
        arrived_before: DateTime<Utc>,
    ) -> Result<Vec<AwaitingScale>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, String, Uuid, Vec<Uuid>)> = sqlx::query_as(concat!(
            "SELECT t.company_id, t.scale_id, s.name, s.responsible_user_id,
                    array_agg(t.id ORDER BY t.id)
             FROM weighing.ticket_stock k
             JOIN weighing.tickets t ON t.id = k.ticket_id
             JOIN weighing.scales s ON s.id = t.scale_id AND s.kind = 'scale'
             WHERE k.stock_status = 'awaiting_links' AND t.deleted_at IS NULL
               AND t.created_at <= $1
               AND (k.alerted_at IS NULL OR k.alerted_at <= $1)
               AND ",
            not_held_at_scale!(),
            " GROUP BY t.company_id, t.scale_id, s.name, s.responsible_user_id
             ORDER BY t.company_id, t.scale_id"
        ))
        .bind(arrived_before)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(company_id, scale_id, scale_name, responsible_user_id, ticket_ids)| {
                    AwaitingScale {
                        company_id,
                        scale_id,
                        scale_name,
                        responsible_user_id,
                        ticket_ids,
                    }
                },
            )
            .collect())
    }

    async fn begin_alert_dispatch(
        &self,
        now: DateTime<Utc>,
        tried_scales: &mut Vec<Uuid>,
    ) -> Result<Option<Box<dyn AlertBatch>>, RepositoryError> {
        ticket_alerts::begin(&self.pool, now, tried_scales).await
    }

    async fn mark_alerted(
        &self,
        ticket_ids: &[Uuid],
        at: DateTime<Utc>,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "WITH marked AS (
               UPDATE weighing.ticket_stock SET alerted_at = $2
               WHERE ticket_id = ANY($1) AND stock_status = 'awaiting_links'
               RETURNING ticket_id)
             UPDATE weighing.tickets t SET version = t.version + 1
             FROM marked WHERE t.id = marked.ticket_id",
        )
        .bind(ticket_ids)
        .bind(at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, std::slice::from_ref(event)).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::repositories::traits::ticket_repository::{
        PartnerFilter, TicketSearch,
    };
    use crate::application::usecases::fixtures::{integration, member, moment, owner};
    use crate::application::usecases::ticket::register::{
        ImportedParticipantRequest, RegisterTicketUseCase,
    };
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::enterprise::value_objects::period::Period;
    use crate::enterprise::value_objects::reason::Reason;
    use crate::infra::database::queries::find_tickets;
    use crate::infra::database::testing::{PgWorld, action};

    async fn correct(pg: &PgWorld, request: UpdateTicketRequest) -> Ticket {
        UpdateTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(&member(pg.company_id(), &["ticket:update"]), request)
            .await
            .unwrap()
            .data
    }

    async fn ids(pg: &PgWorld, filter: TicketFilter) -> Vec<Uuid> {
        pg.tickets()
            .list(
                pg.company_id(),
                &filter,
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
            .iter()
            .map(Ticket::id)
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn a_corrected_ticket_comes_back_exactly_as_saved(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        let ticket = pg.import(pg.request()).await;

        let corrected = correct(
            &pg,
            UpdateTicketRequest {
                trailer_plates: Some(vec!["DEF4G56".to_string(), "GHI7J89".to_string()]),
                third_party: Some(true),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou a segunda carreta.\nConferido.")
            },
        )
        .await;
        let again = correct(
            &pg,
            UpdateTicketRequest {
                scale_code: Some("48299".to_string()),
                ..UpdateTicketRequest::new(ticket.id(), "Código errado")
            },
        )
        .await;

        assert_eq!(pg.stored(ticket.id()).await, again.with_next_version());
        assert_eq!(
            corrected.corrections()[0].fields(),
            ["trailer_plates", "third_party"]
        );
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.corrections().len(), 2);
        assert_eq!(
            stored.discounts()[0].measured_value().unwrap().to_string(),
            "18"
        );
        assert_eq!(stored.stock().status(), StockStatus::Skipped);
    }

    #[sqlx::test(migrations = false)]
    async fn codes_without_names_are_kept_and_named_later_but_never_unnamed(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut nameless = pg.request();
        nameless.product = Some(
            crate::application::usecases::ticket::register::ImportedCodeRequest {
                external_id: "3".to_string(),
                name: String::new(),
            },
        );
        nameless.participants[0].name = " ".to_string();
        nameless.discounts[0].name = String::new();
        let first = pg.import(nameless).await;
        let mut named = pg.request();
        named.external_id = "9002".to_string();
        pg.import(named).await;
        let mut blank_again = pg.request();
        blank_again.external_id = "9003".to_string();
        blank_again.participants[0].name = String::new();
        pg.import(blank_again).await;

        let stored = pg.stored(first.id()).await;
        assert_eq!(stored, first);
        assert_eq!(stored.product().unwrap().name(), None);
        assert_eq!(
            stored.participant(PartnerType::Producer).unwrap().name(),
            None
        );
        assert_eq!(stored.discounts()[0].name(), None);
        let names: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT 'product', name, normalized_name FROM weighing.product_aliases
             UNION ALL SELECT partner_type, name, normalized_name FROM weighing.participant_aliases
             UNION ALL SELECT 'discount', name, normalized_name FROM weighing.discount_aliases
             ORDER BY 1",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            names,
            [
                (
                    "discount".to_string(),
                    Some("Umidade".to_string()),
                    "umidade".to_string()
                ),
                (
                    "driver".to_string(),
                    Some("José".to_string()),
                    "jose".to_string()
                ),
                (
                    "producer".to_string(),
                    Some("Magno".to_string()),
                    "magno".to_string()
                ),
                (
                    "product".to_string(),
                    Some("SOJA".to_string()),
                    "soja".to_string()
                ),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_ticket_sent_at_once_is_created_once_and_answered_to_every_send(pool: PgPool) {
        let pg = Arc::new(PgWorld::new(pool.clone()).await);

        let tasks: Vec<_> = (0..6)
            .map(|_| {
                let pg = pg.clone();
                tokio::spawn(async move {
                    RegisterTicketUseCase::new(pg.tickets(), pg.sources())
                        .handle(
                            &integration(pg.company_id(), &["ticket:create"]),
                            pg.request(),
                        )
                        .await
                })
            })
            .collect();
        let mut created = 0;
        let mut ids = Vec::new();
        for task in tasks {
            let response = task.await.unwrap().unwrap();
            created += usize::from(response.created);
            ids.push(response.data.id());
        }

        assert_eq!(created, 1);
        assert!(ids.windows(2).all(|pair| pair[0] == pair[1]));
        let counts: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.product_aliases),
                    (SELECT count(*) FROM weighing.participant_aliases),
                    (SELECT count(*) FROM weighing.discount_aliases)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(counts, (1, 1, 2, 1));
    }

    #[sqlx::test(migrations = false)]
    async fn a_new_name_renames_the_alias_and_so_does_an_updating_resend(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        pg.import(pg.request()).await;
        let mut renamed = pg.request();
        renamed.external_id = "9002".to_string();
        renamed.participants[0].name = "Magno Antônio".to_string();
        let mut updating = pg.request();
        updating.participants[0].name = "Outro Nome".to_string();

        pg.import(renamed).await;
        let updated = RegisterTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(&owner(pg.company_id()), updating)
            .await
            .unwrap();

        assert!(!updated.created);
        let names: Vec<(String, String)> = sqlx::query_as(
            "SELECT name, normalized_name FROM weighing.participant_aliases
             WHERE partner_type = 'producer'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            names,
            [("Outro Nome".to_string(), "outro nome".to_string())]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_list_filters_and_searches_in_the_database(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        let first = pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        request.scale_code = "48214".to_string();
        request.second_weighing_at = moment("2026-10-14T09:12:00-03:00");
        request.tractor_plate = Some("QWE4R56".to_string());
        request.participants = vec![ImportedParticipantRequest {
            partner_type: "producer".to_string(),
            external_id: "87".to_string(),
            name: "João Antônio".to_string(),
        }];
        let second = pg.import(request).await;
        let mut request = pg.request();
        request.external_id = "9003".to_string();
        request.first_weighing_at = moment("2026-10-12T07:00:00-03:00");
        request.second_weighing_at = moment("2026-10-12T08:00:00-03:00");
        request.third_party = true;
        let avulsa = pg.import(request).await;
        pg.link().await;
        correct(
            &pg,
            UpdateTicketRequest {
                tractor_plate: Some(None),
                ..UpdateTicketRequest::new(avulsa.id(), "Placa errada")
            },
        )
        .await;
        let producer_87 = second
            .participant(PartnerType::Producer)
            .unwrap()
            .alias_id();

        assert_eq!(
            ids(&pg, TicketFilter::default()).await,
            [second.id(), first.id(), avulsa.id()]
        );
        for (filter, expected) in [
            (
                TicketFilter {
                    partner: Some(PartnerFilter {
                        partner_id: pg.world.magno,
                        partner_type: Some(PartnerType::Producer),
                    }),
                    ..TicketFilter::default()
                },
                vec![first.id(), avulsa.id()],
            ),
            (
                TicketFilter {
                    partner: Some(PartnerFilter {
                        partner_id: pg.world.magno,
                        partner_type: Some(PartnerType::Driver),
                    }),
                    ..TicketFilter::default()
                },
                vec![],
            ),
            (
                TicketFilter {
                    product_id: Some(pg.world.soybean),
                    third_party: Some(false),
                    ..TicketFilter::default()
                },
                vec![second.id(), first.id()],
            ),
            (
                TicketFilter {
                    corrected: Some(true),
                    ..TicketFilter::default()
                },
                vec![avulsa.id()],
            ),
            (
                TicketFilter {
                    stock_status: Some(StockStatus::AwaitingLinks),
                    ..TicketFilter::default()
                },
                vec![second.id(), first.id()],
            ),
            (
                TicketFilter {
                    participant_alias_id: Some(producer_87),
                    ..TicketFilter::default()
                },
                vec![second.id()],
            ),
            (
                TicketFilter {
                    period: Period::new(
                        Some(moment("2026-10-12T08:00:00-03:00")),
                        Some(moment("2026-10-13T14:55:00-03:00")),
                    )
                    .unwrap(),
                    ..TicketFilter::default()
                },
                vec![first.id(), avulsa.id()],
            ),
            (
                TicketFilter {
                    scale_code: Some("48214".to_string()),
                    direction: Some(Direction::Inbound),
                    scale_id: Some(pg.world.scale.id()),
                    ..TicketFilter::default()
                },
                vec![second.id()],
            ),
            (
                TicketFilter {
                    search: Some(TicketSearch::new("qwe-4r5")),
                    ..TicketFilter::default()
                },
                vec![second.id()],
            ),
            (
                TicketFilter {
                    search: Some(TicketSearch::new("joao antonio")),
                    ..TicketFilter::default()
                },
                vec![second.id()],
            ),
            (
                TicketFilter {
                    search: Some(TicketSearch::new("9003")),
                    ..TicketFilter::default()
                },
                vec![avulsa.id()],
            ),
            (
                TicketFilter {
                    search: Some(TicketSearch::new("%")),
                    ..TicketFilter::default()
                },
                vec![],
            ),
        ] {
            assert_eq!(ids(&pg, filter.clone()).await, expected, "{filter:?}");
        }
        let elsewhere = pg
            .tickets()
            .list(
                Uuid::now_v7(),
                &TicketFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(elsewhere.total, 0);
        let page = pg
            .tickets()
            .list(
                pg.company_id(),
                &TicketFilter::default(),
                &PageRequest::new(Some(2), Some(2)).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(page.total, 3);
        assert_eq!(page.items.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_summary_counts_the_stock_situations_as_the_list_does(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut tickets = Vec::new();
        for external_id in ["1", "2", "3", "4", "5", "6", "7", "8", "9"] {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            tickets.push(pg.import(request).await.id());
        }
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'rejected',
                 stock_rejection = CASE WHEN ticket_id = ANY($2) THEN 'possible_duplicate'
                   WHEN ticket_id = $3 THEN 'period_closed'
                   ELSE 'insufficient_stock' END
             WHERE ticket_id = ANY($1 || $2) OR ticket_id = $3",
        )
        .bind(&tickets[..3])
        .bind(&tickets[6..8])
        .bind(tickets[8])
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = ANY($1)")
            .bind([tickets[0], tickets[3]].as_slice())
            .execute(&pool)
            .await
            .unwrap();

        let summary = pg
            .tickets()
            .scale_review_summary(pg.company_id(), &[])
            .await
            .unwrap();

        assert_eq!(
            (
                summary.awaiting_links,
                summary.rejected,
                summary.months_closed,
                summary.possible_duplicates,
            ),
            (2, 2, 1, 2)
        );
        for (status, possible_duplicate, awaiting_month, count) in [
            (
                StockStatus::AwaitingLinks,
                None,
                None,
                summary.awaiting_links,
            ),
            (
                StockStatus::Rejected,
                Some(false),
                Some(false),
                summary.rejected,
            ),
            (
                StockStatus::Rejected,
                Some(true),
                None,
                summary.possible_duplicates,
            ),
            (
                StockStatus::Rejected,
                None,
                Some(true),
                summary.months_closed,
            ),
            (StockStatus::Rejected, None, None, 5),
        ] {
            let listed = pg
                .tickets()
                .list(
                    pg.company_id(),
                    &TicketFilter {
                        stock_status: Some(status),
                        possible_duplicate,
                        awaiting_month,
                        ..TicketFilter::default()
                    },
                    &PageRequest::new(None, None).unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                count, listed.total,
                "{status:?} {possible_duplicate:?} {awaiting_month:?}"
            );
        }
        let elsewhere = pg
            .tickets()
            .scale_review_summary(Uuid::now_v7(), &[])
            .await
            .unwrap();
        assert_eq!(elsewhere, ScaleReviewSummary::default());
    }

    #[sqlx::test(migrations = false)]
    async fn sem_safra_is_kept_and_undone(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        let ticket = pg.import(pg.request()).await;
        assert!(!ticket.stock().without_harvest());

        for without_harvest in [true, false] {
            let mut ticket = pg.stored(ticket.id()).await;
            assert!(ticket.choose_without_harvest(without_harvest).unwrap());
            let action = ActionPerformed::new(
                &owner(pg.company_id()),
                "weighing.ticket.without_harvest",
                "ticket",
                ticket.id(),
            );
            pg.tickets().save(&ticket, &action, &[]).await.unwrap();
            let stored = pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().without_harvest(), without_harvest);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_changed_since_it_was_read_is_not_saved(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        let ticket = pg.import(pg.request()).await;
        let stale = pg.stored(ticket.id()).await;
        correct(
            &pg,
            UpdateTicketRequest {
                tractor_plate: Some(None),
                ..UpdateTicketRequest::new(ticket.id(), "Placa errada")
            },
        )
        .await;
        let mut removed = stale.clone();
        removed.remove_for_test();

        assert!(matches!(
            pg.tickets().save(&removed, &action(ticket.id()), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(!pg.stored(ticket.id()).await.is_removed());
    }

    #[sqlx::test(migrations = false)]
    async fn the_removal_is_kept_and_the_ticket_shows_only_in_the_removed_filter(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let kept = pg.import(pg.request()).await;
        let mut gone = Vec::new();
        for external_id in ["9002", "9003"] {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            gone.push(pg.import(request).await.id());
        }
        let user_id = Uuid::now_v7();
        let mut removed = pg.stored(gone[0]).await;
        removed
            .remove(Reason::of_mark("Pesagem repetida").unwrap(), Some(user_id))
            .unwrap();
        pg.tickets()
            .save(&removed, &action(gone[0]), &[])
            .await
            .unwrap();
        sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
            .bind(gone[1])
            .execute(&pool)
            .await
            .unwrap();

        let stored = pg.stored(gone[0]).await;
        assert_eq!(stored.removal_reason(), Some("Pesagem repetida"));
        assert_eq!(stored.removed_by_user_id(), Some(user_id));
        let before_the_rule = pg.stored(gone[1]).await;
        assert!(before_the_rule.is_removed());
        assert_eq!(before_the_rule.removal_reason(), None);
        assert_eq!(ids(&pg, TicketFilter::default()).await, [kept.id()]);
        let mut shown = ids(
            &pg,
            TicketFilter {
                removed: true,
                ..TicketFilter::default()
            },
        )
        .await;
        shown.sort();
        gone.sort();
        assert_eq!(shown, gone);
    }

    #[sqlx::test(migrations = false)]
    async fn a_negative_balance_is_saved_with_the_ticket_and_filters_the_list(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let negative = pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        let other = pg.import(request).await;
        pg.link().await;
        crate::infra::jobs::request_ticket_stock(
            pool,
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let balance = NegativeBalance::new(Some(pg.world.harvest), -2_540_500).unwrap();
        for (id, fact) in [(negative.id(), Some(balance)), (other.id(), None)] {
            let mut ticket = pg.stored(id).await;
            assert!(ticket.record_posted(Uuid::now_v7(), fact));
            pg.tickets().save(&ticket, &action(id), &[]).await.unwrap();
        }

        assert_eq!(
            pg.stored(negative.id()).await.stock().negative_balance(),
            Some(balance)
        );
        assert_eq!(pg.stored(other.id()).await.stock().negative_balance(), None);
        for (filter, expected) in [
            (Some(true), vec![negative.id()]),
            (Some(false), vec![other.id()]),
        ] {
            assert_eq!(
                ids(
                    &pg,
                    TicketFilter {
                        negative_balance: filter,
                        ..TicketFilter::default()
                    }
                )
                .await,
                expected
            );
        }
        let mut reverting = pg.stored(negative.id()).await;
        reverting.revert().unwrap();
        pg.tickets()
            .save(&reverting, &action(negative.id()), &[])
            .await
            .unwrap();
        assert_eq!(
            pg.stored(negative.id()).await.stock().negative_balance(),
            Some(balance)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_keeps_a_negative_balance_only_below_zero_and_on_a_posted_ticket(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        let set = |grams: i64, status: &'static str| {
            sqlx::query(
                "UPDATE weighing.ticket_stock
                 SET negative_balance_grams = $2, stock_status = $3,
                     stock_movement_id = CASE WHEN $3 = 'posted' THEN gen_random_uuid() END
                 WHERE ticket_id = $1",
            )
            .bind(ticket.id())
            .bind(grams)
            .bind(status)
            .execute(&pool)
        };

        assert!(set(0, "posted").await.is_err());
        assert!(set(-1, "awaiting_links").await.is_err());
        set(-1, "posted").await.unwrap();
        assert!(
            sqlx::query(
                "UPDATE weighing.ticket_stock SET negative_balance_grams = NULL,
                   negative_balance_harvest_id = gen_random_uuid() WHERE ticket_id = $1",
            )
            .bind(ticket.id())
            .execute(&pool)
            .await
            .is_err()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_rollout_list_spans_companies_oldest_weighing_first_and_clears_per_company(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let other = PgWorld::new(pool.clone()).await;
        let later = pg.import(pg.request()).await;
        let mut request = other.request();
        request.first_weighing_at = moment("2026-10-01T08:00:00-03:00");
        request.second_weighing_at = moment("2026-10-01T09:00:00-03:00");
        let older = other.import(request).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        let unflagged = pg.import(request).await;
        sqlx::query("UPDATE weighing.ticket_stock SET repost_due = true WHERE ticket_id = ANY($1)")
            .bind(vec![later.id(), older.id()])
            .execute(&pool)
            .await
            .unwrap();
        let due = |limit| {
            let tickets = pg.tickets();
            async move {
                tickets
                    .repost_due(limit)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|key| (key.company_id, key.id))
                    .collect::<Vec<_>>()
            }
        };

        assert_eq!(
            due(100).await,
            [
                (other.company_id(), older.id()),
                (pg.company_id(), later.id())
            ]
        );
        assert_eq!(due(1).await, [(other.company_id(), older.id())]);
        pg.tickets()
            .clear_repost_due(pg.company_id(), older.id())
            .await
            .unwrap();
        assert_eq!(due(100).await.len(), 2);
        pg.tickets()
            .clear_repost_due(other.company_id(), older.id())
            .await
            .unwrap();
        assert_eq!(due(100).await, [(pg.company_id(), later.id())]);
        assert!(!pg.stored(unflagged.id()).await.stock().repost_due());
        assert!(pg.stored(later.id()).await.stock().repost_due());
    }

    #[sqlx::test(migrations = false)]
    async fn find_tickets_gives_other_modules_the_weights_plates_and_carrier(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut request = pg.request();
        request.participants.push(ImportedParticipantRequest {
            partner_type: "carrier".to_string(),
            external_id: "30".to_string(),
            name: "Transportes Alfa".to_string(),
        });
        let ticket = pg.import(request).await;
        let carrier = pg.world.joao;
        sqlx::query(
            "UPDATE weighing.participant_aliases SET partner_id = $1 WHERE partner_type = 'carrier'",
        )
        .bind(carrier)
        .execute(&pool)
        .await
        .unwrap();
        let removed = {
            let mut request = pg.request();
            request.external_id = "9002".to_string();
            pg.import(request).await
        };
        let mut gone = removed.clone();
        gone.remove_for_test();
        pg.tickets()
            .save(&gone, &action(gone.id()), &[])
            .await
            .unwrap();

        let found = find_tickets(&pool, pg.company_id(), &[ticket.id(), removed.id()])
            .await
            .unwrap();
        let elsewhere = find_tickets(&pool, Uuid::now_v7(), &[ticket.id()])
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].scale_code, "48213");
        assert_eq!(found[0].direction, "inbound");
        assert_eq!(found[0].net_weight_kg, 18_000);
        assert_eq!(found[0].carrier_id, Some(carrier));
        assert_eq!(found[0].tractor_plate.as_deref(), Some("ABC1D23"));
        assert_eq!(found[0].trailer_plates, ["DEF4G56"]);
        assert_eq!(found[0].second_weighing_at, ticket.second_weighing_at());
        assert!(elsewhere.is_empty());
    }
}

#[cfg(test)]
mod race_tests {
    use std::sync::Arc;

    use shared_kernel::events::{InboxEntry, TicketStockRequested};
    use shared_kernel::{Actor, RepositoryError, UseCaseError};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::scale_repository::ScaleRepository;
    use crate::application::usecases::fixtures::{
        World, integration, member, system, system_caller,
    };
    use crate::application::usecases::ticket::apply_stock_result::{
        ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
    };
    use crate::application::usecases::ticket::register::{
        RegisterTicketRequest, RegisterTicketUseCase,
    };
    use crate::application::usecases::ticket::remove::{RemoveTicketRequest, RemoveTicketUseCase};
    use crate::application::usecases::ticket::request_stock::{
        RequestTicketStockRequest, RequestTicketStockUseCase,
    };
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::infra::alias_readers;
    use crate::infra::database::scale_repository::PgScaleRepository;
    use crate::infra::database::testing::{PgWorld, RacingTickets, action, actions, published};
    use crate::infra::jobs::request_ticket_stock;

    const POSTED: &str = "weighing.TicketStockPosted";

    fn clerk(pg: &PgWorld) -> Actor {
        member(pg.company_id(), &["ticket:update", "ticket:delete"])
    }

    fn plate_correction(id: Uuid, plate: &str) -> UpdateTicketRequest {
        UpdateTicketRequest {
            tractor_plate: Some(Some(plate.to_string())),
            ..UpdateTicketRequest::new(id, "Placa digitada errada")
        }
    }

    async fn requested(pg: &PgWorld) -> Ticket {
        let ticket = pg.import(pg.request()).await;
        pg.link().await;
        request_ticket_stock(
            pg.pool.clone(),
            crate::infra::database::testing::open_months(),
            pg.supplies.clone(),
            None,
        )
        .await
        .unwrap();
        let ticket = pg.stored(ticket.id()).await;
        assert_eq!(ticket.stock().status(), StockStatus::Requested);
        ticket
    }

    async fn correct_plate(pg: &PgWorld, id: Uuid, plate: &str) -> Result<Ticket, UseCaseError> {
        UpdateTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(&clerk(pg), plate_correction(id, plate))
            .await
            .map(|response| response.data)
    }

    async fn answer_posted(
        tickets: Arc<dyn TicketRepository>,
        company_id: Uuid,
        ticket_id: Uuid,
        movement_id: Uuid,
        entry: InboxEntry,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let world = World::new();
        ApplyStockResultUseCase::new(tickets, world.aliases(), world.store.clone())
            .handle(
                &system(company_id),
                ApplyStockResultRequest {
                    ticket_id,
                    result: StockResult::Posted {
                        movement_id,
                        negative_balance: None,
                    },
                    inbox: entry,
                },
            )
            .await
            .map(|response| response.data)
    }

    fn is_conflict<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        )
    }

    async fn inbox_rows(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM weighing.inbox")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_correction_racing_a_stock_answer_is_refused_and_the_answer_stays(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = requested(&pg).await;
        let movement_id = Uuid::now_v7();
        let rival = {
            let (tickets, company_id, id) = (pg.tickets(), pg.company_id(), ticket.id());
            let entry = InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: POSTED,
            };
            async move {
                answer_posted(tickets, company_id, id, movement_id, entry)
                    .await
                    .unwrap();
            }
        };

        let refused =
            UpdateTicketUseCase::new(RacingTickets::new(pg.tickets(), rival), pg.sources())
                .handle(&clerk(&pg), plate_correction(ticket.id(), "XYZ9A87"))
                .await;

        assert!(is_conflict(&refused));
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        assert_eq!(stored.stock().movement_id(), Some(movement_id));
        assert!(!stored.is_corrected());
        assert_eq!(stored.tractor_plate().unwrap().as_str(), "ABC1D23");
        assert!(actions(&pool, "weighing.ticket.update").await.is_empty());

        let retried = correct_plate(&pg, ticket.id(), "XYZ9A87").await.unwrap();
        assert_eq!(retried.stock().status(), StockStatus::Posted);
        assert_eq!(retried.stock().movement_id(), Some(movement_id));
        assert_eq!(actions(&pool, "weighing.ticket.update").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_stock_answer_racing_a_correction_is_retried_and_keeps_the_correction(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = requested(&pg).await;
        let movement_id = Uuid::now_v7();
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: POSTED,
        };
        let rival = {
            let (tickets, sources, actor, id) =
                (pg.tickets(), pg.sources(), clerk(&pg), ticket.id());
            async move {
                UpdateTicketUseCase::new(tickets, sources)
                    .handle(&actor, plate_correction(id, "XYZ9A87"))
                    .await
                    .unwrap();
            }
        };

        let first = answer_posted(
            RacingTickets::new(pg.tickets(), rival),
            pg.company_id(),
            ticket.id(),
            movement_id,
            entry,
        )
        .await;

        assert!(is_conflict(&first));
        assert_eq!(inbox_rows(&pool).await, 0);
        let waiting = pg.stored(ticket.id()).await;
        assert_eq!(waiting.stock().status(), StockStatus::Requested);
        assert!(waiting.is_corrected());

        let retried = answer_posted(
            pg.tickets(),
            pg.company_id(),
            ticket.id(),
            movement_id,
            entry,
        )
        .await
        .unwrap()
        .unwrap();
        let again = answer_posted(
            pg.tickets(),
            pg.company_id(),
            ticket.id(),
            movement_id,
            entry,
        )
        .await
        .unwrap();

        assert_eq!(retried.stock().status(), StockStatus::Posted);
        assert!(again.is_none());
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.stock().movement_id(), Some(movement_id));
        assert_eq!(stored.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert_eq!(stored.corrections().len(), 1);
        assert_eq!(inbox_rows(&pool).await, 1);
        assert_eq!(
            actions(&pool, "weighing.ticket.apply_stock_result")
                .await
                .len(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn two_corrections_at_once_record_one_and_refuse_the_other(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        let rival = {
            let (tickets, sources, actor, id) =
                (pg.tickets(), pg.sources(), clerk(&pg), ticket.id());
            async move {
                UpdateTicketUseCase::new(tickets, sources)
                    .handle(
                        &actor,
                        UpdateTicketRequest {
                            scale_code: Some("48299".to_string()),
                            ..UpdateTicketRequest::new(id, "Código errado")
                        },
                    )
                    .await
                    .unwrap();
            }
        };

        let refused =
            UpdateTicketUseCase::new(RacingTickets::new(pg.tickets(), rival), pg.sources())
                .handle(&clerk(&pg), plate_correction(ticket.id(), "XYZ9A87"))
                .await;

        assert!(is_conflict(&refused));
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.corrections().len(), 1);
        assert_eq!(stored.corrections()[0].fields(), ["scale_code"]);
        assert_eq!(stored.tractor_plate().unwrap().as_str(), "ABC1D23");
        assert_eq!(actions(&pool, "weighing.ticket.update").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn two_approvals_at_once_ask_for_the_stock_once_and_refuse_the_other(pool: PgPool) {
        use crate::application::usecases::fixtures::owner;
        use crate::application::usecases::ticket::decide_manual::{
            DecideManualTicketRequest, DecideManualTicketUseCase, ManualTicketDecision,
        };
        use crate::infra::database::manual_ticket_tests::{create_waiting, manual};

        let pg = PgWorld::new(pool.clone()).await;
        let ticket = create_waiting(&pg, manual(&pg)).await;
        let request = |ticket: &Ticket| DecideManualTicketRequest {
            id: ticket.id(),
            version: ticket.version(),
            decision: ManualTicketDecision::Approve,
        };
        let rival = {
            let (tickets, sources, actor, request) = (
                pg.tickets(),
                pg.sources(),
                owner(pg.company_id()),
                request(&ticket),
            );
            async move {
                DecideManualTicketUseCase::new(tickets, sources)
                    .handle(&actor, request)
                    .await
                    .unwrap();
            }
        };

        let refused =
            DecideManualTicketUseCase::new(RacingTickets::new(pg.tickets(), rival), pg.sources())
                .handle(&owner(pg.company_id()), request(&ticket))
                .await;

        assert!(is_conflict(&refused));
        assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
        assert_eq!(
            actions(&pool, "weighing.ticket.manual_approved")
                .await
                .len(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removal_racing_the_stock_job_never_removes_a_ticket_in_the_stock(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        pg.link().await;
        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        let rival = {
            let pool = pg.pool.clone();
            async move {
                request_ticket_stock(
                    pool,
                    crate::infra::database::testing::open_months(),
                    crate::infra::database::testing::no_supplies(),
                    None,
                )
                .await
                .unwrap();
            }
        };

        let refused =
            RemoveTicketUseCase::new(RacingTickets::new(pg.tickets(), rival), pg.sources())
                .handle(
                    &clerk(&pg),
                    RemoveTicketRequest {
                        id: ticket.id(),
                        reason: "Ticket duplicado".to_string(),
                    },
                )
                .await;

        assert!(is_conflict(&refused));
        let stored = pg.stored(ticket.id()).await;
        assert!(!stored.is_removed());
        assert_eq!(stored.stock().status(), StockStatus::Requested);
        assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
        assert!(actions(&pool, "weighing.ticket.remove").await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_stock_job_leaves_a_ticket_a_user_changed_meanwhile_for_the_next_minute(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        pg.link().await;
        let rival = {
            let (tickets, sources, actor, id) =
                (pg.tickets(), pg.sources(), clerk(&pg), ticket.id());
            async move {
                UpdateTicketUseCase::new(tickets, sources)
                    .handle(&actor, plate_correction(id, "XYZ9A87"))
                    .await
                    .unwrap();
            }
        };

        let first = RequestTicketStockUseCase::new(
            RacingTickets::new(pg.tickets(), rival),
            alias_readers(&pool, crate::infra::database::testing::open_months()),
        )
        .handle(&system_caller(), RequestTicketStockRequest)
        .await
        .unwrap();

        assert!(first.data.is_empty());
        let waiting = pg.stored(ticket.id()).await;
        assert_eq!(waiting.stock().status(), StockStatus::AwaitingLinks);
        assert!(waiting.is_corrected());
        assert!(published::<TicketStockRequested>(&pool).await.is_empty());
        assert_eq!(
            request_ticket_stock(
                pool.clone(),
                crate::infra::database::testing::open_months(),
                crate::infra::database::testing::no_supplies(),
                None
            )
            .await
            .unwrap(),
            1
        );
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.stock().status(), StockStatus::Requested);
        assert_eq!(stored.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_arriving_for_a_scale_purged_meanwhile_is_a_conflict(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let rival = {
            let (scale, pool) = (pg.world.scale.clone(), pg.pool.clone());
            async move {
                PgScaleRepository::new(pool)
                    .purge(&scale, &action(scale.id()))
                    .await
                    .unwrap();
            }
        };

        let refused =
            RegisterTicketUseCase::new(RacingTickets::new(pg.tickets(), rival), pg.sources())
                .handle(
                    &integration(pg.company_id(), &["ticket:create"]),
                    pg.request(),
                )
                .await;

        assert!(is_conflict(&refused), "{:?}", refused.err());
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_ticket_id_sent_with_different_data_at_once_is_created_once(pool: PgPool) {
        let pg = Arc::new(PgWorld::new(pool.clone()).await);

        let tasks: Vec<_> = (0..6)
            .map(|index| {
                let pg = pg.clone();
                tokio::spawn(async move {
                    let mut request = pg.request();
                    request.gross_weight_kg += index;
                    RegisterTicketUseCase::new(pg.tickets(), pg.sources())
                        .handle(&integration(pg.company_id(), &["ticket:create"]), request)
                        .await
                })
            })
            .collect();
        let mut created = 0;
        for task in tasks {
            let result = task.await.unwrap();
            match &result {
                Ok(response) => created += usize::from(response.created),
                Err(_) if is_conflict(&result) => {}
                Err(other) => panic!("expected an update or a conflict, got {other:?}"),
            }
        }

        assert_eq!(created, 1);
        let counts: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.product_aliases),
                    (SELECT count(*) FROM weighing.participant_aliases),
                    (SELECT count(*) FROM weighing.discount_aliases)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(counts, (1, 1, 2, 1));
        assert_eq!(actions(&pool, "weighing.ticket.register").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn different_tickets_sharing_new_codes_at_once_create_each_code_once(pool: PgPool) {
        let pg = Arc::new(PgWorld::new(pool.clone()).await);

        let tasks: Vec<_> = (0..8)
            .map(|index| {
                let pg = pg.clone();
                tokio::spawn(async move {
                    let mut request = pg.request();
                    request.external_id = format!("{}", 9100 + index);
                    request.product.as_mut().unwrap().name = format!("SOJA {index}");
                    request.participants[0].name = format!("Magno {index}");
                    request.discounts[0].name = format!("Umidade {index}");
                    RegisterTicketUseCase::new(pg.tickets(), pg.sources())
                        .handle(&integration(pg.company_id(), &["ticket:create"]), request)
                        .await
                })
            })
            .collect();
        for task in tasks {
            assert!(task.await.unwrap().unwrap().created);
        }

        let counts: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.product_aliases),
                    (SELECT count(*) FROM weighing.participant_aliases),
                    (SELECT count(*) FROM weighing.discount_aliases)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(counts, (8, 1, 2, 1));
        let ticket_aliases: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT alias_id) FROM weighing.ticket_participants
             WHERE partner_type = 'producer'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(ticket_aliases, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_burst_of_imports_corrections_answers_and_jobs_ends_consistent(pool: PgPool) {
        let pg = Arc::new(PgWorld::new(pool.clone()).await);
        let mut tickets = Vec::new();
        for index in 0..10 {
            let mut request = pg.request();
            request.external_id = format!("{}", 3000 + index);
            tickets.push(pg.import(request).await.id());
        }
        pg.link().await;
        request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let movements: Vec<Uuid> = tickets.iter().map(|_| Uuid::now_v7()).collect();

        let mut tasks = Vec::new();
        for (index, id) in tickets.iter().copied().enumerate() {
            let (answering, correcting) = (pg.clone(), pg.clone());
            let movement_id = movements[index];
            tasks.push(tokio::spawn(async move {
                let entry = InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: POSTED,
                };
                for _ in 0..50 {
                    match answer_posted(
                        answering.tickets(),
                        answering.company_id(),
                        id,
                        movement_id,
                        entry,
                    )
                    .await
                    {
                        Ok(_) => return Ok(()),
                        Err(UseCaseError::Repository(RepositoryError::Conflict(_))) => continue,
                        Err(error) => return Err(format!("answer: {error:?}")),
                    }
                }
                Err("the answer never got through".to_string())
            }));
            tasks.push(tokio::spawn(async move {
                for _ in 0..50 {
                    match correct_plate(&correcting, id, "XYZ9A87").await {
                        Ok(_) => return Ok(()),
                        Err(UseCaseError::Repository(RepositoryError::Conflict(_))) => continue,
                        Err(error) => return Err(format!("correction: {error:?}")),
                    }
                }
                Err("the correction never got through".to_string())
            }));
        }
        for index in 0..10 {
            let importing = pg.clone();
            tasks.push(tokio::spawn(async move {
                let mut request = importing.request();
                request.external_id = format!("{}", 4000 + index);
                request.participants[0].name = format!("Magno {index}");
                RegisterTicketUseCase::new(importing.tickets(), importing.sources())
                    .handle(
                        &integration(importing.company_id(), &["ticket:create"]),
                        request,
                    )
                    .await
                    .map(|_| ())
                    .map_err(|error| format!("import: {error:?}"))
            }));
            let job = pool.clone();
            tasks.push(tokio::spawn(async move {
                request_ticket_stock(
                    job,
                    crate::infra::database::testing::open_months(),
                    crate::infra::database::testing::no_supplies(),
                    None,
                )
                .await
                .map(|_| ())
                .map_err(|error| format!("job: {error:?}"))
            }));
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }

        for (index, id) in tickets.iter().enumerate() {
            let stored = pg.stored(*id).await;
            assert_eq!(stored.stock().status(), StockStatus::Posted, "{index}");
            assert_eq!(
                stored.stock().movement_id(),
                Some(movements[index]),
                "{index}"
            );
            assert_eq!(stored.corrections().len(), 1, "{index}");
            assert_eq!(
                stored.tractor_plate().unwrap().as_str(),
                "XYZ9A87",
                "{index}"
            );
        }
        assert_eq!(inbox_rows(&pool).await, 10);
        let counts: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.participant_aliases),
                    (SELECT count(*) FROM weighing.ticket_stock WHERE stock_status = 'requested')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(counts.0, 20);
        assert_eq!(counts.1, 2);
        assert_eq!(counts.2, 10);
        assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 20);
    }

    async fn resend_racing(
        pg: &PgWorld,
        rival: impl std::future::Future<Output = ()> + Send + 'static,
        request: RegisterTicketRequest,
    ) -> Result<Ticket, UseCaseError> {
        RegisterTicketUseCase::new(RacingTickets::new(pg.tickets(), rival), pg.sources())
            .handle(&integration(pg.company_id(), &["ticket:create"]), request)
            .await
            .map(|response| response.data)
    }

    async fn scale_trail(pool: &PgPool, id: Uuid) -> (Option<String>, String, i64, i64) {
        sqlx::query_as(
            "SELECT t.last_sent_fingerprint,
                    (SELECT name FROM weighing.participant_aliases WHERE external_id = '15'),
                    (SELECT count(*) FROM weighing.product_aliases),
                    (SELECT count(*) FROM weighing.ticket_corrections WHERE user_id IS NULL)
             FROM weighing.tickets t WHERE t.id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    fn renaming_resend(pg: &PgWorld, scale_code: &str) -> RegisterTicketRequest {
        let mut request = pg.request();
        request.scale_code = scale_code.to_string();
        request.participants[0].name = "Outro Nome".to_string();
        if let Some(product) = request.product.as_mut() {
            product.external_id = "99".to_string();
        }
        request
    }

    #[sqlx::test(migrations = false)]
    async fn a_resend_racing_a_correction_is_refused_and_writes_nothing(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        let before = scale_trail(&pool, ticket.id()).await;
        let rival = {
            let (tickets, sources, actor, id) =
                (pg.tickets(), pg.sources(), clerk(&pg), ticket.id());
            async move {
                UpdateTicketUseCase::new(tickets, sources)
                    .handle(&actor, plate_correction(id, "XYZ9A87"))
                    .await
                    .unwrap();
            }
        };

        let refused = resend_racing(&pg, rival, renaming_resend(&pg, "48299")).await;

        assert!(is_conflict(&refused));
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.scale_code(), ticket.scale_code());
        assert_eq!(stored.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert_eq!(stored.corrections().len(), 1);
        assert!(stored.corrections()[0].user_id().is_some());
        assert_eq!(scale_trail(&pool, ticket.id()).await, before);
        assert_eq!(actions(&pool, "weighing.ticket.update").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_resend_racing_the_stock_job_never_changes_the_weight_of_a_ticket_in_the_stock(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        pg.link().await;
        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        let rival = {
            let pool = pg.pool.clone();
            async move {
                request_ticket_stock(
                    pool,
                    crate::infra::database::testing::open_months(),
                    crate::infra::database::testing::no_supplies(),
                    None,
                )
                .await
                .unwrap();
            }
        };
        let heavier = || {
            let mut request = pg.request();
            request.gross_weight_kg += 1_000;
            request
        };

        let refused = resend_racing(&pg, rival, heavier()).await;

        assert!(is_conflict(&refused));
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.stock().status(), StockStatus::Requested);
        assert_eq!(stored.gross_weight_kg(), ticket.gross_weight_kg());
        assert!(!stored.is_corrected());
        assert_eq!(stored.last_sent_fingerprint(), None);
        let retried = RegisterTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(&integration(pg.company_id(), &["ticket:create"]), heavier())
            .await;
        assert!(matches!(
            retried,
            Err(UseCaseError::Conflict {
                code: "ticket_in_stock",
                ..
            })
        ));
        let held = pg.stored(ticket.id()).await;
        assert_eq!(held.gross_weight_kg(), stored.gross_weight_kg());
        assert_eq!(held.stock(), stored.stock());
        assert_eq!(held.corrections(), stored.corrections());
        assert!(held.pending_scale_change().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn two_resends_at_once_record_one_and_refuse_the_other(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        let rival = {
            let (tickets, sources, company_id) = (pg.tickets(), pg.sources(), pg.company_id());
            let mut first = pg.request();
            first.scale_code = "48211".to_string();
            async move {
                RegisterTicketUseCase::new(tickets, sources)
                    .handle(&integration(company_id, &["ticket:create"]), first)
                    .await
                    .unwrap();
            }
        };

        let refused = resend_racing(&pg, rival, renaming_resend(&pg, "48299")).await;

        assert!(is_conflict(&refused));
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.scale_code(), "48211");
        assert_eq!(stored.corrections().len(), 1);
        assert_eq!(stored.corrections()[0].fields(), ["scale_code"]);
        let (fingerprint, name, products, by_scale) = scale_trail(&pool, ticket.id()).await;
        assert!(fingerprint.is_some());
        assert_eq!(name, "Magno");
        assert_eq!((products, by_scale), (1, 1));
        assert_eq!(actions(&pool, "weighing.ticket.update").await.len(), 1);
    }

    fn with_event(pg: &PgWorld, event_id: &str) -> RegisterTicketRequest {
        RegisterTicketRequest {
            event_id: Some(event_id.to_string()),
            ..pg.request()
        }
    }

    async fn event_count(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM weighing.scale_events")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_new_ticket_racing_its_own_event_answers_as_a_repeat(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let rival = {
            let (tickets, sources, company_id, request) = (
                pg.tickets(),
                pg.sources(),
                pg.company_id(),
                with_event(&pg, "e-3"),
            );
            async move {
                RegisterTicketUseCase::new(tickets, sources)
                    .handle(&integration(company_id, &["ticket:create"]), request)
                    .await
                    .unwrap();
            }
        };

        let ticket = resend_racing(&pg, rival, with_event(&pg, "e-3"))
            .await
            .unwrap();

        assert_eq!(pg.stored(ticket.id()).await, ticket);
        assert_eq!(event_count(&pool).await, 1);
        assert_eq!(actions(&pool, "weighing.ticket.register").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_resend_racing_its_own_event_answers_as_a_repeat_and_writes_once(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(with_event(&pg, "e-1")).await;
        let mut second = with_event(&pg, "e-2");
        second.scale_code = "48299".to_string();
        let rival = {
            let (tickets, sources, company_id, request) = (
                pg.tickets(),
                pg.sources(),
                pg.company_id(),
                RegisterTicketRequest {
                    scale_code: "48299".to_string(),
                    ..with_event(&pg, "e-2")
                },
            );
            async move {
                RegisterTicketUseCase::new(tickets, sources)
                    .handle(&integration(company_id, &["ticket:create"]), request)
                    .await
                    .unwrap();
            }
        };

        let updated = resend_racing(&pg, rival, second).await.unwrap();

        assert_eq!(updated.id(), ticket.id());
        assert_eq!(updated.scale_code(), "48299");
        assert_eq!(updated.corrections().len(), 1);
        assert_eq!(pg.stored(ticket.id()).await, updated);
        assert_eq!(event_count(&pool).await, 2);
        assert_eq!(actions(&pool, "weighing.ticket.update").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_event_is_found_only_in_its_company_and_the_purge_deletes_it(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(with_event(&pg, "e-1")).await;
        let repository = PgTicketRepository::new(pool.clone());

        let found = repository
            .find_event(pg.company_id(), ticket.scale_id(), "e-1")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(found.ticket_id, ticket.id());
        assert_eq!(found.event_id, "e-1");
        assert_eq!(found.fingerprint, ticket.sent_fingerprint());
        assert!(
            repository
                .find_event(Uuid::now_v7(), ticket.scale_id(), "e-1")
                .await
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            repository.record_event(&found, None).await,
            Err(RepositoryError::Conflict(_))
        ));
        let mut removed = ticket.clone();
        removed.remove_for_test();
        repository
            .save(&removed, &action(ticket.id()), &[])
            .await
            .unwrap();
        assert_eq!(event_count(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_event_stores_the_last_version_sent_with_the_ticket_or_nothing(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(with_event(&pg, "e-1")).await;
        let repository = PgTicketRepository::new(pool.clone());
        let event = |event_id: &str| ScaleEvent {
            scale_id: ticket.scale_id(),
            event_id: event_id.to_string(),
            ticket_id: ticket.id(),
            fingerprint: "f-2".to_string(),
        };
        let mut last = ticket.clone();
        assert!(last.mark_last_sent("f-2"));

        repository
            .record_event(&event("e-2"), Some(&last))
            .await
            .unwrap();

        assert_eq!(
            pg.stored(ticket.id()).await.last_sent_fingerprint(),
            Some("f-2")
        );
        assert!(matches!(
            repository.record_event(&event("e-3"), Some(&last)).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(event_count(&pool).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn an_event_matching_the_ticket_racing_a_user_edit_is_refused_and_the_retry_waits(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(with_event(&pg, "e-1")).await;
        UpdateTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(&clerk(&pg), plate_correction(ticket.id(), "XYZ9A87"))
            .await
            .unwrap();
        let corrected = pg.stored(ticket.id()).await;
        let matching = || RegisterTicketRequest {
            tractor_plate: Some("XYZ9A87".to_string()),
            ..with_event(&pg, "e-2")
        };
        let rival = {
            let (tickets, sources, actor, id) =
                (pg.tickets(), pg.sources(), clerk(&pg), ticket.id());
            async move {
                UpdateTicketUseCase::new(tickets, sources)
                    .handle(&actor, plate_correction(id, "ABC1D23"))
                    .await
                    .unwrap();
            }
        };

        let refused = resend_racing(&pg, rival, matching()).await;

        assert!(is_conflict(&refused));
        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.tractor_plate().unwrap().as_str(), "ABC1D23");
        assert_eq!(
            stored.last_sent_fingerprint(),
            corrected.last_sent_fingerprint()
        );
        assert_eq!(stored.corrections().len(), 2);
        assert_eq!(event_count(&pool).await, 1);

        let retried = RegisterTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(
                &integration(pg.company_id(), &["ticket:create"]),
                matching(),
            )
            .await;

        assert!(matches!(
            retried,
            Err(UseCaseError::Conflict {
                code: "ticket_in_stock",
                ..
            })
        ));
        let held = pg.stored(ticket.id()).await;
        assert_eq!(held.tractor_plate(), stored.tractor_plate());
        assert_eq!(held.corrections(), stored.corrections());
        assert_eq!(
            held.pending_scale_change().unwrap().changes()[0].field,
            "tractor_plate"
        );
        assert_eq!(event_count(&pool).await, 1);

        let back = RegisterTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(
                &integration(pg.company_id(), &["ticket:create"]),
                with_event(&pg, "e-3"),
            )
            .await
            .unwrap()
            .data;

        assert!(back.pending_scale_change().is_none());
        let settled = pg.stored(ticket.id()).await;
        assert!(settled.pending_scale_change().is_none());
        assert_eq!(settled.tractor_plate(), stored.tractor_plate());
        assert_eq!(settled.corrections(), stored.corrections());
        assert_eq!(settled.version(), back.version() + 1);
        assert_eq!(event_count(&pool).await, 2);
    }

    async fn refused(pool: &PgPool, table: &'static str, insert: &'static str) -> UseCaseError {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query(table).execute(&mut *conn).await.unwrap();
        let mut error = None;
        for _ in 0..2 {
            if let Err(refusal) = sqlx::query(insert).execute(&mut *conn).await {
                error = Some(refusal);
                break;
            }
        }
        UseCaseError::Repository(RepositoryError::from(error.unwrap()))
    }

    #[sqlx::test(migrations = false)]
    async fn a_check_violation_on_the_removals_is_not_retried_and_answers_500(pool: PgPool) {
        let error = refused(
            &pool,
            "CREATE TEMP TABLE removals (
               status INT CONSTRAINT ticket_scale_removals_status_check CHECK (status > 0)
             )",
            "INSERT INTO removals (status) VALUES (0)",
        )
        .await;

        assert!(!is_removal_race(&error));
        assert_eq!(
            axum::response::IntoResponse::into_response(error).status(),
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_unique_violation_on_a_removal_key_is_retried(pool: PgPool) {
        let open = refused(
            &pool,
            "CREATE TEMP TABLE open_removals (id INT CONSTRAINT ticket_scale_removals_open_key UNIQUE)",
            "INSERT INTO open_removals (id) VALUES (1)",
        )
        .await;
        let detected = refused(
            &pool,
            "CREATE TEMP TABLE detected_removals (
               id INT CONSTRAINT ticket_scale_removals_detected_key UNIQUE
             )",
            "INSERT INTO detected_removals (id) VALUES (1)",
        )
        .await;

        assert!(is_removal_race(&open));
        assert!(is_removal_race(&detected));
    }

    #[sqlx::test(migrations = false)]
    async fn a_deadlock_is_retried_and_no_other_refusal_of_a_lock_is(pool: PgPool) {
        let deadlock = refused(
            &pool,
            "SELECT 1",
            "DO $$ BEGIN RAISE EXCEPTION 'deadlock' USING ERRCODE = '40P01'; END $$",
        )
        .await;
        let lock_timeout = refused(
            &pool,
            "SELECT 1",
            "DO $$ BEGIN RAISE EXCEPTION 'timeout' USING ERRCODE = '55P03'; END $$",
        )
        .await;

        assert!(is_removal_race(&deadlock));
        assert!(!is_removal_race(&lock_timeout));
    }

    #[test]
    fn only_the_removal_keys_are_a_race() {
        let conflict =
            |name: &str| UseCaseError::Repository(RepositoryError::Conflict(name.to_string()));

        assert!(is_removal_race(&conflict("ticket_scale_removals_open_key")));
        assert!(is_removal_race(&conflict(
            "ticket_scale_removals_detected_key"
        )));
        assert!(!is_removal_race(&conflict(
            "ticket_scale_removals_ticket_id_fkey"
        )));
        assert!(!is_removal_race(&conflict(
            "weighing.ticket_scale_removals"
        )));
    }
}

#[cfg(test)]
mod resend_tests {
    use shared_kernel::UseCaseError;
    use shared_kernel::events::TicketStockRequested;
    use sqlx::PgPool;

    use super::*;
    use crate::application::usecases::fixtures::{decimal, integration, member};
    use crate::application::usecases::ticket::register::{
        ImportedDiscountRequest, ImportedParticipantRequest, RegisterTicketRequest,
        RegisterTicketUseCase,
    };
    use crate::application::usecases::ticket::update::UpdateTicketUseCase;
    use crate::application::usecases::ticket::update::{DiscountChoice, UpdateTicketRequest};
    use crate::enterprise::value_objects::correction_source::CorrectionSource;
    use crate::infra::database::queries::find_tickets;
    use crate::infra::database::testing::{PgWorld, action, actions, published};

    async fn send(
        pg: &PgWorld,
        request: RegisterTicketRequest,
    ) -> Result<(Ticket, bool), UseCaseError> {
        RegisterTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(&integration(pg.company_id(), &["ticket:create"]), request)
            .await
            .map(|response| (response.data, response.created))
    }

    async fn tables(pool: &PgPool) -> (i64, i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.product_aliases),
                    (SELECT count(*) FROM weighing.participant_aliases),
                    (SELECT count(*) FROM weighing.discount_aliases),
                    (SELECT count(*) FROM weighing.ticket_corrections)",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_resend_matching_no_version_waits_on_a_ticket_corrected_by_hand(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let first = pg.import(pg.request()).await;
        pg.link().await;
        let corrector = member(pg.company_id(), &["ticket:update"]);
        UpdateTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(
                &corrector,
                UpdateTicketRequest {
                    scale_code: Some("48299".to_string()),
                    tractor_plate: Some(None),
                    trailer_plates: Some(vec!["QWE4R56".to_string()]),
                    discounts: Some(vec![DiscountChoice {
                        alias_id: first.discounts()[0].alias_id(),
                        measured_value: Some(decimal("17.5")),
                        discount_percentage: Some(decimal("2.5")),
                        weight_kg: Decimal::from(450),
                    }]),
                    ..UpdateTicketRequest::new(first.id(), "Dados conferidos na balança")
                },
            )
            .await
            .unwrap();
        let corrected = pg.stored(first.id()).await;
        let current = || {
            let mut request = pg.request();
            request.scale_code = "48299".to_string();
            request.tractor_plate = None;
            request.trailer_plates = vec!["qwe-4r56".to_string()];
            request.discounts = vec![ImportedDiscountRequest {
                external_id: "1".to_string(),
                name: "Umidade".to_string(),
                measured_value: Some(decimal("17.500")),
                discount_percentage: Some(decimal("2.5")),
                weight_kg: Decimal::from(450),
            }];
            request
        };
        let mut neither = current();
        neither.discounts[0].weight_kg = Decimal::from(451);
        let mut half = pg.request();
        half.scale_code = "48299".to_string();
        let before = tables(&pool).await;

        for repeated in [pg.request(), current(), half] {
            let answered = send(&pg, repeated).await.unwrap();
            assert_eq!(answered, (corrected.clone(), false));
        }
        assert_eq!(tables(&pool).await, before);

        let other = || {
            let mut other = current();
            other.tractor_plate = Some("XYZ9A88".to_string());
            other.trailer_plates = vec!["AAA1B22".to_string()];
            other.discounts[0].weight_kg = Decimal::from(451);
            other
        };
        let requested = published::<TicketStockRequested>(&pool).await.len();
        let refused = send(&pg, neither).await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Conflict {
                code: "ticket_in_stock",
                ..
            })
        ));
        let held = pg.stored(first.id()).await;
        assert_eq!(held.discounts(), corrected.discounts());
        assert_eq!(held.corrections(), corrected.corrections());
        assert!(held.pending_scale_change().is_some());
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'rejected', stock_rejection = 'insufficient_stock'
             WHERE ticket_id = $1",
        )
        .bind(first.id())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE weighing.ticket_scale_changes SET status = 'superseded' WHERE ticket_id = $1",
        )
        .bind(first.id())
        .execute(&pool)
        .await
        .unwrap();

        let waits = async || {
            matches!(
                send(&pg, other()).await,
                Err(UseCaseError::Conflict {
                    code: "ticket_in_stock",
                    ..
                })
            )
        };
        assert!(waits().await);
        let stored = pg.stored(first.id()).await;
        assert_eq!(stored.scale_code(), "48299");
        assert!(stored.tractor_plate().is_none());
        assert_eq!(stored.trailer_plates()[0].as_str(), "QWE4R56");
        assert_eq!(stored.discounts()[0].weight_kg(), Decimal::from(450));
        assert_eq!(stored.pending_scale_change().unwrap().changes().len(), 3);
        assert_eq!(stored.stock().status(), StockStatus::Rejected);
        let corrections = stored.corrections();
        assert_eq!(corrections.len(), 1);
        assert!(corrections[0].user_id().is_some());
        assert!(waits().await);
        assert_eq!(pg.stored(first.id()).await, stored);
        assert_eq!(
            published::<TicketStockRequested>(&pool).await.len(),
            requested
        );
        assert_eq!(actions(&pool, "weighing.ticket.register").await.len(), 1);
        assert_eq!(actions(&pool, "weighing.ticket.update").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_driver_and_a_carrier_sent_alone_are_stored_beside_a_corrected_weight(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut before = pg.request();
        before.participants.truncate(1);
        let ticket = pg.import(before).await;
        UpdateTicketUseCase::new(pg.tickets(), pg.sources())
            .handle(
                &member(pg.company_id(), &["ticket:update"]),
                UpdateTicketRequest {
                    gross_weight_kg: Some(32_500),
                    ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
                },
            )
            .await
            .unwrap();
        let with_transport = || {
            let mut request = pg.request();
            request.participants.push(ImportedParticipantRequest {
                partner_type: "carrier".to_string(),
                external_id: "9".to_string(),
                name: "Transportadora Exemplo".to_string(),
            });
            request
        };

        send(&pg, with_transport()).await.unwrap();

        let stored = pg.stored(ticket.id()).await;
        assert_eq!(stored.gross_weight_kg(), 32_500);
        let name = |role| stored.participant(role).and_then(Participant::name);
        assert_eq!(name(PartnerType::Driver), Some("José"));
        assert_eq!(name(PartnerType::Carrier), Some("Transportadora Exemplo"));
        assert!(stored.scale_changes().is_empty());
        assert_eq!(
            stored.corrections().last().unwrap().source(),
            CorrectionSource::ScaleTransport
        );
        let rows = tables(&pool).await;
        send(&pg, with_transport()).await.unwrap();
        assert_eq!(tables(&pool).await, rows);
        assert_eq!(pg.stored(ticket.id()).await, stored);

        sqlx::query(
            "UPDATE weighing.participant_aliases SET partner_id = $1 WHERE partner_type = 'carrier'",
        )
        .bind(pg.world.joao)
        .execute(&pool)
        .await
        .unwrap();
        let found = find_tickets(&pool, pg.company_id(), &[ticket.id()])
            .await
            .unwrap();
        assert_eq!(found[0].carrier_id, Some(pg.world.joao));
    }

    #[sqlx::test(migrations = false)]
    async fn a_resend_never_asks_the_stock_again_whatever_the_status(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let first = pg.import(pg.request()).await;
        pg.link().await;
        crate::infra::jobs::request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();

        let again = send(&pg, pg.request()).await.unwrap();
        let requested = published::<TicketStockRequested>(&pool).await;

        assert!(!again.1);
        assert_eq!(again.0.id(), first.id());
        assert_eq!(requested.len(), 1);
        assert_eq!(
            pg.stored(first.id()).await.stock().status(),
            StockStatus::Requested
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_resend_of_a_removed_ticket_always_conflicts(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let first = pg.import(pg.request()).await;
        let mut removed = first.clone();
        removed.remove_for_test();
        pg.tickets()
            .save(&removed, &action(first.id()), &[])
            .await
            .unwrap();

        let refused = send(&pg, pg.request()).await;

        match refused {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "ticket_conflict");
                assert_eq!(
                    message,
                    "Este ticket foi removido do sistema e não pode ser recebido de novo."
                );
            }
            other => panic!("expected ticket_conflict, got {:?}", other.err()),
        }
    }
}

#[cfg(test)]
mod listing_tests {
    use sqlx::PgPool;

    use super::*;
    use crate::infra::database::testing::PgWorld;

    #[sqlx::test(migrations = false)]
    async fn tickets_weighed_at_the_same_moment_page_without_repeating_or_vanishing(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        let mut expected = Vec::new();
        for index in 0..5 {
            let mut request = pg.request();
            request.external_id = format!("{}", 6000 + index);
            expected.push(pg.import(request).await.id());
        }
        expected.sort();
        expected.reverse();

        let mut listed = Vec::new();
        for page in 1..=3 {
            let found = pg
                .tickets()
                .list(
                    pg.company_id(),
                    &TicketFilter::default(),
                    &PageRequest::new(Some(page), Some(2)).unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(found.total, 5);
            listed.extend(found.items.iter().map(Ticket::id));
        }

        assert_eq!(listed, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn the_list_filters_by_the_product_code_a_ticket_was_weighed_with(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        let soy = pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        request.product = Some(
            crate::application::usecases::ticket::register::ImportedCodeRequest {
                external_id: "4".to_string(),
                name: "MILHO".to_string(),
            },
        );
        let corn = pg.import(request).await;
        let mut without = pg.request();
        without.external_id = "9003".to_string();
        without.product = None;
        pg.import(without).await;
        let soy_alias = soy.product().unwrap().alias_id();
        let corn_alias = corn.product().unwrap().alias_id();

        let ids = |alias: Uuid| {
            let tickets = pg.tickets();
            let company_id = pg.company_id();
            async move {
                tickets
                    .list(
                        company_id,
                        &TicketFilter {
                            product_alias_id: Some(alias),
                            ..TicketFilter::default()
                        },
                        &PageRequest::new(None, None).unwrap(),
                    )
                    .await
                    .unwrap()
                    .items
                    .iter()
                    .map(Ticket::id)
                    .collect::<Vec<_>>()
            }
        };

        assert_eq!(ids(soy_alias).await, [soy.id()]);
        assert_eq!(ids(corn_alias).await, [corn.id()]);
        assert!(ids(Uuid::now_v7()).await.is_empty());
    }
}
