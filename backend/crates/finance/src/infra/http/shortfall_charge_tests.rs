use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::{BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::service_contracts_router;
use crate::application::usecases::fixtures::{Kit, inbox, moment};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::service_contract::fixtures::ticket;
use crate::enterprise::value_objects::calendar::today;
use crate::infra::database::repositories;
use crate::infra::database::testing::migrate;

struct Http {
    pool: PgPool,
    kit: Kit,
    router: axum::Router,
}

impl Http {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let router = service_contracts_router(
            pool.clone(),
            kit.ports.partners.clone(),
            kit.ports.products.clone(),
            kit.ports.harvests.clone(),
            kit.ports.tickets.clone(),
            kit.ports.stock.clone(),
            kit.ports.members.clone(),
            kit.ports.plantings.clone(),
            kit.storage.clone(),
        );
        Self {
            pool: pool.clone(),
            kit,
            router,
        }
    }

    async fn call(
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
        extensions.insert(Caller::new(None, CallerKind::User(Uuid::now_v7())));
        extensions.insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn owner(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(self.kit.owner(), method, uri, body).await
    }

    fn contract_body(&self) -> Value {
        json!({
            "partner_id": self.kit.producer,
            "product_id": self.kit.soybean.id,
            "harvest_id": self.kit.harvest.id,
            "payment_modality": "term",
            "payment_term_days": 30,
            "delivery_from": "2026-11-01",
            "delivery_until": "2026-11-30",
            "lines": [{ "service_type": "cleaning", "pricing": "per_sack", "price": 150 }]
        })
    }

    async fn exit(&self, grams: i64) {
        let exit = MovementRegistered {
            movement_id: Uuid::now_v7(),
            company_id: self.kit.company_id,
            product_id: self.kit.soybean.id,
            category: "grain".to_string(),
            kind: MovementKind::Exit,
            transfer_purpose: None,
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: moment("2026-11-10T15:00:00Z"),
            changes: vec![BalanceChange {
                company_id: self.kit.company_id,
                product_id: self.kit.soybean.id,
                owner_id: Some(self.kit.producer),
                harvest_id: Some(self.kit.harvest.id),
                delta: -grams,
            }],
        };
        ApplyMovementUseCase::new(repositories(&self.pool), self.kit.ports.clone())
            .handle(
                &self.kit.system(),
                ApplyMovementRequest {
                    movement: exit,
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .unwrap();
    }
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("")
}

#[sqlx::test(migrations = false)]
async fn the_old_waiver_fields_are_refused_and_no_longer_answered(pool: PgPool) {
    let http = Http::new(&pool).await;
    for field in ["waives_withdrawal_fee", "waives_withdrawal_fee_until"] {
        let mut body = http.contract_body();
        body[field] = json!(null);
        let (status, answer) = http
            .owner(Method::POST, "/service-contracts", Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {answer}");
    }
    let (status, created) = http
        .owner(
            Method::POST,
            "/service-contracts",
            Some(http.contract_body()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["data"]["id"].as_str().unwrap().to_string();
    let (status, answer) = http
        .owner(
            Method::PATCH,
            &format!("/service-contracts/{id}"),
            Some(json!({ "version": created["data"]["version"], "waives_withdrawal_fee": true })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");

    let (_, got) = http
        .owner(Method::GET, &format!("/service-contracts/{id}"), None)
        .await;
    let (_, listed) = http.owner(Method::GET, "/service-contracts", None).await;
    for data in [&got["data"], &listed["data"][0]] {
        assert!(data.get("waives_withdrawal_fee").is_none(), "{data}");
        assert!(data.get("waives_withdrawal_fee_until").is_none(), "{data}");
    }
    assert_eq!(
        got["data"]["waiver_balance"],
        json!({
            "measured_quantity": 0,
            "waived_quantity": 0,
            "remaining_quantity": 0,
            "until": "2026-12-30"
        })
    );
    assert_eq!(got["data"]["pending_shortfall_charges"], 0);
    assert!(listed["data"][0].get("waiver_balance").is_none());
}

#[sqlx::test(migrations = false)]
async fn an_unlink_answers_its_charge_which_is_listed_read_and_decided(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (_, created) = http
        .owner(
            Method::POST,
            "/service-contracts",
            Some(http.contract_body()),
        )
        .await;
    let id = created["data"]["id"].as_str().unwrap().to_string();
    let linked = ticket(&http.kit);
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [linked.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["canceled_shortfall_charge_ids"], json!([]));
    assert_eq!(answer["reduced_shortfall_charges"], json!([]));
    http.exit(29_400_000).await;

    let (status, answer) = http
        .owner(
            Method::DELETE,
            &format!("/service-contracts/{id}/tickets/{}", linked.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let charge = &answer["data"]["shortfall_charge"];
    assert_eq!(charge["quantity"], 29_400_000);
    assert_eq!(charge["original_quantity"], 29_400_000);
    assert_eq!(charge["status"], "pending");
    assert_eq!(charge["origin"], "ticket_unlinked");
    assert_eq!(charge["service_contract_number"], created["data"]["number"]);
    assert_eq!(charge["partner_name"], "João da Silva");
    assert_eq!(charge["value"], Value::Null);
    let charge_id = charge["id"].as_str().unwrap().to_string();

    let (_, contract) = http
        .owner(Method::GET, &format!("/service-contracts/{id}"), None)
        .await;
    assert_eq!(
        contract["data"]["waiver_balance"]["remaining_quantity"],
        -29_400_000
    );
    assert_eq!(contract["data"]["pending_shortfall_charges"], 1);

    let reader = http.kit.member(&["withdrawal:read"]);
    let (status, listed) = http
        .call(
            reader.clone(),
            Method::GET,
            &format!("/waiver-shortfall-charges?status=pending&service_contract_id={id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["reduced"], false);
    assert!(listed["data"][0].get("reductions").is_none());
    assert_eq!(listed["data"][0]["service_contract_number"], Value::Null);
    let (status, got) = http
        .call(
            reader,
            Method::GET,
            &format!("/waiver-shortfall-charges/{charge_id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{got}");
    assert_eq!(got["data"]["reductions"], json!([]));
    assert_eq!(got["data"]["proposed_due_on"], json!(today().to_string()));
    let (status, _) = http
        .call(
            http.kit.member(&["service_contract:read"]),
            Method::GET,
            "/waiver-shortfall-charges",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let version = got["data"]["version"].as_i64().unwrap();
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/waiver-shortfall-charges/{charge_id}/approve"),
            Some(json!({ "version": version })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["field"], "fee_per_sack");
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/waiver-shortfall-charges/{charge_id}/dismiss"),
            Some(json!({ "version": version + 1, "reason": "Acordo" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/waiver-shortfall-charges/{charge_id}/dismiss"),
            Some(json!({ "version": version, "reason": " Acordo com o cliente ", "x": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let (status, answer) = http
        .call(
            http.kit.member(&["withdrawal:update"]),
            Method::POST,
            &format!("/waiver-shortfall-charges/{charge_id}/dismiss"),
            Some(json!({ "version": version, "reason": " Acordo com o cliente " })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["data"]["status"], "dismissed");
    assert_eq!(answer["data"]["reason"], "Acordo com o cliente");
    assert_eq!(answer["data"]["version"], version + 1);
    assert_eq!(answer["data"]["proposed_due_on"], Value::Null);
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/waiver-shortfall-charges/{charge_id}/approve"),
            Some(json!({ "version": version + 1, "fee_per_sack": 350 })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "shortfall_charge_decided");
    let (status, _) = http
        .owner(
            Method::GET,
            &format!("/waiver-shortfall-charges/{}", Uuid::now_v7()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
