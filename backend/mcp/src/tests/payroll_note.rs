//! 2026-12-31: a report without the payroll says so in the answer itself, through the read tool.

use axum::Router;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::{TOKEN, fake_api, server_with};

const LEFT_OUT: &str = "Valores sem a folha e sem os pagamentos a funcionários: o assistente só os vê em meses inteiros já encerrados.";

async fn note(operation_id: &str, path: &'static str, body: Value) -> Value {
    let server = server_with(move |resource| {
        Router::new()
            .route(
                path,
                get(move || {
                    let body = body.clone();
                    async move { Json(body) }
                }),
            )
            .fallback_service(fake_api(resource))
    })
    .await;
    let (is_error, text) = server
        .call_as(
            TOKEN,
            "read",
            json!({
                "operation_id": operation_id,
                "query": { "from": "2026-12-01", "to": "2026-12-31" },
            }),
        )
        .await;
    assert!(!is_error, "{operation_id}: {text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    answer["note"].clone()
}

#[tokio::test]
async fn the_category_report_and_the_drying_cost_say_that_the_payroll_is_left_out() {
    let categories = ("finance_category_report", "/finance/reports/categories");
    let drying = ("drying_cost_report", "/drying/reports/cost");

    for ((operation_id, path), body, expected) in [
        (
            categories,
            json!({ "data": [], "payroll_left_out": true }),
            json!(LEFT_OUT),
        ),
        (categories, json!({ "data": [] }), Value::Null),
        (
            drying,
            json!({ "data": { "cost": 500_000, "payroll_left_out": true } }),
            json!(format!(
                "{LEFT_OUT} O custo, o custo por saca e a diferença para a taxa também estão sem eles."
            )),
        ),
        (drying, json!({ "data": { "cost": 500_000 } }), Value::Null),
    ] {
        assert_eq!(
            note(operation_id, path, body.clone()).await,
            expected,
            "{body}"
        );
    }
}

#[tokio::test]
async fn the_expense_report_says_which_of_its_periods_has_no_payroll() {
    let whole = json!({});
    let marked = json!({ "payroll_left_out": true });
    let personnel = json!({ "paid": 900_000 });
    let report = |ranges: [&Value; 3], personnel: &Value| {
        json!({ "data": {
            "period": ranges[0], "previous": ranges[1], "year_before": ranges[2],
            "personnel": personnel,
        } })
    };

    for (body, expected) in [
        (
            report([&marked, &marked, &marked], &Value::Null),
            json!(LEFT_OUT),
        ),
        (
            report([&whole, &whole, &whole], &Value::Null),
            json!(
                "Valores sem a folha e sem os pagamentos a funcionários: o seu acesso no sistema não mostra esses valores."
            ),
        ),
        (
            report([&whole, &marked, &whole], &personnel),
            json!(
                "A folha e os pagamentos a funcionários entram no período pedido, mas não no período anterior: não compare os totais."
            ),
        ),
        (
            report([&whole, &marked, &marked], &personnel),
            json!(
                "A folha e os pagamentos a funcionários entram no período pedido, mas não no período anterior nem no mesmo período do ano anterior: não compare os totais."
            ),
        ),
        (report([&whole, &whole, &whole], &personnel), Value::Null),
    ] {
        assert_eq!(
            note(
                "finance_expense_report_get",
                "/finance/reports/expenses",
                body.clone()
            )
            .await,
            expected,
            "{body}"
        );
    }
}
