use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, refuse_conflict};
use crate::application::repositories::{
    HarvestChoice, MovementAction, MovementEvents, MovementFilter, MovementRepository, Outcome,
    Refusal, WriteExtra,
};
use crate::enterprise::entities::stock_balance::{
    BalanceAddress, PricedLine, pick_outbound_harvest,
};
use crate::enterprise::entities::{
    BalanceState, Movement, MovementLine, PricingError, price_lines,
};
use crate::enterprise::value_objects::MovementOrigin;

#[derive(FromRow)]
struct MovementRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    origin: String,
    origin_id: Option<Uuid>,
    transfer_purpose: Option<String>,
    reason: Option<String>,
    counterparty_id: Option<Uuid>,
    used_in_harvest_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    #[sqlx(default)]
    reversed_by: Option<Uuid>,
}

#[derive(FromRow)]
struct LineRow {
    movement_id: Uuid,
    line: i16,
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: i64,
}

#[derive(FromRow)]
struct BalanceRow {
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    value: i64,
}

#[derive(FromRow)]
struct LockedProduct {
    id: Uuid,
    category: String,
    removed: bool,
}

#[derive(FromRow)]
struct LockedHarvest {
    removed: bool,
}

const FIND_VISIBLE: &str = "
SELECT m.id, m.company_id, m.kind, m.origin, m.origin_id, m.transfer_purpose, m.reason,
       m.counterparty_id, m.used_in_harvest_id, m.occurred_at, m.created_at, r.id AS reversed_by
FROM inventory.movements m
LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id
WHERE m.id = $1
  AND EXISTS (SELECT 1 FROM inventory.movement_lines l WHERE l.movement_id = m.id AND l.company_id = $2)";

macro_rules! movement_from {
    () => {
        "
FROM inventory.movement_lines d
JOIN inventory.movements m ON m.id = d.movement_id"
    };
}

macro_rules! movement_filter {
    () => {
        "
WHERE d.company_id = $1 AND (d.line = 1 OR m.company_id <> $1)
  AND EXISTS (
    SELECT 1 FROM inventory.movement_lines l
    WHERE l.movement_id = m.id AND l.company_id = $1
      AND ($2::UUID IS NULL OR l.product_id = $2)
      AND ($3::UUID IS NULL OR l.owner_id = $3)
      AND ($4::UUID IS NULL OR l.harvest_id = $4)
      AND (NOT $11::BOOLEAN OR l.owner_id IS NULL)
  )
  AND ($5::TEXT IS NULL OR m.kind = $5)
  AND ($6::UUID IS NULL OR m.used_in_harvest_id = $6)
  AND ($7::TEXT IS NULL OR m.origin = $7)
  AND ($8::UUID IS NULL OR m.origin_id = $8)
  AND ($9::TIMESTAMPTZ IS NULL OR m.occurred_at >= $9)
  AND ($10::TIMESTAMPTZ IS NULL OR m.occurred_at < $10)"
    };
}

const LIST: &str = concat!(
    "SELECT m.id, m.company_id, m.kind, m.origin, m.origin_id, m.transfer_purpose, m.reason, m.counterparty_id, m.used_in_harvest_id, m.occurred_at, m.created_at, r.id AS reversed_by",
    movement_from!(),
    "
LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id",
    movement_filter!(),
    " ORDER BY d.created_at DESC, d.movement_id DESC LIMIT $12 OFFSET $13"
);

const COUNT: &str = concat!("SELECT count(*)", movement_from!(), movement_filter!());

const FIND_BY_ORIGIN: &str = "
SELECT m.id, m.company_id, m.kind, m.origin, m.origin_id, m.transfer_purpose, m.reason,
       m.counterparty_id, m.used_in_harvest_id, m.occurred_at, m.created_at
FROM inventory.movements m
WHERE m.company_id = $1 AND m.origin = $2 AND m.origin_id IS NOT DISTINCT FROM $3
ORDER BY m.created_at, m.id";

const FIND_REVERSAL: &str = "
SELECT id FROM inventory.movements WHERE company_id = $1 AND origin = 'reversal' AND origin_id = $2";

const LOCK_CANDIDATE_HARVESTS: &str = "
SELECT id, starts_on FROM inventory.harvests
WHERE company_id = $1 AND crop = $2 AND starts_on <= $3 AND deleted_at IS NULL
ORDER BY id
FOR SHARE";

const LOCK_CANDIDATE_BALANCES: &str = "
SELECT harvest_id, quantity FROM inventory.stock_balances
WHERE company_id = $1 AND product_id = $2 AND owner_id IS NOT DISTINCT FROM $3
  AND (harvest_id IS NULL OR harvest_id = ANY($4))
ORDER BY company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST
FOR UPDATE";

const INBOX: &str = "inventory.inbox";

const IS_REVERSED: &str = "
SELECT EXISTS (SELECT 1 FROM inventory.movements WHERE origin = 'reversal' AND origin_id = $1)";

const LINES: &str = "
SELECT movement_id, line, company_id, product_id, owner_id, harvest_id, quantity, cost
FROM inventory.movement_lines
WHERE movement_id = ANY($1)
ORDER BY movement_id, line";

const LOCK_PRODUCTS: &str = "
SELECT id, category, deleted_at IS NOT NULL AS removed
FROM inventory.products
WHERE id = ANY($1)
ORDER BY id
FOR SHARE";

const LOCK_HARVESTS: &str = "
SELECT deleted_at IS NOT NULL AS removed
FROM inventory.harvests
WHERE id = ANY($1)
ORDER BY id
FOR SHARE";

const CREATE_BALANCES: &str = "
INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value)
SELECT company_id, product_id, owner_id, harvest_id, 0, 0
FROM UNNEST($1::UUID[], $2::UUID[], $3::UUID[], $4::UUID[]) AS k(company_id, product_id, owner_id, harvest_id)
ORDER BY company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST
ON CONFLICT ON CONSTRAINT stock_balances_key DO NOTHING";

const LOCK_BALANCES: &str = "
SELECT b.company_id, b.product_id, b.owner_id, b.harvest_id, b.quantity, b.value
FROM inventory.stock_balances b
JOIN UNNEST($1::UUID[], $2::UUID[], $3::UUID[], $4::UUID[]) AS k(company_id, product_id, owner_id, harvest_id)
  ON b.company_id = k.company_id AND b.product_id = k.product_id
 AND b.owner_id IS NOT DISTINCT FROM k.owner_id AND b.harvest_id IS NOT DISTINCT FROM k.harvest_id
ORDER BY b.company_id, b.product_id, b.owner_id NULLS FIRST, b.harvest_id NULLS FIRST
FOR UPDATE OF b";

const INCREASE: &str = "
INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT ON CONSTRAINT stock_balances_key DO UPDATE
SET quantity = stock_balances.quantity + EXCLUDED.quantity,
    value = stock_balances.value + EXCLUDED.value";

const DECREASE: &str = "
UPDATE inventory.stock_balances
SET quantity = quantity - $5,
    value = CASE WHEN quantity = $5 THEN 0 ELSE GREATEST(value - $6, 0) END
WHERE company_id = $1 AND product_id = $2
  AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
  AND quantity >= $5";

const INSERT_MOVEMENT: &str = "
INSERT INTO inventory.movements (id, company_id, kind, origin, origin_id, transfer_purpose, reason,
  counterparty_id, used_in_harvest_id, occurred_at, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)";

const INSERT_LINES: &str = "
INSERT INTO inventory.movement_lines (movement_id, line, company_id, product_id, owner_id, harvest_id,
  quantity, cost, occurred_at, created_at)
SELECT $1, line, company_id, product_id, owner_id, harvest_id, quantity, cost, $2, $3
FROM UNNEST($4::SMALLINT[], $5::UUID[], $6::UUID[], $7::UUID[], $8::UUID[], $9::BIGINT[], $10::BIGINT[])
  AS t(line, company_id, product_id, owner_id, harvest_id, quantity, cost)";

pub(crate) struct PgMovementRepository {
    pool: PgPool,
}

fn into_movement(row: MovementRow, lines: Vec<MovementLine>) -> Result<Movement, RepositoryError> {
    let kind = MovementKind::from_str(&row.kind).map_err(corrupt)?;
    let purpose = row
        .transfer_purpose
        .as_deref()
        .map(TransferPurpose::from_str)
        .transpose()
        .map_err(corrupt)?;
    Movement::restore(
        row.id,
        row.company_id,
        kind,
        MovementOrigin::parse(&row.origin, row.origin_id).map_err(corrupt)?,
        purpose,
        row.reason,
        row.counterparty_id,
        row.used_in_harvest_id,
        row.occurred_at,
        row.created_at,
        lines,
    )
    .map(|movement| movement.with_reversed_by(row.reversed_by))
    .map_err(corrupt)
}

async fn with_lines(
    conn: &mut PgConnection,
    rows: Vec<MovementRow>,
) -> Result<Vec<Movement>, RepositoryError> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut lines: HashMap<Uuid, Vec<MovementLine>> = HashMap::new();
    for line in sqlx::query_as::<_, LineRow>(LINES)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
    {
        lines
            .entry(line.movement_id)
            .or_default()
            .push(MovementLine::new(
                line.line,
                line.company_id,
                line.product_id,
                line.owner_id,
                line.harvest_id,
                line.quantity,
                line.cost,
            ));
    }
    rows.into_iter()
        .map(|row| {
            let own = lines.remove(&row.id).unwrap_or_default();
            into_movement(row, own)
        })
        .collect()
}

async fn lock_references(
    conn: &mut PgConnection,
    movements: &[Movement],
) -> Result<Outcome<HashSet<Uuid>>, RepositoryError> {
    let reversal = movements.iter().all(|m| {
        m.kind() == MovementKind::Reversal || matches!(m.origin(), MovementOrigin::InputPurchase(_))
    });
    let mut products: Vec<Uuid> = movements
        .iter()
        .flat_map(|m| m.lines().iter().map(|l| l.product_id))
        .collect();
    products.sort();
    products.dedup();
    let locked = sqlx::query_as::<_, LockedProduct>(LOCK_PRODUCTS)
        .bind(&products)
        .fetch_all(&mut *conn)
        .await?;
    if locked.len() != products.len() || (!reversal && locked.iter().any(|p| p.removed)) {
        return Ok(Outcome::Refused(Refusal::ProductNotFound));
    }
    let mut harvests: Vec<Uuid> = movements
        .iter()
        .flat_map(|m| {
            m.lines()
                .iter()
                .filter_map(|l| l.harvest_id)
                .chain(m.used_in_harvest_id())
        })
        .collect();
    harvests.sort();
    harvests.dedup();
    if !harvests.is_empty() {
        let locked_harvests = sqlx::query_as::<_, LockedHarvest>(LOCK_HARVESTS)
            .bind(&harvests)
            .fetch_all(&mut *conn)
            .await?;
        if locked_harvests.len() != harvests.len()
            || (!reversal && locked_harvests.iter().any(|h| h.removed))
        {
            return Ok(Outcome::Refused(Refusal::HarvestNotFound));
        }
    }
    Ok(Outcome::Done(
        locked
            .into_iter()
            .filter(|p| p.category == "grain")
            .map(|p| p.id)
            .collect(),
    ))
}

async fn choose_harvest(
    conn: &mut PgConnection,
    movement: &mut Movement,
    choice: HarvestChoice,
    grain: &HashSet<Uuid>,
) -> Result<bool, RepositoryError> {
    let Some(line) = movement.lines().first().cloned() else {
        return Ok(false);
    };
    if line.harvest_id.is_some() || line.quantity >= 0 {
        return Ok(true);
    }
    let candidates: Vec<(Uuid, chrono::NaiveDate)> = sqlx::query_as(LOCK_CANDIDATE_HARVESTS)
        .bind(line.company_id)
        .bind(choice.crop.as_str())
        .bind(choice.date)
        .fetch_all(&mut *conn)
        .await?;
    let ids: Vec<Uuid> = candidates.iter().map(|(id, _)| *id).collect();
    let quantities: HashMap<Option<Uuid>, i64> = sqlx::query_as(LOCK_CANDIDATE_BALANCES)
        .bind(line.company_id)
        .bind(line.product_id)
        .bind(line.owner_id)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect();
    match pick_outbound_harvest(
        &candidates,
        &quantities,
        -line.quantity,
        grain.contains(&line.product_id),
    ) {
        Some(harvest_id) => {
            movement.assign_harvest(harvest_id);
            Ok(true)
        }
        None => Ok(false),
    }
}

async fn lock_balances(
    conn: &mut PgConnection,
    movements: &[Movement],
) -> Result<HashMap<BalanceAddress, BalanceState>, RepositoryError> {
    let mut addresses: Vec<BalanceAddress> = movements
        .iter()
        .flat_map(|m| {
            m.lines()
                .iter()
                .map(crate::enterprise::entities::stock_balance::address)
        })
        .collect();
    addresses.sort();
    addresses.dedup();
    let companies: Vec<Uuid> = addresses.iter().map(|a| a.company_id).collect();
    let products: Vec<Uuid> = addresses.iter().map(|a| a.product_id).collect();
    let owners: Vec<Option<Uuid>> = addresses.iter().map(|a| a.owner_id).collect();
    let harvests: Vec<Option<Uuid>> = addresses.iter().map(|a| a.harvest_id).collect();
    sqlx::query(CREATE_BALANCES)
        .bind(&companies)
        .bind(&products)
        .bind(&owners)
        .bind(&harvests)
        .execute(&mut *conn)
        .await?;
    let rows = sqlx::query_as::<_, BalanceRow>(LOCK_BALANCES)
        .bind(&companies)
        .bind(&products)
        .bind(&owners)
        .bind(&harvests)
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                BalanceAddress {
                    company_id: r.company_id,
                    product_id: r.product_id,
                    owner_id: r.owner_id,
                    harvest_id: r.harvest_id,
                },
                BalanceState {
                    quantity: r.quantity,
                    value: r.value,
                },
            )
        })
        .collect())
}

fn advance(balances: &mut HashMap<BalanceAddress, BalanceState>, priced: &[PricedLine]) {
    for line in priced {
        let balance = balances.entry(line.address).or_default();
        balance.quantity += line.quantity;
        balance.value = if line.quantity > 0 {
            balance.value + line.cost
        } else if balance.quantity == 0 {
            0
        } else {
            (balance.value - line.cost).max(0)
        };
    }
}

async fn apply(
    conn: &mut PgConnection,
    mut priced: Vec<PricedLine>,
) -> Result<bool, RepositoryError> {
    priced.sort_by_key(|l| l.address);
    for line in priced {
        let a = line.address;
        if line.quantity > 0 || !line.guarded {
            let cost = if line.quantity > 0 { line.cost } else { 0 };
            sqlx::query(INCREASE)
                .bind(a.company_id)
                .bind(a.product_id)
                .bind(a.owner_id)
                .bind(a.harvest_id)
                .bind(line.quantity)
                .bind(cost)
                .execute(&mut *conn)
                .await?;
        } else {
            let done = sqlx::query(DECREASE)
                .bind(a.company_id)
                .bind(a.product_id)
                .bind(a.owner_id)
                .bind(a.harvest_id)
                .bind(-line.quantity)
                .bind(line.cost)
                .execute(&mut *conn)
                .await?;
            if done.rows_affected() == 0 {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

async fn insert(conn: &mut PgConnection, movement: &Movement) -> Result<(), RepositoryError> {
    sqlx::query(INSERT_MOVEMENT)
        .bind(movement.id())
        .bind(movement.company_id())
        .bind(movement.kind().as_str())
        .bind(movement.origin().as_str())
        .bind(movement.origin().id())
        .bind(movement.transfer_purpose().map(|p| p.as_str()))
        .bind(movement.reason())
        .bind(movement.counterparty_id())
        .bind(movement.used_in_harvest_id())
        .bind(movement.occurred_at())
        .bind(movement.created_at())
        .execute(&mut *conn)
        .await?;
    let lines = movement.lines();
    sqlx::query(INSERT_LINES)
        .bind(movement.id())
        .bind(movement.occurred_at())
        .bind(movement.created_at())
        .bind(lines.iter().map(|l| l.line).collect::<Vec<_>>())
        .bind(lines.iter().map(|l| l.company_id).collect::<Vec<_>>())
        .bind(lines.iter().map(|l| l.product_id).collect::<Vec<_>>())
        .bind(lines.iter().map(|l| l.owner_id).collect::<Vec<_>>())
        .bind(lines.iter().map(|l| l.harvest_id).collect::<Vec<_>>())
        .bind(lines.iter().map(|l| l.quantity).collect::<Vec<_>>())
        .bind(lines.iter().map(|l| l.cost).collect::<Vec<_>>())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

impl PgMovementRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MovementRepository for PgMovementRepository {
    async fn find_visible(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, MovementRow>(FIND_VISIBLE)
            .bind(id)
            .bind(company_id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(with_lines(&mut conn, rows).await?.into_iter().next())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let kind = filter.kind.map(|k| k.as_str());
        let rows = sqlx::query_as::<_, MovementRow>(LIST)
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.owner_id)
            .bind(filter.harvest_id)
            .bind(kind)
            .bind(filter.used_in_harvest_id)
            .bind(filter.origin.as_deref())
            .bind(filter.origin_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.own_stock)
            .bind(page.limit())
            .bind(page.offset())
            .persistent(false)
            .fetch_all(&mut *conn)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.owner_id)
            .bind(filter.harvest_id)
            .bind(kind)
            .bind(filter.used_in_harvest_id)
            .bind(filter.origin.as_deref())
            .bind(filter.origin_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.own_stock)
            .persistent(false)
            .fetch_one(&mut *conn)
            .await?;
        Ok(Page {
            items: with_lines(&mut conn, rows).await?,
            total,
        })
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: MovementOrigin,
    ) -> Result<Vec<Movement>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, MovementRow>(FIND_BY_ORIGIN)
            .bind(company_id)
            .bind(origin.as_str())
            .bind(origin.id())
            .fetch_all(&mut *conn)
            .await?;
        with_lines(&mut conn, rows).await
    }

    async fn find_reversal(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(FIND_REVERSAL)
            .bind(company_id)
            .bind(movement_id)
            .fetch_optional(&self.pool)
            .await?)
    }

    async fn answer(
        &self,
        events: &[EventEnvelope],
        inbox: &InboxEntry,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, inbox).await? {
            return Ok(Outcome::Refused(Refusal::AlreadyProcessed));
        }
        outbox::enqueue_events(&mut tx, events).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn is_reversed(&self, movement_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(IS_REVERSED)
            .bind(movement_id)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn register(
        &self,
        movements: Vec<Movement>,
        action: MovementAction,
        events: MovementEvents,
        extra: WriteExtra,
    ) -> Result<Outcome<Vec<Movement>>, RepositoryError> {
        let mut movements = movements;
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = &extra.inbox
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(Outcome::Refused(Refusal::AlreadyProcessed));
        }
        let grain = match lock_references(&mut tx, &movements).await? {
            Outcome::Done(grain) => grain,
            Outcome::Refused(refusal) => return Ok(Outcome::Refused(refusal)),
        };
        if let (Some(choice), Some(first)) = (extra.harvest_choice, movements.first_mut())
            && !choose_harvest(&mut tx, first, choice, &grain).await?
        {
            return Ok(Outcome::Refused(Refusal::InsufficientStock));
        }
        let mut balances = lock_balances(&mut tx, &movements).await?;
        let mut saved = Vec::with_capacity(movements.len());
        for mut movement in movements {
            let priced = match price_lines(&mut movement, &balances, &grain) {
                Ok(priced) => priced,
                Err(PricingError::InsufficientStock) => {
                    return Ok(Outcome::Refused(Refusal::InsufficientStock));
                }
                Err(PricingError::TooLarge) => return Ok(Outcome::Refused(Refusal::TooLarge)),
            };
            advance(&mut balances, &priced);
            if !apply(&mut tx, priced).await? {
                return Ok(Outcome::Refused(Refusal::InsufficientStock));
            }
            if let Err(error) = insert(&mut tx, &movement).await {
                return refuse_conflict(error, "movements_reversal_key", Refusal::NotReversible);
            }
            saved.push(movement);
        }
        let mut actions = action(&saved).into_iter();
        let first = actions.next().ok_or_else(|| {
            RepositoryError::Unexpected("a movement write needs an ActionPerformed".into())
        })?;
        let events: Vec<EventEnvelope> = actions
            .map(|other| other.envelope())
            .chain(events(&saved))
            .collect();
        outbox::enqueue(&mut tx, &first, &events).await?;
        tx.commit().await?;
        Ok(Outcome::Done(saved))
    }
}
