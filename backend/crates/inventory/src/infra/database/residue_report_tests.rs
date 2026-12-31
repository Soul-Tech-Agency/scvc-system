//! EST-30: what the residue of the cleaning did in a period, read from the movements.
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_negative_tests::{settled, stored};
use super::movement_repository::PgMovementRepository;
use super::residue_setting_repository::PgResidueSettingRepository;
use super::testing::migrate;
use crate::application::repositories::traits::residue_setting_repository::{
    ResidueFigures, ResidueReport, ResidueSettingChange, ResidueSettingRepository,
};
use crate::application::usecases::fixtures::{date, soybean, soybean_residue};
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::entities::residue_setting::ResidueSetting;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

const SACK: i64 = 60_000;

fn moment(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// A company whose soybean leaves its residue in one product.
struct World {
    pool: PgPool,
    soybean: Product,
    residue: Product,
    joao: Uuid,
}

impl World {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let world = Self {
            pool: pool.clone(),
            soybean: soybean(company_id),
            residue: soybean_residue(company_id),
            joao: Uuid::now_v7(),
        };
        stored(pool, &[&world.soybean, &world.residue]).await;
        world.choose(Some(world.residue.id()), None).await;
        world
    }

    /// The product the soybean's residue goes into, and the one it went into before.
    async fn choose(&self, residue: Option<Uuid>, before: Option<Uuid>) {
        PgResidueSettingRepository::new(self.pool.clone())
            .save(
                self.residue.company_id(),
                &[ResidueSettingChange {
                    setting: ResidueSetting::restore(self.soybean.id(), residue),
                    expected_residue_product_id: before,
                }],
                &[],
            )
            .await
            .unwrap();
    }

    fn draft(&self, kind: MovementKind, origin: MovementOrigin, on: &str) -> MovementDraft {
        MovementDraft {
            company_id: self.residue.company_id(),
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

    async fn register(&self, draft: MovementDraft) -> Movement {
        self.save(&Movement::new(draft).unwrap()).await
    }

    async fn save(&self, movement: &Movement) -> Movement {
        let repository = PgMovementRepository::with_open_months(self.pool.clone());
        settled(&repository, movement).await
    }

    /// Sacks of residue into this owner's stock, or out of it, below zero; `None` is the company.
    async fn moved(&self, draft: MovementDraft, owner_id: Option<Uuid>, sacks: i64) -> Movement {
        let cost = if sacks > 0 {
            LineCost::Known(0)
        } else {
            LineCost::Average
        };
        let line = line(&self.residue, owner_id, sacks, cost);
        self.register(MovementDraft {
            lines: vec![line],
            ..draft
        })
        .await
    }

    async fn cleaned(&self, sacks: i64, on: &str) -> Movement {
        let origin = MovementOrigin::TicketResidue(Uuid::now_v7());
        self.moved(self.draft(MovementKind::Entry, origin, on), None, sacks)
            .await
    }

    async fn by_hand(&self, kind: MovementKind, sacks: i64, on: &str) -> Movement {
        self.moved(self.draft(kind, MovementOrigin::Manual, on), None, sacks)
            .await
    }

    async fn sold(&self, sacks: i64, on: &str) -> Movement {
        self.loaded(Some(Uuid::now_v7()), sacks, on).await
    }

    /// Sacks that left on the scale, to this buyer when its code was linked.
    async fn loaded(&self, buyer: Option<Uuid>, sacks: i64, on: &str) -> Movement {
        let origin = MovementOrigin::Ticket(Uuid::now_v7());
        let draft = MovementDraft {
            counterparty_id: buyer,
            ..self.draft(MovementKind::Exit, origin, on)
        };
        self.moved(draft, None, -sacks).await
    }

    /// Sacks of residue from the first owner to the second; `None` is the company.
    async fn transferred(
        &self,
        (origin, purpose): (MovementOrigin, TransferPurpose),
        (from, to): (Option<Uuid>, Option<Uuid>),
        sacks: i64,
        on: &str,
    ) -> Movement {
        self.register(MovementDraft {
            transfer_purpose: Some(purpose),
            lines: vec![
                line(&self.residue, from, -sacks, LineCost::Average),
                line(&self.residue, to, sacks, LineCost::FromOrigin),
            ],
            ..self.draft(MovementKind::Transfer, origin, on)
        })
        .await
    }

    async fn undo(&self, movement: &Movement, on: DateTime<Utc>) {
        self.save(&Movement::reversal(movement, on).unwrap()).await;
    }

    async fn report(&self, from: &str, to: &str) -> ResidueReport {
        PgResidueSettingRepository::new(self.pool.clone())
            .report(self.residue.company_id(), date(from), date(to))
            .await
            .unwrap()
    }

    /// The figures of the only product of the report.
    async fn figures(&self, from: &str, to: &str) -> ResidueFigures {
        let mut products = self.report(from, to).await.products;
        assert_eq!(products.len(), 1);
        products.remove(0)
    }

    fn nothing(&self) -> ResidueFigures {
        ResidueFigures {
            product_id: self.residue.id(),
            product_name: self.residue.name().to_string(),
            removed: false,
            opening: 0,
            produced: 0,
            bought: 0,
            sold: 0,
            donated: 0,
            without_buyer: 0,
            used: 0,
            corrections: 0,
            other: 0,
        }
    }

    /// What the company holds of the residue now, as the stock screen reads it.
    async fn held(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT COALESCE(sum(quantity), 0)::bigint FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND owner_id IS NULL",
        )
        .bind(self.residue.company_id())
        .bind(self.residue.id())
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn line(product: &Product, owner_id: Option<Uuid>, sacks: i64, cost: LineCost) -> MovementLine {
    MovementLine::new(
        product.company_id(),
        product.id(),
        owner_id,
        None,
        sacks * SACK,
        cost,
    )
}

#[sqlx::test(migrations = false)]
async fn produced_100_sold_60_and_used_10_leaves_30(pool: PgPool) {
    let world = World::new(&pool).await;
    world.cleaned(100, "2025-03-05T10:00:00-03:00").await;
    world.sold(60, "2025-03-10T10:00:00-03:00").await;
    world
        .by_hand(MovementKind::Exit, -10, "2025-03-12T10:00:00-03:00")
        .await;

    let report = world.report("2025-03-01", "2025-03-31").await;

    assert_eq!(
        report,
        ResidueReport {
            ever_produced: true,
            products: vec![ResidueFigures {
                produced: 100 * SACK,
                sold: 60 * SACK,
                used: 10 * SACK,
                ..world.nothing()
            }],
        }
    );
    assert_eq!(report.products[0].closing(), 30 * SACK);
    assert_eq!(world.held().await, 30 * SACK);
}

#[sqlx::test(migrations = false)]
async fn a_load_with_no_linked_buyer_is_neither_sold_nor_used(pool: PgPool) {
    let world = World::new(&pool).await;
    world.cleaned(100, "2025-03-05T10:00:00-03:00").await;
    world.sold(30, "2025-03-10T10:00:00-03:00").await;
    world.loaded(None, 20, "2025-03-11T10:00:00-03:00").await;
    world
        .by_hand(MovementKind::Exit, -5, "2025-03-12T10:00:00-03:00")
        .await;

    let figures = world.figures("2025-03-01", "2025-03-31").await;

    assert_eq!(
        figures,
        ResidueFigures {
            produced: 100 * SACK,
            sold: 30 * SACK,
            without_buyer: 20 * SACK,
            used: 5 * SACK,
            ..world.nothing()
        }
    );
    assert_eq!(figures.closing(), 45 * SACK);
    assert_eq!(world.held().await, 45 * SACK);
}

#[sqlx::test(migrations = false)]
async fn an_undone_sale_counts_in_no_period_even_with_its_reversal_in_another_month(pool: PgPool) {
    let world = World::new(&pool).await;
    world.cleaned(100, "2025-03-05T10:00:00-03:00").await;
    let sale = world.sold(60, "2025-03-10T10:00:00-03:00").await;
    world.undo(&sale, moment("2025-04-02T10:00:00-03:00")).await;

    assert_eq!(
        world.figures("2025-03-01", "2025-03-31").await,
        ResidueFigures {
            produced: 100 * SACK,
            ..world.nothing()
        }
    );
    assert_eq!(
        world.figures("2025-04-01", "2025-04-30").await,
        ResidueFigures {
            opening: 100 * SACK,
            ..world.nothing()
        }
    );
    assert_eq!(world.held().await, 100 * SACK);
}

#[sqlx::test(migrations = false)]
async fn an_entry_by_hand_or_an_undone_cleaning_is_not_production(pool: PgPool) {
    let world = World::new(&pool).await;
    world
        .by_hand(MovementKind::Entry, 40, "2025-03-05T10:00:00-03:00")
        .await;
    let cleaning = world.cleaned(5, "2025-03-06T10:00:00-03:00").await;
    world.undo(&cleaning, cleaning.occurred_at()).await;

    let report = world.report("2025-03-01", "2025-03-31").await;

    assert!(!report.ever_produced);
    assert_eq!(
        report.products,
        [ResidueFigures {
            bought: 40 * SACK,
            ..world.nothing()
        }]
    );
}

#[sqlx::test(migrations = false)]
async fn a_movement_at_23h30_is_of_that_day_in_brasilia(pool: PgPool) {
    let world = World::new(&pool).await;
    world.cleaned(3, "2025-02-28T23:30:00-03:00").await;
    world.cleaned(5, "2025-03-31T23:30:00-03:00").await;

    let expected = |opening: i64, produced: i64| ResidueFigures {
        opening: opening * SACK,
        produced: produced * SACK,
        ..world.nothing()
    };
    assert_eq!(
        world.figures("2025-03-01", "2025-03-31").await,
        expected(3, 5)
    );
    assert_eq!(
        world.figures("2025-03-31", "2025-03-31").await,
        expected(3, 5)
    );
    assert_eq!(
        world.figures("2025-04-01", "2025-04-30").await,
        expected(8, 0)
    );
    assert_eq!(
        world.figures("2025-02-28", "2025-03-30").await,
        expected(0, 3)
    );
}

#[sqlx::test(migrations = false)]
async fn a_partners_residue_and_another_company_are_left_out(pool: PgPool) {
    let world = World::new(&pool).await;
    let other = World::new(&pool).await;
    let on = "2025-03-05T10:00:00-03:00";
    world.cleaned(100, on).await;
    let partners = world.draft(MovementKind::Entry, MovementOrigin::Manual, on);
    world.moved(partners, Some(world.joao), 70).await;
    other.cleaned(90, on).await;

    for (company, sacks) in [(&world, 100), (&other, 90)] {
        assert_eq!(
            company.report("2025-03-01", "2025-03-31").await.products,
            [ResidueFigures {
                produced: sacks * SACK,
                ..company.nothing()
            }]
        );
    }
}

#[sqlx::test(migrations = false)]
async fn each_way_in_and_out_has_its_line_and_what_fits_nowhere_has_its_own(pool: PgPool) {
    let world = World::new(&pool).await;
    let other = World::new(&pool).await;
    let (own, joao) = (None, Some(world.joao));
    let on = "2025-03-05T10:00:00-03:00";
    let debt = || MovementOrigin::GrainDebtAction(Uuid::now_v7());
    world
        .by_hand(MovementKind::Entry, 1_000, "2025-02-05T10:00:00-03:00")
        .await;
    world.cleaned(100, on).await;
    world.by_hand(MovementKind::Entry, 20, on).await;
    world.sold(60, on).await;
    world
        .transferred((debt(), TransferPurpose::Sale), (own, joao), 5, on)
        .await;
    world
        .transferred((debt(), TransferPurpose::DebtWaived), (own, joao), 3, on)
        .await;
    let purchase = MovementOrigin::Purchase(Uuid::now_v7());
    world
        .transferred((purchase, TransferPurpose::Purchase), (joao, own), 2, on)
        .await;
    let correction = (MovementOrigin::Manual, TransferPurpose::Correction);
    world.transferred(correction, (joao, own), 1, on).await;
    world.by_hand(MovementKind::Exit, -10, on).await;
    world.by_hand(MovementKind::Loss, -4, on).await;
    world.by_hand(MovementKind::Adjustment, 7, on).await;
    world.by_hand(MovementKind::Adjustment, -2, on).await;
    world
        .register(MovementDraft {
            lines: vec![
                line(&world.residue, own, -9, LineCost::Average),
                line(&other.residue, own, 9, LineCost::FromOrigin),
            ],
            ..world.draft(MovementKind::Transfer, MovementOrigin::Manual, on)
        })
        .await;

    let figures = world.figures("2025-03-01", "2025-03-31").await;

    assert_eq!(
        figures,
        ResidueFigures {
            opening: 1_000 * SACK,
            produced: 100 * SACK,
            bought: 22 * SACK,
            sold: 65 * SACK,
            donated: 3 * SACK,
            used: 14 * SACK,
            corrections: 6 * SACK,
            other: -9 * SACK,
            ..world.nothing()
        }
    );
    assert_eq!(figures.closing(), 1_037 * SACK);
    assert_eq!(world.held().await, figures.closing());
    assert_eq!(
        other.figures("2025-03-01", "2025-03-31").await.other,
        9 * SACK
    );
}

/// Numbers that look random and are the same in every run, so that a failure repeats.
struct Dice(u64);

impl Dice {
    fn below(&mut self, sides: u32) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((self.0 >> 33) % u64::from(sides)).unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn the_parts_of_random_movements_always_add_up_to_the_balance(pool: PgPool) {
    let world = World::new(&pool).await;
    let (own, joao) = (None, Some(world.joao));
    let start = "2025-01-01T00:00:00-03:00";
    world.by_hand(MovementKind::Entry, 9_000, start).await;
    let correction = (MovementOrigin::Manual, TransferPurpose::Correction);
    world
        .transferred(correction, (own, joao), 4_000, start)
        .await;
    let mut dice = Dice(20_261_231);
    for _ in 0..80 {
        let sacks = 1 + dice.below(40);
        let on = format!(
            "2025-{:02}-{:02}T{:02}:30:00-03:00",
            1 + dice.below(6),
            1 + dice.below(28),
            dice.below(24)
        );
        let movement = match dice.below(11) {
            0 | 1 => world.cleaned(sacks, &on).await,
            2 => world.by_hand(MovementKind::Entry, sacks, &on).await,
            3 => world.sold(sacks, &on).await,
            4 => world.by_hand(MovementKind::Exit, -sacks, &on).await,
            5 => world.by_hand(MovementKind::Loss, -sacks, &on).await,
            6 => world.by_hand(MovementKind::Adjustment, sacks, &on).await,
            7 => world.by_hand(MovementKind::Adjustment, -sacks, &on).await,
            8 => {
                let debt = MovementOrigin::GrainDebtAction(Uuid::now_v7());
                world
                    .transferred((debt, TransferPurpose::DebtWaived), (own, joao), sacks, &on)
                    .await
            }
            9 => world.loaded(None, sacks, &on).await,
            _ => {
                let purchase = MovementOrigin::Purchase(Uuid::now_v7());
                world
                    .transferred(
                        (purchase, TransferPurpose::Purchase),
                        (joao, own),
                        sacks,
                        &on,
                    )
                    .await
            }
        };
        // A debt is undone together with its action, which these movements don't have.
        let is_debt = matches!(movement.origin(), MovementOrigin::GrainDebtAction(_));
        if !is_debt && dice.below(3) == 0 {
            world.undo(&movement, shared_kernel::now()).await;
        }
    }

    let first = world.figures("2025-01-01", "2025-03-14").await;
    let second = world.figures("2025-03-15", "2025-06-30").await;
    let both = world.figures("2025-01-01", "2025-06-30").await;

    assert_eq!(first.opening, 0);
    assert_eq!(second.opening, first.closing());
    assert_eq!(second.closing(), world.held().await);
    assert_eq!(
        both,
        ResidueFigures {
            produced: first.produced + second.produced,
            bought: first.bought + second.bought,
            sold: first.sold + second.sold,
            donated: first.donated + second.donated,
            without_buyer: first.without_buyer + second.without_buyer,
            used: first.used + second.used,
            corrections: first.corrections + second.corrections,
            ..world.nothing()
        }
    );
    assert_eq!(both.closing(), second.closing());
}

#[sqlx::test(migrations = false)]
async fn a_product_shows_while_it_receives_residue_and_later_only_with_a_figure(pool: PgPool) {
    let world = World::new(&pool).await;
    let empty = world.report("2025-03-01", "2025-03-31").await;
    world.cleaned(10, "2025-03-05T10:00:00-03:00").await;
    world.sold(10, "2025-03-10T10:00:00-03:00").await;
    world.choose(None, Some(world.residue.id())).await;
    sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
        .bind(world.residue.id())
        .execute(&pool)
        .await
        .unwrap();

    let march = world.report("2025-03-01", "2025-03-31").await;
    let april = world.report("2025-04-01", "2025-04-30").await;

    assert!(!empty.ever_produced);
    assert_eq!(empty.products, [world.nothing()]);
    assert_eq!(
        march.products,
        [ResidueFigures {
            removed: true,
            produced: 10 * SACK,
            sold: 10 * SACK,
            ..world.nothing()
        }]
    );
    assert!(april.ever_produced);
    assert!(april.products.is_empty());
}
