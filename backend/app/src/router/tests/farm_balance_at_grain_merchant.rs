use uuid::Uuid;

use super::*;

const FARM_DOCUMENT: &str = "11.444.777/0001-61";

struct World {
    api: Running,
    token: String,
    merchant: String,
    farm: String,
    partner: String,
    link: String,
    farm_harvest: String,
    merchant_harvest: String,
}

impl World {
    /// A farm linked to its partner record in the cerealista, which holds 3.000.000 g of its
    /// soybean, 9.000.000 g of another producer's and 9.000.000 g of its own.
    async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let merchant = api.company_of(&token).await;
        let mut world = Self {
            api,
            token,
            merchant,
            farm: String::new(),
            partner: String::new(),
            link: String::new(),
            farm_harvest: String::new(),
            merchant_harvest: String::new(),
        };
        let merchant = world.merchant.clone();
        world.farm = world
            .created(
                None,
                "/companies",
                json!({ "name": "Fazenda Boa Vista", "document": FARM_DOCUMENT, "kind": "farm" }),
            )
            .await;
        let farm = world.farm.clone();
        world.partner = world
            .created(
                Some(&merchant),
                "/partners",
                json!({ "name": "Fazenda Boa Vista", "phone": "(14) 98888-7777", "document": FARM_DOCUMENT, "types": ["producer"] }),
            )
            .await;
        world.link = world
            .created(
                Some(&merchant),
                "/company-links",
                json!({ "farm_company_id": farm, "partner_id": world.partner }),
            )
            .await;
        let harvest = |name: &str| json!({ "name": name, "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" });
        world.farm_harvest = world
            .created(Some(&farm), "/harvests", harvest("Safra da fazenda"))
            .await;
        world.merchant_harvest = world
            .created(Some(&merchant), "/harvests", harvest("Soja 25/26"))
            .await;
        let soybean = world
            .created(
                Some(&merchant),
                "/products",
                json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }),
            )
            .await;
        for (owner, quantity) in [
            (Some(world.partner.parse().unwrap()), 3_000_000_i64),
            (Some(Uuid::now_v7()), 9_000_000),
            (None, 9_000_000),
        ] {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1::uuid, $2::uuid, $3, $4::uuid, $5, 0)",
            )
            .bind(&merchant)
            .bind(&soybean)
            .bind(owner)
            .bind(&world.merchant_harvest)
            .bind(quantity)
            .execute(&world.api.pool)
            .await
            .unwrap();
        }
        world
    }

    async fn created(&self, company: Option<&str>, path: &str, body: Value) -> String {
        let (status, _, answer) = self
            .api
            .call("POST", path, Some(&self.token), company, Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
        answer["data"]["id"].as_str().unwrap().to_string()
    }

    async fn read(&self, query: &str) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call(
                "GET",
                &format!("/stock-balances/at-grain-merchants{query}"),
                Some(&self.token),
                Some(&self.farm),
                None,
            )
            .await;
        (status, answer)
    }

    async fn balances(&self) -> Value {
        let (status, answer) = self
            .read(&format!("?harvest_id={}", self.farm_harvest))
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"].clone()
    }

    fn line_without_balance(&self, status: &str) -> Value {
        json!({
            "lines": [{
                "link_id": self.link,
                "grain_merchant": { "id": self.merchant, "name": "Cerealista Boa Safra" },
                "status": status,
                "harvests": [],
                "quantity": null
            }],
            "quantity": 0
        })
    }

    async fn change(&self, statement: &'static str, id: &str) {
        sqlx::query(statement)
            .bind(id)
            .execute(&self.api.pool)
            .await
            .unwrap();
    }
}

#[sqlx::test]
async fn the_farm_reads_only_its_own_grain_at_the_linked_cerealista(pool: PgPool) {
    let world = World::start(pool).await;

    let balances = world.balances().await;

    assert_eq!(
        balances,
        json!({
            "lines": [{
                "link_id": world.link,
                "grain_merchant": { "id": world.merchant, "name": "Cerealista Boa Safra" },
                "status": "ok",
                "harvests": [{
                    "name": "Soja 25/26",
                    "starts_on": "2025-09-01",
                    "ends_on": "2026-04-30",
                    "quantity": 3_000_000
                }],
                "quantity": 3_000_000
            }],
            "quantity": 3_000_000
        })
    );
}

#[sqlx::test]
async fn the_request_never_chooses_the_owner_nor_a_harvest_of_the_cerealista(pool: PgPool) {
    let world = World::start(pool).await;

    let (status, answer) = world
        .read(&format!(
            "?harvest_id={}&owner_id={}&company_stock=true",
            world.farm_harvest,
            Uuid::now_v7()
        ))
        .await;
    let (of_the_merchant, _) = world
        .read(&format!("?harvest_id={}", world.merchant_harvest))
        .await;
    let (without_harvest, _) = world.read("").await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["data"]["quantity"], 3_000_000);
    assert_eq!(of_the_merchant, StatusCode::NOT_FOUND);
    assert_eq!(without_harvest, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn the_balance_stops_as_soon_as_the_partner_the_membership_or_the_link_changes(pool: PgPool) {
    let world = World::start(pool).await;

    world
        .change(
            "UPDATE party.partners SET document = '11144477735' WHERE id = $1::uuid",
            &world.partner,
        )
        .await;
    assert_eq!(
        world.balances().await,
        world.line_without_balance("document_mismatch")
    );

    world
        .change(
            "UPDATE party.partners SET deleted_at = now() WHERE id = $1::uuid",
            &world.partner,
        )
        .await;
    assert_eq!(
        world.balances().await,
        world.line_without_balance("partner_removed")
    );

    world
        .change(
            "UPDATE party.members SET deleted_at = now() WHERE company_id = $1::uuid",
            &world.merchant,
        )
        .await;
    assert_eq!(
        world.balances().await,
        world.line_without_balance("forbidden")
    );

    world
        .change(
            "DELETE FROM party.company_links WHERE id = $1::uuid",
            &world.link,
        )
        .await;
    assert_eq!(
        world.balances().await,
        json!({ "lines": [], "quantity": 0 })
    );
}

#[sqlx::test]
async fn an_integration_key_of_the_farm_is_refused_even_with_the_permission(pool: PgPool) {
    let world = World::start(pool).await;
    let key = integration_key(
        &world.api,
        &world.token,
        &world.farm,
        &["stock_balance:read"],
    )
    .await;
    let path = format!(
        "/stock-balances/at-grain-merchants?harvest_id={}",
        world.farm_harvest
    );

    let (own, _, _) = world
        .api
        .call("GET", "/stock-balances", Some(&key), None, None)
        .await;
    let (status, _, answer) = world.api.call("GET", &path, Some(&key), None, None).await;

    assert_eq!(own, StatusCode::OK);
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["error"]["code"], "forbidden");
}

#[sqlx::test]
async fn a_removed_cerealista_has_no_line(pool: PgPool) {
    let world = World::start(pool).await;

    world
        .change(
            "UPDATE party.companies SET deleted_at = now() WHERE id = $1::uuid",
            &world.merchant,
        )
        .await;

    assert_eq!(
        world.balances().await,
        json!({ "lines": [], "quantity": 0 })
    );
}

#[sqlx::test]
async fn an_assistant_connection_is_refused_even_with_the_full_scope(pool: PgPool) {
    let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
    let path = format!(
        "/stock-balances/at-grain-merchants?harvest_id={}",
        Uuid::now_v7()
    );

    let (own, _) = mcp_get(&api.router, "/stock-balances", &access, Some(MCP_SECRET)).await;
    let (status, answer) = mcp_get(&api.router, &path, &access, Some(MCP_SECRET)).await;

    assert_eq!(own, StatusCode::OK);
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
}
