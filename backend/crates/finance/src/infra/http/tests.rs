use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::{
    BalanceChange, CompanyPurged, EventEnvelope, MovementRegistered, PurchaseRejected,
};
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, Caller, CallerKind};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::fiscal_note_directory::FakeFiscalNoteDirectory;
use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::planting_directory::FakePlantingDirectory;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::fakes::purchase_request_directory::FakePurchaseRequestDirectory;
use crate::application::ports::fakes::saved_dashboard_cards::FakeSavedDashboardCards;
use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
use crate::application::ports::harvest_catalog::HarvestInfo;
use crate::application::ports::partner_directory::{
    PartnerAccountHolder, PartnerBankAccount, PartnerPaymentAccount,
};
use crate::application::ports::product_catalog::ProductInfo;
use crate::application::ports::ticket_directory::TicketInfo;
use crate::application::queries::operation::OperationKind;
use crate::application::usecases::withholding::{GUIDE_REVERSAL_ACTIVE, SECOND_GUIDE_ACTIVE};
use crate::enterprise::value_objects::ticket_direction::TicketDirection;
use crate::infra::database::queries::{find_operation_ids, find_sales};
use crate::infra::database::testing::{migrate, outbox_types};
use crate::infra::events::subscribers;

mod shareholder_farms;

const SACK: i64 = 60_000;
/// A seed of the company in packages of 20 kg.
const SEED: Uuid = Uuid::from_u128(0x0192_f1c2_7a3b_7c4d_8e5f_6071_8293_a4b5);

struct Api {
    pool: PgPool,
    router: Router,
    shareholders: Router,
    company_id: Uuid,
    user_id: Uuid,
    producer: Uuid,
    buyer: Uuid,
    supplier: Uuid,
    carrier: Uuid,
    soybean: Uuid,
    diesel: Uuid,
    corn: Uuid,
    harvest: Uuid,
    old_harvest: Uuid,
    corn_harvest: Uuid,
    ticket: Uuid,
    partners: Arc<FakePartnerDirectory>,
    fiscal_notes: Arc<FakeFiscalNoteReader>,
    storage: Arc<InMemoryFileStorage>,
    stock: Arc<FakeStockDirectory>,
    tickets: Arc<FakeTicketDirectory>,
    members: Arc<FakeMemberDirectory>,
    owners: Arc<FakeOwnerDirectory>,
    plantings: Arc<FakePlantingDirectory>,
    purchase_requests: Arc<FakePurchaseRequestDirectory>,
    events: Vec<Arc<dyn shared_kernel::events::EventSubscriber>>,
}

fn product(id: Uuid, name: &str, category: &str, subcategory: &str, unit: &str) -> ProductInfo {
    ProductInfo {
        id,
        name: name.to_string(),
        category: category.to_string(),
        subcategory: Some(subcategory.to_string()),
        unit: unit.to_string(),
        package_grams: None,
    }
}

async fn api(pool: &PgPool) -> Api {
    migrate(pool).await;
    let company_id = Uuid::now_v7();
    let (producer, buyer, supplier, carrier) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let (soybean, diesel, corn) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (harvest, old_harvest, corn_harvest) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let ticket = Uuid::now_v7();
    let partners: Arc<FakePartnerDirectory> = Arc::new(
        FakePartnerDirectory::default()
            .with(company_id, producer, "João da Silva")
            .with(company_id, buyer, "Cerealista Boa Safra")
            .with(company_id, supplier, "Posto Estrada")
            .with(company_id, carrier, "Transportes Rápidos"),
    );
    let products: Arc<FakeProductCatalog> = Arc::new(
        FakeProductCatalog::default()
            .with(
                company_id,
                product(soybean, "Soja", "grain", "soybean", "kilogram"),
            )
            .with(
                company_id,
                product(diesel, "Diesel S10", "fuel", "diesel_s10", "liter"),
            )
            .with(
                company_id,
                product(corn, "Milho", "grain", "corn", "kilogram"),
            )
            .with(
                company_id,
                ProductInfo {
                    package_grams: Some(20_000),
                    ..product(SEED, "Semente Exemplo", "seed", "soybean", "kilogram")
                },
            ),
    );
    let harvests: Arc<FakeHarvestCatalog> = Arc::new(
        FakeHarvestCatalog::default()
            .with(
                company_id,
                HarvestInfo {
                    id: harvest,
                    name: "Soja 2025/26".to_string(),
                    crop: "soybean".to_string(),
                    starts_on: chrono::NaiveDate::from_ymd_opt(2025, 9, 1).unwrap(),
                    ends_on: chrono::NaiveDate::from_ymd_opt(2026, 4, 30).unwrap(),
                },
            )
            .with(
                company_id,
                HarvestInfo {
                    id: old_harvest,
                    name: "Soja 2024/25".to_string(),
                    crop: "soybean".to_string(),
                    starts_on: chrono::NaiveDate::from_ymd_opt(2024, 9, 1).unwrap(),
                    ends_on: chrono::NaiveDate::from_ymd_opt(2025, 4, 30).unwrap(),
                },
            )
            .with(
                company_id,
                HarvestInfo {
                    id: corn_harvest,
                    name: "Milho 2026".to_string(),
                    crop: "corn".to_string(),
                    starts_on: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                    ends_on: chrono::NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
                },
            ),
    );
    let tickets: Arc<FakeTicketDirectory> = Arc::new(FakeTicketDirectory::default().with(
        company_id,
        TicketInfo {
            id: ticket,
            scale_code: "000123".to_string(),
            direction: TicketDirection::Outbound,
            net_weight_kg: 32_450,
            carrier_id: Some(carrier),
            second_weighing_at: "2026-03-10T14:00:00Z".parse().unwrap(),
        },
    ));
    let stock = Arc::new(FakeStockDirectory::default());
    let members = Arc::new(FakeMemberDirectory::default());
    let owners = Arc::new(FakeOwnerDirectory::default());
    let plantings = Arc::new(FakePlantingDirectory::default());
    let purchase_requests = Arc::new(FakePurchaseRequestDirectory::default());
    let storage = Arc::new(InMemoryFileStorage::default());
    let fiscal_notes = Arc::new(FakeFiscalNoteReader::default());
    Api {
        pool: pool.clone(),
        router: super::with_fiscal_notes(
            router(
                pool.clone(),
                partners.clone(),
                products.clone(),
                harvests.clone(),
                tickets.clone(),
                stock.clone(),
                members.clone(),
                plantings.clone(),
                purchase_requests.clone(),
                storage.clone(),
            ),
            Arc::new(FakeFiscalNoteDirectory::default()),
            fiscal_notes.clone(),
        )
        .merge(super::withholdings_router(
            pool.clone(),
            partners.clone(),
            products.clone(),
            harvests.clone(),
            tickets.clone(),
            stock.clone(),
            members.clone(),
            plantings.clone(),
            purchase_requests.clone(),
            storage.clone(),
        ))
        .merge(sharing_router(
            pool.clone(),
            Arc::new(FakeOwnerDirectory::default()),
        ))
        .merge(super::not_charged_router(
            pool.clone(),
            partners.clone(),
            products.clone(),
            harvests.clone(),
            tickets.clone(),
            stock.clone(),
            members.clone(),
            plantings.clone(),
            purchase_requests.clone(),
            storage.clone(),
            NotChargedPreviewKey::new(&[7u8; 32]).unwrap(),
        ))
        .merge(super::card_preview_router(
            pool.clone(),
            Arc::new(FakeSavedDashboardCards),
        )),
        shareholders: shareholder_router(
            pool.clone(),
            partners.clone(),
            products.clone(),
            harvests.clone(),
            tickets.clone(),
            stock.clone(),
            members.clone(),
            plantings.clone(),
            purchase_requests.clone(),
            storage.clone(),
            owners.clone(),
        ),
        events: subscribers(
            pool.clone(),
            partners.clone(),
            products,
            harvests,
            tickets.clone(),
            stock.clone(),
            members.clone(),
            plantings.clone(),
            purchase_requests.clone(),
            storage.clone(),
        ),
        storage,
        company_id,
        user_id: Uuid::now_v7(),
        producer,
        buyer,
        supplier,
        carrier,
        soybean,
        diesel,
        corn,
        harvest,
        old_harvest,
        corn_harvest,
        ticket,
        partners,
        fiscal_notes,
        stock,
        tickets,
        members,
        owners,
        plantings,
        purchase_requests,
    }
}

/// The body every reversal of a payment needs.
fn reversal() -> Option<Value> {
    Some(json!({ "reason": "Lançada em duplicidade." }))
}

/// On the bill of an undone operation the request says whether another payment comes next.
fn stated_reversal(to_correct: bool) -> Option<Value> {
    Some(json!({ "reason": "Lançada em duplicidade.", "to_correct": to_correct }))
}

fn id(value: &Value) -> String {
    value["id"].as_str().unwrap().to_string()
}

impl Api {
    async fn call(
        &self,
        granted: Option<&[&str]>,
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
        extensions.insert(Caller::new(None, CallerKind::User(self.user_id)));
        extensions.insert(shared_kernel::value_objects::CompanyKind::GrainMerchant);
        extensions.insert(Actor::user(
            None,
            self.user_id,
            self.company_id,
            granted.is_none(),
            granted
                .unwrap_or_default()
                .iter()
                .map(|permission| permission.to_string())
                .collect::<BTreeSet<_>>(),
        ));
        let router = if uri.starts_with("/shareholder-") {
            &self.shareholders
        } else {
            &self.router
        };
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn owner(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(None, method, uri, body).await
    }

    async fn ok(&self, method: Method, uri: &str, body: Option<Value>) -> Value {
        let (status, body) = self.owner(method, uri, body).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn created(&self, uri: &str, body: Value) -> Value {
        let (status, body) = self.owner(Method::POST, uri, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }

    async fn error(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, String) {
        let (status, body) = self.owner(method, uri, body).await;
        (
            status,
            body["error"]["code"].as_str().unwrap_or("").to_string(),
        )
    }

    async fn category(&self, name: &str) -> String {
        let categories = self.ok(Method::GET, "/categories?per_page=100", None).await;
        categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == name)
            .map(id)
            .unwrap()
    }

    async fn deliver<E: shared_kernel::events::Event>(&self, event: &E) {
        let envelope = EventEnvelope::new(&Caller::system(None), event);
        let subscriber = self
            .events
            .iter()
            .find(|subscriber| subscriber.event_type() == E::TYPE)
            .unwrap();
        subscriber.handle(&envelope).await.unwrap();
    }

    fn movement(
        &self,
        kind: MovementKind,
        purpose: Option<TransferPurpose>,
        changes: Vec<(Option<Uuid>, i64)>,
    ) -> MovementRegistered {
        MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
            movement_id: Uuid::now_v7(),
            company_id: self.company_id,
            product_id: self.soybean,
            category: "grain".to_string(),
            kind,
            transfer_purpose: purpose,
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: "2026-03-10T15:00:00Z".parse().unwrap(),
            changes: changes
                .into_iter()
                .map(|(owner_id, delta)| BalanceChange {
                    company_id: self.company_id,
                    product_id: self.soybean,
                    owner_id,
                    harvest_id: Some(self.harvest),
                    delta,
                })
                .collect(),
        }
    }

    async fn contract(&self, kind: &str, sacks: i64, pricing: Value) -> Value {
        let partner = if kind == "purchase" {
            self.producer
        } else {
            self.buyer
        };
        let mut body = json!({
            "kind": kind,
            "partner_id": partner,
            "product_id": self.soybean,
            "harvest_id": self.harvest,
            "quantity": sacks * SACK,
            "delivery_from": "2026-01-01",
            "delivery_until": "2026-06-30",
        });
        for (key, value) in pricing.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.created("/contracts", body).await
    }
}

#[sqlx::test(migrations = false)]
async fn ac_15_a_card_is_registered_without_bank_details_and_read_back(pool: PgPool) {
    let api = api(&pool).await;

    let card = api
        .created(
            "/accounts",
            json!({ "name": "Cartão Visa", "kind": "card", "opening_balance": -25_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let refused = api
        .owner(
            Method::POST,
            "/accounts",
            Some(json!({
                "name": "Cartão Elo", "kind": "card", "opening_balance": 0, "opening_on": "2026-01-01",
                "bank": { "bank_code": "001", "branch": "1234", "number": "98765-0" }
            })),
        )
        .await;
    let accounts = api.ok(Method::GET, "/accounts", None).await;

    assert_eq!(card["kind"], "card");
    assert_eq!(card["bank"], Value::Null);
    assert_eq!(card["balance"], -25_000);
    assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.1["error"]["code"], "invalid");
    assert_eq!(refused.1["error"]["field"], "bank");
    assert_eq!(accounts["data"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn accounts_transactions_and_transfers_keep_the_balance(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 100_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let bank = api
        .created(
            "/accounts",
            json!({
                "name": "Banco do Brasil", "kind": "bank", "opening_balance": 0, "opening_on": "2026-01-01",
                "bank": { "bank_code": "001", "branch": "1234", "number": "98765-0" }
            }),
        )
        .await;
    let energy = api.category("Energia").await;
    let light = api
        .created(
            "/transactions",
            json!({ "account_id": cash["id"], "direction": "out", "amount": 32_000, "occurred_on": "2026-03-10", "description": "Luz", "category_id": energy }),
        )
        .await;
    let transfer = api
        .created(
            &format!("/accounts/{}/transfer", id(&cash)),
            json!({ "to_account_id": bank["id"], "amount": 50_000, "occurred_on": "2026-03-11", "description": "Depósito" }),
        )
        .await;

    let accounts = api.ok(Method::GET, "/accounts", None).await;
    let statement = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={}", id(&cash)),
            None,
        )
        .await;
    let by_category = api
        .ok(
            Method::GET,
            &format!("/transactions?category_id={energy}"),
            None,
        )
        .await;
    let (status, code) = api
        .error(Method::DELETE, &format!("/accounts/{}", id(&cash)), None)
        .await;
    let (locked, locked_code) = api
        .error(
            Method::PATCH,
            &format!("/accounts/{}", id(&cash)),
            Some(json!({ "opening_on": "2026-03-11" })),
        )
        .await;

    assert_eq!(light["balance_after"], 68_000);
    assert_eq!(light["category_name"], "Energia");
    assert_eq!(transfer["incoming"]["counterpart_account_name"], "Caixa");
    assert_eq!(accounts["data"][0]["name"], "Banco do Brasil");
    assert_eq!(accounts["data"][0]["balance"], 50_000);
    assert_eq!(accounts["data"][0]["bank"]["bank_code"], "001");
    assert_eq!(accounts["data"][1]["balance"], 18_000);
    assert_eq!(statement["data"][0]["balance_after"], 18_000);
    assert_eq!(
        statement["data"][0]["counterpart_account_name"],
        "Banco do Brasil"
    );
    assert_eq!(statement["data"][1]["balance_after"], 68_000);
    assert_eq!(by_category["meta"]["total"], 1);
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "account_has_balance")
    );
    assert_eq!(
        (locked, locked_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "account_has_transactions")
    );

    let side = api
        .ok(
            Method::DELETE,
            &format!(
                "/transactions/{}",
                transfer["incoming"]["id"].as_str().unwrap()
            ),
            reversal(),
        )
        .await;
    let after = api.ok(Method::GET, "/accounts", None).await;
    assert!(side["data"]["deleted_at"].is_string());
    assert_eq!(after["data"][0]["balance"], 0);
    assert_eq!(after["data"][1]["balance"], 68_000);
}

#[sqlx::test(migrations = false)]
async fn a_reversed_entry_stays_in_the_statement_with_its_reason_and_counts_as_zero(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 1_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let spend = async |amount: i64| {
        api.created(
            "/transactions",
            json!({ "account_id": cash["id"], "direction": "out", "amount": amount, "occurred_on": "2026-03-10", "description": "Luz", "category_id": energy }),
        )
        .await
    };
    let first = spend(100).await;
    let second = spend(200).await;
    spend(400).await;
    let uri = |entry: &Value| format!("/transactions/{}", id(entry));

    for body in [
        None,
        Some(json!({})),
        Some(json!({ "reason": null })),
        Some(json!({ "reason": "engano" })),
    ] {
        let (status, answer) = api.owner(Method::DELETE, &uri(&first), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "invalid");
        assert_eq!(answer["error"]["field"], "reason");
    }
    let misspelled = Some(json!({ "motivo": "Lancei duas vezes." }));
    let (status, answer) = api.owner(Method::DELETE, &uri(&first), misspelled).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let untouched = api.ok(Method::GET, "/transactions", None).await;
    assert_eq!(untouched["meta"]["total"], 3);
    api.ok(
        Method::DELETE,
        &uri(&first),
        Some(json!({ "reason": "Lancei duas vezes." })),
    )
    .await;
    api.ok(Method::DELETE, &uri(&second), reversal()).await;

    let live = api.ok(Method::GET, "/transactions", None).await;
    assert_eq!(live["meta"]["total"], 1);
    let every = "/transactions?include_reversed=true";
    let all = api.ok(Method::GET, every, None).await;
    let rows: Vec<(i64, i64, bool, Option<&str>)> = all["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["amount"].as_i64().unwrap(),
                entry["balance_after"].as_i64().unwrap(),
                entry["deleted_at"].is_string(),
                entry["reversal_reason"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (400, 600, false, None),
            (200, 1_000, true, Some("Lançada em duplicidade.")),
            (100, 1_000, true, Some("Lancei duas vezes.")),
        ]
    );
    let (_, clerk) = api
        .call(Some(&["transaction:read"]), Method::GET, every, None)
        .await;
    assert_eq!(clerk["meta"]["total"], 3);
    assert!(clerk["data"][2].get("reversal_reason").is_none(), "{clerk}");
    let accounts = api.ok(Method::GET, "/accounts", None).await;
    assert_eq!(accounts["data"][0]["balance"], 600);
    let report = api
        .ok(
            Method::GET,
            "/finance/reports/categories?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    let line = report["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["category_name"] == "Energia")
        .unwrap();
    assert_eq!(line["done"], 400);
}

#[sqlx::test(migrations = false)]
async fn money_inputs_take_up_to_one_hundred_billion_reais(pool: PgPool) {
    let api = api(&pool).await;
    let cap: i64 = 10_000_000_000_000;
    let account = |opening_balance: i64| json!({ "name": "Caixa", "kind": "cash", "opening_balance": opening_balance, "opening_on": "2026-01-01" });

    let (status, body) = api
        .owner(Method::POST, "/accounts", Some(account(cap + 1)))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        body["error"],
        json!({ "code": "invalid", "message": "Informe um valor de até R$ 100.000.000.000,00.", "field": "opening_balance" })
    );
    let cash = api.created("/accounts", account(cap)).await;
    assert_eq!(cash["opening_balance"], cap);

    let energy = api.category("Energia").await;
    let transaction = |amount: i64| json!({ "account_id": cash["id"], "direction": "out", "amount": amount, "occurred_on": "2026-03-10", "description": "Luz", "category_id": energy });
    let (status, body) = api
        .owner(Method::POST, "/transactions", Some(transaction(cap + 1)))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "amount");
    let light = api.created("/transactions", transaction(cap)).await;
    assert_eq!(light["amount"], cap);
}

#[sqlx::test(migrations = false)]
async fn a_title_is_settled_listed_with_totals_and_its_estorno_reopens_it(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia de março",
                "category_id": energy,
                "installments": [
                    { "due_on": "2999-05-10", "amount": 30_000 },
                    { "due_on": "2020-04-10", "amount": 20_000 }
                ]
            }),
        )
        .await;
    let settlement = api
        .created(
            "/settlements",
            json!({
                "title_id": title["id"], "version": 0, "installment_number": 1,
                "account_id": cash["id"], "amount": 5_000, "interest": 100, "settled_on": "2026-04-12"
            }),
        )
        .await;
    let (stale, stale_code) = api
        .error(
            Method::POST,
            "/settlements",
            Some(json!({
                "title_id": title["id"], "version": 0, "installment_number": 1,
                "account_id": cash["id"], "amount": 1, "settled_on": "2026-04-12"
            })),
        )
        .await;
    let (above, above_code) = api
        .error(
            Method::POST,
            "/settlements",
            Some(json!({
                "title_id": title["id"], "installment_number": 1,
                "account_id": cash["id"], "amount": 15_001, "settled_on": "2026-04-12"
            })),
        )
        .await;

    let detail = api
        .ok(Method::GET, &format!("/titles/{}", id(&title)), None)
        .await;
    let open = api
        .ok(Method::GET, "/titles?kind=payable&status=open", None)
        .await;
    let overdue = api.ok(Method::GET, "/titles?status=overdue", None).await;
    let statement = api.ok(Method::GET, "/transactions", None).await;

    assert_eq!(title["installments"][0]["due_on"], "2020-04-10");
    assert_eq!(detail["data"]["status"], "partial");
    assert_eq!(detail["data"]["settled_amount"], 5_000);
    assert_eq!(detail["data"]["settlements"][0]["account_name"], "Caixa");
    assert_eq!(detail["data"]["partner_name"], "Posto Estrada");
    assert_eq!(detail["data"]["version"], 1);
    assert_eq!(open["meta"]["total"], 1);
    assert_eq!(open["meta"]["totals"]["open_amount"], 45_000);
    assert_eq!(open["meta"]["totals"]["overdue_amount"], 15_000);
    assert_eq!(overdue["meta"]["total"], 1);
    assert_eq!(statement["data"][0]["amount"], 5_100);
    assert_eq!(statement["data"][0]["category_name"], "Energia");
    assert_eq!(statement["data"][0]["title_id"], title["id"]);
    assert_eq!(
        (stale, stale_code.as_str()),
        (StatusCode::CONFLICT, "conflict")
    );
    assert_eq!(
        (above, above_code.as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "settlement_exceeds_installment"
        )
    );

    api.ok(
        Method::DELETE,
        &format!("/settlements/{}", id(&settlement)),
        reversal(),
    )
    .await;
    let reopened = api
        .ok(Method::GET, &format!("/titles/{}", id(&title)), None)
        .await;
    let removed = api.ok(Method::GET, "/transactions", None).await;
    assert_eq!(reopened["data"]["status"], "open");
    assert_eq!(removed["meta"]["total"], 0);
    assert!(detail["data"].get("reversed_payments").is_none());
    let shown = &reopened["data"]["reversed_payments"][0];
    assert_eq!(shown["id"], settlement["id"]);
    assert_eq!(shown["account_name"], "Caixa");
    assert_eq!(shown["net"], 5_100);
    assert_eq!(shown["settled_on"], "2026-04-12");
    assert_eq!(shown["reason"], "Lançada em duplicidade.");
    assert_eq!(shown["no_money_moved"], false);
    let (_, clerk) = api
        .call(
            Some(&["title:read"]),
            Method::GET,
            &format!("/titles/{}", id(&title)),
            None,
        )
        .await;
    assert!(
        clerk["data"]["reversed_payments"][0]["reason"].is_null(),
        "{clerk}"
    );
    let gone = api
        .ok(Method::DELETE, &format!("/titles/{}", id(&title)), None)
        .await;
    assert!(gone["data"]["deleted_at"].is_string());
}

impl Api {
    async fn payable_to_the_supplier(&self) -> Value {
        let energy = self.category("Energia").await;
        self.created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": self.supplier, "description": "Energia de março",
                "category_id": energy,
                "installments": [{ "due_on": "2026-04-10", "amount": 20_000 }]
            }),
        )
        .await
    }
}

#[sqlx::test(migrations = false)]
async fn a_repeated_bill_answers_409_with_the_found_one_until_confirmed(pool: PgPool) {
    let api = api(&pool).await;
    let saved = api.payable_to_the_supplier().await;
    let mut body = json!({
        "kind": "payable", "partner_id": api.supplier, "description": "Outra energia",
        "category_id": api.category("Energia").await,
        "installments": [{ "due_on": "2026-04-10", "amount": 20_000 }]
    });

    let (status, refused) = api.owner(Method::POST, "/titles", Some(body.clone())).await;

    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["error"]["code"], "possible_duplicate_title");
    assert_eq!(
        refused["error"]["duplicates"],
        json!([{
            "id": saved["id"], "description": "Energia de março", "amount": 20_000,
            "due_on": "2026-04-10"
        }])
    );
    let list = api.ok(Method::GET, "/titles", None).await;
    assert_eq!(list["meta"]["total"], 1);

    body["confirm_duplicate"] = json!(true);
    let confirmed = api.created("/titles", body).await;
    assert_ne!(confirmed["id"], saved["id"]);
}

#[sqlx::test(migrations = false)]
async fn a_titles_detail_carries_the_partners_primary_payment_account(pool: PgPool) {
    let api = api(&pool).await;
    let title = api.payable_to_the_supplier().await;
    api.partners.set_payment_account(
        api.company_id,
        api.supplier,
        PartnerPaymentAccount {
            method: "bank_account".to_string(),
            pix: None,
            bank_account: Some(PartnerBankAccount {
                bank_code: "001".to_string(),
                branch: "1234-5".to_string(),
                number: "12345-6".to_string(),
                kind: "checking".to_string(),
            }),
            holder: Some(PartnerAccountHolder {
                name: "Maria da Silva".to_string(),
                document: "11144477735".to_string(),
            }),
            notes: None,
        },
    );

    let (status, detail) = api
        .call(
            Some(&["title:read", "partner_payment_account:read"]),
            Method::GET,
            &format!("/titles/{}", id(&title)),
            None,
        )
        .await;
    let list = api.ok(Method::GET, "/titles", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["data"]["partner_name"], "Posto Estrada");
    assert_eq!(
        detail["data"]["partner_payment_account"],
        json!({
            "method": "bank_account",
            "pix": null,
            "bank_account": { "bank_code": "001", "branch": "1234-5", "number": "12345-6", "kind": "checking" },
            "holder": { "name": "Maria da Silva", "document": "11144477735" },
            "notes": null
        })
    );
    assert!(title.get("partner_payment_account").is_none());
    assert!(list["data"][0].get("partner_payment_account").is_none());
}

#[sqlx::test(migrations = false)]
async fn a_titles_payment_account_is_null_without_an_account_or_without_permission(pool: PgPool) {
    let api = api(&pool).await;
    let title = api.payable_to_the_supplier().await;
    let uri = format!("/titles/{}", id(&title));

    let (_, without_account) = api
        .call(
            Some(&["title:read", "partner_payment_account:read"]),
            Method::GET,
            &uri,
            None,
        )
        .await;
    api.partners.set_payment_account(
        api.company_id,
        api.supplier,
        PartnerPaymentAccount {
            method: "boleto".to_string(),
            pix: None,
            bank_account: None,
            holder: None,
            notes: Some("o boleto chega por e-mail".to_string()),
        },
    );
    let (status, without_permission) = api
        .call(Some(&["title:read"]), Method::GET, &uri, None)
        .await;

    assert_eq!(status, StatusCode::OK);
    for body in [&without_account, &without_permission] {
        assert!(
            body["data"]
                .as_object()
                .unwrap()
                .contains_key("partner_payment_account")
        );
        assert_eq!(body["data"]["partner_payment_account"], Value::Null);
    }
}

#[sqlx::test(migrations = false)]
async fn a_receivables_payment_account_is_null_even_when_the_partner_has_one(pool: PgPool) {
    let api = api(&pool).await;
    let income = api.category("Outras receitas").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "receivable", "partner_id": api.buyer, "description": "Aluguel do armazém",
                "category_id": income,
                "installments": [{ "due_on": "2026-04-10", "amount": 20_000 }]
            }),
        )
        .await;
    api.partners.set_payment_account(
        api.company_id,
        api.buyer,
        PartnerPaymentAccount {
            method: "boleto".to_string(),
            pix: None,
            bank_account: None,
            holder: None,
            notes: None,
        },
    );

    let detail = api
        .ok(Method::GET, &format!("/titles/{}", id(&title)), None)
        .await;

    assert!(
        detail["data"]
            .as_object()
            .unwrap()
            .contains_key("partner_payment_account")
    );
    assert_eq!(detail["data"]["partner_payment_account"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn linked_contracts_show_coverage_and_margin_and_change_nothing_else(pool: PgPool) {
    let api = api(&pool).await;
    let purchase = api
        .contract(
            "purchase",
            500,
            json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "term", "payment_term_days": 30 }),
        )
        .await;
    let sale = api
        .contract(
            "sale",
            10_000,
            json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" }),
        )
        .await;
    let other_sale = api
        .contract(
            "sale",
            100,
            json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" }),
        )
        .await;

    let link = api
        .created(
            "/contract-links",
            json!({ "sale_contract_id": sale["id"], "purchase_contract_id": purchase["id"], "quantity": 500 * SACK }),
        )
        .await;
    let sale_view = api
        .ok(Method::GET, &format!("/contracts/{}", id(&sale)), None)
        .await;
    let purchase_view = api
        .ok(Method::GET, &format!("/contracts/{}", id(&purchase)), None)
        .await;
    let (exceeds, exceeds_code) = api
        .error(
            Method::POST,
            "/contract-links",
            Some(json!({ "sale_contract_id": other_sale["id"], "purchase_contract_id": purchase["id"], "quantity": SACK })),
        )
        .await;
    let titles = api.ok(Method::GET, "/titles", None).await;
    let purchases = api.ok(Method::GET, "/purchases", None).await;

    assert_eq!(
        link["sale_contract"]["partner_name"],
        "Cerealista Boa Safra"
    );
    assert_eq!(link["sale_contract"]["number"], sale["number"]);
    assert_eq!(link["purchase_contract"]["number"], purchase["number"]);
    assert_eq!(link["product_name"], "Soja");
    assert_eq!(sale_view["data"]["covered"], 500 * SACK);
    assert_eq!(sale_view["data"]["uncovered"], 9_500 * SACK);
    assert_eq!(sale_view["data"]["margin_per_sack"], 500);
    assert_eq!(sale_view["data"]["margin_total"], 250_000);
    assert_eq!(sale_view["data"]["margin_partial"], false);
    assert_eq!(sale_view["data"]["harvest_name"], "Soja 2025/26");
    assert_eq!(purchase_view["data"]["uncovered"], 0);
    assert_eq!(
        (exceeds, exceeds_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "link_exceeds_contract")
    );
    assert_eq!(titles["meta"]["total"], 0);
    assert_eq!(purchases["meta"]["total"], 0);

    let (other_harvest, other_harvest_code) = api
        .error(
            Method::POST,
            "/contracts",
            Some(json!({
                "kind": "purchase", "partner_id": api.producer, "product_id": api.soybean,
                "harvest_id": api.corn_harvest, "quantity": SACK, "pricing": "fixed",
                "price_per_sack": 1, "payment_modality": "on_delivery",
                "delivery_from": "2026-01-01", "delivery_until": "2026-06-30"
            })),
        )
        .await;
    let mut old_crop = api
        .contract(
            "purchase",
            10,
            json!({ "pricing": "fixed", "price_per_sack": 5_800, "payment_modality": "on_delivery" }),
        )
        .await;
    old_crop = api
        .ok(
            Method::PATCH,
            &format!("/contracts/{}", id(&old_crop)),
            Some(json!({ "harvest_id": api.old_harvest })),
        )
        .await["data"]
        .clone();
    let (not_linkable, not_linkable_code) = api
        .error(
            Method::POST,
            "/contract-links",
            Some(json!({ "sale_contract_id": other_sale["id"], "purchase_contract_id": old_crop["id"], "quantity": SACK })),
        )
        .await;
    assert_eq!(
        (not_linkable, not_linkable_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "contracts_not_linkable")
    );
    let (fixation, fixation_code) = api
        .error(
            Method::POST,
            "/fixations",
            Some(json!({ "contract_id": purchase["id"], "quantity": SACK, "price_per_sack": 1, "fixed_on": "2026-03-10" })),
        )
        .await;
    assert_eq!(
        (other_harvest, other_harvest_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "harvest_crop_mismatch")
    );
    assert_eq!(
        (fixation, fixation_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "fixation_not_allowed")
    );

    let removed = api
        .ok(
            Method::DELETE,
            &format!("/contract-links/{}", id(&link)),
            None,
        )
        .await;
    assert_eq!(removed["data"]["quantity"], 500 * SACK);
}

#[sqlx::test(migrations = false)]
async fn contracts_are_numbered_per_kind_and_renumbered_by_hand(pool: PgPool) {
    let api = api(&pool).await;
    let year = chrono::Datelike::year(&crate::enterprise::value_objects::calendar::today());
    let number = |sequence: u32| format!("{sequence:03}/{year}");
    let fixed =
        json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" });
    let typed = |number: &str| {
        let mut body = fixed.clone();
        body["number"] = json!(number);
        body
    };

    let first = api.contract("sale", 100, fixed.clone()).await;
    let second = api.contract("sale", 100, fixed.clone()).await;
    let buyers = api.contract("sale", 100, typed(" CT-7781 ")).await;
    let sale_next = api
        .ok(Method::GET, "/contracts/next-number?kind=sale", None)
        .await;
    let purchase_next = api
        .ok(Method::GET, "/contracts/next-number?kind=purchase", None)
        .await;
    let (forbidden, _) = api
        .call(
            Some(&["contract:read"]),
            Method::GET,
            "/contracts/next-number?kind=sale",
            None,
        )
        .await;
    let (no_kind, no_kind_code) = api.error(Method::GET, "/contracts/next-number", None).await;
    let mut repeated = typed(" ct-7781 ");
    repeated["kind"] = json!("sale");
    repeated["partner_id"] = json!(api.buyer);
    repeated["product_id"] = json!(api.soybean);
    repeated["harvest_id"] = json!(api.harvest);
    repeated["quantity"] = json!(SACK);
    repeated["delivery_from"] = json!("2026-01-01");
    repeated["delivery_until"] = json!("2026-06-30");
    let (in_use, in_use_body) = api.owner(Method::POST, "/contracts", Some(repeated)).await;
    let found = api
        .ok(Method::GET, "/contracts?number=%20ct-7781%20", None)
        .await;

    assert_eq!(first["number"], number(1));
    assert_eq!(second["number"], number(2));
    assert_eq!(buyers["number"], "CT-7781");
    assert_eq!(sale_next["data"]["number"], number(3));
    assert_eq!(purchase_next["data"]["number"], number(1));
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(
        (no_kind, no_kind_code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    assert_eq!(in_use, StatusCode::CONFLICT);
    assert_eq!(in_use_body["error"]["code"], "contract_number_in_use");
    assert_eq!(
        in_use_body["error"]["message"],
        "Já existe um contrato de venda com o número ct-7781."
    );
    assert_eq!(found["meta"]["total"], 1);
    assert_eq!(found["data"][0]["id"], buyers["id"]);

    api.ok(
        Method::POST,
        &format!("/contracts/{}/close", id(&second)),
        None,
    )
    .await;
    let renumbered = api
        .ok(
            Method::PATCH,
            &format!("/contracts/{}", id(&second)),
            Some(json!({ "number": "CT-9" })),
        )
        .await;
    let (cleared, cleared_body) = api
        .owner(
            Method::PATCH,
            &format!("/contracts/{}", id(&second)),
            Some(json!({ "number": null })),
        )
        .await;
    let (taken, taken_code) = api
        .error(
            Method::PATCH,
            &format!("/contracts/{}", id(&first)),
            Some(json!({ "number": "ct-9" })),
        )
        .await;

    assert_eq!(renumbered["data"]["number"], "CT-9");
    assert_eq!(renumbered["data"]["status"], "closed");
    assert_eq!(cleared, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(cleared_body["error"]["code"], "invalid");
    assert_eq!(cleared_body["error"]["field"], "number");
    assert_eq!(
        (taken, taken_code.as_str()),
        (StatusCode::CONFLICT, "contract_number_in_use")
    );
}

#[sqlx::test(migrations = false)]
async fn a_contract_removed_by_mistake_is_found_read_and_brought_back(pool: PgPool) {
    let api = api(&pool).await;
    api.members.set(api.company_id, api.user_id, "Maria");
    let terms = json!({
        "number": "902/2026", "pricing": "fixed", "price_per_sack": 6_500,
        "payment_modality": "on_delivery"
    });
    let contract = api.contract("sale", 500, terms.clone()).await;
    let uri = format!("/contracts/{}", id(&contract));
    let restore = format!("{uri}/restore");

    let (bare, refusal) = api.owner(Method::DELETE, &uri, None).await;
    let reason = json!({ "reason": "Digitado duas vezes" });
    let removed = api.ok(Method::DELETE, &uri, Some(reason)).await;
    let read = api.ok(Method::GET, &uri, None).await;
    let listed = api.ok(Method::GET, "/contracts?status=removed", None).await;
    let all = api.ok(Method::GET, "/contracts", None).await;
    let notices = api.ok(Method::GET, "/contracts/notices", None).await;
    let (changed, _) = api
        .error(Method::PATCH, &uri, Some(json!({ "notes": "Tarde" })))
        .await;
    let other = api.contract("sale", 500, terms).await;
    let version = json!({ "version": removed["data"]["version"] });
    api.partners.remove(api.company_id, api.buyer);
    let gone = api
        .error(Method::POST, &restore, Some(version.clone()))
        .await;
    api.partners
        .set(api.company_id, api.buyer, "Comprador Exemplo");
    let taken = api
        .error(Method::POST, &restore, Some(version.clone()))
        .await;
    api.ok(
        Method::PATCH,
        &format!("/contracts/{}", id(&other)),
        Some(json!({ "number": "903/2026" })),
    )
    .await;
    let restored = api.ok(Method::POST, &restore, Some(version.clone())).await;
    let second = api.error(Method::POST, &restore, Some(version)).await;
    let none = api.ok(Method::GET, "/contracts?status=removed", None).await;

    assert_eq!(bare, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refusal["error"]["field"], "reason");
    assert_eq!(
        refusal["error"]["message"],
        "Informe o motivo, com pelo menos 10 caracteres."
    );
    for shown in [&removed["data"], &read["data"], &listed["data"][0]] {
        assert_eq!(shown["id"], contract["id"]);
        assert!(!shown["deleted_at"].is_null());
        assert_eq!(shown["removed_by_name"], "Maria");
        assert_eq!(shown["removal_reason"], "Digitado duas vezes");
        assert_eq!(shown["version"], removed["data"]["version"]);
    }
    assert_eq!(all["meta"]["total"], 0);
    assert_eq!(notices["data"][0]["removal_reason"], "Digitado duas vezes");
    assert_eq!(changed, StatusCode::NOT_FOUND);
    assert_eq!(
        gone,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "contract_partner_removed".to_string()
        )
    );
    assert_eq!(
        taken,
        (StatusCode::CONFLICT, "contract_number_in_use".to_string())
    );
    assert!(restored["data"]["deleted_at"].is_null());
    assert_eq!(restored["data"]["number"], "902/2026");
    for absent in ["removed_by_name", "removal_reason", "version"] {
        assert!(restored["data"].get(absent).is_none(), "{absent}");
    }
    assert_eq!(second, (StatusCode::CONFLICT, "conflict".to_string()));
    assert_eq!(none["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_contract_closes_short_with_its_charge_through_the_route(pool: PgPool) {
    let api = api(&pool).await;
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 12_500 }),
    )
    .await;
    let contract = api
        .contract(
            "purchase",
            300,
            json!({ "pricing": "fixed", "price_per_sack": 11_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let uri = format!("/contracts/{}/close", id(&contract));
    let due_on = crate::enterprise::value_objects::calendar::today().to_string();
    let body = |amount: i64| json!({ "charge": { "amount": amount, "due_on": due_on } });

    let (forbidden, _) = api
        .call(
            Some(&["contract:update"]),
            Method::POST,
            &uri,
            Some(body(450_000)),
        )
        .await;
    let (unknown, unknown_code) = api
        .error(Method::POST, &uri, Some(json!({ "charges": body(1) })))
        .await;
    let (zero, zero_body) = api.owner(Method::POST, &uri, Some(body(0))).await;
    let closed = api.ok(Method::POST, &uri, Some(body(450_000))).await;
    let titles = api
        .ok(Method::GET, "/titles?origin=contract_shortfall", None)
        .await;

    assert_eq!(contract["shortfall"], Value::Null);
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(
        (unknown, unknown_code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(zero_body["error"]["field"], "charge.amount");
    assert_eq!(titles["meta"]["total"], 1);
    let title = &titles["data"][0];
    assert_eq!(title["kind"], "receivable");
    assert_eq!(title["origin_id"], contract["id"]);
    assert_eq!(title["open_amount"], 450_000);
    assert_eq!(closed["data"]["status"], "closed");
    assert_eq!(
        closed["data"]["shortfall"],
        json!({
            "owed_by": "partner",
            "quantity": 300 * SACK,
            "contract_price": 11_000,
            "board_price": 12_500,
            "suggested_amount": 450_000,
            "amount": 450_000,
            "title_id": title["id"],
        })
    );
}

#[sqlx::test(migrations = false)]
async fn reopening_a_contract_keeps_its_unpaid_charge_as_reversed_and_a_new_closing_charges_again(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "purchase",
            300,
            json!({ "pricing": "fixed", "price_per_sack": 11_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let uri = format!("/contracts/{}", id(&contract));
    let due_on = crate::enterprise::value_objects::calendar::today().to_string();
    let charge = |amount: i64| json!({ "charge": { "amount": amount, "due_on": due_on } });
    let first = api
        .ok(Method::POST, &format!("{uri}/close"), Some(charge(450_000)))
        .await["data"]["shortfall"]["title_id"]
        .clone();

    let reopened = api
        .ok(
            Method::POST,
            &format!("{uri}/reopen"),
            Some(json!({ "reason": "Encerrado por engano." })),
        )
        .await;
    let kept = api
        .ok(
            Method::GET,
            &format!("/titles/{}", first.as_str().unwrap()),
            None,
        )
        .await;
    let second = api
        .ok(Method::POST, &format!("{uri}/close"), Some(charge(300_000)))
        .await["data"]["shortfall"]["title_id"]
        .clone();

    assert_eq!(reopened["data"]["status"], "open");
    assert_eq!(reopened["data"]["shortfall"], Value::Null);
    assert_eq!(kept["data"]["status"], "reversed");
    assert_eq!(kept["data"]["open_amount"], 0);
    assert_eq!(kept["data"]["reversed_amount"], 450_000);
    assert!(second.is_string());
    assert_ne!(second, first);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_above_a_fixed_price_contract_answers_its_two_prices(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let contract = api
        .contract(
            "purchase",
            300,
            json!({ "pricing": "fixed", "price_per_sack": 11_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let body = |sacks: i64, price: Value, above: Value| {
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": sacks * SACK, "purchased_on": "2026-03-10", "price_per_sack": price,
            "contract": { "contract_id": contract["id"] }, "confirm_over_contract": true,
            "over_contract_quantity": above
        })
    };

    let one_price = api
        .created("/purchases", body(100, Value::Null, Value::Null))
        .await;
    for (above, status, code, now) in [
        (
            Value::Null,
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
            Value::Null,
        ),
        (
            json!(90 * SACK),
            StatusCode::CONFLICT,
            "over_contract_changed",
            json!(100 * SACK),
        ),
    ] {
        let (answered, refused) = api
            .owner(
                Method::POST,
                "/purchases",
                Some(body(300, json!(12_000), above)),
            )
            .await;
        assert_eq!(answered, status, "{refused}");
        assert_eq!(refused["error"]["code"], code);
        assert_eq!(refused["error"]["field"], "over_contract_quantity");
        assert_eq!(refused["error"]["over_contract"][0]["excess"], now);
    }
    let split = api
        .created("/purchases", body(300, json!(12_000), json!(100 * SACK)))
        .await;
    let uri = format!("/purchases/{}", id(&split));
    let read = api.ok(Method::GET, &uri, None).await;
    let (_, without_contracts) = api
        .call(Some(&["purchase:read"]), Method::GET, &uri, None)
        .await;

    assert!(one_price.get("over_contract").is_none());
    assert_eq!(
        without_contracts["data"]["over_contract"],
        json!({
            "contract_price_per_sack": 11_000, "quantity": null, "price_per_sack": 12_000,
            "value": null
        })
    );
    assert_eq!(
        split["over_contract"],
        json!({
            "contract_price_per_sack": 11_000, "quantity": 100 * SACK, "price_per_sack": 12_000,
            "value": 1_200_000
        })
    );
    assert_eq!(split["value"], 2_200_000 + 1_200_000);
    assert_eq!(read["data"]["over_contract"], split["over_contract"]);
    assert_eq!(read["data"]["title_amount"], 3_400_000);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_opened_from_a_note_tells_it_only_to_who_reads_notes(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let invoice_id = Uuid::now_v7();
    api.fiscal_notes.insert(
        api.company_id,
        super::title_from_fiscal_note_tests::note(invoice_id, Some(api.producer)),
    );
    let body = |invoice_id: Uuid| {
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 100 * SACK, "purchased_on": "2026-03-10", "fiscal_invoice_id": invoice_id
        })
    };
    let named = json!({ "invoice_id": invoice_id, "number": "981" });

    let (status, _) = api
        .call(
            Some(&["purchase:create"]),
            Method::POST,
            "/purchases",
            Some(body(invoice_id)),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let missing = api
        .error(Method::POST, "/purchases", Some(body(Uuid::now_v7())))
        .await;
    assert_eq!(missing, (StatusCode::NOT_FOUND, "not_found".to_string()));

    let saved = api.created("/purchases", body(invoice_id)).await;
    assert_eq!(saved["fiscal_note"], named);
    assert_eq!(saved["producer_note"], "with_note");
    let uri = format!("/purchases/{}", id(&saved));
    let read = api.ok(Method::GET, &uri, None).await;
    assert_eq!(read["data"]["fiscal_note"], named);
    let (_, blind) = api
        .call(Some(&["purchase:read"]), Method::GET, &uri, None)
        .await;
    assert_eq!(blind["data"]["id"], saved["id"]);
    assert_eq!(blind["data"]["fiscal_note"], Value::Null);

    for (granted, purchase_id) in [
        (None, Some(&saved["id"])),
        (Some(&["purchase:create", "invoice:read"][..]), None),
    ] {
        let (status, refused) = api
            .call(granted, Method::POST, "/purchases", Some(body(invoice_id)))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "invoice_has_purchase");
        assert_eq!(refused["error"].get("purchase_id"), purchase_id);
    }

    api.fiscal_notes
        .change(api.company_id, invoice_id, |note| note.active = false);
    let read = api.ok(Method::GET, &uri, None).await;
    assert_eq!(read["data"]["fiscal_note"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_fixation_takes_the_lousa_of_its_moment_and_keeps_it(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let morning = api
        .created(
            "/board-prices",
            json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 12_000 }),
        )
        .await;
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T14:00:00-03:00", "price_per_sack": 12_150 }),
    )
    .await;
    let contract = api
        .contract(
            "purchase",
            500,
            json!({ "pricing": "to_be_fixed", "premium": 100, "payment_modality": "on_fixation", "payment_term_days": 0 }),
        )
        .await;
    let day = api
        .ok(
            Method::GET,
            &format!(
                "/board-prices?product_id={}&in_effect_on=2026-03-10",
                api.soybean
            ),
            None,
        )
        .await;

    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 200 * SACK, "purchased_on": "2026-03-10",
                "contract": { "contract_id": contract["id"], "board_price_id": morning["id"] }
            }),
        )
        .await;
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T20:00:00-03:00", "price_per_sack": 13_000 }),
    )
    .await;
    let kept = api
        .ok(Method::GET, &format!("/purchases/{}", id(&purchase)), None)
        .await;
    let delivered = api
        .ok(Method::GET, &format!("/contracts/{}", id(&contract)), None)
        .await;
    let payable = api
        .ok(
            Method::GET,
            &format!("/titles?origin=purchase&origin_id={}", id(&purchase)),
            None,
        )
        .await;
    let (in_use, in_use_code) = api
        .error(
            Method::DELETE,
            &format!("/board-prices/{}", id(&morning)),
            None,
        )
        .await;
    let (too_much, too_much_code) = api
        .error(
            Method::POST,
            "/purchases",
            Some(json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 900 * SACK, "purchased_on": "2026-03-10",
                "contract": { "contract_id": contract["id"] }, "confirm_over_contract": true
            })),
        )
        .await;
    let earlier = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": SACK, "purchased_on": "2026-03-01", "spot_price": {}
            }),
        )
        .await;

    assert_eq!(day["meta"]["total"], 2);
    assert_eq!(kept["data"]["items"][0]["price_per_sack"], 12_100);
    assert_eq!(kept["data"]["items"][0]["board_price_id"], morning["id"]);
    assert_eq!(kept["data"]["value"], 2_420_000);
    assert_eq!(kept["data"]["contract_partner_name"], "João da Silva");
    assert_eq!(
        kept["data"]["contract_partner_id"],
        api.producer.to_string()
    );
    assert_eq!(kept["data"]["contract_number"], contract["number"]);
    assert_eq!(kept["data"]["title_amount"], 2_420_000);
    assert!(kept["data"]["stock_movement_id"].is_null());
    assert_eq!(delivered["data"]["delivered"], 200 * SACK);
    assert_eq!(delivered["data"]["missing"], 300 * SACK);
    assert_eq!(delivered["data"]["effective_price"], 12_100);
    assert_eq!(
        payable["data"][0]["installments"][0]["due_on"],
        "2026-03-10"
    );
    assert_eq!(payable["data"][0]["origin_status"], "priced");
    assert_eq!(
        (in_use, in_use_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "board_price_in_use")
    );
    assert_eq!(
        (too_much, too_much_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "purchase_above_balance")
    );
    assert_eq!(earlier["items"][0]["price_per_sack"], 13_000);
    assert!(
        outbox_types(&pool)
            .await
            .contains(&"PurchaseRegistered".to_string())
    );

    api.deliver(&MovementRegistered {
        purchase_id: Some(Uuid::parse_str(&id(&purchase)).unwrap()),
        ..api.movement(
            MovementKind::Transfer,
            Some(TransferPurpose::Purchase),
            vec![(Some(api.producer), -200 * SACK), (None, 200 * SACK)],
        )
    })
    .await;
    let moved = api
        .ok(Method::GET, &format!("/purchases/{}", id(&purchase)), None)
        .await;
    assert!(moved["data"]["stock_movement_id"].is_string());
}

#[sqlx::test(migrations = false)]
async fn a_purchase_takes_its_moment_and_its_price_never_follows_a_later_entry(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let lousa = |effective_at: &str, price: i64| json!({ "product_id": api.soybean, "effective_at": effective_at, "price_per_sack": price });
    api.created("/board-prices", lousa("2026-03-10T08:00:00-03:00", 12_000))
        .await;
    let last = api
        .created("/board-prices", lousa("2026-03-10T14:00:00-03:00", 12_150))
        .await;
    let body = |purchased_at: Value| {
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 10 * SACK, "purchased_on": "2026-03-10", "purchased_at": purchased_at,
            "spot_price": { "premium": 100 }
        })
    };

    let eleven = api
        .created("/purchases", body(json!("2026-03-10T11:00:00-03:00")))
        .await;
    let two = api
        .created("/purchases", body(json!("2026-03-10T17:00:00Z")))
        .await;
    let unknown = api.created("/purchases", body(Value::Null)).await;
    let mut unpriced = body(json!("2026-03-10T11:00:00-03:00"));
    unpriced.as_object_mut().unwrap().remove("spot_price");
    let waiting = api.created("/purchases", unpriced).await;

    assert_eq!(eleven["items"][0]["price_per_sack"], 12_250);
    assert_eq!(eleven["purchased_on"], "2026-03-10");
    assert_eq!(eleven["purchased_at"], "2026-03-10T14:00:00Z");
    assert_eq!(two["items"][0]["price_per_sack"], 12_250);
    assert_eq!(unknown["items"][0]["price_per_sack"], 12_250);
    assert_eq!(unknown["purchased_at"], Value::Null);

    let count = api.ok(Method::GET, "/purchases", None).await["meta"]["total"].clone();
    for (purchased_at, message) in [
        (
            "2999-03-10T11:00:00-03:00",
            "A data e a hora da compra não podem estar no futuro.",
        ),
        (
            "2026-03-11T00:00:00-03:00",
            "A hora informada não é do dia da compra.",
        ),
    ] {
        let (status, answer) = api
            .owner(Method::POST, "/purchases", Some(body(json!(purchased_at))))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "invalid");
        assert_eq!(answer["error"]["field"], "purchased_at");
        assert_eq!(answer["error"]["message"], message);
    }
    let uri = format!("/purchases/{}", id(&waiting));
    for (method, uri, sent) in [
        (
            Method::POST,
            "/purchases",
            body(json!("2026-03-10T11:00:00")),
        ),
        (
            Method::PATCH,
            uri.as_str(),
            json!({ "spot_price": {}, "purchased_at": "2026-03-10T15:00:00-03:00" }),
        ),
    ] {
        let (status, code) = api.error(method, uri, Some(sent)).await;
        assert_eq!(
            (status, code.as_str()),
            (StatusCode::BAD_REQUEST, "bad_request")
        );
    }

    api.created("/board-prices", lousa("2026-03-10T10:00:00-03:00", 12_500))
        .await;
    let priced = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "spot_price": { "premium": 100 } })),
        )
        .await;
    assert_eq!(priced["data"]["items"][0]["board_price_id"], last["id"]);
    assert_eq!(priced["data"]["purchased_at"], "2026-03-10T14:00:00Z");
    let kept = api
        .ok(Method::GET, &format!("/purchases/{}", id(&eleven)), None)
        .await;
    assert_eq!(kept["data"]["items"][0]["price_per_sack"], 12_250);
    assert_eq!(kept["data"]["items"][0]["board_price_id"], last["id"]);
    let listed = api.ok(Method::GET, "/purchases", None).await;
    assert_eq!(listed["meta"]["total"], count);
    let moments: Vec<bool> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|purchase| purchase["purchased_at"].is_string())
        .collect();
    assert_eq!(moments, [true, false, true, true]);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_above_what_the_producer_has_is_refused_confirmed_or_not(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        100 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 12_000 }),
    )
    .await;
    let body = |sacks: i64, confirm: bool| {
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": sacks * SACK, "purchased_on": "2026-03-10", "spot_price": {},
            "confirm_negative_balance": confirm
        })
    };

    for confirm in [false, true] {
        for (granted, message) in [
            (
                None,
                "O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra não pode passar disso.",
            ),
            (
                Some(["purchase:create"].as_slice()),
                "O produtor não tem essa quantidade nesta safra. Confira o saldo dele com quem cuida do estoque.",
            ),
        ] {
            let (status, refused) = api
                .call(
                    granted,
                    Method::POST,
                    "/purchases",
                    Some(body(130, confirm)),
                )
                .await;

            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(refused["error"]["code"], "purchase_above_balance");
            assert_eq!(refused["error"]["field"], "quantity");
            assert_eq!(refused["error"]["message"], message);
        }
    }
    let listed = api.ok(Method::GET, "/purchases", None).await;
    assert_eq!(listed["meta"]["total"], 0);
    let (status, whole) = api
        .owner(Method::POST, "/purchases", Some(body(100, true)))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{whole}");
    assert_eq!(whole["negative_balances"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn the_answer_about_the_producers_note_is_saved_changed_and_read(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    let tax = api
        .created(
            "/withholding-taxes",
            json!({ "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true, "payee_id": api.producer, "due_day": 20 }),
        )
        .await;
    let body = |extra: Value| {
        let mut body = json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 100 * SACK, "purchased_on": "2026-03-10", "spot_price": {}
        });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        body
    };

    let (status, unanswered) = api
        .owner(Method::POST, "/purchases", Some(body(json!({}))))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{unanswered}");
    assert_eq!(unanswered["error"]["field"], "producer_note");
    let to_come = api
        .created(
            "/purchases",
            body(json!({ "producer_note": "note_to_come" })),
        )
        .await;
    let without = api
        .created(
            "/purchases",
            body(json!({ "producer_note": "without_note", "withholding_tax_ids": [] })),
        )
        .await;

    assert_eq!(to_come["producer_note"], "note_to_come");
    assert_eq!(to_come["net_value"], 590_220);
    assert_eq!(without["producer_note"], "without_note");
    assert_eq!(without["net_value"], 600_000);
    assert_eq!(without["title_amount"], 600_000);

    let (status, answer) = api
        .owner(
            Method::POST,
            "/purchases",
            Some(body(
                json!({ "producer_note": "without_note", "withholding_tax_ids": [tax["id"]] }),
            )),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["field"], "withholding_tax_ids");
    let (status, code) = api
        .error(
            Method::POST,
            "/purchases",
            Some(body(json!({ "producer_note": "maybe" }))),
        )
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );

    let uri = format!("/purchases/{}", id(&without));
    api.ok(
        Method::PATCH,
        &uri,
        Some(json!({ "producer_note": "with_note", "withholding_tax_ids": [tax["id"]] })),
    )
    .await;
    let read = api.ok(Method::GET, &uri, None).await;
    assert_eq!(read["data"]["producer_note"], "with_note");
    assert_eq!(read["data"]["title_amount"], 590_220);
}

#[sqlx::test(migrations = false)]
async fn a_negative_balance_shows_in_the_harvest_position_as_owing(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        -30 * SACK,
    );
    let path = format!(
        "/finance/reports/harvest-position?harvest_id={}",
        api.harvest
    );

    let position = api.ok(Method::GET, &path, None).await;

    let product = &position["data"]["products"][0];
    assert_eq!(product["owners"][0]["quantity"], -30 * SACK);
    assert_eq!(product["third_party_total"], 0);
    assert_eq!(product["owing_total"], -30 * SACK);
    assert_eq!(product["silo_total"], -30 * SACK);
    assert_eq!(position["data"]["totals"]["owing_total"], -30 * SACK);
    assert_eq!(position["data"]["totals"]["silo_total"], -30 * SACK);
}

#[sqlx::test(migrations = false)]
async fn a_rejected_purchase_is_canceled_with_its_code(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        None,
        10 * SACK,
    );
    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean,
                "quantity": 10 * SACK, "purchased_on": "2026-03-10"
            }),
        )
        .await;

    api.deliver(&PurchaseRejected {
        purchase_id: Uuid::parse_str(&id(&purchase)).unwrap(),
        company_id: api.company_id,
        code: "invalid".to_string(),
    })
    .await;

    let rejected = api
        .ok(Method::GET, &format!("/purchases/{}", id(&purchase)), None)
        .await;
    assert_eq!(rejected["data"]["status"], "canceled");
    assert_eq!(rejected["data"]["rejection_code"], "invalid");
}

#[sqlx::test(migrations = false)]
async fn the_bill_of_an_undone_purchase_ends_reversed_at_once_or_with_its_last_payment(
    pool: PgPool,
) {
    let api = api(&pool).await;
    api.members.set(api.company_id, api.user_id, "Maria");
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        None,
        20 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 12_000 }),
    )
    .await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;

    for paid in [false, true] {
        let purchase = api
            .created(
                "/purchases",
                json!({
                    "producer_id": api.producer, "product_id": api.soybean,
                    "quantity": 10 * SACK, "purchased_on": "2026-03-10", "spot_price": {}
                }),
            )
            .await;
        let bills = format!("/titles?origin=purchase&origin_id={}", id(&purchase));
        let bill = api.ok(Method::GET, &bills, None).await["data"][0].clone();
        let mut payment = None;
        if paid {
            payment = Some(
                api.created(
                    "/settlements",
                    json!({
                        "title_id": bill["id"], "installment_number": 1,
                        "account_id": cash["id"], "amount": bill["amount"],
                        "settled_on": "2026-03-12"
                    }),
                )
                .await,
            );
        }

        api.deliver(&PurchaseRejected {
            purchase_id: Uuid::parse_str(&id(&purchase)).unwrap(),
            company_id: api.company_id,
            code: "insufficient_stock".to_string(),
        })
        .await;
        if let Some(payment) = &payment {
            let kept = api.ok(Method::GET, &bills, None).await["data"][0].clone();
            assert_eq!(kept["status"], "settled");
            let path = format!("/settlements/{}", id(payment));
            let (status, unstated) = api.owner(Method::DELETE, &path, reversal()).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(unstated["error"]["field"], "to_correct");
            assert_eq!(
                unstated["error"]["message"],
                "A operação desta conta foi desfeita. Recarregue a página e estorne a baixa de novo. Nada foi estornado."
            );
            for (method, body) in [
                (Method::DELETE, stated_reversal(true)),
                (Method::PATCH, Some(json!({}))),
            ] {
                assert_eq!(
                    api.error(method, &path, body).await,
                    (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "correction_of_undone_operation".to_string()
                    )
                );
            }
            let untouched = api.ok(Method::GET, &path, None).await;
            assert_eq!(untouched["data"]["deleted_at"], Value::Null);
            api.ok(Method::DELETE, &path, stated_reversal(false)).await;
        }

        let ended = api.ok(Method::GET, &bills, None).await["data"][0].clone();
        assert_eq!(ended["id"], bill["id"]);
        assert_eq!(ended["status"], "reversed");
        assert_eq!(ended["open_amount"], 0);
        assert_eq!(ended["reversed_amount"], bill["amount"]);
        assert_eq!(ended["settled_amount"], 0);
        let open = api
            .ok(Method::GET, &format!("{bills}&status=open"), None)
            .await;
        assert_eq!(open["meta"]["total"], 0);
        let shown = api
            .ok(Method::GET, &format!("/titles/{}", id(&bill)), None)
            .await;
        let (reason, by_name) = match paid {
            true => ("Compra desfeita", json!("Maria")),
            false => ("Compra recusada pelo estoque", Value::Null),
        };
        let line = &shown["data"]["settlements"][0];
        assert_eq!(
            line["reversal"],
            json!({ "reason": reason, "by_name": by_name })
        );
        assert_eq!(
            shown["data"]["reversals"],
            json!([{
                "on": line["settled_on"], "amount": bill["amount"], "reason": reason,
                "by_name": by_name, "purchase_id": null, "product_name": null,
                "purchased_on": null
            }])
        );
        assert_eq!(shown["data"].get("guide_reversal_active"), None);
    }
}

#[sqlx::test(migrations = false)]
async fn a_payment_reversed_at_the_moment_of_the_undo_leaves_no_open_bill(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        None,
        10 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 12_000 }),
    )
    .await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean,
                "quantity": 10 * SACK, "purchased_on": "2026-03-10", "spot_price": {}
            }),
        )
        .await;
    let bills = format!("/titles?origin=purchase&origin_id={}", id(&purchase));
    let bill = api.ok(Method::GET, &bills, None).await["data"][0].clone();
    let payment = api
        .created(
            "/settlements",
            json!({
                "title_id": bill["id"], "installment_number": 1, "account_id": cash["id"],
                "amount": bill["amount"], "settled_on": "2026-03-12"
            }),
        )
        .await;
    let path = format!("/settlements/{}", id(&payment));
    let undo = EventEnvelope::new(
        &Caller::system(None),
        &PurchaseRejected {
            purchase_id: Uuid::parse_str(&id(&purchase)).unwrap(),
            company_id: api.company_id,
            code: "insufficient_stock".to_string(),
        },
    );
    let subscriber = api
        .events
        .iter()
        .find(|subscriber| subscriber.event_type() == "PurchaseRejected")
        .unwrap();
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE")
        .bind(Uuid::parse_str(&id(&bill)).unwrap())
        .execute(&mut *held)
        .await
        .unwrap();

    let (undone, (status, body), ()) = tokio::join!(
        subscriber.handle(&undo),
        api.owner(Method::DELETE, &path, stated_reversal(false)),
        async {
            both_wait_on_a_lock(&pool).await;
            held.commit().await.unwrap();
        }
    );

    if undone.is_ok() {
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        api.ok(Method::DELETE, &path, stated_reversal(false)).await;
    } else {
        assert_eq!(status, StatusCode::OK, "{body}");
        subscriber.handle(&undo).await.unwrap();
    }
    let ended = api.ok(Method::GET, &bills, None).await["data"][0].clone();
    assert_eq!(ended["id"], bill["id"]);
    assert_eq!(ended["status"], "reversed");
    assert_eq!(ended["open_amount"], 0);
    assert_eq!(ended["reversed_amount"], bill["amount"]);
}

/// Each one read what it needed before its commit stopped, so both decided on the paid bill.
async fn both_wait_on_a_lock(pool: &PgPool) {
    for _ in 0..500 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting == 2 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the two commits never waited together");
}

#[sqlx::test(migrations = false)]
async fn the_paid_freight_of_an_undone_input_purchase_goes_with_its_last_payment(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let fuel = api.category("Combustível").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.supplier, "purchased_on": "2026-03-10", "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 600_000 }],
                "installments": [{ "due_on": "2026-04-10", "amount": 600_000 }],
                "freight": { "value": 10_000, "carrier_id": api.carrier, "due_on": "2026-04-10" }
            }),
        )
        .await;
    let bills = "/titles?origin=freight";
    let bill = api.ok(Method::GET, bills, None).await["data"][0].clone();
    let payment = api
        .created(
            "/settlements",
            json!({
                "title_id": bill["id"], "installment_number": 1, "account_id": cash["id"],
                "amount": 10_000, "settled_on": "2026-03-12"
            }),
        )
        .await;
    api.deliver(&MovementRegistered {
        category: "fuel".to_string(),
        product_id: api.diesel,
        input_purchase_id: Some(Uuid::parse_str(&id(&purchase)).unwrap()),
        ..api.movement(MovementKind::Reversal, None, vec![])
    })
    .await;
    let freight = format!("/freights/{}", bill["origin_id"].as_str().unwrap());
    api.ok(Method::GET, &freight, None).await;

    api.ok(
        Method::DELETE,
        &format!("/settlements/{}", id(&payment)),
        stated_reversal(false),
    )
    .await;

    let ended = api
        .ok(Method::GET, &format!("/titles/{}", id(&bill)), None)
        .await;
    assert_eq!(ended["data"]["status"], "reversed");
    assert_eq!(ended["data"]["open_amount"], 0);
    let (status, _) = api.owner(Method::GET, &freight, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn a_fixation_prices_the_delivered_sales_and_a_later_delivery_raises_its_receivable(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "sale",
            2_000,
            json!({ "pricing": "to_be_fixed", "payment_modality": "on_fixation", "payment_term_days": 10 }),
        )
        .await;
    let first = MovementRegistered {
        counterparty_id: Some(api.buyer),
        source_ticket_id: Some(api.ticket),
        ..api.movement(MovementKind::Exit, None, vec![(None, -600 * SACK)])
    };
    api.deliver(&first).await;
    let sales = api
        .ok(
            Method::GET,
            &format!("/sales?movement_id={}", first.movement_id),
            None,
        )
        .await;
    let sale_id = id(&sales["data"][0]);
    api.ok(
        Method::PATCH,
        &format!("/sales/{sale_id}"),
        Some(json!({ "contract_id": contract["id"] })),
    )
    .await;

    let fixation = api
        .created(
            "/fixations",
            json!({ "contract_id": contract["id"], "quantity": 1_000 * SACK, "price_per_sack": 13_000, "fixed_on": "2026-03-12" }),
        )
        .await;
    let priced = api
        .ok(Method::GET, &format!("/sales/{sale_id}"), None)
        .await;

    let later = MovementRegistered {
        counterparty_id: Some(api.buyer),
        ..api.movement(MovementKind::Exit, None, vec![(None, -400 * SACK)])
    };
    api.deliver(&later).await;
    let later_sale = api
        .ok(
            Method::GET,
            &format!("/sales?movement_id={}", later.movement_id),
            None,
        )
        .await;
    api.ok(
        Method::PATCH,
        &format!("/sales/{}", id(&later_sale["data"][0])),
        Some(json!({ "contract_id": contract["id"] })),
    )
    .await;
    let receivable = api
        .ok(
            Method::GET,
            &format!("/titles?origin=fixation&origin_id={}", id(&fixation)),
            None,
        )
        .await;
    let figures = api
        .ok(Method::GET, &format!("/contracts/{}", id(&contract)), None)
        .await;
    let summaries = find_sales(
        &api.pool,
        api.company_id,
        &[Uuid::parse_str(&sale_id).unwrap()],
    )
    .await
    .unwrap();

    assert_eq!(fixation["used_quantity"], 600 * SACK);
    assert_eq!(fixation["receivable_amount"], 7_800_000);
    assert_eq!(priced["data"]["status"], "priced");
    assert_eq!(priced["data"]["ticket_scale_code"], "000123");
    assert_eq!(priced["data"]["contract_number"], contract["number"]);
    assert_eq!(
        priced["data"]["items"][0]["fixation_fixed_on"],
        "2026-03-12"
    );
    assert_eq!(receivable["data"][0]["amount"], 13_000_000);
    assert_eq!(
        receivable["data"][0]["installments"][0]["due_on"],
        "2026-03-22"
    );
    assert_eq!(figures["data"]["fixed"], 1_000 * SACK);
    assert_eq!(figures["data"]["delivered"], 1_000 * SACK);
    assert_eq!(figures["data"]["unpriced_delivered"], 0);
    assert_eq!(figures["data"]["effective_price"], 13_000);
    assert_eq!(summaries[0].value, 7_800_000);
    assert_eq!(summaries[0].installments[0].amount, 7_800_000);

    let reversal = MovementRegistered {
        movement_id: Uuid::now_v7(),
        kind: MovementKind::Reversal,
        reverses_id: Some(later.movement_id),
        changes: vec![BalanceChange {
            delta: 400 * SACK,
            ..later.changes[0].clone()
        }],
        ..later.clone()
    };
    api.deliver(&reversal).await;
    let after = api
        .ok(
            Method::GET,
            &format!("/titles?origin=fixation&origin_id={}", id(&fixation)),
            None,
        )
        .await;
    assert_eq!(after["data"][0]["amount"], 13_000_000);
    assert_eq!(after["data"][0]["reversed_amount"], 5_200_000);
    assert_eq!(after["data"][0]["open_amount"], 7_800_000);
    let fixation = api
        .ok(Method::GET, &format!("/fixations/{}", id(&fixation)), None)
        .await;
    assert_eq!(fixation["data"]["receivable_amount"], 7_800_000);

    api.partners.remove(api.company_id, api.buyer);
    let sold = api
        .ok(Method::GET, &format!("/sales/{sale_id}"), None)
        .await;
    let allocation = &sold["data"]["allocations"][0];
    assert_eq!(allocation["contract_id"], contract["id"]);
    assert!(allocation["contract_partner_id"].is_null(), "{allocation}");
    assert!(
        allocation["contract_partner_name"].is_null(),
        "{allocation}"
    );
}

impl Api {
    async fn sale_of(&self, exit: &MovementRegistered) -> String {
        self.deliver(exit).await;
        id(&self
            .ok(
                Method::GET,
                &format!("/sales?movement_id={}", exit.movement_id),
                None,
            )
            .await["data"][0])
    }

    fn exit_to(&self, buyer: Option<Uuid>, sacks_count: i64) -> MovementRegistered {
        MovementRegistered {
            counterparty_id: buyer,
            ..self.movement(MovementKind::Exit, None, vec![(None, -sacks_count * SACK)])
        }
    }

    async fn price_sale(&self, sale_id: &str, price_per_sack: i64) {
        self.ok(
            Method::PATCH,
            &format!("/sales/{sale_id}"),
            Some(json!({ "price_per_sack": price_per_sack })),
        )
        .await;
    }

    async fn summary(&self, sale_id: &str) -> (String, bool) {
        let summary = find_sales(
            &self.pool,
            self.company_id,
            &[Uuid::parse_str(sale_id).unwrap()],
        )
        .await
        .unwrap()
        .remove(0);
        (summary.status, summary.fully_priced)
    }
}

#[sqlx::test(migrations = false)]
async fn the_sale_summary_tells_a_priced_sale_from_one_without_a_price(pool: PgPool) {
    let api = api(&pool).await;
    let pending = api.sale_of(&api.exit_to(Some(api.buyer), 100)).await;
    let priced = api.sale_of(&api.exit_to(Some(api.buyer), 100)).await;
    api.price_sale(&priced, 12_000).await;

    assert_eq!(api.summary(&pending).await, ("pending".to_string(), false));
    assert_eq!(api.summary(&priced).await, ("priced".to_string(), true));
}

#[sqlx::test(migrations = false)]
async fn the_sale_summary_shows_a_sale_priced_without_a_buyer_as_pending(pool: PgPool) {
    let api = api(&pool).await;
    let sale = api.sale_of(&api.exit_to(None, 100)).await;
    api.price_sale(&sale, 12_000).await;

    assert_eq!(api.summary(&sale).await, ("pending".to_string(), true));
}

#[sqlx::test(migrations = false)]
async fn the_sale_summary_shows_a_canceled_sale(pool: PgPool) {
    let api = api(&pool).await;
    let sale = api.sale_of(&api.exit_to(Some(api.buyer), 100)).await;
    api.ok(Method::POST, &format!("/sales/{sale}/cancel"), None)
        .await;

    assert_eq!(api.summary(&sale).await, ("canceled".to_string(), false));
}

#[sqlx::test(migrations = false)]
async fn the_sale_summary_shows_a_reversed_priced_sale_as_canceled_though_fully_priced(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let exit = api.exit_to(Some(api.buyer), 100);
    let sale = api.sale_of(&exit).await;
    api.price_sale(&sale, 12_000).await;
    api.deliver(&api.reversal(&exit)).await;

    assert_eq!(api.summary(&sale).await, ("canceled".to_string(), true));
}

#[sqlx::test(migrations = false)]
async fn a_sale_not_charged_takes_the_commission_back_for_good(pool: PgPool) {
    use crate::application::usecases::fixtures::{Kit, owner};
    use crate::application::usecases::not_charged::NotChargedInput;
    use crate::application::usecases::not_charged::preview::PreviewNotChargedUseCase;
    use crate::application::usecases::not_charged::register::{
        RegisterNotChargedRequest, RegisterNotChargedUseCase,
    };
    use crate::application::usecases::not_charged::reverse::{
        ReverseOffsetRequest, ReverseOffsetUseCase,
    };

    let api = api(&pool).await;
    let broker = Uuid::now_v7();
    api.partners.set(api.company_id, broker, "Corretor Exemplo");
    let contract = api
        .contract(
            "sale",
            1_000,
            json!({
                "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery",
                "brokerage": {
                    "broker_id": broker, "rate": { "kind": "per_sack", "value": 10 },
                    "due_on": "2026-06-30"
                }
            }),
        )
        .await;
    api.deliver_exit(100, &contract).await;
    let bill = api
        .ok(Method::GET, "/titles?origin=sale_allocation", None)
        .await["data"][0]
        .clone();
    let title_id = Uuid::parse_str(&id(&bill)).unwrap();
    let repositories = crate::infra::database::repositories(&pool);
    let ports = Kit::new().ports.clone();
    let key = || NotChargedPreviewKey::new(&[7u8; 32]).unwrap();
    let actor = owner(api.company_id);
    let input = || NotChargedInput {
        title_id,
        amount: 1_200_000,
        settled_on: crate::enterprise::value_objects::calendar::today(),
        reason: "Combinado com o dono: não será cobrado.".to_string(),
        version: bill["version"].as_i64().unwrap(),
        reverse_commission: true,
    };
    let preview_token = PreviewNotChargedUseCase::new(repositories.clone(), ports.clone(), key())
        .handle(&actor, input())
        .await
        .unwrap()
        .data
        .preview_token
        .unwrap();

    let registered = RegisterNotChargedUseCase::new(repositories.clone(), ports.clone(), key())
        .handle(
            &actor,
            RegisterNotChargedRequest {
                input: input(),
                preview_token,
                retry: None,
            },
        )
        .await
        .unwrap()
        .data
        .title;

    let written: Vec<(String, String, i64, Uuid)> = sqlx::query_as(
        "SELECT r.reason_code, r.reason, r.amount, o.id
         FROM finance.commission_reversals r
         JOIN finance.commissions c ON c.id = r.commission_id AND c.status = 'reversed'
         JOIN finance.offsets o ON o.id = r.offset_id AND o.purpose = 'not_charged'
         WHERE r.company_id = $1",
    )
    .bind(api.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let [(code, reason, amount, offset_id)] = written.as_slice() else {
        panic!("one reversal: {written:?}");
    };
    assert_eq!(
        (code.as_str(), reason.as_str(), *amount),
        ("not_charged", "Não cobrado", 1_000)
    );
    let payables = api.ok(Method::GET, "/titles?origin=brokerage", None).await;
    assert_eq!(payables["meta"]["total"], 0);

    ReverseOffsetUseCase::new(repositories, ports)
        .handle(
            &actor,
            ReverseOffsetRequest {
                id: *offset_id,
                reason: "Lançado na conta errada.".to_string(),
                version: registered.version(),
            },
        )
        .await
        .unwrap();

    let title = api
        .ok(Method::GET, &format!("/titles/{title_id}"), None)
        .await["data"]
        .clone();
    assert_eq!(title["open_amount"], 1_200_000);
    assert_eq!(title["not_charged"][0]["commission_reversed"], true);
    let totals = api.ok(Method::GET, "/commissions", None).await["meta"]["totals"].clone();
    assert_eq!(totals["earned"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_reversal_reverses_the_money_and_leaves_every_account_balance_as_it_was(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let broker = Uuid::now_v7();
    api.partners.set(api.company_id, broker, "Kit Magno");
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 100_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let contract = api
        .contract(
            "sale",
            1_000,
            json!({
                "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery",
                "brokerage": {
                    "broker_id": broker, "rate": { "kind": "per_sack", "value": 10 },
                    "due_on": "2026-06-30"
                }
            }),
        )
        .await;
    let (kept, first) = api.deliver_exit(100, &contract).await;
    let (exit, second) = api.deliver_exit(200, &contract).await;
    let payable = api.ok(Method::GET, "/titles?origin=brokerage", None).await["data"][0].clone();
    assert_eq!(payable["amount"], 3_000);
    api.created(
        "/settlements",
        json!({
            "title_id": payable["id"], "installment_number": 1, "account_id": cash["id"],
            "amount": 1_500, "settled_on": "2026-03-20"
        }),
    )
    .await;
    let balances = api.ok(Method::GET, "/accounts", None).await;
    let entries = api.ok(Method::GET, "/transactions", None).await["meta"]["total"].clone();

    api.deliver(&api.reversal(&exit)).await;

    assert_eq!(api.ok(Method::GET, "/accounts", None).await, balances);
    assert_eq!(
        api.ok(Method::GET, "/transactions", None).await["meta"]["total"],
        entries
    );
    let sale = api.ok(Method::GET, &format!("/sales/{second}"), None).await;
    assert_eq!(sale["data"]["status"], "canceled");
    let receivables = |sale: String| {
        let api = &api;
        async move {
            let sale = api.ok(Method::GET, &format!("/sales/{sale}"), None).await;
            let allocation = id(&sale["data"]["allocations"][0]);
            api.ok(
                Method::GET,
                &format!("/titles?origin=sale_allocation&origin_id={allocation}"),
                None,
            )
            .await["data"]
                .clone()
        }
    };
    let reversed = receivables(second).await;
    assert_eq!(reversed[0]["status"], "reversed");
    assert_eq!(reversed[0]["reversed_amount"], 2_400_000);
    assert_eq!(receivables(first).await[0]["status"], "open");
    let payable = api.ok(Method::GET, "/titles?origin=brokerage", None).await["data"][0].clone();
    assert_eq!(payable["amount"], 1_500);
    assert_eq!(payable["status"], "settled");
    let written: Vec<(String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT r.reason, r.amount, d.amount
         FROM finance.commission_reversals r
         JOIN finance.commissions c ON c.id = r.commission_id AND c.status = 'reversed'
         LEFT JOIN finance.broker_debit_proposals d ON d.commission_reversal_id = r.id
         WHERE r.company_id = $1",
    )
    .bind(api.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        written,
        [("Ticket estornado".to_string(), 2_000, Some(500))]
    );
    let files = crate::infra::database::export::export_company(&pool, api.company_id)
        .await
        .unwrap();
    let installments = files
        .iter()
        .find(|entry| entry.path() == "financeiro/parcelas.csv")
        .unwrap();
    let installments = String::from_utf8_lossy(installments.bytes());
    assert!(
        installments.contains(";24000,00;0,00;24000,00"),
        "{installments}"
    );
    let totals = api.ok(Method::GET, "/commissions", None).await["meta"]["totals"].clone();
    assert_eq!(totals["earned"], 1_000);
    assert_eq!(totals["settled"], 1_000);
    assert_eq!(totals["open"], 0);

    api.deliver(&api.reversal(&kept)).await;

    assert_eq!(api.ok(Method::GET, "/accounts", None).await, balances);
    let owed: Vec<i64> = sqlx::query_scalar(
        "SELECT amount FROM finance.broker_debit_proposals WHERE company_id = $1 ORDER BY amount",
    )
    .bind(api.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(owed, [500, 1_000]);
}

#[sqlx::test(migrations = false)]
async fn the_sale_summary_shows_a_reversed_sale_with_a_settled_receivable_as_reverted(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let exit = api.exit_to(Some(api.buyer), 100);
    let sale = api.sale_of(&exit).await;
    api.price_sale(&sale, 12_000).await;
    let receivable = api
        .ok(
            Method::GET,
            &format!("/titles?origin=sale&origin_id={sale}"),
            None,
        )
        .await;
    api.created(
        "/settlements",
        json!({
            "title_id": receivable["data"][0]["id"], "installment_number": 1,
            "account_id": cash["id"], "amount": 100_000, "settled_on": "2026-03-12"
        }),
    )
    .await;
    api.deliver(&api.reversal(&exit)).await;

    assert_eq!(api.summary(&sale).await, ("reverted".to_string(), true));
}

#[sqlx::test(migrations = false)]
async fn the_sale_summary_shows_a_partly_fixed_sale_as_pending_and_not_fully_priced(pool: PgPool) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "sale",
            2_000,
            json!({ "pricing": "to_be_fixed", "payment_modality": "on_fixation", "payment_term_days": 0 }),
        )
        .await;
    let (_, sale) = api.deliver_exit(600, &contract).await;
    api.created(
        "/fixations",
        json!({ "contract_id": contract["id"], "quantity": 400 * SACK, "price_per_sack": 13_000, "fixed_on": "2026-03-12" }),
    )
    .await;

    assert_eq!(api.summary(&sale).await, ("pending".to_string(), false));
}

#[sqlx::test(migrations = false)]
async fn withdrawals_wait_for_the_fee_and_the_settings_value_them(pool: PgPool) {
    let api = api(&pool).await;
    let exit = api.movement(
        MovementKind::Exit,
        None,
        vec![(Some(api.producer), -300 * SACK)],
    );
    api.deliver(&exit).await;
    let pending = api
        .ok(Method::GET, "/withdrawals?status=pending&per_page=1", None)
        .await;

    let settings = api
        .ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "drying_cleaning_fee_per_sack": 350 })),
        )
        .await;
    let charged = api
        .ok(
            Method::GET,
            &format!("/withdrawals/{}", id(&pending["data"][0])),
            None,
        )
        .await;
    let (unknown, unknown_code) = api
        .error(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "storage_fee": 1 })),
        )
        .await;

    assert_eq!(pending["meta"]["total"], 1);
    assert_eq!(settings["data"]["drying_cleaning_fee_per_sack"], 350);
    assert_eq!(charged["data"]["status"], "priced");
    assert_eq!(charged["data"]["charge"]["value"], 105_000);
    assert_eq!(charged["data"]["title_amount"], 105_000);
    assert_eq!(charged["data"]["producer_name"], "João da Silva");
    assert_eq!(
        (unknown, unknown_code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );

    let updated = api
        .ok(
            Method::PATCH,
            &format!("/withdrawals/{}", id(&charged["data"])),
            Some(json!({ "fee_per_sack": 0 })),
        )
        .await;
    assert!(updated["data"]["title_id"].is_null());
}

#[sqlx::test(migrations = false)]
async fn an_input_purchase_already_paid_is_settled_and_its_reversal_reverts_it(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let fuel = api.category("Combustível").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.supplier, "invoice_number": "4521", "purchased_on": "2026-03-10",
                "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 2_000_000, "cost": 1_200_000 }],
                "paid_from": { "account_id": cash["id"], "settled_on": "2026-03-10" }
            }),
        )
        .await;

    let purchase_id = Uuid::parse_str(&id(&purchase)).unwrap();
    let to_link = async || {
        find_operation_ids(
            &api.pool,
            api.company_id,
            OperationKind::InputPurchase,
            &[purchase_id, Uuid::now_v7()],
        )
        .await
        .unwrap()
    };
    assert_eq!(to_link().await, [purchase_id]);

    api.deliver(&MovementRegistered {
        category: "fuel".to_string(),
        product_id: api.diesel,
        input_purchase_id: Some(purchase_id),
        ..api.movement(MovementKind::Reversal, None, vec![])
    })
    .await;
    let reverted = api
        .ok(
            Method::GET,
            &format!("/input-purchases/{}", id(&purchase)),
            None,
        )
        .await;

    assert_eq!(purchase["title_status"], "settled");
    assert_eq!(purchase["items"][0]["product_unit"], "liter");
    assert_eq!(purchase["category_name"], "Combustível");
    assert_eq!(reverted["data"]["status"], "reverted");
    assert!(to_link().await.is_empty());
    assert!(
        outbox_types(&pool)
            .await
            .contains(&"InputPurchaseRegistered".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn a_purchase_nothing_came_of_is_undone_over_http(pool: PgPool) {
    let api = api(&pool).await;
    let fuel = api.category("Combustível").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.supplier, "purchased_on": "2026-03-10", "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 600 }],
                "installments": [{ "due_on": "2026-04-10", "amount": 600 }]
            }),
        )
        .await;
    let uri = format!("/input-purchases/{}/undo", id(&purchase));
    let body = json!({ "version": purchase["version"], "reason": "Pedido repetido" });

    let in_stock = api.error(Method::POST, &uri, Some(body.clone())).await;
    sqlx::query("UPDATE finance.input_purchases SET awaits_delivery = true")
        .execute(&pool)
        .await
        .unwrap();
    for alone in ["movement:create", "input_purchase:read"] {
        let (status, _) = api
            .call(Some(&[alone]), Method::POST, &uri, Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{alone}");
    }
    let undone = api.ok(Method::POST, &uri, Some(body)).await;

    assert_eq!(
        in_stock,
        (
            StatusCode::CONFLICT,
            "input_purchase_awaiting_stock".to_string()
        )
    );
    assert_eq!(undone["data"]["status"], "canceled");
    assert_eq!(undone["data"]["undone"]["reason"], "Pedido repetido");
}

#[sqlx::test(migrations = false)]
async fn a_purchase_to_come_is_refused_over_http_until_the_settings_say_it_may(pool: PgPool) {
    let api = api(&pool).await;
    let fuel = api.category("Combustível").await;
    let body = |awaits: Value| {
        json!({
            "supplier_id": api.supplier, "purchased_on": "2026-03-10", "category_id": fuel,
            "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 600 }],
            "installments": [{ "due_on": "2026-04-10", "amount": 600 }],
            "awaits_delivery": awaits
        })
    };

    let settings = api.ok(Method::GET, "/finance/settings", None).await;
    let refused = api
        .error(Method::POST, "/input-purchases", Some(body(json!(true))))
        .await;
    let none = api.ok(Method::GET, "/input-purchases", None).await;

    assert_eq!(settings["data"]["input_receipts_active"], false);
    assert_eq!(
        refused,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "input_receipt_unavailable".to_string()
        )
    );
    assert_eq!(none["data"], json!([]));
    for arrived in [json!(false), Value::Null] {
        let purchase = api.created("/input-purchases", body(arrived)).await;
        assert_eq!(purchase["awaits_delivery"], false);
    }
}

/// The names of the numbers of an answer, wherever they are.
fn numbers(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                if value.is_number() {
                    found.insert(name.clone());
                }
                numbers(value, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| numbers(item, found)),
        _ => {}
    }
}

#[sqlx::test(migrations = false)]
async fn who_only_receives_registers_a_receipt_and_sees_no_value(pool: PgPool) {
    let api = api(&pool).await;
    let fuel = api.category("Combustível").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.buyer, "purchased_on": "2025-09-10", "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 12_000_000 }],
                "installments": [{ "due_on": "2026-04-30", "amount": 12_000_000 }]
            }),
        )
        .await;
    let uri = format!("/input-purchases/{}/receipts", id(&purchase));
    let body = json!({
        "version": 0, "received_on": "2026-03-12", "items": [{ "line": 1, "quantity": 400 }]
    });
    assert_eq!(
        api.error(Method::POST, &uri, Some(body.clone())).await.1,
        "input_purchase_not_waiting"
    );
    sqlx::query("UPDATE finance.input_purchases SET awaits_delivery = true")
        .execute(&pool)
        .await
        .unwrap();

    let (status, answer) = api
        .call(
            Some(&["input_receipt:create"]),
            Method::POST,
            &uri,
            Some(body),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED);
    let data = &answer["data"];
    assert_eq!(data["receipts"][0]["items"][0]["quantity"], 400);
    assert_eq!(data["receipts"][0]["items"][0]["cost"], Value::Null);
    assert_eq!(data["items"][0]["product_removed"], false);
    assert_eq!(
        (&data["total"], &data["title_id"]),
        (&Value::Null, &Value::Null)
    );
}

#[sqlx::test(migrations = false)]
async fn who_only_receives_opens_a_purchase_without_its_values(pool: PgPool) {
    use crate::application::ports::purchase_request_directory::PurchaseRequestInfo;
    use crate::infra::http::input_purchase::InputReceiptSwitch;

    let mut api = api(&pool).await;
    let fuel = api.category("Combustível").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.buyer, "purchased_on": "2025-09-10", "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 12_000_000 }],
                "installments": [{ "due_on": "2026-04-30", "amount": 12_000_000 }],
                "freight": { "value": 10_000, "carrier_id": api.carrier, "due_on": "2026-04-30" }
            }),
        )
        .await;
    api.contract(
        "sale",
        1_500,
        json!({
            "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "term",
            "payment_term_days": 30, "barter": { "input_purchase_ids": [purchase["id"]] }
        }),
    )
    .await;
    sqlx::query(
        "WITH receipt AS (
           INSERT INTO finance.input_receipts
             (id, company_id, input_purchase_id, received_on, received_by, created_at)
           SELECT gen_random_uuid(), company_id, id, '2026-03-12', gen_random_uuid(), now()
           FROM finance.input_purchases
           RETURNING id, input_purchase_id),
         item AS (
           INSERT INTO finance.input_receipt_items
             (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
           SELECT id, input_purchase_id, 1, 400, 0, 4804000 FROM receipt),
         closing AS (
           INSERT INTO finance.input_purchase_closings
             (id, company_id, input_purchase_id, line, quantity, cost, reason, closed_by, closed_at)
           SELECT gen_random_uuid(), company_id, id, 1, 100, 1201000, 'Acabou', gen_random_uuid(), now()
           FROM finance.input_purchases)
         UPDATE finance.input_purchases SET awaits_delivery = true",
    )
    .execute(&pool)
    .await
    .unwrap();
    let request = Uuid::now_v7();
    api.purchase_requests.set(
        api.company_id,
        PurchaseRequestInfo {
            id: request,
            number: "012/2026".to_string(),
            status: "approved".to_string(),
            item: "Diesel".to_string(),
            version: 1,
        },
    );
    sqlx::query("UPDATE finance.input_purchases SET purchase_request_id = $1")
        .bind(request)
        .execute(&pool)
        .await
        .unwrap();
    let detail = format!("/input-purchases/{}", id(&purchase));
    let list = "/input-purchases?pending_delivery=true";
    for uri in [detail.as_str(), list] {
        let (status, _) = api
            .call(Some(&["input_receipt:create"]), Method::GET, uri, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let opened = axum::Extension(InputReceiptSwitch(true));
    api.router = api.router.clone().layer(opened);
    let read = async |granted: &'static [&'static str]| {
        let (one, found) = api.call(Some(granted), Method::GET, &detail, None).await;
        let (many, all) = api.call(Some(granted), Method::GET, list, None).await;
        assert_eq!((one, many), (StatusCode::OK, StatusCode::OK), "{granted:?}");
        assert_eq!(all["meta"]["total"], 1);
        assert_eq!(all["data"][0], found["data"], "{granted:?}");
        found["data"].clone()
    };

    let reader = read(&["input_purchase:read"]).await;
    let both = read(&["input_purchase:read", "input_receipt:create"]).await;
    let receiver = read(&["input_receipt:create"]).await;

    assert_eq!(both, reader);
    assert_eq!(reader["total"], 12_000_000);
    assert_eq!(reader["title_amount"], 12_000_000);
    assert_eq!(reader["items"][0]["missing_cost"], 6_005_000);
    let mut told = BTreeSet::new();
    numbers(&receiver, &mut told);
    assert_eq!(
        told.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "closed_quantity",
            "excess",
            "excess_quantity",
            "line",
            "missing_quantity",
            "quantity",
            "received_quantity",
            "title_encontro_amount",
            "version",
        ]
    );
    for hidden in [
        "total",
        "freight_value",
        "freight_id",
        "barter_contract_id",
        "title_id",
        "title_status",
        "title_description",
        "category_id",
        "category_name",
        "purchase_request_id",
        "purchase_request_number",
    ] {
        assert!(!reader[hidden].is_null(), "{hidden}");
        assert_eq!(receiver.get(hidden), Some(&Value::Null), "{hidden}");
    }
    assert_eq!(receiver["title_encontro_amount"], 0);
    assert_eq!(receiver["title_offset_only"], false);
    assert_eq!(receiver["supplier_name"], reader["supplier_name"]);
    assert_eq!(receiver["items"][0]["missing_quantity"], 500);
    assert_eq!(receiver["closings"][0]["reason"], "Acabou");
    for uri in [detail.as_str(), list] {
        let (status, _) = api
            .call(Some(&["input_purchase:create"]), Method::GET, uri, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }

    let invoice_id = Uuid::now_v7();
    api.fiscal_notes.insert(
        api.company_id,
        super::title_from_fiscal_note_tests::note(invoice_id, Some(api.buyer)),
    );
    sqlx::query(
        "INSERT INTO finance.input_purchase_fiscal_notes
           (input_purchase_id, company_id, invoice_id, number)
         SELECT id, company_id, $1, '981' FROM finance.input_purchases",
    )
    .bind(invoice_id)
    .execute(&pool)
    .await
    .unwrap();
    let named = json!({ "invoice_id": invoice_id, "number": "981" });
    for (permission, expected) in [
        ("input_purchase:read", named),
        ("input_receipt:create", Value::Null),
    ] {
        let (status, body) = api
            .call(
                Some(&[permission, "invoice:read"]),
                Method::GET,
                &detail,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["fiscal_note"], expected, "{permission}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_bought_seed_answers_with_the_package_of_its_own_purchase(pool: PgPool) {
    let api = api(&pool).await;
    let inputs = api.category("Outras despesas").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.supplier, "purchased_on": "2026-03-10", "category_id": inputs,
                "items": [
                    { "product_id": SEED, "quantity": 800_000, "cost": 880_000 },
                    { "product_id": api.diesel, "quantity": 1_000, "cost": 600 }
                ],
                "installments": [{ "due_on": "2026-04-10", "amount": 880_600 }]
            }),
        )
        .await;
    let uri = format!("/input-purchases/{}", id(&purchase));
    let read = api.ok(Method::GET, &uri, None).await;
    sqlx::query(
        "UPDATE finance.input_purchase_items SET package_grams = 25000 WHERE product_id = $1",
    )
    .bind(SEED)
    .execute(&pool)
    .await
    .unwrap();
    let bought_in_other_bags = api.ok(Method::GET, &uri, None).await;

    for answer in [&purchase, &read["data"]] {
        assert_eq!(answer["items"][0]["package_grams"], 20_000);
        assert_eq!(answer["items"][0]["quantity"], 800_000);
        assert_eq!(answer["items"][1].get("package_grams"), Some(&Value::Null));
        assert_eq!(answer["delivery"], "received");
        assert_eq!(answer["items"][1]["line"], 2);
        assert_eq!(answer["items"][1]["received_quantity"], 1_000);
        assert_eq!(answer["items"][1]["missing_quantity"], 0);
        assert_eq!(answer["receipts"], json!([]));
    }
    assert_eq!(
        bought_in_other_bags["data"]["items"][0]["package_grams"],
        25_000
    );
}

#[sqlx::test(migrations = false)]
async fn the_list_shows_what_is_still_to_come_of_an_input_purchase(pool: PgPool) {
    let api = api(&pool).await;
    let inputs = api.category("Outras despesas").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.supplier, "purchased_on": "2026-03-10", "category_id": inputs,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 600 }],
                "installments": [{ "due_on": "2026-04-10", "amount": 600 }]
            }),
        )
        .await;
    let list = "/input-purchases?pending_delivery=true";
    assert_eq!(api.ok(Method::GET, list, None).await["data"], json!([]));
    sqlx::query(
        "WITH receipt AS (
           INSERT INTO finance.input_receipts
             (id, company_id, input_purchase_id, received_on, received_by, created_at)
           SELECT gen_random_uuid(), company_id, id, '2026-03-12', gen_random_uuid(), now()
           FROM finance.input_purchases
           RETURNING id, input_purchase_id),
         item AS (
           INSERT INTO finance.input_receipt_items
             (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
           SELECT id, input_purchase_id, 1, 400, 0, 240 FROM receipt)
         UPDATE finance.input_purchases SET awaits_delivery = true",
    )
    .execute(&pool)
    .await
    .unwrap();

    let found = &api.ok(Method::GET, list, None).await["data"][0];

    assert_eq!(found["id"], purchase["id"]);
    assert_eq!(found["delivery"], "partial");
    assert_eq!(found["items"][0]["missing_quantity"], 600);
    assert_eq!(found["items"][0]["missing_cost"], 360);
    assert_eq!(found["receipts"][0]["received_on"], "2026-03-12");
    assert_eq!(found["receipts"][0]["items"][0]["quantity"], 400);
}

#[sqlx::test(migrations = false)]
async fn a_freight_paid_by_the_company_has_its_payable(pool: PgPool) {
    let api = api(&pool).await;
    let freight = api
        .created(
            "/freights",
            json!({
                "ticket_id": api.ticket, "terms": "cif",
                "payment": { "method": "per_ton", "rate": 4_500, "due_on": "2026-04-10" }
            }),
        )
        .await;
    let updated = api
        .ok(
            Method::PATCH,
            &format!("/freights/{}", id(&freight)),
            Some(json!({ "payment": { "method": "per_km", "rate": 350, "measure": "120.5", "due_on": "2026-04-20" } })),
        )
        .await;
    let listed = api
        .ok(
            Method::GET,
            &format!("/freights?ticket_id={}", api.ticket),
            None,
        )
        .await;
    let (payer, payer_code) = api
        .error(
            Method::PATCH,
            &format!("/freights/{}", id(&freight)),
            Some(json!({ "terms": "fob" })),
        )
        .await;

    assert_eq!(freight["payment"]["measure"], "32.45");
    assert_eq!(freight["payment"]["value"], 146_025);
    assert_eq!(freight["carrier_name"], "Transportes Rápidos");
    assert_eq!(freight["carrier_id"], api.carrier.to_string());
    assert_eq!(freight["ticket_scale_code"], "000123");
    assert_eq!(freight["title_amount"], 146_025);
    assert_eq!(updated["data"]["title_amount"], 42_175);
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(
        (payer, payer_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "freight_payer_fixed")
    );

    api.ok(Method::DELETE, &format!("/freights/{}", id(&freight)), None)
        .await;
    let open = api.ok(Method::GET, "/titles?status=open", None).await;
    assert_eq!(open["meta"]["total"], 0);
    let reversed = api.ok(Method::GET, "/titles?status=reversed", None).await;
    assert_eq!(reversed["meta"]["total"], 1);
}

#[sqlx::test(migrations = false)]
async fn the_category_report_sums_what_is_due_and_done(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    api.created(
        "/titles",
        json!({
            "kind": "payable", "partner_id": api.supplier, "description": "Energia",
            "category_id": energy, "installments": [{ "due_on": "2026-03-10", "amount": 30_000 }]
        }),
    )
    .await;
    api.created(
        "/transactions",
        json!({ "account_id": cash["id"], "direction": "out", "amount": 1_000, "occurred_on": "2026-03-15", "description": "Lâmpadas", "category_id": energy }),
    )
    .await;

    let report = api
        .ok(
            Method::GET,
            "/finance/reports/categories?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;

    let line = report["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["category_name"] == "Energia")
        .unwrap();
    assert_eq!(line["due"], 30_000);
    assert_eq!(line["done"], 1_000);
}

#[sqlx::test(migrations = false)]
async fn a_title_search_without_payroll_titles_needs_only_title_read(pool: PgPool) {
    let api = api(&pool).await;
    let energy = api.category("Energia").await;
    let salaries = api.category("Salários").await;
    let (status, body) = api
        .owner(
            Method::PATCH,
            &format!("/categories/{salaries}"),
            Some(json!({ "is_payroll": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for (category, amount) in [(&salaries, 30_000), (&energy, 40_000)] {
        api.created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Acerto de março",
                "category_id": category,
                "installments": [{ "due_on": "2026-03-10", "amount": amount }]
            }),
        )
        .await;
    }
    for permissions in [&["title:read"][..], &["title:read", "payroll:read"]] {
        for (uri, total) in [
            ("/titles?q=acerto&page=1&per_page=100", 2),
            ("/titles?q=acerto&payroll=false&page=1&per_page=100", 1),
        ] {
            let (status, body) = api.call(Some(permissions), Method::GET, uri, None).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(body["meta"]["total"], total, "{permissions:?} {uri}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_expense_report_answers_amounts_by_permission(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let salaries = api.category("Salários").await;
    let (status, body) = api
        .owner(
            Method::PATCH,
            &format!("/categories/{salaries}"),
            Some(json!({ "is_payroll": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia",
                "category_id": energy, "installments": [{ "due_on": "2026-03-10", "amount": 30_000 }]
            }),
        )
        .await;
    api.created(
        "/settlements",
        json!({
            "title_id": title["id"], "version": 0, "installment_number": 1,
            "account_id": cash["id"], "amount": 20_000, "interest": 100, "settled_on": "2026-03-12"
        }),
    )
    .await;
    for (category, amount, on) in [
        (&energy, 1_000, "2026-02-15"),
        (&salaries, 5_000, "2026-03-05"),
    ] {
        api.created(
            "/transactions",
            json!({ "account_id": cash["id"], "direction": "out", "amount": amount, "occurred_on": on, "description": "Saída", "category_id": category }),
        )
        .await;
    }
    let uri = "/finance/reports/expenses?from=2026-03-01&to=2026-03-31";

    let owner = api.ok(Method::GET, uri, None).await["data"].clone();
    assert_eq!(
        owner["period"],
        json!({ "from": "2026-03-01", "to": "2026-03-31" })
    );
    assert_eq!(
        owner["previous"],
        json!({ "from": "2026-02-01", "to": "2026-02-28" })
    );
    assert_eq!(
        owner["year_before"],
        json!({ "from": "2025-03-01", "to": "2025-03-31" })
    );
    assert_eq!(owner["compared_until"], Value::Null);
    assert_eq!(
        owner["total"],
        json!({ "paid": 25_100, "due": 30_000, "previous_paid": 1_000, "year_before_paid": 0, "offset_paid": 0, "encontro_paid": 0, "paid_by_other": 0 })
    );
    assert_eq!(
        owner["categories"],
        json!([{
            "category_id": energy, "category_name": "Energia", "removed": false,
            "paid": 20_100, "due": 30_000, "previous_paid": 1_000, "year_before_paid": 0, "offset_paid": 0, "encontro_paid": 0, "paid_by_other": 0
        }])
    );
    assert_eq!(
        owner["personnel"],
        json!({ "paid": 5_000, "due": 0, "previous_paid": 0, "year_before_paid": 0, "offset_paid": 0, "encontro_paid": 0, "paid_by_other": 0 })
    );
    assert_eq!(
        owner["outside"],
        json!({ "grain_purchase": null, "withheld_taxes": null })
    );
    assert_eq!(
        owner["suppliers"]["top"][0]["payee_id"],
        json!(api.supplier)
    );
    assert_eq!(owner["suppliers"]["top"][0]["paid"], 20_100);
    assert_eq!(
        owner["suppliers"]["none"],
        json!({ "paid": 0, "previous_paid": 1_000 })
    );
    assert_eq!(owner["suppliers"]["others"], Value::Null);

    let (status, body) = api
        .call(Some(&["finance_report:read"]), Method::GET, uri, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["personnel"], Value::Null);
    assert_eq!(body["data"]["suppliers"], Value::Null);
    assert_eq!(body["data"]["total"]["paid"], 20_100);

    let (status, body) = api
        .call(
            Some(&["finance_report:read", "payroll_summary:read", "title:read"]),
            Method::GET,
            uri,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["personnel"]["paid"], 5_000);
    assert_eq!(body["data"]["suppliers"]["top"][0]["paid"], 20_100);

    let (status, _) = api
        .call(
            Some(&["title:read", "payroll:read"]),
            Method::GET,
            uri,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (query, message) in [
        (
            "from=2026-03-31&to=2026-03-01",
            "A data final não pode ser antes da inicial.",
        ),
        (
            "from=2026-01-01&to=2027-01-02",
            "Escolha um período de até um ano.",
        ),
    ] {
        let (status, body) = api
            .owner(
                Method::GET,
                &format!("/finance/reports/expenses?{query}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "to");
        assert_eq!(body["error"]["message"], message);
    }
    for query in ["from=2026-03-01", "from=2026-13-01&to=2026-03-31", ""] {
        let (status, body) = api
            .owner(
                Method::GET,
                &format!("/finance/reports/expenses?{query}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(body["error"]["code"], "bad_request");
    }
}

#[sqlx::test(migrations = false)]
async fn a_member_without_the_permission_is_forbidden_and_another_company_sees_nothing(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let account = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let (status, body) = api
        .call(Some(&["account:read"]), Method::GET, "/titles", None)
        .await;
    let other = Api {
        company_id: Uuid::now_v7(),
        ..api
    };
    let (missing, _) = other
        .error(Method::GET, &format!("/accounts/{}", id(&account)), None)
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn a_purged_company_loses_its_finance_data(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    api.created(
        "/transactions",
        json!({ "account_id": cash["id"], "direction": "out", "amount": 1_000, "occurred_on": "2026-03-15", "description": "Luz", "category_id": energy }),
    )
    .await;

    api.deliver(&CompanyPurged {
        company_id: api.company_id,
    })
    .await;

    let accounts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.accounts WHERE company_id = $1")
            .bind(api.company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let categories: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.categories WHERE company_id = $1")
            .bind(api.company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((accounts, categories), (0, 0));
}

#[test]
fn every_operation_needs_the_active_company_and_has_a_finance_id() {
    let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

    for (path, methods) in spec["paths"].as_object().unwrap() {
        for (method, operation) in methods.as_object().unwrap() {
            assert_eq!(
                operation["parameters"][0]["$ref"], COMPANY_HEADER,
                "{method} {path}"
            );
            assert!(
                operation["operationId"]
                    .as_str()
                    .unwrap()
                    .starts_with("finance_"),
                "{method} {path}"
            );
        }
    }
}

#[test]
fn every_operation_documents_the_responses_it_can_give() {
    let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut operation_ids = Vec::new();

    for (path, methods) in spec["paths"].as_object().unwrap() {
        for (method, operation) in methods.as_object().unwrap() {
            let context = format!("{method} {path}");
            let statuses: Vec<&str> = operation["responses"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            let success = if method == "post"
                && !path.ends_with("/purge")
                && !path.ends_with("/close")
                && !path.ends_with("/cancel")
                && !path.ends_with("/reopen")
                && !path.ends_with("/restore")
                && !path.starts_with("/broker-debits/")
                && path != "/card-entries/{id}/move"
                && path != "/service-statements/preview"
                && path != "/service-statements/{id}/reverse"
                && path != "/titles/{id}/not-charged/preview"
                && path != "/intercompany-settlements/preview"
                && path != "/intercompany-settlements/{id}/reverse"
                && path != "/intercompany-settlements/both-sides/{id}/reverse"
                && path != "/card-accounts/preview"
                && path != "/offsets/{id}/reverse"
                && path != "/input-purchases/{id}/undo"
                && !path.starts_with("/input-purchases/{id}/closings")
                && path != "/contract-advances/{id}/reverse"
                && !path.ends_with("/recompute-competence")
                && !path.ends_with("/approve")
                && !path.ends_with("/dismiss")
                && !path.ends_with("/unmark")
                && !path.ends_with("/notice-seen")
                && !path.ends_with("/tolerance")
                && !path.ends_with("/tolerance-percent")
                && !path.ends_with("/deduct-advances")
                && path != "/contract-advance-returns/{id}/reverse"
            {
                "201"
            } else if method == "delete"
                && (path.ends_with("/attachments/{attachment_id}")
                    || path == "/partner-contracts/{id}"
                    || path == "/cards/{id}"
                    || path == "/card-bill-payments/{id}"
                    || path == "/card-entries/{id}"
                    || path == "/card-labels/{id}"
                    || path == "/titles/{id}/paid-by-other/{number}"
                    || path.starts_with("/sharing-links/")
                    || path == "/intercompany-payments/{id}"
                    || path == "/intercompany-refunds/{id}")
            {
                "204"
            } else {
                "200"
            };
            for status in [success, "400", "401", "403", "500"] {
                assert!(statuses.contains(&status), "{context} lacks {status}");
            }
            let by_id = path.contains("{id}")
                || path.contains("{producer_id}")
                || path.contains("{product_id}");
            if by_id {
                assert!(statuses.contains(&"404"), "{context} lacks 404");
            }
            if method == "get"
                && !by_id
                && path != "/finance/settings"
                && path != "/finance/default-due"
                && path != "/finance/reports/receiving-capacity"
                && path != "/contracts/notices"
                && path != "/partner-contracts/next-number"
                && path != "/service-contracts/next-number"
                && path != "/partner-contracts/sellers"
                && path != "/partner-contracts/eligible-sellers"
                && path != "/partner-contracts/seller-balance"
                && path != "/sharing-links"
                && path != "/shareholder-farms"
                && path != "/offered-accounts"
                && path != "/intercompany-settlements/differing"
                && path != "/input-purchases/alike"
                && path != "/withholding-notices"
                && path != "/offsets/encontro-authors"
                && path != "/repeating-salary-lines/{employee_id}"
            {
                assert!(statuses.contains(&"422"), "{context} lacks 422");
            }
            if (method == "patch"
                && path != "/settlements/{id}"
                && !path.ends_with("/attachments/{attachment_id}"))
                || (method == "delete"
                    && path != "/contract-links/{id}"
                    && !path.ends_with("/attachments/{attachment_id}"))
            {
                assert!(statuses.contains(&"409"), "{context} lacks 409");
            }
            if method == "patch" {
                assert!(statuses.contains(&"422"), "{context} lacks 422");
            }
            for (status, response) in operation["responses"].as_object().unwrap() {
                let same_bytes = (path == "/contracts/{id}/attachments"
                    || path == "/partner-contracts/{id}/attachments"
                    || path == "/service-contracts/{id}/attachments")
                    && status == "200";
                let ticket_refusal = (path == "/service-contracts/{id}/tickets"
                    || path == "/service-statements")
                    && method == "post"
                    && status == "422";
                if ticket_refusal {
                    assert_eq!(
                        response["content"]["application/json"]["schema"]["$ref"],
                        "#/components/schemas/TicketErrorBody",
                        "{context} {status}"
                    );
                    continue;
                }
                let revalidated = path.contains("/attachments/{attachment_id}") && status == "304";
                let replay = [
                    "/titles",
                    "/settlements",
                    "/offsets",
                    "/transactions",
                    "/intercompany-payments",
                    "/intercompany-payments/{id}/refunds",
                    "/accounts/{id}/transfer",
                    "/purchases",
                    "/employee-payments",
                    "/input-purchases",
                    "/input-purchases/{id}/receipts",
                    "/fixations",
                    "/freights",
                    "/contracts",
                    "/contracts/{id}/advances",
                    "/contracts/{id}/advances/link",
                    "/contracts/{id}/advance-returns",
                    "/partner-contracts",
                    "/service-contracts",
                    "/shareholder-reference-prices",
                    "/cards",
                    "/card-bills/{id}/payments",
                    "/card-bills/{id}/carry",
                    "/cards/{id}/charges",
                    "/cards/{id}/refunds",
                    "/card-labels",
                    "/titles/{id}/paid-by-other",
                    "/titles/{id}/not-charged",
                    "/titles/{id}/advance-deductions",
                    "/intercompany-settlements",
                    "/intercompany-settlements/both-sides",
                ]
                .contains(&path.as_str())
                    && method == "post"
                    && status == "200";
                if status != success && !same_bytes && !revalidated && !replay {
                    assert_eq!(
                        response["content"]["application/json"]["schema"]["$ref"],
                        "#/components/schemas/ErrorBody",
                        "{context} {status}"
                    );
                }
            }
            assert_eq!(operation["tags"], json!(["finance"]), "{context}");
            assert!(
                operation["security"]
                    .as_array()
                    .is_some_and(|security| !security.is_empty()),
                "{context} has no security"
            );
            operation_ids.push(operation["operationId"].as_str().unwrap().to_string());
        }
    }
    let total = operation_ids.len();
    operation_ids.sort();
    operation_ids.dedup();
    assert_eq!(operation_ids.len(), total);
    assert_eq!(total, 249);
}

impl Api {
    fn another_company(&self) -> Api {
        Api {
            pool: self.pool.clone(),
            router: self.router.clone(),
            shareholders: self.shareholders.clone(),
            company_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            producer: self.producer,
            buyer: self.buyer,
            supplier: self.supplier,
            carrier: self.carrier,
            soybean: self.soybean,
            corn: self.corn,
            diesel: self.diesel,
            harvest: self.harvest,
            old_harvest: self.old_harvest,
            corn_harvest: self.corn_harvest,
            ticket: self.ticket,
            partners: self.partners.clone(),
            storage: self.storage.clone(),
            stock: self.stock.clone(),
            tickets: self.tickets.clone(),
            members: self.members.clone(),
            owners: self.owners.clone(),
            plantings: self.plantings.clone(),
            purchase_requests: self.purchase_requests.clone(),
            events: self.events.clone(),
            fiscal_notes: self.fiscal_notes.clone(),
        }
    }
}

struct Route {
    method: Method,
    uri: String,
    body: Option<Value>,
    permission: Option<&'static str>,
}

fn routes() -> Vec<Route> {
    let a = Uuid::now_v7().to_string();
    let route =
        |method: Method, uri: &str, body: Option<Value>, permission: Option<&'static str>| Route {
            method,
            uri: uri.replace("{a}", &a),
            body: body
                .map(|body| serde_json::from_str(&body.to_string().replace("{a}", &a)).unwrap()),
            permission,
        };
    let contract = json!({
        "kind": "sale", "partner_id": "{a}", "product_id": "{a}", "harvest_id": "{a}",
        "quantity": 1, "pricing": "fixed", "price_per_sack": 1, "payment_modality": "on_delivery",
        "delivery_from": "2026-01-01", "delivery_until": "2026-02-01"
    });
    let title = json!({
        "kind": "payable", "partner_id": "{a}", "description": "x", "category_id": "{a}",
        "installments": [{ "due_on": "2026-04-10", "amount": 1 }]
    });
    vec![
        route(
            Method::GET,
            "/employee-payments/month-salary?employee_id={a}&reference_month=2026-09",
            None,
            Some("employee_payment:create"),
        ),
        route(
            Method::POST,
            "/accounts",
            Some(
                json!({ "name": "X", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
            ),
            Some("account:create"),
        ),
        route(Method::GET, "/accounts", None, Some("account:read")),
        route(
            Method::POST,
            "/cards",
            Some(json!({
                "kind": "debit", "name": "X", "brand": "X", "last_digits": "0000",
                "bank_account_id": "{a}"
            })),
            Some("account:create"),
        ),
        route(Method::GET, "/cards", None, Some("account:read")),
        route(Method::GET, "/cards/{a}", None, Some("account:read")),
        route(
            Method::PATCH,
            "/cards/{a}",
            Some(json!({})),
            Some("account:update"),
        ),
        route(Method::DELETE, "/cards/{a}", None, Some("account:delete")),
        route(
            Method::POST,
            "/cards/{a}/charges",
            Some(
                json!({ "amount": 1, "occurred_on": "2026-01-10", "description": "X", "category_id": "{a}" }),
            ),
            Some("transaction:create"),
        ),
        route(
            Method::POST,
            "/cards/{a}/refunds",
            Some(json!({ "amount": 1, "refunded_on": "2026-01-10", "category_id": "{a}" })),
            Some("transaction:create"),
        ),
        route(
            Method::POST,
            "/card-entries/{a}/move",
            Some(json!({ "shift": 1 })),
            Some("settlement:update"),
        ),
        route(
            Method::DELETE,
            "/card-entries/{a}",
            None,
            Some("transaction:delete"),
        ),
        route(
            Method::POST,
            "/card-bills/{a}/carry",
            Some(json!({ "expected_open_amount": 1 })),
            Some("settlement:update"),
        ),
        route(Method::GET, "/accounts/{a}", None, Some("account:read")),
        route(
            Method::PATCH,
            "/accounts/{a}",
            Some(json!({})),
            Some("account:update"),
        ),
        route(
            Method::DELETE,
            "/accounts/{a}",
            None,
            Some("account:delete"),
        ),
        route(Method::POST, "/accounts/{a}/purge", None, None),
        route(
            Method::POST,
            "/accounts/{a}/transfer",
            Some(
                json!({ "to_account_id": "{a}", "amount": 1, "occurred_on": "2026-03-10", "description": "x" }),
            ),
            Some("transaction:create"),
        ),
        route(
            Method::POST,
            "/transactions",
            Some(
                json!({ "account_id": "{a}", "direction": "out", "amount": 1, "occurred_on": "2026-03-10", "description": "x", "category_id": "{a}" }),
            ),
            Some("transaction:create"),
        ),
        route(Method::GET, "/transactions", None, Some("transaction:read")),
        route(
            Method::GET,
            "/transactions/{a}",
            None,
            Some("transaction:read"),
        ),
        route(
            Method::DELETE,
            "/transactions/{a}",
            None,
            Some("transaction:delete"),
        ),
        route(
            Method::POST,
            "/categories",
            Some(json!({ "name": "X", "kind": "expense" })),
            Some("category:create"),
        ),
        route(Method::GET, "/categories", None, Some("category:read")),
        route(Method::GET, "/categories/{a}", None, Some("category:read")),
        route(
            Method::PATCH,
            "/categories/{a}",
            Some(json!({})),
            Some("category:update"),
        ),
        route(
            Method::DELETE,
            "/categories/{a}",
            None,
            Some("category:delete"),
        ),
        route(
            Method::GET,
            "/finance/reports/categories?from=2026-03-01&to=2026-03-31",
            None,
            Some("finance_report:read"),
        ),
        route(
            Method::GET,
            "/finance/reports/expenses?from=2026-03-01&to=2026-03-31",
            None,
            Some("finance_report:read"),
        ),
        route(Method::POST, "/titles", Some(title), Some("title:create")),
        route(Method::GET, "/titles", None, Some("title:read")),
        route(Method::GET, "/titles/{a}", None, Some("title:read")),
        route(
            Method::PATCH,
            "/titles/{a}",
            Some(json!({})),
            Some("title:update"),
        ),
        route(Method::DELETE, "/titles/{a}", None, Some("title:delete")),
        route(Method::POST, "/titles/{a}/purge", None, None),
        route(
            Method::POST,
            "/settlements",
            Some(
                json!({ "title_id": "{a}", "installment_number": 1, "account_id": "{a}", "amount": 1, "settled_on": "2026-04-10" }),
            ),
            Some("settlement:create"),
        ),
        route(Method::GET, "/settlements", None, Some("settlement:read")),
        route(
            Method::GET,
            "/settlements/{a}",
            None,
            Some("settlement:read"),
        ),
        route(
            Method::DELETE,
            "/settlements/{a}",
            reversal(),
            Some("settlement:delete"),
        ),
        route(
            Method::POST,
            "/board-prices",
            Some(json!({ "product_id": "{a}", "price_per_sack": 1 })),
            Some("board_price:create"),
        ),
        route(Method::GET, "/board-prices", None, Some("board_price:read")),
        route(
            Method::GET,
            "/board-prices/{a}",
            None,
            Some("board_price:read"),
        ),
        route(
            Method::DELETE,
            "/board-prices/{a}",
            None,
            Some("board_price:delete"),
        ),
        route(Method::PATCH, "/finance/settings", Some(json!({})), None),
        route(
            Method::POST,
            "/contracts",
            Some(contract),
            Some("contract:create"),
        ),
        route(Method::GET, "/contracts", None, Some("contract:read")),
        route(Method::GET, "/contracts/{a}", None, Some("contract:read")),
        route(
            Method::PATCH,
            "/contracts/{a}",
            Some(json!({})),
            Some("contract:update"),
        ),
        route(
            Method::POST,
            "/contracts/{a}/close",
            None,
            Some("contract:update"),
        ),
        route(
            Method::DELETE,
            "/contracts/{a}",
            reversal(),
            Some("contract:delete"),
        ),
        route(
            Method::POST,
            "/contracts/{a}/restore",
            Some(json!({ "version": 0 })),
            Some("contract:delete"),
        ),
        route(
            Method::POST,
            "/fixations",
            Some(
                json!({ "contract_id": "{a}", "quantity": 1, "price_per_sack": 1, "fixed_on": "2026-03-10" }),
            ),
            Some("fixation:create"),
        ),
        route(Method::GET, "/fixations", None, Some("fixation:read")),
        route(Method::GET, "/fixations/{a}", None, Some("fixation:read")),
        route(
            Method::DELETE,
            "/fixations/{a}",
            None,
            Some("fixation:delete"),
        ),
        route(
            Method::POST,
            "/contract-links",
            Some(
                json!({ "sale_contract_id": "{a}", "purchase_contract_id": "{a}", "quantity": 1 }),
            ),
            Some("contract_link:create"),
        ),
        route(
            Method::GET,
            "/contract-links",
            None,
            Some("contract_link:read"),
        ),
        route(
            Method::GET,
            "/contract-links/{a}",
            None,
            Some("contract_link:read"),
        ),
        route(
            Method::PATCH,
            "/contract-links/{a}",
            Some(json!({})),
            Some("contract_link:update"),
        ),
        route(
            Method::DELETE,
            "/contract-links/{a}",
            None,
            Some("contract_link:delete"),
        ),
        route(
            Method::POST,
            "/purchases",
            Some(
                json!({ "producer_id": "{a}", "product_id": "{a}", "quantity": 1, "purchased_on": "2026-03-10" }),
            ),
            Some("purchase:create"),
        ),
        route(Method::GET, "/purchases", None, Some("purchase:read")),
        route(Method::GET, "/purchases/{a}", None, Some("purchase:read")),
        route(
            Method::PATCH,
            "/purchases/{a}",
            Some(json!({})),
            Some("purchase:update"),
        ),
        route(Method::GET, "/sales", None, Some("sale:read")),
        route(Method::GET, "/sales/{a}", None, Some("sale:read")),
        route(
            Method::PATCH,
            "/sales/{a}",
            Some(json!({})),
            Some("sale:update"),
        ),
        route(Method::POST, "/sales/{a}/cancel", None, Some("sale:update")),
        route(Method::GET, "/company-withdrawals", None, Some("sale:read")),
        route(
            Method::PATCH,
            "/company-withdrawals/{a}",
            Some(json!({ "version": 0, "purpose": "sample", "reason": "Prova" })),
            Some("sale:update"),
        ),
        route(Method::GET, "/withdrawals", None, Some("withdrawal:read")),
        route(
            Method::GET,
            "/withdrawals/{a}",
            None,
            Some("withdrawal:read"),
        ),
        route(
            Method::PATCH,
            "/withdrawals/{a}",
            Some(json!({})),
            Some("withdrawal:update"),
        ),
        route(
            Method::POST,
            "/withdrawals/{a}/cancel",
            None,
            Some("withdrawal:update"),
        ),
        route(
            Method::POST,
            "/input-purchases",
            Some(
                json!({ "supplier_id": "{a}", "purchased_on": "2026-03-10", "category_id": "{a}", "items": [{ "product_id": "{a}", "quantity": 1, "cost": 1 }], "paid_from": { "account_id": "{a}", "settled_on": "2026-03-10" } }),
            ),
            Some("input_purchase:create"),
        ),
        route(
            Method::GET,
            "/input-purchases",
            None,
            Some("input_purchase:read"),
        ),
        route(
            Method::GET,
            "/input-purchases/{a}",
            None,
            Some("input_purchase:read"),
        ),
        route(
            Method::POST,
            "/input-purchases/{a}/closings",
            Some(json!({ "version": 0, "lines": [1], "reason": "Não vem mais" })),
            Some("input_receipt:create"),
        ),
        route(
            Method::POST,
            "/input-purchases/{a}/closings/{a}/reopen",
            Some(json!({ "version": 0, "reason": "Chegou" })),
            Some("input_receipt:create"),
        ),
        route(
            Method::POST,
            "/input-purchases/{a}/receipts",
            Some(json!({
                "version": 0, "received_on": "2026-03-12",
                "items": [{ "line": 1, "quantity": 1 }]
            })),
            Some("input_receipt:create"),
        ),
        route(
            Method::POST,
            "/freights",
            Some(json!({ "terms": "cif", "company_pays": false, "carrier_id": "{a}" })),
            Some("freight:create"),
        ),
        route(Method::GET, "/freights", None, Some("freight:read")),
        route(Method::GET, "/freights/{a}", None, Some("freight:read")),
        route(
            Method::PATCH,
            "/freights/{a}",
            Some(json!({})),
            Some("freight:update"),
        ),
        route(
            Method::DELETE,
            "/freights/{a}",
            None,
            Some("freight:delete"),
        ),
        route(
            Method::POST,
            "/withholding-taxes",
            Some(
                json!({ "name": "X", "rate": "1", "withheld_by_default": true, "active": true, "payee_id": "{a}", "due_day": 20 }),
            ),
            Some("withholding_tax:create"),
        ),
        route(
            Method::GET,
            "/withholding-taxes",
            None,
            Some("withholding_tax:read"),
        ),
        route(
            Method::GET,
            "/withholding-taxes/{a}",
            None,
            Some("withholding_tax:read"),
        ),
        route(
            Method::PATCH,
            "/withholding-taxes/{a}",
            Some(json!({})),
            Some("withholding_tax:update"),
        ),
        route(
            Method::DELETE,
            "/withholding-taxes/{a}",
            None,
            Some("withholding_tax:delete"),
        ),
        route(
            Method::GET,
            "/producer-withholdings/{a}",
            None,
            Some("withholding_tax:read"),
        ),
        route(
            Method::PATCH,
            "/producer-withholdings/{a}",
            Some(json!({ "taxes": [] })),
            Some("withholding_tax:update"),
        ),
        route(
            Method::GET,
            "/purchase-withholdings?from=2026-03-01&to=2026-03-31",
            None,
            Some("purchase:read"),
        ),
        route(
            Method::GET,
            "/purchase-withholdings/waiting-for-note",
            None,
            Some("purchase:read"),
        ),
        route(
            Method::GET,
            "/purchase-withholdings/waiting-for-note/purchases?title_id={a}",
            None,
            Some("purchase:read"),
        ),
        route(
            Method::GET,
            "/withholding-notices",
            None,
            Some("title:read"),
        ),
        route(Method::GET, "/commissions", None, Some("commission:read")),
        route(
            Method::GET,
            "/commissions/{a}",
            None,
            Some("commission:read"),
        ),
        route(
            Method::GET,
            "/harvest-closings/preview?harvest_id={a}",
            None,
            Some("harvest_closing:create"),
        ),
        route(
            Method::POST,
            "/harvest-closings",
            Some(json!({ "harvest_id": "{a}" })),
            Some("harvest_closing:create"),
        ),
        route(
            Method::GET,
            "/harvest-closings",
            None,
            Some("finance_report:read"),
        ),
        route(
            Method::GET,
            "/harvest-closings/{a}",
            None,
            Some("finance_report:read"),
        ),
        route(
            Method::POST,
            "/partner-contracts",
            Some(json!({
                "seller_id": "{a}", "buyer_id": "{a}", "product_id": "{a}", "harvest_id": "{a}",
                "quantity": 1, "price_per_sack": 1,
                "delivery_from": "2026-03-01", "delivery_until": "2026-03-02"
            })),
            Some("partner_contract:create"),
        ),
        route(
            Method::GET,
            "/partner-contracts",
            None,
            Some("partner_contract:read"),
        ),
        route(
            Method::GET,
            "/partner-contracts/next-number",
            None,
            Some("partner_contract:create"),
        ),
        route(
            Method::GET,
            "/partner-contracts/sellers",
            None,
            Some("partner_contract:read"),
        ),
        route(
            Method::GET,
            "/partner-contracts/eligible-sellers",
            None,
            Some("partner_contract:create"),
        ),
        route(
            Method::GET,
            "/partner-contracts/seller-balance?seller_id={a}&product_id={a}&harvest_id={a}",
            None,
            Some("partner_contract:update"),
        ),
        route(
            Method::GET,
            "/partner-contracts/{a}",
            None,
            Some("partner_contract:read"),
        ),
        route(
            Method::PATCH,
            "/partner-contracts/{a}",
            Some(json!({ "version": 0 })),
            Some("partner_contract:update"),
        ),
        route(
            Method::POST,
            "/partner-contracts/{a}/close",
            Some(json!({ "version": 0 })),
            Some("partner_contract:update"),
        ),
        route(
            Method::POST,
            "/partner-contracts/{a}/reopen",
            Some(json!({ "version": 0 })),
            Some("partner_contract:update"),
        ),
        route(
            Method::DELETE,
            "/partner-contracts/{a}?version=0",
            None,
            Some("partner_contract:update"),
        ),
        route(
            Method::GET,
            "/partner-contracts/linkable?withdrawal_id={a}",
            None,
            Some("partner_contract:update"),
        ),
        route(
            Method::PUT,
            "/withdrawals/{a}/partner-contract",
            Some(json!({ "partner_contract_id": "{a}", "current_partner_contract_id": null })),
            Some("partner_contract:update"),
        ),
        route(
            Method::DELETE,
            "/withdrawals/{a}/partner-contract?partner_contract_id={a}",
            None,
            Some("partner_contract:update"),
        ),
        route(
            Method::POST,
            "/harvest-closings/{a}/reopen",
            Some(json!({ "reason": "Motivo" })),
            None,
        ),
    ]
}

#[sqlx::test(migrations = false)]
async fn each_route_asks_for_its_own_permission_and_the_owner_only_ones_for_the_owner(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let routes = routes();
    assert_eq!(routes.len(), 117);

    for route in &routes {
        let context = format!("{} {}", route.method, route.uri);
        match route.permission {
            Some(permission) => {
                let unrelated = if permission == "account:read" {
                    "title:read"
                } else {
                    "account:read"
                };
                let (denied, body) = api
                    .call(
                        Some(&[unrelated]),
                        route.method.clone(),
                        &route.uri,
                        route.body.clone(),
                    )
                    .await;
                assert_eq!(denied, StatusCode::FORBIDDEN, "{context}: {body}");
                assert_eq!(body["error"]["code"], "forbidden", "{context}");
                let (allowed, body) = api
                    .call(
                        Some(&[permission]),
                        route.method.clone(),
                        &route.uri,
                        route.body.clone(),
                    )
                    .await;
                assert_ne!(allowed, StatusCode::FORBIDDEN, "{context}: {body}");
                assert_ne!(allowed, StatusCode::UNAUTHORIZED, "{context}");
            }
            None => {
                let (denied, body) = api
                    .call(
                        Some(crate::PERMISSIONS),
                        route.method.clone(),
                        &route.uri,
                        route.body.clone(),
                    )
                    .await;
                assert_eq!(denied, StatusCode::FORBIDDEN, "{context}: {body}");
                let (allowed, body) = api
                    .call(None, route.method.clone(), &route.uri, route.body.clone())
                    .await;
                assert_ne!(allowed, StatusCode::FORBIDDEN, "{context}: {body}");
            }
        }
    }
    let (read, _) = api
        .call(Some(&[]), Method::GET, "/finance/settings", None)
        .await;
    assert_eq!(read, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn a_record_of_another_company_is_not_found_on_every_route_and_stays_untouched(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let energy = api.category("Energia").await;
    let fuel = api.category("Combustível").await;
    let account = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 100_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let other_account = api
        .created(
            "/accounts",
            json!({ "name": "Banco", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let transaction = api
        .created(
            "/transactions",
            json!({ "account_id": account["id"], "direction": "out", "amount": 100, "occurred_on": "2026-03-10", "description": "Luz", "category_id": energy }),
        )
        .await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia",
                "category_id": energy, "installments": [{ "due_on": "2026-04-10", "amount": 1_000 }]
            }),
        )
        .await;
    let settlement = api
        .created(
            "/settlements",
            json!({ "title_id": title["id"], "installment_number": 1, "account_id": account["id"], "amount": 100, "settled_on": "2026-04-10" }),
        )
        .await;
    let board_price = api
        .created(
            "/board-prices",
            json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 12_000 }),
        )
        .await;
    let purchase_contract = api
        .contract(
            "purchase",
            500,
            json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let sale_contract = api
        .contract(
            "sale",
            500,
            json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" }),
        )
        .await;
    let fixing_contract = api
        .contract(
            "sale",
            500,
            json!({ "pricing": "to_be_fixed", "payment_modality": "on_fixation", "payment_term_days": 0 }),
        )
        .await;
    let fixation = api
        .created(
            "/fixations",
            json!({ "contract_id": fixing_contract["id"], "quantity": 10 * SACK, "price_per_sack": 13_000, "fixed_on": "2026-03-10" }),
        )
        .await;
    let link = api
        .created(
            "/contract-links",
            json!({ "sale_contract_id": sale_contract["id"], "purchase_contract_id": purchase_contract["id"], "quantity": 10 * SACK }),
        )
        .await;
    let tax = api
        .created(
            "/withholding-taxes",
            json!({ "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true, "payee_id": api.supplier, "due_day": 20 }),
        )
        .await;
    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 10 * SACK, "purchased_on": "2026-03-10", "spot_price": {},
                "producer_note": "with_note"
            }),
        )
        .await;
    let exit = MovementRegistered {
        counterparty_id: Some(api.buyer),
        ..api.movement(MovementKind::Exit, None, vec![(None, -20 * SACK)])
    };
    api.deliver(&exit).await;
    api.settings_fee(350).await;
    api.deliver(&api.movement(
        MovementKind::Exit,
        None,
        vec![(Some(api.producer), -30 * SACK)],
    ))
    .await;
    let sale = api.ok(Method::GET, "/sales", None).await["data"][0].clone();
    let withdrawal = api.ok(Method::GET, "/withdrawals", None).await["data"][0].clone();
    let input_purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.supplier, "purchased_on": "2026-03-10", "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 600_000 }],
                "installments": [{ "due_on": "2026-04-10", "amount": 600_000 }]
            }),
        )
        .await;
    let freight = api
        .created(
            "/freights",
            json!({ "ticket_id": api.ticket, "terms": "fob", "informed_value": 500 }),
        )
        .await;

    let stranger = api.another_company();
    let category_record = json!({ "id": energy });
    let by_id: Vec<(&str, &Value)> = vec![
        ("accounts", &account),
        ("transactions", &transaction),
        ("categories", &category_record),
        ("titles", &title),
        ("settlements", &settlement),
        ("board-prices", &board_price),
        ("contracts", &sale_contract),
        ("fixations", &fixation),
        ("contract-links", &link),
        ("purchases", &purchase),
        ("sales", &sale),
        ("withdrawals", &withdrawal),
        ("input-purchases", &input_purchase),
        ("freights", &freight),
        ("withholding-taxes", &tax),
    ];
    for (resource, record) in &by_id {
        let uri = format!("/{resource}/{}", id(record));
        let (status, code) = stranger.error(Method::GET, &uri, None).await;
        assert_eq!(
            (status, code.as_str()),
            (StatusCode::NOT_FOUND, "not_found"),
            "GET {uri}"
        );
        let list = stranger
            .ok(Method::GET, &format!("/{resource}?per_page=100"), None)
            .await;
        let listed: Vec<String> = list["data"].as_array().unwrap().iter().map(id).collect();
        assert!(
            !listed.contains(&id(record)),
            "GET /{resource} leaks {}",
            id(record)
        );
        if *resource != "categories" {
            assert_eq!(list["meta"]["total"], 0, "GET /{resource}");
        }
    }
    let a = |resource: &str, record: &Value| format!("/{resource}/{}", id(record));
    let writes: Vec<(Method, String, Option<Value>)> = vec![
        (
            Method::PATCH,
            a("accounts", &account),
            Some(json!({ "name": "Roubada" })),
        ),
        (
            Method::PATCH,
            a("accounts", &account),
            Some(json!({ "opening_balance": 1, "opening_on": "2026-01-02" })),
        ),
        (Method::DELETE, a("accounts", &account), None),
        (
            Method::POST,
            format!("{}/purge", a("accounts", &account)),
            None,
        ),
        (
            Method::POST,
            format!("{}/transfer", a("accounts", &account)),
            Some(
                json!({ "to_account_id": other_account["id"], "amount": 1, "occurred_on": "2026-03-10", "description": "x" }),
            ),
        ),
        (Method::DELETE, a("transactions", &transaction), reversal()),
        (
            Method::PATCH,
            a("transactions", &transaction),
            Some(json!({ "version": 0, "amount": 50, "account_id": other_account["id"] })),
        ),
        (
            Method::PATCH,
            a("settlements", &settlement),
            Some(json!({ "amount": 50, "settled_on": "2026-04-11" })),
        ),
        (
            Method::PATCH,
            a("settlements", &settlement),
            Some(json!({ "account_id": other_account["id"] })),
        ),
        (
            Method::PATCH,
            format!("/categories/{energy}"),
            Some(json!({ "name": "Roubada" })),
        ),
        (Method::DELETE, format!("/categories/{energy}"), None),
        (
            Method::PATCH,
            a("titles", &title),
            Some(json!({ "description": "Roubada" })),
        ),
        (Method::DELETE, a("titles", &title), None),
        (Method::POST, format!("{}/purge", a("titles", &title)), None),
        (Method::DELETE, a("settlements", &settlement), reversal()),
        (Method::DELETE, a("board-prices", &board_price), None),
        (
            Method::PATCH,
            a("contracts", &sale_contract),
            Some(json!({ "notes": "Roubado" })),
        ),
        (
            Method::POST,
            format!("{}/close", a("contracts", &sale_contract)),
            None,
        ),
        (Method::DELETE, a("contracts", &sale_contract), reversal()),
        (
            Method::POST,
            format!("{}/restore", a("contracts", &sale_contract)),
            Some(json!({ "version": 0 })),
        ),
        (Method::DELETE, a("fixations", &fixation), None),
        (
            Method::PATCH,
            a("contract-links", &link),
            Some(json!({ "quantity": 1 })),
        ),
        (Method::DELETE, a("contract-links", &link), None),
        (
            Method::PATCH,
            a("purchases", &purchase),
            Some(json!({ "spot_price": {} })),
        ),
        (
            Method::PATCH,
            a("sales", &sale),
            Some(json!({ "price_per_sack": 1 })),
        ),
        (Method::POST, format!("{}/cancel", a("sales", &sale)), None),
        (
            Method::PATCH,
            a("withdrawals", &withdrawal),
            Some(json!({ "fee_per_sack": 1 })),
        ),
        (
            Method::POST,
            format!("{}/cancel", a("withdrawals", &withdrawal)),
            None,
        ),
        (
            Method::PATCH,
            a("freights", &freight),
            Some(json!({ "informed_value": 1 })),
        ),
        (Method::DELETE, a("freights", &freight), None),
        (
            Method::PATCH,
            a("withholding-taxes", &tax),
            Some(json!({ "rate": "2", "rate_reason": "Nova lei do Funrural" })),
        ),
        (Method::DELETE, a("withholding-taxes", &tax), None),
        (
            Method::PATCH,
            format!("/producer-withholdings/{}", api.producer),
            Some(json!({
                "taxes": [{ "tax_id": tax["id"], "withheld": false }],
                "withholding_reason": "Produtor paga na folha"
            })),
        ),
        (
            Method::GET,
            format!("/producer-withholdings/{}", api.producer),
            None,
        ),
        (
            Method::PATCH,
            a("purchases", &purchase),
            Some(json!({
                "withholding_tax_ids": [], "withholding_reason": "Produtor isento por liminar"
            })),
        ),
        (
            Method::POST,
            "/settlements".to_string(),
            Some(
                json!({ "title_id": title["id"], "installment_number": 1, "account_id": account["id"], "amount": 1, "settled_on": "2026-04-10" }),
            ),
        ),
        (
            Method::POST,
            "/fixations".to_string(),
            Some(
                json!({ "contract_id": fixing_contract["id"], "quantity": SACK, "price_per_sack": 1, "fixed_on": "2026-03-10" }),
            ),
        ),
        (
            Method::POST,
            "/contract-links".to_string(),
            Some(
                json!({ "sale_contract_id": sale_contract["id"], "purchase_contract_id": purchase_contract["id"], "quantity": SACK }),
            ),
        ),
        (
            Method::POST,
            "/transactions".to_string(),
            Some(
                json!({ "account_id": account["id"], "direction": "out", "amount": 1, "occurred_on": "2026-03-10", "description": "x", "category_id": energy }),
            ),
        ),
    ];
    for (method, uri, body) in writes {
        let (status, code) = stranger.error(method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {code}");
    }

    let settings = stranger.ok(Method::GET, "/finance/settings", None).await;
    assert!(settings["data"]["drying_cleaning_fee_per_sack"].is_null());
    for (resource, record) in &by_id {
        if *resource == "categories" {
            continue;
        }
        let kept = api
            .ok(Method::GET, &format!("/{resource}/{}", id(record)), None)
            .await;
        assert!(
            kept["data"]["deleted_at"].is_null(),
            "{resource} {} was touched",
            id(record)
        );
    }
    let account_now = api
        .ok(Method::GET, &format!("/accounts/{}", id(&account)), None)
        .await;
    assert_eq!(account_now["data"]["name"], "Caixa");
    assert_eq!(account_now["data"]["balance"], 100_000 - 100 - 100);
    assert_eq!(account_now["data"]["opening_on"], "2026-01-01");
    let settlement_now = api
        .ok(Method::GET, &a("settlements", &settlement), None)
        .await;
    assert_eq!(settlement_now["data"]["amount"], 100);
    assert_eq!(settlement_now["data"]["settled_on"], "2026-04-10");
    assert_eq!(settlement_now["data"]["account_id"], account["id"]);
    assert_eq!(
        api.ok(
            Method::GET,
            &format!("/contracts/{}", id(&sale_contract)),
            None
        )
        .await["data"]["status"],
        "open"
    );
}

#[sqlx::test(migrations = false)]
async fn a_tax_is_registered_withheld_on_purchases_and_listed_with_its_month_payable(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        2_000 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-01T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    let funrural_body = json!({
        "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true,
        "payee_id": api.supplier, "due_day": 20
    });
    let funrural = api
        .created("/withholding-taxes", funrural_body.clone())
        .await;
    assert_eq!(funrural["rate"], "1.63");
    assert_eq!(funrural["payee_name"], "Posto Estrada");
    assert_eq!(funrural["due_day"], 20);
    for (field, value, status, code, error_field) in [
        ("rate", json!("0"), 422, "invalid", "rate"),
        ("rate", json!("100.01"), 422, "invalid", "rate"),
        ("rate", json!("1.631"), 422, "invalid", "rate"),
        ("due_day", json!(32), 422, "invalid", "due_day"),
        (
            "name",
            json!("Funrural"),
            409,
            "withholding_tax_name_in_use",
            "",
        ),
    ] {
        let mut body = funrural_body.clone();
        body[field] = value;
        if field != "name" {
            body["name"] = json!(format!("Outro {field}"));
        }
        let (got, answer) = api
            .owner(Method::POST, "/withholding-taxes", Some(body))
            .await;
        assert_eq!(got.as_u16(), status, "{field}: {answer}");
        assert_eq!(answer["error"]["code"], code, "{field}");
        if !error_field.is_empty() {
            assert_eq!(answer["error"]["field"], error_field);
        }
    }
    let listed = api.ok(Method::GET, "/withholding-taxes", None).await;
    assert_eq!(listed["meta"]["total"], 1);

    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 500 * SACK, "purchased_on": "2026-03-10", "spot_price": {},
                "producer_note": "with_note"
            }),
        )
        .await;
    assert_eq!(purchase["gross_value"], 3_000_000);
    assert_eq!(purchase["withheld_value"], 48_900);
    assert_eq!(purchase["net_value"], 2_951_100);
    assert_eq!(purchase["title_amount"], 2_951_100);
    assert_eq!(
        purchase["title_description"],
        "Compra de Soja em 10/03/2026"
    );
    assert_eq!(
        purchase["withholdings"],
        json!([{ "tax_id": funrural["id"], "name": "Funrural", "rate": "1.63", "amount": 48_900, "status": "withheld" }])
    );

    let withheld = api
        .ok(
            Method::GET,
            "/purchase-withholdings?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    let row = &withheld["data"][0];
    assert_eq!(row["purchase_id"], purchase["id"]);
    assert_eq!(row["purchased_on"], "2026-03-10");
    assert_eq!(row["producer_id"], json!(api.producer));
    assert_eq!(row["producer_name"], "João da Silva");
    assert_eq!(row["product_id"], json!(api.soybean));
    assert_eq!(row["product_name"], "Soja");
    assert_eq!(row["gross_value"], 3_000_000);
    assert_eq!(row["tax_id"], funrural["id"]);
    assert_eq!(row["tax_name"], "Funrural");
    assert_eq!(row["rate"], "1.63");
    assert_eq!(row["amount"], 48_900);
    assert_eq!(row["status"], "withheld");
    assert_eq!(row["title_status"], "open");
    assert_eq!(row["title_number"], 1);
    assert_eq!(row["title_difference"], 0);
    assert_eq!(row["due_on"], "2026-04-20");
    assert_eq!(
        withheld["meta"]["totals"],
        json!([{ "tax_id": funrural["id"], "name": "Funrural", "amount": 48_900, "reverted": 0 }])
    );
    assert_eq!(withheld["meta"]["total"], 1);
    let month = api
        .ok(Method::GET, "/titles?origin=monthly_withholding", None)
        .await["data"][0]
        .clone();
    assert_eq!(month["id"], row["title_id"]);
    assert_eq!(month["description"], "Funrural retido em 03/2026");
    assert_eq!(month["amount"], 48_900);
    assert_eq!(month["partner_id"], json!(api.supplier));
    assert_eq!(month["next_due_on"], "2026-04-20");

    let uri = format!("/producer-withholdings/{}", api.producer);
    let mut off = json!({ "taxes": [{ "tax_id": funrural["id"], "withheld": false }] });
    let (status, refused) = api.owner(Method::PATCH, &uri, Some(off.clone())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "withholding_reason");
    assert!(api.ok(Method::GET, &uri, None).await["data"]["taxes"][0]["setting"].is_null());
    off["withholding_reason"] = json!("Produtor paga na folha");
    let payroll = api.ok(Method::PATCH, &uri, Some(off.clone())).await;
    assert_eq!(payroll["data"]["producer_name"], "João da Silva");
    assert_eq!(payroll["data"]["taxes"][0]["setting"], false);
    assert_eq!(payroll["data"]["taxes"][0]["withheld"], false);
    let next = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 500 * SACK, "purchased_on": "2026-03-25", "spot_price": {},
                "producer_note": "with_note"
            }),
        )
        .await;
    assert_eq!(next["withholdings"], json!([]));
    assert_eq!(next["net_value"], 3_000_000);
    let changed = api
        .ok(
            Method::PATCH,
            &format!("/purchases/{}", id(&next)),
            Some(json!({ "withholding_tax_ids": [funrural["id"]] })),
        )
        .await;
    assert_eq!(changed["data"]["net_value"], 2_951_100);
    assert_eq!(changed["data"]["title_amount"], 2_951_100);
    let month = api
        .ok(
            Method::GET,
            &format!("/titles/{}", row["title_id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(month["data"]["amount"], 97_800);
    let back = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "taxes": [{ "tax_id": funrural["id"], "withheld": null }] })),
        )
        .await;
    assert!(back["data"]["taxes"][0]["setting"].is_null());
    assert_eq!(back["data"]["taxes"][0]["withheld"], true);
    assert_eq!(
        api.ok(Method::GET, &uri, None).await["data"]["taxes"][0]["withheld"],
        true
    );

    let next_uri = format!("/purchases/{}", id(&next));
    let (status, refused) = api
        .owner(
            Method::PATCH,
            &next_uri,
            Some(json!({ "withholding_tax_ids": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "withholding_reason");
    let clerk = Api {
        company_id: api.company_id,
        ..api.another_company()
    };
    let explained = clerk
        .ok(
            Method::PATCH,
            &next_uri,
            Some(json!({
                "withholding_tax_ids": [], "withholding_reason": "Produtor isento por liminar"
            })),
        )
        .await;
    assert_eq!(
        explained["data"]["withholding_reason"],
        "Produtor isento por liminar"
    );
    let own = clerk.ok(Method::GET, "/withholding-notices", None).await;
    assert_eq!(own["data"].as_array().unwrap().len(), 1);
    assert_eq!(own["data"][0]["kind"], "producer_stopped");
    assert_eq!(own["data"][0]["reason"], "Produtor paga na folha");
    let told = api.ok(Method::GET, "/withholding-notices", None).await;
    let notice = &told["data"][0];
    assert_eq!(told["data"].as_array().unwrap().len(), 1);
    assert_eq!(notice["kind"], "tax_removed");
    assert_eq!(notice["purchase_id"], next["id"]);
    assert_eq!(notice["tax_name"], "Funrural");
    assert_eq!(notice["reason"], "Produtor isento por liminar");
    assert!(notice["month"].is_null());
    clerk.ok(Method::PATCH, &uri, Some(off)).await;
    let tax_uri = format!("/withholding-taxes/{}", id(&funrural));
    let (status, refused) = clerk
        .owner(Method::PATCH, &tax_uri, Some(json!({ "active": false })))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "withholding_reason");
    clerk
        .ok(
            Method::PATCH,
            &tax_uri,
            Some(json!({ "active": false, "withholding_reason": "Lei nova dispensou" })),
        )
        .await;
    let told = api.ok(Method::GET, "/withholding-notices", None).await;
    assert_eq!(told["data"].as_array().unwrap().len(), 3);
    assert_eq!(told["data"][0]["kind"], "tax_stopped");
    assert_eq!(told["data"][0]["reason"], "Lei nova dispensou");
    assert_eq!(told["data"][1]["kind"], "producer_stopped");
    assert_eq!(told["data"][1]["producer_id"], json!(api.producer));
    assert_eq!(told["data"][1]["producer_name"], "João da Silva");

    let (status, code) = api
        .error(
            Method::PATCH,
            &next_uri,
            Some(json!({ "withholding_tax_ids": [], "unknown": 1 })),
        )
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    let (status, _) = api
        .error(Method::GET, "/purchase-withholdings?from=2026-03-01", None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let stranger = api.another_company();
    let foreign = stranger
        .ok(
            Method::GET,
            "/purchase-withholdings?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(foreign["data"], json!([]));
    assert_eq!(foreign["meta"]["totals"], json!([]));
    let foreign = stranger.ok(Method::GET, "/withholding-notices", None).await;
    assert_eq!(foreign["data"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn the_purchases_waiting_for_a_note_are_listed_by_guide_and_told_on_its_bill(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        2_000 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-01T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    api.created(
        "/withholding-taxes",
        json!({
            "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true,
            "payee_id": api.supplier, "due_day": 20
        }),
    )
    .await;
    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 500 * SACK, "purchased_on": "2026-03-10", "spot_price": {},
                "producer_note": "note_to_come"
            }),
        )
        .await;
    let list = "/purchase-withholdings/waiting-for-note";
    let answer = api.ok(Method::GET, list, None).await;
    let guide = answer["data"][0]["title_id"].as_str().unwrap().to_string();
    assert_eq!(
        answer,
        json!({
            "data": [{
                "title_id": guide, "title_description": "Funrural retido em 03/2026",
                "due_on": "2026-04-20", "guide_paid": false, "purchases_count": 1,
                "amount": 48_900
            }],
            "meta": {
                "purchases_count": 1, "amount": 48_900, "months": ["2026-03-01"],
                "paid_purchases_count": 0
            }
        })
    );
    let rows = format!("{list}/purchases?title_id={guide}");
    let answer = api.ok(Method::GET, &rows, None).await;
    assert_eq!(
        answer,
        json!({
            "data": [{
                "purchase_id": purchase["id"], "producer_name": "João da Silva",
                "purchased_on": "2026-03-10", "product_name": "Soja", "gross_value": 3_000_000,
                "tax_name": "Funrural", "rate": "1.63", "amount": 48_900,
                "producer_note": "note_to_come"
            }],
            "meta": { "page": 1, "per_page": 20, "total": 1 }
        })
    );
    let bill = api.ok(Method::GET, &format!("/titles/{guide}"), None).await;
    assert_eq!(
        bill["data"]["waiting_for_note"],
        json!({ "purchases_count": 1, "amount": 48_900 })
    );
    let producers = api.ok(Method::GET, "/titles?origin=purchase", None).await;
    let producers = format!("/titles/{}", id(&producers["data"][0]));
    let bill = api.ok(Method::GET, &producers, None).await;
    assert!(bill["data"].get("waiting_for_note").is_none());

    let paid = api
        .ok(Method::GET, &format!("{list}?guides=paid"), None)
        .await;
    assert_eq!(paid["data"], json!([]));
    let april = format!("{list}?competence=2026-04-10");
    let april = api.ok(Method::GET, &april, None).await;
    assert_eq!(april["data"], json!([]));
    assert_eq!(april["meta"]["months"], json!(["2026-03-01"]));
    let (status, refused) = api
        .owner(Method::GET, &format!("{list}?guides=late"), None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "guides");
    let (status, _) = api
        .error(Method::GET, &format!("{list}/purchases"), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let stranger = api.another_company();
    assert_eq!(
        stranger.ok(Method::GET, list, None).await["data"],
        json!([])
    );
    assert_eq!(
        stranger.ok(Method::GET, &rows, None).await["data"],
        json!([])
    );
}

#[sqlx::test(migrations = false)]
async fn the_guides_of_a_period_are_read_with_both_permissions(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        2_000 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-01T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    let funrural = api
        .created(
            "/withholding-taxes",
            json!({
                "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true,
                "payee_id": api.supplier, "due_day": 20
            }),
        )
        .await;
    api.created(
        "/purchases",
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 500 * SACK, "purchased_on": "2026-03-10", "spot_price": {},
            "producer_note": "with_note"
        }),
    )
    .await;
    let bills = api
        .ok(Method::GET, "/titles?origin=monthly_withholding", None)
        .await;
    let bill = &bills["data"][0];
    assert_eq!(bill["difference_amount"], 0);
    let producers = api.ok(Method::GET, "/titles?origin=purchase", None).await;
    assert_eq!(producers["data"][0]["difference_amount"], Value::Null);
    let shown = api
        .ok(Method::GET, &format!("/titles/{}", id(bill)), None)
        .await;
    assert_eq!(
        shown["data"]["guide_reversal_active"],
        GUIDE_REVERSAL_ACTIVE
    );
    assert_eq!(shown["data"]["second_guide_active"], SECOND_GUIDE_ACTIVE);
    assert_eq!(shown["data"].get("reversals"), None);

    let uri = "/purchase-withholdings/guides?from=2026-03-05&to=2026-03-06";
    let guides = api.ok(Method::GET, uri, None).await;
    assert_eq!(
        guides,
        json!({
            "data": [{
                "title_id": bill["id"], "description": "Funrural retido em 03/2026",
                "tax_name": "Funrural", "competence": "2026-03-01", "number": 1,
                "due_on": "2026-04-20", "original": 48_900, "reversed": 0, "paid": 0,
                "open": 48_900, "difference": 0, "status": "open", "overdue": true
            }],
            "meta": {
                "in_force": 48_900, "paid": 0, "open": 48_900, "count": 1, "reversed_count": 0
            }
        })
    );
    for (query, count) in [
        (format!("&tax_id={}", id(&funrural)), 1),
        (format!("&tax_id={}", api.soybean), 0),
    ] {
        let of_the_tax = api.ok(Method::GET, &format!("{uri}{query}"), None).await;
        assert_eq!(of_the_tax["meta"]["count"], count, "{query}");
    }

    let both = ["purchase:read", "title:read"];
    for (held, expected) in [
        (&both[..1], StatusCode::FORBIDDEN),
        (&both[1..], StatusCode::FORBIDDEN),
        (&both[..], StatusCode::OK),
    ] {
        let (status, body) = api.call(Some(held), Method::GET, uri, None).await;
        assert_eq!(status, expected, "{held:?}: {body}");
    }
    let (status, refused) = api
        .owner(
            Method::GET,
            "/purchase-withholdings/guides?from=2026-03-06&to=2026-03-05",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "to");
    let (status, _) = api
        .error(
            Method::GET,
            "/purchase-withholdings/guides?from=2026-03-06",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let stranger = api.another_company();
    let foreign = stranger.ok(Method::GET, uri, None).await;
    assert_eq!(foreign["data"], json!([]));
    assert_eq!(foreign["meta"]["count"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_late_note_is_told_only_on_the_purchase_until_its_tax_is_withheld(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        2_000 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-01T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    api.created(
        "/withholding-taxes",
        json!({
            "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true,
            "payee_id": api.supplier, "due_day": 20
        }),
    )
    .await;
    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 500 * SACK, "purchased_on": "2026-03-10", "spot_price": {},
                "producer_note": "without_note"
            }),
        )
        .await;
    let uri = format!("/purchases/{}", id(&purchase));
    let read = async || api.ok(Method::GET, &uri, None).await["data"].clone();
    assert!(read().await.get("late_note").is_none());

    sqlx::query(
        "INSERT INTO finance.fiscal_notes
           (invoice_id, company_id, direction, status, operation, operation_id, source_version,
            updated_at, issued_on)
         VALUES ($1, $2, 'received', 'active', 'purchase', $3, 1, now(), '2026-03-20')",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .bind(Uuid::parse_str(&id(&purchase)).unwrap())
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        read().await["late_note"],
        json!({
            "case": "offer", "taxes": [{ "name": "Funrural", "rate": "1.63" }],
            "withheld_total": 48_900, "current_net_value": 3_000_000,
            "new_net_value": 2_951_100, "closed_month": null
        })
    );
    let listed = api.ok(Method::GET, "/purchases", None).await;
    assert!(listed["data"][0].get("late_note").is_none());

    let accepted = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "producer_note": "with_note" })),
        )
        .await;
    assert_eq!(accepted["data"]["net_value"], 2_951_100);
    assert!(read().await.get("late_note").is_none());
}

#[sqlx::test(migrations = false)]
async fn a_direct_recompute_leaves_a_guide_paid_in_part_as_it_is_and_answers_the_difference(
    pool: PgPool,
) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        2_000 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-01T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    api.created(
        "/withholding-taxes",
        json!({
            "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true,
            "payee_id": api.supplier, "due_day": 20
        }),
    )
    .await;
    let purchase = json!({
        "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
        "quantity": 500 * SACK, "purchased_on": "2026-03-10", "spot_price": {},
        "producer_note": "with_note"
    });
    api.created("/purchases", purchase.clone()).await;
    let moved = api.created("/purchases", purchase).await;
    let guides = "/titles?origin=monthly_withholding";
    let guide = api.ok(Method::GET, guides, None).await["data"][0].clone();
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 100_000, "opening_on": "2026-01-01" }),
        )
        .await;
    api.created(
        "/settlements",
        json!({
            "title_id": guide["id"], "installment_number": 1,
            "account_id": cash["id"], "amount": 1_000, "settled_on": "2026-04-12"
        }),
    )
    .await;
    sqlx::query("UPDATE finance.purchases SET purchased_on = '2026-04-10' WHERE id = $1")
        .bind(Uuid::parse_str(&id(&moved)).unwrap())
        .execute(&api.pool)
        .await
        .unwrap();
    let uri = "/purchase-withholdings/recompute-competence";

    let dry = api
        .ok(Method::POST, uri, Some(json!({ "mode": "dry_run" })))
        .await;
    let applied = api
        .ok(
            Method::POST,
            uri,
            Some(json!({ "mode": "apply", "plan_digest": dry["data"]["plan_digest"] })),
        )
        .await;

    for answer in [&dry["data"], &applied["data"]] {
        assert!(answer.get("guides").is_none());
        assert_eq!(answer["items"].as_array().unwrap().len(), 1);
        assert_eq!(answer["items"][0]["purchase_id"], moved["id"]);
        assert_eq!(answer["items"][0]["outcome"], "held_leaving_settled");
        let months: Vec<Value> = answer["months"]
            .as_array()
            .unwrap()
            .iter()
            .map(|month| {
                json!([
                    month["month"],
                    month["payable_before"],
                    month["payable_after"],
                    month["settled"],
                    month["held_difference"],
                ])
            })
            .collect();
        assert_eq!(
            months,
            [
                json!(["2026-03-01", 97_800, 97_800, 1_000, -48_900]),
                json!(["2026-04-01", 0, 0, 0, 48_900]),
            ]
        );
    }
    let after = api.ok(Method::GET, guides, None).await;
    assert_eq!(after["meta"]["total"], 1);
    assert_eq!(after["data"][0]["amount"], 97_800);
}

#[sqlx::test(migrations = false)]
async fn an_inactive_tax_is_never_withheld_for_a_producer_and_the_withheld_list_is_newest_first(
    pool: PgPool,
) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        2_000 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-01T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    let funrural = api
        .created(
            "/withholding-taxes",
            json!({
                "name": "Funrural", "rate": "1.63", "withheld_by_default": true, "active": true,
                "payee_id": api.supplier, "due_day": 20
            }),
        )
        .await;
    let senar = api
        .created(
            "/withholding-taxes",
            json!({
                "name": "Senar", "rate": "0.20", "withheld_by_default": false, "active": true,
                "payee_id": api.supplier, "due_day": 25
            }),
        )
        .await;
    let purchase = |purchased_on: &str| {
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 500 * SACK, "purchased_on": purchased_on, "spot_price": {},
            "producer_note": "with_note"
        })
    };
    let first = api.created("/purchases", purchase("2026-03-10")).await;
    let second = api.created("/purchases", purchase("2026-03-10")).await;
    let third = api.created("/purchases", purchase("2026-03-25")).await;
    let uri = format!("/producer-withholdings/{}", api.producer);
    api.ok(
        Method::PATCH,
        &uri,
        Some(json!({ "taxes": [{ "tax_id": funrural["id"], "withheld": true }] })),
    )
    .await;

    let deactivated = api
        .ok(
            Method::PATCH,
            &format!("/withholding-taxes/{}", id(&funrural)),
            Some(json!({ "active": false, "withholding_reason": "Lei nova dispensou" })),
        )
        .await;
    assert_eq!(deactivated["data"]["active"], false);

    let producer = api.ok(Method::GET, &uri, None).await;
    assert_eq!(
        producer["data"]["taxes"],
        json!([
            {
                "tax_id": funrural["id"], "name": "Funrural", "rate": "1.63", "active": false,
                "withheld_by_default": true, "setting": true, "withheld": false
            },
            {
                "tax_id": senar["id"], "name": "Senar", "rate": "0.20", "active": true,
                "withheld_by_default": false, "setting": null, "withheld": false
            },
        ])
    );
    let mut naming_it = purchase("2026-03-26");
    naming_it["withholding_tax_ids"] = json!([funrural["id"]]);
    let (status, answer) = api.owner(Method::POST, "/purchases", Some(naming_it)).await;
    assert_eq!(status.as_u16(), 422, "{answer}");
    assert_eq!(answer["error"]["code"], "withholding_tax_inactive");
    assert_eq!(
        answer["error"]["message"],
        "O imposto Funrural está inativo e não é retido em novas compras."
    );
    let defaulted = api.created("/purchases", purchase("2026-03-27")).await;
    assert_eq!(defaulted["withholdings"], json!([]));
    let unused = api
        .created(
            "/withholding-taxes",
            json!({
                "name": "Taxa Exemplo", "rate": "0.10", "withheld_by_default": false,
                "active": true, "payee_id": api.supplier, "due_day": 25
            }),
        )
        .await;
    let unused_uri = format!("/withholding-taxes/{}", id(&unused));
    for body in [None, Some(json!({}))] {
        let (status, refused) = api.owner(Method::DELETE, &unused_uri, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["field"], "reason");
        assert_eq!(
            refused["error"]["message"],
            "Diga por que o imposto está sendo removido."
        );
    }
    let reason = json!({ "reason": "Cadastrado em dobro" });
    let removed = api.ok(Method::DELETE, &unused_uri, Some(reason)).await;
    assert_eq!(removed["data"]["id"], unused["id"]);
    let kept = api
        .ok(
            Method::PATCH,
            &format!("/purchases/{}", id(&first)),
            Some(json!({ "withholding_tax_ids": [funrural["id"], senar["id"]] })),
        )
        .await;
    assert_eq!(kept["data"]["withholdings"].as_array().unwrap().len(), 2);
    assert_eq!(kept["data"]["withheld_value"], 48_900 + 6_000);

    let list = api
        .ok(
            Method::GET,
            "/purchase-withholdings?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    let order: Vec<(String, String)> = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["purchase_id"].as_str().unwrap().to_string(),
                row["tax_name"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            (id(&third), "Funrural".to_string()),
            (id(&second), "Funrural".to_string()),
            (id(&first), "Funrural".to_string()),
            (id(&first), "Senar".to_string()),
        ]
    );
    assert_eq!(
        list["meta"]["totals"],
        json!([
            { "tax_id": funrural["id"], "name": "Funrural", "amount": 146_700, "reverted": 0 },
            { "tax_id": senar["id"], "name": "Senar", "amount": 6_000, "reverted": 0 },
        ])
    );
    let reverted = api
        .ok(
            Method::GET,
            "/purchase-withholdings?from=2026-03-01&to=2026-03-31&status=reverted",
            None,
        )
        .await;
    assert_eq!(reverted["data"], json!([]));
    let (status, answer) = api
        .owner(
            Method::GET,
            "/purchase-withholdings?from=2026-03-01&to=2026-03-31&status=canceled",
            None,
        )
        .await;
    assert_eq!(status.as_u16(), 422, "{answer}");
    assert_eq!(answer["error"]["code"], "invalid");
    assert_eq!(answer["error"]["field"], "status");
    assert_eq!(answer["error"]["message"], "Situação inválida.");
}

impl Api {
    async fn settings_fee(&self, fee: i64) {
        self.ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "drying_cleaning_fee_per_sack": fee })),
        )
        .await;
    }
}

impl Api {
    fn envelope<E: shared_kernel::events::Event>(&self, event: &E) -> EventEnvelope {
        EventEnvelope::new(&Caller::system(None), event)
    }

    async fn handle<E: shared_kernel::events::Event>(
        &self,
        envelope: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.events
            .iter()
            .find(|subscriber| subscriber.event_type() == E::TYPE)
            .unwrap()
            .handle(envelope)
            .await
    }

    async fn audits(&self, action: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = $1",
        )
        .bind(action)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn inbox_rows(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM finance.inbox")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn the_same_event_delivered_twice_changes_nothing_the_second_time(pool: PgPool) {
    let api = api(&pool).await;
    api.settings_fee(350).await;
    let exit = MovementRegistered {
        counterparty_id: Some(api.buyer),
        ..api.movement(MovementKind::Exit, None, vec![(None, -20 * SACK)])
    };
    let withdrawal = api.movement(
        MovementKind::Exit,
        None,
        vec![(Some(api.producer), -30 * SACK)],
    );
    let exit_event = api.envelope(&exit);
    let withdrawal_event = api.envelope(&withdrawal);

    for _ in 0..3 {
        api.handle::<MovementRegistered>(&exit_event).await.unwrap();
        api.handle::<MovementRegistered>(&withdrawal_event)
            .await
            .unwrap();
    }

    let sales = api.ok(Method::GET, "/sales", None).await;
    let withdrawals = api.ok(Method::GET, "/withdrawals", None).await;
    let titles = api.ok(Method::GET, "/titles", None).await;
    assert_eq!(sales["meta"]["total"], 1);
    assert_eq!(withdrawals["meta"]["total"], 1);
    assert_eq!(titles["meta"]["total"], 1);
    assert_eq!(api.audits("finance.sale.apply_movement").await, 1);
    assert_eq!(api.audits("finance.withdrawal.apply_movement").await, 1);
    assert_eq!(api.inbox_rows().await, 2);

    let reversal = MovementRegistered {
        movement_id: Uuid::now_v7(),
        kind: MovementKind::Reversal,
        reverses_id: Some(exit.movement_id),
        changes: vec![BalanceChange {
            delta: 20 * SACK,
            ..exit.changes[0].clone()
        }],
        ..exit.clone()
    };
    let reversal_event = api.envelope(&reversal);
    for _ in 0..3 {
        api.handle::<MovementRegistered>(&reversal_event)
            .await
            .unwrap();
    }
    let canceled = api.ok(Method::GET, "/sales", None).await;
    assert_eq!(canceled["data"][0]["status"], "canceled");
    assert_eq!(api.audits("finance.sale.apply_movement").await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_reversal_that_arrives_before_its_exit_fails_without_a_trace_and_works_on_retry(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let exit = MovementRegistered {
        counterparty_id: Some(api.buyer),
        ..api.movement(MovementKind::Exit, None, vec![(None, -20 * SACK)])
    };
    let reversal = MovementRegistered {
        movement_id: Uuid::now_v7(),
        kind: MovementKind::Reversal,
        reverses_id: Some(exit.movement_id),
        changes: vec![BalanceChange {
            delta: 20 * SACK,
            ..exit.changes[0].clone()
        }],
        ..exit.clone()
    };
    let reversal_event = api.envelope(&reversal);

    let early = api.handle::<MovementRegistered>(&reversal_event).await;
    assert!(early.is_err());
    assert_eq!(api.inbox_rows().await, 0);
    assert_eq!(api.audits("finance.sale.apply_movement").await, 0);

    api.handle::<MovementRegistered>(&api.envelope(&exit))
        .await
        .unwrap();
    api.handle::<MovementRegistered>(&reversal_event)
        .await
        .unwrap();

    let sales = api.ok(Method::GET, "/sales", None).await;
    assert_eq!(sales["meta"]["total"], 1);
    assert_eq!(sales["data"][0]["status"], "canceled");
    assert_eq!(api.inbox_rows().await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_rejection_and_a_company_purge_delivered_twice_act_once(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        None,
        10 * SACK,
    );
    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean,
                "quantity": 10 * SACK, "purchased_on": "2026-03-10"
            }),
        )
        .await;
    let rejection = api.envelope(&PurchaseRejected {
        purchase_id: Uuid::parse_str(&id(&purchase)).unwrap(),
        company_id: api.company_id,
        code: "insufficient_stock".to_string(),
    });

    for _ in 0..2 {
        api.handle::<PurchaseRejected>(&rejection).await.unwrap();
    }

    assert_eq!(api.audits("finance.purchase.reject").await, 1);
    let rejected = api
        .ok(Method::GET, &format!("/purchases/{}", id(&purchase)), None)
        .await;
    assert_eq!(rejected["data"]["rejection_code"], "insufficient_stock");

    let purge = api.envelope(&CompanyPurged {
        company_id: api.company_id,
    });
    for _ in 0..2 {
        api.handle::<CompanyPurged>(&purge).await.unwrap();
    }
    assert_eq!(api.audits("finance.company_purged").await, 1);
    let other_purge = api.envelope(&CompanyPurged {
        company_id: api.company_id,
    });
    api.handle::<CompanyPurged>(&other_purge).await.unwrap();
    assert_eq!(api.audits("finance.company_purged").await, 1);
}

impl Api {
    /// A shareholder's partner contract and a withdrawal of the same producer and product.
    async fn partner_contract_and_load(
        &self,
        sacks_count: i64,
    ) -> (String, MovementRegistered, String) {
        self.ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_ids": [self.producer] })),
        )
        .await;
        let contract = self
            .created(
                "/partner-contracts",
                json!({
                    "seller_id": self.producer, "buyer_id": self.buyer,
                    "product_id": self.soybean, "harvest_id": self.harvest,
                    "quantity": 1_000 * SACK, "price_per_sack": 13_000,
                    "delivery_from": "2026-03-01", "delivery_until": "2026-05-31"
                }),
            )
            .await;
        let exit = self.movement(
            MovementKind::Exit,
            None,
            vec![(Some(self.producer), -sacks_count * SACK)],
        );
        self.deliver(&exit).await;
        let withdrawal = id(&self
            .ok(
                Method::GET,
                &format!("/withdrawals?movement_id={}", exit.movement_id),
                None,
            )
            .await["data"][0]);
        (id(&contract), exit, withdrawal)
    }

    fn reversal_of_exit(&self, exit: &MovementRegistered) -> MovementRegistered {
        MovementRegistered {
            movement_id: Uuid::now_v7(),
            kind: MovementKind::Reversal,
            reverses_id: Some(exit.movement_id),
            changes: vec![BalanceChange {
                delta: -exit.changes[0].delta,
                ..exit.changes[0].clone()
            }],
            ..exit.clone()
        }
    }

    /// The inbox redelivers an event whose commit lost a race (409); so does this.
    async fn deliver_until_applied<E: shared_kernel::events::Event>(&self, event: &E) {
        let envelope = EventEnvelope::new(&Caller::system(None), event);
        let subscriber = self
            .events
            .iter()
            .find(|subscriber| subscriber.event_type() == E::TYPE)
            .unwrap();
        for _ in 0..5 {
            if subscriber.handle(&envelope).await.is_ok() {
                return;
            }
        }
        panic!("the event was never applied");
    }
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[sqlx::test(migrations = false)]
async fn the_linkable_read_has_exactly_the_decision_4_keys_and_needs_no_contract_read(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let (contract, _, withdrawal) = api.partner_contract_and_load(100).await;
    let uri = format!("/partner-contracts/linkable?withdrawal_id={withdrawal}");

    let (status, body) = api
        .call(Some(&["withdrawal:update"]), Method::GET, &uri, None)
        .await;
    let (denied, _) = api
        .call(
            Some(&["withdrawal:update"]),
            Method::GET,
            &format!("/partner-contracts/{contract}"),
            None,
        )
        .await;
    let (reader, _) = api
        .call(Some(&["partner_contract:read"]), Method::GET, &uri, None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(keys(&body["data"]), ["contracts", "reversed", "withdrawal"]);
    assert_eq!(
        keys(&body["data"]["withdrawal"]),
        [
            "harvest_id",
            "harvest_name",
            "id",
            "partner_contract",
            "quantity",
            "ticket_id",
            "ticket_scale_code",
            "withdrawn_on"
        ]
    );
    assert_eq!(
        keys(&body["data"]["contracts"][0]),
        [
            "buyer_name",
            "harvest_name",
            "id",
            "label",
            "number",
            "product_name",
            "seller_name",
            "to_deliver"
        ]
    );
    assert_eq!(body["data"]["contracts"][0]["id"], contract);
    assert_eq!(denied, StatusCode::FORBIDDEN);
    assert_eq!(
        reader,
        StatusCode::FORBIDDEN,
        "partner_contract:read alone cannot link"
    );
}

#[sqlx::test(migrations = false)]
async fn a_link_racing_a_reversal_never_leaves_a_reversed_load_linked(pool: PgPool) {
    let api = api(&pool).await;
    let (contract, first_exit, first) = api.partner_contract_and_load(100).await;
    let mut loads = vec![(first_exit, first)];
    for _ in 0..7 {
        let exit = api.movement(
            MovementKind::Exit,
            None,
            vec![(Some(api.producer), -100 * SACK)],
        );
        api.deliver(&exit).await;
        let withdrawal = id(&api
            .ok(
                Method::GET,
                &format!("/withdrawals?movement_id={}", exit.movement_id),
                None,
            )
            .await["data"][0]);
        loads.push((exit, withdrawal));
    }

    for (exit, withdrawal) in &loads {
        let reversal = api.reversal_of_exit(exit);
        let uri = format!("/withdrawals/{withdrawal}/partner-contract");
        let link = api.owner(
            Method::PUT,
            &uri,
            Some(json!({ "partner_contract_id": contract, "current_partner_contract_id": null })),
        );
        let reverse = async {
            // Inventory commits the reversal before finance hears of it.
            api.stock.reverse(api.company_id, exit.movement_id);
            api.deliver_until_applied(&reversal).await;
        };
        let ((status, body), ()) =
            tokio::time::timeout(std::time::Duration::from_secs(30), async {
                tokio::join!(link, reverse)
            })
            .await
            .expect("no deadlock");

        assert!(
            [
                StatusCode::OK,
                StatusCode::CONFLICT,
                StatusCode::UNPROCESSABLE_ENTITY
            ]
            .contains(&status),
            "{status} {body}"
        );
        let stored = api
            .ok(Method::GET, &format!("/withdrawals/{withdrawal}"), None)
            .await;
        assert!(
            stored["data"]["partner_contract"].is_null(),
            "reversed load still linked (link answered {status}): {stored}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_partner_contract_patch_naming_the_seller_answers_400_bad_request(pool: PgPool) {
    let api = api(&pool).await;

    let (status, body) = api
        .owner(
            Method::PATCH,
            &format!("/partner-contracts/{}", Uuid::now_v7()),
            Some(json!({ "version": 1, "seller_id": Uuid::now_v7() })),
        )
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "bad_request");
}

#[sqlx::test(migrations = false)]
async fn the_link_routes_refuse_a_missing_current_link_an_unknown_field_and_a_missing_query(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let uri = format!("/withdrawals/{}/partner-contract", Uuid::now_v7());

    for body in [
        json!({ "partner_contract_id": Uuid::now_v7() }),
        json!({ "partner_contract_id": Uuid::now_v7(), "current_partner_contract_id": null, "version": 1 }),
    ] {
        let (status, answer) = api.owner(Method::PUT, &uri, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
        assert_eq!(answer["error"]["code"], "bad_request");
    }
    let (status, answer) = api.owner(Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert_eq!(answer["error"]["code"], "bad_request");
}

#[sqlx::test(migrations = false)]
async fn a_contract_patch_changes_only_what_it_names_and_null_clears_the_optional_fields(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "purchase",
            500,
            json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "term", "payment_term_days": 30, "notes": "Nº 1" }),
        )
        .await;
    let uri = format!("/contracts/{}", id(&contract));

    let dated = api
        .ok(
            Method::PATCH,
            &uri,
            Some(
                json!({ "payment_term_days": null, "payment_due_on": "2026-04-30", "notes": null }),
            ),
        )
        .await;
    let fixing = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({
                "pricing": "to_be_fixed", "price_per_sack": null, "payment_modality": "on_fixation",
                "payment_due_on": null, "payment_term_days": 5, "premium": 150
            })),
        )
        .await;
    let (unknown, unknown_code) = api
        .error(
            Method::PATCH,
            &uri,
            Some(json!({ "partner_id": api.buyer })),
        )
        .await;
    let (both, both_field) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "payment_modality": "term", "payment_term_days": 5, "payment_due_on": "2026-05-01" })),
        )
        .await;
    let back = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({
                "pricing": "fixed", "price_per_sack": 6_100, "premium": null,
                "payment_modality": "on_delivery", "payment_term_days": null
            })),
        )
        .await;

    assert_eq!(dated["data"]["payment_term_days"], Value::Null);
    assert_eq!(dated["data"]["payment_due_on"], "2026-04-30");
    assert_eq!(dated["data"]["notes"], Value::Null);
    assert_eq!(dated["data"]["quantity"], 500 * SACK);
    assert_eq!(fixing["data"]["pricing"], "to_be_fixed");
    assert_eq!(fixing["data"]["price_per_sack"], Value::Null);
    assert_eq!(fixing["data"]["premium"], 150);
    assert_eq!(fixing["data"]["payment_term_days"], 5);
    assert_eq!(fixing["data"]["effective_price"], Value::Null);
    assert_eq!(
        (unknown, unknown_code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    assert_eq!(both, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(both_field["error"]["field"], "payment_term_days");
    assert_eq!(back["data"]["pricing"], "fixed");
    assert_eq!(back["data"]["premium"], Value::Null);
    assert_eq!(back["data"]["effective_price"], 6_100);
    assert_eq!(back["data"]["payment_modality"], "on_delivery");
}

#[sqlx::test(migrations = false)]
async fn extreme_amounts_are_answered_never_with_a_server_error(pool: PgPool) {
    let api = api(&pool).await;
    let energy = api.category("Energia").await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    sqlx::query("UPDATE finance.accounts SET opening_balance = $1 WHERE id = $2")
        .bind(i64::MAX)
        .bind(Uuid::parse_str(cash["id"].as_str().unwrap()).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = api
        .owner(
            Method::POST,
            "/transactions",
            Some(json!({ "account_id": cash["id"], "direction": "in", "amount": 1, "occurred_on": "2026-03-10", "description": "x", "category_id": energy })),
        )
        .await;
    let listing = api.owner(Method::GET, "/accounts", None).await;
    let statement = api.owner(Method::GET, "/transactions", None).await;

    assert!(
        !status.is_server_error(),
        "an In of 1 over an opening balance of i64::MAX answered {status}: {body}"
    );
    assert!(
        !listing.0.is_server_error(),
        "GET /accounts answered {}",
        listing.0
    );
    assert!(
        !statement.0.is_server_error(),
        "GET /transactions answered {}",
        statement.0
    );
}

#[sqlx::test(migrations = false)]
async fn a_huge_partly_fixed_contract_is_listed_without_a_panic(pool: PgPool) {
    let api = api(&pool).await;
    let quantity = 5_000_000_000_000_000_000_i64;
    let sale = api
        .contract_of(
            "sale",
            quantity,
            json!({ "pricing": "to_be_fixed", "payment_modality": "on_fixation", "payment_term_days": 0 }),
        )
        .await;
    let purchase = api
        .contract_of(
            "purchase",
            quantity,
            json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery" }),
        )
        .await;
    api.created(
        "/contract-links",
        json!({ "sale_contract_id": sale["id"], "purchase_contract_id": purchase["id"], "quantity": quantity }),
    )
    .await;
    api.created(
        "/fixations",
        json!({ "contract_id": sale["id"], "quantity": 4_000_000_000_000_000_000_i64, "price_per_sack": 13_000, "fixed_on": "2026-03-10" }),
    )
    .await;

    let (status, _) = api.owner(Method::GET, "/contracts", None).await;

    assert!(!status.is_server_error());
}

#[sqlx::test(migrations = false)]
async fn a_margin_total_too_large_to_hold_is_null_while_the_margin_per_sack_shows(pool: PgPool) {
    let api = api(&pool).await;
    let quantity = 5_000_000_000_000_000_000_i64;
    let sale = api
        .contract_of(
            "sale",
            quantity,
            json!({ "pricing": "fixed", "price_per_sack": 300_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let purchase = api
        .contract_of(
            "purchase",
            quantity,
            json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery" }),
        )
        .await;
    api.created(
        "/contract-links",
        json!({ "sale_contract_id": sale["id"], "purchase_contract_id": purchase["id"], "quantity": quantity }),
    )
    .await;

    let view = api
        .ok(Method::GET, &format!("/contracts/{}", id(&sale)), None)
        .await;
    let listed = api.ok(Method::GET, "/contracts", None).await;

    assert_eq!(view["data"]["margin_per_sack"], 294_000);
    assert_eq!(view["data"]["margin_total"], Value::Null);
    assert_eq!(view["data"]["covered"], quantity);
    assert_eq!(view["data"]["uncovered"], 0);
    assert_eq!(listed["meta"]["total"], 2);
}

impl Api {
    async fn contract_of(&self, kind: &str, quantity: i64, pricing: Value) -> Value {
        let partner = if kind == "purchase" {
            self.producer
        } else {
            self.buyer
        };
        let mut body = json!({
            "kind": kind,
            "partner_id": partner,
            "product_id": self.soybean,
            "harvest_id": self.harvest,
            "quantity": quantity,
            "delivery_from": "2026-01-01",
            "delivery_until": "2026-06-30",
        });
        for (key, value) in pricing.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.created("/contracts", body).await
    }
}

#[sqlx::test(migrations = false)]
async fn every_free_text_is_trimmed_and_refused_with_a_control_character_or_over_its_size(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let energy = api.category("Energia").await;
    let fuel = api.category("Combustível").await;
    let long = "a".repeat(201);
    let too_long = "a".repeat(10_001);
    let account_body = |name: Value, bank: Value| json!({ "name": name, "kind": "bank", "opening_balance": 0, "opening_on": "2026-01-01", "bank": bank });
    let bank = json!({ "bank_code": "001", "branch": "1234", "number": "98765-0" });
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "  Caixa  ", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    assert_eq!(cash["name"], "Caixa");

    let mut bad: Vec<(&str, String, Value, &str)> = vec![
        (
            "account name long",
            "/accounts".to_string(),
            account_body(json!(long), bank.clone()),
            "name",
        ),
        (
            "account name control",
            "/accounts".to_string(),
            account_body(json!("Ca\u{0}ixa"), bank.clone()),
            "name",
        ),
        (
            "account name blank",
            "/accounts".to_string(),
            account_body(json!("   "), bank.clone()),
            "name",
        ),
        (
            "bank branch long",
            "/accounts".to_string(),
            account_body(
                json!("Banco"),
                json!({ "bank_code": "001", "branch": long, "number": "1" }),
            ),
            "bank.branch",
        ),
        (
            "bank number control",
            "/accounts".to_string(),
            account_body(
                json!("Banco"),
                json!({ "bank_code": "001", "branch": "1", "number": "1\n2" }),
            ),
            "bank.number",
        ),
        (
            "category long",
            "/categories".to_string(),
            json!({ "name": long, "kind": "expense" }),
            "name",
        ),
        (
            "category control",
            "/categories".to_string(),
            json!({ "name": "A\tB", "kind": "expense" }),
            "name",
        ),
        (
            "transaction description",
            "/transactions".to_string(),
            json!({ "account_id": cash["id"], "direction": "out", "amount": 1, "occurred_on": "2026-03-10", "description": too_long, "category_id": energy }),
            "description",
        ),
        (
            "title description",
            "/titles".to_string(),
            json!({ "kind": "payable", "partner_id": api.supplier, "description": "x\u{7}y", "category_id": energy, "installments": [{ "due_on": "2026-04-10", "amount": 1 }] }),
            "description",
        ),
        (
            "contract notes",
            "/contracts".to_string(),
            json!({
                "kind": "sale", "partner_id": api.buyer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": SACK, "pricing": "fixed", "price_per_sack": 1, "payment_modality": "on_delivery",
                "delivery_from": "2026-01-01", "delivery_until": "2026-02-01", "notes": too_long
            }),
            "notes",
        ),
        (
            "invoice number",
            "/input-purchases".to_string(),
            json!({
                "supplier_id": api.supplier, "invoice_number": long, "purchased_on": "2026-03-10", "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 1, "cost": 1 }],
                "installments": [{ "due_on": "2026-04-10", "amount": 1 }]
            }),
            "invoice_number",
        ),
    ];
    bad.push((
        "categories blank",
        "/categories".to_string(),
        json!({ "name": "", "kind": "income" }),
        "name",
    ));

    for (label, uri, body, field) in bad {
        let (status, response) = api.owner(Method::POST, &uri, Some(body)).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{label}: {response}"
        );
        assert_eq!(response["error"]["code"], "invalid", "{label}");
        assert_eq!(response["error"]["field"], field, "{label}: {response}");
    }
    let exactly = "b".repeat(200);
    let (status, _) = api
        .owner(
            Method::POST,
            "/categories",
            Some(json!({ "name": exactly, "kind": "income" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn every_list_refuses_a_page_or_a_page_size_out_of_bounds_and_defaults_to_twenty(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let lists = [
        "/accounts",
        "/transactions",
        "/categories",
        "/titles",
        "/settlements",
        "/board-prices",
        "/contracts",
        "/fixations",
        "/contract-links",
        "/purchases",
        "/sales",
        "/company-withdrawals",
        "/withdrawals",
        "/input-purchases",
        "/freights",
    ];

    for list in lists {
        for (query, field) in [
            ("page=0", "page"),
            ("per_page=0", "per_page"),
            ("per_page=101", "per_page"),
        ] {
            let (status, body) = api
                .owner(Method::GET, &format!("{list}?{query}"), None)
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{list}?{query}");
            assert_eq!(body["error"]["code"], "invalid", "{list}?{query}");
            assert_eq!(body["error"]["field"], field, "{list}?{query}");
        }
        let (status, _) = api
            .owner(Method::GET, &format!("{list}?page=abc"), None)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{list}?page=abc");
        let defaults = api.ok(Method::GET, list, None).await;
        assert_eq!(defaults["meta"]["page"], 1, "{list}");
        assert_eq!(defaults["meta"]["per_page"], 20, "{list}");
        let widest = api
            .ok(Method::GET, &format!("{list}?page=3&per_page=100"), None)
            .await;
        assert_eq!(widest["meta"]["page"], 3, "{list}");
        assert_eq!(widest["meta"]["per_page"], 100, "{list}");
        assert_eq!(widest["data"], json!([]), "{list}");
    }
    let (missing, _) = api
        .owner(
            Method::GET,
            "/finance/reports/categories?from=2026-03-01",
            None,
        )
        .await;
    let (backwards, body) = api
        .owner(
            Method::GET,
            "/finance/reports/categories?from=2026-03-31&to=2026-03-01",
            None,
        )
        .await;
    assert_eq!(missing, StatusCode::BAD_REQUEST);
    assert_eq!(backwards, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "invalid");
}

impl Api {
    async fn fixation_money(&self) -> (i64, i64) {
        let receivables = self
            .ok(Method::GET, "/titles?origin=fixation&per_page=100", None)
            .await;
        let titles: i64 = receivables["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|title| {
                title["amount"].as_i64().unwrap() - title["reversed_amount"].as_i64().unwrap()
            })
            .sum();
        let sales = self.ok(Method::GET, "/sales?per_page=100", None).await;
        let items: i64 = sales["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|sale| sale["status"] != "canceled")
            .flat_map(|sale| sale["items"].as_array().unwrap().iter())
            .filter(|item| !item["fixation_id"].is_null())
            .map(|item| item["value"].as_i64().unwrap())
            .sum();
        (titles, items)
    }

    async fn deliver_exit(
        &self,
        sacks_count: i64,
        contract: &Value,
    ) -> (MovementRegistered, String) {
        let exit = MovementRegistered {
            counterparty_id: Some(self.buyer),
            ..self.movement(MovementKind::Exit, None, vec![(None, -sacks_count * SACK)])
        };
        self.deliver(&exit).await;
        let sale = self
            .ok(
                Method::GET,
                &format!("/sales?movement_id={}", exit.movement_id),
                None,
            )
            .await["data"][0]
            .clone();
        self.ok(
            Method::PATCH,
            &format!("/sales/{}", id(&sale)),
            Some(json!({ "contract_id": contract["id"] })),
        )
        .await;
        (exit, id(&sale))
    }

    fn reversal(&self, exit: &MovementRegistered) -> MovementRegistered {
        MovementRegistered {
            movement_id: Uuid::now_v7(),
            kind: MovementKind::Reversal,
            reverses_id: Some(exit.movement_id),
            changes: exit
                .changes
                .iter()
                .map(|change| BalanceChange {
                    delta: -change.delta,
                    ..change.clone()
                })
                .collect(),
            ..exit.clone()
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_receivables_of_the_fixations_always_equal_the_value_of_the_items_they_price(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "sale",
            2_000,
            json!({ "pricing": "to_be_fixed", "payment_modality": "term", "payment_term_days": 30 }),
        )
        .await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let (first_exit, first) = api.deliver_exit(600, &contract).await;
    let (second_exit, second) = api.deliver_exit(400, &contract).await;
    let (third_exit, third) = api.deliver_exit(200, &contract).await;

    let one = api
        .created(
            "/fixations",
            json!({ "contract_id": contract["id"], "quantity": 700 * SACK, "price_per_sack": 13_000, "fixed_on": "2026-03-10" }),
        )
        .await;
    assert_eq!(api.fixation_money().await, (9_100_000, 9_100_000));
    let two = api
        .created(
            "/fixations",
            json!({ "contract_id": contract["id"], "quantity": 300 * SACK, "price_per_sack": 13_500, "fixed_on": "2026-03-11" }),
        )
        .await;
    assert_eq!(
        api.fixation_money().await,
        (9_100_000 + 4_050_000, 13_150_000)
    );
    let statuses = |sales: &Value| -> Vec<String> {
        sales["data"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .map(|sale| sale["status"].as_str().unwrap().to_string())
            .collect()
    };
    let sales = api.ok(Method::GET, "/sales?per_page=100", None).await;
    assert_eq!(statuses(&sales), ["priced", "priced", "pending"]);
    assert_eq!(
        api.ok(Method::GET, &format!("/contracts/{}", id(&contract)), None)
            .await["data"]["unpriced_delivered"],
        200 * SACK
    );

    api.deliver(&api.reversal(&third_exit)).await;
    assert_eq!(api.fixation_money().await, (13_150_000, 13_150_000));
    api.deliver(&api.reversal(&second_exit)).await;
    assert_eq!(api.fixation_money().await, (7_800_000, 7_800_000));
    let second_fixation = api
        .ok(Method::GET, &format!("/fixations/{}", id(&two)), None)
        .await;
    assert_eq!(second_fixation["data"]["used_quantity"], 0);
    assert_eq!(second_fixation["data"]["free_quantity"], 300 * SACK);
    let receivables = api.ok(Method::GET, "/titles?origin=fixation", None).await;
    assert_eq!(receivables["meta"]["total"], 2);
    assert_eq!(receivables["data"][1]["status"], "reversed");
    let title = receivables["data"][0].clone();
    api.created(
        "/settlements",
        json!({
            "title_id": title["id"], "installment_number": 1, "account_id": cash["id"],
            "amount": 7_000_000, "settled_on": "2026-04-12"
        }),
    )
    .await;

    api.deliver(&api.reversal(&first_exit)).await;

    let kept = api.ok(Method::GET, &format!("/sales/{first}"), None).await;
    assert_eq!(kept["data"]["status"], "reverted");
    assert_eq!(api.fixation_money().await, (7_800_000, 7_800_000));
    let (cannot, cannot_code) = api
        .error(Method::DELETE, &format!("/fixations/{}", id(&one)), None)
        .await;
    assert_eq!(
        (cannot, cannot_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "title_has_settlements")
    );
    let canceled = api.ok(Method::GET, &format!("/sales/{second}"), None).await;
    assert_eq!(canceled["data"]["status"], "canceled");
    let last = api.ok(Method::GET, &format!("/sales/{third}"), None).await;
    assert_eq!(last["data"]["status"], "canceled");
}

fn text_leaves(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => found.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| text_leaves(item, found)),
        Value::Object(fields) => fields.values().for_each(|item| text_leaves(item, found)),
        _ => {}
    }
}

fn partner_ids(value: &Value, found: &mut BTreeSet<Uuid>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| partner_ids(item, found)),
        Value::Object(fields) => {
            for (key, item) in fields {
                let is_partner = matches!(
                    key.as_str(),
                    "partner_id" | "buyer_id" | "producer_id" | "supplier_id" | "carrier_id"
                );
                match item.as_str().and_then(|text| text.parse().ok()) {
                    Some(partner) if is_partner => {
                        found.insert(partner);
                    }
                    _ => partner_ids(item, found),
                }
            }
        }
        _ => {}
    }
}

fn leaves_of(record: &shared_kernel::events::ActionPerformed) -> Vec<String> {
    let mut found = Vec::new();
    for state in [&record.before, &record.after].into_iter().flatten() {
        text_leaves(state, &mut found);
    }
    found
}

fn anonymized(record: &shared_kernel::events::ActionPerformed) -> Vec<String> {
    let mut record = record.clone();
    for path in record.personal_fields.clone() {
        for state in [&mut record.before, &mut record.after]
            .into_iter()
            .flatten()
        {
            if let Some(value) = state.pointer_mut(&path) {
                *value = Value::String("[anonymized]".to_string());
            }
        }
    }
    leaves_of(&record)
}

#[sqlx::test(migrations = false)]
async fn every_typed_text_of_the_audit_trail_is_marked_and_each_record_about_a_partner_names_it(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let bank = api
        .created(
            "/accounts",
            json!({
                "name": "Banco do Brasil", "kind": "bank", "opening_balance": 0, "opening_on": "2026-01-01",
                "bank": { "bank_code": "001", "branch": "1234", "number": "98765-0" }
            }),
        )
        .await;
    api.ok(
        Method::PATCH,
        &format!("/accounts/{}", id(&bank)),
        Some(json!({
            "name": "Banco Cooperativo",
            "bank": { "bank_code": "748", "branch": "0101", "number": "12345-6" }
        })),
    )
    .await;
    api.ok(Method::DELETE, &format!("/accounts/{}", id(&bank)), None)
        .await;
    let other = api
        .created(
            "/accounts",
            json!({
                "name": "Conta do Sicredi", "kind": "bank", "opening_balance": 0, "opening_on": "2026-01-01",
                "bank": { "bank_code": "748", "branch": "0202", "number": "55555-5" }
            }),
        )
        .await;
    api.ok(
        Method::POST,
        &format!("/accounts/{}/purge", id(&other)),
        None,
    )
    .await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa da sede", "kind": "cash", "opening_balance": 100_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let petty = api
        .created(
            "/accounts",
            json!({ "name": "Caixa pequeno", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let freight = api
        .created(
            "/categories",
            json!({ "name": "Fretes de insumo", "kind": "expense" }),
        )
        .await;
    api.ok(
        Method::PATCH,
        &format!("/categories/{}", id(&freight)),
        Some(json!({ "name": "Fretes e pedágios" })),
    )
    .await;
    api.ok(
        Method::DELETE,
        &format!("/categories/{}", id(&freight)),
        None,
    )
    .await;
    let energy = api.category("Energia").await;
    let light = api
        .created(
            "/transactions",
            json!({ "account_id": cash["id"], "direction": "out", "amount": 32_000, "occurred_on": "2026-03-10", "description": "Conta de luz do sítio", "category_id": energy }),
        )
        .await;
    api.ok(
        Method::DELETE,
        &format!("/transactions/{}", id(&light)),
        reversal(),
    )
    .await;
    let transfer = api
        .created(
            &format!("/accounts/{}/transfer", id(&cash)),
            json!({ "to_account_id": petty["id"], "amount": 5_000, "occurred_on": "2026-03-11", "description": "Reforço do caixa pequeno" }),
        )
        .await;
    api.ok(
        Method::DELETE,
        &format!("/transactions/{}", id(&transfer["outgoing"])),
        reversal(),
    )
    .await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia de março",
                "category_id": energy, "installments": [{ "due_on": "2026-05-10", "amount": 30_000 }]
            }),
        )
        .await;
    api.ok(
        Method::PATCH,
        &format!("/titles/{}", id(&title)),
        Some(json!({ "description": "Energia de abril" })),
    )
    .await;
    let settlement = api
        .created(
            "/settlements",
            json!({
                "title_id": title["id"], "installment_number": 1,
                "account_id": cash["id"], "amount": 30_000, "settled_on": "2026-04-12"
            }),
        )
        .await;
    api.ok(
        Method::DELETE,
        &format!("/settlements/{}", id(&settlement)),
        reversal(),
    )
    .await;
    api.ok(Method::DELETE, &format!("/titles/{}", id(&title)), None)
        .await;
    let purged = api
        .created(
            "/titles",
            json!({
                "kind": "receivable", "partner_id": api.buyer, "description": "Aluguel do silo",
                "category_id": api.category("Outras receitas").await,
                "installments": [{ "due_on": "2026-05-10", "amount": 10_000 }]
            }),
        )
        .await;
    api.ok(
        Method::POST,
        &format!("/titles/{}/purge", id(&purged)),
        None,
    )
    .await;
    let contract = api
        .contract(
            "sale",
            500,
            json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery", "notes": "Contrato do Produtor A" }),
        )
        .await;
    api.ok(
        Method::PATCH,
        &format!("/contracts/{}", id(&contract)),
        Some(json!({ "notes": "Contrato aditado" })),
    )
    .await;
    api.ok(
        Method::POST,
        &format!("/contracts/{}/close", id(&contract)),
        None,
    )
    .await;
    let removed = api
        .contract(
            "purchase",
            100,
            json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery", "notes": "Entrega na balsa" }),
        )
        .await;
    api.ok(
        Method::DELETE,
        &format!("/contracts/{}", id(&removed)),
        Some(json!({ "reason": "Digitado duas vezes" })),
    )
    .await;
    let fuel = api.category("Combustível").await;
    api.created(
        "/input-purchases",
        json!({
            "supplier_id": api.supplier, "invoice_number": "4521", "purchased_on": "2026-03-10",
            "category_id": fuel,
            "items": [{ "product_id": api.diesel, "quantity": 2_000_000, "cost": 1_200_000 }],
            "paid_from": { "account_id": cash["id"], "settled_on": "2026-03-10" }
        }),
    )
    .await;

    let payloads: Vec<Value> = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'ActionPerformed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let records: Vec<shared_kernel::events::ActionPerformed> = payloads
        .into_iter()
        .map(|payload| serde_json::from_value(payload).unwrap())
        .collect();
    let typed = [
        "Banco do Brasil",
        "001",
        "1234",
        "98765-0",
        "Banco Cooperativo",
        "748",
        "0101",
        "12345-6",
        "Conta do Sicredi",
        "0202",
        "55555-5",
        "Caixa da sede",
        "Caixa pequeno",
        "Fretes de insumo",
        "Fretes e pedágios",
        "Conta de luz do sítio",
        "Reforço do caixa pequeno",
        "Energia de março",
        "Energia de abril",
        "Aluguel do silo",
        "Contrato do Produtor A",
        "Contrato aditado",
        "Entrega na balsa",
        "Digitado duas vezes",
    ];

    let before_anonymizing: Vec<String> = records.iter().flat_map(leaves_of).collect();
    for text in typed {
        assert!(
            before_anonymizing.iter().any(|leaf| leaf == text),
            "{text:?} never reached an audit record"
        );
    }
    for record in &records {
        let left = anonymized(record);
        for text in typed {
            assert!(
                !left.iter().any(|leaf| leaf == text),
                "{text:?} survives the anonymization of {}",
                record.action
            );
        }
        for name in [
            "João da Silva",
            "Cerealista Boa Safra",
            "Posto Estrada",
            "Transportes Rápidos",
        ] {
            assert!(
                !leaves_of(record).iter().any(|leaf| leaf.contains(name)),
                "{} copies the partner name {name:?}",
                record.action
            );
        }
        let mut partners = BTreeSet::new();
        for state in [&record.before, &record.after].into_iter().flatten() {
            partner_ids(state, &mut partners);
        }
        let named: BTreeSet<Uuid> = record.subject_ids.iter().copied().collect();
        assert!(
            partners.is_subset(&named),
            "{} holds a partner id that is not one of its subjects",
            record.action
        );
        if record.action.starts_with("finance.settlement.") {
            assert_eq!(record.subject_ids, [api.supplier], "{}", record.action);
        }
        if record.action.starts_with("finance.account.")
            || record.action.starts_with("finance.category.")
            || record.action.starts_with("finance.transaction.")
        {
            assert!(record.subject_ids.is_empty(), "{}", record.action);
        }
    }
    let invoice = records
        .iter()
        .find(|record| record.action == "finance.input_purchase.register")
        .unwrap();
    assert!(anonymized(invoice).iter().any(|leaf| leaf == "4521"));
    assert!(invoice.personal_fields.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_brokered_purchase_contract_earns_the_commission_and_shows_it_by_permission(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let broker = Uuid::now_v7();
    api.partners.set(api.company_id, broker, "Valdemar");
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let contract = api
        .created(
            "/contracts",
            json!({
                "kind": "purchase", "partner_id": api.producer, "product_id": api.soybean,
                "harvest_id": api.harvest, "quantity": 1_000 * SACK, "pricing": "fixed",
                "price_per_sack": 6_000, "payment_modality": "on_delivery",
                "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
                "brokerage": {
                    "broker_id": broker, "rate": { "kind": "per_sack", "value": 10 },
                    "due_on": "2026-06-30"
                }
            }),
        )
        .await;
    let contract_uri = format!("/contracts/{}", id(&contract));
    let purchase = api
        .created(
            "/purchases",
            json!({
                "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
                "quantity": 500 * SACK, "purchased_on": "2026-03-10", "withholding_tax_ids": [],
                "contract": { "contract_id": contract["id"] }
            }),
        )
        .await;
    let purchase_uri = format!("/purchases/{}", id(&purchase));

    let (_, without) = api
        .call(Some(&["purchase:read"]), Method::GET, &purchase_uri, None)
        .await;
    let (_, with) = api
        .call(
            Some(&["purchase:read", "commission:read"]),
            Method::GET,
            &purchase_uri,
            None,
        )
        .await;
    let (_, terms) = api
        .call(Some(&["contract:read"]), Method::GET, &contract_uri, None)
        .await;
    let owed = api.ok(Method::GET, &contract_uri, None).await;
    let (status, listed) = api
        .call(
            Some(&["commission:read"]),
            Method::GET,
            "/commissions",
            None,
        )
        .await;

    assert_eq!(contract["brokerage"]["broker_name"], "Valdemar");
    assert_eq!(
        contract["brokerage"]["rate"],
        json!({ "kind": "per_sack", "value": 10 })
    );
    assert_eq!(contract["commission_per_sack"], 10);
    assert_eq!(purchase["commission"]["value"], 5_000);
    assert_eq!(purchase["commission"]["status"], "earned");
    assert!(without["data"]["commission"].is_null());
    assert_eq!(with["data"]["commission"]["value"], 5_000);
    assert_eq!(terms["data"]["brokerage"]["broker_id"], broker.to_string());
    assert_eq!(terms["data"]["brokerage"]["due_on"], "2026-06-30");
    for field in [
        "commissions_total",
        "title_id",
        "title_status",
        "title_amount",
        "title_has_settlements",
    ] {
        assert!(terms["data"]["brokerage"][field].is_null(), "{field}");
    }
    assert_eq!(owed["data"]["brokerage"]["commissions_total"], 5_000);
    assert_eq!(owed["data"]["brokerage"]["title_amount"], 5_000);
    assert_eq!(owed["data"]["brokerage"]["title_status"], "open");
    assert_eq!(owed["data"]["brokerage"]["title_has_settlements"], false);
    assert_eq!(status, StatusCode::OK);
    let commission = &listed["data"][0];
    assert_eq!(commission["contract_id"], contract["id"]);
    assert_eq!(commission["contract_number"], contract["number"]);
    assert_eq!(commission["contract_kind"], "purchase");
    assert_eq!(commission["contract_partner_name"], "João da Silva");
    assert_eq!(commission["contract_partner_id"], contract["partner_id"]);
    assert_eq!(commission["product_name"], "Soja");
    assert_eq!(commission["harvest_name"], "Soja 2025/26");
    assert_eq!(commission["broker_name"], "Valdemar");
    assert_eq!(commission["origin"], "purchase");
    assert_eq!(commission["origin_id"], purchase["id"]);
    assert_eq!(commission["earned_on"], "2026-03-10");
    assert_eq!(commission["value"], 5_000);
    assert_eq!(commission["status"], "earned");
    assert_eq!(commission["due_on"], "2026-06-30");
    assert_eq!(
        commission["title_id"],
        owed["data"]["brokerage"]["title_id"]
    );
    assert_eq!(commission["title_status"], "open");
    assert_eq!(
        listed["meta"]["totals"],
        json!({
            "earned": 5_000, "without_due_date": 0, "open": 5_000, "settled": 0,
            "settled_by_encontro": 0
        })
    );
    let one = api
        .ok(
            Method::GET,
            &format!("/commissions/{}", id(commission)),
            None,
        )
        .await;
    assert_eq!(one["data"]["value"], 5_000);

    api.partners.remove(api.company_id, api.producer);
    let bought = api.ok(Method::GET, &purchase_uri, None).await;
    let earned = api.ok(Method::GET, "/commissions", None).await;
    for record in [&bought["data"], &earned["data"][0]] {
        assert_eq!(record["contract_id"], contract["id"]);
        assert!(record["contract_partner_id"].is_null(), "{record}");
        assert!(record["contract_partner_name"].is_null(), "{record}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_contract_patch_changes_its_broker_rate_and_date_and_null_removes_him(pool: PgPool) {
    let api = api(&pool).await;
    let broker = Uuid::now_v7();
    api.partners.set(api.company_id, broker, "Valdemar");
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let contract = api
        .created(
            "/contracts",
            json!({
                "kind": "purchase", "partner_id": api.producer, "product_id": api.soybean,
                "harvest_id": api.harvest, "quantity": 1_000 * SACK, "pricing": "fixed",
                "price_per_sack": 6_000, "payment_modality": "on_delivery",
                "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
                "brokerage": { "broker_id": broker, "rate": { "kind": "per_sack", "value": 10 } }
            }),
        )
        .await;
    let uri = format!("/contracts/{}", id(&contract));
    api.created(
        "/purchases",
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 500 * SACK, "purchased_on": "2026-03-10", "withholding_tax_ids": [],
            "contract": { "contract_id": contract["id"] }
        }),
    )
    .await;

    let waiting = api.ok(Method::GET, "/commissions", None).await;
    let percentage = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "brokerage": { "rate": { "kind": "percentage", "value": "0.5" }, "due_on": "2026-07-31" } })),
        )
        .await;
    let revalued = api.ok(Method::GET, "/commissions", None).await;
    let (bad_status, bad_code) = api
        .error(
            Method::PATCH,
            &uri,
            Some(json!({ "brokerage": { "rate": { "kind": "percentage", "value": "100.5" } } })),
        )
        .await;
    let (unknown_status, _) = api
        .error(
            Method::PATCH,
            &uri,
            Some(json!({ "brokerage": { "commission": 10 } })),
        )
        .await;
    let removed = api
        .ok(Method::PATCH, &uri, Some(json!({ "brokerage": null })))
        .await;
    let after = api.ok(Method::GET, "/commissions", None).await;

    assert!(waiting["data"][0]["due_on"].is_null());
    assert!(waiting["data"][0]["title_id"].is_null());
    assert_eq!(
        waiting["meta"]["totals"],
        json!({ "earned": 5_000, "without_due_date": 5_000, "open": 0, "settled": 0, "settled_by_encontro": 0 })
    );
    assert_eq!(
        percentage["data"]["brokerage"]["rate"],
        json!({ "kind": "percentage", "value": "0.50" })
    );
    assert_eq!(percentage["data"]["brokerage"]["title_amount"], 15_000);
    assert_eq!(percentage["data"]["commission_per_sack"], 30);
    assert_eq!(revalued["data"][0]["value"], 15_000);
    assert_eq!(revalued["data"][0]["due_on"], "2026-07-31");
    assert_eq!(
        (bad_status, bad_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    assert_eq!(unknown_status, StatusCode::BAD_REQUEST);
    assert!(removed["data"]["brokerage"].is_null());
    assert!(removed["data"]["commission_per_sack"].is_null());
    assert_eq!(after["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_paid_per_sack_broker_who_is_replaced_passes_on_what_he_does_not_keep(pool: PgPool) {
    let api = api(&pool).await;
    let (broker, other) = (Uuid::now_v7(), Uuid::now_v7());
    api.partners.set(api.company_id, broker, "João");
    api.partners.set(api.company_id, other, "Ana");
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let contract = api
        .created(
            "/contracts",
            json!({
                "kind": "purchase", "partner_id": api.producer, "product_id": api.soybean,
                "harvest_id": api.harvest, "quantity": 1_000 * SACK, "pricing": "fixed",
                "price_per_sack": 6_000, "payment_modality": "on_delivery",
                "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
                "brokerage": {
                    "broker_id": broker, "rate": { "kind": "per_sack", "value": 10 },
                    "due_on": "2026-06-30"
                }
            }),
        )
        .await;
    let uri = format!("/contracts/{}", id(&contract));
    api.created(
        "/purchases",
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 500 * SACK, "purchased_on": "2026-03-10", "withholding_tax_ids": [],
            "contract": { "contract_id": contract["id"] }
        }),
    )
    .await;
    let owed = api.ok(Method::GET, &uri, None).await;
    let bill = owed["data"]["brokerage"]["title_id"].as_str().unwrap();
    let title = api.ok(Method::GET, &format!("/titles/{bill}"), None).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    api.created(
        "/settlements",
        json!({
            "title_id": bill, "version": title["data"]["version"], "installment_number": 1,
            "account_id": cash["id"], "amount": 2_000, "settled_on": "2026-03-12"
        }),
    )
    .await;
    let replaced = |passes: i64| {
        json!({
            "brokerage": { "broker_id": other, "applies_to": "new_loads" },
            "brokerage_leftover": {
                "keeps": 2_000, "passes": passes, "reason": "O outro terminou o contrato"
            }
        })
    };

    let (status, body) = api.owner(Method::PATCH, &uri, Some(replaced(3_001))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["error"],
        json!({
            "code": "invalid", "field": "passes",
            "message": "Só dá para passar ao novo corretor o que o atual deixa de receber."
        })
    );
    let after = api.ok(Method::PATCH, &uri, Some(replaced(3_000))).await;

    assert_eq!(after["data"]["brokerage"]["broker_id"], other.to_string());
    assert_eq!(
        after["data"]["brokerage"]["rate"],
        json!({ "kind": "per_sack", "value": 10 })
    );
    assert_eq!(after["data"]["brokerage"]["title_amount"], 3_000);
    let old = api.ok(Method::GET, &format!("/titles/{bill}"), None).await;
    assert_eq!(old["data"]["amount"], 2_000);
    assert_eq!(old["data"]["status"], "settled");
}

#[sqlx::test(migrations = false)]
async fn the_brokers_debits_are_empty_while_off_and_only_for_who_reads_them(pool: PgPool) {
    let api = api(&pool).await;
    let one = format!("/broker-debits/{}", Uuid::now_v7());

    let empty = api.ok(Method::GET, "/broker-debits", None).await;
    assert_eq!(empty["data"], json!([]));
    assert_eq!(empty["meta"]["total"], 0);
    let (status, code) = api.error(Method::GET, &one, None).await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::NOT_FOUND, "not_found")
    );
    let unknown = "/broker-debits?status=paid";
    let (status, code) = api.error(Method::GET, unknown, None).await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    for uri in ["/broker-debits", one.as_str()] {
        for lacking in [["commission:read"], ["title:read"]] {
            let (status, _) = api.call(Some(&lacking), Method::GET, uri, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri} {lacking:?}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn no_debit_is_confirmed_or_declined_while_off(pool: PgPool) {
    let api = api(&pool).await;
    let id = Uuid::now_v7();
    for (act, body) in [
        ("confirm", json!({ "version": 1, "due_on": "2099-01-10" })),
        (
            "decline",
            json!({ "version": 1, "reason": "Combinado com o corretor." }),
        ),
    ] {
        let uri = format!("/broker-debits/{id}/{act}");
        let mut unknown = body.clone();
        unknown["amount"] = json!(1);
        for (body, expected) in [
            (body.clone(), (StatusCode::NOT_FOUND, "not_found")),
            (unknown, (StatusCode::BAD_REQUEST, "bad_request")),
        ] {
            let (status, code) = api.error(Method::POST, &uri, Some(body)).await;
            assert_eq!((status, code.as_str()), expected, "{act}");
        }
        let reads = ["commission:read", "title:read"];
        let (status, _) = api.call(Some(&reads), Method::POST, &uri, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{act}");
    }
}

#[sqlx::test(migrations = false)]
async fn commissions_are_only_read_and_their_errors_are_the_kernels(pool: PgPool) {
    let api = api(&pool).await;
    let unknown = format!("/commissions/{}", Uuid::now_v7());
    let mut writes = Vec::new();
    for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
        for uri in ["/commissions", unknown.as_str()] {
            let (status, _) = api
                .owner(method.clone(), uri, Some(json!({ "value": 1 })))
                .await;
            writes.push((method.to_string(), uri.to_string(), status));
        }
    }

    let (missing, missing_code) = api.error(Method::GET, &unknown, None).await;
    let (malformed, malformed_code) = api
        .error(Method::GET, "/commissions/not-a-uuid", None)
        .await;
    let (page, page_code) = api
        .error(Method::GET, "/commissions?per_page=101", None)
        .await;
    let (status, status_code) = api
        .error(Method::GET, "/commissions?status=paid", None)
        .await;
    let (period, period_code) = api
        .error(
            Method::GET,
            "/commissions?from=2026-04-01&to=2026-03-01",
            None,
        )
        .await;
    let (denied, _) = api
        .call(Some(&["contract:read"]), Method::GET, "/commissions", None)
        .await;
    let empty = api.ok(Method::GET, "/commissions", None).await;

    for (method, uri, status) in writes {
        assert_eq!(
            status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} {uri} must not exist"
        );
    }
    assert_eq!(
        (missing, missing_code.as_str()),
        (StatusCode::NOT_FOUND, "not_found")
    );
    assert_eq!(
        (malformed, malformed_code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    assert_eq!(
        (page, page_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    assert_eq!(
        (status, status_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    assert_eq!(
        (period, period_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    assert_eq!(denied, StatusCode::FORBIDDEN);
    assert_eq!(empty["data"], json!([]));
    assert_eq!(
        empty["meta"]["totals"],
        json!({ "earned": 0, "without_due_date": 0, "open": 0, "settled": 0, "settled_by_encontro": 0 })
    );
}

#[sqlx::test(migrations = false)]
async fn a_sale_contract_never_copies_the_product_standard_and_takes_its_own_items(pool: PgPool) {
    let api = api(&pool).await;
    let standard_uri = format!("/quality-standards/{}", api.soybean);
    let standard = api
        .ok(
            Method::PATCH,
            &standard_uri,
            Some(json!({ "items": [
                { "name": "Umidade", "limit": { "kind": "maximum", "value": 14.00, "unit": "percent" } },
                { "name": "Matérias estranhas e impurezas", "limit": { "kind": "maximum", "value": "0.00", "unit": "percent" } },
                { "name": "Ardidos e avariados (total)", "limit": { "kind": "maximum", "value": "8.00", "unit": "percent" } },
                { "name": "Insetos vivos", "limit": { "kind": "yes_no", "allowed": false } },
                { "name": "Tipo de produto", "limit": { "kind": "text", "text": "Declarado Intacta" } }
            ] })),
        )
        .await;
    let fixed =
        json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" });

    let contract = api.contract("sale", 100, fixed.clone()).await;
    let changed = api
        .ok(
            Method::PATCH,
            &format!("/contracts/{}", id(&contract)),
            Some(json!({ "quality_items": [
                { "name": "Umidade", "limit": { "kind": "maximum", "value": "13", "unit": "percent", "allowed": null, "text": null } }
            ] })),
        )
        .await;
    let read = api.ok(Method::GET, &standard_uri, None).await;
    let listed = api.ok(Method::GET, "/quality-standards", None).await;
    let purchase = api.contract("purchase", 100, fixed).await;

    assert_eq!(standard["data"]["product_name"], "Soja");
    assert_eq!(
        standard["data"]["items"][0],
        json!({ "position": 1, "name": "Umidade", "limit": { "kind": "maximum", "value": "14", "unit": "percent", "allowed": null, "text": null } })
    );
    assert_eq!(
        standard["data"]["items"][3]["limit"],
        json!({ "kind": "yes_no", "value": null, "unit": null, "allowed": false, "text": null })
    );
    assert_eq!(
        contract["quality_items"],
        json!([]),
        "a new sale contract has only the items typed for it"
    );
    assert_eq!(
        changed["data"]["quality_items"],
        json!([{ "position": 1, "name": "Umidade", "limit": { "kind": "maximum", "value": "13", "unit": "percent", "allowed": null, "text": null } }])
    );
    assert_eq!(read["data"]["items"], standard["data"]["items"]);
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["product_id"], json!(api.soybean));
    assert_eq!(purchase["quality_items"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn quality_items_are_refused_where_the_rules_say(pool: PgPool) {
    let api = api(&pool).await;
    let standard_uri = format!("/quality-standards/{}", api.soybean);
    let item = |value: Value| json!({ "items": [{ "name": "Umidade", "limit": { "kind": "maximum", "value": value, "unit": "percent" } }] });
    let fixed =
        json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" });
    let mut purchase_body = json!({
        "kind": "purchase",
        "partner_id": api.producer,
        "product_id": api.soybean,
        "harvest_id": api.harvest,
        "quantity": 100 * SACK,
        "delivery_from": "2026-01-01",
        "delivery_until": "2026-06-30",
        "quality_items": [],
    });
    for (key, value) in fixed.as_object().unwrap() {
        purchase_body[key] = value.clone();
    }
    let closed = api.contract("sale", 100, fixed).await;
    api.ok(
        Method::POST,
        &format!("/contracts/{}/close", id(&closed)),
        None,
    )
    .await;

    let (status, body) = api
        .owner(Method::PATCH, &standard_uri, Some(item(json!("100.5"))))
        .await;
    let (duplicate, duplicate_body) = api
        .owner(
            Method::PATCH,
            &standard_uri,
            Some(json!({ "items": [
                { "name": "Umidade", "limit": { "kind": "maximum", "value": 14, "unit": "percent" } },
                { "name": "UMIDADE", "limit": { "kind": "yes_no", "allowed": false } }
            ] })),
        )
        .await;
    let (purchase, purchase_error) = api
        .owner(Method::POST, "/contracts", Some(purchase_body))
        .await;
    let not_grain = api
        .error(
            Method::PATCH,
            &format!("/quality-standards/{}", api.diesel),
            Some(item(json!(14))),
        )
        .await;
    let missing = api
        .error(
            Method::GET,
            &format!("/quality-standards/{}", api.soybean),
            None,
        )
        .await;
    let closed_change = api
        .error(
            Method::PATCH,
            &format!("/contracts/{}", id(&closed)),
            Some(json!({ "quality_items": [] })),
        )
        .await;
    let unknown_field = api
        .error(
            Method::PATCH,
            &standard_uri,
            Some(json!({ "items": [{ "name": "Umidade", "limit": { "kind": "maximum", "value": 14, "unit": "percent", "minimum": 1 } }] })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "invalid");
    assert_eq!(body["error"]["field"], "items");
    assert_eq!(duplicate, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        duplicate_body["error"]["message"],
        "Este item já está no padrão."
    );
    assert_eq!(purchase, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(purchase_error["error"]["field"], "quality_items");
    assert_eq!(
        purchase_error["error"]["message"],
        "Só contratos de venda têm padrão de classificação."
    );
    assert_eq!(
        not_grain,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "product_not_grain".to_string()
        )
    );
    assert_eq!(missing, (StatusCode::NOT_FOUND, "not_found".to_string()));
    assert_eq!(
        closed_change,
        (StatusCode::OK, String::new()),
        "the same empty list on a closed contract changes nothing"
    );
    assert_eq!(
        unknown_field,
        (StatusCode::BAD_REQUEST, "bad_request".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn a_closed_sale_contract_refuses_new_quality_items(pool: PgPool) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "sale",
            100,
            json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" }),
        )
        .await;
    api.ok(
        Method::POST,
        &format!("/contracts/{}/close", id(&contract)),
        None,
    )
    .await;

    let refused = api
        .error(
            Method::PATCH,
            &format!("/contracts/{}", id(&contract)),
            Some(json!({ "quality_items": [{ "name": "Umidade", "limit": { "kind": "maximum", "value": 13, "unit": "percent" } }] })),
        )
        .await;

    assert_eq!(
        refused,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "contract_closed".to_string()
        )
    );
}

#[sqlx::test(migrations = false)]
async fn the_standards_need_their_permissions_and_belong_to_the_company(pool: PgPool) {
    let api = api(&pool).await;
    let uri = format!("/quality-standards/{}", api.soybean);
    let body = json!({ "items": [{ "name": "Umidade", "limit": { "kind": "maximum", "value": 14, "unit": "percent" } }] });
    api.ok(Method::PATCH, &uri, Some(body.clone())).await;

    let (read_denied, _) = api
        .call(
            Some(&["contract:read"]),
            Method::GET,
            "/quality-standards",
            None,
        )
        .await;
    let (update_denied, _) = api
        .call(
            Some(&["quality_standard:read", "contract:update"]),
            Method::PATCH,
            &uri,
            Some(body.clone()),
        )
        .await;
    let (granted, _) = api
        .call(
            Some(&["quality_standard:update"]),
            Method::PATCH,
            &uri,
            Some(body),
        )
        .await;
    let other = api.another_company();
    let foreign = other.ok(Method::GET, "/quality-standards", None).await;
    let (foreign_get, _) = other.owner(Method::GET, &uri, None).await;

    assert_eq!(read_denied, StatusCode::FORBIDDEN);
    assert_eq!(update_denied, StatusCode::FORBIDDEN);
    assert_eq!(granted, StatusCode::OK);
    assert_eq!(foreign["data"], json!([]));
    assert_eq!(foreign_get, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn a_contracts_items_follow_the_contract_permissions_not_the_standards(pool: PgPool) {
    let api = api(&pool).await;
    let umidade = |value: i64| json!([{ "name": "Umidade", "limit": { "kind": "maximum", "value": value, "unit": "percent" } }]);
    let body = json!({
        "kind": "sale",
        "partner_id": api.buyer,
        "product_id": api.soybean,
        "harvest_id": api.harvest,
        "quantity": 100 * SACK,
        "delivery_from": "2026-01-01",
        "delivery_until": "2026-06-30",
        "pricing": "fixed",
        "price_per_sack": 6_500,
        "payment_modality": "on_delivery",
        "quality_items": umidade(13),
    });

    let (standard_register, _) = api
        .call(
            Some(&["quality_standard:update", "quality_standard:read"]),
            Method::POST,
            "/contracts",
            Some(body.clone()),
        )
        .await;
    let (registered, created) = api
        .call(
            Some(&["contract:create"]),
            Method::POST,
            "/contracts",
            Some(body),
        )
        .await;
    let uri = format!("/contracts/{}", id(&created["data"]));
    let (standard_update, _) = api
        .call(
            Some(&["quality_standard:update", "contract:read"]),
            Method::PATCH,
            &uri,
            Some(json!({ "quality_items": umidade(12) })),
        )
        .await;
    let (updated, changed) = api
        .call(
            Some(&["contract:update"]),
            Method::PATCH,
            &uri,
            Some(json!({ "quality_items": umidade(12) })),
        )
        .await;
    let (read, read_body) = api
        .call(Some(&["contract:read"]), Method::GET, &uri, None)
        .await;
    let (listed, list_body) = api
        .call(Some(&["contract:read"]), Method::GET, "/contracts", None)
        .await;
    let (standard_read, _) = api
        .call(Some(&["quality_standard:read"]), Method::GET, &uri, None)
        .await;
    let (standards_listing, _) = api
        .call(
            Some(&["contract:read", "contract:update"]),
            Method::GET,
            "/quality-standards",
            None,
        )
        .await;

    assert_eq!(standard_register, StatusCode::FORBIDDEN);
    assert_eq!(registered, StatusCode::CREATED);
    assert_eq!(created["data"]["quality_items"][0]["limit"]["value"], "13");
    assert_eq!(standard_update, StatusCode::FORBIDDEN);
    assert_eq!(updated, StatusCode::OK);
    assert_eq!(changed["data"]["quality_items"][0]["limit"]["value"], "12");
    assert_eq!(read, StatusCode::OK);
    assert_eq!(
        read_body["data"]["quality_items"][0]["limit"]["value"],
        "12"
    );
    assert_eq!(listed, StatusCode::OK);
    assert_eq!(
        list_body["data"][0]["quality_items"][0]["limit"]["value"],
        "12"
    );
    assert_eq!(standard_read, StatusCode::FORBIDDEN);
    assert_eq!(standards_listing, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn employee_payments_create_their_payables_list_summarize_and_cancel(pool: PgPool) {
    let api = api(&pool).await;
    let jose = Uuid::now_v7();
    let antonio = Uuid::now_v7();
    for (id, name) in [(jose, "José"), (antonio, "Antônio")] {
        api.partners.set(api.company_id, id, name);
        api.partners.set_types(
            api.company_id,
            id,
            &[shared_kernel::value_objects::PartnerType::Employee],
        );
    }
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let salaries = api.category("Salários").await;

    let salary = api
        .created(
            "/employee-payments",
            json!({
                "employee_id": jose, "kind": "salary", "reference_month": "2026-09", "amount": 250_000,
                "category_id": salaries, "notes": "Pago no PIX", "due_on": "2026-10-05"
            }),
        )
        .await;
    assert_eq!(salary["employee_name"], "José");
    assert_eq!(salary["category_name"], "Salários");
    assert_eq!(salary["reference_month"], "2026-09");
    assert_eq!(salary["days"], Value::Null);
    assert_eq!(salary["title_description"], "Salário 09/2026");
    assert_eq!(salary["title_status"], "open");
    assert_eq!(salary["open_amount"], 250_000);
    assert_eq!(salary["title_next_due_on"], "2026-10-05");

    let daily = api
        .created(
            "/employee-payments",
            json!({
                "employee_id": antonio, "kind": "daily_wage", "reference_month": "2026-09", "amount": 45_000,
                "days": 4.5, "category_id": salaries,
                "paid_from": { "account_id": cash["id"], "settled_on": "2026-09-12" }
            }),
        )
        .await;
    assert_eq!(daily["days"], 4.5);
    assert_eq!(daily["title_description"], "Diárias 09/2026 (4,5 dias)");
    assert_eq!(daily["title_status"], "settled");
    assert_eq!(daily["open_amount"], 0);
    let account = api
        .ok(Method::GET, &format!("/accounts/{}", id(&cash)), None)
        .await;
    assert_eq!(account["data"]["balance"], -45_000);

    for (body, field) in [
        (json!({ "kind": "daily_wage", "days": 4.3 }), "days"),
        (json!({ "kind": "salary", "days": 2 }), "days"),
        (json!({ "kind": "salary", "amount": 0 }), "amount"),
        (
            json!({ "kind": "salary", "paid_from": null, "due_on": null }),
            "due_on",
        ),
    ] {
        let mut request = json!({
            "employee_id": jose, "reference_month": "2026-09", "amount": 100,
            "category_id": salaries, "due_on": "2026-10-05"
        });
        for (key, value) in body.as_object().unwrap() {
            request[key] = value.clone();
        }
        let (status, response) = api
            .owner(Method::POST, "/employee-payments", Some(request))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
        assert_eq!(response["error"]["field"], field, "{response}");
    }
    assert_eq!(
        api.error(
            Method::POST,
            "/employee-payments",
            Some(json!({
                "employee_id": api.supplier, "kind": "salary", "reference_month": "2026-09",
                "amount": 100, "category_id": salaries, "due_on": "2026-10-05"
            }))
        )
        .await,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "partner_not_employee".to_string()
        )
    );

    let payable = salary["title_id"].as_str().unwrap().to_string();
    assert_eq!(
        api.error(
            Method::PATCH,
            &format!("/titles/{payable}"),
            Some(json!({ "installments": [{ "due_on": "2026-10-05", "amount": 1 }] }))
        )
        .await,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "title_total_fixed".to_string()
        )
    );
    let moved = api
        .ok(
            Method::PATCH,
            &format!("/titles/{payable}"),
            Some(json!({ "installments": [{ "due_on": "2026-10-10", "amount": 250_000 }] })),
        )
        .await;
    assert_eq!(moved["data"]["installments"][0]["due_on"], "2026-10-10");
    let (status, _) = api
        .call(
            Some(&["title:read"]),
            Method::GET,
            &format!("/titles/{payable}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api
        .call(
            Some(&["title:read"]),
            Method::GET,
            "/employee-payments",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let listed = api
        .ok(
            Method::GET,
            "/employee-payments?from_month=2026-09&to_month=2026-09",
            None,
        )
        .await;
    assert_eq!(listed["data"].as_array().unwrap().len(), 2);
    assert_eq!(listed["meta"]["total"], 2);
    assert_eq!(listed["meta"]["totals"]["amount"], 295_000);
    assert_eq!(listed["meta"]["totals"]["waiting_advances"], 0);
    assert_eq!(listed["data"][0]["advances_from_other_months"], json!([]));
    let split = format!(
        "/employee-payments/advance-split?employee_id={}&reference_month=2026-09&amount=380000",
        api.supplier
    );
    assert_eq!(
        api.ok(Method::GET, &split, None).await,
        json!({ "data": null })
    );
    assert!(listed["data"][0].get("advance_carry").is_none());
    assert_eq!(
        api.ok(
            Method::GET,
            &format!("/employee-payments/month-salary?employee_id={jose}&reference_month=2026-09"),
            None,
        )
        .await,
        json!({ "data": {
            "will_launch": false, "has_advances": false, "left_amount": null, "advances_amount": 0
        } })
    );
    let summary = api
        .ok(
            Method::GET,
            "/employee-payments/summary?from_month=2026-09&to_month=2026-10",
            None,
        )
        .await;
    assert_eq!(
        summary["data"],
        json!([
            {
                "employee_id": antonio, "employee_name": "Antônio", "month": "2026-09",
                "total": 45_000, "by_kind": { "daily_wage": 45_000 }, "days": 4.5
            },
            {
                "employee_id": jose, "employee_name": "José", "month": "2026-09",
                "total": 250_000, "by_kind": { "salary": 250_000 }, "days": 0.0
            }
        ])
    );

    assert_eq!(
        api.error(
            Method::POST,
            &format!("/employee-payments/{}/cancel", id(&daily)),
            None
        )
        .await,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "title_has_settlements".to_string()
        )
    );
    let canceled = api
        .ok(
            Method::POST,
            &format!("/employee-payments/{}/cancel", id(&salary)),
            None,
        )
        .await;
    assert_eq!(canceled["data"]["status"], "canceled");
    assert_eq!(canceled["data"]["title_id"], Value::Null);
    let (status, _) = api
        .owner(Method::GET, &format!("/titles/{payable}"), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let fetched = api
        .ok(
            Method::GET,
            &format!("/employee-payments/{}", id(&salary)),
            None,
        )
        .await;
    assert_eq!(fetched["data"]["status"], "canceled");
    assert_eq!(fetched["data"]["title_status"], Value::Null);
    let listed = api.ok(Method::GET, "/employee-payments", None).await;
    assert_eq!(listed["meta"]["totals"]["amount"], 45_000);
}

#[sqlx::test(migrations = false)]
async fn a_salary_typed_on_a_month_that_changed_since_it_was_seen_answers_409(pool: PgPool) {
    let mut api = api(&pool).await;
    api.router = with_month_key(
        api.router.clone(),
        NotChargedPreviewKey::new(&[7u8; 32]).unwrap(),
    );
    let jose = Uuid::now_v7();
    api.partners.set(api.company_id, jose, "José");
    api.partners.set_types(
        api.company_id,
        jose,
        &[shared_kernel::value_objects::PartnerType::Employee],
    );
    let salaries = api.category("Salários").await;
    let month =
        format!("/employee-payments/month-salary?employee_id={jose}&reference_month=2026-09");
    let payment = |kind: &str, seen: &Value| {
        json!({
            "employee_id": jose, "kind": kind, "reference_month": "2026-09", "amount": 50_000,
            "category_id": salaries, "due_on": "2026-10-05", "month_seen": seen
        })
    };
    let seen = api.ok(Method::GET, &month, None).await["data"]["month_seen"].clone();
    api.created("/employee-payments", payment("advance", &Value::Null))
        .await;

    assert_eq!(
        api.error(
            Method::POST,
            "/employee-payments",
            Some(payment("salary", &seen))
        )
        .await,
        (StatusCode::CONFLICT, "salary_month_changed".to_string())
    );
    let seen = api.ok(Method::GET, &month, None).await["data"]["month_seen"].clone();
    api.created("/employee-payments", payment("salary", &seen))
        .await;
}

#[sqlx::test(migrations = false)]
async fn a_daily_wage_with_days_too_large_is_invalid_on_days(pool: PgPool) {
    let api = api(&pool).await;
    let antonio = Uuid::now_v7();
    api.partners.set(api.company_id, antonio, "Antônio");
    api.partners.set_types(
        api.company_id,
        antonio,
        &[shared_kernel::value_objects::PartnerType::Employee],
    );
    let salaries = api.category("Salários").await;

    for days in [json!(32), json!(5e28)] {
        let (status, response) = api
            .owner(
                Method::POST,
                "/employee-payments",
                Some(json!({
                    "employee_id": antonio, "kind": "daily_wage", "reference_month": "2026-09",
                    "amount": 45_000, "days": days, "category_id": salaries, "due_on": "2026-10-05"
                })),
            )
            .await;

        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{days}: {response}"
        );
        assert_eq!(response["error"]["field"], "days", "{days}: {response}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_harvest_position_needs_a_harvest_of_the_company_and_the_report_permission(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let path = format!(
        "/finance/reports/harvest-position?harvest_id={}",
        api.harvest
    );

    let position = api.ok(Method::GET, &path, None).await;
    assert_eq!(position["data"]["harvest_id"], json!(api.harvest));
    assert_eq!(position["data"]["closing"], Value::Null);
    assert_eq!(position["data"]["products"], json!([]));
    assert_eq!(
        position["data"]["totals"],
        json!({ "bought": 0, "sold": 0, "owing_total": 0, "silo_total": 0 })
    );
    let (status, report_only) = api
        .call(Some(&["finance_report:read"]), Method::GET, &path, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report_only["data"]["totals"]["silo_total"], Value::Null);
    let (status, _) = api
        .call(
            Some(&["purchase:read", "sale:read", "contract:read"]),
            Method::GET,
            &path,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, response) = api
        .owner(Method::GET, "/finance/reports/harvest-position", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
    assert_eq!(response["error"]["field"], "harvest_id");
    let (status, _) = api
        .owner(
            Method::GET,
            &format!(
                "/finance/reports/harvest-position?harvest_id={}",
                Uuid::now_v7()
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn the_owner_sets_the_shareholders_and_the_payment_terms(pool: PgPool) {
    let api = api(&pool).await;

    let set = api
        .ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({
                "shareholder_ids": [api.producer],
                "buyer_payment_business_days": 2,
                "producer_payment_business_days": 3
            })),
        )
        .await;
    let cleared = api
        .ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "buyer_payment_business_days": null })),
        )
        .await;
    let (missing, missing_code) = api
        .error(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_ids": [Uuid::now_v7()] })),
        )
        .await;
    let (above, above_code) = api
        .error(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "producer_payment_business_days": 366 })),
        )
        .await;
    let (member, _) = api
        .call(
            Some(&["finance_report:read"]),
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_ids": [] })),
        )
        .await;

    assert_eq!(
        set["data"]["shareholders"],
        json!([{ "partner_id": api.producer, "partner_name": "João da Silva" }])
    );
    assert_eq!(set["data"]["buyer_payment_business_days"], 2);
    assert_eq!(set["data"]["producer_payment_business_days"], 3);
    assert_eq!(cleared["data"]["buyer_payment_business_days"], Value::Null);
    assert_eq!(cleared["data"]["producer_payment_business_days"], 3);
    assert_eq!(
        cleared["data"]["shareholders"][0]["partner_id"],
        json!(api.producer)
    );
    assert_eq!(
        (missing, missing_code.as_str()),
        (StatusCode::NOT_FOUND, "not_found")
    );
    assert_eq!(
        (above, above_code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    assert_eq!(member, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn any_member_reads_the_default_due_dates_and_bills_without_a_contract_take_them(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let uri = "/finance/default-due?on=2026-03-10";
    let none = json!({ "sale": null, "purchase": null });
    assert_eq!(api.ok(Method::GET, uri, None).await["data"], none);
    api.ok(
        Method::PATCH,
        "/finance/settings",
        Some(json!({ "buyer_payment_business_days": 2, "producer_payment_business_days": 5 })),
    )
    .await;

    let (status, due) = api.call(Some(&[]), Method::GET, uri, None).await;
    assert_eq!(status, StatusCode::OK, "{due}");
    assert_eq!(
        due["data"],
        json!({
            "sale": { "business_days": 2, "due_on": "2026-03-12" },
            "purchase": { "business_days": 5, "due_on": "2026-03-17" },
        })
    );
    let stranger = api.another_company();
    assert_eq!(stranger.ok(Method::GET, uri, None).await["data"], none);
    for uri in ["/finance/default-due", "/finance/default-due?on=ontem"] {
        let (status, code) = api.error(Method::GET, uri, None).await;
        assert_eq!(
            (status, code.as_str()),
            (StatusCode::BAD_REQUEST, "bad_request")
        );
    }

    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 6_000 }),
    )
    .await;
    let purchase = |due_on: Value| {
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 100 * SACK, "purchased_on": "2026-03-10", "spot_price": {},
            "due_on": due_on,
        })
    };
    let due_of = async |record: &Value| {
        let title = api
            .ok(
                Method::GET,
                &format!("/titles/{}", record["title_id"].as_str().unwrap()),
                None,
            )
            .await;
        title["data"]["installments"][0]["due_on"].clone()
    };
    let by_the_term = api.created("/purchases", purchase(Value::Null)).await;
    let typed = api
        .created("/purchases", purchase(json!("2026-04-30")))
        .await;
    assert_eq!(due_of(&by_the_term).await, "2026-03-17");
    assert_eq!(due_of(&typed).await, "2026-04-30");
    let (status, refused) = api
        .owner(
            Method::POST,
            "/purchases",
            Some(purchase(json!("2026-03-09"))),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "due_on");

    let mut unpriced = purchase(Value::Null);
    unpriced.as_object_mut().unwrap().remove("spot_price");
    let waiting = api.created("/purchases", unpriced).await;
    let priced = api
        .ok(
            Method::PATCH,
            &format!("/purchases/{}", id(&waiting)),
            Some(json!({ "spot_price": {}, "due_on": "2026-05-04" })),
        )
        .await;
    assert_eq!(due_of(&priced["data"]).await, "2026-05-04");

    let sale = api.sale_of(&api.exit_to(Some(api.buyer), 100)).await;
    let sold = api
        .ok(
            Method::PATCH,
            &format!("/sales/{sale}"),
            Some(json!({ "price_per_sack": 6_500 })),
        )
        .await;
    let today = crate::enterprise::value_objects::calendar::today();
    let uri = format!("/finance/default-due?on={today}");
    let from_today = api.ok(Method::GET, &uri, None).await;
    assert_eq!(
        due_of(&sold["data"]).await,
        from_today["data"]["sale"]["due_on"]
    );
}

#[sqlx::test(migrations = false)]
async fn the_receiving_capacity_answers_its_figures_with_the_permission(pool: PgPool) {
    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        2_000 * SACK,
    );
    let (created, _) = api
        .owner(
            Method::POST,
            "/board-prices",
            Some(json!({
                "product_id": api.soybean,
                "effective_at": "2026-01-01T12:00:00Z",
                "price_per_sack": 12_000
            })),
        )
        .await;
    assert_eq!(created, StatusCode::CREATED);

    let figures = api
        .ok(Method::GET, "/finance/reports/receiving-capacity", None)
        .await;
    let (status, _) = api
        .call(
            Some(&["receiving_capacity:read"]),
            Method::GET,
            "/finance/reports/receiving-capacity",
            None,
        )
        .await;
    let (forbidden, _) = api
        .call(
            Some(&["finance_report:read"]),
            Method::GET,
            "/finance/reports/receiving-capacity",
            None,
        )
        .await;

    let data = &figures["data"];
    assert_eq!(data["cash"], 0);
    assert_eq!(data["third_party"][0]["quantity"], 2_000 * SACK);
    assert_eq!(data["third_party"][0]["value"], 24_000_000);
    assert_eq!(data["capacity"], -24_000_000);
    assert_eq!(data["no_cash"], true);
    assert_eq!(data["per_product"][0]["quantity"], -120_000_000);
    assert_eq!(data["missing_board_prices"], json!([]));
    assert_eq!(data["shareholders"], json!([]));
    assert_eq!(data["terms"], Value::Null);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn the_companys_own_negative_closes_discounted_from_the_house_and_in_the_sobra(pool: PgPool) {
    use crate::application::ports::ticket_directory::RefusedExit;

    let api = api(&pool).await;
    for (owner, quantity) in [(None, -6_000_000), (Some(api.producer), -1_000_000)] {
        api.stock.set(
            api.company_id,
            api.corn,
            owner,
            Some(api.corn_harvest),
            quantity,
        );
    }
    api.tickets.refuse(
        api.company_id,
        None,
        RefusedExit {
            id: Uuid::now_v7(),
            scale_code: "1201".to_string(),
            product_id: api.corn,
            quantity_grams: 15_000_000,
            customer_id: Some(api.buyer),
            second_weighing_at: "2026-04-22T10:00:00Z".parse().unwrap(),
            old_one_in_review: false,
        },
    );
    let position = api
        .ok(
            Method::GET,
            &format!(
                "/finance/reports/harvest-position?harvest_id={}",
                api.corn_harvest
            ),
            None,
        )
        .await;

    let closing = api
        .created(
            "/harvest-closings",
            json!({ "harvest_id": api.corn_harvest, "products": [
                { "product_id": api.corn, "beyond_stock": "technical_surplus", "beyond_stock_quantity": 21_000_000, "surplus_price_per_sack": 12_000 }
            ] }),
        )
        .await;

    let kept = &closing["products"][0];
    assert_eq!(kept["company_stock"], -6_000_000);
    assert_eq!(kept["surplus_quantity"], 21_000_000);
    for product in [&position["data"]["products"][0], kept] {
        assert_eq!(product["house_total"], -6_000_000);
        assert_eq!(product["third_party_total"], 0);
        assert_eq!(product["owing_total"], -1_000_000);
        assert_eq!(product["silo_total"], -7_000_000);
    }
    for totals in [&position["data"]["totals"], &closing["totals"]] {
        assert_eq!(totals["owing_total"], -1_000_000);
        assert_eq!(totals["silo_total"], -7_000_000);
    }
}

#[sqlx::test(migrations = false)]
async fn the_closing_preview_answers_the_companys_grain_outside_the_harvest(pool: PgPool) {
    let api = api(&pool).await;
    let path = format!("/harvest-closings/preview?harvest_id={}", api.harvest);
    for (owner, harvest_id, quantity) in [
        (Some(api.producer), Some(api.harvest), 48_000_000),
        (None, None, 6_000_000),
        (None, Some(api.old_harvest), 3_000_000),
    ] {
        api.stock
            .set(api.company_id, api.soybean, owner, harvest_id, quantity);
    }

    let shown = api.ok(Method::GET, &path, None).await;
    let (status, hidden) = api
        .call(Some(&["harvest_closing:create"]), Method::GET, &path, None)
        .await;

    assert_eq!(
        shown["data"]["products"][0]["outside_stock"],
        json!([
            { "harvest_id": null, "harvest_name": null, "quantity": 6_000_000, "earlier": true },
            { "harvest_id": api.old_harvest, "harvest_name": "Soja 2024/25", "quantity": 3_000_000, "earlier": true },
        ])
    );
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(
        hidden["data"]["products"][0].get("outside_stock"),
        Some(&Value::Null)
    );
}

#[sqlx::test(migrations = false)]
async fn a_harvest_closes_records_its_sobra_and_reopens_through_the_routes(pool: PgPool) {
    use crate::application::ports::ticket_directory::RefusedExit;
    use shared_kernel::events::{HarvestSurplusMovement, HarvestSurplusRecorded};

    let api = api(&pool).await;
    api.stock.set(
        api.company_id,
        api.corn,
        Some(api.producer),
        Some(api.corn_harvest),
        48_000_000,
    );
    api.members
        .set(api.company_id, api.user_id, "Magno Antonio");
    let ticket_id = Uuid::now_v7();
    api.tickets.refuse(
        api.company_id,
        None,
        RefusedExit {
            id: ticket_id,
            scale_code: "1201".to_string(),
            product_id: api.corn,
            quantity_grams: 15_000_000,
            customer_id: Some(api.buyer),
            second_weighing_at: "2026-04-22T10:00:00Z".parse().unwrap(),
            old_one_in_review: false,
        },
    );
    let preview_path = format!("/harvest-closings/preview?harvest_id={}", api.corn_harvest);

    let preview = api.ok(Method::GET, &preview_path, None).await;
    assert_eq!(preview["data"]["tickets_in_review"], 0);
    assert_eq!(preview["data"]["tickets_awaiting_approval"], 0);
    let product = &preview["data"]["products"][0];
    assert_eq!(product["missing_quantity"], 15_000_000);
    assert_eq!(product["surplus_quantity"], 0);
    assert_eq!(product["price_per_sack"], Value::Null);
    assert_eq!(product["surplus_price_per_sack"], Value::Null);
    assert_eq!(product["surplus_value"], 0);
    assert_eq!(preview["data"].get("total_result"), Some(&Value::Null));
    assert_eq!(
        preview["data"]["totals"].get("total_result"),
        Some(&Value::Null)
    );
    assert_eq!(product["tickets"][0]["ticket_scale_code"], "1201");
    assert_eq!(
        product["tickets"][0]["customer_name"],
        "Cerealista Boa Safra"
    );
    assert_eq!(preview["data"]["harvest_ends_on"], "2026-08-31");

    for (beyond_stock, field) in [
        (Value::Null, "products.0.beyond_stock"),
        (json!("outro"), "products.0.beyond_stock"),
        (
            json!("technical_surplus"),
            "products.0.surplus_price_per_sack",
        ),
    ] {
        let (status, body) = api
            .owner(
                Method::POST,
                "/harvest-closings",
                Some(json!({ "harvest_id": api.corn_harvest, "products": [
                    { "product_id": api.corn, "beyond_stock": beyond_stock, "beyond_stock_quantity": 15_000_000, "surplus_price_per_sack": 0 }
                ] })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["field"], field);
    }
    let (status, body) = api
        .owner(
            Method::POST,
            "/harvest-closings",
            Some(json!({ "harvest_id": api.corn_harvest, "products": [
                { "product_id": api.corn, "beyond_stock": "technical_surplus", "beyond_stock_quantity": 14_000_000, "surplus_price_per_sack": 12_000 }
            ] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "products.0.beyond_stock");
    let (refused, _) = api
        .call(
            Some(&["harvest_closing:create"]),
            Method::POST,
            "/harvest-closings",
            Some(json!({ "harvest_id": api.corn_harvest, "products": [
                { "product_id": api.corn, "beyond_stock": "technical_surplus", "beyond_stock_quantity": 15_000_000, "surplus_price_per_sack": 12_000 }
            ] })),
        )
        .await;
    assert_eq!(refused, StatusCode::FORBIDDEN);
    let closing = api
        .created(
            "/harvest-closings",
            json!({ "harvest_id": api.corn_harvest, "products": [
                { "product_id": api.corn, "beyond_stock": "technical_surplus", "beyond_stock_quantity": 15_000_000, "surplus_price_per_sack": 12_000 }
            ] }),
        )
        .await;
    assert_eq!(closing["status"], "closed");
    assert_eq!(closing["closed_by_name"], "Magno Antonio");
    assert_eq!(closing["products"][0]["surplus_value"], 3_000_000);
    assert_eq!(closing["products"][0]["surplus_status"], "requested");
    assert_eq!(closing["products"][0]["silo_total"], 48_000_000);
    assert_eq!(closing["total_result"], 3_000_000);
    assert!(
        outbox_types(&pool)
            .await
            .contains(&"HarvestClosed".to_string())
    );
    let (status, code) = api.error(Method::GET, &preview_path, None).await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "harvest_already_closed")
    );

    let movement_id = Uuid::now_v7();
    api.deliver(&HarvestSurplusRecorded {
        closing_id: closing["id"].as_str().unwrap().parse().unwrap(),
        company_id: api.company_id,
        harvest_id: api.corn_harvest,
        movements: vec![HarvestSurplusMovement {
            product_id: api.corn,
            movement_id,
        }],
        ticket_ids: vec![ticket_id],
    })
    .await;
    let path = format!("/harvest-closings/{}", id(&closing));
    let recorded = api.ok(Method::GET, &path, None).await;
    assert_eq!(
        recorded["data"]["products"][0]["surplus_status"],
        "recorded"
    );
    assert_eq!(
        recorded["data"]["products"][0]["surplus_movement_id"],
        json!(movement_id)
    );
    assert_eq!(recorded["data"]["outdated"], false);
    let position = api
        .ok(
            Method::GET,
            &format!(
                "/finance/reports/harvest-position?harvest_id={}",
                api.corn_harvest
            ),
            None,
        )
        .await;
    assert_eq!(position["data"]["closing"]["id"], closing["id"]);
    let (status, refused) = api
        .owner(
            Method::POST,
            "/purchases",
            Some(json!({
                "producer_id": api.producer,
                "product_id": api.corn,
                "harvest_id": api.corn_harvest,
                "quantity": 60_000,
                "purchased_on": "2026-04-23",
                "producer_note": "with_note"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "harvest_closing_in_force");
    assert_eq!(refused["error"]["harvest_id"], json!(api.corn_harvest));

    let (status, body) = api
        .owner(
            Method::POST,
            &format!("{path}/reopen"),
            Some(json!({ "reason": "ab" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["field"], "reason");
    let reopened = api
        .ok(
            Method::POST,
            &format!("{path}/reopen"),
            Some(json!({ "reason": "Compra de 200 sc registrada depois do fechamento" })),
        )
        .await;
    assert_eq!(reopened["data"]["status"], "reopened");
    assert_eq!(reopened["data"]["reopened_by_name"], "Magno Antonio");
    let (status, code) = api
        .error(
            Method::POST,
            &format!("{path}/reopen"),
            Some(json!({ "reason": "De novo" })),
        )
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "harvest_closing_reopened")
    );
    let list = api
        .ok(
            Method::GET,
            &format!(
                "/harvest-closings?harvest_id={}&status=reopened",
                api.corn_harvest
            ),
            None,
        )
        .await;
    assert_eq!(list["meta"]["total"], 1);
    assert_eq!(
        list["data"][0]["reopen_reason"],
        "Compra de 200 sc registrada depois do fechamento"
    );
    let position = api
        .ok(
            Method::GET,
            &format!(
                "/finance/reports/harvest-position?harvest_id={}",
                api.corn_harvest
            ),
            None,
        )
        .await;
    assert_eq!(position["data"]["closing"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_harvest_closes_naming_the_loads_that_wait_for_an_entry_and_asks_no_price(pool: PgPool) {
    use crate::application::ports::ticket_directory::RefusedExit;

    let api = api(&pool).await;
    api.tickets.refuse(
        api.company_id,
        Some(api.harvest),
        RefusedExit {
            id: Uuid::now_v7(),
            scale_code: "1201".to_string(),
            product_id: api.soybean,
            quantity_grams: 15_000_000,
            customer_id: Some(api.buyer),
            second_weighing_at: "2026-04-22T10:00:00Z".parse().unwrap(),
            old_one_in_review: false,
        },
    );

    let closing = api
        .created(
            "/harvest-closings",
            json!({ "harvest_id": api.harvest, "products": [
                { "product_id": api.soybean, "beyond_stock": "missing_entry", "beyond_stock_quantity": 15_000_000 }
            ] }),
        )
        .await;

    let product = &closing["products"][0];
    assert_eq!(product["missing_quantity"], 15_000_000);
    assert_eq!(product["surplus_quantity"], 0);
    assert_eq!(product["surplus_price_per_sack"], Value::Null);
    assert_eq!(product["tickets"][0]["ticket_scale_code"], "1201");
    assert_eq!(product["tickets"][0]["refused"], "lacks_entry");
    assert!(
        !outbox_types(&pool)
            .await
            .contains(&"HarvestClosed".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn a_payable_and_an_out_name_a_planting_filter_by_it_and_a_patch_clears_it(pool: PgPool) {
    use crate::application::ports::planting_directory::PlantingInfo;

    let api = api(&pool).await;
    let planting = Uuid::now_v7();
    api.plantings.set(
        api.company_id,
        PlantingInfo {
            id: planting,
            field_name: "Talhão A".to_string(),
            harvest_id: api.harvest,
            removed: false,
        },
    );
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Pulverização aérea",
                "category_id": energy, "planting_id": planting,
                "installments": [{ "due_on": "2026-04-10", "amount": 1_200_000 }]
            }),
        )
        .await;
    let out = api
        .created(
            "/transactions",
            json!({
                "account_id": cash["id"], "direction": "out", "amount": 80_000,
                "occurred_on": "2026-03-15", "description": "Frete do adubo",
                "category_id": energy, "planting_id": planting
            }),
        )
        .await;
    let (status, code) = api
        .error(
            Method::POST,
            "/titles",
            Some(json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Outra",
                "category_id": energy, "planting_id": Uuid::now_v7(),
                "installments": [{ "due_on": "2026-04-10", "amount": 100 }]
            })),
        )
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(code, "not_found");
    assert_eq!(title["planting_id"], json!(planting));
    assert_eq!(title["planting_name"], "Talhão A · Soja 2025/26");
    assert_eq!(out["planting_name"], "Talhão A · Soja 2025/26");
    let titles = api
        .ok(
            Method::GET,
            &format!("/titles?planting_id={planting}"),
            None,
        )
        .await;
    assert_eq!(titles["meta"]["total"], 1);
    assert_eq!(
        titles["data"][0]["planting_name"],
        "Talhão A · Soja 2025/26"
    );
    let transactions = api
        .ok(
            Method::GET,
            &format!("/transactions?planting_id={planting}"),
            None,
        )
        .await;
    assert_eq!(transactions["meta"]["total"], 1);
    assert_eq!(transactions["data"][0]["id"], out["id"]);

    let kept = api
        .ok(
            Method::PATCH,
            &format!("/titles/{}", id(&title)),
            Some(json!({ "description": "Pulverização aérea (2ª)" })),
        )
        .await;
    assert_eq!(kept["data"]["planting_id"], json!(planting));
    let cleared = api
        .ok(
            Method::PATCH,
            &format!("/titles/{}", id(&title)),
            Some(json!({ "planting_id": null })),
        )
        .await;
    assert_eq!(cleared["data"]["planting_id"], Value::Null);
    assert_eq!(cleared["data"]["planting_name"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_payable_names_a_machine_filters_by_it_and_a_patch_clears_it(pool: PgPool) {
    use crate::application::ports::planting_directory::MachineInfo;

    let api = api(&pool).await;
    let (tractor, truck, elsewhere) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    for (company_id, id, name, active) in [
        (api.company_id, tractor, "Trator azul", true),
        (api.company_id, truck, "Caminhão", false),
        (Uuid::now_v7(), elsewhere, "Trator azul", true),
    ] {
        api.plantings.set_machine(
            company_id,
            MachineInfo {
                id,
                name: name.to_string(),
                active,
            },
        );
    }
    let fuel = api.category("Combustível").await;
    let bill = |amount: i64, machine: Option<Uuid>| {
        json!({
            "kind": "payable", "partner_id": api.supplier, "description": "Óleo do motor",
            "category_id": fuel, "machine_id": machine,
            "installments": [{ "due_on": "2026-04-10", "amount": amount }]
        })
    };

    let title = api.created("/titles", bill(35_000, Some(tractor))).await;
    api.created("/titles", bill(20_000, None)).await;
    let inactive = api
        .error(Method::POST, "/titles", Some(bill(100, Some(truck))))
        .await;
    let foreign = api
        .error(Method::POST, "/titles", Some(bill(100, Some(elsewhere))))
        .await;

    assert_eq!(title["machine_id"], json!(tractor));
    assert_eq!(title["machine_name"], "Trator azul");
    assert_eq!(
        inactive,
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid".to_string())
    );
    assert_eq!(foreign, (StatusCode::NOT_FOUND, "not_found".to_string()));
    let titles = api
        .ok(Method::GET, &format!("/titles?machine_id={tractor}"), None)
        .await;
    let payables = api
        .ok(
            Method::GET,
            &format!("/payables?machine_id={tractor}"),
            None,
        )
        .await;
    assert_eq!(titles["meta"]["total"], 1);
    assert_eq!(titles["data"][0]["machine_name"], "Trator azul");
    assert_eq!(payables["meta"]["total"], 1);
    assert_eq!(payables["data"][0]["title"]["id"], title["id"]);

    let path = format!("/titles/{}", id(&title));
    let kept = api
        .ok(
            Method::PATCH,
            &path,
            Some(json!({ "description": "Óleo e filtro" })),
        )
        .await;
    assert_eq!(kept["data"]["machine_id"], json!(tractor));
    let cleared = api
        .ok(Method::PATCH, &path, Some(json!({ "machine_id": null })))
        .await;
    assert_eq!(cleared["data"]["machine_id"], Value::Null);
    assert_eq!(cleared["data"]["machine_name"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_estorno_of_an_offset_answers_its_offset_and_of_a_payment_answers_none(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let fuel = api.category("Combustível").await;
    let purchase = api
        .created(
            "/input-purchases",
            json!({
                "supplier_id": api.buyer, "invoice_number": "4521", "purchased_on": "2025-09-10",
                "category_id": fuel,
                "items": [{ "product_id": api.diesel, "quantity": 2_000_000, "cost": 12_000_000 }],
                "installments": [{ "due_on": "2026-04-30", "amount": 12_000_000 }]
            }),
        )
        .await;
    let contract = api
        .contract(
            "sale",
            1_500,
            json!({
                "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "term",
                "payment_term_days": 30, "barter": { "input_purchase_ids": [purchase["id"]] }
            }),
        )
        .await;
    let sale_id = api.sale_of(&api.exit_to(Some(api.buyer), 600)).await;
    api.ok(
        Method::PATCH,
        &format!("/sales/{sale_id}"),
        Some(json!({ "contract_id": contract["id"] })),
    )
    .await;
    let listed = api.ok(Method::GET, "/settlements", None).await;
    let side = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|settlement| settlement["kind"] == "offset")
        .unwrap()
        .clone();

    let removed = api
        .ok(
            Method::DELETE,
            &format!("/settlements/{}", id(&side)),
            reversal(),
        )
        .await;

    assert_eq!(removed["data"]["kind"], "offset");
    assert!(removed["data"]["deleted_at"].is_string());
    assert_eq!(removed["data"]["offset"]["id"], side["offset"]["id"]);
    assert_eq!(removed["data"]["offset"]["contract_id"], contract["id"]);
    assert_eq!(removed["data"]["offset"]["sale_id"], sale_id.as_str());

    let payment = api
        .created(
            "/settlements",
            json!({
                "title_id": side["title_id"], "installment_number": 1,
                "account_id": cash["id"], "amount": 1_000, "settled_on": "2026-04-12"
            }),
        )
        .await;
    let removed = api
        .ok(
            Method::DELETE,
            &format!("/settlements/{}", id(&payment)),
            reversal(),
        )
        .await;
    assert_eq!(removed["data"]["kind"], "payment");
    assert_eq!(removed["data"]["offset"], Value::Null);
    assert_eq!(removed["data"]["account_id"], cash["id"]);
}

#[sqlx::test(migrations = false)]
async fn every_other_typed_money_field_refuses_one_cent_above_the_cap_on_its_field(pool: PgPool) {
    let api = api(&pool).await;
    let cap: i64 = 10_000_000_000_000;
    let message = "Informe um valor de até R$ 100.000.000.000,00.";
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let bank = api
        .created(
            "/accounts",
            json!({ "name": "Reserva", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let title = |amount: i64| {
        json!({
            "kind": "payable", "partner_id": api.supplier, "description": "Energia", "category_id": energy,
            "installments": [{ "due_on": "2999-05-10", "amount": amount }]
        })
    };

    let refused = [
        (
            Method::POST,
            "/board-prices".to_string(),
            json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": cap + 1 }),
            "price_per_sack",
        ),
        (
            Method::PATCH,
            "/finance/settings".to_string(),
            json!({ "drying_cleaning_fee_per_sack": cap + 1 }),
            "drying_cleaning_fee_per_sack",
        ),
        (
            Method::PATCH,
            "/finance/settings".to_string(),
            json!({ "withdrawal_markup_per_sack": -cap - 1 }),
            "withdrawal_markup_per_sack",
        ),
        (
            Method::POST,
            format!("/accounts/{}/transfer", id(&cash)),
            json!({ "to_account_id": bank["id"], "amount": cap + 1, "occurred_on": "2026-03-11", "description": "Depósito" }),
            "amount",
        ),
        (
            Method::POST,
            "/titles".to_string(),
            title(cap + 1),
            "installments",
        ),
        (
            Method::POST,
            "/freights".to_string(),
            json!({ "ticket_id": api.ticket, "terms": "fob", "informed_value": cap + 1 }),
            "informed_value",
        ),
        (
            Method::POST,
            "/freights".to_string(),
            json!({
                "ticket_id": api.ticket, "terms": "cif",
                "payment": { "method": "per_ton", "rate": cap + 1, "due_on": "2026-04-10" }
            }),
            "payment.rate",
        ),
    ];
    for (method, uri, body, field) in refused {
        let (status, answer) = api.owner(method, &uri, Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}: {answer}");
        assert_eq!(
            answer["error"],
            json!({ "code": "invalid", "message": message, "field": field }),
            "{uri}"
        );
    }

    api.created(
        "/board-prices",
        json!({ "product_id": api.soybean, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": cap }),
    )
    .await;
    let settings = api
        .ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "drying_cleaning_fee_per_sack": cap, "withdrawal_markup_per_sack": cap })),
        )
        .await;
    assert_eq!(settings["data"]["drying_cleaning_fee_per_sack"], cap);
    assert_eq!(settings["data"]["withdrawal_markup_per_sack"], cap);
    let titled = api.created("/titles", title(cap)).await;
    assert_eq!(titled["installments"][0]["amount"], cap);
    let freight = api
        .created(
            "/freights",
            json!({ "ticket_id": api.ticket, "terms": "fob", "informed_value": cap }),
        )
        .await;
    assert_eq!(freight["informed_value"], cap);
}

mod contract_attachments {
    use axum::http::HeaderMap;

    use super::*;

    const BOUNDARY: &str = "XyZBoundary";
    const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj << >> endobj\n";

    fn form(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (name, bytes) in parts {
            body.extend_from_slice(
                format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"Meu contrato.pdf\"\r\nContent-Type: image/png\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend_from_slice(bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        body
    }

    async fn raw(
        api: &Api,
        granted: Option<&[&str]>,
        request: Request<Body>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut request = request;
        let extensions = request.extensions_mut();
        extensions.insert(Caller::new(None, CallerKind::User(api.user_id)));
        extensions.insert(Actor::user(
            None,
            api.user_id,
            api.company_id,
            granted.is_none(),
            granted
                .unwrap_or_default()
                .iter()
                .map(|permission| permission.to_string())
                .collect::<BTreeSet<_>>(),
        ));
        let response = api.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, bytes.to_vec())
    }

    async fn upload(
        api: &Api,
        granted: Option<&[&str]>,
        contract_id: &str,
        parts: &[(&str, &[u8])],
    ) -> (StatusCode, Value) {
        let request = Request::post(format!("/contracts/{contract_id}/attachments"))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(form(parts)))
            .unwrap();
        let (status, _, bytes) = raw(api, granted, request).await;
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn contract(api: &Api) -> String {
        id(&api
            .contract(
                "purchase",
                100,
                json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery" }),
            )
            .await)
    }

    #[sqlx::test(migrations = false)]
    async fn a_pdf_is_sent_listed_on_the_contract_and_downloaded_as_an_attachment(pool: PgPool) {
        let api = api(&pool).await;
        let contract_id = contract(&api).await;
        api.members.set(api.company_id, api.user_id, "Ana");

        let (status, sent) = upload(&api, None, &contract_id, &[("file", PDF)]).await;
        let (again, same) = upload(&api, None, &contract_id, &[("file", PDF)]).await;
        let attachment_id = id(&sent["data"]);
        let contract = api
            .ok(Method::GET, &format!("/contracts/{contract_id}"), None)
            .await;
        let (file_status, headers, bytes) = raw(
            &api,
            Some(&["contract:read"]),
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
        let (preview, _, _) = raw(
            &api,
            None,
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}/preview"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;

        assert_eq!(status, StatusCode::CREATED, "{sent}");
        assert_eq!(sent["data"]["kind"], "document");
        assert_eq!(sent["data"]["content_type"], "application/pdf");
        assert_eq!(sent["data"]["uploaded_by"]["name"], "Ana");
        assert!(sent["data"]["removed_by"].is_null());
        let name = sent["data"]["file_name"].as_str().unwrap().to_string();
        assert!(
            name.starts_with("contrato-") && name.ends_with("-1.pdf"),
            "{name}"
        );
        assert_eq!(sent["data"]["original_name"], "Meu contrato.pdf");
        assert_eq!(again, StatusCode::OK);
        assert_eq!(same["data"]["id"], sent["data"]["id"]);
        assert_eq!(contract["data"]["signed"], true);
        assert_eq!(contract["data"]["attachments"][0]["id"], sent["data"]["id"]);
        assert_eq!(
            contract["data"]["attachments"][0]["file_name"],
            name.as_str()
        );
        assert_eq!(file_status, StatusCode::OK);
        assert_eq!(bytes, PDF);
        assert_eq!(headers["content-type"], "application/pdf");
        assert_eq!(
            headers["content-disposition"],
            format!("attachment; filename=\"{name}\"").as_str()
        );
        assert_eq!(headers["content-security-policy"], "sandbox");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(headers["cache-control"], "private, no-cache");
        let etag = format!("\"{}\"", sha256_hex(PDF));
        assert_eq!(headers["etag"], etag.as_str());
        assert_eq!(preview, StatusCode::NOT_FOUND);
        let (revalidated, revalidated_headers, body) = raw(
            &api,
            Some(&["contract:read"]),
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}"
            ))
            .header("if-none-match", format!("W/\"other\", {etag}"))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
        assert_eq!(revalidated, StatusCode::NOT_MODIFIED);
        assert_eq!(revalidated_headers["etag"], etag.as_str());
        assert!(body.is_empty());
        let (stale, _, body) = raw(
            &api,
            Some(&["contract:read"]),
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}"
            ))
            .header("if-none-match", "\"other\"")
            .body(Body::empty())
            .unwrap(),
        )
        .await;
        assert_eq!(stale, StatusCode::OK);
        assert_eq!(body, PDF);
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::Digest;
        hex::encode(sha2::Sha256::digest(bytes))
    }

    #[sqlx::test(migrations = false)]
    async fn a_photo_is_inline_with_its_preview(pool: PgPool) {
        let api = api(&pool).await;
        let contract_id = contract(&api).await;
        let png = crate::application::usecases::contract_attachment::test_photo::photo(
            64,
            48,
            image::ImageFormat::Png,
        );

        let (_, sent) = upload(&api, None, &contract_id, &[("file", &png)]).await;
        let attachment_id = id(&sent["data"]);
        let (_, headers, _) = raw(
            &api,
            None,
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
        let (status, preview, _) = raw(
            &api,
            None,
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}/preview"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;

        assert_eq!(sent["data"]["kind"], "photo");
        assert_eq!(headers["content-type"], "image/png");
        assert!(
            headers["content-disposition"]
                .to_str()
                .unwrap()
                .starts_with("inline; filename=\"contrato-")
        );
        assert!(headers.get("content-security-policy").is_none());
        assert_eq!(status, StatusCode::OK);
        assert_eq!(preview["content-type"], "image/jpeg");
        assert_eq!(preview["cache-control"], "private, no-cache");
        assert_eq!(
            preview["etag"],
            format!("\"{}-preview\"", sha256_hex(&png)).as_str()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_unknown_part_or_a_body_that_is_not_multipart_is_a_bad_request(pool: PgPool) {
        let api = api(&pool).await;
        let contract_id = contract(&api).await;

        let (other, _) = upload(&api, None, &contract_id, &[("other", PDF)]).await;
        let (extra, _) = upload(&api, None, &contract_id, &[("file", PDF), ("x", b"1")]).await;
        let (json_status, _) = api
            .owner(
                Method::POST,
                &format!("/contracts/{contract_id}/attachments"),
                Some(json!({})),
            )
            .await;
        let (video, refused) = upload(
            &api,
            None,
            &contract_id,
            &[("file", b"\0\0\0\x18ftypisom\0\0\0\0isomavc1 video")],
        )
        .await;

        assert_eq!(other, StatusCode::BAD_REQUEST);
        assert_eq!(extra, StatusCode::BAD_REQUEST);
        assert_eq!(json_status, StatusCode::BAD_REQUEST);
        assert_eq!(video, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            refused["error"]["message"],
            "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)."
        );
        assert!(api.storage.keys().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn permissions_and_another_company(pool: PgPool) {
        let api = api(&pool).await;
        let contract_id = contract(&api).await;
        let (_, sent) = upload(&api, None, &contract_id, &[("file", PDF)]).await;
        let attachment_id = id(&sent["data"]);
        let elsewhere = api.another_company();

        let (reader_send, _) = upload(
            &api,
            Some(&["contract:read"]),
            &contract_id,
            &[("file", PDF)],
        )
        .await;
        let (other_send, _) = upload(&elsewhere, None, &contract_id, &[("file", PDF)]).await;
        let (other_get, _, _) = raw(
            &elsewhere,
            None,
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
        let (no_read, _, _) = raw(
            &api,
            Some(&[]),
            Request::get(format!(
                "/contracts/{contract_id}/attachments/{attachment_id}"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;

        assert_eq!(reader_send, StatusCode::FORBIDDEN);
        assert_eq!(other_send, StatusCode::NOT_FOUND);
        assert_eq!(other_get, StatusCode::NOT_FOUND);
        assert_eq!(no_read, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn removing_answers_204_keeps_the_history_and_the_list_filters_by_signed(pool: PgPool) {
        let api = api(&pool).await;
        let signed = contract(&api).await;
        let removed = contract(&api).await;
        upload(&api, None, &signed, &[("file", PDF)]).await;
        let (_, sent) = upload(&api, None, &removed, &[("file", PDF)]).await;
        let attachment_id = id(&sent["data"]);

        let (status, _, _) = raw(
            &api,
            None,
            Request::delete(format!("/contracts/{removed}/attachments/{attachment_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        let (again, _) = api
            .error(
                Method::DELETE,
                &format!("/contracts/{removed}/attachments/{attachment_id}"),
                None,
            )
            .await;
        let contract = api
            .ok(Method::GET, &format!("/contracts/{removed}"), None)
            .await;
        let unsigned = api
            .ok(Method::GET, "/contracts?signed=false&per_page=1", None)
            .await;
        let with = api.ok(Method::GET, "/contracts?signed=true", None).await;
        let (invalid, code) = api.error(Method::GET, "/contracts?signed=sim", None).await;

        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(again, StatusCode::NOT_FOUND);
        assert_eq!(contract["data"]["signed"], false);
        assert!(!contract["data"]["attachments"][0]["removed_at"].is_null());
        assert_eq!(unsigned["meta"]["total"], 1);
        assert_eq!(unsigned["data"][0]["id"], removed.as_str());
        assert!(unsigned["data"][0].get("attachments").is_none());
        assert_eq!(unsigned["data"][0]["signed"], false);
        assert_eq!(with["data"][0]["id"], signed.as_str());
        assert_eq!(
            (invalid, code.as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
        );
    }
}

async fn totals_call(
    api: &Api,
    granted: Option<&[&str]>,
    kind: Option<shared_kernel::value_objects::CompanyKind>,
    query: &str,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(Method::GET)
        .uri(format!("/finance/reports/contracts-totals{query}"))
        .body(Body::empty())
        .unwrap();
    let extensions = request.extensions_mut();
    extensions.insert(Caller::new(None, CallerKind::User(api.user_id)));
    extensions.insert(Actor::user(
        None,
        api.user_id,
        api.company_id,
        granted.is_none(),
        granted
            .unwrap_or_default()
            .iter()
            .map(|permission| permission.to_string())
            .collect::<BTreeSet<_>>(),
    ));
    if let Some(kind) = kind {
        extensions.insert(kind);
    }
    let response = api.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrations = false)]
async fn the_contracts_totals_route_answers_the_agreed_shape_by_company_kind_and_permission(
    pool: PgPool,
) {
    use shared_kernel::value_objects::CompanyKind::{Farm, GrainMerchant};

    let api = api(&pool).await;
    let (status, empty) = totals_call(&api, None, Some(GrainMerchant), "").await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!(
        empty,
        json!({ "company_kind": "grain_merchant", "groups": [] })
    );
    api.contract(
        "sale",
        100,
        json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
    )
    .await;
    api.contract(
        "purchase",
        40,
        json!({ "pricing": "fixed", "price_per_sack": 11_000, "payment_modality": "on_delivery" }),
    )
    .await;

    let (status, body) = totals_call(&api, None, Some(GrainMerchant), "").await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let product = &body["groups"][0]["products"][0];
    assert_eq!(body["groups"][0]["harvest_id"], json!(api.harvest));
    assert_eq!(product["product_id"], json!(api.soybean));
    assert_eq!(
        product["open"]["sale"]["contracted"],
        json!({ "quantity": 100 * SACK, "value": 1_200_000, "unpriced_quantity": 0 })
    );
    assert_eq!(
        product["open"]["purchase"]["to_move"],
        json!({ "quantity": 40 * SACK, "value": 440_000, "unpriced_quantity": 0 })
    );
    assert_eq!(
        product["situation"]["contracted"],
        json!({ "direction": "sale_over", "difference": 60 * SACK })
    );
    assert_eq!(
        product["closed"],
        json!({ "sale": { "quantity": 0, "value": 0, "unpriced_quantity": 0 }, "purchase": { "quantity": 0, "value": 0, "unpriced_quantity": 0 } })
    );
    assert_eq!(product["has_closed"], json!(false));
    assert_eq!(product["situation_unavailable"], Value::Null);

    let (_, open_only) = totals_call(&api, None, Some(GrainMerchant), "?status=open").await;
    assert_eq!(
        open_only["groups"][0]["products"][0]["closed"],
        json!({ "sale": null, "purchase": null })
    );
    let (_, closed_only) = totals_call(&api, None, Some(GrainMerchant), "?status=closed").await;
    let closed_group = &closed_only["groups"][0]["products"][0];
    assert_eq!(
        closed_group["open"],
        json!({ "sale": null, "purchase": null })
    );
    assert_eq!(closed_group["situation"], Value::Null);
    assert_eq!(closed_group["situation_unavailable"], "closed_only");
    assert_eq!(closed_group["closed"]["sale"]["quantity"], json!(0));
    assert_eq!(closed_group["has_closed"], json!(false));
    let (_, farm) = totals_call(&api, None, Some(Farm), "").await;
    assert_eq!(farm["company_kind"], "farm");
    assert_eq!(
        farm["groups"][0]["products"][0]["open"]["purchase"],
        Value::Null
    );
    assert_eq!(
        farm["groups"][0]["products"][0]["situation_unavailable"],
        "farm"
    );

    let (status, _) = totals_call(
        &api,
        Some(&["finance_report:read"]),
        Some(GrainMerchant),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = totals_call(&api, Some(&["contract:read"]), Some(GrainMerchant), "").await;
    assert_eq!(status, StatusCode::OK);
    let (status, invalid) = totals_call(&api, None, Some(GrainMerchant), "?status=archived").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{invalid}");
    assert_eq!(invalid["error"]["field"], "status");
    let (status, _) = totals_call(
        &api,
        None,
        Some(GrainMerchant),
        &format!("?harvest_id={}", Uuid::now_v7()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = totals_call(
        &api,
        None,
        Some(GrainMerchant),
        &format!("?partner_id={}", Uuid::now_v7()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn the_contracts_totals_route_without_the_company_kind_is_an_internal_error(pool: PgPool) {
    let api = api(&pool).await;

    let (status, body) = totals_call(&api, None, None, "").await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_sale_contract_carries_its_buyers_and_is_found_by_any_of_them(pool: PgPool) {
    let api = api(&pool).await;
    api.partners
        .set_document(api.company_id, api.buyer, "11444777000161");
    api.partners
        .set_document(api.company_id, api.supplier, "11222333000181");
    let contract = api
        .contract(
            "sale",
            100,
            json!({
                "pricing": "fixed",
                "price_per_sack": 12_000,
                "payment_modality": "on_delivery",
                "additional_buyer_ids": [api.supplier, api.carrier],
            }),
        )
        .await;
    let uri = format!("/contracts/{}", id(&contract));

    assert_eq!(contract["additional_buyers_count"], 2);
    let buyers = contract["buyers"].as_array().unwrap();
    assert_eq!(buyers.len(), 3);
    assert_eq!(
        buyers[0],
        json!({
            "partner_id": api.buyer,
            "name": "Cerealista Boa Safra",
            "document": "11444777000161",
            "principal": true,
        })
    );
    assert_eq!(buyers[1]["name"], "Posto Estrada");
    assert_eq!(buyers[1]["document"], "11222333000181");
    assert_eq!(buyers[1]["principal"], false);
    assert_eq!(buyers[2]["name"], "Transportes Rápidos");
    assert_eq!(buyers[2]["document"], Value::Null);
    let listed = api
        .ok(
            Method::GET,
            &format!("/contracts?partner_id={}", api.supplier),
            None,
        )
        .await;
    assert_eq!(listed["data"].as_array().unwrap().len(), 1);
    assert_eq!(listed["data"][0]["additional_buyers_count"], 2);
    assert!(listed["data"][0].get("buyers").is_none());
    let none = api
        .ok(
            Method::GET,
            &format!("/contracts?partner_id={}", api.producer),
            None,
        )
        .await;
    assert!(none["data"].as_array().unwrap().is_empty());
    let (status, totals) = totals_call(
        &api,
        None,
        Some(shared_kernel::value_objects::CompanyKind::GrainMerchant),
        &format!("?partner_id={}", api.carrier),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{totals}");
    assert_eq!(totals["groups"].as_array().unwrap().len(), 1);

    let updated = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "additional_buyer_ids": [api.carrier] })),
        )
        .await;
    assert_eq!(updated["data"]["additional_buyers_count"], 1);
    assert_eq!(
        updated["data"]["buyers"][1]["partner_id"],
        json!(api.carrier)
    );
    let fetched = api.ok(Method::GET, &uri, None).await;
    assert_eq!(fetched["data"]["buyers"], updated["data"]["buyers"]);
    let (status, reader) = api
        .call(Some(&["contract:read"]), Method::GET, &uri, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{reader}");
    assert_eq!(reader["data"]["buyers"][0]["name"], "Cerealista Boa Safra");
    assert_eq!(reader["data"]["buyers"][0]["document"], Value::Null);
    assert_eq!(reader["data"]["buyers"][1]["document"], Value::Null);
    let purchase = api
        .contract(
            "purchase",
            100,
            json!({ "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery" }),
        )
        .await;
    assert!(purchase.get("buyers").is_none());
    assert_eq!(purchase["additional_buyers_count"], 0);
    let purchase_detail = api
        .ok(Method::GET, &format!("/contracts/{}", id(&purchase)), None)
        .await;
    assert!(purchase_detail["data"].get("buyers").is_none());
}

#[sqlx::test(migrations = false)]
async fn the_buyers_answer_their_errors(pool: PgPool) {
    let api = api(&pool).await;
    let fixed =
        json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" });
    let contract = api.contract("sale", 100, fixed.clone()).await;
    let uri = format!("/contracts/{}", id(&contract));
    let elsewhere = Uuid::now_v7();
    api.partners.set(Uuid::now_v7(), elsewhere, "Outra empresa");

    let (status, body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "additional_buyer_ids": [elsewhere] })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "additional_buyer_ids": [api.buyer] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["field"], "additional_buyer_ids");
    assert_eq!(
        body["error"]["message"],
        "O comprador principal já está no contrato."
    );
    let (status, body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({
                "additional_buyer_ids": [api.supplier],
                "barter": { "input_purchase_ids": [Uuid::now_v7()] },
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "barter_several_buyers");
    assert_eq!(
        body["error"]["message"],
        "A troca ainda não aceita mais de um comprador."
    );
    let (status, code) = api
        .error(
            Method::PATCH,
            &uri,
            Some(json!({ "additional_buyer_ids": null, "unknown": 1 })),
        )
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    let mut purchase = fixed.clone();
    purchase["additional_buyer_ids"] = json!([api.supplier]);
    purchase["kind"] = json!("purchase");
    purchase["partner_id"] = json!(api.producer);
    purchase["product_id"] = json!(api.soybean);
    purchase["harvest_id"] = json!(api.harvest);
    purchase["quantity"] = json!(SACK);
    purchase["delivery_from"] = json!("2026-01-01");
    purchase["delivery_until"] = json!("2026-06-30");
    let (status, body) = api.owner(Method::POST, "/contracts", Some(purchase)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        body["error"]["message"],
        "Só o contrato de venda aceita mais de um comprador."
    );
}

mod partner_contract_attachments {
    use axum::http::HeaderMap;

    use super::*;

    const BOUNDARY: &str = "PcBoundary";
    const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj << >> endobj\n";

    fn form(file: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"nota.pdf\"\r\nContent-Type: image/png\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(file);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        body
    }

    async fn raw(
        api: &Api,
        granted: Option<&[&str]>,
        request: Request<Body>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut request = request;
        let extensions = request.extensions_mut();
        extensions.insert(Caller::new(None, CallerKind::User(api.user_id)));
        extensions.insert(Actor::user(
            None,
            api.user_id,
            api.company_id,
            granted.is_none(),
            granted
                .unwrap_or_default()
                .iter()
                .map(|permission| permission.to_string())
                .collect::<BTreeSet<_>>(),
        ));
        let response = api.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, bytes.to_vec())
    }

    async fn upload(
        api: &Api,
        granted: Option<&[&str]>,
        contract: &str,
        file: &[u8],
    ) -> (StatusCode, Value) {
        let request = Request::post(format!("/partner-contracts/{contract}/attachments"))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(form(file)))
            .unwrap();
        let (status, _, bytes) = raw(api, granted, request).await;
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_is_sent_repeated_viewed_pointed_at_a_load_and_removed(pool: PgPool) {
        let api = api(&pool).await;
        let (contract, _, withdrawal) = api.partner_contract_and_load(100).await;

        let (created, first) =
            upload(&api, Some(&["partner_contract:update"]), &contract, PDF).await;
        let (again, second) =
            upload(&api, Some(&["partner_contract:update"]), &contract, PDF).await;
        let (read_only, _) = upload(
            &api,
            Some(&["partner_contract:read"]),
            &contract,
            b"%PDF-1.7 x",
        )
        .await;
        let attachment = id(&first["data"]);
        let file_uri = format!("/partner-contracts/{contract}/attachments/{attachment}");
        let (file_status, headers, bytes) = raw(
            &api,
            Some(&["partner_contract:read"]),
            Request::get(&file_uri).body(Body::empty()).unwrap(),
        )
        .await;
        let etag = headers.get("etag").unwrap().clone();
        let (not_modified, _, _) = raw(
            &api,
            Some(&["partner_contract:read"]),
            Request::get(&file_uri)
                .header("if-none-match", etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        let (no_read, _, _) = raw(
            &api,
            Some(&["partner_contract:update"]),
            Request::get(&file_uri).body(Body::empty()).unwrap(),
        )
        .await;

        assert_eq!(created, StatusCode::CREATED, "{first}");
        assert_eq!(again, StatusCode::OK);
        assert_eq!(id(&second["data"]), attachment);
        assert_eq!(read_only, StatusCode::FORBIDDEN);
        assert_eq!(first["data"]["kind"], "document");
        assert!(
            first["data"]["file_name"]
                .as_str()
                .unwrap()
                .starts_with("contrato-socio-")
        );
        assert!(first["data"]["withdrawal_id"].is_null());
        assert_eq!(file_status, StatusCode::OK);
        assert_eq!(bytes, PDF);
        assert_eq!(
            headers["content-disposition"]
                .to_str()
                .unwrap()
                .split(';')
                .next(),
            Some("attachment")
        );
        assert_eq!(not_modified, StatusCode::NOT_MODIFIED);
        assert_eq!(no_read, StatusCode::FORBIDDEN);

        // The load must be linked to this contract.
        let (unlinked, body) = api
            .owner(
                Method::PATCH,
                &file_uri,
                Some(json!({ "withdrawal_id": withdrawal })),
            )
            .await;
        assert_eq!(unlinked, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        api.ok(
            Method::PUT,
            &format!("/withdrawals/{withdrawal}/partner-contract"),
            Some(json!({ "partner_contract_id": contract, "current_partner_contract_id": null })),
        )
        .await;
        let named = api
            .ok(
                Method::PATCH,
                &file_uri,
                Some(json!({ "withdrawal_id": withdrawal })),
            )
            .await;
        let (missing, _) = api.owner(Method::PATCH, &file_uri, Some(json!({}))).await;
        assert_eq!(named["data"]["withdrawal_id"], json!(withdrawal));
        assert_eq!(named["data"]["withdrawal_linked"], true);
        assert_eq!(missing, StatusCode::BAD_REQUEST);

        let detail = api
            .ok(Method::GET, &format!("/partner-contracts/{contract}"), None)
            .await;
        assert_eq!(detail["data"]["attachments"][0]["id"], json!(attachment));

        let (removed, _) = api.owner(Method::DELETE, &file_uri, None).await;
        let (gone, _, _) = raw(
            &api,
            None,
            Request::get(&file_uri).body(Body::empty()).unwrap(),
        )
        .await;
        let detail = api
            .ok(Method::GET, &format!("/partner-contracts/{contract}"), None)
            .await;
        assert_eq!(removed, StatusCode::NO_CONTENT);
        assert_eq!(gone, StatusCode::NOT_FOUND);
        assert!(detail["data"]["attachments"][0]["removed_at"].is_string());
    }
}

/// QA (independent) for ADR 0019 S1c: partner contract attachments through the real router.
mod qa_s1c {
    use axum::http::HeaderMap;

    use super::*;

    const BOUNDARY: &str = "QaBoundary";

    fn form(file: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"x.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(file);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        body
    }

    async fn raw_as(
        api: &Api,
        company_id: Uuid,
        granted: Option<&[&str]>,
        request: Request<Body>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut request = request;
        let extensions = request.extensions_mut();
        extensions.insert(Caller::new(None, CallerKind::User(api.user_id)));
        extensions.insert(Actor::user(
            None,
            api.user_id,
            company_id,
            granted.is_none(),
            granted
                .unwrap_or_default()
                .iter()
                .map(|permission| permission.to_string())
                .collect::<BTreeSet<_>>(),
        ));
        let response = api.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, bytes.to_vec())
    }

    async fn upload_as(
        api: &Api,
        company_id: Uuid,
        contract: &str,
        file: &[u8],
    ) -> (StatusCode, Value) {
        let request = Request::post(format!("/partner-contracts/{contract}/attachments"))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(form(file)))
            .unwrap();
        let (status, _, bytes) = raw_as(api, company_id, None, request).await;
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn upload(api: &Api, contract: &str, file: &[u8]) -> (StatusCode, Value) {
        upload_as(api, api.company_id, contract, file).await
    }

    async fn fetch(api: &Api, company_id: Uuid, uri: &str) -> (StatusCode, Vec<u8>) {
        let (status, _, bytes) = raw_as(
            api,
            company_id,
            None,
            Request::get(uri).body(Body::empty()).unwrap(),
        )
        .await;
        (status, bytes)
    }

    fn pdf(size: usize) -> Vec<u8> {
        let mut bytes = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
        bytes.truncate(size);
        bytes.resize(size, b'x');
        bytes
    }

    fn headers() -> Vec<(&'static str, bool, Vec<u8>)> {
        // (name, accepted without decoding, minimal header)
        vec![
            ("pdf", true, b"%PDF-".to_vec()),
            ("jpeg", false, vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]),
            ("png", false, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec()),
            ("webp", false, b"RIFF\x24\0\0\0WEBPVP8 ".to_vec()),
        ]
    }

    #[sqlx::test(migrations = false)]
    async fn every_accepted_type_at_1_40_1024_and_around_the_sniff_window_never_crashes(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        for (name, is_pdf, header) in headers() {
            for size in [1usize, 40, 1024, 4095, 4096, 4097] {
                let (contract, _, _) = api.partner_contract_and_load(10).await;
                let mut bytes = header.clone();
                bytes.resize(size.max(1), 7);
                bytes.truncate(size);

                let (status, sent) = upload(&api, &contract, &bytes).await;

                let label = format!("{name} @ {size} B -> {status} {sent}");
                assert!(!status.is_server_error(), "{label}");
                if size < header.len() {
                    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{label}");
                } else if is_pdf {
                    assert_eq!(status, StatusCode::CREATED, "{label}");
                } else {
                    // A photo that is not a decodable image is refused at its preview, never a crash.
                    assert!(
                        status == StatusCode::CREATED || status == StatusCode::UNPROCESSABLE_ENTITY,
                        "{label}"
                    );
                }
                if status == StatusCode::CREATED {
                    assert_eq!(sent["data"]["size_bytes"], size, "{label}");
                    let uri = format!(
                        "/partner-contracts/{contract}/attachments/{}",
                        id(&sent["data"])
                    );
                    let (served, stored) = fetch(&api, api.company_id, &uri).await;
                    assert_eq!(served, StatusCode::OK, "{label}");
                    assert_eq!(stored, bytes, "byte for byte: {label}");
                } else {
                    let detail = api
                        .ok(Method::GET, &format!("/partner-contracts/{contract}"), None)
                        .await;
                    assert_eq!(
                        detail["data"]["attachments"],
                        json!([]),
                        "a refused upload leaves nothing: {label}"
                    );
                }
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_bytes_on_another_contract_are_a_new_attachment_and_the_eleventh_file_is_refused(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let (first, _, _) = api.partner_contract_and_load(10).await;
        let second = id(&api
            .created(
                "/partner-contracts",
                json!({
                    "seller_id": api.producer, "buyer_id": api.buyer,
                    "product_id": api.soybean, "harvest_id": api.harvest,
                    "quantity": 1_000 * SACK, "price_per_sack": 13_000,
                    "delivery_from": "2026-03-01", "delivery_until": "2026-05-31"
                }),
            )
            .await);

        let (a, on_first) = upload(&api, &first, &pdf(300)).await;
        let (b, on_second) = upload(&api, &second, &pdf(300)).await;
        let (c, repeated) = upload(&api, &first, &pdf(300)).await;
        let mut statuses = Vec::new();
        for size in 301..=310 {
            statuses.push(upload(&api, &first, &pdf(size)).await.0);
        }
        let count = api
            .ok(Method::GET, &format!("/partner-contracts/{first}"), None)
            .await["data"]["attachments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|attachment| attachment["removed_at"].is_null())
            .count();

        assert_eq!(a, StatusCode::CREATED, "{on_first}");
        assert_eq!(b, StatusCode::CREATED, "{on_second}");
        assert_ne!(id(&on_first["data"]), id(&on_second["data"]));
        assert_eq!(c, StatusCode::OK);
        assert_eq!(id(&repeated["data"]), id(&on_first["data"]));
        assert_eq!(statuses[..9], [StatusCode::CREATED; 9]);
        assert_eq!(statuses[9], StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(count, 10);
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_never_reads_changes_removes_or_adds_to_a_contracts_files(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let (contract, _, _) = api.partner_contract_and_load(10).await;
        let (_, sent) = upload(&api, &contract, &pdf(200)).await;
        let uri = format!(
            "/partner-contracts/{contract}/attachments/{}",
            id(&sent["data"])
        );
        let stranger = Uuid::now_v7();
        let json_request = |method: Method, body: Value| {
            Request::builder()
                .method(method)
                .uri(&uri)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap()
        };

        let (read, _) = fetch(&api, stranger, &uri).await;
        let (preview, _) = fetch(&api, stranger, &format!("{uri}/preview")).await;
        let (patch, _, _) = raw_as(
            &api,
            stranger,
            None,
            json_request(Method::PATCH, json!({ "withdrawal_id": null })),
        )
        .await;
        let (delete, _, _) = raw_as(
            &api,
            stranger,
            None,
            Request::delete(&uri).body(Body::empty()).unwrap(),
        )
        .await;
        let (post, _) = upload_as(&api, stranger, &contract, &pdf(250)).await;
        let (mine, bytes) = fetch(&api, api.company_id, &uri).await;

        for status in [read, preview, patch, delete, post] {
            assert_eq!(status, StatusCode::NOT_FOUND);
        }
        assert_eq!(mine, StatusCode::OK);
        assert_eq!(bytes, pdf(200));
    }

    #[sqlx::test(migrations = false)]
    async fn the_load_of_a_file_is_checked_kept_after_unlink_and_cleared_with_null(pool: PgPool) {
        let api = api(&pool).await;
        let (contract, _, withdrawal) = api.partner_contract_and_load(100).await;
        let (_, sent) = upload(&api, &contract, &pdf(120)).await;
        let uri = format!(
            "/partner-contracts/{contract}/attachments/{}",
            id(&sent["data"])
        );
        api.ok(
            Method::PUT,
            &format!("/withdrawals/{withdrawal}/partner-contract"),
            Some(json!({ "partner_contract_id": contract, "current_partner_contract_id": null })),
        )
        .await;

        let (unknown, unknown_body) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "withdrawal_id": Uuid::now_v7() })),
            )
            .await;
        let named = api
            .ok(
                Method::PATCH,
                &uri,
                Some(json!({ "withdrawal_id": withdrawal })),
            )
            .await;
        let (again, _) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "withdrawal_id": withdrawal })),
            )
            .await;
        api.ok(
            Method::DELETE,
            &format!("/withdrawals/{withdrawal}/partner-contract?partner_contract_id={contract}"),
            None,
        )
        .await;
        let history = api
            .ok(Method::GET, &format!("/partner-contracts/{contract}"), None)
            .await["data"]["attachments"][0]
            .clone();
        let cleared = api
            .ok(Method::PATCH, &uri, Some(json!({ "withdrawal_id": null })))
            .await;
        let (bad_type, _) = api
            .owner(Method::PATCH, &uri, Some(json!({ "withdrawal_id": "x" })))
            .await;

        assert!(unknown.is_client_error(), "{unknown} {unknown_body}");
        assert!(!unknown.is_server_error());
        assert_eq!(named["data"]["withdrawal_id"], json!(withdrawal));
        assert_eq!(named["data"]["withdrawal_linked"], true);
        assert!(!again.is_server_error());
        assert_eq!(history["withdrawal_id"], json!(withdrawal), "{history}");
        assert_eq!(history["withdrawal_linked"], false, "{history}");
        assert!(cleared["data"]["withdrawal_id"].is_null());
        assert_eq!(bad_type, StatusCode::BAD_REQUEST);
    }

    #[sqlx::test(migrations = false)]
    async fn removing_the_contract_removes_its_files_and_deletes_their_objects(pool: PgPool) {
        let api = api(&pool).await;
        let (contract, _, _) = api.partner_contract_and_load(10).await;
        let (_, one) = upload(&api, &contract, &pdf(150)).await;
        let (_, two) = upload(&api, &contract, &pdf(151)).await;
        let objects_before = api.storage.keys().len();
        let version = api
            .ok(Method::GET, &format!("/partner-contracts/{contract}"), None)
            .await["data"]["version"]
            .as_i64()
            .unwrap();

        let (status, body) = api
            .owner(
                Method::DELETE,
                &format!("/partner-contracts/{contract}?version={version}"),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        for sent in [&one, &two] {
            let uri = format!(
                "/partner-contracts/{contract}/attachments/{}",
                id(&sent["data"])
            );
            let (gone, _) = fetch(&api, api.company_id, &uri).await;
            assert_eq!(gone, StatusCode::NOT_FOUND);
        }
        let marked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.partner_contract_attachments
             WHERE partner_contract_id = $1 AND removed_at IS NOT NULL",
        )
        .bind(Uuid::parse_str(&contract).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.partner_contract_attachments
             WHERE partner_contract_id = $1 AND removed_at IS NULL",
        )
        .bind(Uuid::parse_str(&contract).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((marked, open), (2, 0));
        assert!(objects_before >= 2);
        assert!(
            api.storage.deleted().len() >= 2,
            "the stored objects are deleted: {:?}",
            api.storage.deleted()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_contract_still_takes_files_but_a_read_only_member_cannot_upload(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let (contract, _, _) = api.partner_contract_and_load(10).await;
        let (_, sent) = upload(&api, &contract, &pdf(100)).await;
        api.ok(
            Method::POST,
            &format!("/partner-contracts/{contract}/close"),
            Some(json!({ "version": 0 })),
        )
        .await;

        let (late, late_body) = upload(&api, &contract, &pdf(101)).await;
        let request = Request::post(format!("/partner-contracts/{contract}/attachments"))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(form(&pdf(102))))
            .unwrap();
        let (read_only, _, _) = raw_as(
            &api,
            api.company_id,
            Some(&["partner_contract:read"]),
            request,
        )
        .await;
        let uri = format!(
            "/partner-contracts/{contract}/attachments/{}",
            id(&sent["data"])
        );
        let (still, bytes) = fetch(&api, api.company_id, &uri).await;

        // docs/partner-contracts.md: up to 10 files "on a closed contract too".
        assert_eq!(late, StatusCode::CREATED, "{late_body}");
        assert_eq!(read_only, StatusCode::FORBIDDEN);
        assert_eq!(still, StatusCode::OK);
        assert_eq!(bytes, pdf(100));
    }
}

#[sqlx::test(migrations = false)]
async fn a_settlement_is_no_longer_corrected_and_is_reversed_and_registered_again(pool: PgPool) {
    let api = api(&pool).await;
    let brasil = api
        .created(
            "/accounts",
            json!({ "name": "Banco do Brasil PF", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let sicredi = api
        .created(
            "/accounts",
            json!({ "name": "Sicredi PJ", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia de setembro",
                "category_id": energy,
                "installments": [{ "due_on": "2026-09-30", "amount": 50_000 }]
            }),
        )
        .await;
    let settlement = api
        .created(
            "/settlements",
            json!({
                "title_id": title["id"], "version": 0, "installment_number": 1,
                "account_id": brasil["id"], "amount": 48_000, "settled_on": "2026-09-25"
            }),
        )
        .await;
    let uri = format!("/settlements/{}", id(&settlement));

    let old_screen = json!({
        "version": 1, "amount": 50_000, "interest": 0, "discount": 0,
        "settled_on": "2026-10-03", "account_id": sicredi["id"], "card_id": null
    });
    let (status, _) = api
        .call(
            Some(&["settlement:create", "settlement:delete", "settlement:read"]),
            Method::PATCH,
            &uri,
            Some(old_screen.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for body in [old_screen, json!({ "amount": 48_000 }), json!({})] {
        let (status, body) = api.owner(Method::PATCH, &uri, Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"],
            json!({
                "code": "settlement_edit_ended",
                "message": "A baixa não é mais corrigida. Estorne com o motivo e registre outra."
            })
        );
    }
    let unknown = format!("/settlements/{}", Uuid::now_v7());
    assert_eq!(
        api.error(Method::PATCH, &unknown, Some(json!({}))).await,
        (StatusCode::NOT_FOUND, "not_found".to_string())
    );
    let kept = api.ok(Method::GET, &uri, None).await;
    assert_eq!(kept["data"]["amount"], 48_000);

    api.ok(Method::DELETE, &uri, reversal()).await;
    let title_uri = format!("/titles/{}", id(&title));
    let open = api.ok(Method::GET, &title_uri, None).await;
    assert_eq!(open["data"]["installments"][0]["open"], 50_000);
    api.created(
        "/settlements",
        json!({
            "title_id": title["id"], "installment_number": 1, "account_id": sicredi["id"],
            "amount": 50_000, "settled_on": "2026-10-03"
        }),
    )
    .await;
    let settled = api.ok(Method::GET, &title_uri, None).await;
    assert_eq!(settled["data"]["status"], "settled");
}

#[sqlx::test(migrations = false)]
async fn the_opening_of_an_account_with_transactions_is_corrected_by_the_owner_only(pool: PgPool) {
    let api = api(&pool).await;
    let sicredi = api
        .created(
            "/accounts",
            json!({ "name": "Sicredi PJ", "kind": "cash", "opening_balance": 81_200_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    api.created(
        "/transactions",
        json!({ "account_id": sicredi["id"], "direction": "out", "amount": 10_000, "occurred_on": "2026-10-10", "description": "Luz", "category_id": energy }),
    )
    .await;
    let uri = format!("/accounts/{}", id(&sicredi));

    let detail = api.ok(Method::GET, &uri, None).await;
    assert_eq!(detail["data"]["first_transaction_on"], "2026-10-10");
    assert_eq!(detail["data"]["has_transactions"], true);
    let list = api.ok(Method::GET, "/accounts", None).await;
    assert!(list["data"][0].get("first_transaction_on").is_none());

    let (status, body) = api
        .call(
            Some(&["account:update", "account:read"]),
            Method::PATCH,
            &uri,
            Some(json!({ "opening_balance": 43_700 })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        body["error"],
        json!({ "code": "forbidden", "message": "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos." })
    );
    let (status, body) = api
        .call(
            Some(&["account:update", "account:read"]),
            Method::PATCH,
            &uri,
            Some(json!({ "name": "Sicredi" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "opening_on": "2026-10-11" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        body["error"],
        json!({ "code": "account_has_transactions", "field": "opening_on", "message": "A data de abertura não pode ficar depois do primeiro lançamento (10/10/2026)." })
    );
    let (status, body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "kind": "bank", "bank": { "bank_code": "748", "branch": "0101", "number": "12345-6" } })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "kind");
    assert_eq!(body["error"]["code"], "account_has_transactions");

    let corrected = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "opening_balance": 43_700, "opening_on": "2026-10-10" })),
        )
        .await;
    assert_eq!(corrected["data"]["balance"], 33_700);
    assert_eq!(corrected["data"]["opening_on"], "2026-10-10");
    assert_eq!(corrected["data"]["first_transaction_on"], "2026-10-10");
    let statement = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={}", id(&sicredi)),
            None,
        )
        .await;
    assert_eq!(statement["data"][0]["balance_after"], 33_700);
}

#[sqlx::test(migrations = false)]
async fn a_transaction_and_a_transfer_are_corrected_in_place_through_patch(pool: PgPool) {
    let api = api(&pool).await;
    let sicredi = api
        .created(
            "/accounts",
            json!({ "name": "Sicredi PJ", "kind": "cash", "opening_balance": 100_000, "opening_on": "2026-01-01" }),
        )
        .await;
    let caixa = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let repair = api.category("Manutenção").await;
    let light = api
        .created(
            "/transactions",
            json!({ "account_id": sicredi["id"], "direction": "out", "amount": 85_000, "occurred_on": "2026-10-10", "description": "Conta de energia", "category_id": energy }),
        )
        .await;
    assert_eq!(light["version"], 0);
    let uri = format!("/transactions/{}", id(&light));

    let (status, code) = api
        .error(
            Method::PATCH,
            &uri,
            Some(json!({ "version": 0, "title_id": light["id"] })),
        )
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    let (status, code) = api
        .error(Method::PATCH, &uri, Some(json!({ "amount": 1 })))
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    let (status, _) = api
        .call(
            Some(&[
                "transaction:create",
                "transaction:delete",
                "transaction:read",
            ]),
            Method::PATCH,
            &uri,
            Some(json!({ "version": 0, "amount": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for money in [
        json!({ "version": 0, "direction": "in" }),
        json!({ "version": 0, "amount": 58_000, "description": "Conserto" }),
        json!({ "version": 0, "occurred_on": "2026-10-12" }),
        json!({ "version": 0, "account_id": caixa["id"] }),
    ] {
        let (status, body) = api.owner(Method::PATCH, &uri, Some(money)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"],
            json!({
                "code": "transaction_edit_ended",
                "message": "Conta, valor, data e entrada ou saída de um lançamento não são mais corrigidos. Estorne o lançamento e registre outro."
            })
        );
    }

    let corrected = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({
                "version": 0, "amount": 85_000, "occurred_on": "2026-10-10",
                "description": "Conserto do secador", "category_id": repair, "account_id": sicredi["id"]
            })),
        )
        .await;
    assert_eq!(corrected["data"]["id"], light["id"]);
    assert_eq!(corrected["data"]["version"], 1);
    assert_eq!(corrected["data"]["account_name"], "Sicredi PJ");
    assert_eq!(corrected["data"]["category_name"], "Manutenção");
    assert_eq!(corrected["data"]["balance_after"], 15_000);
    let (status, code) = api
        .error(
            Method::PATCH,
            &uri,
            Some(json!({ "version": 0, "amount": 1 })),
        )
        .await;
    assert_eq!((status, code.as_str()), (StatusCode::CONFLICT, "conflict"));

    let transfer = api
        .created(
            &format!("/accounts/{}/transfer", id(&sicredi)),
            json!({ "to_account_id": caixa["id"], "amount": 50_000, "occurred_on": "2026-10-10", "description": "Depósito" }),
        )
        .await;
    let incoming = transfer["incoming"]["id"].as_str().unwrap().to_string();
    let (status, body) = api
        .owner(
            Method::PATCH,
            &format!("/transactions/{incoming}"),
            Some(json!({ "version": 0, "from_account_id": caixa["id"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "transaction_edit_ended");
    let side = api
        .ok(
            Method::PATCH,
            &format!("/transactions/{incoming}"),
            Some(json!({ "version": 0, "amount": 50_000, "description": "Retirada" })),
        )
        .await;
    assert_eq!(side["data"]["description"], "Retirada");
    assert_eq!(side["data"]["counterpart_account_name"], "Sicredi PJ");
    assert_eq!(side["data"]["version"], 1);
    let accounts = api.ok(Method::GET, "/accounts", None).await;
    let balance = |name: &str| {
        accounts["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|account| account["name"] == name)
            .unwrap()["balance"]
            .clone()
    };
    assert_eq!(balance("Sicredi PJ"), 100_000 - 85_000 - 50_000);
    assert_eq!(balance("Caixa"), 50_000);
}

#[path = "card_account_qa_tests.rs"]
mod card_account_qa;

#[path = "removed_account_tests.rs"]
mod removed_accounts;

#[path = "company_withdrawal_tests.rs"]
mod company_withdrawals;

#[path = "card_tests.rs"]
mod card;

#[sqlx::test(migrations = false)]
async fn a_manual_salary_answers_what_it_did_to_the_automatic_launch_of_its_month(pool: PgPool) {
    let api = api(&pool).await;
    let jose = Uuid::now_v7();
    api.partners.set(api.company_id, jose, "José");
    api.partners.set_types(
        api.company_id,
        jose,
        &[shared_kernel::value_objects::PartnerType::Employee],
    );
    let salaries = api.category("Salários").await;
    let launch_id = Uuid::now_v7();
    api.deliver(&shared_kernel::events::EmployeeSalaryLaunchRequested {
        company_id: api.company_id,
        launch_id,
        partner_id: jose,
        reference_month: "2026-10-01".parse().unwrap(),
        amount: 250_000,
        due_on: "2026-10-07".parse().unwrap(),
        category_id: salaries.parse().unwrap(),
    })
    .await;
    let launched: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.employee_payments WHERE company_id = $1 AND origin_id = $2",
    )
    .bind(api.company_id)
    .bind(launch_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let request = |month: &str, kind: &str| {
        json!({
            "employee_id": jose, "kind": kind, "reference_month": month, "amount": 250_000,
            "category_id": salaries, "due_on": "2026-10-05"
        })
    };

    let (status, replaced) = api
        .owner(
            Method::POST,
            "/employee-payments",
            Some(request("2026-10", "salary")),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{replaced}");
    assert_eq!(
        replaced["salary_duplicate"],
        json!({
            "reference_month": "2026-10",
            "outcome": "canceled",
            "canceled_payment_ids": [launched],
        })
    );

    for body in [request("2026-10", "salary"), request("2026-10", "advance")] {
        let (status, answer) = api
            .owner(Method::POST, "/employee-payments", Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        assert!(answer.as_object().unwrap().contains_key("salary_duplicate"));
        assert_eq!(answer["salary_duplicate"], Value::Null);
    }
}

#[path = "qa_s1b_tests.rs"]
mod qa_s1b;

#[sqlx::test(migrations = false)]
async fn a_shareholders_withdrawal_is_fee_free_listed_by_its_mark_and_by_shareholders_with_fee(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let off = api.ok(Method::GET, "/finance/settings", None).await;
    let on = api
        .ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({
                "drying_cleaning_fee_per_sack": 150,
                "shareholder_ids": [api.producer],
                "shareholder_withdrawals_fee_free": true,
            })),
        )
        .await;
    let kept = api
        .ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_withdrawals_fee_free": null })),
        )
        .await;
    let not_a_boolean = api
        .error(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_withdrawals_fee_free": "sim" })),
        )
        .await;
    let (member, _) = api
        .call(
            Some(&["withdrawal:update"]),
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_withdrawals_fee_free": false })),
        )
        .await;
    let turned_off = api
        .ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_withdrawals_fee_free": false })),
        )
        .await;
    api.deliver(&api.movement(
        MovementKind::Exit,
        None,
        vec![(Some(api.producer), -300 * SACK)],
    ))
    .await;
    api.deliver(&api.movement(
        MovementKind::Exit,
        None,
        vec![(Some(api.buyer), -100 * SACK)],
    ))
    .await;

    let exempt = api
        .ok(Method::GET, "/withdrawals?fee_exemption=shareholder", None)
        .await;
    let none_with_fee = api
        .ok(Method::GET, "/withdrawals?shareholder_with_fee=true", None)
        .await;
    let all = api
        .ok(Method::GET, "/withdrawals?shareholder_with_fee=false", None)
        .await;
    let withdrawal = id(&exempt["data"][0]);
    api.ok(
        Method::PATCH,
        &format!("/withdrawals/{withdrawal}"),
        Some(json!({ "fee_per_sack": 150 })),
    )
    .await;
    let with_fee = api
        .ok(Method::GET, "/withdrawals?shareholder_with_fee=true", None)
        .await;
    let invalid = [
        "/withdrawals?fee_exemption=foo",
        "/withdrawals?fee_exemption=",
        "/withdrawals?shareholder_with_fee=sim",
    ];

    assert_eq!(off["data"]["shareholder_withdrawals_fee_free"], false);
    assert_eq!(on["data"]["shareholder_withdrawals_fee_free"], true);
    assert_eq!(kept["data"]["shareholder_withdrawals_fee_free"], true);
    assert_eq!(
        not_a_boolean,
        (StatusCode::BAD_REQUEST, "bad_request".to_string())
    );
    assert_eq!(member, StatusCode::FORBIDDEN);
    assert_eq!(
        turned_off["data"]["shareholder_withdrawals_fee_free"],
        false
    );
    assert_eq!(exempt["meta"]["total"], 1);
    assert_eq!(exempt["data"][0]["fee_exemption"], "shareholder");
    assert_eq!(exempt["data"][0]["status"], "priced");
    assert_eq!(exempt["data"][0]["charge"]["value"], 0);
    assert_eq!(exempt["data"][0]["title_id"], Value::Null);
    assert_eq!(none_with_fee["meta"]["total"], 0);
    assert_eq!(all["meta"]["total"], 2);
    assert!(
        all["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["fee_exemption"].is_null())
    );
    assert_eq!(with_fee["meta"]["total"], 1);
    assert_eq!(id(&with_fee["data"][0]), withdrawal);
    assert_eq!(with_fee["data"][0]["fee_exemption"], "shareholder");
    assert_eq!(with_fee["data"][0]["charge"]["value"], 45_000);
    assert_eq!(with_fee["data"][0]["title_status"], "open");
    for uri in invalid {
        assert_eq!(
            api.error(Method::GET, uri, None).await,
            (StatusCode::BAD_REQUEST, "bad_request".to_string()),
            "{uri}"
        );
    }
}

async fn seeded_mark(api: &Api, title: &str) -> String {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.shareholder_bill_marks
           (id, company_id, title_id, partner_id, marked_by, marked_at)
         VALUES ($1, $2, $3::uuid, $4, $5, now())",
    )
    .bind(id)
    .bind(api.company_id)
    .bind(title)
    .bind(api.producer)
    .bind(api.user_id)
    .execute(&api.pool)
    .await
    .unwrap();
    id.to_string()
}

struct ShareholderCase {
    api: Api,
    title: String,
}

async fn shareholder_case(pool: &PgPool) -> ShareholderCase {
    let api = api(pool).await;
    api.members.set(api.company_id, api.user_id, "Lauro");
    api.ok(
        Method::PATCH,
        "/finance/settings",
        Some(json!({ "shareholder_ids": [api.producer] })),
    )
    .await;
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        -3 * SACK,
    );
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let energy = api.category("Energia").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia de março",
                "category_id": energy,
                "installments": [{ "due_on": "2026-05-10", "amount": 30_000 }]
            }),
        )
        .await;
    api.created(
        "/settlements",
        json!({
            "title_id": title["id"], "version": 0, "installment_number": 1,
            "account_id": cash["id"], "amount": 30_000, "settled_on": "2026-04-12"
        }),
    )
    .await;
    ShareholderCase {
        title: id(&title),
        api,
    }
}

#[sqlx::test(migrations = false)]
async fn the_position_uses_the_personnel_description_without_payroll_read(pool: PgPool) {
    let ShareholderCase { api, title } = shareholder_case(&pool).await;
    seeded_mark(&api, &title).await;
    for (category, description, due_on) in [
        ("Energia", "Conta dele", "2026-05-10"),
        ("Impostos", "Guia dele", "2026-05-11"),
    ] {
        api.created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.producer, "description": description,
                "category_id": api.category(category).await,
                "installments": [{ "due_on": due_on, "amount": 1_000 }]
            }),
        )
        .await;
    }
    let uri = format!("/shareholder-positions/{}", api.producer);
    let read = async |granted: Option<&'static [&'static str]>| {
        let (status, body) = api.call(granted, Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    };
    let clerk: Option<&'static [&'static str]> = Some(&["shareholder_account:read"]);
    let before = read(clerk).await;
    assert_eq!(
        before["company_owes"]["open_payables"][0]["description"],
        "Conta dele"
    );

    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true
         WHERE company_id = $1 AND name = 'Energia'",
    )
    .bind(api.company_id)
    .execute(&pool)
    .await
    .unwrap();

    let mut expected = before.clone();
    let line = &mut expected["company_owes"]["open_payables"][0];
    line["description"] = json!("Pagamento de pessoal");
    line["category_name"] = Value::Null;
    let bill = &mut expected["shareholder_owes"]["paid_bills"]["items"][0];
    assert_eq!(bill["description"], "Energia de março");
    bill["description"] = json!("Pagamento de pessoal");
    bill["payee_id"] = Value::Null;
    bill["payee_name"] = Value::Null;
    assert_eq!(read(clerk).await, expected);
    assert_eq!(
        read(Some(&["shareholder_account:read", "payroll:read"])).await,
        before
    );
    assert_eq!(read(None).await, before);
}

#[sqlx::test(migrations = false)]
async fn the_shareholder_routes_price_mark_read_and_unmark_end_to_end(pool: PgPool) {
    let ShareholderCase { api, title } = shareholder_case(&pool).await;

    let price = api
        .created(
            "/shareholder-reference-prices",
            json!({ "partner_id": api.producer, "product_id": api.soybean, "price_per_sack": 6_000 }),
        )
        .await;
    let mark = seeded_mark(&api, &title).await;
    let again = api
        .error(
            Method::POST,
            "/shareholder-bill-marks",
            Some(json!({ "title_id": title, "partner_id": api.producer })),
        )
        .await;
    let list = api.ok(Method::GET, "/shareholder-positions", None).await;
    let detail = api
        .ok(
            Method::GET,
            &format!("/shareholder-positions/{}", api.producer),
            None,
        )
        .await;
    let title_detail = api.ok(Method::GET, &format!("/titles/{title}"), None).await;
    let unmarked = api
        .ok(
            Method::POST,
            &format!("/shareholder-bill-marks/{mark}/unmark"),
            Some(json!({ "reason": "Engano" })),
        )
        .await;
    let after = api
        .ok(
            Method::GET,
            &format!("/shareholder-positions/{}", api.producer),
            None,
        )
        .await;
    let title_after = api.ok(Method::GET, &format!("/titles/{title}"), None).await;

    assert_eq!(price["price_per_sack"], 6_000);
    assert_eq!(price["set_by_name"], "Lauro");
    assert_eq!(
        again,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "shareholder_bill_mark_closed".to_string()
        )
    );
    assert_eq!(list["data"].as_array().unwrap().len(), 1);
    assert_eq!(list["data"][0]["partner_name"], "João da Silva");
    assert_eq!(list["data"][0]["company_owes_total"], 0);
    assert_eq!(list["data"][0]["shareholder_owes_total"], 30_000 + 18_000);
    assert_eq!(list["data"][0]["net"], -(30_000 + 18_000));
    assert_eq!(list["data"][0]["grain_value_missing"], false);
    let owes = &detail["data"]["shareholder_owes"];
    assert_eq!(owes["paid_bills"]["total"], 30_000);
    assert_eq!(
        owes["paid_bills"]["items"][0]["payee_id"],
        json!(api.supplier)
    );
    assert_eq!(
        owes["paid_bills"]["items"][0]["payee_name"],
        "Posto Estrada"
    );
    assert_eq!(owes["paid_bills"]["items"][0]["paid_amount"], 30_000);
    assert_eq!(owes["grain_debts"]["items"][0]["quantity_grams"], 3 * SACK);
    assert_eq!(owes["grain_debts"]["items"][0]["reference_value"], 18_000);
    assert_eq!(owes["grain_debts"]["total_value"], 18_000);
    assert_eq!(detail["data"]["net"]["amount"], -48_000);
    assert_eq!(title_detail["data"]["shareholder_mark"]["id"], mark);
    assert_eq!(
        title_detail["data"]["shareholder_mark"]["partner_name"],
        "João da Silva"
    );
    assert_eq!(unmarked["data"]["unmark_reason"], "Engano");
    assert_eq!(after["data"]["shareholder_owes"]["paid_bills"]["total"], 0);
    assert_eq!(title_after["data"]["shareholder_mark"], Value::Null);
}

/// What another company owes this one for a payment made for it.
async fn owed_by_company(api: &Api, other: Uuid, amount: i64) {
    let payment = Uuid::now_v7();
    let title: Uuid = sqlx::query_scalar(
        "WITH title AS (
           INSERT INTO finance.titles
             (id, company_id, kind, description, category_id, origin, origin_id, created_at)
           SELECT gen_random_uuid(), $1, 'receivable', 'Acerto', id, 'intercompany_receivable', $2,
                  now()
           FROM finance.categories WHERE company_id = $1 AND kind = 'income' LIMIT 1
           RETURNING id)
         INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         SELECT id, $1, 1, '2026-05-10', $3, 0 FROM title RETURNING title_id",
    )
    .bind(api.company_id)
    .bind(payment)
    .bind(amount)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.intercompany_payments
           (id, expense_company_id, settlement_id, payable_title_id, account_company_id,
            account_id, transaction_id, receivable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at)
         VALUES ($1, $2, gen_random_uuid(), gen_random_uuid(), $3, gen_random_uuid(),
                 gen_random_uuid(), $4, 'Fazenda Exemplo', 'Cerealista Exemplo', 'Conta Exemplo',
                 'Acerto', $5, '2026-04-12', gen_random_uuid(), now())",
    )
    .bind(payment)
    .bind(other)
    .bind(api.company_id)
    .bind(title)
    .bind(amount)
    .execute(&api.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_position_shows_the_farms_debt_by_name_only_to_who_reads_both_companies(pool: PgPool) {
    let ShareholderCase { api, .. } = shareholder_case(&pool).await;
    let uri = format!("/shareholder-positions/{}", api.producer);
    let read = async |granted: Option<&'static [&'static str]>| {
        let (status, body) = api.call(granted, Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    };
    let before = read(None).await;
    let (his, unknown) = (Uuid::now_v7(), Uuid::now_v7());
    api.owners.farm(his, "Fazenda Exemplo", &[api.producer]);
    api.owners.farm(unknown, "Sítio Exemplo", &[]);
    sqlx::query(
        "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
    )
    .bind(his)
    .bind(api.producer)
    .execute(&api.pool)
    .await
    .unwrap();
    owed_by_company(&api, his, 125_000).await;
    owed_by_company(&api, unknown, 9_900).await;

    let hidden = read(None).await;
    api.owners.grant(his, api.user_id, "title:read");
    api.owners.grant(unknown, api.user_id, "title:read");
    let shown = read(None).await;
    let clerk = read(Some(&["shareholder_account:read"])).await;

    assert_eq!(before["farm_debts"], json!([]));
    assert_eq!(before["farms_not_linked"], json!([]));
    assert_eq!(hidden, before);
    let debts = json!([{ "farm_name": "Fazenda Exemplo", "open_amount": 125_000 }]);
    assert_eq!(shown["farm_debts"], debts);
    assert_eq!(
        shown["farms_not_linked"],
        json!([{ "farm_name": "Sítio Exemplo", "reason": "other_cpf" }])
    );
    assert_eq!(clerk, before);
    for block in ["company_owes", "shareholder_owes", "net"] {
        assert_eq!(shown[block], before[block], "{block}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_shareholder_routes_refuse_a_member_without_the_permissions(pool: PgPool) {
    let ShareholderCase { api, title } = shareholder_case(&pool).await;
    let partner = api.producer;
    let mark_body = json!({ "title_id": title, "partner_id": partner });
    let price_body =
        json!({ "partner_id": partner, "product_id": api.soybean, "price_per_sack": 6_000 });
    let read = ["shareholder_account:read"];
    let post_without_title = ["shareholder_account:read", "shareholder_account:post"];
    let post_without_read = ["shareholder_account:post", "title:read"];
    let all = [
        "shareholder_account:read",
        "shareholder_account:post",
        "title:read",
    ];
    let position = format!("/shareholder-positions/{partner}");
    let mut statuses = Vec::new();

    for granted in [&[][..], &["title:read", "settlement:read"][..]] {
        for (method, uri, body) in [
            (Method::GET, "/shareholder-positions", None),
            (Method::GET, position.as_str(), None),
            (
                Method::POST,
                "/shareholder-reference-prices",
                Some(price_body.clone()),
            ),
            (
                Method::POST,
                "/shareholder-bill-marks",
                Some(mark_body.clone()),
            ),
        ] {
            statuses.push(api.call(Some(granted), method, uri, body).await.0);
        }
    }
    let reader_list = api
        .call(Some(&read), Method::GET, "/shareholder-positions", None)
        .await;
    let reader_get = api.call(Some(&read), Method::GET, &position, None).await;
    let reader_price = api
        .call(
            Some(&all),
            Method::POST,
            "/shareholder-reference-prices",
            Some(price_body.clone()),
        )
        .await;
    let reader_mark = api
        .call(
            Some(&read),
            Method::POST,
            "/shareholder-bill-marks",
            Some(mark_body.clone()),
        )
        .await;
    let no_title_read = api
        .call(
            Some(&post_without_title),
            Method::POST,
            "/shareholder-bill-marks",
            Some(mark_body.clone()),
        )
        .await;
    let no_read = api
        .call(
            Some(&post_without_read),
            Method::POST,
            "/shareholder-bill-marks",
            Some(mark_body.clone()),
        )
        .await;
    let title_reader = api
        .call(
            Some(&["title:read"]),
            Method::GET,
            &format!("/titles/{title}"),
            None,
        )
        .await;
    let marker = api
        .call(
            Some(&all),
            Method::POST,
            "/shareholder-bill-marks",
            Some(mark_body.clone()),
        )
        .await;
    let mark_id = seeded_mark(&api, &title).await;
    let unmark_path = format!("/shareholder-bill-marks/{mark_id}/unmark");
    let unmark_reader = api
        .call(
            Some(&read),
            Method::POST,
            &unmark_path,
            Some(json!({ "reason": "Engano" })),
        )
        .await;
    let reader_title = api
        .call(
            Some(&["title:read", "shareholder_account:read"]),
            Method::GET,
            &format!("/titles/{title}"),
            None,
        )
        .await;
    let title_only = api
        .call(
            Some(&["title:read"]),
            Method::GET,
            &format!("/titles/{title}"),
            None,
        )
        .await;

    assert!(
        statuses
            .iter()
            .all(|status| *status == StatusCode::FORBIDDEN)
    );
    assert_eq!(reader_list.0, StatusCode::OK);
    assert_eq!(reader_get.0, StatusCode::OK);
    assert_eq!(reader_price.0, StatusCode::FORBIDDEN);
    assert_eq!(reader_mark.0, StatusCode::FORBIDDEN);
    assert_eq!(no_title_read.0, StatusCode::FORBIDDEN);
    assert_eq!(no_read.0, StatusCode::FORBIDDEN);
    assert_eq!(title_reader.1["data"]["shareholder_mark"], Value::Null);
    assert_eq!(marker.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", marker.1);
    assert_eq!(unmark_reader.0, StatusCode::FORBIDDEN);
    assert_eq!(reader_title.1["data"]["shareholder_mark"]["id"], mark_id);
    assert_eq!(title_only.1["data"]["shareholder_mark"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_shareholder_routes_answer_the_documented_errors(pool: PgPool) {
    let ShareholderCase { api, title } = shareholder_case(&pool).await;
    let stranger = Uuid::now_v7();
    let price = |partner: Uuid, product: Uuid, amount: i64| json!({ "partner_id": partner, "product_id": product, "price_per_sack": amount });
    let post = |uri: &'static str, body: Value| (Method::POST, uri.to_string(), Some(body));
    let cases = [
        (
            post(
                "/shareholder-reference-prices",
                price(api.producer, api.soybean, 0),
            ),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
        ),
        (
            post(
                "/shareholder-reference-prices",
                price(api.producer, api.soybean, -1),
            ),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
        ),
        (
            post(
                "/shareholder-reference-prices",
                price(api.producer, api.soybean, i64::MAX),
            ),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
        ),
        (
            post(
                "/shareholder-reference-prices",
                price(api.buyer, api.soybean, 6_000),
            ),
            (StatusCode::UNPROCESSABLE_ENTITY, "not_a_shareholder"),
        ),
        (
            post(
                "/shareholder-reference-prices",
                price(stranger, api.soybean, 6_000),
            ),
            (StatusCode::UNPROCESSABLE_ENTITY, "not_a_shareholder"),
        ),
        (
            post(
                "/shareholder-reference-prices",
                price(api.producer, stranger, 6_000),
            ),
            (StatusCode::NOT_FOUND, "not_found"),
        ),
        (
            post(
                "/shareholder-reference-prices",
                price(api.producer, api.diesel, 6_000),
            ),
            (StatusCode::UNPROCESSABLE_ENTITY, "product_not_grain"),
        ),
        (
            post(
                "/shareholder-reference-prices",
                json!({ "partner_id": api.producer, "product_id": api.soybean,
                        "price_per_sack": 6_000, "extra": 1 }),
            ),
            (StatusCode::BAD_REQUEST, "bad_request"),
        ),
        (
            post(
                "/shareholder-bill-marks",
                json!({ "title_id": title, "partner_id": api.producer }),
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "shareholder_bill_mark_closed",
            ),
        ),
        (
            post(
                "/shareholder-bill-marks",
                json!({ "title_id": title, "partner_id": api.producer, "extra": 1 }),
            ),
            (StatusCode::BAD_REQUEST, "bad_request"),
        ),
        (
            post(
                "/shareholder-bill-marks",
                json!({ "partner_id": api.producer }),
            ),
            (StatusCode::BAD_REQUEST, "bad_request"),
        ),
        (
            (
                Method::GET,
                format!("/shareholder-positions/{}", api.buyer),
                None,
            ),
            (StatusCode::NOT_FOUND, "not_found"),
        ),
        (
            (
                Method::GET,
                "/shareholder-positions/not-a-uuid".to_string(),
                None,
            ),
            (StatusCode::BAD_REQUEST, "bad_request"),
        ),
        (
            (
                Method::POST,
                format!("/shareholder-bill-marks/{}/unmark", Uuid::now_v7()),
                Some(json!({ "reason": "Engano" })),
            ),
            (StatusCode::NOT_FOUND, "not_found"),
        ),
    ];

    for ((method, uri, body), (status, code)) in cases {
        assert_eq!(
            api.error(method.clone(), &uri, body).await,
            (status, code.to_string()),
            "{method} {uri}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_live_mark_refuses_the_title_purge_over_http_and_keeps_the_title(pool: PgPool) {
    let ShareholderCase { api, title } = shareholder_case(&pool).await;
    let mark = seeded_mark(&api, &title).await;
    let purge = format!("/titles/{title}/purge");
    let listed = api.ok(Method::GET, "/settlements", None).await;
    let settlement = id(&listed["data"][0]);
    let (with_settlement, _) = api.owner(Method::POST, &purge, None).await;
    api.ok(
        Method::DELETE,
        &format!("/settlements/{settlement}"),
        reversal(),
    )
    .await;

    let (status, body) = api.owner(Method::POST, &purge, None).await;
    let (still_there, _) = api
        .owner(Method::GET, &format!("/titles/{title}"), None)
        .await;
    api.ok(
        Method::POST,
        &format!("/shareholder-bill-marks/{mark}/unmark"),
        Some(json!({ "reason": "Engano" })),
    )
    .await;
    let (purged, _) = api.owner(Method::POST, &purge, None).await;

    assert_eq!(with_settlement, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "title_has_shareholder_mark");
    assert_eq!(
        body["error"]["message"],
        "Esta conta está marcada como paga em nome de um sócio. Desmarque antes de excluir definitivamente."
    );
    assert_eq!(still_there, StatusCode::OK);
    assert!(purged.is_success(), "{purged}");
}

#[sqlx::test(migrations = false)]
async fn unmarking_over_http_needs_a_reason_and_leaves_the_mark_live(pool: PgPool) {
    let ShareholderCase { api, title } = shareholder_case(&pool).await;
    let mark = seeded_mark(&api, &title).await;
    let uri = format!("/shareholder-bill-marks/{mark}/unmark");
    let too_long = "x".repeat(201);

    let blank = api
        .error(Method::POST, &uri, Some(json!({ "reason": "   " })))
        .await;
    let long = api
        .error(Method::POST, &uri, Some(json!({ "reason": too_long })))
        .await;
    let control = api
        .error(Method::POST, &uri, Some(json!({ "reason": "a\u{7}b" })))
        .await;
    let missing = api.error(Method::POST, &uri, Some(json!({}))).await;
    let detail = api
        .ok(
            Method::GET,
            &format!("/shareholder-positions/{}", api.producer),
            None,
        )
        .await;
    api.ok(Method::POST, &uri, Some(json!({ "reason": "Engano" })))
        .await;
    let twice = api
        .error(Method::POST, &uri, Some(json!({ "reason": "Engano" })))
        .await;

    assert_eq!(
        blank,
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid".to_string())
    );
    assert_eq!(
        long,
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid".to_string())
    );
    assert_eq!(
        control,
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid".to_string())
    );
    assert_eq!(
        missing,
        (StatusCode::BAD_REQUEST, "bad_request".to_string())
    );
    assert_eq!(
        detail["data"]["shareholder_owes"]["paid_bills"]["total"],
        30_000
    );
    assert_eq!(twice, (StatusCode::NOT_FOUND, "not_found".to_string()));
}

#[sqlx::test(migrations = false)]
async fn the_updates_answer_warnings_and_the_category_detail_its_forgiven_payables(pool: PgPool) {
    let api = api(&pool).await;
    let energy = api.category("Energia").await;
    let fuel = api.category("Combustível").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia",
                "category_id": energy, "installments": [{ "due_on": "2026-03-10", "amount": 30_000 }]
            }),
        )
        .await;

    let moved = api
        .ok(
            Method::PATCH,
            &format!("/titles/{}", id(&title)),
            Some(json!({ "category_id": fuel })),
        )
        .await;
    let detail = api
        .ok(Method::GET, &format!("/categories/{energy}"), None)
        .await;
    let (status, hidden) = api
        .call(
            Some(&["category:read"]),
            Method::GET,
            &format!("/categories/{energy}"),
            None,
        )
        .await;
    let toggled = api
        .ok(
            Method::PATCH,
            &format!("/categories/{energy}"),
            Some(json!({ "is_payroll": true })),
        )
        .await;

    assert_eq!(moved["data"]["category_id"], json!(fuel));
    assert_eq!(moved["data"]["warnings"], json!([]));
    assert_eq!(
        detail["data"]["forgiven_payables"],
        json!({ "count": 0, "amount": 0 })
    );
    assert_eq!(status, StatusCode::OK);
    assert!(hidden["data"]["forgiven_payables"].is_null());
    assert!(hidden["data"].get("forgiven_payables").is_some());
    assert_eq!(toggled["data"]["is_payroll"], true);
    assert_eq!(toggled["data"]["warnings"], json!([]));
}

mod qa_period_lock {
    use super::*;

    const ACCOUNT_CLOSE: &str = "INSERT INTO finance.account_period_closes
       (id, company_id, account_id, month, closed_by, closed_at, system_balance, compared_balance,
        compared_source, matched_lines)
     VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid(), now(), 0, 0, 'counted', 0)";
    const MONTH_CLOSE: &str = "INSERT INTO finance.month_closes
       (id, company_id, month, closed_by, closed_at, close_cause)
     VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')";

    fn on(text: &str) -> chrono::NaiveDate {
        text.parse().unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_account_answers_422_with_its_scope_month_and_account(pool: PgPool) {
        let api = api(&pool).await;
        let cash = api
            .created(
                "/accounts",
                json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
            )
            .await;
        let energy = api.category("Energia").await;
        sqlx::query(ACCOUNT_CLOSE)
            .bind(api.company_id)
            .bind(Uuid::parse_str(cash["id"].as_str().unwrap()).unwrap())
            .bind(on("2026-03-01"))
            .execute(&pool)
            .await
            .unwrap();

        let (status, body) = api
            .owner(
                Method::POST,
                "/transactions",
                Some(json!({ "account_id": cash["id"], "direction": "out", "amount": 1_000, "occurred_on": "2026-02-10", "description": "Luz", "category_id": energy })),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(
            body["error"],
            json!({
                "code": "period_closed",
                "message": "A conta Caixa está fechada em 02/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
                "scope": "account",
                "month": "2026-02",
                "account_id": cash["id"],
            })
        );
        let (status, body) = api
            .owner(
                Method::PATCH,
                &format!("/accounts/{}", id(&cash)),
                Some(json!({ "opening_balance": 5 })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(
            body["error"]["message"],
            "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura."
        );
        assert_eq!(body["error"]["scope"], "account");
        assert_eq!(body["error"]["month"], "2026-03");
        assert_eq!(body["error"]["account_id"], cash["id"]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_new_account_in_a_closed_month_answers_422_with_the_month_scope(pool: PgPool) {
        let api = api(&pool).await;
        sqlx::query(MONTH_CLOSE)
            .bind(api.company_id)
            .bind(on("2026-03-01"))
            .execute(&pool)
            .await
            .unwrap();

        let (status, body) = api
            .owner(
                Method::POST,
                "/accounts",
                Some(json!({ "name": "Nova", "kind": "cash", "opening_balance": 0, "opening_on": "2026-02-01" })),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(
            body["error"],
            json!({
                "code": "period_closed",
                "message": "O mês 03/2026 está fechado no financeiro. Escolha uma data de um mês aberto.",
                "scope": "month",
                "month": "2026-03",
            })
        );
        let (status, _) = api
            .owner(
                Method::POST,
                "/accounts",
                Some(json!({ "name": "Nova", "kind": "cash", "opening_balance": 0, "opening_on": "2026-04-01" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    #[sqlx::test(migrations = false)]
    async fn an_opening_date_far_in_the_past_is_never_a_server_error(pool: PgPool) {
        let api = api(&pool).await;
        for opening_on in ["1990-01-01", "1900-01-01", "0001-01-01"] {
            let (status, body) = api
                .owner(
                    Method::POST,
                    "/accounts",
                    Some(json!({ "name": format!("Antiga {opening_on}"), "kind": "cash", "opening_balance": 0, "opening_on": opening_on })),
                )
                .await;
            assert!(!status.is_server_error(), "{opening_on}: {status} {body}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_account_reads_carry_the_close_settings_and_the_last_closed_month(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api
        .created(
            "/accounts",
            json!({
                "name": "Sicredi", "kind": "bank", "opening_balance": 0, "opening_on": "2026-01-01",
                "bank": { "bank_code": "748", "branch": "0101", "number": "23456-7" }
            }),
        )
        .await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    assert_eq!(bank["statement_mode"], "with_statement");
    assert_eq!(cash["statement_mode"], "without_statement");
    assert_eq!(
        (
            &bank["first_close_month"],
            &bank["last_closed_month"],
            &bank["close_settings_version"]
        ),
        (&Value::Null, &Value::Null, &json!(0))
    );
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, first_close_month, version, updated_by,
            updated_at)
         VALUES ($1, $2, 'without_statement', '2026-07-01', 3, gen_random_uuid(), now())",
    )
    .bind(Uuid::parse_str(&id(&bank)).unwrap())
    .bind(api.company_id)
    .execute(&api.pool)
    .await
    .unwrap();
    for (month, reopened) in [
        ("2026-07-01", false),
        ("2026-08-01", false),
        ("2026-09-01", true),
    ] {
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines, reopened_by, reopened_at,
                reopen_reason, reopen_cause)
             VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid(), now(), 0, 0, 'counted', 0,
                     CASE WHEN $4 THEN gen_random_uuid() END, CASE WHEN $4 THEN now() END,
                     CASE WHEN $4 THEN 'Nota de setembro atrasada.' END,
                     CASE WHEN $4 THEN 'account' END)",
        )
        .bind(api.company_id)
        .bind(Uuid::parse_str(&id(&bank)).unwrap())
        .bind(crate::application::usecases::fixtures::date(month))
        .bind(reopened)
        .execute(&api.pool)
        .await
        .unwrap();
    }

    let list = api.ok(Method::GET, "/accounts", None).await;
    let detail = api
        .ok(Method::GET, &format!("/accounts/{}", id(&bank)), None)
        .await;
    let renamed = api
        .ok(
            Method::PATCH,
            &format!("/accounts/{}", id(&bank)),
            Some(json!({ "name": "Sicredi Magno" })),
        )
        .await;

    let listed = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|account| account["id"] == bank["id"])
        .unwrap();
    for read in [listed, &detail["data"], &renamed["data"]] {
        assert_eq!(read["statement_mode"], "without_statement", "{read}");
        assert_eq!(read["first_close_month"], "2026-07");
        assert_eq!(read["last_closed_month"], "2026-08");
        assert_eq!(read["close_settings_version"], 3);
    }
    let other = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|account| account["id"] == cash["id"])
        .unwrap();
    assert_eq!(other["last_closed_month"], Value::Null);
    assert_eq!(other["close_settings_version"], 0);
}

#[sqlx::test(migrations = false)]
async fn another_company_s_settings_and_closes_never_reach_an_account_read(pool: PgPool) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let other = Uuid::now_v7();
    let account_id = Uuid::parse_str(&id(&cash)).unwrap();
    let joined = sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, first_close_month, version, updated_by,
            updated_at)
         VALUES ($1, $2, 'without_statement', '2026-07-01', 5, gen_random_uuid(), now())",
    )
    .bind(account_id)
    .bind(other)
    .execute(&api.pool)
    .await;
    assert!(
        joined.is_err(),
        "a settings row must belong to the account's company"
    );

    let detail = api
        .ok(Method::GET, &format!("/accounts/{}", id(&cash)), None)
        .await;

    assert_eq!(detail["data"]["close_settings_version"], 0);
    assert_eq!(detail["data"]["first_close_month"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn changing_the_kind_answers_the_statement_mode_of_the_new_kind(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api
        .created(
            "/accounts",
            json!({
                "name": "Sicredi", "kind": "bank", "opening_balance": 0, "opening_on": "2026-01-01",
                "bank": { "bank_code": "748", "branch": "0101", "number": "23456-7" }
            }),
        )
        .await;
    assert_eq!(bank["statement_mode"], "with_statement");

    let changed = api
        .ok(
            Method::PATCH,
            &format!("/accounts/{}", id(&bank)),
            Some(json!({ "kind": "cash", "bank": null })),
        )
        .await;
    let read = api
        .ok(Method::GET, &format!("/accounts/{}", id(&bank)), None)
        .await;

    assert_eq!(read["data"]["kind"], "cash");
    assert_eq!(read["data"]["statement_mode"], "without_statement");
    assert_eq!(
        changed["data"]["statement_mode"], read["data"]["statement_mode"],
        "the PATCH answer must agree with the GET after a kind change"
    );
}

#[path = "card_bill_tests.rs"]
mod card_bill_tests;

#[path = "cash_forecast_tests.rs"]
mod cash_forecast_tests;

#[sqlx::test(migrations = false)]
async fn an_expense_answers_its_purchase_request_with_the_number_and_an_update_never_takes_it(
    pool: PgPool,
) {
    use crate::application::ports::purchase_request_directory::PurchaseRequestInfo;

    let api = api(&pool).await;
    let requests = [
        ("012/2026", "bought"),
        ("013/2026", "bought"),
        ("014/2026", "approved"),
    ]
    .map(|(number, status)| {
        let id = Uuid::now_v7();
        api.purchase_requests.set(
            api.company_id,
            PurchaseRequestInfo {
                id,
                number: number.to_string(),
                status: status.to_string(),
                item: "Cimento".to_string(),
                version: 3,
            },
        );
        id
    });
    let energy = api.category("Energia").await;
    let title = |kind: &str, category: &str, request: Uuid| {
        json!({
            "kind": kind, "partner_id": api.supplier, "description": "Cimento",
            "category_id": category, "purchase_request_id": request, "confirm_duplicate": true,
            "installments": [{ "due_on": "2026-04-10", "amount": 50_000 }]
        })
    };
    let supplies = |request: Uuid| {
        json!({
            "supplier_id": api.supplier, "purchased_on": "2026-03-10", "category_id": energy,
            "purchase_request_id": request,
            "items": [{ "product_id": api.diesel, "quantity": 1_000, "cost": 50_000 }],
            "installments": [{ "due_on": "2026-04-10", "amount": 50_000 }]
        })
    };

    let payable = api
        .created("/titles", title("payable", &energy, requests[0]))
        .await;
    let purchase = api.created("/input-purchases", supplies(requests[1])).await;

    for (path, created, request, number) in [
        ("/titles", &payable, requests[0], "012/2026"),
        ("/input-purchases", &purchase, requests[1], "013/2026"),
    ] {
        let read = api
            .ok(Method::GET, &format!("{path}/{}", id(created)), None)
            .await["data"]
            .clone();
        let listed = api.ok(Method::GET, path, None).await["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == created["id"])
            .unwrap()
            .clone();
        for answer in [created, &read, &listed] {
            assert_eq!(answer["purchase_request_id"], json!(request), "{path}");
            assert_eq!(answer["purchase_request_number"], number, "{path}");
        }
    }

    let income = api.category("Outras receitas").await;
    let receivable = title("receivable", &income, requests[0]);
    let stale = |mut body: serde_json::Value| {
        body["purchase_request_version"] = json!(2);
        body
    };
    for (path, body, status, code) in [
        ("/titles", receivable, 422, "invalid"),
        (
            "/titles",
            title("payable", &energy, requests[1]),
            422,
            "purchase_request_has_expense",
        ),
        (
            "/input-purchases",
            supplies(requests[0]),
            422,
            "purchase_request_has_expense",
        ),
        (
            "/titles",
            title("payable", &energy, requests[2]),
            422,
            "purchase_request_not_bought",
        ),
        (
            "/input-purchases",
            supplies(requests[2]),
            422,
            "purchase_request_not_bought",
        ),
        (
            "/titles",
            stale(title("payable", &energy, requests[0])),
            422,
            "purchase_request_changed",
        ),
        (
            "/input-purchases",
            stale(supplies(requests[1])),
            422,
            "purchase_request_changed",
        ),
        (
            "/titles",
            title("payable", &energy, Uuid::now_v7()),
            404,
            "not_found",
        ),
        (
            "/input-purchases",
            supplies(Uuid::now_v7()),
            404,
            "not_found",
        ),
    ] {
        let (answered, body) = api.owner(Method::POST, path, Some(body)).await;
        assert_eq!(answered.as_u16(), status, "{path} {body}");
        assert_eq!(body["error"]["code"], code, "{path} {body}");
    }

    let (status, code) = api
        .error(
            Method::PATCH,
            &format!("/titles/{}", id(&payable)),
            Some(json!({ "purchase_request_id": requests[1] })),
        )
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
}

#[sqlx::test(migrations = false)]
async fn a_patch_never_moves_the_payable_of_a_purchase_request_to_a_payroll_category(pool: PgPool) {
    use crate::application::ports::purchase_request_directory::PurchaseRequestInfo;

    let api = api(&pool).await;
    let request = Uuid::now_v7();
    api.purchase_requests.set(
        api.company_id,
        PurchaseRequestInfo {
            id: request,
            number: "012/2026".to_string(),
            status: "bought".to_string(),
            item: "Cimento".to_string(),
            version: 3,
        },
    );
    let energy = api.category("Energia").await;
    let salaries = api.category("Salários").await;
    api.ok(
        Method::PATCH,
        &format!("/categories/{salaries}"),
        Some(json!({ "is_payroll": true })),
    )
    .await;
    let payable = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Cimento",
                "category_id": energy, "purchase_request_id": request,
                "installments": [{ "due_on": "2026-04-10", "amount": 50_000 }]
            }),
        )
        .await;
    let path = format!("/titles/{}", id(&payable));

    let (status, answer) = api
        .owner(
            Method::PATCH,
            &path,
            Some(json!({ "category_id": salaries })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["code"], "invalid", "{answer}");
    assert_eq!(answer["error"]["field"], "category_id", "{answer}");
    assert_eq!(
        answer["error"]["message"],
        "Uma conta da folha de pagamento não pode ser a despesa de um pedido de compra."
    );
    let kept = api.ok(Method::GET, &path, None).await;
    assert_eq!(kept["data"]["category_id"], json!(energy));
}

#[sqlx::test(migrations = false)]
async fn a_contract_by_quantity_becomes_one_by_value_and_is_answered_in_reais(pool: PgPool) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "sale",
            100,
            json!({ "pricing": "fixed", "price_per_sack": 6_500, "payment_modality": "on_delivery" }),
        )
        .await;
    for field in ["agreed_value", "delivered_value", "missing_value"] {
        assert_eq!(contract.get(field), Some(&Value::Null), "{field}");
    }
    let path = format!("/contracts/{}", id(&contract));
    api.ok(
        Method::PATCH,
        &path,
        Some(json!({
            "agreed_value": 10_000_000, "pricing": "board_price", "price_per_sack": null,
            "premium": 150
        })),
    )
    .await;

    let found = api.ok(Method::GET, &path, None).await;
    let listed = api.ok(Method::GET, "/contracts", None).await;
    for data in [&found["data"], &listed["data"][0]] {
        assert_eq!(data["quantity"], Value::Null);
        assert_eq!(data["missing"], Value::Null);
        assert_eq!(data["pricing"], "board_price");
        assert_eq!(data["price_per_sack"], Value::Null);
        assert_eq!(data["premium"], 150);
        assert_eq!(data["agreed_value"], 10_000_000);
        assert_eq!(data["delivered_value"], 0);
        assert_eq!(data["missing_value"], 10_000_000);
        assert_eq!(data["unpriced_delivered"], 0);
    }
    let left = json!({ "contracts": 1, "value": 10_000_000 });
    let nothing = json!({ "contracts": 0, "value": 0 });
    let grain_merchant = shared_kernel::value_objects::CompanyKind::GrainMerchant;
    let (status, totals) = totals_call(&api, None, Some(grain_merchant), "").await;
    assert_eq!(status, StatusCode::OK, "{totals}");
    let open = &totals["groups"][0]["products"][0]["open"];
    assert_eq!(open["sale"]["by_value"], left);
    assert_eq!(open["sale"]["to_move"]["quantity"], 0);
    assert_eq!(open["purchase"]["by_value"], nothing);
    let position = api
        .ok(
            Method::GET,
            &format!(
                "/finance/reports/harvest-position?harvest_id={}",
                api.harvest
            ),
            None,
        )
        .await;
    let product = &position["data"]["products"][0];
    assert_eq!(product["to_deliver_by_value"], left);
    assert_eq!(product["to_receive_by_value"], nothing);
    assert_eq!(product["to_deliver"], 0);

    let fixed = json!({ "pricing": "fixed", "price_per_sack": 6_500 });
    let (status, premium_left) = api.owner(Method::PATCH, &path, Some(fixed.clone())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{premium_left}");
    assert_eq!(premium_left["error"]["field"], "premium");
    let mut without_premium = fixed;
    without_premium["premium"] = Value::Null;
    let changed = api.ok(Method::PATCH, &path, Some(without_premium)).await;
    assert_eq!(changed["data"]["price_per_sack"], 6_500);
    assert_eq!(changed["data"]["premium"], Value::Null);
    assert_eq!(changed["data"]["agreed_value"], 10_000_000);

    for (terms, field) in [
        (
            json!({ "quantity": SACK, "agreed_value": 10_000_000, "pricing": "fixed", "price_per_sack": 6_500 }),
            "agreed_value",
        ),
        (
            json!({ "quantity": null, "pricing": "fixed", "price_per_sack": 6_500 }),
            "agreed_value",
        ),
        (
            json!({ "quantity": SACK, "pricing": "board_price", "premium": 150 }),
            "pricing",
        ),
        (
            json!({ "quantity": null, "agreed_value": 10_000_000, "pricing": "to_be_fixed" }),
            "pricing",
        ),
    ] {
        let mut body = json!({
            "kind": "sale", "partner_id": api.buyer, "product_id": api.soybean,
            "harvest_id": api.harvest, "payment_modality": "on_delivery",
            "delivery_from": "2026-01-01", "delivery_until": "2026-06-30"
        });
        for (key, value) in terms.as_object().unwrap() {
            body[key] = value.clone();
        }
        let (status, refused) = api.owner(Method::POST, "/contracts", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{terms}");
        assert_eq!(refused["error"]["code"], "invalid", "{terms}");
        assert_eq!(refused["error"]["field"], field, "{terms}");
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.contracts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 1);
}

#[sqlx::test(migrations = false)]
async fn a_contract_by_value_goes_from_the_registration_to_the_first_load_and_the_closing(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let by_value = json!({
        "quantity": null, "agreed_value": 10_000_000, "pricing": "fixed", "price_per_sack": 6_500,
        "payment_modality": "on_delivery"
    });
    let sale = api.contract("sale", 1, by_value.clone()).await;
    api.contract("purchase", 1, by_value).await;
    let path = format!("/contracts/{}", id(&sale));
    let preview_path = format!("/harvest-closings/preview?harvest_id={}", api.harvest);
    let whole = json!({ "contracts": 1, "value": 10_000_000 });

    let preview = api.ok(Method::GET, &preview_path, None).await;
    let product = &preview["data"]["products"][0];
    assert_eq!(product["to_deliver"], 0);
    assert_eq!(product["to_deliver_by_value"], whole);
    assert_eq!(product["to_receive"], 0);
    assert_eq!(product["to_receive_by_value"], whole);

    api.deliver_exit(300, &sale).await;

    let loaded = api.ok(Method::GET, &path, None).await;
    assert_eq!(loaded["data"]["delivered"], 300 * SACK);
    assert_eq!(loaded["data"]["delivered_value"], 1_950_000);
    assert_eq!(loaded["data"]["missing_value"], 8_050_000);
    let preview = api.ok(Method::GET, &preview_path, None).await;
    assert_eq!(
        preview["data"]["products"][0]["to_deliver_by_value"],
        json!({ "contracts": 1, "value": 8_050_000 })
    );

    let closed = api.ok(Method::POST, &format!("{path}/close"), None).await;

    assert_eq!(closed["data"]["missing_value"], 8_050_000);
    assert_eq!(closed["data"]["shortfall"], Value::Null);
    let preview = api.ok(Method::GET, &preview_path, None).await;
    let product = &preview["data"]["products"][0];
    assert_eq!(
        product["to_deliver_by_value"],
        json!({ "contracts": 0, "value": 0 })
    );
    assert_eq!(product["to_receive_by_value"], whole);
}

#[sqlx::test(migrations = false)]
async fn a_sale_is_split_by_put_with_line_paths_and_suggested_in_contract_order(pool: PgPool) {
    let api = api(&pool).await;
    let first = api
        .contract(
            "sale",
            100,
            json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let second = api
        .contract(
            "sale",
            1_000,
            json!({ "pricing": "fixed", "price_per_sack": 12_200, "payment_modality": "term", "payment_term_days": 30 }),
        )
        .await;
    let exit = MovementRegistered {
        counterparty_id: Some(api.buyer),
        ..api.movement(MovementKind::Exit, None, vec![(None, -300 * SACK)])
    };
    api.deliver(&exit).await;
    let sales = api
        .ok(
            Method::GET,
            &format!("/sales?movement_id={}", exit.movement_id),
            None,
        )
        .await;
    let sale = &sales["data"][0];
    let path = format!("/sales/{}/allocations", id(sale));

    let suggestion = api
        .ok(
            Method::GET,
            &format!("/sales/{}/allocation-suggestion", id(sale)),
            None,
        )
        .await;
    assert_eq!(
        suggestion["data"]["candidates"][0]["contract_id"],
        first["id"]
    );
    assert_eq!(suggestion["data"]["candidates"][0]["remaining"], 100 * SACK);
    assert_eq!(
        suggestion["data"]["candidates"][1]["payment_modality"],
        "term"
    );
    assert_eq!(suggestion["data"]["candidates"][1]["has_brokerage"], false);
    assert_eq!(
        suggestion["data"]["lines"],
        json!([
            { "contract_id": first["id"], "quantity": 100 * SACK },
            { "contract_id": second["id"], "quantity": 200 * SACK },
        ])
    );

    let (status, over) = api
        .owner(
            Method::PUT,
            &path,
            Some(json!({
                "version": sale["version"],
                "allocations": [
                    { "contract_id": second["id"], "quantity": 100 * SACK },
                    { "contract_id": first["id"], "quantity": 150 * SACK },
                ],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{over}");
    assert_eq!(over["error"]["code"], "allocation_over_contract");
    assert_eq!(over["error"]["field"], "allocations[1].quantity");
    assert_eq!(
        over["error"]["over_contract"][0]["contract_id"],
        first["id"]
    );
    assert_eq!(over["error"]["over_contract"][0]["excess"], 50 * SACK);

    let saved = api
        .ok(
            Method::PUT,
            &path,
            Some(json!({
                "version": sale["version"],
                "allocations": [
                    { "contract_id": first["id"], "quantity": 100 * SACK },
                    { "contract_id": second["id"], "quantity": 150 * SACK },
                ],
            })),
        )
        .await;
    let data = &saved["data"];
    assert_eq!(data["version"], sale["version"].as_i64().unwrap() + 1);
    assert_eq!(data["unallocated_quantity"], 50 * SACK);
    assert_eq!(data["status"], "pending");
    assert!(data["contract_id"].is_null());
    assert_eq!(data["allocations"][0]["contract_id"], first["id"]);
    assert_eq!(data["allocations"][1]["quantity"], 150 * SACK);
    assert_eq!(data["allocations"][1]["unpriced_quantity"], 0);
    assert!(data["allocations"][1]["title_id"].is_string());

    let listed = api.ok(Method::GET, "/sales?unallocated=true", None).await;
    assert_eq!(listed["meta"]["total"], 1);
    let (status, code) = api
        .error(
            Method::PUT,
            &path,
            Some(json!({ "version": data["version"], "allocations": [], "unknown": 1 })),
        )
        .await;
    assert_eq!(
        (status, code.as_str()),
        (StatusCode::BAD_REQUEST, "bad_request")
    );
    let (status, code) = api
        .error(
            Method::PUT,
            &path,
            Some(json!({ "version": sale["version"], "allocations": [] })),
        )
        .await;
    assert_eq!((status, code.as_str()), (StatusCode::CONFLICT, "conflict"));
}

#[sqlx::test(migrations = false)]
async fn a_settled_share_refuses_the_move_with_its_title_contract_and_line_and_titles_filter_by_origin(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let first = api
        .contract(
            "sale",
            1_000,
            json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let second = api
        .contract(
            "sale",
            1_000,
            json!({ "pricing": "fixed", "price_per_sack": 12_200, "payment_modality": "on_delivery" }),
        )
        .await;
    let exit = api.exit_to(Some(api.buyer), 300);
    let sale_id = api.sale_of(&exit).await;
    let sale = api
        .ok(Method::GET, &format!("/sales/{sale_id}"), None)
        .await["data"]
        .clone();
    let path = format!("/sales/{sale_id}/allocations");
    let saved = api
        .ok(
            Method::PUT,
            &path,
            Some(json!({
                "version": sale["version"],
                "allocations": [
                    { "contract_id": first["id"], "quantity": 100 * SACK },
                    { "contract_id": second["id"], "quantity": 190 * SACK },
                ],
            })),
        )
        .await["data"]
        .clone();
    let receivable_id = saved["allocations"][1]["title_id"].clone();
    assert!(receivable_id.is_string());
    api.created(
        "/settlements",
        json!({
            "title_id": receivable_id, "installment_number": 1,
            "account_id": cash["id"], "amount": 1_000, "settled_on": "2026-03-12"
        }),
    )
    .await;

    let (status, refused) = api
        .owner(
            Method::PUT,
            &path,
            Some(json!({
                "version": saved["version"],
                "allocations": [
                    { "contract_id": first["id"], "quantity": 150 * SACK },
                    { "contract_id": second["id"], "quantity": 140 * SACK },
                ],
            })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "title_has_settlements");
    assert_eq!(refused["error"]["field"], "allocations[1].quantity");
    assert_eq!(refused["error"]["title_id"], receivable_id);
    assert_eq!(refused["error"]["contract_id"], second["id"]);
    let unchanged = api
        .ok(Method::GET, &format!("/sales/{sale_id}"), None)
        .await;
    assert_eq!(unchanged["data"]["version"], saved["version"]);
    let by_sale = api
        .ok(
            Method::GET,
            &format!("/titles?origin=sale&origin_id={sale_id}"),
            None,
        )
        .await;
    assert_eq!(by_sale["data"].as_array().unwrap().len(), 0);
    let by_origin = api.ok(Method::GET, "/titles?origin=sale", None).await;
    let titles = by_origin["data"].as_array().unwrap();
    assert_eq!(titles.len(), 2);
    assert!(
        titles
            .iter()
            .all(|title| title["origin_sale_id"] == sale_id)
    );

    let (status, forbidden) = api
        .call(
            Some(&["sale:read"]),
            Method::PUT,
            &path,
            Some(json!({ "version": saved["version"], "allocations": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{forbidden}");
    let (status, _) = api
        .call(
            Some(&["sale:update"]),
            Method::GET,
            &format!("/sales/{sale_id}/allocation-suggestion"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, without_contracts) = api
        .call(
            Some(&["sale:read"]),
            Method::GET,
            &format!("/sales/{sale_id}/allocation-suggestion"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{without_contracts}");
    assert_eq!(without_contracts["error"]["code"], "forbidden");
    let (status, _) = api
        .call(
            Some(&["sale:read", "contract:read"]),
            Method::GET,
            &format!("/sales/{sale_id}/allocation-suggestion"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, bad) = api
        .owner(Method::GET, "/sales?unallocated=maybe", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    assert_eq!(bad["error"]["field"], "unallocated");
}

#[sqlx::test(migrations = false)]
async fn the_loads_waiting_for_a_contract_are_counted_for_who_can_choose_it(pool: PgPool) {
    let api = api(&pool).await;
    for _ in 0..2 {
        let exit = api.exit_to(Some(api.buyer), 300);
        api.sale_of(&exit).await;
    }
    let uri = "/sales?awaiting_contract=true&per_page=1";
    assert_eq!(api.ok(Method::GET, uri, None).await["meta"]["total"], 0);
    api.contract(
        "sale",
        1_000,
        json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
    )
    .await;

    let read = api.ok(Method::GET, uri, None).await;
    assert_eq!(read["meta"]["total"], 2);
    assert_eq!(read["data"].as_array().unwrap().len(), 1);
    let chooser = ["sale:read", "sale:update", "contract:read"];
    let (status, body) = api.call(Some(&chooser), Method::GET, uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for missing in 0..chooser.len() {
        let mut granted = chooser.to_vec();
        granted.remove(missing);
        let (status, body) = api.call(Some(&granted), Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let (status, body) = api
        .owner(Method::GET, "/sales?awaiting_contract=maybe", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        (&body["error"]["field"], &body["error"]["message"]),
        (
            &json!("awaiting_contract"),
            &json!("Filtro de espera de contrato inválido: use true ou false.")
        )
    );
}

#[sqlx::test(migrations = false)]
async fn reversing_a_split_ticket_reverses_every_receivable_and_leaves_the_unallocated_list(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let first = api
        .contract(
            "sale",
            1_000,
            json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let second = api
        .contract(
            "sale",
            1_000,
            json!({ "pricing": "fixed", "price_per_sack": 12_200, "payment_modality": "on_delivery" }),
        )
        .await;
    let exit = api.exit_to(Some(api.buyer), 300);
    let sale_id = api.sale_of(&exit).await;
    let sale = api
        .ok(Method::GET, &format!("/sales/{sale_id}"), None)
        .await["data"]
        .clone();
    api.ok(
        Method::PUT,
        &format!("/sales/{sale_id}/allocations"),
        Some(json!({
            "version": sale["version"],
            "allocations": [
                { "contract_id": first["id"], "quantity": 100 * SACK },
                { "contract_id": second["id"], "quantity": 150 * SACK },
            ],
        })),
    )
    .await;
    assert_eq!(
        api.ok(Method::GET, "/sales?unallocated=true", None).await["meta"]["total"],
        1
    );

    api.deliver(&api.reversal(&exit)).await;

    let after = api
        .ok(Method::GET, &format!("/sales/{sale_id}"), None)
        .await;
    assert_eq!(after["data"]["status"], "canceled");
    let titles = api.ok(Method::GET, "/titles?origin=sale", None).await;
    let titles = titles["data"].as_array().unwrap();
    assert_eq!(titles.len(), 2);
    assert!(titles.iter().all(|title| title["status"] == "reversed"));
    assert_eq!(
        api.ok(Method::GET, "/sales?unallocated=true", None).await["meta"]["total"],
        0
    );
    let totals = api
        .ok(
            Method::GET,
            &format!("/sales?contract_id={}", first["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(totals["meta"]["total"], 1);
}

#[sqlx::test(migrations = false)]
async fn a_patch_that_ends_a_split_asks_for_its_confirmation_and_is_blocked_by_a_settlement(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let contract = api
        .contract(
            "sale",
            1_000,
            json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let exit = api.exit_to(Some(api.buyer), 300);
    let sale_id = api.sale_of(&exit).await;
    let sale = api
        .ok(Method::GET, &format!("/sales/{sale_id}"), None)
        .await["data"]
        .clone();
    let saved = api
        .ok(
            Method::PUT,
            &format!("/sales/{sale_id}/allocations"),
            Some(json!({
                "version": sale["version"],
                "allocations": [{ "contract_id": contract["id"], "quantity": 100 * SACK }],
            })),
        )
        .await["data"]
        .clone();
    let path = format!("/sales/{sale_id}");

    let (status, unconfirmed) = api
        .owner(
            Method::PATCH,
            &path,
            Some(json!({ "price_per_sack": 6_500 })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{unconfirmed}");
    assert_eq!(
        unconfirmed["error"]["code"],
        "sale_split_confirmation_required"
    );
    assert_eq!(unconfirmed["error"]["field"], "confirm_end_allocations");

    let receivable_id = saved["allocations"][0]["title_id"].clone();
    api.created(
        "/settlements",
        json!({
            "title_id": receivable_id, "installment_number": 1,
            "account_id": cash["id"], "amount": 1_000, "settled_on": "2026-03-12"
        }),
    )
    .await;
    let (status, locked) = api
        .owner(
            Method::PATCH,
            &path,
            Some(json!({
                "price_per_sack": 6_500, "version": saved["version"], "confirm_end_allocations": true
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{locked}");
    assert_eq!(locked["error"]["code"], "sale_split_locked");
    assert_eq!(locked["error"]["field"], "price_per_sack");
    assert_eq!(locked["error"]["title_id"], receivable_id);
    assert_eq!(locked["error"]["contract_id"], contract["id"]);

    let (status, kind) = api
        .owner(Method::GET, "/sales?movement_kind=entry", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{kind}");
    assert_eq!(kind["error"]["field"], "movement_kind");
    assert_eq!(kind["error"]["message"], "Tipo de venda inválido.");
    let exits = api.ok(Method::GET, "/sales?movement_kind=exit", None).await;
    assert_eq!(exits["meta"]["total"], 1);
}

#[sqlx::test(migrations = false)]
async fn a_whole_load_past_its_contract_answers_the_excess_and_is_saved_with_the_confirmation(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let contract = api
        .contract(
            "sale",
            300,
            json!({ "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery" }),
        )
        .await;
    let sale_id = api.sale_of(&api.exit_to(Some(api.buyer), 350)).await;
    let path = format!("/sales/{sale_id}");

    let (status, over) = api
        .owner(
            Method::PATCH,
            &path,
            Some(json!({ "contract_id": contract["id"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{over}");
    assert_eq!(over["error"]["code"], "allocation_over_contract");
    assert_eq!(
        over["error"]["over_contract"][0]["contract_id"],
        contract["id"]
    );
    assert_eq!(over["error"]["over_contract"][0]["excess"], 50 * SACK);
    let kept = api.ok(Method::GET, &path, None).await;
    assert_eq!(kept["data"]["allocations"], json!([]));

    let saved = api
        .ok(
            Method::PATCH,
            &path,
            Some(json!({ "contract_id": contract["id"], "confirm_over_contract": true })),
        )
        .await;
    assert_eq!(saved["data"]["contract_id"], contract["id"]);
    assert_eq!(saved["data"]["allocations"][0]["over_contract"], true);
}

#[sqlx::test(migrations = false)]
async fn a_commission_offset_in_part_in_full_and_reversed_says_what_was_money(pool: PgPool) {
    let api = api(&pool).await;
    let broker = Uuid::now_v7();
    api.partners.set(api.company_id, broker, "Valdemar");
    api.stock.set(
        api.company_id,
        api.soybean,
        Some(api.producer),
        Some(api.harvest),
        800 * SACK,
    );
    let contract = api
        .created(
            "/contracts",
            json!({
                "kind": "purchase", "partner_id": api.producer, "product_id": api.soybean,
                "harvest_id": api.harvest, "quantity": 1_000 * SACK, "pricing": "fixed",
                "price_per_sack": 6_000, "payment_modality": "on_delivery",
                "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
                "brokerage": {
                    "broker_id": broker, "rate": { "kind": "per_sack", "value": 10 },
                    "due_on": "2026-06-30"
                }
            }),
        )
        .await;
    api.created(
        "/purchases",
        json!({
            "producer_id": api.producer, "product_id": api.soybean, "harvest_id": api.harvest,
            "quantity": 500 * SACK, "purchased_on": "2026-03-10", "withholding_tax_ids": [],
            "contract": { "contract_id": contract["id"] }
        }),
    )
    .await;
    let income = api
        .created(
            "/categories",
            json!({ "name": "Adiantamento", "kind": "income" }),
        )
        .await;
    let receivable = api
        .created(
            "/titles",
            json!({
                "kind": "receivable", "partner_id": broker, "description": "Adiantamento",
                "category_id": income["id"],
                "installments": [{ "due_on": "2999-05-10", "amount": 5_000 }]
            }),
        )
        .await;
    let owed = api
        .ok(Method::GET, &format!("/contracts/{}", id(&contract)), None)
        .await;
    let payable = owed["data"]["brokerage"]["title_id"]
        .as_str()
        .unwrap()
        .to_string();
    let today = crate::enterprise::value_objects::calendar::today();
    let version = async |title: &str| {
        api.ok(Method::GET, &format!("/titles/{title}"), None).await["data"]["version"].clone()
    };
    let offset = async |amount: i64| {
        let body = json!({
            "purpose": "encontro",
            "payable": {
                "title_id": payable, "installment_number": 1, "version": version(&payable).await
            },
            "receivable": {
                "title_id": receivable["id"], "installment_number": 1,
                "version": version(&id(&receivable)).await
            },
            "amount": amount, "settled_on": today, "reason": "Acordo com o corretor"
        });
        api.created("/offsets", body).await
    };
    let listed = async |period: &str| {
        api.ok(Method::GET, &format!("/commissions?{period}"), None)
            .await
    };

    offset(2_000).await;
    let inside = listed("from=2026-03-01&to=2026-03-31").await;
    let outside = listed("from=2026-04-01&to=2026-04-30").await;

    assert_eq!(inside["meta"]["totals"]["settled"], 2_000);
    assert_eq!(inside["meta"]["totals"]["settled_by_encontro"], 2_000);
    assert_eq!(outside["meta"]["totals"]["settled_by_encontro"], 0);
    assert_eq!(inside["data"][0]["title_offset_only"], false);
    assert_eq!(inside["data"][0]["title_encontro_amount"], 2_000);

    let rest = offset(3_000).await;
    let closed = listed("").await;

    assert_eq!(closed["data"][0]["title_status"], "settled");
    assert_eq!(closed["data"][0]["title_offset_only"], true);

    let (status, body) = api
        .owner(
            Method::POST,
            &format!("/offsets/{}/reverse", id(&rest)),
            Some(json!({
                "reason": "Acordo desfeito pelo corretor",
                "title_id": payable, "version": version(&payable).await
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let reversed = listed("").await;

    assert_eq!(reversed["data"][0]["title_offset_only"], false);
    assert_eq!(reversed["meta"]["totals"]["settled_by_encontro"], 2_000);

    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    api.created(
        "/settlements",
        json!({
            "title_id": payable, "version": version(&payable).await, "installment_number": 1,
            "account_id": cash["id"], "amount": 3_000, "settled_on": today
        }),
    )
    .await;
    let mixed = listed("").await;

    assert_eq!(mixed["data"][0]["title_status"], "settled");
    assert_eq!(mixed["data"][0]["title_offset_only"], false);
    assert_eq!(mixed["meta"]["totals"]["settled"], 5_000);
    assert_eq!(mixed["meta"]["totals"]["settled_by_encontro"], 2_000);

    let all = api.ok(Method::GET, "/offsets?purpose=encontro", None).await;
    let live = api
        .ok(Method::GET, "/offsets?purpose=encontro&status=live", None)
        .await;
    let gone = api
        .ok(
            Method::GET,
            "/offsets?purpose=encontro&status=reversed",
            None,
        )
        .await;
    let integration = api
        .ok(
            Method::GET,
            "/offsets?purpose=encontro&payable_author=integration",
            None,
        )
        .await;
    let (export, _) = api
        .owner(Method::GET, "/offsets/export.csv?purpose=encontro", None)
        .await;
    let (authors, _) = api
        .owner(Method::GET, "/offsets/encontro-authors", None)
        .await;
    let (refused, _) = api
        .call(
            Some(&["settlement:read"]),
            Method::GET,
            "/offsets?purpose=encontro",
            None,
        )
        .await;

    assert_eq!(all["meta"]["total"], 2);
    assert_eq!(integration["meta"]["total"], 0);
    assert_eq!(live["meta"]["total"], 1);
    assert_eq!(live["data"][0]["amount"], 2_000);
    assert_eq!(live["data"][0]["payable"]["title_id"], payable.as_str());
    assert_eq!(
        gone["data"][0]["reversed"]["reason"],
        "Acordo desfeito pelo corretor"
    );
    assert_eq!((export, authors), (StatusCode::OK, StatusCode::OK));
    assert_eq!(refused, StatusCode::FORBIDDEN);
    let long_ago = api
        .ok(
            Method::GET,
            "/offsets?purpose=encontro&from=2000-01-01&to=2000-01-31",
            None,
        )
        .await;
    assert_eq!(long_ago["meta"]["total"], 0);
    for path in [
        "/offsets/export.csv?purpose=encontro",
        "/offsets/encontro-authors",
    ] {
        let (status, _) = api
            .call(Some(&["settlement:read"]), Method::GET, path, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_candidates_of_an_encontro_are_read_by_installment(pool: PgPool) {
    let api = api(&pool).await;
    let title = async |kind: &str, partner: Uuid, amounts: &[i64]| {
        let category = api
            .created(
                "/categories",
                json!({
                    "name": format!("Encontro {}", Uuid::now_v7()),
                    "kind": if kind == "payable" { "expense" } else { "income" }
                }),
            )
            .await;
        let installments: Vec<Value> = amounts
            .iter()
            .enumerate()
            .map(|(month, amount)| {
                json!({ "due_on": format!("2999-0{}-10", month + 1), "amount": amount })
            })
            .collect();
        api.created(
            "/titles",
            json!({
                "kind": kind, "partner_id": partner, "description": "Conta de exemplo",
                "category_id": category["id"], "installments": installments
            }),
        )
        .await
    };
    let bill = title("payable", api.supplier, &[3_000, 4_000]).await;
    let of_the_store = title("receivable", api.supplier, &[5_000]).await;
    let debt = title("receivable", api.producer, &[20_000]).await;
    let today = crate::enterprise::value_objects::calendar::today();
    api.created(
        &format!("/titles/{}/paid-by-other", id(&bill)),
        json!({
            "installment_number": 2, "paid_on": today, "reimburse": true,
            "partner_id": api.producer
        }),
    )
    .await;
    let path = format!("/titles/{}/encontro-candidates", id(&bill));

    let first = api
        .ok(Method::GET, &format!("{path}?installment_number=1"), None)
        .await;
    let second = api
        .ok(Method::GET, &format!("{path}?installment_number=2"), None)
        .await;
    let missing = api
        .error(Method::GET, &format!("{path}?installment_number=9"), None)
        .await;

    assert_eq!(first["meta"]["total"], 1);
    assert_eq!(first["data"][0]["title_id"], of_the_store["id"]);
    assert_eq!(second["meta"]["total"], 1);
    assert_eq!(second["data"][0]["title_id"], debt["id"]);
    assert_eq!(missing, (StatusCode::NOT_FOUND, "not_found".to_string()));
}
