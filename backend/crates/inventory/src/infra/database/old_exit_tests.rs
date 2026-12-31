//! #175: what the list of old exits reads from the movements and the balances.
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::company_negative_tests::stored;
use super::old_exit_repository::{DAYS, EXITS, PgOldExitRepository};
use super::owner_exit_tests::{DAY, SACK, World, line};
use crate::application::repositories::traits::old_exit_repository::{
    OldExitRepository, OldExitStock,
};
use crate::application::usecases::fixtures::{date, soybean, soybean_residue};
use crate::enterprise::entities::movement::{Movement, MovementDraft};
use crate::enterprise::old_exits::{Obstacles, OldExit, Place, Places, examine};
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

const OLD: &str = "2024-09-01";
const CURRENT: &str = "2025-09-01";

impl World {
    /// Soja 24/25 and Soja 25/26.
    async fn harvests(&self) -> (Uuid, Uuid) {
        let old = self.harvest("Soja 24/25", OLD, "2025-04-30").await;
        let current = self.harvest("Soja 25/26", CURRENT, "2026-04-30").await;
        (old, current)
    }

    /// Sacks typed by hand into a harvest, or out of it.
    async fn stocked(
        &self,
        owner_id: Option<Uuid>,
        harvest_id: Uuid,
        sacks: i64,
        on: &str,
    ) -> Movement {
        let kind = if sacks > 0 {
            MovementKind::Entry
        } else {
            MovementKind::Exit
        };
        self.of_harvest(
            kind,
            MovementOrigin::Manual,
            owner_id,
            (harvest_id, sacks),
            on,
        )
        .await
    }

    /// A ticket out of one harvest.
    async fn left(
        &self,
        ticket: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Uuid,
        sacks: i64,
        on: &str,
    ) -> Movement {
        let origin = MovementOrigin::Ticket(ticket);
        self.of_harvest(
            MovementKind::Exit,
            origin,
            owner_id,
            (harvest_id, -sacks),
            on,
        )
        .await
    }

    async fn of_harvest(
        &self,
        kind: MovementKind,
        origin: MovementOrigin,
        owner_id: Option<Uuid>,
        (harvest_id, sacks): (Uuid, i64),
        on: &str,
    ) -> Movement {
        let draft = MovementDraft {
            lines: vec![line(&self.soybean, owner_id, Some(harvest_id), sacks)],
            ..self.draft(kind, origin, on)
        };
        self.save(Movement::new(draft).unwrap()).await
    }

    async fn stock(&self) -> OldExitStock {
        PgOldExitRepository::new(self.pool.clone())
            .stock(self.soybean.company_id())
            .await
            .unwrap()
    }

    async fn exits_left(&self) -> Vec<Uuid> {
        let stock = self.stock().await;
        stock.exits.iter().map(|exit| exit.ticket_id).collect()
    }
}

fn place(harvest_id: Uuid, starts_on: &str, sacks: i64, days: &[(&str, i64)]) -> Place {
    let days: Vec<_> = days
        .iter()
        .map(|(day, sacks)| (date(day), sacks * SACK))
        .collect();
    Place::new(Some(harvest_id), Some(date(starts_on)), sacks * SACK, &days)
}

#[sqlx::test(migrations = false)]
async fn reads_each_place_day_by_day_in_brasilia_and_the_tickets_that_left_one_harvest(
    pool: PgPool,
) {
    let world = World::new(&pool).await;
    let (old, current) = world.harvests().await;
    let joao = Some(Uuid::now_v7());
    world
        .stocked(joao, old, 300, "2025-03-01T23:30:00-03:00")
        .await;
    world
        .stocked(joao, old, 100, "2025-03-02T00:10:00-03:00")
        .await;
    world
        .stocked(joao, old, -50, "2025-03-02T09:00:00-03:00")
        .await;
    world
        .stocked(joao, current, 900, "2025-10-10T08:00:00-03:00")
        .await;
    let ticket = Uuid::now_v7();
    let exit = world
        .left(ticket, joao, current, 500, "2025-11-30T23:30:00-03:00")
        .await;

    let stock = world.stock().await;

    assert_eq!(
        stock.places,
        Places::from([(
            (world.soybean.id(), joao),
            vec![
                place(old, OLD, 350, &[("2025-03-01", 300), ("2025-03-02", 50)]),
                place(
                    current,
                    CURRENT,
                    400,
                    &[("2025-10-10", 900), ("2025-11-30", -500)]
                ),
            ]
        )])
    );
    assert_eq!(
        stock.exits,
        [OldExit {
            ticket_id: ticket,
            movement_id: exit.id(),
            day: date("2025-11-30"),
            product_id: world.soybean.id(),
            owner_id: joao,
            harvest_id: current,
            quantity: 500 * SACK,
        }]
    );
}

#[sqlx::test(migrations = false)]
async fn what_was_undone_counts_in_none(pool: PgPool) {
    let world = World::new(&pool).await;
    let (old, current) = world.harvests().await;
    let joao = Some(Uuid::now_v7());
    world
        .stocked(joao, old, 300, "2025-03-01T12:00:00-03:00")
        .await;
    let mistyped = world
        .stocked(joao, old, 80, "2025-03-05T12:00:00-03:00")
        .await;
    world
        .stocked(joao, current, 900, "2025-10-10T12:00:00-03:00")
        .await;
    let ticket = Uuid::now_v7();
    let first = world.left(ticket, joao, current, 500, DAY).await;
    world.undo(&[mistyped, first]).await;
    let again = world.left(ticket, joao, current, 490, DAY).await;

    let stock = world.stock().await;

    let places = &stock.places[&(world.soybean.id(), joao)];
    assert_eq!(places[0], place(old, OLD, 300, &[("2025-03-01", 300)]));
    let left = [("2025-10-10", 900), ("2026-01-10", -490)];
    assert_eq!(places[1], place(current, CURRENT, 410, &left));
    let movements: Vec<Uuid> = stock.exits.iter().map(|exit| exit.movement_id).collect();
    assert_eq!(movements, [again.id()]);
}

#[sqlx::test(migrations = false)]
async fn only_a_ticket_that_left_one_harvest_whole_is_an_old_exit(pool: PgPool) {
    let world = World::new(&pool).await;
    let (old, current) = world.harvests().await;
    let farm = Some(world.farm);
    world
        .stocked(farm, old, 300, "2025-03-01T12:00:00-03:00")
        .await;
    world
        .stocked(farm, current, 900, "2025-10-10T12:00:00-03:00")
        .await;
    let whole = Uuid::now_v7();
    world.posted(whole, &[(Some(current), 50)], DAY).await;
    let split = [(Some(old), 10), (Some(current), 20)];
    world.posted(Uuid::now_v7(), &split, DAY).await;
    world.posted(Uuid::now_v7(), &[(None, 40)], DAY).await;
    world.stocked(farm, current, -30, DAY).await;

    assert_eq!(world.exits_left().await, [whole]);
}

#[sqlx::test(migrations = false)]
async fn nothing_is_read_while_no_harvest_before_the_last_has_grain(pool: PgPool) {
    let world = World::new(&pool).await;
    let (old, current) = world.harvests().await;
    let joao = Some(Uuid::now_v7());
    world
        .stocked(joao, old, 100, "2025-03-01T12:00:00-03:00")
        .await;
    world
        .stocked(joao, old, -100, "2025-03-02T12:00:00-03:00")
        .await;
    world
        .stocked(joao, current, 900, "2025-10-10T12:00:00-03:00")
        .await;
    world.left(Uuid::now_v7(), joao, current, 500, DAY).await;

    assert_eq!(world.stock().await, OldExitStock::default());
}

#[sqlx::test(migrations = false)]
async fn another_company_a_removed_harvest_and_what_is_no_grain_are_left_out(pool: PgPool) {
    let world = World::new(&pool).await;
    let company_id = world.soybean.company_id();
    let elsewhere = World {
        soybean: soybean(Uuid::now_v7()),
        ..world.clone()
    };
    let residue = World {
        soybean: soybean_residue(company_id),
        ..world.clone()
    };
    stored(&pool, &[&elsewhere.soybean, &residue.soybean]).await;
    let (old, current) = world.harvests().await;
    let there = elsewhere.harvests().await;
    for (world, (old, current)) in [(&elsewhere, there), (&residue, (old, current))] {
        world
            .stocked(None, old, 300, "2025-03-01T12:00:00-03:00")
            .await;
        world
            .stocked(None, current, 900, "2025-10-10T12:00:00-03:00")
            .await;
        world.left(Uuid::now_v7(), None, current, 500, DAY).await;
    }

    assert_eq!(world.stock().await, OldExitStock::default());
    assert_eq!(elsewhere.exits_left().await.len(), 1);

    sqlx::query("UPDATE inventory.harvests SET deleted_at = now() WHERE id = $1")
        .bind(there.0)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(elsewhere.stock().await, OldExitStock::default());
}

/// To read the plans: `cargo test -p inventory the_reads_of_the_old_exits -- --ignored --nocapture`.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement, not a check"]
async fn the_reads_of_the_old_exits_with_80_000_loads(pool: PgPool) {
    let world = World::new(&pool).await;
    let (old, current) = world.harvests().await;
    for owner_id in [None, Some(world.farm)] {
        world.stocked(owner_id, old, 300, DAY).await;
        world.stocked(owner_id, current, 900, DAY).await;
    }
    world.loaded(Some(current)).await;

    for read in [DAYS, EXITS] {
        let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, BUFFERS) {read}"
        )))
        .bind(world.soybean.company_id())
        .bind(vec![world.soybean.id()])
        .fetch_all(&pool)
        .await
        .unwrap();
        println!("{}\n", plan.join("\n"));
    }
    let started = std::time::Instant::now();
    let OldExitStock { exits, places } = world.stock().await;
    println!("{} exits read in {:?}", exits.len(), started.elapsed());
    let started = std::time::Instant::now();
    let lines = examine(exits, &places, &Obstacles::default()).len();
    println!("{lines} lines counted in {:?}", started.elapsed());
}
