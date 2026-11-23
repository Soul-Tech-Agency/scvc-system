use std::collections::HashMap;
use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::{
    AlertEffects, AlertGroup, Outcome, Refusal, Registered, TicketFilter, TicketFinish,
    TicketGroup, TicketRepository, TicketTotals,
};
use crate::enterprise::entities::ticket::TicketParts;
use crate::enterprise::entities::{
    Discount, Participant, ParticipantLink, StockLinks, Ticket, TicketDraft, TicketProduct,
    TicketStock,
};
use crate::enterprise::value_objects::{Direction, Plate, StockStatus, normalize_name};

const REGISTER_ATTEMPTS: usize = 3;

#[derive(FromRow)]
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
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    stock_status: String,
    stock_movement_id: Option<Uuid>,
    stock_rejection: Option<String>,
    harvest_id: Option<Uuid>,
    alerted_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct ProductRow {
    ticket_id: Uuid,
    alias_id: Uuid,
    external_id: String,
    name: String,
    product_id: Option<Uuid>,
}

#[derive(FromRow)]
struct ParticipantRow {
    ticket_id: Uuid,
    partner_type: String,
    alias_id: Uuid,
    external_id: String,
    name: String,
    partner_id: Option<Uuid>,
    own_stock: bool,
}

#[derive(FromRow)]
struct DiscountRow {
    ticket_id: Uuid,
    alias_id: Uuid,
    external_id: String,
    name: String,
    measured_value: Option<Decimal>,
    discount_percentage: Option<Decimal>,
    weight_kg: i32,
}

#[derive(FromRow)]
struct AliasLinkRow {
    id: Uuid,
    linked_id: Option<Uuid>,
    own_stock: bool,
}

#[derive(FromRow)]
struct TicketGroupRow {
    direction: String,
    third_party: bool,
    product_id: Option<Uuid>,
    count: i64,
    net_weight_kg: i64,
}

#[derive(FromRow)]
struct AttentionRow {
    stock_status: String,
    count: i64,
}

#[derive(FromRow)]
struct AlertRow {
    company_id: Uuid,
    scale_id: Uuid,
    name: String,
    responsible_user_id: Uuid,
    ticket_ids: Vec<Uuid>,
}

macro_rules! ticket_columns {
    () => {
        "SELECT t.id, t.company_id, t.scale_id, t.external_id, t.scale_code, t.direction,
       t.tare_weight_kg, t.gross_weight_kg, t.first_weighing_at, t.second_weighing_at,
       t.tractor_plate, t.trailer_plates, t.third_party, t.sent_fingerprint, t.created_at, t.deleted_at,
       s.stock_status, s.stock_movement_id, s.stock_rejection, s.harvest_id, s.alerted_at
FROM weighing.tickets t
JOIN weighing.ticket_stock s ON s.company_id = t.company_id AND s.ticket_id = t.id "
    };
}

macro_rules! ticket_filter {
    () => {
        "WHERE t.company_id = $1 AND t.deleted_at IS NULL
  AND ($2::UUID IS NULL OR t.scale_id = $2)
  AND ($3::TIMESTAMPTZ IS NULL OR t.second_weighing_at >= $3)
  AND ($4::TIMESTAMPTZ IS NULL OR t.second_weighing_at < $4)
  AND ($5::TEXT IS NULL OR t.scale_code = $5)
  AND ($6::TEXT IS NULL OR t.direction = $6)
  AND ($7::TEXT[] IS NULL OR s.stock_status = ANY($7))
  AND ($8::UUID IS NULL OR EXISTS (
    SELECT 1 FROM weighing.ticket_products p
    WHERE p.company_id = t.company_id AND p.ticket_id = t.id AND p.alias_id = $8))
  AND ($9::UUID IS NULL OR EXISTS (
    SELECT 1 FROM weighing.ticket_participants p
    WHERE p.company_id = t.company_id AND p.ticket_id = t.id AND p.alias_id = $9))
  AND ($10::UUID IS NULL OR EXISTS (
    SELECT 1 FROM weighing.ticket_products p
    JOIN weighing.product_aliases a ON a.company_id = p.company_id AND a.id = p.alias_id
    WHERE p.company_id = t.company_id AND p.ticket_id = t.id AND a.product_id = $10))
  AND ($11::UUID IS NULL OR EXISTS (
    SELECT 1 FROM weighing.ticket_participants p
    JOIN weighing.participant_aliases a ON a.company_id = p.company_id AND a.id = p.alias_id
    WHERE p.company_id = t.company_id AND p.ticket_id = t.id AND a.partner_id = $11
      AND ($12::TEXT IS NULL OR p.partner_type = $12))) "
    };
}

const FIND: &str = concat!(
    ticket_columns!(),
    "WHERE t.company_id = $1 AND t.id = $2 AND ($3 OR t.deleted_at IS NULL)"
);

const FIND_BY_EXTERNAL: &str = concat!(
    ticket_columns!(),
    "WHERE t.company_id = $1 AND t.scale_id = $2 AND t.external_id = $3"
);

const LIST: &str = concat!(
    ticket_columns!(),
    ticket_filter!(),
    "ORDER BY t.second_weighing_at DESC, t.id DESC LIMIT $13 OFFSET $14"
);

const COUNT: &str = concat!(
    "SELECT count(*) FROM weighing.tickets t
JOIN weighing.ticket_stock s ON s.company_id = t.company_id AND s.ticket_id = t.id ",
    ticket_filter!()
);

const TODAY_GROUPS: &str = "
SELECT t.direction, t.third_party, pa.product_id,
       count(*)::BIGINT AS count, coalesce(sum(t.net_weight_kg), 0)::BIGINT AS net_weight_kg
FROM weighing.tickets t
LEFT JOIN weighing.ticket_products tp ON tp.company_id = t.company_id AND tp.ticket_id = t.id
LEFT JOIN weighing.product_aliases pa ON pa.company_id = tp.company_id AND pa.id = tp.alias_id
WHERE t.company_id = $1 AND t.deleted_at IS NULL
  AND t.second_weighing_at >= $2 AND t.second_weighing_at < $3
GROUP BY t.direction, t.third_party, pa.product_id";

const NEEDS_ATTENTION: &str = "
SELECT s.stock_status, count(*)::BIGINT AS count
FROM weighing.ticket_stock s
JOIN weighing.tickets t ON t.company_id = s.company_id AND t.id = s.ticket_id
WHERE s.company_id = $1 AND (s.stock_status = 'awaiting_links' OR s.stock_status = 'rejected')
  AND t.deleted_at IS NULL
GROUP BY s.stock_status";

const PRODUCTS: &str = "
SELECT p.ticket_id, p.alias_id, a.external_id, p.name, a.product_id
FROM weighing.ticket_products p
JOIN weighing.product_aliases a ON a.company_id = p.company_id AND a.id = p.alias_id
WHERE p.company_id = $1 AND p.ticket_id = ANY($2)";

const PARTICIPANTS: &str = "
SELECT p.ticket_id, p.partner_type, p.alias_id, a.external_id, p.name, a.partner_id, a.own_stock
FROM weighing.ticket_participants p
JOIN weighing.participant_aliases a ON a.company_id = p.company_id AND a.id = p.alias_id
WHERE p.company_id = $1 AND p.ticket_id = ANY($2)
ORDER BY p.ticket_id, p.partner_type";

const DISCOUNTS: &str = "
SELECT d.ticket_id, d.alias_id, a.external_id, d.name, d.measured_value, d.discount_percentage, d.weight_kg
FROM weighing.ticket_discounts d
JOIN weighing.discount_aliases a ON a.company_id = d.company_id AND a.id = d.alias_id
WHERE d.company_id = $1 AND d.ticket_id = ANY($2)
ORDER BY d.ticket_id, a.external_id";

const LOCK_SCALE: &str = "
SELECT id FROM weighing.scales
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL
FOR SHARE";

const INSERT_TICKET: &str = "
INSERT INTO weighing.tickets (id, company_id, scale_id, external_id, scale_code, direction,
  tare_weight_kg, gross_weight_kg, discount_weight_kg, first_weighing_at, second_weighing_at,
  tractor_plate, trailer_plates, third_party, sent_fingerprint, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, NULL)
ON CONFLICT (scale_id, external_id) DO NOTHING";

const UPSERT_PRODUCT_ALIAS: &str = "
INSERT INTO weighing.product_aliases (id, company_id, scale_id, external_id, name, normalized_name, product_id, created_at)
VALUES ($1, $2, $3, $4, $5, $6, NULL, $7)
ON CONFLICT (scale_id, external_id) DO UPDATE
  SET name = EXCLUDED.name, normalized_name = EXCLUDED.normalized_name
  WHERE product_aliases.name IS DISTINCT FROM EXCLUDED.name";

const READ_PRODUCT_ALIAS: &str = "
SELECT id, product_id AS linked_id, false AS own_stock
FROM weighing.product_aliases WHERE scale_id = $1 AND external_id = $2";

const UPSERT_PARTICIPANT_ALIAS: &str = "
INSERT INTO weighing.participant_aliases (id, company_id, scale_id, partner_type, external_id, name, normalized_name, partner_id, own_stock, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, false, $8)
ON CONFLICT (scale_id, partner_type, external_id) DO UPDATE
  SET name = EXCLUDED.name, normalized_name = EXCLUDED.normalized_name
  WHERE participant_aliases.name IS DISTINCT FROM EXCLUDED.name";

const READ_PARTICIPANT_ALIAS: &str = "
SELECT id, partner_id AS linked_id, own_stock
FROM weighing.participant_aliases WHERE scale_id = $1 AND partner_type = $2 AND external_id = $3";

const UPSERT_DISCOUNT_ALIAS: &str = "
INSERT INTO weighing.discount_aliases (id, company_id, scale_id, external_id, name, normalized_name, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT (scale_id, external_id) DO UPDATE
  SET name = EXCLUDED.name, normalized_name = EXCLUDED.normalized_name
  WHERE discount_aliases.name IS DISTINCT FROM EXCLUDED.name";

const READ_DISCOUNT_ALIAS: &str =
    "SELECT id FROM weighing.discount_aliases WHERE scale_id = $1 AND external_id = $2";

const INSERT_PRODUCT: &str = "
INSERT INTO weighing.ticket_products (ticket_id, company_id, name, alias_id) VALUES ($1, $2, $3, $4)";

const INSERT_PARTICIPANT: &str = "
INSERT INTO weighing.ticket_participants (ticket_id, company_id, partner_type, name, alias_id)
VALUES ($1, $2, $3, $4, $5)";

const INSERT_DISCOUNT: &str = "
INSERT INTO weighing.ticket_discounts (ticket_id, company_id, alias_id, name, measured_value, discount_percentage, weight_kg)
VALUES ($1, $2, $3, $4, $5, $6, $7)";

const INSERT_STOCK: &str = "
INSERT INTO weighing.ticket_stock (ticket_id, company_id, stock_status, stock_movement_id, stock_rejection, harvest_id, alerted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)";

const SHARE_TICKET: &str = "
SELECT id FROM weighing.tickets
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL
FOR SHARE";

const UPDATE_STOCK: &str = "
UPDATE weighing.ticket_stock s
SET stock_status = $3, stock_movement_id = $4, stock_rejection = $5, harvest_id = $6, alerted_at = $7
FROM weighing.tickets t
WHERE s.company_id = $1 AND s.ticket_id = $2 AND s.stock_status = $8
  AND t.company_id = s.company_id AND t.id = s.ticket_id AND t.deleted_at IS NULL";

const LOCK_TICKET: &str = "
SELECT s.stock_status
FROM weighing.tickets t
JOIN weighing.ticket_stock s ON s.company_id = t.company_id AND s.ticket_id = t.id
WHERE t.company_id = $1 AND t.id = $2 AND ($3 OR t.deleted_at IS NULL)
FOR UPDATE OF t";

const REMOVE: &str =
    "UPDATE weighing.tickets SET deleted_at = $3 WHERE company_id = $1 AND id = $2";

const DELETE: &str = "DELETE FROM weighing.tickets WHERE company_id = $1 AND id = $2";

const READY_FOR_STOCK: &str = "
SELECT t.company_id, t.id
FROM weighing.ticket_stock s
JOIN weighing.tickets t ON t.company_id = s.company_id AND t.id = s.ticket_id
JOIN weighing.ticket_products tp ON tp.company_id = t.company_id AND tp.ticket_id = t.id
JOIN weighing.product_aliases pa ON pa.company_id = tp.company_id AND pa.id = tp.alias_id
JOIN weighing.ticket_participants pp
  ON pp.company_id = t.company_id AND pp.ticket_id = t.id AND pp.partner_type = 'producer'
JOIN weighing.participant_aliases ppa ON ppa.company_id = pp.company_id AND ppa.id = pp.alias_id
WHERE s.stock_status = 'awaiting_links' AND t.deleted_at IS NULL AND NOT t.third_party
  AND t.gross_weight_kg > t.tare_weight_kg
  AND pa.product_id IS NOT NULL AND (ppa.partner_id IS NOT NULL OR ppa.own_stock)
ORDER BY t.second_weighing_at, t.id
LIMIT $1";

const ALERT_GROUPS: &str = "
SELECT t.company_id, t.scale_id, sc.name, sc.responsible_user_id, array_agg(t.id ORDER BY t.id) AS ticket_ids
FROM weighing.ticket_stock s
JOIN weighing.tickets t ON t.company_id = s.company_id AND t.id = s.ticket_id
JOIN weighing.scales sc ON sc.company_id = t.company_id AND sc.id = t.scale_id
WHERE s.stock_status = 'awaiting_links' AND t.deleted_at IS NULL
  AND t.created_at < $1 - INTERVAL '24 hours'
  AND (s.alerted_at IS NULL OR s.alerted_at <= $1 - INTERVAL '24 hours')
GROUP BY t.company_id, t.scale_id, sc.name, sc.responsible_user_id
ORDER BY t.company_id, t.scale_id";

const ALERT: &str = "
UPDATE weighing.ticket_stock s SET alerted_at = $3
FROM weighing.tickets t
WHERE s.company_id = $1 AND s.ticket_id = ANY($2) AND s.stock_status = 'awaiting_links'
  AND (s.alerted_at IS NULL OR s.alerted_at <= $3 - INTERVAL '24 hours')
  AND t.company_id = s.company_id AND t.id = s.ticket_id AND t.deleted_at IS NULL";

fn plates(values: Vec<String>, field: &'static str) -> Result<Vec<Plate>, RepositoryError> {
    values
        .iter()
        .map(|v| Plate::new(v, field).map_err(corrupt))
        .collect()
}

#[derive(Default)]
struct Children {
    product: Option<(TicketProduct, Option<Uuid>)>,
    participants: Vec<(Participant, ParticipantLink)>,
    discounts: Vec<Discount>,
}

async fn load(
    conn: &mut PgConnection,
    company_id: Uuid,
    rows: Vec<TicketRow>,
) -> Result<Vec<(Ticket, StockLinks)>, RepositoryError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut children: HashMap<Uuid, Children> = HashMap::new();
    for row in sqlx::query_as::<_, ProductRow>(PRODUCTS)
        .bind(company_id)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
    {
        children.entry(row.ticket_id).or_default().product = Some((
            TicketProduct {
                alias_id: row.alias_id,
                external_id: row.external_id,
                name: row.name,
            },
            row.product_id,
        ));
    }
    for row in sqlx::query_as::<_, ParticipantRow>(PARTICIPANTS)
        .bind(company_id)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
    {
        let partner_type = PartnerType::from_str(&row.partner_type).map_err(corrupt)?;
        children
            .entry(row.ticket_id)
            .or_default()
            .participants
            .push((
                Participant {
                    partner_type,
                    alias_id: row.alias_id,
                    external_id: row.external_id,
                    name: row.name,
                },
                ParticipantLink {
                    partner_type,
                    partner_id: row.partner_id,
                    own_stock: row.own_stock,
                },
            ));
    }
    for row in sqlx::query_as::<_, DiscountRow>(DISCOUNTS)
        .bind(company_id)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
    {
        children
            .entry(row.ticket_id)
            .or_default()
            .discounts
            .push(Discount {
                alias_id: row.alias_id,
                external_id: row.external_id,
                name: row.name,
                measured_value: row.measured_value,
                discount_percentage: row.discount_percentage,
                weight_kg: row.weight_kg,
            });
    }
    rows.into_iter()
        .map(|row| {
            let children = children.remove(&row.id).unwrap_or_default();
            let (product, product_id) = match children.product {
                Some((product, product_id)) => (Some(product), product_id),
                None => (None, None),
            };
            let (participants, links): (Vec<_>, Vec<_>) = children.participants.into_iter().unzip();
            let ticket = Ticket::restore(TicketParts {
                id: row.id,
                company_id: row.company_id,
                scale_id: row.scale_id,
                external_id: row.external_id,
                scale_code: row.scale_code,
                direction: Direction::parse(&row.direction).map_err(corrupt)?,
                tare_weight_kg: row.tare_weight_kg,
                gross_weight_kg: row.gross_weight_kg,
                first_weighing_at: row.first_weighing_at,
                second_weighing_at: row.second_weighing_at,
                tractor_plate: row
                    .tractor_plate
                    .map(|p| Plate::new(&p, "tractor_plate").map_err(corrupt))
                    .transpose()?,
                trailer_plates: plates(row.trailer_plates, "trailer_plates")?,
                product,
                participants,
                discounts: children.discounts,
                third_party: row.third_party,
                sent_fingerprint: row.sent_fingerprint,
                stock: TicketStock {
                    status: StockStatus::parse(&row.stock_status).map_err(corrupt)?,
                    movement_id: row.stock_movement_id,
                    rejection: row.stock_rejection,
                    harvest_id: row.harvest_id,
                    alerted_at: row.alerted_at,
                },
                created_at: row.created_at,
                deleted_at: row.deleted_at,
            })
            .map_err(corrupt)?;
            Ok((
                ticket,
                StockLinks {
                    product_id,
                    participants: links,
                },
            ))
        })
        .collect()
}

async fn find_one(
    conn: &mut PgConnection,
    company_id: Uuid,
    id: Uuid,
    include_removed: bool,
) -> Result<Option<(Ticket, StockLinks)>, RepositoryError> {
    let rows = sqlx::query_as::<_, TicketRow>(FIND)
        .bind(company_id)
        .bind(id)
        .bind(include_removed)
        .fetch_all(&mut *conn)
        .await?;
    Ok(load(conn, company_id, rows).await?.into_iter().next())
}

async fn insert_header(
    conn: &mut PgConnection,
    draft: &TicketDraft,
) -> Result<bool, RepositoryError> {
    let trailer_plates: Vec<&str> = draft.trailer_plates().iter().map(Plate::as_str).collect();
    Ok(sqlx::query(INSERT_TICKET)
        .bind(draft.id())
        .bind(draft.company_id())
        .bind(draft.scale_id())
        .bind(draft.external_id())
        .bind(draft.scale_code())
        .bind(draft.direction().as_str())
        .bind(draft.tare_weight_kg())
        .bind(draft.gross_weight_kg())
        .bind(draft.discount_weight_kg())
        .bind(draft.first_weighing_at())
        .bind(draft.second_weighing_at())
        .bind(draft.tractor_plate().map(Plate::as_str))
        .bind(trailer_plates)
        .bind(draft.third_party())
        .bind(draft.sent_fingerprint())
        .bind(draft.created_at())
        .execute(&mut *conn)
        .await?
        .rows_affected()
        == 1)
}

struct Aliases {
    product: Option<Uuid>,
    participants: HashMap<PartnerType, Uuid>,
    discounts: HashMap<String, Uuid>,
    links: StockLinks,
}

async fn upsert_aliases(
    conn: &mut PgConnection,
    draft: &TicketDraft,
) -> Result<Aliases, RepositoryError> {
    let now = draft.created_at();
    let mut aliases = Aliases {
        product: None,
        participants: HashMap::new(),
        discounts: HashMap::new(),
        links: StockLinks::default(),
    };
    if let Some(product) = draft.product() {
        sqlx::query(UPSERT_PRODUCT_ALIAS)
            .bind(Uuid::now_v7())
            .bind(draft.company_id())
            .bind(draft.scale_id())
            .bind(&product.external_id)
            .bind(&product.name)
            .bind(normalize_name(&product.name))
            .bind(now)
            .execute(&mut *conn)
            .await?;
        let row = sqlx::query_as::<_, AliasLinkRow>(READ_PRODUCT_ALIAS)
            .bind(draft.scale_id())
            .bind(&product.external_id)
            .fetch_one(&mut *conn)
            .await?;
        aliases.product = Some(row.id);
        aliases.links.product_id = row.linked_id;
    }
    let mut participants: Vec<_> = draft.participants().iter().collect();
    participants.sort_by(|a, b| {
        (a.partner_type.as_str(), &a.external_id).cmp(&(b.partner_type.as_str(), &b.external_id))
    });
    for participant in participants {
        sqlx::query(UPSERT_PARTICIPANT_ALIAS)
            .bind(Uuid::now_v7())
            .bind(draft.company_id())
            .bind(draft.scale_id())
            .bind(participant.partner_type.as_str())
            .bind(&participant.external_id)
            .bind(&participant.name)
            .bind(normalize_name(&participant.name))
            .bind(now)
            .execute(&mut *conn)
            .await?;
        let row = sqlx::query_as::<_, AliasLinkRow>(READ_PARTICIPANT_ALIAS)
            .bind(draft.scale_id())
            .bind(participant.partner_type.as_str())
            .bind(&participant.external_id)
            .fetch_one(&mut *conn)
            .await?;
        aliases
            .participants
            .insert(participant.partner_type, row.id);
        aliases.links.participants.push(ParticipantLink {
            partner_type: participant.partner_type,
            partner_id: row.linked_id,
            own_stock: row.own_stock,
        });
    }
    let mut discounts: Vec<_> = draft.discounts().iter().collect();
    discounts.sort_by(|a, b| a.external_id.cmp(&b.external_id));
    for discount in discounts {
        sqlx::query(UPSERT_DISCOUNT_ALIAS)
            .bind(Uuid::now_v7())
            .bind(draft.company_id())
            .bind(draft.scale_id())
            .bind(&discount.external_id)
            .bind(&discount.name)
            .bind(normalize_name(&discount.name))
            .bind(now)
            .execute(&mut *conn)
            .await?;
        let id: Uuid = sqlx::query_scalar(READ_DISCOUNT_ALIAS)
            .bind(draft.scale_id())
            .bind(&discount.external_id)
            .fetch_one(&mut *conn)
            .await?;
        aliases.discounts.insert(discount.external_id.clone(), id);
    }
    Ok(aliases)
}

async fn insert_children(conn: &mut PgConnection, ticket: &Ticket) -> Result<(), RepositoryError> {
    if let Some(product) = ticket.product() {
        sqlx::query(INSERT_PRODUCT)
            .bind(ticket.id())
            .bind(ticket.company_id())
            .bind(&product.name)
            .bind(product.alias_id)
            .execute(&mut *conn)
            .await?;
    }
    for participant in ticket.participants() {
        sqlx::query(INSERT_PARTICIPANT)
            .bind(ticket.id())
            .bind(ticket.company_id())
            .bind(participant.partner_type.as_str())
            .bind(&participant.name)
            .bind(participant.alias_id)
            .execute(&mut *conn)
            .await?;
    }
    for discount in ticket.discounts() {
        sqlx::query(INSERT_DISCOUNT)
            .bind(ticket.id())
            .bind(ticket.company_id())
            .bind(discount.alias_id)
            .bind(&discount.name)
            .bind(discount.measured_value)
            .bind(discount.discount_percentage)
            .bind(discount.weight_kg)
            .execute(&mut *conn)
            .await?;
    }
    let stock = ticket.stock();
    sqlx::query(INSERT_STOCK)
        .bind(ticket.id())
        .bind(ticket.company_id())
        .bind(stock.status.as_str())
        .bind(stock.movement_id)
        .bind(stock.rejection.as_deref())
        .bind(stock.harvest_id)
        .bind(stock.alerted_at)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(crate) struct PgTicketRepository {
    pool: PgPool,
}

impl PgTicketRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
        include_removed: bool,
    ) -> Result<Option<(Ticket, StockLinks)>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        find_one(&mut conn, company_id, id, include_removed).await
    }

    async fn existing(&self, draft: &TicketDraft) -> Result<Option<Ticket>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TicketRow>(FIND_BY_EXTERNAL)
            .bind(draft.company_id())
            .bind(draft.scale_id())
            .bind(draft.external_id())
            .fetch_all(&mut *conn)
            .await?;
        Ok(load(&mut conn, draft.company_id(), rows)
            .await?
            .into_iter()
            .next()
            .map(|(ticket, _)| ticket))
    }

    async fn lock_for_deletion(
        &self,
        conn: &mut PgConnection,
        ticket: &Ticket,
        include_removed: bool,
    ) -> Result<Option<Refusal>, RepositoryError> {
        let status: Option<String> = sqlx::query_scalar(LOCK_TICKET)
            .bind(ticket.company_id())
            .bind(ticket.id())
            .bind(include_removed)
            .fetch_optional(&mut *conn)
            .await?;
        Ok(match status {
            None => Some(Refusal::TicketNotFound),
            Some(status) if StockStatus::parse(&status).map_err(corrupt)?.in_stock() => {
                Some(Refusal::TicketInStock)
            }
            Some(_) => None,
        })
    }
}

#[async_trait]
impl TicketRepository for PgTicketRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(self
            .find(company_id, id, false)
            .await?
            .map(|(ticket, _)| ticket))
    }

    async fn find_with_links(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Ticket, StockLinks)>, RepositoryError> {
        self.find(company_id, id, false).await
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Ticket, StockLinks)>, RepositoryError> {
        self.find(company_id, id, true).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TicketFilter,
        page: &PageRequest,
    ) -> Result<Page<Ticket>, RepositoryError> {
        let direction = filter.direction.map(|d| d.as_str());
        let status: Option<Vec<&str>> = (!filter.stock_status.is_empty()).then(|| {
            filter
                .stock_status
                .iter()
                .map(StockStatus::as_str)
                .collect()
        });
        let partner_type = filter.partner_type.map(|t| t.as_str());
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TicketRow>(LIST)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.scale_code.as_deref())
            .bind(direction)
            .bind(status.as_deref())
            .bind(filter.product_alias_id)
            .bind(filter.participant_alias_id)
            .bind(filter.product_id)
            .bind(filter.partner_id)
            .bind(partner_type)
            .bind(page.limit())
            .bind(page.offset())
            .persistent(false)
            .fetch_all(&mut *conn)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.scale_code.as_deref())
            .bind(direction)
            .bind(status.as_deref())
            .bind(filter.product_alias_id)
            .bind(filter.participant_alias_id)
            .bind(filter.product_id)
            .bind(filter.partner_id)
            .bind(partner_type)
            .persistent(false)
            .fetch_one(&mut *conn)
            .await?;
        let items = load(&mut conn, company_id, rows)
            .await?
            .into_iter()
            .map(|(ticket, _)| ticket)
            .collect();
        Ok(Page { items, total })
    }

    async fn totals(
        &self,
        company_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<TicketTotals, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let groups = sqlx::query_as::<_, TicketGroupRow>(TODAY_GROUPS)
            .bind(company_id)
            .bind(from)
            .bind(to)
            .persistent(false)
            .fetch_all(&mut *conn)
            .await?;
        let attention = sqlx::query_as::<_, AttentionRow>(NEEDS_ATTENTION)
            .bind(company_id)
            .persistent(false)
            .fetch_all(&mut *conn)
            .await?;
        let count = |status: StockStatus| {
            attention
                .iter()
                .find(|r| r.stock_status == status.as_str())
                .map_or(0, |r| r.count)
        };
        Ok(TicketTotals {
            groups: groups
                .into_iter()
                .map(|r| {
                    Ok(TicketGroup {
                        direction: Direction::parse(&r.direction).map_err(corrupt)?,
                        third_party: r.third_party,
                        product_id: r.product_id,
                        count: r.count,
                        net_weight_kg: r.net_weight_kg,
                    })
                })
                .collect::<Result<_, RepositoryError>>()?,
            awaiting_links: count(StockStatus::AwaitingLinks),
            rejected: count(StockStatus::Rejected),
        })
    }

    async fn register(
        &self,
        draft: &TicketDraft,
        finish: TicketFinish,
    ) -> Result<Outcome<Registered>, RepositoryError> {
        let mut attempt = 0;
        let mut tx = loop {
            attempt += 1;
            let mut tx = self.pool.begin().await?;
            let scale: Option<Uuid> = sqlx::query_scalar(LOCK_SCALE)
                .bind(draft.company_id())
                .bind(draft.scale_id())
                .fetch_optional(&mut *tx)
                .await?;
            if scale.is_none() {
                return Ok(Outcome::Refused(Refusal::ScaleNotFound));
            }
            if insert_header(&mut tx, draft).await? {
                break tx;
            }
            tx.rollback().await?;
            if let Some(existing) = self.existing(draft).await? {
                return Ok(Outcome::Done(Registered::Existing(existing)));
            }
            if attempt == REGISTER_ATTEMPTS {
                return Err(RepositoryError::Conflict(
                    "tickets_scale_external_key".into(),
                ));
            }
        };
        let aliases = upsert_aliases(&mut tx, draft).await?;
        let mut ticket = draft
            .resolve(aliases.product, &aliases.participants, &aliases.discounts)
            .map_err(corrupt)?;
        let (action, events) = finish(&mut ticket, &aliases.links);
        insert_children(&mut tx, &ticket).await?;
        outbox::enqueue(&mut tx, &action, &events).await?;
        tx.commit().await?;
        Ok(Outcome::Done(Registered::Created(ticket)))
    }

    async fn save_stock(
        &self,
        ticket: &Ticket,
        expected: StockStatus,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        entry: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = entry
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(false);
        }
        let shared: Option<Uuid> = sqlx::query_scalar(SHARE_TICKET)
            .bind(ticket.company_id())
            .bind(ticket.id())
            .fetch_optional(&mut *tx)
            .await?;
        let stock = ticket.stock();
        let updated = shared.is_some()
            && sqlx::query(UPDATE_STOCK)
                .bind(ticket.company_id())
                .bind(ticket.id())
                .bind(stock.status.as_str())
                .bind(stock.movement_id)
                .bind(stock.rejection.as_deref())
                .bind(stock.harvest_id)
                .bind(stock.alerted_at)
                .bind(expected.as_str())
                .execute(&mut *tx)
                .await?
                .rows_affected()
                == 1;
        if updated {
            outbox::enqueue(&mut tx, action, events).await?;
        }
        tx.commit().await?;
        Ok(updated)
    }

    async fn skip(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }

    async fn remove(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(refusal) = self.lock_for_deletion(&mut tx, ticket, false).await? {
            return Ok(Outcome::Refused(refusal));
        }
        sqlx::query(REMOVE)
            .bind(ticket.company_id())
            .bind(ticket.id())
            .bind(ticket.deleted_at())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(refusal) = self.lock_for_deletion(&mut tx, ticket, true).await? {
            return Ok(Outcome::Refused(refusal));
        }
        sqlx::query(DELETE)
            .bind(ticket.company_id())
            .bind(ticket.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn ready_for_stock(&self, limit: i64) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
        Ok(sqlx::query_as::<_, (Uuid, Uuid)>(READY_FOR_STOCK)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }

    async fn alert_groups(&self, now: DateTime<Utc>) -> Result<Vec<AlertGroup>, RepositoryError> {
        Ok(sqlx::query_as::<_, AlertRow>(ALERT_GROUPS)
            .bind(now)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|row| AlertGroup {
                company_id: row.company_id,
                scale_id: row.scale_id,
                scale_name: row.name,
                responsible_user_id: row.responsible_user_id,
                ticket_ids: row.ticket_ids,
            })
            .collect())
    }

    async fn alert(
        &self,
        group: &AlertGroup,
        now: DateTime<Utc>,
        effects: AlertEffects,
    ) -> Result<u64, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let count = sqlx::query(ALERT)
            .bind(group.company_id)
            .bind(&group.ticket_ids)
            .bind(now)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if count == 0 {
            return Ok(0);
        }
        let (action, events) = effects(count);
        outbox::enqueue(&mut tx, &action, &events).await?;
        tx.commit().await?;
        Ok(count)
    }
}
