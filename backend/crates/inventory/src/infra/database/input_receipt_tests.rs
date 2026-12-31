//! The receipts of an input purchase that comes in parts, in the database.
use std::sync::Arc;

use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_negative_tests::stored;
use super::harvest_repository::PgHarvestRepository;
use super::movement_repository::PgMovementRepository;
use super::product_repository::PgProductRepository;
use super::testing::migrate;
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::undo_check::FakeUndoCheck;
use crate::application::ports::undo_check::{UndoAccounts, UndoneInputPurchase};
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::usecases::fixtures::{inbox, member, system, urea};
use crate::application::usecases::movement::Outcome;
use crate::application::usecases::movement::register_input_purchase_entries::{
    InputPurchaseItemInput, RegisterInputPurchaseEntriesRequest,
    RegisterInputPurchaseEntriesUseCase,
};
use crate::application::usecases::movement::reverse::{
    ReversalScope, ReverseMovementRequest, ReverseMovementUseCase,
};
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

const TON: i64 = 1_000_000;
const COST: i64 = 200_000;
const UP: &str =
    include_str!("../../../migrations/20270312100000_add_movements_input_receipt.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20270312100000_add_movements_input_receipt.down.sql");

fn records(_: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
    MovementRecords {
        actions: Vec::new(),
        events: Vec::new(),
    }
}

/// A purchase of ureia received in two parts of 1.000 kg.
struct World {
    pool: PgPool,
    urea: Product,
    purchase_id: Uuid,
    receipts: [Uuid; 2],
    months: Arc<FakeClosedMonths>,
}

impl World {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let world = Self {
            pool: pool.clone(),
            urea: urea(Uuid::now_v7()),
            purchase_id: Uuid::now_v7(),
            receipts: [Uuid::now_v7(), Uuid::now_v7()],
            months: Arc::default(),
        };
        stored(pool, &[&world.urea]).await;
        for receipt in world.receipts {
            world.receive(receipt).await;
        }
        world
    }

    fn repository(&self) -> Arc<PgMovementRepository> {
        Arc::new(PgMovementRepository::new(
            self.pool.clone(),
            self.months.clone(),
        ))
    }

    async fn receive(&self, receipt: Uuid) {
        let handled = RegisterInputPurchaseEntriesUseCase::new(
            self.repository(),
            Arc::new(PgProductRepository::new(self.pool.clone())),
        )
        .handle(
            &system(self.urea.company_id()),
            RegisterInputPurchaseEntriesRequest {
                input_purchase_id: self.purchase_id,
                input_receipt_id: Some(receipt),
                occurred_at: "2026-03-20T15:00:00Z".parse().unwrap(),
                items: vec![InputPurchaseItemInput {
                    product_id: self.urea.id(),
                    quantity: TON,
                    cost: COST,
                }],
                inbox: inbox("inventory.InputPurchaseRegistered"),
            },
        )
        .await
        .unwrap();
        assert!(matches!(handled.data, Outcome::Registered(entries) if entries.len() == 1));
    }

    async fn entry_of(&self, receipt: Uuid) -> Movement {
        self.repository()
            .find_by_origin(
                self.urea.company_id(),
                MovementOrigin::InputPurchase(self.purchase_id),
            )
            .await
            .unwrap()
            .into_iter()
            .find(|entry| entry.input_receipt_id() == Some(receipt))
            .unwrap()
    }

    /// With the finance keeping the undo.
    async fn undo(&self, receipt: Uuid, scope: ReversalScope) -> Result<(), UseCaseError> {
        let actor = member(self.urea.company_id(), &["movement:create"]);
        let reason = Some("Nota trocada".to_string());
        let finance = Arc::new(FakeUndoCheck::keeping(
            &actor,
            UndoneInputPurchase {
                id: self.purchase_id,
                receipt_ids: vec![receipt],
                whole: scope == ReversalScope::Purchase,
                reason: reason.clone(),
            },
        ));
        ReverseMovementUseCase::new(
            Arc::new(
                PgMovementRepository::new(self.pool.clone(), self.months.clone())
                    .with_undo_guard(finance.clone()),
            ),
            Arc::new(PgProductRepository::new(self.pool.clone())),
            Arc::new(PgHarvestRepository::new(self.pool.clone())),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
            finance,
        )
        .handle(
            &actor,
            ReverseMovementRequest {
                id: self.entry_of(receipt).await.id(),
                scope: Some(scope),
                reason,
                confirm_negative_balance: false,
            },
        )
        .await
        .map(|_| ())
    }

    /// The stock and its cost, in parts of 1.000 kg.
    async fn parts(&self) -> i64 {
        let (quantity, value): (i64, i64) = sqlx::query_as(
            "SELECT quantity, value FROM inventory.stock_balances WHERE product_id = $1",
        )
        .bind(self.urea.id())
        .fetch_one(&self.pool)
        .await
        .unwrap();
        assert_eq!(quantity * COST, value * TON);
        quantity / TON
    }

    /// The receipt of each reversal, the oldest first.
    async fn undone(&self) -> Vec<Option<Uuid>> {
        sqlx::query_scalar(
            "SELECT input_receipt_id FROM inventory.movements
             WHERE company_id = $1 AND origin = 'reversal' ORDER BY created_at, id",
        )
        .bind(self.urea.company_id())
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn one_receipt_goes_back_alone_and_the_whole_purchase_takes_the_rest(pool: PgPool) {
    let world = World::new(&pool).await;
    let [first, second] = world.receipts;

    world.undo(second, ReversalScope::Receipt).await.unwrap();

    assert_eq!(world.parts().await, 1);
    assert_eq!(world.undone().await, [Some(second)]);
    assert!(world.entry_of(first).await.reversed_by_id().is_none());

    world.undo(first, ReversalScope::Purchase).await.unwrap();

    assert_eq!(world.parts().await, 0);
    assert_eq!(world.undone().await, [Some(second), Some(first)]);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_both_undos_and_never_an_entry_on_its_way(pool: PgPool) {
    let world = World::new(&pool).await;
    let [first, _] = world.receipts;
    for (company_id, month) in world.entry_of(first).await.periods() {
        world.months.close(company_id, month);
    }

    for scope in [ReversalScope::Receipt, ReversalScope::Purchase] {
        assert!(matches!(
            world.undo(first, scope).await,
            Err(UseCaseError::PeriodClosed { .. })
        ));
    }
    assert_eq!(world.parts().await, 2);
    assert!(world.undone().await.is_empty());

    world.receive(Uuid::now_v7()).await;
    assert_eq!(world.parts().await, 3);
}

#[sqlx::test(migrations = false)]
async fn two_people_undoing_the_same_receipt_or_the_whole_with_it_leave_one_undo_complete(
    pool: PgPool,
) {
    for whole in [false, true] {
        let world = World::new(&pool).await;
        let [first, second] = world.receipts;
        let (first, second) = (world.entry_of(first).await, world.entry_of(second).await);
        let undo_of = |entries: &[&Movement]| -> Vec<Movement> {
            entries
                .iter()
                .map(|entry| Movement::reversal(entry, entry.occurred_at()).unwrap())
                .collect()
        };
        let one = undo_of(&[&first]);
        let other = match whole {
            true => undo_of(&[&first, &second]),
            false => undo_of(&[&first]),
        };
        let (repository, accounts) = (world.repository(), UndoAccounts::new());

        let (one, other) = tokio::join!(
            repository.register_reversal(&one, None, &records, &accounts),
            repository.register_reversal(&other, None, &records, &accounts)
        );

        let (mut undone, mut refused) = (0, 0);
        for outcome in [one, other] {
            match outcome {
                Ok(Registration::Registered(saved, _)) => undone += saved.len(),
                Err(RepositoryError::Conflict(_)) => refused += 1,
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(refused, 1);
        assert_eq!(world.undone().await.len(), undone);
        assert_eq!(world.parts().await, 2 - i64::try_from(undone).unwrap());
    }
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_taken_back_only_while_no_receipt_entered(pool: PgPool) {
    migrate(&pool).await;
    for script in [DOWN, UP] {
        sqlx::raw_sql(script).execute(&pool).await.unwrap();
    }
    let world = World::new(&pool).await;

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await.unwrap_err();

    assert!(
        refused.to_string().contains("undoing would lose it"),
        "{refused}"
    );
    assert_eq!(world.parts().await, 2);
}
