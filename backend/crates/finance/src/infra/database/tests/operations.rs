use std::str::FromStr;

use chrono::{Duration, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::InboxEntry;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    account, action, category, conflict, date, done, named_category, outbox_types, refusal,
    settings_read,
};
use crate::application::repositories::{
    Changes, FreightRepository, InputPurchaseRepository, OperationWriter, PurchaseRepository,
    Refusal, SaleRepository, SettingsRepository, TitleChange, TitleRepository,
    WithdrawalRepository, Write,
};
use crate::application::usecases::operations::{purchase_title, withdrawal_title_change};
use crate::application::usecases::snapshot;
use crate::enterprise::entities::{
    BoardPrice, Freight, FreightDraft, FreightPayment, InputPurchase, InputPurchaseDraft,
    InputPurchaseItem, Purchase, PurchaseDraft, Sale, SaleDraft, Settings, Settlement, SpotPrice,
    Transaction, TransactionDraft, Withdrawal,
};
use crate::enterprise::value_objects::{
    CommercialStatus, FreightMethod, FreightTerms, InputPurchaseStatus, SaleSource, SystemCategory,
    TitleKind, TitleOrigin, TransactionOrigin,
};
use crate::infra::database::{
    PgFreightRepository, PgInputPurchaseRepository, PgOperationWriter, PgPurchaseRepository,
    PgSaleRepository, PgSettingsRepository, PgTitleRepository, PgWithdrawalRepository,
};

fn purchase(company_id: Uuid) -> Purchase {
    Purchase::new(
        company_id,
        PurchaseDraft {
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            quantity: 21_600_000,
            purchased_on: date("2026-03-10"),
            harvest_id: None,
        },
        date("2026-03-10"),
        Utc::now(),
    )
    .unwrap()
}

fn board(company_id: Uuid, product_id: Uuid) -> BoardPrice {
    BoardPrice::new(
        company_id,
        product_id,
        Some(Utc::now() - Duration::hours(1)),
        5_900,
        Utc::now(),
    )
    .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_priced_purchase_is_saved_with_its_payable_its_event_and_its_lousa(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let company_id = Uuid::now_v7();
    let mut bought = purchase(company_id);
    let entry = board(company_id, bought.product_id());
    done(
        writer
            .commit(Changes {
                settings_read: settings_read(&pool, company_id).await,
                board_price: Some(entry.clone()),
                actions: vec![action(entry.id())],
                ..Changes::default()
            })
            .await,
    );
    bought
        .set_spot_price(Some(SpotPrice::new(entry.id(), 5_900, 200).unwrap()))
        .unwrap();
    let category_id = category(&pool, company_id, SystemCategory::GrainPurchase).await;
    let payable = purchase_title(&bought, "Milho", category_id, None, Utc::now())
        .unwrap()
        .unwrap();
    let event = shared_kernel::events::EventEnvelope::new(
        &shared_kernel::Caller::system(None),
        &shared_kernel::events::ProductPurged {
            product_id: Uuid::now_v7(),
            company_id,
        },
    );

    let applied = done(
        writer
            .commit(Changes {
                purchases: vec![Write::Insert(bought.clone())],
                titles: vec![TitleChange::Insert(payable)],
                actions: vec![action(bought.id())],
                events: vec![event],
                ..Changes::default()
            })
            .await,
    );

    assert!(applied);
    let stored = PgPurchaseRepository::new(pool.clone())
        .find(company_id, bought.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot::purchase(&stored), snapshot::purchase(&bought));
    let title = PgTitleRepository::new(pool.clone())
        .find_by_origin(company_id, TitleOrigin::Purchase(bought.id()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(title.amount(), 2_196_000);
    let mut types = outbox_types(&pool).await;
    types.sort();
    assert_eq!(
        types,
        vec![
            "ActionPerformed",
            "ActionPerformed",
            "ActionPerformed",
            "ActionPerformed",
            "ProductPurged"
        ]
    );
    assert!(conflict(
        writer
            .commit(Changes {
                settings_read: settings_read(&pool, company_id).await,
                board_price: Some(
                    BoardPrice::restore(
                        Uuid::now_v7(),
                        company_id,
                        entry.product_id(),
                        entry.effective_at(),
                        1,
                        Utc::now()
                    )
                    .unwrap()
                ),
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_missing_lousa_or_a_changed_status_writes_nothing(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let company_id = Uuid::now_v7();
    let mut bought = purchase(company_id);
    bought
        .set_spot_price(Some(SpotPrice::new(Uuid::now_v7(), 5_900, 0).unwrap()))
        .unwrap();
    assert_eq!(
        refusal(
            writer
                .commit(Changes {
                    purchases: vec![Write::Insert(bought.clone())],
                    actions: vec![action(Uuid::nil())],
                    ..Changes::default()
                })
                .await
        ),
        Some(Refusal::BoardPriceNotFound)
    );

    let pending = purchase(company_id);
    done(
        writer
            .commit(Changes {
                purchases: vec![Write::Insert(pending.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    let mut canceled = pending.clone();
    canceled.reject(false, "insufficient_stock");
    done(
        writer
            .commit(Changes {
                purchases: vec![Write::Update(canceled.clone(), CommercialStatus::Pending)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    assert!(conflict(
        writer
            .commit(Changes {
                purchases: vec![Write::Update(canceled, CommercialStatus::Pending)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.purchases")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let stored = PgPurchaseRepository::new(pool.clone())
        .find(company_id, pending.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (stored.status(), stored.rejection_code()),
        (CommercialStatus::Canceled, Some("insufficient_stock"))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_event_is_applied_once_and_a_movement_makes_one_sale(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let company_id = Uuid::now_v7();
    let inbox = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "finance.MovementRegistered",
    };
    let sale = |movement_id| {
        Sale::new(
            company_id,
            SaleDraft {
                movement_id,
                source: SaleSource::Exit,
                ticket_id: None,
                buyer_id: None,
                product_id: Uuid::now_v7(),
                quantity: 1_000,
                occurred_at: Utc::now(),
                harvest_id: None,
            },
            Utc::now(),
        )
        .unwrap()
    };
    let movement_id = Uuid::now_v7();
    let first = sale(movement_id);

    assert!(done(
        writer
            .commit(Changes {
                inbox: Some(inbox.clone()),
                sales: vec![Write::Insert(first.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    assert!(!done(
        writer
            .commit(Changes {
                inbox: Some(inbox),
                sales: vec![Write::Insert(sale(movement_id))],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    assert!(conflict(
        writer
            .commit(Changes {
                sales: vec![Write::Insert(sale(movement_id))],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));

    let sales = PgSaleRepository::new(pool.clone());
    assert_eq!(
        sales
            .find_by_movement(company_id, movement_id)
            .await
            .unwrap()
            .map(|s| s.id()),
        Some(first.id())
    );
    let mut priced = first.clone();
    priced
        .update(Some(Some(Uuid::now_v7())), Some(Some(7_000)))
        .unwrap();
    done(
        writer
            .commit(Changes {
                sales: vec![Write::Update(priced.clone(), CommercialStatus::Pending)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    assert_eq!(
        sales
            .find(company_id, first.id())
            .await
            .unwrap()
            .map(|s| snapshot::sale(&s)),
        Some(snapshot::sale(&priced))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn settings_and_withdrawals_are_written_together_with_the_withdrawal_version(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let settings = PgSettingsRepository::new(pool.clone());
    let withdrawals = PgWithdrawalRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    assert_eq!(
        settings.get(company_id, &action(company_id)).await.unwrap(),
        Settings::default_for(company_id)
    );
    let taken = Withdrawal::new(
        company_id,
        Uuid::now_v7(),
        None,
        Uuid::now_v7(),
        Uuid::now_v7(),
        18_000_000,
        Utc::now(),
        None,
    )
    .unwrap();
    done(
        writer
            .commit(Changes {
                settings_read: settings_read(&pool, company_id).await,
                withdrawals: vec![Write::Insert(taken.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    assert_eq!(withdrawals.pending(company_id).await.unwrap().len(), 1);

    let mut charged = taken.clone();
    charged.charge_fee(250).unwrap();
    let category_id = category(&pool, company_id, SystemCategory::DryingCleaningFee).await;
    let titles = withdrawal_title_change(&charged, None, "Milho", category_id, Utc::now()).unwrap();
    done(
        writer
            .commit(Changes {
                settings_read: settings_read(&pool, company_id).await,
                settings: Some(Settings::restore(company_id, 900, Some(250)).unwrap()),
                withdrawals: vec![Write::Update(charged.clone(), CommercialStatus::Pending)],
                titles: titles.into_iter().collect(),
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );

    assert_eq!(
        settings
            .get(company_id, &action(company_id))
            .await
            .unwrap()
            .drying_cleaning_fee_per_sack(),
        Some(250)
    );
    assert_eq!(
        withdrawals
            .find(company_id, taken.id())
            .await
            .unwrap()
            .map(|w| snapshot::withdrawal(&w)),
        Some(snapshot::withdrawal(&charged))
    );
    assert!(withdrawals.pending(company_id).await.unwrap().is_empty());
    assert_eq!(
        PgTitleRepository::new(pool.clone())
            .find_by_origin(company_id, TitleOrigin::Withdrawal(taken.id()))
            .await
            .unwrap()
            .map(|t| t.amount()),
        Some(75_000)
    );

    let mut repriced = charged.clone();
    repriced.charge_fee(300).unwrap();
    assert!(conflict(
        writer
            .commit(Changes {
                withdrawals: vec![Write::Update(repriced, CommercialStatus::Priced)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    assert_eq!(
        withdrawals
            .find(company_id, taken.id())
            .await
            .unwrap()
            .map(|w| (w.version(), w.charge().map(|c| c.fee_per_sack()))),
        Some((1, Some(250)))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_paid_input_purchase_settles_its_payable_in_the_same_transaction(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let company_id = Uuid::now_v7();
    let fuel = named_category(&pool, company_id, "Combustível").await;
    let cash = account(&pool, company_id, "Caixa", 0).await;
    let bought = InputPurchase::new(
        company_id,
        InputPurchaseDraft {
            supplier_id: Uuid::now_v7(),
            invoice_number: Some("10".into()),
            purchased_on: date("2026-03-09"),
            category_id: fuel.id(),
            items: vec![InputPurchaseItem::new(Uuid::now_v7(), 1_000, 650_000).unwrap()],
        },
        date("2026-03-10"),
        Utc::now(),
    )
    .unwrap();
    let mut title = crate::enterprise::entities::Title::new(
        company_id,
        crate::enterprise::entities::TitleDraft {
            kind: TitleKind::Payable,
            partner_id: bought.supplier_id(),
            description: bought.description(),
            category_id: fuel.id(),
            origin: TitleOrigin::InputPurchase(bought.id()),
            installments: vec![(date("2026-03-09"), 650_000)],
        },
        Utc::now(),
    )
    .unwrap();
    let settlement = Settlement::new(
        company_id,
        title.id(),
        title.kind().cash_direction(),
        1,
        cash.id(),
        650_000,
        0,
        0,
        date("2026-03-09"),
        Utc::now(),
    )
    .unwrap();
    title.settle(1, 650_000).unwrap();
    let transaction = Transaction::new(
        company_id,
        TransactionDraft {
            account_id: cash.id(),
            direction: TitleKind::Payable.cash_direction(),
            amount: 650_000,
            occurred_on: date("2026-03-09"),
            description: "Baixa".into(),
            origin: TransactionOrigin::Settlement(settlement.id()),
        },
        Utc::now(),
    )
    .unwrap();

    done(
        writer
            .commit(Changes {
                input_purchases: vec![Write::Insert(bought.clone())],
                titles: vec![TitleChange::Insert(title.clone())],
                settlements: vec![(settlement, transaction)],
                actions: vec![action(bought.id())],
                ..Changes::default()
            })
            .await,
    );

    let stored = PgInputPurchaseRepository::new(pool.clone())
        .find(company_id, bought.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        snapshot::input_purchase(&stored),
        snapshot::input_purchase(&bought)
    );
    let payable = PgTitleRepository::new(pool.clone())
        .find(company_id, title.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(payable.next_due_on(), None);
    let mut canceled = stored.clone();
    canceled.undo(true);
    done(
        writer
            .commit(Changes {
                input_purchases: vec![Write::Update(canceled, InputPurchaseStatus::Registered)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    assert_eq!(
        PgInputPurchaseRepository::new(pool.clone())
            .find(company_id, bought.id())
            .await
            .unwrap()
            .map(|p| p.status()),
        Some(InputPurchaseStatus::Reverted)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_freight_keeps_its_decimal_measure_and_a_stale_or_removed_one_is_not_updated(
    pool: PgPool,
) {
    let writer = PgOperationWriter::new(pool.clone());
    let freights = PgFreightRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let payment = FreightPayment::new(
        FreightMethod::PerKm,
        350,
        Some(Decimal::from_str("120.555").unwrap()),
        date("2026-03-20"),
    )
    .unwrap();
    let freight = Freight::new(
        company_id,
        FreightDraft {
            ticket_id: Some(Uuid::now_v7()),
            carrier_id: Uuid::now_v7(),
            terms: FreightTerms::Cif,
            company_pays: true,
            payment: Some(payment),
            informed_value: None,
        },
        Utc::now(),
    )
    .unwrap();
    done(
        writer
            .commit(Changes {
                freights: vec![Write::Insert(freight.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    let stored = freights
        .find(company_id, freight.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.payment().and_then(|p| p.measure()),
        Some(Decimal::from_str("120.555").unwrap())
    );
    assert_eq!(stored.payment().map(|p| p.value()), Some(42_194));

    let mut unpaid = stored.clone();
    unpaid
        .update(FreightDraft {
            company_pays: false,
            payment: None,
            informed_value: Some(10),
            ..stored.draft().clone()
        })
        .unwrap();
    done(
        writer
            .commit(Changes {
                freights: vec![Write::Update(unpaid.clone(), ())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    assert_eq!(
        freights.find(company_id, freight.id()).await.unwrap(),
        Some(unpaid.stored())
    );
    assert!(conflict(
        writer
            .commit(Changes {
                freights: vec![Write::Update(stored.clone(), ())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));

    let mut removed = unpaid.stored();
    removed.remove(Utc::now());
    done(
        writer
            .commit(Changes {
                freights: vec![Write::Update(removed.clone(), ())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    assert!(
        freights
            .find(company_id, freight.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(conflict(
        writer
            .commit(Changes {
                freights: vec![Write::Update(removed, ())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_write_without_an_action_is_refused(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let result = writer
        .commit(Changes {
            purchases: vec![Write::Insert(purchase(Uuid::now_v7()))],
            ..Changes::default()
        })
        .await;
    assert!(matches!(
        result,
        Err(shared_kernel::RepositoryError::Unexpected(_))
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.purchases")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_change_decided_on_other_settings_or_leaving_a_withdrawal_pending_writes_nothing(
    pool: PgPool,
) {
    let writer = PgOperationWriter::new(pool.clone());
    let settings = PgSettingsRepository::new(pool.clone());
    let withdrawals = PgWithdrawalRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let read = settings.get(company_id, &action(company_id)).await.unwrap();
    let pending = Withdrawal::new(
        company_id,
        Uuid::now_v7(),
        None,
        Uuid::now_v7(),
        Uuid::now_v7(),
        6_000_000,
        Utc::now(),
        None,
    )
    .unwrap();
    done(
        writer
            .commit(Changes {
                settings_read: Some(read.clone()),
                withdrawals: vec![Write::Insert(pending.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
    let markup = Settings::restore(company_id, 1_200, None).unwrap();
    done(
        writer
            .commit(Changes {
                settings_read: Some(read.clone()),
                settings: Some(markup.clone()),
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );

    assert!(conflict(
        writer
            .commit(Changes {
                settings_read: Some(read.clone()),
                settings: Some(Settings::restore(company_id, 1_000, Some(250)).unwrap()),
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    assert!(conflict(
        writer
            .commit(Changes {
                settings_read: Some(markup.clone()),
                settings: Some(Settings::restore(company_id, 1_200, Some(250)).unwrap()),
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));

    assert_eq!(
        settings.get(company_id, &action(company_id)).await.unwrap(),
        markup
    );
    assert_eq!(withdrawals.pending(company_id).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_lousa_leaving_a_sale_waiting_or_a_sale_missing_the_lousa_in_effect_writes_nothing(
    pool: PgPool,
) {
    let writer = PgOperationWriter::new(pool.clone());
    let settings = PgSettingsRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let product_id = Uuid::now_v7();
    let read = settings.get(company_id, &action(company_id)).await.unwrap();
    let transfer = |occurred_at| {
        Sale::new(
            company_id,
            SaleDraft {
                movement_id: Uuid::now_v7(),
                source: SaleSource::Transfer,
                ticket_id: None,
                buyer_id: Some(Uuid::now_v7()),
                product_id,
                quantity: 6_000_000,
                occurred_at,
                harvest_id: None,
            },
            Utc::now(),
        )
        .unwrap()
    };
    let waiting = transfer(Utc::now() - Duration::minutes(30));
    done(
        writer
            .commit(Changes {
                settings_read: Some(read.clone()),
                sales: vec![Write::Insert(waiting.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );

    let entry = board(company_id, product_id);
    assert!(conflict(
        writer
            .commit(Changes {
                settings_read: Some(read.clone()),
                board_price: Some(entry.clone()),
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    let mut priced = waiting.clone();
    priced
        .price_at_board(
            entry.id(),
            entry.price_per_sack(),
            read.withdrawal_markup_per_sack(),
        )
        .unwrap();
    done(
        writer
            .commit(Changes {
                settings_read: Some(read.clone()),
                board_price: Some(entry.clone()),
                sales: vec![Write::Update(priced, CommercialStatus::Pending)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );

    let unpriced = transfer(Utc::now());
    assert!(conflict(
        writer
            .commit(Changes {
                settings_read: Some(read.clone()),
                sales: vec![Write::Insert(unpriced.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    let mut at_lousa = unpriced;
    at_lousa
        .price_at_board(
            entry.id(),
            entry.price_per_sack(),
            read.withdrawal_markup_per_sack(),
        )
        .unwrap();
    done(
        writer
            .commit(Changes {
                settings_read: Some(read),
                sales: vec![Write::Insert(at_lousa)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_stale_sale_or_purchase_still_pending_is_not_updated(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let sales = PgSaleRepository::new(pool.clone());
    let purchases = PgPurchaseRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let sale = Sale::new(
        company_id,
        SaleDraft {
            movement_id: Uuid::now_v7(),
            source: SaleSource::Exit,
            ticket_id: None,
            buyer_id: None,
            product_id: Uuid::now_v7(),
            quantity: 6_000_000,
            occurred_at: Utc::now(),
            harvest_id: None,
        },
        Utc::now(),
    )
    .unwrap();
    let bought = purchase(company_id);
    done(
        writer
            .commit(Changes {
                sales: vec![Write::Insert(sale.clone())],
                purchases: vec![Write::Insert(bought.clone())],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );

    let buyer = Uuid::now_v7();
    let mut with_buyer = sale.clone();
    with_buyer.update(Some(Some(buyer)), None).unwrap();
    let mut unpriced = bought.clone();
    unpriced.set_spot_price(None).unwrap();
    done(
        writer
            .commit(Changes {
                sales: vec![Write::Update(with_buyer, CommercialStatus::Pending)],
                purchases: vec![Write::Update(unpriced.clone(), CommercialStatus::Pending)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await,
    );

    let mut with_price = sale.clone();
    with_price.update(None, Some(Some(6_000))).unwrap();
    assert!(conflict(
        writer
            .commit(Changes {
                sales: vec![Write::Update(with_price, CommercialStatus::Pending)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));
    assert!(conflict(
        writer
            .commit(Changes {
                purchases: vec![Write::Update(unpriced, CommercialStatus::Pending)],
                actions: vec![action(Uuid::nil())],
                ..Changes::default()
            })
            .await
    ));

    let stored = sales.find(company_id, sale.id()).await.unwrap().unwrap();
    assert_eq!(
        (stored.version(), stored.buyer_id(), stored.price_per_sack()),
        (1, Some(buyer), None)
    );
    assert_eq!(
        purchases
            .find(company_id, bought.id())
            .await
            .unwrap()
            .map(|p| p.version()),
        Some(1)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_priced_write_without_the_settings_it_read_is_refused(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let company_id = Uuid::now_v7();
    let product_id = Uuid::now_v7();
    let withdrawal = Withdrawal::new(
        company_id,
        Uuid::now_v7(),
        None,
        Uuid::now_v7(),
        product_id,
        6_000_000,
        Utc::now(),
        None,
    )
    .unwrap();
    let transfer = Sale::new(
        company_id,
        SaleDraft {
            movement_id: Uuid::now_v7(),
            source: SaleSource::Transfer,
            ticket_id: None,
            buyer_id: Some(Uuid::now_v7()),
            product_id,
            quantity: 6_000_000,
            occurred_at: Utc::now(),
            harvest_id: None,
        },
        Utc::now(),
    )
    .unwrap();
    let unpriced = [
        Changes {
            settings: Some(Settings::default_for(company_id)),
            ..Changes::default()
        },
        Changes {
            board_price: Some(board(company_id, product_id)),
            ..Changes::default()
        },
        Changes {
            withdrawals: vec![Write::Insert(withdrawal)],
            ..Changes::default()
        },
        Changes {
            sales: vec![Write::Insert(transfer)],
            ..Changes::default()
        },
    ];

    for changes in unpriced {
        let result = writer
            .commit(Changes {
                actions: vec![action(Uuid::nil())],
                ..changes
            })
            .await;
        assert!(matches!(
            result,
            Err(shared_kernel::RepositoryError::Unexpected(_))
        ));
    }
    let written: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM finance.withdrawals) + (SELECT count(*) FROM finance.sales)
              + (SELECT count(*) FROM finance.board_prices)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(written, 0);
}

fn taken(company_id: Uuid) -> Withdrawal {
    Withdrawal::new(
        company_id,
        Uuid::now_v7(),
        None,
        Uuid::now_v7(),
        Uuid::now_v7(),
        6_000_000,
        Utc::now(),
        None,
    )
    .unwrap()
}

async fn withdrawals_of(pool: &PgPool, company_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM finance.withdrawals WHERE company_id = $1")
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_pricing_change_waits_for_its_companys_settings_lock_and_conflicts_once_they_change(
    pool: PgPool,
) {
    let writer = std::sync::Arc::new(PgOperationWriter::new(pool.clone()));
    let settings = PgSettingsRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let other_company = Uuid::now_v7();
    let read = settings.get(company_id, &action(company_id)).await.unwrap();
    let other_read = settings
        .get(other_company, &action(other_company))
        .await
        .unwrap();
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.settings WHERE company_id = $1 FOR UPDATE")
        .bind(company_id)
        .execute(&mut *holder)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE finance.settings SET drying_cleaning_fee_per_sack = 300 WHERE company_id = $1",
    )
    .bind(company_id)
    .execute(&mut *holder)
    .await
    .unwrap();

    let waiting = tokio::spawn({
        let writer = writer.clone();
        let changes = Changes {
            settings_read: Some(read),
            withdrawals: vec![Write::Insert(taken(company_id))],
            actions: vec![action(Uuid::nil())],
            ..Changes::default()
        };
        async move { writer.commit(changes).await }
    });
    let other = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        writer.commit(Changes {
            settings_read: Some(other_read),
            withdrawals: vec![Write::Insert(taken(other_company))],
            actions: vec![action(Uuid::nil())],
            ..Changes::default()
        }),
    )
    .await
    .expect("another company's change must not wait for this company's lock");
    done(other);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!waiting.is_finished());
    holder.commit().await.unwrap();

    assert!(conflict(waiting.await.unwrap()));
    assert_eq!(withdrawals_of(&pool, company_id).await, 0);
    assert_eq!(withdrawals_of(&pool, other_company).await, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn two_settings_updates_decided_on_the_same_read_let_only_one_through(pool: PgPool) {
    let writer = PgOperationWriter::new(pool.clone());
    let settings = PgSettingsRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let read = settings.get(company_id, &action(company_id)).await.unwrap();
    let update = |markup| Changes {
        settings_read: Some(read.clone()),
        settings: Some(Settings::restore(company_id, markup, None).unwrap()),
        actions: vec![action(Uuid::nil())],
        ..Changes::default()
    };

    let (first, second) = tokio::join!(writer.commit(update(1_100)), writer.commit(update(1_200)));

    let results = [first, second];
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Ok(crate::application::repositories::Outcome::Done(true))))
            .count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(shared_kernel::RepositoryError::Conflict(_))))
            .count(),
        1
    );
    let stored = settings.get(company_id, &action(company_id)).await.unwrap();
    assert!([1_100, 1_200].contains(&stored.withdrawal_markup_per_sack()));
}
