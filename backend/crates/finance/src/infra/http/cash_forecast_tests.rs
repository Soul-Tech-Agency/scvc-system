//! FIN-S4: the cash forecast. It only reads.
use chrono::{Duration, NaiveDate};

use super::*;
use crate::enterprise::value_objects::calendar::today;
use crate::infra::database::dashboard_chart_queries::find_open_by_due;

const READS: &[&str] = &["title:read", "account:read"];

fn on(days: i64) -> NaiveDate {
    today() + Duration::days(days)
}

fn amounts(receivable: i64, payable: i64) -> Value {
    json!({ "receivable": receivable, "payable": payable })
}

impl Api {
    async fn forecast(&self, granted: Option<&[&str]>, days: i64) -> Value {
        let uri = format!(
            "/finance/cash-forecast?from={}&to={}&group=day",
            today(),
            on(days)
        );
        let (status, body) = self.call(granted, Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn cash_with(&self, balance: i64) -> Value {
        self.created(
            "/accounts",
            json!({
                "name": "Caixa", "kind": "cash", "opening_balance": balance,
                "opening_on": "2026-01-01"
            }),
        )
        .await
    }

    async fn bill(&self, kind: &str, installments: &[(NaiveDate, i64)]) -> Value {
        let category = match kind {
            "payable" => "Energia",
            _ => "Outras receitas",
        };
        self.created(
            "/titles",
            json!({
                "kind": kind, "partner_id": self.supplier, "description": "Conta",
                "category_id": self.category(category).await,
                "installments": installments
                    .iter()
                    .map(|(due_on, amount)| json!({ "due_on": due_on, "amount": amount }))
                    .collect::<Vec<_>>()
            }),
        )
        .await
    }

    async fn pays(&self, title: &Value, installment: i64, account: &Value, amount: i64) -> Value {
        self.created(
            "/settlements",
            json!({
                "title_id": title["id"], "installment_number": installment,
                "account_id": account["id"], "amount": amount, "settled_on": today()
            }),
        )
        .await
    }

    async fn forecast_balances(&self) -> Vec<Value> {
        self.ok(Method::GET, "/accounts", None).await["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|account| account["balance"].clone())
            .collect()
    }
}

#[sqlx::test(migrations = false)]
async fn the_open_part_of_each_installment_comes_by_date_and_the_overdue_apart(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api.cash_with(100_000).await;
    let payable = api
        .bill(
            "payable",
            &[(on(-1), 7_000), (today(), 20_000), (on(5), 90_000)],
        )
        .await;
    api.pays(&payable, 2, &cash, 5_000).await;
    api.bill(
        "receivable",
        &[(on(5), 30_000), (on(-2), 1_000), (on(40), 9_000)],
    )
    .await;

    let found = api.forecast(Some(READS), 30).await;

    assert_eq!(found["today"], json!(today()));
    assert_eq!(found["balance"], 95_000);
    assert_eq!(
        found["lines"],
        json!([
            { "from": today(), "to": today(), "receivable": 0, "payable": 15_000,
              "balance": 80_000 },
            { "from": on(5), "to": on(5), "receivable": 30_000, "payable": 90_000,
              "balance": 20_000 },
        ])
    );
    assert_eq!(found["lowest_on"], json!(on(5)));
    assert_eq!(found["lowest_balance"], 20_000);
    assert_eq!(found["overdue"], amounts(1_000, 7_000));
    assert_eq!(found["undone"], amounts(0, 0));
    assert_eq!(found["before"], amounts(0, 0));
    assert_eq!(found["payroll_hidden"], false);
}

#[sqlx::test(migrations = false)]
async fn a_future_bill_and_the_forecast_itself_leave_every_balance_as_it_was(pool: PgPool) {
    let api = api(&pool).await;
    api.cash_with(100_000).await;
    let before = api.forecast_balances().await;

    api.bill("payable", &[(on(10), 40_000)]).await;
    let found = api.forecast(None, 30).await;

    assert_eq!(found["balance"], 100_000);
    assert_eq!(found["lines"][0]["balance"], 60_000);
    assert_eq!(api.forecast_balances().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_removed_or_paid_bill_never_counts_and_a_reversed_payment_brings_it_back(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api.cash_with(100_000).await;
    let removed = api.bill("payable", &[(on(3), 11_000)]).await;
    api.ok(Method::DELETE, &format!("/titles/{}", id(&removed)), None)
        .await;
    let paid = api.bill("payable", &[(on(3), 12_000)]).await;
    let settlement = api.pays(&paid, 1, &cash, 12_000).await;

    let while_paid = api.forecast(None, 30).await;
    api.ok(
        Method::DELETE,
        &format!("/settlements/{}", id(&settlement)),
        reversal(),
    )
    .await;
    let after = api.forecast(None, 30).await;

    assert_eq!(while_paid["balance"], 88_000);
    assert_eq!(while_paid["lines"], json!([]));
    assert_eq!(after["balance"], 100_000);
    assert_eq!(after["lines"][0]["payable"], 12_000);
}

#[sqlx::test(migrations = false)]
async fn the_bill_of_an_undone_operation_is_told_apart_and_a_reversed_one_is_gone(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api.cash_with(0).await;
    let kept = api.exit_to(Some(api.buyer), 100);
    let reversed = api.exit_to(Some(api.buyer), 50);
    for exit in [&kept, &reversed] {
        let sale = api.sale_of(exit).await;
        api.price_sale(&sale, 12_000).await;
    }
    let sale = api.sale_of(&kept).await;
    let title = api
        .ok(
            Method::GET,
            &format!("/titles?origin=sale&origin_id={sale}"),
            None,
        )
        .await["data"][0]
        .clone();
    api.pays(&title, 1, &cash, 100_000).await;
    api.deliver(&api.reversal(&kept)).await;
    api.deliver(&api.reversal(&reversed)).await;

    let found = api.forecast(None, 30).await;

    assert_eq!(found["undone"], amounts(1_100_000, 0));
    assert_eq!(found["overdue"], amounts(0, 0));
    assert_eq!(found["lines"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn what_is_left_of_the_freight_of_an_undone_purchase_is_told_apart(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api.cash_with(100_000).await;
    let fuel = api.category("Combustível").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.supplier, "purchased_on": today(), "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 50_000 }],
                "installments": [{ "due_on": on(5), "amount": 50_000 }],
                "freight": { "value": 10_000, "carrier_id": api.carrier, "due_on": on(5) }
            }),
        )
        .await;
    let freight = purchase["freight_id"].as_str().unwrap();
    let title = api
        .ok(
            Method::GET,
            &format!("/titles?origin=freight&origin_id={freight}"),
            None,
        )
        .await["data"][0]
        .clone();
    api.pays(&title, 1, &cash, 4_000).await;
    let standing = api.forecast(None, 30).await;

    api.deliver(&MovementRegistered {
        category: "fuel".to_string(),
        product_id: api.diesel,
        input_purchase_id: Some(Uuid::parse_str(&id(&purchase)).unwrap()),
        ..api.movement(MovementKind::Reversal, None, vec![])
    })
    .await;
    let undone = api.forecast(None, 30).await;

    assert_eq!(standing["undone"], amounts(0, 0));
    assert_eq!(standing["lines"][0]["payable"], 56_000);
    assert_eq!(undone["undone"], amounts(0, 6_000));
    assert_eq!(undone["overdue"], amounts(0, 0));
    assert_eq!(undone["lines"], json!([]));
}

/// AC-7: the forecast, the dashboard, the warning of the same expense, the troca and the attached
/// nota read a purchase to come as any other.
#[sqlx::test(migrations = false)]
async fn nothing_but_the_stock_waits_for_the_goods_of_a_purchase(pool: PgPool) {
    let api = api(&pool).await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.buyer, "purchased_on": today(),
                "category_id": api.category("Combustível").await,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 50_000 }],
                "installments": [{ "due_on": on(5), "amount": 50_000 }]
            }),
        )
        .await;
    let purchase_id = Uuid::parse_str(&id(&purchase)).unwrap();
    let alike = format!("/input-purchases/alike?supplier_id={}", api.buyer);
    let read = async || {
        let mut conn = pool.acquire().await.unwrap();
        (
            api.forecast(None, 30).await,
            find_open_by_due(&mut conn, api.company_id, today(), on(60))
                .await
                .unwrap(),
            api.ok(Method::GET, &alike, None).await,
            find_operation_ids(
                &pool,
                api.company_id,
                OperationKind::InputPurchase,
                &[purchase_id],
            )
            .await
            .unwrap(),
        )
    };
    let arrived = read().await;

    sqlx::query("UPDATE finance.input_purchases SET awaits_delivery = true")
        .execute(&pool)
        .await
        .unwrap();
    let to_come = read().await;
    api.contract(
        "sale",
        1_500,
        json!({
            "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "term",
            "payment_term_days": 30, "barter": { "input_purchase_ids": [purchase["id"]] }
        }),
    )
    .await;

    assert_eq!(arrived.0["lines"][0]["payable"], 50_000);
    assert_eq!(arrived.2["data"]["total"], 1);
    assert_eq!(arrived.3, [purchase_id]);
    assert_eq!(to_come, arrived);
}

#[sqlx::test(migrations = false)]
async fn the_payroll_is_left_out_and_said_to_who_may_not_see_it(pool: PgPool) {
    let api = api(&pool).await;
    api.cash_with(100_000).await;
    let title = api.bill("payable", &[(on(3), 40_000)]).await;
    api.bill("receivable", &[(on(3), 1_000)]).await;
    sqlx::query("UPDATE finance.categories SET is_payroll = true WHERE id = $1::uuid")
        .bind(title["category_id"].as_str())
        .execute(&pool)
        .await
        .unwrap();

    let clerk = api.forecast(Some(READS), 30).await;
    let earlier = api.forecast(Some(READS), 2).await;
    let payroll = api
        .forecast(Some(&["title:read", "account:read", "payroll:read"]), 30)
        .await;

    assert_eq!(clerk["payroll_hidden"], true);
    assert_eq!(clerk["lines"][0]["payable"], 0);
    assert_eq!(clerk["lines"][0]["balance"], 101_000);
    assert_eq!(earlier["payroll_hidden"], false);
    assert_eq!(payroll["payroll_hidden"], false);
    assert_eq!(payroll["lines"][0]["payable"], 40_000);
    assert_eq!(payroll["lines"][0]["balance"], 61_000);
}

#[sqlx::test(migrations = false)]
async fn what_has_no_price_or_delivery_is_counted_and_never_summed(pool: PgPool) {
    let api = api(&pool).await;
    api.sale_of(&api.exit_to(Some(api.buyer), 100)).await;
    api.contract(
        "sale",
        1_000,
        json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
    )
    .await;

    let owner = api.forecast(None, 30).await;
    let clerk = api.forecast(Some(READS), 30).await;

    assert_eq!(
        owner["pending"],
        json!({
            "purchases": 0, "sales": 1, "contracts_to_deliver": 1, "contracts_to_receive": 0,
            "customer_credits": 0
        })
    );
    assert_eq!(owner["lines"], json!([]));
    assert_eq!(
        clerk["pending"],
        json!({
            "purchases": null, "sales": null, "contracts_to_deliver": null,
            "contracts_to_receive": null, "customer_credits": 0
        })
    );
}

#[sqlx::test(migrations = false)]
async fn a_tolerated_contract_leaves_the_count_and_its_open_bill_stays(pool: PgPool) {
    let api = api(&pool).await;
    api.cash_with(100_000).await;
    let contract = api
        .contract(
            "sale",
            1_000,
            json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let uri = format!("/contracts/{}", id(&contract));
    let sale = api.sale_of(&api.exit_to(Some(api.buyer), 990)).await;
    api.ok(
        Method::PATCH,
        &format!("/sales/{sale}"),
        Some(json!({ "contract_id": contract["id"] })),
    )
    .await;
    let bills = |found: &Value| (found["overdue"].clone(), found["lines"].clone());
    let before = api.forecast(None, 30).await;

    api.ok(
        Method::POST,
        &format!("{uri}/tolerance-percent"),
        Some(json!({ "percent": "5.00" })),
    )
    .await;
    let by_percentage = api.forecast(None, 30).await;
    let tolerate = async |tolerated: bool| {
        api.ok(
            Method::POST,
            &format!("{uri}/tolerance"),
            Some(json!({ "tolerated": tolerated })),
        )
        .await;
        api.forecast(None, 30).await
    };
    let tolerated = tolerate(true).await;
    let taken_back = tolerate(false).await;

    assert_eq!(before["pending"]["contracts_to_deliver"], 1);
    assert_eq!(by_percentage["pending"]["contracts_to_deliver"], 1);
    assert_eq!(tolerated["pending"]["contracts_to_deliver"], 0);
    assert_eq!(taken_back["pending"]["contracts_to_deliver"], 1);
    assert_ne!(
        bills(&before),
        (amounts(0, 0), json!([])),
        "the load has an open bill"
    );
    assert_eq!(bills(&tolerated), bills(&before));
}

#[sqlx::test(migrations = false)]
async fn another_company_sees_nothing_of_it(pool: PgPool) {
    let api = api(&pool).await;
    api.cash_with(100_000).await;
    api.bill("payable", &[(on(-1), 7_000), (on(3), 40_000)])
        .await;
    api.sale_of(&api.exit_to(Some(api.buyer), 100)).await;

    let theirs = api.another_company().forecast(None, 30).await;

    assert_eq!(theirs["balance"], 0);
    assert_eq!(theirs["lines"], json!([]));
    assert_eq!(theirs["overdue"], amounts(0, 0));
    assert_eq!(theirs["pending"]["sales"], 0);
}

#[sqlx::test(migrations = false)]
async fn it_asks_for_both_permissions_and_for_valid_dates_and_group(pool: PgPool) {
    let api = api(&pool).await;
    let uri = |from: NaiveDate, to: NaiveDate, group: &str| {
        format!("/finance/cash-forecast?from={from}&to={to}&group={group}")
    };
    let good = uri(today(), on(30), "week");

    for granted in [&["title:read"], &["account:read"]] {
        let (status, _) = api.call(Some(granted), Method::GET, &good, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{granted:?}");
    }
    let (allowed, _) = api.call(Some(READS), Method::GET, &good, None).await;
    assert_eq!(allowed, StatusCode::OK);
    for bad in [
        uri(on(-1), on(30), "day"),
        uri(on(2), on(1), "day"),
        uri(today(), on(366), "day"),
        uri(today(), on(30), "year"),
    ] {
        assert_eq!(
            api.error(Method::GET, &bad, None).await,
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid".to_string()),
            "{bad}"
        );
    }
    assert_eq!(
        api.error(Method::GET, "/finance/cash-forecast", None).await,
        (StatusCode::BAD_REQUEST, "bad_request".to_string())
    );
}
