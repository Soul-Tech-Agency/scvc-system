//! #161: the grain that left an owner's balance, read from the movements.
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_negative_tests::{settled, stored};
use super::harvest_repository::PgHarvestRepository;
use super::movement_repository::PgMovementRepository;
use super::owner_exit_repository::{COUNT, PgOwnerExitRepository};
use super::testing::{action, migrate};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::owner_exit_repository::{
    OwnerExit, OwnerExitCount, OwnerExitRepository, OwnerExitTotal, OwnerExits,
};
use crate::application::usecases::fixtures::{harvest, soybean, soybean_residue};
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;
use crate::enterprise::value_objects::period::Period;
use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

pub(super) const SACK: i64 = 60_000;
pub(super) const DAY: &str = "2026-01-10T14:00:00-03:00";

fn moment(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// A cerealista that keeps 10.000 sacks of soybean of a farm.
#[derive(Clone)]
pub(super) struct World {
    pub(super) pool: PgPool,
    pub(super) soybean: Product,
    pub(super) farm: Uuid,
}

impl World {
    pub(super) async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let world = Self {
            pool: pool.clone(),
            soybean: soybean(Uuid::now_v7()),
            farm: Uuid::now_v7(),
        };
        stored(pool, &[&world.soybean]).await;
        world
            .moved(MovementKind::Entry, Some(world.farm), 10_000, DAY)
            .await;
        world
    }

    pub(super) async fn harvest(&self, name: &str, starts_on: &str, ends_on: &str) -> Uuid {
        let harvest = harvest(
            self.soybean.company_id(),
            name,
            Crop::Soybean,
            starts_on,
            ends_on,
        );
        PgHarvestRepository::new(self.pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        harvest.id()
    }

    pub(super) fn draft(
        &self,
        kind: MovementKind,
        origin: MovementOrigin,
        on: &str,
    ) -> MovementDraft {
        MovementDraft {
            company_id: self.soybean.company_id(),
            kind,
            origin,
            transfer_purpose: None,
            reason: matches!(kind, MovementKind::Adjustment | MovementKind::Loss)
                .then(|| "Conferência do estoque".to_string()),
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: moment(on),
            lines: Vec::new(),
        }
    }

    pub(super) async fn save(&self, movement: Movement) -> Movement {
        let repository = PgMovementRepository::with_open_months(self.pool.clone());
        settled(&repository, &movement.confirming_negative_balance(true)).await
    }

    /// Sacks typed by hand into this owner's stock, or out of it, below zero.
    pub(super) async fn moved(
        &self,
        kind: MovementKind,
        owner_id: Option<Uuid>,
        sacks: i64,
        on: &str,
    ) -> Movement {
        let draft = MovementDraft {
            lines: vec![line(&self.soybean, owner_id, None, sacks)],
            ..self.draft(kind, MovementOrigin::Manual, on)
        };
        self.save(Movement::new(draft).unwrap()).await
    }

    /// One posting of a ticket: these sacks of the farm out of each harvest.
    pub(super) async fn posted(
        &self,
        ticket: Uuid,
        taken: &[(Option<Uuid>, i64)],
        on: &str,
    ) -> Vec<Movement> {
        let exits = taken
            .iter()
            .map(|(harvest_id, sacks)| {
                Movement::new(MovementDraft {
                    lines: vec![line(&self.soybean, Some(self.farm), *harvest_id, -sacks)],
                    ..self.draft(MovementKind::Exit, MovementOrigin::Ticket(ticket), on)
                })
                .unwrap()
            })
            .collect();
        let mut saved = Vec::new();
        for exit in Movement::posted_together(exits) {
            saved.push(self.save(exit).await);
        }
        saved
    }

    pub(super) async fn undo(&self, movements: &[Movement]) {
        for movement in movements {
            let reversal = Movement::reversal(movement, shared_kernel::now()).unwrap();
            self.save(reversal).await;
        }
    }

    /// 80.000 loads out of this harvest in 500 days, half of them the farm's and the others the
    /// company's, one in a hundred undone. Only the movements: no balance changes.
    pub(super) async fn loaded(&self, harvest_id: Option<Uuid>) {
        sqlx::query(
            "WITH loads AS (
               INSERT INTO inventory.movements
                 (id, company_id, kind, origin, origin_id, occurred_at, created_at)
               SELECT gen_random_uuid(), $1, 'exit', 'ticket', gen_random_uuid(), moment, moment
               FROM generate_series(now() - interval '500 days', now(), interval '9 minutes')
                 AS moment
               RETURNING id
             )
             INSERT INTO inventory.movement_lines
               (movement_id, line, company_id, product_id, owner_id, harvest_id, quantity, cost)
             SELECT id, 1, $1, $2, CASE WHEN row_number() OVER () % 2 = 0 THEN $3::uuid END, $4,
                    -30000000, 0
             FROM loads",
        )
        .bind(self.soybean.company_id())
        .bind(self.soybean.id())
        .bind(self.farm)
        .bind(harvest_id)
        .execute(&self.pool)
        .await
        .unwrap();
        for statement in [
            "WITH undone AS (
               INSERT INTO inventory.movements
                 (id, company_id, kind, origin, origin_id, occurred_at, created_at)
               SELECT gen_random_uuid(), company_id, 'reversal', 'reversal', id, occurred_at, now()
               FROM inventory.movements WHERE origin = 'ticket' LIMIT 800
               RETURNING id, origin_id
             )
             INSERT INTO inventory.movement_lines
               (movement_id, line, company_id, product_id, owner_id, harvest_id, quantity, cost)
             SELECT undone.id, l.line, l.company_id, l.product_id, l.owner_id, l.harvest_id,
                    -l.quantity, 0
             FROM undone JOIN inventory.movement_lines l ON l.movement_id = undone.origin_id",
            "ANALYZE inventory.movements",
            "ANALYZE inventory.movement_lines",
        ] {
            sqlx::query(statement).execute(&self.pool).await.unwrap();
        }
    }

    async fn read(&self, owner_id: Uuid, period: &Period, limit: u8) -> OwnerExits {
        PgOwnerExitRepository::new(self.pool.clone())
            .in_period(self.soybean.company_id(), owner_id, period, limit)
            .await
            .unwrap()
    }

    async fn exits_of(&self, owner_id: Uuid, period: &Period, limit: u8) -> Vec<OwnerExit> {
        self.read(owner_id, period, limit).await.newest
    }

    async fn exits(&self) -> Vec<OwnerExit> {
        self.exits_of(self.farm, &Period::default(), 100).await
    }

    async fn counted(&self, since: DateTime<Utc>) -> OwnerExitCount {
        PgOwnerExitRepository::new(self.pool.clone())
            .count(self.soybean.company_id(), self.farm, since)
            .await
            .unwrap()
    }

    async fn count_since(&self, since: DateTime<Utc>) -> i64 {
        self.counted(since).await.recent
    }
}

pub(super) fn line(
    product: &Product,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    sacks: i64,
) -> MovementLine {
    MovementLine::new(
        product.company_id(),
        product.id(),
        owner_id,
        harvest_id,
        sacks * SACK,
        if sacks > 0 {
            LineCost::Known(0)
        } else {
            LineCost::Average
        },
    )
}

fn exit(ticket_id: Option<Uuid>, sacks: i64, on: &str) -> OwnerExit {
    OwnerExit {
        occurred_at: moment(on),
        product_name: "Soja".to_string(),
        ticket_id,
        quantity: sacks * SACK,
        undone: false,
    }
}

#[sqlx::test(migrations = false)]
async fn a_ticket_out_of_two_harvests_is_one_exit(pool: PgPool) {
    let world = World::new(&pool).await;
    let start = shared_kernel::now();
    let old = world
        .harvest("Soja 24/25", "2024-09-01", "2025-04-30")
        .await;
    let current = world
        .harvest("Soja 25/26", "2025-09-01", "2026-04-30")
        .await;
    let ticket = Uuid::now_v7();

    world
        .posted(ticket, &[(Some(old), 300), (Some(current), 200)], DAY)
        .await;

    assert_eq!(world.exits().await, [exit(Some(ticket), 500, DAY)]);
    assert_eq!(world.count_since(start).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_undone_and_posted_again_is_two_exits_the_first_undone(pool: PgPool) {
    let world = World::new(&pool).await;
    let start = shared_kernel::now();
    let ticket = Uuid::now_v7();
    let first = world.posted(ticket, &[(None, 300), (None, 200)], DAY).await;

    world.undo(&first).await;
    world.posted(ticket, &[(None, 490)], DAY).await;

    assert_eq!(
        world.exits().await,
        [
            exit(Some(ticket), 490, DAY),
            OwnerExit {
                undone: true,
                ..exit(Some(ticket), 500, DAY)
            },
        ]
    );
    assert_eq!(world.count_since(start).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_count_takes_what_was_registered_lately_and_still_stands(pool: PgPool) {
    let world = World::new(&pool).await;
    let start = shared_kernel::now();
    world.posted(Uuid::now_v7(), &[(None, 500)], DAY).await;
    let lately = shared_kernel::now();
    world.posted(Uuid::now_v7(), &[(None, 400)], DAY).await;
    world
        .moved(MovementKind::Exit, Some(world.farm), -100, DAY)
        .await;
    let undone = world
        .moved(MovementKind::Exit, Some(world.farm), -50, DAY)
        .await;
    world.undo(&[undone]).await;

    assert_eq!(world.count_since(start).await, 3);
    assert_eq!(world.count_since(lately).await, 2);
    assert_eq!(world.exits().await.len(), 4);
    assert_eq!(
        world.counted(shared_kernel::now()).await,
        OwnerExitCount {
            recent: 0,
            standing: 3
        }
    );
}

#[sqlx::test(migrations = false)]
async fn the_totals_are_of_the_whole_period_by_product_without_what_was_undone(pool: PgPool) {
    let world = World::new(&pool).await;
    let corn = Product::new(
        world.soybean.company_id(),
        "Milho",
        ProductCategory::Grain(Crop::Corn),
        MeasurementUnit::Kilogram,
    )
    .unwrap();
    stored(&pool, &[&corn]).await;
    let of_corn = MovementDraft {
        lines: vec![line(&corn, Some(world.farm), None, -10)],
        ..world.draft(MovementKind::Exit, MovementOrigin::Manual, DAY)
    };
    world.save(Movement::new(of_corn).unwrap()).await;
    world
        .posted(Uuid::now_v7(), &[(None, 300), (None, 200)], DAY)
        .await;
    let undone = world.posted(Uuid::now_v7(), &[(None, 50)], DAY).await;
    world.undo(&undone).await;
    let next_day = "2026-01-11T08:00:00-03:00";
    world
        .moved(MovementKind::Exit, Some(world.farm), -100, next_day)
        .await;
    let total = |product_name: &str, sacks: i64| OwnerExitTotal {
        product_name: product_name.to_string(),
        quantity: sacks * SACK,
    };
    let that_day = Period::new(Some(moment(DAY)), Some(moment(DAY))).unwrap();

    let all = world.read(world.farm, &Period::default(), 1).await;
    let one_day = world.read(world.farm, &that_day, 100).await;

    assert_eq!(all.newest, [exit(None, 100, next_day)]);
    assert_eq!(all.totals, [total("Milho", 10), total("Soja", 600)]);
    assert_eq!(one_day.newest.len(), 3);
    assert_eq!(one_day.totals, [total("Milho", 10), total("Soja", 500)]);
    assert!(
        world
            .read(Uuid::now_v7(), &Period::default(), 100)
            .await
            .totals
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn an_old_load_typed_today_counts_today_and_shows_on_its_day(pool: PgPool) {
    let world = World::new(&pool).await;
    let old = "2026-01-02T23:30:00-03:00";
    let today = shared_kernel::now();
    world
        .moved(MovementKind::Exit, Some(world.farm), -100, old)
        .await;
    world
        .moved(MovementKind::Exit, Some(world.farm), -200, DAY)
        .await;
    let between = async |from: &str, to: &str| {
        let period = Period::new(Some(moment(from)), Some(moment(to))).unwrap();
        world.exits_of(world.farm, &period, 100).await
    };

    assert_eq!(world.count_since(today).await, 2);
    assert_eq!(between(old, old).await, [exit(None, 100, old)]);
    assert_eq!(
        between("2026-01-03T00:00:00-03:00", "2026-01-31T23:59:59-03:00").await,
        [exit(None, 200, DAY)]
    );
    assert_eq!(
        world.exits().await,
        [exit(None, 200, DAY), exit(None, 100, old)]
    );
    assert_eq!(
        world.exits_of(world.farm, &Period::default(), 1).await,
        [exit(None, 200, DAY)]
    );
}

#[sqlx::test(migrations = false)]
async fn purchases_corrections_losses_adjustments_and_entries_are_no_exits(pool: PgPool) {
    let world = World::new(&pool).await;
    for (origin, purpose, to) in [
        (
            MovementOrigin::Purchase(Uuid::now_v7()),
            TransferPurpose::Purchase,
            None,
        ),
        (
            MovementOrigin::Manual,
            TransferPurpose::Correction,
            Some(Uuid::now_v7()),
        ),
    ] {
        let destination = MovementLine::new(
            world.soybean.company_id(),
            world.soybean.id(),
            to,
            None,
            100 * SACK,
            LineCost::FromOrigin,
        );
        let draft = MovementDraft {
            transfer_purpose: Some(purpose),
            lines: vec![
                line(&world.soybean, Some(world.farm), None, -100),
                destination,
            ],
            ..world.draft(MovementKind::Transfer, origin, DAY)
        };
        world.save(Movement::new(draft).unwrap()).await;
    }
    for kind in [MovementKind::Loss, MovementKind::Adjustment] {
        world.moved(kind, Some(world.farm), -100, DAY).await;
    }

    assert!(world.exits().await.is_empty());
    assert_eq!(world.count_since(moment(DAY)).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_load_the_farm_bought_there_is_not_its_exit(pool: PgPool) {
    let world = World::new(&pool).await;
    world.moved(MovementKind::Entry, None, 1_000, DAY).await;
    let bought = MovementDraft {
        counterparty_id: Some(world.farm),
        lines: vec![line(&world.soybean, None, None, -500)],
        ..world.draft(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            DAY,
        )
    };
    world.save(Movement::new(bought).unwrap()).await;

    assert!(world.exits().await.is_empty());
    assert_eq!(world.count_since(moment(DAY)).await, 0);
}

#[sqlx::test(migrations = false)]
async fn another_partners_exit_is_never_read(pool: PgPool) {
    let world = World::new(&pool).await;
    let joao = Uuid::now_v7();
    world.moved(MovementKind::Exit, Some(joao), -300, DAY).await;
    let elsewhere = World {
        soybean: soybean(Uuid::now_v7()),
        ..world.clone()
    };
    stored(&pool, &[&elsewhere.soybean]).await;
    elsewhere
        .moved(MovementKind::Exit, Some(world.farm), -200, DAY)
        .await;

    assert!(world.exits().await.is_empty());
    assert_eq!(world.count_since(moment(DAY)).await, 0);
    assert_eq!(
        world.exits_of(joao, &Period::default(), 100).await,
        [exit(None, 300, DAY)]
    );
    assert_eq!(elsewhere.exits().await, [exit(None, 200, DAY)]);
}

#[sqlx::test(migrations = false)]
async fn only_grain_is_read(pool: PgPool) {
    let world = World::new(&pool).await;
    let residue = soybean_residue(world.soybean.company_id());
    stored(&pool, &[&residue]).await;
    for sacks in [100, -40] {
        let kind = if sacks > 0 {
            MovementKind::Entry
        } else {
            MovementKind::Exit
        };
        let draft = MovementDraft {
            lines: vec![line(&residue, Some(world.farm), None, sacks)],
            ..world.draft(kind, MovementOrigin::Manual, DAY)
        };
        world.save(Movement::new(draft).unwrap()).await;
    }

    assert!(world.exits().await.is_empty());
    assert_eq!(world.count_since(moment(DAY)).await, 0);
}

/// To read the plan: `cargo test -p inventory the_count_of_a_farm_with -- --ignored --nocapture`.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement, not a check"]
async fn the_count_of_a_farm_with_40_000_lines(pool: PgPool) {
    let world = World::new(&pool).await;
    world.loaded(None).await;

    let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS) {COUNT}"
    )))
    .bind(world.soybean.company_id())
    .bind(world.farm)
    .bind(shared_kernel::now() - chrono::TimeDelta::days(7))
    .fetch_all(&pool)
    .await
    .unwrap();

    println!("{}", plan.join("\n"));
}
