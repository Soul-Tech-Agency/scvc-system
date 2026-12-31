use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};
use shared_kernel::events::{
    FieldApplicationItem, FieldApplicationStockRejected, FieldApplicationStockRequested,
    HarvestClosed, HarvestSurplus, HarvestSurplusRecorded, HarvestSurplusRejected, InboxEntry,
    InputPurchaseItem, InputPurchaseRegistered, PurchaseRegistered, PurchaseRejected,
    TicketStockPosted, TicketStockRejected, TicketStockRequested, TicketStockReversalRejected,
    TicketStockReversalRequested, TicketStockReversed,
};
use shared_kernel::period_lock::hold_periods;
use shared_kernel::value_objects::{MovementKind, TicketStockKind, TransferPurpose};
use uuid::Uuid;

use super::delivered::{World, world};
use super::*;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    AcceptedByFinance, MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::fixtures::{harvest, urea};
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::{MovementOrigin, OriginKind};
use crate::infra::database::testing::action;

fn november() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()
}

/// 23:59 of 30/11 in Brasília, already December in UTC.
fn last_minute() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 2, 59, 0).unwrap()
}

fn december() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 3, 0, 0).unwrap()
}

fn dated(world: &World, kind: TicketStockKind, at: DateTime<Utc>) -> TicketStockRequested {
    TicketStockRequested {
        occurred_at: at,
        ..world.ticket(kind, 1_000)
    }
}

#[sqlx::test(migrations = false)]
async fn a_ticket_of_a_closed_month_is_refused_and_one_of_the_next_minute_is_posted(pool: PgPool) {
    let world = world(pool).await;
    world.closed_months.close(world.company_id, november());
    let own = |ticket: TicketStockRequested| TicketStockRequested {
        owner_id: None,
        ..ticket
    };
    let refused = [
        dated(&world, TicketStockKind::Entry, last_minute()),
        dated(&world, TicketStockKind::Exit, last_minute()),
        own(dated(&world, TicketStockKind::Entry, last_minute())),
        own(dated(&world, TicketStockKind::Exit, last_minute())),
    ];
    let entry = dated(&world, TicketStockKind::Entry, december());

    for ticket in &refused {
        world.deliver(ticket).await;
    }
    world.deliver(&entry).await;

    let rejected = world.published::<TicketStockRejected>().await;
    assert_eq!(
        rejected
            .iter()
            .map(|event| (event.ticket_id, event.code.as_str()))
            .collect::<Vec<_>>(),
        refused
            .iter()
            .map(|ticket| (ticket.ticket_id, "period_closed"))
            .collect::<Vec<_>>()
    );
    let posted = world.published::<TicketStockPosted>().await;
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].ticket_id, entry.ticket_id);
    assert_eq!(world.movements().await.total, 1);
}

#[sqlx::test(migrations = false)]
async fn a_sem_safra_ticket_of_a_closed_month_is_refused_like_any_other(pool: PgPool) {
    let world = world(pool).await;
    world.closed_months.close(world.company_id, november());

    world
        .deliver(&TicketStockRequested {
            without_harvest: true,
            ..dated(&world, TicketStockKind::Entry, last_minute())
        })
        .await;

    let rejected = world.published::<TicketStockRejected>().await;
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "period_closed");
    assert_eq!(world.movements().await.total, 0);
}

#[sqlx::test(migrations = false)]
async fn a_farms_own_fertilizer_leaving_in_a_closed_month_waits_for_the_month_first(pool: PgPool) {
    let mut world = world(pool).await;
    let urea = urea(world.company_id);
    PgProductRepository::new(world.pool.clone())
        .register(&urea, &action(urea.id()))
        .await
        .unwrap();
    world.subscribers = subscribers(
        world.pool.clone(),
        Arc::new(FakePartnerDirectory::default()),
        Arc::new(FakeCompanyDirectory::default().farm(world.company_id)),
        Arc::new(FakeUndoCheck::default()),
        world.closed_months.clone(),
        Arc::new(FakeHarvestClosingDirectory::default()),
    );
    world.closed_months.close(world.company_id, november());
    let exit = |at| TicketStockRequested {
        product_id: urea.id(),
        owner_id: None,
        ..dated(&world, TicketStockKind::Exit, at)
    };

    world.deliver(&exit(last_minute())).await;
    world.deliver(&exit(december())).await;

    let mut codes: Vec<String> = world
        .published::<TicketStockRejected>()
        .await
        .into_iter()
        .map(|event| event.code)
        .collect();
    codes.sort();
    assert_eq!(codes, ["application_required", "period_closed"]);
    assert_eq!(world.movements().await.total, 0);
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_in_another_company_refuses_nothing_here(pool: PgPool) {
    let world = world(pool).await;
    world.closed_months.close(Uuid::now_v7(), november());

    world
        .deliver(&dated(&world, TicketStockKind::Entry, last_minute()))
        .await;

    assert_eq!(world.published::<TicketStockPosted>().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_over_three_harvests_in_a_closed_month_writes_none_of_its_exits(pool: PgPool) {
    let mut world = world(pool).await;
    let harvests = PgHarvestRepository::new(world.pool.clone());
    for (name, start, end) in [
        ("Soja 2023/24", "2023-09-01", "2024-04-30"),
        ("Soja 2024/25", "2024-09-01", "2025-04-30"),
        ("Soja 2025/26", "2025-09-01", "2026-04-30"),
    ] {
        let harvest = harvest(world.company_id, name, Crop::Soybean, start, end);
        harvests
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        world
            .deliver(&TicketStockRequested {
                harvest_id: Some(harvest.id()),
                ..world.ticket(TicketStockKind::Entry, 500)
            })
            .await;
    }
    world.subscribers = subscribers_with(
        world.pool.clone(),
        Arc::new(FakePartnerDirectory::default().with(
            world.company_id,
            world.joao,
            "João da Silva",
        )),
        Arc::new(FakeCompanyDirectory::default()),
        Arc::new(FakeUndoCheck::default()),
        world.closed_months.clone(),
        Arc::new(FakeHarvestClosingDirectory::default()),
        OutboundHarvest::OldestFirst,
    );
    world.closed_months.close(world.company_id, november());

    world
        .deliver(&dated(&world, TicketStockKind::Exit, last_minute()))
        .await;

    let rejected = world.published::<TicketStockRejected>().await;
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "period_closed");
    assert_eq!(world.movements().await.total, 3);
}

#[sqlx::test(migrations = false)]
async fn the_reversal_of_a_ticket_of_a_closed_month_is_refused_until_it_is_reopened(pool: PgPool) {
    let world = world(pool).await;
    let entry = dated(&world, TicketStockKind::Entry, last_minute());
    world.deliver(&entry).await;
    let posted = world.published::<TicketStockPosted>().await.remove(0);
    world.closed_months.close(world.company_id, november());

    let undo = TicketStockReversalRequested {
        residue_movement_id: None,
        ticket_id: entry.ticket_id,
        company_id: world.company_id,
        movement_id: posted.movement_id,
    };

    world.deliver(&undo).await;

    let refused = world.published::<TicketStockReversalRejected>().await;
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].code, "period_closed");
    assert!(world.published::<TicketStockReversed>().await.is_empty());
    assert_eq!(world.movements().await.total, 1);

    world.closed_months.reopen(world.company_id, november());
    world.deliver(&undo).await;

    assert_eq!(world.published::<TicketStockReversed>().await.len(), 1);
    let dates: Vec<DateTime<Utc>> =
        sqlx::query_scalar("SELECT occurred_at FROM inventory.movements ORDER BY created_at, id")
            .fetch_all(&world.pool)
            .await
            .unwrap();
    assert_eq!(dates, [last_minute(), last_minute()]);
}

#[sqlx::test(migrations = false)]
async fn a_grain_purchase_accepted_before_its_month_closed_enters_once(pool: PgPool) {
    let world = world(pool).await;
    world
        .deliver(&dated(&world, TicketStockKind::Entry, last_minute()))
        .await;
    world.closed_months.close(world.company_id, november());

    world
        .deliver(&PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id: world.company_id,
            producer_id: world.joao,
            product_id: world.soybean.id(),
            harvest_id: None,
            quantity: 600,
            occurred_at: last_minute(),
            fiscal_invoice_id: None,
        })
        .await;

    assert!(world.published::<PurchaseRejected>().await.is_empty());
    assert_eq!(world.movements().await.total, 2);
    assert_eq!(world.balance(&world.soybean, None).await, (600, 0));
    assert_eq!(
        world.balance(&world.soybean, Some(world.joao)).await,
        (400, 0)
    );
}

#[sqlx::test(migrations = false)]
async fn an_input_purchase_accepted_before_its_month_closed_enters_once(pool: PgPool) {
    let world = world(pool).await;
    world.closed_months.close(world.company_id, november());

    world
        .deliver(&InputPurchaseRegistered {
            input_purchase_id: Uuid::now_v7(),
            input_receipt_id: None,
            company_id: world.company_id,
            occurred_at: last_minute(),
            items: vec![InputPurchaseItem {
                product_id: world.diesel.id(),
                quantity: 2_000_000,
                cost: 1_200_000,
            }],
        })
        .await;

    assert_eq!(world.movements().await.total, 1);
    assert_eq!(
        world.balance(&world.diesel, None).await,
        (2_000_000, 1_200_000)
    );
}

#[sqlx::test(migrations = false)]
async fn a_harvest_surplus_accepted_before_its_month_closed_enters_once(pool: PgPool) {
    let world = world(pool).await;
    let harvest = harvest(
        world.company_id,
        "Soja 2025/26",
        Crop::Soybean,
        "2025-09-01",
        "2026-04-30",
    );
    PgHarvestRepository::new(world.pool.clone())
        .register(&harvest, &action(harvest.id()))
        .await
        .unwrap();
    world.closed_months.close(world.company_id, november());

    world
        .deliver(&HarvestClosed {
            closing_id: Uuid::now_v7(),
            company_id: world.company_id,
            harvest_id: harvest.id(),
            occurred_at: last_minute(),
            surplus: vec![HarvestSurplus {
                product_id: world.soybean.id(),
                quantity: 700,
                ticket_ids: vec![Uuid::now_v7()],
            }],
        })
        .await;

    assert!(world.published::<HarvestSurplusRejected>().await.is_empty());
    assert_eq!(world.published::<HarvestSurplusRecorded>().await.len(), 1);
    assert_eq!(world.movements().await.total, 1);
}

#[sqlx::test(migrations = false)]
async fn only_the_movements_of_the_accepted_event_pass_a_closed_month(pool: PgPool) {
    let world = world(pool).await;
    world.closed_months.close(world.company_id, november());
    let repository = PgMovementRepository::new(world.pool.clone(), world.closed_months.clone());
    let kinds = [
        OriginKind::Manual,
        OriginKind::Ticket,
        OriginKind::TicketResidue,
        OriginKind::Purchase,
        OriginKind::InputPurchase,
        OriginKind::HarvestClosing,
        OriginKind::FieldApplication,
    ];
    let line = |owner_id: Option<Uuid>, quantity: i64| {
        MovementLine::new(
            world.company_id,
            world.soybean.id(),
            owner_id,
            None,
            quantity,
            LineCost::Known(0),
        )
    };
    let records = |_: &[Movement], _: &[NegativeBalance]| MovementRecords {
        actions: vec![action(world.company_id)],
        events: Vec::new(),
    };

    for (accepted, passes) in [
        (AcceptedByFinance::Purchase, OriginKind::Purchase),
        (AcceptedByFinance::InputPurchase, OriginKind::InputPurchase),
        (
            AcceptedByFinance::HarvestClosing,
            OriginKind::HarvestClosing,
        ),
    ] {
        for kind in kinds {
            let entry = Movement::new(MovementDraft {
                company_id: world.company_id,
                kind: match kind {
                    OriginKind::Purchase => MovementKind::Transfer,
                    OriginKind::HarvestClosing => MovementKind::Adjustment,
                    OriginKind::FieldApplication => MovementKind::Exit,
                    _ => MovementKind::Entry,
                },
                origin: MovementOrigin::new(kind, (kind != OriginKind::Manual).then(Uuid::now_v7))
                    .unwrap(),
                transfer_purpose: (kind == OriginKind::Purchase)
                    .then_some(TransferPurpose::Purchase),
                reason: Some("Sobra".to_string()),
                counterparty_id: None,
                used_in_harvest_id: None,
                occurred_at: last_minute(),
                lines: match kind {
                    OriginKind::Purchase => {
                        vec![line(Some(world.joao), -1_000), line(None, 1_000)]
                    }
                    OriginKind::FieldApplication => vec![line(None, -1_000)],
                    _ => vec![line(None, 1_000)],
                },
            })
            .unwrap();
            let entries = std::slice::from_ref(&entry);
            let inbox = InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "inventory.test",
            };

            let registered = repository
                .register_accepted(accepted, entries, &inbox, &records)
                .await
                .unwrap();
            let checked = repository.register(entries, None, &records).await;

            assert_eq!(
                matches!(registered, Registration::Registered(..)),
                kind == passes,
                "{accepted:?} {kind:?}"
            );
            if kind != passes {
                assert!(matches!(registered, Registration::PeriodClosed(_)));
            }
            assert!(matches!(checked, Ok(Registration::PeriodClosed(_))));
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_field_application_of_a_closed_month_is_refused(pool: PgPool) {
    let world = world(pool).await;
    let harvest = harvest(
        world.company_id,
        "Soja 2025/26",
        Crop::Soybean,
        "2025-09-01",
        "2026-04-30",
    );
    PgHarvestRepository::new(world.pool.clone())
        .register(&harvest, &action(harvest.id()))
        .await
        .unwrap();
    world
        .deliver(&InputPurchaseRegistered {
            input_purchase_id: Uuid::now_v7(),
            input_receipt_id: None,
            company_id: world.company_id,
            occurred_at: last_minute() - Days::new(1),
            items: vec![InputPurchaseItem {
                product_id: world.diesel.id(),
                quantity: 2_000_000,
                cost: 1_200_000,
            }],
        })
        .await;
    world.closed_months.close(world.company_id, november());

    world
        .deliver(&FieldApplicationStockRequested {
            application_id: Uuid::now_v7(),
            company_id: world.company_id,
            harvest_id: harvest.id(),
            occurred_at: last_minute(),
            items: vec![FieldApplicationItem {
                product_id: world.diesel.id(),
                quantity: 1_000,
            }],
        })
        .await;

    let rejected = world.published::<FieldApplicationStockRejected>().await;
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "period_closed");
    assert_eq!(world.movements().await.total, 1);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_that_meets_a_close_waits_for_it_and_is_refused(pool: PgPool) {
    let world = world(pool).await;
    let ticket = dated(&world, TicketStockKind::Entry, last_minute());
    let mut close = world.pool.begin().await.unwrap();
    hold_periods(&mut close, &[(world.company_id, november())])
        .await
        .unwrap();

    let posting = world.deliver(&ticket);
    let closing = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND NOT granted
                   AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
            )
            .fetch_one(&world.pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        world.closed_months.close(world.company_id, november());
        close.commit().await.unwrap();
    };
    tokio::join!(posting, closing);

    let rejected = world.published::<TicketStockRejected>().await;
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "period_closed");
    assert_eq!(world.movements().await.total, 0);
}

#[sqlx::test(migrations = false)]
async fn a_close_that_meets_a_ticket_waits_for_the_end_of_its_write(pool: PgPool) {
    let world = world(pool).await;
    let blocked = harvest(
        world.company_id,
        "Soja 2025/26",
        Crop::Soybean,
        "2025-09-01",
        "2026-04-30",
    );
    PgHarvestRepository::new(world.pool.clone())
        .register(&blocked, &action(blocked.id()))
        .await
        .unwrap();
    let ticket = TicketStockRequested {
        harvest_id: Some(blocked.id()),
        ..dated(&world, TicketStockKind::Entry, last_minute())
    };
    let mut holder = world.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM inventory.harvests WHERE id = $1 FOR UPDATE")
        .bind(blocked.id())
        .execute(&mut *holder)
        .await
        .unwrap();

    let posting = world.deliver(&ticket);
    let closing = async {
        let key = shared_kernel::period_lock::period_key(world.company_id, november());
        loop {
            let free: bool =
                sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1, 0))")
                    .bind(&key)
                    .fetch_one(&world.pool)
                    .await
                    .unwrap();
            if !free {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        holder.commit().await.unwrap();
        let mut close = world.pool.begin().await.unwrap();
        hold_periods(&mut close, &[(world.company_id, november())])
            .await
            .unwrap();
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM inventory.movements")
            .fetch_one(&mut *close)
            .await
            .unwrap()
    };
    let ((), seen_by_the_close) = tokio::join!(posting, closing);

    assert_eq!(seen_by_the_close, 1);
}
