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
