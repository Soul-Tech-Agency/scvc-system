//! What a producer has is bought once against PostgreSQL: the purchases of his grain, and the lock
//! that two of them at the same time wait on.

use std::time::Duration;

use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use super::unit_of_work::producer_grain_key;
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::producer_grain::ProducerGrain;
use crate::enterprise::value_objects::producer_note::ProducerNote;

const WAIT: Duration = Duration::from_secs(30);

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

impl Pg {
    /// The producer has 100 sc of soybeans in the harvest and 100 sc in none.
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        for harvest_id in [Some(kit.harvest.id), None] {
            kit.stock.set(
                kit.company_id,
                kit.soybean.id,
                Some(kit.producer),
                harvest_id,
                sacks(100),
            );
        }
        Self {
            pool: pool.clone(),
            kit,
            repositories: pg_repositories(pool),
        }
    }

    fn grain(&self) -> ProducerGrain {
        ProducerGrain {
            company_id: self.kit.company_id,
            producer_id: self.kit.producer,
            product_id: self.kit.soybean.id,
            harvest_id: Some(self.kit.harvest.id),
        }
    }

    async fn buy(
        &self,
        sacks_count: i64,
        harvest_id: Option<Uuid>,
    ) -> Result<Purchase, UseCaseError> {
        RegisterPurchaseUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RegisterPurchaseRequest {
                    farm: false,
                    retry: None,
                    producer_id: self.kit.producer,
                    product_id: self.kit.soybean.id,
                    harvest_id,
                    quantity: sacks(sacks_count),
                    purchased_on: date("2026-03-10"),
                    purchased_at: None,
                    spot_price: None,
                    contract: None,
                    producer_note: Some(ProducerNote::WithNote),
                    withholding_tax_ids: None,
                    withholding_reason: None,
                    installments: None,
                },
            )
            .await
            .map(|response| response.data)
    }

    /// Both read the same balance and only then save, one after the other.
    async fn buy_twice_at_once(&self, sacks_count: i64) -> [Result<Purchase, UseCaseError>; 2] {
        let harvest_id = self.grain().harvest_id;
        let mut holder = self.pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(producer_grain_key(&self.grain()))
            .execute(&mut *holder)
            .await
            .unwrap();
        let release = async {
            self.wait_for_waiters(2).await;
            holder.rollback().await.unwrap();
        };
        let (first, second, ()) = tokio::join!(
            self.buy(sacks_count, harvest_id),
            self.buy(sacks_count, harvest_id),
            release
        );
        [first, second]
    }

    async fn wait_for_waiters(&self, count: i64) {
        tokio::time::timeout(WAIT, async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_locks
                     WHERE locktype = 'advisory' AND NOT granted
                       AND database = (SELECT oid FROM pg_database
                                       WHERE datname = current_database())",
                )
                .fetch_one(&self.pool)
                .await
                .unwrap();
                if waiting >= count {
                    return;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the purchases never waited on the lock of the producer's grain");
    }

    async fn bought(&self) -> Vec<i64> {
        sqlx::query_scalar("SELECT quantity FROM finance.purchases")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn two_purchases_at_once_never_take_more_than_the_producer_has(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let results = pg.buy_twice_at_once(80).await;

    let refused: Vec<UseCaseError> = results.into_iter().filter_map(Result::err).collect();
    assert!(
        matches!(
            refused.as_slice(),
            [UseCaseError::Detailed(refusal)]
                if refusal.code == "purchase_above_balance"
                    && refusal.message.contains("20,00 sc (1.200 kg)")
        ),
        "{refused:?}"
    );
    assert_eq!(pg.bought().await, [sacks(80)]);
}

#[sqlx::test(migrations = false)]
async fn two_purchases_at_once_that_fit_are_both_saved(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let results = pg.buy_twice_at_once(50).await;

    assert!(results.iter().all(Result::is_ok), "{results:?}");
    assert_eq!(pg.bought().await, [sacks(50); 2]);
}

#[sqlx::test(migrations = false)]
async fn the_purchases_of_a_grain_are_counted_and_only_those_that_did_not_move_still_wait(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let harvest_id = pg.grain().harvest_id;
    let waiting = pg.buy(10, harvest_id).await.unwrap();
    let undone = pg.buy(20, harvest_id).await.unwrap();
    let moved = pg.buy(30, harvest_id).await.unwrap();
    pg.buy(40, None).await.unwrap();
    sqlx::query("UPDATE finance.purchases SET status = 'canceled' WHERE id = $1")
        .bind(undone.id())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.purchases SET stock_movement_id = gen_random_uuid() WHERE id = $1")
        .bind(moved.id())
        .execute(&pool)
        .await
        .unwrap();

    let read = pg
        .repositories
        .purchases
        .of_grain(&pg.grain())
        .await
        .unwrap();
    let foreign = pg
        .repositories
        .purchases
        .of_grain(&ProducerGrain {
            company_id: Uuid::now_v7(),
            ..pg.grain()
        })
        .await
        .unwrap();

    assert_eq!(read.count, 3);
    assert_eq!(read.waiting, [(waiting.id(), sacks(10))]);
    assert_eq!((foreign.count, foreign.waiting.len()), (0, 0));
}
