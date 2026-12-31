//! #111, AC-8c: the payroll titles, their settlements and the payroll categories, as
//! `GET /assistant/employees` lists them, never reach the assistant in finance and audit
//! answers, and no write touches them, in every scope. The API is faked.

use axum::Router;
use axum::extract::Path;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{EMPLOYEE, FULL, TOKEN, WRITER, fake_api, server_with};
use crate::privacy::UNAVAILABLE;

const PAYROLL_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e1";
const PAYROLL_SETTLEMENT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e2";
const PAYROLL_CATEGORY: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e3";
const SALARY_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e4";
const OPEN_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e5";
const OPEN_SETTLEMENT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e6";
const ENERGY_CATEGORY: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e7";
const PAYROLL_TRANSACTION: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000ec";
const SCOPES: [&str; 3] = [TOKEN, WRITER, FULL];
const PLANTING: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e8";
const PAYROLL_ENTRY: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e9";
const PAYROLL_INVOICE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000ea";
const OPEN_INVOICE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000eb";

fn employees(payroll: bool) -> Router {
    let (records, categories) = if payroll {
        (
            json!([
                PAYROLL_TITLE,
                PAYROLL_SETTLEMENT,
                PAYROLL_ENTRY,
                PAYROLL_TRANSACTION
            ]),
            json!([PAYROLL_CATEGORY]),
        )
    } else {
        (json!([PAYROLL_TRANSACTION]), json!([]))
    };
    Router::new().route(
        "/assistant/employees",
        get(move || {
            let body = json!({
                "data": [{ "id": EMPLOYEE, "name": "Funcionário", "document": "11144477735" }],
                "payroll_record_ids": records,
                "payroll_category_ids": categories,
                "has_payroll_titles": payroll,
            });
            async move { Json(body) }
        }),
    )
}

fn title(id: &str) -> Value {
    let origin = if id == SALARY_TITLE {
        "employee_payment"
    } else {
        "manual"
    };
    json!({ "id": id, "origin": origin, "payroll": false, "partner_id": "p1", "description": "Conta", "category_id": ENERGY_CATEGORY, "version": 1 })
}

fn finance(resource: String, payroll: bool) -> Router {
    employees(payroll)
        .route(
            "/titles",
            get(|| async {
                Json(json!({
                    "data": [title(PAYROLL_TITLE), title(OPEN_TITLE)],
                    "meta": { "page": 1, "per_page": 20, "total": 2, "totals": { "open_amount": 3100, "overdue_amount": 0 } },
                }))
            }),
        )
        .route(
            "/titles/{id}",
            get(|Path(id): Path<String>| async move { Json(json!({ "data": title(&id) })) }),
        )
        .route(
            "/titles/{id}/documents",
            get(|| async { Json(json!({ "data": [{ "id": "d1", "name": "recibo.pdf" }] })) }),
        )
        .route(
            "/settlements",
            get(|| async {
                Json(json!({ "data": [
                    { "id": PAYROLL_SETTLEMENT, "title_id": PAYROLL_TITLE, "amount": 3000 },
                    { "id": OPEN_SETTLEMENT, "title_id": OPEN_TITLE, "amount": 100 },
                ], "meta": { "page": 1, "per_page": 20, "total": 2 } }))
            }),
        )
        .route(
            "/settlements/{id}",
            get(|Path(id): Path<String>| async move {
                let title = if id == PAYROLL_SETTLEMENT {
                    PAYROLL_TITLE
                } else {
                    SALARY_TITLE
                };
                Json(json!({ "data": { "id": id, "title_id": title, "amount": 100 } }))
            }),
        )
        .route(
            "/settlements/{id}/documents",
            get(|| async { Json(json!({ "data": [{ "id": "d2", "name": "comprovante.pdf" }] })) }),
        )
        .route(
            "/transactions",
            get(|| async {
                Json(json!({ "data": [
                    { "id": "t1", "origin": "settlement", "origin_id": PAYROLL_SETTLEMENT, "title_id": null, "amount": 3000 },
                    { "id": PAYROLL_ENTRY, "origin": "manual", "origin_id": null, "title_id": null, "planting_id": PLANTING, "amount": 3000 },
                    { "id": "t2", "origin": "manual", "origin_id": null, "title_id": null, "amount": 50 },
                    { "id": PAYROLL_TRANSACTION, "origin": "manual", "origin_id": null, "title_id": null, "amount": 70 },
                ], "meta": { "page": 1, "per_page": 20, "total": 3 } }))
            }),
        )
        .route(
            "/transactions/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": { "id": id, "origin": "settlement", "title_id": SALARY_TITLE, "amount": 100 } }))
            }),
        )
        .route(
            "/change-records",
            get(|| async {
                Json(json!({ "data": [
                    { "id": "a1", "action": "finance.settlement.remove", "entity_id": PAYROLL_SETTLEMENT },
                    { "id": "a2", "action": "finance.title.update", "entity_id": "x", "before": { "title_id": PAYROLL_TITLE } },
                    { "id": "a3", "action": "finance.document.link", "entity_id": "y", "params": { "links": [{ "id": PAYROLL_TITLE }] } },
                    { "id": "a4", "action": "finance.title.update", "entity_id": OPEN_TITLE },
                ], "meta": { "page": 1, "per_page": 20, "total": 4 } }))
            }),
        )
        .route(
            "/change-records/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": { "id": id, "action": "finance.title.update", "entity_id": PAYROLL_TITLE } }))
            }),
        )
        .route(
            "/plantings/{id}/costs",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": {
                    "planting": { "id": id, "name": "Talhão A" },
                    "applications": [],
                    "expenses": [
                        { "id": PAYROLL_TITLE, "description": "Salário tratorista", "category_name": "Salários", "amount": 300_000 },
                        { "id": OPEN_TITLE, "description": "Diesel", "category_name": "Combustível", "amount": 50_000 },
                    ],
                    "applications_total": 0, "expenses_total": 350_000,
                } }))
            }),
        )
        .route(
            "/invoices/{id}",
            get(|Path(id): Path<String>| async move {
                let title = if id == PAYROLL_INVOICE { PAYROLL_TITLE } else { OPEN_TITLE };
                Json(json!({ "data": {
                    "id": id, "number": 12, "status": "authorized",
                    "title": { "id": title, "status": "open" },
                } }))
            }),
        )
        .fallback_service(fake_api(resource))
}

async fn read(server: &super::Server, token: &str, arguments: Value) -> (bool, Value) {
    let (error, text) = server.call_as(token, "read", arguments).await;
    (
        error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn ids(answer: &Value) -> Vec<String> {
    answer["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn finance_lists_drop_payroll_titles_settlements_and_their_transactions_in_every_scope() {
    let server = server_with(|resource| finance(resource, true)).await;
    for token in SCOPES {
        for (operation_id, kept) in [
            ("finance_title_list", OPEN_TITLE),
            ("finance_settlement_list", OPEN_SETTLEMENT),
            ("finance_transaction_list", "t2"),
        ] {
            let (error, answer) =
                read(&server, token, json!({ "operation_id": operation_id })).await;
            assert!(!error, "{operation_id} {answer}");
            assert_eq!(ids(&answer), vec![kept], "{token} {operation_id}");
        }
    }
}

#[tokio::test]
async fn a_plantio_s_transactions_leave_out_its_manual_payroll_entry_in_every_scope() {
    let server = server_with(|resource| finance(resource, true)).await;
    for token in SCOPES {
        let (error, answer) = read(
            &server,
            token,
            json!({ "operation_id": "finance_transaction_list", "query": { "planting_id": PLANTING } }),
        )
        .await;
        assert!(!error, "{answer}");
        assert_eq!(ids(&answer), vec!["t2"], "{token}");
    }
}

#[tokio::test]
async fn the_title_list_drops_its_totals_when_the_company_has_payroll_titles() {
    let server = server_with(|resource| finance(resource, true)).await;
    let (_, answer) = read(
        &server,
        FULL,
        json!({ "operation_id": "finance_title_list" }),
    )
    .await;
    assert!(answer["meta"].get("totals").is_none(), "{answer}");
    assert_eq!(answer["meta"]["total"], 2);

    let server = server_with(|resource| finance(resource, false)).await;
    let (_, answer) = read(
        &server,
        FULL,
        json!({ "operation_id": "finance_title_list" }),
    )
    .await;
    assert_eq!(answer["meta"]["totals"]["open_amount"], 3100, "{answer}");
}

#[tokio::test]
async fn audit_drops_and_refuses_records_of_payroll_titles_and_settlements() {
    let server = server_with(|resource| finance(resource, true)).await;
    let (error, answer) = read(
        &server,
        FULL,
        json!({ "operation_id": "audit_change_record_list" }),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(ids(&answer), vec!["a4"]);

    let (error, answer) = read(
        &server,
        FULL,
        json!({ "operation_id": "audit_change_record_get", "path": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000e9" } }),
    )
    .await;
    assert!(error, "{answer}");
    assert_eq!(answer, Value::String(UNAVAILABLE.to_owned()));
}

#[tokio::test]
async fn single_reads_tied_to_an_employee_pay_title_are_refused_in_every_scope() {
    let server = server_with(|resource| finance(resource, false)).await;
    for token in SCOPES {
        for arguments in [
            json!({ "operation_id": "finance_title_documents", "path": { "id": SALARY_TITLE } }),
            json!({ "operation_id": "finance_settlement_documents", "path": { "id": OPEN_SETTLEMENT } }),
            json!({ "operation_id": "finance_settlement_list", "query": { "title_id": SALARY_TITLE } }),
            json!({ "operation_id": "finance_transaction_get", "path": { "id": OPEN_SETTLEMENT } }),
        ] {
            let (error, answer) = read(&server, token, arguments.clone()).await;
            assert!(error, "{token} {arguments} {answer}");
            assert_eq!(answer, Value::String(UNAVAILABLE.to_owned()), "{arguments}");
        }
        let (error, answer) = read(
            &server,
            token,
            json!({ "operation_id": "finance_title_documents", "path": { "id": OPEN_TITLE } }),
        )
        .await;
        assert!(!error, "{answer}");
    }
}

fn write_server(resource: String, ledger: Shared) -> Router {
    employees(true)
        .route(
            "/categories/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": { "id": id, "name": "Energia", "kind": "expense", "is_payroll": false, "version": 1 } }))
            }),
        )
        .route(
            "/transactions/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": {
                    "id": id, "origin": "manual", "direction": "out", "title_id": null,
                    "account_id": OPEN_TITLE, "account_name": "Caixa",
                    "category_id": null, "category_name": "Diesel",
                    "planting_id": null, "planting_name": null, "amount": 100,
                    "occurred_on": "2026-11-05", "description": "Pagamento", "version": 1,
                } }))
            }),
        )
        .route(
            "/drying/cost-items",
            get(|| async {
                Json(json!({ "data": { "items": [
                    { "category_id": ENERGY_CATEGORY, "category_name": "Energia", "share": 100 },
                ] } }))
            }),
        )
        .fallback_service(write_api(resource, ledger))
}

fn input_purchase(category: &str) -> Value {
    json!({ "operation_id": "finance_input_purchase_register", "body": {
        "supplier_id": OPEN_SETTLEMENT, "purchased_on": "2026-11-05", "category_id": category,
        "items": [{ "product_id": OPEN_TITLE, "quantity": 10, "cost": 100 }],
        "installments": [{ "due_on": "2026-11-05", "amount": 100 }],
    } })
}

fn transaction(category: &str) -> Value {
    json!({ "operation_id": "finance_transaction_register", "body": {
        "account_id": OPEN_SETTLEMENT, "direction": "out", "amount": 100,
        "occurred_on": "2026-11-05", "description": "Pagamento", "category_id": category,
    } })
}

fn transaction_correction(category: &str) -> Value {
    json!({
        "operation_id": "finance_transaction_update", "path_params": { "id": OPEN_SETTLEMENT },
        "body": { "version": 1, "category_id": category },
    })
}

fn drying_cost_items(categories: &[&str]) -> Value {
    let items: Vec<Value> = categories
        .iter()
        .map(|category| json!({ "category_id": category, "share": 80 }))
        .collect();
    json!({ "operation_id": "drying_cost_items_update", "body": { "items": items } })
}

#[tokio::test]
async fn a_full_scope_never_previews_a_write_that_touches_the_payroll() {
    let ledger = Shared::default();
    let shared = ledger.clone();
    let server = server_with(move |resource| write_server(resource, shared)).await;
    for item in [
        json!({ "operation_id": "finance_category_update", "path_params": { "id": ENERGY_CATEGORY }, "body": { "is_payroll": true } }),
        json!({ "operation_id": "finance_category_update", "path_params": { "id": PAYROLL_CATEGORY }, "body": { "is_payroll": false } }),
        json!({ "operation_id": "finance_title_register", "body": {
            "kind": "payable", "description": "INSS", "category_id": PAYROLL_CATEGORY,
            "installments": [{ "due_on": "2026-11-05", "amount": 100 }],
        } }),
        input_purchase(PAYROLL_CATEGORY),
        transaction(PAYROLL_CATEGORY),
        transaction_correction(PAYROLL_CATEGORY),
        drying_cost_items(&[ENERGY_CATEGORY, PAYROLL_CATEGORY]),
        json!({ "operation_id": "finance_title_update", "path_params": { "id": OPEN_TITLE }, "body": { "category_id": PAYROLL_CATEGORY } }),
        json!({ "operation_id": "finance_title_update", "path_params": { "id": PAYROLL_TITLE }, "body": { "description": "Outra" } }),
        json!({ "operation_id": "finance_settlement_remove", "path_params": { "id": PAYROLL_SETTLEMENT }, "body": { "reason": "Lançada em duplicidade." } }),
        json!({ "operation_id": "finance_settlement_register", "body": {
            "title_id": PAYROLL_TITLE, "installment_number": 1, "account_id": OPEN_SETTLEMENT,
            "amount": 100, "settled_on": "2026-11-05",
        } }),
    ] {
        let (error, text) = server
            .call_as(FULL, "preview_write", json!({ "items": [item.clone()] }))
            .await;
        assert!(error, "{item} {text}");
        assert!(text.contains(UNAVAILABLE), "{item} {text}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
    for item in [
        json!({ "operation_id": "finance_category_update", "path_params": { "id": ENERGY_CATEGORY }, "body": { "name": "Luz" } }),
        json!({ "operation_id": "finance_title_register", "body": {
            "kind": "payable", "description": "Luz", "category_id": ENERGY_CATEGORY,
            "installments": [{ "due_on": "2026-11-05", "amount": 100 }],
        } }),
        input_purchase(ENERGY_CATEGORY),
        transaction(ENERGY_CATEGORY),
        transaction_correction(ENERGY_CATEGORY),
        drying_cost_items(&[ENERGY_CATEGORY]),
    ] {
        let (_, text) = server
            .call_as(FULL, "preview_write", json!({ "items": [item.clone()] }))
            .await;
        assert!(!text.contains(UNAVAILABLE), "{item} {text}");
    }
}

#[tokio::test]
async fn a_manual_transaction_among_the_payroll_records_is_never_read_or_changed() {
    let server = server_with(|resource| write_server(resource, Shared::default())).await;
    for (id, refused) in [(PAYROLL_TRANSACTION, true), (OPEN_SETTLEMENT, false)] {
        for token in SCOPES {
            let (error, answer) = read(
                &server,
                token,
                json!({ "operation_id": "finance_transaction_get", "path": { "id": id } }),
            )
            .await;
            assert_eq!(error, refused, "{token} {answer}");
            assert_eq!(answer == UNAVAILABLE, refused, "{token} {answer}");
        }
        for item in [
            json!({
                "operation_id": "finance_transaction_update", "path_params": { "id": id },
                "body": { "version": 1, "description": "Outra" },
            }),
            json!({
                "operation_id": "finance_transaction_remove", "path_params": { "id": id },
                "body": { "reason": "Lançado em duplicidade." },
            }),
        ] {
            let (_, text) = server
                .call_as(FULL, "preview_write", json!({ "items": [item.clone()] }))
                .await;
            assert_eq!(text.contains(UNAVAILABLE), refused, "{item} {text}");
        }
    }
}

#[tokio::test]
async fn a_planting_s_costs_lose_their_payroll_expenses_in_every_scope() {
    let server = server_with(|resource| finance(resource, true)).await;
    for token in SCOPES {
        let (error, answer) = read(
            &server,
            token,
            json!({ "operation_id": "farming_planting_costs", "path": { "id": PLANTING } }),
        )
        .await;
        assert!(!error, "{token} {answer}");
        let expenses: Vec<&str> = answer["data"]["expenses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|expense| expense["id"].as_str().unwrap())
            .collect();
        assert_eq!(expenses, vec![OPEN_TITLE], "{token}");
        assert!(
            !answer.to_string().contains("Salário tratorista"),
            "{answer}"
        );
    }
}

#[tokio::test]
async fn a_fiscal_invoice_whose_title_is_a_payroll_one_is_refused_in_every_scope() {
    let server = server_with(|resource| finance(resource, true)).await;
    for token in SCOPES {
        let (error, answer) = read(
            &server,
            token,
            json!({ "operation_id": "fiscal_invoice_get", "path": { "id": PAYROLL_INVOICE } }),
        )
        .await;
        assert!(error, "{token} {answer}");
        assert_eq!(answer, Value::String(UNAVAILABLE.to_owned()));

        let (error, answer) = read(
            &server,
            token,
            json!({ "operation_id": "fiscal_invoice_get", "path": { "id": OPEN_INVOICE } }),
        )
        .await;
        assert!(!error, "{token} {answer}");
        assert_eq!(answer["data"]["title"]["id"], OPEN_TITLE);
    }
}

#[tokio::test]
async fn a_shareholder_s_position_says_when_its_totals_are_left_out() {
    for payroll in [true, false] {
        let server = server_with(move |resource| {
            employees(payroll)
                .route(
                    "/shareholder-positions",
                    get(|| async {
                        Json(json!({ "data": [{ "partner_id": "p1", "net": 900 }] }))
                    }),
                )
                .route(
                    "/shareholder-positions/{title}",
                    get(|Path(title): Path<String>| async move {
                        Json(json!({ "data": {
                            "company_owes": { "total": 900, "open_payables": [{ "title_id": title }] },
                            "net": { "amount": 900, "grain_value_missing": false },
                        } }))
                    }),
                )
                .fallback_service(fake_api(resource))
        })
        .await;
        for (arguments, left_out) in [
            (
                json!({ "operation_id": "finance_shareholder_position_list" }),
                payroll,
            ),
            (
                json!({ "operation_id": "finance_shareholder_position_get", "path": { "partner_id": PAYROLL_TITLE } }),
                payroll,
            ),
            (
                json!({ "operation_id": "finance_shareholder_position_get", "path": { "partner_id": OPEN_TITLE } }),
                false,
            ),
        ] {
            let (error, answer) = read(&server, FULL, arguments).await;
            assert!(!error, "{answer}");
            let net = answer["data"].get("net").or(answer["data"][0].get("net"));
            assert_eq!(net.is_none(), left_out, "{answer}");
            assert_eq!(answer["note"].is_string(), left_out, "{answer}");
        }
    }
}

async fn with_payroll_records(count: u128) -> super::Server {
    let records: Vec<String> = (0..count)
        .map(|n| uuid::Uuid::from_u128(n).to_string())
        .collect();
    let body = json!({ "data": [], "payroll_record_ids": records, "payroll_category_ids": [] });
    server_with(move |resource| {
        super::fake_api_with(resource, get(move || async move { Json(body) }))
    })
    .await
}

#[tokio::test]
async fn a_long_payroll_never_turns_a_small_read_into_a_page_that_is_too_large() {
    let arguments = json!({ "operation_id": "party_partner_list" });
    let server = with_payroll_records(30_000).await;
    let (error, answer) = read(&server, FULL, arguments.clone()).await;
    assert!(!error, "{answer}");

    let server = with_payroll_records(220_000).await;
    let (error, answer) = read(&server, FULL, arguments).await;
    assert!(error, "{answer}");
    assert_eq!(answer, Value::String(crate::api::REFUSED.to_owned()));
}

#[tokio::test]
async fn a_company_s_employee_lists_are_read_one_at_a_time() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let running = Arc::new(AtomicUsize::new(0));
    let highest = Arc::new(AtomicUsize::new(0));
    let (now, most) = (Arc::clone(&running), Arc::clone(&highest));
    let list = get(move || {
        let (now, most) = (Arc::clone(&now), Arc::clone(&most));
        async move {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            now.fetch_sub(1, Ordering::SeqCst);
            Json(json!({ "data": [], "payroll_record_ids": [], "payroll_category_ids": [] }))
        }
    });
    let server = server_with(move |resource| super::fake_api_with(resource, list)).await;
    let arguments = json!({ "operation_id": "party_partner_list" });
    let call = || read(&server, FULL, arguments.clone());
    let (one, two, three, four, five) = tokio::join!(call(), call(), call(), call(), call());
    for (error, answer) in [one, two, three, four, five] {
        assert!(!error, "{answer}");
    }
    assert_eq!(highest.load(Ordering::SeqCst), 1);
}
