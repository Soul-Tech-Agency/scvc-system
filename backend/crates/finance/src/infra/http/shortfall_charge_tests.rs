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
use crate::application::ports::ticket_directory::ServiceTicketInfo;
use crate::application::usecases::fixtures::{Kit, inbox, moment, owner};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::service_contract::fixtures::ticket;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::payment_terms::add_business_days;
use crate::infra::database::export::export_company;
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
            kit.ports.purchase_requests.clone(),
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
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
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

impl Http {
    async fn charged_contract(&self) -> (String, String, Value) {
        let (_, created) = self
            .owner(
                Method::POST,
                "/service-contracts",
                Some(self.contract_body()),
            )
            .await;
        let id = created["data"]["id"].as_str().unwrap().to_string();
        let linked = ticket(&self.kit);
        self.owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [linked.id] })),
        )
        .await;
        self.exit(29_400_000).await;
        let (_, answer) = self
            .owner(
                Method::DELETE,
                &format!("/service-contracts/{id}/tickets/{}", linked.id),
                None,
            )
            .await;
        let charge = answer["data"]["shortfall_charge"].clone();
        (id, charge["id"].as_str().unwrap().to_string(), charge)
    }

    fn weighed(&self, grams: i64) -> ServiceTicketInfo {
        let mut weighed = ticket(&self.kit);
        weighed.final_weight_grams = Some(grams);
        self.kit
            .tickets
            .set_service(self.kit.company_id, weighed.clone());
        weighed
    }
}

#[sqlx::test(migrations = false)]
async fn approving_needs_the_permission_proposes_the_settings_term_and_creates_the_receivable(
    pool: PgPool,
) {
    let http = Http::new(&pool).await;
    sqlx::query(
        "INSERT INTO finance.settings
           (company_id, withdrawal_markup_per_sack, shortfall_charge_term_business_days)
         VALUES ($1, 0, 5)
         ON CONFLICT (company_id) DO UPDATE SET shortfall_charge_term_business_days = 5",
    )
    .bind(http.kit.company_id)
    .execute(&pool)
    .await
    .unwrap();
    let (_, charge_id, charge) = http.charged_contract().await;
    let version = charge["version"].as_i64().unwrap();
    let uri = |action: &str| format!("/waiver-shortfall-charges/{charge_id}{action}");

    let (_, got) = http
        .call(
            http.kit.member(&["withdrawal:read"]),
            Method::GET,
            &uri(""),
            None,
        )
        .await;
    let proposed = add_business_days(today(), 5);
    assert_eq!(got["data"]["proposed_due_on"], json!(proposed.to_string()));

    for granted in [
        &["withdrawal:read"][..],
        &["service_contract:update", "service_contract:read"][..],
    ] {
        let member = http.kit.member(granted);
        let (status, _) = http
            .call(
                member.clone(),
                Method::POST,
                &uri("/approve"),
                Some(json!({ "version": version, "fee_per_sack": 350 })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{granted:?}");
        let (status, _) = http
            .call(
                member,
                Method::POST,
                &uri("/dismiss"),
                Some(json!({ "version": version, "reason": "Acordo" })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{granted:?}");
    }

    let updater = http.kit.member(&["withdrawal:update"]);
    let yesterday = today().pred_opt().unwrap();
    for (body, field) in [
        (
            json!({ "version": version, "fee_per_sack": 350, "due_on": yesterday }),
            "due_on",
        ),
        (
            json!({ "version": version, "fee_per_sack": 0 }),
            "fee_per_sack",
        ),
        (
            json!({ "version": version, "fee_per_sack": -1 }),
            "fee_per_sack",
        ),
    ] {
        let (status, answer) = http
            .call(updater.clone(), Method::POST, &uri("/approve"), Some(body))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["field"], field, "{answer}");
    }
    for reason in ["", "   "] {
        let (status, answer) = http
            .call(
                updater.clone(),
                Method::POST,
                &uri("/dismiss"),
                Some(json!({ "version": version, "reason": reason })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["field"], "reason", "{answer}");
    }

    let (status, approved) = http
        .call(
            updater.clone(),
            Method::POST,
            &uri("/approve"),
            Some(json!({ "version": version, "fee_per_sack": 350 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    let data = &approved["data"];
    assert_eq!(data["status"], "approved");
    assert_eq!(data["fee_per_sack"], 350);
    assert_eq!(data["value"], 171_500);
    assert_eq!(data["due_on"], json!(proposed.to_string()));
    assert_eq!(data["proposed_due_on"], Value::Null);
    assert_eq!(data["version"], version + 1);
    assert_eq!(data["reductions"], json!([]));
    assert_eq!(data["decided_by"], json!(updater.user_id()));
    assert!(data["decided_at"].is_string(), "{data}");
    assert!(data["title_id"].is_string(), "{data}");
    assert_eq!(data["title_amount"], 171_500);
    assert_eq!(data["title_next_due_on"], json!(proposed.to_string()));

    let (_, listed) = http
        .call(
            http.kit.member(&["withdrawal:read"]),
            Method::GET,
            "/waiver-shortfall-charges?status=approved",
            None,
        )
        .await;
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["title_id"], data["title_id"]);
    let (_, pending) = http
        .owner(
            Method::GET,
            "/waiver-shortfall-charges?status=pending",
            None,
        )
        .await;
    assert_eq!(pending["meta"]["total"], 0);
    let (status, answer) = http
        .owner(Method::GET, "/waiver-shortfall-charges?status=paid", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["field"], "status");
}

#[sqlx::test(migrations = false)]
async fn another_company_neither_lists_reads_nor_decides_the_charge(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (_, charge_id, charge) = http.charged_contract().await;
    let version = charge["version"].as_i64().unwrap();
    let stranger = owner(Uuid::now_v7());

    let (status, listed) = http
        .call(
            stranger.clone(),
            Method::GET,
            "/waiver-shortfall-charges",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["meta"]["total"], 0);
    assert_eq!(listed["data"], json!([]));
    let uri = format!("/waiver-shortfall-charges/{charge_id}");
    let (status, _) = http.call(stranger.clone(), Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = http
        .call(
            stranger.clone(),
            Method::POST,
            &format!("{uri}/approve"),
            Some(json!({ "version": version, "fee_per_sack": 350 })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = http
        .call(
            stranger,
            Method::POST,
            &format!("{uri}/dismiss"),
            Some(json!({ "version": version, "reason": "Acordo" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, still) = http.owner(Method::GET, &uri, None).await;
    assert_eq!(still["data"]["status"], "pending");
    assert_eq!(still["data"]["version"], version);
}

#[sqlx::test(migrations = false)]
async fn a_relink_reduces_then_cancels_the_charge_and_the_export_has_them(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (id, charge_id, _) = http.charged_contract().await;
    let small = http.weighed(9_400_000);
    let (status, reduced) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [small.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{reduced}");
    assert_eq!(reduced["canceled_shortfall_charge_ids"], json!([]));
    assert_eq!(
        reduced["reduced_shortfall_charges"],
        json!([{
            "id": charge_id,
            "quantity_before": 29_400_000,
            "quantity_after": 20_000_000,
            "cause": "ticket_linked"
        }])
    );
    let (_, got) = http
        .owner(
            Method::GET,
            &format!("/waiver-shortfall-charges/{charge_id}"),
            None,
        )
        .await;
    assert_eq!(got["data"]["quantity"], 20_000_000);
    assert_eq!(got["data"]["original_quantity"], 29_400_000);
    assert_eq!(got["data"]["reduced"], true);
    let reductions = got["data"]["reductions"].as_array().unwrap();
    assert_eq!(reductions.len(), 1);
    assert_eq!(reductions[0]["ticket_id"], json!(small.id));
    assert_eq!(reductions[0]["cause"], "ticket_linked");

    let full = ticket(&http.kit);
    let (status, canceled) = http
        .owner(
            Method::POST,
            &format!("/service-contracts/{id}/tickets"),
            Some(json!({ "ticket_ids": [full.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{canceled}");
    assert_eq!(
        canceled["canceled_shortfall_charge_ids"],
        json!([charge_id])
    );
    assert_eq!(canceled["reduced_shortfall_charges"], json!([]));
    let (_, got) = http
        .owner(
            Method::GET,
            &format!("/waiver-shortfall-charges/{charge_id}"),
            None,
        )
        .await;
    assert_eq!(got["data"]["status"], "canceled");
    assert_eq!(got["data"]["cancel_cause"], "ticket_linked");
    let (_, contract) = http
        .owner(Method::GET, &format!("/service-contracts/{id}"), None)
        .await;
    assert_eq!(contract["data"]["pending_shortfall_charges"], 0);
    assert_eq!(
        contract["data"]["waiver_balance"]["remaining_quantity"],
        9_400_000
    );

    for linked in [&small, &full] {
        let entry: Option<Uuid> = sqlx::query_scalar(
            "SELECT entry_movement_id FROM finance.service_ticket_links WHERE ticket_id = $1",
        )
        .bind(linked.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(entry, linked.stock_movement_id);
    }

    let files = export_company(&pool, http.kit.company_id).await.unwrap();
    let file = |path: &str| {
        let entry = files.iter().find(|entry| entry.path() == path).unwrap();
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    };
    let charges = file("financeiro/cobrancas_de_isencao_excedida.csv");
    let charge_rows: Vec<&str> = charges.lines().skip(1).collect();
    assert_eq!(charge_rows.len(), 1, "{charges}");
    let row: Vec<&str> = charge_rows[0].split(';').collect();
    assert_eq!(row[0], charge_id);
    assert_eq!(row[1], id);
    assert_eq!((row[4], row[5]), ("20000", "29400"));
    assert_eq!(row[6], "Ticket desvinculado");
    assert_eq!(row[9], "Cancelada");
    assert!(!row[15].is_empty(), "{charges}");
    assert_eq!(row[16], full.id.to_string());
    assert_eq!(row[18], "");
    let reductions = file("financeiro/reducoes_das_cobrancas_de_isencao.csv");
    let reduction_rows: Vec<&str> = reductions.lines().skip(1).collect();
    assert_eq!(reduction_rows.len(), 1, "{reductions}");
    let row: Vec<&str> = reduction_rows[0].split(';').collect();
    assert_eq!(row[1], charge_id);
    assert_eq!((row[2], row[3]), ("29400", "20000"));
    assert_eq!(row[5], small.id.to_string());
    assert_eq!(row[7], "");
    let allocations = file("financeiro/alocacoes_de_isencao_das_retiradas.csv");
    let allocation_rows: Vec<&str> = allocations.lines().skip(1).collect();
    assert_eq!(allocation_rows.len(), 1, "{allocations}");
    let row: Vec<&str> = allocation_rows[0].split(';').collect();
    assert_eq!((row[2], row[3], row[4]), (id.as_str(), "29400", "1"));
    let withdrawals = file("financeiro/retiradas.csv");
    let withdrawal: Vec<&str> = withdrawals.lines().nth(1).unwrap().split(';').collect();
    assert_eq!(
        withdrawal[withdrawal.len() - 5..],
        [id.as_str(), "29400", "0", "", ""]
    );
}
