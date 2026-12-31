use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::service_contracts_router;
use crate::application::usecases::fixtures::Kit;
use crate::application::usecases::service_contract::fixtures::{ticket, ticket_at};
use crate::infra::database::testing::migrate;

struct Http {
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
            kit.ports.purchase_requests.clone(),
            kit.storage.clone(),
        );
        Self { kit, router }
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
            "lines": [
                { "service_type": "cleaning", "pricing": "per_sack", "price": 150 },
                {
                    "service_type": "drying",
                    "pricing": "per_sack_per_moisture_point",
                    "price": 100,
                    "base_moisture": "14"
                }
            ]
        })
    }

    async fn register(&self) -> Value {
        let (status, body) = self
            .owner(
                Method::POST,
                "/service-contracts",
                Some(self.contract_body()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("")
}

#[sqlx::test(migrations = false)]
async fn a_trading_field_even_null_is_422_with_its_field_and_an_unknown_one_is_400(pool: PgPool) {
    let http = Http::new(&pool).await;
    for field in [
        "pricing",
        "price_per_sack",
        "premium",
        "quantity",
        "brokerage",
        "quality_items",
        "additional_buyer_ids",
        "barter",
        "on_fixation",
    ] {
        for value in [Value::Null, json!(1)] {
            let mut body = http.contract_body();
            body[field] = value;
            let (status, answer) = http
                .owner(Method::POST, "/service-contracts", Some(body))
                .await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{field}: {answer}"
            );
            assert_eq!(code(&answer), "invalid", "{field}");
            assert_eq!(answer["error"]["field"], field);
        }
    }
    for field in [
        "unknown",
        "id",
        "company_id",
        "closed_at",
        "deleted_at",
        "status",
        "figures",
        "created_at",
        "version",
    ] {
        let mut body = http.contract_body();
        body[field] = json!("x");
        let (status, answer) = http
            .owner(Method::POST, "/service-contracts", Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {answer}");
        assert_eq!(code(&answer), "bad_request", "{field}");
    }
    let (_, listed) = http.owner(Method::GET, "/service-contracts", None).await;
    assert_eq!(listed["data"].as_array().unwrap().len(), 0);
}

#[sqlx::test(migrations = false)]
async fn a_trading_field_on_update_is_422_and_an_unknown_one_is_400(pool: PgPool) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let uri = format!("/service-contracts/{}", contract["id"].as_str().unwrap());
    let (status, answer) = http
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "version": contract["version"], "barter": null })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["field"], "barter");
    let (status, answer) = http
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "version": contract["version"], "status": "closed" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn service_permissions_gate_the_routes_and_contract_permissions_give_nothing(pool: PgPool) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let id = contract["id"].as_str().unwrap().to_string();
    let contract_only = http.kit.member(&[
        "contract:create",
        "contract:read",
        "contract:update",
        "contract:delete",
    ]);
    let reads = [
        "/service-contracts".to_string(),
        format!("/service-contracts/{id}"),
        "/service-contracts/next-number".to_string(),
        format!("/service-contracts/{id}/tickets"),
        "/service-statements".to_string(),
    ];
    for uri in &reads {
        let (status, answer) = http
            .call(contract_only.clone(), Method::GET, uri, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {answer}");
    }
    let (status, _) = http
        .call(
            contract_only.clone(),
            Method::POST,
            "/service-contracts",
            Some(http.contract_body()),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = http
        .call(
            contract_only,
            Method::POST,
            &format!("/service-contracts/{id}/close"),
            Some(json!({ "version": contract["version"] })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let reader = http.kit.member(&["service_contract:read"]);
    let (status, _) = http
        .call(
            reader.clone(),
            Method::GET,
            &format!("/service-contracts/{id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = http
        .call(
            reader,
            Method::POST,
            "/service-contracts",
            Some(http.contract_body()),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let creator = http.kit.member(&["service_contract:create"]);
    let (status, _) = http
        .call(
            creator,
            Method::POST,
            "/service-contracts",
            Some(http.contract_body()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn another_companys_contract_is_404_on_every_read_and_write(pool: PgPool) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let id = contract["id"].as_str().unwrap().to_string();
    let stranger = crate::application::usecases::fixtures::owner(Uuid::now_v7());
    for (method, uri, body) in [
        (Method::GET, format!("/service-contracts/{id}"), None),
        (
            Method::PATCH,
            format!("/service-contracts/{id}"),
            Some(json!({ "version": 1, "notes": "x" })),
        ),
        (
            Method::POST,
            format!("/service-contracts/{id}/close"),
            Some(json!({ "version": 1 })),
        ),
        (
            Method::POST,
            format!("/service-contracts/{id}/reopen"),
            Some(json!({ "version": 1, "reason": "Falta uma carga." })),
        ),
        (Method::DELETE, format!("/service-contracts/{id}"), None),
        (
            Method::GET,
            format!("/service-contracts/{id}/tickets"),
            None,
        ),
        (
            Method::GET,
            format!("/service-contracts/{id}/ticket-suggestions"),
            None,
        ),
        (
            Method::POST,
            format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [Uuid::now_v7()] })),
        ),
        (
            Method::POST,
            "/service-statements/preview".to_string(),
            Some(json!({ "service_contract_id": id, "ticket_ids": [Uuid::now_v7()] })),
        ),
    ] {
        let (status, answer) = http
            .call(stranger.clone(), method.clone(), &uri, body)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {answer}");
    }
    let (status, listed) = http
        .call(stranger, Method::GET, "/service-contracts", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["data"].as_array().unwrap().len(), 0);
}

#[sqlx::test(migrations = false)]
async fn a_refused_link_answers_422_with_the_ticket_id_and_a_closed_contract_takes_no_link(
    pool: PgPool,
) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let id = contract["id"].as_str().unwrap().to_string();
    let good = ticket(&http.kit);
    let missing = Uuid::now_v7();
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [good.id, missing] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "ticket_not_linkable");
    assert_eq!(answer["error"]["ticket_id"], json!(missing));
    assert!(answer["error"].get("scale_code").is_none());
    let (_, linked) = http
        .owner(
            Method::GET,
            &format!("/service-contracts/{id}/tickets"),
            None,
        )
        .await;
    assert_eq!(linked["data"].as_array().unwrap().len(), 0);

    let (status, closed) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/close"),
            Some(json!({ "version": contract["version"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [good.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "service_contract_closed");
    let (status, answer) = http
        .owner(
            Method::PATCH,
            &format!("/service-contracts/{id}"),
            Some(json!({ "version": closed["data"]["version"], "notes": "novo" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "service_contract_closed");
    assert_eq!(answer["error"]["field"], "notes");
}

#[sqlx::test(migrations = false)]
async fn reopen_of_an_open_contract_is_422_and_a_stale_version_is_409(pool: PgPool) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let id = contract["id"].as_str().unwrap().to_string();
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/reopen"),
            Some(json!({ "version": contract["version"], "reason": "Falta uma carga." })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "service_contract_open");
    let (status, closed) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/close"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/reopen"),
            Some(json!({ "version": 999, "reason": "Falta uma carga." })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(code(&answer), "conflict");
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/reopen"),
            Some(json!({ "version": closed["data"]["version"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["field"], "reason");
    let (status, reopened) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/reopen"),
            Some(json!({ "version": closed["data"]["version"], "reason": "Falta uma carga." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    assert_eq!(reopened["data"]["status"], "open");
}

#[sqlx::test(migrations = false)]
async fn the_statement_flow_over_http_previews_confirms_reverses_and_bills_again(pool: PgPool) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let id = contract["id"].as_str().unwrap().to_string();
    let first = ticket(&http.kit);
    let dry = ticket_at(&http.kit, "2026-11-12T15:00:00Z".parse().unwrap(), &[]);
    let (status, answer) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [first.id, dry.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");

    let (status, preview) = http
        .owner(
            Method::POST,
            "/service-statements/preview",
            Some(json!({ "service_contract_id": id, "ticket_ids": [first.id, dry.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let data = &preview["data"];
    assert_eq!(data["billable_ticket_ids"], json!([first.id]));
    assert_eq!(data["flagged"][0]["code"], "ticket_without_moisture");
    assert_eq!(data["flagged"][0]["ticket_id"], json!(dry.id));
    assert_eq!(data["flagged"][0]["scale_code"], json!(dry.scale_code));
    let total = data["total"].as_i64().unwrap();
    assert_eq!(total, 75_000 + 200_000);
    assert_eq!(data["items"].as_array().unwrap().len(), 2);

    let category = crate::infra::database::repositories(&pool)
        .categories
        .by_name(http.kit.company_id, "Receita de limpeza")
        .await
        .unwrap()
        .unwrap()
        .id();
    let confirm = |ticket_ids: Value, total: i64| {
        json!({
            "service_contract_id": id,
            "contract_version": data["contract_version"],
            "ticket_ids": ticket_ids,
            "issued_on": "2026-11-20",
            "category_id": category,
            "total": total,
        })
    };

    let (status, answer) = http
        .owner(
            Method::POST,
            "/service-statements",
            Some(confirm(json!([dry.id]), total)),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "ticket_without_moisture");
    assert_eq!(answer["error"]["ticket_id"], json!(dry.id));

    let (status, answer) = http
        .owner(
            Method::POST,
            "/service-statements",
            Some(confirm(json!([first.id]), total + 1)),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(code(&answer), "statement_changed");

    let (status, statement) = http
        .owner(
            Method::POST,
            "/service-statements",
            Some(confirm(json!([first.id]), total)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{statement}");
    assert_eq!(statement["data"]["total"], total);
    assert_eq!(statement["data"]["status"], "confirmed");
    let statement_id = statement["data"]["id"].as_str().unwrap().to_string();

    let (status, answer) = http
        .owner(
            Method::POST,
            "/service-statements",
            Some(confirm(json!([first.id]), total)),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");

    let (status, answer) = http
        .owner(
            Method::DELETE,
            &format!("/service-contracts/{id}/tickets/{}", first.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "ticket_billed");

    let deleter = http.kit.member(&["service_statement:read"]);
    let (status, _) = http
        .call(
            deleter,
            Method::POST,
            &format!("/service-statements/{statement_id}/reverse"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, reversed) = http
        .owner(
            Method::POST,
            &format!("/service-statements/{statement_id}/reverse"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reversed}");
    assert_eq!(reversed["data"]["status"], "reversed");
    let (status, again) = http
        .owner(
            Method::POST,
            &format!("/service-statements/{statement_id}/reverse"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{again}");
    assert_eq!(code(&again), "statement_reversed");

    let (_, preview) = http
        .owner(
            Method::POST,
            "/service-statements/preview",
            Some(json!({ "service_contract_id": id, "ticket_ids": [first.id] })),
        )
        .await;
    assert_eq!(preview["data"]["billable_ticket_ids"], json!([first.id]));
}

#[test]
fn the_ticket_error_documents_ticket_id_field_and_index_as_optional() {
    use utoipa::OpenApi;
    let spec = serde_json::to_value(super::ApiDoc::openapi()).unwrap();
    let detail = &spec["components"]["schemas"]["TicketErrorDetail"];

    assert_eq!(detail["required"], json!(["code", "message"]));
    for field in ["code", "message", "ticket_id", "field", "index"] {
        assert!(detail["properties"].get(field).is_some(), "{field}");
    }
}

#[test]
fn the_ticket_error_optional_fields_are_absent_never_null() {
    use utoipa::OpenApi;
    let spec = serde_json::to_value(super::ApiDoc::openapi()).unwrap();
    let properties = &spec["components"]["schemas"]["TicketErrorDetail"]["properties"];

    assert_eq!(properties["ticket_id"]["type"], "string");
    assert_eq!(properties["field"]["type"], "string");
    assert_eq!(properties["index"]["type"], "integer");
}

#[sqlx::test(migrations = false)]
async fn a_link_422_carries_ticket_id_only_for_a_ticket_and_field_only_for_invalid(pool: PgPool) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let id = contract["id"].as_str().unwrap().to_string();
    let missing = Uuid::now_v7();

    let (status, refused) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [missing] })),
        )
        .await;
    let (invalid_status, invalid) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [] })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(code(&refused), "ticket_not_linkable");
    assert_eq!(refused["error"]["ticket_id"], json!(missing));
    assert!(refused["error"].get("field").is_none(), "{refused}");
    assert!(refused["error"].get("index").is_none(), "{refused}");
    assert_eq!(
        invalid_status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{invalid}"
    );
    assert_eq!(code(&invalid), "invalid");
    assert_eq!(invalid["error"]["field"], "ticket_ids");
    assert!(invalid["error"].get("ticket_id").is_none(), "{invalid}");
}

#[sqlx::test(migrations = false)]
async fn a_statement_422_carries_ticket_id_only_for_a_ticket_and_field_only_for_invalid(
    pool: PgPool,
) {
    let http = Http::new(&pool).await;
    let contract = http.register().await;
    let id = contract["id"].as_str().unwrap().to_string();
    let missing = Uuid::now_v7();
    let category = crate::infra::database::repositories(&pool)
        .categories
        .by_name(http.kit.company_id, "Receita de limpeza")
        .await
        .unwrap()
        .unwrap()
        .id();
    let confirm = |ticket_ids: Value| {
        json!({
            "service_contract_id": id,
            "contract_version": contract["version"],
            "ticket_ids": ticket_ids,
            "issued_on": "2026-11-20",
            "category_id": category,
            "total": 0,
        })
    };

    let (status, refused) = http
        .owner(
            Method::POST,
            "/service-statements",
            Some(confirm(json!([missing]))),
        )
        .await;
    let (invalid_status, invalid) = http
        .owner(
            Method::POST,
            "/service-statements",
            Some(confirm(json!([]))),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(code(&refused), "ticket_not_linkable", "{refused}");
    assert_eq!(refused["error"]["ticket_id"], json!(missing));
    assert!(refused["error"].get("field").is_none(), "{refused}");
    assert_eq!(
        invalid_status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{invalid}"
    );
    assert_eq!(code(&invalid), "invalid");
    assert_eq!(invalid["error"]["field"], "ticket_ids");
    assert!(invalid["error"].get("ticket_id").is_none(), "{invalid}");
}
