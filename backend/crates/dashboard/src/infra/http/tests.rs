use std::collections::BTreeSet;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request};
use serde_json::{Value, json};
use shared_kernel::events::{CompanyPurged, EventEnvelope, UserPurged};
use shared_kernel::{Caller, CallerKind};
use tower::ServiceExt;
use utoipa::PartialSchema;

use super::*;
use crate::application::ports::product_catalog::ProductMeasure;
use crate::application::usecases::fixtures::{
    World, card, compared, formatted, function, harvest, metric, op, product, used,
};
use crate::infra::database::company_dashboards::find_company_dashboards;
use crate::infra::database::testing::{actions, migrate};
use crate::infra::events::subscribers;

struct Api {
    router: Router,
    world: World,
    pool: PgPool,
}

async fn api(pool: &PgPool) -> Api {
    migrate(pool).await;
    without_tables(pool)
}

fn without_tables(pool: &PgPool) -> Api {
    let world = World::new();
    let sources = Arc::new(world.sources.clone());
    Api {
        router: router(pool.clone(), sources.clone(), sources),
        world,
        pool: pool.clone(),
    }
}

fn cash() -> Value {
    metric("finance.account_balance", json!({}))
}

fn error<'a>(body: &'a Value, name: &str) -> &'a str {
    body["error"][name].as_str().unwrap_or_default()
}

impl Api {
    async fn send(
        &self,
        actor: Actor,
        kind: CompanyKind,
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
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        request.extensions_mut().insert(kind);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn owner(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let kind = CompanyKind::GrainMerchant;
        self.send(self.world.owner(), kind, method, uri, body).await
    }

    async fn put(&self, version: i32, cards: &[Value]) -> (StatusCode, Value) {
        let body = json!({ "version": version, "cards": cards });
        self.owner(Method::PUT, "/dashboard", Some(body)).await
    }

    async fn preview(&self, body: Value) -> (StatusCode, Value) {
        self.owner(Method::POST, "/dashboard/preview", Some(body))
            .await
    }

    async fn rows(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM dashboard.dashboards")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_layout_goes_through_its_versions(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [
        card(cash()),
        card(op("add", &[cash(), json!({ "const": "0.10" })])),
    ];

    let (_, empty) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(empty, json!({ "data": { "version": 0, "cards": [] } }));

    let (status, saved) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["version"], 1);
    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read, saved);
    assert_eq!(read["data"]["cards"][1]["formula"]["op"], "add");

    let (status, refused) = api.put(0, &[]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&refused, "code"), "conflict");

    let reset = |version: i32| {
        api.owner(
            Method::DELETE,
            "/dashboard",
            Some(json!({ "version": version })),
        )
    };
    assert_eq!(reset(0).await.0, StatusCode::CONFLICT);
    let (status, emptied) = reset(1).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(emptied, json!({ "data": { "version": 2, "cards": [] } }));
    assert_eq!(api.owner(Method::GET, "/dashboard", None).await.1, emptied);
    assert_eq!(api.put(1, &cards).await.0, StatusCode::CONFLICT);
    assert_eq!(api.put(2, &cards).await.1["data"]["version"], 3);
    assert_eq!(api.rows().await, 1);

    let names: Vec<String> = actions(&pool)
        .await
        .into_iter()
        .map(|action| action.action)
        .collect();
    assert_eq!(
        names,
        [
            "dashboard.dashboard.update",
            "dashboard.dashboard.reset",
            "dashboard.dashboard.update"
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_reset_without_a_dashboard_stores_nothing(pool: PgPool) {
    let api = api(&pool).await;

    let (status, body) = api
        .owner(Method::DELETE, "/dashboard", Some(json!({ "version": 0 })))
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["version"], 0);
    assert_eq!(api.rows().await, 0);
    assert!(actions(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn of_two_saves_of_the_same_version_at_once_one_is_a_conflict(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [card(cash())];

    for version in [0, 1] {
        let (one, other) = tokio::join!(api.put(version, &cards), api.put(version, &cards));

        let mut statuses = [one.0, other.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    }
    assert_eq!(actions(&pool).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_save_that_cannot_read_the_products_stores_nothing(pool: PgPool) {
    let api = api(&pool).await;
    api.world.sources.change(|figures| {
        figures.failing.insert("products");
    });

    let (status, _) = api
        .put(0, &[card(api.world.stock(api.world.soy, json!({})))])
        .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(api.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_audit_marks_every_title_as_personal(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[card(cash()), card(cash())]).await;
    api.put(1, &[card(cash())]).await;

    let written = actions(&pool).await;
    let update = &written[1];

    assert_eq!(update.personal_fields, ["/cards/0/title", "/cards/1/title"]);
    assert!(update.subject_ids.contains(&api.world.user_id));
    let update = serde_json::to_value(update).unwrap();
    assert_eq!(update["before"]["cards"].as_array().unwrap().len(), 2);
    assert_eq!(update["after"]["cards"][0]["title"], "Card de teste");
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_is_only_its_members_in_its_company(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[card(cash())]).await;
    let (_, mine) = api.owner(Method::GET, "/dashboard", None).await;
    let card_id = mine["data"]["cards"][0]["id"].clone();
    let world = &api.world;
    let none = BTreeSet::new;
    let others = [
        Actor::user(None, Uuid::now_v7(), world.company_id, true, none()),
        Actor::user(None, world.user_id, Uuid::now_v7(), true, none()),
    ];

    for other in others {
        let me = Actor::user(
        None,
        Uuid::now_v7(),
        api.world.company_id,
        true,
        BTreeSet::new(),
    );
    let send = |method, uri, body| {
        api.send(me.clone(), CompanyKind::GrainMerchant, method, uri, body)
    };

    let input = json!({ "version": 0, "cards": mine });
    let (status, body) = send(Method::PUT, "/dashboard", Some(input)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, values) = send(Method::GET, "/dashboard/values", None).await;

    for index in 0..2 {
        let value = &values["data"]["cards"][index];
        assert_eq!(value["state"], "unavailable", "{values}");
        assert_eq!(value["reason"], json!({ "code": "card_removed" }));
    }
    assert!(!values.to_string().contains("Segredo"));
}

#[sqlx::test(migrations = false)]
async fn an_unsupported_card_cannot_be_used_and_both_are_kept(pool: PgPool) {
    let api = api(&pool).await;
    let chart = chart();
    let user = titled("Do gráfico", half(&chart));
    let cards = [chart.clone(), user.clone()];
    api.store(&cards).await;

    let values = api.values().await;
    assert_eq!(values.len(), 1);
    assert_eq!(values[0]["reason"], json!({ "code": "card_not_usable" }));

    let new = titled("Outro", half(&chart));
    let sent = [unsupported(&chart), user.clone(), new.clone()];
    let (status, body) = api.put(1, &sent).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!([chart, user, new]));
}

#[sqlx::test(migrations = false)]
async fn a_preview_uses_the_unsaved_cards_over_the_stored_ones(pool: PgPool) {
    let api = api(&pool).await;
    let source = titled("Base", balance());
    api.put(0, std::slice::from_ref(&source)).await;
    let user = titled("Metade", half(&source));
    let mut changed = source.clone();
    changed["formula"] = json!({ "metric": "finance.receivable_open" });
    let new = titled("Nova", half(&changed));
    let further = titled("Quarto", half(&new));

    for (body, expected) in [
        (json!({ "card": user }), "500.00"),
        (json!({ "card": user, "uses": [changed] }), "250.00"),
        (json!({ "card": further, "uses": [new, changed] }), "125.00"),
        (json!({ "card": further, "uses": [new] }), "250.00"),
    ] {
        let (status, answer) = api.preview(body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["data"]["value"], expected);
    }
    let (_, missing) = api.preview(json!({ "card": further })).await;
    assert_eq!(missing["data"]["reason"], json!({ "code": "card_removed" }));
    assert_eq!(api.stored().await, json!([source]));

    let mut circle = changed.clone();
    circle["formula"] = half(&user);
    refused(
        &api.preview(json!({ "card": circle, "uses": [user] })).await,
        "card/formula",
        "Este card já depende de Metade. A conta ficaria dando voltas.",
    );
    let untyped = api.world.stock(api.world.corn, json!({}));
    changed["formula"] = op("add", &[balance(), untyped]);
    let (status, body) = api
        .preview(json!({ "card": user, "uses": [changed] }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "uses");
    for body in [
        json!({ "card_id": source["id"], "uses": [new] }),
        json!({ "card": user, "uses": [new, new] }),
        json!({ "card": user, "uses": [user] }),
        json!({ "card": user, "uses": vec![new.clone(); 24] }),
    ] {
        let (status, answer) = api.preview(body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(error(&answer, "field"), "uses");
    }
}

#[sqlx::test(migrations = false)]
async fn a_preview_tells_nothing_of_a_figure_hidden_in_a_used_card(pool: PgPool) {
    let api = api(&pool).await;
    let hidden = titled("Base", balance());
    let user = titled("Metade", half(&hidden));
    let mut circle = titled("Volta", balance());
    circle["formula"] = op("add", &[used(&circle), used(&hidden)]);
    let mut share = user.clone();
    share["format"] = json!("percent");

    for card in [user, circle, share] {
        let (status, body) = api
            .send(
                api.world.member(&["title:read"]),
                CompanyKind::GrainMerchant,
                Method::POST,
                "/dashboard/preview",
                Some(json!({ "card": card, "uses": [hidden] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["state"], "no_permission");
        assert_eq!(body["data"]["value"], Value::Null);
        assert_eq!(body["data"]["reason"], Value::Null);
    }
    assert!(api.world.sources.calls().is_empty());
}
