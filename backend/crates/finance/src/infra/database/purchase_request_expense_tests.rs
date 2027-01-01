//! One live expense per purchase request against PostgreSQL: the unique index of each table, and
//! the lock over both.

use std::time::Duration;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, DomainError, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use super::unit_of_work::purchase_request_key;
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::input_purchase::register::{
    InputItemInput, RegisterInputPurchaseRequest, RegisterInputPurchaseUseCase,
};
use crate::application::usecases::title::InstallmentInput;
use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};
use crate::application::usecases::title::register::{RegisterTitleRequest, RegisterTitleUseCase};
use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};
use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::category::Category;

const WAIT: Duration = Duration::from_secs(30);

#[derive(Clone)]
struct Pg {
    pool: PgPool,
    company_id: Uuid,
    request: Uuid,
    supplier: Uuid,
    diesel: Uuid,
    category: Uuid,
    owner: Actor,
    repositories: Repositories,
    ports: Ports,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        repositories
            .categories
            .ensure_defaults(
                kit.company_id,
                &defaults,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "finance.test",
                    "company",
                    kit.company_id,
                ),
            )
            .await
            .unwrap();
        let category = defaults
            .iter()
            .find(|category| category.name() == "Combustível")
            .unwrap()
            .id();
        Self {
            pool: pool.clone(),
            company_id: kit.company_id,
            request: kit.purchase_request("012/2026", "bought"),
            supplier: kit.supplier,
            diesel: kit.diesel.id,
            category,
            owner: kit.owner(),
            repositories,
            ports: kit.ports.clone(),
        }
    }

    async fn title(&self) -> Result<Uuid, UseCaseError> {
        RegisterTitleUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.owner,
                RegisterTitleRequest {
                    kind: "payable".to_string(),
                    partner_id: None,
                    description: "Cimento".to_string(),
                    category_id: self.category,
                    installments: vec![InstallmentInput {
                        due_on: date("2026-04-10"),
                        amount: 50_000,
                    }],
                    planting_id: None,
                    machine_id: None,
                    purchase_request_id: Some(self.request),
                    purchase_request_version: None,
                    retry: None,
                    confirm_duplicate: false,
                },
            )
            .await
            .map(|response| response.data.title.id())
    }

    async fn input_purchase(&self) -> Result<Uuid, UseCaseError> {
        RegisterInputPurchaseUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.owner,
                RegisterInputPurchaseRequest {
                    supplier_id: self.supplier,
                    invoice_number: None,
                    purchased_on: date("2026-03-10"),
                    category_id: self.category,
                    items: vec![InputItemInput {
                        product_id: self.diesel,
                        quantity: 1_000,
                        cost: 50_000,
                    }],
                    installments: Some(vec![InstallmentInput {
                        due_on: date("2026-04-10"),
                        amount: 50_000,
                    }]),
                    paid_from: None,
                    freight: None,
                    purchase_request_id: Some(self.request),
                    purchase_request_version: None,
                    awaits_delivery: false,
                    retry: None,
                },
            )
            .await
            .map(|response| response.data.id())
    }

    async fn hold(&self) -> sqlx::Transaction<'static, sqlx::Postgres> {
        let mut tx = self.pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(purchase_request_key(self.company_id, self.request))
            .execute(&mut *tx)
            .await
            .unwrap();
        tx
    }

    async fn wait_for_waiters(&self, count: i64) {
        tokio::time::timeout(WAIT, async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_locks
                     WHERE locktype = 'advisory' AND NOT granted
                       AND database = (SELECT oid FROM pg_database
                                       WHERE datname = current_database())",
                )
                .fetch_one(&self.pool)
                .await
                .unwrap();
                if waiting >= count {
                    return;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the registers never waited on the purchase request's lock");
    }

    async fn insert_title(&self, removed: bool) -> Result<(), String> {
        constraint(
            sqlx::query(
                "INSERT INTO finance.titles
                   (id, company_id, kind, description, category_id, origin, version, created_at,
                    deleted_at, purchase_request_id)
                 VALUES ($1, $2, 'payable', 'Cimento', $3, 'manual', 0, now(),
                         CASE WHEN $4 THEN now() END, $5)",
            )
            .bind(Uuid::now_v7())
            .bind(self.company_id)
            .bind(self.category)
            .bind(removed)
            .bind(self.request)
            .execute(&self.pool)
            .await,
        )
    }

    async fn insert_input_purchase(&self, status: &str) -> Result<(), String> {
        constraint(
            sqlx::query(
                "INSERT INTO finance.input_purchases
                   (id, company_id, supplier_id, purchased_on, category_id, status, created_at,
                    purchase_request_id)
                 VALUES ($1, $2, $3, '2026-03-10', $4, $5, now(), $6)",
            )
            .bind(Uuid::now_v7())
            .bind(self.company_id)
            .bind(self.supplier)
            .bind(self.category)
            .bind(status)
            .bind(self.request)
            .execute(&self.pool)
            .await,
        )
    }

    async fn named_by(&self, title: Uuid) -> Option<Uuid> {
        self.repositories
            .titles
            .find_any(self.company_id, title)
            .await
            .unwrap()
            .unwrap()
            .purchase_request_id()
    }

    async fn live_expenses(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM finance.titles
                     WHERE purchase_request_id = $1 AND deleted_at IS NULL)
                  + (SELECT count(*) FROM finance.input_purchases WHERE purchase_request_id = $1)",
        )
        .bind(self.request)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn constraint(result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) -> Result<(), String> {
    result.map(drop).map_err(|error| {
        error
            .as_database_error()
            .and_then(|error| error.constraint())
            .unwrap()
            .to_string()
    })
}

fn assert_exactly_one(results: [Result<Uuid, UseCaseError>; 2]) {
    let refused: Vec<UseCaseError> = results.into_iter().filter_map(Result::err).collect();
    assert!(
        matches!(
            refused.as_slice(),
            [UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_has_expense",
                ..
            })]
        ),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn two_live_titles_never_name_one_request_and_a_removed_one_does_not_count(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    pg.insert_title(true).await.unwrap();
    pg.insert_title(false).await.unwrap();
    pg.insert_title(true).await.unwrap();

    assert_eq!(
        pg.insert_title(false).await,
        Err("titles_purchase_request_key".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn two_live_input_purchases_never_name_one_request_and_a_canceled_one_does_not_count(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;

    pg.insert_input_purchase("canceled").await.unwrap();
    pg.insert_input_purchase("reverted").await.unwrap();
    pg.insert_input_purchase("canceled").await.unwrap();

    for status in ["registered", "reverted"] {
        assert_eq!(
            pg.insert_input_purchase(status).await,
            Err("input_purchases_purchase_request_key".to_string())
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_title_and_an_input_purchase_at_the_same_time_leave_exactly_one_expense(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let holder = pg.hold().await;
    let (first, second) = (pg.clone(), pg.clone());
    let title = tokio::spawn(async move { first.title().await });
    let purchase = tokio::spawn(async move { second.input_purchase().await });

    pg.wait_for_waiters(2).await;
    holder.rollback().await.unwrap();

    assert_exactly_one([title.await.unwrap(), purchase.await.unwrap()]);
    assert_eq!(pg.live_expenses().await, 1);
}

#[sqlx::test(migrations = false)]
async fn two_titles_at_the_same_time_leave_exactly_one_expense(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let holder = pg.hold().await;
    let (first, second) = (pg.clone(), pg.clone());
    let one = tokio::spawn(async move { first.title().await });
    let other = tokio::spawn(async move { second.title().await });

    pg.wait_for_waiters(2).await;
    holder.rollback().await.unwrap();

    assert_exactly_one([one.await.unwrap(), other.await.unwrap()]);
    assert_eq!(pg.live_expenses().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_register_crossing_the_removal_of_the_earlier_expense_is_told_after_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let removed = pg.title().await.unwrap();
    let holder = pg.hold().await;
    let register = pg.clone();
    let registered = tokio::spawn(async move { register.title().await });
    pg.wait_for_waiters(1).await;

    RemoveTitleUseCase::new(pg.repositories.clone(), pg.ports.clone())
        .handle(&pg.owner, RemoveTitleRequest { id: removed })
        .await
        .unwrap();
    holder.rollback().await.unwrap();
    let registered = registered.await.unwrap().unwrap();

    let told: Vec<(String, bool)> = sqlx::query_as(
        "SELECT payload->'payload'->>'origin_id', (payload->'payload'->>'recorded')::boolean
         FROM outbox.events
         WHERE event_type = 'PurchaseRequestExpenseChanged'
         ORDER BY (payload->>'occurred_at')::timestamptz",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        told,
        [
            (removed.to_string(), true),
            (removed.to_string(), false),
            (registered.to_string(), true),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_lock_held_past_the_timeout_answers_the_generic_conflict_and_saves_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let _holder = pg.hold().await;

    let refused = pg.title().await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(pg.live_expenses().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_removed_or_purged_title_frees_the_request_and_the_expense_is_read_back(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let removed = pg.title().await.unwrap();
    UpdateTitleUseCase::new(pg.repositories.clone(), pg.ports.clone())
        .handle(
            &pg.owner,
            UpdateTitleRequest {
                id: removed,
                version: None,
                description: Some("Cimento e areia".to_string()),
                category_id: None,
                installments: None,
                planting_id: None,
                machine_id: None,
                partner_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(pg.named_by(removed).await, Some(pg.request));
    RemoveTitleUseCase::new(pg.repositories.clone(), pg.ports.clone())
        .handle(&pg.owner, RemoveTitleRequest { id: removed })
        .await
        .unwrap();
    assert_eq!(pg.named_by(removed).await, Some(pg.request));
    let purged = pg.title().await.unwrap();
    PurgeTitleUseCase::new(pg.repositories.clone(), pg.ports.clone())
        .handle(&pg.owner, PurgeTitleRequest { id: purged })
        .await
        .unwrap();
    PurgeTitleUseCase::new(pg.repositories.clone(), pg.ports.clone())
        .handle(&pg.owner, PurgeTitleRequest { id: removed })
        .await
        .unwrap();
    let purchase = pg.input_purchase().await.unwrap();

    let stored = pg
        .repositories
        .input_purchases
        .find(pg.company_id, purchase)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.purchase_request_id(), Some(pg.request));
    let told: Vec<(String, bool)> = sqlx::query_as(
        "SELECT payload->'payload'->>'origin_id', (payload->'payload'->>'recorded')::boolean
         FROM outbox.events
         WHERE event_type = 'PurchaseRequestExpenseChanged' ORDER BY created_at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        told,
        [
            (removed.to_string(), true),
            (removed.to_string(), false),
            (purged.to_string(), true),
            (purged.to_string(), false),
            (purchase.to_string(), true),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_reverted_input_purchase_keeps_the_request_taken_and_a_canceled_one_frees_it(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;

    pg.insert_input_purchase("canceled").await.unwrap();
    pg.insert_input_purchase("reverted").await.unwrap();
    let taken = pg.title().await;
    sqlx::query("DELETE FROM finance.input_purchases WHERE status = 'reverted'")
        .execute(&pool)
        .await
        .unwrap();

    assert!(matches!(
        taken,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "purchase_request_has_expense",
            ..
        }))
    ));
    pg.title().await.unwrap();
}
