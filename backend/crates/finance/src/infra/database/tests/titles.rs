use chrono::Utc;
use shared_kernel::PageRequest;
use sqlx::PgPool;
use uuid::Uuid;

use super::{account, action, conflict, date, done, title};
use crate::application::repositories::{
    CategoryRepository, DueTotal, DueTotals, SettlementFilter, SettlementRepository, TitleChange,
    TitleFilter, TitleRepository, TitleTotals, TransactionFilter, TransactionRepository,
};
use crate::enterprise::entities::{Settlement, Transaction, TransactionDraft};
use crate::enterprise::value_objects::{
    CashDirection, TitleOrigin, TitleStatusFilter, TransactionOrigin,
};
use crate::infra::database::{
    PgCategoryRepository, PgSettlementRepository, PgTitleRepository, PgTransactionRepository,
};

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_title_is_saved_with_its_installments_and_its_version(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let stored = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-03-01", 200), ("2026-02-01", 100)],
    )
    .await;
    assert_eq!(stored.amount(), 300);
    assert_eq!(stored.installments()[0].due_on(), date("2026-02-01"));
    assert_eq!(stored.version(), 0);

    let mut changed = stored.clone();
    changed
        .replace_installments(vec![(date("2026-04-01"), 300)])
        .unwrap();
    done(
        titles
            .save(&TitleChange::Update(changed), &action(stored.id()))
            .await,
    );
    let reloaded = titles.find(company_id, stored.id()).await.unwrap().unwrap();
    assert_eq!((reloaded.version(), reloaded.installments().len()), (1, 1));
    let next_due: Option<chrono::NaiveDate> =
        sqlx::query_scalar("SELECT next_due_on FROM finance.titles WHERE id = $1")
            .bind(stored.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(next_due, Some(date("2026-04-01")));

    assert!(conflict(
        titles
            .save(&TitleChange::Update(stored.clone()), &action(stored.id()))
            .await
    ));
    assert!(
        titles
            .find(Uuid::now_v7(), stored.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn one_live_title_per_origin(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let origin = TitleOrigin::Sale(Uuid::now_v7());
    let first = title(&pool, company_id, origin, &[("2026-03-01", 200)]).await;
    let mut second = first.clone();
    second.update_details(Some("Outro"), None).unwrap();
    let duplicate = crate::enterprise::entities::Title::new(
        company_id,
        crate::enterprise::entities::TitleDraft {
            kind: first.kind(),
            partner_id: first.partner_id(),
            description: "Dup".into(),
            category_id: first.category_id(),
            origin,
            installments: vec![(date("2026-03-01"), 1)],
        },
        Utc::now(),
    )
    .unwrap();
    assert!(conflict(
        titles
            .save(&TitleChange::Insert(duplicate.clone()), &action(first.id()))
            .await
    ));

    let mut removed = first.clone();
    removed.discard(Utc::now()).unwrap();
    done(
        titles
            .save(&TitleChange::Remove(removed), &action(first.id()))
            .await,
    );
    done(
        titles
            .save(&TitleChange::Insert(duplicate.clone()), &action(first.id()))
            .await,
    );
    assert_eq!(
        titles
            .find_by_origin(company_id, origin)
            .await
            .unwrap()
            .map(|t| t.id()),
        Some(duplicate.id())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_list_orders_by_next_due_date_and_filters(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let late = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-05-01", 10)],
    )
    .await;
    let early = title(
        &pool,
        company_id,
        TitleOrigin::Freight(Uuid::now_v7()),
        &[("2026-01-01", 10)],
    )
    .await;
    let mut paid = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-02-01", 10)],
    )
    .await;
    paid.settle(1, 10).unwrap();
    done(
        titles
            .save(&TitleChange::Update(paid.clone()), &action(paid.id()))
            .await,
    );
    let page = |filter: TitleFilter| {
        let titles = &titles;
        async move {
            titles
                .list(
                    company_id,
                    &filter,
                    date("2026-03-01"),
                    &PageRequest::new(None, None).unwrap(),
                )
                .await
                .unwrap()
                .items
                .into_iter()
                .map(|t| t.id())
                .collect::<Vec<_>>()
        }
    };

    assert_eq!(
        page(TitleFilter::default()).await,
        vec![early.id(), late.id(), paid.id()]
    );
    assert_eq!(
        page(TitleFilter {
            status: Some(TitleStatusFilter::Overdue),
            ..TitleFilter::default()
        })
        .await,
        vec![early.id()]
    );
    assert_eq!(
        page(TitleFilter {
            status: Some(TitleStatusFilter::Settled),
            ..TitleFilter::default()
        })
        .await,
        vec![paid.id()]
    );
    assert_eq!(
        page(TitleFilter {
            origin: Some("manual"),
            ..TitleFilter::default()
        })
        .await,
        vec![late.id(), paid.id()]
    );
    assert_eq!(
        page(TitleFilter {
            origin: Some("freight"),
            origin_id: early.origin().origin_id(),
            ..TitleFilter::default()
        })
        .await,
        vec![early.id()]
    );
    assert_eq!(
        page(TitleFilter {
            origin_id: Some(Uuid::now_v7()),
            ..TitleFilter::default()
        })
        .await,
        Vec::<Uuid>::new()
    );
    assert_eq!(
        page(TitleFilter {
            due_from: Some(date("2026-04-01")),
            ..TitleFilter::default()
        })
        .await,
        vec![late.id()]
    );
    assert_eq!(
        page(TitleFilter {
            ids: Some(vec![paid.id(), late.id(), Uuid::now_v7()]),
            ..TitleFilter::default()
        })
        .await,
        vec![late.id(), paid.id()]
    );
    assert_eq!(
        page(TitleFilter {
            ids: Some(vec![late.id(), paid.id()]),
            status: Some(TitleStatusFilter::Settled),
            ..TitleFilter::default()
        })
        .await,
        vec![paid.id()]
    );
    let other = title(
        &pool,
        Uuid::now_v7(),
        TitleOrigin::Manual,
        &[("2026-01-01", 10)],
    )
    .await;
    let mut removed = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-01-01", 10)],
    )
    .await;
    removed.discard(Utc::now()).unwrap();
    done(
        titles
            .save(&TitleChange::Remove(removed.clone()), &action(removed.id()))
            .await,
    );
    assert_eq!(
        page(TitleFilter {
            ids: Some(vec![other.id(), removed.id(), early.id()]),
            ..TitleFilter::default()
        })
        .await,
        vec![early.id()]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_settlement_and_its_estorno_keep_the_title_and_the_money_together(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let settlements = PgSettlementRepository::new(pool.clone());
    let transactions = PgTransactionRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let cash = account(&pool, company_id, "Caixa", 0).await;
    let stored = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-02-01", 1_000)],
    )
    .await;

    let settlement = Settlement::new(
        company_id,
        stored.id(),
        stored.kind().cash_direction(),
        1,
        cash.id(),
        1_000,
        50,
        0,
        date("2026-02-05"),
        Utc::now(),
    )
    .unwrap();
    let transaction = Transaction::new(
        company_id,
        TransactionDraft {
            account_id: cash.id(),
            direction: stored.kind().cash_direction(),
            amount: settlement.total(),
            occurred_on: date("2026-02-05"),
            description: "Baixa".into(),
            origin: TransactionOrigin::Settlement(settlement.id()),
        },
        Utc::now(),
    )
    .unwrap();
    let mut settled = stored.clone();
    settled.settle(1, 1_000).unwrap();
    done(
        settlements
            .register(
                &settlement,
                &transaction,
                &settled,
                &action(settlement.id()),
            )
            .await,
    );
    assert!(conflict(
        settlements
            .register(
                &settlement,
                &transaction,
                &settled,
                &action(settlement.id())
            )
            .await
    ));

    let reloaded = titles.find(company_id, stored.id()).await.unwrap().unwrap();
    assert_eq!(
        (
            reloaded.settled(),
            reloaded.version(),
            reloaded.next_due_on()
        ),
        (1_000, 1, None)
    );
    assert_eq!(
        transactions
            .find_by_origin(company_id, TransactionOrigin::Settlement(settlement.id()))
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        settlements
            .find(company_id, settlement.id())
            .await
            .unwrap()
            .map(|s| s.direction()),
        Some(CashDirection::Out)
    );
    let of_category = transactions
        .list(
            company_id,
            &TransactionFilter {
                category_id: Some(stored.category_id()),
                ..TransactionFilter::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(of_category.total, 1);
    assert_eq!(
        of_category.items[0].category_id(),
        Some(stored.category_id())
    );
    assert_eq!(
        transactions
            .find(company_id, transaction.id())
            .await
            .unwrap()
            .and_then(|t| t.category_id()),
        Some(stored.category_id())
    );
    assert_eq!(
        transactions
            .list(
                company_id,
                &TransactionFilter {
                    category_id: Some(Uuid::now_v7()),
                    ..TransactionFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .total,
        0
    );
    assert_eq!(
        settlements
            .list(
                company_id,
                &SettlementFilter {
                    title_id: Some(stored.id()),
                    ..SettlementFilter::default()
                },
                &PageRequest::new(None, None).unwrap()
            )
            .await
            .unwrap()
            .total,
        1
    );

    let mut estorno = settlement.clone();
    estorno.remove(Utc::now());
    let mut gone = transaction.clone();
    gone.remove(Utc::now());
    let mut reopened = reloaded.clone();
    reopened.unsettle(1, 1_000).unwrap();
    done(
        settlements
            .remove(&estorno, Some(&gone), &reopened, &action(settlement.id()))
            .await,
    );
    let reopened = titles.find(company_id, stored.id()).await.unwrap().unwrap();
    assert_eq!((reopened.settled(), reopened.version()), (0, 2));
    assert!(
        transactions
            .find_by_origin(company_id, TransactionOrigin::Settlement(settlement.id()))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        settlements
            .find(company_id, settlement.id())
            .await
            .unwrap()
            .is_none()
    );

    let removed = titles
        .find_including_removed(company_id, stored.id())
        .await
        .unwrap()
        .unwrap();
    done(titles.purge(&removed, &action(stored.id())).await);
    let left: i64 = sqlx::query_scalar("SELECT (SELECT count(*) FROM finance.settlements) + (SELECT count(*) FROM finance.transactions WHERE origin = 'settlement')")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_report_sums_due_and_done_per_category(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let cash = account(&pool, company_id, "Caixa", 0).await;
    let stored = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-02-10", 1_000), ("2026-03-10", 500)],
    )
    .await;
    let settlement = Settlement::new(
        company_id,
        stored.id(),
        stored.kind().cash_direction(),
        1,
        cash.id(),
        400,
        10,
        5,
        date("2026-02-11"),
        Utc::now(),
    )
    .unwrap();
    let transaction = Transaction::new(
        company_id,
        TransactionDraft {
            account_id: cash.id(),
            direction: stored.kind().cash_direction(),
            amount: settlement.total(),
            occurred_on: date("2026-02-11"),
            description: "Baixa".into(),
            origin: TransactionOrigin::Settlement(settlement.id()),
        },
        Utc::now(),
    )
    .unwrap();
    let mut settled = stored.clone();
    settled.settle(1, 400).unwrap();
    done(
        PgSettlementRepository::new(pool.clone())
            .register(
                &settlement,
                &transaction,
                &settled,
                &action(settlement.id()),
            )
            .await,
    );
    done(
        PgTransactionRepository::new(pool.clone())
            .register(
                &[Transaction::new(
                    company_id,
                    TransactionDraft {
                        account_id: cash.id(),
                        direction: stored.kind().cash_direction(),
                        amount: 70,
                        occurred_on: date("2026-02-20"),
                        description: "Frete avulso".into(),
                        origin: TransactionOrigin::Manual(stored.category_id()),
                    },
                    Utc::now(),
                )
                .unwrap()],
                &action(cash.id()),
            )
            .await,
    );

    let report = PgCategoryRepository::new(pool.clone())
        .report(company_id, date("2026-02-01"), date("2026-02-28"))
        .await
        .unwrap();
    let freight = report
        .iter()
        .find(|t| t.category.id() == stored.category_id())
        .unwrap();
    assert_eq!((freight.due, freight.done), (1_000, 475));
    assert_eq!(report.len(), 11);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_settled_title_is_updated_and_a_settlement_needs_its_installment(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let settlements = PgSettlementRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let cash = account(&pool, company_id, "Caixa", 0).await;
    let stored = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-02-01", 1_000), ("2026-03-01", 1_000)],
    )
    .await;
    let settlement = Settlement::new(
        company_id,
        stored.id(),
        stored.kind().cash_direction(),
        1,
        cash.id(),
        1_000,
        0,
        0,
        date("2026-02-05"),
        Utc::now(),
    )
    .unwrap();
    let transaction = Transaction::new(
        company_id,
        TransactionDraft {
            account_id: cash.id(),
            direction: stored.kind().cash_direction(),
            amount: settlement.total(),
            occurred_on: date("2026-02-05"),
            description: "Baixa".into(),
            origin: TransactionOrigin::Settlement(settlement.id()),
        },
        Utc::now(),
    )
    .unwrap();
    let mut settled = stored.clone();
    settled.settle(1, 1_000).unwrap();
    done(
        settlements
            .register(
                &settlement,
                &transaction,
                &settled,
                &action(settlement.id()),
            )
            .await,
    );

    let mut renamed = titles.find(company_id, stored.id()).await.unwrap().unwrap();
    renamed
        .update_details(Some("Outra descrição"), None)
        .unwrap();
    done(
        titles
            .save(&TitleChange::Update(renamed), &action(stored.id()))
            .await,
    );

    let reloaded = titles.find(company_id, stored.id()).await.unwrap().unwrap();
    assert_eq!(
        (
            reloaded.description(),
            reloaded.settled(),
            reloaded.version()
        ),
        ("Outra descrição", 1_000, 2)
    );
    assert!(
        settlements
            .find(company_id, settlement.id())
            .await
            .unwrap()
            .is_some()
    );
    let dangling = sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount, settled_on, created_at)
         VALUES ($1, $2, $3, 9, $4, 1, 0, 0, '2026-02-05', now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(stored.id())
    .bind(cash.id())
    .execute(&pool)
    .await;
    assert!(dangling.is_err());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_receivable_baixa_is_in_and_follows_its_title_category(pool: PgPool) {
    use crate::enterprise::entities::{Title, TitleDraft};
    use crate::enterprise::value_objects::{SystemCategory, TitleKind};

    let titles = PgTitleRepository::new(pool.clone());
    let settlements = PgSettlementRepository::new(pool.clone());
    let transactions = PgTransactionRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let cash = account(&pool, company_id, "Caixa", 0).await;
    let sale_category = super::category(&pool, company_id, SystemCategory::GrainSale).await;
    let fee_category = super::category(&pool, company_id, SystemCategory::DryingCleaningFee).await;
    let receivable = Title::new(
        company_id,
        TitleDraft {
            kind: TitleKind::Receivable,
            partner_id: Uuid::now_v7(),
            description: "Venda".into(),
            category_id: sale_category,
            origin: TitleOrigin::Manual,
            installments: vec![(date("2026-02-01"), 1_000)],
        },
        Utc::now(),
    )
    .unwrap();
    done(
        titles
            .save(
                &TitleChange::Insert(receivable.clone()),
                &action(receivable.id()),
            )
            .await,
    );
    let stored = titles
        .find(company_id, receivable.id())
        .await
        .unwrap()
        .unwrap();
    let settlement = Settlement::new(
        company_id,
        stored.id(),
        stored.kind().cash_direction(),
        1,
        cash.id(),
        1_000,
        0,
        0,
        date("2026-02-05"),
        Utc::now(),
    )
    .unwrap();
    let transaction = Transaction::new(
        company_id,
        TransactionDraft {
            account_id: cash.id(),
            direction: stored.kind().cash_direction(),
            amount: settlement.total(),
            occurred_on: date("2026-02-05"),
            description: "Baixa".into(),
            origin: TransactionOrigin::Settlement(settlement.id()),
        },
        Utc::now(),
    )
    .unwrap();
    let mut settled = stored.clone();
    settled.settle(1, 1_000).unwrap();
    done(
        settlements
            .register(
                &settlement,
                &transaction,
                &settled,
                &action(settlement.id()),
            )
            .await,
    );
    let mut recategorized = titles.find(company_id, stored.id()).await.unwrap().unwrap();
    recategorized
        .update_details(None, Some(fee_category))
        .unwrap();
    done(
        titles
            .save(&TitleChange::Update(recategorized), &action(stored.id()))
            .await,
    );
    let page = PageRequest::new(None, None).unwrap();
    let by_category = |category_id: Uuid| {
        let transactions = &transactions;
        let page = &page;
        async move {
            transactions
                .list(
                    company_id,
                    &TransactionFilter {
                        category_id: Some(category_id),
                        ..TransactionFilter::default()
                    },
                    page,
                )
                .await
                .unwrap()
        }
    };

    let listed = settlements
        .list(
            company_id,
            &SettlementFilter {
                title_id: Some(stored.id()),
                ..SettlementFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let found = transactions
        .find(company_id, transaction.id())
        .await
        .unwrap()
        .unwrap();
    let under_fee = by_category(fee_category).await;
    let under_sale = by_category(sale_category).await;

    assert_eq!(listed.items[0].direction(), CashDirection::In);
    assert_eq!(found.direction(), CashDirection::In);
    assert_eq!(found.category_id(), Some(fee_category));
    assert_eq!(under_fee.total, 1);
    assert_eq!(under_fee.items[0].id(), transaction.id());
    assert_eq!(under_sale.total, 0);
    let stored_column: Option<Uuid> =
        sqlx::query_scalar("SELECT category_id FROM finance.transactions WHERE id = $1")
            .bind(transaction.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored_column, None);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_summary_sums_what_is_still_owed_by_due_date_and_kind(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let today = date("2026-11-23");
    let until = date("2026-11-30");
    title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[
            ("2026-10-01", 1_000),
            ("2026-11-22", 500),
            ("2026-11-23", 250),
            ("2026-11-24", 100),
            ("2026-11-30", 50),
            ("2026-12-01", 9_999),
        ],
    )
    .await;
    let mut partial = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-11-20", 1_000), ("2026-11-23", 300)],
    )
    .await;
    partial.settle(1, 400).unwrap();
    partial.settle(2, 300).unwrap();
    done(
        titles
            .save(&TitleChange::Update(partial.clone()), &action(partial.id()))
            .await,
    );
    let mut removed = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-11-23", 7_000)],
    )
    .await;
    removed.discard(Utc::now()).unwrap();
    done(
        titles
            .save(&TitleChange::Remove(removed.clone()), &action(removed.id()))
            .await,
    );
    title(
        &pool,
        Uuid::now_v7(),
        TitleOrigin::Manual,
        &[("2026-11-22", 123)],
    )
    .await;
    let receivable = crate::enterprise::entities::Title::new(
        company_id,
        crate::enterprise::entities::TitleDraft {
            kind: crate::enterprise::value_objects::TitleKind::Receivable,
            partner_id: Uuid::now_v7(),
            description: "Venda".into(),
            category_id: partial.category_id(),
            origin: TitleOrigin::Manual,
            installments: vec![(date("2026-11-23"), 800), (date("2026-11-25"), 200)],
        },
        Utc::now(),
    )
    .unwrap();
    done(
        titles
            .save(
                &TitleChange::Insert(receivable.clone()),
                &action(receivable.id()),
            )
            .await,
    );

    let totals = titles.summarize(company_id, today, until).await.unwrap();
    let empty = titles
        .summarize(Uuid::now_v7(), today, until)
        .await
        .unwrap();

    assert_eq!(
        totals.payable,
        DueTotals {
            overdue: DueTotal {
                count: 3,
                amount: 2_100
            },
            due_today: DueTotal {
                count: 1,
                amount: 250
            },
            next_7_days: DueTotal {
                count: 2,
                amount: 150
            },
        }
    );
    assert_eq!(
        totals.receivable,
        DueTotals {
            overdue: DueTotal::default(),
            due_today: DueTotal {
                count: 1,
                amount: 800
            },
            next_7_days: DueTotal {
                count: 1,
                amount: 200
            },
        }
    );
    assert_eq!(empty, TitleTotals::default());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn ids_page_through_the_matches_and_count_only_them(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let first = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-01-01", 10)],
    )
    .await;
    let second = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-02-01", 10)],
    )
    .await;
    let third = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-03-01", 10)],
    )
    .await;
    title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2025-12-01", 10)],
    )
    .await;
    let filter = TitleFilter {
        ids: Some(vec![third.id(), first.id(), second.id(), first.id()]),
        ..TitleFilter::default()
    };
    let read = |page: u32| {
        let titles = &titles;
        let filter = &filter;
        async move {
            titles
                .list(
                    company_id,
                    filter,
                    date("2026-03-01"),
                    &PageRequest::new(Some(page), Some(2)).unwrap(),
                )
                .await
                .unwrap()
        }
    };

    let one = read(1).await;
    let two = read(2).await;
    let none = titles
        .list(
            company_id,
            &TitleFilter {
                ids: Some(Vec::new()),
                ..TitleFilter::default()
            },
            date("2026-03-01"),
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(one.total, 3);
    assert_eq!(
        one.items.iter().map(|t| t.id()).collect::<Vec<_>>(),
        vec![first.id(), second.id()]
    );
    assert_eq!(
        two.items.iter().map(|t| t.id()).collect::<Vec<_>>(),
        vec![third.id()]
    );
    assert_eq!(none.total, 0);
    assert!(none.items.is_empty());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_summary_skips_settled_installments_before_the_next_due_one(pool: PgPool) {
    let titles = PgTitleRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let today = date("2026-11-23");
    let until = date("2026-11-30");
    let mut moving = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[
            ("2026-11-01", 1_000),
            ("2026-11-23", 300),
            ("2026-11-30", 200),
        ],
    )
    .await;
    moving.settle(1, 1_000).unwrap();
    moving.settle(3, 50).unwrap();
    done(
        titles
            .save(&TitleChange::Update(moving.clone()), &action(moving.id()))
            .await,
    );
    let mut paid = title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-11-20", 400)],
    )
    .await;
    paid.settle(1, 400).unwrap();
    done(
        titles
            .save(&TitleChange::Update(paid.clone()), &action(paid.id()))
            .await,
    );
    title(
        &pool,
        company_id,
        TitleOrigin::Manual,
        &[("2026-12-01", 900), ("2027-01-01", 900)],
    )
    .await;
    title(
        &pool,
        company_id,
        TitleOrigin::Freight(Uuid::now_v7()),
        &[("2026-11-22", 70)],
    )
    .await;

    let totals = titles.summarize(company_id, today, until).await.unwrap();

    assert_eq!(
        totals.payable,
        DueTotals {
            overdue: DueTotal {
                count: 1,
                amount: 70
            },
            due_today: DueTotal {
                count: 1,
                amount: 300
            },
            next_7_days: DueTotal {
                count: 1,
                amount: 150
            },
        }
    );
    assert_eq!(totals.receivable, DueTotals::default());
}
