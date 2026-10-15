use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::movement_repository::{
    MovementFilter, MovementRepository, RecordMovements, Registration, UsedItem,
};
use crate::enterprise::entities::movement::{Movement, MovementLine, MovementRecord};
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
) -> Result<Option<i64>, RepositoryError> {
    Ok(sqlx::query_scalar(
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
         RETURNING c.cost",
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
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO inventory.stock_balances AS b
           (company_id, product_id, owner_id, harvest_id, quantity, value)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (company_id, product_id, owner_id, harvest_id) DO UPDATE
         SET quantity = b.quantity + EXCLUDED.quantity, value = b.value + EXCLUDED.value",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(quantity)
    .bind(value)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn add_value(conn: &mut PgConnection, key: Key, value: i64) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE inventory.stock_balances SET value = value + $5
         WHERE company_id = $1 AND product_id = $2
           AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4",
    )
    .bind(key.0)
    .bind(key.1)
    .bind(key.2)
    .bind(key.3)
    .bind(value)
    .execute(&mut *conn)
    .await?;
    Ok(())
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

    sqlx::query(
        "INSERT INTO inventory.movements
           (id, company_id, kind, origin, origin_id, transfer_purpose, reason, counterparty_id,
            used_in_harvest_id, occurred_at, created_at)
         SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::uuid[],
                              $6::text[], $7::text[], $8::uuid[], $9::uuid[], $10::timestamptz[],
                              $11::timestamptz[])",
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

async fn apply_lines(
    conn: &mut PgConnection,
    movements: &[Movement],
) -> Result<Option<Vec<Vec<i64>>>, RepositoryError> {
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
    for (key, index, number) in order {
        let line = &movements[index].lines()[number];
        if line.quantity() < 0 {
            let fixed = line.cost().known().map(|cost| -cost);
            let Some(taken) = decrease(conn, key, -line.quantity(), fixed).await? else {
                return Ok(None);
            };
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
            increase(conn, key, line.quantity(), added).await?;
            costs[index][number] = added;
        }
    }
    for (key, index, number) in from_origin {
        let cost = -costs[index][0];
        if cost != 0 {
            add_value(conn, key, cost).await?;
        }
        costs[index][number] = cost;
    }
    Ok(Some(costs))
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
            "SELECT l.product_id, (-sum(l.quantity))::bigint, (-sum(l.cost))::bigint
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

        insert_headers(&mut tx, movements).await?;
        let Some(costs) = apply_lines(&mut tx, movements).await? else {
            return Ok(Registration::InsufficientStock);
        };
        let settled = movements
            .iter()
            .zip(&costs)
            .map(|(movement, costs)| movement.clone().settle(costs).map_err(corrupt))
            .collect::<Result<Vec<_>, _>>()?;
        insert_lines(&mut tx, &settled).await?;

        let written = records(&settled);
        let envelopes: Vec<EventEnvelope> = written
            .actions
            .iter()
            .map(ActionPerformed::envelope)
            .chain(written.events)
            .collect();
        outbox::enqueue_events(&mut tx, &envelopes).await?;
        tx.commit().await?;
        Ok(Registration::Registered(settled))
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
    use crate::application::repositories::traits::movement_repository::MovementRecords;
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::repositories::traits::scope::{HarvestScope, OwnerScope};
    use crate::application::usecases::fixtures::{diesel, inbox, soybean};
    use crate::enterprise::entities::movement::MovementDraft;
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::period::Period;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn records(saved: &[Movement]) -> MovementRecords {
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
            occurred_at: Utc::now(),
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
            Registration::Registered(mut saved) => saved.remove(0),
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

        assert_eq!(registration, Registration::InsufficientStock);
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

        assert!(matches!(first, Registration::Registered(_)));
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
            &Movement::reversal(&expensive, Utc::now()).unwrap(),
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
                    &[Movement::reversal(&expensive, Utc::now()).unwrap()],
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
                    period: Period::new(Some(Utc::now() + Duration::minutes(1)), None).unwrap(),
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
        let harvest_id = Uuid::now_v7();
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
                occurred_at: Utc::now(),
                lines: vec![line(&diesel, None, -quantity, LineCost::Average)],
            })
            .unwrap()
        };
        settled(&repository, &used(1_200_000)).await;
        let reversed = settled(&repository, &used(100_000)).await;
        settled(
            &repository,
            &Movement::reversal(&reversed, Utc::now()).unwrap(),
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
                Registration::Registered(saved) => Some(&saved[0]),
                _ => None,
            })
            .collect();
        let refused = results
            .iter()
            .filter(|result| **result == Registration::InsufficientStock)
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
                Registration::Registered(saved) => saved[0].lines()[0].cost().known().unwrap(),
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
                .all(|result| matches!(result, Registration::Registered(_)))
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
                .all(|result| matches!(result, Registration::Registered(_)))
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
                let reversal = Movement::reversal(&entry, Utc::now()).unwrap();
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
                Ok(Registration::Registered(_)) => registered += 1,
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
            let reversal = Movement::reversal(&entry, Utc::now()).unwrap();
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
                .filter(|result| matches!(result, Registration::Registered(_)))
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
                Registration::Registered(_) => registered += 1,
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
        increase(&mut setup, key, quantity, value).await.unwrap();
        drop(setup);

        let mut first = pool.begin().await.unwrap();
        let taken_first = decrease(&mut first, key, moved, None).await.unwrap();
        let waiting_pool = pool.clone();
        let second = tokio::spawn(async move {
            let mut second = waiting_pool.begin().await.unwrap();
            let taken = decrease(&mut second, key, moved, None).await.unwrap();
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
}
