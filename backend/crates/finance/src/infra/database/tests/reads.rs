use chrono::{Duration, Utc};
use shared_kernel::PageRequest;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, date, done, refusal, settings_read};
use crate::application::repositories::{
    BoardPriceFilter, BoardPriceRepository, Changes, CommercialFilter, InputPurchaseFilter,
    InputPurchaseRepository, OperationWriter, PurchaseRepository, Refusal, SaleRepository,
    WithdrawalRepository, Write,
};
use crate::enterprise::entities::{
    BoardPrice, InputPurchase, InputPurchaseDraft, InputPurchaseItem, Purchase, PurchaseDraft,
    Sale, SaleDraft, SpotPrice, Withdrawal,
};
use crate::enterprise::value_objects::{CommercialStatus, SaleSource};
use crate::infra::database::{
    PgBoardPriceRepository, PgInputPurchaseRepository, PgOperationWriter, PgPurchaseRepository,
    PgSaleRepository, PgWithdrawalRepository,
};

fn page() -> PageRequest {
    PageRequest::new(None, None).unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_lousa_in_effect_and_its_history(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let boards = PgBoardPriceRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let product_id = Uuid::now_v7();
    let now = Utc::now();
    let old = BoardPrice::new(
        company_id,
        product_id,
        Some(now - Duration::hours(5)),
        5_800,
        now,
    )
    .unwrap();
    let new = BoardPrice::new(
        company_id,
        product_id,
        Some(now - Duration::hours(1)),
        5_900,
        now,
    )
    .unwrap();
    let other = BoardPrice::new(
        company_id,
        Uuid::now_v7(),
        Some(now - Duration::hours(3)),
        7_000,
        now,
    )
    .unwrap();
    for entry in [&old, &new, &other] {
        done(
            writer
                .commit(Changes {
                    settings_read: settings_read(&pool, company_id).await,
                    board_price: Some(entry.clone()),
                    actions: vec![action(Uuid::nil())],
                    ..Changes::default()
                })
                .await,
        );
    }

    assert_eq!(
        boards
            .in_effect(company_id, product_id, now - Duration::hours(2))
            .await
            .unwrap()
            .map(|b| b.id()),
        Some(old.id())
    );
    assert_eq!(
        boards
            .in_effect(company_id, product_id, now - Duration::hours(6))
            .await
            .unwrap(),
        None
    );
    let history = boards
        .list(
            company_id,
            &BoardPriceFilter {
                product_id: Some(product_id),
                ..BoardPriceFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    assert_eq!(
        history.items.iter().map(|b| b.id()).collect::<Vec<_>>(),
        vec![new.id(), old.id()]
    );
    let in_effect = boards
        .list(
            company_id,
            &BoardPriceFilter {
                in_effect_at: Some(now - Duration::hours(2)),
                ..BoardPriceFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    assert_eq!(in_effect.total, 2);

    let mut bought = Purchase::new(
        company_id,
        PurchaseDraft {
            producer_id: Uuid::now_v7(),
            product_id,
            quantity: 60_000,
            purchased_on: date("2026-03-10"),
            harvest_id: None,
        },
        date("2026-03-10"),
        now,
    )
    .unwrap();
    bought
        .set_spot_price(Some(SpotPrice::new(old.id(), 5_800, 0).unwrap()))
        .unwrap();
    done(
        writer
            .commit(Changes {
                purchases: vec![Write::Insert(bought)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    assert_eq!(
        refusal(boards.remove(&old, &action(old.id())).await),
        Some(Refusal::BoardPriceInUse)
    );
    done(boards.remove(&new, &action(new.id())).await);
    assert!(boards.find(company_id, new.id()).await.unwrap().is_none());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn commercial_lists_filter_and_order_by_date(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let product_id = Uuid::now_v7();
    let purchase = |on: &str| {
        Purchase::new(
            company_id,
            PurchaseDraft {
                producer_id: producer,
                product_id,
                quantity: 1_000,
                purchased_on: date(on),
                harvest_id: None,
            },
            date("2026-12-31"),
            Utc::now(),
        )
        .unwrap()
    };
    let (march, may) = (purchase("2026-03-01"), purchase("2026-05-01"));
    let sale = Sale::new(
        company_id,
        SaleDraft {
            movement_id: Uuid::now_v7(),
            source: SaleSource::Transfer,
            ticket_id: None,
            buyer_id: Some(producer),
            product_id,
            quantity: 1_000,
            occurred_at: Utc::now() - Duration::hours(1),
            harvest_id: None,
        },
        Utc::now(),
    )
    .unwrap();
    let withdrawal = Withdrawal::new(
        company_id,
        Uuid::now_v7(),
        None,
        producer,
        product_id,
        1_000,
        Utc::now(),
        None,
    )
    .unwrap();
    let input = InputPurchase::new(
        company_id,
        InputPurchaseDraft {
            supplier_id: producer,
            invoice_number: None,
            purchased_on: date("2026-03-01"),
            category_id: super::category(
                &pool,
                company_id,
                crate::enterprise::value_objects::SystemCategory::Freight,
            )
            .await,
            items: vec![InputPurchaseItem::new(product_id, 1, 10).unwrap()],
        },
        date("2026-12-31"),
        Utc::now(),
    )
    .unwrap();
    done(
        writer
            .commit(Changes {
                settings_read: settings_read(&pool, company_id).await,
                purchases: vec![Write::Insert(march.clone()), Write::Insert(may.clone())],
                sales: vec![Write::Insert(sale.clone())],
                withdrawals: vec![Write::Insert(withdrawal.clone())],
                input_purchases: vec![Write::Insert(input.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );

    let purchases = PgPurchaseRepository::new(pool.clone());
    let all = purchases
        .list(
            company_id,
            &CommercialFilter {
                partner_id: Some(producer),
                ..CommercialFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    assert_eq!(
        all.items.iter().map(|p| p.id()).collect::<Vec<_>>(),
        vec![may.id(), march.id()]
    );
    let april = purchases
        .list(
            company_id,
            &CommercialFilter {
                from: Some(date("2026-04-01")),
                status: Some(CommercialStatus::Pending),
                ..CommercialFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    assert_eq!(april.total, 1);

    let sales = PgSaleRepository::new(pool.clone());
    assert_eq!(
        sales
            .list(
                company_id,
                &CommercialFilter {
                    partner_id: Some(producer),
                    ..CommercialFilter::default()
                },
                &page()
            )
            .await
            .unwrap()
            .total,
        1
    );
    assert_eq!(
        sales
            .waiting_for_board(company_id, product_id, Utc::now() - Duration::hours(2))
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        sales
            .waiting_for_board(company_id, product_id, Utc::now())
            .await
            .unwrap()
            .is_empty()
    );

    let withdrawals = PgWithdrawalRepository::new(pool.clone());
    assert_eq!(
        withdrawals
            .list(
                company_id,
                &CommercialFilter {
                    product_id: Some(product_id),
                    ..CommercialFilter::default()
                },
                &page()
            )
            .await
            .unwrap()
            .total,
        1
    );
    assert_eq!(
        withdrawals
            .find_by_movement(company_id, withdrawal.movement_id())
            .await
            .unwrap()
            .map(|w| w.id()),
        Some(withdrawal.id())
    );

    let inputs = PgInputPurchaseRepository::new(pool.clone());
    assert_eq!(
        inputs
            .list(
                company_id,
                &InputPurchaseFilter {
                    product_id: Some(product_id),
                    ..InputPurchaseFilter::default()
                },
                &page()
            )
            .await
            .unwrap()
            .total,
        1
    );
    assert_eq!(
        inputs
            .list(Uuid::now_v7(), &InputPurchaseFilter::default(), &page())
            .await
            .unwrap()
            .total,
        0
    );
}
