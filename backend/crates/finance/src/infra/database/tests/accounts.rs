use chrono::Utc;
use shared_kernel::PageRequest;
use sqlx::PgPool;
use uuid::Uuid;

use super::{account, action, category, date, done, named_category, outbox_types, refusal};
use crate::application::repositories::{
    AccountRepository, CategoryFilter, CategoryRepository, Refusal, TransactionFilter,
    TransactionRepository,
};
use crate::enterprise::entities::{Category, Transaction, TransactionDraft};
use crate::enterprise::value_objects::{
    CashDirection, CategoryKind, SystemCategory, TransactionOrigin,
};
use crate::infra::database::{PgAccountRepository, PgCategoryRepository, PgTransactionRepository};

fn transaction(
    company_id: Uuid,
    account_id: Uuid,
    direction: CashDirection,
    amount: i64,
    origin: TransactionOrigin,
    on: &str,
) -> Transaction {
    Transaction::new(
        company_id,
        TransactionDraft {
            account_id,
            direction,
            amount,
            occurred_on: date(on),
            description: "x".into(),
            origin,
        },
        Utc::now(),
    )
    .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_balance_follows_transactions_and_blocks_removal(pool: PgPool) {
    let accounts = PgAccountRepository::new(pool.clone());
    let transactions = PgTransactionRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let cash = account(&pool, company_id, "Caixa", 1_000).await;
    let bank = account(&pool, company_id, "Banco", 0).await;
    let transfer = TransactionOrigin::Transfer(Uuid::now_v7());
    let sides = vec![
        transaction(
            company_id,
            cash.id(),
            CashDirection::Out,
            1_000,
            transfer,
            "2026-02-01",
        ),
        transaction(
            company_id,
            bank.id(),
            CashDirection::In,
            1_000,
            transfer,
            "2026-02-01",
        ),
    ];
    done(transactions.register(&sides, &action(Uuid::now_v7())).await);

    let listed = accounts
        .list(company_id, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        listed
            .items
            .iter()
            .map(|v| (v.account.name().to_string(), v.balance))
            .collect::<Vec<_>>(),
        vec![("Banco".into(), 1_000), ("Caixa".into(), 0)]
    );

    let mut full = bank.clone();
    full.remove(Utc::now());
    assert_eq!(
        refusal(accounts.remove(&full, &action(bank.id())).await),
        Some(Refusal::AccountHasBalance)
    );
    let mut empty = cash.clone();
    empty.remove(Utc::now());
    done(accounts.remove(&empty, &action(cash.id())).await);
    assert!(
        accounts
            .find(company_id, cash.id())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        refusal(accounts.purge(&cash, &action(cash.id())).await),
        Some(Refusal::AccountHasTransactions)
    );

    let late = transaction(
        company_id,
        cash.id(),
        CashDirection::In,
        5,
        TransactionOrigin::Transfer(Uuid::now_v7()),
        "2026-02-02",
    );
    assert_eq!(
        refusal(
            transactions
                .register(&[late], &action(Uuid::now_v7()))
                .await
        ),
        Some(Refusal::AccountNotFound)
    );
    assert_eq!(outbox_types(&pool).await.len(), 4);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn has_transactions_counts_removed_transactions_as_the_purge_does(pool: PgPool) {
    let accounts = PgAccountRepository::new(pool.clone());
    let transactions = PgTransactionRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let used = account(&pool, company_id, "Banco", 0).await;
    let empty = account(&pool, company_id, "Caixa", 0).await;
    let elsewhere = account(&pool, Uuid::now_v7(), "Outra", 0).await;
    let transfer = TransactionOrigin::Transfer(Uuid::now_v7());
    let mut sides = vec![transaction(
        company_id,
        used.id(),
        CashDirection::In,
        300,
        transfer,
        "2026-02-01",
    )];
    done(transactions.register(&sides, &action(Uuid::now_v7())).await);
    sides[0].remove(Utc::now());
    done(transactions.remove(&sides, &action(Uuid::now_v7())).await);

    let listed = accounts
        .list(company_id, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        listed
            .items
            .iter()
            .map(|v| (v.account.id(), v.balance, v.has_transactions))
            .collect::<Vec<_>>(),
        vec![(used.id(), 0, true), (empty.id(), 0, false)]
    );
    assert!(
        accounts
            .find(company_id, used.id())
            .await
            .unwrap()
            .unwrap()
            .has_transactions
    );
    assert!(
        !accounts
            .find(elsewhere.company_id(), elsewhere.id())
            .await
            .unwrap()
            .unwrap()
            .has_transactions
    );
    assert_eq!(
        refusal(accounts.purge(&used, &action(used.id())).await),
        Some(Refusal::AccountHasTransactions)
    );
    done(accounts.purge(&empty, &action(empty.id())).await);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn names_are_unique_and_the_opening_locks_after_the_first_transaction(pool: PgPool) {
    let accounts = PgAccountRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let cash = account(&pool, company_id, "Caixa", 0).await;
    let other = account(&pool, company_id, "Cofre", 0).await;
    account(&pool, Uuid::now_v7(), "Caixa", 0).await;

    let mut renamed = other.clone();
    let mut draft = renamed.draft();
    draft.name = "Caixa".into();
    renamed.update(draft).unwrap();
    assert_eq!(
        refusal(accounts.update(&renamed, false, &action(other.id())).await),
        Some(Refusal::AccountNameInUse)
    );

    let freight = category(&pool, company_id, SystemCategory::Freight).await;
    done(
        PgTransactionRepository::new(pool.clone())
            .register(
                &[transaction(
                    company_id,
                    cash.id(),
                    CashDirection::Out,
                    5,
                    TransactionOrigin::Manual(freight),
                    "2026-02-01",
                )],
                &action(cash.id()),
            )
            .await,
    );
    let mut moved = cash.clone();
    let mut draft = moved.draft();
    draft.opening_balance = 99;
    moved.update(draft).unwrap();
    assert_eq!(
        refusal(accounts.update(&moved, true, &action(cash.id())).await),
        Some(Refusal::AccountLockedByTransactions)
    );
    done(accounts.purge(&other, &action(other.id())).await);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn transactions_check_the_opening_and_the_category_and_list_by_date(pool: PgPool) {
    let transactions = PgTransactionRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let cash = account(&pool, company_id, "Caixa", 0).await;
    let energy = named_category(&pool, company_id, "Energia").await;
    let mut removed = named_category(&pool, company_id, "Impostos").await;
    removed.remove(Utc::now()).unwrap();
    done(
        PgCategoryRepository::new(pool.clone())
            .remove(&removed, &action(removed.id()))
            .await,
    );

    let early = transaction(
        company_id,
        cash.id(),
        CashDirection::Out,
        5,
        TransactionOrigin::Manual(energy.id()),
        "2025-12-31",
    );
    let gone = transaction(
        company_id,
        cash.id(),
        CashDirection::Out,
        5,
        TransactionOrigin::Manual(removed.id()),
        "2026-02-01",
    );
    assert_eq!(
        refusal(transactions.register(&[early], &action(cash.id())).await),
        Some(Refusal::BeforeOpening)
    );
    assert_eq!(
        refusal(transactions.register(&[gone], &action(cash.id())).await),
        Some(Refusal::CategoryNotFound)
    );

    let first = transaction(
        company_id,
        cash.id(),
        CashDirection::Out,
        5,
        TransactionOrigin::Manual(energy.id()),
        "2026-02-01",
    );
    let second = transaction(
        company_id,
        cash.id(),
        CashDirection::Out,
        7,
        TransactionOrigin::Manual(energy.id()),
        "2026-03-01",
    );
    done(
        transactions
            .register(&[first.clone(), second.clone()], &action(cash.id()))
            .await,
    );
    let page = transactions
        .list(
            company_id,
            &TransactionFilter {
                from: Some(date("2026-01-15")),
                category_id: Some(energy.id()),
                ..TransactionFilter::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|t| t.id()).collect::<Vec<_>>(),
        vec![second.id(), first.id()]
    );

    let mut undone = first.clone();
    undone.remove(Utc::now());
    done(
        transactions
            .remove(&[undone.clone()], &action(first.id()))
            .await,
    );
    assert!(super::conflict(
        transactions.remove(&[undone], &action(first.id())).await
    ));
    assert!(
        transactions
            .find(company_id, first.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn categories_are_seeded_once_and_refuse_names_and_removal_in_use(pool: PgPool) {
    let categories = PgCategoryRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    category(&pool, company_id, SystemCategory::Freight).await;
    category(&pool, company_id, SystemCategory::GrainSale).await;
    let page = categories
        .list(
            company_id,
            &CategoryFilter::default(),
            &PageRequest::new(None, Some(100)).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 11);
    assert_eq!(page.items[0].kind(), CategoryKind::Expense);

    let duplicate = Category::new(
        company_id,
        "Energia",
        CategoryKind::Expense,
        None,
        Utc::now(),
    )
    .unwrap();
    assert_eq!(
        refusal(
            categories
                .register(&duplicate, &action(duplicate.id()))
                .await
        ),
        Some(Refusal::CategoryNameInUse)
    );

    let energy = named_category(&pool, company_id, "Energia").await;
    let cash = account(&pool, company_id, "Caixa", 0).await;
    done(
        PgTransactionRepository::new(pool.clone())
            .register(
                &[transaction(
                    company_id,
                    cash.id(),
                    CashDirection::Out,
                    5,
                    TransactionOrigin::Manual(energy.id()),
                    "2026-02-01",
                )],
                &action(cash.id()),
            )
            .await,
    );
    let mut removing = energy.clone();
    removing.remove(Utc::now()).unwrap();
    assert_eq!(
        refusal(categories.remove(&removing, &action(energy.id())).await),
        Some(Refusal::CategoryInUse)
    );

    let trip = Category::new(
        company_id,
        "Viagem",
        CategoryKind::Expense,
        None,
        Utc::now(),
    )
    .unwrap();
    done(categories.register(&trip, &action(trip.id())).await);
    let mut renamed = trip.clone();
    renamed.rename("Viagens").unwrap();
    let mut removed = trip.clone();
    removed.remove(Utc::now()).unwrap();
    done(categories.remove(&removed, &action(trip.id())).await);
    assert_eq!(
        refusal(categories.update(&renamed, &action(trip.id())).await),
        Some(Refusal::CategoryNotFound)
    );
    assert!(
        categories
            .find(company_id, trip.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_seeds_create_the_defaults_once(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let seeds = (0..4).map(|_| {
        let pool = pool.clone();
        tokio::spawn(async move { category(&pool, company_id, SystemCategory::Freight).await })
    });
    for seed in seeds {
        seed.await.unwrap();
    }
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.categories WHERE company_id = $1")
            .bind(company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 11);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_missing_system_category_is_added_without_the_suggestions(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let only = Category::new(
        company_id,
        "Venda de grão",
        CategoryKind::Income,
        Some(SystemCategory::GrainSale),
        Utc::now(),
    )
    .unwrap();
    done(
        PgCategoryRepository::new(pool.clone())
            .register(&only, &action(only.id()))
            .await,
    );

    category(&pool, company_id, SystemCategory::Freight).await;

    let keys: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT system_key FROM finance.categories WHERE company_id = $1 ORDER BY system_key",
    )
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        keys,
        vec![
            Some("drying_cleaning_fee".to_string()),
            Some("freight".to_string()),
            Some("grain_purchase".to_string()),
            Some("grain_sale".to_string()),
        ]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn seeds_are_audited_only_when_rows_are_inserted(pool: PgPool) {
    let company_id = Uuid::now_v7();
    category(&pool, company_id, SystemCategory::Freight).await;
    category(&pool, company_id, SystemCategory::GrainSale).await;
    let settings = crate::infra::database::PgSettingsRepository::new(pool.clone());
    use crate::application::repositories::SettingsRepository;
    settings.get(company_id, &action(company_id)).await.unwrap();
    settings.get(company_id, &action(company_id)).await.unwrap();

    let actions: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed' ORDER BY created_at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0]["payload"]["action"], "finance.category.seed");
    assert_eq!(actions[0]["payload"]["after"]["count"], 11);
    assert_eq!(actions[1]["payload"]["action"], "finance.test");
}
