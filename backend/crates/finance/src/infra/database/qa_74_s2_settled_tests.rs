//! QA [Backend] for #74 S2 finance (`ScheduledSalarySettled`, ADR 0015 C1-S2, Delta A.1): own
//! tests on real PostgreSQL, independent of the developer's `scheduled_salary_settled_tests`.
//! Covers: exactly-once under a race, the multi-partial path, re-settlement, the rollback AFTER
//! the enqueue (CR L1), a date-only correction of a settled payable (CR L2), the Brasília
//! fallback date (CR N1), the DBA lock condition (statement text + a concurrent holder, each with
//! a negative control) and the cancel-vs-settlement race.

use std::time::Duration;

use shared_kernel::events::{
    ActionPerformed, Event, EventEnvelope, InboxEntry, ScheduledSalarySettled,
};
use shared_kernel::{Caller, UseCaseError};
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection, Executor, PgConnection, PgPool};
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::employee_payment::cancel::{
    CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::scheduled_salary::{
    RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::settlement::update::{
    UpdateSettlementRequest, UpdateSettlementUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::account_kind::AccountKind;

const GIVE_UP: Duration = Duration::from_secs(60);

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
    salaries: Category,
    account: Account,
}

struct Launched {
    launch_id: Uuid,
    employee_payment_id: Uuid,
    title_id: Uuid,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self::over(pool, pool, Kit::new()).await
    }

    /// Repositories on `use_pool` (possibly a named session), the fixtures through `pool`.
    async fn over(pool: &PgPool, use_pool: &PgPool, kit: Kit) -> Self {
        let setup = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "company",
            kit.company_id,
        );
        setup
            .categories
            .ensure_defaults(kit.company_id, &defaults, &action)
            .await
            .unwrap();
        let salaries = defaults
            .into_iter()
            .find(|category| category.name() == "Salários")
            .unwrap();
        let account = Account::new(
            kit.company_id,
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "account",
            account.id(),
        ));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(setup.unit_of_work.commit(changes).await.unwrap());
        Self {
            pool: pool.clone(),
            kit,
            repositories: pg_repositories(use_pool),
            salaries,
            account,
        }
    }

    async fn launch(&self, employee: &str, amount: i64) -> Launched {
        let launch_id = Uuid::now_v7();
        let outcome =
            RegisterScheduledSalaryUseCase::new(self.repositories.clone(), self.kit.ports.clone())
                .handle(
                    &self.kit.system(),
                    RegisterScheduledSalaryRequest {
                        launch_id,
                        partner_id: self.kit.employee(employee),
                        reference_month: date("2026-11-01"),
                        amount,
                        due_on: date("2026-11-07"),
                        category_id: self.salaries.id(),
                        inbox: InboxEntry {
                            event_id: Uuid::now_v7(),
                            subscriber: "finance.EmployeeSalaryLaunchRequested",
                        },
                    },
                )
                .await
                .unwrap();
        let RegisterScheduledSalaryOutcome::Registered {
            employee_payment_id,
            title_id,
        } = outcome
        else {
            panic!("{outcome:?}");
        };
        Launched {
            launch_id,
            employee_payment_id,
            title_id,
        }
    }

    fn settle_use_case(&self) -> RegisterSettlementUseCase {
        RegisterSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
    }

    async fn settle(
        &self,
        title_id: Uuid,
        amount: i64,
        settled_on: &str,
    ) -> Result<Settlement, UseCaseError> {
        self.settle_use_case()
            .handle(
                &self.kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version: None,
                    installment_number: 1,
                    account_id: self.account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date(settled_on),
                },
            )
            .await
            .map(|response| response.data)
    }

    async fn reverse(&self, settlement: &Settlement) {
        RemoveSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
    }

    async fn events(&self) -> Vec<ScheduledSalarySettled> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY id",
        )
        .bind(ScheduledSalarySettled::TYPE)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|payload| {
                serde_json::from_value::<EventEnvelope>(payload)
                    .unwrap()
                    .decode()
                    .unwrap()
            })
            .collect()
    }

    async fn scalar(&self, sql: &'static str, id: Uuid) -> i64 {
        sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn live_settlements(&self, title_id: Uuid) -> i64 {
        self.scalar(
            "SELECT count(*) FROM finance.settlements WHERE title_id = $1 AND deleted_at IS NULL",
            title_id,
        )
        .await
    }

    async fn title_version(&self, title_id: Uuid) -> i64 {
        self.scalar("SELECT version FROM finance.titles WHERE id = $1", title_id)
            .await
    }

    /// A commit that completes the payable WITHOUT a settlement row in `Changes`.
    async fn complete_without_settlement(&self, title_id: Uuid) -> Result<bool, UseCaseError> {
        let title = self
            .repositories
            .titles
            .find(self.kit.company_id, title_id)
            .await
            .unwrap()
            .unwrap();
        let mut settled = title.clone();
        settled.settle(1, 250_000).unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "title",
            title_id,
        ));
        changes.titles.push(Stored::Changed(settled));
        Ok(self.repositories.unit_of_work.commit(changes).await?)
    }
}

/// A pool whose sessions are named for `pg_stat_activity` and detect a deadlock in 100 ms.
async fn named_pool(pool: &PgPool, name: &str) -> PgPool {
    let options = pool
        .connect_options()
        .as_ref()
        .clone()
        .application_name(name)
        .options([("deadlock_timeout", "100ms")]);
    PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .unwrap()
}

async fn blocked_by(pool: &PgPool, waiter: &str, blocker: &str) {
    for _ in 0..1200 {
        let found: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM pg_stat_activity w
               JOIN pg_stat_activity b ON b.pid = ANY(pg_blocking_pids(w.pid))
               WHERE w.application_name = $1 AND b.application_name = $2
                 AND w.datname = current_database() AND b.datname = current_database()
                 AND w.wait_event_type = 'Lock')",
        )
        .bind(waiter)
        .bind(blocker)
        .fetch_one(pool)
        .await
        .unwrap();
        if found {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("`{waiter}` was never blocked by `{blocker}`");
}

async fn holder(pool: &PgPool, name: &str) -> PgConnection {
    let options = pool
        .connect_options()
        .as_ref()
        .clone()
        .application_name(name);
    let mut conn = PgConnection::connect_with(&options).await.unwrap();
    conn.execute("BEGIN").await.unwrap();
    conn
}

// ---------------------------------------------------------------------------------------------
// exactly once, partials, re-settlement
// ---------------------------------------------------------------------------------------------

/// Two sessions settle the full amount of the same payable at once, five rounds on five
/// payables: exactly one wins each round and each round publishes exactly one event.
#[sqlx::test(migrations = false)]
async fn a_race_between_two_full_settlements_publishes_exactly_once_per_payable(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut launched = Vec::new();
    for round in 0..5 {
        launched.push(pg.launch(&format!("Func {round}"), 250_000).await);
    }
    for payable in &launched {
        let (a, b) = (pg.settle_use_case(), pg.settle_use_case());
        let request = |day: &str| RegisterSettlementRequest {
            card_id: None,
            installments: None,
            retry: None,
            title_id: payable.title_id,
            version: None,
            installment_number: 1,
            account_id: pg.account.id(),
            amount: 250_000,
            interest: 0,
            discount: 0,
            settled_on: date(day),
        };
        let owner = pg.kit.owner();
        let (first, second) = tokio::time::timeout(GIVE_UP, async {
            tokio::join!(
                a.handle(&owner, request("2026-11-07")),
                b.handle(&owner, request("2026-11-08")),
            )
        })
        .await
        .expect("the race hung");
        assert_eq!(
            [first.is_ok(), second.is_ok()]
                .iter()
                .filter(|ok| **ok)
                .count(),
            1,
            "{:?} / {:?}",
            first.err(),
            second.err()
        );
        assert_eq!(pg.live_settlements(payable.title_id).await, 1);
    }
    let events = pg.events().await;
    assert_eq!(events.len(), 5, "{events:?}");
    for payable in &launched {
        let own: Vec<_> = events
            .iter()
            .filter(|event| event.title_id == payable.title_id)
            .collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].launch_id, payable.launch_id);
        assert_eq!(own[0].employee_payment_id, payable.employee_payment_id);
        assert_eq!(own[0].company_id, pg.kit.company_id);
    }
}

#[sqlx::test(migrations = false)]
async fn three_partials_publish_once_at_the_third_with_its_date(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let payable = pg.launch("José", 300_000).await;
    pg.settle(payable.title_id, 100_000, "2026-11-04")
        .await
        .unwrap();
    pg.settle(payable.title_id, 100_000, "2026-11-05")
        .await
        .unwrap();
    assert!(pg.events().await.is_empty());
    // a refused over-payment publishes nothing either
    assert!(
        pg.settle(payable.title_id, 100_001, "2026-11-06")
            .await
            .is_err()
    );
    assert!(pg.events().await.is_empty());
    pg.settle(payable.title_id, 100_000, "2026-11-06")
        .await
        .unwrap();
    let events = pg.events().await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].settled_on, date("2026-11-06"));
}

#[sqlx::test(migrations = false)]
async fn every_re_settlement_after_a_reversal_publishes_again_and_a_partial_reversal_does_not(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let payable = pg.launch("José", 250_000).await;
    let mut ids = Vec::new();
    for day in ["2026-11-07", "2026-11-09", "2026-11-10"] {
        let settlement = pg.settle(payable.title_id, 250_000, day).await.unwrap();
        pg.reverse(&settlement).await;
    }
    assert_eq!(pg.events().await.len(), 3, "one per completion");
    // a settled payable that is only partly reversed is not "settled" again afterwards
    let full = pg
        .settle(payable.title_id, 250_000, "2026-11-11")
        .await
        .unwrap();
    assert_eq!(pg.events().await.len(), 4);
    pg.reverse(&full).await;
    pg.settle(payable.title_id, 100_000, "2026-11-12")
        .await
        .unwrap();
    assert_eq!(pg.events().await.len(), 4, "a partial completes nothing");
    for event in pg.events().await {
        ids.push(event.launch_id);
    }
    assert!(ids.iter().all(|id| *id == payable.launch_id));
}

/// CR L2 / ADR test 3 through a real reload: a correction that changes only the date of the
/// settlement of an already settled payable completes nothing, so nothing is published again.
#[sqlx::test(migrations = false)]
async fn a_date_only_correction_of_an_already_settled_payable_publishes_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let payable = pg.launch("José", 250_000).await;
    let settlement = pg
        .settle(payable.title_id, 250_000, "2026-11-07")
        .await
        .unwrap();
    assert_eq!(pg.events().await.len(), 1);

    UpdateSettlementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateSettlementRequest {
                card_id: None,
                id: settlement.id(),
                version: None,
                account_id: None,
                amount: None,
                interest: None,
                discount: None,
                settled_on: Some(date("2026-11-09")),
            },
        )
        .await
        .unwrap();

    let moved: chrono::NaiveDate = sqlx::query_scalar(
        "SELECT settled_on FROM finance.settlements WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(settlement.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(moved, date("2026-11-09"), "the correction itself applied");
    let events = pg.events().await;
    assert_eq!(events.len(), 1, "no second completion: {events:?}");
    assert_eq!(events[0].settled_on, date("2026-11-07"));
}

// ---------------------------------------------------------------------------------------------
// the event is part of the settlement's transaction (CR L1: failure AFTER the enqueue)
// ---------------------------------------------------------------------------------------------

async fn install_deferred_failure(pool: &PgPool, event_type: &str) {
    pool.execute(sqlx::AssertSqlSafe(
        "CREATE FUNCTION public.qa_fail_at_commit() RETURNS trigger LANGUAGE plpgsql AS $f$
         BEGIN RAISE EXCEPTION 'qa: failure after the enqueue' USING ERRCODE = '23514'; END $f$"
            .to_string(),
    ))
    .await
    .unwrap();
    pool.execute(sqlx::AssertSqlSafe(format!(
        "CREATE CONSTRAINT TRIGGER qa_fail_at_commit AFTER INSERT ON outbox.events
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW
         WHEN (NEW.event_type = '{event_type}') EXECUTE FUNCTION public.qa_fail_at_commit()"
    )))
    .await
    .unwrap();
}

/// The failure is a DEFERRED constraint trigger on the outbox row of THIS event: it fires at
/// COMMIT, after every statement of `apply` (settlement, title, enqueue) succeeded. Everything
/// must roll back: no event, no settlement, title and installments untouched.
#[sqlx::test(migrations = false)]
async fn a_failure_after_the_enqueue_rolls_back_the_event_and_the_settlement(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let payable = pg.launch("José", 250_000).await;
    let version = pg.title_version(payable.title_id).await;
    let events_before = pg
        .scalar(
            "SELECT count(*) FROM outbox.events WHERE id <> $1 AND payload::text LIKE '%settle%'",
            Uuid::nil(),
        )
        .await;
    install_deferred_failure(&pool, ScheduledSalarySettled::TYPE).await;

    let result = pg.settle(payable.title_id, 250_000, "2026-11-07").await;

    assert!(result.is_err(), "{result:?}");
    assert!(
        pg.events().await.is_empty(),
        "the event survived the failure"
    );
    assert_eq!(pg.live_settlements(payable.title_id).await, 0);
    assert_eq!(pg.title_version(payable.title_id).await, version);
    assert_eq!(
        pg.scalar(
            "SELECT settled FROM finance.installments WHERE title_id = $1",
            payable.title_id
        )
        .await,
        0
    );
    // nothing of the failed commit is left in the outbox either
    assert_eq!(
        pg.scalar(
            "SELECT count(*) FROM outbox.events WHERE id <> $1 AND payload::text LIKE '%settle%'",
            Uuid::nil()
        )
        .await,
        events_before
    );
}

/// Negative control: the same trigger aimed at ANOTHER event type does not fire, so the same
/// settlement commits with its event: the failure above is caused by this event's enqueue, not
/// by the harness.
#[sqlx::test(migrations = false)]
async fn the_same_trigger_aimed_at_another_event_type_lets_the_settlement_commit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let payable = pg.launch("José", 250_000).await;
    install_deferred_failure(&pool, "finance.NoSuchEvent").await;

    pg.settle(payable.title_id, 250_000, "2026-11-07")
        .await
        .unwrap();

    assert_eq!(pg.events().await.len(), 1);
    assert_eq!(pg.live_settlements(payable.title_id).await, 1);
}

/// CR N1: the fallback date (a commit that completes the payable without a settlement row) is
/// the Brasília calendar day computed by PostgreSQL, not the UTC day of the fake.
#[sqlx::test(migrations = false)]
async fn the_fallback_date_is_the_brasilia_day(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let payable = pg.launch("José", 250_000).await;
    let before: chrono::NaiveDate =
        sqlx::query_scalar("SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date")
            .fetch_one(&pool)
            .await
            .unwrap();

    assert!(
        pg.complete_without_settlement(payable.title_id)
            .await
            .unwrap()
    );

    let after: chrono::NaiveDate =
        sqlx::query_scalar("SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date")
            .fetch_one(&pool)
            .await
            .unwrap();
    let events = pg.events().await;
    assert_eq!(events.len(), 1);
    assert!(
        events[0].settled_on == before || events[0].settled_on == after,
        "{:?} not in [{before}, {after}]",
        events[0].settled_on
    );
    let utc_today = chrono::Utc::now().date_naive();
    // the two calendars differ between 21:00 and 24:00 Brasília; there the test discriminates
    if utc_today != before {
        assert_ne!(events[0].settled_on, utc_today, "the UTC day leaked in");
    }
}

// ---------------------------------------------------------------------------------------------
// the DBA lock condition (Delta A.1): no row lock on employee_payments after the title
// ---------------------------------------------------------------------------------------------

/// The statement text: the SQL of `settled_salaries` has no lock clause and writes nothing.
fn lock_violations(sql: &str) -> Vec<&'static str> {
    let upper = sql.to_uppercase();
    [
        "FOR UPDATE",
        "FOR SHARE",
        "FOR NO KEY",
        "FOR KEY SHARE",
        "UPDATE ",
        "INSERT ",
        "DELETE ",
    ]
    .into_iter()
    .filter(|needle| upper.contains(needle))
    .collect()
}

fn settled_salaries_body() -> &'static str {
    let source = include_str!("unit_of_work.rs");
    let start = source.find("async fn settled_salaries(").unwrap();
    let end = source[start..].find("\n}\n").unwrap();
    &source[start..start + end]
}

#[test]
fn the_statements_of_the_event_read_take_no_row_lock_and_write_nothing() {
    let body = settled_salaries_body();
    assert!(body.contains("finance.employee_payments"), "wrong fn body");
    assert!(body.contains("finance.settlements"));
    assert_eq!(lock_violations(body), Vec::<&str>::new());
}

/// Negative control of the text check: the same body with the forbidden clause injected is
/// flagged (so the check above can fail).
#[test]
fn the_statement_check_flags_a_lock_clause_when_one_is_added() {
    let mutated = settled_salaries_body().replace(
        "AND status = 'registered'",
        "AND status = 'registered' FOR SHARE",
    );
    assert_ne!(mutated, settled_salaries_body());
    assert_eq!(lock_violations(&mutated), vec!["FOR SHARE"]);
}

/// A holder stands in for any writer of the payment row (`UPDATE ... status`, the cancel path).
/// The real settlement that completes the payable must NOT wait for it: the event read is a
/// plain SELECT. It commits while the holder is still open, and publishes.
#[sqlx::test(migrations = false)]
async fn a_full_settlement_does_not_wait_for_a_writer_holding_the_payment_row(pool: PgPool) {
    let named = named_pool(&pool, "settle").await;
    migrate(&pool).await;
    let pg = Pg::over(&pool, &named, Kit::new()).await;
    let payable = pg.launch("José", 250_000).await;

    let mut writer = holder(&pool, "writer").await;
    sqlx::query("UPDATE finance.employee_payments SET notes = notes WHERE id = $1")
        .bind(payable.employee_payment_id)
        .execute(&mut writer)
        .await
        .unwrap();

    let settled = tokio::time::timeout(
        Duration::from_secs(20),
        pg.settle(payable.title_id, 250_000, "2026-11-07"),
    )
    .await
    .expect("the settlement waited for the payment row: a lock after the title");
    assert!(settled.is_ok(), "{settled:?}");
    assert_eq!(pg.events().await.len(), 1);
    writer.execute("ROLLBACK").await.unwrap();
}

/// Negative control of the concurrent test: the forbidden variant (the same read with
/// `FOR SHARE`) IS blocked by the same holder, so the harness can see a lock when there is one.
#[sqlx::test(migrations = false)]
async fn the_forbidden_locking_read_would_have_waited_for_the_same_writer(pool: PgPool) {
    let named = named_pool(&pool, "reader").await;
    migrate(&pool).await;
    let pg = Pg::over(&pool, &named, Kit::new()).await;
    let payable = pg.launch("José", 250_000).await;

    let mut writer = holder(&pool, "writer").await;
    sqlx::query("UPDATE finance.employee_payments SET notes = notes WHERE id = $1")
        .bind(payable.employee_payment_id)
        .execute(&mut writer)
        .await
        .unwrap();
    let reader_pool = named.clone();
    let id = payable.employee_payment_id;
    let reader = tokio::spawn(async move {
        sqlx::query("SELECT origin_id FROM finance.employee_payments WHERE id = $1 FOR SHARE")
            .bind(id)
            .fetch_all(&reader_pool)
            .await
            .map(|rows| rows.len())
    });
    blocked_by(&pool, "reader", "writer").await;
    writer.execute("ROLLBACK").await.unwrap();
    assert_eq!(reader.await.unwrap().unwrap(), 1);
}

/// The real cancel of the employee payment against the real full settlement of its payable,
/// five rounds (distinct payables), deadlock_timeout 100 ms so a lock cycle surfaces as 40P01:
/// never a hang, never both succeed, and the event exists iff the settlement committed.
#[sqlx::test(migrations = false)]
async fn cancel_against_settlement_never_cycles_and_the_event_follows_the_settlement(pool: PgPool) {
    let named = named_pool(&pool, "race").await;
    migrate(&pool).await;
    let pg = Pg::over(&pool, &named, Kit::new()).await;
    let mut settled_rounds = 0;
    for round in 0..5 {
        let payable = pg.launch(&format!("Func {round}"), 250_000).await;
        let cancel = CancelEmployeePaymentUseCase::new(pg.repositories.clone());
        let canceler = pg.kit.member(&["employee_payment:delete"]);
        let (settled, canceled) = tokio::time::timeout(GIVE_UP, async {
            tokio::join!(
                pg.settle(payable.title_id, 250_000, "2026-11-07"),
                cancel.handle(
                    &canceler,
                    CancelEmployeePaymentRequest {
                        id: payable.employee_payment_id
                    }
                ),
            )
        })
        .await
        .expect("cancel vs settlement hung");
        for result in [settled.as_ref().err(), canceled.as_ref().err()]
            .into_iter()
            .flatten()
        {
            assert!(
                !format!("{result:?}").contains("40P01")
                    && !format!("{result:?}").contains("eadlock"),
                "a deadlock surfaced: {result:?}"
            );
        }
        assert!(
            !(settled.is_ok() && canceled.is_ok()),
            "settled AND canceled the same payable"
        );
        let events = pg
            .events()
            .await
            .into_iter()
            .filter(|event| event.title_id == payable.title_id)
            .count();
        assert_eq!(events, usize::from(settled.is_ok()), "round {round}");
        if settled.is_ok() {
            settled_rounds += 1;
            assert_eq!(pg.live_settlements(payable.title_id).await, 1);
        } else {
            assert_eq!(pg.live_settlements(payable.title_id).await, 0);
        }
    }
    eprintln!("cancel-vs-settle: {settled_rounds}/5 rounds ended settled");
}
