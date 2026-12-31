use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::corrupt;
use super::discount_alias_repository::DiscountAliasRow;
use super::participant_alias_repository::ParticipantAliasRow;
use super::product_alias_repository::ProductAliasRow;
use crate::application::repositories::traits::ticket_repository::{
    DuplicateMatch, Duplicates, ManualChoices, TicketAliases,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::manual_discount::ManualDiscountKind;
use crate::enterprise::value_objects::manual_ticket::{
    MANUAL_OWN_STOCK_CODE, ManualApproval, ManualDecision, ManualReason, ManualTicketData,
    SourceDocument,
};
use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::plate::Plate;

const DUPLICATE_MATCHES: i64 = 5;

pub async fn next_number(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "INSERT INTO weighing.manual_ticket_counters (company_id, last_number) VALUES ($1, 1)
         ON CONFLICT (company_id) DO UPDATE
         SET last_number = manual_ticket_counters.last_number + 1
         RETURNING last_number",
    )
    .bind(company_id)
    .fetch_one(&mut *conn)
    .await?)
}

pub async fn resolve_manual(
    conn: &mut PgConnection,
    scale_id: Uuid,
    choices: &ManualChoices,
) -> Result<TicketAliases, RepositoryError> {
    let now = Utc::now();
    let mut product = None;
    if let Some(product_id) = choices.product_id {
        let product_code = product_id.to_string();
        sqlx::query(
            "INSERT INTO weighing.product_aliases AS a
               (id, company_id, scale_id, external_id, name, normalized_name, product_id, created_at)
             VALUES ($1, $2, $3, $4, NULL, '', $5, $6)
             ON CONFLICT (scale_id, external_id) DO UPDATE
             SET product_id = a.product_id",
        )
        .bind(Uuid::now_v7())
        .bind(choices.company_id)
        .bind(scale_id)
        .bind(&product_code)
        .bind(product_id)
        .bind(now)
        .execute(&mut *conn)
        .await?;
        product = sqlx::query_as::<_, ProductAliasRow>(
            "SELECT id, company_id, scale_id, external_id, name, product_id, no_stock, created_at
             FROM weighing.product_aliases
             WHERE scale_id = $1 AND external_id = $2 AND company_id = $3",
        )
        .bind(scale_id)
        .bind(&product_code)
        .bind(choices.company_id)
        .fetch_optional(&mut *conn)
        .await?
        .map(ProductAliasRow::into_alias)
        .transpose()?;
    }

    let mut wanted: Vec<(&'static str, String, Option<Uuid>, bool)> = choices
        .partners
        .iter()
        .map(|(partner_type, partner_id)| {
            (
                partner_type.as_str(),
                partner_id.to_string(),
                Some(*partner_id),
                false,
            )
        })
        .collect();
    if choices.own_stock {
        wanted.push(("producer", MANUAL_OWN_STOCK_CODE.to_string(), None, true));
    }
    wanted.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
    let mut participants = Vec::new();
    if !wanted.is_empty() {
        let types: Vec<&str> = wanted.iter().map(|entry| entry.0).collect();
        let codes: Vec<&str> = wanted.iter().map(|entry| entry.1.as_str()).collect();
        sqlx::query(
            "INSERT INTO weighing.participant_aliases AS a
               (id, company_id, scale_id, partner_type, external_id, name, normalized_name,
                partner_id, own_stock, created_at)
             SELECT c.id, $1, $2, c.partner_type, c.external_id, NULL, '', c.partner_id,
                    c.own_stock, $8
             FROM UNNEST($3::uuid[], $4::text[], $5::text[], $6::uuid[], $7::boolean[])
               WITH ORDINALITY AS c (id, partner_type, external_id, partner_id, own_stock,
                                     position)
             ORDER BY c.position
             ON CONFLICT (scale_id, partner_type, external_id) DO UPDATE
             SET partner_id = a.partner_id",
        )
        .bind(choices.company_id)
        .bind(scale_id)
        .bind(wanted.iter().map(|_| Uuid::now_v7()).collect::<Vec<_>>())
        .bind(&types)
        .bind(&codes)
        .bind(wanted.iter().map(|entry| entry.2).collect::<Vec<_>>())
        .bind(wanted.iter().map(|entry| entry.3).collect::<Vec<_>>())
        .bind(now)
        .execute(&mut *conn)
        .await?;
        participants = sqlx::query_as::<_, ParticipantAliasRow>(
            "SELECT id, company_id, scale_id, partner_type, external_id, name, partner_id,
                    own_stock, created_at
             FROM weighing.participant_aliases
             WHERE scale_id = $1 AND company_id = $4
               AND (partner_type, external_id) IN (SELECT * FROM UNNEST($2::text[], $3::text[]))",
        )
        .bind(scale_id)
        .bind(&types)
        .bind(&codes)
        .bind(choices.company_id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(ParticipantAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
    }
    let mut kinds = choices.discounts.clone();
    kinds.sort_by_key(|kind| kind.code());
    let mut discounts = Vec::new();
    if !kinds.is_empty() {
        let codes: Vec<&str> = kinds.iter().map(|kind| kind.code()).collect();
        sqlx::query(
            "INSERT INTO weighing.discount_aliases AS a
               (id, company_id, scale_id, external_id, name, normalized_name, moisture, impurity,
                created_at)
             SELECT c.id, $1, $2, c.external_id, c.name, c.normalized_name, c.moisture,
                    c.impurity, $9
             FROM UNNEST($3::uuid[], $4::text[], $5::text[], $6::text[], $7::boolean[],
                         $8::boolean[])
               WITH ORDINALITY AS c (id, external_id, name, normalized_name, moisture, impurity,
                                     position)
             ORDER BY c.position
             ON CONFLICT (scale_id, external_id) DO UPDATE SET name = a.name",
        )
        .bind(choices.company_id)
        .bind(scale_id)
        .bind(kinds.iter().map(|_| Uuid::now_v7()).collect::<Vec<_>>())
        .bind(&codes)
        .bind(kinds.iter().map(|kind| kind.label()).collect::<Vec<_>>())
        .bind(
            kinds
                .iter()
                .map(|kind| NormalizedName::new(kind.label()).as_str().to_string())
                .collect::<Vec<_>>(),
        )
        .bind(
            kinds
                .iter()
                .map(|kind| *kind == ManualDiscountKind::Moisture)
                .collect::<Vec<_>>(),
        )
        .bind(
            kinds
                .iter()
                .map(|kind| *kind == ManualDiscountKind::Impurity)
                .collect::<Vec<_>>(),
        )
        .bind(now)
        .execute(&mut *conn)
        .await?;
        discounts = sqlx::query_as::<_, DiscountAliasRow>(
            "SELECT id, company_id, scale_id, external_id, name, moisture, impurity, created_at
             FROM weighing.discount_aliases
             WHERE scale_id = $1 AND external_id = ANY($2) AND company_id = $3",
        )
        .bind(scale_id)
        .bind(&codes)
        .bind(choices.company_id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
    }
    Ok(TicketAliases {
        product,
        participants,
        discounts,
    })
}

pub async fn insert_manual(
    conn: &mut PgConnection,
    ticket: &Ticket,
) -> Result<(), RepositoryError> {
    let Some(manual) = ticket.manual() else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO weighing.manual_tickets
           (ticket_id, company_id, number, reason, reason_text, source_document,
            source_document_key, created_by_user_id, via_assistant, approval_required,
            approval_decided_at, approval_decided_by_user_id, approval_refusal_reason)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(ticket.id())
    .bind(ticket.company_id())
    .bind(manual.number)
    .bind(manual.reason.code())
    .bind(manual.reason.text())
    .bind(manual.source_document.as_ref().map(SourceDocument::text))
    .bind(manual.source_document.as_ref().map(SourceDocument::key))
    .bind(manual.created_by_user_id)
    .bind(manual.via_assistant)
    .bind(manual.approval.is_required())
    .bind(manual.approval.decision().map(|decision| decision.at))
    .bind(manual.approval.decision().map(|decision| decision.user_id))
    .bind(manual.approval.refusal_reason())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn update_manual(
    conn: &mut PgConnection,
    ticket: &Ticket,
) -> Result<(), RepositoryError> {
    let Some(manual) = ticket.manual() else {
        return Ok(());
    };
    sqlx::query(
        "UPDATE weighing.manual_tickets m
         SET source_document = $3, source_document_key = $4, approval_decided_at = $5,
             approval_decided_by_user_id = $6, approval_refusal_reason = $7,
             approval_required = $8
         FROM weighing.tickets t
         WHERE m.ticket_id = $1 AND t.id = m.ticket_id AND t.company_id = $2
           AND (m.source_document IS DISTINCT FROM $3
                OR m.source_document_key IS DISTINCT FROM $4
                OR m.approval_decided_at IS DISTINCT FROM $5
                OR m.approval_decided_by_user_id IS DISTINCT FROM $6
                OR m.approval_refusal_reason IS DISTINCT FROM $7
                OR m.approval_required IS DISTINCT FROM $8)",
    )
    .bind(ticket.id())
    .bind(ticket.company_id())
    .bind(manual.source_document.as_ref().map(SourceDocument::text))
    .bind(manual.source_document.as_ref().map(SourceDocument::key))
    .bind(manual.approval.decision().map(|decision| decision.at))
    .bind(manual.approval.decision().map(|decision| decision.user_id))
    .bind(manual.approval.refusal_reason())
    .bind(manual.approval.is_required())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct ManualRow {
    ticket_id: Uuid,
    number: i64,
    reason: String,
    reason_text: Option<String>,
    source_document: Option<String>,
    source_document_key: Option<String>,
    created_by_user_id: Uuid,
    via_assistant: bool,
    approval_required: bool,
    approval_decided_at: Option<DateTime<Utc>>,
    approval_decided_by_user_id: Option<Uuid>,
    approval_refusal_reason: Option<String>,
}

pub async fn load_manual(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, ManualTicketData>, RepositoryError> {
    let rows: Vec<ManualRow> = sqlx::query_as(
        "SELECT m.ticket_id, m.number, m.reason, m.reason_text, m.source_document,
                m.source_document_key, m.created_by_user_id, m.via_assistant,
                m.approval_required, m.approval_decided_at, m.approval_decided_by_user_id,
                m.approval_refusal_reason
         FROM weighing.manual_tickets m
         JOIN weighing.tickets t ON t.id = m.ticket_id AND t.company_id = $1
         WHERE m.ticket_id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            let source_document = match (row.source_document, row.source_document_key) {
                (Some(text), Some(key)) => Some(SourceDocument::restore(text, key)),
                _ => None,
            };
            let decision = row
                .approval_decided_at
                .zip(row.approval_decided_by_user_id)
                .map(|(at, user_id)| ManualDecision { at, user_id });
            Ok((
                row.ticket_id,
                ManualTicketData {
                    number: row.number,
                    reason: ManualReason::restore(&row.reason, row.reason_text).map_err(corrupt)?,
                    source_document,
                    created_by_user_id: row.created_by_user_id,
                    via_assistant: row.via_assistant,
                    approval: ManualApproval::restore(
                        row.approval_required,
                        decision,
                        row.approval_refusal_reason,
                    ),
                },
            ))
        })
        .collect()
}

pub async fn duplicates(
    conn: &mut PgConnection,
    company_id: Uuid,
    direction: Direction,
    plate: &Plate,
    day: NaiveDate,
) -> Result<Duplicates, RepositoryError> {
    let rows: Vec<(Uuid, String, bool, DateTime<Utc>, i64)> = sqlx::query_as(
        "SELECT t.id, t.scale_code, s.kind = 'manual', t.second_weighing_at,
                count(*) OVER () AS total
         FROM weighing.tickets t
         JOIN weighing.scales s ON s.id = t.scale_id
         WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.direction = $2
           AND t.tractor_plate = $3
           AND t.second_weighing_at >= ($4::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND t.second_weighing_at
               < (($4::date + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo')
         ORDER BY t.second_weighing_at, t.id
         LIMIT $5",
    )
    .bind(company_id)
    .bind(direction.as_str())
    .bind(plate.as_str())
    .bind(day)
    .bind(DUPLICATE_MATCHES)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Duplicates {
        count: rows.first().map_or(0, |row| row.4),
        matches: rows
            .into_iter()
            .map(|(id, code, manual, second_weighing_at, _)| DuplicateMatch {
                id,
                code,
                manual,
                second_weighing_at,
            })
            .collect(),
    })
}
