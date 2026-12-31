mod quote_files;

use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::Datelike;
use serde_json::{Value, json};
use shared_kernel::events::{CompanyPurged, EventEnvelope, PurchaseRequestExpenseChanged};
use shared_kernel::storage::{InMemoryFileStorage, InMemoryStagedUploads};
use shared_kernel::{Actor, Caller, CallerKind};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::expense_payment_directory::{ExpensePayment, ExpenseRef};
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::expense_payment_directory::FakeExpensePaymentDirectory;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::fakes::task_directory::FakeTaskDirectory;
use crate::application::usecases::today;
use crate::enterprise::value_objects::expense_link::ExpenseOrigin;
use crate::infra::database::testing::{migrate, outbox_types};
use crate::infra::events::subscribers;

mod retries;

struct Api {
    pool: PgPool,
    router: Router,
    company_id: Uuid,
    owner_id: Uuid,
    oil: Uuid,
    soybean: Uuid,
    members: Arc<FakeMemberDirectory>,
    tasks: Arc<FakeTaskDirectory>,
    expense_payments: Arc<FakeExpensePaymentDirectory>,
    storage: Arc<InMemoryFileStorage>,
    uploads: Arc<InMemoryStagedUploads>,
}

fn year() -> i32 {
    today().year()
}

fn number(sequence: i32) -> String {
    format!("{sequence:03}/{}", year())
}

async fn api(pool: &PgPool) -> Api {
    migrate(pool).await;
    let company_id = Uuid::now_v7();
    let owner_id = Uuid::now_v7();
    let (oil, soybean) = (Uuid::now_v7(), Uuid::now_v7());
    let products = Arc::new(
        FakeProductCatalog::default()
            .with(company_id, oil, "Óleo 15W40", "lubricant")
            .with(company_id, soybean, "Soja", "grain"),
    );
    let members = Arc::new(FakeMemberDirectory::default());
    members.named(owner_id, "Magno");
    let companies = Arc::new(FakeCompanyDirectory::default());
    companies.named(company_id, "Fazenda Boa Vista");
    let tasks = Arc::new(FakeTaskDirectory::default());
    let expense_payments = Arc::new(FakeExpensePaymentDirectory::default());
    let storage = Arc::new(InMemoryFileStorage::default());
    let uploads = Arc::new(InMemoryStagedUploads::default());
    Api {
        pool: pool.clone(),
        router: router(
            pool.clone(),
            products,
            members.clone(),
            companies,
            tasks.clone(),
            expense_payments.clone(),
            storage.clone(),
            uploads.clone(),
        ),
        company_id,
        owner_id,
        oil,
        soybean,
        members,
        tasks,
        expense_payments,
        storage,
        uploads,
    }
}

impl Api {
    fn owner(&self) -> Actor {
        Actor::user(None, self.owner_id, self.company_id, true, BTreeSet::new())
    }

    fn member(&self, user_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            user_id,
            self.company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    async fn as_actor(
        &self,
        actor: Actor,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let extensions = request.extensions_mut();
        extensions.insert(actor.caller().clone());
        extensions.insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn owner_call(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.as_actor(self.owner(), method, uri, body).await
    }

    async fn ok(&self, method: Method, uri: &str, body: Option<Value>) -> Value {
        let (status, body) = self.owner_call(method, uri, body).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn register(&self, item: &str) -> Value {
        let (status, body) = self
            .owner_call(
                Method::POST,
                "/purchase-requests",
                Some(json!({
                    "item": item,
                    "quantity": "10",
                    "unit": "bag",
                    "requested_by": "Zé (oficina)",
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }

    async fn quote(&self, id: &str, store: &str, product: i64, service: i64) -> Value {
        let (status, body) = self
            .owner_call(
                Method::POST,
                &format!("/purchase-requests/{id}/quotes"),
                Some(json!({
                    "store_name": store,
                    "product_unit_price": product,
                    "service_unit_price": service,
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }

    async fn quoted(&self) -> (String, [String; 3]) {
        let request = self.register("Cimento CP-II 50 kg").await;
        let id = request["id"].as_str().unwrap().to_string();
        self.quote(&id, "Loja A", 3_800, 500).await;
        self.quote(&id, "Loja B", 4_100, 0).await;
        let quoted = self.quote(&id, "Loja C", 3_650, 800).await;
        let quotes = quoted["quotes"].as_array().unwrap();
        let ids = [0, 1, 2].map(|index| quotes[index]["id"].as_str().unwrap().to_string());
        (id, ids)
    }

    async fn require_approval(&self) {
        self.ok(
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval_required": true })),
        )
        .await;
    }

    async fn deliver(&self, event_type: &str, envelope: &EventEnvelope) {
        for subscriber in subscribers(self.pool.clone(), self.storage.clone()) {
            if subscriber.event_type() == event_type {
                subscriber.handle(envelope).await.unwrap();
            }
        }
    }
}

fn error(body: &Value) -> (&str, Option<&str>) {
    (
        body["error"]["code"].as_str().unwrap(),
        body["error"]["field"].as_str(),
    )
}

#[sqlx::test(migrations = false)]
async fn registers_requests_with_the_companys_numbers(pool: PgPool) {
    let api = api(&pool).await;

    let first = api.register("Prego 17x21").await;
    let second = api.register("Cimento CP-II 50 kg").await;

    assert_eq!(first["number"], number(1));
    assert_eq!(second["number"], number(2));
    assert_eq!(second["status"], "waiting");
    assert_eq!(second["quantity"], "10");
    assert_eq!(second["unit"], "bag");
    assert_eq!(second["requested_on"], today().to_string());
    assert_eq!(second["quotes"], json!([]));
    assert_eq!(second["lowest_total"], Value::Null);
    assert_eq!(second["version"], 0);
    assert_eq!(
        outbox_types(&pool).await,
        ["ActionPerformed", "ActionPerformed"]
    );
}

#[sqlx::test(migrations = false)]
async fn invalid_requests_answer_the_field(pool: PgPool) {
    let api = api(&pool).await;
    let base = json!({
        "item": "Cimento",
        "quantity": "10",
        "unit": "bag",
        "requested_by": "Zé",
    });

    for (change, field) in [
        (json!({ "item": null }), "item"),
        (json!({ "quantity": "0" }), "quantity"),
        (json!({ "quantity": "2.5555" }), "quantity"),
        (json!({ "requested_by": "" }), "requested_by"),
        (json!({ "unit": "dozen" }), "unit"),
        (
            json!({ "requested_on": (today() + chrono::Duration::days(1)).to_string() }),
            "requested_on",
        ),
    ] {
        let mut body = base.clone();
        for (key, value) in change.as_object().unwrap() {
            body[key] = value.clone();
        }

        let (status, answer) = api
            .owner_call(Method::POST, "/purchase-requests", Some(body))
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(error(&answer), ("invalid", Some(field)));
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_names_a_stock_product_but_never_grain(pool: PgPool) {
    let api = api(&pool).await;

    let (status, oil) = api
        .owner_call(
            Method::POST,
            "/purchase-requests",
            Some(json!({
                "item": "Óleo 15W40",
                "product_id": api.oil,
                "quantity": "2",
                "unit": "gallon",
                "requested_by": "Zé",
            })),
        )
        .await;
    let (grain_status, grain) = api
        .owner_call(
            Method::POST,
            "/purchase-requests",
            Some(json!({
                "item": "Soja",
                "product_id": api.soybean,
                "quantity": "2",
                "unit": "bag",
                "requested_by": "Zé",
            })),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(oil["data"]["product_name"], "Óleo 15W40");
    assert_eq!(grain_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&grain), ("product_is_grain", None));
    assert_eq!(
        grain["error"]["message"],
        "Um pedido de compra não leva grão: a compra de grão do produtor é registrada em Compras."
    );
}

#[sqlx::test(migrations = false)]
async fn quotes_show_their_totals_and_the_lowest(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Cimento CP-II 50 kg").await;
    let id = request["id"].as_str().unwrap();

    let first = api.quote(id, "Casa do Construtor", 3_800, 500).await;
    api.quote(id, "Loja B", 4_100, 0).await;
    let quoted = api.quote(id, "Loja C", 3_650, 800).await;

    assert_eq!(first["status"], "quoting");
    assert_eq!(first["quotes"][0]["total"], 43_000);
    let lowest: Vec<bool> = quoted["quotes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|quote| quote["lowest"].as_bool().unwrap())
        .collect();
    assert_eq!(lowest, [false, true, false]);
    assert_eq!(quoted["lowest_total"], 41_000);

    let changed = api
        .ok(
            Method::PATCH,
            &format!("/purchase-requests/{id}"),
            Some(json!({ "quantity": "2.5" })),
        )
        .await;
    assert_eq!(changed["quantity"], "2.5");
    assert_eq!(changed["quotes"][1]["total"], 10_250);
}

#[sqlx::test(migrations = false)]
async fn an_invalid_quote_answers_the_field(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Cimento").await;
    let uri = format!(
        "/purchase-requests/{}/quotes",
        request["id"].as_str().unwrap()
    );

    for (body, field) in [
        (
            json!({ "product_unit_price": 100, "service_unit_price": 0 }),
            "store_name",
        ),
        (
            json!({ "store_name": "Loja", "product_unit_price": -1, "service_unit_price": 0 }),
            "product_unit_price",
        ),
        (
            json!({ "store_name": "Loja", "product_unit_price": 0, "service_unit_price": 0 }),
            "product_unit_price",
        ),
    ] {
        let (status, answer) = api.owner_call(Method::POST, &uri, Some(body)).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error(&answer), ("invalid", Some(field)));
    }
}

#[sqlx::test(migrations = false)]
async fn without_approval_the_buyer_marks_the_purchase(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [_, b, c]) = api.quoted().await;
    let buy = format!("/purchase-requests/{id}/buy");

    let (status, no_reason) = api
        .owner_call(
            Method::POST,
            &buy,
            Some(json!({ "quote_id": c, "bought_by": "Marcelino" })),
        )
        .await;
    let (choose_status, choose) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/choose"),
            Some(json!({ "quote_id": b })),
        )
        .await;
    let bought = api
        .ok(
            Method::POST,
            &buy,
            Some(json!({
                "quote_id": b,
                "bought_on": today().to_string(),
                "bought_by": "Marcelino",
            })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&no_reason), ("invalid", Some("reason")));
    assert_eq!(choose_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&choose), ("approval_not_required", None));
    assert_eq!(bought["status"], "bought");
    assert_eq!(bought["choice"]["store_name"], "Loja B");
    assert_eq!(bought["choice"]["amount"], 41_000);
    assert_eq!(bought["choice"]["lowest"], true);
    assert_eq!(bought["choice"]["chosen_by_name"], "Magno");
    assert_eq!(bought["bought"]["bought_by"], "Marcelino");
    assert_eq!(bought["pending_expense"], true);
}

#[sqlx::test(migrations = false)]
async fn a_dearer_store_is_bought_with_a_reason(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [_, _, c]) = api.quoted().await;

    let bought = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({
                "quote_id": c,
                "reason": "Entrega no mesmo dia",
                "bought_by": "Marcelino",
            })),
        )
        .await;

    assert_eq!(bought["choice"]["reason"], "Entrega no mesmo dia");
    assert_eq!(bought["choice"]["lowest"], false);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_without_quotes_takes_the_store_and_value(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Areia").await;
    let buy = format!("/purchase-requests/{}/buy", request["id"].as_str().unwrap());

    let (_, no_store) = api
        .owner_call(
            Method::POST,
            &buy,
            Some(json!({ "amount": 38_000, "bought_by": "Marcelino" })),
        )
        .await;
    let (_, no_amount) = api
        .owner_call(
            Method::POST,
            &buy,
            Some(json!({ "store_name": "Agropecuária São José", "bought_by": "Marcelino" })),
        )
        .await;
    let bought = api
        .ok(
            Method::POST,
            &buy,
            Some(json!({
                "store_name": "Agropecuária São José",
                "amount": 38_000,
                "bought_by": "Marcelino",
            })),
        )
        .await;

    assert_eq!(error(&no_store), ("invalid", Some("store_name")));
    assert_eq!(error(&no_amount), ("invalid", Some("amount")));
    assert_eq!(bought["status"], "bought");
    assert_eq!(bought["choice"]["quote_id"], Value::Null);
    assert_eq!(bought["choice"]["lowest"], Value::Null);
    assert_eq!(bought["choice"]["store_name"], "Agropecuária São José");
    assert_eq!(bought["lowest_total"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_amount_takes_up_to_one_hundred_billion_reais(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Trator").await;
    let buy = format!("/purchase-requests/{}/buy", request["id"].as_str().unwrap());
    let cap: i64 = 10_000_000_000_000;
    let body = |amount: i64| json!({ "store_name": "Concessionária", "amount": amount, "bought_by": "Marcelino" });

    let (status, above) = api
        .owner_call(Method::POST, &buy, Some(body(cap + 1)))
        .await;
    let bought = api.ok(Method::POST, &buy, Some(body(cap))).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&above), ("invalid", Some("amount")));
    assert_eq!(
        above["error"]["message"],
        "Informe um valor de até R$ 100.000.000.000,00."
    );
    assert_eq!(bought["choice"]["amount"], cap);
}

#[sqlx::test(migrations = false)]
async fn with_quotes_a_store_not_quoted_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let (id, _) = api.quoted().await;

    let (status, body) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({ "store_name": "Loja Z", "amount": 30_000, "bought_by": "Marcelino" })),
        )
        .await;
    let (unknown_status, _) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({ "quote_id": Uuid::now_v7(), "bought_by": "Marcelino" })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body), ("invalid", Some("quote_id")));
    assert_eq!(
        body["error"]["message"],
        "Escolha uma das cotações do pedido."
    );
    assert_eq!(unknown_status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn only_the_owner_changes_the_approval_setting(pool: PgPool) {
    let api = api(&pool).await;

    let default = api.ok(Method::GET, "/procurement/settings", None).await;
    let (status, _) = api
        .as_actor(
            api.member(Uuid::now_v7(), &["purchase_approval:create"]),
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval_required": true })),
        )
        .await;
    let (unknown, _) = api
        .owner_call(
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval": true })),
        )
        .await;
    let changed = api
        .ok(
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval_required": true })),
        )
        .await;
    let (read_status, read) = api
        .as_actor(
            api.member(Uuid::now_v7(), &[]),
            Method::GET,
            "/procurement/settings",
            None,
        )
        .await;

    assert_eq!(
        default,
        json!({ "approval_required": false, "approval_from": null })
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(unknown, StatusCode::BAD_REQUEST);
    assert_eq!(
        changed,
        json!({ "approval_required": true, "approval_from": null })
    );
    assert_eq!(read_status, StatusCode::OK);
    assert_eq!(read["data"]["approval_required"], true);
}

#[sqlx::test(migrations = false)]
async fn only_purchases_from_the_amount_on_need_approval(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let set = api
        .ok(
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval_from": 43_000 })),
        )
        .await;
    let (invalid, refused) = api
        .owner_call(
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval_from": 0 })),
        )
        .await;
    let (id, [a, b, _]) = api.quoted().await;
    let buy = format!("/purchase-requests/{id}/buy");

    let (at_status, at) = api
        .owner_call(
            Method::POST,
            &buy,
            Some(json!({ "quote_id": a, "reason": "Entrega", "bought_by": "Marcelino" })),
        )
        .await;
    let below = api
        .ok(
            Method::POST,
            &buy,
            Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
        )
        .await;
    let cleared = api
        .ok(
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval_from": null })),
        )
        .await;

    assert_eq!(
        set,
        json!({ "approval_required": true, "approval_from": 43_000 })
    );
    assert_eq!(invalid, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&refused), ("invalid", Some("approval_from")));
    assert_eq!(at_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&at), ("approval_required", None));
    assert_eq!(below["status"], "bought");
    assert_eq!(
        cleared,
        json!({ "approval_required": true, "approval_from": null })
    );
}

#[sqlx::test(migrations = false)]
async fn with_approval_the_choice_waits_for_the_approver(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let (id, [_, b, c]) = api.quoted().await;
    let ana = Uuid::now_v7();
    let approver = Uuid::now_v7();
    api.members.named(ana, "Ana");
    api.members.named(approver, "Marcelino");
    api.members.approver(api.company_id, api.owner_id);
    api.members.approver(api.company_id, approver);
    let buyer = api.member(ana, &["quote:update", "quote:read"]);

    let (_, chosen) = api
        .as_actor(
            buyer.clone(),
            Method::POST,
            &format!("/purchase-requests/{id}/choose"),
            Some(json!({ "quote_id": c, "reason": "Entrega no mesmo dia" })),
        )
        .await;
    let (_, waiting) = api
        .as_actor(
            buyer.clone(),
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({ "quote_id": c, "bought_by": "Ana" })),
        )
        .await;
    let (_, approved) = api
        .as_actor(
            api.member(approver, &["purchase_approval:create", "quote:read"]),
            Method::POST,
            &format!("/purchase-requests/{id}/approve"),
            None,
        )
        .await;
    let (_, other_store) = api
        .as_actor(
            buyer.clone(),
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({ "quote_id": b, "bought_by": "Ana" })),
        )
        .await;
    let (_, bought) = api
        .as_actor(
            buyer,
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({ "bought_by": "Ana" })),
        )
        .await;

    assert_eq!(chosen["data"]["status"], "awaiting_approval");
    assert_eq!(chosen["data"]["choice"]["chosen_by_name"], "Ana");
    assert_eq!(
        error(&waiting),
        ("purchase_request_awaiting_approval", None)
    );
    assert_eq!(approved["data"]["status"], "approved");
    assert_eq!(approved["data"]["approval"]["decision"], "approved");
    assert_eq!(approved["data"]["approval"]["decided_by_name"], "Marcelino");
    assert_eq!(error(&other_store), ("choice_not_approved", None));
    assert_eq!(bought["data"]["status"], "bought");
    assert_eq!(bought["data"]["choice"]["store_name"], "Loja C");
    let types = outbox_types(&pool).await;
    assert!(types.contains(&"PurchaseApprovalRequested".to_string()));
    assert!(types.contains(&"PurchaseApprovalDecided".to_string()));
}

#[sqlx::test(migrations = false)]
async fn buying_from_quoting_while_approval_is_required_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let (id, [_, b, _]) = api.quoted().await;

    let (status, body) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body), ("approval_required", None));
}

#[sqlx::test(migrations = false)]
async fn a_rejected_choice_keeps_the_decision_until_a_new_choice(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let (id, [a, b, c]) = api.quoted().await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/choose"),
        Some(json!({ "quote_id": c, "reason": "Entrega no mesmo dia" })),
    )
    .await;

    let rejected = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/reject"),
            Some(json!({ "note": "Compre na Loja B" })),
        )
        .await;
    let fixed = api
        .ok(
            Method::PATCH,
            &format!("/purchase-requests/{id}/quotes/{a}"),
            Some(json!({ "product_unit_price": 3_900 })),
        )
        .await;
    let chosen_again = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/choose"),
            Some(json!({ "quote_id": b })),
        )
        .await;

    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["choice"], Value::Null);
    assert_eq!(rejected["approval"]["decision"], "rejected");
    assert_eq!(rejected["approval"]["store_name"], "Loja C");
    assert_eq!(rejected["approval"]["amount"], 44_500);
    assert_eq!(rejected["approval"]["note"], "Compre na Loja B");
    assert_eq!(rejected["approval"]["decided_by_name"], "Magno");
    assert_eq!(fixed["quotes"][0]["product_unit_price"], 3_900);
    assert_eq!(chosen_again["status"], "awaiting_approval");
    assert_eq!(chosen_again["approval"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn turning_approval_off_keeps_a_request_awaiting_it(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let request = api.register("Areia").await;
    let id = request["id"].as_str().unwrap();
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/choose"),
        Some(json!({ "store_name": "Agropecuária São José", "amount": 38_000 })),
    )
    .await;

    api.ok(
        Method::PATCH,
        "/procurement/settings",
        Some(json!({ "approval_required": false })),
    )
    .await;
    let still = api
        .ok(Method::GET, &format!("/purchase-requests/{id}"), None)
        .await;
    let undone = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/undo-choice"),
            None,
        )
        .await;
    let bought = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({
                "store_name": "Agropecuária São José",
                "amount": 38_000,
                "bought_by": "Marcelino",
            })),
        )
        .await;

    assert_eq!(still["status"], "awaiting_approval");
    assert_eq!(undone["status"], "waiting");
    assert_eq!(bought["status"], "bought");
}

#[sqlx::test(migrations = false)]
async fn a_chosen_request_refuses_changes_until_the_choice_is_undone(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let (id, [a, b, _]) = api.quoted().await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/choose"),
        Some(json!({ "quote_id": b })),
    )
    .await;

    let (_, quantity) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{id}"),
            Some(json!({ "quantity": "12" })),
        )
        .await;
    let (_, quote) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{id}/quotes/{a}"),
            Some(json!({ "product_unit_price": 1 })),
        )
        .await;
    let undone = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/undo-choice"),
            Some(json!({})),
        )
        .await;

    assert_eq!(error(&quantity), ("purchase_request_choice_made", None));
    assert_eq!(error(&quote), ("purchase_request_choice_made", None));
    assert_eq!(undone["status"], "quoting");
}

#[sqlx::test(migrations = false)]
async fn undoing_a_purchase_and_fixing_a_bought_request(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [a, b, _]) = api.quoted().await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/buy"),
        Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
    )
    .await;

    let (_, quote) = api
        .owner_call(
            Method::DELETE,
            &format!("/purchase-requests/{id}/quotes/{a}"),
            None,
        )
        .await;
    let fixed = api
        .ok(
            Method::PATCH,
            &format!("/purchase-requests/{id}"),
            Some(json!({
                "requested_by": "Zé",
                "notes": "Urgente",
                "bought_by": "Magno",
            })),
        )
        .await;
    let undone = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/undo-buy"),
            None,
        )
        .await;
    let (_, not_bought) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/undo-buy"),
            None,
        )
        .await;

    assert_eq!(error(&quote), ("purchase_request_bought", None));
    assert_eq!(fixed["requested_by"], "Zé");
    assert_eq!(fixed["notes"], "Urgente");
    assert_eq!(fixed["bought"]["bought_by"], "Magno");
    assert_eq!(undone["status"], "quoting");
    assert_eq!(undone["choice"], Value::Null);
    assert_eq!(undone["bought"], Value::Null);
    assert_eq!(error(&not_bought), ("purchase_request_not_bought", None));
}

#[sqlx::test(migrations = false)]
async fn a_stale_version_is_a_conflict(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Areia").await;
    let id = request["id"].as_str().unwrap();
    api.ok(
        Method::PATCH,
        &format!("/purchase-requests/{id}"),
        Some(json!({ "notes": "x", "version": 0 })),
    )
    .await;

    let (status, body) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{id}"),
            Some(json!({ "notes": "y", "version": 0 })),
        )
        .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body), ("conflict", None));
}

#[sqlx::test(migrations = false)]
async fn removing_the_only_quote_brings_the_request_back_to_waiting(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Areia").await;
    let id = request["id"].as_str().unwrap();
    let quoted = api.quote(id, "Loja A", 100, 0).await;
    let quote_id = quoted["quotes"][0]["id"].as_str().unwrap();

    let removed = api
        .ok(
            Method::DELETE,
            &format!("/purchase-requests/{id}/quotes/{quote_id}?version=1"),
            None,
        )
        .await;

    assert_eq!(removed["status"], "waiting");
    assert_eq!(removed["quotes"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_canceled_request_keeps_its_quotes_and_takes_no_change(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [a, _, _]) = api.quoted().await;
    let canceler = api.member(Uuid::now_v7(), &["purchase_request:delete"]);

    let (_, no_reason) = api
        .as_actor(
            canceler.clone(),
            Method::POST,
            &format!("/purchase-requests/{id}/cancel"),
            Some(json!({})),
        )
        .await;
    let (status, canceled) = api
        .as_actor(
            canceler,
            Method::POST,
            &format!("/purchase-requests/{id}/cancel"),
            Some(json!({ "reason": "Não precisa mais" })),
        )
        .await;
    let (_, change) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{id}/quotes/{a}"),
            Some(json!({ "product_unit_price": 1 })),
        )
        .await;
    let (delete_status, _) = api
        .owner_call(Method::DELETE, &format!("/purchase-requests/{id}"), None)
        .await;
    let stored = api
        .ok(Method::GET, &format!("/purchase-requests/{id}"), None)
        .await;

    assert_eq!(error(&no_reason), ("invalid", Some("reason")));
    assert_eq!(
        no_reason["error"]["message"],
        "Informe o motivo do cancelamento."
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(canceled["data"]["status"], "canceled");
    assert_eq!(error(&change), ("purchase_request_canceled", None));
    assert_eq!(delete_status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(stored["quotes"].as_array().unwrap().len(), 3);
    assert_eq!(stored["cancellation"]["reason"], "Não precisa mais");
}

#[sqlx::test(migrations = false)]
async fn a_bought_request_is_not_canceled(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [_, b, _]) = api.quoted().await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/buy"),
        Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
    )
    .await;

    let (_, body) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/cancel"),
            Some(json!({ "reason": "x" })),
        )
        .await;

    assert_eq!(error(&body), ("purchase_request_bought", None));
}

#[sqlx::test(migrations = false)]
async fn the_list_is_ordered_by_number_and_filtered(pool: PgPool) {
    let api = api(&pool).await;
    api.register("Prego 17x21").await;
    let (_, [_, b, _]) = api.quoted().await;
    let oil = api.register("Óleo para motor").await;
    let quoted_id = {
        let list = api
            .ok(Method::GET, "/purchase-requests?status=quoting", None)
            .await;
        list[0]["id"].as_str().unwrap().to_string()
    };
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{quoted_id}/buy"),
        Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
    )
    .await;

    let all = api.ok(Method::GET, "/purchase-requests", None).await;
    let several = api
        .ok(
            Method::GET,
            "/purchase-requests?status=waiting,bought",
            None,
        )
        .await;
    let pending = api
        .ok(Method::GET, "/purchase-requests?pending_expense=true", None)
        .await;
    let by_item = api
        .ok(Method::GET, "/purchase-requests?search=OLEO", None)
        .await;
    let by_number = api
        .ok(
            Method::GET,
            &format!("/purchase-requests?search=1/{}", year()),
            None,
        )
        .await;
    let asked = api
        .ok(
            Method::GET,
            "/purchase-requests?requested_by=Z%C3%A9%20(oficina)",
            None,
        )
        .await;
    let period = api
        .ok(
            Method::GET,
            &format!("/purchase-requests?from={0}&to={0}", today()),
            None,
        )
        .await;

    let numbers = |list: &Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|item| item["number"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(numbers(&all), [number(3), number(2), number(1)]);
    assert_eq!(all[1]["quotes_count"], 3);
    assert!(all[1].get("quotes").is_none());
    assert_eq!(numbers(&several).len(), 3);
    assert_eq!(numbers(&pending), [number(2)]);
    assert_eq!(numbers(&by_item), [number(3)]);
    assert_eq!(by_item[0]["id"], oil["id"]);
    assert_eq!(numbers(&by_number), [number(1)]);
    assert_eq!(numbers(&asked).len(), 3);
    assert_eq!(numbers(&period).len(), 3);
}

#[sqlx::test(migrations = false)]
async fn the_list_is_paginated(pool: PgPool) {
    let api = api(&pool).await;
    for _ in 0..3 {
        api.register("Prego").await;
    }

    let (status, body) = api
        .owner_call(Method::GET, "/purchase-requests?page=2&per_page=2", None)
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
    assert_eq!(body["data"][0]["number"], number(1));
    assert_eq!(
        body["meta"],
        json!({ "page": 2, "per_page": 2, "total": 3 })
    );
}

#[sqlx::test(migrations = false)]
async fn suggests_the_stores_and_the_people_typed_before(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Cimento").await;
    let id = request["id"].as_str().unwrap();
    api.quote(id, "Casa do Construtor", 3_800, 0).await;
    let other = api.register("Areia").await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{}/buy", other["id"].as_str().unwrap()),
        Some(json!({
            "store_name": "Agropecuária São José",
            "amount": 38_000,
            "bought_by": "José Marques",
        })),
    )
    .await;

    let stores = api
        .ok(
            Method::GET,
            "/purchase-requests/store-names?search=constru",
            None,
        )
        .await;
    let typed = api
        .ok(
            Method::GET,
            "/purchase-requests/store-names?search=agropecuaria",
            None,
        )
        .await;
    let people = api
        .ok(
            Method::GET,
            "/purchase-requests/person-names?search=JOSE",
            None,
        )
        .await;
    let everyone = api
        .ok(Method::GET, "/purchase-requests/person-names", None)
        .await;

    assert_eq!(stores, json!(["Casa do Construtor"]));
    assert_eq!(typed, json!(["Agropecuária São José"]));
    assert_eq!(people, json!(["José Marques"]));
    assert_eq!(everyone, json!(["José Marques", "Zé (oficina)"]));
}

#[sqlx::test(migrations = false)]
async fn a_member_without_quote_read_sees_no_prices(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [_, b, _]) = api.quoted().await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/mark"),
        Some(json!({ "quote_id": b })),
    )
    .await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/buy"),
        Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
    )
    .await;
    let asker = api.member(
        Uuid::now_v7(),
        &["purchase_request:create", "purchase_request:read"],
    );

    let (created, registered) = api
        .as_actor(
            asker.clone(),
            Method::POST,
            "/purchase-requests",
            Some(json!({
                "item": "Luva",
                "quantity": "2",
                "unit": "pair",
                "requested_by": "Zé",
            })),
        )
        .await;
    let (_, shown) = api
        .as_actor(
            asker.clone(),
            Method::GET,
            &format!("/purchase-requests/{id}"),
            None,
        )
        .await;
    let (_, list) = api
        .as_actor(asker.clone(), Method::GET, "/purchase-requests", None)
        .await;
    let (quote_status, _) = api
        .as_actor(
            asker.clone(),
            Method::POST,
            &format!("/purchase-requests/{id}/quotes"),
            Some(
                json!({ "store_name": "Loja D", "product_unit_price": 1, "service_unit_price": 0 }),
            ),
        )
        .await;
    let (buy_status, _) = api
        .as_actor(
            asker.clone(),
            Method::POST,
            &format!("/purchase-requests/{id}/undo-buy"),
            None,
        )
        .await;
    let (stores_status, _) = api
        .as_actor(asker, Method::GET, "/purchase-requests/store-names", None)
        .await;

    assert_eq!(created, StatusCode::CREATED);
    assert_eq!(registered["data"]["quotes"], Value::Null);
    let data = &shown["data"];
    for field in [
        "quotes",
        "lowest_total",
        "mark",
        "choice",
        "approval",
        "expense",
    ] {
        assert_eq!(data[field], Value::Null, "{field}");
    }
    assert_eq!(list["data"][1]["mark"], Value::Null);
    assert_eq!(data["status"], "bought");
    assert_eq!(data["bought"]["bought_by"], "Marcelino");
    assert_eq!(list["data"][1]["quotes_count"], Value::Null);
    assert_eq!(quote_status, StatusCode::FORBIDDEN);
    assert_eq!(buy_status, StatusCode::FORBIDDEN);
    assert_eq!(stores_status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn only_a_logged_member_with_the_permission_decides(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let (id, [_, b, _]) = api.quoted().await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/choose"),
        Some(json!({ "quote_id": b })),
    )
    .await;
    let key = Actor::integration(
        None,
        Uuid::now_v7(),
        api.company_id,
        BTreeSet::from(["purchase_approval:create".to_string()]),
    );

    let (without, _) = api
        .as_actor(
            api.member(Uuid::now_v7(), &["quote:update"]),
            Method::POST,
            &format!("/purchase-requests/{id}/approve"),
            None,
        )
        .await;
    let (integration, _) = api
        .as_actor(
            key,
            Method::POST,
            &format!("/purchase-requests/{id}/reject"),
            None,
        )
        .await;

    assert_eq!(without, StatusCode::FORBIDDEN);
    assert_eq!(integration, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn an_unknown_field_in_a_patch_is_a_bad_request(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Areia").await;

    let (status, body) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{}", request["id"].as_str().unwrap()),
            Some(json!({ "status": "bought" })),
        )
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error(&body), ("bad_request", None));
}

#[sqlx::test(migrations = false)]
async fn a_request_of_another_company_is_not_found(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Areia").await;
    let stranger = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());

    let (status, _) = api
        .as_actor(
            stranger.clone(),
            Method::GET,
            &format!("/purchase-requests/{}", request["id"].as_str().unwrap()),
            None,
        )
        .await;
    let (_, list) = api
        .as_actor(stranger, Method::GET, "/purchase-requests", None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(list["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn the_expense_from_finance_shows_on_the_request(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [_, b, _]) = api.quoted().await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/buy"),
        Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
    )
    .await;
    let count = async || {
        api.as_actor(
            api.member(Uuid::now_v7(), &["purchase_request:read", "title:create"]),
            Method::GET,
            "/purchase-requests?pending_expense=true&per_page=1",
            None,
        )
        .await
        .1
    };
    let waiting = count().await;
    let title = Uuid::now_v7();
    let recorded = EventEnvelope::new(
        &Caller::system(None),
        &PurchaseRequestExpenseChanged {
            company_id: api.company_id,
            purchase_request_id: id.parse().unwrap(),
            origin: "title".to_string(),
            origin_id: title,
            amount: 40_000,
            recorded: true,
        },
    );

    api.deliver("PurchaseRequestExpenseChanged", &recorded)
        .await;
    api.deliver("PurchaseRequestExpenseChanged", &recorded)
        .await;
    let shown = api
        .ok(Method::GET, &format!("/purchase-requests/{id}"), None)
        .await;
    let (_, undo) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/undo-buy"),
            None,
        )
        .await;
    let pending = api
        .ok(Method::GET, "/purchase-requests?pending_expense=true", None)
        .await;
    let left = count().await;

    assert_eq!(waiting["meta"]["total"], 1);
    assert_eq!(left["meta"]["total"], 0);
    assert_eq!(
        shown["expense"],
        json!({ "origin": "title", "origin_id": title, "amount": 40_000, "recorded": true,
                "payment": null })
    );
    api.expense_payments.set(
        api.company_id,
        ExpenseRef {
            origin: ExpenseOrigin::Title,
            origin_id: title,
        },
        ExpensePayment::Partial,
    );
    let read = api
        .ok(Method::GET, &format!("/purchase-requests/{id}"), None)
        .await;
    let listed = api.ok(Method::GET, "/purchase-requests", None).await;
    assert_eq!(read["expense"]["payment"], "partial");
    assert_eq!(listed[0]["expense"]["payment"], "partial");
    assert_eq!(shown["pending_expense"], false);
    assert_eq!(shown["choice"]["amount"], 41_000);
    assert_eq!(error(&undo), ("purchase_request_has_expense", None));
    assert_eq!(pending, json!([]));
    let actions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM outbox.events
         WHERE payload->'payload'->>'action' = 'procurement.purchase_request.record_expense'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(actions, 1);
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_everything_of_the_company(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [_, b, _]) = api.quoted().await;
    let marked = api
        .ok(
            Method::POST,
            &format!("/purchase-requests/{id}/mark"),
            Some(json!({ "quote_id": b })),
        )
        .await;
    assert_eq!(marked["mark"]["quote_id"], b.as_str());
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/buy"),
        Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
    )
    .await;
    api.require_approval().await;
    let stranger = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());
    let (_, foreign) = api
        .as_actor(
            stranger.clone(),
            Method::POST,
            "/purchase-requests",
            Some(json!({ "item": "Areia", "quantity": "1", "unit": "unit", "requested_by": "Zé" })),
        )
        .await;

    api.deliver(
        "CompanyPurged",
        &EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: api.company_id,
            },
        ),
    )
    .await;

    for table in [
        "purchase_requests",
        "quotes",
        "quote_files",
        "request_marks",
        "request_choices",
        "request_buys",
        "settings",
    ] {
        let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM procurement.{table}"
        )))
        .fetch_one(&pool)
        .await
        .unwrap();
        let expected = i64::from(table == "purchase_requests");
        assert_eq!(rows, expected, "{table}");
    }
    let (status, _) = api
        .as_actor(
            stranger,
            Method::GET,
            &format!(
                "/purchase-requests/{}",
                foreign["data"]["id"].as_str().unwrap()
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn every_route_is_in_the_open_api_document(pool: PgPool) {
    migrate(&pool).await;
    let document = ApiDoc::openapi();

    let operations: Vec<String> = document
        .paths
        .paths
        .values()
        .flat_map(|item| {
            [&item.get, &item.post, &item.patch, &item.delete]
                .into_iter()
                .flatten()
                .filter_map(|operation| operation.operation_id.clone())
                .collect::<Vec<_>>()
        })
        .collect();

    assert_eq!(operations.len(), 25);
    assert!(
        operations
            .iter()
            .all(|operation| operation.starts_with("procurement_"))
    );
    assert!(
        document
            .paths
            .paths
            .contains_key("/purchase-requests/{id}/quotes/{quote_id}")
    );
}

#[sqlx::test(migrations = false)]
async fn a_caller_without_a_company_is_not_served(pool: PgPool) {
    let api = api(&pool).await;
    let request = Request::builder()
        .method(Method::GET)
        .uri("/purchase-requests")
        .body(Body::empty())
        .unwrap();
    let mut request = request;
    request
        .extensions_mut()
        .insert(Caller::new(None, CallerKind::User(Uuid::now_v7())));

    let response = api.router.clone().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn null_clears_the_product_and_the_notes_and_an_absent_field_keeps_them(pool: PgPool) {
    let api = api(&pool).await;
    let (_, created) = api
        .owner_call(
            Method::POST,
            "/purchase-requests",
            Some(json!({
                "item": "Óleo 15W40",
                "product_id": api.oil,
                "quantity": "2",
                "unit": "gallon",
                "requested_by": "Zé",
                "notes": "Urgente",
            })),
        )
        .await;
    let id = created["data"]["id"].as_str().unwrap();
    let uri = format!("/purchase-requests/{id}");

    let untouched = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "requested_by": "Maria" })),
        )
        .await;
    let cleared = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "product_id": null, "notes": null })),
        )
        .await;

    assert_eq!(untouched["product_id"], json!(api.oil));
    assert_eq!(untouched["product_name"], "Óleo 15W40");
    assert_eq!(untouched["notes"], "Urgente");
    assert_eq!(cleared["product_id"], Value::Null);
    assert_eq!(cleared["product_name"], Value::Null);
    assert_eq!(cleared["notes"], Value::Null);
    assert_eq!(cleared["item"], "Óleo 15W40");
}

#[sqlx::test(migrations = false)]
async fn the_list_answers_invalid_for_a_bad_status_or_page(pool: PgPool) {
    let api = api(&pool).await;
    api.register("Areia").await;

    for (query, field) in [
        ("status=shipped", "status"),
        ("status=waiting,shipped", "status"),
        ("page=0", "page"),
        ("per_page=0", "per_page"),
        ("per_page=101", "per_page"),
    ] {
        let (status, body) = api
            .owner_call(Method::GET, &format!("/purchase-requests?{query}"), None)
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(error(&body), ("invalid", Some(field)), "{query}");
    }
    let (status, body) = api
        .owner_call(Method::GET, "/purchase-requests?per_page=100", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["meta"]["per_page"], 100);
}

#[sqlx::test(migrations = false)]
async fn another_company_finds_nothing_to_change_on_any_route(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [a, b, _]) = api.quoted().await;
    let stranger = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());
    let routes = [
        (Method::GET, format!("/purchase-requests/{id}"), None),
        (
            Method::PATCH,
            format!("/purchase-requests/{id}"),
            Some(json!({ "notes": "x" })),
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/quotes"),
            Some(
                json!({ "store_name": "Loja Z", "product_unit_price": 1, "service_unit_price": 0 }),
            ),
        ),
        (
            Method::PATCH,
            format!("/purchase-requests/{id}/quotes/{a}"),
            Some(json!({ "product_unit_price": 1 })),
        ),
        (
            Method::DELETE,
            format!("/purchase-requests/{id}/quotes/{a}"),
            None,
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/mark"),
            Some(json!({ "quote_id": b })),
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/unmark"),
            None,
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/choose"),
            Some(json!({ "quote_id": b })),
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/undo-choice"),
            None,
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/approve"),
            None,
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/reject"),
            None,
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/buy"),
            Some(json!({ "quote_id": b, "bought_by": "Marcelino" })),
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/undo-buy"),
            None,
        ),
        (
            Method::POST,
            format!("/purchase-requests/{id}/cancel"),
            Some(json!({ "reason": "x" })),
        ),
    ];

    for (method, uri, body) in routes {
        let (status, answer) = api
            .as_actor(stranger.clone(), method.clone(), &uri, body)
            .await;

        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {answer}");
        assert_eq!(error(&answer), ("not_found", None), "{method} {uri}");
    }
    let untouched = api
        .ok(Method::GET, &format!("/purchase-requests/{id}"), None)
        .await;
    assert_eq!(untouched["status"], "quoting");
    assert_eq!(untouched["version"], 3);
    assert_eq!(untouched["quotes"].as_array().unwrap().len(), 3);
}

#[sqlx::test(migrations = false)]
async fn the_approval_setting_is_kept_per_company(pool: PgPool) {
    let api = api(&pool).await;
    let stranger = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());

    let (status, changed) = api
        .as_actor(
            stranger.clone(),
            Method::PATCH,
            "/procurement/settings",
            Some(json!({ "approval_required": true })),
        )
        .await;
    let ours = api.ok(Method::GET, "/procurement/settings", None).await;
    let (_, theirs) = api
        .as_actor(stranger, Method::GET, "/procurement/settings", None)
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["data"]["approval_required"], true);
    assert_eq!(ours["approval_required"], false);
    assert_eq!(theirs["data"]["approval_required"], true);
}

#[sqlx::test(migrations = false)]
async fn a_quote_patch_with_an_unknown_field_is_a_bad_request_and_a_stale_delete_is_a_conflict(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let (id, [a, _, _]) = api.quoted().await;

    let (patch_status, patch) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{id}/quotes/{a}"),
            Some(json!({ "total": 1 })),
        )
        .await;
    let (delete_status, delete) = api
        .owner_call(
            Method::DELETE,
            &format!("/purchase-requests/{id}/quotes/{a}?version=0"),
            None,
        )
        .await;
    let (register_status, register) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/quotes"),
            Some(json!({
                "version": 0,
                "store_name": "Loja D",
                "product_unit_price": 1,
                "service_unit_price": 0,
            })),
        )
        .await;

    assert_eq!(patch_status, StatusCode::BAD_REQUEST);
    assert_eq!(error(&patch), ("bad_request", None));
    assert_eq!(delete_status, StatusCode::CONFLICT);
    assert_eq!(error(&delete), ("conflict", None));
    assert_eq!(register_status, StatusCode::CONFLICT);
    assert_eq!(error(&register), ("conflict", None));
}

#[sqlx::test(migrations = false)]
async fn every_action_answers_the_whole_request_and_bumps_its_version(pool: PgPool) {
    let api = api(&pool).await;
    api.require_approval().await;
    let (id, [_, b, _]) = api.quoted().await;
    let base = format!("/purchase-requests/{id}");

    let chosen = api
        .ok(
            Method::POST,
            &format!("{base}/choose"),
            Some(json!({ "quote_id": b, "version": 3 })),
        )
        .await;
    let undone = api
        .ok(
            Method::POST,
            &format!("{base}/undo-choice"),
            Some(json!({ "version": 4 })),
        )
        .await;
    let rechosen = api
        .ok(
            Method::POST,
            &format!("{base}/choose"),
            Some(json!({ "quote_id": b })),
        )
        .await;
    let approved = api
        .ok(
            Method::POST,
            &format!("{base}/approve"),
            Some(json!({ "version": 6, "note": "Pode comprar" })),
        )
        .await;
    let bought = api
        .ok(
            Method::POST,
            &format!("{base}/buy"),
            Some(json!({ "bought_by": "Marcelino", "version": 7 })),
        )
        .await;
    let back = api
        .ok(
            Method::POST,
            &format!("{base}/undo-buy"),
            Some(json!({ "version": 8 })),
        )
        .await;

    assert_eq!(chosen["version"], 4);
    assert_eq!(undone["version"], 5);
    assert_eq!(rechosen["version"], 6);
    assert_eq!(approved["version"], 7);
    assert_eq!(approved["approval"]["note"], "Pode comprar");
    assert_eq!(bought["version"], 8);
    assert_eq!(back["version"], 9);
    assert_eq!(back["status"], "approved");
    for request in [&chosen, &undone, &rechosen, &approved, &bought, &back] {
        assert_eq!(request["quotes"].as_array().unwrap().len(), 3);
        assert_eq!(request["id"], id.as_str());
    }
}

#[sqlx::test(migrations = false)]
async fn every_operation_documents_the_responses_it_can_give(pool: PgPool) {
    migrate(&pool).await;
    let document = ApiDoc::openapi();

    for (path, item) in &document.paths.paths {
        let operations = [
            ("get", &item.get),
            ("post", &item.post),
            ("patch", &item.patch),
            ("delete", &item.delete),
        ];
        for (method, operation) in operations {
            let Some(operation) = operation else { continue };
            let name = format!("{method} {path}");
            let statuses: Vec<&str> = operation
                .responses
                .responses
                .keys()
                .map(String::as_str)
                .collect();
            let is_read = method == "get";

            assert!(operation.operation_id.is_some(), "{name}");
            assert_eq!(
                operation.tags.as_deref(),
                Some(&["procurement".to_string()][..]),
                "{name}"
            );
            assert!(operation.security.is_some(), "{name}");
            for status in ["400", "401", "403", "500"] {
                assert!(statuses.contains(&status), "{name} lacks {status}");
            }
            assert!(
                ["200", "201", "204"]
                    .iter()
                    .any(|status| statuses.contains(status)),
                "{name} lacks its success"
            );
            if path.contains("{id}") {
                assert!(statuses.contains(&"404"), "{name} lacks 404");
            }
            if !is_read && path.contains("{id}") {
                assert!(statuses.contains(&"409"), "{name} lacks 409");
                assert!(statuses.contains(&"422"), "{name} lacks 422");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn registering_a_quote_answers_created(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Cimento").await;

    let (status, body) = api
        .owner_call(
            Method::POST,
            &format!(
                "/purchase-requests/{}/quotes",
                request["id"].as_str().unwrap()
            ),
            Some(json!({
                "store_name": "Loja A",
                "product_unit_price": 3_800,
                "service_unit_price": 0,
            })),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["data"]["quotes"][0]["total"], 38_000);
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let responses = &document["paths"]["/purchase-requests/{id}/quotes"]["post"]["responses"];
    assert!(responses.get("201").is_some());
    assert!(responses.get("200").is_some());
}

#[sqlx::test(migrations = false)]
async fn totals_that_do_not_fit_or_round_to_zero_are_refused(pool: PgPool) {
    let api = api(&pool).await;
    let (status, big) = api
        .owner_call(
            Method::POST,
            "/purchase-requests",
            Some(json!({
                "item": "Trator",
                "quantity": "1000000000",
                "unit": "unit",
                "requested_by": "Zé",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let big_id = big["data"]["id"].as_str().unwrap();
    let tiny = api.register("Parafuso").await;
    let tiny_id = tiny["id"].as_str().unwrap();
    api.ok(
        Method::PATCH,
        &format!("/purchase-requests/{tiny_id}"),
        Some(json!({ "quantity": "0.001" })),
    )
    .await;

    let (large_status, large) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{big_id}/quotes"),
            Some(json!({
                "store_name": "Loja A",
                "product_unit_price": 9_999_999_999_i64,
                "service_unit_price": 0,
            })),
        )
        .await;
    let (_, limit) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{big_id}/quotes"),
            Some(json!({
                "store_name": "Loja A",
                "product_unit_price": 9_223_372_036_854_775_807_i64,
                "service_unit_price": 9_223_372_036_854_775_807_i64,
            })),
        )
        .await;
    let (_, zero) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{tiny_id}/quotes"),
            Some(json!({
                "store_name": "Loja A",
                "product_unit_price": 1,
                "service_unit_price": 0,
            })),
        )
        .await;
    let quoted = api.quote(tiny_id, "Loja B", 500, 0).await;
    let nails = api.register("Prego").await;
    let nails_id = nails["id"].as_str().unwrap();
    api.quote(nails_id, "Loja C", 1, 0).await;
    let (_, quantity) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{nails_id}"),
            Some(json!({ "quantity": "0.001" })),
        )
        .await;
    let (_, fewer) = api
        .owner_call(
            Method::PATCH,
            &format!(
                "/purchase-requests/{tiny_id}/quotes/{}",
                quoted["quotes"][0]["id"].as_str().unwrap()
            ),
            Some(json!({ "product_unit_price": 1 })),
        )
        .await;

    assert_eq!(large_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&large), ("invalid", Some("product_unit_price")));
    assert_eq!(
        large["error"]["message"],
        "O total desta cotação passa do limite. Confira a quantidade e os preços."
    );
    assert_eq!(error(&limit), ("invalid", Some("product_unit_price")));
    assert_eq!(
        limit["error"]["message"],
        "O preço deve ser menor que R$ 100.000.000,00."
    );
    assert_eq!(error(&zero), ("invalid", Some("product_unit_price")));
    assert_eq!(
        zero["error"]["message"],
        "O total desta cotação fica em R$ 0,00. Confira a quantidade e os preços."
    );
    assert_eq!(quoted["quotes"][0]["total"], 1);
    assert_eq!(error(&quantity), ("invalid", Some("quantity")));
    assert_eq!(
        quantity["error"]["message"],
        "Com essa quantidade, o total de uma cotação fica em R$ 0,00. Confira a quantidade e os preços."
    );
    assert_eq!(error(&fewer), ("invalid", Some("product_unit_price")));
}

#[sqlx::test(migrations = false)]
async fn a_canceled_request_refuses_a_patch_with_the_same_values(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Areia").await;
    let id = request["id"].as_str().unwrap();
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/cancel"),
        Some(json!({ "reason": "Não precisa mais" })),
    )
    .await;

    let (status, body) = api
        .owner_call(
            Method::PATCH,
            &format!("/purchase-requests/{id}"),
            Some(json!({ "item": "Areia" })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body), ("purchase_request_canceled", None));
}

#[sqlx::test(migrations = false)]
async fn twelve_registrations_at_once_all_answer_created_with_consecutive_numbers(pool: PgPool) {
    let api = api(&pool).await;
    let mut tasks = tokio::task::JoinSet::new();
    for index in 0..12 {
        let router = api.router.clone();
        let actor = api.owner();
        tasks.spawn(async move {
            let mut request = Request::builder()
                .method(Method::POST)
                .uri("/purchase-requests")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "item": format!("Item {index}"),
                        "quantity": "1",
                        "unit": "unit",
                        "requested_by": "Zé",
                    })
                    .to_string(),
                ))
                .unwrap();
            request.extensions_mut().insert(actor.caller().clone());
            request.extensions_mut().insert(actor);
            let response = router.oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            (
                status,
                body["data"]["number"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            )
        });
    }

    let mut numbers = Vec::new();
    while let Some(result) = tasks.join_next().await {
        let (status, number) = result.unwrap();
        assert_eq!(status, StatusCode::CREATED);
        numbers.push(number);
    }
    numbers.sort();

    assert_eq!(numbers, (1..=12).map(number).collect::<Vec<_>>());
}

#[test]
fn the_settings_schemas_are_the_procurement_ones_with_approval_required() {
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let schemas = &document["components"]["schemas"];

    assert!(schemas["ProcurementSettingsData"]["properties"]["approval_required"].is_object());
    assert!(
        schemas["UpdateProcurementSettingsBody"]["properties"]["approval_required"].is_object()
    );
    let settings = &document["paths"]["/procurement/settings"];
    assert_eq!(
        settings["get"]["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/ProcurementSettingsBody"
    );
    assert_eq!(
        settings["patch"]["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/UpdateProcurementSettingsBody"
    );
}

#[sqlx::test(migrations = false)]
async fn a_request_is_registered_with_its_first_quote(pool: PgPool) {
    let api = api(&pool).await;
    let body = |quote: Value| {
        json!({
            "item": "Câmera externa",
            "quantity": "8",
            "unit": "unit",
            "requested_by": "Ana",
            "quote": quote,
        })
    };
    let quote = json!({
        "store_name": "Loja A",
        "model": "Modelo 1",
        "link": "HTTPS://Loja-A.example/modelo-1",
        "product_unit_price": 25_000,
        "service_unit_price": 0,
        "freight": 8_000,
    });

    for (field, value, code, message) in [
        (
            "link",
            json!("loja-a.example"),
            "invalid",
            "Cole um endereço que comece com http:// ou https://.",
        ),
        (
            "freight",
            json!(-1),
            "invalid",
            "O frete não pode ser negativo.",
        ),
    ] {
        let mut refused = quote.clone();
        refused[field] = value;
        let (status, answer) = api
            .owner_call(Method::POST, "/purchase-requests", Some(body(refused)))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            error(&answer),
            (code, Some(format!("quote.{field}").as_str()))
        );
        assert_eq!(answer["error"]["message"], message);
    }
    let mut unknown = quote.clone();
    unknown["version"] = json!(1);
    let (status, _) = api
        .owner_call(Method::POST, "/purchase-requests", Some(body(unknown)))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, answer) = api
        .as_actor(
            api.member(Uuid::now_v7(), &["purchase_request:create"]),
            Method::POST,
            "/purchase-requests",
            Some(body(quote.clone())),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");

    let (status, answer) = api
        .owner_call(Method::POST, "/purchase-requests", Some(body(quote)))
        .await;

    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let data = &answer["data"];
    assert_eq!(data["number"], number(1));
    assert_eq!(data["status"], "quoting");
    assert_eq!(data["mark"], Value::Null);
    assert_eq!(data["lowest_total"], 208_000);
    let quote = &data["quotes"][0];
    assert_eq!(quote["link"], "https://loja-a.example/modelo-1");
    assert_eq!(quote["model"], "Modelo 1");
    assert_eq!(quote["quantity"], Value::Null);
    assert_eq!(quote["freight"], 8_000);
    assert_eq!(quote["notes"], Value::Null);
    assert_eq!(quote["total"], 208_000);
}

#[sqlx::test(migrations = false)]
async fn the_quote_details_are_registered_changed_and_cleared(pool: PgPool) {
    let api = api(&pool).await;
    let request = api.register("Câmera externa").await;
    let base = format!(
        "/purchase-requests/{}/quotes",
        request["id"].as_str().unwrap()
    );

    let (status, answer) = api
        .owner_call(
            Method::POST,
            &base,
            Some(json!({
                "store_name": "Loja A",
                "product_unit_price": 90_000,
                "service_unit_price": 0,
                "quantity": "2",
                "model": "Kit",
                "link": "https://example.com/kit",
                "notes": "Linha 1\nLinha 2",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let quote = &answer["data"]["quotes"][0];
    assert_eq!(quote["total"], 180_000);
    assert_eq!(quote["quantity"], "2");
    assert_eq!(quote["notes"], "Linha 1\nLinha 2");
    assert_eq!(answer["data"]["quantity"], "10");
    let uri = format!("{base}/{}", quote["id"].as_str().unwrap());

    let kept = api
        .ok(Method::PATCH, &uri, Some(json!({ "freight": 500 })))
        .await;
    assert_eq!(kept["quotes"][0]["model"], "Kit");
    assert_eq!(kept["quotes"][0]["total"], 180_500);
    let repriced = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "product_unit_price": 80_000 })),
        )
        .await;
    assert_eq!(repriced["quotes"][0]["total"], 160_500);
    for field in ["link", "model", "quantity", "freight", "notes"] {
        assert_eq!(
            repriced["quotes"][0][field], kept["quotes"][0][field],
            "{field}"
        );
        assert_ne!(repriced["quotes"][0][field], Value::Null, "{field}");
    }
    let cleared = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({
                "link": null, "model": null, "quantity": null, "notes": null, "freight": 0
            })),
        )
        .await;
    for field in ["link", "model", "quantity", "notes"] {
        assert_eq!(cleared["quotes"][0][field], Value::Null, "{field}");
    }
    assert_eq!(cleared["quotes"][0]["total"], 800_000);
    let (status, answer) = api
        .owner_call(
            Method::PATCH,
            &uri,
            Some(json!({ "link": "https://ana:segredo@example.com/" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&answer), ("invalid", Some("link")));
}

#[sqlx::test(migrations = false)]
async fn a_quote_is_marked_moved_and_unmarked(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [a, b, _]) = api.quoted().await;
    let (_, [foreign, ..]) = api.quoted().await;
    let mark = format!("/purchase-requests/{id}/mark");
    let unmark = format!("/purchase-requests/{id}/unmark");

    let marked = api
        .ok(
            Method::POST,
            &mark,
            Some(json!({ "quote_id": a, "reason": "Entrega", "version": 3 })),
        )
        .await;
    assert_eq!(marked["status"], "quoting");
    assert_eq!(marked["version"], 4);
    assert_eq!(marked["choice"], Value::Null);
    assert_eq!(marked["mark"]["quote_id"], a.as_str());
    assert_eq!(marked["mark"]["reason"], "Entrega");
    assert_eq!(marked["mark"]["marked_by"], api.owner_id.to_string());
    assert_eq!(marked["mark"]["marked_by_name"], "Magno");
    assert!(marked["mark"]["marked_at"].is_string());

    let moved = api
        .ok(Method::POST, &mark, Some(json!({ "quote_id": b })))
        .await;
    assert_eq!(moved["mark"]["quote_id"], b.as_str());
    assert_eq!(moved["mark"]["reason"], Value::Null);
    let again = api
        .ok(Method::POST, &mark, Some(json!({ "quote_id": b })))
        .await;
    assert_eq!(again["version"], 5);
    let (_, list) = api
        .owner_call(Method::GET, "/purchase-requests", None)
        .await;
    assert_eq!(list["data"][1]["mark"]["quote_id"], b.as_str());
    assert_eq!(list["data"][0]["mark"], Value::Null);

    for (body, status, code) in [
        (
            json!({ "quote_id": foreign }),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            json!({ "quote_id": a, "version": 3 }),
            StatusCode::CONFLICT,
            "conflict",
        ),
        (
            json!({ "quote_id": a, "other": 1 }),
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
        (json!({}), StatusCode::BAD_REQUEST, "bad_request"),
    ] {
        let (found, answer) = api.owner_call(Method::POST, &mark, Some(body)).await;
        assert_eq!(found, status, "{answer}");
        assert_eq!(error(&answer).0, code);
    }

    let unmarked = api.ok(Method::POST, &unmark, None).await;
    assert_eq!(unmarked["mark"], Value::Null);
    assert_eq!(unmarked["version"], 6);
    let nothing = api
        .ok(Method::POST, &unmark, Some(json!({ "version": 6 })))
        .await;
    assert_eq!(nothing["version"], 6);
}

#[sqlx::test(migrations = false)]
async fn marking_needs_quote_update_and_hides_the_mark_without_quote_read(pool: PgPool) {
    let api = api(&pool).await;
    let (id, [a, ..]) = api.quoted().await;
    let reader = api.member(
        Uuid::now_v7(),
        &["purchase_request:read", "quote:read", "quote:create"],
    );
    for (path, body) in [("mark", Some(json!({ "quote_id": a }))), ("unmark", None)] {
        let (status, answer) = api
            .as_actor(
                reader.clone(),
                Method::POST,
                &format!("/purchase-requests/{id}/{path}"),
                body,
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(error(&answer), ("forbidden", None));
    }

    let (status, answer) = api
        .as_actor(
            api.member(Uuid::now_v7(), &["quote:update"]),
            Method::POST,
            &format!("/purchase-requests/{id}/mark"),
            Some(json!({ "quote_id": a })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["data"]["mark"], Value::Null);
    assert_eq!(answer["data"]["quotes"], Value::Null);
}

impl Api {
    fn own_task(&self) -> (Actor, Uuid) {
        let joao = Uuid::now_v7();
        let task_id = self.tasks.task(self.company_id, "Cotação das câmeras");
        self.tasks.give(task_id, joao);
        (self.member(joao, &[]), task_id)
    }

    async fn register_for(
        &self,
        actor: &Actor,
        task_id: Uuid,
        quote: Option<Value>,
    ) -> (StatusCode, Value) {
        self.as_actor(
            actor.clone(),
            Method::POST,
            "/purchase-requests",
            Some(json!({
                "task_id": task_id,
                "item": "Câmera externa",
                "quantity": "8",
                "unit": "unit",
                "requested_by": "João",
                "quote": quote,
            })),
        )
        .await
    }
}

fn first_quote() -> Value {
    json!({
        "store_name": "Loja A",
        "product_unit_price": 25_000,
        "service_unit_price": 0,
        "model": "Modelo 1",
        "link": "https://loja-a.example/modelo-1",
        "freight": 8_000,
    })
}

#[sqlx::test(migrations = false)]
async fn a_responsible_quotes_in_his_task_through_the_routes(pool: PgPool) {
    let api = api(&pool).await;
    let (joao, task_id) = api.own_task();

    let (status, body) = api.register_for(&joao, task_id, Some(first_quote())).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let request = &body["data"];
    let task = json!({ "id": task_id, "number": 1, "title": "Cotação das câmeras" });
    assert_eq!(request["task"], task);
    assert_eq!(request["quotes"][0]["total"], 208_000);
    let uri = format!("/purchase-requests/{}", request["id"].as_str().unwrap());
    let quote_id = request["quotes"][0]["id"].clone();
    api.register_for(&joao, task_id, None).await;
    api.register("Areia").await;

    let mut second = first_quote();
    second["store_name"] = json!("Loja B");
    second["version"] = json!(0);
    let quote_uri = format!("{uri}/quotes/{}", quote_id.as_str().unwrap());
    for (method, uri, body, expected) in [
        (
            Method::POST,
            format!("{uri}/quotes"),
            second,
            StatusCode::CREATED,
        ),
        (
            Method::PATCH,
            quote_uri.clone(),
            json!({ "freight": 0 }),
            StatusCode::OK,
        ),
        (
            Method::POST,
            format!("{uri}/mark"),
            json!({ "quote_id": quote_id }),
            StatusCode::OK,
        ),
    ] {
        let (status, body) = api.as_actor(joao.clone(), method, &uri, Some(body)).await;
        assert_eq!(status, expected, "{uri} {body}");
    }

    let of_task = format!("/purchase-requests?task_id={task_id}&per_page=100");
    let (status, listed) = api
        .as_actor(joao.clone(), Method::GET, &of_task, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["meta"]["total"], 2);
    assert_eq!(listed["data"][0]["number"], number(1));
    assert_eq!(listed["data"][1]["number"], number(2));
    assert_eq!(listed["data"][0]["task"], task);
    assert_eq!(listed["data"][0]["quotes"].as_array().unwrap().len(), 2);
    assert_eq!(listed["data"][0]["quotes_count"], 2);
    assert_eq!(listed["data"][0]["mark"]["quote_id"], quote_id);
    assert_eq!(listed["data"][1]["quotes"], json!([]));

    let general = api
        .owner_call(Method::GET, "/purchase-requests", None)
        .await
        .1;
    let items = general["data"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["task"], Value::Null);
    assert!(items.iter().all(|item| item.get("quotes").is_none()));

    let (status, unmarked) = api
        .as_actor(joao.clone(), Method::POST, &format!("{uri}/unmark"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unmarked["data"]["mark"], Value::Null);
    let (status, _) = api
        .as_actor(joao.clone(), Method::DELETE, &quote_uri, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .as_actor(joao, Method::GET, "/purchase-requests", None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn an_unknown_request_and_one_of_another_task_answer_the_same_403(pool: PgPool) {
    let api = api(&pool).await;
    let (_, task_id) = api.own_task();
    let (bia, _) = api.own_task();
    let (_, body) = api
        .register_for(&api.owner(), task_id, Some(first_quote()))
        .await;
    let known = body["data"]["id"].as_str().unwrap().to_string();
    let quote_id = body["data"]["quotes"][0]["id"].as_str().unwrap();
    let unknown = Uuid::now_v7().to_string();

    let mut answers = Vec::new();
    for id in [&known, &unknown] {
        let uri = format!("/purchase-requests/{id}");
        for (method, uri, body) in [
            (Method::GET, uri.clone(), None),
            (Method::POST, format!("{uri}/quotes"), Some(first_quote())),
            (
                Method::PATCH,
                format!("{uri}/quotes/{quote_id}"),
                Some(json!({ "freight": 0 })),
            ),
            (
                Method::POST,
                format!("{uri}/mark"),
                Some(json!({ "quote_id": quote_id })),
            ),
            (Method::POST, format!("{uri}/unmark"), None),
        ] {
            answers.push(api.as_actor(bia.clone(), method, &uri, body).await);
        }
    }
    for task in [task_id, Uuid::now_v7()] {
        let uri = format!("/purchase-requests?task_id={task}");
        answers.push(api.as_actor(bia.clone(), Method::GET, &uri, None).await);
        answers.push(api.register_for(&bia, task, None).await);
    }

    assert_eq!(answers.len(), 14);
    for (status, body) in &answers {
        assert_eq!(*status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body, &answers[0].1);
    }
}

#[sqlx::test(migrations = false)]
async fn a_task_of_another_company_is_not_found_for_who_opens_tasks(pool: PgPool) {
    let api = api(&pool).await;
    let foreign = api.tasks.task(Uuid::now_v7(), "De outra companhia");

    let (status, body) = api.register_for(&api.owner(), foreign, None).await;
    let (list_status, listed) = api
        .owner_call(
            Method::GET,
            &format!("/purchase-requests?task_id={foreign}"),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error(&body), ("not_found", None));
    assert_eq!(list_status, StatusCode::OK);
    assert_eq!(listed["data"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_reader_without_quote_read_sees_a_task_request_without_its_prices_or_title(pool: PgPool) {
    let api = api(&pool).await;
    let (_, task_id) = api.own_task();
    api.register_for(&api.owner(), task_id, Some(first_quote()))
        .await;
    let reader = api.member(Uuid::now_v7(), &["purchase_request:read"]);

    let (status, listed) = api
        .as_actor(
            reader,
            Method::GET,
            &format!("/purchase-requests?task_id={task_id}"),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    let item = &listed["data"][0];
    assert_eq!(
        item["task"],
        json!({ "id": task_id, "number": 1, "title": null })
    );
    for field in [
        "quotes",
        "quotes_count",
        "lowest_total",
        "mark",
        "choice",
        "approval",
        "expense",
    ] {
        assert!(
            item.get(field).is_some_and(Value::is_null),
            "{field} {item}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_limits_of_the_right_answer_their_codes_and_texts(pool: PgPool) {
    let api = api(&pool).await;
    let (joao, task_id) = api.own_task();
    let mut id = String::new();
    for _ in 0..20 {
        let (status, body) = api.register_for(&joao, task_id, None).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        id = body["data"]["id"].as_str().unwrap().to_string();
    }
    let quotes = format!("/purchase-requests/{id}/quotes");
    for _ in 0..30 {
        let (status, body) = api
            .as_actor(joao.clone(), Method::POST, &quotes, Some(first_quote()))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    let task_full = api.register_for(&joao, task_id, None).await;
    let quotes_full = api
        .as_actor(joao, Method::POST, &quotes, Some(first_quote()))
        .await;

    for ((status, body), code, message) in [
        (
            task_full,
            "task_request_limit",
            "Esta tarefa já tem 20 itens para comprar.",
        ),
        (
            quotes_full,
            "request_quote_limit",
            "Este item já tem 30 cotações.",
        ),
    ] {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error(&body), (code, None));
        assert_eq!(body["error"]["message"], message);
    }
    let (status, _) = api.register_for(&api.owner(), task_id, None).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_of_a_task_request_without_the_version_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let (_, task_id) = api.own_task();
    let (_, body) = api
        .register_for(&api.owner(), task_id, Some(first_quote()))
        .await;
    let request = &body["data"];
    let uri = format!("/purchase-requests/{}", request["id"].as_str().unwrap());
    let mut purchase = json!({
        "quote_id": request["quotes"][0]["id"],
        "bought_by": "Marcelino",
    });

    for action in ["choose", "buy"] {
        let (status, body) = api
            .owner_call(
                Method::POST,
                &format!("{uri}/{action}"),
                Some(purchase.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{action}");
        assert_eq!(error(&body), ("invalid", Some("version")), "{action}");
    }
    purchase["version"] = request["version"].clone();
    let bought = api
        .ok(Method::POST, &format!("{uri}/buy"), Some(purchase))
        .await;
    assert_eq!(bought["status"], "bought");
}
