use super::*;

async fn register(api: &Api, who: As, employee_id: Uuid, body: Value) -> (StatusCode, Value) {
    let uri = format!("/employees/{employee_id}/absences");
    api.call(who, Method::POST, &uri, Some(body)).await
}

fn absence(kind: &str, first: &str, last: &str) -> Value {
    json!({ "kind": kind, "starts_on": first, "ends_on": last })
}

async fn sheet(api: &Api, employee_id: Uuid, month: &str) -> Value {
    let uri = format!("/employees/{employee_id}/time-sheets/{month}");
    let (status, sheet) = api.owner(Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{sheet}");
    sheet
}

#[sqlx::test(migrations = false)]
async fn an_absence_explains_its_days_on_the_sheet_and_on_his_own(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let schedule = format!("/employees/{jose}/work-schedules/2025-10-01");
    let hours = json!({ "minutes": [480, 480, 480, 480, 480, 240, 0] });
    api.owner(Method::PUT, &schedule, Some(hours)).await;
    for time in ["09:00", "12:00"] {
        api.store_punch(jose, at(date("2025-10-20"), time)).await;
    }
    let vacation = absence("vacation", "2025-10-19", "2025-11-05");
    let day_off = absence("day_off", "2025-10-12", "2025-10-12");

    let (created, saved) = register(&api, As::Owner, jose, vacation).await;
    register(&api, As::Owner, jose, day_off).await;
    let october = sheet(&api, jose, "2025-10").await;
    let november = sheet(&api, jose, "2025-11").await;
    let day = "/time-sheets/day?date=2025-10-21";
    let (_, day) = api.owner(Method::GET, day, None).await;
    let himself = As::User(api.world.jose_user);
    let own = "/employees/me/time-sheets/2025-10";
    let (status, own) = api.call(himself, Method::GET, own, None).await;

    assert_eq!(created, StatusCode::CREATED, "{saved}");
    let id = &saved["data"]["id"];
    let vacation = json!({
        "id": id, "kind": "vacation", "starts_on": "2025-10-19", "ends_on": "2025-11-05"
    });
    assert_eq!(saved["data"], vacation);
    assert_eq!(october["data"]["absences"][0]["kind"], "day_off");
    assert_eq!(october["data"]["absences"][1], vacation);
    let line = |day: usize| {
        let day = &october["data"]["days"][day - 1];
        json!([
            day["expected_minutes"],
            day["difference_minutes"],
            day["situation"],
            day["absence_id"]
        ])
    };
    assert_eq!(line(12)[2], "day_off");
    assert_eq!(line(17), json!([480, -480, "missing", null]));
    assert_eq!(line(20), json!([0, 180, "vacation", id]));
    assert_eq!(
        october["data"]["totals"]["situations"],
        json!([
            { "situation": "day_off", "days": 1 },
            { "situation": "vacation", "days": 13 },
            { "situation": "missing", "days": 16 }
        ])
    );
    assert_eq!(november["data"]["absences"], json!([vacation]));
    assert_eq!(
        november["data"]["totals"]["situations"],
        json!([
            { "situation": "holiday", "days": 2 },
            { "situation": "vacation", "days": 5 },
            { "situation": "missing", "days": 19 }
        ])
    );
    let of_the_day: Vec<Value> = day["data"]["employees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|employee| json!([employee["employee_name"], employee["situation"]]))
        .collect();
    assert_eq!(
        of_the_day,
        [
            json!(["José da Silva", "vacation"]),
            json!(["Maria Souza", null])
        ]
    );
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["data"]["days"], october["data"]["days"]);
    assert_eq!(own["data"]["absences"], october["data"]["absences"]);
}

#[sqlx::test(migrations = false)]
async fn a_key_gets_the_hours_and_nothing_of_an_absence(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let schedule = format!("/employees/{jose}/work-schedules/2025-10-01");
    let hours = json!({ "minutes": [480, 480, 480, 480, 480, 240, 0] });
    api.owner(Method::PUT, &schedule, Some(hours)).await;
    let falta = absence("justified_absence", "2025-10-14", "2025-10-14");
    register(&api, As::Owner, jose, falta).await;
    let person = sheet(&api, jose, "2025-10").await;

    let uri = format!("/employees/{jose}/time-sheets/2025-10");
    let key = As::Key(&["time_punch:read"]);
    let (status, sheet) = api.call(key, Method::GET, &uri, None).await;

    assert_eq!(status, StatusCode::OK, "{sheet}");
    assert_eq!(person["data"]["days"][13]["situation"], "justified_absence");
    assert_eq!(sheet["data"]["absences"], json!([]));
    assert_eq!(sheet["data"]["totals"]["situations"], json!([]));
    let totals = |sheet: &Value| sheet["data"]["totals"]["hours"].clone();
    assert_eq!(totals(&sheet), totals(&person));
    for day in sheet["data"]["days"].as_array().unwrap() {
        assert_eq!(day["situation"], Value::Null, "{day}");
        assert_eq!(day["absence_id"], Value::Null, "{day}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_removed_absence_leaves_the_sheet_and_is_found_no_more(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let days = absence("vacation", "2025-10-19", "2025-10-30");
    let (_, saved) = register(&api, As::Owner, jose, days).await;
    let uri = format!("/absences/{}", saved["data"]["id"].as_str().unwrap());

    let (removed, _) = api.owner(Method::DELETE, &uri, None).await;
    let (again, answer) = api.owner(Method::DELETE, &uri, None).await;

    assert_eq!(removed, StatusCode::NO_CONTENT);
    assert_eq!(again, StatusCode::NOT_FOUND, "{answer}");
    let october = sheet(&api, jose, "2025-10").await;
    assert_eq!(october["data"]["absences"], json!([]));
    assert_eq!(october["data"]["totals"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn absences_without_a_schedule_are_counted_and_compare_no_hours(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let days = absence("justified_absence", "2025-10-13", "2025-10-14");
    register(&api, As::Owner, jose, days).await;

    let october = sheet(&api, jose, "2025-10").await;

    assert_eq!(
        october["data"]["totals"],
        json!({
            "until": "2025-10-31",
            "hours": null,
            "situations": [{ "situation": "justified_absence", "days": 2 }]
        })
    );
    assert_eq!(october["data"]["days"][12]["expected_minutes"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn an_absence_that_cannot_be_registered_answers_its_code(pool: PgPool) {
    let api = api(&pool).await;
    let (jose, antonio) = (api.world.jose.id(), api.world.antonio.id());
    let month = last_month();
    let close = format!("/employees/{jose}/time-sheets/{}/close", month.label());
    let signed = json!({ "signed_on": days_ago(0) });
    let (closed, answer) = api.owner(Method::POST, &close, Some(signed)).await;
    assert_eq!(closed, StatusCode::OK, "{answer}");
    let taken = absence("vacation", "2025-10-19", "2025-10-30");
    register(&api, As::Owner, jose, taken).await;

    let in_closed = month.last_day().to_string();
    let mut with_reason = absence("absence", "2025-10-13", "2025-10-13");
    with_reason["reason"] = json!("Consulta");
    let unprocessable = StatusCode::UNPROCESSABLE_ENTITY;
    for (employee, body, status, code, field) in [
        (
            jose,
            absence("day_off", "2025-10-30", "2025-10-31"),
            unprocessable,
            "absence_overlaps",
            None,
        ),
        (
            jose,
            absence("day_off", &in_closed, &in_closed),
            unprocessable,
            "month_closed",
            None,
        ),
        (
            antonio,
            absence("day_off", "2025-10-13", "2025-10-13"),
            unprocessable,
            "only_registered",
            None,
        ),
        (jose, json!({}), unprocessable, "invalid", Some("kind")),
        (
            jose,
            absence("sick", "2025-10-13", "2025-10-13"),
            unprocessable,
            "invalid",
            Some("kind"),
        ),
        (
            jose,
            absence("absence", "2025-10-14", "2025-10-13"),
            unprocessable,
            "invalid",
            Some("ends_on"),
        ),
        (
            jose,
            with_reason,
            StatusCode::BAD_REQUEST,
            "bad_request",
            None,
        ),
    ] {
        let (answered, answer) = register(&api, As::Owner, employee, body).await;
        assert_eq!(answered, status, "{answer}");
        assert_eq!(answer["error"]["code"], code, "{answer}");
        assert_eq!(answer["error"]["field"].as_str(), field, "{answer}");
    }
}

#[sqlx::test(migrations = false)]
async fn only_who_adjusts_the_punches_changes_absences_and_another_company_finds_none(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let day = || absence("day_off", "2025-10-17", "2025-10-17");
    let manager = As::Member(&["time_punch:update"]);
    let (created, saved) = register(&api, manager, jose, day()).await;
    assert_eq!(created, StatusCode::CREATED, "{saved}");
    let uri = format!("/absences/{}", saved["data"]["id"].as_str().unwrap());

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
        assert_eq!(register(&api, who, jose, day()).await.0, expected);
    }
    for (who, expected) in refused() {
        assert_eq!(api.call(who, Method::DELETE, &uri, None).await.0, expected);
    }
    let (removed, _) = api.owner(Method::DELETE, &uri, None).await;
    assert_eq!(removed, StatusCode::NO_CONTENT);
}
