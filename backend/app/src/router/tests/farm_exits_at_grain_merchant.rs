//! #161: a farm reads its own grain leaving the cerealista linked to it. Black box, with the real
//! tickets, links and memberships around the stock.
use super::*;

const PATH: &str = "/movements/at-grain-merchants";
const FARM_DOCUMENT: &str = "11.444.777/0001-61";

struct FarmWorld<'a> {
    merchant: NegativeStockWorld<'a>,
    farm: String,
    partner: String,
    link: String,
}

fn today() -> chrono::NaiveDate {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
}

impl<'a> FarmWorld<'a> {
    /// A farm linked to its producer record in the cerealista, which holds 40.000 kg of its soybean.
    async fn new(api: &'a Running) -> Self {
        let merchant = NegativeStockWorld::new(api).await;
        let (status, _, farm) = api
            .call(
                "POST",
                "/companies",
                Some(&merchant.token),
                None,
                Some(
                    json!({ "name": "Fazenda Exemplo", "document": FARM_DOCUMENT, "kind": "farm" }),
                ),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{farm}");
        let farm = farm["data"]["id"].as_str().unwrap().to_string();
        let partner = merchant
            .producer("Fazenda Exemplo", "(14) 98888-7777", FARM_DOCUMENT)
            .await;
        let link = merchant
            .created(
                "/company-links",
                json!({ "farm_company_id": farm, "partner_id": partner }),
            )
            .await;
        let world = Self {
            merchant,
            farm,
            partner,
            link,
        };
        world.weighed("9201", "inbound", 55_000).await;
        world
    }

    /// A ticket of the farm's grain, already in the cerealista's stock.
    async fn weighed(&self, external_id: &str, direction: &str, gross: i64) -> String {
        let ticket = self
            .merchant
            .ticket(
                external_id,
                direction,
                gross,
                ("15", "Fazenda Exemplo", &self.partner),
            )
            .await;
        self.merchant.to_stock().await;
        ticket
    }

    async fn read(&self, path: &str) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .merchant
            .api
            .call(
                "GET",
                path,
                Some(&self.merchant.token),
                Some(&self.farm),
                None,
            )
            .await;
        (status, answer)
    }

    async fn exits(&self) -> Value {
        let (status, answer) = self.read(PATH).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"].clone()
    }

    async fn change(&self, statement: &'static str, id: &str) {
        sqlx::query(statement)
            .bind(id)
            .execute(&self.merchant.api.pool)
            .await
            .unwrap();
    }

    async fn change_the_document(&self) {
        self.change(
            "UPDATE party.partners SET document = '11144477735' WHERE id = $1::uuid",
            &self.partner,
        )
        .await;
    }
}

fn without_exits(status: &str) -> Value {
    json!([{
        "name": "Cerealista Boa Safra",
        "status": status,
        "recent_count": null,
        "standing_count": null,
        "lines": [],
        "more": false,
        "totals": []
    }])
}

#[sqlx::test]
async fn the_farm_reads_its_exits_and_nothing_else_of_the_cerealista(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = FarmWorld::new(&api).await;
    let merchant = &world.merchant;
    let joao = merchant
        .producer("João", "(14) 98888-7778", "529.982.247-25")
        .await;
    merchant
        .ticket("9202", "inbound", 55_000, ("16", "João", &joao))
        .await;
    merchant.to_stock().await;
    merchant
        .ticket("9203", "outbound", 35_000, ("16", "João", &joao))
        .await;
    let loaded = world.weighed("9204", "outbound", 45_000).await;
    let typed_on = today() - chrono::TimeDelta::days(20);
    merchant
        .created(
            "/movements",
            json!({
                "kind": "exit",
                "reason": "Combinado com o José",
                "counterparty_id": joao,
                "occurred_at": format!("{typed_on}T23:30:00-03:00"),
                "lines": [{
                    "product_id": merchant.soy,
                    "owner_id": world.partner,
                    "harvest_id": merchant.harvest,
                    "quantity": 6_000_000
                }]
            }),
        )
        .await;
    let ticket = merchant.get(&format!("/tickets/{loaded}")).await;
    let weighed_at: chrono::DateTime<chrono::Utc> = ticket["data"]["second_weighing_at"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();

    assert_eq!(
        world.exits().await,
        json!([{
            "name": "Cerealista Boa Safra",
            "status": "ok",
            "recent_count": 2,
            "standing_count": 2,
            "lines": [
                {
                    "day": weighed_at.with_timezone(&chrono_tz::America::Sao_Paulo).date_naive(),
                    "product_name": "Soja",
                    "quantity": 30_000_000,
                    "by_ticket": true,
                    "ticket_code": "TK-9204",
                    "undone": false
                },
                {
                    "day": typed_on,
                    "product_name": "Soja",
                    "quantity": 6_000_000,
                    "by_ticket": false,
                    "ticket_code": null,
                    "undone": false
                }
            ],
            "more": false,
            "totals": [{ "product_name": "Soja", "quantity": 36_000_000 }]
        }])
    );
}

#[sqlx::test]
async fn a_ticket_undone_there_stays_undone_in_the_farm(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = FarmWorld::new(&api).await;
    let ticket = world.weighed("9204", "outbound", 45_000).await;
    assert_eq!(world.exits().await[0]["recent_count"], 1);

    let (status, answer) = world
        .merchant
        .call(
            "POST",
            &format!("/tickets/{ticket}/revert"),
            Some(json!({ "reason": "Peso errado" })),
        )
        .await;
    assert!(status.is_success(), "{answer}");
    api.dispatcher.deliver_pending().await;

    let exits = world.exits().await;
    assert_eq!(exits[0]["recent_count"], 0, "{exits}");
    assert_eq!(exits[0]["lines"].as_array().unwrap().len(), 1, "{exits}");
    assert_eq!(exits[0]["lines"][0]["undone"], true, "{exits}");
    assert_eq!(exits[0]["totals"], json!([]), "{exits}");
}

#[sqlx::test]
async fn the_lines_are_of_the_period_and_one_that_ends_before_it_starts_is_refused(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = FarmWorld::new(&api).await;
    world.weighed("9204", "outbound", 45_000).await;
    let until = |days: i64| format!("{}T23:59:59Z", today() - chrono::TimeDelta::days(days));

    let (status, before) = world.read(&format!("{PATH}?to={}", until(5))).await;
    let (inverted, answer) = world
        .read(&format!("{PATH}?from={}&to={}", until(5), until(6)))
        .await;
    let (without_offset, _) = world.read(&format!("{PATH}?from=2026-01-10")).await;

    assert_eq!(status, StatusCode::OK, "{before}");
    assert_eq!(before["data"][0]["lines"], json!([]));
    assert_eq!(before["data"][0]["recent_count"], 1);
    assert_eq!(inverted, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["code"], "invalid");
    assert_eq!(answer["error"]["field"], "to");
    assert_eq!(without_offset, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn the_exits_stop_as_soon_as_the_partner_the_membership_or_the_link_changes(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = FarmWorld::new(&api).await;
    world.weighed("9204", "outbound", 45_000).await;
    assert_eq!(world.exits().await[0]["status"], "ok");

    world.change_the_document().await;
    assert_eq!(world.exits().await, without_exits("document_mismatch"));

    world
        .change(
            "UPDATE party.partners SET deleted_at = now() WHERE id = $1::uuid",
            &world.partner,
        )
        .await;
    assert_eq!(world.exits().await, without_exits("partner_removed"));

    world
        .change(
            "UPDATE party.members SET deleted_at = now() WHERE company_id = $1::uuid",
            &world.merchant.company,
        )
        .await;
    assert_eq!(world.exits().await, without_exits("forbidden"));

    world
        .change(
            "DELETE FROM party.company_links WHERE id = $1::uuid",
            &world.link,
        )
        .await;
    assert_eq!(world.exits().await, json!([]));
}

#[sqlx::test]
async fn a_key_of_either_company_is_refused_even_with_the_permission(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = FarmWorld::new(&api).await;

    for company in [&world.farm, &world.merchant.company] {
        let key = integration_key(&api, &world.merchant.token, company, &["movement:read"]).await;
        let (own, _, _) = api.call("GET", "/movements", Some(&key), None, None).await;
        let (status, _, answer) = api.call("GET", PATH, Some(&key), None, None).await;

        assert_eq!(own, StatusCode::OK);
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["code"], "forbidden");
    }
}

#[sqlx::test]
async fn an_assistant_connection_is_refused_even_with_the_full_scope(pool: PgPool) {
    let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;

    let (own, _) = mcp_get(&api.router, "/movements", &access, Some(MCP_SECRET)).await;
    let (status, answer) = mcp_get(&api.router, PATH, &access, Some(MCP_SECRET)).await;

    assert_eq!(own, StatusCode::OK);
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
}

#[sqlx::test]
async fn the_read_writes_no_audit_in_either_company(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = FarmWorld::new(&api).await;
    world.weighed("9204", "outbound", 45_000).await;
    let records = async || -> i64 {
        api.dispatcher.deliver_pending().await;
        sqlx::query_scalar("SELECT count(*) FROM audit.change_records")
            .fetch_one(&api.pool)
            .await
            .unwrap()
    };
    let before = records().await;

    assert_eq!(world.exits().await[0]["recent_count"], 1);

    assert_eq!(records().await, before);
}

#[sqlx::test]
async fn the_harvest_record_stops_reading_tickets_when_the_document_changes_and_says_so(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = FarmWorld::new(&api).await;
    let path = format!(
        "/harvest-records/grain-merchant-tickets?weighed_from={}&weighed_to={}",
        today() - chrono::TimeDelta::days(2),
        today()
    );

    let (status, offered) = world.read(&path).await;
    assert_eq!(status, StatusCode::OK, "{offered}");
    assert_eq!(offered["data"][0]["tickets"][0]["code"], "TK-9201");

    world.change_the_document().await;

    let (status, offered) = world.read(&path).await;
    assert_eq!(status, StatusCode::OK, "{offered}");
    assert_eq!(offered["data"][0]["access"], "document_mismatch");
    assert_eq!(offered["data"][0]["tickets"], json!([]));
}
