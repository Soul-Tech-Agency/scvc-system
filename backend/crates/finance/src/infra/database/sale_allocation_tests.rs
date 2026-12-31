use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, Caller, RepositoryError};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::allocations::{self, SALE_ALLOCATIONS};
use super::company_data_repository::PgCompanyDataRepository;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox, moment, sacks};
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::offset::{Offset, OffsetRecord};
use crate::enterprise::entities::sale::{Sale, SaleAllocations, SaleDraft};
use crate::enterprise::value_objects::allocation::{AllocationChange, AllocationLine};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

const UP: &str = include_str!("../../../migrations/20261201100000_add_sale_allocations.up.sql");
const DOWN: &str = include_str!("../../../migrations/20261201100000_add_sale_allocations.down.sql");
const ROUNDS: usize = 8;

struct Pg {
    pool: PgPool,
    kit: Kit,
    owner: Actor,
    repositories: Repositories,
}

#[derive(Debug, PartialEq, Eq, sqlx::FromRow)]
struct Row {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    quantity: i64,
    position: i16,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
    ended_by: Option<Uuid>,
    end_reason: Option<String>,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self::joined(pool)
    }

    fn joined(pool: &PgPool) -> Self {
        let kit = Kit::new();
        Self {
            pool: pool.clone(),
            owner: kit.owner(),
            kit,
            repositories: pg_repositories(pool),
        }
    }

    fn changes(&self, id: Uuid) -> Changes {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "sale",
            id,
        ))
    }

    async fn save(&self, changes: Changes) {
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
    }

    async fn contract_of(&self, company_id: Uuid, pricing: Pricing) -> Contract {
        let contract = Contract::new(
            company_id,
            ContractTerms {
                kind: ContractKind::Sale,
                partner_id: self.kit.buyer,
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
                quantity: Some(sacks(1_000)),
                agreed_value: None,
                pricing,
                premium: None,
                payment_modality: match pricing {
                    Pricing::ToBeFixed => PaymentModality::OnFixation,
                    Pricing::Fixed(_) | Pricing::BoardPrice => PaymentModality::OnDelivery,
                },
                payment_term_days: matches!(pricing, Pricing::ToBeFixed).then_some(0),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        let mut changes = self.changes(contract.id());
        changes.contracts.push(Stored::New(contract.clone()));
        self.save(changes).await;
        self.find_contract(company_id, contract.id()).await
    }

    async fn contract(&self) -> Contract {
        self.contract_of(self.kit.company_id, Pricing::ToBeFixed)
            .await
    }

    async fn find_contract(&self, company_id: Uuid, id: Uuid) -> Contract {
        self.repositories
            .contracts
            .find(company_id, id)
            .await
            .unwrap()
            .unwrap()
    }

    fn draft(&self, buyer_id: Option<Uuid>) -> Sale {
        Sale::new(SaleDraft {
            company_id: self.kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id,
            product_id: self.kit.soybean.id,
            quantity: sacks(100),
            occurred_at: moment("2026-03-20T15:00:00Z"),
            harvest_id: Some(self.kit.harvest.id),
        })
        .unwrap()
    }

    async fn sale(&self, buyer_id: Option<Uuid>) -> Sale {
        let sale = self.draft(buyer_id);
        let mut changes = self.changes(sale.id());
        changes.sales.push(Stored::New(sale.clone()));
        self.save(changes).await;
        sale
    }

    async fn find_sale(&self, id: Uuid) -> Sale {
        self.repositories
            .sales
            .find(self.kit.company_id, id)
            .await
            .unwrap()
            .unwrap()
    }

    async fn update(&self, sale: &Sale, price: Option<i64>, contract: Option<&Contract>) {
        UpdateSaleUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.owner,
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: price,
                    contract_id: contract.map(Contract::id),
                    due_on: None,
                    version: Some(self.find_sale(sale.id()).await.version()),
                    confirm_end_allocations: Some(true),
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap();
    }

    async fn rows(&self, sale_id: Uuid) -> Vec<Row> {
        sqlx::query_as(
            "SELECT id, company_id, contract_id, quantity, position, created_at, created_by,
                    ended_by, end_reason
             FROM finance.sale_allocations WHERE sale_id = $1
             ORDER BY ended_at IS NULL, created_at, id",
        )
        .bind(sale_id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn item_allocations(&self, sale_id: Uuid) -> Vec<Option<Uuid>> {
        sqlx::query_scalar(
            "SELECT allocation_id FROM finance.sale_items WHERE sale_id = $1 ORDER BY line",
        )
        .bind(sale_id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn insert_raw_sale(&self, quantity: i64, contract_id: Option<Uuid>) -> Uuid {
        insert_sale(
            &self.pool,
            self.kit.company_id,
            quantity,
            contract_id,
            "pending",
        )
        .await
    }
}

async fn insert_sale(
    pool: &PgPool,
    company_id: Uuid,
    quantity: i64,
    contract_id: Option<Uuid>,
    status: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.sales
           (id, company_id, movement_id, movement_kind, product_id, quantity, sold_on,
            occurred_at, contract_id, status, created_at)
         VALUES ($1, $2, $3, 'exit', $4, $5, '2026-03-20', now(), $6, $7,
                 now() - interval '3 days')",
    )
    .bind(id)
    .bind(company_id)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(quantity)
    .bind(contract_id)
    .bind(status)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn insert_item(pool: &PgPool, sale_id: Uuid, line: i16, quantity: i64, price: Option<i64>) {
    sqlx::query(
        "INSERT INTO finance.sale_items (sale_id, line, quantity, price_per_sack, value)
         VALUES ($1, $2, $3, $4, $4 * $3 / 60000)",
    )
    .bind(sale_id)
    .bind(line)
    .bind(quantity)
    .bind(price)
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_allocation(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    sale_id: Uuid,
    contract_id: Uuid,
    quantity: i64,
    position: i16,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.sale_allocations
           (id, company_id, sale_id, contract_id, quantity, position, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(sale_id)
    .bind(contract_id)
    .bind(quantity)
    .bind(position)
    .execute(&mut *conn)
    .await?;
    Ok(id)
}

fn constraint(error: &sqlx::Error) -> Option<&str> {
    error
        .as_database_error()
        .and_then(|error| error.constraint())
}

#[sqlx::test(migrations = false)]
async fn pricing_a_sale_by_a_contract_writes_its_whole_allocation_and_its_items_point_to_it(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let sale = pg.sale(Some(pg.kit.buyer)).await;

    pg.update(&sale, None, Some(&contract)).await;

    let rows = pg.rows(sale.id()).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].company_id, pg.kit.company_id);
    assert_eq!(rows[0].contract_id, contract.id());
    assert_eq!(rows[0].quantity, sacks(100));
    assert_eq!(rows[0].position, 1);
    assert_eq!(rows[0].created_by, pg.owner.user_id());
    assert_eq!(rows[0].end_reason, None);
    assert_eq!(pg.item_allocations(sale.id()).await, vec![Some(rows[0].id)]);
    let loaded = pg.find_sale(sale.id()).await;
    assert_eq!(loaded.contract_id(), Some(contract.id()));
    assert_eq!(loaded.whole_allocation_id(), Some(rows[0].id));
    assert_eq!(
        loaded.allocations().active()[0].created_by(),
        pg.owner.user_id()
    );
}

#[sqlx::test(migrations = false)]
async fn changing_or_clearing_the_contract_ends_the_old_allocation_as_replaced(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract().await;
    let second = pg.contract().await;
    let sale = pg.sale(Some(pg.kit.buyer)).await;
    pg.update(&sale, None, Some(&first)).await;

    pg.update(&sale, None, Some(&second)).await;

    let rows = pg.rows(sale.id()).await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].contract_id, first.id());
    assert_eq!(rows[0].end_reason.as_deref(), Some("replaced"));
    assert_eq!(rows[0].ended_by, pg.owner.user_id());
    assert_eq!(rows[1].contract_id, second.id());
    assert_eq!(rows[1].end_reason, None);
    assert_eq!(pg.item_allocations(sale.id()).await, vec![Some(rows[1].id)]);

    pg.update(&sale, Some(6_500), None).await;

    let rows = pg.rows(sale.id()).await;
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row.end_reason.as_deref() == Some("replaced"))
    );
    assert_eq!(pg.item_allocations(sale.id()).await, vec![None]);
    let loaded = pg.find_sale(sale.id()).await;
    assert_eq!(loaded.contract_id(), None);
    assert!(loaded.allocations().active().is_empty());
}

#[sqlx::test(migrations = false)]
async fn repricing_on_the_same_contract_keeps_the_allocation_id(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let mut sale = pg.draft(None);
    sale.price_by_fixed_contract(contract.id(), 12_000, None)
        .unwrap();
    let mut changes = pg.changes(sale.id());
    changes.sales.push(Stored::New(sale.clone()));
    pg.save(changes).await;
    let before = pg.rows(sale.id()).await;

    let mut again = pg.find_sale(sale.id()).await;
    again.allocate_to_be_fixed(contract.id(), None).unwrap();
    let mut changes = pg.changes(sale.id());
    changes.sales.push(Stored::Changed(again));
    pg.save(changes).await;

    assert_eq!(pg.rows(sale.id()).await, before);
    assert_eq!(
        pg.item_allocations(sale.id()).await,
        vec![Some(before[0].id)]
    );
}

#[sqlx::test(migrations = false)]
async fn a_fixation_split_keeps_every_item_on_the_allocation(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract_of(pg.kit.company_id, Pricing::ToBeFixed).await;
    let fixation = Fixation::new(
        pg.kit.company_id,
        contract.id(),
        sacks(40),
        13_000,
        date("2026-03-10"),
    )
    .unwrap();
    let mut sale = pg.draft(None);
    sale.allocate_to_be_fixed(contract.id(), None).unwrap();
    sale.take_from_fixation(fixation.id(), 13_000, sacks(40))
        .unwrap();
    let mut changes = pg.changes(fixation.id());
    changes.fixations.push(fixation);
    pg.save(changes).await;
    let mut changes = pg.changes(sale.id());
    changes.sales.push(Stored::New(sale.clone()));
    pg.save(changes).await;

    let rows = pg.rows(sale.id()).await;
    let items = pg.item_allocations(sale.id()).await;
    assert_eq!(items, vec![Some(rows[0].id), Some(rows[0].id)]);
}

#[sqlx::test(migrations = false)]
async fn an_allocation_never_joins_a_sale_and_a_contract_of_different_companies(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other_company = Uuid::now_v7();
    let foreign = pg.contract_of(other_company, Pricing::Fixed(12_000)).await;
    let sale_id = pg.insert_raw_sale(sacks(100), None).await;
    let mut conn = pool.acquire().await.unwrap();

    let refused = insert_allocation(&mut conn, pg.kit.company_id, sale_id, foreign.id(), 1, 1)
        .await
        .unwrap_err();
    assert_eq!(constraint(&refused), Some("sale_allocations_contract_fkey"));
    let refused = insert_allocation(&mut conn, other_company, sale_id, foreign.id(), 1, 1)
        .await
        .unwrap_err();
    assert_eq!(constraint(&refused), Some("sale_allocations_sale_fkey"));

    let mut sale = pg.draft(None);
    sale.price_by_fixed_contract(foreign.id(), 12_000, None)
        .unwrap();
    let mut changes = pg.changes(sale.id());
    changes.sales.push(Stored::New(sale));
    let refused = pg.repositories.unit_of_work.commit(changes).await;
    assert!(
        matches!(&refused, Err(RepositoryError::Conflict(name)) if name == "sale_allocations_contract_fkey"),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn an_item_or_an_offset_never_points_at_another_sales_allocation(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let first = pg.insert_raw_sale(sacks(100), Some(contract.id())).await;
    let second = pg.insert_raw_sale(sacks(100), None).await;
    let mut conn = pool.acquire().await.unwrap();
    let allocation = insert_allocation(&mut conn, pg.kit.company_id, first, contract.id(), 1, 1)
        .await
        .unwrap();

    let refused = sqlx::query(
        "INSERT INTO finance.sale_items (sale_id, line, quantity, allocation_id)
         VALUES ($1, 1, 1, $2)",
    )
    .bind(second)
    .bind(allocation)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(constraint(&refused), Some("sale_items_allocation_fkey"));
    let refused = sqlx::query(
        "INSERT INTO finance.offsets
           (id, company_id, contract_id, sale_id, amount, settled_on, created_at, allocation_id)
         VALUES ($1, $2, $3, $4, 1, '2026-03-20', now(), $5)",
    )
    .bind(Uuid::now_v7())
    .bind(pg.kit.company_id)
    .bind(contract.id())
    .bind(second)
    .bind(allocation)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(constraint(&refused), Some("offsets_allocation_fkey"));
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_active_allocations_above_the_sale_quantity_at_commit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract().await;
    let second = pg.contract().await;
    let third = pg.contract().await;
    let sale_id = pg.insert_raw_sale(100, None).await;
    let company = pg.kit.company_id;

    let mut tx = pool.begin().await.unwrap();
    insert_allocation(&mut tx, company, sale_id, first.id(), 60, 1)
        .await
        .unwrap();
    insert_allocation(&mut tx, company, sale_id, second.id(), 50, 2)
        .await
        .unwrap();
    let refused = tx.commit().await.unwrap_err();
    assert_eq!(constraint(&refused), Some("sale_allocations_within_sale"));
    assert!(pg.rows(sale_id).await.is_empty());

    let mut tx = pool.begin().await.unwrap();
    let kept = insert_allocation(&mut tx, company, sale_id, first.id(), 60, 1)
        .await
        .unwrap();
    let ended = insert_allocation(&mut tx, company, sale_id, second.id(), 40, 2)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE finance.sale_allocations SET ended_at = now(), end_reason = 'replaced'
         WHERE id = $1",
    )
    .bind(ended)
    .execute(&mut *tx)
    .await
    .unwrap();
    insert_allocation(&mut tx, company, sale_id, third.id(), 40, 2)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.sale_allocations SET quantity = 61 WHERE id = $1")
        .bind(kept)
        .execute(&mut *tx)
        .await
        .unwrap();
    let refused = tx.commit().await.unwrap_err();
    assert_eq!(constraint(&refused), Some("sale_allocations_within_sale"));
}

#[sqlx::test(migrations = false)]
async fn the_shared_writer_swaps_positions_keeps_unchanged_ids_and_ends_changed_shares(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract().await;
    let second = pg.contract().await;
    let company = pg.kit.company_id;
    let sale_id = pg.insert_raw_sale(30, None).await;
    let line = |contract: &Contract, quantity| AllocationLine {
        target_id: contract.id(),
        quantity,
    };
    let write = |shares: SaleAllocations| {
        let pool = pool.clone();
        async move {
            let mut tx = pool.begin().await.unwrap();
            allocations::write(&mut tx, &SALE_ALLOCATIONS, company, sale_id, &shares)
                .await
                .unwrap();
            tx.commit().await.unwrap();
        }
    };
    let load = || {
        let pool = pool.clone();
        async move {
            let mut conn = pool.acquire().await.unwrap();
            let mut loaded = allocations::load(&mut conn, &SALE_ALLOCATIONS, company, &[sale_id])
                .await
                .unwrap();
            SaleAllocations::restore(loaded.remove(&sale_id).unwrap_or_default(), 30).unwrap()
        }
    };
    let mut shares = SaleAllocations::empty();
    shares
        .replace(
            &[line(&first, 10), line(&second, 20)],
            30,
            AllocationChange::replaced(None),
        )
        .unwrap();
    write(shares).await;

    let mut swapped = load().await;
    let ids: Vec<Uuid> = swapped.active().iter().map(|share| share.id()).collect();
    swapped
        .replace(
            &[line(&second, 20), line(&first, 10)],
            30,
            AllocationChange::replaced(None),
        )
        .unwrap();
    write(swapped).await;

    let reloaded = load().await;
    let order: Vec<(Uuid, i16)> = reloaded
        .active()
        .iter()
        .map(|share| (share.id(), share.position()))
        .collect();
    assert_eq!(order, vec![(ids[1], 1), (ids[0], 2)]);

    let mut changed = reloaded;
    let user = Some(Uuid::now_v7());
    changed
        .replace(
            &[line(&second, 20), line(&first, 5)],
            30,
            AllocationChange::replaced(user),
        )
        .unwrap();
    write(changed).await;

    let rows = pg.rows(sale_id).await;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].id, ids[0]);
    assert_eq!(rows[0].end_reason.as_deref(), Some("replaced"));
    assert_eq!(rows[0].ended_by, user);
    let active: Vec<(Uuid, i64, i16)> = load()
        .await
        .active()
        .iter()
        .map(|share| (share.target_id(), share.quantity(), share.position()))
        .collect();
    assert_eq!(active, vec![(second.id(), 20, 1), (first.id(), 5, 2)]);
}

#[sqlx::test(migrations = false)]
async fn a_stale_writer_ending_a_share_already_ended_conflicts(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let company = pg.kit.company_id;
    let sale_id = pg.insert_raw_sale(30, None).await;
    let mut conn = pool.acquire().await.unwrap();
    let id = insert_allocation(&mut conn, company, sale_id, contract.id(), 30, 1)
        .await
        .unwrap();
    let mut loaded = allocations::load(&mut conn, &SALE_ALLOCATIONS, company, &[sale_id])
        .await
        .unwrap();
    let mut shares = SaleAllocations::restore(loaded.remove(&sale_id).unwrap(), 30).unwrap();
    shares
        .replace(&[], 30, AllocationChange::replaced(None))
        .unwrap();
    sqlx::query(
        "UPDATE finance.sale_allocations SET ended_at = now(), end_reason = 'replaced'
         WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *conn)
    .await
    .unwrap();

    let refused = allocations::write(&mut conn, &SALE_ALLOCATIONS, company, sale_id, &shares).await;

    assert!(
        matches!(&refused, Err(RepositoryError::Conflict(name)) if name == "finance.sale_allocations"),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn commits_touching_the_same_contracts_in_crossed_orders_never_deadlock(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract().await;
    let second = pg.contract().await;

    for _ in 0..ROUNDS {
        let a = pg.find_contract(pg.kit.company_id, first.id()).await;
        let b = pg.find_contract(pg.kit.company_id, second.id()).await;
        let mut one = pg.changes(a.id());
        one.touched_contracts = vec![a.clone(), b.clone()];
        let mut other = pg.changes(b.id());
        other.touched_contracts = vec![b, a];

        let (left, right) = tokio::join!(
            pg.repositories.unit_of_work.commit(one),
            pg.repositories.unit_of_work.commit(other)
        );

        let results = [left, right];
        assert_eq!(
            results
                .iter()
                .filter(|result| matches!(result, Ok(true)))
                .count(),
            1,
            "{results:?}"
        );
        assert!(
            results.iter().all(|result| match result {
                Err(RepositoryError::Conflict(name)) => name == "finance.contracts",
                other => matches!(other, Ok(true)),
            }),
            "{results:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_contract_touched_twice_is_touched_once_and_two_versions_of_it_conflict(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let read = pg.contract().await;
    let mut twice = pg.changes(read.id());
    twice.touched_contracts = vec![read.clone(), read.clone()];

    pg.save(twice).await;

    let current = pg.find_contract(pg.kit.company_id, read.id()).await;
    assert_eq!(current.version(), read.version() + 1);
    let mut mixed = pg.changes(read.id());
    mixed.touched_contracts = vec![current.clone(), read];
    let refused = pg.repositories.unit_of_work.commit(mixed).await;
    assert!(
        matches!(&refused, Err(RepositoryError::Conflict(name)) if name == "finance.contracts"),
        "{refused:?}"
    );
    assert_eq!(
        pg.find_contract(pg.kit.company_id, current.id())
            .await
            .version(),
        current.version()
    );
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_its_allocations(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let sale = pg.sale(Some(pg.kit.buyer)).await;
    pg.update(&sale, None, Some(&contract)).await;
    let other = Pg::joined(&pool);
    let kept_contract = other.contract().await;
    let kept_sale = other.sale(Some(other.kit.buyer)).await;
    other.update(&kept_sale, None, Some(&kept_contract)).await;

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        pg.repositories.unit_of_work.clone(),
        pg.kit.storage.clone(),
    )
    .handle(
        &pg.kit.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    assert!(pg.rows(sale.id()).await.is_empty());
    assert_eq!(other.rows(kept_sale.id()).await.len(), 1);
}

async fn down(pool: &PgPool) {
    super::testing::revert_latest(pool).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(AssertSqlSafe(DOWN))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

async fn up(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(AssertSqlSafe(UP)).execute(&mut *tx).await?;
    tx.commit().await?;
    super::testing::reapply_latest(pool).await;
    Ok(())
}

const DELIVERED_BY_SALES: &str = "SELECT s.contract_id, SUM(i.quantity)::bigint,
        COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0)::bigint,
        COALESCE(SUM(i.quantity::numeric * i.price_per_sack)
          FILTER (WHERE i.price_per_sack IS NOT NULL), 0)::text,
        COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0)::bigint
     FROM finance.sales s JOIN finance.sale_items i ON i.sale_id = s.id
     WHERE s.company_id = $1 AND s.contract_id IS NOT NULL AND s.status <> 'canceled'
     GROUP BY s.contract_id ORDER BY s.contract_id";
const DELIVERED_BY_ALLOCATIONS: &str = "SELECT a.contract_id, SUM(i.quantity)::bigint,
        COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0)::bigint,
        COALESCE(SUM(i.quantity::numeric * i.price_per_sack)
          FILTER (WHERE i.price_per_sack IS NOT NULL), 0)::text,
        COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0)::bigint
     FROM finance.sale_allocations a
     JOIN finance.sale_items i ON i.allocation_id = a.id
     JOIN finance.sales s ON s.id = a.sale_id
     WHERE a.company_id = $1 AND a.ended_at IS NULL AND s.status <> 'canceled'
     GROUP BY a.contract_id ORDER BY a.contract_id";

type Delivered = (Uuid, i64, i64, String, i64);
type BackfilledRow = (Uuid, Uuid, Uuid, i64, i16, bool, bool, bool);

async fn delivered(pool: &PgPool, sql: &'static str, company_id: Uuid) -> Vec<Delivered> {
    sqlx::query_as(sql)
        .bind(company_id)
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_backfill_gives_each_contract_sale_one_whole_allocation_with_the_same_sums(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract().await;
    let second = pg.contract().await;
    let company = pg.kit.company_id;
    down(&pool).await;
    let largest = 9_000_000_000_000_000;
    let pending = insert_sale(&pool, company, sacks(100), Some(first.id()), "pending").await;
    insert_item(&pool, pending, 1, sacks(60), Some(13_000)).await;
    insert_item(&pool, pending, 2, sacks(40), None).await;
    let canceled = insert_sale(&pool, company, sacks(10), Some(first.id()), "canceled").await;
    insert_item(&pool, canceled, 1, sacks(10), Some(12_000)).await;
    let reverted = insert_sale(&pool, company, sacks(30), Some(second.id()), "reverted").await;
    insert_item(&pool, reverted, 1, sacks(30), Some(12_500)).await;
    let big = insert_sale(&pool, company, largest, Some(second.id()), "priced").await;
    insert_item(&pool, big, 1, largest, None).await;
    let typed = insert_sale(&pool, company, sacks(5), None, "priced").await;
    insert_item(&pool, typed, 1, sacks(5), Some(11_000)).await;
    let offset = |contract_id: Uuid, sale_id: Uuid| {
        let pool = pool.clone();
        async move {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.offsets
                   (id, company_id, contract_id, sale_id, amount, settled_on, created_at)
                 VALUES ($1, $2, $3, $4, 100, '2026-03-20', now())",
            )
            .bind(id)
            .bind(company)
            .bind(contract_id)
            .bind(sale_id)
            .execute(&pool)
            .await
            .unwrap();
            id
        }
    };
    let matching = offset(second.id(), reverted).await;
    let elsewhere = offset(first.id(), reverted).await;
    let by_sales = delivered(&pool, DELIVERED_BY_SALES, company).await;

    up(&pool).await.unwrap();

    let rows: Vec<BackfilledRow> = sqlx::query_as(
        "SELECT a.sale_id, a.company_id, a.contract_id, a.quantity, a.position,
                a.created_at = s.created_at, a.created_by IS NULL, a.ended_at IS NULL
         FROM finance.sale_allocations a JOIN finance.sales s ON s.id = a.sale_id
         ORDER BY a.sale_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut expected = vec![
        (
            pending,
            company,
            first.id(),
            sacks(100),
            1,
            true,
            true,
            true,
        ),
        (
            canceled,
            company,
            first.id(),
            sacks(10),
            1,
            true,
            true,
            true,
        ),
        (
            reverted,
            company,
            second.id(),
            sacks(30),
            1,
            true,
            true,
            true,
        ),
        (big, company, second.id(), largest, 1, true, true, true),
    ];
    expected.sort();
    assert_eq!(rows, expected);
    assert!(!rows.iter().any(|row| row.0 == typed));
    let unlinked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.sale_items i
         LEFT JOIN finance.sale_allocations a ON a.id = i.allocation_id
         WHERE (i.sale_id = $1 AND i.allocation_id IS NOT NULL)
            OR (i.sale_id <> $1 AND a.sale_id IS DISTINCT FROM i.sale_id)",
    )
    .bind(typed)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unlinked, 0);
    let offsets: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT o.id, a.contract_id FROM finance.offsets o
         LEFT JOIN finance.sale_allocations a ON a.id = o.allocation_id
         ORDER BY o.id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        offsets,
        vec![(matching, Some(second.id())), (elsewhere, None)]
    );
    assert_eq!(
        delivered(&pool, DELIVERED_BY_ALLOCATIONS, company).await,
        by_sales
    );
    assert_eq!(
        delivered(&pool, DELIVERED_BY_SALES, company).await,
        by_sales
    );
    let loaded = pg.find_sale(pending).await;
    assert!(loaded.whole_allocation_id().is_some());
}

#[sqlx::test(migrations = false)]
async fn the_backfill_refuses_a_sale_whose_contract_is_of_another_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let foreign = pg.contract_of(Uuid::now_v7(), Pricing::Fixed(12_000)).await;
    down(&pool).await;
    insert_sale(
        &pool,
        pg.kit.company_id,
        sacks(10),
        Some(foreign.id()),
        "pending",
    )
    .await;

    let refused = up(&pool).await.unwrap_err().to_string();

    assert!(refused.contains("contract of another company"), "{refused}");
    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('finance.sale_allocations')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(table, None);
}

#[sqlx::test(migrations = false)]
async fn the_down_file_refuses_while_an_allocation_was_ended_or_split(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract().await;
    let second = pg.contract().await;
    let sale = pg.sale(Some(pg.kit.buyer)).await;
    pg.update(&sale, None, Some(&first)).await;
    pg.update(&sale, None, Some(&second)).await;
    super::testing::revert_latest(&pool).await;

    let mut tx = pool.begin().await.unwrap();
    let refused = sqlx::raw_sql(AssertSqlSafe(DOWN))
        .execute(&mut *tx)
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("ended allocations"), "{refused}");
    drop(tx);

    let split = pg.insert_raw_sale(100, None).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM finance.sale_items WHERE sale_id = $1")
        .bind(sale.id())
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("DELETE FROM finance.sale_allocations WHERE sale_id = $1")
        .bind(sale.id())
        .execute(&mut *tx)
        .await
        .unwrap();
    insert_allocation(&mut tx, pg.kit.company_id, split, first.id(), 40, 1)
        .await
        .unwrap();
    let refused = sqlx::raw_sql(AssertSqlSafe(DOWN))
        .execute(&mut *tx)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("sales.contract_id does not hold"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_the_sales(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let sale = pg.sale(Some(pg.kit.buyer)).await;
    pg.update(&sale, None, Some(&contract)).await;

    down(&pool).await;
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
         WHERE conname IN ('sales_id_company_key', 'contracts_id_company_key')",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(names.is_empty(), "{names:?}");
    let guard: Option<String> = sqlx::query_scalar(
        "SELECT to_regprocedure('finance.check_allocations_within_source()')::text",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(guard, None);

    up(&pool).await.unwrap();

    let rows = pg.rows(sale.id()).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].contract_id, contract.id());
    assert_eq!(pg.item_allocations(sale.id()).await, vec![Some(rows[0].id)]);
    assert_eq!(
        pg.find_sale(sale.id()).await.contract_id(),
        Some(contract.id())
    );
}

#[sqlx::test(migrations = false)]
async fn a_canceled_sale_keeps_its_allocation_active(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let sale = pg.sale(Some(pg.kit.buyer)).await;
    pg.update(&sale, None, Some(&contract)).await;
    let before = pg.rows(sale.id()).await;

    CancelSaleUseCase::new(pg.repositories.clone())
        .handle(&pg.owner, CancelSaleRequest { id: sale.id() })
        .await
        .unwrap();

    assert_eq!(pg.rows(sale.id()).await, before);
    assert_eq!(before[0].end_reason, None);
    let loaded = pg.find_sale(sale.id()).await;
    assert_eq!(loaded.contract_id(), Some(contract.id()));
    assert_eq!(loaded.whole_allocation_id(), Some(before[0].id));
}

#[sqlx::test(migrations = false)]
async fn a_new_offset_points_at_the_active_allocation_of_its_contract_only(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let other = pg.contract().await;
    let mut sale = pg.draft(Some(pg.kit.buyer));
    sale.price_by_fixed_contract(contract.id(), 12_000, None)
        .unwrap();
    let offset = |contract_id: Uuid| {
        Offset::restore(OffsetRecord {
            id: Uuid::now_v7(),
            company_id: pg.kit.company_id,
            purpose: OffsetPurpose::Barter,
            contract_id: Some(contract_id),
            sale_id: Some(sale.id()),
            amount: 100,
            settled_on: date("2026-03-20"),
            created_at: moment("2026-03-20T15:00:00Z"),
            deleted_at: None,
            reason: None,
            created_by: None,
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: None,
            purchase_id: None,
        })
        .unwrap()
    };
    let matching = offset(contract.id());
    let elsewhere = offset(other.id());
    let mut changes = pg.changes(sale.id());
    changes.sales.push(Stored::New(sale.clone()));
    changes.offsets.push(Stored::New(matching.clone()));
    changes.offsets.push(Stored::New(elsewhere.clone()));

    pg.save(changes).await;

    let allocation = pg.rows(sale.id()).await[0].id;
    let mut linked: Vec<(Uuid, Option<Uuid>)> =
        sqlx::query_as("SELECT id, allocation_id FROM finance.offsets WHERE sale_id = $1")
            .bind(sale.id())
            .fetch_all(&pool)
            .await
            .unwrap();
    linked.sort();
    let mut expected = vec![(matching.id(), Some(allocation)), (elsewhere.id(), None)];
    expected.sort();
    assert_eq!(linked, expected);
}

#[sqlx::test(migrations = false)]
async fn the_guard_is_a_deferred_constraint_trigger_with_a_fixed_search_path_and_no_definer(
    pool: PgPool,
) {
    Pg::new(&pool).await;

    let function: (bool, Option<Vec<String>>) = sqlx::query_as(
        "SELECT prosecdef, proconfig::text[] FROM pg_proc
         WHERE oid = to_regprocedure('finance.check_allocations_within_source()')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        function,
        (
            false,
            Some(vec!["search_path=pg_catalog, finance".to_string()])
        )
    );
    let trigger: (bool, bool, bool) = sqlx::query_as(
        "SELECT tgconstraint <> 0, tgdeferrable, tginitdeferred FROM pg_trigger
         WHERE tgrelid = 'finance.sale_allocations'::regclass
           AND tgname = 'sale_allocations_within_sale'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(trigger, (true, true, true));
}

#[sqlx::test(migrations = false)]
async fn the_up_reuses_existing_company_keys_and_the_down_keeps_one_another_table_needs(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract().await;
    let sale = pg.sale(Some(pg.kit.buyer)).await;
    pg.update(&sale, None, Some(&contract)).await;
    down(&pool).await;
    sqlx::raw_sql(
        "ALTER TABLE finance.sales ADD CONSTRAINT sales_id_company_key UNIQUE (id, company_id);
         ALTER TABLE finance.contracts
           ADD CONSTRAINT contracts_id_company_key UNIQUE (id, company_id);
         CREATE TABLE finance.qa_contract_users (
           contract_id UUID NOT NULL, company_id UUID NOT NULL,
           FOREIGN KEY (contract_id, company_id) REFERENCES finance.contracts (id, company_id));",
    )
    .execute(&pool)
    .await
    .unwrap();

    up(&pool).await.unwrap();
    down(&pool).await;

    let names: Vec<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
         WHERE conname IN ('sales_id_company_key', 'contracts_id_company_key')",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(names, vec!["contracts_id_company_key".to_string()]);

    sqlx::raw_sql(
        "ALTER TABLE finance.sales ADD CONSTRAINT sales_id_company_key UNIQUE (company_id, id);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let refused = up(&pool).await.unwrap_err().to_string();
    assert!(refused.contains("another definition"), "{refused}");
}
