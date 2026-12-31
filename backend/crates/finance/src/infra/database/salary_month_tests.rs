//! ADR 0015 C1-S1b and Delta A.1 against PostgreSQL: the salary-month advisory lock in the unit
//! of work, re-verified under the lock, with the payment locked before its payable.

use std::time::Duration;

use shared_kernel::events::{
    ActionPerformed, Event, EventEnvelope, InboxEntry, ScheduledSalaryRejected,
    ScheduledSalaryReplacedByManual,
};
use shared_kernel::{Actor, Caller, DomainError, UseCaseError};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use super::unit_of_work::salary_month_key;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::employee_payment::cancel::{
    CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::register::{
    RegisterEmployeePaymentRequest, RegisterEmployeePaymentResponse,
    RegisterEmployeePaymentUseCase, SalaryDuplicateOutcome,
};
use crate::application::usecases::employee_payment::scheduled_salary::{
    RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::account_kind::AccountKind;

mod two_launches;

const MONTH: &str = "2026-10-01";
const WAIT: Duration = Duration::from_secs(30);

#[derive(Clone)]
struct Pg {
    pool: PgPool,
    company_id: Uuid,
    employee: Uuid,
    repositories: Repositories,
    ports: Ports,
    clerk: Actor,
    system: Actor,
    owner: Actor,
    salaries: Uuid,
    account: Uuid,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        let system = Caller::system(None);
        repositories
            .categories
            .ensure_defaults(
                kit.company_id,
                &defaults,
                &ActionPerformed::new(&system, "finance.test", "company", kit.company_id),
            )
            .await
            .unwrap();
        let salaries = defaults
            .iter()
            .find(|category| category.name() == "Salários")
            .unwrap()
            .id();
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
            &system,
            "finance.test",
            "account",
            account.id(),
        ));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(repositories.unit_of_work.commit(changes).await.unwrap());
        Self {
            pool: pool.clone(),
            company_id: kit.company_id,
            employee: kit.employee("José"),
            repositories,
            ports: kit.ports.clone(),
            clerk: kit.member(&["employee_payment:create", "employee_payment:read"]),
            system: kit.system(),
            owner: kit.owner(),
            salaries,
            account: account.id(),
        }
    }

    async fn launch(&self) -> Result<RegisterScheduledSalaryOutcome, UseCaseError> {
        RegisterScheduledSalaryUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.system,
                RegisterScheduledSalaryRequest {
                    launch_id: Uuid::now_v7(),
                    partner_id: self.employee,
                    reference_month: date(MONTH),
                    amount: 250_000,
                    due_on: date("2026-10-07"),
                    category_id: self.salaries,
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "finance.EmployeeSalaryLaunchRequested",
                    },
                },
            )
            .await
    }

    async fn launched(&self) -> (Uuid, Uuid) {
        match self.launch().await.unwrap() {
            RegisterScheduledSalaryOutcome::Registered {
                employee_payment_id,
                title_id,
            } => (employee_payment_id, title_id),
            other => panic!("{other:?}"),
        }
    }

    async fn manual(&self) -> Result<RegisterEmployeePaymentResponse, UseCaseError> {
        RegisterEmployeePaymentUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.clerk,
                RegisterEmployeePaymentRequest {
                    retry: None,
                    employee_id: self.employee,
                    kind: Some("salary".to_string()),
                    reference_month: Some("2026-10".to_string()),
                    amount: 250_000,
                    days: None,
                    category_id: self.salaries,
                    notes: None,
                    due_on: Some(date("2026-10-05")),
                    paid_from: None,
                },
            )
            .await
    }

    async fn settle(&self, title_id: Uuid) -> Result<(), UseCaseError> {
        RegisterSettlementUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.owner,
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version: None,
                    installment_number: 1,
                    account_id: self.account,
                    amount: 250_000,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-10-07"),
                },
            )
            .await
            .map(|_| ())
    }

    /// A transaction holding the month's lock, as a commit that took it first.
    async fn hold(&self) -> Transaction<'static, Postgres> {
        let mut tx = self.pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(salary_month_key(
                self.company_id,
                self.employee,
                date(MONTH),
            ))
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
                       AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
                )
                .fetch_one(&self.pool)
                .await
                .unwrap();
                if waiting >= count {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the commit never waited on the salary-month lock");
    }

    /// Registered Salário payments of the month whose payable has no settlement.
    async fn unsettled_registered(&self) -> Vec<(Uuid, String)> {
        sqlx::query_as(
            "SELECT p.id, p.origin FROM finance.employee_payments p
             WHERE p.company_id = $1 AND p.employee_id = $2 AND p.reference_month = $3
               AND p.kind = 'salary' AND p.status = 'registered'
               AND NOT EXISTS (
                   SELECT 1 FROM finance.titles t
                   JOIN finance.settlements s ON s.title_id = t.id AND s.deleted_at IS NULL
                   WHERE t.origin = 'employee_payment' AND t.origin_id = p.id
               )
             ORDER BY p.id",
        )
        .bind(self.company_id)
        .bind(self.employee)
        .bind(date(MONTH))
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn events<E: Event>(&self) -> Vec<E> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY id",
        )
        .bind(E::TYPE)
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

    async fn status(&self, payment_id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM finance.employee_payments WHERE id = $1")
            .bind(payment_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn title_removed(&self, title_id: Uuid) -> bool {
        sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM finance.titles WHERE id = $1")
            .bind(title_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

async fn finish<T: Send + 'static>(task: tokio::task::JoinHandle<T>) -> T {
    tokio::time::timeout(WAIT, task)
        .await
        .expect("a commit hung on the salary-month lock")
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_manual_salary_cancels_the_unsettled_launch_with_its_audit_and_event_in_one_commit(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let (payment_id, title_id) = pg.launched().await;

    let response = pg.manual().await.unwrap();

    let duplicate = response.salary_duplicate.unwrap();
    assert_eq!(duplicate.outcome, SalaryDuplicateOutcome::Canceled);
    assert_eq!(duplicate.canceled_payment_ids, vec![payment_id]);
    assert_eq!(pg.status(payment_id).await, "canceled");
    assert!(pg.title_removed(title_id).await);
    let replaced = pg.events::<ScheduledSalaryReplacedByManual>().await;
    assert_eq!(replaced.len(), 1);
    assert_eq!(replaced[0].employee_payment_id, payment_id);
    assert_eq!(replaced[0].manual_payment_id, response.data.id());
    let xmins: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT xmin::text FROM (
            SELECT xmin FROM finance.employee_payments WHERE id = ANY($1)
            UNION ALL SELECT xmin FROM finance.titles WHERE id = $2
            UNION ALL SELECT xmin FROM outbox.events WHERE event_type = $3
         ) rows",
    )
    .bind(vec![payment_id, response.data.id()])
    .bind(title_id)
    .bind(ScheduledSalaryReplacedByManual::TYPE)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(xmins.len(), 1, "{xmins:?}");
    let cancel: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM outbox.events
         WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = 'finance.employee_payment.cancel'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cancel["payload"]["after"]["reason"], "replaced_by_manual");
}

#[sqlx::test(migrations = false)]
async fn a_launch_with_a_registered_manual_salary_is_rejected_paid_by_hand(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.manual().await.unwrap();

    let outcome = pg.launch().await.unwrap();

    assert_eq!(
        outcome,
        RegisterScheduledSalaryOutcome::Rejected {
            code: "paid_by_hand".to_string()
        }
    );
    assert_eq!(pg.unsettled_registered().await.len(), 1);
    let rejected = pg.events::<ScheduledSalaryRejected>().await;
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "paid_by_hand");
}

/// (a) Both decide before either holds the lock; whichever commits first, the month ends with one
/// registered unsettled Salário, the manual one.
async fn manual_and_scheduled_race(pool: &PgPool, manual_first: bool) {
    let pg = Pg::new(pool).await;
    let held = pg.hold().await;
    let (first, second) = if manual_first { (0, 1) } else { (1, 0) };
    let mut tasks: Vec<Option<tokio::task::JoinHandle<Result<(), UseCaseError>>>> =
        vec![None, None];
    for (position, which) in [(1, first), (2, second)] {
        let racer = pg.clone();
        tasks[which] = Some(tokio::spawn(async move {
            if which == 0 {
                racer.manual().await.map(|_| ())
            } else {
                racer.launch().await.map(|_| ())
            }
        }));
        pg.wait_for_waiters(position).await;
    }
    held.commit().await.unwrap();
    for task in tasks.into_iter().flatten() {
        finish(task).await.unwrap();
    }

    let unsettled = pg.unsettled_registered().await;
    assert_eq!(unsettled.len(), 1, "{unsettled:?}");
    assert_eq!(unsettled[0].1, "manual");
}

#[sqlx::test(migrations = false)]
async fn a_manual_and_a_scheduled_registration_never_both_stay_unsettled_manual_first(
    pool: PgPool,
) {
    manual_and_scheduled_race(&pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_manual_and_a_scheduled_registration_never_both_stay_unsettled_scheduled_first(
    pool: PgPool,
) {
    manual_and_scheduled_race(&pool, false).await;
}

/// (b) A standalone cancel of the launch commits while the manual registration waits on the lock:
/// the manual one decides again and finds nothing to replace.
#[sqlx::test(migrations = false)]
async fn a_standalone_cancel_while_the_manual_registration_waits_is_decided_again(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (payment_id, _) = pg.launched().await;
    let held = pg.hold().await;
    let racer = pg.clone();
    let manual = tokio::spawn(async move { racer.manual().await });
    pg.wait_for_waiters(1).await;

    tokio::time::timeout(
        WAIT,
        CancelEmployeePaymentUseCase::new(pg.repositories.clone())
            .handle(&pg.owner, CancelEmployeePaymentRequest { id: payment_id }),
    )
    .await
    .expect("the standalone cancel waited on the manual registration")
    .unwrap();
    held.commit().await.unwrap();
    let response = finish(manual).await.unwrap();

    assert_eq!(response.salary_duplicate, None);
    assert_eq!(pg.status(payment_id).await, "canceled");
    assert!(
        pg.events::<ScheduledSalaryReplacedByManual>()
            .await
            .is_empty()
    );
}

/// (c) The launch is settled while the manual registration waits: it is decided again, and asked.
#[sqlx::test(migrations = false)]
async fn a_salary_paid_while_the_manual_one_is_typed_is_asked_again(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (payment_id, title_id) = pg.launched().await;
    let held = pg.hold().await;
    let racer = pg.clone();
    let manual = tokio::spawn(async move { racer.manual().await });
    pg.wait_for_waiters(1).await;

    tokio::time::timeout(WAIT, pg.settle(title_id))
        .await
        .expect("the settlement waited on the manual registration")
        .unwrap();
    held.commit().await.unwrap();
    let asked = finish(manual).await.map(|response| response.data.id());

    assert!(
        matches!(
            &asked,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "salary_month_already_paid",
                ..
            }))
        ),
        "{asked:?}"
    );
    assert!(pg.unsettled_registered().await.is_empty());
    assert_eq!(pg.status(payment_id).await, "registered");
    assert!(!pg.title_removed(title_id).await);
}

/// The other automatic salary of the month is paid while a launch waits: the launch is refused all
/// the same.
#[sqlx::test(migrations = false)]
async fn a_settlement_while_another_launch_waits_refuses_the_launch(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (_, title_id) = pg.launched().await;
    let held = pg.hold().await;
    let racer = pg.clone();
    let second = tokio::spawn(async move { racer.launch().await });
    pg.wait_for_waiters(1).await;

    tokio::time::timeout(WAIT, pg.settle(title_id))
        .await
        .expect("the settlement waited on the launch")
        .unwrap();
    held.commit().await.unwrap();

    assert_eq!(
        finish(second).await.unwrap(),
        RegisterScheduledSalaryOutcome::Rejected {
            code: "other_record_salary".to_string()
        }
    );
    assert!(pg.unsettled_registered().await.is_empty());
}

/// (c), the other order: the manual registration cancels first, then the settlement finds the
/// payable removed.
#[sqlx::test(migrations = false)]
async fn a_settlement_after_the_manual_registration_finds_the_payable_removed(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (payment_id, title_id) = pg.launched().await;
    pg.manual().await.unwrap();

    let settled = pg.settle(title_id).await;

    assert!(settled.is_err(), "{settled:?}");
    assert_eq!(pg.status(payment_id).await, "canceled");
    let settlements: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.settlements WHERE title_id = $1")
            .bind(title_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(settlements, 0);
}

/// DBA M1: a commit that carries the salary-month guard and a #78 lock part is refused before
/// it takes any lock or writes anything, not even its inbox row.
#[sqlx::test(migrations = false)]
async fn a_salary_month_commit_with_an_offer_use_is_refused_before_any_write(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let event_id = Uuid::now_v7();
    let changes = Changes {
        inbox: Some(InboxEntry {
            event_id,
            subscriber: "finance.EmployeeSalaryLaunchRequested",
        }),
        salary_month: Some(
            crate::application::repositories::traits::unit_of_work::SalaryMonthGuard::new(
                pg.company_id,
                pg.employee,
                date(MONTH),
                &[],
            ),
        ),
        offer_uses: vec![
            crate::application::repositories::traits::unit_of_work::OfferUse {
                link_id: Uuid::now_v7(),
                offer_id: Uuid::now_v7(),
                offered_to_company_id: pg.company_id,
            },
        ],
        ..Changes::default()
    };

    let result = pg.repositories.unit_of_work.commit(changes).await;

    assert!(
        matches!(&result, Err(shared_kernel::RepositoryError::Unexpected(source))
            if source.to_string().contains("offer_uses")),
        "{result:?}"
    );
    let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.inbox WHERE event_id = $1")
        .bind(event_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inbox, 0);
}

/// The rule leaves valid input alone: a manual Salário paid at registration carries a settlement
/// and a transaction with the guard, and commits.
#[sqlx::test(migrations = false)]
async fn a_manual_salary_paid_at_registration_still_commits_under_the_guard(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let response = RegisterEmployeePaymentUseCase::new(pg.repositories.clone(), pg.ports.clone())
        .handle(
            &pg.clerk,
            RegisterEmployeePaymentRequest {
                retry: None,
                employee_id: pg.employee,
                kind: Some("salary".to_string()),
                reference_month: Some("2026-10".to_string()),
                amount: 250_000,
                days: None,
                category_id: pg.salaries,
                notes: None,
                due_on: None,
                paid_from: Some(crate::application::usecases::commercial::PaidFromInput {
                    card_id: None,
                    installments: None,
                    account_id: pg.account,
                    settled_on: date("2026-10-05"),
                }),
            },
        )
        .await
        .unwrap();

    let (settlements, transactions): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM finance.settlements s
                   JOIN finance.titles t ON t.id = s.title_id
                  WHERE t.origin = 'employee_payment' AND t.origin_id = $1),
                (SELECT count(*) FROM finance.transactions WHERE company_id = $2)",
    )
    .bind(response.data.id())
    .bind(pg.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((settlements, transactions), (1, 1));
}
