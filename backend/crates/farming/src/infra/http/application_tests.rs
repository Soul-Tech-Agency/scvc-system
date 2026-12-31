use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use shared_kernel::Caller;
use shared_kernel::events::{
    Event, EventEnvelope, FieldApplicationItemCost, FieldApplicationReversalRejected,
    FieldApplicationReversalRequested, FieldApplicationStockPosted, FieldApplicationStockRejected,
    FieldApplicationStockRequested, FieldApplicationStockReversed,
};
use sqlx::PgPool;
use uuid::Uuid;

use super::tests::{Api, As};
use crate::application::ports::product_catalog::CatalogProduct;

const ALQUEIRE: i64 = 24_200;

struct Farm {
    api: Api,
    pool: PgPool,
    planting_id: Uuid,
    harvest_id: Uuid,
    disperse: CatalogProduct,
}

impl Farm {
    async fn new(pool: PgPool, disperse_ml: i64) -> Self {
        let api = Api::new(&pool).await;
        let parauna = api
            .created("/properties", json!({ "name": "Paraúna" }))
            .await;
        let field = api
            .created(
                "/fields",
                json!({ "property_id": parauna["id"], "name": "Talhão A", "area_m2": 100 * ALQUEIRE }),
            )
            .await;
        let soybean = api.harvests.add(
            api.company_id,
            "Soja 2025/26",
            "soybean",
            None,
            ("2025-09-01", "2026-04-30"),
        );
        let planting = api
            .created(
                "/plantings",
                json!({ "field_id": field["id"], "harvest_id": soybean.id }),
            )
            .await;
        let disperse = api
            .products
            .add(api.company_id, "Disperse", "agrochemical", "liter");
        api.stock.set(api.company_id, disperse.id, disperse_ml);
        Self {
            planting_id: planting["id"].as_str().unwrap().parse().unwrap(),
            harvest_id: soybean.id,
            api,
            pool,
            disperse,
        }
    }

    fn body(&self, items: Value) -> Value {
        json!({
            "planting_id": self.planting_id,
            "started_on": "2025-11-10",
            "ended_on": "2025-11-11",
            "area_per_pump_m2": 10 * ALQUEIRE,
            "operation": "spraying",
            "notes": "Vento fraco",
            "items": items,
        })
    }

    fn disperse_item(&self, quantity: i64) -> Value {
        json!({
            "product_id": self.disperse.id,
            "dose_per_area": 100,
            "dose_area_unit": "alqueire_paulista",
            "quantity": quantity,
        })
    }

    async fn register(&self, quantity: i64) -> Value {
        self.api
            .created(
                "/field-applications",
                self.body(json!([self.disperse_item(quantity)])),
            )
            .await
    }

    async fn published<E: Event>(&self) -> Vec<E> {
        let rows: Vec<Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY created_at, id",
        )
        .bind(E::TYPE)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|row| {
                serde_json::from_value::<EventEnvelope>(row)
                    .unwrap()
                    .decode()
                    .unwrap()
            })
            .collect()
    }

    async fn deliver<E: Event>(&self, event: &E) {
        let envelope = EventEnvelope::new(&Caller::system(None), event);
        let subscribers = crate::infra::events::subscribers(self.pool.clone());
        let subscriber = subscribers
            .iter()
            .find(|subscriber| subscriber.event_type() == envelope.event_type)
            .unwrap();
        subscriber.handle(&envelope).await.unwrap();
        subscriber.handle(&envelope).await.unwrap();
    }

    async fn get(&self, uri: &str) -> Value {
        let (status, body) = self.api.owner(Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn post(&self, uri: &str) -> (StatusCode, Value) {
        self.api.owner(Method::POST, uri, None).await
    }

    fn application_id(application: &Value) -> Uuid {
        application["id"].as_str().unwrap().parse().unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn an_application_asks_the_stock_is_posted_counts_in_the_cost_and_is_canceled(pool: PgPool) {
    let farm = Farm::new(pool, 30_000).await;

    let application = farm.register(10_000).await;
    let id = Farm::application_id(&application);
    let uri = format!("/field-applications/{id}");

    assert_eq!(application["stock_status"], "requested");
    assert_eq!(application["pumps"], 1_000);
    assert_eq!(application["items"][0]["dose_per_pump"], 1_000);
    assert_eq!(application["items"][0]["quantity"], 10_000);
    assert_eq!(application["items"][0]["product_name"], "Disperse");
    assert_eq!(application["field_name"], "Talhão A");
    assert_eq!(application["property_name"], "Paraúna");
    assert_eq!(application["harvest_name"], "Soja 2025/26");
    let requested = farm.published::<FieldApplicationStockRequested>().await;
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0].application_id, id);
    assert_eq!(requested[0].harvest_id, farm.harvest_id);
    assert_eq!(
        requested[0].occurred_at.to_rfc3339(),
        "2025-11-10T03:00:00+00:00"
    );
    assert_eq!(requested[0].items[0].quantity, 10_000);

    let movement_id = Uuid::now_v7();
    farm.deliver(&FieldApplicationStockPosted {
        application_id: id,
        company_id: farm.api.company_id,
        items: vec![FieldApplicationItemCost {
            product_id: farm.disperse.id,
            movement_id,
            cost: 50_000,
        }],
    })
    .await;

    let posted = farm.get(&uri).await;
    assert_eq!(posted["stock_status"], "posted");
    assert_eq!(posted["items"][0]["cost"], 50_000);
    assert_eq!(posted["items"][0]["movement_id"], movement_id.to_string());
    assert_eq!(posted["cost"], 50_000);
    let costs = farm
        .get(&format!("/plantings/{}/costs", farm.planting_id))
        .await;
    assert_eq!(costs["applications"].as_array().unwrap().len(), 1);
    assert_eq!(costs["applications"][0]["started_on"], "2025-11-10");
    assert_eq!(costs["applications"][0]["operation"], "spraying");
    assert_eq!(costs["applications_total"], 50_000);
    assert_eq!(costs["total"], 50_000);
    assert_eq!(costs["cost_per_hectare"], 207);
    assert_eq!(costs["cost_per_alqueire_paulista"], 500);
    assert_eq!(costs["cost_per_alqueire_mineiro"], 1_000);

    let (status, canceling) = farm.post(&format!("{uri}/cancel")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(canceling["data"]["stock_status"], "reversal_requested");
    assert_eq!(
        farm.published::<FieldApplicationReversalRequested>()
            .await
            .len(),
        1
    );
    let (status, waiting) = farm.post(&format!("{uri}/cancel")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(waiting["error"]["code"], "application_awaiting_stock");

    farm.deliver(&FieldApplicationReversalRejected {
        application_id: id,
        company_id: farm.api.company_id,
        code: "movement_not_found".to_string(),
    })
    .await;
    let refused = farm.get(&uri).await;
    assert_eq!(refused["stock_status"], "posted");
    assert_eq!(refused["stock_rejection"], "movement_not_found");

    let (status, _) = farm.post(&format!("{uri}/cancel")).await;
    assert_eq!(status, StatusCode::OK);
    farm.deliver(&FieldApplicationStockReversed {
        application_id: id,
        company_id: farm.api.company_id,
    })
    .await;

    let canceled = farm.get(&uri).await;
    assert_eq!(canceled["stock_status"], "canceled");
    assert_eq!(canceled["items"][0]["cost"], 50_000);
    let costs = farm
        .get(&format!("/plantings/{}/costs", farm.planting_id))
        .await;
    assert_eq!(costs["applications"], json!([]));
    assert_eq!(costs["total"], 0);
    let listed = farm
        .get(&format!(
            "/field-applications?planting_id={}",
            farm.planting_id
        ))
        .await;
    assert_eq!(listed[0]["id"], id.to_string());
    let (status, again) = farm.post(&format!("{uri}/cancel")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(again["error"]["code"], "application_canceled");
    let audits: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'payload'->>'action' FROM outbox.events
         WHERE event_type = 'ActionPerformed'
           AND payload->'payload'->>'action' LIKE 'farming.application.%'
         ORDER BY created_at, id",
    )
    .fetch_all(&farm.pool)
    .await
    .unwrap();
    assert_eq!(
        audits,
        [
            "farming.application.register",
            "farming.application.apply_stock_result",
            "farming.application.cancel",
            "farming.application.apply_stock_result",
            "farming.application.cancel",
            "farming.application.apply_stock_result",
        ]
    );
    let personal: Value = sqlx::query_scalar(
        "SELECT payload->'payload'->'personal_fields' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'farming.application.register'",
    )
    .fetch_one(&farm.pool)
    .await
    .unwrap();
    assert_eq!(personal, json!(["/notes"]));
}

#[sqlx::test(migrations = false)]
async fn a_shortage_answers_422_and_writes_nothing_and_a_rejected_one_is_resent_or_canceled(
    pool: PgPool,
) {
    let farm = Farm::new(pool, 5_000).await;

    let (status, short) = farm
        .api
        .owner(
            Method::POST,
            "/field-applications",
            Some(farm.body(json!([farm.disperse_item(10_000)]))),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(short["error"]["code"], "insufficient_stock");
    assert_eq!(
        short["error"]["message"],
        "Saldo insuficiente de Disperse no estoque."
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM farming.applications")
        .fetch_one(&farm.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    assert!(
        farm.published::<FieldApplicationStockRequested>()
            .await
            .is_empty()
    );

    let application = farm.register(5_000).await;
    let id = Farm::application_id(&application);
    let uri = format!("/field-applications/{id}");
    farm.deliver(&FieldApplicationStockRejected {
        application_id: id,
        company_id: farm.api.company_id,
        code: "insufficient_stock".to_string(),
        product_id: Some(farm.disperse.id),
    })
    .await;
    let rejected = farm.get(&uri).await;
    assert_eq!(rejected["stock_status"], "rejected");
    assert_eq!(rejected["stock_rejection"], "insufficient_stock");
    assert_eq!(rejected["rejected_product_name"], "Disperse");

    let (status, resent) = farm.post(&format!("{uri}/resend")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resent["data"]["stock_status"], "requested");
    assert_eq!(resent["data"]["stock_rejection"], Value::Null);
    assert_eq!(
        farm.published::<FieldApplicationStockRequested>()
            .await
            .len(),
        2
    );
    let (status, not_resendable) = farm.post(&format!("{uri}/resend")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        not_resendable["error"]["code"],
        "application_not_resendable"
    );

    farm.deliver(&FieldApplicationStockRejected {
        application_id: id,
        company_id: farm.api.company_id,
        code: "insufficient_stock".to_string(),
        product_id: Some(farm.disperse.id),
    })
    .await;
    let (status, canceled) = farm.post(&format!("{uri}/cancel")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(canceled["data"]["stock_status"], "canceled");
    assert!(
        farm.published::<FieldApplicationReversalRequested>()
            .await
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn a_grain_a_product_twice_or_a_future_date_is_invalid(pool: PgPool) {
    let farm = Farm::new(pool, 30_000).await;
    let grain = farm
        .api
        .products
        .add(farm.api.company_id, "Soja", "grain", "kilogram");
    let grain_item = json!({
        "product_id": grain.id,
        "dose_per_area": 1,
        "dose_area_unit": "hectare",
        "quantity": 1,
    });
    let cases = [
        (
            farm.body(json!([grain_item])),
            "items.0.product_id",
            "Escolha um insumo do estoque da fazenda.",
        ),
        (
            farm.body(json!([farm.disperse_item(10), farm.disperse_item(10)])),
            "items.1.product_id",
            "Este produto já está na aplicação.",
        ),
        (
            json!({
                "planting_id": farm.planting_id,
                "started_on": "2999-01-01",
                "items": [farm.disperse_item(10)],
            }),
            "started_on",
            "A data não pode ser no futuro.",
        ),
    ];

    for (body, field, message) in cases {
        let (status, error) = farm
            .api
            .owner(Method::POST, "/field-applications", Some(body))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(error["error"]["code"], "invalid");
        assert_eq!(error["error"]["field"], field);
        assert_eq!(error["error"]["message"], message);
    }
}

#[sqlx::test(migrations = false)]
async fn a_planting_with_an_application_is_in_use_and_members_need_the_permissions(pool: PgPool) {
    let farm = Farm::new(pool, 30_000).await;
    let application = farm.register(10_000).await;
    let id = Farm::application_id(&application);

    let (in_use, body) = farm
        .api
        .owner(
            Method::DELETE,
            &format!("/plantings/{}", farm.planting_id),
            None,
        )
        .await;
    assert_eq!(in_use, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "planting_in_use");

    let reader = As::Member(&["field_application:read"]);
    let checks = [
        (
            Method::POST,
            "/field-applications".to_string(),
            Some(farm.body(json!([farm.disperse_item(1)]))),
        ),
        (
            Method::POST,
            format!("/field-applications/{id}/resend"),
            None,
        ),
        (
            Method::POST,
            format!("/field-applications/{id}/cancel"),
            None,
        ),
        (
            Method::GET,
            format!("/plantings/{}/costs", farm.planting_id),
            None,
        ),
    ];
    for (method, uri, body) in checks {
        let (status, _) = farm.api.call(reader, method, &uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let (status, _) = farm
        .api
        .call(
            As::Member(&["field_cost:read"]),
            Method::GET,
            &format!("/field-applications/{id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = farm
        .api
        .call(
            reader,
            Method::GET,
            &format!("/field-applications/{id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn an_application_keeps_its_machine_and_refuses_an_inactive_or_unknown_one(pool: PgPool) {
    let farm = Farm::new(pool, 30_000).await;
    let machine = farm
        .api
        .created(
            "/machines",
            json!({ "name": "Trator azul", "kind": "tractor" }),
        )
        .await;
    let on_machine = |machine_id: Value| {
        let mut body = farm.body(json!([farm.disperse_item(1_000)]));
        body["machine_id"] = machine_id;
        body
    };
    let refused = async |machine_id: Value| {
        farm.api
            .owner(
                Method::POST,
                "/field-applications",
                Some(on_machine(machine_id)),
            )
            .await
    };

    let without = farm.register(1_000).await;
    let with = farm
        .api
        .created("/field-applications", on_machine(machine["id"].clone()))
        .await;
    let (unknown, _) = refused(json!(Uuid::now_v7())).await;
    let uri = format!("/machines/{}", machine["id"].as_str().unwrap());
    let (status, body) = farm
        .api
        .owner(Method::PATCH, &uri, Some(json!({ "active": false })))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (inactive, error) = refused(machine["id"].clone()).await;
    let kept = farm
        .get(&format!(
            "/field-applications/{}",
            Farm::application_id(&with)
        ))
        .await;

    assert_eq!(without["machine_id"], Value::Null);
    assert_eq!(without["machine_name"], Value::Null);
    assert_eq!(with["machine_name"], "Trator azul");
    assert_eq!(kept["machine_id"], machine["id"]);
    assert_eq!(kept["machine_name"], "Trator azul");
    assert_eq!(unknown, StatusCode::NOT_FOUND);
    assert_eq!(inactive, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["field"], "machine_id");
    let asked = farm.published::<FieldApplicationStockRequested>().await;
    assert_eq!(asked.len(), 2);
}
