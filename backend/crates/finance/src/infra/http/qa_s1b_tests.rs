//! QA [Backend] #74 S1b, finance side (AC-35, ADR 0015 C1-S1b, Deltas A.1 and A.6), through the
//! real router and PostgreSQL: a manual Salário cancels the unsettled automatic launch of its month
//! in the same commit, a settled one only warns, the scheduled side rejects `paid_by_hand`, the
//! Database Architect's T1 (a settlement or a cancel in flight) and T2 (the lock timeout is a 409),
//! and the permission contract of the 201's ids.

use std::sync::Arc;
use std::time::{Duration, Instant};

use shared_kernel::events::{
    ActionPerformed, EmployeeSalaryLaunchRequested, Event, ScheduledSalaryRejected,
    ScheduledSalaryReplacedByManual,
};

use super::*;

#[path = "closed_payroll_month_tests.rs"]
mod closed_payroll_month;

const WAIT: Duration = Duration::from_secs(30);
const CREATE: &[&str] = &["employee_payment:create"];
const CREATE_READ: &[&str] = &["employee_payment:create", "employee_payment:read"];

#[derive(Clone)]
struct Scene {
    api: Arc<Api>,
    jose: Uuid,
    salaries: String,
    cash: String,
}

struct Launch {
    launch_id: Uuid,
    payment: Uuid,
    title: Uuid,
}

async fn scene(pool: &PgPool) -> Scene {
    let api = api(pool).await;
    let jose = Uuid::now_v7();
    api.partners.set(api.company_id, jose, "José");
    api.partners.set_types(
        api.company_id,
        jose,
        &[shared_kernel::value_objects::PartnerType::Employee],
    );
    let salaries = api.category("Salários").await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 1_000_000, "opening_on": "2026-01-01" }),
        )
        .await;
    Scene {
        api: Arc::new(api),
        jose,
        salaries,
        cash: id(&cash),
    }
}

impl Scene {
    fn launch_event(&self, month: &str) -> EmployeeSalaryLaunchRequested {
        EmployeeSalaryLaunchRequested {
            company_id: self.api.company_id,
            launch_id: Uuid::now_v7(),
            partner_id: self.jose,
            reference_month: format!("{month}-01").parse().unwrap(),
            amount: 250_000,
            due_on: format!("{month}-07").parse().unwrap(),
            category_id: self.salaries.parse().unwrap(),
        }
    }

    /// The automatic launch of a month, delivered as staff sends it.
    async fn launch(&self, month: &str) -> Launch {
        let event = self.launch_event(month);
        self.api.deliver(&event).await;
        let payment = self.payment_of(event.launch_id).await.expect("launched");
        Launch {
            launch_id: event.launch_id,
            payment,
            title: self.title_of(payment).await,
        }
    }

    async fn payment_of(&self, launch_id: Uuid) -> Option<Uuid> {
        sqlx::query_scalar(
            "SELECT id FROM finance.employee_payments WHERE company_id = $1 AND origin_id = $2",
        )
        .bind(self.api.company_id)
        .bind(launch_id)
        .fetch_optional(&self.api.pool)
        .await
        .unwrap()
    }

    async fn title_of(&self, payment: Uuid) -> Uuid {
        sqlx::query_scalar(
            "SELECT id FROM finance.titles WHERE origin = 'employee_payment' AND origin_id = $1",
        )
        .bind(payment)
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }

    fn body(&self, kind: &str, month: &str) -> Value {
        json!({
            "employee_id": self.jose, "kind": kind, "reference_month": month, "amount": 250_000,
            "category_id": self.salaries, "due_on": "2026-10-05",
            "confirm_smaller_salary": true
        })
    }

    async fn register(&self, granted: Option<&[&str]>, body: Value) -> (StatusCode, Value) {
        self.api
            .call(granted, Method::POST, "/employee-payments", Some(body))
            .await
    }

    /// A manual payment that must be created; returns the 201 body.
    async fn manual(&self, granted: &[&str], kind: &str, month: &str) -> Value {
        let (status, body) = self.register(Some(granted), self.body(kind, month)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body
    }

    async fn settle(&self, title: Uuid, amount: i64) -> (StatusCode, Value) {
        self.api
            .owner(
                Method::POST,
                "/settlements",
                Some(json!({
                    "title_id": title, "installment_number": 1, "account_id": self.cash,
                    "amount": amount, "settled_on": "2026-10-07"
                })),
            )
            .await
    }

    async fn cancel(&self, payment: Uuid) -> (StatusCode, Value) {
        self.api
            .owner(
                Method::POST,
                &format!("/employee-payments/{payment}/cancel"),
                None,
            )
            .await
    }

    async fn status(&self, payment: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM finance.employee_payments WHERE id = $1")
            .bind(payment)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    async fn title_removed(&self, title: Uuid) -> bool {
        sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM finance.titles WHERE id = $1")
            .bind(title)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    async fn settlements(&self, title: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.settlements WHERE title_id = $1 AND deleted_at IS NULL",
        )
        .bind(title)
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }

    async fn payments(&self, origin: &str, status: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.employee_payments
             WHERE company_id = $1 AND employee_id = $2 AND kind = 'salary'
               AND origin = $3 AND status = $4",
        )
        .bind(self.api.company_id)
        .bind(self.jose)
        .bind(origin)
        .bind(status)
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }

    async fn events<E: Event>(&self) -> Vec<E> {
        let rows: Vec<Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY id",
        )
        .bind(E::TYPE)
        .fetch_all(&self.api.pool)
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

    async fn audits(&self, action: &str, entity_id: Uuid) -> Vec<ActionPerformed> {
        self.events::<ActionPerformed>()
            .await
            .into_iter()
            .filter(|audit| audit.action == action && audit.entity_id == entity_id)
            .collect()
    }
}

fn month_key(company_id: Uuid, employee_id: Uuid, month: &str) -> String {
    format!("finance.salary_month:{company_id}:{employee_id}:{month}")
}

// ---------------------------------------------------------------- AC-35, case by case

/// Unsettled automatic launch (overdue: due 07/10, today later): canceled in the manual payment's
/// commit, payable removed, audited with the clerk, `replaced_by_manual` and the manual id, one
/// event. Another month's launch is untouched.
#[sqlx::test(migrations = false)]
async fn qa_s1b_an_unsettled_launch_is_canceled_with_the_clerk_reason_and_one_event(pool: PgPool) {
    let s = scene(&pool).await;
    let october = s.launch("2026-10").await;
    let september = s.launch("2026-09").await;

    let body = s.manual(CREATE_READ, "salary", "2026-10").await;

    let manual: Uuid = body["data"]["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(
        body["salary_duplicate"],
        json!({ "reference_month": "2026-10", "outcome": "canceled", "canceled_payment_ids": [october.payment] })
    );
    assert_eq!(s.status(october.payment).await, "canceled");
    assert!(s.title_removed(october.title).await);
    assert_eq!(s.status(september.payment).await, "registered");
    assert!(!s.title_removed(september.title).await);
    assert_eq!(s.status(manual).await, "registered");

    let cancels = s
        .audits("finance.employee_payment.cancel", october.payment)
        .await;
    assert_eq!(cancels.len(), 1);
    let cancel = &cancels[0];
    assert_eq!(cancel.actor, CallerKind::User(s.api.user_id));
    let after = cancel.after.as_ref().unwrap();
    assert_eq!(after["reason"], "replaced_by_manual");
    assert_eq!(after["manual_payment_id"], json!(manual));
    assert_eq!(after["status"], "canceled");
    assert_eq!(cancel.before.as_ref().unwrap()["status"], "registered");
    assert!(cancel.personal_fields.contains(&"/amount".to_string()));
    assert_eq!(
        cancel.read_permission.as_deref(),
        Some("employee_payment:read")
    );
    assert!(
        s.audits("finance.employee_payment.cancel", september.payment)
            .await
            .is_empty()
    );
    assert_eq!(
        s.audits("finance.employee_payment.register", manual)
            .await
            .len(),
        1
    );

    let replaced = s.events::<ScheduledSalaryReplacedByManual>().await;
    assert_eq!(
        replaced,
        vec![ScheduledSalaryReplacedByManual {
            company_id: s.api.company_id,
            launch_id: october.launch_id,
            employee_payment_id: october.payment,
            manual_payment_id: manual,
        }]
    );
}

/// Any settlement, partial or full: a warning only, nothing canceled, no event, no cancel audit.
#[sqlx::test(migrations = false)]
async fn qa_s1b_a_partially_or_fully_settled_launch_only_warns(pool: PgPool) {
    let s = scene(&pool).await;
    for (paid, month) in [(100_000, "2026-09"), (250_000, "2026-10")] {
        let launch = s.launch(month).await;
        let (status, settled) = s.settle(launch.title, paid).await;
        assert_eq!(status, StatusCode::CREATED, "{settled}");

        let body = s.manual(CREATE_READ, "salary", month).await;

        assert_eq!(
            body["salary_duplicate"],
            json!({ "reference_month": month, "outcome": "warning", "canceled_payment_ids": [] }),
            "paid {paid}"
        );
        assert_eq!(s.status(launch.payment).await, "registered");
        assert!(!s.title_removed(launch.title).await);
        assert_eq!(s.settlements(launch.title).await, 1);
        assert!(
            s.audits("finance.employee_payment.cancel", launch.payment)
                .await
                .is_empty()
        );
        assert!(
            s.events::<ScheduledSalaryReplacedByManual>()
                .await
                .iter()
                .all(|event| event.employee_payment_id != launch.payment)
        );
    }
}

/// One settled and one unsettled launch in the month, from before finance refused the second:
/// `canceled` wins and lists only the unsettled.
#[sqlx::test(migrations = false)]
async fn qa_s1b_canceled_wins_over_warning_and_lists_only_the_unsettled(pool: PgPool) {
    let s = scene(&pool).await;
    let settled = s.launch("2026-09").await;
    let open = s.launch("2026-10").await;
    sqlx::query(
        "UPDATE finance.employee_payments SET reference_month = '2026-10-01' WHERE id = $1",
    )
    .bind(settled.payment)
    .execute(&s.api.pool)
    .await
    .unwrap();
    assert_eq!(s.settle(settled.title, 50_000).await.0, StatusCode::CREATED);

    let body = s.manual(CREATE_READ, "salary", "2026-10").await;

    assert_eq!(body["salary_duplicate"]["outcome"], "canceled");
    assert_eq!(
        body["salary_duplicate"]["canceled_payment_ids"],
        json!([open.payment])
    );
    assert_eq!(s.status(settled.payment).await, "registered");
    assert_eq!(s.status(open.payment).await, "canceled");
    assert_eq!(s.events::<ScheduledSalaryReplacedByManual>().await.len(), 1);
}

/// No automatic launch (none at all, or only an already canceled one): `null`, nothing else.
#[sqlx::test(migrations = false)]
async fn qa_s1b_without_an_automatic_launch_the_answer_is_null(pool: PgPool) {
    let s = scene(&pool).await;
    let body = s.manual(CREATE_READ, "salary", "2026-10").await;
    assert!(body.as_object().unwrap().contains_key("salary_duplicate"));
    assert_eq!(body["salary_duplicate"], Value::Null);

    let canceled = s.launch("2026-11").await;
    assert_eq!(s.cancel(canceled.payment).await.0, StatusCode::OK);
    let body = s.manual(CREATE_READ, "salary", "2026-11").await;
    assert_eq!(body["salary_duplicate"], Value::Null);
    assert!(
        s.events::<ScheduledSalaryReplacedByManual>()
            .await
            .is_empty()
    );
}

/// Other kinds of the same month (vale, 13º, férias) and a Salário of another month: `null`, the
/// launch stays registered. A second manual Salário after the replacement finds nothing either.
#[sqlx::test(migrations = false)]
async fn qa_s1b_other_kinds_other_months_and_a_second_manual_change_nothing(pool: PgPool) {
    let s = scene(&pool).await;
    let launch = s.launch("2026-10").await;

    for kind in ["advance", "thirteenth_salary", "vacation"] {
        let body = s.manual(CREATE_READ, kind, "2026-10").await;
        assert_eq!(body["salary_duplicate"], Value::Null, "{kind}");
    }
    let body = s.manual(CREATE_READ, "salary", "2026-11").await;
    assert_eq!(body["salary_duplicate"], Value::Null);
    assert_eq!(s.status(launch.payment).await, "registered");
    assert!(!s.title_removed(launch.title).await);
    assert!(
        s.events::<ScheduledSalaryReplacedByManual>()
            .await
            .is_empty()
    );

    let first = s.manual(CREATE_READ, "salary", "2026-10").await;
    assert_eq!(first["salary_duplicate"]["outcome"], "canceled");
    let second = s.manual(CREATE_READ, "salary", "2026-10").await;
    assert_eq!(second["salary_duplicate"], Value::Null);
    assert_eq!(s.events::<ScheduledSalaryReplacedByManual>().await.len(), 1);
    assert_eq!(s.payments("manual", "registered").await, 3);
}

/// A manual Salário registered as already paid (`paid_from`) replaces the launch the same way;
/// its own settlement is not the launch's.
#[sqlx::test(migrations = false)]
async fn qa_s1b_a_manual_salary_already_paid_also_replaces_the_launch(pool: PgPool) {
    let s = scene(&pool).await;
    let launch = s.launch("2026-10").await;
    let mut body = s.body("salary", "2026-10");
    body.as_object_mut().unwrap().remove("due_on");
    body["paid_from"] = json!({ "account_id": s.cash, "settled_on": "2026-10-05" });

    let (status, answer) = s.register(Some(CREATE_READ), body).await;

    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["salary_duplicate"]["outcome"], "canceled");
    assert_eq!(s.status(launch.payment).await, "canceled");
    let manual: Uuid = answer["data"]["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(s.settlements(s.title_of(manual).await).await, 1);
}

// ---------------------------------------------------------------- the scheduled side

/// A registered manual Salário: the launch is rejected `paid_by_hand`, nothing registered. A
/// canceled manual Salário does not count: the next launch of that month registers.
#[sqlx::test(migrations = false)]
async fn qa_s1b_the_scheduled_side_rejects_paid_by_hand_and_a_canceled_manual_does_not_count(
    pool: PgPool,
) {
    let s = scene(&pool).await;
    let manual = s.manual(CREATE_READ, "salary", "2026-10").await;
    let manual: Uuid = manual["data"]["id"].as_str().unwrap().parse().unwrap();

    let rejected = s.launch_event("2026-10");
    s.api.deliver(&rejected).await;

    assert_eq!(s.payment_of(rejected.launch_id).await, None);
    assert_eq!(
        s.events::<ScheduledSalaryRejected>().await,
        vec![ScheduledSalaryRejected {
            company_id: s.api.company_id,
            launch_id: rejected.launch_id,
            code: "paid_by_hand".to_string(),
        }]
    );
    // Another month and other kinds are not paid by hand.
    s.manual(CREATE_READ, "advance", "2026-11").await;
    let november = s.launch("2026-11").await;
    assert_eq!(s.status(november.payment).await, "registered");

    assert_eq!(s.cancel(manual).await.0, StatusCode::OK);
    let again = s.launch("2026-10").await;
    assert_eq!(s.status(again.payment).await, "registered");
    assert_eq!(s.events::<ScheduledSalaryRejected>().await.len(), 1);
}

// ---------------------------------------------------------------- T1: a settlement or a cancel in flight

async fn backend_pid(conn: &mut sqlx::PgConnection) -> i32 {
    sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(conn)
        .await
        .unwrap()
}

/// The backend that waits on a lock `holder` holds.
async fn blocked_by(pool: &PgPool, holder: i32) -> i32 {
    tokio::time::timeout(WAIT, async {
        loop {
            let pid: Option<i32> = sqlx::query_scalar(
                "SELECT pid FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid)) LIMIT 1",
            )
            .bind(holder)
            .fetch_optional(pool)
            .await
            .unwrap();
            if let Some(pid) = pid {
                return pid;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("nothing waited on the holder's lock")
}

async fn query_of(pool: &PgPool, pid: i32) -> String {
    sqlx::query_scalar("SELECT query FROM pg_stat_activity WHERE pid = $1")
        .bind(pid)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Whether another transaction holds a row lock on that row (`FOR UPDATE NOWAIT` fails 55P03).
async fn row_locked(pool: &PgPool, table: &str, id: Uuid) -> bool {
    let mut probe = pool.begin().await.unwrap();
    let sql = match table {
        "titles" => "SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE NOWAIT",
        "employee_payments" => {
            "SELECT id FROM finance.employee_payments WHERE id = $1 FOR UPDATE NOWAIT"
        }
        other => panic!("{other}"),
    };
    let locked = sqlx::query(sql)
        .bind(id)
        .execute(&mut *probe)
        .await
        .is_err();
    probe.rollback().await.unwrap();
    locked
}

async fn cancel_backend(pool: &PgPool, pid: i32) {
    let done: bool = sqlx::query_scalar("SELECT pg_cancel_backend($1)")
        .bind(pid)
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(done);
}

async fn finish<T: Send + 'static>(task: tokio::task::JoinHandle<T>) -> T {
    tokio::time::timeout(WAIT, task)
        .await
        .expect("a request hung")
        .unwrap()
}

fn spawn_manual(s: &Scene) -> tokio::task::JoinHandle<(StatusCode, Value)> {
    let racer = s.clone();
    tokio::spawn(async move {
        let body = racer.body("salary", "2026-10");
        racer.register(Some(CREATE_READ), body).await
    })
}

/// A real settlement of the launch's payable, paused inside its transaction: it has written the
/// payable (row locked) and waits on the account, which the harness holds. The manual registration
/// decides "cancel" before it, then waits at the payables' `FOR UPDATE`. Commit: the re-check sees
/// the settlement, `warning`. Rollback: canceled.
async fn settlement_in_flight(pool: &PgPool, commit: bool) {
    let s = scene(pool).await;
    let launch = s.launch("2026-10").await;
    let mut held = pool.begin().await.unwrap();
    let holder = backend_pid(&mut held).await;
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR UPDATE")
        .bind(s.cash.parse::<Uuid>().unwrap())
        .execute(&mut *held)
        .await
        .unwrap();
    let racer = s.clone();
    let title = launch.title;
    let settlement = tokio::spawn(async move { racer.settle(title, 100_000).await });
    let settling = blocked_by(pool, holder).await;
    let paused_at = query_of(pool, settling).await;
    assert!(
        !paused_at.contains("finance.titles") && row_locked(pool, "titles", launch.title).await,
        "the settlement is paused after its payable write: {paused_at}"
    );

    let manual = spawn_manual(&s);
    let guard = blocked_by(pool, settling).await;
    let waiting_on = query_of(pool, guard).await;
    assert!(
        waiting_on.contains("finance.titles") && waiting_on.contains("FOR UPDATE"),
        "the guard waits at the payables' lock: {waiting_on}"
    );

    if commit {
        held.commit().await.unwrap();
        let (status, body) = finish(settlement).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    } else {
        cancel_backend(pool, settling).await;
        let (status, body) = finish(settlement).await;
        assert_ne!(status, StatusCode::CREATED, "{body}");
        held.rollback().await.unwrap();
    }
    let (status, body) = finish(manual).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    if commit {
        assert_eq!(
            body["salary_duplicate"],
            json!({ "reference_month": "2026-10", "outcome": "warning", "canceled_payment_ids": [] })
        );
        assert_eq!(s.status(launch.payment).await, "registered");
        assert!(!s.title_removed(launch.title).await);
        assert_eq!(s.settlements(launch.title).await, 1);
        assert!(
            s.events::<ScheduledSalaryReplacedByManual>()
                .await
                .is_empty()
        );
    } else {
        assert_eq!(
            body["salary_duplicate"]["canceled_payment_ids"],
            json!([launch.payment])
        );
        assert_eq!(s.status(launch.payment).await, "canceled");
        assert!(s.title_removed(launch.title).await);
        assert_eq!(s.settlements(launch.title).await, 0);
        assert_eq!(s.events::<ScheduledSalaryReplacedByManual>().await.len(), 1);
    }
    assert_eq!(s.payments("manual", "registered").await, 1);
}

#[sqlx::test(migrations = false)]
async fn qa_s1b_t1_a_settlement_in_flight_that_commits_turns_the_cancel_into_a_warning(
    pool: PgPool,
) {
    settlement_in_flight(&pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn qa_s1b_t1_a_settlement_in_flight_that_rolls_back_leaves_the_launch_canceled(pool: PgPool) {
    settlement_in_flight(&pool, false).await;
}

/// A real standalone cancel of the launch, paused inside its transaction: it has written the
/// payment (row locked) and waits on the payable, which the harness holds. The manual registration
/// waits at the payments' `FOR UPDATE`. Commit: the month changed, decided again, `null`, no
/// replacement. Rollback: the manual one cancels the launch itself.
async fn cancel_in_flight(pool: &PgPool, commit: bool) {
    let s = scene(pool).await;
    let launch = s.launch("2026-10").await;
    let mut held = pool.begin().await.unwrap();
    let holder = backend_pid(&mut held).await;
    sqlx::query("SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE")
        .bind(launch.title)
        .execute(&mut *held)
        .await
        .unwrap();
    let racer = s.clone();
    let payment = launch.payment;
    let cancel = tokio::spawn(async move { racer.cancel(payment).await });
    let canceling = blocked_by(pool, holder).await;
    assert!(query_of(pool, canceling).await.contains("finance.titles"));
    assert!(row_locked(pool, "employee_payments", launch.payment).await);

    let manual = spawn_manual(&s);
    let guard = blocked_by(pool, canceling).await;
    let waiting_on = query_of(pool, guard).await;
    assert!(
        waiting_on.contains("finance.employee_payments") && waiting_on.contains("FOR UPDATE"),
        "the guard waits at the payments' lock: {waiting_on}"
    );

    if commit {
        held.commit().await.unwrap();
        let (status, body) = finish(cancel).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    } else {
        cancel_backend(pool, canceling).await;
        let (status, body) = finish(cancel).await;
        assert_ne!(status, StatusCode::OK, "{body}");
        held.rollback().await.unwrap();
    }
    let (status, body) = finish(manual).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(s.status(launch.payment).await, "canceled");
    assert!(s.title_removed(launch.title).await);
    let cancels = s
        .audits("finance.employee_payment.cancel", launch.payment)
        .await;
    assert_eq!(cancels.len(), 1);
    if commit {
        assert_eq!(body["salary_duplicate"], Value::Null);
        assert!(
            s.events::<ScheduledSalaryReplacedByManual>()
                .await
                .is_empty()
        );
        assert_eq!(cancels[0].after.as_ref().unwrap().get("reason"), None);
    } else {
        assert_eq!(
            body["salary_duplicate"]["canceled_payment_ids"],
            json!([launch.payment])
        );
        assert_eq!(s.events::<ScheduledSalaryReplacedByManual>().await.len(), 1);
        assert_eq!(
            cancels[0].after.as_ref().unwrap()["reason"],
            "replaced_by_manual"
        );
    }
    assert_eq!(s.payments("manual", "registered").await, 1);
}

#[sqlx::test(migrations = false)]
async fn qa_s1b_t1_a_cancel_in_flight_that_commits_leaves_nothing_to_replace(pool: PgPool) {
    cancel_in_flight(&pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn qa_s1b_t1_a_cancel_in_flight_that_rolls_back_lets_the_manual_one_replace(pool: PgPool) {
    cancel_in_flight(&pool, false).await;
}

// ---------------------------------------------------------------- T2: the lock timeout

/// The month's key (built here from the ADR's text, independently of the code) held past the
/// 10 s `lock_timeout`: the clerk gets 409 `conflict` and nothing is saved; the event path fails
/// so the outbox redelivers, and the same envelope registers once the key is free.
#[sqlx::test(migrations = false)]
async fn qa_s1b_t2_the_lock_timeout_is_a_409_and_the_event_path_retries(pool: PgPool) {
    let s = scene(&pool).await;
    let launch = s.launch("2026-10").await;
    let mut held = pool.begin().await.unwrap();
    for month in ["2026-10", "2026-11"] {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(month_key(s.api.company_id, s.jose, month))
            .execute(&mut *held)
            .await
            .unwrap();
    }

    let started = Instant::now();
    let (status, body) = tokio::time::timeout(
        WAIT,
        s.register(Some(CREATE_READ), s.body("salary", "2026-10")),
    )
    .await
    .expect("the registration waited past the lock timeout");
    let waited = started.elapsed();

    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "conflict");
    assert!(waited >= Duration::from_secs(9), "{waited:?}");
    assert_eq!(s.payments("manual", "registered").await, 0);
    assert_eq!(s.status(launch.payment).await, "registered");
    assert!(
        s.events::<ScheduledSalaryReplacedByManual>()
            .await
            .is_empty()
    );

    let event = s.launch_event("2026-11");
    let envelope = EventEnvelope::new(&Caller::system(None), &event);
    let subscriber = s
        .api
        .events
        .iter()
        .find(|subscriber| subscriber.event_type() == EmployeeSalaryLaunchRequested::TYPE)
        .unwrap();
    let failed = tokio::time::timeout(WAIT, subscriber.handle(&envelope))
        .await
        .expect("the launch waited past the lock timeout");
    assert!(failed.is_err(), "{failed:?}");
    assert_eq!(s.payment_of(event.launch_id).await, None);

    held.rollback().await.unwrap();
    subscriber.handle(&envelope).await.unwrap();
    let redelivered = s.payment_of(event.launch_id).await.expect("redelivered");
    for (month, payment) in [("2026-10", launch.payment), ("2026-11", redelivered)] {
        let body = s.manual(CREATE_READ, "salary", month).await;
        assert_eq!(
            body["salary_duplicate"]["canceled_payment_ids"],
            json!([payment])
        );
    }
}

// ---------------------------------------------------------------- A.6: the 201's ids by permission

/// `:create` without `:read`: the outcome and the month, the ids as `[]` (the cancellation still
/// happens). With `:read`: the ids. The key is always present.
#[sqlx::test(migrations = false)]
async fn qa_s1b_a6_the_canceled_ids_go_only_to_a_caller_with_read(pool: PgPool) {
    let s = scene(&pool).await;
    let october = s.launch("2026-10").await;
    let november = s.launch("2026-11").await;
    let december = s.launch("2026-12").await;
    assert_eq!(s.settle(december.title, 1_000).await.0, StatusCode::CREATED);

    let blind = s.manual(CREATE, "salary", "2026-10").await;
    assert_eq!(
        blind["salary_duplicate"],
        json!({ "reference_month": "2026-10", "outcome": "canceled", "canceled_payment_ids": [] })
    );
    assert_eq!(s.status(october.payment).await, "canceled");
    assert_eq!(s.events::<ScheduledSalaryReplacedByManual>().await.len(), 1);

    let warned = s.manual(CREATE, "salary", "2026-12").await;
    assert_eq!(
        warned["salary_duplicate"],
        json!({ "reference_month": "2026-12", "outcome": "warning", "canceled_payment_ids": [] })
    );
    let other = s.manual(CREATE, "advance", "2026-11").await;
    assert!(other.as_object().unwrap().contains_key("salary_duplicate"));
    assert_eq!(other["salary_duplicate"], Value::Null);

    let reader = s.manual(CREATE_READ, "salary", "2026-11").await;
    assert_eq!(
        reader["salary_duplicate"],
        json!({ "reference_month": "2026-11", "outcome": "canceled", "canceled_payment_ids": [november.payment] })
    );
}
