#![allow(clippy::unwrap_used)]

use super::*;

const TITLE: &str = "Segredo da Ana";

struct Desk<'a> {
    api: &'a Running,
    token: String,
    company: String,
}

impl Desk<'_> {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, body) = self
            .api
            .call(method, path, Some(&self.token), Some(&self.company), body)
            .await;
        (status, body)
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, body) = self.call(method, path, body).await;
        assert!(status.is_success(), "{method} {path} {status} {body}");
        body
    }

    async fn created(&self, path: &str, body: Value) -> String {
        let created = self.ok("POST", path, Some(body)).await;
        created["data"]["id"].as_str().unwrap().to_string()
    }

    async fn grain(&self, name: &str, crop: &str) -> String {
        self.created(
            "/products",
            json!({ "name": name, "category": "grain", "subcategory": crop, "unit": "kilogram" }),
        )
        .await
    }

    async fn harvest_in_progress(&self, crop: &str) -> String {
        let today = chrono::Utc::now().date_naive();
        self.created(
            "/harvests",
            json!({
                "name": format!("Safra atual {crop}"), "crop": crop,
                "starts_on": today - chrono::Days::new(60),
                "ends_on": today + chrono::Days::new(60),
            }),
        )
        .await
    }

    async fn account(&self, opening_balance: i64) -> String {
        self.created(
            "/accounts",
            json!({
                "name": "Caixa", "kind": "cash", "opening_balance": opening_balance,
                "opening_on": "2026-01-01"
            }),
        )
        .await
    }

    async fn balance(&self, product: &str, owner: Option<Uuid>, harvest: &str, quantity: i64) {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1::uuid, $2::uuid, $3, $4::uuid, $5, 0)",
        )
        .bind(&self.company)
        .bind(product)
        .bind(owner)
        .bind(harvest)
        .bind(quantity)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn save(&self, version: i64, cards: &[Value]) -> Value {
        self.ok(
            "PUT",
            "/dashboard",
            Some(json!({ "version": version, "cards": cards })),
        )
        .await
    }

    async fn values(&self) -> Vec<Value> {
        let body = self.ok("GET", "/dashboard/values", None).await;
        body["data"]["cards"].as_array().unwrap().clone()
    }
}

fn card(title: &str, metric: &str, params: Value) -> Value {
    json!({
        "id": Uuid::now_v7(), "kind": "number", "title": title, "width": 1, "format": "auto",
        "formula": { "metric": metric, "params": params }
    })
}

fn balance_card(title: &str) -> Value {
    card(title, "finance.account_balance", json!({}))
}

async fn desk(api: &Running) -> Desk<'_> {
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    Desk {
        api,
        token,
        company,
    }
}

async fn ana<'a>(owner: &Desk<'a>) -> (Uuid, Desk<'a>) {
    let ana = confirmed_user_ana(owner.api).await;
    add_ana(owner.api, &owner.token, &owner.company).await;
    let desk = Desk {
        api: owner.api,
        token: session_of(&owner.api.pool, ana).await,
        company: owner.company.clone(),
    };
    (ana, desk)
}

#[sqlx::test]
async fn a_saved_dashboard_shows_the_figures_of_every_source(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let harvest = desk.harvest_in_progress("soybean").await;
    desk.account(123_456).await;
    desk.balance(&soy, None, &harvest, 6_000_000).await;
    desk.balance(&soy, Some(Uuid::now_v7()), &harvest, 1_200_000)
        .await;
    desk.balance(&soy, Some(Uuid::now_v7()), &harvest, -60_000)
        .await;
    desk.created(
        "/board-prices",
        json!({ "product_id": soy, "price_per_sack": 13_000 }),
    )
    .await;
    let of_soy = json!({ "product_id": soy });

    let saved = desk
        .save(
            0,
            &[
                balance_card("Saldo"),
                card(
                    "Próprio",
                    "inventory.stock",
                    json!({ "product_id": soy, "owner": "company" }),
                ),
                card(
                    "Terceiros",
                    "inventory.stock",
                    json!({ "product_id": soy, "owner": "third_parties" }),
                ),
                card("Negativos", "inventory.negative_count", json!({})),
                card("Lousa", "finance.board_price", of_soy.clone()),
                card("A receber", "finance.receivable_open", json!({})),
                card("Sem contrato", "finance.unsigned_contracts", json!({})),
                card("A entregar", "finance.contracts_to_deliver", of_soy.clone()),
                card("Comprado", "finance.position_bought", of_soy.clone()),
                card("Preço médio", "finance.average_purchase_price", of_soy),
            ],
        )
        .await;
    assert_eq!(saved["data"]["version"], 1);

    let cards = desk.values().await;

    let shown: Vec<(&str, &str)> = cards
        .iter()
        .map(|card| {
            let value = card["value"]
                .as_str()
                .or_else(|| card["lines"][0]["value"].as_str())
                .unwrap_or("");
            (card["state"].as_str().unwrap(), value)
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("ok", "1234.56"),
            ("ok", "100.00"),
            ("ok", "20.00"),
            ("ok", "1"),
            ("ok", "130.00"),
            ("ok", "0.00"),
            ("ok", "0"),
            ("ok", "0.00"),
            ("ok", "0.00"),
            ("unavailable", ""),
        ],
        "{cards:?}"
    );
    assert_eq!(cards[9]["reason"]["code"], "no_priced_purchase");
}

#[sqlx::test]
async fn an_open_contract_by_value_warns_that_the_sacks_leave_it_out(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let harvest = desk.harvest_in_progress("soybean").await;
    let joao = register_joao(&api, &desk.token, &desk.company).await;
    desk.created(
        "/contracts",
        json!({
            "kind": "sale", "partner_id": joao, "product_id": soy, "harvest_id": harvest,
            "agreed_value": 10_000_000, "pricing": "board_price",
            "payment_modality": "on_delivery",
            "delivery_from": "2027-02-01", "delivery_until": "2027-03-31",
        }),
    )
    .await;
    let of_soy = json!({ "product_id": soy });
    desk.save(
        0,
        &[
            card("A entregar", "finance.contracts_to_deliver", of_soy.clone()),
            card("A receber", "finance.contracts_to_receive", of_soy),
        ],
    )
    .await;

    let cards = desk.values().await;

    let left_out = json!([{ "code": "contracts_by_value_left_out", "units": [] }]);
    for (card, warnings) in cards.iter().zip([left_out, json!([])]) {
        assert_eq!(card["state"], "ok", "{card}");
        assert_eq!(card["lines"][0]["value"], "0.00", "{card}");
        assert_eq!(card["warnings"], warnings, "{card}");
    }
}

#[sqlx::test]
async fn the_stock_of_third_parties_is_the_harvest_positions_with_a_shareholder_who_has_grain(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let harvest = desk.harvest_in_progress("soybean").await;
    let shareholder = register_joao(&api, &desk.token, &desk.company).await;
    let settings = json!({ "shareholder_ids": [shareholder] });
    desk.balance(&soy, shareholder.parse().ok(), &harvest, 3_000_000)
        .await;
    desk.balance(&soy, Some(Uuid::now_v7()), &harvest, 1_200_000)
        .await;
    desk.balance(&soy, Some(Uuid::now_v7()), &harvest, -600_000)
        .await;
    let third_parties = json!({ "product_id": soy, "owner": "third_parties", "unit": "kg" });
    desk.save(0, &[card("Terceiros", "inventory.stock", third_parties)])
        .await;

    for (shareholders, kilograms) in [(None, 4_200), (Some(settings), 1_200)] {
        if let Some(settings) = shareholders {
            desk.ok("PATCH", "/finance/settings", Some(settings)).await;
        }
        let report = desk
            .ok(
                "GET",
                &format!("/finance/reports/harvest-position?harvest_id={harvest}"),
                None,
            )
            .await;
        let cards = desk.values().await;

        assert_eq!(
            report["data"]["products"][0]["third_party_total"],
            kilograms * 1_000,
            "{report}"
        );
        assert_eq!(
            cards[0]["lines"][0]["value"],
            kilograms.to_string(),
            "{cards:?}"
        );
    }
}

#[sqlx::test]
async fn a_source_locked_past_its_time_fails_only_its_cards(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    desk.save(
        0,
        &[
            balance_card("Saldo"),
            card("Negativos", "inventory.negative_count", json!({})),
        ],
    )
    .await;
    let mut lock = api.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE finance.accounts IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();

    let cards = desk.values().await;

    assert_eq!(cards[0]["state"], "failed", "{cards:?}");
    assert_eq!(cards[0]["reason"]["code"], "source_failed");
    assert_eq!(cards[1]["state"], "ok");
}

#[sqlx::test]
async fn the_suggestions_and_the_catalog_answer_with_the_companys_own_records(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let account = desk.account(500).await;
    let soy = desk.grain("Soja", "soybean").await;
    let harvest = desk.harvest_in_progress("soybean").await;
    let seed = desk
        .created(
            "/products",
            json!({ "name": "Semente", "category": "seed", "subcategory": "soybean", "unit": "kilogram" }),
        )
        .await;

    let catalog = desk.ok("GET", "/dashboard/catalog", None).await;
    let data = &catalog["data"];
    assert_eq!(
        data["accounts"],
        json!([{ "id": account, "name": "Caixa" }])
    );
    assert_eq!(
        data["products"],
        json!([
            { "id": seed, "name": "Semente", "grain": false, "crop": null, "unit_label": "kg" },
            { "id": soy, "name": "Soja", "grain": true, "crop": "soybean", "unit_label": "sc" },
        ])
    );
    assert_eq!(data["harvests"][0]["id"], harvest.as_str());
    assert_eq!(data["harvests"][0]["current"], true);

    let suggested = desk
        .ok(
            "POST",
            "/dashboard/suggestions",
            Some(json!({ "version": 0 })),
        )
        .await;
    assert_eq!(suggested["data"]["version"], 1, "{suggested}");
    assert_eq!(
        suggested["data"]["cards"][0]["formula"]["metric"],
        "finance.account_balance"
    );
}

#[sqlx::test]
async fn the_products_without_a_board_price_are_the_receiving_capacity_reports(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let corn = desk.grain("Milho", "corn").await;
    let (soy_harvest, corn_harvest) = (
        desk.harvest_in_progress("soybean").await,
        desk.harvest_in_progress("corn").await,
    );
    desk.account(10_000_000).await;
    for (product, harvest) in [(&soy, &soy_harvest), (&corn, &corn_harvest)] {
        desk.balance(product, Some(Uuid::now_v7()), harvest, 600_000)
            .await;
    }
    desk.save(
        0,
        &[
            card("Total", "finance.receiving_capacity", json!({})),
            card(
                "Soja",
                "finance.receiving_capacity",
                json!({ "product_id": soy }),
            ),
        ],
    )
    .await;

    for (priced, left) in [(None, 2), (Some(&soy), 1), (Some(&corn), 0)] {
        if let Some(product) = priced {
            desk.created(
                "/board-prices",
                json!({ "product_id": product, "price_per_sack": 12_000 }),
            )
            .await;
        }
        let report = desk
            .ok("GET", "/finance/reports/receiving-capacity", None)
            .await;
        let mut reported: Vec<String> = report["data"]["missing_board_prices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|missing| missing["product_id"].as_str().unwrap().to_string())
            .collect();
        reported.sort();
        let mut source = crate::adapters::DashboardEvaluationSources::new(api.pool.clone());
        let mut missing = capacity(&mut source, &desk.company)
            .await
            .missing_board_prices
            .iter()
            .map(Uuid::to_string)
            .collect::<Vec<_>>();
        missing.sort();
        assert_eq!(reported.len(), left, "{report}");
        assert_eq!(missing, reported);

        let cards = desk.values().await;
        if left > 0 {
            assert_eq!(cards[0]["state"], "unavailable", "{cards:?}");
            assert_eq!(cards[0]["reason"]["code"], "no_board_price");
            let shown = cards[0]["reason"]["product_id"].as_str().unwrap();
            assert!(reported.iter().any(|id| id == shown));
        } else {
            let cents = report["data"]["capacity"].as_i64().unwrap();
            assert_eq!(
                cards[0]["value"],
                format!("{}.{:02}", cents / 100, cents % 100),
                "{cards:?}"
            );
            assert_eq!(cards[1]["state"], "ok", "{cards:?}");
        }
    }
}

async fn capacity(
    sources: &mut crate::adapters::DashboardEvaluationSources,
    company: &str,
) -> dashboard::ReceivingCapacity {
    let call = dashboard::SourceCall {
        company_id: company.parse().unwrap(),
        time_limit: std::time::Duration::from_secs(8),
    };
    let mut session = dashboard::EvaluationSources::open(sources, shared_kernel::now())
        .await
        .unwrap();
    let grain = session.third_party_grain(call).await.unwrap();
    session.receiving_capacity(call, &grain).await.unwrap()
}

#[sqlx::test]
async fn a_stored_card_is_previewed_by_its_id_without_the_permission_and_shows_no_value(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let owner = desk(&api).await;
    owner.account(739_158_264).await;
    let (_, ana) = ana(&owner).await;
    let card = balance_card("Saldo");
    ana.save(0, std::slice::from_ref(&card)).await;

    let previewed = ana
        .ok(
            "POST",
            "/dashboard/preview",
            Some(json!({ "card_id": card["id"] })),
        )
        .await;
    let (unsaved, _) = ana
        .call(
            "POST",
            "/dashboard/preview",
            Some(json!({ "card_id": Uuid::now_v7() })),
        )
        .await;
    let mine = owner.ok("GET", "/dashboard", None).await;

    assert_eq!(previewed["data"]["state"], "no_permission", "{previewed}");
    for value in ["7391582", "7.391.582"] {
        assert!(!previewed.to_string().contains(value), "{value}");
    }
    assert_eq!(unsaved, StatusCode::NOT_FOUND);
    assert_eq!(mine["data"], json!({ "version": 0, "cards": [] }));
}

#[sqlx::test]
async fn an_integration_key_gets_403_on_every_dashboard_route(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let key = integration_key(&api, &desk.token, &desk.company, &["account:read"]).await;

    for (method, path, body) in [
        ("GET", "/dashboard", None),
        (
            "PUT",
            "/dashboard",
            Some(json!({ "version": 0, "cards": [] })),
        ),
        ("DELETE", "/dashboard", Some(json!({ "version": 0 }))),
        (
            "POST",
            "/dashboard/suggestions",
            Some(json!({ "version": 0 })),
        ),
        ("GET", "/dashboard/catalog", None),
        ("GET", "/dashboard/values", None),
        (
            "POST",
            "/dashboard/preview",
            Some(json!({ "card": balance_card("Saldo") })),
        ),
        (
            "POST",
            "/dashboard/charts/preview",
            Some(json!({ "card_id": Uuid::now_v7() })),
        ),
    ] {
        let (status, _, answer) = api.call(method, path, Some(&key), None, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
    }
}

async fn titles_in_the_audit(api: &Running) -> i64 {
    api.after_delivery(&format!(
        "SELECT count(*) FROM audit.change_records
         WHERE before::text LIKE '%{TITLE}%' OR after::text LIKE '%{TITLE}%'"
    ))
    .await
}

async fn dashboards_of(api: &Running, company: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM dashboard.dashboards WHERE company_id = $1::uuid")
        .bind(company)
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn the_purge_of_a_user_leaves_no_card_title_in_the_audit_nor_the_dashboard(pool: PgPool) {
    let api = Running::start(pool).await;
    let owner = desk(&api).await;
    owner.save(0, &[balance_card("Do dono")]).await;
    let (_, ana) = ana(&owner).await;
    ana.save(0, &[balance_card(TITLE)]).await;
    ana.ok("DELETE", "/dashboard", Some(json!({ "version": 1 })))
        .await;
    ana.save(2, &[balance_card(TITLE)]).await;
    assert_eq!(titles_in_the_audit(&api).await, 3);

    let (status, _, purged) = api
        .call("POST", "/me/purge", Some(&ana.token), None, None)
        .await;

    assert_eq!(status, StatusCode::OK, "{purged}");
    assert_eq!(titles_in_the_audit(&api).await, 0);
    assert_eq!(dashboards_of(&api, &owner.company).await, 1);
}

#[sqlx::test]
async fn the_purge_of_a_company_leaves_no_card_title_in_the_audit_nor_a_dashboard(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    desk.save(0, &[balance_card(TITLE)]).await;
    assert_eq!(titles_in_the_audit(&api).await, 1);
    let company_id: Uuid = desk.company.parse().unwrap();
    let mut connection = api.pool.acquire().await.unwrap();
    shared_kernel::outbox::enqueue_events(
        &mut connection,
        &[shared_kernel::events::EventEnvelope::new(
            &shared_kernel::Caller::system(None),
            &shared_kernel::events::CompanyPurged { company_id },
        )],
    )
    .await
    .unwrap();
    drop(connection);

    assert_eq!(titles_in_the_audit(&api).await, 0);
    assert_eq!(dashboards_of(&api, &desk.company).await, 0);
}

#[sqlx::test]
async fn a_removed_member_leaves_no_dashboard_in_the_company(pool: PgPool) {
    let api = Running::start(pool).await;
    let owner = desk(&api).await;
    owner.save(0, &[balance_card("Do dono")]).await;
    let (user_id, ana) = ana(&owner).await;
    ana.save(0, &[balance_card(TITLE)]).await;
    let member: Uuid = sqlx::query_scalar("SELECT id FROM party.members WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(dashboards_of(&api, &owner.company).await, 2);

    owner
        .ok("DELETE", &format!("/members/{member}"), None)
        .await;
    api.dispatcher.deliver_pending().await;

    assert_eq!(dashboards_of(&api, &owner.company).await, 1);
    let deleted: Option<Uuid> = sqlx::query_scalar(
        "SELECT company_id FROM audit.change_records WHERE action = 'dashboard.dashboard.delete'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(deleted.unwrap().to_string(), owner.company);
}

#[sqlx::test]
async fn a_farm_sees_its_own_figures_and_none_of_a_grain_merchants(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let farm = json!({
        "name": "Fazenda Boa Vista", "document": "11.222.333/0001-81", "kind": "farm"
    });
    let (status, _, created) = api
        .call("POST", "/companies", Some(&token), None, Some(farm))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let desk = Desk {
        api: &api,
        token,
        company: created["data"]["id"].as_str().unwrap().to_string(),
    };
    desk.account(50_000).await;
    let soy = desk.grain("Soja", "soybean").await;
    desk.harvest_in_progress("soybean").await;

    let catalog = desk.ok("GET", "/dashboard/catalog", None).await;
    let metrics: Vec<&str> = catalog["data"]["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|metric| metric["id"].as_str().unwrap())
        .collect();
    assert!(metrics.contains(&"finance.account_balance"));
    assert!(!metrics.contains(&"finance.receiving_capacity"));
    let suggested = desk
        .ok(
            "POST",
            "/dashboard/suggestions",
            Some(json!({ "version": 0 })),
        )
        .await;
    assert_eq!(suggested["data"]["version"], 1, "{suggested}");
    desk.save(
        1,
        &[
            balance_card("Saldo"),
            card(
                "A entregar",
                "finance.contracts_to_deliver",
                json!({ "product_id": soy }),
            ),
            card("Capacidade", "finance.receiving_capacity", json!({})),
        ],
    )
    .await;

    let cards = desk.values().await;

    assert_eq!(cards[0]["value"], "500.00", "{cards:?}");
    assert_eq!(cards[1]["lines"][0]["value"], "0.00", "{cards:?}");
    assert_eq!(cards[2]["state"], "unavailable", "{cards:?}");
    assert_eq!(cards[2]["reason"]["code"], "not_served");
}

#[sqlx::test]
async fn a_write_with_the_cookie_needs_an_allowed_origin(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    for (method, path) in [
        ("PUT", "/dashboard"),
        ("DELETE", "/dashboard"),
        ("POST", "/dashboard/suggestions"),
        ("POST", "/dashboard/preview"),
        ("POST", "/dashboard/charts/preview"),
    ] {
        for origin in [None, Some("https://evil.example.com")] {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header("cookie", format!("session={}", desk.token))
                .header("x-company-id", &desk.company)
                .header("content-type", "application/json");
            if let Some(origin) = origin {
                request = request.header("origin", origin);
            }
            let request = request
                .body(Body::from(r#"{"version":0,"cards":[]}"#))
                .unwrap();
            let response = api.router.clone().oneshot(request).await.unwrap();
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "{method} {path} {origin:?}"
            );
        }
    }
    assert_eq!(dashboards_of(&api, &desk.company).await, 0);
}

#[sqlx::test]
async fn a_company_of_a_kind_the_dashboard_does_not_serve_gets_404(pool: PgPool) {
    use crate::middleware::company_kind::{ActiveCompanyKind, serving};
    use shared_kernel::value_objects::CompanyKind;

    assert_eq!(
        dashboard::COMPANY_KINDS,
        [CompanyKind::Farm, CompanyKind::GrainMerchant]
    );
    let router = serving(
        dashboard::router(
            pool.clone(),
            Arc::new(DashboardEvaluationSources::new(pool.clone())),
            Arc::new(DashboardCatalogOptions::new(pool)),
        ),
        &[CompanyKind::GrainMerchant],
    );
    for (method, path) in [
        ("GET", "/dashboard"),
        ("PUT", "/dashboard"),
        ("DELETE", "/dashboard"),
        ("POST", "/dashboard/suggestions"),
        ("GET", "/dashboard/catalog"),
        ("GET", "/dashboard/values"),
        ("POST", "/dashboard/preview"),
        ("POST", "/dashboard/charts/preview"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .extension(ActiveCompanyKind(CompanyKind::Farm))
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {path}");
    }
}

fn chart(id: &str, options: Value) -> Value {
    json!({
        "id": Uuid::now_v7(), "kind": "chart", "title": "Gráfico", "width": 2,
        "ready": { "chart": id, "options": options }
    })
}

type ChartCase = (&'static str, Value, &'static [&'static str]);

fn grain_charts(product: &str, harvest: &str) -> Vec<ChartCase> {
    let grain = json!({ "product_id": product, "harvest": harvest, "months": 6 });
    let report: &[&str] = &["finance_report:read"];
    let stock: &[&str] = &["stock_balance:read"];
    vec![
        ("grain_trades_by_month", grain.clone(), report),
        ("own_stock_by_month", grain.clone(), stock),
        ("stock_by_product", json!({}), stock),
        ("grain_trade_values_by_month", grain.clone(), report),
        ("grain_average_prices_by_month", grain.clone(), report),
        (
            "board_price_by_month",
            json!({ "product_id": product, "months": 6 }),
            &["board_price:read"],
        ),
        ("third_party_stock_by_month", grain, stock),
        ("stock_by_harvest", json!({ "product_id": product }), stock),
        (
            "stock_at_board_price",
            json!({}),
            &["stock_balance:read", "board_price:read"],
        ),
        (
            "purchases_by_producer",
            json!({ "product_id": product, "period": "this_year" }),
            &["finance_report:read", "purchase:read"],
        ),
        (
            "sales_by_buyer",
            json!({ "product_id": product, "period": "this_year" }),
            &["finance_report:read", "sale:read"],
        ),
        (
            "scale_movement_by_month",
            json!({ "product_id": product, "months": 6 }),
            &["ticket:read"],
        ),
        (
            "grain_losses_by_month",
            json!({ "product_id": product, "harvest": harvest, "months": 6 }),
            &["movement:read"],
        ),
        (
            "input_purchases_by_month",
            json!({ "months": 6 }),
            &["input_purchase:read"],
        ),
        (
            "withdrawals_by_month",
            json!({ "product_id": product, "harvest": harvest, "months": 6 }),
            &["withdrawal:read"],
        ),
    ]
}

fn every_chart(category: &str) -> [ChartCase; 15] {
    let months = json!({ "months": 6 });
    let period = json!({ "period": "this_year" });
    [
        ("money_in_and_out", months.clone(), &["transaction:read"]),
        (
            "account_balance_by_month",
            months.clone(),
            &["account:read", "transaction:read"],
        ),
        ("open_by_due_month", json!({}), &["title:read"]),
        (
            "expenses_by_category",
            period.clone(),
            &["finance_report:read"],
        ),
        ("money_left_by_month", months.clone(), &["transaction:read"]),
        ("expected_cash", json!({}), &["account:read", "title:read"]),
        ("balance_by_account", json!({}), &["account:read"]),
        ("overdue_by_delay", json!({}), &["title:read"]),
        (
            "income_by_category",
            period.clone(),
            &["finance_report:read"],
        ),
        ("expenses_by_month", months, &["finance_report:read"]),
        (
            "category_by_month",
            json!({ "months": 6, "category_id": category }),
            &["finance_report:read", "category:read"],
        ),
        (
            "paid_by_supplier",
            period,
            &["finance_report:read", "title:read"],
        ),
        ("receivable_by_client", json!({}), &["title:read"]),
        ("payable_by_supplier", json!({}), &["title:read"]),
        (
            "payable_by_category",
            json!({}),
            &["title:read", "category:read"],
        ),
    ]
}

impl Desk<'_> {
    async fn chart(&self, card: &Value) -> Value {
        let body = json!({ "card": card });
        let answer = self
            .ok("POST", "/dashboard/charts/preview", Some(body))
            .await;
        answer["data"].clone()
    }

    async fn category(&self, name: &str, kind: &str, payroll: bool, system: Option<&str>) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories
               (id, company_id, name, kind, is_payroll, system_key, created_at)
             VALUES ($1, $2::uuid, $3, $4, $5, $6, now())",
        )
        .bind(id)
        .bind(&self.company)
        .bind(name)
        .bind(kind)
        .bind(payroll)
        .bind(system)
        .execute(&self.api.pool)
        .await
        .unwrap();
        id
    }

    async fn title(&self, category: Uuid, kind: &str, origin: &str, installments: &[(i64, i64)]) {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ($1, $2::uuid, $3, $4, 'Conta', $5, $6,
                     CASE WHEN $6 <> 'manual' THEN $4 END, now())",
        )
        .bind(id)
        .bind(&self.company)
        .bind(kind)
        .bind(Uuid::now_v7())
        .bind(category)
        .bind(origin)
        .execute(&self.api.pool)
        .await
        .unwrap();
        for (number, (days, amount)) in (1_i16..).zip(installments) {
            sqlx::query(
                "INSERT INTO finance.installments
                   (title_id, company_id, number, due_on, amount, settled)
                 VALUES ($1, $2::uuid, $3, $4, $5, 0)",
            )
            .bind(id)
            .bind(&self.company)
            .bind(number)
            .bind(brasilia_today() + chrono::TimeDelta::days(*days))
            .bind(amount)
            .execute(&self.api.pool)
            .await
            .unwrap();
        }
    }

    async fn entry(&self, account: &str, category: Uuid, direction: &str, amount: i64) {
        sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, created_at)
             VALUES (gen_random_uuid(), $1::uuid, $2::uuid, $3, $4, $5, 'Lançamento', 'manual',
                     $6, now())",
        )
        .bind(&self.company)
        .bind(account)
        .bind(direction)
        .bind(amount)
        .bind(brasilia_today())
        .bind(category)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn pay_everything(&self, account: &str) {
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, account_id, amount, interest,
                discount, settled_on, created_at)
             SELECT gen_random_uuid(), company_id, title_id, number, $2::uuid, amount, 0, 0, $3,
                    now()
             FROM finance.installments WHERE company_id = $1::uuid",
        )
        .bind(&self.company)
        .bind(account)
        .bind(brasilia_today())
        .execute(&self.api.pool)
        .await
        .unwrap();
        sqlx::query("UPDATE finance.installments SET settled = amount WHERE company_id = $1::uuid")
            .bind(&self.company)
            .execute(&self.api.pool)
            .await
            .unwrap();
    }

    async fn allow_only(&self, member: Uuid, permissions: &[&str]) {
        sqlx::query("DELETE FROM party.member_permissions WHERE member_id = $1")
            .bind(member)
            .execute(&self.api.pool)
            .await
            .unwrap();
        for permission in permissions {
            sqlx::query(
                "INSERT INTO party.member_permissions (member_id, permission) VALUES ($1, $2)",
            )
            .bind(member)
            .bind(permission)
            .execute(&self.api.pool)
            .await
            .unwrap();
        }
    }
}

fn brasilia_today() -> chrono::NaiveDate {
    (chrono::Utc::now() - chrono::TimeDelta::hours(3)).date_naive()
}

fn points_of<'a>(chart: &'a Value, series: &str) -> Vec<&'a str> {
    chart["chart"]["series"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["key"] == series)
        .unwrap()["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|point| point["value"].as_str().unwrap())
        .collect()
}

fn kinds_of(chart: &Value) -> Vec<&str> {
    chart["chart"]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["kind"].as_str().unwrap())
        .collect()
}

fn last_value(chart: &Value) -> &Value {
    let points = chart["chart"]["series"][0]["points"].as_array().unwrap();
    &points.last().unwrap()["value"]
}

#[sqlx::test]
async fn the_expected_cash_ends_at_the_projected_one_of_the_numbers(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    desk.account(7_000_000).await;
    let removed = desk
        .created(
            "/accounts",
            json!({
                "name": "Antiga", "kind": "cash", "opening_balance": 90_000,
                "opening_on": "2026-01-01"
            }),
        )
        .await;
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1::uuid")
        .bind(removed)
        .execute(&api.pool)
        .await
        .unwrap();
    let income = desk.category("Vendas", "income", false, None).await;
    let expense = desk.category("Frete", "expense", false, None).await;
    let receivable = [
        (-90, 300_000),
        (-16, 500_000),
        (0, 1_200_000),
        (70, 1_000_001),
    ];
    desk.title(income, "receivable", "manual", &receivable)
        .await;
    let payable = [
        (-98, 500_000),
        (1, 300_000),
        (40, 1_500_000),
        (400, 4_000_000),
    ];
    desk.title(expense, "payable", "manual", &payable).await;
    let metric = |id: &str| json!({ "metric": id, "params": {} });
    let projected = json!({
        "id": Uuid::now_v7(), "kind": "number", "title": "Caixa projetado", "width": 1,
        "format": "auto",
        "formula": { "op": "sub", "args": [
            { "op": "add", "args": [
                metric("finance.account_balance"), metric("finance.receivable_open")
            ] },
            metric("finance.payable_open")
        ] }
    });
    let expected = chart("expected_cash", json!({}));
    desk.save(0, &[projected, expected.clone()]).await;

    let numbers = desk.values().await;
    let stored = desk
        .ok(
            "POST",
            "/dashboard/charts/preview",
            Some(json!({ "card_id": expected["id"] })),
        )
        .await;

    assert_eq!(numbers.len(), 1);
    assert_eq!(numbers[0]["value"], "37000.01");
    assert_eq!(last_value(&stored["data"]), &numbers[0]["value"]);
    assert_eq!(stored["meta"]["version"], 1);
}

#[sqlx::test]
async fn each_chart_answers_with_its_permissions_and_tells_nothing_without_one(pool: PgPool) {
    let api = Running::start(pool).await;
    let owner = desk(&api).await;
    let account = owner.account(739_158_264).await;
    let freight = owner.category("Segredo", "expense", false, None).await;
    let sales = owner
        .category("Segredo de vendas", "income", false, None)
        .await;
    owner
        .title(freight, "payable", "manual", &[(0, 739_158_264)])
        .await;
    owner
        .title(sales, "receivable", "manual", &[(0, 739_158_264)])
        .await;
    owner.pay_everything(&account).await;
    owner.entry(&account, sales, "in", 739_158_264).await;
    owner
        .title(
            freight,
            "payable",
            "manual",
            &[(-1, 739_158_264), (1, 739_158_200)],
        )
        .await;
    let user = confirmed_user_ana(&api).await;
    let member = add_ana(&api, &owner.token, &owner.company).await;
    let member: Uuid = member.parse().unwrap();
    let ana = Desk {
        api: &api,
        token: session_of(&api.pool, user).await,
        company: owner.company.clone(),
    };

    let soy = owner.grain("Segredo de grão", "soybean").await;
    let harvest = owner.harvest_in_progress("soybean").await;
    owner.balance(&soy, None, &harvest, 443_494_958_400).await;
    let units = [
        ("grain_trades_by_month", "sc"),
        ("own_stock_by_month", "sc"),
        ("stock_by_product", "sc"),
        ("third_party_stock_by_month", "sc"),
        ("stock_by_harvest", "sc"),
        ("purchases_by_producer", "sc"),
        ("sales_by_buyer", "sc"),
        ("scale_movement_by_month", "sc"),
        ("grain_losses_by_month", "sc"),
        ("withdrawals_by_month", "sc"),
        ("grain_average_prices_by_month", "brl_per_sc"),
        ("board_price_by_month", "brl_per_sc"),
    ];

    let money = every_chart(&freight.to_string());
    for (id, options, needed) in money.into_iter().chain(grain_charts(&soy, &harvest)) {
        let card = chart(id, options);
        let mine = owner.chart(&card).await;
        assert_eq!(mine["state"], "ok", "{id} {mine}");
        let unit = units.iter().find(|(chart, _)| *chart == id);
        assert_eq!(mine["unit"], unit.map_or("brl", |(_, unit)| *unit), "{id}");

        ana.allow_only(member, needed).await;
        let allowed = ana.chart(&card).await;
        assert_eq!(allowed["state"], "ok", "{id} {allowed}");
        assert!(
            !allowed.to_string().contains("Segredo de grão"),
            "{allowed}"
        );
        for missing in needed {
            let others: Vec<&str> = needed
                .iter()
                .copied()
                .filter(|permission| permission != missing)
                .collect();
            ana.allow_only(member, &others).await;
            let mut hidden = ana.chart(&card).await;
            assert_eq!(hidden["state"], "no_permission", "{id} without {missing}");
            assert_eq!(hidden["chart"], Value::Null, "{id}");
            hidden.as_object_mut().unwrap().remove("id");
            let text = hidden.to_string();
            for secret in ["Segredo", "7391582", "7.391.582"] {
                assert!(!text.contains(secret), "{text}");
            }
        }
    }
}

#[sqlx::test]
async fn the_money_charts_put_each_amount_in_its_own_series_and_column(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let account = desk.account(0).await;
    let sales = desk.category("Vendas", "income", false, None).await;
    let freight = desk.category("Frete", "expense", false, None).await;
    desk.entry(&account, sales, "in", 110_000).await;
    desk.entry(&account, freight, "out", 90_000).await;
    let receivable = [
        (-10, 1_000),
        (-40, 2_000),
        (-70, 4_000),
        (-100, 8_000),
        (0, 16_000),
        (400, 32_000),
    ];
    let payable = [
        (-10, 300),
        (-40, 500),
        (-70, 700),
        (-100, 1_100),
        (0, 1_300),
        (400, 1_700),
    ];
    desk.title(sales, "receivable", "manual", &receivable).await;
    desk.title(freight, "payable", "manual", &payable).await;

    let money = desk
        .chart(&chart("money_in_and_out", json!({ "months": 6 })))
        .await;
    let open = desk.chart(&chart("open_by_due_month", json!({}))).await;
    let late = desk.chart(&chart("overdue_by_delay", json!({}))).await;

    let zeros = ["0.00"; 5];
    assert_eq!(
        points_of(&money, "money_in"),
        [&zeros[..], &["1100.00"]].concat()
    );
    assert_eq!(
        points_of(&money, "money_out"),
        [&zeros[..], &["900.00"]].concat()
    );
    assert_eq!(kinds_of(&open)[..2], ["overdue", "month"]);
    assert_eq!(kinds_of(&open).last(), Some(&"later"));
    let receivable = points_of(&open, "to_receive");
    let payable = points_of(&open, "to_pay");
    assert_eq!(receivable[..2], ["150.00", "160.00"]);
    assert_eq!(receivable.last(), Some(&"320.00"));
    assert_eq!(payable[..2], ["26.00", "13.00"]);
    assert_eq!(payable.last(), Some(&"17.00"));
    let days: Vec<&Value> = late["chart"]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| &column["days"])
        .collect();
    assert_eq!(days, ["30", "60", "90", "over_90"]);
    assert_eq!(
        points_of(&late, "to_receive"),
        ["10.00", "20.00", "40.00", "80.00"]
    );
    assert_eq!(
        points_of(&late, "to_pay"),
        ["3.00", "5.00", "7.00", "11.00"]
    );
}

#[sqlx::test]
async fn payroll_in_an_inter_company_category_is_personnel_and_never_named(pool: PgPool) {
    let api = Running::start(pool).await;
    let owner = desk(&api).await;
    let account = owner.account(0).await;
    let rateio: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.categories
         WHERE company_id = $1::uuid AND system_key = 'intercompany_payable'",
    )
    .bind(&owner.company)
    .fetch_optional(&api.pool)
    .await
    .unwrap()
    .unwrap_or_default();
    let rateio = if rateio.is_nil() {
        owner
            .category("Rateio", "expense", false, Some("intercompany_payable"))
            .await
    } else {
        rateio
    };
    let freight = owner.category("Frete", "expense", false, None).await;
    owner
        .title(rateio, "payable", "employee_payment", &[(0, 70_000)])
        .await;
    owner
        .title(freight, "payable", "manual", &[(0, 100_000)])
        .await;
    owner.pay_everything(&account).await;
    let user = confirmed_user_ana(&api).await;
    let member = add_ana(&api, &owner.token, &owner.company).await;
    let member: Uuid = member.parse().unwrap();
    let ana = Desk {
        api: &api,
        token: session_of(&api.pool, user).await,
        company: owner.company.clone(),
    };
    let card = chart("expenses_by_category", json!({ "period": "this_month" }));
    let freight = json!({ "key": freight, "name": { "text": "Frete" }, "value": "1000.00" });

    ana.allow_only(member, &["finance_report:read", "payroll_summary:read"])
        .await;
    let with = ana.chart(&card).await;
    ana.allow_only(member, &["finance_report:read"]).await;
    let without = ana.chart(&card).await;

    let personnel =
        json!({ "key": "personnel", "name": { "code": "personnel" }, "value": "700.00" });
    assert_eq!(with["chart"]["bars"], json!([freight, personnel]));
    assert_eq!(
        with["chart"]["total"],
        json!({ "kind": "all", "value": "1700.00" })
    );
    assert!(!with.to_string().contains(&rateio.to_string()));
    assert_eq!(without["chart"]["bars"], json!([freight]));
    assert_eq!(
        without["chart"]["total"],
        json!({ "kind": "without_personnel", "value": "1000.00" })
    );
    assert_eq!(without["chart"]["notes"][0], "payroll_hidden");
}

#[sqlx::test]
async fn the_past_months_of_a_balance_are_those_of_the_accounts(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let kept = desk.account(500_000).await;
    let removed = desk
        .created(
            "/accounts",
            json!({
                "name": "Antiga", "kind": "cash", "opening_balance": 90_000,
                "opening_on": "2026-01-01"
            }),
        )
        .await;
    let income = desk.category("Vendas", "income", false, None).await;
    let expense = desk.category("Frete", "expense", false, None).await;
    desk.entry(&kept, income, "in", 100_001).await;
    desk.entry(&removed, expense, "out", 90_000).await;
    desk.entry(&kept, income, "in", 3_000).await;
    sqlx::query("UPDATE finance.transactions SET occurred_on = $1 WHERE amount = 3000")
        .bind(brasilia_today() + chrono::Days::new(40))
        .execute(&api.pool)
        .await
        .unwrap();
    let all = balance_card("Saldo");
    let of_removed = card(
        "Antiga",
        "finance.account_balance",
        json!({ "account_id": removed }),
    );
    desk.save(0, &[all.clone(), of_removed.clone()]).await;
    let history = async |card: &Value| {
        let body = Some(json!({ "card_id": card["id"] }));
        let answer = desk.ok("POST", "/dashboard/charts/preview", body).await;
        answer["data"].clone()
    };
    let before = history(&all).await;
    desk.ok("DELETE", &format!("/accounts/{removed}"), None)
        .await;

    let found = history(&all).await;

    assert_eq!(found, before);
    assert_eq!(found["value"], "6030.01", "{found}");
    assert_eq!(found["value"], desk.values().await[0]["value"]);
    assert_eq!(found["comparison"]["value"], "5900.00");
    assert_eq!(found["comparison"]["difference"], "130.01");
    assert_eq!(found["chart"]["notes"], json!(["money_dated_ahead"]));
    let by_month = chart("account_balance_by_month", json!({ "months": 6 }));
    let by_month = desk.chart(&by_month).await;
    assert_eq!(points_of(&found, "value"), points_of(&by_month, "balance"));
    assert_eq!(points_of(&found, "value")[4..], ["5900.00", "6000.01"]);
    let accounts = desk.ok("GET", "/accounts", None).await;
    assert_eq!(accounts["data"][0]["balance"], 603_001, "{accounts}");
    assert_eq!(history(&of_removed).await["state"], "unavailable");

    sqlx::query("UPDATE finance.accounts SET deleted_at = NULL WHERE id = $1::uuid")
        .bind(&removed)
        .execute(&api.pool)
        .await
        .unwrap();
    let restored = history(&of_removed).await;
    assert_eq!(points_of(&restored, "value")[4..], ["900.00", "0.00"]);
    assert_eq!(restored["comparison"]["difference"], "-900.00");
    assert_eq!(history(&all).await, found);
}

#[sqlx::test]
async fn the_charts_of_people_name_them_only_to_who_reads_the_bills(pool: PgPool) {
    let api = Running::start(pool).await;
    let owner = desk(&api).await;
    let bank = owner.account(1_000_000).await;
    let freight = owner.category("Frete", "expense", false, None).await;
    let wages = owner.category("Folha", "expense", true, None).await;
    let sales = owner.category("Vendas", "income", false, None).await;
    for (category, kind, amount) in [
        (freight, "payable", 40_000),
        (freight, "payable", 30_000),
        (wages, "payable", 777_700),
        (sales, "receivable", 20_000),
    ] {
        owner.title(category, kind, "manual", &[(5, amount)]).await;
    }
    for (amount, name, removed) in [
        (40_000_i64, "Oficina Central", false),
        (30_000, "Loja fechada", true),
        (777_700, "Pessoa da folha", false),
        (20_000, "Cliente Novo", false),
    ] {
        sqlx::query(
            "WITH partner AS (
               INSERT INTO party.partners
                 (id, company_id, name, normalized_name, phone, person_kind, types,
                  created_at, deleted_at)
               VALUES (gen_random_uuid(), $1::uuid, $2, lower($2), '+5514999999999',
                       'company', '{customer}', now(), CASE WHEN $3 THEN now() END)
               RETURNING id)
             UPDATE finance.titles t SET partner_id = partner.id
             FROM partner, finance.installments i
             WHERE i.title_id = t.id AND i.amount = $4 AND t.company_id = $1::uuid",
        )
        .bind(&owner.company)
        .bind(name)
        .bind(removed)
        .bind(amount)
        .execute(&api.pool)
        .await
        .unwrap();
    }
    let bars = |answer: &Value| -> Vec<Value> {
        answer["chart"]["bars"]
            .as_array()
            .unwrap()
            .iter()
            .map(|bar| json!([bar["name"], bar["value"]]))
            .collect()
    };

    let user = confirmed_user_ana(&api).await;
    let member = add_ana(&api, &owner.token, &owner.company).await;
    let ana = Desk {
        api: &api,
        token: session_of(&api.pool, user).await,
        company: owner.company.clone(),
    };
    let without_titles = ["finance_report:read", "category:read", "partner:read"];
    ana.allow_only(member.parse().unwrap(), &without_titles)
        .await;
    let paid = chart("paid_by_supplier", json!({ "period": "this_month" }));

    let suppliers = chart("payable_by_supplier", json!({}));
    let to_pay = owner.chart(&suppliers).await;
    assert_eq!(
        bars(&to_pay),
        [
            json!([{ "text": "Oficina Central" }, "400.00"]),
            json!([{ "code": "removed_partner" }, "300.00"]),
        ]
    );
    assert_eq!(
        to_pay["chart"]["total"],
        json!({ "kind": "without_personnel", "value": "700.00" })
    );
    let clients = owner.chart(&chart("receivable_by_client", json!({}))).await;
    assert_eq!(
        bars(&clients),
        [json!([{ "text": "Cliente Novo" }, "200.00"])]
    );
    let categories = owner.chart(&chart("payable_by_category", json!({}))).await;
    assert_eq!(bars(&categories), [json!([{ "text": "Frete" }, "700.00"])]);

    for card in [
        &suppliers,
        &chart("receivable_by_client", json!({})),
        &chart("payable_by_category", json!({})),
    ] {
        assert_hidden(&ana.chart(card).await);
    }

    owner.pay_everything(&bank).await;
    assert_hidden(&ana.chart(&paid).await);
    assert_eq!(bars(&owner.chart(&paid).await), bars(&to_pay));
    let nothing = owner.chart(&suppliers).await;
    assert_eq!(nothing["chart"]["empty"], true, "{nothing}");
    assert_eq!(bars(&nothing), Vec::<Value>::new());

    for text in [to_pay, clients, categories].map(|answer| answer.to_string().to_lowercase()) {
        assert!(
            !text.contains("folha") && !text.contains("7777.00"),
            "{text}"
        );
    }
}

fn assert_hidden(answer: &Value) {
    assert_eq!(answer["state"], "no_permission", "{answer}");
    assert_eq!(answer["chart"], Value::Null, "{answer}");
    let mut answer = answer.clone();
    answer.as_object_mut().unwrap().remove("id");
    let text = answer.to_string();
    for secret in [
        "Oficina",
        "Loja",
        "Cliente",
        "Pessoa",
        "Frete",
        "400.00",
        "300.00",
        "200.00",
        "700.00",
        "removed_partner",
    ] {
        assert!(!text.contains(secret), "{text}");
    }
}

#[sqlx::test]
async fn the_stock_charts_end_at_the_balances_of_the_numbers(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let harvest = desk.harvest_in_progress("soybean").await;
    let shareholder = Uuid::now_v7();
    desk.balance(&soy, None, &harvest, 60_000_000).await;
    for (owner, quantity) in [
        (Uuid::now_v7(), 48_000_000),
        (Uuid::now_v7(), -12_000_000),
        (shareholder, 6_000_000),
    ] {
        desk.balance(&soy, Some(owner), &harvest, quantity).await;
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO finance.settings (company_id, withdrawal_markup_per_sack)
           VALUES ('{0}', 0) ON CONFLICT DO NOTHING;
         INSERT INTO finance.settings_shareholders (company_id, partner_id)
           VALUES ('{0}', '{shareholder}');
         INSERT INTO finance.board_prices
           (id, company_id, product_id, effective_at, price_per_sack, created_at)
           VALUES (gen_random_uuid(), '{0}', '{soy}', now() - interval '1 minute', 11800, now());",
        desk.company
    )))
    .execute(&api.pool)
    .await
    .unwrap();
    let params = |owner: &str| json!({ "product_id": soy, "harvest": harvest, "owner": owner });
    desk.save(
        0,
        &[
            card("Próprio", "inventory.stock", params("company")),
            card("De terceiros", "inventory.stock", params("third_parties")),
        ],
    )
    .await;
    let numbers = desk.values().await;

    let grain = json!({ "product_id": soy, "harvest": harvest, "months": 6 });
    for (id, number, value) in [
        ("own_stock_by_month", &numbers[0], "1000.00"),
        ("third_party_stock_by_month", &numbers[1], "800.00"),
    ] {
        let months = desk.chart(&chart(id, grain.clone())).await;
        assert_eq!(number["value"], value, "{number}");
        assert_eq!(points_of(&months, "stock").last(), Some(&value));
        assert_eq!(months["chart"]["chosen"]["product"]["text"], "Soja");
    }
    let by_harvest = desk
        .chart(&chart("stock_by_harvest", json!({ "product_id": soy })))
        .await;
    assert_eq!(by_harvest["chart"]["total"]["value"], "1000.00");
    let by_product = desk.chart(&chart("stock_by_product", json!({}))).await;
    assert_eq!(by_product["chart"]["bars"][0]["value"], "1000.00");
    assert_eq!(by_product["chart"]["total"], Value::Null);
    let at_price = desk.chart(&chart("stock_at_board_price", json!({}))).await;
    assert_eq!(at_price["chart"]["total"]["value"], "118000.00");
    let lousa = desk
        .chart(&chart(
            "board_price_by_month",
            json!({ "product_id": soy, "months": 6 }),
        ))
        .await;
    assert_eq!(last_value(&lousa), "118.00");
}

#[sqlx::test]
async fn the_past_months_of_the_stock_and_the_lousa_end_at_the_numbers_of_today(pool: PgPool) {
    use chrono::Datelike;

    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let harvest = desk.harvest_in_progress("soybean").await;
    desk.balance(&soy, None, &harvest, 60_000_000).await;
    desk.balance(&soy, Some(Uuid::now_v7()), &harvest, 48_000_000)
        .await;
    let last_month = brasilia_today() - chrono::Days::new(brasilia_today().day().into());
    let (company, neighbour) = (&desk.company, Uuid::now_v7());
    let (before, now) = (
        format!("'{last_month}T15:00:00Z'"),
        "now() - interval '1 second'".to_string(),
    );
    for (owner, quantity, at) in [
        (company.clone(), 12_000_000, &before),
        (company.clone(), 6_000_000, &now),
        (neighbour.to_string(), 30_000_000, &now),
    ] {
        let id = Uuid::now_v7();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, occurred_at, created_at)
               VALUES ('{id}', '{owner}', 'entry', 'manual', {at}, now());
             INSERT INTO inventory.movement_lines
               (movement_id, line, company_id, product_id, harvest_id, quantity, cost)
               VALUES ('{id}', 1, '{owner}', '{soy}', '{harvest}', {quantity}, 0);"
        )))
        .execute(&api.pool)
        .await
        .unwrap();
    }
    for (owner, price, at) in [
        (company.clone(), 11_500, &before),
        (company.clone(), 11_800, &now),
        (neighbour.to_string(), 99_900, &now),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO finance.board_prices
               (id, company_id, product_id, effective_at, price_per_sack, created_at)
               VALUES (gen_random_uuid(), '{owner}', '{soy}', {at}, {price}, now());"
        )))
        .execute(&api.pool)
        .await
        .unwrap();
    }
    let stock = json!({
        "metric": "inventory.stock",
        "params": { "product_id": soy, "harvest": harvest, "owner": "company" }
    });
    let price = json!({ "metric": "finance.board_price", "params": { "product_id": soy } });
    let mut worth = card("Valor", "finance.board_price", json!({ "product_id": soy }));
    worth["formula"] = json!({ "op": "mul", "args": [stock, price] });
    let cards = [
        card("Próprio", "inventory.stock", stock["params"].clone()),
        card("Lousa", "finance.board_price", price["params"].clone()),
        worth,
    ];
    desk.save(0, &cards).await;
    let today = desk.values().await;

    let past = |value: &str| json!({ "value": value });
    let without = json!({ "value": null, "reason": "no_board_price" });
    for (index, earlier, months, difference) in [
        (0, past("700.00"), ["900.00", "1000.00"], "100.00"),
        (1, without.clone(), ["115.00", "118.00"], "3.00"),
        (2, without, ["103500.00", "118000.00"], "14500.00"),
    ] {
        let body = Some(json!({ "card_id": cards[index]["id"] }));
        let answer = desk.ok("POST", "/dashboard/charts/preview", body).await;
        let found = &answer["data"];
        let points = &found["chart"]["series"][0]["points"];
        assert_eq!(points[3], earlier, "{found}");
        assert_eq!(points[4]["value"], months[0]);
        assert_eq!(points[5]["value"], months[1]);
        assert_eq!(found["value"], months[1]);
        assert_eq!(found["value"], today[index]["value"]);
        assert_eq!(found["comparison"]["value"], months[0]);
        assert_eq!(found["comparison"]["difference"], difference);
    }
}

#[sqlx::test]
async fn a_reversal_and_a_transfer_between_companies_are_in_the_past_months_of_the_stock(
    pool: PgPool,
) {
    use chrono::Datelike;

    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let mut desks = Vec::new();
    for (name, document) in [
        ("Matriz", "11.222.333/0001-81"),
        ("Filial", "11.222.333/0002-62"),
    ] {
        let company = json!({ "name": name, "document": document, "kind": "farm" });
        let (status, _, created) = api
            .call("POST", "/companies", Some(&token), None, Some(company))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let desk = Desk {
            api: &api,
            token: token.clone(),
            company: created["data"]["id"].as_str().unwrap().to_string(),
        };
        let diesel = desk
            .created(
                "/products",
                json!({ "name": "Diesel", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }),
            )
            .await;
        desks.push((desk, diesel));
    }
    let ((here, diesel), (there, other_diesel)) = (&desks[0], &desks[1]);
    let last_month = brasilia_today() - chrono::Days::new(brasilia_today().day().into());
    let last_month = format!("{last_month}T15:00:00Z");
    let moved = async |kind: &str, quantity: i64| {
        let mut line = json!({ "product_id": diesel, "quantity": quantity });
        if kind == "entry" {
            line["cost"] = json!(0);
        }
        here.created(
            "/movements",
            json!({ "kind": kind, "occurred_at": last_month, "lines": [line] }),
        )
        .await
    };
    moved("entry", 1_000_000).await;
    let undone = moved("exit", 200_000).await;
    for (at, quantity) in [(Some(&last_month), 100_000), (None, 300_000)] {
        let mut transfer = json!({
            "kind": "transfer",
            "lines": [
                { "product_id": diesel, "quantity": quantity },
                { "company_id": there.company, "product_id": other_diesel, "quantity": quantity }
            ]
        });
        if let Some(at) = at {
            transfer["occurred_at"] = json!(at);
        }
        here.created("/movements", transfer).await;
    }
    let history = async |desk: &Desk<'_>, product: &str| {
        let params = json!({ "product_id": product, "owner": "company" });
        let body = json!({ "card": card("Diesel", "inventory.stock", params) });
        let answer = desk
            .ok("POST", "/dashboard/charts/preview", Some(body))
            .await;
        let found = answer["data"].clone();
        let ends = points_of(&found, "value")[3..].join(" ");
        (ends, found["value"].as_str().unwrap().to_string())
    };

    let expected = |ends: &str, value: &str| (ends.to_string(), value.to_string());
    assert_eq!(
        history(here, diesel).await,
        expected("0.00 700.00 400.00", "400.00")
    );
    here.ok("POST", &format!("/movements/{undone}/reverse"), None)
        .await;
    assert_eq!(
        history(here, diesel).await,
        expected("0.00 900.00 600.00", "600.00")
    );
    assert_eq!(
        history(there, other_diesel).await,
        expected("0.00 100.00 400.00", "400.00")
    );
}

#[sqlx::test]
async fn the_grain_scale_loss_and_input_charts_read_each_modules_own_records(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let category = desk.category("Insumos", "expense", false, None).await;
    let partner = desk
        .created(
            "/partners",
            json!({
                "types": ["producer"], "name": "Segredo do produtor",
                "phone": "(14) 97777-6666", "document": "390.533.447-05"
            }),
        )
        .await;
    let (purchase, sale, loss, input, scale, alias) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let ticket = Uuid::now_v7();
    let (company, today) = (&desk.company, brasilia_today());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO finance.purchases
           (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
           VALUES ('{purchase}', '{company}', '{partner}', '{soy}', 6000000, '{today}', 'pending', now());
         INSERT INTO finance.purchase_items (purchase_id, line, quantity)
           VALUES ('{purchase}', 1, 6000000);
         INSERT INTO finance.sales
           (id, company_id, movement_id, movement_kind, product_id, quantity, sold_on, occurred_at,
            status, created_at)
           VALUES ('{sale}', '{company}', '{sale}', 'exit', '{soy}', 1200000, '{today}', now(),
                   'pending', now());
         INSERT INTO finance.sale_items (sale_id, line, quantity) VALUES ('{sale}', 1, 1200000);
         INSERT INTO finance.input_purchases
           (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
           VALUES ('{input}', '{company}', '{partner}', '{today}', '{category}', 'registered', now());
         INSERT INTO finance.input_purchase_items (input_purchase_id, line, product_id, quantity, cost)
           VALUES ('{input}', 1, gen_random_uuid(), 1, 98765);
         INSERT INTO inventory.movements
           (id, company_id, kind, origin, reason, occurred_at, created_at)
           VALUES ('{loss}', '{company}', 'loss', 'manual', 'Teste', now(), now());
         INSERT INTO inventory.movement_lines
           (movement_id, line, company_id, product_id, quantity, cost)
           VALUES ('{loss}', 1, '{company}', '{soy}', -180000, 0);
         INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
           VALUES ('{scale}', '{company}', 'Balança', gen_random_uuid(), now());
         INSERT INTO weighing.product_aliases
           (id, company_id, scale_id, external_id, normalized_name, product_id, created_at)
           VALUES ('{alias}', '{company}', '{scale}', '1', '', '{soy}', now());
         INSERT INTO weighing.tickets
           (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
            gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
            third_party, sent_fingerprint, created_at)
           VALUES ('{ticket}', '{company}', '{scale}', '1', '1', 'outbound', 1000, 1600, 0, now(),
                   now(), false, 'f', now());
         INSERT INTO weighing.ticket_products (ticket_id, alias_id) VALUES ('{ticket}', '{alias}');"
    )))
    .execute(&api.pool)
    .await
    .unwrap();

    let options = json!({ "product_id": soy, "period": "this_month" });
    let bought = desk
        .chart(&chart("purchases_by_producer", options.clone()))
        .await;
    let sold = desk.chart(&chart("sales_by_buyer", options)).await;
    let months = json!({ "product_id": soy, "months": 6 });
    let scale = desk
        .chart(&chart("scale_movement_by_month", months.clone()))
        .await;
    let lost = desk.chart(&chart("grain_losses_by_month", months)).await;
    let inputs = desk
        .chart(&chart("input_purchases_by_month", json!({ "months": 6 })))
        .await;

    assert_eq!(
        bought["chart"]["bars"][0]["name"],
        json!({ "text": "Segredo do produtor" })
    );
    assert_eq!(bought["chart"]["total"]["value"], "100.00");
    assert_eq!(
        sold["chart"]["bars"][0]["name"],
        json!({ "code": "no_partner" })
    );
    assert_eq!(sold["chart"]["total"]["value"], "20.00");
    assert_eq!(points_of(&scale, "weighed_in").last(), Some(&"0.00"));
    assert_eq!(points_of(&scale, "weighed_out").last(), Some(&"10.00"));
    assert_eq!(points_of(&lost, "lost").last(), Some(&"3.00"));
    assert_eq!(points_of(&inputs, "inputs").last(), Some(&"987.65"));

    let user = confirmed_user_ana(&api).await;
    let member = add_ana(&api, &desk.token, &desk.company).await;
    let member: Uuid = member.parse().unwrap();
    let ana = Desk {
        api: &api,
        token: session_of(&api.pool, user).await,
        company: desk.company.clone(),
    };
    for permission in ["finance_report:read", "purchase:read"] {
        ana.allow_only(member, &[permission]).await;
        let options = json!({ "product_id": soy, "period": "this_month" });
        let hidden = ana.chart(&chart("purchases_by_producer", options)).await;
        assert_hidden(&hidden);
        assert!(!hidden.to_string().contains("Segredo"), "{hidden}");
    }
}

#[sqlx::test]
async fn the_crops_of_a_chart_are_the_ones_a_harvest_can_have(pool: PgPool) {
    let api = Running::start(pool).await;
    let mut kept: Vec<String> = sqlx::query_scalar(
        "SELECT (regexp_matches(pg_get_constraintdef(oid), $re$'([a-z_]+)'$re$, 'g'))[1]
         FROM pg_constraint
         WHERE conrelid = 'inventory.harvests'::regclass AND contype = 'c'
           AND pg_get_constraintdef(oid) LIKE '%crop%'",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap();
    let mut listed = dashboard::CROPS.to_vec();

    kept.sort_unstable();
    listed.sort_unstable();
    assert_eq!(kept, listed);
}

#[sqlx::test]
async fn the_field_charts_equal_the_farms_own_lists_and_need_their_permission(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let farm = json!({
        "name": "Fazenda Boa Vista", "document": "11.222.333/0001-81", "kind": "farm"
    });
    let (status, _, created) = api
        .call("POST", "/companies", Some(&token), None, Some(farm))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let desk = Desk {
        api: &api,
        token,
        company: created["data"]["id"].as_str().unwrap().to_string(),
    };
    let (company, today) = (&desk.company, brasilia_today());
    let harvest = desk.harvest_in_progress("soybean").await;
    let category = desk.category("Serviços", "expense", false, None).await;
    let account = desk.account(0).await;
    for (number, area, grams, cost, paid) in [
        (
            1,
            2_420_000_i64,
            871_200_000_i64,
            60_000_000_i64,
            5_340_000_i64,
        ),
        (2, 30_000, 7_000_000, 100, 7),
        (3, 1_234_567, 0, 0, 0),
    ] {
        let field = Uuid::now_v7();
        let planting = Uuid::now_v7();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO farming.fields (id, company_id, name, area_m2, created_at)
               VALUES ('{field}', '{company}', 'Segredo {number}', {area}, now());
             INSERT INTO farming.plantings
               (id, company_id, field_id, harvest_id, planted_area_m2, created_at)
               VALUES ('{planting}', '{company}', '{field}', '{harvest}', {area}, now());
             INSERT INTO farming.harvest_records
               (id, company_id, planting_id, harvested_on, net_grams, final_grams, created_at)
               SELECT gen_random_uuid(), '{company}', '{planting}', '{today}', 87120000,
                      least({grams} - n * 87120000, 87120000), now()
               FROM generate_series(0, 9) n WHERE {grams} > n * 87120000;
             INSERT INTO farming.applications
               (id, company_id, planting_id, started_on, applied_area_m2, stock_status, created_at)
               VALUES ('{planting}', '{company}', '{planting}', '{today}', 10000, 'posted', now());
             INSERT INTO farming.application_items
               (application_id, product_id, position, dose_per_area, dose_area_unit, quantity,
                movement_id, cost)
               VALUES ('{planting}', gen_random_uuid(), 0, 1, 'hectare', 1, gen_random_uuid(), {cost});
             INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, planting_id, created_at)
               SELECT gen_random_uuid(), '{company}', '{account}', 'out', {paid}, '{today}',
                      'Serviço', 'manual', '{category}', '{planting}', now()
               WHERE {paid} > 0;"
        )))
        .execute(&api.pool)
        .await
        .unwrap();
    }
    let by_month = chart(
        "harvested_by_month",
        json!({ "crop": "soybean", "months": 6 }),
    );
    let of_one_harvest = chart(
        "harvested_by_month",
        json!({ "crop": "soybean", "harvest": harvest, "months": 6 }),
    );
    let by_field = chart("field_cost_per_hectare", json!({ "harvest": harvest }));
    let report = desk
        .ok(
            "GET",
            &format!("/farming/reports/harvest?harvest_id={harvest}"),
            None,
        )
        .await;

    let harvested = desk.chart(&by_month).await;
    let costs = desk.chart(&by_field).await;
    let by_yield = chart("field_yield_per_hectare", json!({ "harvest": harvest }));
    let yields = desk.chart(&by_yield).await;

    assert_eq!(harvested["unit"], "sc", "{harvested}");
    assert_eq!(points_of(&harvested, "harvested").last(), Some(&"14636.67"));
    assert_eq!(costs["unit"], "brl_per_ha", "{costs}");
    assert_eq!(yields["unit"], "sc_per_ha", "{yields}");
    let decimal = |cents: &Value| -> String {
        let cents = cents.as_i64().unwrap();
        format!("{}.{:02}", cents / 100, cents % 100)
    };
    let text = report.to_string();
    let rows = report["data"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{text}"));
    for (chart, figure, largest, count) in [
        (&costs, "cost_per_hectare", "2700.00", 3),
        (&yields, "sacks_per_hectare", "60.00", 2),
    ] {
        let mut listed: Vec<(i64, String, String)> = rows
            .iter()
            .filter(|row| !row[figure].is_null())
            .map(|row| {
                (
                    row[figure].as_i64().unwrap(),
                    row["field_name"].as_str().unwrap().to_string(),
                    decimal(&row[figure]),
                )
            })
            .collect();
        listed.sort_by_key(|(amount, ..)| -amount);
        let listed: Vec<(String, String)> = listed
            .into_iter()
            .map(|(_, name, value)| (name, value))
            .collect();
        let drawn: Vec<(String, String)> = chart["chart"]["bars"]
            .as_array()
            .unwrap()
            .iter()
            .map(|bar| {
                (
                    bar["name"]["text"].as_str().unwrap().to_string(),
                    bar["value"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        assert_eq!(listed[0].1, largest);
        assert_eq!(drawn.len(), count);
        assert_eq!(drawn, listed);
    }
    assert_eq!(costs["chart"]["total"], Value::Null);

    let user = confirmed_user_ana(&api).await;
    let member = add_ana(&api, &desk.token, &desk.company).await;
    let member: Uuid = member.parse().unwrap();
    let ana = Desk {
        api: &api,
        token: session_of(&api.pool, user).await,
        company: desk.company.clone(),
    };
    for (card, needed, other) in [
        (&of_one_harvest, "field_harvest:read", "field_cost:read"),
        (&by_field, "field_cost:read", "field_harvest:read"),
        (&by_yield, "field_cost:read", "field_harvest:read"),
    ] {
        let mine = desk.chart(card).await;
        assert_eq!(
            mine["chart"]["chosen"]["harvest"],
            json!({ "text": "Safra atual soybean" })
        );
        ana.allow_only(member, &[needed]).await;
        let allowed = ana.chart(card).await;
        assert_eq!(allowed["state"], "ok", "{allowed}");
        assert_eq!(
            allowed["chart"]["chosen"]["harvest"],
            json!({ "code": "hidden" })
        );
        assert!(!allowed.to_string().contains("Safra atual"), "{allowed}");
        ana.allow_only(member, &[other]).await;
        let hidden = ana.chart(card).await;
        assert_hidden(&hidden);
        assert!(!hidden.to_string().contains("Segredo"), "{hidden}");
    }
}

#[sqlx::test]
async fn a_withdrawal_with_its_charge_canceled_counts_and_a_reversed_exit_does_not(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soy = desk.grain("Soja", "soybean").await;
    let (company, today) = (&desk.company, brasilia_today());
    let ids: Vec<Uuid> = (0..5).map(|_| Uuid::now_v7()).collect();
    for (id, sacks, status, reversed) in [
        (ids[0], 100, "pending", false),
        (ids[1], 20, "pending", false),
        (ids[2], 7, "canceled", true),
        (ids[3], 5, "reverted", true),
        (ids[4], 3, "canceled", true),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, occurred_at, created_at)
               VALUES ('{id}', '{company}', 'exit', 'manual', now(), now());
             INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, occurred_at, created_at)
               SELECT gen_random_uuid(), '{company}', 'reversal', 'reversal', '{id}', now(), now()
               WHERE {reversed};
             INSERT INTO finance.withdrawals
               (id, company_id, movement_id, producer_id, product_id, quantity, withdrawn_on,
                status, created_at)
               VALUES ('{id}', '{company}', '{id}', gen_random_uuid(), '{soy}', {sacks} * 60000,
                       '{today}', '{status}', now());"
        )))
        .execute(&api.pool)
        .await
        .unwrap();
    }
    let card = chart(
        "withdrawals_by_month",
        json!({ "product_id": soy, "months": 6 }),
    );
    let before = desk.chart(&card).await;

    let canceled = desk
        .ok("POST", &format!("/withdrawals/{}/cancel", ids[1]), None)
        .await;
    let after = desk.chart(&card).await;

    assert_eq!(canceled["data"]["status"], "canceled", "{canceled}");
    assert_eq!(
        points_of(&before, "withdrawn").last(),
        Some(&"120.00"),
        "{before}"
    );
    assert_eq!(after["chart"], before["chart"]);
}

impl Desk<'_> {
    async fn close(&self, company: &str, harvest: &str) {
        sqlx::query(
            "INSERT INTO finance.harvest_closings
               (id, company_id, harvest_id, closed_at, closed_by, partial)
             VALUES ($1, $2::uuid, $3::uuid, now(), $4, false)",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(harvest)
        .bind(Uuid::now_v7())
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn reopen(&self, harvest: &str) {
        sqlx::query(
            "UPDATE finance.harvest_closings
             SET reopened_at = now(), reopened_by = $2, reopen_reason = 'Ajuste'
             WHERE harvest_id = $1::uuid AND reopened_at IS NULL",
        )
        .bind(harvest)
        .bind(Uuid::now_v7())
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn total(&self, path: &str) -> i64 {
        self.ok("GET", path, None).await["meta"]["total"]
            .as_i64()
            .unwrap()
    }

    /// The notice's count, which the card must show too.
    async fn warned(&self) -> i64 {
        let notice = self
            .total("/stock-balances?negative=true&exclude_closed_harvests=true&per_page=1")
            .await;
        assert_eq!(self.values().await[0]["value"], notice.to_string());
        notice
    }

    async fn stored_balances(&self) -> Vec<(Uuid, Option<Uuid>, Option<Uuid>, i64)> {
        sqlx::query_as(
            "SELECT product_id, owner_id, harvest_id, quantity FROM inventory.stock_balances
             WHERE company_id = $1::uuid ORDER BY 1, 2, 3",
        )
        .bind(&self.company)
        .fetch_all(&self.api.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn a_closed_harvest_stops_warning_in_the_notice_and_the_card_until_it_is_reopened(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let soybean = desk.grain("Soja", "soybean").await;
    let corn = desk.grain("Milho", "corn").await;
    let old = desk.harvest_in_progress("soybean").await;
    let new = desk.harvest_in_progress("corn").await;
    for (product, harvest, count) in [(&soybean, &old, 3), (&corn, &new, 2)] {
        for _ in 0..count {
            desk.balance(product, Some(Uuid::now_v7()), harvest, -60_000)
                .await;
        }
    }
    desk.save(
        0,
        &[card(
            "Saldos negativos (quantidade)",
            "inventory.negative_count",
            json!({}),
        )],
    )
    .await;
    let before = desk.stored_balances().await;

    assert_eq!(desk.warned().await, 5);
    desk.close(&Uuid::now_v7().to_string(), &old).await;
    assert_eq!(desk.warned().await, 5);
    desk.close(&desk.company, &old).await;
    assert_eq!(desk.warned().await, 2);
    desk.close(&desk.company, &new).await;
    assert_eq!(desk.warned().await, 0);
    assert_eq!(desk.total("/stock-balances?negative=true").await, 5);
    assert_eq!(desk.total("/grain-debts").await, 5);
    desk.reopen(&new).await;
    assert_eq!(desk.warned().await, 2);
    desk.close(&desk.company, &new).await;
    assert_eq!(desk.warned().await, 0);

    assert_eq!(desk.stored_balances().await, before);
}
