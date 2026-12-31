use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::tests::{Api, As};
use crate::infra::database::testing::actions;

const ALQUEIRE: i64 = 24_200;

struct Farm {
    api: Api,
    planting_id: String,
    harvest_id: String,
    cerealista: uuid::Uuid,
}

impl Farm {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let soybean = api.harvests.add(
            api.company_id,
            "Soja 2025/26",
            "soybean",
            None,
            ("2025-09-01", "2026-04-30"),
        );
        let parauna = api
            .created("/properties", json!({ "name": "Paraúna" }))
            .await;
        let field = api
            .created(
                "/fields",
                json!({ "property_id": parauna["id"], "name": "Talhão A", "area_m2": 100 * ALQUEIRE }),
            )
            .await;
        let planting = api
            .created(
                "/plantings",
                json!({ "field_id": field["id"], "harvest_id": soybean.id }),
            )
            .await;
        let cerealista = api.partners.add(api.company_id, "Cerealista Boa Safra");
        Self {
            planting_id: planting["id"].as_str().unwrap().to_string(),
            harvest_id: soybean.id.to_string(),
            cerealista,
            api,
        }
    }

    fn load(&self, ticket: &str, net: i64, final_grams: i64) -> Value {
        json!({
            "planting_id": self.planting_id,
            "harvested_on": "2026-03-10",
            "net_grams": net,
            "final_grams": final_grams,
            "destination_id": self.cerealista,
            "ticket_code": ticket,
            "notes": "Carga úmida",
            "weight_confirmed": true,
        })
    }

    async fn get(&self, uri: &str) -> Value {
        let (status, body) = self.api.owner(Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }
}

#[sqlx::test(migrations = false)]
async fn talhao_a_yields_14_520_sacas_60_per_ha_and_costs_45_reais_per_saca(pool: PgPool) {
    let farm = Farm::new(&pool).await;
    let planting_id: uuid::Uuid = farm.planting_id.parse().unwrap();
    farm.api
        .finance
        .add(farm.api.company_id, planting_id, 65_340_000);

    let first = farm
        .api
        .created(
            "/harvest-records",
            farm.load("4521", 90_000_000, 87_120_000),
        )
        .await;
    for ticket in 4522..4531 {
        farm.api
            .created(
                "/harvest-records",
                farm.load(&ticket.to_string(), 90_000_000, 87_120_000),
            )
            .await;
    }
    let costs = farm
        .get(&format!("/plantings/{}/costs", farm.planting_id))
        .await;

    assert_eq!(first["field_name"], "Talhão A");
    assert_eq!(first["property_name"], "Paraúna");
    assert_eq!(first["harvest_name"], "Soja 2025/26");
    assert_eq!(first["destination_name"], "Cerealista Boa Safra");
    assert_eq!(first["ticket_code"], "4521");
    assert_eq!(costs["final_grams"], 871_200_000);
    assert_eq!(costs["net_grams"], 900_000_000);
    assert_eq!(costs["sacks"], 1_452_000);
    assert_eq!(costs["sacks_per_hectare"], 6_000);
    assert_eq!(costs["sacks_per_alqueire_paulista"], 14_520);
    assert_eq!(costs["sacks_per_alqueire_mineiro"], 29_040);
    assert_eq!(costs["total"], 65_340_000);
    assert_eq!(costs["cost_per_sack"], 4_500);
    assert_eq!(costs["cost_per_hectare"], 270_000);
    let other_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type <> 'ActionPerformed'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(other_events, 0);
    let recorded = actions(&pool).await;
    let register = recorded
        .iter()
        .find(|action| action.action == "farming.harvest_record.register")
        .unwrap();
    assert_eq!(register.personal_fields, ["/notes"]);
    assert_eq!(register.subject_ids, [farm.cerealista]);
}

#[sqlx::test(migrations = false)]
async fn a_final_above_the_net_a_zero_weight_or_a_future_date_answers_422(pool: PgPool) {
    let farm = Farm::new(&pool).await;
    let mut future = farm.load("1", 10, 10);
    future["harvested_on"] = json!("2999-01-01");

    let mut found = Vec::new();
    for body in [farm.load("1", 10, 11), farm.load("1", 0, 0), future] {
        let (status, body) = farm
            .api
            .owner(Method::POST, "/harvest-records", Some(body))
            .await;
        found.push((
            status,
            body["error"]["code"].clone(),
            body["error"]["field"].clone(),
        ));
    }

    assert_eq!(
        found,
        [
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!("invalid"),
                json!("final_grams")
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!("invalid"),
                json!("net_grams")
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!("invalid"),
                json!("harvested_on")
            ),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_comparison_lists_every_plantio_with_its_figures_and_the_safras_totals(pool: PgPool) {
    let farm = Farm::new(&pool).await;
    let loose = farm
        .api
        .created(
            "/fields",
            json!({ "name": "Talhão Solto", "area_m2": 10 * ALQUEIRE }),
        )
        .await;
    let without = farm
        .api
        .created(
            "/plantings",
            json!({ "field_id": loose["id"], "harvest_id": farm.harvest_id }),
        )
        .await;
    farm.api.finance.add(
        farm.api.company_id,
        without["id"].as_str().unwrap().parse().unwrap(),
        100_000,
    );
    farm.api
        .stock
        .use_outside_fields(farm.api.company_id, farm.harvest_id.parse().unwrap(), 7_000);
    farm.api
        .finance
        .add_general(farm.api.company_id, "2025-12-01", 23_000);
    for ticket in 4521..4531 {
        farm.api
            .created(
                "/harvest-records",
                farm.load(&ticket.to_string(), 90_000_000, 87_120_000),
            )
            .await;
    }

    let comparison = farm
        .get(&format!(
            "/farming/reports/harvest?harvest_id={}",
            farm.harvest_id
        ))
        .await;
    let (missing, _) = farm
        .api
        .owner(Method::GET, "/farming/reports/harvest", None)
        .await;
    let (forbidden, _) = farm
        .api
        .call(
            As::Member(&["field_harvest:read"]),
            Method::GET,
            &format!("/farming/reports/harvest?harvest_id={}", farm.harvest_id),
            None,
        )
        .await;

    let rows = comparison["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["field_name"], "Talhão Solto");
    assert_eq!(rows[0]["property_name"], Value::Null);
    assert_eq!(rows[0]["total"], 100_000);
    assert_eq!(rows[0]["cost_per_alqueire_paulista"], 10_000);
    assert_eq!(rows[0]["sacks"], Value::Null);
    assert_eq!(rows[0]["sacks_per_hectare"], Value::Null);
    assert_eq!(rows[0]["cost_per_sack"], Value::Null);
    assert_eq!(rows[1]["field_name"], "Talhão A");
    assert_eq!(rows[1]["planted_area_m2"], 100 * ALQUEIRE);
    assert_eq!(rows[1]["sacks"], 1_452_000);
    assert_eq!(rows[1]["sacks_per_alqueire_paulista"], 14_520);
    assert_eq!(rows[1]["cost_per_sack"], 0);
    let totals = &comparison["totals"];
    assert_eq!(totals["planted_area_m2"], 110 * ALQUEIRE);
    assert_eq!(totals["total"], 100_000);
    assert_eq!(totals["final_grams"], 871_200_000);
    assert_eq!(totals["sacks"], 1_452_000);
    assert_eq!(comparison["harvest_name"], "Soja 2025/26");
    assert_eq!(comparison["applications_total"], 0);
    assert_eq!(comparison["used_outside_fields"], 7_000);
    assert_eq!(comparison["general_expenses"], 23_000);
    assert_eq!(comparison["payroll_hidden"], false);
    assert_eq!(missing, StatusCode::BAD_REQUEST);
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn colheitas_need_field_harvest_permissions_and_stay_in_their_company(pool: PgPool) {
    let farm = Farm::new(&pool).await;
    let record = farm
        .api
        .created("/harvest-records", farm.load("4521", 1_000, 900))
        .await;
    let uri = format!("/harvest-records/{}", record["id"].as_str().unwrap());
    let stranger = Api::new(&pool).await;

    let (create, _) = farm
        .api
        .call(
            As::Member(&["field_harvest:read"]),
            Method::POST,
            "/harvest-records",
            Some(farm.load("1", 10, 10)),
        )
        .await;
    let (read, _) = farm
        .api
        .call(As::Member(&["field:read"]), Method::GET, &uri, None)
        .await;
    let (update, _) = farm
        .api
        .call(
            As::Member(&["field_harvest:read"]),
            Method::PATCH,
            &uri,
            Some(json!({ "final_grams": 800 })),
        )
        .await;
    let (delete, _) = farm
        .api
        .call(
            As::Member(&["field_harvest:update"]),
            Method::DELETE,
            &uri,
            None,
        )
        .await;
    let (purge, _) = farm
        .api
        .call(
            As::Member(&["field_harvest:delete"]),
            Method::POST,
            &format!("{uri}/purge"),
            None,
        )
        .await;
    let (elsewhere, _) = stranger.owner(Method::GET, &uri, None).await;
    let (unknown, _) = farm
        .api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "planting_id": farm.planting_id })),
        )
        .await;
    let (updated, changed) = farm
        .api
        .call(
            As::Member(&["field_harvest:update"]),
            Method::PATCH,
            &uri,
            Some(json!({ "final_grams": 800, "notes": null })),
        )
        .await;
    let (listed, list) = farm
        .api
        .call(
            As::Member(&["field_harvest:read"]),
            Method::GET,
            &format!(
                "/harvest-records?ticket_code=4521&planting_id={}",
                farm.planting_id
            ),
            None,
        )
        .await;
    let (removed, _) = farm
        .api
        .call(
            As::Member(&["field_harvest:delete"]),
            Method::DELETE,
            &uri,
            None,
        )
        .await;
    let (purged, _) = farm
        .api
        .owner(Method::POST, &format!("{uri}/purge"), None)
        .await;

    assert_eq!(
        [create, read, update, delete, purge],
        [StatusCode::FORBIDDEN; 5]
    );
    assert_eq!(elsewhere, StatusCode::NOT_FOUND);
    assert_eq!(unknown, StatusCode::BAD_REQUEST);
    assert_eq!(updated, StatusCode::OK);
    assert_eq!(changed["data"]["final_grams"], 800);
    assert_eq!(changed["data"]["notes"], Value::Null);
    assert_eq!(listed, StatusCode::OK);
    assert_eq!(list["meta"]["total"], 1);
    assert_eq!(removed, StatusCode::OK);
    assert_eq!(purged, StatusCode::OK);
    let recorded: Vec<String> = actions(&pool)
        .await
        .into_iter()
        .map(|action| action.action)
        .filter(|action| action.starts_with("farming.harvest_record"))
        .collect();
    assert_eq!(
        recorded,
        [
            "farming.harvest_record.register",
            "farming.harvest_record.update",
            "farming.harvest_record.remove",
            "farming.harvest_record.purge",
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_load_over_100_tonnes_answers_422_on_register_and_update_and_exactly_100_is_accepted(
    pool: PgPool,
) {
    let farm = Farm::new(&pool).await;
    let message = "O peso não pode passar de 100 toneladas.";

    let (over, over_body) = farm
        .api
        .owner(
            Method::POST,
            "/harvest-records",
            Some(farm.load("1", 100_000_001, 100_000_000)),
        )
        .await;
    let limit = farm
        .api
        .created("/harvest-records", farm.load("2", 100_000_000, 100_000_000))
        .await;
    let uri = format!("/harvest-records/{}", limit["id"].as_str().unwrap());
    let (patched, patched_body) = farm
        .api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "net_grams": 100_000_001 })),
        )
        .await;
    let kept = farm.get(&uri).await;

    assert_eq!(over, StatusCode::UNPROCESSABLE_ENTITY, "{over_body}");
    assert_eq!(over_body["error"]["code"], "invalid");
    assert_eq!(over_body["error"]["field"], "net_grams");
    assert_eq!(over_body["error"]["message"], message);
    assert_eq!(patched, StatusCode::UNPROCESSABLE_ENTITY, "{patched_body}");
    assert_eq!(patched_body["error"]["field"], "net_grams");
    assert_eq!(patched_body["error"]["message"], message);
    assert_eq!(kept["net_grams"], 100_000_000);
}

#[sqlx::test(migrations = false)]
async fn a_heavy_load_and_a_repeated_ticket_answer_422_until_each_is_confirmed(pool: PgPool) {
    let farm = Farm::new(&pool).await;
    farm.api
        .created("/harvest-records", farm.load("T-1", 30_000_000, 28_500_000))
        .await;
    let mut body = farm.load("t-1", 60_000_000, 58_000_000);
    body["weight_confirmed"] = json!(false);
    let post = async |body: &Value| {
        farm.api
            .owner(Method::POST, "/harvest-records", Some(body.clone()))
            .await
    };

    let (heavy, heavy_body) = post(&body).await;
    body["weight_confirmed"] = json!(true);
    let (repeated, repeated_body) = post(&body).await;
    body["ticket_code_confirmed"] = json!(true);
    let (saved, saved_body) = post(&body).await;
    let uri = format!(
        "/harvest-records/{}",
        saved_body["data"]["id"].as_str().unwrap()
    );
    let (patched, patched_body) = farm
        .api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "net_grams": 61_000_000 })),
        )
        .await;
    let (confirmed, _) = farm
        .api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "net_grams": 61_000_000, "weight_confirmed": true })),
        )
        .await;

    assert_eq!(heavy, StatusCode::UNPROCESSABLE_ENTITY, "{heavy_body}");
    assert_eq!(heavy_body["error"]["code"], "weight_confirmation_required");
    assert_eq!(heavy_body["error"]["field"], "net_grams");
    assert_eq!(
        repeated,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{repeated_body}"
    );
    assert_eq!(
        repeated_body["error"],
        json!({
            "code": "ticket_code_confirmation_required",
            "field": "ticket_code",
            "message": "O ticket t-1 já está em outra colheita: 10/03/2026, Talhão A, 30.000 kg \
                        de peso líquido. Confirme para salvar assim mesmo.",
        })
    );
    assert_eq!(saved, StatusCode::CREATED, "{saved_body}");
    assert_eq!(patched, StatusCode::UNPROCESSABLE_ENTITY, "{patched_body}");
    assert_eq!(
        patched_body["error"]["code"],
        "weight_confirmation_required"
    );
    assert_eq!(confirmed, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn totals_that_do_not_fit_answer_422_planting_cost_overflow_on_both_reports(pool: PgPool) {
    let farm = Farm::new(&pool).await;
    for _ in 0..2 {
        sqlx::query(
            "INSERT INTO farming.harvest_records
               (id, company_id, planting_id, harvested_on, net_grams, final_grams, created_at)
             VALUES (gen_random_uuid(), $1, $2::uuid, '2026-03-10', $3, $3, now())",
        )
        .bind(farm.api.company_id)
        .bind(&farm.planting_id)
        .bind(i64::MAX - 1)
        .execute(&pool)
        .await
        .unwrap();
    }

    let (costs, costs_body) = farm
        .api
        .owner(
            Method::GET,
            &format!("/plantings/{}/costs", farm.planting_id),
            None,
        )
        .await;
    let (report, report_body) = farm
        .api
        .owner(
            Method::GET,
            &format!("/farming/reports/harvest?harvest_id={}", farm.harvest_id),
            None,
        )
        .await;

    for (status, body) in [(costs, costs_body), (report, report_body)] {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "planting_cost_overflow");
    }
}

#[sqlx::test(migrations = false)]
async fn a_ticket_of_the_linked_cerealista_is_offered_chosen_and_cleared(pool: PgPool) {
    let farm = Farm::new(&pool).await;
    let tickets = &farm.api.tickets;
    let merchant = tickets.link(farm.api.company_id, "Cerealista Boa Safra", true);
    let id = tickets.ticket(&merchant, "4521", "2026-03-10T12:00:00Z", 30_000_000);
    let period = "weighed_from=2026-03-01&weighed_to=2026-03-31";
    let list = format!("/harvest-records/grain-merchant-tickets?{period}");

    let offered = farm.get(&list).await;
    let mut load = farm.load("4521", 30_000_000, 29_000_000);
    load["ticket"] = json!({ "grain_merchant_id": merchant.company_id, "id": id });
    let saved = farm.api.created("/harvest-records", load).await;
    let used = farm.get(&list).await;
    let uri = format!("/harvest-records/{}", saved["id"].as_str().unwrap());
    let (status, cleared) = farm
        .api
        .owner(Method::PATCH, &uri, Some(json!({ "ticket": null })))
        .await;
    let (reader, _) = farm
        .api
        .call(
            As::Member(&["field_harvest:read"]),
            Method::GET,
            &list,
            None,
        )
        .await;

    assert_eq!(
        offered,
        json!([{
            "grain_merchant_id": merchant.company_id,
            "grain_merchant_name": "Cerealista Boa Safra",
            "access": "ok",
            "tickets": [{
                "id": id,
                "code": "4521",
                "product_name": "Soja",
                "weighed_on": "2026-03-10",
                "net_grams": 30_000_000,
                "final_grams": 29_000_000,
                "used": false,
                "uses": [],
            }],
            "more": false,
        }])
    );
    assert_eq!(
        saved["ticket"],
        json!({
            "grain_merchant_id": merchant.company_id,
            "grain_merchant_name": "Cerealista Boa Safra",
            "code": "4521",
            "weighed_on": "2026-03-10",
            "net_grams": 30_000_000,
            "final_grams": 29_000_000,
            "state": "same",
        }),
        "the ticket's id is only in the list it is chosen from"
    );
    assert_eq!(used[0]["tickets"][0]["used"], true);
    let uses = &used[0]["tickets"][0]["uses"];
    assert_eq!(uses[0]["harvest_record_id"], saved["id"]);
    assert_eq!(uses[0]["net_grams"], 30_000_000);
    assert_eq!(uses[0]["field_name"], saved["field_name"]);
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["data"]["ticket"], Value::Null);
    assert_eq!(cleared["data"]["ticket_code"], "4521");
    assert_eq!(reader, StatusCode::FORBIDDEN);
}
