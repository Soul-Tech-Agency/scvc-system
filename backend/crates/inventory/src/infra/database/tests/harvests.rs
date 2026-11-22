use chrono::Utc;
use shared_kernel::PageRequest;
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, done, refusal, registered, saved_harvest, saved_product, single};
use crate::application::repositories::Refusal;
use crate::application::repositories::{HarvestCost, HarvestFilter, HarvestRepository};
use crate::enterprise::entities::harvest::tests::{date, soybean_2025};
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::enterprise::entities::{Harvest, Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::{Crop, MovementOrigin};
use crate::infra::database::PgHarvestRepository;

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_overlapping_harvest_of_the_same_crop_is_refused(pool: PgPool) {
    let repository = PgHarvestRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let first = saved_harvest(&pool, soybean_2025(company_id)).await;
    let overlap = Harvest::new(
        company_id,
        "Soja B",
        Crop::Soybean,
        date("2026-04-30"),
        date("2026-06-30"),
    )
    .unwrap();
    let corn = Harvest::new(
        company_id,
        "Milho",
        Crop::Corn,
        date("2025-10-01"),
        date("2026-02-01"),
    )
    .unwrap();
    let other_company = soybean_2025(Uuid::now_v7());

    assert_eq!(
        refusal(repository.register(&overlap, &action(overlap.id())).await),
        Some(Refusal::HarvestOverlap)
    );
    done(repository.register(&corn, &action(corn.id())).await);
    done(
        repository
            .register(&other_company, &action(other_company.id()))
            .await,
    );
    let mut moved = first.clone();
    moved
        .update("Soja 2025/26", date("2025-09-01"), date("2026-05-31"))
        .unwrap();
    done(repository.update(&moved, &action(moved.id())).await);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_overlapping_registers_let_only_one_in(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let tasks: Vec<_> = (0..4)
        .map(|n| {
            let pool = pool.clone();
            tokio::spawn(async move {
                let harvest = Harvest::new(
                    company_id,
                    &format!("Soja {n}"),
                    Crop::Soybean,
                    date("2026-01-01"),
                    date("2026-06-30"),
                )
                .unwrap();
                PgHarvestRepository::new(pool)
                    .register(&harvest, &action(harvest.id()))
                    .await
            })
        })
        .collect();

    let mut ok = 0;
    for task in tasks {
        if matches!(
            task.await.unwrap(),
            Ok(crate::application::repositories::Outcome::Done(()))
        ) {
            ok += 1;
        }
    }

    assert_eq!(ok, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn lists_by_crop_and_date_newest_first(pool: PgPool) {
    let repository = PgHarvestRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let soybean = saved_harvest(&pool, soybean_2025(company_id)).await;
    let corn = saved_harvest(
        &pool,
        Harvest::new(
            company_id,
            "Milho",
            Crop::Corn,
            date("2026-02-01"),
            date("2026-07-31"),
        )
        .unwrap(),
    )
    .await;
    let page = PageRequest::new(None, None).unwrap();

    let all = repository
        .list(company_id, &HarvestFilter::default(), &page)
        .await
        .unwrap();
    let on_date = repository
        .list(
            company_id,
            &HarvestFilter {
                crop: None,
                date: Some(date("2026-06-01")),
                ids: None,
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(all.items, vec![corn.clone(), soybean]);
    assert_eq!(on_date.items, vec![corn]);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn remove_purge_and_costs_follow_the_movements(pool: PgPool) {
    let repository = PgHarvestRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let mut harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    let grain = saved_product(&pool, soybean(company_id)).await;
    let fuel = saved_product(&pool, diesel(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            None,
            Some(harvest.id()),
            1_000,
            0,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            3_000_000,
            1_830_000,
        ),
    )
    .await;
    let exit = Movement::new(
        MovementDraft {
            company_id,
            kind: MovementKind::Exit,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: Some(harvest.id()),
            occurred_at: Utc::now() - chrono::Duration::minutes(1),
            grain: false,
            lines: vec![MovementLine::new(
                1,
                company_id,
                fuel.id(),
                None,
                None,
                -1_200_000,
                0,
            )],
        },
        Utc::now(),
    )
    .unwrap();
    registered(&pool, exit).await;
    harvest.remove(Utc::now());

    let costs = repository.costs(company_id, harvest.id()).await.unwrap();
    let removed = repository.remove(&harvest, &action(harvest.id())).await;
    let purged = repository.purge(&harvest, &action(harvest.id())).await;

    assert_eq!(
        costs,
        vec![HarvestCost {
            product_id: fuel.id(),
            quantity: 1_200_000,
            cost: 732_000
        }]
    );
    assert_eq!(refusal(removed), Some(Refusal::HarvestHasStock));
    assert_eq!(refusal(purged), Some(Refusal::HarvestInUse));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_unused_harvest_is_purged(pool: PgPool) {
    let repository = PgHarvestRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;

    done(repository.purge(&harvest, &action(harvest.id())).await);

    assert!(
        repository
            .find_including_removed(company_id, harvest.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_name_taken_by_a_concurrent_register_is_name_in_use(pool: PgPool) {
    let repository = PgHarvestRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    saved_harvest(&pool, soybean_2025(company_id)).await;
    let same_name = Harvest::new(
        company_id,
        "Soja 2025/26",
        Crop::Corn,
        date("2030-01-01"),
        date("2030-02-01"),
    )
    .unwrap();

    let result = repository
        .register(&same_name, &action(same_name.id()))
        .await;

    assert_eq!(refusal(result), Some(Refusal::HarvestNameInUse));
}
