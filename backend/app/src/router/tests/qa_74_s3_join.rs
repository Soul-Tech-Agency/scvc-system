//! Independent QA (Calibre) of #74 S3 joined (staff 38505222 + finance 3c2bb249), end to end on
//! PostgreSQL: the real router, both real subscribers and the outbox dispatcher. A raise from a
//! start reference month reaches the unpaid launched months; a paid month keeps its amount and is
//! listed in `paid_at_old_amount`; another company is never touched; ADR 0015 Delta A.10's two
//! reordered deliveries end with both modules at the new amount; and the DBA's T3: a settlement
//! held uncommitted on a second connection turns the change into a refusal.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use chrono::{Datelike, Months, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;

use super::*;

const OLD: i64 = 300_000;
const WAIT: Duration = Duration::from_secs(30);
const CHANGE: &str = "EmployeeSalaryLaunchAmountChanged";
const ANSWER: &str = "ScheduledSalaryAmountChanged";

fn this_month() -> NaiveDate {
    Utc::now()
        .with_timezone(&Sao_Paulo)
        .date_naive()
        .with_day(1)
        .unwrap()
}

fn year_month(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

struct Hired {
    token: String,
    company: String,
    employee_id: String,
}

async fn hire(api: &Running) -> Hired {
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    hire_in(api, token, company).await
}

/// The same user's second company, with its own employee.
async fn hire_in_another_company(api: &Running, token: &str) -> Hired {
    let (status, _, body) = api
        .call(
            "POST",
            "/companies",
            Some(token),
            None,
            Some(json!({
                "name": "Armazém Outra Safra",
                "document": "11.444.777/0001-61",
                "kind": "grain_merchant"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let company = body["data"]["id"].as_str().unwrap().to_string();
    hire_in(api, token.to_string(), company).await
}

async fn hire_in(api: &Running, token: String, company: String) -> Hired {
    let (status, _, category) = api
        .call(
            "POST",
            "/categories",
            Some(&token),
            Some(&company),
            Some(json!({ "name": "Salários CLT", "kind": "expense" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{category}");
    let (status, _, worker) = api
        .call(
            "POST",
            "/partners",
            Some(&token),
            Some(&company),
            Some(json!({
                "name": "Pedro do Armazém",
                "phone": "(14) 98888-6666",
                "document": "123.456.789-09",
                "types": ["employee"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{worker}");
    let (status, _, employee) = api
        .call(
            "POST",
            "/employees",
            Some(&token),
            Some(&company),
            Some(json!({
                "partner_id": worker["data"]["id"],
                "kind": "registered",
                "job_title": "Operador de secador",
                "admitted_on": "2020-01-06",
                "salary": OLD,
                "salary_category_id": category["data"]["id"],
                "previous_month_paid": false
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    let hired = Hired {
        employee_id: employee["data"]["id"].as_str().unwrap().to_string(),
        token,
        company,
    };
    settle(api).await;
    hired
}

/// Delivers until the outbox has nothing due.
async fn settle(api: &Running) {
    for _ in 0..6 {
        api.dispatcher.deliver_pending().await;
    }
}

/// The launch's scheduled payment in finance, by reference month (`yyyy-mm`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Payment {
    reference_month: String,
    amount: i64,
    status: String,
    title_id: String,
    title_amount: i64,
}

async fn payments(api: &Running, hired: &Hired) -> Vec<Payment> {
    let (status, _, body) = api
        .call(
            "GET",
            "/employee-payments?origin=scheduled_salary&per_page=100",
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut items: Vec<Payment> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| Payment {
            reference_month: item["reference_month"].as_str().unwrap()[..7].to_string(),
            amount: item["amount"].as_i64().unwrap(),
            status: item["status"].as_str().unwrap().to_string(),
            title_id: item["title_id"].as_str().unwrap().to_string(),
            title_amount: item["title_amount"].as_i64().unwrap(),
        })
        .collect();
    items.sort_by(|a, b| a.reference_month.cmp(&b.reference_month));
    items
}

/// Staff's launched months: (reference month, status, amount, pending_amount).
async fn launches(api: &Running, hired: &Hired) -> Vec<(String, String, i64, Option<i64>)> {
    let (status, _, body) = api
        .call(
            "GET",
            &format!("/employees/{}/salary-launches", hired.employee_id),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut items: Vec<(String, String, i64, Option<i64>)> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["status"] == "launched")
        .map(|item| {
            (
                item["reference_month"].as_str().unwrap().to_string(),
                item["status"].as_str().unwrap().to_string(),
                item["amount"].as_i64().unwrap(),
                item["pending_amount"].as_i64(),
            )
        })
        .collect();
    items.sort();
    items
}

async fn raise(api: &Running, hired: &Hired, amount: i64, start: NaiveDate) -> Value {
    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/employees/{}", hired.employee_id),
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "salary": amount, "salary_starts_reference_month": start.to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn account(api: &Running, hired: &Hired) -> String {
    let (status, _, body) = api
        .call(
            "POST",
            "/accounts",
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({
                "name": "Caixa",
                "kind": "cash",
                "opening_balance": 0,
                "opening_on": "2020-01-01"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

async fn pay(api: &Running, hired: &Hired, account_id: &str, title_id: &str, amount: i64) {
    let (status, _, body) = api
        .call(
            "POST",
            "/settlements",
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({
                "title_id": title_id,
                "installment_number": 1,
                "account_id": account_id,
                "amount": amount,
                "settled_on": Utc::now().with_timezone(&Sao_Paulo).date_naive().to_string()
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

/// Holds every due event of `event_type` as if it had failed once (Delta A.10's backoff).
async fn hold(api: &Running, event_type: &str) -> Vec<uuid::Uuid> {
    sqlx::query_scalar(
        "UPDATE outbox.events SET attempts = 1, next_attempt_at = now() + interval '1 hour'
         WHERE event_type = $1 AND failed_at IS NULL AND attempts = 0 RETURNING id",
    )
    .bind(event_type)
    .fetch_all(&api.pool)
    .await
    .unwrap()
}

async fn release(api: &Running, ids: &[uuid::Uuid]) {
    sqlx::query(
        "UPDATE outbox.events SET attempts = 0, next_attempt_at = now() - interval '1 second'
         WHERE id = ANY($1)",
    )
    .bind(ids)
    .execute(&api.pool)
    .await
    .unwrap();
}

/// From now on, every new `ScheduledSalaryAmountChanged` answer is held on insert, until
/// `stop_holding`.
async fn hold_new_answers(api: &Running) {
    sqlx::query(
        "CREATE OR REPLACE FUNCTION outbox.qa_hold() RETURNS trigger AS $$
         BEGIN
           IF NEW.event_type = 'ScheduledSalaryAmountChanged' THEN
             NEW.attempts := 1;
             NEW.next_attempt_at := now() + interval '1 hour';
           END IF;
           RETURN NEW;
         END $$ LANGUAGE plpgsql",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER qa_hold BEFORE INSERT ON outbox.events
         FOR EACH ROW EXECUTE FUNCTION outbox.qa_hold()",
    )
    .execute(&api.pool)
    .await
    .unwrap();
}

async fn stop_holding(api: &Running) {
    sqlx::query("DROP TRIGGER qa_hold ON outbox.events")
        .execute(&api.pool)
        .await
        .unwrap();
}

/// Held events of `event_type` whose payload carries `amount`.
async fn held(api: &Running, event_type: &str, amount: i64) -> Vec<uuid::Uuid> {
    sqlx::query_scalar(
        "SELECT id FROM outbox.events
         WHERE event_type = $1 AND attempts > 0 AND failed_at IS NULL
           AND (payload->'payload'->>'amount')::bigint = $2",
    )
    .bind(event_type)
    .bind(amount)
    .fetch_all(&api.pool)
    .await
    .unwrap()
}

async fn audits(api: &Running, company: &str, action: &str) -> Vec<Value> {
    let company: uuid::Uuid = company.parse().unwrap();
    sqlx::query_scalar(
        "SELECT jsonb_build_object('before', before, 'after', after,
                                   'personal_fields', to_jsonb(personal_fields),
                                   'actor_kind', actor_kind)
         FROM audit.change_records WHERE company_id = $1 AND action = $2 ORDER BY occurred_at",
    )
    .bind(company)
    .bind(action)
    .fetch_all(&api.pool)
    .await
    .unwrap()
}

/// Everything at `amount` in both modules, nothing pending, nothing due left in the outbox
/// (events held for a later step do not count).
async fn assert_all_at(api: &Running, hired: &Hired, amount: i64) {
    for payment in payments(api, hired).await {
        assert_eq!(
            (payment.amount, payment.title_amount),
            (amount, amount),
            "finance {payment:?}"
        );
    }
    for launch in launches(api, hired).await {
        assert_eq!((launch.2, launch.3), (amount, None), "staff {launch:?}");
    }
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events
         WHERE event_type IN ($1, $2, 'ScheduledSalaryAmountChangeRefused')
           AND next_attempt_at <= now()",
    )
    .bind(CHANGE)
    .bind(ANSWER)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(left, 0, "salary amount events left in the outbox");
}

/// ADR test 14 (AC-46, AC-47): a raise from last month's reference. The month paid at the old
/// amount keeps it (finance refuses, staff keeps the amount and lists it in
/// `paid_at_old_amount`); every unpaid launched month carries the new amount in both modules,
/// and is then paid in full at it. Another company's employee is never touched.
#[sqlx::test]
async fn qa_s3_join_a_raise_reaches_the_unpaid_months_and_lists_the_paid_one(pool: PgPool) {
    let api = Running::start(pool).await;
    let a = hire(&api).await;
    let b = hire_in_another_company(&api, &a.token).await;
    let previous = year_month(this_month() - Months::new(1));
    let launched = payments(&api, &a).await;
    assert!(launched.len() >= 2, "{launched:?}");
    let cash = account(&api, &a).await;
    let paid = launched
        .iter()
        .find(|payment| payment.reference_month == previous)
        .unwrap()
        .clone();
    pay(&api, &a, &cash, &paid.title_id, OLD).await;
    settle(&api).await;
    let before_b = (payments(&api, &b).await, launches(&api, &b).await);

    let body = raise(&api, &a, 380_000, this_month() - Months::new(1)).await;
    settle(&api).await;

    let data = &body["data"];
    let changed = data["amount_changed_months"]
        .as_array()
        .unwrap_or_else(|| panic!("{body}"));
    assert!(changed.contains(&json!(previous)), "{body}");
    assert_eq!(
        data["paid_at_old_amount"],
        json!({
            "months": [{
                "reference_month": previous,
                "paid_amount": OLD,
                "missing_amount": 80_000,
                "several_salaries": false
            }],
            "total_missing": 80_000
        }),
        "{body}"
    );
    let after = payments(&api, &a).await;
    let mut unpaid = 0;
    for payment in &after {
        if payment.reference_month == previous {
            assert_eq!(
                (payment.amount, payment.title_amount),
                (OLD, OLD),
                "{payment:?}"
            );
        } else {
            unpaid += 1;
            assert_eq!(
                (payment.amount, payment.title_amount),
                (380_000, 380_000),
                "{payment:?}"
            );
        }
    }
    assert!(unpaid >= 1, "{after:?}");
    for launch in launches(&api, &a).await {
        let expected = if launch.0 == previous { OLD } else { 380_000 };
        assert_eq!((launch.2, launch.3), (expected, None), "{launch:?}");
    }
    let refusals = audits(
        &api,
        &a.company,
        "finance.employee_payment.salary_amount_change_refuse",
    )
    .await;
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0]["after"]["code"], "title_has_settlements");
    let changes = audits(
        &api,
        &a.company,
        "finance.employee_payment.salary_amount_change",
    )
    .await;
    assert_eq!(changes.len(), unpaid, "{changes:?}");
    assert_eq!(changes[0]["personal_fields"], json!(["/amount"]));
    assert_eq!(changes[0]["actor_kind"], "system");
    assert_eq!(
        (payments(&api, &b).await, launches(&api, &b).await),
        before_b,
        "another company is never touched"
    );

    let next = after
        .iter()
        .find(|payment| payment.reference_month != previous)
        .unwrap();
    pay(&api, &a, &cash, &next.title_id, 380_000).await;
    settle(&api).await;
    let next = payments(&api, &a)
        .await
        .into_iter()
        .find(|payment| payment.title_id == next.title_id)
        .unwrap();
    assert_eq!(next.amount, 380_000);
}

/// Delta A.10, first interleaving: two raises A (350,00) then B (380,00) before any delivery.
/// A's change events fail once and wait; finance applies B and staff takes B's answer. Then A's
/// events arrive late: finance holds A's amount and answers it; staff sees a stale answer whose
/// amount is not the target, sends B again, and both modules end at B.
#[sqlx::test]
async fn qa_s3_join_a_late_older_change_is_healed_back_to_the_newer_amount(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api).await;
    let start = this_month() - Months::new(1);
    let months = payments(&api, &hired).await.len();
    assert!(months >= 2);

    raise(&api, &hired, 350_000, start).await;
    let late_a = hold(&api, CHANGE).await;
    assert_eq!(late_a.len(), months);
    raise(&api, &hired, 380_000, start).await;
    settle(&api).await;
    assert_all_at(&api, &hired, 380_000).await;

    release(&api, &late_a).await;
    api.dispatcher.deliver_pending().await;
    settle(&api).await;

    assert_all_at(&api, &hired, 380_000).await;
    let resent = audits(
        &api,
        &hired.company,
        "staff.employee.salary_launch_amount_resent",
    )
    .await;
    assert_eq!(resent.len(), months, "{resent:?}");
    assert_eq!(resent[0]["before"]["finance_amount"], 350_000);
    assert_eq!(resent[0]["after"]["amount"], 380_000);
    assert_eq!(resent[0]["actor_kind"], "system");
}

/// Delta A.10, second interleaving: finance applies B, then A; the answers reach staff A first
/// (while B is still pending), then B. A's stale answer differs from the target (B's pending
/// amount): staff sends B again (C). B's late answer, stale with the target amount, is ignored.
/// Both modules end at B.
#[sqlx::test]
async fn qa_s3_join_answers_in_the_other_order_also_end_at_the_newer_amount(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api).await;
    let start = this_month() - Months::new(1);
    let months = payments(&api, &hired).await.len();

    raise(&api, &hired, 350_000, start).await;
    let late_a = hold(&api, CHANGE).await;
    raise(&api, &hired, 380_000, start).await;
    hold_new_answers(&api).await;
    settle(&api).await;
    let answers_b = held(&api, ANSWER, 380_000).await;
    assert_eq!(
        answers_b.len(),
        months,
        "finance applied B, its answers held"
    );
    release(&api, &late_a).await;
    settle(&api).await;
    let answers_a = held(&api, ANSWER, 350_000).await;
    assert_eq!(
        answers_a.len(),
        months,
        "finance applied A after B, its answers held"
    );
    for payment in payments(&api, &hired).await {
        assert_eq!(
            payment.amount, 350_000,
            "finance holds the older amount: {payment:?}"
        );
    }
    for launch in launches(&api, &hired).await {
        assert_eq!(
            launch.3,
            Some(380_000),
            "B still pending in staff: {launch:?}"
        );
    }
    stop_holding(&api).await;

    release(&api, &answers_a).await;
    settle(&api).await;
    release(&api, &answers_b).await;
    settle(&api).await;

    assert_all_at(&api, &hired, 380_000).await;
    let resent = audits(
        &api,
        &hired.company,
        "staff.employee.salary_launch_amount_resent",
    )
    .await;
    assert_eq!(resent.len(), months, "one resend per month: {resent:?}");
}

async fn backend_pid(conn: &mut sqlx::PgConnection) -> i32 {
    sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(conn)
        .await
        .unwrap()
}

async fn waiting_on(
    conn: &mut sqlx::PgConnection,
    holder: i32,
) -> Result<(), tokio::time::error::Elapsed> {
    tokio::time::timeout(WAIT, async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_locks
                 WHERE NOT granted AND $1 = ANY (pg_catalog.pg_blocking_pids(pid)))",
            )
            .bind(holder)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
            if waiting {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

async fn blocked(
    conn: &mut sqlx::PgConnection,
    waiter: i32,
) -> Result<(), tokio::time::error::Elapsed> {
    tokio::time::timeout(WAIT, async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_locks WHERE pid = $1 AND NOT granted)",
            )
            .bind(waiter)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
            if waiting {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

/// DBA T3, two connections: while the raise's change is delivered, a settlement of last month's
/// payable is written but not committed on another connection. The change waits on the payable,
/// then fails on its version once the settlement commits, and the outbox redelivers it: finance
/// refuses `title_has_settlements`, staff clears the pending amount and keeps the old one. The
/// other months take the new amount.
#[sqlx::test]
async fn qa_s3_join_a_held_settlement_turns_the_raise_of_its_month_into_a_refusal(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api).await;
    let previous = year_month(this_month() - Months::new(1));
    let cash: uuid::Uuid = account(&api, &hired).await.parse().unwrap();
    let target = payments(&api, &hired)
        .await
        .into_iter()
        .find(|payment| payment.reference_month == previous)
        .unwrap();
    let title: uuid::Uuid = target.title_id.parse().unwrap();
    let company: uuid::Uuid = hired.company.parse().unwrap();
    raise(&api, &hired, 380_000, this_month() - Months::new(1)).await;

    let mut held_tx = api.pool.begin().await.unwrap();
    let held_pid = backend_pid(&mut held_tx).await;
    sqlx::query("UPDATE finance.titles SET version = version + 1 WHERE id = $1")
        .bind(title)
        .execute(&mut *held_tx)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.installments SET settled = amount WHERE title_id = $1")
        .bind(title)
        .execute(&mut *held_tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at, kind)
         VALUES ($1, $2, $3, 1, $4, $5, 0, 0, CURRENT_DATE, now(), 'payment')",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(company)
    .bind(title)
    .bind(cash)
    .bind(OLD)
    .execute(&mut *held_tx)
    .await
    .unwrap();
    let mut postpone = api.pool.acquire().await.unwrap();
    let postpone_pid = backend_pid(&mut postpone).await;
    let commit_when_waited_on = async move {
        waiting_on(&mut held_tx, held_pid)
            .await
            .expect("the amount change never waited on the held settlement");
        let postponed = sqlx::query(
            "UPDATE outbox.events SET next_attempt_at = now() + interval '1 hour'
             WHERE event_type = $1 AND payload->'payload'->>'launch_id' = (
               SELECT p.origin_id::text FROM finance.employee_payments p
               JOIN finance.titles t ON t.origin = 'employee_payment' AND t.origin_id = p.id
               WHERE t.id = $2)",
        )
        .bind(CHANGE)
        .bind(title)
        .execute(&mut *postpone);
        let queued = async {
            blocked(&mut held_tx, postpone_pid)
                .await
                .expect("the postponement never queued behind the delivery");
            held_tx.commit().await.unwrap();
        };
        let (postponed, ()) = tokio::join!(postponed, queued);
        assert_eq!(
            postponed.unwrap().rows_affected(),
            1,
            "the change of the held month"
        );
    };
    tokio::join!(api.dispatcher.deliver_pending(), commit_when_waited_on);

    let retried: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type = $1 AND attempts > 0 AND failed_at IS NULL",
    )
    .bind(CHANGE)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(retried, 1, "the conflicted change waits to be redelivered");
    sqlx::query(
        "UPDATE outbox.events SET next_attempt_at = now() - interval '1 second'
         WHERE attempts > 0 AND failed_at IS NULL",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    for _ in 0..3 {
        api.dispatcher.deliver_pending().await;
        sqlx::query(
            "UPDATE outbox.events SET next_attempt_at = now() - interval '1 second'
             WHERE attempts > 0 AND failed_at IS NULL",
        )
        .execute(&api.pool)
        .await
        .unwrap();
    }
    settle(&api).await;

    for payment in payments(&api, &hired).await {
        let expected = if payment.reference_month == previous {
            OLD
        } else {
            380_000
        };
        assert_eq!(
            (payment.amount, payment.title_amount),
            (expected, expected),
            "{payment:?}"
        );
    }
    for launch in launches(&api, &hired).await {
        let expected = if launch.0 == previous { OLD } else { 380_000 };
        assert_eq!((launch.2, launch.3), (expected, None), "{launch:?}");
    }
    let refusals = audits(
        &api,
        &hired.company,
        "finance.employee_payment.salary_amount_change_refuse",
    )
    .await;
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0]["after"]["code"], "title_has_settlements");
}

const RAISE_UP: &str =
    include_str!("../../../../crates/staff/migrations/20261114140000_add_salary_raise.up.sql");
const RAISE_DOWN: &str =
    include_str!("../../../../crates/staff/migrations/20261114140000_add_salary_raise.down.sql");

/// The staff catalog lines the raise migration touches (DBA G2's snapshot items).
async fn raise_catalog(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT 'column ' || table_name || '.' || column_name || ' ' || data_type
                || ' ' || is_nullable
         FROM information_schema.columns
         WHERE table_schema = 'staff'
           AND table_name IN ('salary_launches', 'employee_salaries', 'employee_salary_history')
         UNION ALL
         SELECT 'constraint ' || conrelid::regclass::text || ' ' || conname || ' '
                || pg_get_constraintdef(oid)
         FROM pg_constraint
         WHERE connamespace = 'staff'::regnamespace
           AND conrelid::regclass::text IN ('staff.salary_launches', 'staff.employee_salaries',
                                            'staff.employee_salary_history')
         UNION ALL
         SELECT 'index ' || indexname || ' ' || indexdef FROM pg_indexes
         WHERE schemaname = 'staff'
           AND tablename IN ('salary_launches', 'employee_salaries', 'employee_salary_history')
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn run_script(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(sql).execute(&mut *tx).await?;
    tx.commit().await
}

/// DBA G2, the staff down probed on a seeded database: with a salary history row it refuses (the
/// expected result, nothing dropped); with only a pending amount it refuses too; emptied, it
/// drops the table, the two columns and the UNIQUE, and the up again restores the same catalog.
/// The data written by the raise and the launches survive the refusals intact.
#[sqlx::test]
async fn qa_s3_join_g2_the_raise_down_refuses_with_data_and_round_trips_empty(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api).await;
    raise(&api, &hired, 380_000, this_month() - Months::new(1)).await;
    let migrated = raise_catalog(&api.pool).await;
    for item in [
        "employee_salary_history",
        "employee_salaries_employee_company_key",
        "salary_launches.pending_amount",
        "salary_launches.amount_change_id",
    ] {
        assert!(
            migrated.iter().any(|line| line.contains(item)),
            "{item} not in the catalog: {migrated:#?}"
        );
    }
    let history: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.employee_salary_history")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM staff.salary_launches WHERE pending_amount IS NOT NULL",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert!(
        history >= 1 && pending >= 1,
        "seeded: {history} history, {pending} pending"
    );

    let refused = run_script(&api.pool, RAISE_DOWN).await.unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("employee_salary_history has rows"),
        "{refused}"
    );
    assert_eq!(raise_catalog(&api.pool).await, migrated);

    sqlx::query("DELETE FROM staff.employee_salary_history")
        .execute(&api.pool)
        .await
        .unwrap();
    let refused = run_script(&api.pool, RAISE_DOWN).await.unwrap_err();
    assert!(
        refused.to_string().contains("pending amount changes"),
        "{refused}"
    );
    let still: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM staff.salary_launches WHERE pending_amount IS NOT NULL",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(still, pending);

    sqlx::query("UPDATE staff.salary_launches SET pending_amount = NULL, amount_change_id = NULL")
        .execute(&api.pool)
        .await
        .unwrap();
    run_script(&api.pool, RAISE_DOWN).await.unwrap();
    let down = raise_catalog(&api.pool).await;
    for item in [
        "employee_salary_history",
        "employee_salaries_employee_company_key",
        "pending_amount",
        "amount_change_id",
    ] {
        assert!(
            !down.iter().any(|line| line.contains(item)),
            "{item} left: {down:#?}"
        );
    }
    run_script(&api.pool, RAISE_UP).await.unwrap();
    assert_eq!(raise_catalog(&api.pool).await, migrated);
}
