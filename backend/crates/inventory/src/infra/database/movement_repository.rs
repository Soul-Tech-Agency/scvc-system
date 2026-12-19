use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{CONTENTION, Page, PageRequest, RepositoryError, contention, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::movement_repository::{
    BatchLimits, Checked, Confirmation, LineBalance, MovementFilter, MovementRepository,
    NegativeBalance, RecordMovements, Registration, Shortfall, UsedItem,
};
use crate::enterprise::entities::movement::{Movement, MovementLine, MovementRecord};
use crate::enterprise::stock_policy::{self, NegativePolicy};
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::{MovementOrigin, OriginKind};

macro_rules! select_movements {
    () => {
        "SELECT m.id, m.company_id, m.kind, m.origin, m.origin_id, m.transfer_purpose, m.reason,
                m.counterparty_id, m.used_in_harvest_id, m.occurred_at, m.created_at,
                r.id AS reversed_by_id
         FROM inventory.movements m
         LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id"
    };
}

macro_rules! filter_movements {
    () => {
        " WHERE EXISTS (
              SELECT 1 FROM inventory.movement_lines l
              WHERE l.movement_id = m.id AND l.company_id = $1
                AND ($2::uuid IS NULL OR l.product_id = $2)
                AND ($3::text = 'any' OR ($3 = 'none' AND l.owner_id IS NULL)
                     OR ($3 = 'one' AND l.owner_id = $4))
                AND ($5::text = 'any' OR ($5 = 'none' AND l.harvest_id IS NULL)
                     OR ($5 = 'one' AND l.harvest_id = $6)))
            AND ($7::text IS NULL OR m.kind = $7)
            AND ($8::uuid IS NULL OR m.used_in_harvest_id = $8)
            AND ($9::text IS NULL OR m.origin = $9)
            AND ($10::uuid IS NULL OR m.origin_id = $10)
            AND ($11::timestamptz IS NULL OR m.occurred_at >= $11)
            AND ($12::timestamptz IS NULL OR m.occurred_at <= $12)"
    };
}

#[derive(sqlx::FromRow)]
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
    reversed_by_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct LineRow {
    movement_id: Uuid,
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: i64,
}

impl MovementRow {
    fn into_movement(self, lines: Vec<MovementLine>) -> Result<Movement, RepositoryError> {
        Movement::restore(MovementRecord {
            id: self.id,
            company_id: self.company_id,
            kind: self.kind.parse::<MovementKind>().map_err(corrupt)?,
            origin: MovementOrigin::new(
                self.origin.parse::<OriginKind>().map_err(corrupt)?,
                self.origin_id,
            )
            .map_err(corrupt)?,
            transfer_purpose: self
                .transfer_purpose
                .as_deref()
                .map(str::parse::<TransferPurpose>)
                .transpose()
                .map_err(corrupt)?,
            reason: self.reason,
            counterparty_id: self.counterparty_id,
            used_in_harvest_id: self.used_in_harvest_id,
            occurred_at: self.occurred_at,
            created_at: self.created_at,
            lines,
            reversed_by_id: self.reversed_by_id,
        })
        .map_err(corrupt)
    }
}

type Key = (Uuid, Uuid, Option<Uuid>, Option<Uuid>);

pub struct PgMovementRepository {
    pool: PgPool,
}

impl PgMovementRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn with_lines(&self, rows: Vec<MovementRow>) -> Result<Vec<Movement>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut lines: HashMap<Uuid, Vec<MovementLine>> = HashMap::new();
        if !ids.is_empty() {
            let rows: Vec<LineRow> = sqlx::query_as(
                "SELECT movement_id, company_id, product_id, owner_id, harvest_id, quantity, cost
                 FROM inventory.movement_lines
                 WHERE movement_id = ANY($1)
                 ORDER BY movement_id, line",
            )
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?;
            for row in rows {
                lines
                    .entry(row.movement_id)
                    .or_default()
                    .push(MovementLine::new(
                        row.company_id,
                        row.product_id,
                        row.owner_id,
                        row.harvest_id,
                        row.quantity,
                        LineCost::Known(row.cost),
                    ));
            }
        }
        rows.into_iter()
            .map(|row| {
                let lines = lines.remove(&row.id).unwrap_or_default();
                row.into_movement(lines)
            })
            .collect()
    }
}

async fn decrease(
    conn: &mut PgConnection,
    key: Key,
    moved: i64,
    fixed_cost: Option<i64>,
) -> Result<Option<(i64, i64)>, RepositoryError> {
    Ok(sqlx::query_as(
        "WITH current AS (
           SELECT company_id, product_id, owner_id, harvest_id,
                  COALESCE($6::bigint, round(value::numeric * $5 / quantity)::bigint) AS cost
           FROM inventory.stock_balances
           WHERE company_id = $1 AND product_id = $2
             AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
             AND quantity >= $5
           FOR UPDATE
         )
         UPDATE inventory.stock_balances b
         SET quantity = b.quantity - $5,
             value = CASE WHEN b.quantity = $5 THEN 0 ELSE GREATEST(b.value - c.cost, 0) END
         FROM current c
         WHERE b.company_id = c.company_id AND b.product_id = c.product_id
           AND b.owner_id IS NOT DISTINCT FROM c.owner_id
           AND b.harvest_id IS NOT DISTINCT FROM c.harvest_id
         RETURNING c.cost, b.quantity",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(moved)
    .bind(fixed_cost)
    .fetch_optional(&mut *conn)
    .await?)
}

/// Lowers a balance that may end below zero. Returns the quantity left and the
/// cost taken out, or `None` on overflow. While the balance covers the exit the
/// cost is the average cost; when the exit crosses zero it is all the value
/// that remained, and `value` ends at 0 (a negative row must carry no value,
/// see `stock_balances_quantity_check`).
async fn decrease_below_zero(
    conn: &mut PgConnection,
    key: Key,
    moved: i64,
) -> Result<Option<(i64, i64)>, RepositoryError> {
    // The row must exist so the next statement can lock it and read the value
    // it takes the cost from, even when another transaction creates it now.
    sqlx::query(
        "INSERT INTO inventory.stock_balances
           (company_id, product_id, owner_id, harvest_id, quantity, value)
         VALUES ($1, $2, $3, $4, 0, 0)
         ON CONFLICT (company_id, product_id, owner_id, harvest_id) DO NOTHING",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_as(
        "WITH current AS (
           SELECT company_id, product_id, owner_id, harvest_id, value
           FROM inventory.stock_balances
           WHERE company_id = $1 AND product_id = $2
             AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
           FOR UPDATE
         )
         UPDATE inventory.stock_balances b
         SET quantity = b.quantity - $5,
             value = CASE WHEN b.quantity > $5
                          THEN b.value - round(b.value::numeric * $5 / b.quantity)::bigint
                          ELSE 0 END
         FROM current c
         WHERE b.company_id = c.company_id AND b.product_id = c.product_id
           AND b.owner_id IS NOT DISTINCT FROM c.owner_id
           AND b.harvest_id IS NOT DISTINCT FROM c.harvest_id
           AND b.quantity::numeric - $5 >= -9223372036854775808
         RETURNING b.quantity, c.value - b.value",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(moved)
    .fetch_optional(&mut *conn)
    .await?)
}

async fn increase(
    conn: &mut PgConnection,
    key: Key,
    quantity: i64,
    value: i64,
    reversal: bool,
) -> Result<bool, RepositoryError> {
    let written = sqlx::query(
        "INSERT INTO inventory.stock_balances AS b
           (company_id, product_id, owner_id, harvest_id, quantity, value)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (company_id, product_id, owner_id, harvest_id) DO UPDATE
         SET quantity = b.quantity + EXCLUDED.quantity,
             value = CASE
               WHEN b.quantity + EXCLUDED.quantity <= 0 THEN 0
               WHEN b.quantity >= 0 OR $7 THEN b.value + EXCLUDED.value
               ELSE round(EXCLUDED.value::numeric * (b.quantity + EXCLUDED.quantity)
                          / EXCLUDED.quantity)::bigint
             END
         WHERE b.quantity::numeric + EXCLUDED.quantity <= 9223372036854775807
           AND b.value::numeric + EXCLUDED.value <= 9223372036854775807",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(quantity)
    .bind(value)
    .bind(reversal)
    .execute(&mut *conn)
    .await?;
    Ok(written.rows_affected() == 1)
}

/// Adds the cost of an entry already applied by `increase` with cost 0. Only the
/// part of the entry above zero keeps its cost (see `increase`).
async fn add_value(
    conn: &mut PgConnection,
    key: Key,
    value: i64,
    entered: i64,
) -> Result<bool, RepositoryError> {
    let written = sqlx::query(
        "UPDATE inventory.stock_balances
         SET value = CASE
               WHEN quantity <= 0 THEN 0
               WHEN quantity >= $6 THEN value + $5
               ELSE value + round($5::numeric * quantity / $6)::bigint
             END
         WHERE company_id = $1 AND product_id = $2
           AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
           AND value::numeric + $5 <= 9223372036854775807",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(value)
    .bind(entered)
    .execute(&mut *conn)
    .await?;
    Ok(written.rows_affected() == 1)
}

async fn insert_headers(
    conn: &mut PgConnection,
    movements: &[Movement],
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = movements.iter().map(Movement::id).collect();
    let companies: Vec<Uuid> = movements.iter().map(Movement::company_id).collect();
    let kinds: Vec<&str> = movements
        .iter()
        .map(|movement| movement.kind().as_str())
        .collect();
    let origins: Vec<&str> = movements
        .iter()
        .map(|movement| movement.origin().kind().as_str())
        .collect();
    let origin_ids: Vec<Option<Uuid>> = movements
        .iter()
        .map(|movement| movement.origin().id())
        .collect();
    let purposes: Vec<Option<&str>> = movements
        .iter()
        .map(|movement| movement.transfer_purpose().map(|purpose| purpose.as_str()))
        .collect();
    let reasons: Vec<Option<&str>> = movements.iter().map(Movement::reason).collect();
    let counterparties: Vec<Option<Uuid>> =
        movements.iter().map(Movement::counterparty_id).collect();
    let used_in: Vec<Option<Uuid>> = movements.iter().map(Movement::used_in_harvest_id).collect();
    let occurred: Vec<DateTime<Utc>> = movements.iter().map(Movement::occurred_at).collect();
    let created: Vec<DateTime<Utc>> = movements.iter().map(Movement::created_at).collect();
    let covers: Vec<Option<Uuid>> = movements
        .iter()
        .map(|movement| movement.negative_cover().map(|cover| cover.closing_id()))
        .collect();

    sqlx::query(
        "INSERT INTO inventory.movements
           (id, company_id, kind, origin, origin_id, transfer_purpose, reason, counterparty_id,
            used_in_harvest_id, occurred_at, created_at, covers_closing_id)
         SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::uuid[],
                              $6::text[], $7::text[], $8::uuid[], $9::uuid[], $10::timestamptz[],
                              $11::timestamptz[], $12::uuid[])",
    )
    .bind(&ids)
    .bind(&companies)
    .bind(&kinds)
    .bind(&origins)
    .bind(&origin_ids)
    .bind(&purposes)
    .bind(&reasons)
    .bind(&counterparties)
    .bind(&used_in)
    .bind(&occurred)
    .bind(&created)
    .bind(&covers)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_lines(
    conn: &mut PgConnection,
    movements: &[Movement],
) -> Result<(), RepositoryError> {
    let mut movement_ids = Vec::new();
    let mut numbers: Vec<i16> = Vec::new();
    let mut companies = Vec::new();
    let mut products = Vec::new();
    let mut owners: Vec<Option<Uuid>> = Vec::new();
    let mut harvests: Vec<Option<Uuid>> = Vec::new();
    let mut quantities = Vec::new();
    let mut costs = Vec::new();
    for movement in movements {
        for (number, line) in (1_i16..).zip(movement.lines()) {
            movement_ids.push(movement.id());
            numbers.push(number);
            companies.push(line.company_id());
            products.push(line.product_id());
            owners.push(line.owner_id());
            harvests.push(line.harvest_id());
            quantities.push(line.quantity());
            costs.push(line.cost().known().unwrap_or_default());
        }
    }

    sqlx::query(
        "INSERT INTO inventory.movement_lines
           (movement_id, line, company_id, product_id, owner_id, harvest_id, quantity, cost)
         SELECT * FROM UNNEST($1::uuid[], $2::int2[], $3::uuid[], $4::uuid[], $5::uuid[],
                              $6::uuid[], $7::int8[], $8::int8[])",
    )
    .bind(&movement_ids)
    .bind(&numbers)
    .bind(&companies)
    .bind(&products)
    .bind(&owners)
    .bind(&harvests)
    .bind(&quantities)
    .bind(&costs)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn locked_rows(
    conn: &mut PgConnection,
    query: &'static str,
    ids: Vec<Uuid>,
) -> Result<HashMap<Uuid, bool>, RepositoryError> {
    let mut ids = ids;
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, bool)> = sqlx::query_as(query)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows.into_iter().collect())
}

fn usable(locked: &HashMap<Uuid, bool>, id: Uuid, needs_active: bool) -> bool {
    locked
        .get(&id)
        .is_some_and(|active| *active || !needs_active)
}

/// Locks the products of the lines by `(company_id, id)`, so a line can only
/// use a product of its own company; a pair that does not exist is missing
/// from the map and the line is refused as `product`.
async fn lock_products(
    conn: &mut PgConnection,
    keys: Vec<(Uuid, Uuid)>,
) -> Result<ProductLocks, RepositoryError> {
    let mut keys = keys;
    keys.sort_by_key(|(company_id, id)| (*id, *company_id));
    keys.dedup();
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    let (companies, ids): (Vec<Uuid>, Vec<Uuid>) = keys.into_iter().unzip();
    let rows: Vec<(Uuid, Uuid, bool, bool)> = sqlx::query_as(
        "SELECT p.company_id, p.id, p.deleted_at IS NULL, p.category = 'grain'
         FROM inventory.products p
         WHERE (p.company_id, p.id) IN (SELECT * FROM unnest($1::uuid[], $2::uuid[]))
         ORDER BY p.id FOR SHARE",
    )
    .bind(&companies)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(company_id, id, active, grain)| ((company_id, id), (active, grain)))
        .collect())
}

type ProductLocks = HashMap<(Uuid, Uuid), (bool, bool)>;

type GrainProducts = HashSet<(Uuid, Uuid)>;

pub(super) async fn lock_references(
    conn: &mut PgConnection,
    movements: &[Movement],
) -> Result<Result<GrainProducts, &'static str>, RepositoryError> {
    let lines = || movements.iter().flat_map(|movement| movement.lines());
    let products = lock_products(
        conn,
        lines()
            .map(|line| (line.company_id(), line.product_id()))
            .collect(),
    )
    .await?;
    let harvests = locked_rows(
        conn,
        "SELECT id, deleted_at IS NULL FROM inventory.harvests
         WHERE id = ANY($1) ORDER BY id FOR SHARE",
        lines()
            .filter_map(MovementLine::harvest_id)
            .chain(movements.iter().filter_map(Movement::used_in_harvest_id))
            .collect(),
    )
    .await?;

    for movement in movements {
        let needs_active = movement.needs_active_references();
        if movement.lines().iter().any(|line| {
            !products
                .get(&(line.company_id(), line.product_id()))
                .is_some_and(|(active, _)| *active || !needs_active)
        }) {
            return Ok(Err("product"));
        }
        if movement
            .lines()
            .iter()
            .filter_map(MovementLine::harvest_id)
            .chain(movement.used_in_harvest_id())
            .any(|harvest_id| !usable(&harvests, harvest_id, needs_active))
        {
            return Ok(Err("harvest"));
        }
    }
    Ok(Ok(products
        .into_iter()
        .filter_map(|(key, (_, grain))| grain.then_some(key))
        .collect()))
}

async fn shortfall(
    conn: &mut PgConnection,
    key: Key,
    index: usize,
    line: usize,
    quantity: i64,
) -> Result<Shortfall, RepositoryError> {
    let current: i64 = sqlx::query_scalar(
        "SELECT quantity FROM inventory.stock_balances
         WHERE company_id = $1 AND product_id = $2
           AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
         FOR UPDATE",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_default();
    Ok(Shortfall {
        index,
        line,
        company_id: key.0,
        product_id: key.1,
        owner_id: key.2,
        harvest_id: key.3,
        current,
        resulting: current.saturating_add(quantity),
    })
}

type Applied = (
    Vec<Vec<i64>>,
    Vec<NegativeBalance>,
    Vec<LineBalance>,
    Vec<Option<i64>>,
);

/// ADR 0052 A7.1 R1: what this closing's cover entries of the balance's
/// product and harvest, not reversed, already covered. Under the balance row's
/// lock when a cover entry is applied; without it for display.
pub(crate) async fn covered_by_closing(
    conn: &mut PgConnection,
    company_id: Uuid,
    closing_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(SUM(l.quantity), 0)::bigint
         FROM inventory.movements m
         JOIN inventory.movement_lines l ON l.company_id = m.company_id AND l.movement_id = m.id
         WHERE m.company_id = $1 AND m.covers_closing_id = $2
           AND l.product_id = $3 AND l.owner_id IS NULL
           AND l.harvest_id IS NOT DISTINCT FROM $4
           AND NOT EXISTS (
             SELECT 1 FROM inventory.movements r
             WHERE r.company_id = m.company_id AND r.origin = 'reversal' AND r.origin_id = m.id)",
    )
    .bind(company_id)
    .bind(closing_id)
    .bind(product_id)
    .bind(harvest_id)
    .fetch_one(&mut *conn)
    .await?)
}

/// ADR 0052 A5, step 3, under the balance row's lock: inventory holds the
/// closing's adjustment of the line's product and harvest, and the ticket has
/// no earlier stock movement.
async fn netting_holds(
    conn: &mut PgConnection,
    key: Key,
    movement: &Movement,
    closing_id: Uuid,
) -> Result<bool, RepositoryError> {
    sqlx::query(
        "SELECT 1 FROM inventory.stock_balances
         WHERE company_id = $1 AND product_id = $2
           AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
         FOR UPDATE",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
                  SELECT 1 FROM inventory.movements m
                  JOIN inventory.movement_lines l ON l.movement_id = m.id
                  WHERE m.company_id = $1 AND m.kind = 'adjustment'
                    AND m.origin = 'harvest_closing' AND m.origin_id = $5
                    AND l.company_id = $1 AND l.product_id = $2 AND l.owner_id IS NULL
                    AND l.harvest_id IS NOT DISTINCT FROM $4 AND l.quantity > 0)
                AND NOT EXISTS (
                  SELECT 1 FROM inventory.movements
                  WHERE company_id = $1 AND origin = 'ticket' AND origin_id = $6 AND id <> $7)",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(closing_id)
    .bind(movement.origin().id())
    .bind(movement.id())
    .fetch_one(&mut *conn)
    .await?)
}

async fn apply_lines(
    conn: &mut PgConnection,
    movements: &[Movement],
    grains: &GrainProducts,
    confirmation: Confirmation,
) -> Result<Result<Applied, Registration>, RepositoryError> {
    let mut order: Vec<(Key, usize, usize)> = movements
        .iter()
        .enumerate()
        .flat_map(|(index, movement)| {
            movement
                .lines()
                .iter()
                .enumerate()
                .map(move |(line, item)| (item.balance_key(), index, line))
        })
        .collect();
    order.sort();

    let mut costs: Vec<Vec<i64>> = movements
        .iter()
        .map(|movement| vec![0; movement.lines().len()])
        .collect();
    let mut from_origin = Vec::new();
    let mut negatives = Vec::new();
    let mut balances = Vec::new();
    let mut remainders: Vec<Option<i64>> = vec![None; movements.len()];
    for (key, index, number) in order {
        let movement = &movements[index];
        let line = &movement.lines()[number];
        let mut policy = stock_policy::negative_policy(
            movement,
            number,
            grains.contains(&(line.company_id(), line.product_id())),
        );
        if let Some(netted) = movement.netted_surplus()
            && policy == NegativePolicy::Always
            && line.owner_id().is_none()
            && !netting_holds(conn, key, movement, netted.closing_id()).await?
        {
            policy = NegativePolicy::Never;
        }
        let confirmed =
            movement.negative_balance_confirmed() || confirmation == Confirmation::Assume;
        let below_zero = policy == NegativePolicy::Always
            || (policy == NegativePolicy::OnConfirmation && confirmed);
        if below_zero {
            let Some((left, taken)) = decrease_below_zero(conn, key, -line.quantity()).await?
            else {
                return Ok(Err(Registration::Overflow(index, number)));
            };
            balances.push(LineBalance {
                index,
                line: number,
                company_id: key.0,
                product_id: key.1,
                owner_id: key.2,
                harvest_id: key.3,
                current: left.saturating_sub(line.quantity()),
                resulting: left,
                confirmation_required: left < 0
                    && policy == NegativePolicy::OnConfirmation
                    && !movement.negative_balance_confirmed(),
            });
            if left < 0 {
                negatives.push(NegativeBalance {
                    movement_id: movement.id(),
                    company_id: key.0,
                    product_id: key.1,
                    owner_id: key.2,
                    harvest_id: key.3,
                    quantity: left,
                });
            }
            costs[index][number] = -taken;
        } else if line.quantity() < 0 {
            let fixed = line.cost().known().map(|cost| -cost);
            let (taken, left) = match decrease(conn, key, -line.quantity(), fixed).await? {
                Some(applied) => applied,
                None => {
                    let shortfall = shortfall(conn, key, index, number, line.quantity()).await?;
                    let retried = if shortfall.resulting >= 0 {
                        decrease(conn, key, -line.quantity(), fixed).await?
                    } else {
                        None
                    };
                    match retried {
                        Some(applied) => applied,
                        None => {
                            return Ok(Err(if policy == NegativePolicy::OnConfirmation {
                                Registration::NegativeUnconfirmed(shortfall)
                            } else {
                                Registration::InsufficientStock(shortfall)
                            }));
                        }
                    }
                }
            };
            balances.push(LineBalance {
                index,
                line: number,
                company_id: key.0,
                product_id: key.1,
                owner_id: key.2,
                harvest_id: key.3,
                current: left.saturating_sub(line.quantity()),
                resulting: left,
                confirmation_required: false,
            });
            costs[index][number] = -taken;
        } else {
            if let Some(cover) = movement.negative_cover()
                && line.owner_id().is_none()
            {
                let locked = shortfall(conn, key, index, number, line.quantity()).await?;
                let covered =
                    covered_by_closing(conn, key.0, cover.closing_id(), key.1, key.3).await?;
                match cover.admit(line.quantity(), locked.current, covered) {
                    Ok(remaining) => remainders[index] = Some(remaining),
                    Err(refusal) => return Ok(Err(Registration::CoverRefused(locked, refusal))),
                }
            }
            let added = match line.cost() {
                LineCost::Known(cost) => cost,
                LineCost::FromOrigin => {
                    from_origin.push((key, index, number));
                    0
                }
                LineCost::Average => 0,
            };
            if !increase(
                conn,
                key,
                line.quantity(),
                added,
                matches!(movement.origin(), MovementOrigin::Reversal(_)),
            )
            .await?
            {
                return Ok(Err(Registration::Overflow(index, number)));
            }
            costs[index][number] = added;
        }
    }
    for (key, index, number) in from_origin {
        let cost = -costs[index][0];
        if cost != 0
            && !add_value(conn, key, cost, movements[index].lines()[number].quantity()).await?
        {
            return Ok(Err(Registration::Overflow(index, number)));
        }
        costs[index][number] = cost;
    }
    balances.sort_by_key(|balance| (balance.index, balance.line));
    Ok(Ok((costs, negatives, balances, remainders)))
}

pub(super) type Staged = (Vec<Movement>, Vec<NegativeBalance>, Vec<LineBalance>);

/// Every step of a registration before its end: the caller commits it
/// (`register`, `register_batch`) or rolls it back (`check_register`).
pub(super) async fn stage(
    conn: &mut PgConnection,
    movements: &[Movement],
    records: RecordMovements<'_>,
    confirmation: Confirmation,
) -> Result<Result<Staged, Registration>, RepositoryError> {
    let grains = match lock_references(conn, movements).await? {
        Ok(grains) => grains,
        Err(entity) => return Ok(Err(Registration::Unavailable(entity))),
    };
    insert_headers(conn, movements).await?;
    let (costs, negatives, balances, remainders) =
        match apply_lines(conn, movements, &grains, confirmation).await? {
            Ok(applied) => applied,
            Err(refused) => return Ok(Err(refused)),
        };
    let settled = movements
        .iter()
        .zip(&costs)
        .zip(&remainders)
        .map(|((movement, costs), remaining)| {
            let cover = movement
                .negative_cover()
                .zip(*remaining)
                .map(|(cover, remaining)| cover.with_remaining(remaining));
            movement
                .clone()
                .settle(costs)
                .map(|settled| settled.covering_negative(cover))
                .map_err(corrupt)
        })
        .collect::<Result<Vec<_>, _>>()?;
    insert_lines(conn, &settled).await?;

    let written = records(&settled, &negatives);
    let envelopes: Vec<EventEnvelope> = written
        .actions
        .iter()
        .map(ActionPerformed::envelope)
        .chain(written.events)
        .collect();
    outbox::enqueue_events(conn, &envelopes).await?;
    Ok(Ok((settled, negatives, balances)))
}

async fn bounded(conn: &mut PgConnection, limits: BatchLimits) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT set_config('lock_timeout', $1, true), set_config('statement_timeout', $2, true)",
    )
    .bind(format!("{}ms", limits.lock_timeout.as_millis()))
    .bind(format!("{}ms", limits.deadline.as_millis()))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn deadline_passed() -> RepositoryError {
    RepositoryError::Conflict(CONTENTION.to_string())
}

#[async_trait]
impl MovementRepository for PgMovementRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError> {
        let rows: Vec<MovementRow> = sqlx::query_as(concat!(
            select_movements!(),
            " WHERE m.id = $2 AND EXISTS (
                SELECT 1 FROM inventory.movement_lines l
                WHERE l.movement_id = m.id AND l.company_id = $1)"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(self.with_lines(rows).await?.into_iter().next())
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: MovementOrigin,
    ) -> Result<Vec<Movement>, RepositoryError> {
        let rows: Vec<MovementRow> = sqlx::query_as(concat!(
            select_movements!(),
            " WHERE m.company_id = $1 AND m.origin = $2 AND m.origin_id IS NOT DISTINCT FROM $3
              ORDER BY m.created_at, m.id"
        ))
        .bind(company_id)
        .bind(origin.kind().as_str())
        .bind(origin.id())
        .fetch_all(&self.pool)
        .await?;
        self.with_lines(rows).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError> {
        let kind = filter.kind.map(|kind| kind.as_str());
        let origin = filter.origin.map(|origin| origin.as_str());
        let rows: Vec<MovementRow> = sqlx::query_as(concat!(
            select_movements!(),
            filter_movements!(),
            " ORDER BY m.created_at DESC, m.id DESC LIMIT $13 OFFSET $14"
        ))
        .bind(company_id)
        .bind(filter.product_id)
        .bind(filter.owner.mode())
        .bind(filter.owner.id())
        .bind(filter.harvest.mode())
        .bind(filter.harvest.id())
        .bind(kind)
        .bind(filter.used_in_harvest_id)
        .bind(origin)
        .bind(filter.origin_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = self.with_lines(rows).await?;

        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM inventory.movements m",
            filter_movements!()
        ))
        .bind(company_id)
        .bind(filter.product_id)
        .bind(filter.owner.mode())
        .bind(filter.owner.id())
        .bind(filter.harvest.mode())
        .bind(filter.harvest.id())
        .bind(kind)
        .bind(filter.used_in_harvest_id)
        .bind(origin)
        .bind(filter.origin_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn used_in(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<UsedItem>, RepositoryError> {
        let rows: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT l.product_id,
                    LEAST(GREATEST(-sum(l.quantity), -9223372036854775808), 9223372036854775807)::bigint,
                    LEAST(GREATEST(-sum(l.cost), -9223372036854775808), 9223372036854775807)::bigint
             FROM inventory.movement_lines l
             JOIN inventory.movements m ON m.id = l.movement_id
             LEFT JOIN inventory.movements o ON m.origin = 'reversal' AND o.id = m.origin_id
             LEFT JOIN inventory.products p ON p.id = l.product_id
             WHERE l.company_id = $1
               AND (m.used_in_harvest_id = $2 OR o.used_in_harvest_id = $2)
             GROUP BY l.product_id
             HAVING sum(l.quantity) <> 0 OR sum(l.cost) <> 0
             ORDER BY min(p.name), l.product_id",
        )
        .bind(company_id)
        .bind(harvest_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|(product_id, quantity, cost)| UsedItem {
                product_id,
                quantity,
                cost,
            })
            .collect())
    }

    async fn register(
        &self,
        movements: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = inbox
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(Registration::AlreadyProcessed);
        }
        let (settled, negatives, _) =
            match stage(&mut tx, movements, records, Confirmation::AsSent).await? {
                Ok(staged) => staged,
                Err(refused) => return Ok(refused),
            };
        tx.commit().await?;
        Ok(Registration::Registered(settled, negatives))
    }

    async fn register_batch(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        limits: BatchLimits,
    ) -> Result<Registration, RepositoryError> {
        let before_commit = async {
            let mut tx = self.pool.begin().await?;
            bounded(&mut tx, limits).await?;
            let staged = stage(&mut tx, movements, records, Confirmation::AsSent).await?;
            Ok::<_, RepositoryError>((tx, staged))
        };
        let (mut tx, staged) = tokio::time::timeout(limits.deadline, before_commit)
            .await
            .map_err(|_| deadline_passed())?
            .map_err(contention)?;
        let (settled, negatives, _) = match staged {
            Ok(staged) => staged,
            Err(refused) => return Ok(refused),
        };
        sqlx::query("SELECT set_config('statement_timeout', '0', true)")
            .execute(&mut *tx)
            .await
            .map_err(|error| contention(error.into()))?;
        tx.commit().await?;
        Ok(Registration::Registered(settled, negatives))
    }

    async fn check_register(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        limits: BatchLimits,
    ) -> Result<Checked, RepositoryError> {
        let checked = async {
            let mut tx = self.pool.begin().await?;
            bounded(&mut tx, limits).await?;
            let staged = stage(&mut tx, movements, records, Confirmation::Assume).await?;
            tx.rollback().await?;
            Ok::<_, RepositoryError>(match staged {
                Ok((_, _, balances)) => Checked::Passed(balances),
                Err(refused) => Checked::Refused(refused),
            })
        };
        tokio::time::timeout(limits.deadline, checked)
            .await
            .map_err(|_| deadline_passed())?
            .map_err(contention)
    }

    async fn answer(
        &self,
        inbox: &InboxEntry,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, inbox).await? {
            return Ok(false);
        }
        outbox::enqueue_events(&mut tx, events).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::movement_repository::MovementRecords;
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::repositories::traits::scope::{HarvestScope, OwnerScope};
    use crate::application::usecases::fixtures::{diesel, inbox, soybean, soybean_harvest};
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::movement::MovementDraft;
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::movement::closing_cover::{
        CoverRefusal, NegativeCover, NettedSurplus,
    };
    use crate::enterprise::value_objects::period::Period;
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn records(saved: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
        MovementRecords {
            actions: saved.iter().map(|movement| action(movement.id())).collect(),
            events: Vec::new(),
        }
    }

    async fn stored(pool: &PgPool, products: &[&Product]) {
        let repository = PgProductRepository::new(pool.clone());
        for product in products {
            repository
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
    }

    fn movement(kind: MovementKind, origin: MovementOrigin, lines: Vec<MovementLine>) -> Movement {
        Movement::new(MovementDraft {
            company_id: lines[0].company_id(),
            kind,
            origin,
            transfer_purpose: (kind == MovementKind::Transfer
                && lines[0].company_id() == lines[1].company_id())
            .then_some(TransferPurpose::Correction),
            reason: matches!(kind, MovementKind::Adjustment | MovementKind::Loss)
                .then(|| "Contagem".to_string()),
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: shared_kernel::now(),
            lines,
        })
        .unwrap()
    }

    fn line(
        product: &Product,
        owner_id: Option<Uuid>,
        quantity: i64,
        cost: LineCost,
    ) -> MovementLine {
        MovementLine::new(
            product.company_id(),
            product.id(),
            owner_id,
            None,
            quantity,
            cost,
        )
    }

    fn entry_of(product: &Product, owner_id: Option<Uuid>, quantity: i64, cost: i64) -> Movement {
        movement(
            MovementKind::Entry,
            MovementOrigin::Manual,
            vec![line(product, owner_id, quantity, LineCost::Known(cost))],
        )
    }

    fn exit_of(product: &Product, quantity: i64) -> Movement {
        movement(
            MovementKind::Exit,
            MovementOrigin::Manual,
            vec![line(product, None, -quantity, LineCost::Average)],
        )
    }

    async fn register(repository: &PgMovementRepository, movement: &Movement) -> Registration {
        repository
            .register(std::slice::from_ref(movement), None, &records)
            .await
            .unwrap()
    }

    async fn settled(repository: &PgMovementRepository, movement: &Movement) -> Movement {
        match register(repository, movement).await {
            Registration::Registered(mut saved, _) => saved.remove(0),
            other => panic!("expected the movement, got {other:?}"),
        }
    }

    async fn balance(pool: &PgPool, product: &Product, owner_id: Option<Uuid>) -> (i64, i64) {
        sqlx::query_as(
            "SELECT quantity, value FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND owner_id IS NOT DISTINCT FROM $3
               AND harvest_id IS NULL",
        )
        .bind(product.company_id())
        .bind(product.id())
        .bind(owner_id)
        .fetch_optional(pool)
        .await
        .unwrap()
        .unwrap_or_default()
    }

    async fn count(pool: &PgPool, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_line_with_another_companys_grain_is_refused_as_a_missing_product_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let elsewhere = soybean(Uuid::now_v7());
        stored(&pool, &[&elsewhere]).await;
        let company_id = Uuid::now_v7();
        let withdrawal = movement(
            MovementKind::Exit,
            MovementOrigin::Manual,
            vec![MovementLine::new(
                company_id,
                elsewhere.id(),
                Some(Uuid::now_v7()),
                None,
                -1_000,
                LineCost::Average,
            )],
        );

        let refused = register(&PgMovementRepository::new(pool.clone()), &withdrawal).await;

        assert_eq!(refused, Registration::Unavailable("product"));
        assert_eq!(count(&pool, "inventory.stock_balances").await, 0);
        assert_eq!(count(&pool, "inventory.movements").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn entries_into_the_company_stock_add_up_in_one_balance(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());

        settled(&repository, &entry_of(&diesel, None, 2_000_000, 1_200_000)).await;
        settled(&repository, &entry_of(&diesel, None, 1_000_000, 630_000)).await;

        assert_eq!(balance(&pool, &diesel, None).await, (3_000_000, 1_830_000));
        assert_eq!(count(&pool, "inventory.stock_balances").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_takes_out_the_average_cost_and_keeps_it_on_its_line(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 2_000_000, 1_200_000)).await;
        settled(&repository, &entry_of(&diesel, None, 1_000_000, 630_000)).await;

        let exit = settled(&repository, &exit_of(&diesel, 1_200_000)).await;

        assert_eq!(exit.lines()[0].cost(), LineCost::Known(-732_000));
        assert_eq!(balance(&pool, &diesel, None).await, (1_800_000, 1_098_000));
        let reloaded = repository
            .find_by_id(diesel.company_id(), exit.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reloaded, exit);
    }

    #[sqlx::test(migrations = false)]
    async fn taking_out_everything_leaves_no_value_behind(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 3, 100)).await;
        settled(&repository, &exit_of(&diesel, 1)).await;

        let last = settled(&repository, &exit_of(&diesel, 2)).await;

        assert_eq!(last.lines()[0].cost(), LineCost::Known(-67));
        assert_eq!(balance(&pool, &diesel, None).await, (0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_above_the_balance_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 1_000, 600)).await;
        let before = outbox_types(&pool).await.len();
        let entry = inbox("inventory.test");

        let registration = repository
            .register(&[exit_of(&diesel, 1_001)], Some(&entry), &records)
            .await
            .unwrap();

        assert!(matches!(registration, Registration::InsufficientStock(_)));
        assert_eq!(balance(&pool, &diesel, None).await, (1_000, 600));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(count(&pool, "inventory.inbox").await, 0);
        assert_eq!(outbox_types(&pool).await.len(), before);
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_inbox_entry_registers_and_answers_once(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let entry = inbox("inventory.test");
        let movement = entry_of(&diesel, None, 10, 1);

        let first = repository
            .register(std::slice::from_ref(&movement), Some(&entry), &records)
            .await
            .unwrap();
        let again = repository
            .register(&[entry_of(&diesel, None, 10, 1)], Some(&entry), &records)
            .await
            .unwrap();

        assert!(matches!(first, Registration::Registered(..)));
        assert_eq!(again, Registration::AlreadyProcessed);
        assert!(!repository.answer(&entry, &[]).await.unwrap());
        assert!(
            repository
                .answer(&inbox("inventory.test"), &[])
                .await
                .unwrap()
        );
        assert_eq!(balance(&pool, &diesel, None).await, (10, 1));
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_carries_the_average_cost_to_its_destination_in_either_order(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Uuid::now_v7();
        settled(&repository, &entry_of(&diesel, Some(joao), 1_000, 600)).await;

        let to_company = settled(
            &repository,
            &movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(&diesel, Some(joao), -400, LineCost::Average),
                    line(&diesel, None, 400, LineCost::FromOrigin),
                ],
            ),
        )
        .await;
        let back = settled(
            &repository,
            &movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(&diesel, None, -100, LineCost::Average),
                    line(&diesel, Some(joao), 100, LineCost::FromOrigin),
                ],
            ),
        )
        .await;

        assert_eq!(to_company.lines()[1].cost(), LineCost::Known(240));
        assert_eq!(back.lines()[1].cost(), LineCost::Known(60));
        assert_eq!(balance(&pool, &diesel, Some(joao)).await, (700, 420));
        assert_eq!(balance(&pool, &diesel, None).await, (300, 180));
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_takes_out_the_entry_cost_without_a_negative_value_and_happens_once(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 1_000, 100)).await;
        let expensive = settled(&repository, &entry_of(&diesel, None, 500, 900)).await;
        settled(&repository, &exit_of(&diesel, 600)).await;
        assert_eq!(balance(&pool, &diesel, None).await, (900, 600));

        let reversal = settled(
            &repository,
            &Movement::reversal(&expensive, shared_kernel::now()).unwrap(),
        )
        .await;

        assert_eq!(reversal.lines()[0].cost(), LineCost::Known(-900));
        assert_eq!(balance(&pool, &diesel, None).await, (400, 0));
        let reversed = repository
            .find_by_id(diesel.company_id(), expensive.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reversed.reversed_by_id(), Some(reversal.id()));
        assert!(matches!(
            repository
                .register(
                    &[Movement::reversal(&expensive, shared_kernel::now()).unwrap()],
                    None,
                    &records
                )
                .await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_between_companies_shows_in_both_and_the_line_filters_match_one_line(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let origin = soybean(Uuid::now_v7());
        let destination = soybean(Uuid::now_v7());
        stored(&pool, &[&origin, &destination]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Uuid::now_v7();
        let entry = settled(&repository, &entry_of(&origin, Some(joao), 5_000, 0)).await;
        let transfer = settled(
            &repository,
            &movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(&origin, Some(joao), -1_000, LineCost::Known(0)),
                    line(&destination, None, 1_000, LineCost::Known(0)),
                ],
            ),
        )
        .await;
        let page = PageRequest::new(None, None).unwrap();
        let ids = |page: Page<Movement>| page.items.iter().map(Movement::id).collect::<Vec<_>>();

        let there = repository
            .list(destination.company_id(), &MovementFilter::default(), &page)
            .await
            .unwrap();
        let joaos = repository
            .list(
                origin.company_id(),
                &MovementFilter {
                    owner: OwnerScope::Partner(joao),
                    ..MovementFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let company_stock_here = repository
            .list(
                origin.company_id(),
                &MovementFilter {
                    owner: OwnerScope::Company,
                    harvest: HarvestScope::Without,
                    ..MovementFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let entries = repository
            .list(
                origin.company_id(),
                &MovementFilter {
                    kind: Some(MovementKind::Entry),
                    ..MovementFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let later = repository
            .list(
                origin.company_id(),
                &MovementFilter {
                    period: Period::new(Some(shared_kernel::now() + Duration::minutes(1)), None)
                        .unwrap(),
                    ..MovementFilter::default()
                },
                &page,
            )
            .await
            .unwrap();

        assert_eq!(ids(there), [transfer.id()]);
        assert!(
            repository
                .find_by_id(destination.company_id(), transfer.id())
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            repository
                .find_by_id(destination.company_id(), entry.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(joaos.total, 2);
        assert_eq!(ids(joaos), [transfer.id(), entry.id()]);
        assert_eq!(company_stock_here.total, 0);
        assert_eq!(ids(entries), [entry.id()]);
        assert_eq!(later.total, 0);
        assert_eq!(balance(&pool, &destination, None).await, (1_000, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_movements_of_an_origin(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let purchase_id = Uuid::now_v7();
        let entries: Vec<Movement> = (0..2)
            .map(|_| {
                movement(
                    MovementKind::Entry,
                    MovementOrigin::InputPurchase(purchase_id),
                    vec![line(&diesel, None, 10, LineCost::Known(5))],
                )
            })
            .collect();
        repository.register(&entries, None, &records).await.unwrap();
        settled(&repository, &entry_of(&diesel, None, 10, 5)).await;

        let found = repository
            .find_by_origin(
                diesel.company_id(),
                MovementOrigin::InputPurchase(purchase_id),
            )
            .await
            .unwrap();

        assert_eq!(found.len(), 2);
        assert_eq!(balance(&pool, &diesel, None).await, (30, 15));
    }

    #[sqlx::test(migrations = false)]
    async fn used_in_sums_what_the_harvest_used_minus_the_reversals(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let harvest = soybean_harvest(diesel.company_id());
        stored_harvest(&pool, &harvest).await;
        let harvest_id = harvest.id();
        settled(&repository, &entry_of(&diesel, None, 3_000_000, 1_830_000)).await;
        let used = |quantity: i64| {
            Movement::new(MovementDraft {
                used_in_harvest_id: Some(harvest_id),
                company_id: diesel.company_id(),
                kind: MovementKind::Exit,
                origin: MovementOrigin::Manual,
                transfer_purpose: None,
                reason: None,
                counterparty_id: None,
                occurred_at: shared_kernel::now(),
                lines: vec![line(&diesel, None, -quantity, LineCost::Average)],
            })
            .unwrap()
        };
        settled(&repository, &used(1_200_000)).await;
        let reversed = settled(&repository, &used(100_000)).await;
        settled(
            &repository,
            &Movement::reversal(&reversed, shared_kernel::now()).unwrap(),
        )
        .await;
        settled(&repository, &exit_of(&diesel, 1_000)).await;

        let items = repository
            .used_in(diesel.company_id(), harvest_id)
            .await
            .unwrap();

        assert_eq!(
            items,
            [UsedItem {
                product_id: diesel.id(),
                quantity: 1_200_000,
                cost: 732_000
            }]
        );
    }

    async fn exits_at_once(
        repository: &std::sync::Arc<PgMovementRepository>,
        exits: Vec<Movement>,
    ) -> Vec<Registration> {
        let tasks: Vec<_> = exits
            .into_iter()
            .map(|exit| {
                let repository = repository.clone();
                tokio::spawn(async move {
                    repository
                        .register(std::slice::from_ref(&exit), None, &records)
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut results = Vec::new();
        for task in tasks {
            results.push(task.await.unwrap());
        }
        results
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_exits_never_take_the_balance_below_zero_and_conserve_the_value(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        settled(&repository, &entry_of(&diesel, None, 1_000, 601)).await;

        let results = exits_at_once(
            &repository,
            (0..25).map(|_| exit_of(&diesel, 100)).collect(),
        )
        .await;

        let registered: Vec<&Movement> = results
            .iter()
            .filter_map(|result| match result {
                Registration::Registered(saved, _) => Some(&saved[0]),
                _ => None,
            })
            .collect();
        let refused = results
            .iter()
            .filter(|result| matches!(result, Registration::InsufficientStock(_)))
            .count();
        let taken: i64 = registered
            .iter()
            .map(|exit| exit.lines()[0].cost().known().unwrap())
            .sum();
        assert_eq!(registered.len(), 10);
        assert_eq!(refused, 15);
        assert_eq!(taken, -601);
        assert_eq!(balance(&pool, &diesel, None).await, (0, 0));
        assert_eq!(count(&pool, "inventory.movements").await, 11);
        assert_eq!(count(&pool, "inventory.movement_lines").await, 11);
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_exits_of_one_unit_take_out_exactly_the_stock_value(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        settled(&repository, &entry_of(&diesel, None, 37, 1_000)).await;

        let results =
            exits_at_once(&repository, (0..37).map(|_| exit_of(&diesel, 1)).collect()).await;

        let taken: i64 = results
            .iter()
            .map(|result| match result {
                Registration::Registered(saved, _) => saved[0].lines()[0].cost().known().unwrap(),
                other => panic!("expected the exit, got {other:?}"),
            })
            .sum();
        assert_eq!(taken, -1_000);
        assert_eq!(balance(&pool, &diesel, None).await, (0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_entries_into_a_new_balance_add_up_without_a_unique_violation(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));

        let results = exits_at_once(
            &repository,
            (0..20).map(|_| entry_of(&diesel, None, 10, 7)).collect(),
        )
        .await;

        assert!(
            results
                .iter()
                .all(|result| matches!(result, Registration::Registered(..)))
        );
        assert_eq!(balance(&pool, &diesel, None).await, (200, 140));
        assert_eq!(count(&pool, "inventory.stock_balances").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn opposite_transfers_at_once_do_not_deadlock_and_keep_the_total(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        let joao = Uuid::now_v7();
        settled(&repository, &entry_of(&diesel, Some(joao), 1_000, 600)).await;
        settled(&repository, &entry_of(&diesel, None, 1_000, 900)).await;
        let transfer = |from: Option<Uuid>, to: Option<Uuid>| {
            movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(&diesel, from, -10, LineCost::Average),
                    line(&diesel, to, 10, LineCost::FromOrigin),
                ],
            )
        };
        let transfers: Vec<Movement> = (0..30)
            .map(|index| {
                if index % 2 == 0 {
                    transfer(Some(joao), None)
                } else {
                    transfer(None, Some(joao))
                }
            })
            .collect();

        let results = exits_at_once(&repository, transfers).await;

        assert!(
            results
                .iter()
                .all(|result| matches!(result, Registration::Registered(..)))
        );
        let (joao_quantity, joao_value) = balance(&pool, &diesel, Some(joao)).await;
        let (company_quantity, company_value) = balance(&pool, &diesel, None).await;
        assert_eq!(joao_quantity + company_quantity, 2_000);
        assert_eq!(joao_value + company_value, 1_500);
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_reversals_of_one_movement_register_one_and_conflict_the_others(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        let purchase_id = Uuid::now_v7();
        let entry = settled(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::InputPurchase(purchase_id),
                vec![line(&diesel, None, 400, LineCost::Known(300))],
            ),
        )
        .await;
        settled(&repository, &entry_of(&diesel, None, 1_000, 100)).await;

        let tasks: Vec<_> = (0..8)
            .map(|_| {
                let repository = repository.clone();
                let reversal = Movement::reversal(&entry, shared_kernel::now()).unwrap();
                tokio::spawn(async move {
                    repository
                        .register(std::slice::from_ref(&reversal), None, &records)
                        .await
                })
            })
            .collect();
        let mut registered = 0;
        let mut conflicts = 0;
        for task in tasks {
            match task.await.unwrap() {
                Ok(Registration::Registered(..)) => registered += 1,
                Err(RepositoryError::Conflict(_)) => conflicts += 1,
                other => panic!("unexpected result {other:?}"),
            }
        }

        assert_eq!((registered, conflicts), (1, 7));
        assert_eq!(balance(&pool, &diesel, None).await, (1_000, 100));
        assert_eq!(
            count(&pool, "inventory.movements").await,
            3,
            "the entry, the other entry and a single reversal"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_and_an_exit_at_once_leave_only_one_of_them_with_the_stock(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));

        for _ in 0..5 {
            let entry = settled(&repository, &entry_of(&diesel, None, 100, 50)).await;
            let reversal = Movement::reversal(&entry, shared_kernel::now()).unwrap();
            let exit = exit_of(&diesel, 100);
            let (reversed, taken) = {
                let (first, second) = (repository.clone(), repository.clone());
                let reversal_task = tokio::spawn(async move {
                    first
                        .register(std::slice::from_ref(&reversal), None, &records)
                        .await
                        .unwrap()
                });
                let exit_task = tokio::spawn(async move {
                    second
                        .register(std::slice::from_ref(&exit), None, &records)
                        .await
                        .unwrap()
                });
                (reversal_task.await.unwrap(), exit_task.await.unwrap())
            };

            let wins = [&reversed, &taken]
                .iter()
                .filter(|result| matches!(result, Registration::Registered(..)))
                .count();
            assert_eq!(wins, 1, "{reversed:?} {taken:?}");
            assert_eq!(balance(&pool, &diesel, None).await, (0, 0));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_event_delivered_at_once_registers_the_movement_once(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        let entry = inbox("inventory.test");

        let tasks: Vec<_> = (0..6)
            .map(|_| {
                let repository = repository.clone();
                let movement = entry_of(&diesel, None, 10, 5);
                tokio::spawn(async move {
                    repository
                        .register(std::slice::from_ref(&movement), Some(&entry), &records)
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut registered = 0;
        for task in tasks {
            match task.await.unwrap() {
                Registration::Registered(..) => registered += 1,
                Registration::AlreadyProcessed => {}
                other => panic!("unexpected {other:?}"),
            }
        }

        assert_eq!(registered, 1);
        assert_eq!(balance(&pool, &diesel, None).await, (10, 5));
        assert_eq!(count(&pool, "inventory.inbox").await, 1);
    }

    async fn wait_until_a_statement_waits_for_a_lock(pool: &PgPool) {
        for _ in 0..500 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting > 0 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("no statement waited for the lock");
    }

    async fn two_exits_one_waiting_for_the_other(
        pool: &PgPool,
        quantity: i64,
        value: i64,
        moved: i64,
    ) -> (Option<i64>, Option<i64>, (i64, i64)) {
        let key = (Uuid::now_v7(), Uuid::now_v7(), None, None);
        let mut setup = pool.acquire().await.unwrap();
        increase(&mut setup, key, quantity, value, false)
            .await
            .unwrap();
        drop(setup);

        let mut first = pool.begin().await.unwrap();
        let taken_first = decrease(&mut first, key, moved, None)
            .await
            .unwrap()
            .map(|(cost, _)| cost);
        let waiting_pool = pool.clone();
        let second = tokio::spawn(async move {
            let mut second = waiting_pool.begin().await.unwrap();
            let taken = decrease(&mut second, key, moved, None)
                .await
                .unwrap()
                .map(|(cost, _)| cost);
            second.commit().await.unwrap();
            taken
        });
        wait_until_a_statement_waits_for_a_lock(pool).await;
        first.commit().await.unwrap();
        let taken_second = second.await.unwrap();

        let left: (i64, i64) = sqlx::query_as(
            "SELECT quantity, value FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2",
        )
        .bind(key.0)
        .bind(key.1)
        .fetch_one(pool)
        .await
        .unwrap();
        (taken_first, taken_second, left)
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_that_waited_for_the_lock_takes_the_average_of_the_row_the_first_left(
        pool: PgPool,
    ) {
        migrate(&pool).await;

        let (first, second, left) =
            two_exits_one_waiting_for_the_other(&pool, 300, 1_000, 100).await;

        assert_eq!(first, Some(333));
        assert_eq!(second, Some(334));
        assert_eq!(left, (100, 333));
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_that_waited_for_the_lock_and_no_longer_fits_is_refused(pool: PgPool) {
        migrate(&pool).await;

        let (first, second, left) = two_exits_one_waiting_for_the_other(&pool, 150, 90, 100).await;

        assert_eq!(first, Some(60));
        assert_eq!(second, None);
        assert_eq!(left, (50, 30));
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_product_takes_only_an_input_purchase_entry(pool: PgPool) {
        migrate(&pool).await;
        let mut diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        diesel.remove();
        PgProductRepository::new(pool.clone())
            .save(&diesel, &action(diesel.id()))
            .await
            .unwrap();
        let repository = PgMovementRepository::new(pool.clone());

        let manual = register(&repository, &entry_of(&diesel, None, 10, 5)).await;
        let purchased = register(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::InputPurchase(Uuid::now_v7()),
                vec![line(&diesel, None, 10, LineCost::Known(5))],
            ),
        )
        .await;

        assert_eq!(manual, Registration::Unavailable("product"));
        assert!(matches!(purchased, Registration::Registered(..)));
        assert_eq!(balance(&pool, &diesel, None).await, (10, 5));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removal_and_an_entry_at_the_same_time_never_leave_a_removed_product_with_stock(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let products: Vec<Product> = (0..8)
            .map(|index| {
                Product::new(
                    company_id,
                    &format!("Diesel {index}"),
                    crate::enterprise::value_objects::product::category::ProductCategory::new(
                        "fuel",
                        Some("diesel_s10"),
                    )
                    .unwrap(),
                    crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit::Liter,
                )
                .unwrap()
            })
            .collect();
        stored(&pool, &products.iter().collect::<Vec<_>>()).await;

        let mut tasks = Vec::new();
        for product in &products {
            let entry_pool = pool.clone();
            let entry = entry_of(product, None, 10, 5);
            tasks.push(tokio::spawn(async move {
                PgMovementRepository::new(entry_pool)
                    .register(std::slice::from_ref(&entry), None, &records)
                    .await
                    .map(|_| ())
            }));
            let remove_pool = pool.clone();
            let mut removed = product.clone();
            removed.remove();
            tasks.push(tokio::spawn(async move {
                match PgProductRepository::new(remove_pool)
                    .save(&removed, &action(removed.id()))
                    .await
                {
                    Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                    Err(other) => Err(other),
                }
            }));
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }

        let broken: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.products p
             JOIN inventory.stock_balances b ON b.product_id = p.id
             WHERE p.deleted_at IS NOT NULL AND b.quantity <> 0",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(broken, 0);
    }

    async fn hold_removal(
        pool: &PgPool,
        table: &'static str,
        id: Uuid,
    ) -> sqlx::Transaction<'static, sqlx::Postgres> {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET deleted_at = now() WHERE id = $1"
        )))
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx
    }

    async fn hold_share_lock(
        pool: &PgPool,
        table: &'static str,
        id: Uuid,
    ) -> sqlx::Transaction<'static, sqlx::Postgres> {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT id FROM {table} WHERE id = $1 FOR SHARE"
        )))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        tx
    }

    fn grain_line(
        product: &Product,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) -> MovementLine {
        MovementLine::new(
            product.company_id(),
            product.id(),
            owner_id,
            harvest_id,
            quantity,
            LineCost::Known(0),
        )
    }

    async fn stored_harvest(pool: &PgPool, harvest: &Harvest) {
        PgHarvestRepository::new(pool.clone())
            .register(harvest, &action(harvest.id()))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_movement_that_waited_for_a_removal_finds_the_product_removed_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let removal = hold_removal(&pool, "inventory.products", diesel.id()).await;
        let entry = entry_of(&diesel, None, 10, 5);
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move {
            PgMovementRepository::new(waiting_pool)
                .register(std::slice::from_ref(&entry), None, &records)
                .await
                .unwrap()
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        removal.commit().await.unwrap();

        assert_eq!(waiting.await.unwrap(), Registration::Unavailable("product"));
        assert_eq!(count(&pool, "inventory.movements").await, 0);
        assert_eq!(count(&pool, "inventory.movement_lines").await, 0);
        assert_eq!(count(&pool, "inventory.stock_balances").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_movement_that_waited_for_a_removal_finds_the_harvest_removed_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        stored(&pool, &[&soybean]).await;
        stored_harvest(&pool, &harvest).await;
        let removal = hold_removal(&pool, "inventory.harvests", harvest.id()).await;
        let entry = movement(
            MovementKind::Entry,
            MovementOrigin::Manual,
            vec![grain_line(&soybean, None, Some(harvest.id()), 10)],
        );
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move {
            PgMovementRepository::new(waiting_pool)
                .register(std::slice::from_ref(&entry), None, &records)
                .await
                .unwrap()
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        removal.commit().await.unwrap();

        assert_eq!(waiting.await.unwrap(), Registration::Unavailable("harvest"));
        assert_eq!(count(&pool, "inventory.movements").await, 0);
        assert_eq!(count(&pool, "inventory.stock_balances").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn an_input_purchase_entry_and_a_reversal_that_waited_for_a_removal_still_register(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let earlier = settled(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::InputPurchase(Uuid::now_v7()),
                vec![line(&diesel, None, 40, LineCost::Known(20))],
            ),
        )
        .await;
        let removal = hold_removal(&pool, "inventory.products", diesel.id()).await;
        let purchased = movement(
            MovementKind::Entry,
            MovementOrigin::InputPurchase(Uuid::now_v7()),
            vec![line(&diesel, None, 10, LineCost::Known(5))],
        );
        let reversal = Movement::reversal(&earlier, shared_kernel::now()).unwrap();
        let tasks: Vec<_> = [purchased, reversal]
            .into_iter()
            .map(|movement| {
                let pool = pool.clone();
                tokio::spawn(async move {
                    PgMovementRepository::new(pool)
                        .register(std::slice::from_ref(&movement), None, &records)
                        .await
                        .unwrap()
                })
            })
            .collect();
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        removal.commit().await.unwrap();

        for task in tasks {
            assert!(matches!(task.await.unwrap(), Registration::Registered(..)));
        }
        assert_eq!(balance(&pool, &diesel, None).await, (10, 5));
        assert_eq!(count(&pool, "inventory.movements").await, 3);
    }

    async fn hold_purge(
        pool: &PgPool,
        table: &'static str,
        id: Uuid,
    ) -> sqlx::Transaction<'static, sqlx::Postgres> {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE id = $1"
        )))
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx
    }

    #[sqlx::test(migrations = false)]
    async fn an_input_purchase_entry_that_waited_for_a_purge_finds_the_product_gone_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let purge = hold_purge(&pool, "inventory.products", diesel.id()).await;
        let purchased = movement(
            MovementKind::Entry,
            MovementOrigin::InputPurchase(Uuid::now_v7()),
            vec![line(&diesel, None, 10, LineCost::Known(5))],
        );
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move {
            PgMovementRepository::new(waiting_pool)
                .register(std::slice::from_ref(&purchased), None, &records)
                .await
                .unwrap()
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        purge.commit().await.unwrap();

        assert_eq!(waiting.await.unwrap(), Registration::Unavailable("product"));
        assert_eq!(count(&pool, "inventory.movements").await, 0);
        assert_eq!(count(&pool, "inventory.movement_lines").await, 0);
        assert_eq!(count(&pool, "inventory.stock_balances").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_that_waited_for_a_purge_finds_the_product_gone_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let earlier = settled(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::InputPurchase(Uuid::now_v7()),
                vec![line(&diesel, None, 40, LineCost::Known(20))],
            ),
        )
        .await;
        let purge = hold_purge(&pool, "inventory.products", diesel.id()).await;
        let reversal = Movement::reversal(&earlier, shared_kernel::now()).unwrap();
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move {
            PgMovementRepository::new(waiting_pool)
                .register(std::slice::from_ref(&reversal), None, &records)
                .await
                .unwrap()
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        purge.commit().await.unwrap();

        assert_eq!(waiting.await.unwrap(), Registration::Unavailable("product"));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(balance(&pool, &diesel, None).await, (40, 20));
    }

    #[sqlx::test(migrations = false)]
    async fn a_product_removal_that_waited_for_a_movement_finds_its_stock_and_is_refused(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let mut diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let in_progress = hold_share_lock(&pool, "inventory.products", diesel.id()).await;
        diesel.remove();
        let removed = diesel.clone();
        let removing_pool = pool.clone();
        let removing = tokio::spawn(async move {
            PgProductRepository::new(removing_pool)
                .save(&removed, &action(removed.id()))
                .await
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        let mut in_progress = in_progress;
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, quantity, value)
             VALUES ($1, $2, 10, 5)",
        )
        .bind(diesel.company_id())
        .bind(diesel.id())
        .execute(&mut *in_progress)
        .await
        .unwrap();
        in_progress.commit().await.unwrap();

        assert!(matches!(
            removing.await.unwrap(),
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            PgProductRepository::new(pool.clone())
                .find_by_id(diesel.company_id(), diesel.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_harvest_removal_that_waited_for_a_movement_finds_its_stock_and_is_refused(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let mut harvest = soybean_harvest(Uuid::now_v7());
        stored_harvest(&pool, &harvest).await;
        let in_progress = hold_share_lock(&pool, "inventory.harvests", harvest.id()).await;
        harvest.remove();
        let removed = harvest.clone();
        let removing_pool = pool.clone();
        let removing = tokio::spawn(async move {
            PgHarvestRepository::new(removing_pool)
                .save(&removed, &action(removed.id()))
                .await
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        let mut in_progress = in_progress;
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, 10, 0)",
        )
        .bind(harvest.company_id())
        .bind(Uuid::now_v7())
        .bind(harvest.id())
        .execute(&mut *in_progress)
        .await
        .unwrap();
        in_progress.commit().await.unwrap();

        assert!(matches!(
            removing.await.unwrap(),
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            PgHarvestRepository::new(pool.clone())
                .find_by_id(harvest.company_id(), harvest.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_refused_registration_leaves_the_inbox_free_for_the_answer(pool: PgPool) {
        migrate(&pool).await;
        let mut diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        diesel.remove();
        PgProductRepository::new(pool.clone())
            .save(&diesel, &action(diesel.id()))
            .await
            .unwrap();
        let repository = PgMovementRepository::new(pool.clone());
        let entry = inbox("inventory.test");
        let ticket = movement(
            MovementKind::Entry,
            MovementOrigin::Ticket(Uuid::now_v7()),
            vec![line(&diesel, None, 10, LineCost::Known(0))],
        );

        let refused = repository
            .register(std::slice::from_ref(&ticket), Some(&entry), &records)
            .await
            .unwrap();
        let first_answer = repository.answer(&entry, &[]).await.unwrap();
        let second_answer = repository.answer(&entry, &[]).await.unwrap();

        assert_eq!(refused, Registration::Unavailable("product"));
        assert!(first_answer);
        assert!(!second_answer);
        assert_eq!(count(&pool, "inventory.inbox").await, 1);
        assert_eq!(count(&pool, "inventory.movements").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_into_a_removed_product_of_another_company_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let here = diesel(Uuid::now_v7());
        let mut there = diesel(Uuid::now_v7());
        stored(&pool, &[&here, &there]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&here, None, 100, 60)).await;
        there.remove();
        PgProductRepository::new(pool.clone())
            .save(&there, &action(there.id()))
            .await
            .unwrap();

        let refused = register(
            &repository,
            &movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(&here, None, -40, LineCost::Average),
                    line(&there, None, 40, LineCost::FromOrigin),
                ],
            ),
        )
        .await;

        assert_eq!(refused, Registration::Unavailable("product"));
        assert_eq!(balance(&pool, &here, None).await, (100, 60));
        assert_eq!(balance(&pool, &there, None).await, (0, 0));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_harvest_refuses_a_manual_entry_but_takes_a_reversal(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let mut harvest = soybean_harvest(company_id);
        stored(&pool, &[&soybean]).await;
        stored_harvest(&pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        let harvest_id = Some(harvest.id());
        settled(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::Manual,
                vec![grain_line(&soybean, joao, harvest_id, 100)],
            ),
        )
        .await;
        let exit = settled(
            &repository,
            &movement(
                MovementKind::Exit,
                MovementOrigin::Manual,
                vec![grain_line(&soybean, joao, harvest_id, -100)],
            ),
        )
        .await;
        harvest.remove();
        PgHarvestRepository::new(pool.clone())
            .save(&harvest, &action(harvest.id()))
            .await
            .unwrap();

        let manual = register(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::Manual,
                vec![grain_line(&soybean, joao, harvest_id, 5)],
            ),
        )
        .await;
        let reversal = register(
            &repository,
            &Movement::reversal(&exit, shared_kernel::now()).unwrap(),
        )
        .await;

        assert_eq!(manual, Registration::Unavailable("harvest"));
        assert!(matches!(reversal, Registration::Registered(..)));
        let held: i64 = sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND harvest_id = $2",
        )
        .bind(company_id)
        .bind(harvest.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(held, 100);
    }

    #[sqlx::test(migrations = false)]
    async fn opposite_transfers_between_companies_batches_and_renames_at_once_never_deadlock(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let here = diesel(Uuid::now_v7());
        let there = diesel(Uuid::now_v7());
        let urea = crate::application::usecases::fixtures::urea(here.company_id());
        stored(&pool, &[&here, &there, &urea]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        settled(&repository, &entry_of(&here, None, 1_000, 600)).await;
        settled(&repository, &entry_of(&there, None, 1_000, 600)).await;
        let transfer = |from: &Product, to: &Product| {
            movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(from, None, -10, LineCost::Average),
                    line(to, None, 10, LineCost::FromOrigin),
                ],
            )
        };
        let batch = |first: &Product, second: &Product| {
            vec![
                movement(
                    MovementKind::Entry,
                    MovementOrigin::InputPurchase(Uuid::now_v7()),
                    vec![line(first, None, 1, LineCost::Known(1))],
                ),
                movement(
                    MovementKind::Entry,
                    MovementOrigin::InputPurchase(Uuid::now_v7()),
                    vec![line(second, None, 1, LineCost::Known(1))],
                ),
            ]
        };

        let mut tasks = Vec::new();
        for index in 0..24 {
            let repository = repository.clone();
            let movements = match index % 4 {
                0 => vec![transfer(&here, &there)],
                1 => vec![transfer(&there, &here)],
                2 => batch(&here, &urea),
                _ => batch(&urea, &here),
            };
            tasks.push(tokio::spawn(async move {
                repository.register(&movements, None, &records).await
            }));
            if index % 6 == 0 {
                let products = PgProductRepository::new(pool.clone());
                let mut renamed = here.clone();
                renamed.rename(&format!("Diesel {index}")).unwrap();
                tasks.push(tokio::spawn(async move {
                    products
                        .save(&renamed, &action(renamed.id()))
                        .await
                        .map(|_| Registration::AlreadyProcessed)
                }));
            }
        }
        for task in tasks {
            let result = task.await.unwrap();
            assert!(
                matches!(
                    result,
                    Ok(Registration::Registered(..) | Registration::AlreadyProcessed)
                ),
                "{result:?}"
            );
        }

        let (here_quantity, here_value) = balance(&pool, &here, None).await;
        let (there_quantity, there_value) = balance(&pool, &there, None).await;
        assert_eq!(here_quantity + there_quantity, 2_000 + 12);
        assert_eq!(here_value + there_value, 1_200 + 12);
        assert_eq!(balance(&pool, &urea, None).await, (12, 12));
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_that_waited_for_a_movement_does_not_delete_a_product_with_lines(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let mut in_progress = hold_share_lock(&pool, "inventory.products", diesel.id()).await;
        let purged = diesel.clone();
        let purging_pool = pool.clone();
        let purging = tokio::spawn(async move {
            PgProductRepository::new(purging_pool)
                .purge(&purged, &action(purged.id()), &[])
                .await
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;
        let movement_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements (id, company_id, kind, origin, occurred_at, created_at)
             VALUES ($1, $2, 'entry', 'manual', now(), now())",
        )
        .bind(movement_id)
        .bind(diesel.company_id())
        .execute(&mut *in_progress)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO inventory.movement_lines
               (movement_id, line, company_id, product_id, quantity, cost)
             VALUES ($1, 1, $2, $3, 10, 5)",
        )
        .bind(movement_id)
        .bind(diesel.company_id())
        .bind(diesel.id())
        .execute(&mut *in_progress)
        .await
        .unwrap();
        in_progress.commit().await.unwrap();

        let purged = purging.await.unwrap();

        assert!(
            matches!(purged, Err(RepositoryError::Conflict(_))),
            "{purged:?}"
        );
        let lines: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.movement_lines l
             WHERE l.product_id = $1
               AND NOT EXISTS (SELECT 1 FROM inventory.products p WHERE p.id = l.product_id)",
        )
        .bind(diesel.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(lines, 0, "movement lines point to a purged product");
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_that_waited_for_a_movement_does_not_delete_a_harvest_it_used(pool: PgPool) {
        migrate(&pool).await;
        let harvest = soybean_harvest(Uuid::now_v7());
        stored_harvest(&pool, &harvest).await;
        let mut in_progress = hold_share_lock(&pool, "inventory.harvests", harvest.id()).await;
        let purged = harvest.clone();
        let purging_pool = pool.clone();
        let purging = tokio::spawn(async move {
            PgHarvestRepository::new(purging_pool)
                .purge(&purged, &action(purged.id()))
                .await
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, used_in_harvest_id, occurred_at, created_at)
             VALUES ($1, $2, 'exit', 'manual', $3, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(harvest.company_id())
        .bind(harvest.id())
        .execute(&mut *in_progress)
        .await
        .unwrap();
        in_progress.commit().await.unwrap();

        let purged = purging.await.unwrap();

        assert!(
            matches!(purged, Err(RepositoryError::Conflict(_))),
            "{purged:?}"
        );
        assert_eq!(count(&pool, "inventory.harvests").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_movement_that_waited_for_the_purge_of_its_used_in_harvest_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        let harvest = soybean_harvest(diesel.company_id());
        stored(&pool, &[&diesel]).await;
        stored_harvest(&pool, &harvest).await;
        settled(
            &PgMovementRepository::new(pool.clone()),
            &entry_of(&diesel, None, 10, 5),
        )
        .await;
        let mut purge = pool.begin().await.unwrap();
        sqlx::query("DELETE FROM inventory.harvests WHERE id = $1")
            .bind(harvest.id())
            .execute(&mut *purge)
            .await
            .unwrap();
        let used = Movement::new(MovementDraft {
            company_id: diesel.company_id(),
            kind: MovementKind::Exit,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: Some(harvest.id()),
            occurred_at: shared_kernel::now(),
            lines: vec![line(&diesel, None, -4, LineCost::Average)],
        })
        .unwrap();
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move {
            PgMovementRepository::new(waiting_pool)
                .register(std::slice::from_ref(&used), None, &records)
                .await
                .unwrap()
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        purge.commit().await.unwrap();

        assert_eq!(waiting.await.unwrap(), Registration::Unavailable("harvest"));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(balance(&pool, &diesel, None).await, (10, 5));
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_that_would_overflow_the_quantity_is_refused_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, i64::MAX, 5)).await;

        let refused = register(&repository, &entry_of(&diesel, None, 1, 0)).await;

        assert_eq!(refused, Registration::Overflow(0, 0));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(balance(&pool, &diesel, None).await, (i64::MAX, 5));
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_that_would_overflow_the_value_is_refused_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 10, i64::MAX)).await;

        let refused = register(&repository, &entry_of(&diesel, None, 1, 1)).await;

        assert_eq!(refused, Registration::Overflow(0, 0));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(balance(&pool, &diesel, None).await, (10, i64::MAX));
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_that_would_overflow_its_destination_quantity_is_refused_on_that_line(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Uuid::now_v7();
        settled(&repository, &entry_of(&diesel, Some(joao), 10, 10)).await;
        settled(&repository, &entry_of(&diesel, None, i64::MAX, 0)).await;
        let transfer = movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            vec![
                line(&diesel, Some(joao), -4, LineCost::Average),
                line(&diesel, None, 4, LineCost::FromOrigin),
            ],
        );

        let refused = register(&repository, &transfer).await;

        assert_eq!(refused, Registration::Overflow(0, 1));
        assert_eq!(balance(&pool, &diesel, Some(joao)).await, (10, 10));
        assert_eq!(balance(&pool, &diesel, None).await, (i64::MAX, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_that_would_overflow_its_destination_value_is_refused_on_that_line(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Uuid::now_v7();
        settled(&repository, &entry_of(&diesel, Some(joao), 10, 10)).await;
        settled(&repository, &entry_of(&diesel, None, 1, i64::MAX)).await;
        let transfer = movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            vec![
                line(&diesel, Some(joao), -4, LineCost::Average),
                line(&diesel, None, 4, LineCost::FromOrigin),
            ],
        );

        let refused = register(&repository, &transfer).await;

        assert_eq!(refused, Registration::Overflow(0, 1));
        assert_eq!(balance(&pool, &diesel, Some(joao)).await, (10, 10));
        assert_eq!(balance(&pool, &diesel, None).await, (1, i64::MAX));
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_that_lands_exactly_on_the_largest_quantity_and_value_is_accepted(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(
            &repository,
            &entry_of(&diesel, None, i64::MAX - 3, i64::MAX - 5),
        )
        .await;

        let accepted = register(&repository, &entry_of(&diesel, None, 3, 5)).await;

        assert!(
            matches!(accepted, Registration::Registered(..)),
            "{accepted:?}"
        );
        assert_eq!(balance(&pool, &diesel, None).await, (i64::MAX, i64::MAX));
        assert_eq!(count(&pool, "inventory.movements").await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_that_would_overflow_its_line_is_refused_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 10, 10)).await;
        let exit = settled(&repository, &exit_of(&diesel, 10)).await;
        settled(&repository, &entry_of(&diesel, None, i64::MAX, 0)).await;

        let refused = register(
            &repository,
            &Movement::reversal(&exit, shared_kernel::now()).unwrap(),
        )
        .await;

        assert_eq!(refused, Registration::Overflow(0, 0));
        assert_eq!(count(&pool, "inventory.movements").await, 3);
        assert_eq!(balance(&pool, &diesel, None).await, (i64::MAX, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn a_batch_past_its_deadline_before_the_commit_is_a_contention_rolls_back_and_frees_its_locks(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let urea = crate::application::usecases::fixtures::urea(Uuid::now_v7());
        let diesel = diesel(urea.company_id());
        assert!(urea.id() < diesel.id());
        stored(&pool, &[&urea, &diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&urea, None, 1_000, 600)).await;
        settled(&repository, &entry_of(&diesel, None, 1_000, 600)).await;
        let mut holder = pool.begin().await.unwrap();
        let holder_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *holder)
            .await
            .unwrap();
        sqlx::query(
            "SELECT quantity FROM inventory.stock_balances WHERE product_id = $1 FOR UPDATE",
        )
        .bind(diesel.id())
        .fetch_all(&mut *holder)
        .await
        .unwrap();
        let limits = BatchLimits {
            lock_timeout: std::time::Duration::from_millis(500),
            deadline: std::time::Duration::from_millis(500),
        };

        let started = std::time::Instant::now();
        let refused = repository
            .register_batch(
                &[exit_of(&urea, 10), exit_of(&diesel, 10)],
                &records,
                limits,
            )
            .await;
        let waited = started.elapsed();

        assert!(
            matches!(&refused, Err(RepositoryError::Conflict(code)) if code == CONTENTION),
            "{refused:?}"
        );
        assert!(waited < std::time::Duration::from_secs(3), "{waited:?}");
        let freed = async {
            loop {
                let mut other = pool.begin().await.unwrap();
                let taken = sqlx::query(
                    "SELECT quantity FROM inventory.stock_balances WHERE product_id = $1 FOR UPDATE NOWAIT",
                )
                .bind(urea.id())
                .fetch_all(&mut *other)
                .await
                .is_ok();
                other.rollback().await.unwrap();
                if taken {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(
            limits.lock_timeout + std::time::Duration::from_secs(1),
            freed,
        )
        .await
        .expect("the batch's lock on the first balance was not released");
        let idle: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND pid <> pg_backend_pid() AND pid <> $1
               AND state LIKE 'idle in transaction%'",
        )
        .bind(holder_pid)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(idle, 0);
        holder.rollback().await.unwrap();
        assert_eq!(count(&pool, "inventory.movements").await, 2);
        assert_eq!(balance(&pool, &urea, None).await, (1_000, 600));
        assert_eq!(balance(&pool, &diesel, None).await, (1_000, 600));
    }

    #[sqlx::test(migrations = false)]
    async fn a_preview_past_its_deadline_is_a_contention_too(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 1_000, 600)).await;
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT quantity FROM inventory.stock_balances FOR UPDATE")
            .fetch_all(&mut *holder)
            .await
            .unwrap();
        let limits = BatchLimits {
            lock_timeout: std::time::Duration::from_secs(30),
            deadline: std::time::Duration::from_millis(300),
        };

        let refused = repository
            .check_register(&[exit_of(&diesel, 10)], &records, limits)
            .await;
        holder.rollback().await.unwrap();

        assert!(
            matches!(&refused, Err(RepositoryError::Conflict(code)) if code == CONTENTION),
            "{refused:?}"
        );
        assert_eq!(count(&pool, "inventory.movements").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_batch_commits_with_its_bounds_reset_and_the_preview_never_does(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 1_000, 600)).await;

        let checked = repository
            .check_register(&[exit_of(&diesel, 10)], &records, BatchLimits::default())
            .await
            .unwrap();
        // D5.1: the exit takes from a balance, so it is listed even though it stays above zero.
        let Checked::Passed(balances) = checked else {
            panic!("{checked:?}");
        };
        assert_eq!(
            balances
                .iter()
                .map(|line| (
                    line.index,
                    line.line,
                    line.current,
                    line.resulting,
                    line.confirmation_required
                ))
                .collect::<Vec<_>>(),
            vec![(0, 0, 1_000, 990, false)]
        );
        assert_eq!(count(&pool, "inventory.movements").await, 1);

        let registered = repository
            .register_batch(&[exit_of(&diesel, 10)], &records, BatchLimits::default())
            .await
            .unwrap();
        assert!(matches!(registered, Registration::Registered(..)));
        assert_eq!(count(&pool, "inventory.movements").await, 2);
        assert_eq!(balance(&pool, &diesel, None).await, (990, 594));
    }

    #[sqlx::test(migrations = false)]
    async fn an_overflow_in_one_entry_of_a_batch_writes_none_of_the_batch_and_frees_the_inbox(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        let urea = crate::application::usecases::fixtures::urea(diesel.company_id());
        stored(&pool, &[&diesel, &urea]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, i64::MAX, 0)).await;
        let purchase_id = Uuid::now_v7();
        let entries = [(&urea, 5), (&diesel, 1)].map(|(product, quantity)| {
            movement(
                MovementKind::Entry,
                MovementOrigin::InputPurchase(purchase_id),
                vec![line(product, None, quantity, LineCost::Known(1))],
            )
        });
        let entry = inbox("inventory.test");

        let refused = repository
            .register(&entries, Some(&entry), &records)
            .await
            .unwrap();

        assert_eq!(refused, Registration::Overflow(1, 0));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(balance(&pool, &urea, None).await, (0, 0));
        assert_eq!(balance(&pool, &diesel, None).await, (i64::MAX, 0));
        assert_eq!(count(&pool, "inventory.inbox").await, 0);
        assert!(repository.answer(&entry, &[]).await.unwrap());
    }

    fn used_exit(product: &Product, harvest_id: Uuid, quantity: i64) -> Movement {
        Movement::new(MovementDraft {
            company_id: product.company_id(),
            kind: MovementKind::Exit,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: Some(harvest_id),
            occurred_at: shared_kernel::now(),
            lines: vec![line(product, None, -quantity, LineCost::Average)],
        })
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_used_in_a_harvest_that_is_removed_or_gone_is_refused_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        let mut harvest = soybean_harvest(diesel.company_id());
        stored(&pool, &[&diesel]).await;
        stored_harvest(&pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 10, 5)).await;
        harvest.remove();
        PgHarvestRepository::new(pool.clone())
            .save(&harvest, &action(harvest.id()))
            .await
            .unwrap();

        let removed = register(&repository, &used_exit(&diesel, harvest.id(), 4)).await;
        let gone = register(&repository, &used_exit(&diesel, Uuid::now_v7(), 4)).await;

        assert_eq!(removed, Registration::Unavailable("harvest"));
        assert_eq!(gone, Registration::Unavailable("harvest"));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(balance(&pool, &diesel, None).await, (10, 5));
    }

    #[sqlx::test(migrations = false)]
    async fn a_movement_that_waited_for_the_removal_of_its_used_in_harvest_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        let harvest = soybean_harvest(diesel.company_id());
        stored(&pool, &[&diesel]).await;
        stored_harvest(&pool, &harvest).await;
        settled(
            &PgMovementRepository::new(pool.clone()),
            &entry_of(&diesel, None, 10, 5),
        )
        .await;
        let removal = hold_removal(&pool, "inventory.harvests", harvest.id()).await;
        let used = used_exit(&diesel, harvest.id(), 4);
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move {
            PgMovementRepository::new(waiting_pool)
                .register(std::slice::from_ref(&used), None, &records)
                .await
                .unwrap()
        });
        wait_until_a_statement_waits_for_a_lock(&pool).await;

        removal.commit().await.unwrap();

        assert_eq!(waiting.await.unwrap(), Registration::Unavailable("harvest"));
        assert_eq!(count(&pool, "inventory.movements").await, 1);
        assert_eq!(balance(&pool, &diesel, None).await, (10, 5));
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_used_in_a_harvest_still_registers_while_another_movement_shares_the_lock(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        let harvest = soybean_harvest(diesel.company_id());
        stored(&pool, &[&diesel]).await;
        stored_harvest(&pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 10, 5)).await;
        let sharing = hold_share_lock(&pool, "inventory.harvests", harvest.id()).await;

        let used = register(&repository, &used_exit(&diesel, harvest.id(), 4)).await;
        sharing.commit().await.unwrap();

        assert!(matches!(used, Registration::Registered(..)), "{used:?}");
        assert_eq!(balance(&pool, &diesel, None).await, (6, 3));
    }

    #[sqlx::test(migrations = false)]
    async fn purges_removals_and_movements_at_once_never_leave_a_reference_to_a_purged_row(
        pool: PgPool,
    ) {
        use crate::enterprise::value_objects::product::category::ProductCategory;
        use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

        migrate(&pool).await;
        let repository = PgMovementRepository::new(pool.clone());
        let mut rivals = Vec::new();
        for _ in 0..8 {
            let company_id = Uuid::now_v7();
            let bought = Product::new(
                company_id,
                "Ureia importada",
                ProductCategory::new("fertilizer", Some("urea")).unwrap(),
                MeasurementUnit::Kilogram,
            )
            .unwrap();
            let rival = (
                diesel(company_id),
                crate::application::usecases::fixtures::urea(company_id),
                bought,
                soybean(company_id),
                soybean_harvest(company_id),
            );
            stored(&pool, &[&rival.0, &rival.1, &rival.2, &rival.3]).await;
            stored_harvest(&pool, &rival.4).await;
            settled(&repository, &entry_of(&rival.0, None, 1_000, 600)).await;
            rivals.push(rival);
        }

        let mut tasks: Vec<tokio::task::JoinHandle<Result<(), RepositoryError>>> = Vec::new();
        for (diesel, urea, bought, soybean, harvest) in &rivals {
            let written = [
                used_exit(diesel, harvest.id(), 5),
                used_exit(diesel, harvest.id(), 5),
                entry_of(urea, None, 10, 5),
                movement(
                    MovementKind::Entry,
                    MovementOrigin::InputPurchase(Uuid::now_v7()),
                    vec![line(bought, None, 10, LineCost::Known(5))],
                ),
                movement(
                    MovementKind::Entry,
                    MovementOrigin::Manual,
                    vec![grain_line(soybean, None, Some(harvest.id()), 10)],
                ),
            ];
            for movement in written {
                let pool = pool.clone();
                tasks.push(tokio::spawn(async move {
                    match PgMovementRepository::new(pool)
                        .register(std::slice::from_ref(&movement), None, &records)
                        .await?
                    {
                        Registration::Registered(..) | Registration::Unavailable(_) => Ok(()),
                        other => Err(RepositoryError::Unexpected(format!("{other:?}").into())),
                    }
                }));
            }
            for product in [urea, bought] {
                let purged = product.clone();
                let purge_pool = pool.clone();
                tasks.push(tokio::spawn(async move {
                    match PgProductRepository::new(purge_pool)
                        .purge(&purged, &action(purged.id()), &[])
                        .await
                    {
                        Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                        Err(other) => Err(other),
                    }
                }));
                let mut removed = product.clone();
                removed.remove();
                let removal_pool = pool.clone();
                tasks.push(tokio::spawn(async move {
                    match PgProductRepository::new(removal_pool)
                        .save(&removed, &action(removed.id()))
                        .await
                    {
                        Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                        Err(other) => Err(other),
                    }
                }));
            }
            let purged_harvest = harvest.clone();
            let purge_pool = pool.clone();
            tasks.push(tokio::spawn(async move {
                match PgHarvestRepository::new(purge_pool)
                    .purge(&purged_harvest, &action(purged_harvest.id()))
                    .await
                {
                    Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                    Err(other) => Err(other),
                }
            }));
            let mut removed_harvest = harvest.clone();
            removed_harvest.remove();
            let removal_pool = pool.clone();
            tasks.push(tokio::spawn(async move {
                match PgHarvestRepository::new(removal_pool)
                    .save(&removed_harvest, &action(removed_harvest.id()))
                    .await
                {
                    Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                    Err(other) => Err(other),
                }
            }));
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }

        let dangling_products: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM inventory.movement_lines l
                     WHERE NOT EXISTS (SELECT 1 FROM inventory.products p WHERE p.id = l.product_id))
                  + (SELECT count(*) FROM inventory.stock_balances b
                     WHERE NOT EXISTS (SELECT 1 FROM inventory.products p WHERE p.id = b.product_id))",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let dangling_harvests: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM inventory.movement_lines l
                     WHERE l.harvest_id IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM inventory.harvests h WHERE h.id = l.harvest_id))
                  + (SELECT count(*) FROM inventory.stock_balances b
                     WHERE b.harvest_id IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM inventory.harvests h WHERE h.id = b.harvest_id))
                  + (SELECT count(*) FROM inventory.movements m
                     WHERE m.used_in_harvest_id IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM inventory.harvests h WHERE h.id = m.used_in_harvest_id))",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let removed_products_with_stock: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.products p
             JOIN inventory.stock_balances b ON b.product_id = p.id
             WHERE p.deleted_at IS NOT NULL AND b.quantity <> 0 AND p.name <> 'Ureia importada'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let removed_harvests_with_stock: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.harvests h
             JOIN inventory.stock_balances b ON b.harvest_id = h.id
             WHERE h.deleted_at IS NOT NULL AND b.quantity <> 0",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            dangling_products, 0,
            "a line or a balance points to a purged product"
        );
        assert_eq!(
            dangling_harvests, 0,
            "a line, a balance, or a movement points to a purged harvest"
        );
        assert_eq!(
            removed_products_with_stock, 0,
            "a product removed by a removal holds stock"
        );
        assert_eq!(
            removed_harvests_with_stock, 0,
            "a harvest removed by a removal holds stock"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exits_used_in_harvests_batches_and_renames_at_once_never_deadlock(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        let company_id = diesel.company_id();
        let urea = crate::application::usecases::fixtures::urea(company_id);
        let soy = soybean_harvest(company_id);
        let corn = crate::application::usecases::fixtures::harvest(
            company_id,
            "Milho 2026",
            crate::enterprise::value_objects::crop::Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        stored(&pool, &[&diesel, &urea]).await;
        stored_harvest(&pool, &soy).await;
        stored_harvest(&pool, &corn).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        settled(&repository, &entry_of(&diesel, None, 10_000, 6_000)).await;
        settled(&repository, &entry_of(&urea, None, 10_000, 6_000)).await;
        let batch = |first: &Product, second: &Product| {
            [first, second].map(|product| {
                movement(
                    MovementKind::Entry,
                    MovementOrigin::InputPurchase(Uuid::now_v7()),
                    vec![line(product, None, 1, LineCost::Known(1))],
                )
            })
        };

        let mut tasks = Vec::new();
        for index in 0..32 {
            let repository = repository.clone();
            let movements = match index % 4 {
                0 => vec![used_exit(&diesel, soy.id(), 10)],
                1 => vec![used_exit(&urea, corn.id(), 10)],
                2 => batch(&urea, &diesel).to_vec(),
                _ => batch(&diesel, &urea).to_vec(),
            };
            tasks.push(tokio::spawn(async move {
                repository.register(&movements, None, &records).await
            }));
            if index % 5 == 0 {
                let harvests = PgHarvestRepository::new(pool.clone());
                let mut renamed = if index % 2 == 0 {
                    soy.clone()
                } else {
                    corn.clone()
                };
                renamed.rename(&format!("Safra {index}")).unwrap();
                tasks.push(tokio::spawn(async move {
                    harvests
                        .save(&renamed, &action(renamed.id()))
                        .await
                        .map(|_| Registration::AlreadyProcessed)
                }));
                let products = PgProductRepository::new(pool.clone());
                let mut renamed = diesel.clone();
                renamed.rename(&format!("Diesel {index}")).unwrap();
                tasks.push(tokio::spawn(async move {
                    products
                        .save(&renamed, &action(renamed.id()))
                        .await
                        .map(|_| Registration::AlreadyProcessed)
                }));
            }
        }
        for task in tasks {
            let result = task.await.unwrap();
            assert!(
                matches!(
                    result,
                    Ok(Registration::Registered(..) | Registration::AlreadyProcessed)
                ),
                "{result:?}"
            );
        }

        assert_eq!(balance(&pool, &diesel, None).await.0, 10_000 - 8 * 10 + 16);
        assert_eq!(balance(&pool, &urea, None).await.0, 10_000 - 8 * 10 + 16);
    }

    #[sqlx::test(migrations = false)]
    async fn harvest_writes_purges_and_movements_at_once_never_deadlock(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgMovementRepository::new(pool.clone());
        let mut rivals = Vec::new();
        for _ in 0..8 {
            let company_id = Uuid::now_v7();
            let rival = (
                diesel(company_id),
                soybean(company_id),
                soybean_harvest(company_id),
            );
            stored(&pool, &[&rival.0, &rival.1]).await;
            stored_harvest(&pool, &rival.2).await;
            settled(&repository, &entry_of(&rival.0, None, 1_000, 600)).await;
            rivals.push(rival);
        }

        let mut tasks: Vec<tokio::task::JoinHandle<Result<(), RepositoryError>>> = Vec::new();
        for (diesel, soybean, harvest) in &rivals {
            let written = [
                used_exit(diesel, harvest.id(), 5),
                movement(
                    MovementKind::Entry,
                    MovementOrigin::Manual,
                    vec![grain_line(soybean, None, Some(harvest.id()), 10)],
                ),
            ];
            for movement in written {
                let pool = pool.clone();
                tasks.push(tokio::spawn(async move {
                    match PgMovementRepository::new(pool)
                        .register(std::slice::from_ref(&movement), None, &records)
                        .await?
                    {
                        Registration::Registered(..) | Registration::Unavailable(_) => Ok(()),
                        other => Err(RepositoryError::Unexpected(format!("{other:?}").into())),
                    }
                }));
            }
            for index in 0..3 {
                let rival = crate::application::usecases::fixtures::harvest(
                    harvest.company_id(),
                    &format!("Soja concorrente {index}"),
                    crate::enterprise::value_objects::crop::Crop::Soybean,
                    "2025-10-01",
                    "2026-03-31",
                );
                let register_pool = pool.clone();
                tasks.push(tokio::spawn(async move {
                    match PgHarvestRepository::new(register_pool)
                        .register(&rival, &action(rival.id()))
                        .await
                    {
                        Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                        Err(other) => Err(other),
                    }
                }));
            }
            let mut renamed = harvest.clone();
            renamed.rename("Soja renomeada").unwrap();
            let mut removed = harvest.clone();
            removed.remove();
            for changed in [renamed, removed] {
                let save_pool = pool.clone();
                tasks.push(tokio::spawn(async move {
                    match PgHarvestRepository::new(save_pool)
                        .save(&changed, &action(changed.id()))
                        .await
                    {
                        Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                        Err(other) => Err(other),
                    }
                }));
            }
            let purged = harvest.clone();
            let purge_pool = pool.clone();
            tasks.push(tokio::spawn(async move {
                match PgHarvestRepository::new(purge_pool)
                    .purge(&purged, &action(purged.id()))
                    .await
                {
                    Ok(()) | Err(RepositoryError::Conflict(_)) => Ok(()),
                    Err(other) => Err(other),
                }
            }));
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }

        let dangling: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM inventory.movement_lines l
                     WHERE l.harvest_id IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM inventory.harvests h WHERE h.id = l.harvest_id))
                  + (SELECT count(*) FROM inventory.movements m
                     WHERE m.used_in_harvest_id IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM inventory.harvests h WHERE h.id = m.used_in_harvest_id))
                  + (SELECT count(*) FROM inventory.harvests h
                     JOIN inventory.stock_balances b ON b.harvest_id = h.id
                     WHERE h.deleted_at IS NOT NULL AND b.quantity <> 0)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(dangling, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_harvest_totals_are_answered_when_the_sums_pass_the_largest_bigint(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        let harvest = soybean_harvest(diesel.company_id());
        stored(&pool, &[&diesel]).await;
        stored_harvest(&pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        for _ in 0..2 {
            settled(&repository, &entry_of(&diesel, None, i64::MAX, i64::MAX)).await;
            settled(&repository, &used_exit(&diesel, harvest.id(), i64::MAX)).await;
        }

        let used = repository.used_in(diesel.company_id(), harvest.id()).await;

        assert_eq!(
            used.unwrap(),
            [UsedItem {
                product_id: diesel.id(),
                quantity: i64::MAX,
                cost: i64::MAX,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn stores_a_harvest_closing_adjustment_and_finds_it_by_its_closing(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        let harvest = soybean_harvest(soybean.company_id());
        stored(&pool, &[&soybean]).await;
        stored_harvest(&pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        let closing_id = Uuid::now_v7();
        let surplus = movement(
            MovementKind::Adjustment,
            MovementOrigin::HarvestClosing(closing_id),
            vec![MovementLine::new(
                soybean.company_id(),
                soybean.id(),
                None,
                Some(harvest.id()),
                3_000,
                LineCost::Known(0),
            )],
        );

        let saved = settled(&repository, &surplus).await;

        assert_eq!(
            repository
                .find_by_origin(
                    soybean.company_id(),
                    MovementOrigin::HarvestClosing(closing_id)
                )
                .await
                .unwrap(),
            vec![saved]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_harvest_closing_origin_migration_keeps_every_movement_and_accepts_only_adjustments(
        pool: PgPool,
    ) {
        type Row = (
            Uuid,
            String,
            String,
            Option<Uuid>,
            Option<String>,
            Option<String>,
            chrono::DateTime<Utc>,
        );
        const SNAPSHOT: &str =
            "SELECT id, kind, origin, origin_id, transfer_purpose, reason, occurred_at
             FROM inventory.movements ORDER BY id";
        let mut before = sqlx::migrate!();
        before.migrations = std::borrow::Cow::Owned(
            before
                .migrations
                .iter()
                .filter(|migration| migration.version < 20261026150000)
                .cloned()
                .collect(),
        );
        before.run(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let insert = |kind: &'static str,
                      origin: &'static str,
                      origin_id: Option<Uuid>,
                      purpose: Option<&'static str>,
                      reason: Option<&'static str>| {
            let pool = pool.clone();
            async move {
                sqlx::query(
                    "INSERT INTO inventory.movements
                       (id, company_id, kind, origin, origin_id, transfer_purpose, reason,
                        occurred_at, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, now(), now())",
                )
                .bind(Uuid::now_v7())
                .bind(company_id)
                .bind(kind)
                .bind(origin)
                .bind(origin_id)
                .bind(purpose)
                .bind(reason)
                .execute(&pool)
                .await
            }
        };
        insert("entry", "manual", None, None, None).await.unwrap();
        insert("adjustment", "manual", None, None, Some("Contagem"))
            .await
            .unwrap();
        insert("exit", "ticket", Some(Uuid::now_v7()), None, None)
            .await
            .unwrap();
        insert(
            "transfer",
            "purchase",
            Some(Uuid::now_v7()),
            Some("purchase"),
            None,
        )
        .await
        .unwrap();
        insert("entry", "input_purchase", Some(Uuid::now_v7()), None, None)
            .await
            .unwrap();
        insert("reversal", "reversal", Some(Uuid::now_v7()), None, None)
            .await
            .unwrap();
        assert!(
            insert(
                "adjustment",
                "harvest_closing",
                Some(Uuid::now_v7()),
                None,
                Some("Sobra")
            )
            .await
            .is_err()
        );
        let rows: Vec<Row> = sqlx::query_as(SNAPSHOT).fetch_all(&pool).await.unwrap();

        crate::migrate(&pool).await.unwrap();

        let migrated: Vec<Row> = sqlx::query_as(SNAPSHOT).fetch_all(&pool).await.unwrap();
        assert_eq!(migrated, rows);
        insert(
            "adjustment",
            "harvest_closing",
            Some(Uuid::now_v7()),
            None,
            Some("Sobra"),
        )
        .await
        .unwrap();
        assert!(
            insert("entry", "harvest_closing", Some(Uuid::now_v7()), None, None)
                .await
                .is_err()
        );
        assert!(
            insert("adjustment", "harvest_closing", None, None, Some("Sobra"))
                .await
                .is_err()
        );
        assert!(
            insert(
                "adjustment",
                "unknown",
                Some(Uuid::now_v7()),
                None,
                Some("Sobra")
            )
            .await
            .is_err()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_field_application_origin_migration_keeps_every_movement_and_accepts_only_exits(
        pool: PgPool,
    ) {
        type Row = (Uuid, String, String, Option<Uuid>, Option<String>);
        const SNAPSHOT: &str = "SELECT id, kind, origin, origin_id, transfer_purpose
             FROM inventory.movements ORDER BY id";
        let mut before = sqlx::migrate!();
        before.migrations = std::borrow::Cow::Owned(
            before
                .migrations
                .iter()
                .filter(|migration| migration.version < 20261027140000)
                .cloned()
                .collect(),
        );
        before.run(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let insert = |kind: &'static str,
                      origin: &'static str,
                      origin_id: Option<Uuid>,
                      purpose: Option<&'static str>| {
            let pool = pool.clone();
            async move {
                sqlx::query(
                    "INSERT INTO inventory.movements
                       (id, company_id, kind, origin, origin_id, transfer_purpose, reason,
                        occurred_at, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6,
                             CASE WHEN $3 = 'adjustment' THEN 'Contagem' END, now(), now())",
                )
                .bind(Uuid::now_v7())
                .bind(company_id)
                .bind(kind)
                .bind(origin)
                .bind(origin_id)
                .bind(purpose)
                .execute(&pool)
                .await
            }
        };
        insert("entry", "manual", None, None).await.unwrap();
        insert("exit", "ticket", Some(Uuid::now_v7()), None)
            .await
            .unwrap();
        insert(
            "transfer",
            "purchase",
            Some(Uuid::now_v7()),
            Some("purchase"),
        )
        .await
        .unwrap();
        insert("entry", "input_purchase", Some(Uuid::now_v7()), None)
            .await
            .unwrap();
        insert("adjustment", "harvest_closing", Some(Uuid::now_v7()), None)
            .await
            .unwrap();
        insert("reversal", "reversal", Some(Uuid::now_v7()), None)
            .await
            .unwrap();
        assert!(
            insert("exit", "field_application", Some(Uuid::now_v7()), None)
                .await
                .is_err()
        );
        let rows: Vec<Row> = sqlx::query_as(SNAPSHOT).fetch_all(&pool).await.unwrap();

        crate::migrate(&pool).await.unwrap();

        let migrated: Vec<Row> = sqlx::query_as(SNAPSHOT).fetch_all(&pool).await.unwrap();
        assert_eq!(migrated, rows);
        insert("exit", "field_application", Some(Uuid::now_v7()), None)
            .await
            .unwrap();
        for kind in ["entry", "adjustment", "reversal"] {
            assert!(
                insert(kind, "field_application", Some(Uuid::now_v7()), None)
                    .await
                    .is_err(),
                "{kind}"
            );
        }
        assert!(
            insert("exit", "field_application", None, None)
                .await
                .is_err()
        );
    }

    fn partner_exit(product: &Product, owner_id: Option<Uuid>, quantity: i64) -> Movement {
        movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            vec![line(product, owner_id, -quantity, LineCost::Known(0))],
        )
    }

    #[sqlx::test(migrations = false)]
    async fn a_producers_grain_exit_without_a_balance_goes_negative_and_is_reported(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        let exit = partner_exit(&soybean, joao, 1_000);

        let registration = register(&repository, &exit).await;
        settled(&repository, &entry_of(&soybean, joao, 400, 0)).await;

        assert_eq!(
            registration,
            Registration::Registered(
                vec![exit.clone().settle(&[0]).unwrap()],
                vec![NegativeBalance {
                    movement_id: exit.id(),
                    company_id: soybean.company_id(),
                    product_id: soybean.id(),
                    owner_id: joao,
                    harvest_id: None,
                    quantity: -1_000,
                }]
            )
        );
        assert_eq!(balance(&pool, &soybean, joao).await, (-600, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_that_stays_at_or_above_zero_reports_no_negative_balance(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&soybean, joao, 1_000, 0)).await;

        let registration = register(&repository, &partner_exit(&soybean, joao, 1_000)).await;

        assert!(
            matches!(registration, Registration::Registered(_, negatives) if negatives.is_empty())
        );
        assert_eq!(balance(&pool, &soybean, joao).await, (0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_stock_and_a_partners_loss_still_refuse(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        let joao_loss = movement(
            MovementKind::Loss,
            MovementOrigin::Manual,
            vec![line(&soybean, joao, -1, LineCost::Known(0))],
        );

        for refused in [partner_exit(&soybean, None, 1), joao_loss] {
            assert!(matches!(
                register(&repository, &refused).await,
                Registration::InsufficientStock(_)
            ));
        }
        assert_eq!(count(&pool, "inventory.stock_balances").await, 0);
        assert_eq!(count(&pool, "inventory.movements").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_partners_valued_exit_crossing_zero_takes_all_the_value_and_leaves_value_zero(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&diesel, joao, 4_000, 4_000)).await;
        let exit = partner_exit(&diesel, joao, 10_000);

        let registration = register(&repository, &exit).await;

        assert_eq!(
            registration,
            Registration::Registered(
                vec![exit.clone().settle(&[-4_000]).unwrap()],
                vec![NegativeBalance {
                    movement_id: exit.id(),
                    company_id: diesel.company_id(),
                    product_id: diesel.id(),
                    owner_id: joao,
                    harvest_id: None,
                    quantity: -6_000,
                }]
            )
        );
        assert_eq!(balance(&pool, &diesel, joao).await, (-6_000, 0));
        settled(&repository, &partner_exit(&diesel, joao, 500)).await;
        assert_eq!(balance(&pool, &diesel, joao).await, (-6_500, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn a_partners_valued_exit_inside_the_balance_still_takes_the_average_cost(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&diesel, joao, 4_000, 4_000)).await;

        let exit = settled(&repository, &partner_exit(&diesel, joao, 1_000)).await;

        assert_eq!(exit.lines()[0].cost().known(), Some(-1_000));
        assert_eq!(balance(&pool, &diesel, joao).await, (3_000, 3_000));
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_into_a_negative_balance_keeps_only_the_cost_above_zero(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &partner_exit(&diesel, joao, 6_000)).await;
        assert_eq!(balance(&pool, &diesel, joao).await, (-6_000, 0));

        settled(&repository, &entry_of(&diesel, joao, 4_000, 8_000)).await;
        assert_eq!(balance(&pool, &diesel, joao).await, (-2_000, 0));

        settled(&repository, &entry_of(&diesel, joao, 5_000, 10_000)).await;
        assert_eq!(balance(&pool, &diesel, joao).await, (3_000, 6_000));

        settled(&repository, &entry_of(&diesel, joao, 1_000, 2_000)).await;
        assert_eq!(balance(&pool, &diesel, joao).await, (4_000, 8_000));
    }

    #[sqlx::test(migrations = false)]
    async fn the_reversal_of_an_exit_that_went_negative_restores_the_balance_without_breaking_the_check(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&diesel, joao, 4_000, 4_000)).await;
        let exit = settled(&repository, &partner_exit(&diesel, joao, 10_000)).await;
        assert_eq!(balance(&pool, &diesel, joao).await, (-6_000, 0));
        let reversal = movement(
            MovementKind::Reversal,
            MovementOrigin::Reversal(exit.id()),
            vec![line(&diesel, joao, 10_000, LineCost::Known(4_000))],
        );

        settled(&repository, &reversal).await;

        assert_eq!(balance(&pool, &diesel, joao).await, (4_000, 4_000));
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_after_a_later_exit_keeps_the_whole_cost_above_zero(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&diesel, joao, 4_000, 4_000)).await;
        let exit = settled(&repository, &partner_exit(&diesel, joao, 10_000)).await;
        settled(&repository, &partner_exit(&diesel, joao, 2_000)).await;
        assert_eq!(balance(&pool, &diesel, joao).await, (-8_000, 0));
        let reversal = movement(
            MovementKind::Reversal,
            MovementOrigin::Reversal(exit.id()),
            vec![line(&diesel, joao, 10_000, LineCost::Known(4_000))],
        );

        settled(&repository, &reversal).await;

        assert_eq!(balance(&pool, &diesel, joao).await, (2_000, 4_000));
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_that_stays_at_or_below_zero_leaves_no_value(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&diesel, joao, 4_000, 4_000)).await;
        let exit = settled(&repository, &partner_exit(&diesel, joao, 10_000)).await;
        let reversal = movement(
            MovementKind::Reversal,
            MovementOrigin::Reversal(exit.id()),
            vec![line(&diesel, joao, 5_000, LineCost::Known(2_000))],
        );

        settled(&repository, &reversal).await;

        assert_eq!(balance(&pool, &diesel, joao).await, (-1_000, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn a_purchase_origin_crossing_zero_hands_its_value_to_the_company(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&diesel, joao, 4_000, 4_000)).await;
        let purchase = Movement::new(MovementDraft {
            company_id: diesel.company_id(),
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Purchase(Uuid::now_v7()),
            transfer_purpose: Some(TransferPurpose::Purchase),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: shared_kernel::now(),
            lines: vec![
                line(&diesel, joao, -10_000, LineCost::Average),
                line(&diesel, None, 10_000, LineCost::FromOrigin),
            ],
        })
        .unwrap();

        settled(&repository, &purchase).await;

        assert_eq!(balance(&pool, &diesel, joao).await, (-6_000, 0));
        assert_eq!(balance(&pool, &diesel, None).await, (10_000, 4_000));
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_that_is_not_a_reversal_still_prorates_across_zero(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&diesel, joao, 4_000, 4_000)).await;
        settled(&repository, &partner_exit(&diesel, joao, 10_000)).await;

        settled(&repository, &entry_of(&diesel, joao, 10_000, 10_000)).await;

        assert_eq!(balance(&pool, &diesel, joao).await, (4_000, 4_000));
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_negative_exits_of_one_producer_add_up_in_one_balance(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = std::sync::Arc::new(PgMovementRepository::new(pool.clone()));
        let joao = Some(Uuid::now_v7());

        let results = exits_at_once(
            &repository,
            (0..20).map(|_| partner_exit(&soybean, joao, 10)).collect(),
        )
        .await;

        assert!(
            results
                .iter()
                .all(|result| matches!(result, Registration::Registered(_, negatives) if negatives.len() == 1))
        );
        assert_eq!(balance(&pool, &soybean, joao).await, (-200, 0));
        assert_eq!(count(&pool, "inventory.stock_balances").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_negative_exit_past_the_smallest_quantity_is_an_overflow_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &partner_exit(&soybean, joao, i64::MAX)).await;

        let registration = register(&repository, &partner_exit(&soybean, joao, 2)).await;

        assert_eq!(registration, Registration::Overflow(0, 0));
        assert_eq!(balance(&pool, &soybean, joao).await, (-i64::MAX, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_keeps_valued_balances_from_going_negative(pool: PgPool) {
        migrate(&pool).await;
        let insert = |owner_id: Option<Uuid>, value: i64| {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, NULL, -1, $4)",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(owner_id)
            .bind(value)
        };

        assert!(insert(None, 5).execute(&pool).await.is_err());
        assert!(insert(None, 0).execute(&pool).await.is_ok());
        assert!(
            insert(Some(Uuid::now_v7()), 5)
                .execute(&pool)
                .await
                .is_err()
        );
        assert!(insert(Some(Uuid::now_v7()), 0).execute(&pool).await.is_ok());
    }

    const BEFORE_NEGATIVE_PARTNER_GRAIN: i64 = 20261027140000;
    const NEGATIVE_PARTNER_GRAIN: i64 = 20261104100000;

    #[sqlx::test(migrations = false)]
    async fn the_negative_balance_migration_keeps_every_balance_and_adds_no_index(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator
            .run_to(BEFORE_NEGATIVE_PARTNER_GRAIN, &pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, NULL, NULL, 0, 0), ($1, $2, $3, NULL, 9223372036854775807, 0),
                    ($1, $4, NULL, $5, 10, 7)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let snapshot = "SELECT string_agg(concat_ws('|', company_id, product_id, owner_id, harvest_id, quantity, value), ',' ORDER BY product_id, owner_id NULLS FIRST) FROM inventory.stock_balances";
        let before: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        let before_indexes: Vec<String> = sqlx::query_scalar(
            "SELECT indexname::text FROM pg_indexes
             WHERE schemaname = 'inventory' AND tablename = 'stock_balances' ORDER BY 1",
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        migrator.run(&pool).await.unwrap();

        let after: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(after, before);
        let indexes: Vec<String> = sqlx::query_scalar(
            "SELECT indexname::text FROM pg_indexes
             WHERE schemaname = 'inventory' AND tablename = 'stock_balances' ORDER BY 1",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(indexes, before_indexes);
        migrator.undo(&pool, NEGATIVE_PARTNER_GRAIN).await.unwrap();
        let check: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint
             WHERE conrelid = 'inventory.stock_balances'::regclass
               AND conname = 'stock_balances_quantity_check'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(check.contains("owner_id IS NOT NULL"), "{check}");

        migrator
            .undo(&pool, BEFORE_NEGATIVE_PARTNER_GRAIN)
            .await
            .unwrap();
        let undone: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(undone, before);
    }

    #[sqlx::test(migrations = false)]
    async fn the_negative_balance_down_migration_refuses_while_a_balance_is_negative(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator
            .run_to(NEGATIVE_PARTNER_GRAIN, &pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, NULL, -1000, 0)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

        assert!(
            migrator
                .undo(&pool, BEFORE_NEGATIVE_PARTNER_GRAIN)
                .await
                .is_err()
        );
        let kept: i64 = sqlx::query_scalar("SELECT quantity FROM inventory.stock_balances")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(kept, -1000);
        let check: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint
             WHERE conrelid = 'inventory.stock_balances'::regclass
               AND conname = 'stock_balances_quantity_check'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(check.contains("owner_id IS NOT NULL"), "{check}");
    }

    fn company_decrease(product: &Product, kind: MovementKind, quantity: i64) -> Movement {
        let cost = if product.is_grain() {
            LineCost::Known(0)
        } else {
            LineCost::Average
        };
        movement(
            kind,
            MovementOrigin::Manual,
            vec![line(product, None, -quantity, cost)],
        )
    }

    fn company_correction(product: &Product, owner_id: Option<Uuid>, quantity: i64) -> Movement {
        let (from, to) = if product.is_grain() {
            (LineCost::Known(0), LineCost::Known(0))
        } else {
            (LineCost::Average, LineCost::FromOrigin)
        };
        movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            vec![
                line(product, None, -quantity, from),
                line(product, owner_id, quantity, to),
            ],
        )
    }

    const BALANCES: &str = "SELECT coalesce(string_agg(concat_ws('|', company_id, product_id, owner_id, harvest_id, quantity, value), ',' ORDER BY product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST), '') FROM inventory.stock_balances";

    async fn balances(pool: &PgPool) -> String {
        sqlx::query_scalar(BALANCES).fetch_one(pool).await.unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn ac1_a_confirmed_correction_takes_the_company_grain_below_zero(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let marco = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&soybean, None, 112_498_310, 0)).await;
        let correction =
            company_correction(&soybean, marco, 136_912_440).confirming_negative_balance(true);

        let registration = register(&repository, &correction).await;

        assert_eq!(
            registration,
            Registration::Registered(
                vec![correction.clone().settle(&[0, 0]).unwrap()],
                vec![NegativeBalance {
                    movement_id: correction.id(),
                    company_id: soybean.company_id(),
                    product_id: soybean.id(),
                    owner_id: None,
                    harvest_id: None,
                    quantity: -24_414_130,
                }]
            )
        );
        assert_eq!(balance(&pool, &soybean, None).await, (-24_414_130, 0));
        assert_eq!(balance(&pool, &soybean, marco).await, (136_912_440, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn ac2_an_unconfirmed_correction_beyond_the_company_grain_is_refused_with_its_numbers(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 112_498_310, 0)).await;
        let before = balances(&pool).await;

        let registration = register(
            &repository,
            &company_correction(&soybean, Some(Uuid::now_v7()), 136_912_440),
        )
        .await;

        assert_eq!(
            registration,
            Registration::NegativeUnconfirmed(Shortfall {
                index: 0,
                line: 0,
                company_id: soybean.company_id(),
                product_id: soybean.id(),
                owner_id: None,
                harvest_id: None,
                current: 112_498_310,
                resulting: -24_414_130,
            })
        );
        assert_eq!(balances(&pool).await, before);
        assert_eq!(count(&pool, "inventory.movements").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac2_an_unconfirmed_decrease_of_a_company_grain_without_a_row_creates_none(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());

        let registration = register(
            &repository,
            &company_decrease(&soybean, MovementKind::Exit, 1_000),
        )
        .await;

        assert!(matches!(
            registration,
            Registration::NegativeUnconfirmed(Shortfall {
                owner_id: None,
                current: 0,
                resulting: -1_000,
                ..
            })
        ));
        assert_eq!(count(&pool, "inventory.stock_balances").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_a_manual_exit_and_a_decrease_adjustment_of_the_company_grain_ask_then_go_negative(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 1_000, 0)).await;

        for kind in [MovementKind::Exit, MovementKind::Adjustment] {
            let decrease = company_decrease(&soybean, kind, 1_500);
            assert!(matches!(
                register(&repository, &decrease).await,
                Registration::NegativeUnconfirmed(Shortfall { owner_id: None, .. })
            ));
            let confirmed = decrease.confirming_negative_balance(true);
            assert!(matches!(
                register(&repository, &confirmed).await,
                Registration::Registered(_, negatives) if negatives.len() == 1 && negatives[0].owner_id.is_none()
            ));
        }
        assert_eq!(balance(&pool, &soybean, None).await, (-2_000, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_the_reversal_of_a_consumed_manual_increase_of_the_company_grain_asks_then_goes_negative(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let increase = settled(
            &repository,
            &movement(
                MovementKind::Adjustment,
                MovementOrigin::Manual,
                vec![line(&soybean, None, 1_000, LineCost::Known(0))],
            ),
        )
        .await;
        settled(
            &repository,
            &company_decrease(&soybean, MovementKind::Exit, 600),
        )
        .await;
        let reversal = Movement::reversal(&increase, shared_kernel::now()).unwrap();

        assert!(matches!(
            register(&repository, &reversal).await,
            Registration::NegativeUnconfirmed(Shortfall {
                owner_id: None,
                current: 400,
                resulting: -600,
                ..
            })
        ));
        assert!(matches!(
            register(&repository, &reversal.confirming_negative_balance(true)).await,
            Registration::Registered(_, negatives) if negatives.len() == 1 && negatives[0].quantity == -600
        ));
        assert_eq!(balance(&pool, &soybean, None).await, (-600, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn ac5_the_company_stock_outside_grain_refuses_every_manual_flow_even_confirmed(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let quirera = crate::application::usecases::fixtures::cracked_corn(company_id);
        stored(&pool, &[&diesel, &quirera]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&diesel, None, 4_000, 4_000)).await;
        settled(&repository, &entry_of(&quirera, None, 4_000, 0)).await;
        let diesel_increase = settled(
            &repository,
            &movement(
                MovementKind::Adjustment,
                MovementOrigin::Manual,
                vec![line(&diesel, None, 1_000, LineCost::Known(1_000))],
            ),
        )
        .await;
        settled(
            &repository,
            &company_decrease(&diesel, MovementKind::Exit, 4_500),
        )
        .await;
        let before = balances(&pool).await;

        for product in [&diesel, &quirera] {
            for refused in [
                company_decrease(product, MovementKind::Exit, 10_000),
                company_decrease(product, MovementKind::Adjustment, 10_000),
                company_correction(product, Some(Uuid::now_v7()), 10_000),
            ] {
                assert!(matches!(
                    register(&repository, &refused.confirming_negative_balance(true)).await,
                    Registration::InsufficientStock(Shortfall { owner_id: None, .. })
                ));
            }
        }
        let reversal = Movement::reversal(&diesel_increase, shared_kernel::now())
            .unwrap()
            .confirming_negative_balance(true);
        assert!(matches!(
            register(&repository, &reversal).await,
            Registration::InsufficientStock(_)
        ));
        assert_eq!(balances(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn ac6_the_never_flows_refuse_the_company_grain_even_confirmed(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        let elsewhere = crate::application::usecases::fixtures::soybean(Uuid::now_v7());
        stored(&pool, &[&soybean, &elsewhere]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let ticket_entry = settled(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::Ticket(Uuid::now_v7()),
                vec![line(&soybean, None, 1_000, LineCost::Known(0))],
            ),
        )
        .await;
        settled(
            &repository,
            &company_decrease(&soybean, MovementKind::Exit, 900),
        )
        .await;
        let before = balances(&pool).await;
        let sale = Movement::new(MovementDraft {
            company_id: soybean.company_id(),
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: Some(TransferPurpose::Sale),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: shared_kernel::now(),
            lines: vec![
                line(&soybean, None, -1_000, LineCost::Known(0)),
                line(&soybean, Some(Uuid::now_v7()), 1_000, LineCost::Known(0)),
            ],
        })
        .unwrap();
        let field_application = movement(
            MovementKind::Exit,
            MovementOrigin::FieldApplication(Uuid::now_v7()),
            vec![line(&soybean, None, -1_000, LineCost::Known(0))],
        );

        for refused in [
            partner_exit(&soybean, None, 1_000),
            company_decrease(&soybean, MovementKind::Loss, 1_000),
            sale,
            movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(&soybean, None, -1_000, LineCost::Known(0)),
                    line(&elsewhere, None, 1_000, LineCost::Known(0)),
                ],
            ),
            field_application,
            Movement::reversal(&ticket_entry, shared_kernel::now()).unwrap(),
        ] {
            let kind = refused.kind();
            assert!(
                matches!(
                    register(&repository, &refused.confirming_negative_balance(true)).await,
                    Registration::InsufficientStock(Shortfall { owner_id: None, .. })
                ),
                "{kind:?}"
            );
        }
        assert_eq!(balances(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn ac7_a_flag_that_is_not_needed_reports_no_negative_balance(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 1_000, 0)).await;

        let registration = register(
            &repository,
            &company_decrease(&soybean, MovementKind::Exit, 1_000)
                .confirming_negative_balance(true),
        )
        .await;

        assert!(
            matches!(registration, Registration::Registered(_, negatives) if negatives.is_empty())
        );
        assert_eq!(balance(&pool, &soybean, None).await, (0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn ac8_the_company_harvest_and_sem_safra_balances_never_net(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        let harvest = soybean_harvest(soybean.company_id());
        stored(&pool, &[&soybean]).await;
        stored_harvest(&pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 5_000, 0)).await;
        let harvest_line = |quantity| {
            MovementLine::new(
                soybean.company_id(),
                soybean.id(),
                None,
                Some(harvest.id()),
                quantity,
                LineCost::Known(0),
            )
        };
        settled(
            &repository,
            &movement(
                MovementKind::Entry,
                MovementOrigin::Manual,
                vec![harvest_line(1_000)],
            ),
        )
        .await;
        let exit = movement(
            MovementKind::Exit,
            MovementOrigin::Manual,
            vec![harvest_line(-3_000)],
        );

        assert_eq!(
            register(&repository, &exit).await,
            Registration::NegativeUnconfirmed(Shortfall {
                index: 0,
                line: 0,
                company_id: soybean.company_id(),
                product_id: soybean.id(),
                owner_id: None,
                harvest_id: Some(harvest.id()),
                current: 1_000,
                resulting: -2_000,
            })
        );
        settled(&repository, &exit.confirming_negative_balance(true)).await;
        assert_eq!(balance(&pool, &soybean, None).await, (5_000, 0));
        let in_harvest: i64 = sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances WHERE harvest_id = $1",
        )
        .bind(harvest.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(in_harvest, -2_000);
    }

    #[sqlx::test(migrations = false)]
    async fn ac9_an_already_negative_company_grain_asks_again(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(
            &repository,
            &company_decrease(&soybean, MovementKind::Exit, 1_000)
                .confirming_negative_balance(true),
        )
        .await;

        assert!(matches!(
            register(
                &repository,
                &company_decrease(&soybean, MovementKind::Adjustment, 1)
            )
            .await,
            Registration::NegativeUnconfirmed(Shortfall {
                current: -1_000,
                resulting: -1_001,
                ..
            })
        ));
        assert_eq!(balance(&pool, &soybean, None).await, (-1_000, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn ac10_an_increase_moves_a_negative_company_grain_toward_zero_with_no_value(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&soybean, joao, 5_000, 0)).await;
        settled(
            &repository,
            &company_decrease(&soybean, MovementKind::Exit, 3_000)
                .confirming_negative_balance(true),
        )
        .await;

        settled(
            &repository,
            &movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                vec![
                    line(&soybean, joao, -1_000, LineCost::Known(0)),
                    line(&soybean, None, 1_000, LineCost::Known(0)),
                ],
            ),
        )
        .await;
        assert_eq!(balance(&pool, &soybean, None).await, (-2_000, 0));
        settled(&repository, &entry_of(&soybean, None, 2_500, 0)).await;
        assert_eq!(balance(&pool, &soybean, None).await, (500, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn a_batch_counts_company_decreases_in_sequence_and_the_preview_asks_for_each(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let corn = Product::new(
            company_id,
            "Milho",
            crate::enterprise::value_objects::product::category::ProductCategory::Grain(
                crate::enterprise::value_objects::crop::Crop::Corn,
            ),
            crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit::Kilogram,
        )
        .unwrap();
        stored(&pool, &[&soybean, &corn]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 1_000, 0)).await;
        let batch = [
            company_decrease(&soybean, MovementKind::Exit, 600),
            company_decrease(&soybean, MovementKind::Exit, 600),
            company_decrease(&corn, MovementKind::Adjustment, 300),
        ];

        let checked = repository
            .check_register(&batch, &records, BatchLimits::default())
            .await
            .unwrap();
        let Checked::Passed(lines) = checked else {
            panic!("{checked:?}");
        };
        assert_eq!(
            lines
                .iter()
                .map(|line| (
                    line.index,
                    line.owner_id,
                    line.current,
                    line.resulting,
                    line.confirmation_required
                ))
                .collect::<Vec<_>>(),
            vec![
                (0, None, 1_000, 400, false),
                (1, None, 400, -200, true),
                (2, None, 0, -300, true),
            ]
        );
        assert!(matches!(
            repository
                .register_batch(&batch, &records, BatchLimits::default())
                .await
                .unwrap(),
            Registration::NegativeUnconfirmed(Shortfall {
                index: 1,
                current: 400,
                resulting: -200,
                ..
            })
        ));
        assert_eq!(count(&pool, "inventory.movements").await, 1);

        let confirmed: Vec<Movement> = batch
            .into_iter()
            .map(|movement| movement.confirming_negative_balance(true))
            .collect();
        let registered = repository
            .register_batch(&confirmed, &records, BatchLimits::default())
            .await
            .unwrap();
        assert!(
            matches!(registered, Registration::Registered(_, negatives) if negatives.len() == 2)
        );
        assert_eq!(balance(&pool, &soybean, None).await, (-200, 0));
        assert_eq!(balance(&pool, &corn, None).await, (-300, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn an_unconfirmed_company_decrease_that_waited_for_the_lock_reports_the_locked_balance(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 1_000, 0)).await;

        let mut first = pool.begin().await.unwrap();
        let key = (soybean.company_id(), soybean.id(), None, None);
        decrease(&mut first, key, 700, Some(0))
            .await
            .unwrap()
            .unwrap();
        let waiting = PgMovementRepository::new(pool.clone());
        let exit = company_decrease(&soybean, MovementKind::Exit, 500);
        let second = tokio::spawn(async move { register(&waiting, &exit).await });
        wait_until_a_statement_waits_for_a_lock(&pool).await;
        first.commit().await.unwrap();

        assert!(matches!(
            second.await.unwrap(),
            Registration::NegativeUnconfirmed(Shortfall {
                current: 300,
                resulting: -200,
                ..
            })
        ));
        assert_eq!(balance(&pool, &soybean, None).await, (300, 0));
    }

    async fn race_company_exits(
        pool: &PgPool,
        soybean: &Product,
        confirmed: [bool; 2],
    ) -> Vec<Registration> {
        let tasks: Vec<_> = confirmed
            .into_iter()
            .map(|confirm| {
                let repository = PgMovementRepository::new(pool.clone());
                let exit = company_decrease(soybean, MovementKind::Exit, 700)
                    .confirming_negative_balance(confirm);
                tokio::spawn(async move { register(&repository, &exit).await })
            })
            .collect();
        let mut results = Vec::new();
        for task in tasks {
            results.push(task.await.unwrap());
        }
        results
    }

    #[sqlx::test(migrations = false)]
    async fn two_confirmed_company_exits_racing_both_register_and_the_balance_is_their_sum(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 1_000, 0)).await;

        let results = race_company_exits(&pool, &soybean, [true, true]).await;

        let mut negatives: Vec<i64> = Vec::new();
        for result in &results {
            match result {
                Registration::Registered(_, found) => {
                    negatives.extend(found.iter().map(|negative| negative.quantity))
                }
                other => panic!("expected both to register, got {other:?}"),
            }
        }
        assert_eq!(negatives, vec![-400]);
        assert_eq!(balance(&pool, &soybean, None).await, (-400, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn two_unconfirmed_company_exits_racing_never_leave_the_balance_below_zero(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::new(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 1_000, 0)).await;

        let results = race_company_exits(&pool, &soybean, [false, false]).await;

        let registered = results
            .iter()
            .filter(
                |result| matches!(result, Registration::Registered(_, found) if found.is_empty()),
            )
            .count();
        let asked = results
            .iter()
            .filter(|result| {
                matches!(
                    result,
                    Registration::NegativeUnconfirmed(Shortfall {
                        owner_id: None,
                        current: 300,
                        resulting: -400,
                        ..
                    })
                )
            })
            .count();
        assert_eq!((registered, asked), (1, 1), "{results:?}");
        assert_eq!(balance(&pool, &soybean, None).await, (300, 0));
    }

    const MAIN_INVENTORY_HEAD: i64 = 20261215100200;
    const WIDENED_CHECK: &str = "CHECK (((quantity >= 0) OR (value = 0)))";
    const PARTNER_CHECK: &str =
        "CHECK (((quantity >= 0) OR ((owner_id IS NOT NULL) AND (value = 0))))";

    async fn quantity_check(pool: &PgPool) -> (String, bool) {
        sqlx::query_as(
            "SELECT pg_get_constraintdef(oid), convalidated FROM pg_constraint
             WHERE conrelid = 'inventory.stock_balances'::regclass
               AND conname = 'stock_balances_quantity_check'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_negative_migration_keeps_every_balance_and_widens_the_check(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator.run_to(MAIN_INVENTORY_HEAD, &pool).await.unwrap();
        assert_eq!(
            quantity_check(&pool).await,
            (PARTNER_CHECK.to_string(), true)
        );
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, NULL, NULL, 0, 0), ($1, $2, $3, NULL, -500, 0),
                    ($1, $4, NULL, $5, 10, 7)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let before = balances(&pool).await;

        migrator.run(&pool).await.unwrap();

        assert_eq!(balances(&pool).await, before);
        assert_eq!(
            quantity_check(&pool).await,
            (WIDENED_CHECK.to_string(), true)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_fresh_database_gets_the_widened_check(pool: PgPool) {
        sqlx::migrate!().run(&pool).await.unwrap();

        assert_eq!(
            quantity_check(&pool).await,
            (WIDENED_CHECK.to_string(), true)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_widening_migration_accepts_the_widened_form_already_in_place(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator.run_to(MAIN_INVENTORY_HEAD, &pool).await.unwrap();
        sqlx::query(
            "ALTER TABLE inventory.stock_balances
               DROP CONSTRAINT stock_balances_quantity_check,
               ADD CONSTRAINT stock_balances_quantity_check
                 CHECK (quantity >= 0 OR value = 0) NOT VALID",
        )
        .execute(&pool)
        .await
        .unwrap();

        migrator.run(&pool).await.unwrap();

        assert_eq!(
            quantity_check(&pool).await,
            (WIDENED_CHECK.to_string(), true)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_widening_migration_refuses_an_unexpected_form(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator.run_to(MAIN_INVENTORY_HEAD, &pool).await.unwrap();
        sqlx::query(
            "ALTER TABLE inventory.stock_balances
               DROP CONSTRAINT stock_balances_quantity_check,
               ADD CONSTRAINT stock_balances_quantity_check CHECK (quantity >= -1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let unexpected = quantity_check(&pool).await;

        assert!(migrator.run(&pool).await.is_err());
        assert_eq!(quantity_check(&pool).await, unexpected);
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_negative_down_migration_refuses_while_a_company_balance_is_negative(
        pool: PgPool,
    ) {
        let migrator = sqlx::migrate!();
        migrator.run(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, NULL, NULL, -1000, 0)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

        assert!(migrator.undo(&pool, MAIN_INVENTORY_HEAD).await.is_err());
        let kept: i64 = sqlx::query_scalar("SELECT quantity FROM inventory.stock_balances")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(kept, -1000);
        assert_eq!(
            quantity_check(&pool).await,
            (WIDENED_CHECK.to_string(), true)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_negative_down_migration_restores_the_partner_form_without_one(
        pool: PgPool,
    ) {
        let migrator = sqlx::migrate!();
        migrator.run(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, NULL, -1000, 0)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let before = balances(&pool).await;

        migrator.undo(&pool, MAIN_INVENTORY_HEAD).await.unwrap();

        assert_eq!(balances(&pool).await, before);
        assert_eq!(
            quantity_check(&pool).await,
            (PARTNER_CHECK.to_string(), true)
        );
    }

    async fn grain_balance(pool: &PgPool, product: &Product, harvest_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND owner_id IS NULL AND harvest_id = $3",
        )
        .bind(product.company_id())
        .bind(product.id())
        .bind(harvest_id)
        .fetch_optional(pool)
        .await
        .unwrap()
        .unwrap_or_default()
    }

    async fn company_grain_at(
        pool: &PgPool,
        balance: i64,
    ) -> (Product, Harvest, PgMovementRepository) {
        let soybean = soybean(Uuid::now_v7());
        let harvest = soybean_harvest(soybean.company_id());
        stored(pool, &[&soybean]).await;
        stored_harvest(pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        let sale = movement(
            MovementKind::Exit,
            MovementOrigin::Manual,
            vec![grain_line(&soybean, None, Some(harvest.id()), -balance)],
        )
        .confirming_negative_balance(true);
        settled(&repository, &sale).await;
        (soybean, harvest, repository)
    }

    fn closing_adjustment(
        product: &Product,
        harvest: &Harvest,
        closing_id: Uuid,
        quantity: i64,
    ) -> Movement {
        movement(
            MovementKind::Adjustment,
            MovementOrigin::HarvestClosing(closing_id),
            vec![grain_line(product, None, Some(harvest.id()), quantity)],
        )
    }

    fn netted_exit(
        product: &Product,
        harvest: &Harvest,
        ticket_id: Uuid,
        closing_id: Uuid,
        quantity: i64,
    ) -> Movement {
        movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(ticket_id),
            vec![grain_line(product, None, Some(harvest.id()), -quantity)],
        )
        .netting_surplus(Some(NettedSurplus::new(closing_id)))
    }

    #[sqlx::test(migrations = false)]
    async fn a_cover_closing_nets_its_reposted_loads_and_the_company_keeps_the_same_negative(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 24_414_000).await;
        let closing_id = Uuid::now_v7();
        settled(
            &repository,
            &closing_adjustment(&soybean, &harvest, closing_id, 6_000_000),
        )
        .await;

        for _ in 0..2 {
            let exit = netted_exit(&soybean, &harvest, Uuid::now_v7(), closing_id, 3_000_000);
            settled(&repository, &exit).await;
        }

        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -24_414_000
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_netted_load_without_the_closing_adjustment_in_the_stock_is_refused(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 24_414_000).await;
        let elsewhere = closing_adjustment(&soybean, &harvest, Uuid::now_v7(), 6_000_000);
        settled(&repository, &elsewhere).await;

        let refused = register(
            &repository,
            &netted_exit(
                &soybean,
                &harvest,
                Uuid::now_v7(),
                Uuid::now_v7(),
                3_000_000,
            ),
        )
        .await;

        assert!(
            matches!(refused, Registration::InsufficientStock(_)),
            "{refused:?}"
        );
        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -18_414_000
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_load_reverted_and_posted_again_never_nets_twice(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 24_414_000).await;
        let closing_id = Uuid::now_v7();
        settled(
            &repository,
            &closing_adjustment(&soybean, &harvest, closing_id, 6_000_000),
        )
        .await;
        let ticket_id = Uuid::now_v7();
        let first = settled(
            &repository,
            &netted_exit(&soybean, &harvest, ticket_id, closing_id, 3_000_000),
        )
        .await;
        settled(
            &repository,
            &Movement::reversal(&first, shared_kernel::now()).unwrap(),
        )
        .await;

        let again = register(
            &repository,
            &netted_exit(&soybean, &harvest, ticket_id, closing_id, 3_000_000),
        )
        .await;

        assert!(
            matches!(again, Registration::InsufficientStock(_)),
            "{again:?}"
        );
        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -18_414_000
        );
    }

    fn cover_entry(
        product: &Product,
        harvest: &Harvest,
        cover: NegativeCover,
        quantity: i64,
    ) -> Movement {
        movement(
            MovementKind::Adjustment,
            MovementOrigin::Manual,
            vec![grain_line(product, None, Some(harvest.id()), quantity)],
        )
        .covering_negative(Some(cover))
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_cover_entries_never_pass_the_remaining_negative(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 1_000_000).await;
        let repository = std::sync::Arc::new(repository);
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);

        let results = exits_at_once(
            &repository,
            (0..4)
                .map(|_| cover_entry(&soybean, &harvest, cover, 300_000))
                .collect(),
        )
        .await;

        let remainders: Vec<Option<i64>> = results
            .iter()
            .filter_map(|result| match result {
                Registration::Registered(saved, _) => Some(
                    saved[0]
                        .negative_cover()
                        .and_then(|cover| cover.remaining()),
                ),
                _ => None,
            })
            .collect();
        let refused: Vec<&Registration> = results
            .iter()
            .filter(|result| !matches!(result, Registration::Registered(..)))
            .collect();
        assert_eq!(remainders.len(), 3);
        let mut remainders = remainders;
        remainders.sort();
        assert_eq!(remainders, [Some(400_000), Some(700_000), Some(1_000_000)]);
        assert!(
            matches!(
                refused[..],
                [Registration::CoverRefused(
                    Shortfall {
                        current: -100_000,
                        resulting: 200_000,
                        ..
                    },
                    CoverRefusal::Exceeds { remaining: 100_000 }
                )]
            ),
            "{refused:?}"
        );
        assert_eq!(grain_balance(&pool, &soybean, harvest.id()).await, -100_000);
    }

    #[sqlx::test(migrations = false)]
    async fn a_cover_entry_into_a_covered_balance_is_refused_as_settled(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 1_000_000).await;
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);
        settled(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 1_000_000),
        )
        .await;

        let refused = register(&repository, &cover_entry(&soybean, &harvest, cover, 1)).await;

        assert!(
            matches!(
                refused,
                Registration::CoverRefused(Shortfall { current: 0, .. }, CoverRefusal::Settled)
            ),
            "{refused:?}"
        );
        assert_eq!(grain_balance(&pool, &soybean, harvest.id()).await, 0);
    }

    async fn movement_count(pool: &PgPool, product: &Product) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM inventory.movement_lines WHERE company_id = $1 AND product_id = $2",
        )
        .bind(product.company_id())
        .bind(product.id())
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_cap_is_exact_one_gram_more_is_refused_and_the_remaining_is_accepted(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 1_000_000).await;
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);
        let before = movement_count(&pool, &soybean).await;

        let above = register(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 1_000_001),
        )
        .await;

        assert!(
            matches!(
                above,
                Registration::CoverRefused(
                    Shortfall {
                        current: -1_000_000,
                        resulting: 1,
                        ..
                    },
                    CoverRefusal::Exceeds {
                        remaining: 1_000_000
                    }
                )
            ),
            "{above:?}"
        );
        assert_eq!(movement_count(&pool, &soybean).await, before);
        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -1_000_000
        );
        let exact = settled(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 1_000_000),
        )
        .await;
        assert_eq!(
            exact.negative_cover().and_then(|cover| cover.remaining()),
            Some(1_000_000)
        );
        assert_eq!(grain_balance(&pool, &soybean, harvest.id()).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_cover_entry_is_capped_at_the_closings_line_when_the_balance_went_deeper(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 3_000_000).await;
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);

        let above = register(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 1_000_001),
        )
        .await;
        settled(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 1_000_000),
        )
        .await;

        assert!(
            matches!(
                above,
                Registration::CoverRefused(
                    _,
                    CoverRefusal::Exceeds {
                        remaining: 1_000_000
                    }
                )
            ),
            "{above:?}"
        );
        let second = register(&repository, &cover_entry(&soybean, &harvest, cover, 1)).await;
        assert!(
            matches!(second, Registration::CoverRefused(_, CoverRefusal::Settled)),
            "{second:?}"
        );
        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -2_000_000
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_cover_entry_with_no_balance_row_is_refused_as_settled_and_writes_nothing(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        let harvest = soybean_harvest(soybean.company_id());
        stored(&pool, &[&soybean]).await;
        stored_harvest(&pool, &harvest).await;
        let repository = PgMovementRepository::new(pool.clone());
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);

        let refused = register(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 500_000),
        )
        .await;

        assert!(
            matches!(
                refused,
                Registration::CoverRefused(Shortfall { current: 0, .. }, CoverRefusal::Settled)
            ),
            "{refused:?}"
        );
        assert_eq!(movement_count(&pool, &soybean).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_cover_entry_changes_only_its_own_harvest_and_product_balance(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 1_000_000).await;
        let other = Harvest::new(
            soybean.company_id(),
            "Soja 2024/25",
            crate::enterprise::value_objects::crop::Crop::Soybean,
            chrono::NaiveDate::from_ymd_opt(2024, 9, 1).unwrap(),
            chrono::NaiveDate::from_ymd_opt(2025, 4, 30).unwrap(),
        )
        .unwrap();
        stored_harvest(&pool, &other).await;
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);

        let elsewhere = register(&repository, &cover_entry(&soybean, &other, cover, 100_000)).await;

        assert!(
            matches!(
                elsewhere,
                Registration::CoverRefused(Shortfall { current: 0, .. }, CoverRefusal::Settled)
            ),
            "{elsewhere:?}"
        );
        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -1_000_000
        );
        assert_eq!(grain_balance(&pool, &soybean, other.id()).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_netted_load_naming_another_harvest_than_the_closings_adjustment_is_refused(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 24_414_000).await;
        let other = Harvest::new(
            soybean.company_id(),
            "Soja 2024/25",
            crate::enterprise::value_objects::crop::Crop::Soybean,
            chrono::NaiveDate::from_ymd_opt(2024, 9, 1).unwrap(),
            chrono::NaiveDate::from_ymd_opt(2025, 4, 30).unwrap(),
        )
        .unwrap();
        stored_harvest(&pool, &other).await;
        let closing_id = Uuid::now_v7();
        settled(
            &repository,
            &closing_adjustment(&soybean, &harvest, closing_id, 6_000_000),
        )
        .await;

        let refused = register(
            &repository,
            &netted_exit(&soybean, &other, Uuid::now_v7(), closing_id, 3_000_000),
        )
        .await;

        assert!(
            matches!(refused, Registration::InsufficientStock(_)),
            "{refused:?}"
        );
        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -18_414_000
        );
        assert_eq!(grain_balance(&pool, &soybean, other.id()).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_cover_entries_never_pass_what_is_left_of_the_closing_line(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 2_000_000).await;
        let repository = std::sync::Arc::new(repository);
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);

        let results = exits_at_once(
            &repository,
            (0..4)
                .map(|_| cover_entry(&soybean, &harvest, cover, 300_000))
                .collect(),
        )
        .await;

        let registered = results
            .iter()
            .filter(|result| matches!(result, Registration::Registered(..)))
            .count();
        let refused: Vec<&Registration> = results
            .iter()
            .filter(|result| !matches!(result, Registration::Registered(..)))
            .collect();
        assert_eq!(registered, 3);
        assert!(
            matches!(
                refused[..],
                [Registration::CoverRefused(
                    _,
                    CoverRefusal::Exceeds { remaining: 100_000 }
                )]
            ),
            "{refused:?}"
        );
        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -1_100_000
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversed_cover_entry_gives_its_quantity_back(pool: PgPool) {
        migrate(&pool).await;
        let (soybean, harvest, repository) = company_grain_at(&pool, 2_000_000).await;
        let cover = NegativeCover::new(Uuid::now_v7(), 1_000_000);
        let first = settled(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 1_000_000),
        )
        .await;
        let reversal = Movement::reversal(&first, shared_kernel::now())
            .unwrap()
            .confirming_negative_balance(true);
        settled(&repository, &reversal).await;

        settled(
            &repository,
            &cover_entry(&soybean, &harvest, cover, 1_000_000),
        )
        .await;

        assert_eq!(
            grain_balance(&pool, &soybean, harvest.id()).await,
            -1_000_000
        );
        let stored: Vec<Option<Uuid>> = sqlx::query_scalar(
            "SELECT covers_closing_id FROM inventory.movements
             WHERE company_id = $1 AND kind = 'adjustment' ORDER BY created_at, id",
        )
        .bind(soybean.company_id())
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(stored, [Some(cover.closing_id()), Some(cover.closing_id())]);
        let mut conn = pool.acquire().await.unwrap();
        assert_eq!(
            covered_by_closing(
                &mut conn,
                soybean.company_id(),
                cover.closing_id(),
                soybean.id(),
                Some(harvest.id())
            )
            .await
            .unwrap(),
            1_000_000
        );
    }

    const BEFORE_COVERS_CLOSING: i64 = 20261217200100;

    async fn covers_closing_shape(pool: &PgPool) -> (bool, Option<bool>, bool) {
        sqlx::query_as(
            "SELECT
               EXISTS (SELECT 1 FROM information_schema.columns
                       WHERE table_schema = 'inventory' AND table_name = 'movements'
                         AND column_name = 'covers_closing_id'),
               (SELECT convalidated FROM pg_constraint
                WHERE conrelid = 'inventory.movements'::regclass
                  AND conname = 'movements_covers_closing_shape'),
               EXISTS (SELECT 1 FROM pg_indexes
                       WHERE schemaname = 'inventory' AND indexname = 'movements_covers_closing_idx')",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_covers_closing_migration_keeps_every_movement_and_goes_down_and_up(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator.run_to(BEFORE_COVERS_CLOSING, &pool).await.unwrap();
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, occurred_at, created_at, reason)
             VALUES ($1, $2, 'adjustment', 'manual', NULL, now(), now(), 'Contagem'),
                    ($3, $2, 'exit', 'ticket', $4, now(), now(), NULL)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(covers_closing_shape(&pool).await, (false, None, false));

        migrator.run(&pool).await.unwrap();

        assert_eq!(covers_closing_shape(&pool).await, (true, Some(true), true));
        let unset: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.movements WHERE covers_closing_id IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(unset, 2);
        let refused = sqlx::query(
            "UPDATE inventory.movements SET covers_closing_id = $1 WHERE kind = 'exit'",
        )
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await;
        assert!(refused.is_err());

        migrator.undo(&pool, BEFORE_COVERS_CLOSING).await.unwrap();
        assert_eq!(covers_closing_shape(&pool).await, (false, None, false));
        assert_eq!(count(&pool, "inventory.movements").await, 2);

        migrator.run(&pool).await.unwrap();
        assert_eq!(covers_closing_shape(&pool).await, (true, Some(true), true));
    }
}
