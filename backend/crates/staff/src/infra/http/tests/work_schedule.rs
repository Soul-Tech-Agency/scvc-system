use super::*;
use crate::application::usecases::fixtures::FULL_WEEK;

fn schedule_uri(employee_id: Uuid, starts_on: &str) -> String {
    format!("/employees/{employee_id}/work-schedules/{starts_on}")
}

async fn set(api: &Api, who: As, employee_id: Uuid, starts_on: &str) -> (StatusCode, Value) {
    api.call(
        who,
        Method::PUT,
        &schedule_uri(employee_id, starts_on),
        Some(json!({ "minutes": FULL_WEEK })),
    )
    .await
}

#[sqlx::test(migrations = false)]
async fn a_schedule_is_set_listed_and_removed(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let list = format!("/employees/{jose}/work-schedules");

    let (saved, first) = set(&api, As::Owner, jose, "2026-10-01").await;
    set(&api, As::Owner, jose, "2026-11-01").await;
    let (_, both) = api.owner(Method::GET, &list, None).await;
    let last = schedule_uri(jose, "2026-11-01");
    let (removed, _) = api.owner(Method::DELETE, &last, None).await;
    let (again, missing) = api.owner(Method::DELETE, &last, None).await;
    let (_, one) = api.owner(Method::GET, &list, None).await;

    let october = &first["data"];
    assert_eq!(saved, StatusCode::OK, "{first}");
    assert_eq!(october["starts_on"], "2026-10-01");
    assert_eq!(october["minutes"], json!(FULL_WEEK));
    assert!(october["updated_at"].is_string(), "{first}");
    assert_eq!(both["data"][0]["starts_on"], "2026-11-01");
    assert_eq!(both["data"][1], *october);
    assert_eq!(removed, StatusCode::NO_CONTENT);
    assert_eq!(again, StatusCode::NOT_FOUND, "{missing}");
    assert_eq!(one["data"], json!([october]));
}

#[sqlx::test(migrations = false)]
async fn two_managers_never_erase_each_others_change_without_knowing(pool: PgPool) {
    let api = api(&pool).await;
    let uri = schedule_uri(api.world.jose.id(), "2026-10-01");
    let put = async |minutes: [i32; 7], seen: &Value| {
        let body = json!({ "minutes": minutes, "updated_at": seen });
        let (status, answer) = api.owner(Method::PUT, &uri, Some(body)).await;
        (status, answer["data"]["updated_at"].clone(), answer)
    };
    let delete = async |seen: &Value| {
        let seen = format!("{uri}?updated_at={}", seen.as_str().unwrap());
        api.owner(Method::DELETE, &seen, None).await
    };

    let (first, read, _) = put(FULL_WEEK, &Value::Null).await;
    let (as_if_new, _, _) = put([0; 7], &Value::Null).await;
    let (second, corrected, _) = put([450; 7], &read).await;
    let (late, _, refused) = put([0; 7], &read).await;
    let (late_removal, _) = delete(&read).await;
    let (removal, _) = delete(&corrected).await;
    let (over_the_removed, _, _) = put([0; 7], &corrected).await;
    let (again, _, _) = put([0; 7], &Value::Null).await;
    let (malformed, _) = delete(&json!("ontem")).await;

    assert_eq!([first, second, again], [StatusCode::OK; 3]);
    assert_eq!(
        [as_if_new, late, late_removal, over_the_removed],
        [StatusCode::CONFLICT; 4]
    );
    assert_eq!(refused["error"]["code"], "conflict");
    assert_eq!(removal, StatusCode::NO_CONTENT);
    assert_eq!(malformed, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn the_sheet_and_his_own_compare_the_hours_and_say_nothing_without_a_schedule(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    for time in ["07:58", "11:30", "13:00", "17:32"] {
        api.store_punch(jose, at(date("2025-10-16"), time)).await;
    }
    let uri = format!("/employees/{jose}/time-sheets/2025-10");

    let (_, before) = api.owner(Method::GET, &uri, None).await;
    set(&api, As::Owner, jose, "2025-10-01").await;
    let (_, sheet) = api.owner(Method::GET, &uri, None).await;
    let (status, own) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/employees/me/time-sheets/2025-10",
            None,
        )
        .await;

    let line = |sheet: &Value, day: usize| {
        let day = &sheet["data"]["days"][day - 1];
        json!([
            day["expected_minutes"],
            day["difference_minutes"],
            day["situation"]
        ])
    };
    assert_eq!(before["data"]["totals"], Value::Null);
    assert_eq!(line(&before, 16), json!([null, null, null]));
    assert_eq!(line(&sheet, 12), json!([0, 0, "holiday"]));
    assert_eq!(line(&sheet, 16), json!([480, 4, null]));
    assert_eq!(line(&sheet, 17), json!([480, -480, "missing"]));
    assert_eq!(
        sheet["data"]["totals"],
        json!({
            "until": "2025-10-31",
            "hours": {
                "from": "2025-10-01",
                "expected_minutes": 12_000,
                "worked_minutes": 484,
                "difference_minutes": -11_516
            },
            "situations": [
                { "situation": "holiday", "days": 1 },
                { "situation": "missing", "days": 26 }
            ]
        })
    );
    assert_eq!(sheet["data"]["total_minutes"], 484);
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["data"]["days"], sheet["data"]["days"]);
    assert_eq!(own["data"]["totals"], sheet["data"]["totals"]);
}

#[sqlx::test(migrations = false)]
async fn refuses_with_a_code_what_cannot_be_saved(pool: PgPool) {
    let api = api(&pool).await;
    let (jose, antonio) = (api.world.jose.id(), api.world.antonio.id());
    let month = last_month();
    let (closed, answer) = api
        .owner(
            Method::POST,
            &format!("/employees/{jose}/time-sheets/{}/close", month.label()),
            Some(json!({ "signed_on": days_ago(0) })),
        )
        .await;
    assert_eq!(closed, StatusCode::OK, "{answer}");

    let (in_closed, month_closed) =
        set(&api, As::Owner, jose, &month.first_day().to_string()).await;
    let (day_laborer, only_registered) = set(&api, As::Owner, antonio, "2026-10-01").await;
    let uri = schedule_uri(jose, "2026-10-01");
    let bodies = [
        json!({ "minutes": [1441, 0, 0, 0, 0, 0, 0] }),
        json!({ "minutes": FULL_WEEK, "tolerance": 10 }),
    ];
    let mut refused = Vec::new();
    for body in bodies {
        let (status, answer) = api.owner(Method::PUT, &uri, Some(body)).await;
        refused.push((status, answer["error"]["code"].clone()));
    }
    let (malformed, _) = set(&api, As::Owner, jose, "outubro").await;

    assert_eq!(in_closed, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(month_closed["error"]["code"], "month_closed");
    assert_eq!(day_laborer, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(only_registered["error"]["code"], "only_registered");
    assert_eq!(
        refused,
        [
            (StatusCode::UNPROCESSABLE_ENTITY, json!("invalid")),
            (StatusCode::BAD_REQUEST, json!("bad_request")),
        ]
    );
    assert_eq!(malformed, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_the_dates_and_the_removal_that_would_change_its_sheet(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let (saved, _) = set(&api, As::Owner, jose, "2026-10-01").await;
    let october = format!("/employees/{jose}/time-sheets/2026-10");
    let (close, reopen) = (format!("{october}/close"), format!("{october}/reopen"));
    let signed = json!({ "signed_on": "2026-11-03" });
    let (closed, answer) = api.owner(Method::POST, &close, Some(signed)).await;
    assert_eq!(
        (saved, closed),
        (StatusCode::OK, StatusCode::OK),
        "{answer}"
    );

    let employee = format!("/employees/{jose}");
    let terminate = format!("{employee}/terminate");
    let change_kind = format!("{employee}/change-kind");
    for (method, uri, body, code) in [
        (
            Method::PATCH,
            &employee,
            Some(json!({ "admitted_on": "2026-10-02" })),
            "month_closed",
        ),
        (
            Method::POST,
            &terminate,
            Some(json!({ "terminated_on": "2026-10-30" })),
            "month_closed",
        ),
        (
            Method::POST,
            &change_kind,
            Some(json!({ "kind": "day_laborer", "starts_on": "2026-10-31" })),
            "month_closed",
        ),
        (Method::DELETE, &employee, None, "employee_has_records"),
    ] {
        let (status, answer) = api.owner(method, uri, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], code, "{answer}");
        let message = answer["error"]["message"].as_str().unwrap();
        assert!(message.contains("10/2026"), "{message}");
    }

    for (uri, body) in [
        (&terminate, json!({ "terminated_on": "2026-10-31" })),
        (&reopen, json!({ "reason": "Data errada" })),
        (&terminate, json!({ "terminated_on": "2026-10-30" })),
    ] {
        let (status, answer) = api.owner(Method::POST, uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
}

#[sqlx::test(migrations = false)]
async fn what_someone_changes_for_himself_is_told_to_the_others_without_the_kind(pool: PgPool) {
    const MANAGER: &[&str] = &["time_punch:read", "time_punch:update"];
    let api = api(&pool).await;
    let maria = api.world.maria.id();
    let link = json!({ "user_id": api.world.manager_user });
    api.owner(Method::PATCH, &format!("/employees/{maria}"), Some(link))
        .await;
    let vacation = json!({
        "kind": "vacation", "starts_on": "2026-10-19", "ends_on": "2026-10-30"
    });
    let absences = format!("/employees/{maria}/absences");
    set(&api, As::Member(MANAGER), maria, "2026-10-01").await;
    api.call(As::Member(MANAGER), Method::POST, &absences, Some(vacation))
        .await;

    let notices = "/time-sheets/notices";
    let (status, told) = api.owner(Method::GET, notices, None).await;
    let (_, his_own) = api
        .call(As::Member(MANAGER), Method::GET, notices, None)
        .await;

    assert_eq!(status, StatusCode::OK, "{told}");
    let mut changes = told["data"]["own_expected_changes"].clone();
    for change in changes.as_array_mut().unwrap() {
        assert!(change["changed_at"].is_string(), "{change}");
        change.as_object_mut().unwrap().remove("changed_at");
    }
    assert_eq!(
        changes,
        json!([
            {
                "user_name": "Ana Gestora", "subject": "absence", "removed": false,
                "starts_on": "2026-10-19", "ends_on": "2026-10-30"
            },
            {
                "user_name": "Ana Gestora", "subject": "schedule", "removed": false,
                "starts_on": "2026-10-01", "ends_on": null
            }
        ])
    );
    assert_eq!(his_own["data"]["own_expected_changes"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn only_who_adjusts_the_punches_sets_and_removes_and_another_company_finds_nobody(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let list = format!("/employees/{jose}/work-schedules");
    let (saved, _) = set(&api, As::Member(&["time_punch:update"]), jose, "2026-10-01").await;
    assert_eq!(saved, StatusCode::OK);

    let himself = api.world.jose_user;
    let refused = || {
        [
            (As::Member(&["time_punch:read"]), StatusCode::FORBIDDEN),
            (As::Key(&["time_punch:update"]), StatusCode::FORBIDDEN),
            (As::User(himself), StatusCode::FORBIDDEN),
            (As::Stranger, StatusCode::NOT_FOUND),
        ]
    };
    for (who, expected) in refused() {
        assert_eq!(set(&api, who, jose, "2026-10-01").await.0, expected);
    }
    for (who, expected) in refused() {
        let uri = schedule_uri(jose, "2026-10-01");
        assert_eq!(api.call(who, Method::DELETE, &uri, None).await.0, expected);
    }
    let readers = [
        (As::Member(&["time_punch:read"]), StatusCode::OK),
        (As::Key(&["time_punch:read"]), StatusCode::OK),
        (As::Member(&["time_punch:update"]), StatusCode::FORBIDDEN),
        (As::User(himself), StatusCode::NOT_FOUND),
        (As::Stranger, StatusCode::NOT_FOUND),
    ];
    for (who, expected) in readers {
        assert_eq!(api.call(who, Method::GET, &list, None).await.0, expected);
    }
}
