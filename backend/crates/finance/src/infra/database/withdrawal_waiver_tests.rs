use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Caller, RepositoryError};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::repositories as pg_repositories;
use super::testing::migrate;
use super::unit_of_work::WAIVER_REMAINING_CHANGED;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::commercial::title_of;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox, moment, sacks};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::service_contract::fixtures::request;
use crate::application::usecases::service_contract::register::RegisterServiceContractUseCase;
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::withdrawal::{WaiverBalance, Withdrawal, WithdrawalDraft};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const UP: &str =
    include_str!("../../../migrations/20261202100000_add_withdrawal_waiver_allocations.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261202100000_add_withdrawal_waiver_allocations.down.sql");
const VALIDATE_UP: &str =
    include_str!("../../../migrations/20261202100200_validate_waiver_constraints.up.sql");
const VALIDATE_DOWN: &str =
    include_str!("../../../migrations/20261202100200_validate_waiver_constraints.down.sql");
const COVERED_UP: &str =
    include_str!("../../../migrations/20270302100000_add_withdrawals_covered_quantity.up.sql");
const COVERED_DOWN: &str =
    include_str!("../../../migrations/20270302100000_add_withdrawals_covered_quantity.down.sql");
const COVERED_VALIDATE: &str =
    include_str!("../../../migrations/20270302100100_validate_withdrawals_covered_quantity.up.sql");
const ON: &str = "2026-11-10T15:00:00Z";

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

type ShareRow = (Uuid, i64, i16, Option<Uuid>, DateTime<Utc>);

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self::joined(pool)
    }

    fn joined(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        }
    }

    async fn contract(&self, measured_sacks: i64) -> ServiceContract {
        let contract =
            RegisterServiceContractUseCase::new(self.repositories.clone(), self.kit.ports.clone())
                .handle(&self.kit.owner(), request(&self.kit))
                .await
                .unwrap()
                .data
                .contract;
        if measured_sacks > 0 {
            self.measure(contract.id(), sacks(measured_sacks)).await;
        }
        contract
    }

    async fn measure(&self, contract_id: Uuid, grams: i64) {
        sqlx::query(
            "INSERT INTO finance.service_ticket_links
               (id, company_id, service_contract_id, ticket_id, statement_id, created_at,
                measured_grams)
             VALUES ($1, $2, $3, $4, NULL, now(), $5)",
        )
        .bind(Uuid::now_v7())
        .bind(self.kit.company_id)
        .bind(contract_id)
        .bind(Uuid::now_v7())
        .bind(grams)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn balances(&self, on: &str) -> Vec<WaiverBalance> {
        self.repositories
            .service_contracts
            .waiver_balances(
                self.kit.company_id,
                self.kit.producer,
                self.kit.soybean.id,
                date(on),
            )
            .await
            .unwrap()
    }

    fn draft(&self, sacks_count: i64) -> Withdrawal {
        Withdrawal::new(WithdrawalDraft {
            company_id: self.kit.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: self.kit.producer,
            product_id: self.kit.soybean.id,
            quantity: sacks(sacks_count),
            occurred_at: moment(ON),
            harvest_id: Some(self.kit.harvest.id),
        })
        .unwrap()
    }

    fn waived(&self, sacks_count: i64, balances: &[WaiverBalance]) -> Withdrawal {
        let mut withdrawal = self.draft(sacks_count);
        withdrawal.waive(balances).unwrap();
        withdrawal
    }

    fn changes(&self, withdrawal: Stored<Withdrawal>) -> Changes {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "withdrawal",
            withdrawal.entity().id(),
        ));
        changes.withdrawals.push(withdrawal);
        changes
    }

    async fn save(&self, withdrawal: &Withdrawal) {
        assert!(
            self.repositories
                .unit_of_work
                .commit(self.changes(Stored::New(withdrawal.clone())))
                .await
                .unwrap()
        );
    }

    async fn exit(&self, at: &str, sacks_count: i64) {
        self.exit_covered(at, sacks_count, None).await;
    }

    async fn exit_covered(&self, at: &str, sacks_count: i64, covered_sacks: Option<i64>) {
        let exit = MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: covered_sacks.map(sacks),
            movement_id: Uuid::now_v7(),
            company_id: self.kit.company_id,
            product_id: self.kit.soybean.id,
            category: "grain".to_string(),
            kind: MovementKind::Exit,
            transfer_purpose: None,
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: moment(at),
            changes: vec![BalanceChange {
                company_id: self.kit.company_id,
                product_id: self.kit.soybean.id,
                owner_id: Some(self.kit.producer),
                harvest_id: Some(self.kit.harvest.id),
                delta: -sacks(sacks_count),
            }],
        };
        ApplyMovementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.system(),
                ApplyMovementRequest {
                    movement: exit,
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .unwrap();
    }

    async fn withdrawals(&self) -> Vec<Withdrawal> {
        let mut found = Vec::new();
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM finance.withdrawals WHERE company_id = $1 ORDER BY created_at, id",
        )
        .bind(self.kit.company_id)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        for id in ids {
            found.push(
                self.repositories
                    .withdrawals
                    .find(self.kit.company_id, id)
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        found
    }

    async fn shares(&self, withdrawal_id: Uuid) -> Vec<ShareRow> {
        sqlx::query_as(
            "SELECT service_contract_id, quantity, position, created_by, created_at
             FROM finance.withdrawal_waiver_allocations
             WHERE company_id = $1 AND withdrawal_id = $2 AND ended_at IS NULL
             ORDER BY position",
        )
        .bind(self.kit.company_id)
        .bind(withdrawal_id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn set_status(&self, withdrawal_id: Uuid, status: &str) {
        sqlx::query("UPDATE finance.withdrawals SET status = $2 WHERE id = $1")
            .bind(withdrawal_id)
            .bind(status)
            .execute(&self.pool)
            .await
            .unwrap();
    }
}

fn remaining_of(balances: &[WaiverBalance], contract_id: Uuid) -> Option<i64> {
    balances
        .iter()
        .find(|balance| balance.service_contract_id == contract_id)
        .map(|balance| balance.remaining)
}

fn constraint(error: &sqlx::Error) -> Option<&str> {
    error
        .as_database_error()
        .and_then(|database| database.constraint())
}

async fn run(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut *tx).await?;
    tx.commit().await
}

#[sqlx::test(migrations = false)]
async fn an_exit_writes_its_allocations_in_fifo_order_and_the_mirrors(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let older = pg.contract(40).await;
    let newer = pg.contract(100).await;

    pg.exit(ON, 70).await;

    let withdrawal = pg.withdrawals().await.remove(0);
    let shares = pg.shares(withdrawal.id()).await;
    assert_eq!(
        shares
            .iter()
            .map(|(contract, quantity, position, by, _)| (*contract, *quantity, *position, *by))
            .collect::<Vec<_>>(),
        vec![
            (older.id(), sacks(40), 1, None),
            (newer.id(), sacks(30), 2, None)
        ]
    );
    let mirrors: (i64, Option<Uuid>) = sqlx::query_as(
        "SELECT waived_quantity, waived_by_service_contract_id FROM finance.withdrawals
         WHERE id = $1",
    )
    .bind(withdrawal.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(mirrors, (sacks(70), Some(older.id())));
    assert_eq!(withdrawal.waived_quantity(), sacks(70));
    assert_eq!(withdrawal.status(), CommercialStatus::Priced);
    assert_eq!(withdrawal.charge().unwrap().value(), 0);
    let balances = pg.balances("2026-11-10").await;
    assert_eq!(remaining_of(&balances, older.id()), Some(0));
    assert_eq!(remaining_of(&balances, newer.id()), Some(sacks(70)));
}

#[sqlx::test(migrations = false)]
async fn the_remaining_reads_the_window_removed_contracts_and_the_company_in_sql(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(100).await;
    let removed = pg.contract(100).await;
    sqlx::query("UPDATE finance.service_contracts SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&pool)
        .await
        .unwrap();
    let other = Pg::joined(&pool);
    other.contract(500).await;

    assert_eq!(
        pg.balances("2026-12-30").await,
        vec![WaiverBalance {
            service_contract_id: contract.id(),
            remaining: sacks(100),
        }]
    );
    assert!(pg.balances("2026-12-31").await.is_empty());
    assert!(pg.balances("2026-10-31").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_canceled_or_reverted_withdrawal_gives_its_sacks_back_and_keeps_its_allocations(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(100).await;
    pg.exit(ON, 60).await;
    pg.exit(ON, 30).await;
    let taken = pg.withdrawals().await;
    assert_eq!(
        remaining_of(&pg.balances("2026-11-10").await, contract.id()),
        Some(sacks(10))
    );

    pg.set_status(taken[0].id(), "canceled").await;
    pg.set_status(taken[1].id(), "reverted").await;

    assert_eq!(
        remaining_of(&pg.balances("2026-11-10").await, contract.id()),
        Some(sacks(100))
    );
    assert_eq!(pg.shares(taken[0].id()).await.len(), 1);
    assert_eq!(pg.shares(taken[1].id()).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_deferred_trigger_refuses_allocations_above_the_withdrawal_quantity(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(1_000).await;
    let withdrawal = pg.draft(10);
    pg.save(&withdrawal).await;

    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO finance.withdrawal_waiver_allocations
           (id, company_id, withdrawal_id, service_contract_id, quantity, position, created_at)
         VALUES ($1, $2, $3, $4, $5, 1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(pg.kit.company_id)
    .bind(withdrawal.id())
    .bind(contract.id())
    .bind(sacks(10) + 1)
    .execute(&mut *tx)
    .await
    .unwrap();
    let refused = tx.commit().await.unwrap_err();

    assert_eq!(
        constraint(&refused),
        Some("withdrawal_waiver_allocations_within_source")
    );
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_mirrors_and_shares_out_of_their_checks(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(1_000).await;
    let withdrawal = pg.draft(10);
    pg.save(&withdrawal).await;
    let other = Pg::joined(&pool);
    let foreign = other.contract(1_000).await;

    let above =
        sqlx::query("UPDATE finance.withdrawals SET waived_quantity = quantity + 1 WHERE id = $1")
            .bind(withdrawal.id())
            .execute(&pool)
            .await
            .unwrap_err();
    assert_eq!(
        constraint(&above),
        Some("withdrawals_waived_quantity_check")
    );
    let insert = |contract_id: Uuid, quantity: i64, position: i16| {
        let pool = pool.clone();
        let company = pg.kit.company_id;
        let withdrawal_id = withdrawal.id();
        async move {
            sqlx::query(
                "INSERT INTO finance.withdrawal_waiver_allocations
                   (id, company_id, withdrawal_id, service_contract_id, quantity, position,
                    created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(withdrawal_id)
            .bind(contract_id)
            .bind(quantity)
            .bind(position)
            .execute(&pool)
            .await
            .map_err(|error| constraint(&error).map(str::to_string))
        }
    };
    assert_eq!(
        insert(contract.id(), 0, 1).await.unwrap_err().as_deref(),
        Some("withdrawal_waiver_allocations_quantity_check")
    );
    assert_eq!(
        insert(contract.id(), 1, 0).await.unwrap_err().as_deref(),
        Some("withdrawal_waiver_allocations_position_check")
    );
    assert_eq!(
        insert(foreign.id(), 1, 1).await.unwrap_err().as_deref(),
        Some("withdrawal_waiver_allocations_contract_fkey")
    );
}

#[sqlx::test(migrations = false)]
async fn two_withdrawals_over_a_remaining_that_covers_one_commit_one_and_retry_the_other(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    pg.contract(100).await;
    let balances = pg.balances("2026-11-10").await;
    let first = pg.waived(100, &balances);
    let second = pg.waived(100, &balances);

    let (left, right) = tokio::join!(
        pg.repositories
            .unit_of_work
            .commit(pg.changes(Stored::New(first))),
        pg.repositories
            .unit_of_work
            .commit(pg.changes(Stored::New(second)))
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
        results.iter().any(|result| matches!(
            result,
            Err(RepositoryError::Conflict(name)) if name == WAIVER_REMAINING_CHANGED
        )),
        "{results:?}"
    );
    assert_eq!(pg.withdrawals().await.len(), 1);
    pg.exit(ON, 100).await;
    let retried = pg.withdrawals().await.remove(1);
    assert!(retried.waiver().active().is_empty());
    assert_eq!(retried.status(), CommercialStatus::Pending);
}

#[sqlx::test(migrations = false)]
async fn a_waived_withdrawals_cancel_and_a_new_withdrawal_at_once_never_deadlock(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.contract(50).await;
    pg.contract(50).await;
    pg.exit(ON, 80).await;
    for _ in 0..4 {
        let stored = pg
            .withdrawals()
            .await
            .into_iter()
            .find(|withdrawal| !withdrawal.is_undone() && withdrawal.waived_quantity() > 0)
            .unwrap();
        let mut canceled = stored.clone();
        canceled.undo(false);
        let fresh = pg.waived(20, &pg.balances("2026-11-10").await);

        let (cancel, new) = tokio::join!(
            pg.repositories
                .unit_of_work
                .commit(pg.changes(Stored::Changed(canceled))),
            pg.repositories
                .unit_of_work
                .commit(pg.changes(Stored::New(fresh)))
        );

        assert!(matches!(cancel, Ok(true)), "{cancel:?}");
        assert!(
            matches!(&new, Ok(true))
                || matches!(&new, Err(RepositoryError::Conflict(name)) if name == WAIVER_REMAINING_CHANGED),
            "{new:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_and_counts_its_allocations(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.contract(100).await;
    pg.exit(ON, 10).await;
    let other = Pg::joined(&pool);
    other.contract(100).await;
    other.exit(ON, 10).await;

    let counts = PgCompanyDataRepository::new(pool.clone())
        .count(pg.kit.company_id)
        .await
        .unwrap();
    assert_eq!(counts.withdrawal_waiver_allocations, 1);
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

    assert!(pg.withdrawals().await.is_empty());
    let kept = other.withdrawals().await;
    assert_eq!(other.shares(kept[0].id()).await.len(), 1);
}

async fn insert_old_withdrawal(
    pg: &Pg,
    quantity: i64,
    status: &str,
    waived_by: Option<Uuid>,
) -> (Uuid, DateTime<Utc>) {
    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = "2026-11-10T15:00:00.123456Z".parse().unwrap();
    sqlx::query(
        "INSERT INTO finance.withdrawals
           (id, company_id, movement_id, producer_id, product_id, quantity, withdrawn_on, status,
            created_at, waived_by_service_contract_id)
         VALUES ($1, $2, $3, $4, $5, $6, '2026-11-10', $7, $8, $9)",
    )
    .bind(id)
    .bind(pg.kit.company_id)
    .bind(Uuid::now_v7())
    .bind(pg.kit.producer)
    .bind(pg.kit.soybean.id)
    .bind(quantity)
    .bind(status)
    .bind(created_at)
    .bind(waived_by)
    .execute(&pg.pool)
    .await
    .unwrap();
    if status == "priced" {
        sqlx::query(
            "INSERT INTO finance.withdrawal_charges (withdrawal_id, fee_per_sack, value)
             VALUES ($1, 0, 0)",
        )
        .bind(id)
        .execute(&pg.pool)
        .await
        .unwrap();
    }
    (id, created_at)
}

async fn insert_old_link(pg: &Pg, contract_id: Uuid, ticket_id: Uuid) {
    sqlx::query(
        "INSERT INTO finance.service_ticket_links
           (id, company_id, service_contract_id, ticket_id, statement_id, created_at)
         VALUES ($1, $2, $3, $4, NULL, now())",
    )
    .bind(Uuid::now_v7())
    .bind(pg.kit.company_id)
    .bind(contract_id)
    .bind(ticket_id)
    .execute(&pg.pool)
    .await
    .unwrap();
}

async fn weighing_tickets(pool: &PgPool) {
    sqlx::raw_sql(
        "CREATE SCHEMA weighing;
         CREATE TABLE weighing.tickets (id UUID PRIMARY KEY, company_id UUID NOT NULL,
           final_weight_grams BIGINT, deleted_at TIMESTAMPTZ);
         CREATE TABLE weighing.ticket_stock (ticket_id UUID PRIMARY KEY, stock_status TEXT NOT NULL,
           stock_movement_id UUID);",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_backfill_gives_each_waived_withdrawal_one_whole_allocation_and_measures_the_links(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(0).await;
    super::testing::revert_after(&pool, "20261202100200").await;
    run(&pool, VALIDATE_DOWN).await.unwrap();
    run(&pool, DOWN).await.unwrap();
    weighing_tickets(&pool).await;
    let (waived, created_at) =
        insert_old_withdrawal(&pg, sacks(300), "priced", Some(contract.id())).await;
    let (canceled, _) = insert_old_withdrawal(&pg, i64::MAX, "canceled", Some(contract.id())).await;
    let (paying, _) = insert_old_withdrawal(&pg, sacks(10), "pending", None).await;
    let (posted, reverted, movement) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    weighed(&pg, posted, 33_442_500, "posted", Some(movement), false).await;
    weighed(&pg, reverted, 0, "reverted", None, false).await;
    insert_old_link(&pg, contract.id(), posted).await;
    insert_old_link(&pg, contract.id(), reverted).await;

    run(&pool, UP).await.unwrap();
    run(&pool, VALIDATE_UP).await.unwrap();
    super::testing::reapply_after(&pool, "20261202100200").await;

    assert_eq!(
        pg.shares(waived).await,
        vec![(contract.id(), sacks(300), 1, None, created_at)]
    );
    assert_eq!(pg.shares(canceled).await.len(), 1);
    assert_eq!(pg.shares(canceled).await[0].1, i64::MAX);
    assert!(pg.shares(paying).await.is_empty());
    let mirrors: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, waived_quantity FROM finance.withdrawals WHERE company_id = $1 ORDER BY id",
    )
    .bind(pg.kit.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut expected = vec![(waived, sacks(300)), (canceled, i64::MAX), (paying, 0)];
    expected.sort();
    assert_eq!(mirrors, expected);
    let links: Vec<(Uuid, i64, Option<Uuid>)> = sqlx::query_as(
        "SELECT ticket_id, measured_grams, entry_movement_id FROM finance.service_ticket_links
         WHERE company_id = $1 ORDER BY ticket_id",
    )
    .bind(pg.kit.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut expected = vec![(posted, 33_442_500, Some(movement)), (reverted, 0, None)];
    expected.sort();
    assert_eq!(links, expected);
    let restored = pg.withdrawals().await;
    let waived = restored
        .iter()
        .find(|withdrawal| withdrawal.id() == waived)
        .unwrap();
    assert_eq!(waived.waived_by_service_contract_id(), Some(contract.id()));
    assert_eq!(waived.charged_quantity(), 0);
    assert_eq!(
        remaining_of(&pg.balances("2026-11-10").await, contract.id()),
        Some(33_442_500 - sacks(300))
    );
}

async fn weighed(
    pg: &Pg,
    ticket_id: Uuid,
    grams: i64,
    status: &str,
    movement: Option<Uuid>,
    deleted: bool,
) {
    sqlx::query(
        "INSERT INTO weighing.tickets (id, company_id, final_weight_grams, deleted_at)
         VALUES ($1, $2, $3, CASE WHEN $4 THEN now() END)",
    )
    .bind(ticket_id)
    .bind(pg.kit.company_id)
    .bind(grams)
    .bind(deleted)
    .execute(&pg.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO weighing.ticket_stock (ticket_id, stock_status, stock_movement_id)
         VALUES ($1, $2, $3)",
    )
    .bind(ticket_id)
    .bind(status)
    .bind(movement)
    .execute(&pg.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_backfill_measures_only_live_tickets_with_a_stock_movement_of_the_same_company(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(0).await;
    super::testing::revert_after(&pool, "20261202100200").await;
    run(&pool, VALIDATE_DOWN).await.unwrap();
    run(&pool, DOWN).await.unwrap();
    weighing_tickets(&pool).await;
    let ids: Vec<Uuid> = (0..6).map(|_| Uuid::now_v7()).collect();
    let (posted, requested, reverted, deleted, missing, foreign) =
        (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5]);
    let (first, second, third) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    weighed(&pg, posted, 30_000_000, "posted", Some(first), false).await;
    weighed(
        &pg,
        requested,
        20_000_000,
        "reversal_requested",
        Some(second),
        false,
    )
    .await;
    weighed(&pg, reverted, 10_000_000, "reverted", None, false).await;
    weighed(&pg, deleted, 5_000_000, "posted", Some(third), true).await;
    let other = Pg::joined(&pool);
    weighed(
        &other,
        foreign,
        7_000_000,
        "posted",
        Some(Uuid::now_v7()),
        false,
    )
    .await;
    for ticket in &ids {
        insert_old_link(&pg, contract.id(), *ticket).await;
    }

    run(&pool, UP).await.unwrap();
    run(&pool, VALIDATE_UP).await.unwrap();
    super::testing::reapply_after(&pool, "20261202100200").await;

    let links: Vec<(Uuid, i64, Option<Uuid>)> = sqlx::query_as(
        "SELECT ticket_id, measured_grams, entry_movement_id FROM finance.service_ticket_links
         WHERE company_id = $1 ORDER BY ticket_id",
    )
    .bind(pg.kit.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        links,
        vec![
            (posted, 30_000_000, Some(first)),
            (requested, 20_000_000, Some(second)),
            (reverted, 0, None),
            (deleted, 0, Some(third)),
            (missing, 0, None),
            (foreign, 0, None),
        ]
    );
    assert_eq!(
        remaining_of(&pg.balances("2026-11-10").await, contract.id()),
        Some(50_000_000)
    );
}

#[sqlx::test(migrations = false)]
async fn the_down_file_refuses_a_split_or_partial_waiver(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.contract(40).await;
    pg.contract(100).await;
    pg.exit(ON, 70).await;
    super::testing::revert_after(&pool, "20261202100200").await;
    run(&pool, VALIDATE_DOWN).await.unwrap();

    let refused = run(&pool, DOWN).await.unwrap_err();

    assert!(
        refused
            .to_string()
            .contains("waivers that waived_by_service_contract_id cannot hold"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_whole_waivers(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(100).await;
    pg.exit(ON, 100).await;
    let before = pg.withdrawals().await.remove(0);
    sqlx::query("DELETE FROM finance.service_ticket_links WHERE company_id = $1")
        .bind(pg.kit.company_id)
        .execute(&pool)
        .await
        .unwrap();

    super::testing::revert_after(&pool, "20261202100200").await;
    run(&pool, VALIDATE_DOWN).await.unwrap();
    run(&pool, DOWN).await.unwrap();
    let function: Option<String> = sqlx::query_scalar(
        "SELECT to_regprocedure('finance.check_allocations_within_source()')::text",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(function.is_some());
    run(&pool, UP).await.unwrap();
    run(&pool, VALIDATE_UP).await.unwrap();
    super::testing::reapply_after(&pool, "20261202100200").await;

    let after = pg.withdrawals().await.remove(0);
    assert_eq!(after.waived_quantity(), before.waived_quantity());
    assert_eq!(after.waived_by_service_contract_id(), Some(contract.id()));
    assert_eq!(after.charge(), before.charge());
}

#[sqlx::test(migrations = false)]
async fn a_member_cancel_through_postgres_gives_the_sacks_back_and_keeps_the_allocations(
    pool: PgPool,
) {
    use crate::application::usecases::withdrawal::cancel::{
        CancelWithdrawalRequest, CancelWithdrawalUseCase,
    };
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(100).await;
    pg.exit(ON, 100).await;
    let first = pg.withdrawals().await.remove(0);
    assert_eq!(
        remaining_of(&pg.balances("2026-11-10").await, contract.id()),
        Some(0)
    );

    CancelWithdrawalUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.member(&["withdrawal:update"]),
            CancelWithdrawalRequest { id: first.id() },
        )
        .await
        .unwrap();

    assert_eq!(
        remaining_of(&pg.balances("2026-11-10").await, contract.id()),
        Some(sacks(100))
    );
    let canceled = pg.withdrawals().await.remove(0);
    assert_eq!(canceled.status(), CommercialStatus::Canceled);
    assert_eq!(canceled.waived_quantity(), sacks(100));
    assert_eq!(pg.shares(first.id()).await.len(), 1);
    pg.exit(ON, 100).await;
    let second = pg.withdrawals().await.remove(1);
    assert_eq!(second.waived_quantity(), sacks(100));
    assert_eq!(second.charged_quantity(), 0);
}

#[sqlx::test(migrations = false)]
async fn a_partly_waived_withdrawal_round_trips_and_a_later_fee_values_only_the_charged_part(
    pool: PgPool,
) {
    use crate::application::usecases::withdrawal::update::{
        UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
    };
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(100).await;
    pg.exit(ON, 150).await;
    let stored = pg.withdrawals().await.remove(0);
    assert_eq!(stored.status(), CommercialStatus::Pending);
    assert_eq!(stored.waived_quantity(), sacks(100));
    assert_eq!(stored.charged_quantity(), sacks(50));
    assert_eq!(stored.waived_by_service_contract_id(), Some(contract.id()));

    let updated = UpdateWithdrawalUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateWithdrawalRequest {
                id: stored.id(),
                fee_per_sack: Some(200),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(updated.charge().unwrap().value(), 10_000);
    let reread = pg.withdrawals().await.remove(0);
    assert_eq!(reread.charge().unwrap().value(), 10_000);
    assert_eq!(reread.waived_quantity(), sacks(100));
    let amounts: Vec<i64> = sqlx::query_scalar(
        "SELECT i.amount FROM finance.titles t
         JOIN finance.installments i ON i.title_id = t.id
         WHERE t.company_id = $1 AND t.origin_id = $2 AND t.deleted_at IS NULL",
    )
    .bind(pg.kit.company_id)
    .bind(stored.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(amounts, vec![10_000]);
}

#[sqlx::test(migrations = false)]
async fn a_remaining_below_zero_is_signed_in_sql_and_the_fifo_skips_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let short = pg.contract(100).await;
    let next = pg.contract(100).await;
    pg.exit(ON, 100).await;
    sqlx::query("UPDATE finance.service_ticket_links SET measured_grams = $2 WHERE service_contract_id = $1")
        .bind(short.id())
        .bind(sacks(60))
        .execute(&pool)
        .await
        .unwrap();

    let balances = pg.balances("2026-11-10").await;
    assert_eq!(remaining_of(&balances, short.id()), Some(-sacks(40)));
    pg.exit(ON, 30).await;

    let second = pg.withdrawals().await.remove(1);
    let shares = pg.shares(second.id()).await;
    assert_eq!(
        shares
            .iter()
            .map(|(contract, quantity, position, _, _)| (*contract, *quantity, *position))
            .collect::<Vec<_>>(),
        vec![(next.id(), sacks(30), 1)]
    );
}

#[sqlx::test(migrations = false)]
async fn the_covered_quantity_is_stored_and_two_fees_typed_at_once_bill_only_it(pool: PgPool) {
    use crate::application::usecases::withdrawal::update::{
        UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
    };
    let pg = Pg::new(&pool).await;
    pg.exit_covered(ON, 500, Some(400)).await;
    pg.exit_covered(ON, 100, Some(0)).await;
    pg.exit(ON, 50).await;
    let stored = pg.withdrawals().await;
    assert_eq!(
        stored
            .iter()
            .map(|stored| (
                stored.covered_quantity(),
                stored.charged_quantity(),
                stored.status()
            ))
            .collect::<Vec<_>>(),
        [
            (Some(sacks(400)), sacks(400), CommercialStatus::Pending),
            (Some(0), 0, CommercialStatus::Priced),
            (None, sacks(50), CommercialStatus::Pending),
        ]
    );
    let usecase = UpdateWithdrawalUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());
    let owner = pg.kit.owner();
    let type_fee = |id: Uuid, fee: i64| {
        usecase.handle(
            &owner,
            UpdateWithdrawalRequest {
                id,
                fee_per_sack: Some(fee),
            },
        )
    };
    let bill = async |id: Uuid| {
        title_of(
            &pg.repositories,
            pg.kit.company_id,
            TitleOrigin::Withdrawal(id),
        )
        .await
        .unwrap()
        .map(|title| title.amount())
    };
    let (beyond, never_his) = (stored[0].id(), stored[1].id());

    type_fee(beyond, 200).await.unwrap();
    type_fee(never_his, 200).await.unwrap();
    assert_eq!(bill(beyond).await, Some(80_000));
    assert_eq!(bill(never_his).await, None);

    let (first, second) = tokio::join!(type_fee(beyond, 300), type_fee(beyond, 350));
    assert!(first.is_ok() || second.is_ok());
    let fee = pg.withdrawals().await[0].charge().unwrap().fee_per_sack();
    assert!([300, 350].contains(&fee));
    assert_eq!(bill(beyond).await, Some(400 * fee));
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_covered_quantity_that_does_not_fit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.contract(450).await;
    pg.exit_covered(ON, 500, Some(400)).await;
    let withdrawal = pg.withdrawals().await.remove(0);
    assert_eq!(withdrawal.waived_quantity(), sacks(400));
    assert_eq!(withdrawal.charged_quantity(), 0);
    assert_eq!(pg.balances("2026-11-10").await[0].remaining, sacks(50));

    for (covered, refused_by) in [
        (-1, "withdrawals_covered_quantity_check"),
        (sacks(500) + 1, "withdrawals_covered_quantity_check"),
        (sacks(400) - 1, "withdrawals_waived_within_covered_check"),
    ] {
        let refused =
            sqlx::query("UPDATE finance.withdrawals SET covered_quantity = $2 WHERE id = $1")
                .bind(withdrawal.id())
                .bind(covered)
                .execute(&pool)
                .await
                .unwrap_err();
        assert_eq!(constraint(&refused), Some(refused_by));
    }
}

#[sqlx::test(migrations = false)]
async fn the_covered_quantity_is_added_empty_and_its_down_refuses_to_lose_one(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.contract(100).await;
    pg.exit(ON, 150).await;
    let before = pg.withdrawals().await;

    for step in [COVERED_DOWN, COVERED_UP, COVERED_VALIDATE] {
        run(&pool, step).await.unwrap();
    }
    assert_eq!(pg.withdrawals().await, before);
    let checks: Vec<(String, bool)> = sqlx::query_as(
        "SELECT conname::text, convalidated FROM pg_constraint
         WHERE conrelid = 'finance.withdrawals'::regclass AND conname LIKE '%covered%'
         ORDER BY conname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        checks,
        [
            ("withdrawals_covered_quantity_check".to_string(), true),
            ("withdrawals_waived_within_covered_check".to_string(), true),
        ]
    );

    pg.exit_covered(ON, 500, Some(400)).await;
    let refused = run(&pool, COVERED_DOWN).await.unwrap_err();

    assert!(
        refused
            .to_string()
            .contains("covered quantities are recorded and would be lost"),
        "{refused}"
    );
    assert_eq!(
        pg.withdrawals().await[1].covered_quantity(),
        Some(sacks(400))
    );
}
