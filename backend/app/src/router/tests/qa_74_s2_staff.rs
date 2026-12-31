//! Independent QA (Calibre) of #74 S2, the staff side (AC-37 to AC-42, ADR 0015 C1-S2 and
//! Deltas A.1 to A.4), on PostgreSQL: the real router, finance's real payables and
//! settlements, `app`'s `FinanceSalaryDirectory` and `PartyCompanyDirectory`, the staff
//! subscriber of `ScheduledSalarySettled` and the daily job as `app` runs them. On this branch
//! finance does not publish the event yet, so the tests deliver it themselves, as the outbox
//! would (at least once). Months are relative to Brasília's today: the launcher and the
//! consumer use the real clock. C is the current month.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, Months, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::events::{Event, EventEnvelope, ScheduledSalarySettled};

use super::*;

fn today() -> NaiveDate {
    Utc::now().with_timezone(&Sao_Paulo).date_naive()
}

fn month(offset: i32) -> NaiveDate {
    let first = today().with_day(1).unwrap();
    if offset >= 0 {
        first + Months::new(offset as u32)
    } else {
        first - Months::new(offset.unsigned_abs())
    }
}

fn ym(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

fn due_months(offsets: &[i32]) -> Vec<String> {
    offsets.iter().map(|offset| ym(month(*offset))).collect()
}

struct Hired {
    token: String,
    company: String,
    employee_id: String,
    partner_id: String,
    category_id: String,
    account_id: String,
}

impl Hired {
    fn company_id(&self) -> Uuid {
        self.company.parse().unwrap()
    }

    fn employee(&self) -> Uuid {
        self.employee_id.parse().unwrap()
    }
}

async fn post(api: &Running, hired: (&str, &str), path: &str, body: Value) -> Value {
    let (status, _, answer) = api
        .call("POST", path, Some(hired.0), Some(hired.1), Some(body))
        .await;
    assert!(status.is_success(), "{path}: {status} {answer}");
    answer
}

/// A company, its salary category and cash account, and one employee of `kind` registered
/// with a salary today (`extra` adds fields such as `pay_day`). Nothing is delivered yet.
async fn hire_in(api: &Running, token: String, company: String, kind: &str, extra: Value) -> Hired {
    let auth = (token.as_str(), company.as_str());
    let category = post(
        api,
        auth,
        "/categories",
        json!({ "name": format!("Salários {kind}"), "kind": "expense" }),
    )
    .await;
    let category_id = category["data"]["id"].as_str().unwrap().to_string();
    let account = post(
        api,
        auth,
        "/accounts",
        json!({ "name": format!("Caixa {kind}"), "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
    )
    .await;
    let account_id = account["data"]["id"].as_str().unwrap().to_string();
    let worker = post(
        api,
        auth,
        "/partners",
        json!({
            "name": format!("Pedro {kind}"),
            "phone": "(14) 98888-6666",
            "document": if kind == "contractor" { "529.982.247-25" } else { "123.456.789-09" },
            "types": ["employee"]
        }),
    )
    .await;
    let partner_id = worker["data"]["id"].as_str().unwrap().to_string();
    let mut body = json!({
        "partner_id": partner_id,
        "kind": kind,
        "job_title": "Operador de secador",
        "admitted_on": "2020-01-06",
        "salary": 300_000,
        "salary_category_id": category_id,
        "previous_month_paid": false
    });
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }
    let employee = post(api, auth, "/employees", body).await;
    Hired {
        employee_id: employee["data"]["id"].as_str().unwrap().to_string(),
        token,
        company,
        partner_id,
        category_id,
        account_id,
    }
}

/// A second company of the same user (the test user and the first CNPJ are fixed).
async fn other_company(api: &Running, token: &str) -> String {
    let (status, _, body) = api
        .call(
            "POST",
            "/companies",
            Some(token),
            None,
            Some(json!({
                "name": "Armazém Dois Irmãos",
                "document": "11.444.777/0001-61",
                "kind": "grain_merchant"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

async fn hire(api: &Running, kind: &str, extra: Value) -> Hired {
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let hired = hire_in(api, token, company, kind, extra).await;
    deliver_pending(api).await;
    hired
}

async fn deliver_pending(api: &Running) {
    for _ in 0..4 {
        api.dispatcher.deliver_pending().await;
    }
}

struct Launch {
    id: Uuid,
    employee_payment_id: Uuid,
    title_id: Uuid,
    amount: i64,
}

async fn launch(api: &Running, hired: &Hired, due: NaiveDate) -> Launch {
    let (id, employee_payment_id, title_id, amount): (Uuid, Option<Uuid>, Option<Uuid>, i64) =
        sqlx::query_as(
            "SELECT id, employee_payment_id, title_id, amount FROM staff.salary_launches
             WHERE employee_id = $1 AND due_month = $2 AND status <> 'withdrawn'",
        )
        .bind(hired.employee())
        .bind(due)
        .fetch_one(&api.pool)
        .await
        .unwrap();
    Launch {
        id,
        employee_payment_id: employee_payment_id.expect("registered by finance"),
        title_id: title_id.expect("registered by finance"),
        amount,
    }
}

/// (due month, status) of the employee's live ledger rows.
async fn ledger(api: &Running, hired: &Hired) -> Vec<(String, String)> {
    sqlx::query_as::<_, (NaiveDate, String)>(
        "SELECT due_month, status FROM staff.salary_launches
         WHERE employee_id = $1 AND status <> 'withdrawn' ORDER BY due_month",
    )
    .bind(hired.employee())
    .fetch_all(&api.pool)
    .await
    .unwrap()
    .into_iter()
    .map(|(month, status)| (ym(month), status))
    .collect()
}

async fn live_due_months(api: &Running, hired: &Hired) -> Vec<String> {
    ledger(api, hired)
        .await
        .into_iter()
        .map(|(month, _)| month)
        .collect()
}

/// (reference month, status) of the employee's scheduled payments in finance.
async fn scheduled(api: &Running, hired: &Hired) -> Vec<(String, String)> {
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
    let mut items: Vec<(String, String)> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["reference_month"].as_str().unwrap().to_string(),
                item["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    items.sort();
    items
}

/// A settlement through `POST /settlements` (the clerk's path); returns its id.
async fn pay(api: &Running, hired: &Hired, title_id: Uuid, amount: i64) -> String {
    let (status, _, title) = api
        .call(
            "GET",
            &format!("/titles/{title_id}"),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{title}");
    let settlement = post(
        api,
        (&hired.token, &hired.company),
        "/settlements",
        json!({
            "title_id": title_id,
            "version": title["data"]["version"],
            "installment_number": 1,
            "account_id": hired.account_id,
            "amount": amount,
            "settled_on": today().to_string()
        }),
    )
    .await;
    settlement["data"]["id"].as_str().unwrap().to_string()
}

async fn pay_in_full(api: &Running, hired: &Hired, due: NaiveDate) -> Launch {
    let launch = launch(api, hired, due).await;
    pay(api, hired, launch.title_id, launch.amount).await;
    launch
}

async fn title_status(api: &Running, hired: &Hired, title_id: Uuid) -> String {
    let (_, _, title) = api
        .call(
            "GET",
            &format!("/titles/{title_id}"),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    title["data"]["status"].as_str().unwrap().to_string()
}

fn settled_subscriber(api: &Running) -> Arc<dyn shared_kernel::events::EventSubscriber> {
    staff::subscribers(
        api.pool.clone(),
        Arc::new(crate::adapters::FinanceSalaryDirectory::new(
            api.pool.clone(),
        )),
        Arc::new(crate::adapters::PartyCompanyDirectory::new(
            api.pool.clone(),
        )),
    )
    .into_iter()
    .find(|subscriber| subscriber.event_type() == ScheduledSalarySettled::TYPE)
    .unwrap()
}

/// One `ScheduledSalarySettled` as finance would publish it, delivered `copies` times (the
/// outbox is at least once), then finance answers the requests.
async fn deliver_settled(api: &Running, hired: &Hired, launch: &Launch, copies: usize) {
    let envelope = EventEnvelope::new(
        &Caller::system(None),
        &ScheduledSalarySettled {
            company_id: hired.company_id(),
            launch_id: launch.id,
            employee_payment_id: launch.employee_payment_id,
            title_id: launch.title_id,
            settled_on: today(),
        },
    );
    let subscriber = settled_subscriber(api);
    for _ in 0..copies {
        subscriber.handle(&envelope).await.unwrap();
    }
    deliver_pending(api).await;
}

async fn job_with(
    api: &Running,
    companies: Arc<dyn staff::CompanyDirectory>,
) -> staff::LaunchRunCounts {
    let finance = Arc::new(crate::adapters::FinanceSalaryDirectory::new(
        api.pool.clone(),
    ));
    let counts = staff::launch_salaries(api.pool.clone(), finance, companies, None)
        .await
        .unwrap();
    deliver_pending(api).await;
    counts
}

async fn job(api: &Running) -> staff::LaunchRunCounts {
    job_with(
        api,
        Arc::new(crate::adapters::PartyCompanyDirectory::new(
            api.pool.clone(),
        )),
    )
    .await
}

async fn audited(api: &Running, action: &str, company_id: Option<Uuid>) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit.change_records
         WHERE action = $1 AND ($2::uuid IS NULL OR company_id = $2)",
    )
    .bind(action)
    .bind(company_id)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

async fn pay_salary_by_hand(api: &Running, hired: &Hired, reference: NaiveDate) -> String {
    let paid = post(
        api,
        (&hired.token, &hired.company),
        "/employee-payments",
        json!({
            "employee_id": hired.partner_id,
            "kind": "salary",
            "reference_month": ym(reference),
            "amount": 300_000,
            "due_on": today().to_string(),
            "category_id": hired.category_id
        }),
    )
    .await;
    paid["data"]["id"].as_str().unwrap().to_string()
}

/// AC-37, AC-41 (idempotence), ADR test 8: C settled in full → C + 2 exists at once, once,
/// through redeliveries of the same event and a second event (a re-settlement); registered
/// in finance and audited once. A later job run (AC-42) adds nothing: one row per month.
#[sqlx::test]
async fn qa_s2_settling_c_in_full_launches_c_plus_2_exactly_once(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1]));
    let c = pay_in_full(&api, &hired, month(0)).await;
    assert_eq!(title_status(&api, &hired, c.title_id).await, "settled");

    deliver_settled(&api, &hired, &c, 3).await;
    deliver_settled(&api, &hired, &c, 2).await;

    assert_eq!(
        ledger(&api, &hired).await,
        [
            (ym(month(0)), "launched".to_string()),
            (ym(month(1)), "launched".to_string()),
            (ym(month(2)), "launched".to_string())
        ]
    );
    assert_eq!(
        scheduled(&api, &hired).await,
        [
            (ym(month(-1)), "registered".to_string()),
            (ym(month(0)), "registered".to_string()),
            (ym(month(1)), "registered".to_string())
        ],
        "the payable of C + 2 (reference C + 1) appears in finance once"
    );
    assert_eq!(
        audited(
            &api,
            "staff.employee.salary_launch_settled",
            Some(hired.company_id())
        )
        .await,
        1
    );

    let counts = job(&api).await;
    assert_eq!(
        (counts.launched, counts.ensured_on_settlement, counts.failed),
        (0, 0, 0),
        "{counts:?}"
    );
    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1, 2]));
}

/// AC-39, ADR test 7: C + 1 paid early → only C + 2 (C + 3 is past the cap); C + 2 paid too
/// → nothing beyond the cap, by the event or by the job.
#[sqlx::test]
async fn qa_s2_nothing_beyond_the_cap_of_c_plus_2(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let next = pay_in_full(&api, &hired, month(1)).await;
    deliver_settled(&api, &hired, &next, 1).await;
    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1, 2]));

    let far = pay_in_full(&api, &hired, month(2)).await;
    deliver_settled(&api, &hired, &far, 1).await;
    let counts = job(&api).await;

    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1, 2]));
    assert_eq!(
        (counts.launched, counts.ensured_on_settlement),
        (0, 0),
        "{counts:?}"
    );
}

/// AC-42, Delta A.4 tests 1, 2 and 4: with no event at all, the daily job finds C settled
/// in full in finance and launches C + 2; a second run adds nothing; the settlement removed
/// (estorno, AC-41), the next run launches nothing new and C + 2 stays.
#[sqlx::test]
async fn qa_s2_the_job_ensures_after_a_settled_month_on_every_run_and_is_idempotent(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let c = launch(&api, &hired, month(0)).await;
    let settlement = pay(&api, &hired, c.title_id, c.amount).await;

    let first = job(&api).await;
    let second = job(&api).await;

    assert_eq!(
        (first.launched, first.ensured_on_settlement, first.failed),
        (1, 1, 0),
        "{first:?}"
    );
    assert_eq!(
        (second.launched, second.ensured_on_settlement),
        (0, 0),
        "{second:?}"
    );
    assert_eq!(
        ledger(&api, &hired).await.last().unwrap(),
        &(ym(month(2)), "launched".to_string())
    );
    assert_eq!(
        audited(
            &api,
            "staff.employee.salary_launch_settled",
            Some(hired.company_id())
        )
        .await,
        1
    );

    let (status, _, body) = api
        .call(
            "DELETE",
            &format!("/settlements/{settlement}"),
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(title_status(&api, &hired, c.title_id).await, "open");
    let reverted = job(&api).await;

    assert_eq!(reverted.launched, 0, "{reverted:?}");
    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1, 2]));
    assert_eq!(scheduled(&api, &hired).await.len(), 3, "C + 2 stays");
}

/// AC-38, Delta A.4 test 3: a partial settlement, a canceled launched payable and a manual
/// Salário settled in full launch nothing early, by the job or by the event.
#[sqlx::test]
async fn qa_s2_partial_canceled_or_manual_launch_nothing_early(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let c = launch(&api, &hired, month(0)).await;
    pay(&api, &hired, c.title_id, c.amount - 1).await;
    assert_eq!(title_status(&api, &hired, c.title_id).await, "partial");
    let next = launch(&api, &hired, month(1)).await;
    let (status, _, body) = api
        .call(
            "POST",
            &format!("/employee-payments/{}/cancel", next.employee_payment_id),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let manual = pay_salary_by_hand(&api, &hired, month(-3)).await;
    let (_, _, payment) = api
        .call(
            "GET",
            &format!("/employee-payments/{manual}"),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    let manual_title: Uuid = payment["data"]["title_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    pay(&api, &hired, manual_title, 300_000).await;
    assert_eq!(title_status(&api, &hired, manual_title).await, "settled");

    let counts = job(&api).await;

    assert_eq!(
        (counts.launched, counts.ensured_on_settlement),
        (0, 0),
        "{counts:?}"
    );
    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1]));
}

/// AC-38 (a month skipped by AC-33 counts as present), ADR test 11, Delta A.4 test 5: C + 1
/// is paid by hand and was never launched; C settled → C + 1 stays skipped and C + 2 is still
/// launched. Once through the event, once through the job.
#[sqlx::test]
async fn qa_s2_c_plus_1_paid_by_hand_and_c_plus_2_still_launched(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let first_company = api.company_of(&token).await;
    for path in ["event", "job"] {
        let company = if path == "event" {
            first_company.clone()
        } else {
            other_company(&api, &token).await
        };
        let token = token.clone();
        let hired = hire_in(&api, token, company, "registered", json!({})).await;
        for statement in [
            "DELETE FROM staff.salary_launches WHERE employee_id = $1",
            "DELETE FROM staff.employee_salaries WHERE employee_id = $1",
        ] {
            sqlx::query(statement)
                .bind(hired.employee())
                .execute(&api.pool)
                .await
                .unwrap();
        }
        sqlx::query("DELETE FROM outbox.events WHERE event_type LIKE '%Salary%'")
            .execute(&api.pool)
            .await
            .unwrap();
        pay_salary_by_hand(&api, &hired, month(0)).await;
        let (status, _, body) = api
            .call(
                "PATCH",
                &format!("/employees/{}", hired.employee_id),
                Some(&hired.token),
                Some(&hired.company),
                Some(json!({ "salary": 300_000, "salary_category_id": hired.category_id, "previous_month_paid": false })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        deliver_pending(&api).await;
        assert_eq!(
            live_due_months(&api, &hired).await,
            due_months(&[0]),
            "{path}: C + 1 (reference C) skipped"
        );

        let c = pay_in_full(&api, &hired, month(0)).await;
        if path == "event" {
            deliver_settled(&api, &hired, &c, 2).await;
        } else {
            let counts = job(&api).await;
            assert_eq!(counts.ensured_on_settlement, 1, "{counts:?}");
        }

        assert_eq!(
            live_due_months(&api, &hired).await,
            due_months(&[0, 2]),
            "{path}: C + 1 stays paid by hand, C + 2 is launched"
        );
        assert_eq!(
            scheduled(&api, &hired)
                .await
                .into_iter()
                .map(|(reference, _)| reference)
                .collect::<Vec<_>>(),
            [ym(month(-1)), ym(month(1))],
            "{path}: no scheduled Salário of reference C"
        );
    }
}

/// AC-41 termination, ADR test 9: terminated in C, the bound is C + 1 (the month that pays
/// C): C settled launches nothing, by the event or the job.
#[sqlx::test]
async fn qa_s2_a_termination_bounds_the_launch_on_settlement(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let (status, _, body) = api
        .call(
            "POST",
            &format!("/employees/{}/terminate", hired.employee_id),
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "terminated_on": today().to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    deliver_pending(&api).await;
    let c = pay_in_full(&api, &hired, month(0)).await;

    deliver_settled(&api, &hired, &c, 1).await;
    let counts = job(&api).await;

    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1]));
    assert_eq!(counts.ensured_on_settlement, 0, "{counts:?}");
}

/// AC-41 PJ (AC-21): the same rule with the contractor's due day: C + 2 is due on its
/// `pay_day` of that month.
#[sqlx::test]
async fn qa_s2_a_pj_gets_c_plus_2_on_its_pay_day(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "contractor", json!({ "pay_day": 28 })).await;
    let c = pay_in_full(&api, &hired, month(0)).await;

    deliver_settled(&api, &hired, &c, 1).await;

    let due_on: NaiveDate = sqlx::query_scalar(
        "SELECT due_on FROM staff.salary_launches WHERE employee_id = $1 AND due_month = $2",
    )
    .bind(hired.employee())
    .bind(month(2))
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(due_on, month(2).with_day(28).unwrap());
    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1, 2]));
}

/// ADR tests 10 and 12: a removed company gets no scheduled work: the event is acknowledged
/// with no write, and the job skips the company, rejected retries included.
#[sqlx::test]
async fn qa_s2_a_removed_company_launches_nothing(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let c = pay_in_full(&api, &hired, month(0)).await;
    sqlx::query(
        "UPDATE staff.salary_launches SET status = 'rejected', rejection_code = 'not_found',
         employee_payment_id = NULL, title_id = NULL,
         last_requested_at = now() - interval '2 days'
         WHERE employee_id = $1 AND due_month = $2",
    )
    .bind(hired.employee())
    .bind(month(1))
    .execute(&api.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
        .bind(hired.company_id())
        .execute(&api.pool)
        .await
        .unwrap();
    deliver_settled(&api, &hired, &c, 2).await;
    let counts = job(&api).await;

    assert_eq!(
        (
            counts.companies,
            counts.launched,
            counts.retried,
            counts.failed
        ),
        (0, 0, 0, 0),
        "{counts:?}"
    );
    assert_eq!(
        ledger(&api, &hired).await,
        [
            (ym(month(0)), "launched".to_string()),
            (ym(month(1)), "rejected".to_string())
        ]
    );
    let attempts: i32 = sqlx::query_scalar(
        "SELECT attempts FROM staff.salary_launches WHERE employee_id = $1 AND due_month = $2",
    )
    .bind(hired.employee())
    .bind(month(1))
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(attempts, 1, "the rejected month is not asked again");
    let payments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.employee_payments
         WHERE company_id = $1 AND origin = 'scheduled_salary'",
    )
    .bind(hired.company_id())
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(payments, 2, "no payable for C + 2");
}

/// A company directory that fails for one company, as a read error would.
struct FailingFor {
    company_id: Uuid,
    inner: crate::adapters::PartyCompanyDirectory,
}

#[async_trait]
impl staff::CompanyDirectory for FailingFor {
    async fn find(
        &self,
        company_id: Uuid,
    ) -> Result<Option<staff::DirectoryCompany>, UseCaseError> {
        if company_id == self.company_id {
            return Err(UseCaseError::Repository(RepositoryError::Unexpected(
                "connection reset".into(),
            )));
        }
        self.inner.find(company_id).await
    }
}

/// CR L1 (per-company isolation): after one company's read error the run goes on with the
/// others, is recorded and ends as failed. The next run recovers the failed company.
#[sqlx::test]
async fn qa_s2_one_companys_read_error_does_not_abort_the_run(pool: PgPool) {
    let api = Running::start(pool).await;
    let broken = hire(&api, "registered", json!({})).await;
    let second = other_company(&api, &broken.token).await;
    let healthy = hire_in(&api, broken.token.clone(), second, "registered", json!({})).await;
    deliver_pending(&api).await;
    pay_in_full(&api, &broken, month(0)).await;
    pay_in_full(&api, &healthy, month(0)).await;
    sqlx::query("DELETE FROM outbox.events WHERE event_type = 'ScheduledSalarySettled'")
        .execute(&api.pool)
        .await
        .unwrap();
    let runs = audited(&api, "staff.salary_launch_run", None).await;

    let error = staff::launch_salaries(
        api.pool.clone(),
        Arc::new(crate::adapters::FinanceSalaryDirectory::new(
            api.pool.clone(),
        )),
        Arc::new(FailingFor {
            company_id: broken.company_id(),
            inner: crate::adapters::PartyCompanyDirectory::new(api.pool.clone()),
        }),
        None,
    )
    .await
    .unwrap_err();
    deliver_pending(&api).await;

    let UseCaseError::Repository(RepositoryError::Unexpected(cause)) = error else {
        panic!("{error:?}");
    };
    let failed = cause.downcast_ref::<shared_kernel::RunFailures>().unwrap();
    assert_eq!(failed.failures().len(), 1, "{failed}");
    assert_eq!(
        live_due_months(&api, &healthy).await,
        due_months(&[0, 1, 2])
    );
    assert_eq!(live_due_months(&api, &broken).await, due_months(&[0, 1]));
    assert_eq!(
        audited(&api, "staff.salary_launch_run", None).await,
        runs + 1,
        "the run is recorded"
    );

    let next = job(&api).await;
    assert_eq!(
        (next.failed, next.ensured_on_settlement),
        (0, 1),
        "{next:?}"
    );
    assert_eq!(live_due_months(&api, &broken).await, due_months(&[0, 1, 2]));
}

// ---- Joined tree only (staff 120dfb5d + finance c969ff41): finance publishes the event ----

/// ADR test 14, end to end with no hand-delivered event: the clerk settles the payable of C
/// in full → finance's unit of work enqueues `ScheduledSalarySettled` → the staff subscriber
/// launches C + 2 → finance registers its payable. A partial settlement before it launched
/// nothing; removing the settlement and settling again launches nothing more (AC-41).
#[sqlx::test]
async fn qa_s2_e2e_settling_c_in_full_brings_the_payable_of_c_plus_2(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let c = launch(&api, &hired, month(0)).await;

    let partial = pay(&api, &hired, c.title_id, c.amount / 2).await;
    deliver_pending(&api).await;
    assert_eq!(
        live_due_months(&api, &hired).await,
        due_months(&[0, 1]),
        "partial"
    );

    pay(&api, &hired, c.title_id, c.amount - c.amount / 2).await;
    deliver_pending(&api).await;

    assert_eq!(title_status(&api, &hired, c.title_id).await, "settled");
    assert_eq!(
        ledger(&api, &hired).await,
        [
            (ym(month(0)), "launched".to_string()),
            (ym(month(1)), "launched".to_string()),
            (ym(month(2)), "launched".to_string())
        ]
    );
    assert_eq!(
        scheduled(&api, &hired).await.last().unwrap(),
        &(ym(month(1)), "registered".to_string()),
        "the payable of C + 2 (reference C + 1) is in finance"
    );

    let (status, _, body) = api
        .call(
            "DELETE",
            &format!("/settlements/{partial}"),
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    pay(&api, &hired, c.title_id, c.amount / 2).await;
    deliver_pending(&api).await;
    let counts = job(&api).await;

    assert_eq!(live_due_months(&api, &hired).await, due_months(&[0, 1, 2]));
    assert_eq!(scheduled(&api, &hired).await.len(), 3);
    assert_eq!(counts.launched, 0, "{counts:?}");
    assert_eq!(
        audited(
            &api,
            "staff.employee.salary_launch_settled",
            Some(hired.company_id())
        )
        .await,
        1
    );
}

/// ADR 0015 Delta A.5 end to end: finance refuses the C + 2 row S2 launched (its category is
/// gone), the clerk pays its reference month (C + 1) by hand, then fixes the category: the
/// terms change asks nothing for C + 2, so no second Salário of C + 1 exists. The manual
/// payment canceled, the next terms change launches it once.
#[sqlx::test]
async fn qa_s2_a_rejected_c_plus_2_paid_by_hand_is_not_asked_again_on_a_category_fix(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let c = pay_in_full(&api, &hired, month(0)).await;
    sqlx::query("UPDATE staff.employee_salaries SET category_id = $2 WHERE employee_id = $1")
        .bind(hired.employee())
        .bind(Uuid::now_v7())
        .execute(&api.pool)
        .await
        .unwrap();
    deliver_settled(&api, &hired, &c, 1).await;
    assert_eq!(
        ledger(&api, &hired).await.last().unwrap(),
        &(ym(month(2)), "rejected".to_string())
    );
    let manual = pay_salary_by_hand(&api, &hired, month(1)).await;

    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/employees/{}", hired.employee_id),
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "salary_category_id": hired.category_id })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    deliver_pending(&api).await;

    assert_eq!(
        ledger(&api, &hired).await.last().unwrap(),
        &(ym(month(2)), "rejected".to_string()),
        "AC-33: not asked again while its reference month is paid by hand"
    );
    assert_eq!(
        scheduled(&api, &hired).await.len(),
        2,
        "no scheduled Salário of reference C + 1"
    );

    let (status, _, body) = api
        .call(
            "POST",
            &format!("/employee-payments/{manual}/cancel"),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/employees/{}", hired.employee_id),
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "salary": 310_000 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    deliver_pending(&api).await;

    assert_eq!(
        ledger(&api, &hired).await.last().unwrap(),
        &(ym(month(2)), "launched".to_string()),
        "AC-34: canceled, the month is owed again"
    );
    assert_eq!(
        scheduled(&api, &hired).await.last().unwrap(),
        &(ym(month(1)), "registered".to_string())
    );
}

// ---- S1b joined tree (staff c0794527 + finance 65aa4d86): AC-35 end to end ----

/// (due month, status, cancel_reason) from `GET /employees/{id}/salary-launches`.
async fn launches_read(api: &Running, hired: &Hired) -> Vec<(String, String, Value)> {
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
    let mut items: Vec<(String, String, Value)> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["due_month"].as_str().unwrap().to_string(),
                item["status"].as_str().unwrap().to_string(),
                item["cancel_reason"].clone(),
            )
        })
        .collect();
    items.sort_by_key(|a| (a.0.clone(), a.1.clone()));
    items
}

/// AC-35, ADR 0015 C1-S1b: the clerk registers a manual Salário for the reference month of
/// an unsettled automatic launch → finance cancels the launch in the same operation
/// (`salary_duplicate.outcome = canceled`) → staff's row becomes `withdrawn`, read with
/// `cancel_reason = replaced_by_manual` → the daily job does not relaunch it. The manual
/// payment canceled, the next run launches the month once (AC-34).
#[sqlx::test]
async fn qa_s1b_e2e_a_manual_salario_replaces_the_automatic_launch(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let c = launch(&api, &hired, month(0)).await;

    let manual = post(
        &api,
        (&hired.token, &hired.company),
        "/employee-payments",
        json!({
            "employee_id": hired.partner_id,
            "kind": "salary",
            "reference_month": ym(month(-1)),
            "amount": 300_000,
            "due_on": today().to_string(),
            "category_id": hired.category_id
        }),
    )
    .await;
    assert_eq!(
        manual["salary_duplicate"]["outcome"], "canceled",
        "{manual}"
    );
    assert_eq!(
        manual["salary_duplicate"]["canceled_payment_ids"],
        json!([c.employee_payment_id])
    );
    let manual_id = manual["data"]["id"].as_str().unwrap().to_string();
    deliver_pending(&api).await;

    assert_eq!(
        launches_read(&api, &hired).await,
        [
            (
                ym(month(0)),
                "canceled".to_string(),
                json!("replaced_by_manual")
            ),
            (ym(month(1)), "launched".to_string(), Value::Null),
        ]
    );
    assert_eq!(
        scheduled(&api, &hired).await,
        [
            (ym(month(-1)), "canceled".to_string()),
            (ym(month(0)), "registered".to_string())
        ]
    );
    assert_eq!(
        audited(
            &api,
            "staff.employee.salary_launch_cancel",
            Some(hired.company_id())
        )
        .await,
        1
    );

    let first = job(&api).await;
    let second = job(&api).await;
    assert_eq!((first.launched, first.retried), (0, 0), "{first:?}");
    assert_eq!(second.launched, 0, "{second:?}");
    assert_eq!(launches_read(&api, &hired).await.len(), 2, "not relaunched");

    let (status, _, body) = api
        .call(
            "POST",
            &format!("/employee-payments/{manual_id}/cancel"),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let freed = job(&api).await;
    let again = job(&api).await;

    assert_eq!(
        (freed.launched, again.launched),
        (1, 0),
        "{freed:?} {again:?}"
    );
    assert_eq!(
        launches_read(&api, &hired).await,
        [
            (
                ym(month(0)),
                "canceled".to_string(),
                json!("replaced_by_manual")
            ),
            (ym(month(0)), "launched".to_string(), Value::Null),
            (ym(month(1)), "launched".to_string(), Value::Null),
        ]
    );
}

/// AC-35 control: when the automatic launch already has a settlement, the manual Salário is asked
/// about (#183, AC-18); confirmed, it cancels nothing (`warning`) and staff's row stays `launched`.
#[sqlx::test]
async fn qa_s1b_e2e_a_settled_launch_is_not_replaced(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api, "registered", json!({})).await;
    let c = launch(&api, &hired, month(0)).await;
    pay(&api, &hired, c.title_id, 1_000).await;
    let mut body = json!({
        "employee_id": hired.partner_id,
        "kind": "salary",
        "reference_month": ym(month(-1)),
        "amount": 300_000,
        "due_on": today().to_string(),
        "category_id": hired.category_id
    });

    let (status, _, asked) = api
        .call(
            "POST",
            "/employee-payments",
            Some(&hired.token),
            Some(&hired.company),
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{asked}");
    assert_eq!(asked["error"]["code"], "salary_month_already_paid");
    body["confirm_smaller_salary"] = json!(true);
    let manual = post(
        &api,
        (&hired.token, &hired.company),
        "/employee-payments",
        body,
    )
    .await;
    deliver_pending(&api).await;

    assert_eq!(manual["salary_duplicate"]["outcome"], "warning", "{manual}");
    assert_eq!(
        launches_read(&api, &hired).await[0],
        (ym(month(0)), "launched".to_string(), Value::Null)
    );
}
