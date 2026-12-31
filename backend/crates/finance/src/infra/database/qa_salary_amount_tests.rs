//! QA [Backend] (#74 S3, ADR 0015 C1-S3) against PostgreSQL: the amount change of launched
//! scheduled salary months. Unpaid months take the new amount; paid and partly settled months keep
//! theirs and are answered `title_has_settlements`; the change races a real settlement and the S1b
//! manual-payment cancel in both orders, and a lock timeout is the clerk's 409; a redelivered event
//! changes once; another company is never touched.

use std::sync::Arc;
use std::time::Duration;

use shared_kernel::events::{
    ActionPerformed, EmployeeSalaryLaunchAmountChanged, Event, EventEnvelope, EventSubscriber,
    InboxEntry, ScheduledSalaryAmountChangeRefused, ScheduledSalaryAmountChanged,
};
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use super::unit_of_work::salary_month_key;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::employee_payment::register::{
    RegisterEmployeePaymentRequest, RegisterEmployeePaymentResponse,
    RegisterEmployeePaymentUseCase, SalaryDuplicateOutcome,
};
use crate::application::usecases::employee_payment::scheduled_salary::{
    ChangeScheduledSalaryAmountOutcome, ChangeScheduledSalaryAmountRequest,
    ChangeScheduledSalaryAmountUseCase, RegisterScheduledSalaryOutcome,
    RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::account_kind::AccountKind;

const WAIT: Duration = Duration::from_secs(30);
const OLD: i64 = 250_000;
const NEW: i64 = 380_000;
const TYPED: i64 = 200_000;
const SUBSCRIBER: &str = "finance.EmployeeSalaryLaunchAmountChanged";

#[derive(Clone)]
struct Pg {
    pool: PgPool,
    company_id: Uuid,
    employee: Uuid,
    repositories: Repositories,
    ports: Ports,
    system: Actor,
    owner: Actor,
    clerk: Actor,
    salaries: Uuid,
    account: Uuid,
}

#[derive(Clone, Copy)]
struct Launch {
    launch_id: Uuid,
    payment_id: Uuid,
    title_id: Uuid,
}

/// The stored state of one launch: payment amount, status and version; title version, removal and
/// installment total.
#[derive(Debug, PartialEq, Eq)]
struct Row {
    amount: i64,
    status: String,
    version: i64,
    title_version: i64,
    removed: bool,
    installments: i64,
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
            system: kit.system(),
            owner: kit.owner(),
            clerk: kit.member(&["employee_payment:create", "employee_payment:read"]),
            salaries,
            account: account.id(),
        }
    }

    async fn launched(&self, month: &str) -> Launch {
        let launch_id = Uuid::now_v7();
        let outcome =
            RegisterScheduledSalaryUseCase::new(self.repositories.clone(), self.ports.clone())
                .handle(
                    &self.system,
                    RegisterScheduledSalaryRequest {
                        launch_id,
                        partner_id: self.employee,
                        reference_month: date(month),
                        amount: OLD,
                        due_on: date("2026-11-07"),
                        category_id: self.salaries,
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
        Launch {
            launch_id,
            payment_id: employee_payment_id,
            title_id,
        }
    }

    fn request(&self, launch_id: Uuid, amount: i64) -> ChangeScheduledSalaryAmountRequest {
        ChangeScheduledSalaryAmountRequest {
            launch_id,
            change_id: Uuid::now_v7(),
            amount,
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: SUBSCRIBER,
            },
        }
    }

    async fn handle(
        &self,
        request: ChangeScheduledSalaryAmountRequest,
    ) -> Result<ChangeScheduledSalaryAmountOutcome, UseCaseError> {
        ChangeScheduledSalaryAmountUseCase::new(self.repositories.clone())
            .handle(&self.system, request)
            .await
    }

    async fn change(
        &self,
        launch_id: Uuid,
        amount: i64,
    ) -> Result<ChangeScheduledSalaryAmountOutcome, UseCaseError> {
        self.handle(self.request(launch_id, amount)).await
    }

    async fn settle(
        &self,
        title_id: Uuid,
        version: Option<i64>,
        amount: i64,
    ) -> Result<(), UseCaseError> {
        RegisterSettlementUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.owner,
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version,
                    installment_number: 1,
                    account_id: self.account,
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-11-05"),
                },
            )
            .await
            .map(|_| ())
    }

    async fn manual(
        &self,
        kind: &str,
        month: &str,
    ) -> Result<RegisterEmployeePaymentResponse, UseCaseError> {
        RegisterEmployeePaymentUseCase::new(self.repositories.clone(), self.ports.clone())
            .confirming_smaller_salary(true)
            .handle(
                &self.clerk,
                RegisterEmployeePaymentRequest {
                    retry: None,
                    employee_id: self.employee,
                    kind: Some(kind.to_string()),
                    reference_month: Some(month.to_string()),
                    amount: TYPED,
                    days: None,
                    category_id: self.salaries,
                    notes: None,
                    due_on: Some(date("2026-11-05")),
                    paid_from: None,
                },
            )
            .await
    }

    async fn row(&self, payment_id: Uuid) -> Row {
        let (amount, status, version, title_version, removed, installments): (
            i64,
            String,
            i64,
            i64,
            bool,
            i64,
        ) = sqlx::query_as(
            "SELECT p.amount, p.status, p.version, t.version, t.deleted_at IS NOT NULL,
                    (SELECT coalesce(sum(i.amount), 0)::bigint FROM finance.installments i
                      WHERE i.title_id = t.id)
             FROM finance.employee_payments p
             JOIN finance.titles t ON t.origin = 'employee_payment' AND t.origin_id = p.id
             WHERE p.id = $1",
        )
        .bind(payment_id)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        Row {
            amount,
            status,
            version,
            title_version,
            removed,
            installments,
        }
    }

    /// The single installment's (amount, settled).
    async fn installment(&self, title_id: Uuid) -> (i64, i64) {
        sqlx::query_as("SELECT amount, settled FROM finance.installments WHERE title_id = $1")
            .bind(title_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn settlements(&self, title_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.settlements WHERE title_id = $1 AND deleted_at IS NULL",
        )
        .bind(title_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// A transaction holding a row lock, as a writer that is not done yet.
    async fn hold_row(&self, table: &str, id: Uuid) -> Transaction<'static, Postgres> {
        let mut tx = self.pool.begin().await.unwrap();
        let sql = match table {
            "titles" => "SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE",
            "employee_payments" => {
                "SELECT id FROM finance.employee_payments WHERE id = $1 FOR UPDATE"
            }
            other => panic!("no row lock for {other}"),
        };
        sqlx::query(sql).bind(id).execute(&mut *tx).await.unwrap();
        tx
    }

    /// A transaction holding the S1b salary-month lock of `month`.
    async fn hold_month(&self, month: &str) -> Transaction<'static, Postgres> {
        let mut tx = self.pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(salary_month_key(
                self.company_id,
                self.employee,
                date(month),
            ))
            .execute(&mut *tx)
            .await
            .unwrap();
        tx
    }

    /// Waits until `count` backends of this database wait on a lock.
    async fn wait_for_waiters(&self, count: i64) {
        tokio::time::timeout(WAIT, async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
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
        .unwrap_or_else(|_| panic!("{count} writer(s) never waited on a lock"));
    }

    /// Events of type `E` in the outbox, with the company they were published for (the
    /// `company_id` of their payload).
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

    async fn audits(&self, action: &str) -> Vec<ActionPerformed> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1
             ORDER BY id",
        )
        .bind(action)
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

    /// The real subscriber `app` registers, built over this database.
    fn subscriber(&self) -> Arc<dyn EventSubscriber> {
        crate::infra::events::subscribers(
            self.pool.clone(),
            self.ports.partners.clone(),
            self.ports.products.clone(),
            self.ports.harvests.clone(),
            self.ports.tickets.clone(),
            self.ports.stock.clone(),
            self.ports.members.clone(),
            self.ports.plantings.clone(),
            self.ports.purchase_requests.clone(),
            Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
        )
        .into_iter()
        .find(|subscriber| subscriber.name() == SUBSCRIBER)
        .expect("the amount change subscriber is registered")
    }

    fn envelope(&self, launch_id: Uuid, change_id: Uuid, amount: i64) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &EmployeeSalaryLaunchAmountChanged {
                company_id: self.company_id,
                launch_id,
                change_id,
                amount,
            },
        )
    }
}

async fn finish<T: Send + 'static>(task: tokio::task::JoinHandle<T>) -> T {
    tokio::time::timeout(WAIT, task)
        .await
        .expect("a writer hung")
        .unwrap()
}

fn is_conflict<T: std::fmt::Debug>(result: &Result<T, UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    )
}

/// AC: a raise reaches the unpaid launched months only. A paid month and a partly settled month
/// keep their amount and are answered `title_has_settlements` (staff's list of months paid at the
/// old amount); manual payments and other kinds never change. The month's advance comes off the new
/// gross once (FOL-31), and what is left is then paid in full.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_raise_changes_the_unpaid_launched_months_and_reports_the_settled_ones(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let paid = pg.launched("2026-08-01").await;
    pg.settle(paid.title_id, None, OLD).await.unwrap();
    let partly = pg.launched("2026-09-01").await;
    pg.settle(partly.title_id, None, 1_000).await.unwrap();
    let october = pg.launched("2026-10-01").await;
    let november = pg.launched("2026-11-01").await;
    let manual = pg.manual("salary", "2026-12").await.unwrap().data;
    let advance = pg.manual("advance", "2026-10").await.unwrap().data;
    let before_paid = pg.row(paid.payment_id).await;
    let before_partly = pg.row(partly.payment_id).await;
    let before_october = pg.row(october.payment_id).await;
    let before_manual = pg.row(manual.id()).await;
    let before_advance = pg.row(advance.id()).await;

    let mut outcomes = Vec::new();
    for launch in [paid, partly, october, november] {
        outcomes.push(pg.change(launch.launch_id, NEW).await.unwrap());
    }

    let refused = ChangeScheduledSalaryAmountOutcome::Refused {
        code: "title_has_settlements".to_string(),
    };
    let changed = ChangeScheduledSalaryAmountOutcome::Changed;
    assert_eq!(
        outcomes,
        vec![refused.clone(), refused, changed.clone(), changed]
    );
    assert_eq!(pg.row(paid.payment_id).await, before_paid);
    assert_eq!(pg.row(partly.payment_id).await, before_partly);
    assert_eq!(pg.row(manual.id()).await, before_manual);
    assert_eq!(pg.row(advance.id()).await, before_advance);
    assert_eq!(
        pg.row(october.payment_id).await,
        Row {
            amount: NEW - TYPED,
            installments: NEW - TYPED,
            version: before_october.version + 1,
            title_version: before_october.title_version + 1,
            ..before_october
        }
    );
    assert_eq!(pg.row(november.payment_id).await.installments, NEW);

    let answers = pg.events::<ScheduledSalaryAmountChanged>().await;
    assert_eq!(
        answers
            .iter()
            .map(|answer| (answer.launch_id, answer.amount, answer.company_id))
            .collect::<Vec<_>>(),
        vec![
            (october.launch_id, NEW, pg.company_id),
            (november.launch_id, NEW, pg.company_id)
        ]
    );
    let refusals = pg.events::<ScheduledSalaryAmountChangeRefused>().await;
    assert_eq!(
        refusals
            .iter()
            .map(|refusal| (refusal.launch_id, refusal.code.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (paid.launch_id, "title_has_settlements"),
            (partly.launch_id, "title_has_settlements")
        ]
    );
    let mut audits = pg
        .audits("finance.employee_payment.salary_amount_change")
        .await;
    audits.retain(|audit| audit.after.as_ref().unwrap()["change_id"].is_string());
    assert_eq!(audits.len(), 2);
    let audit = &audits[0];
    assert_eq!(audit.entity_id, october.payment_id);
    assert_eq!(audit.company_id, Some(pg.company_id));
    let (before, after) = (
        audit.before.as_ref().unwrap(),
        audit.after.as_ref().unwrap(),
    );
    assert_eq!(before["gross_amount"], OLD);
    assert_eq!(before["amount"], OLD - TYPED);
    assert_eq!(after["gross_amount"], NEW);
    assert_eq!(after["amount"], NEW - TYPED);
    assert_eq!(after["title_id"], october.title_id.to_string());
    assert_eq!(audit.personal_fields, ["/amount", "/gross_amount"]);
    assert_eq!(audit.subject_ids, vec![pg.employee]);
    assert_eq!(
        audit.read_permission.as_deref(),
        Some("employee_payment:read")
    );
    assert_eq!(
        pg.audits("finance.employee_payment.salary_amount_change_refuse")
            .await
            .len(),
        2
    );

    let left = NEW - TYPED;
    pg.settle(october.title_id, None, left).await.unwrap();
    assert_eq!(pg.installment(october.title_id).await, (left, left));
}

/// Negative controls: a manual Salário is never matched, even with its own id as the launch; an
/// amount of zero is an error that writes nothing and leaves the event to be redelivered; the
/// same amount on a settled payable is still a refusal.
#[sqlx::test(migrations = false)]
async fn qa_s3_negative_controls_change_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let manual = pg.manual("salary", "2026-12").await.unwrap().data;
    let launch = pg.launched("2026-11-01").await;
    let settled = pg.launched("2026-10-01").await;
    pg.settle(settled.title_id, None, 1_000).await.unwrap();
    let before_manual = pg.row(manual.id()).await;
    let before_launch = pg.row(launch.payment_id).await;

    assert_eq!(
        pg.change(manual.id(), NEW).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "not_found".to_string()
        }
    );
    assert_eq!(pg.row(manual.id()).await, before_manual);

    let zero = pg.request(launch.launch_id, 0);
    let event_id = zero.inbox.event_id;
    let result = pg.handle(zero).await;
    assert!(result.is_err(), "{result:?}");
    assert_eq!(pg.row(launch.payment_id).await, before_launch);
    let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.inbox WHERE event_id = $1")
        .bind(event_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inbox, 0, "an invalid amount must be redelivered");
    assert!(pg.events::<ScheduledSalaryAmountChanged>().await.is_empty());

    assert_eq!(
        pg.change(settled.launch_id, OLD).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "title_has_settlements".to_string()
        }
    );
}

/// The real subscriber, the same envelope delivered three times: one write, one answer, one audit,
/// one inbox entry. A new envelope with the same change and amount answers `Changed` again without
/// writing the payment or the payable.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_redelivered_event_changes_the_month_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let before = pg.row(launch.payment_id).await;
    let subscriber = pg.subscriber();
    let change_id = Uuid::now_v7();
    let envelope = pg.envelope(launch.launch_id, change_id, NEW);

    for _ in 0..3 {
        subscriber.handle(&envelope).await.unwrap();
    }

    let after = pg.row(launch.payment_id).await;
    assert_eq!(after.amount, NEW);
    assert_eq!(after.installments, NEW);
    assert_eq!(after.version, before.version + 1);
    assert_eq!(after.title_version, before.title_version + 1);
    assert_eq!(pg.events::<ScheduledSalaryAmountChanged>().await.len(), 1);
    assert_eq!(
        pg.audits("finance.employee_payment.salary_amount_change")
            .await
            .len(),
        1
    );
    let inbox: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.inbox WHERE event_id = $1 AND subscriber = $2",
    )
    .bind(envelope.id)
    .bind(SUBSCRIBER)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(inbox, 1);

    subscriber
        .handle(&pg.envelope(launch.launch_id, change_id, NEW))
        .await
        .unwrap();
    assert_eq!(pg.row(launch.payment_id).await, after);
    let answers = pg.events::<ScheduledSalaryAmountChanged>().await;
    assert_eq!(answers.len(), 2);
    assert!(
        answers
            .iter()
            .all(|answer| answer.change_id == change_id && answer.amount == NEW)
    );
    assert_eq!(
        pg.audits("finance.employee_payment.scheduled_salary_amount_answer")
            .await
            .len(),
        1
    );
}

/// Company isolation: an event of company B naming company A's launch is `not_found` in B and
/// leaves A untouched; A's change leaves B's month of the same reference untouched.
#[sqlx::test(migrations = false)]
async fn qa_s3_another_company_is_never_touched(pool: PgPool) {
    let a = Pg::new(&pool).await;
    let b = Pg::new(&pool).await;
    let in_a = a.launched("2026-11-01").await;
    let in_b = b.launched("2026-11-01").await;
    let before_a = a.row(in_a.payment_id).await;
    let before_b = b.row(in_b.payment_id).await;

    b.subscriber()
        .handle(&b.envelope(in_a.launch_id, Uuid::now_v7(), NEW))
        .await
        .unwrap();

    assert_eq!(a.row(in_a.payment_id).await, before_a);
    let refusals = a.events::<ScheduledSalaryAmountChangeRefused>().await;
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].company_id, b.company_id);
    assert_eq!(refusals[0].code, "not_found");

    a.subscriber()
        .handle(&a.envelope(in_a.launch_id, Uuid::now_v7(), NEW))
        .await
        .unwrap();
    assert_eq!(a.row(in_a.payment_id).await.amount, NEW);
    assert_eq!(b.row(in_b.payment_id).await, before_b);
    let answers = a.events::<ScheduledSalaryAmountChanged>().await;
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].company_id, a.company_id);
}

/// Race with a real settlement, the settlement first: both wait on the payable's row, the
/// settlement queued first. It commits; the change hits the version check and fails with nothing
/// written, and its redelivery (same event) refuses `title_has_settlements`.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_settlement_that_wins_the_race_turns_the_change_into_a_refusal(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let held = pg.hold_row("titles", launch.title_id).await;
    let settler = pg.clone();
    let settlement = tokio::spawn(async move { settler.settle(launch.title_id, None, OLD).await });
    pg.wait_for_waiters(1).await;
    let request = pg.request(launch.launch_id, NEW);
    let redelivery = ChangeScheduledSalaryAmountRequest {
        inbox: request.inbox,
        ..request
    };
    let changer = pg.clone();
    let change = tokio::spawn(async move { changer.handle(request).await });
    pg.wait_for_waiters(2).await;
    held.rollback().await.unwrap();

    finish(settlement).await.unwrap();
    let change = finish(change).await;
    assert!(is_conflict(&change), "{change:?}");
    assert_eq!(pg.row(launch.payment_id).await.amount, OLD);
    assert_eq!(pg.row(launch.payment_id).await.installments, OLD);
    assert_eq!(pg.installment(launch.title_id).await, (OLD, OLD));
    assert!(pg.events::<ScheduledSalaryAmountChanged>().await.is_empty());

    assert_eq!(
        pg.handle(redelivery).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "title_has_settlements".to_string()
        }
    );
    assert_eq!(pg.row(launch.payment_id).await.amount, OLD);
}

/// Race with a real settlement, the change first: the settlement (which read the old payable)
/// gets a conflict and writes no settlement row; the clerk reloads and pays the new amount.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_change_that_wins_the_race_makes_the_settlement_a_conflict(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let held = pg.hold_row("titles", launch.title_id).await;
    let changer = pg.clone();
    let change = tokio::spawn(async move { changer.change(launch.launch_id, NEW).await });
    pg.wait_for_waiters(1).await;
    let settler = pg.clone();
    let settlement = tokio::spawn(async move { settler.settle(launch.title_id, None, OLD).await });
    pg.wait_for_waiters(2).await;
    held.rollback().await.unwrap();

    assert_eq!(
        finish(change).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Changed
    );
    let settlement = finish(settlement).await;
    assert!(is_conflict(&settlement), "{settlement:?}");
    assert_eq!(pg.settlements(launch.title_id).await, 0);
    assert_eq!(pg.row(launch.payment_id).await.installments, NEW);

    pg.settle(launch.title_id, None, NEW).await.unwrap();
    assert_eq!(pg.installment(launch.title_id).await, (NEW, NEW));
}

/// Race with the S1b manual Salário, the change first: the manual registration read the month,
/// waits on the month's lock while the change commits, then finds the payment's version changed,
/// decides again and cancels the launch (at its new amount). The change redelivered afterwards
/// refuses `payment_canceled`.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_change_before_the_manual_salario_is_seen_by_its_new_decision(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let held = pg.hold_month("2026-11-01").await;
    let clerk = pg.clone();
    let manual = tokio::spawn(async move { clerk.manual("salary", "2026-11").await });
    pg.wait_for_waiters(1).await;

    assert_eq!(
        pg.change(launch.launch_id, NEW).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Changed
    );
    held.commit().await.unwrap();

    let response = finish(manual).await.unwrap();
    let duplicate = response.salary_duplicate.unwrap();
    assert_eq!(duplicate.outcome, SalaryDuplicateOutcome::Canceled);
    assert_eq!(duplicate.canceled_payment_ids, vec![launch.payment_id]);
    let row = pg.row(launch.payment_id).await;
    assert_eq!(row.status, "canceled");
    assert!(row.removed);
    assert_eq!(row.amount, NEW);

    assert_eq!(
        pg.change(launch.launch_id, 400_000).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "payment_canceled".to_string()
        }
    );
    assert_eq!(pg.row(launch.payment_id).await, row);
}

/// Race with the S1b manual Salário, the manual one first: both wait on the payment's row, the
/// manual registration queued first. It cancels the launch; the change, which read the registered
/// payment, hits the version check and fails with nothing written; its redelivery refuses
/// `payment_canceled`.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_manual_salario_that_wins_the_race_turns_the_change_into_a_refusal(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let held = pg.hold_row("employee_payments", launch.payment_id).await;
    let clerk = pg.clone();
    let manual = tokio::spawn(async move { clerk.manual("salary", "2026-11").await });
    pg.wait_for_waiters(1).await;
    let request = pg.request(launch.launch_id, NEW);
    let redelivery = ChangeScheduledSalaryAmountRequest {
        inbox: request.inbox,
        ..request
    };
    let changer = pg.clone();
    let change = tokio::spawn(async move { changer.handle(request).await });
    pg.wait_for_waiters(2).await;
    held.rollback().await.unwrap();

    let response = finish(manual).await.unwrap();
    assert_eq!(
        response.salary_duplicate.unwrap().outcome,
        SalaryDuplicateOutcome::Canceled
    );
    let change = finish(change).await;
    assert!(is_conflict(&change), "{change:?}");
    let row = pg.row(launch.payment_id).await;
    assert_eq!(
        (row.status.as_str(), row.removed, row.amount),
        ("canceled", true, OLD)
    );
    assert!(pg.events::<ScheduledSalaryAmountChanged>().await.is_empty());

    assert_eq!(
        pg.handle(redelivery).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "payment_canceled".to_string()
        }
    );
    assert_eq!(pg.row(launch.payment_id).await, row);
}

/// The manual Salário waits on a change that holds the payment's row past `lock_timeout` (10 s):
/// the clerk gets the generic contention conflict (409) and nothing is written. Once the change
/// commits, the clerk's retry cancels the launch.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_manual_salario_blocked_by_a_change_past_the_lock_timeout_is_a_conflict(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let held = pg.hold_row("titles", launch.title_id).await;
    let changer = pg.clone();
    let change = tokio::spawn(async move { changer.change(launch.launch_id, NEW).await });
    pg.wait_for_waiters(1).await;

    let started = std::time::Instant::now();
    let blocked = tokio::time::timeout(WAIT, pg.manual("salary", "2026-11"))
        .await
        .expect("the manual registration hung past its lock timeout")
        .map(|response| response.data.id());
    assert!(
        matches!(
            &blocked,
            Err(UseCaseError::Repository(RepositoryError::Conflict(code)))
                if code == "finance.contention"
        ),
        "{blocked:?}"
    );
    assert!(
        started.elapsed() >= Duration::from_secs(9),
        "{:?}",
        started.elapsed()
    );
    let manuals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.employee_payments WHERE company_id = $1 AND origin = 'manual'",
    )
    .bind(pg.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(manuals, 0);
    assert_eq!(pg.row(launch.payment_id).await.status, "registered");

    held.rollback().await.unwrap();
    assert_eq!(
        finish(change).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Changed
    );
    let retry = pg.manual("salary", "2026-11").await.unwrap();
    assert_eq!(
        retry.salary_duplicate.unwrap().canceled_payment_ids,
        vec![launch.payment_id]
    );
    assert_eq!(pg.row(launch.payment_id).await.status, "canceled");
}

/// DBA T3, two connections: a settlement written but not yet committed (title version bumped,
/// installment settled, settlement row inserted) while the change runs. The change read the
/// payable without the settlement and waits on its row; once the settlement commits the change
/// fails on the version check and rolls back whole (payment included), and its redelivery refuses
/// `title_has_settlements`.
#[sqlx::test(migrations = false)]
async fn qa_s3_a_held_uncommitted_settlement_turns_the_change_into_a_refusal(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let before = pg.row(launch.payment_id).await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.titles SET version = version + 1 WHERE id = $1")
        .bind(launch.title_id)
        .execute(&mut *held)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.installments SET settled = amount WHERE title_id = $1")
        .bind(launch.title_id)
        .execute(&mut *held)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at, kind)
         VALUES ($1, $2, $3, 1, $4, $5, 0, 0, DATE '2026-11-05', now(), 'payment')",
    )
    .bind(Uuid::now_v7())
    .bind(pg.company_id)
    .bind(launch.title_id)
    .bind(pg.account)
    .bind(OLD)
    .execute(&mut *held)
    .await
    .unwrap();
    let request = pg.request(launch.launch_id, NEW);
    let redelivery = ChangeScheduledSalaryAmountRequest {
        inbox: request.inbox,
        ..request
    };
    let changer = pg.clone();
    let change = tokio::spawn(async move { changer.handle(request).await });
    pg.wait_for_waiters(1).await;
    held.commit().await.unwrap();

    let change = finish(change).await;
    assert!(is_conflict(&change), "{change:?}");
    let row = pg.row(launch.payment_id).await;
    assert_eq!(row.amount, OLD);
    assert_eq!(
        row.version, before.version,
        "the payment's write rolled back"
    );
    assert_eq!(pg.installment(launch.title_id).await, (OLD, OLD));
    assert!(pg.events::<ScheduledSalaryAmountChanged>().await.is_empty());

    assert_eq!(
        pg.handle(redelivery).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "title_has_settlements".to_string()
        }
    );
    assert_eq!(pg.row(launch.payment_id).await.amount, OLD);
}
