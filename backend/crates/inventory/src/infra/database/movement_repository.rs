use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::period_lock::share_periods;
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{CONTENTION, Page, PageRequest, RepositoryError, contention, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::covered_tickets::CoveredTickets;
use super::queries::lock_manual_exit;
use super::undo_guard::UndoGuard;
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{INBOX, corrupt};
use crate::application::ports::closed_months::ClosedMonths;
#[cfg(test)]
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::ports::undo_check::UndoAccounts;
use crate::application::repositories::traits::movement_repository::{
    AcceptedByFinance, BatchLimits, Checked, ClosedMonth, Confirmation, ExitReversal, LineBalance,
    MovementFilter, MovementRepository, NegativeBalance, PARTNER_DEBT, RecordMovements,
    Registration, Shortfall, Taken, UsedItem,
};
use crate::enterprise::entities::movement::{
    BalanceKey as Key, Movement, MovementLine, MovementRecord,
};
use crate::enterprise::stock_policy::{self, NegativePolicy};
use crate::enterprise::value_objects::grain_debt_reason::FORGOTTEN_REASON;
use crate::enterprise::value_objects::movement::entry_reversal_acceptance::EntryReversalAcceptance;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::{MovementOrigin, OriginKind};

macro_rules! select_movements {
    () => {
        "SELECT m.id, m.company_id, m.kind, m.origin, m.origin_id, m.transfer_purpose, m.reason,
                m.counterparty_id, m.used_in_harvest_id, m.occurred_at, m.created_at,
                m.input_receipt_id, r.id AS reversed_by_id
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

macro_rules! taken_since {
    () => {
        " JOIN inventory.movement_lines l
            ON l.movement_id = m.id AND l.company_id = $1 AND l.product_id = $2
           AND l.owner_id IS NOT DISTINCT FROM $3 AND l.harvest_id IS NOT DISTINCT FROM $4
           AND l.quantity < 0
         WHERE m.origin <> 'reversal' AND r.id IS NULL
           AND m.moved_entry_id IS DISTINCT FROM $5
           AND (m.created_at >= $6
                OR (m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date
                   >= ($7::timestamptz AT TIME ZONE 'America/Sao_Paulo')::date)"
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
    input_receipt_id: Option<Uuid>,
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
            input_receipt_id: self.input_receipt_id,
        })
        .map_err(corrupt)
    }
}

pub struct PgMovementRepository {
    pool: PgPool,
    closed_months: Arc<dyn ClosedMonths>,
    covered_tickets: Option<Arc<dyn CoveredTickets>>,
    undo_guard: Option<Arc<dyn UndoGuard>>,
}

impl PgMovementRepository {
    pub fn new(pool: PgPool, closed_months: Arc<dyn ClosedMonths>) -> Self {
        Self {
            pool,
            closed_months,
            covered_tickets: None,
            undo_guard: None,
        }
    }

    #[cfg(test)]
    pub fn with_open_months(pool: PgPool) -> Self {
        Self::new(pool, Arc::new(FakeClosedMonths::default()))
    }

    /// What `register_exit_reversal` asks; without it, that method fails.
    pub fn with_covered_tickets(mut self, covered_tickets: Arc<dyn CoveredTickets>) -> Self {
        self.covered_tickets = Some(covered_tickets);
        self
    }

    /// What a reversal of operations with accounts asks before its commit; without it, that reversal
    /// fails.
    pub fn with_undo_guard(mut self, undo_guard: Arc<dyn UndoGuard>) -> Self {
        self.undo_guard = Some(undo_guard);
        self
    }

    /// The last step before the commit, after every lock on the stock.
    async fn hold(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        accounts: &UndoAccounts,
    ) -> Result<(), RepositoryError> {
        if accounts.is_empty() {
            return Ok(());
        }
        let undo_guard = self.undo_guard.as_ref().ok_or_else(|| {
            RepositoryError::Unexpected("inventory was not given the undo guard".into())
        })?;
        undo_guard.hold(conn, company_id, accounts).await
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
/// cost is `fixed_cost` or the average cost; when the exit crosses zero it is all
/// the value that remained, and `value` ends at 0 (a negative row must carry no
/// value, see `stock_balances_quantity_check`).
async fn decrease_below_zero(
    conn: &mut PgConnection,
    key: Key,
    moved: i64,
    fixed_cost: Option<i64>,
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
                          THEN b.value - LEAST(b.value,
                                 COALESCE($6::bigint,
                                          round(b.value::numeric * $5 / b.quantity)::bigint))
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
    .bind(fixed_cost)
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
    let left: Option<i64> = sqlx::query_scalar(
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
           AND b.value::numeric + EXCLUDED.value <= 9223372036854775807
         RETURNING b.quantity",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(quantity)
    .bind(value)
    .bind(reversal)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(left) = left else {
        return Ok(false);
    };
    if left >= 0 && left < quantity {
        sqlx::query(
            "UPDATE inventory.negative_balance_dismissals SET covered_at = $5
             WHERE company_id = $1 AND product_id = $2
               AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
               AND covered_at IS NULL",
        )
        .bind(key.0)
        .bind(key.1)
        .bind(key.2)
        .bind(key.3)
        .bind(shared_kernel::now())
        .execute(&mut *conn)
        .await?;
    }
    Ok(true)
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
    let without_charge: Vec<Option<bool>> = movements
        .iter()
        .map(|movement| movement.is_without_charge().then_some(true))
        .collect();
    let receipts: Vec<Option<Uuid>> = movements.iter().map(Movement::input_receipt_id).collect();

    sqlx::query(
        "INSERT INTO inventory.movements
           (id, company_id, kind, origin, origin_id, transfer_purpose, reason, counterparty_id,
            used_in_harvest_id, occurred_at, created_at, without_charge, input_receipt_id)
         SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::uuid[],
                              $6::text[], $7::text[], $8::uuid[], $9::uuid[], $10::timestamptz[],
                              $11::timestamptz[], $12::bool[], $13::uuid[])",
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
    .bind(&without_charge)
    .bind(&receipts)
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
        .map(|(company_id, id, active, grain)| ((company_id, id), LockedProduct { active, grain }))
        .collect())
}

struct LockedProduct {
    active: bool,
    grain: bool,
}

type ProductLocks = HashMap<(Uuid, Uuid), LockedProduct>;
/// The `grain` products of the movements, by company and id.
pub(super) type Grains = HashSet<(Uuid, Uuid)>;

pub(super) async fn lock_references(
    conn: &mut PgConnection,
    movements: &[Movement],
) -> Result<Result<Grains, &'static str>, RepositoryError> {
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
                .is_some_and(|product| product.active || !needs_active)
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
        .filter_map(|(key, product)| product.grain.then_some(key))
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

type Applied = (Vec<Vec<i64>>, Vec<NegativeBalance>, Vec<LineBalance>);

/// Whether the balance just increased by `added` was below zero before. The increase holds the
/// row's lock until the commit, so what is read here cannot change under it.
async fn was_below_zero(
    conn: &mut PgConnection,
    (company_id, product_id, owner_id, harvest_id): Key,
    added: i64,
) -> Result<bool, RepositoryError> {
    let Some(owner_id) = owner_id else {
        return Ok(false);
    };
    let quantity: i64 = sqlx::query_scalar(
        "SELECT quantity FROM inventory.stock_balances
         WHERE company_id = $1 AND product_id = $2 AND owner_id = $3
           AND harvest_id IS NOT DISTINCT FROM $4",
    )
    .bind(company_id)
    .bind(product_id)
    .bind(owner_id)
    .bind(harvest_id)
    .fetch_one(conn)
    .await?;
    Ok(quantity < added)
}

async fn apply_lines(
    conn: &mut PgConnection,
    movements: &[Movement],
    grains: &Grains,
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
    for (key, index, number) in order {
        let movement = &movements[index];
        let line = &movement.lines()[number];
        let grain = grains.contains(&(key.0, key.1));
        let policy = stock_policy::negative_policy(movement, number, grain);
        let confirmed =
            movement.negative_balance_confirmed() || confirmation == Confirmation::Assume;
        let below_zero = matches!(policy, NegativePolicy::Always | NegativePolicy::Accepted(_))
            || (policy == NegativePolicy::OnConfirmation && confirmed);
        if below_zero {
            // What a ticket put in leaves at the cost it came in with: the value of the rest stays.
            let fixed = (movement.undone_from().is_some()
                || movement.reversed_origin() == Some(OriginKind::TicketResidue))
            .then(|| line.cost().known().map(|cost| -cost))
            .flatten();
            let Some((left, taken)) =
                decrease_below_zero(conn, key, -line.quantity(), fixed).await?
            else {
                return Ok(Err(Registration::Overflow(index, number)));
            };
            if let NegativePolicy::Accepted(accepted) = policy
                && left < 0
                && left != accepted
            {
                return Ok(Err(Registration::InsufficientStock(Shortfall {
                    index,
                    line: number,
                    company_id: key.0,
                    product_id: key.1,
                    owner_id: key.2,
                    harvest_id: key.3,
                    current: left.saturating_sub(line.quantity()),
                    resulting: left,
                })));
            }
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
            if movement.keeps_partner_debt() && was_below_zero(conn, key, line.quantity()).await? {
                return Err(RepositoryError::Conflict(format!("{PARTNER_DEBT}{index}")));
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
    Ok(Ok((costs, negatives, balances)))
}

pub(super) type Staged = (Vec<Movement>, Vec<NegativeBalance>, Vec<LineBalance>);

/// ADR 0045 D2: the shared period keys come before any other lock, and the closes are read
/// under them, so a close and a write never cross.
pub(super) async fn closed_month(
    conn: &mut PgConnection,
    movements: &[Movement],
    closed_months: &dyn ClosedMonths,
    accepted: Option<AcceptedByFinance>,
) -> Result<Option<ClosedMonth>, RepositoryError> {
    let checked = |movement: &Movement| !accepted.is_some_and(|by| by.covers(movement));
    let mut months: BTreeMap<Uuid, BTreeSet<NaiveDate>> = BTreeMap::new();
    for (company_id, month) in movements
        .iter()
        .filter(|movement| checked(movement))
        .flat_map(Movement::periods)
    {
        months.entry(company_id).or_default().insert(month);
    }
    let periods: Vec<(Uuid, NaiveDate)> = months
        .iter()
        .flat_map(|(company_id, months)| months.iter().map(|month| (*company_id, *month)))
        .collect();
    share_periods(conn, &periods).await?;

    let mut closed = BTreeSet::new();
    for (company_id, months) in months {
        let months: Vec<NaiveDate> = months.into_iter().collect();
        let refused = closed_months.closed(company_id, &months).await?;
        closed.extend(refused.into_iter().map(|month| (company_id, month)));
    }
    Ok(movements
        .iter()
        .enumerate()
        .filter(|(_, movement)| checked(movement))
        .find_map(|(index, movement)| {
            movement
                .periods()
                .into_iter()
                .find(|period| closed.contains(period))
                .map(|(company_id, month)| ClosedMonth {
                    index,
                    company_id,
                    month,
                })
        }))
}

/// Every step of a registration before its end: the caller commits it
/// (`register`, `register_batch`) or rolls it back (`check_register`).
pub(super) async fn stage(
    conn: &mut PgConnection,
    movements: &[Movement],
    records: RecordMovements<'_>,
    confirmation: Confirmation,
    closed_months: &dyn ClosedMonths,
    accepted: Option<AcceptedByFinance>,
) -> Result<Result<Staged, Registration>, RepositoryError> {
    if let Some(closed) = closed_month(conn, movements, closed_months, accepted).await? {
        return Ok(Err(Registration::PeriodClosed(closed)));
    }
    let grains = match lock_references(conn, movements).await? {
        Ok(grains) => grains,
        Err(entity) => return Ok(Err(Registration::Unavailable(entity))),
    };
    insert_headers(conn, movements).await?;
    let applied = apply_lines(conn, movements, &grains, confirmation).await?;
    let (costs, negatives, balances) = match applied {
        Ok(applied) => applied,
        Err(refused) => return Ok(Err(refused)),
    };
    let settled = movements
        .iter()
        .zip(&costs)
        .map(|(movement, costs)| movement.clone().settle(costs).map_err(corrupt))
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

/// ADR 0046 D3.8: the reversal of a grain-debt movement and the reversal columns of its action are
/// one commit.
async fn record_grain_debt_reversals(
    conn: &mut PgConnection,
    reversals: &[Movement],
) -> Result<(), RepositoryError> {
    for reversal in reversals {
        if reversal.reversed_origin() != Some(OriginKind::GrainDebtAction) {
            continue;
        }
        let (MovementOrigin::Reversal(original_id), Some(user_id), Some(line)) = (
            reversal.origin(),
            reversal.reversed_by_user(),
            reversal.lines().first(),
        ) else {
            return Err(RepositoryError::Unexpected(
                "a grain-debt reversal without its original or its author".into(),
            ));
        };
        let updated = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $3, reversed_by = $4, reversed_at = $5,
                 reversal_reason = CASE
                   WHEN $6::text IS NOT NULL AND reason = $7 THEN $7 ELSE $6 END
             WHERE company_id = $1 AND movement_id = $2 AND reversed_at IS NULL",
        )
        .bind(line.company_id())
        .bind(original_id)
        .bind(reversal.id())
        .bind(user_id)
        .bind(reversal.created_at())
        .bind(reversal.waiver_reversal_reason())
        .bind(FORGOTTEN_REASON)
        .execute(&mut *conn)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Unexpected(
                "a grain-debt reversal found no action to mark".into(),
            ));
        }
    }
    Ok(())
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

impl PgMovementRepository {
    async fn write(
        &self,
        accepted: Option<AcceptedByFinance>,
        movements: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
        accounts: &UndoAccounts,
    ) -> Result<Registration, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = inbox
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(Registration::AlreadyProcessed);
        }
        let (settled, negatives, _) = match stage(
            &mut tx,
            movements,
            records,
            Confirmation::AsSent,
            self.closed_months.as_ref(),
            accepted,
        )
        .await?
        {
            Ok(staged) => staged,
            Err(refused) => return Ok(refused),
        };
        if let Some(first) = movements.first() {
            self.hold(&mut tx, first.company_id(), accounts).await?;
        }
        record_grain_debt_reversals(&mut tx, movements).await?;
        tx.commit().await?;
        Ok(Registration::Registered(settled, negatives))
    }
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

    async fn find_moves_of(
        &self,
        company_id: Uuid,
        entry_id: Uuid,
    ) -> Result<Vec<Movement>, RepositoryError> {
        let rows: Vec<MovementRow> = sqlx::query_as(concat!(
            select_movements!(),
            " WHERE m.company_id = $1 AND m.moved_entry_id = $2 AND r.id IS NULL
                AND m.created_at >= (SELECT e.created_at FROM inventory.movements e
                                     WHERE e.company_id = $1 AND e.id = $2)
              ORDER BY m.created_at DESC, m.id DESC"
        ))
        .bind(company_id)
        .bind(entry_id)
        .fetch_all(&self.pool)
        .await?;
        self.with_lines(rows).await
    }

    async fn taken_since(
        &self,
        entry: &Movement,
        balance: Key,
        page: &PageRequest,
    ) -> Result<Taken, RepositoryError> {
        let rows: Vec<MovementRow> = sqlx::query_as(concat!(
            select_movements!(),
            taken_since!(),
            " ORDER BY m.occurred_at DESC, m.id DESC LIMIT $8 OFFSET $9"
        ))
        .bind(balance.0)
        .bind(balance.1)
        .bind(balance.2)
        .bind(balance.3)
        .bind(entry.id())
        .bind(entry.created_at())
        .bind(entry.occurred_at())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = self.with_lines(rows).await?;
        let (total, purchased): (i64, i64) = sqlx::query_as(concat!(
            "SELECT count(*),
                    LEAST(COALESCE(sum(-l.quantity) FILTER (WHERE m.transfer_purpose = 'purchase'), 0),
                          9223372036854775807)::bigint
             FROM inventory.movements m
             LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id",
            taken_since!()
        ))
        .bind(balance.0)
        .bind(balance.1)
        .bind(balance.2)
        .bind(balance.3)
        .bind(entry.id())
        .bind(entry.created_at())
        .bind(entry.occurred_at())
        .fetch_one(&self.pool)
        .await?;
        Ok(Taken {
            page: Page { items, total },
            purchased,
        })
    }

    async fn accept_entry_reversal(
        &self,
        acceptance: &EntryReversalAcceptance,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO inventory.entry_reversal_acceptances
               (movement_id, accepted_by, company_id, harvest_id, balance_after, accepted_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (movement_id, accepted_by) DO UPDATE
             SET harvest_id = EXCLUDED.harvest_id, balance_after = EXCLUDED.balance_after,
                 accepted_at = EXCLUDED.accepted_at",
        )
        .bind(acceptance.movement_id)
        .bind(acceptance.accepted_by)
        .bind(acceptance.company_id)
        .bind(acceptance.harvest_id)
        .bind(acceptance.balance_after)
        .bind(acceptance.accepted_at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find_entry_reversal_acceptance(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
        accepted_by: Uuid,
    ) -> Result<Option<EntryReversalAcceptance>, RepositoryError> {
        let row: Option<(Option<Uuid>, i64, DateTime<Utc>)> = sqlx::query_as(
            "SELECT harvest_id, balance_after, accepted_at
             FROM inventory.entry_reversal_acceptances
             WHERE company_id = $1 AND movement_id = $2 AND accepted_by = $3",
        )
        .bind(company_id)
        .bind(movement_id)
        .bind(accepted_by)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(
            |(harvest_id, balance_after, accepted_at)| EntryReversalAcceptance {
                company_id,
                movement_id,
                accepted_by,
                harvest_id,
                balance_after,
                accepted_at,
            },
        ))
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
        self.write(None, movements, inbox, records, &UndoAccounts::new())
            .await
    }

    async fn register_reversal(
        &self,
        reversals: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
        accounts: &UndoAccounts,
    ) -> Result<Registration, RepositoryError> {
        self.write(None, reversals, inbox, records, accounts).await
    }

    async fn register_accepted(
        &self,
        accepted: AcceptedByFinance,
        movements: &[Movement],
        inbox: &InboxEntry,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError> {
        self.write(
            Some(accepted),
            movements,
            Some(inbox),
            records,
            &UndoAccounts::new(),
        )
        .await
    }

    async fn register_exit_reversal(
        &self,
        company_id: Uuid,
        exit_id: Uuid,
        reversals: &[Movement],
        records: RecordMovements<'_>,
        accounts: &UndoAccounts,
    ) -> Result<ExitReversal, RepositoryError> {
        let covered_tickets = self.covered_tickets.as_ref().ok_or_else(|| {
            RepositoryError::Unexpected("inventory was not given the covered tickets".into())
        })?;
        let mut tx = self.pool.begin().await?;
        let closed_months = self.closed_months.as_ref();
        if let Some(closed) = closed_month(&mut tx, reversals, closed_months, None).await? {
            return Ok(ExitReversal::Answered(Registration::PeriodClosed(closed)));
        }
        lock_manual_exit(&mut tx, exit_id).await?;
        if let Some((id, code)) = covered_tickets
            .covered_by(&mut tx, company_id, exit_id)
            .await?
        {
            return Ok(ExitReversal::CoversTicket { id, code });
        }
        let (settled, negatives, _) = match stage(
            &mut tx,
            reversals,
            records,
            Confirmation::AsSent,
            closed_months,
            None,
        )
        .await?
        {
            Ok(staged) => staged,
            Err(refused) => return Ok(ExitReversal::Answered(refused)),
        };
        self.hold(&mut tx, company_id, accounts).await?;
        tx.commit().await?;
        Ok(ExitReversal::Answered(Registration::Registered(
            settled, negatives,
        )))
    }

    async fn register_attempt(
        &self,
        movement: &Movement,
        attempt: &Attempt,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, movement.id()).await?;
        let movements = std::slice::from_ref(movement);
        let (settled, negatives, _) = match stage(
            &mut tx,
            movements,
            records,
            Confirmation::AsSent,
            self.closed_months.as_ref(),
            None,
        )
        .await?
        {
            Ok(staged) => staged,
            Err(refused) => return Ok(refused),
        };
        tx.commit().await?;
        Ok(Registration::Registered(settled, negatives))
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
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
            let staged = stage(
                &mut tx,
                movements,
                records,
                Confirmation::AsSent,
                self.closed_months.as_ref(),
                None,
            )
            .await?;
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
            let staged = stage(
                &mut tx,
                movements,
                records,
                Confirmation::Assume,
                self.closed_months.as_ref(),
                None,
            )
            .await?;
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
    use crate::application::ports::fakes::undo_check::FakeUndoCheck;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::movement_repository::MovementRecords;
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::repositories::traits::scope::{HarvestScope, OwnerScope};
    use crate::application::usecases::fixtures::{diesel, inbox, soybean, soybean_harvest};
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::movement::MovementDraft;
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::period::Period;
    use crate::infra::database::covered_tickets::fakes::FakeCoveredTickets;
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
    async fn a_delivery_committed_while_a_members_entry_waits_refuses_it(pool: PgPool) {
        migrate(&pool).await;
        let soy = soybean(Uuid::now_v7());
        stored(&pool, &[&soy]).await;
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let ana = Uuid::now_v7();
        let entry_of = |quantity| {
            movement(
                MovementKind::Entry,
                MovementOrigin::Manual,
                vec![line(&soy, Some(ana), quantity, LineCost::Known(0))],
            )
        };
        register(&repository, &entry_of(1_000)).await;
        let mut delivery = pool.begin().await.unwrap();
        sqlx::query("UPDATE inventory.stock_balances SET quantity = -500 WHERE owner_id = $1")
            .bind(ana)
            .execute(&mut *delivery)
            .await
            .unwrap();
        let member = entry_of(100).keeping_partner_debt(true);
        let waiting = {
            let repository = PgMovementRepository::with_open_months(pool.clone());
            tokio::spawn(async move {
                repository
                    .register(std::slice::from_ref(&member), None, &records)
                    .await
            })
        };
        loop {
            let blocked: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock'
                   AND datname = current_database()",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if blocked > 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
        delivery.commit().await.unwrap();

        let refused = waiting.await.unwrap();
        let by_owner = register(&repository, &entry_of(100)).await;

        assert!(
            matches!(refused, Err(RepositoryError::Conflict(code)) if code == "partner_debt:0")
        );
        assert!(matches!(by_owner, Registration::Registered(..)));
        let quantity: i64 =
            sqlx::query_scalar("SELECT quantity FROM inventory.stock_balances WHERE owner_id = $1")
                .bind(ana)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(quantity, -400);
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

        let refused = register(
            &PgMovementRepository::with_open_months(pool.clone()),
            &withdrawal,
        )
        .await;

        assert_eq!(refused, Registration::Unavailable("product"));
        assert_eq!(count(&pool, "inventory.stock_balances").await, 0);
        assert_eq!(count(&pool, "inventory.movements").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn entries_into_the_company_stock_add_up_in_one_balance(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::with_open_months(pool.clone());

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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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

    #[sqlx::test(migrations = false)]
    async fn what_no_application_used_and_the_applications_add_up_to_the_harvests_cost(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let harvest = soybean_harvest(diesel.company_id());
        stored_harvest(&pool, &harvest).await;
        let (company_id, harvest_id) = (diesel.company_id(), harvest.id());
        settled(&repository, &entry_of(&diesel, None, 4_000_000, 2_440_000)).await;
        let used = |origin, quantity: i64| {
            Movement::new(MovementDraft {
                used_in_harvest_id: Some(harvest_id),
                company_id,
                kind: MovementKind::Exit,
                origin,
                transfer_purpose: None,
                reason: None,
                counterparty_id: None,
                occurred_at: shared_kernel::now(),
                lines: vec![line(&diesel, None, -quantity, LineCost::Average)],
            })
            .unwrap()
        };
        let application = || MovementOrigin::FieldApplication(Uuid::now_v7());
        settled(&repository, &used(MovementOrigin::Manual, 1_200_000)).await;
        settled(&repository, &used(application(), 1_000_000)).await;
        for origin in [MovementOrigin::Manual, application()] {
            let undone = settled(&repository, &used(origin, 100_000)).await;
            let reversal = Movement::reversal(&undone, shared_kernel::now()).unwrap();
            settled(&repository, &reversal).await;
        }

        let outside = crate::find_used_outside_fields(&pool, company_id, harvest_id)
            .await
            .unwrap();
        let elsewhere = crate::find_used_outside_fields(&pool, Uuid::now_v7(), harvest_id)
            .await
            .unwrap();
        let items = repository.used_in(company_id, harvest_id).await.unwrap();

        assert_eq!((outside, elsewhere), (732_000, 0));
        assert_eq!(items[0].cost, outside + 610_000);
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));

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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));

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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
        let repository = PgMovementRepository::with_open_months(pool.clone());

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
                PgMovementRepository::with_open_months(entry_pool)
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
    async fn what_took_from_a_balance_since_a_tickets_entry_is_what_is_in_force_and_only_there(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let harvest = soybean_harvest(soybean.company_id());
        stored_harvest(&pool, &harvest).await;
        let (ana, joao, inside) = (Uuid::now_v7(), Uuid::now_v7(), Some(harvest.id()));
        let dated = |kind: MovementKind,
                     origin: MovementOrigin,
                     lines: Vec<MovementLine>,
                     occurred_at: &str,
                     created_at: &str| {
            Movement::restore(MovementRecord {
                id: Uuid::now_v7(),
                company_id: soybean.company_id(),
                kind,
                origin,
                transfer_purpose: match origin {
                    MovementOrigin::Purchase(_) => Some(TransferPurpose::Purchase),
                    _ if kind == MovementKind::Transfer => Some(TransferPurpose::Correction),
                    _ => None,
                },
                reason: None,
                counterparty_id: None,
                used_in_harvest_id: None,
                occurred_at: occurred_at.parse().unwrap(),
                created_at: created_at.parse().unwrap(),
                lines,
                reversed_by_id: None,
                input_receipt_id: None,
            })
            .unwrap()
        };
        let anas = |quantity| grain_line(&soybean, Some(ana), None, quantity);
        let exit = |line, occurred_at, created_at| {
            let (kind, origin) = (MovementKind::Exit, MovementOrigin::Manual);
            dated(kind, origin, vec![line], occurred_at, created_at)
        };
        let moved = |from, to| {
            let (kind, origin) = (MovementKind::Transfer, MovementOrigin::Manual);
            let when = "2026-11-12T12:00:00Z";
            dated(kind, origin, vec![from, to], when, when)
        };
        let entry = dated(
            MovementKind::Entry,
            MovementOrigin::Ticket(Uuid::now_v7()),
            vec![anas(9_000)],
            "2026-11-10T15:00:00Z",
            "2026-11-10T18:00:00Z",
        );
        let before = exit(anas(-1), "2026-11-10T02:30:00Z", "2026-11-10T02:40:00Z");
        let same_day = exit(anas(-2), "2026-11-10T03:30:00Z", "2026-11-10T03:40:00Z");
        let typed_late = exit(anas(-4), "2026-11-05T12:00:00Z", "2026-11-11T12:00:00Z");
        let purchase = dated(
            MovementKind::Transfer,
            MovementOrigin::Purchase(Uuid::now_v7()),
            vec![anas(-8), grain_line(&soybean, None, None, 8)],
            "2026-11-11T12:00:00Z",
            "2026-11-11T12:00:00Z",
        );
        let undone = exit(anas(-16), "2026-11-11T12:00:00Z", "2026-11-11T12:00:00Z");
        let reversal = Movement::reversal(&undone, undone.occurred_at()).unwrap();
        let other_owner = exit(
            grain_line(&soybean, Some(joao), None, -32),
            "2026-11-11T12:00:00Z",
            "2026-11-11T12:00:00Z",
        );
        let other_harvest = exit(
            grain_line(&soybean, Some(ana), inside, -64),
            "2026-11-11T12:00:00Z",
            "2026-11-11T12:00:00Z",
        );
        let its_move = moved(anas(-128), grain_line(&soybean, Some(ana), inside, 128));
        let another_move = moved(anas(-256), grain_line(&soybean, Some(ana), inside, 256));
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let mut fake = FakeMovementRepository::default();
        for held in [
            grain_line(&soybean, Some(joao), None, 9_000),
            grain_line(&soybean, Some(ana), inside, 9_000),
        ] {
            let start = "2026-11-01T12:00:00Z";
            let origin = MovementOrigin::Manual;
            let first = dated(MovementKind::Entry, origin, vec![held], start, start);
            settled(&repository, &first).await;
        }
        for movement in [
            &entry,
            &before,
            &same_day,
            &typed_late,
            &purchase,
            &undone,
            &reversal,
            &other_owner,
            &other_harvest,
            &another_move,
        ] {
            settled(&repository, movement).await;
            fake = fake.with_movement(movement.clone());
        }
        settled(&repository, &its_move).await;
        fake = fake.with_move_of(entry.id(), its_move.clone());
        sqlx::query("UPDATE inventory.movements SET moved_entry_id = $1 WHERE id = $2")
            .bind(entry.id())
            .bind(its_move.id())
            .execute(&pool)
            .await
            .unwrap();
        let balance = entry.first_line().balance_key();
        let page = |page, per_page| PageRequest::new(Some(page), Some(per_page)).unwrap();

        for repository in [&repository as &dyn MovementRepository, &fake] {
            let taken = repository
                .taken_since(&entry, balance, &page(1, 20))
                .await
                .unwrap();
            let found: Vec<Uuid> = taken.page.items.iter().map(Movement::id).collect();
            assert_eq!(
                found,
                [
                    another_move.id(),
                    purchase.id(),
                    same_day.id(),
                    typed_late.id()
                ]
            );
            assert_eq!((taken.page.total, taken.purchased), (4, 8));

            let second = repository
                .taken_since(&entry, balance, &page(2, 3))
                .await
                .unwrap();
            assert_eq!(second.page.items[0].id(), typed_late.id());
            assert_eq!(
                (second.page.items.len(), second.page.total, second.purchased),
                (1, 4, 8)
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_cost_above_what_is_left_takes_the_whole_value_and_never_more(pool: PgPool) {
        migrate(&pool).await;
        let soybean = soybean(Uuid::now_v7());
        stored(&pool, &[&soybean]).await;
        let repository = PgMovementRepository::with_open_months(pool.clone());
        settled(&repository, &entry_of(&soybean, None, 100, 10)).await;
        let key = entry_of(&soybean, None, 1, 0).first_line().balance_key();
        let mut conn = pool.acquire().await.unwrap();

        let taken = decrease_below_zero(&mut conn, key, 50, Some(40))
            .await
            .unwrap();

        assert_eq!(taken, Some((50, 10)));
        assert_eq!(balance(&pool, &soybean, None).await, (50, 0));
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
            PgMovementRepository::with_open_months(waiting_pool)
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
            PgMovementRepository::with_open_months(waiting_pool)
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
                    PgMovementRepository::with_open_months(pool)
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

    #[sqlx::test(migrations = false)]
    async fn the_reversal_of_an_exit_is_written_only_while_it_covers_no_ticket(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let seeding = PgMovementRepository::with_open_months(pool.clone());
        register(&seeding, &entry_of(&diesel, None, 100, 50)).await;
        let (covering, free) = (
            settled(&seeding, &exit_of(&diesel, 10)).await,
            settled(&seeding, &exit_of(&diesel, 20)).await,
        );
        let ticket_id = Uuid::now_v7();
        let repository = PgMovementRepository::with_open_months(pool.clone()).with_covered_tickets(
            Arc::new(FakeCoveredTickets {
                covered: Some((covering.id(), (ticket_id, "1234".to_string()))),
            }),
        );
        let reverse = async |exit: &Movement| {
            let reversal = Movement::reversal(exit, shared_kernel::now()).unwrap();
            repository
                .register_exit_reversal(
                    diesel.company_id(),
                    exit.id(),
                    &[reversal],
                    &records,
                    &UndoAccounts::new(),
                )
                .await
                .unwrap()
        };

        assert_eq!(
            reverse(&covering).await,
            ExitReversal::CoversTicket {
                id: ticket_id,
                code: "1234".to_string()
            }
        );
        assert_eq!(count(&pool, "inventory.movements").await, 3);
        assert!(matches!(
            reverse(&free).await,
            ExitReversal::Answered(Registration::Registered(..))
        ));
        assert_eq!(balance(&pool, &diesel, None).await, (90, 45));
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_whose_account_changed_since_the_check_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let account = Uuid::now_v7();
        let repository = PgMovementRepository::with_open_months(pool.clone())
            .with_undo_guard(Arc::new(FakeUndoCheck::default().with_account(account, 2)))
            .with_covered_tickets(Arc::new(FakeCoveredTickets::default()));
        register(&repository, &entry_of(&diesel, None, 100, 50)).await;
        let exit = settled(&repository, &exit_of(&diesel, 10)).await;
        let reversals = [Movement::reversal(&exit, shared_kernel::now()).unwrap()];
        let read = |version| UndoAccounts::from([(account, version)]);

        let plain = repository
            .register_reversal(&reversals, None, &records, &read(1))
            .await;
        let of_exit = repository
            .register_exit_reversal(
                diesel.company_id(),
                exit.id(),
                &reversals,
                &records,
                &read(1),
            )
            .await;

        assert!(matches!(plain, Err(RepositoryError::Conflict(_))));
        assert!(matches!(of_exit, Err(RepositoryError::Conflict(_))));
        assert_eq!(balance(&pool, &diesel, None).await, (90, 45));
        assert_eq!(count(&pool, "inventory.movements").await, 2);

        repository
            .register_reversal(&reversals, None, &records, &read(2))
            .await
            .unwrap();
        assert_eq!(balance(&pool, &diesel, None).await, (100, 50));
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_month_refuses_an_undo_before_its_accounts_are_held(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let account = Uuid::now_v7();
        let months = Arc::new(FakeClosedMonths::default());
        let repository = PgMovementRepository::new(pool.clone(), months.clone())
            .with_undo_guard(Arc::new(FakeUndoCheck::default().with_account(account, 2)))
            .with_covered_tickets(Arc::new(FakeCoveredTickets::default()));
        register(&repository, &entry_of(&diesel, None, 100, 50)).await;
        let exit = settled(&repository, &exit_of(&diesel, 10)).await;
        let reversals = [Movement::reversal(&exit, exit.occurred_at()).unwrap()];
        for (company_id, month) in reversals[0].periods() {
            months.close(company_id, month);
        }
        let changed = UndoAccounts::from([(account, 1)]);

        let plain = repository
            .register_reversal(&reversals, None, &records, &changed)
            .await
            .unwrap();
        let of_exit = repository
            .register_exit_reversal(
                diesel.company_id(),
                exit.id(),
                &reversals,
                &records,
                &changed,
            )
            .await
            .unwrap();

        assert!(matches!(plain, Registration::PeriodClosed(_)));
        assert!(matches!(
            of_exit,
            ExitReversal::Answered(Registration::PeriodClosed(_))
        ));
        assert_eq!(count(&pool, "inventory.movements").await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_company_own_manual_exits_not_reversed_are_listed_nearest_first(pool: PgPool) {
        migrate(&pool).await;
        let diesel = diesel(Uuid::now_v7());
        stored(&pool, &[&diesel]).await;
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let joao = Uuid::now_v7();
        register(&repository, &entry_of(&diesel, None, 100, 0)).await;
        register(&repository, &entry_of(&diesel, Some(joao), 100, 0)).await;
        let first = settled(&repository, &exit_of(&diesel, 10)).await;
        let second = settled(&repository, &exit_of(&diesel, 20)).await;
        let reversed = settled(&repository, &exit_of(&diesel, 5)).await;
        register(
            &repository,
            &Movement::reversal(&reversed, shared_kernel::now()).unwrap(),
        )
        .await;
        let of_joao = movement(
            MovementKind::Exit,
            MovementOrigin::Manual,
            vec![line(&diesel, Some(joao), -30, LineCost::Average)],
        );
        register(&repository, &of_joao).await;
        let of_a_ticket = movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            vec![line(&diesel, None, -7, LineCost::Average)],
        );
        register(&repository, &of_a_ticket).await;
        for (exit, hours) in [(&first, 5), (&second, 1)] {
            sqlx::query(
                "UPDATE inventory.movements SET occurred_at = now() - make_interval(hours => $2)
                 WHERE id = $1",
            )
            .bind(exit.id())
            .bind(hours)
            .execute(&pool)
            .await
            .unwrap();
        }
        let found = async |company_id: Uuid| -> Vec<(Uuid, i64)> {
            crate::find_manual_exits(&pool, company_id, diesel.id(), shared_kernel::now(), 10)
                .await
                .unwrap()
                .into_iter()
                .map(|exit| (exit.id, exit.quantity))
                .collect()
        };

        assert_eq!(
            found(diesel.company_id()).await,
            [(second.id(), 20), (first.id(), 10)]
        );
        assert!(found(Uuid::now_v7()).await.is_empty());

        let ids = [first.id(), reversed.id(), of_joao.id(), of_a_ticket.id()];
        let by_id = crate::find_manual_exits_by_ids(&pool, diesel.company_id(), &ids)
            .await
            .unwrap();
        assert_eq!(by_id.len(), 1);
        assert_eq!((by_id[0].id, by_id[0].quantity), (first.id(), 10));
        assert!(
            crate::find_manual_exits_by_ids(&pool, Uuid::now_v7(), &ids)
                .await
                .unwrap()
                .is_empty()
        );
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
            PgMovementRepository::with_open_months(waiting_pool)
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
            PgMovementRepository::with_open_months(waiting_pool)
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
            &PgMovementRepository::with_open_months(pool.clone()),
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
            PgMovementRepository::with_open_months(waiting_pool)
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
            &PgMovementRepository::with_open_months(pool.clone()),
            &entry_of(&diesel, None, 10, 5),
        )
        .await;
        let removal = hold_removal(&pool, "inventory.harvests", harvest.id()).await;
        let used = used_exit(&diesel, harvest.id(), 4);
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move {
            PgMovementRepository::with_open_months(waiting_pool)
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
                    match PgMovementRepository::with_open_months(pool)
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
                    match PgMovementRepository::with_open_months(pool)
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &entry_of(&soybean, joao, 1_000, 0)).await;

        let registration = register(&repository, &partner_exit(&soybean, joao, 1_000)).await;

        assert!(
            matches!(registration, Registration::Registered(_, negatives) if negatives.is_empty())
        );
        assert_eq!(balance(&pool, &soybean, joao).await, (0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_companys_other_products_and_a_partners_loss_still_refuse(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let urea = crate::application::usecases::fixtures::urea(company_id);
        stored(&pool, &[&soybean, &urea]).await;
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let joao = Some(Uuid::now_v7());
        let joao_loss = movement(
            MovementKind::Loss,
            MovementOrigin::Manual,
            vec![line(&soybean, joao, -1, LineCost::Known(0))],
        );

        for refused in [partner_exit(&urea, None, 1), joao_loss] {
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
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
        let repository = std::sync::Arc::new(PgMovementRepository::with_open_months(pool.clone()));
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
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let joao = Some(Uuid::now_v7());
        settled(&repository, &partner_exit(&soybean, joao, i64::MAX)).await;

        let registration = register(&repository, &partner_exit(&soybean, joao, 2)).await;

        assert_eq!(registration, Registration::Overflow(0, 0));
        assert_eq!(balance(&pool, &soybean, joao).await, (-i64::MAX, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_keeps_an_unknown_product_and_valued_balances_from_going_negative(
        pool: PgPool,
    ) {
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

        assert!(insert(None, 0).execute(&pool).await.is_err());
        assert!(
            insert(Some(Uuid::now_v7()), 5)
                .execute(&pool)
                .await
                .is_err()
        );
        assert!(insert(Some(Uuid::now_v7()), 0).execute(&pool).await.is_ok());
    }

    const BEFORE_NEGATIVE_PARTNER_GRAIN: i64 = 20261027140000;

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
        migrator.undo(&pool, 20261104100000).await.unwrap();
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
}
