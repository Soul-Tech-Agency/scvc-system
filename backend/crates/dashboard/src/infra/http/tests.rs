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
use crate::application::ports::catalog_options::CategoryOption;
use crate::application::ports::finance_figures::{
    AccountMonth, AccountMonths, CategoryAmount, CategoryKind, CategoryMonths,
};
use crate::application::ports::product_catalog::ProductMeasure;
use crate::application::usecases::fixtures::{
    World, card, compared, formatted, function, harvest, metric, op, product, today, used,
};
use crate::enterprise::value_objects::month_window::{MonthWindow, month_of};
use crate::enterprise::value_objects::ready_chart::Months;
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
        let send = |method, uri, body| {
            api.send(other.clone(), CompanyKind::GrainMerchant, method, uri, body)
        };
        let (_, read) = send(Method::GET, "/dashboard", None).await;
        assert_eq!(read["data"]["version"], 0);
        let (_, values) = send(Method::GET, "/dashboard/values", None).await;
        assert_eq!(values["data"]["cards"], json!([]));
        let (status, _) = send(
            Method::POST,
            "/dashboard/preview",
            Some(json!({ "card_id": card_id })),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(api.owner(Method::GET, "/dashboard", None).await.1, mine);
}

#[sqlx::test(migrations = false)]
async fn only_a_person_reaches_the_routes(pool: PgPool) {
    let api = api(&pool).await;
    let version = json!({ "version": 0 });
    let routes = [
        (Method::GET, "/dashboard", None),
        (
            Method::PUT,
            "/dashboard",
            Some(json!({ "version": 0, "cards": [] })),
        ),
        (Method::DELETE, "/dashboard", Some(version.clone())),
        (Method::POST, "/dashboard/suggestions", Some(version)),
        (Method::GET, "/dashboard/catalog", None),
        (Method::GET, "/dashboard/values", None),
        (
            Method::POST,
            "/dashboard/preview",
            Some(json!({ "card": card(cash()) })),
        ),
    ];

    for (method, uri, body) in routes {
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            api.world.company_id,
            ["account:read".to_string()].into(),
        );
        let kind = CompanyKind::GrainMerchant;
        let (status, _) = api.send(key, kind, method.clone(), uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_bad_layout_names_the_card_and_the_field(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let good = card(cash());
    let mut wide = good.clone();
    wide["width"] = json!(4);
    let mut untitled = good.clone();
    untitled["title"] = json!("  ");
    let untyped = card(op("add", &[cash(), world.stock(world.corn, json!({}))]));
    let fuel_harvest = card(world.stock(world.diesel, json!({ "harvest": "current" })));
    let percent = formatted("percent", cash());

    for (bad, field, message) in [
        (wide, "cards/1/width", "largura"),
        (untitled, "cards/1/title", ""),
        (
            card(metric("payroll.total", json!({}))),
            "cards/1/formula",
            "catálogo",
        ),
        (
            untyped,
            "cards/1/formula",
            "Escolha o tipo de safra para Milho.",
        ),
        (
            fuel_harvest,
            "cards/1/formula",
            "Este produto não tem safra.",
        ),
        (percent, "cards/1/format", "porcentagem"),
        (good.clone(), "cards/1/id", "mesmo identificador"),
    ] {
        let (status, body) = api.put(0, &[good.clone(), bad]).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(error(&body, "code"), "invalid");
        assert_eq!(error(&body, "field"), field);
        assert!(error(&body, "message").contains(message), "{body}");
    }
    let many: Vec<Value> = (0..25).map(|_| card(cash())).collect();
    assert_eq!(error(&api.put(0, &many).await.1, "field"), "cards");
    assert_eq!(api.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_product_is_named_only_to_who_reads_products(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let formula = op("add", &[cash(), world.stock(world.corn, json!({}))]);
    let body = json!({ "version": 0, "cards": [card(formula)] });

    let (_, refused) = api
        .send(
            world.member(&["stock_balance:read"]),
            CompanyKind::GrainMerchant,
            Method::PUT,
            "/dashboard",
            Some(body),
        )
        .await;

    assert_eq!(
        error(&refused, "message"),
        "Escolha o tipo de safra para este produto."
    );
}

#[sqlx::test(migrations = false)]
async fn an_unknown_id_is_saved_and_answers_unavailable(pool: PgPool) {
    let api = api(&pool).await;
    let unknown = Uuid::now_v7();
    let cards = [
        card(op(
            "add",
            &[
                cash(),
                api.world.stock(unknown, json!({ "harvest": "current" })),
            ],
        )),
        formatted("percent", api.world.stock(unknown, json!({}))),
    ];

    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;

    for value in values["data"]["cards"].as_array().unwrap() {
        assert_eq!(value["state"], "unavailable");
        assert_eq!(value["reason"], json!({ "code": "not_found" }));
        assert_eq!(value["value"], Value::Null);
    }
}

#[sqlx::test(migrations = false)]
async fn a_layout_that_needs_more_than_48_calls_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let accounts = |count: usize| -> Vec<Value> {
        (0..count)
            .map(|_| {
                metric(
                    "finance.account_balance",
                    json!({ "account_id": Uuid::now_v7() }),
                )
            })
            .collect()
    };
    let cards = |leaves: Vec<Value>| -> Vec<Value> {
        leaves.chunks(8).map(|args| card(op("add", args))).collect()
    };

    let (status, _) = api.put(0, &cards(accounts(48))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = api.put(1, &cards(accounts(50))).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "cards");
}

#[sqlx::test(migrations = false)]
async fn unknown_fields_and_large_bodies_are_bad_requests(pool: PgPool) {
    let api = api(&pool).await;
    let mut extra = card(cash());
    extra["color"] = json!("red");
    let mut large = card(cash());
    large["title"] = json!("x".repeat(37 * 1024));

    for cards in [json!([extra]), json!([large])] {
        let body = json!({ "version": 0, "cards": cards });
        let (status, _) = api.owner(Method::PUT, "/dashboard", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let body = json!({ "version": 0, "cards": [], "user_id": Uuid::now_v7() });
    let (status, _) = api.owner(Method::PUT, "/dashboard", Some(body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn the_values_have_the_contracts_shape(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    api.put(
        0,
        &[
            card(cash()),
            card(world.stock(world.corn, json!({}))),
            card(op(
                "add",
                &[cash(), metric("inventory.negative_count", json!({}))],
            )),
            card(metric(
                "finance.board_price",
                json!({ "product_id": world.corn }),
            )),
        ],
    )
    .await;

    let (status, body) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["version"], 1);
    assert!(body["data"]["evaluated_at"].is_string());
    let cards = &body["data"]["cards"];
    let mut first = cards[0].clone();
    first.as_object_mut().unwrap().remove("id");
    assert_eq!(
        first,
        json!({
            "state": "ok", "value": "1000.00", "reason": null, "unit": "brl",
            "warnings": [], "harvests": [], "lines": null,
        })
    );
    assert_eq!(cards[1]["state"], "ok");
    assert_eq!(cards[1]["value"], Value::Null);
    assert_eq!(cards[1]["unit"], "sc");
    assert_eq!(cards[1]["lines"][0]["value"], "20.00");
    assert_eq!(cards[1]["lines"][1]["harvest"]["name"], "Milho sem tipo");
    assert_eq!(cards[1]["harvests"].as_array().unwrap().len(), 2);
    assert_eq!(
        cards[2]["warnings"],
        json!([{ "code": "mixed_units", "units": ["brl", "count"] }])
    );
    assert_eq!(
        cards[3]["reason"],
        json!({ "code": "no_board_price", "product_id": world.corn })
    );
}

#[sqlx::test(migrations = false)]
async fn a_card_follows_the_permission_when_it_goes_and_comes_back(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[card(cash())]).await;

    for (permission, state, shown) in [
        ("account:read", "ok", json!("1000.00")),
        ("title:read", "no_permission", Value::Null),
        ("account:read", "ok", json!("1000.00")),
    ] {
        let (_, body) = api
            .send(
                api.world.member(&[permission]),
                CompanyKind::GrainMerchant,
                Method::GET,
                "/dashboard/values",
                None,
            )
            .await;

        let value = &body["data"]["cards"][0];
        assert_eq!(value["state"], state);
        assert_eq!(value["value"], shown);
        assert_eq!(value["reason"], Value::Null);
    }
}

#[sqlx::test(migrations = false)]
async fn a_preview_takes_exactly_one_card_and_stores_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let unsaved = card(cash());

    let (status, body) = api.preview(json!({ "card": unsaved })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["value"], "1000.00");
    assert_eq!(body["data"]["id"], unsaved["id"]);
    assert_eq!(api.rows().await, 0);

    for body in [
        json!({}),
        json!({ "card": unsaved, "card_id": unsaved["id"] }),
    ] {
        let (status, _) = api.preview(body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let bad = formatted("percent", cash());
    let (status, body) = api.preview(json!({ "card": bad })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "card/format");

    let stored = json!({ "card_id": unsaved["id"] });
    let (status, _) = api.preview(stored.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    api.put(0, &[unsaved]).await;
    assert_eq!(api.preview(stored).await.1["data"]["value"], "1000.00");
}

#[sqlx::test(migrations = false)]
async fn suggestions_fill_an_empty_dashboard(pool: PgPool) {
    let api = api(&pool).await;
    let suggest = |version: i32| {
        api.owner(
            Method::POST,
            "/dashboard/suggestions",
            Some(json!({ "version": version })),
        )
    };

    let (status, body) = suggest(0).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["meta"], json!({ "truncated": false }));
    let cards = body["data"]["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 11);
    let (status, refused) = suggest(1).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&refused, "code"), "dashboard_not_empty");

    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;
    for value in values["data"]["cards"].as_array().unwrap() {
        assert_eq!(value["state"], "ok", "{value}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_catalog_follows_the_permissions_and_the_kind(pool: PgPool) {
    let api = api(&pool).await;
    let catalog = |actor: Actor, kind: CompanyKind| {
        api.send(actor, kind, Method::GET, "/dashboard/catalog", None)
    };
    let ids = |body: &Value| -> Vec<String> {
        body["data"]["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|metric| metric["id"].as_str().unwrap().to_string())
            .collect()
    };

    let (_, all) = catalog(api.world.owner(), CompanyKind::GrainMerchant).await;
    assert_eq!(ids(&all).len(), 22);
    assert_eq!(all["data"]["accounts"].as_array().unwrap().len(), 1);
    let products = all["data"]["products"].as_array().unwrap();
    assert_eq!(products[2]["crop"], Value::Null);
    assert_eq!(products[2]["grain"], false);
    let harvests = all["data"]["harvests"].as_array().unwrap();
    assert_eq!(harvests[0]["season"], Value::Null);
    assert_eq!(harvests[0]["current"], true);
    assert_eq!(harvests[3]["current"], false);

    let (_, farm) = catalog(api.world.owner(), CompanyKind::Farm).await;
    assert!(ids(&farm).contains(&"finance.contracts_to_deliver".to_string()));
    for hidden in [
        "finance.contracts_to_receive",
        "finance.position_bought",
        "finance.average_purchase_price",
        "finance.receiving_capacity",
        "finance.board_price",
    ] {
        assert!(!ids(&farm).contains(&hidden.to_string()), "{hidden}");
    }

    let member = api.world.member(&["account:read"]);
    let (_, some) = catalog(member, CompanyKind::GrainMerchant).await;
    assert_eq!(
        ids(&some),
        ["finance.account_balance", "finance.cards_owed"]
    );
    assert_eq!(some["data"]["products"], json!([]));
    assert_eq!(some["data"]["harvests"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_purge_deletes_its_dashboards_once(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let other_company = Uuid::now_v7();
    let other_user = Uuid::now_v7();
    let save = |user_id: Uuid, company_id: Uuid| {
        api.send(
            Actor::user(None, user_id, company_id, true, BTreeSet::new()),
            CompanyKind::GrainMerchant,
            Method::PUT,
            "/dashboard",
            Some(json!({ "version": 0, "cards": [card(cash())] })),
        )
    };
    save(world.user_id, world.company_id).await;
    save(world.user_id, other_company).await;
    save(other_user, world.company_id).await;
    save(other_user, other_company).await;
    let caller = Caller::new(None, CallerKind::System);
    let user_purged = EventEnvelope::new(
        &caller,
        &UserPurged {
            user_id: world.user_id,
        },
    );
    let company_purged = EventEnvelope::new(
        &caller,
        &CompanyPurged {
            company_id: other_company,
        },
    );
    let [user, company, _] = subscribers(pool.clone()).try_into().ok().unwrap();

    user.handle(&user_purged).await.unwrap();
    assert_eq!(api.rows().await, 2);
    company.handle(&company_purged).await.unwrap();
    assert_eq!(api.rows().await, 1);

    save(world.user_id, world.company_id).await;
    user.handle(&user_purged).await.unwrap();
    company.handle(&company_purged).await.unwrap();
    assert_eq!(api.rows().await, 2);
    let purges: Vec<String> = actions(&pool)
        .await
        .into_iter()
        .map(|action| action.action)
        .filter(|action| action.ends_with("purged"))
        .collect();
    assert_eq!(
        purges,
        ["dashboard.user_purged", "dashboard.company_purged"]
    );
}

#[sqlx::test(migrations = false)]
async fn a_preview_without_permission_reads_no_source(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let untyped = op("add", &[cash(), world.stock(world.corn, json!({}))]);
    let fuel = world.stock(world.diesel, json!({ "harvest": "current" }));

    for hidden in [card(untyped), card(fuel), formatted("percent", cash())] {
        let (status, body) = api
            .send(
                world.member(&["title:read", "product:read"]),
                CompanyKind::GrainMerchant,
                Method::POST,
                "/dashboard/preview",
                Some(json!({ "card": hidden })),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["state"], "no_permission");
        assert_eq!(body["data"]["value"], Value::Null);
    }
    assert!(world.sources.calls().is_empty());
    assert_eq!(world.sources.read(|figures| figures.opened), 0);
}

#[sqlx::test(migrations = false)]
async fn another_companys_ids_answer_as_unknown_ones(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let neighbour = &world.neighbour;
    let cards = |grain: Uuid, fuel: Uuid, harvest: Uuid| {
        [
            card(world.stock(fuel, json!({ "harvest": "current" }))),
            card(world.stock(fuel, json!({ "harvest": harvest }))),
            card(op("add", &[cash(), world.stock(grain, json!({}))])),
            formatted("percent", world.stock(grain, json!({}))),
            card(world.stock(world.soy, json!({ "harvest": harvest }))),
        ]
    };
    let foreign = cards(neighbour.grain, neighbour.fuel, neighbour.harvest);
    let unknown = cards(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    for own in &foreign[..4] {
        let owner = Actor::user(
            None,
            Uuid::now_v7(),
            neighbour.company_id,
            true,
            BTreeSet::new(),
        );
        let (status, _) = api
            .send(
                owner,
                CompanyKind::GrainMerchant,
                Method::POST,
                "/dashboard/preview",
                Some(json!({ "card": own })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{own}");
    }

    for (foreign, unknown) in foreign.iter().zip(&unknown) {
        let mut answers = Vec::new();
        for card in [foreign, unknown] {
            let (status, mut body) = api.preview(json!({ "card": card })).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert!(!body.to_string().contains("vizinh"), "{body}");
            body["data"].as_object_mut().unwrap().remove("id");
            answers.push(body);
        }
        assert_eq!(answers[0], answers[1]);
        assert_eq!(answers[0]["data"]["state"], "unavailable");
        assert_eq!(answers[0]["data"]["reason"], json!({ "code": "not_found" }));
    }

    let (status, body) = api.put(0, &foreign).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.to_string().contains("vizinh"), "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_source_that_fails_is_named_by_its_code(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let fixed = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    api.put(
        0,
        &[
            card(cash()),
            card(world.stock(world.diesel, json!({}))),
            card(fixed),
        ],
    )
    .await;

    for (source, states) in [
        ("products", ["ok", "failed", "failed"]),
        ("harvests", ["ok", "ok", "failed"]),
    ] {
        world
            .sources
            .change(|figures| figures.failing = [source].into());
        let (status, body) = api.owner(Method::GET, "/dashboard/values", None).await;

        assert_eq!(status, StatusCode::OK);
        let values = body["data"]["cards"].as_array().unwrap();
        assert_eq!(values.len(), states.len());
        for (value, state) in values.iter().zip(states) {
            assert_eq!(value["state"], state, "{source}: {value}");
            let reason = if state == "failed" {
                json!({ "code": "source_failed" })
            } else {
                Value::Null
            };
            assert_eq!(value["reason"], reason);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_card_past_the_deadline_says_so() {
    let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();
    let api = without_tables(&pool);
    api.world.sources.change(|figures| {
        figures.slow.extend([
            ("account_balance", Duration::from_secs(6)),
            ("titles_totals", Duration::from_secs(7)),
            ("unsigned_contracts", Duration::from_secs(7)),
        ]);
    });
    let formula = op(
        "add",
        &[
            cash(),
            metric("finance.receivable_open", json!({})),
            metric("finance.unsigned_contracts", json!({})),
            metric("inventory.negative_count", json!({})),
        ],
    );

    let (status, body) = api.preview(json!({ "card": card(formula) })).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["state"], "failed");
    assert_eq!(body["data"]["reason"], json!({ "code": "deadline" }));
}

#[sqlx::test(migrations = false)]
async fn a_metric_the_kind_does_not_have_says_so(pool: PgPool) {
    let api = api(&pool).await;
    let price = metric(
        "finance.board_price",
        json!({ "product_id": api.world.soy }),
    );

    let (_, body) = api
        .send(
            api.world.owner(),
            CompanyKind::Farm,
            Method::POST,
            "/dashboard/preview",
            Some(json!({ "card": card(price) })),
        )
        .await;

    assert_eq!(body["data"]["state"], "unavailable");
    assert_eq!(body["data"]["reason"], json!({ "code": "not_served" }));
}

#[sqlx::test(migrations = false)]
async fn a_preview_refuses_a_formula_without_the_type_of_the_harvest(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let formula = op("add", &[cash(), world.stock(world.corn, json!({}))]);

    let (status, body) = api.preview(json!({ "card": card(formula) })).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "card/formula");
    assert_eq!(
        error(&body, "message"),
        "Escolha o tipo de safra para Milho."
    );
}

#[sqlx::test(migrations = false)]
async fn a_preview_with_a_call_for_each_of_12_crops_fits_in_the_limit(pool: PgPool) {
    let api = api(&pool).await;
    let mut leaves = Vec::new();
    api.world.sources.change(|figures| {
        for index in 0..12 {
            let crop = format!("crop-{index}");
            let grain = product(&crop, Some(&crop), ProductMeasure::Kilogram);
            leaves.push(metric(
                "finance.position_uncovered",
                json!({ "product_id": grain.id, "harvest": "current", "season": "none" }),
            ));
            figures.products.push(grain);
            figures.harvests.push(harvest(&crop, &crop, None, 1, 1));
        }
    });
    let formula = op("add", &[op("add", &leaves[..6]), op("add", &leaves[6..])]);

    let (status, body) = api.preview(json!({ "card": card(formula) })).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["state"], "ok");
    assert_eq!(api.world.sources.calls().len(), 26);
}

#[sqlx::test(migrations = false)]
async fn a_merchant_with_4_crops_and_4_harvests_of_each_fits_in_the_limit(pool: PgPool) {
    let api = api(&pool).await;
    let mut cards = Vec::new();
    api.world.sources.change(|figures| {
        for index in 0..4 {
            let crop = format!("crop-{index}");
            let grain = product(&crop, Some(&crop), ProductMeasure::Kilogram);
            let current = json!({ "product_id": grain.id, "harvest": "current" });
            for owner in ["company", "third_parties"] {
                cards.push(card(
                    api.world
                        .stock(grain.id, json!({ "harvest": "current", "owner": owner })),
                ));
            }
            for id in [
                "finance.contracts_to_deliver",
                "finance.position_uncovered",
                "finance.average_purchase_price",
            ] {
                cards.push(card(metric(id, current.clone())));
            }
            figures.products.push(grain);
            for season in [None, Some("first"), Some("second"), Some("third")] {
                figures.harvests.push(harvest(&crop, &crop, season, 1, 1));
            }
        }
    });
    let plain = |id: &str| metric(id, json!({}));
    cards.push(card(op(
        "add",
        &[
            cash(),
            plain("finance.receivable_open"),
            plain("finance.receiving_capacity"),
            metric(
                "finance.board_price",
                json!({ "product_id": api.world.soy }),
            ),
        ],
    )));
    cards.push(card(plain("finance.unsigned_contracts")));
    cards.push(card(plain("inventory.negative_count")));

    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = api.world.sources.calls().len();
    let (status, body) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(api.world.sources.calls().len() - before, 48);
    for value in body["data"]["cards"].as_array().unwrap() {
        assert!(value["state"] == "ok" || value["reason"]["code"] == "no_priced_purchase");
    }
}

#[sqlx::test(migrations = false)]
async fn an_average_with_nothing_priced_says_so_without_an_id(pool: PgPool) {
    let api = api(&pool).await;
    for (id, code) in [
        ("finance.average_purchase_price", "no_priced_purchase"),
        ("finance.average_sale_price", "no_priced_sale"),
    ] {
        let average = metric(
            id,
            json!({ "product_id": api.world.corn, "harvest": "current" }),
        );

        let (status, body) = api.preview(json!({ "card": card(average) })).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["state"], "unavailable");
        assert_eq!(body["data"]["reason"], json!({ "code": code }));
        assert_eq!(body["data"]["value"], Value::Null);
        assert_eq!(body["data"]["lines"], Value::Null);
    }
}

#[sqlx::test(migrations = false)]
async fn cards_are_reordered_by_a_save(pool: PgPool) {
    let api = api(&pool).await;
    let first = card(cash());
    let second = card(metric("finance.payable_open", json!({})));
    api.put(0, &[first.clone(), second.clone()]).await;

    api.put(1, &[second.clone(), first.clone()]).await;

    for uri in ["/dashboard", "/dashboard/values"] {
        let (_, body) = api.owner(Method::GET, uri, None).await;
        let ids: Vec<&Value> = body["data"]["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| &card["id"])
            .collect();
        assert_eq!(ids, [&second["id"], &first["id"]], "{uri}");
    }
}

fn known() -> Value {
    card(json!({ "metric": "finance.account_balance" }))
}

fn chart() -> Value {
    json!({
        "id": Uuid::now_v7(), "kind": "chart", "title": "Vendas da Maria", "width": 2,
        "months": 6, "format": "auto",
        "series": [
            { "label": "Soja", "formula": { "metric": "finance.sold", "params": { "of": "month" } } },
            { "label": "Milho", "formula": { "const": "1" } },
        ],
    })
}

fn unsupported(card: &Value) -> Value {
    json!({ "id": card["id"], "kind": "unsupported" })
}

fn ids(body: &Value) -> Vec<Value> {
    let cards = body["data"]["cards"].as_array().unwrap();
    cards.iter().map(|card| card["id"].clone()).collect()
}

impl Api {
    async fn store(&self, cards: &[Value]) {
        sqlx::query(
            "INSERT INTO dashboard.dashboards
               (id, company_id, user_id, version, layout_schema, layout, created_at, updated_at)
             VALUES ($1, $2, $3, 1, 1, $4, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(self.world.company_id)
        .bind(self.world.user_id)
        .bind(json!({ "cards": cards }))
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn stored(&self) -> Value {
        sqlx::query_scalar::<_, Value>("SELECT layout->'cards' FROM dashboard.dashboards")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_stored_card_out_of_this_version_does_not_stop_the_others(pool: PgPool) {
    let api = api(&pool).await;
    let mut metric_unknown = card(metric("payroll.total", json!({})));
    metric_unknown["title"] = json!("Folha");
    let mut field_unknown = known();
    field_unknown["note"] = json!("x");
    let mut no_formula = known();
    no_formula.as_object_mut().unwrap().remove("formula");
    let (first, last) = (known(), known());
    let cards = [
        first.clone(),
        chart(),
        metric_unknown.clone(),
        field_unknown,
        no_formula,
        last.clone(),
    ];
    api.store(&cards).await;

    let (status, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(ids(&read), cards.each_ref().map(|card| card["id"].clone()));
    assert_eq!(read["data"]["cards"][0], first);
    assert_eq!(
        read["data"]["cards"][1],
        json!({
            "id": cards[1]["id"], "kind": "unsupported", "title": "Vendas da Maria", "width": 2,
        })
    );
    for index in 2..5 {
        assert_eq!(read["data"]["cards"][index]["kind"], "unsupported");
    }

    let (status, values) = api.owner(Method::GET, "/dashboard/values", None).await;
    assert_eq!(status, StatusCode::OK, "{values}");
    assert_eq!(ids(&values), [first["id"].clone(), last["id"].clone()]);
    assert_eq!(values["data"]["cards"][1]["state"], "ok");

    let preview = |card: &Value| api.preview(json!({ "card_id": card["id"] }));
    assert_eq!(preview(&first).await.0, StatusCode::OK);
    assert_eq!(preview(&metric_unknown).await.0, StatusCode::NOT_FOUND);
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn an_unsupported_card_survives_every_save_unchanged(pool: PgPool) {
    let api = api(&pool).await;
    let (first, chart, last) = (known(), chart(), known());
    api.store(&[first.clone(), chart.clone(), last.clone()])
        .await;

    let (status, saved) = api
        .put(1, &[last.clone(), unsupported(&chart), first.clone()])
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"][1]["title"], "Vendas da Maria");
    assert_eq!(
        api.stored().await,
        json!([last.clone(), chart.clone(), first.clone()])
    );

    let mut answered = saved["data"]["cards"][1].clone();
    answered["title"] = json!("Outro");
    let (status, _) = api.put(2, &[answered, first.clone(), last.clone()]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        api.stored().await,
        json!([chart.clone(), first.clone(), last.clone()])
    );

    let (status, saved) = api.put(3, &[last.clone(), first.clone()]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&saved)[0], chart["id"]);
    assert_eq!(api.stored().await, json!([chart, last, first]));
}

#[sqlx::test(migrations = false)]
async fn an_unsupported_card_leaves_only_by_name_or_with_the_whole_layout(pool: PgPool) {
    let api = api(&pool).await;
    let (first, chart, other) = (known(), chart(), chart());
    api.store(&[first.clone(), chart.clone(), other.clone()])
        .await;
    let remove = |version: i32, cards: Value, id: &Value| {
        api.owner(
            Method::PUT,
            "/dashboard",
            Some(json!({ "version": version, "cards": cards, "remove_unsupported": [id] })),
        )
    };

    let cards = json!([first.clone(), unsupported(&other)]);
    let (status, saved) = remove(1, cards.clone(), &chart["id"]).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(api.stored().await, json!([first, other]));
    for id in [&chart["id"], &other["id"]] {
        let (status, body) = remove(2, cards.clone(), id).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error(&body, "code"), "bad_request");
    }
    let (status, body) = remove(2, cards, &first["id"]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "conflict");

    let body = json!({ "version": 2 });
    let (status, _) = api.owner(Method::DELETE, "/dashboard", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(api.stored().await, json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_readable_card_may_take_the_id_of_one_removed_in_the_same_save(pool: PgPool) {
    let api = api(&pool).await;
    let stored = chart();
    api.store(std::slice::from_ref(&stored)).await;
    let mut card = known();
    card["id"] = stored["id"].clone();

    let body = json!({ "version": 1, "cards": [card], "remove_unsupported": [stored["id"]] });
    let (status, saved) = api.owner(Method::PUT, "/dashboard", Some(body)).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"], json!([card]));
    assert_eq!(api.stored().await, json!([card]));
}

#[sqlx::test(migrations = false)]
async fn a_forged_unsupported_card_is_a_bad_request(pool: PgPool) {
    let api = api(&pool).await;
    let forged = unsupported(&chart());
    assert_eq!(
        api.put(0, std::slice::from_ref(&forged)).await.0,
        StatusCode::BAD_REQUEST
    );
    let (number, stored) = (known(), chart());
    api.store(&[number.clone(), stored.clone()]).await;
    let mut in_its_place = known();
    in_its_place["id"] = stored["id"].clone();

    for sent in [forged, in_its_place, stored.clone()] {
        let (status, body) = api.put(1, &[sent]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error(&body, "code"), "bad_request");
    }
    let (status, body) = api.put(1, &[unsupported(&number)]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "conflict");
    assert!(error(&body, "message").contains("Recarregue"));
    assert_eq!(api.put(0, &[]).await.0, StatusCode::CONFLICT);
    assert_eq!(api.stored().await, json!([number, stored]));
    assert!(actions(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_save_with_no_room_for_the_card_it_left_out_writes_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let stored = chart();
    api.store(std::slice::from_ref(&stored)).await;
    let mut cards: Vec<Value> = (0..24).map(|_| known()).collect();

    let (status, body) = api.put(1, &cards).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "cards");
    assert_eq!(api.stored().await, json!([stored]));
    assert!(actions(&pool).await.is_empty());

    cards.pop();
    let (status, saved) = api.put(1, &cards).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&saved).len(), 24);
}

#[sqlx::test(migrations = false)]
async fn an_error_names_the_position_sent_and_suggestions_wait_for_an_empty_layout(pool: PgPool) {
    let api = api(&pool).await;
    let stored = chart();
    api.store(std::slice::from_ref(&stored)).await;
    let refused = card(
        api.world
            .stock(api.world.diesel, json!({ "harvest": "current" })),
    );

    let (status, body) = api.put(1, &[unsupported(&stored), refused.clone()]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "cards/1/formula");
    let (_, body) = api.put(1, &[refused]).await;
    assert_eq!(error(&body, "field"), "cards/0/formula");

    let body = json!({ "version": 1 });
    let (status, body) = api
        .owner(Method::POST, "/dashboard/suggestions", Some(body))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "dashboard_not_empty");
}

#[sqlx::test(migrations = false)]
async fn the_audit_keeps_an_unsupported_card_as_stored_and_personal_whole(pool: PgPool) {
    let api = api(&pool).await;
    let (first, chart) = (known(), chart());
    api.store(&[chart.clone(), first.clone()]).await;

    api.put(1, &[first, unsupported(&chart)]).await;

    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        ["/cards/0", "/cards/1/title", "/cards/0/title", "/cards/1"]
    );
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["before"]["cards"][0], chart);
    assert_eq!(action["after"]["cards"][1], chart);
}

fn placed(card: &Value, x: i64) -> Value {
    let mut placed = card.clone();
    placed["grid"] = json!({ "x": x, "y": 0, "w": 4, "h": 2 });
    placed["model"] = json!("comparison");
    placed["phone"] = json!(x);
    placed["width"] = json!(1);
    placed
}

fn tiled(cards: &[Value]) -> Vec<Value> {
    (0..)
        .zip(cards)
        .map(|(index, card)| {
            let mut tiled = placed(card, index % 3 * 4);
            tiled["grid"]["y"] = json!(index / 3 * 2);
            tiled
        })
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_card_with_a_place_keeps_its_value_and_is_answered_with_it(pool: PgPool) {
    let api = api(&pool).await;
    let plain = [known(), card(json!({ "const": "2" }))];
    let cards = [placed(&plain[0], 8), placed(&plain[1], 0)];
    api.store(&cards).await;

    let (status, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read, json!({ "data": { "version": 1, "cards": cards } }));

    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;
    assert_eq!(
        ids(&values),
        plain.each_ref().map(|card| card["id"].clone())
    );
    for (index, card) in plain.iter().enumerate() {
        let value = &values["data"]["cards"][index];
        assert_eq!(value["state"], "ok");
        let (status, stored) = api.preview(json!({ "card_id": card["id"] })).await;
        assert_eq!(status, StatusCode::OK, "{stored}");
        let (_, unsaved) = api.preview(json!({ "card": card })).await;
        assert_eq!(stored["data"]["value"], value["value"]);
        assert_eq!(unsaved["data"]["value"], value["value"]);
    }
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn a_client_that_omits_the_presentation_loses_none_of_it(pool: PgPool) {
    let api = api(&pool).await;
    let (a, b, added) = (known(), known(), known());
    let chart = placed(&chart(), 4);
    api.store(&[placed(&a, 0), chart.clone(), placed(&b, 8)])
        .await;

    let sent = [b.clone(), unsupported(&chart), a.clone()];
    assert_eq!(api.put(1, &sent).await.0, StatusCode::OK);
    let reordered = json!([placed(&b, 8), chart, placed(&a, 0)]);
    assert_eq!(api.stored().await, reordered);

    let mut edited = a.clone();
    edited["title"] = json!("Outro");
    edited["width"] = json!(3);
    edited["format"] = json!("integer");
    edited["formula"] = json!({ "const": "7" });
    let sent = [
        b.clone(),
        unsupported(&chart),
        edited.clone(),
        added.clone(),
    ];
    let (status, saved) = api.put(2, &sent).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"][2], placed(&edited, 0));
    let after_the_edit = json!([placed(&b, 8), chart, placed(&edited, 0), added]);
    assert_eq!(api.stored().await, after_the_edit);

    let sent = [unsupported(&chart), edited.clone(), added.clone()];
    assert_eq!(api.put(3, &sent).await.0, StatusCode::OK);
    let after_the_removal = json!([chart, placed(&edited, 0), added]);
    assert_eq!(api.stored().await, after_the_removal);
}

#[sqlx::test(migrations = false)]
async fn a_malformed_presentation_is_kept_and_takes_no_figure_away(pool: PgPool) {
    let api = api(&pool).await;
    let odd = [
        json!(null),
        json!("X y"),
        json!(-1),
        json!(1.5),
        json!(1000),
        json!({ "x": "0", "y": -3, "w": 99, "z": { "deep": [null] } }),
        json!({ "x": 0, "y": 0, "w": 2, "h": 2 }),
        json!({ "x": 0, "y": 0, "w": 4, "h": 2, "z": 1 }),
    ];
    let mut plain = Vec::new();
    let mut cards = Vec::new();
    for name in ["grid", "model", "phone"] {
        for value in &odd {
            let card = known();
            let mut stored = card.clone();
            stored[name] = value.clone();
            plain.push(card);
            cards.push(stored);
        }
    }
    api.store(&cards).await;

    let (status, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["data"]["cards"], json!(plain));
    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;
    let values = values["data"]["cards"].as_array().unwrap();
    assert_eq!(values.len(), cards.len());
    assert!(values.iter().all(|value| value["state"] == "ok"));

    plain.reverse();
    cards.reverse();
    assert_eq!(api.put(1, &plain).await.0, StatusCode::OK);
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn a_save_stores_and_answers_the_place_the_model_and_the_phones_order(pool: PgPool) {
    let api = api(&pool).await;
    let mut cards = Vec::new();
    for (row, w) in (3..=12).enumerate() {
        let mut card = placed(&known(), 0);
        card["grid"] = json!({ "x": 12 - w, "y": row * 6 + 100, "w": w, "h": 2 + row % 5 });
        card["phone"] = json!(999 - row);
        cards.push(card);
    }

    let (status, saved) = api.put(0, &cards).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    for (card, width) in cards.iter_mut().zip([1, 1, 2, 2, 2, 2, 3, 3, 3, 3]) {
        card["width"] = json!(width);
    }
    assert_eq!(saved["data"]["cards"], json!(cards));
    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read, saved);
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn a_null_model_goes_back_to_automatic_and_an_absent_one_stays(pool: PgPool) {
    let api = api(&pool).await;
    let card = known();
    let mut stored = placed(&card, 0);
    api.store(std::slice::from_ref(&stored)).await;

    let mut sent = card.clone();
    sent["phone"] = json!(7);
    assert_eq!(api.put(1, &[sent]).await.0, StatusCode::OK);
    stored["phone"] = json!(7);
    assert_eq!(api.stored().await, json!([stored]));

    let mut sent = card;
    sent["model"] = json!(null);
    assert_eq!(api.put(2, &[sent]).await.0, StatusCode::OK);
    stored.as_object_mut().unwrap().remove("model");
    assert_eq!(api.stored().await, json!([stored]));
}

#[sqlx::test(migrations = false)]
async fn a_place_or_a_size_refused_names_the_card_and_changes_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let first = placed(&known(), 0);
    let (mut second, tall) = (known(), chart());
    second["title"] = json!("Outro");
    let cards = [first.clone(), second.clone(), tall.clone()];
    api.store(&cards).await;
    let at = |card: &Value, (x, y, w, h): (i64, i64, i64, i64)| {
        let mut card = card.clone();
        card["grid"] = json!({ "x": x, "y": y, "w": w, "h": h });
        card
    };
    let tall = unsupported(&tall);

    let refused = [
        (at(&second, (9, 0, 4, 2)), "Outro"),
        (at(&second, (-1, 0, 4, 2)), "Outro"),
        (at(&second, (4, 1000, 4, 2)), "Outro"),
        (at(&second, (4, 0, 2, 2)), "Outro"),
        (at(&second, (4, 0, 4, 1)), "Outro"),
        (at(&second, (4, 0, 4, 7)), "Outro"),
        (at(&second, (3, 1, 4, 2)), "Outro"),
        (at(&tall, (3, 1, 4, 2)), "Vendas da Maria"),
        (at(&tall, (4, 0, 9, 2)), "Vendas da Maria"),
        (at(&tall, (4, 0, 4, 1000)), "Vendas da Maria"),
    ];
    for (sent, title) in refused {
        let (status, body) = api.put(1, &[first.clone(), sent.clone()]).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{sent}");
        assert_eq!(error(&body, "code"), "invalid");
        assert_eq!(error(&body, "field"), "cards/1/grid");
        let message = format!(
            "O card {title} não cabe nesse lugar ou nesse tamanho. Mude o lugar ou o tamanho e salve de novo."
        );
        assert_eq!(error(&body, "message"), message);
    }
    for (name, value) in [
        ("phone", json!(-1)),
        ("phone", json!(1000)),
        ("model", json!("")),
        ("model", json!("Number")),
        ("model", json!("x".repeat(41))),
    ] {
        let mut sent = second.clone();
        sent[name] = value;
        let (status, body) = api.put(1, &[first.clone(), sent]).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(error(&body, "field"), format!("cards/1/{name}"));
    }
    assert_eq!(api.stored().await, json!(cards));
    assert!(actions(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_presentation_of_another_shape_is_a_bad_request(pool: PgPool) {
    let api = api(&pool).await;
    let stored = chart();
    api.store(std::slice::from_ref(&stored)).await;

    for (name, value) in [
        ("grid", json!(null)),
        ("grid", json!([0, 0, 4, 2])),
        ("grid", json!({ "x": 0, "y": 0, "w": 4 })),
        ("grid", json!({ "x": 0, "y": 0, "w": 4, "h": 2, "z": 1 })),
        ("grid", json!({ "x": 0, "y": 0.5, "w": 4, "h": 2 })),
        ("grid", json!({ "x": "0", "y": 0, "w": 4, "h": 2 })),
        ("model", json!(1)),
        ("phone", json!(null)),
        ("phone", json!("1")),
    ] {
        let mut sent = known();
        sent[name] = value.clone();
        let (status, body) = api.put(1, &[sent]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name} {value}");
        assert_eq!(error(&body, "code"), "bad_request");
    }
    let mut sent = unsupported(&stored);
    sent["model"] = json!("chart");
    assert_eq!(api.put(1, &[sent]).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(api.stored().await, json!([stored]));
}

#[sqlx::test(migrations = false)]
async fn a_place_sent_wins_over_one_kept_and_the_kept_card_loses_only_its_place(pool: PgPool) {
    let api = api(&pool).await;
    let (a, b, c) = (known(), known(), known());
    let chart = placed(&chart(), 4);
    let cards = [placed(&a, 0), chart.clone(), placed(&b, 8), c.clone()];
    api.store(&cards).await;
    let mut wide = c;
    wide["grid"] = json!({ "x": 0, "y": 1, "w": 7, "h": 2 });

    let (status, saved) = api.put(1, &[a.clone(), b.clone(), wide.clone()]).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    let without_place = |card: &Value| {
        let mut card = card.clone();
        card.as_object_mut().unwrap().remove("grid");
        card
    };
    wide["width"] = json!(2);
    let expected = json!([
        without_place(&placed(&a, 0)),
        without_place(&chart),
        placed(&b, 8),
        wide
    ]);
    assert_eq!(api.stored().await, expected);
}

#[sqlx::test(migrations = false)]
async fn of_two_stored_places_that_overlap_the_first_card_stays(pool: PgPool) {
    let api = api(&pool).await;
    let (a, b) = (known(), known());
    let cards = [placed(&a, 0), placed(&b, 2)];
    api.store(&cards).await;
    let mut second = placed(&b, 2);
    second.as_object_mut().unwrap().remove("grid");

    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read["data"]["cards"], json!([placed(&a, 0), second]));
    assert_eq!(api.stored().await, json!(cards));

    let answered = read["data"]["cards"].as_array().unwrap();
    let (status, saved) = api.put(1, answered).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(api.stored().await, json!([placed(&a, 0), second]));
}

#[sqlx::test(migrations = false)]
async fn a_place_not_accepted_takes_no_room_and_leaves_when_a_new_one_is_sent(pool: PgPool) {
    let api = api(&pool).await;
    let (a, b) = (known(), known());
    let mut huge = a.clone();
    huge["grid"] = json!({ "x": 0, "y": 0, "w": 12, "h": 50 });
    api.store(&[huge.clone(), b.clone()]).await;

    let sent = [a.clone(), placed(&b, 0)];
    let (status, saved) = api.put(1, &sent).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"], json!([a, placed(&b, 0)]));
    assert_eq!(api.stored().await, json!([huge, placed(&b, 0)]));

    let sent = [placed(&a, 4), b.clone()];
    assert_eq!(api.put(2, &sent).await.0, StatusCode::OK);
    assert_eq!(api.stored().await, json!([placed(&a, 4), placed(&b, 0)]));
}

#[sqlx::test(migrations = false)]
async fn an_unsupported_card_is_moved_with_the_rest_intact(pool: PgPool) {
    let api = api(&pool).await;
    let mut stored = placed(&chart(), 0);
    stored["grid"] = json!({ "x": 0, "y": 0, "w": 1, "h": 40 });
    api.store(std::slice::from_ref(&stored)).await;

    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(
        read["data"]["cards"],
        json!([{
            "id": stored["id"], "kind": "unsupported", "title": stored["title"], "width": 1,
            "grid": stored["grid"], "phone": 0,
        }])
    );
    let mut moved = unsupported(&stored);
    moved["grid"] = json!({ "x": 2, "y": 900, "w": 10, "h": 999 });
    moved["phone"] = json!(3);
    let (status, saved) = api.put(1, std::slice::from_ref(&moved)).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    stored["grid"] = moved["grid"].clone();
    stored["phone"] = json!(3);
    stored["width"] = json!(3);
    assert_eq!(api.stored().await, json!([stored]));
}

#[sqlx::test(migrations = false)]
async fn a_preview_takes_a_card_with_its_presentation(pool: PgPool) {
    let api = api(&pool).await;
    let card = known();

    let (_, plain) = api.preview(json!({ "card": card })).await;
    let (status, shown) = api.preview(json!({ "card": placed(&card, 0) })).await;

    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown, plain);
}

#[sqlx::test(migrations = false)]
async fn a_stale_tab_does_not_touch_a_place(pool: PgPool) {
    let api = api(&pool).await;
    let (a, b) = (known(), known());
    api.store(&[placed(&a, 0), placed(&b, 4)]).await;

    let first_tab = api.put(1, &[b.clone(), a.clone()]).await;
    let second_tab = api.put(1, std::slice::from_ref(&a)).await;

    assert_eq!(first_tab.0, StatusCode::OK);
    assert_eq!(second_tab.0, StatusCode::CONFLICT);
    assert_eq!(error(&second_tab.1, "code"), "conflict");
    assert_eq!(api.stored().await, json!([placed(&b, 4), placed(&a, 0)]));

    assert_eq!(api.put(2, std::slice::from_ref(&a)).await.0, StatusCode::OK);
    assert_eq!(api.stored().await, json!([placed(&a, 0)]));
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_of_release_1_is_read_and_saved_as_it_was(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [
        known(),
        card(op(
            "add",
            &[known()["formula"].clone(), json!({ "const": "0.10" })],
        )),
    ];
    api.store(&cards).await;

    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read, json!({ "data": { "version": 1, "cards": cards } }));
    assert_eq!(api.put(1, &cards).await.0, StatusCode::OK);

    assert_eq!(api.stored().await, json!(cards));
    let schema: i16 = sqlx::query_scalar("SELECT layout_schema FROM dashboard.dashboards")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(schema, 1);
}

#[sqlx::test(migrations = false)]
async fn the_audit_and_the_export_carry_the_presentation(pool: PgPool) {
    let api = api(&pool).await;
    let (plain, added) = (known(), known());
    let mut stored = placed(&plain, 0);
    stored["phone"] = json!("Maria");
    api.store(std::slice::from_ref(&stored)).await;

    api.put(1, &[added.clone(), plain]).await;

    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        [
            "/cards/0/title",
            "/cards/0/phone",
            "/cards/1/title",
            "/cards/1/phone",
        ]
    );
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["before"]["cards"], json!([stored]));
    assert_eq!(action["after"]["cards"], json!([added, stored]));
    let exported = find_company_dashboards(&pool, api.world.company_id)
        .await
        .unwrap();
    assert_eq!(exported[0].layout, json!({ "cards": [added, stored] }));
}

impl Api {
    async fn suggest(&self, body: Value) -> (StatusCode, Value) {
        self.owner(Method::POST, "/dashboard/suggestions", Some(body))
            .await
    }

    async fn version(&self) -> Value {
        self.owner(Method::GET, "/dashboard", None).await.1["data"]["version"].clone()
    }
}

#[sqlx::test(migrations = false)]
async fn suggestions_replace_every_card_in_one_version_step(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [placed(&known(), 0), chart(), known()];
    api.store(&cards).await;

    let (status, body) = api.suggest(json!({ "version": 1, "replace": true })).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["version"], 2);
    assert_eq!(body["meta"], json!({ "truncated": false }));
    assert_eq!(ids(&body).len(), 11);
    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read["data"], body["data"]);
    assert!(cards.iter().all(|card| !ids(&read).contains(&card["id"])));

    let written = actions(&pool).await;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].action, "dashboard.dashboard.suggest");
    for field in ["/cards/0/title", "/cards/1", "/cards/2/title"] {
        assert!(written[0].personal_fields.contains(&field.to_string()));
    }
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["before"]["cards"], json!(cards));
    assert_eq!(action["after"]["cards"], api.stored().await);
}

#[sqlx::test(migrations = false)]
async fn a_replacement_that_cannot_be_made_keeps_every_card(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [placed(&known(), 0), chart()];
    api.store(&cards).await;

    let (status, body) = api.suggest(json!({ "version": 0, "replace": true })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "conflict");
    for body in [
        json!({ "version": 1 }),
        json!({ "version": 1, "replace": false }),
    ] {
        let (status, body) = api.suggest(body).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(error(&body, "code"), "dashboard_not_empty");
    }

    let nobody = api.world.member(&[]);
    let body = json!({ "version": 1, "replace": true });
    let uri = "/dashboard/suggestions";
    let kind = CompanyKind::GrainMerchant;
    let (status, answer) = api
        .send(nobody, kind, Method::POST, uri, Some(body.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(answer["data"], read["data"]);

    api.world.sources.change(|figures| {
        figures.failing.insert("stock");
    });
    let (status, _) = api.suggest(body).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    assert_eq!(api.version().await, 1);
    assert_eq!(api.stored().await, json!(cards));
    assert!(actions(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_replacement_reaches_only_the_members_dashboard_in_the_company(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    api.store(&[known()]).await;
    let theirs = known();
    let others = [
        Actor::user(
            None,
            Uuid::now_v7(),
            world.company_id,
            true,
            BTreeSet::new(),
        ),
        Actor::user(None, world.user_id, Uuid::now_v7(), true, BTreeSet::new()),
    ];
    let kind = CompanyKind::GrainMerchant;
    for other in &others {
        let body = json!({ "version": 0, "cards": [theirs] });
        let (status, _) = api
            .send(other.clone(), kind, Method::PUT, "/dashboard", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    let (status, body) = api.suggest(json!({ "version": 1, "replace": true })).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.version().await, 2);
    for other in others {
        let (_, read) = api.send(other, kind, Method::GET, "/dashboard", None).await;
        assert_eq!(read, json!({ "data": { "version": 1, "cards": [theirs] } }));
    }
}

fn full_layout(world: &World, limit: usize) -> Vec<Value> {
    let leaf = world.stock(world.diesel, json!({}));
    let size = |cards: &[Value]| json!({ "version": 1, "cards": cards }).to_string().len();
    let mut cards: Vec<Value> = (0..24).map(|_| card(leaf.clone())).collect();
    for index in (0..24).cycle() {
        let mut grown = cards.clone();
        grown[index]["formula"] = op("add", &[grown[index]["formula"].clone(), leaf.clone()]);
        if size(&grown) > limit {
            break;
        }
        cards = grown;
    }
    let mut missing = limit - size(&cards);
    for card in &mut cards {
        let more = missing.min(40);
        card["title"] = json!(format!("Card de teste{}", "x".repeat(more)));
        missing -= more;
    }
    assert_eq!(size(&cards), limit);
    cards
}

#[sqlx::test(migrations = false)]
async fn the_kept_fields_do_not_count_in_the_36_kb_of_a_save(pool: PgPool) {
    let api = api(&pool).await;
    let plain = full_layout(&api.world, LAYOUT_BODY_LIMIT);
    let cards = tiled(&plain);
    api.store(&cards).await;

    let (status, body) = api.put(1, &plain).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!(cards));
    let bytes: i32 =
        sqlx::query_scalar("SELECT octet_length(layout::text) FROM dashboard.dashboards")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!((36 * 1024..=65_536).contains(&bytes), "{bytes}");

    let mut above = plain;
    let title = format!("{}x", above[23]["title"].as_str().unwrap());
    above[23]["title"] = json!(title);
    assert_eq!(api.put(2, &above).await.0, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn a_full_dashboard_of_release_1_can_still_save_its_first_places(pool: PgPool) {
    let api = api(&pool).await;
    let plain = full_layout(&api.world, 32 * 1024);
    api.store(&plain).await;
    let mut cards = tiled(&plain);
    for card in &mut cards {
        card["model"] = json!("x".repeat(40));
    }

    let (status, body) = api.put(1, &cards).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn what_is_read_can_always_be_sent_back(pool: PgPool) {
    let api = api(&pool).await;
    let mut malformed = known();
    malformed["grid"] = json!("x");
    malformed["model"] = json!(null);
    malformed["phone"] = json!({ "order": [1] });
    let mut unknown = placed(&known(), 4);
    unknown["note"] = json!("x");
    let cards = [placed(&known(), 0), malformed, unknown, placed(&chart(), 8)];
    api.store(&cards).await;

    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    let answered = read["data"]["cards"].as_array().unwrap();
    assert_eq!(answered[0], cards[0]);
    assert_eq!(answered[0]["kind"], "number");
    assert_eq!(answered[1]["kind"], "number");
    for name in ["grid", "model", "phone"] {
        assert!(answered[1].get(name).is_none(), "{name}");
    }
    let (status, saved) = api.put(1, answered).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"], read["data"]["cards"]);
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn a_save_that_kept_fields_take_over_the_tables_limit_changes_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let mut plain = full_layout(&api.world, LAYOUT_BODY_LIMIT);
    let mut stored = plain[0].clone();
    stored["model"] = json!("x".repeat(50 * 1024));
    api.store(std::slice::from_ref(&stored)).await;

    let (status, _) = api.put(1, &plain).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(api.stored().await, json!([stored]));
    assert!(actions(&pool).await.is_empty());

    plain.truncate(2);
    assert_eq!(api.put(1, &plain).await.0, StatusCode::OK);
    assert_eq!(api.stored().await, json!([stored, plain[1]]));
}

fn ready(chart: &str, options: Value) -> Value {
    json!({
        "id": Uuid::now_v7(), "kind": "chart", "title": "Contas da Maria", "width": 2,
        "ready": { "chart": chart, "options": options },
    })
}

impl Api {
    async fn chart(&self, body: Value) -> (StatusCode, Value) {
        self.owner(Method::POST, "/dashboard/charts/preview", Some(body))
            .await
    }
}

#[sqlx::test(migrations = false)]
async fn a_chart_is_saved_among_the_numbers_and_only_its_title_is_personal(pool: PgPool) {
    let api = api(&pool).await;
    let ready = ready(
        "money_in_and_out",
        json!({ "months": 6, "account_id": Uuid::now_v7() }),
    );
    let (series, number) = (chart(), known());
    api.store(std::slice::from_ref(&series)).await;

    let sent = [number.clone(), ready.clone(), unsupported(&series)];
    let (status, saved) = api.put(1, &sent).await;
    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"][1], ready);
    assert_eq!(api.stored().await[1], ready);
    assert_eq!(ids(&values), [number["id"].clone()]);
    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        ["/cards/0", "/cards/0/title", "/cards/1/title", "/cards/2"]
    );
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["after"]["cards"][1], ready);
    assert_eq!(action["after"]["cards"][2]["series"][0]["label"], "Soja");
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_of_charts_only_opens_no_source_for_its_values(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[ready("expected_cash", json!({}))]).await;
    let opened = api.world.sources.read(|figures| figures.opened);

    let (status, values) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(values["data"]["cards"], json!([]));
    assert_eq!(api.world.sources.read(|figures| figures.opened), opened);
}

#[sqlx::test(migrations = false)]
async fn a_chart_has_the_contracts_shape(pool: PgPool) {
    let api = api(&pool).await;
    let cash = ready("expected_cash", json!({}));
    let category_id = Uuid::now_v7();
    api.world.sources.change(|figures| {
        figures.categories.push((
            CategoryKind::Expense,
            CategoryMonths {
                id: category_id,
                name: "Frete".to_string(),
                is_payroll: false,
                outside: false,
                amounts: vec![CategoryAmount {
                    month: month_of(today()),
                    payroll: false,
                    amount: 12_345,
                    encontro: 0,
                }],
            },
        ));
    });

    let (status, unsaved) = api.chart(json!({ "card": cash })).await;
    api.put(0, std::slice::from_ref(&cash)).await;
    let (_, stored) = api.chart(json!({ "card_id": cash["id"] })).await;
    let expenses = ready("expenses_by_category", json!({ "period": "this_month" }));
    let (_, bars) = api.chart(json!({ "card": expenses })).await;

    assert_eq!(status, StatusCode::OK, "{unsaved}");
    assert_eq!(unsaved["meta"]["version"], 0);
    assert_eq!(stored["meta"]["version"], 1);
    assert!(stored["meta"]["evaluated_at"].is_string());
    assert_eq!(stored["data"], unsaved["data"]);
    let mut data = stored["data"].clone();
    let chart = data.as_object_mut().unwrap().remove("chart").unwrap();
    assert_eq!(
        data,
        json!({
            "id": cash["id"], "state": "ok", "value": null, "reason": null, "unit": "brl",
            "warnings": [], "harvests": [], "lines": null, "comparison": null,
        })
    );
    assert_eq!(chart["shape"], "columns");
    assert_eq!(chart["notes"], json!(["expected_cash"]));
    assert_eq!(chart["chosen"], json!({ "product": null, "harvest": null }));
    let columns = chart["columns"].as_array().unwrap();
    assert_eq!(
        columns[0],
        json!({ "kind": "month", "month": today().format("%Y-%m").to_string(),
                "in_progress": false })
    );
    assert_eq!(columns[6], json!({ "kind": "later" }));
    assert_eq!(chart["series"][0]["key"], "expected");
    assert_eq!(chart["series"][0]["label"], Value::Null);
    assert_eq!(
        chart["series"][0]["points"][0],
        json!({ "value": "1000.00" })
    );

    let mut bars = bars["data"]["chart"].clone();
    let period = bars.as_object_mut().unwrap().remove("period").unwrap();
    assert_eq!(period["from"], json!(month_of(today())));
    assert_eq!(
        bars,
        json!({
            "shape": "bars", "empty": false,
            "notes": ["grain_and_withheld_left_out", "offsets_included"],
            "chosen": { "product": null, "harvest": null },
            "bars": [{ "key": category_id, "name": { "text": "Frete" }, "value": "123.45" }],
            "rest": null, "total": { "kind": "all", "value": "123.45" },
            "left_out": 0, "without_price": [],
        })
    );
}

#[sqlx::test(migrations = false)]
async fn a_chart_without_the_permission_opens_no_source_and_tells_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let member = api.world.member(&["account:read"]);
    let body = json!({ "card": ready("open_by_due_month", json!({})) });

    let (status, answer) = api
        .send(
            member,
            CompanyKind::Farm,
            Method::POST,
            "/dashboard/charts/preview",
            Some(body),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["data"]["state"], "no_permission");
    assert_eq!(answer["data"]["chart"], Value::Null);
    assert_eq!(answer["data"]["unit"], Value::Null);
    assert_eq!(api.world.sources.read(|figures| figures.opened), 0);
}

#[sqlx::test(migrations = false)]
async fn the_preview_of_a_number_refuses_a_chart(pool: PgPool) {
    let api = api(&pool).await;
    let (ready, series) = (ready("expected_cash", json!({})), chart());
    api.store(&[ready.clone(), series.clone()]).await;

    for (answer, field) in [
        (api.preview(json!({ "card": ready })).await, "card/kind"),
        (
            api.preview(json!({ "card_id": ready["id"] })).await,
            "card_id",
        ),
        (api.chart(json!({})).await, "card"),
        (
            api.chart(json!({ "card": ready, "card_id": ready["id"] }))
                .await,
            "card",
        ),
    ] {
        assert_eq!(answer.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", answer.1);
        assert_eq!(error(&answer.1, "field"), field);
    }
    for id in [json!(Uuid::now_v7()), series["id"].clone()] {
        let (status, _) = api.chart(json!({ "card_id": id })).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = api.chart(json!({ "card": series })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn a_saved_card_never_turns_into_the_other_kind(pool: PgPool) {
    let api = api(&pool).await;
    let number = known();
    let mut turned = ready("expected_cash", json!({}));
    turned["id"] = number["id"].clone();
    api.put(0, std::slice::from_ref(&number)).await;

    let (status, answer) = api.put(1, &[turned]).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&answer, "field"), "cards/0/kind");
    assert_eq!(api.stored().await[0], number);
}

#[sqlx::test(migrations = false)]
async fn the_catalog_offers_the_charts_and_categories_the_member_may_read(pool: PgPool) {
    let api = api(&pool).await;
    api.world.sources.change(|figures| {
        figures.category_options = [("Frete", false), ("Salários", true)]
            .map(|(name, is_payroll)| CategoryOption {
                id: Uuid::now_v7(),
                name: name.to_string(),
                kind: CategoryKind::Expense,
                is_payroll,
            })
            .into();
    });
    let read = |actor: Actor| {
        api.send(
            actor,
            CompanyKind::Farm,
            Method::GET,
            "/dashboard/catalog",
            None,
        )
    };
    let names = |body: &Value, list: &str, field: &str| -> Vec<String> {
        body["data"][list]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item[field].as_str().unwrap().to_string())
            .collect()
    };

    let (_, all) = read(api.world.owner()).await;
    let offered = names(&all, "charts", "id");
    assert_eq!(
        offered[15..],
        [
            "own_stock_by_month",
            "stock_by_product",
            "stock_by_harvest",
            "farm_sales_by_month",
            "sales_by_buyer",
            "grain_losses_by_month",
            "input_purchases_by_month",
            "harvested_by_month",
            "field_cost_per_hectare",
            "field_yield_per_hectare"
        ]
    );
    assert_eq!(
        all["data"]["charts"][15]["options"],
        json!([
            { "name": "product_id", "required": true },
            { "name": "harvest", "required": false },
            { "name": "months", "required": true },
        ])
    );
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let named = &document["components"]["schemas"]["DashboardChartOptionNameData"]["enum"];
    for option in all["data"]["charts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|chart| chart["options"].as_array().unwrap())
    {
        assert!(
            named.as_array().unwrap().contains(&option["name"]),
            "{option}"
        );
    }
    let (_, chosen) = read(api.world.member(&["stock_balance:read"])).await;
    assert_eq!(names(&chosen, "charts", "id"), ["stock_by_product"]);
    assert_eq!(
        all["data"]["charts"][10],
        json!({
            "id": "category_by_month", "shape": "columns", "customizable": false,
            "options": [
                { "name": "category_id", "required": true },
                { "name": "months", "required": true },
            ],
        })
    );
    assert_eq!(names(&all, "categories", "name"), ["Frete", "Salários"]);
    assert_eq!(all["data"]["categories"][0]["kind"], "expense");

    let (_, some) = read(api.world.member(&["category:read", "account:read"])).await;
    assert_eq!(names(&some, "charts", "id"), ["balance_by_account"]);
    assert_eq!(names(&some, "categories", "name"), ["Frete"]);
    let (_, none) = read(api.world.member(&["payroll:read"])).await;
    assert_eq!(none["data"]["charts"], json!([]));
    assert_eq!(none["data"]["categories"], json!([]));
}

#[test]
fn the_document_has_the_eight_operations() {
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut ids: Vec<&str> = document["paths"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|path| path.as_object().unwrap().values())
        .filter_map(|operation| operation["operationId"].as_str())
        .collect();
    ids.sort_unstable();

    assert_eq!(
        ids,
        [
            "dashboard_catalog",
            "dashboard_chart_preview",
            "dashboard_get",
            "dashboard_preview",
            "dashboard_put",
            "dashboard_reset",
            "dashboard_suggest",
            "dashboard_values",
        ]
    );
    let schemas = document["components"]["schemas"].as_object().unwrap();
    let mut errors = vec![(ErrorBody::name().into_owned(), ErrorBody::schema())];
    ErrorBody::schemas(&mut errors);
    for name in schemas.keys() {
        assert!(
            name.starts_with("Dashboard") || errors.iter().any(|(error, _)| error == name),
            "{name}"
        );
    }
}

fn choice(world: &World) -> Value {
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    let balance = json!({ "metric": "finance.account_balance" });
    let price = op("div", &[balance.clone(), json!({ "const": "0" })]);
    function(
        "if",
        &[
            compared("gt", &soy, &json!({ "const": "1000" })),
            balance,
            function("if_error", &[price, json!({ "const": "-1.50" })]),
        ],
    )
}

#[sqlx::test(migrations = false)]
async fn a_function_is_saved_answered_audited_and_exported_with_its_name(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [card(choice(&api.world)), known()];

    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["cards"], json!(cards));

    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read["data"]["cards"], json!(cards));
    assert_eq!(api.stored().await, json!(cards));

    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;
    let value = &values["data"]["cards"][0];
    assert_eq!(value["state"], "ok", "{values}");
    assert_eq!(value["value"], "-1.50");
    assert_eq!(value["warnings"], json!([]));
    let (_, preview) = api.preview(json!({ "card": cards[0] })).await;
    assert_eq!(preview["data"]["value"], "-1.50");

    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        ["/cards/0/title", "/cards/1/title"]
    );
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["after"]["cards"], json!(cards));
    let exported = find_company_dashboards(&pool, api.world.company_id)
        .await
        .unwrap();
    assert_eq!(exported[0].layout, json!({ "cards": cards }));
}

#[sqlx::test(migrations = false)]
async fn a_function_out_of_the_rules_is_refused_by_the_save_and_the_preview(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let one = json!({ "const": "1" });
    let mut deep = one.clone();
    for _ in 0..24 {
        deep = function("abs", &[deep]);
    }
    let untyped = world.stock(world.corn, json!({}));
    let count = "Uma função da fórmula tem números a mais ou a menos.";

    for (formula, message) in [
        (
            function("sum", &[json!({ "const": "1.2" })]),
            "SOMA precisa de pelo menos dois números, separados por ponto e vírgula.",
        ),
        (function("max", &vec![one.clone(); 13]), "números demais"),
        (function("abs", &[one.clone(), one.clone()]), count),
        (
            function("if", &[one.clone(), one.clone(), one.clone()]),
            "SE começa com uma comparação",
        ),
        (
            function("round", &[one.clone(), json!({ "const": "7" })]),
            "de 0 a 6",
        ),
        (
            function("median", &[one.clone(), one.clone()]),
            "ler a fórmula",
        ),
        (deep, "funções demais"),
        (
            function("abs", std::slice::from_ref(&untyped)),
            "Escolha o tipo de safra para Milho.",
        ),
        (
            function("if", &[compared("gt", &untyped, &one), one.clone(), one]),
            "Escolha o tipo de safra para Milho.",
        ),
    ] {
        let bad = card(formula);
        for ((status, body), field) in [
            (api.put(0, &[known(), bad.clone()]).await, "cards/1/formula"),
            (api.preview(json!({ "card": bad })).await, "card/formula"),
        ] {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
            assert_eq!(error(&body, "field"), field);
            assert!(error(&body, "message").contains(message), "{body}");
        }
    }

    let in_money = function("max", &[cash(), json!({ "const": "0" })]);
    let (status, body) = api.put(0, &[formatted("percent", in_money)]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "cards/0/format");
    assert_eq!(api.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_comparison_outside_a_condition_is_a_bad_request(pool: PgPool) {
    let api = api(&pool).await;
    let one = json!({ "const": "1" });
    let equal = compared("eq", &one, &one);

    for formula in [equal.clone(), function("sum", &[one, equal])] {
        let (status, _) = api.put(0, &[card(formula)]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(api.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_percent_follows_the_unit_of_a_choice_of_fixed_numbers(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    let fixed = |text: &str| json!({ "const": text });
    let tier = function(
        "if",
        &[compared("gt", &soy, &fixed("50")), fixed("0.5"), fixed("0")],
    );
    let share = op("div", &[cash(), op("mul", &[cash(), fixed("4")])]);
    let of_the_share = formatted("percent", function("max", &[share, tier.clone()]));
    let in_money = formatted("percent", function("max", &[cash(), tier]));

    let (status, body) = api.preview(json!({ "card": of_the_share })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["value"], "50.00");
    assert_eq!(body["data"]["warnings"], json!([]));
    let (status, body) = api.put(0, &[in_money]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(error(&body, "field"), "cards/0/format");
}

fn titled(title: &str, formula: Value) -> Value {
    let mut card = card(formula);
    card["title"] = json!(title);
    card
}

fn balance() -> Value {
    json!({ "metric": "finance.account_balance" })
}

fn half(card: &Value) -> Value {
    op("div", &[used(card), json!({ "const": "2" })])
}

fn numbers(count: usize) -> Value {
    function("sum", &vec![json!({ "const": "1" }); count])
}

fn refused(answer: &(StatusCode, Value), field: &str, message: &str) {
    let (status, body) = answer;
    assert_eq!(*status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(error(body, "code"), "invalid");
    assert_eq!(error(body, "field"), field, "{body}");
    assert_eq!(error(body, "message"), message);
}

impl Api {
    async fn values(&self) -> Vec<Value> {
        let (status, body) = self.owner(Method::GET, "/dashboard/values", None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"]["cards"].as_array().unwrap().clone()
    }
}

#[sqlx::test(migrations = false)]
async fn a_card_that_uses_another_is_saved_and_follows_it(pool: PgPool) {
    let api = api(&pool).await;
    let mut source = titled("Caixa", balance());
    let user = titled("Metade", half(&source));
    let cards = [user.clone(), source.clone()];

    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["cards"], json!(cards));
    assert_eq!(api.stored().await, json!(cards));
    assert_eq!(api.values().await[0]["value"], "500.00");

    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        ["/cards/0/title", "/cards/1/title"]
    );
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["after"]["cards"], json!(cards));
    let exported = find_company_dashboards(&pool, api.world.company_id)
        .await
        .unwrap();
    assert_eq!(exported[0].layout, json!({ "cards": cards }));

    source["title"] = json!("Outro nome");
    source["formula"] = json!({ "metric": "finance.receivable_open" });
    let (status, _) = api.put(1, &[source, user]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(api.values().await[1]["value"], "250.00");
}

#[sqlx::test(migrations = false)]
async fn a_circle_is_refused_in_one_save_in_two_and_from_two_tabs(pool: PgPool) {
    let api = api(&pool).await;
    let circle = |title: &str| format!("Este card já usa {title}. Um não pode depender do outro.");
    let mut itself = titled("Sozinho", balance());
    itself["formula"] = half(&itself);
    refused(
        &api.put(0, &[known(), itself]).await,
        "cards/1/formula",
        &circle("Sozinho"),
    );

    let mut first = titled("A", balance());
    let second = titled("B", half(&first));
    let third = titled("C", half(&second));
    let mut closed = first.clone();
    closed["formula"] = half(&third);
    let all = [second.clone(), third.clone(), closed.clone()];
    refused(&api.put(0, &all).await, "cards/0/formula", &circle("A"));
    assert_eq!(api.rows().await, 0);

    let open = [second.clone(), third.clone(), first.clone()];
    assert_eq!(api.put(0, &open).await.0, StatusCode::OK);
    refused(&api.put(1, &all).await, "cards/2/formula", &circle("C"));

    first["title"] = json!("A mudou");
    let renamed = [second, third, first];
    assert_eq!(api.put(1, &renamed).await.0, StatusCode::OK);
    let (status, body) = api.put(1, &all).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "conflict");
    assert_eq!(api.stored().await, json!(renamed));
}

#[sqlx::test(migrations = false)]
async fn a_change_that_breaks_a_card_that_uses_it_is_refused_by_its_name(pool: PgPool) {
    let api = api(&pool).await;
    let source = titled("Base", balance());
    let user = titled("Soma", op("add", &[used(&source), used(&source)]));
    let mut share = titled("Parte", op("div", &[balance(), used(&source)]));
    share["format"] = json!("percent");
    let with = |formula: Value| {
        let mut changed = source.clone();
        changed["formula"] = formula;
        [changed, user.clone(), share.clone()]
    };
    assert_eq!(api.put(0, &with(balance())).await.0, StatusCode::OK);

    refused(
        &api.put(1, &with(numbers(7))).await,
        "cards/1/formula",
        "Com esta mudança, a fórmula do card Soma passa de 12 números. Use menos números neste card ou no card Soma.",
    );
    let deep = (0..23).fold(json!({ "const": "1" }), |inner, _| {
        function("abs", &[inner])
    });
    refused(
        &api.put(1, &with(deep)).await,
        "cards/1/formula",
        "Com esta mudança, a fórmula do card Soma tem parênteses ou funções demais. Simplifique uma das fórmulas.",
    );
    let lines = api
        .world
        .stock(api.world.corn, json!({ "harvest": "current" }));
    refused(
        &api.put(1, &with(lines)).await,
        "cards/1/formula",
        "Com esta mudança, o card Soma usa Base, que mostra mais de um valor. Escolha um card com um valor só.",
    );
    let sacks = api
        .world
        .stock(api.world.soy, json!({ "harvest": api.world.soy_harvest }));
    refused(
        &api.put(1, &with(sacks)).await,
        "cards/2/format",
        "Com esta mudança, o card Parte não pode mais ser porcentagem. Mude o formato dele.",
    );
    let mut in_percent = user.clone();
    in_percent["format"] = json!("percent");
    refused(
        &api.put(1, &[source.clone(), in_percent]).await,
        "cards/1/format",
        "Use porcentagem só em uma divisão entre valores da mesma unidade.",
    );

    let mut own = user.clone();
    own["formula"] = function("sum", &[used(&source), numbers(6)]);
    let mut seven = source.clone();
    seven["formula"] = numbers(7);
    refused(
        &api.put(1, &[seven, own]).await,
        "cards/1/formula",
        "A fórmula tem números demais. O máximo é 12.",
    );
    assert_eq!(api.stored().await, json!(with(balance())));
}

#[sqlx::test(migrations = false)]
async fn a_problem_already_stored_never_stops_the_save_of_another_card(pool: PgPool) {
    let api = api(&pool).await;
    let mut one = titled("Um", balance());
    let two = titled("Dois", half(&one));
    one["formula"] = half(&two);
    let seven = titled("Sete", numbers(7));
    let fourteen = titled("Quatorze", op("add", &[used(&seven), used(&seven)]));
    let lines = titled(
        "Milho",
        api.world
            .stock(api.world.corn, json!({ "harvest": "current" })),
    );
    let of_lines = titled("Do milho", half(&lines));
    let other = known();
    let mut cards = vec![one, two, seven, fourteen, lines, of_lines, other];
    api.store(&cards).await;

    let values = api.values().await;
    for index in [0, 1, 3, 5] {
        assert_eq!(values[index]["state"], "unavailable", "{index}");
        assert_eq!(
            values[index]["reason"],
            json!({ "code": "card_not_usable" })
        );
        assert_eq!(values[index]["value"], Value::Null);
    }
    let stored = json!({ "card_id": cards[0]["id"] });
    let (_, preview) = api.preview(stored).await;
    assert_eq!(preview["data"]["reason"]["code"], "card_not_usable");

    cards[6]["formula"] = numbers(2);
    cards[0]["title"] = json!("Um, com outro nome");
    cards[2]["formula"] = numbers(8);
    cards.swap(1, 5);
    let (status, body) = api.put(1, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!(cards));

    cards[0]["formula"] = balance();
    let (status, body) = api.put(2, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.values().await[5]["value"], "500.00");
}

#[sqlx::test(migrations = false)]
async fn a_card_used_and_removed_leaves_the_other_saved_and_says_so(pool: PgPool) {
    let api = api(&pool).await;
    let source = titled("Base", balance());
    let user = titled("Metade", half(&source));
    api.put(0, &[source.clone(), user.clone()]).await;

    let (status, _) = api.put(1, std::slice::from_ref(&user)).await;
    assert_eq!(status, StatusCode::OK);
    let values = api.values().await;
    assert_eq!(values[0]["state"], "unavailable");
    assert_eq!(values[0]["reason"], json!({ "code": "card_removed" }));

    let (status, _) = api.put(2, &[user.clone(), source]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(api.values().await[0]["value"], "500.00");

    let (status, body) = api.suggest(json!({ "version": 3, "replace": true })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!ids(&body).contains(&user["id"]));
    assert!(!api.stored().await.to_string().contains("\"card\""));
}

#[sqlx::test(migrations = false)]
async fn a_card_of_another_member_is_as_unknown_as_one_that_never_existed(pool: PgPool) {
    let api = api(&pool).await;
    let theirs = titled("Segredo", balance());
    api.put(0, std::slice::from_ref(&theirs)).await;
    let mine = [
        titled("Dela", half(&theirs)),
        titled("Nenhum", half(&json!({ "id": Uuid::now_v7() }))),
    ];
    let me = Actor::user(
        None,
        Uuid::now_v7(),
        api.world.company_id,
        true,
        BTreeSet::new(),
    );
    let send =
        |method, uri, body| api.send(me.clone(), CompanyKind::GrainMerchant, method, uri, body);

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
        "Este card já usa Metade. Um não pode depender do outro.",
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

fn chart_at(card: &Value, (x, y, w, h): (i64, i64, i64, i64)) -> Value {
    let mut placed = card.clone();
    placed["grid"] = json!({ "x": x, "y": y, "w": w, "h": h });
    placed["model"] = json!("chart_small");
    placed["phone"] = json!(y);
    placed["width"] = json!(match w {
        ..=4 => 1,
        5..=8 => 2,
        _ => 3,
    });
    placed
}

#[sqlx::test(migrations = false)]
async fn a_chart_keeps_its_place_its_model_and_its_order_through_the_saves(pool: PgPool) {
    let api = api(&pool).await;
    let plain = ready("money_in_and_out", json!({ "months": 6 }));
    let mut chart = chart_at(&plain, (0, 0, 4, 3));
    let number = placed(&known(), 8);

    let mut sent = chart.clone();
    sent["width"] = json!(3);
    let (status, saved) = api.put(0, &[sent, number.clone()]).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"], json!([chart, number]));
    assert_eq!(api.stored().await, json!([chart, number]));
    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read["data"], saved["data"]);

    let mut edited = plain.clone();
    edited["title"] = json!("Outro nome");
    edited["ready"]["options"]["months"] = json!(12);
    chart["title"] = edited["title"].clone();
    chart["ready"] = edited["ready"].clone();
    let (status, body) = api.put(1, &[number.clone(), edited.clone()]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!([number, chart]));

    edited["model"] = json!(null);
    chart.as_object_mut().unwrap().remove("model");
    let (status, body) = api.put(2, &[number.clone(), edited]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!([number, chart]));

    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        ["/cards/0/title", "/cards/1/title"]
    );
    let exported = find_company_dashboards(&pool, api.world.company_id)
        .await
        .unwrap();
    assert_eq!(exported[0].layout, json!({ "cards": [number, chart] }));
}

#[sqlx::test(migrations = false)]
async fn a_chart_out_of_its_sizes_or_over_another_card_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let number = placed(&known(), 0);
    let plain = ready("expected_cash", json!({}));

    for (w, h) in [(4, 3), (8, 8)] {
        let version = api.version().await.as_i64().unwrap();
        let sent = [number.clone(), chart_at(&plain, (4, 0, w, h))];
        let (status, body) = api.put(i32::try_from(version).unwrap(), &sent).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let stored = api.stored().await;
    for place in [
        (4, 0, 3, 3),
        (4, 0, 4, 2),
        (4, 0, 4, 9),
        (9, 0, 4, 3),
        (3, 1, 4, 3),
    ] {
        refused(
            &api.put(2, &[number.clone(), chart_at(&plain, place)]).await,
            "cards/1/grid",
            "O card Contas da Maria não cabe nesse lugar ou nesse tamanho. Mude o lugar ou o tamanho e salve de novo.",
        );
    }
    let mut unknown = plain.clone();
    unknown["model"] = json!("Resumido");
    let (status, body) = api.put(2, &[number.clone(), unknown]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(error(&body, "field"), "cards/1/model");
    let mut list = plain;
    list["grid"] = json!([4, 0, 4, 3]);
    let (status, _) = api.put(2, &[number, list]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(api.stored().await, stored);
}

#[sqlx::test(migrations = false)]
async fn a_malformed_presentation_of_a_chart_is_kept_and_the_chart_works(pool: PgPool) {
    let api = api(&pool).await;
    let plain = ready("expected_cash", json!({}));
    let mut stored = plain.clone();
    stored["grid"] = json!({ "x": 0, "y": 0, "w": 3, "h": 3 });
    stored["model"] = json!("X y");
    stored["phone"] = json!("Maria");
    api.store(std::slice::from_ref(&stored)).await;

    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read["data"]["cards"], json!([plain]));
    let (status, value) = api.chart(json!({ "card_id": plain["id"] })).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["data"]["state"], "ok");
    let shown = chart_at(&plain, (0, 0, 4, 3));
    let (_, unsaved) = api.chart(json!({ "card": shown })).await;
    assert_eq!(unsaved["data"], value["data"]);

    let (status, body) = api.put(1, std::slice::from_ref(&plain)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!([stored]));
    assert_eq!(
        actions(&pool).await[0].personal_fields,
        [
            "/cards/0/title",
            "/cards/0/grid",
            "/cards/0/model",
            "/cards/0/phone",
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_of_24_charts_with_places_is_saved_and_replaced(pool: PgPool) {
    let api = api(&pool).await;
    let cards: Vec<Value> = (0..24)
        .map(|index| {
            let options = json!({ "months": 12, "category_id": Uuid::now_v7() });
            let mut plain = ready("category_by_month", options);
            plain["title"] = json!("x".repeat(60));
            let mut card = chart_at(&plain, (index % 3 * 4, index / 3 * 3, 4, 3));
            card["model"] = json!("x".repeat(40));
            card
        })
        .collect();

    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored().await, json!(cards));

    let (status, body) = api.suggest(json!({ "version": 1 })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(error(&body, "code"), "dashboard_not_empty");
    assert_eq!(api.stored().await, json!(cards));

    let (status, body) = api.suggest(json!({ "version": 1, "replace": true })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        ids(&body)
            .iter()
            .all(|id| cards.iter().all(|card| card["id"] != *id))
    );
    let action = serde_json::to_value(&actions(&pool).await[1]).unwrap();
    assert_eq!(action["before"]["cards"], json!(cards));
}

#[sqlx::test(migrations = false)]
async fn a_chart_is_never_used_by_another_card(pool: PgPool) {
    let api = api(&pool).await;
    let message = "Contas da Maria mostra mais de um valor. Escolha um card com um valor só.";
    let chart = ready("expected_cash", json!({}));
    let mut user = titled("Metade", half(&chart));
    let mut number = known();
    api.store(&[chart.clone(), user.clone(), number.clone()])
        .await;

    let values = api.values().await;
    assert_eq!(values[0]["state"], "unavailable");
    assert_eq!(values[0]["reason"], json!({ "code": "card_not_usable" }));
    assert_eq!(values[1]["state"], "ok");
    let (_, stored) = api.preview(json!({ "card_id": user["id"] })).await;
    assert_eq!(stored["data"]["reason"]["code"], "card_not_usable");

    user["title"] = json!("Outro nome");
    number["formula"] = numbers(2);
    let mut cards = vec![chart.clone(), user.clone(), number];
    let (status, body) = api.put(1, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let new = titled("Nova", half(&chart));
    refused(
        &api.preview(json!({ "card": new })).await,
        "card/formula",
        message,
    );
    cards.push(new);
    refused(&api.put(2, &cards).await, "cards/3/formula", message);
    cards.pop();
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn a_chart_that_takes_the_id_a_card_uses_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let chart = ready("expected_cash", json!({}));
    let user = titled("Metade", half(&chart));
    let (status, _) = api.put(0, std::slice::from_ref(&user)).await;
    assert_eq!(status, StatusCode::OK);

    refused(
        &api.put(1, &[user.clone(), chart]).await,
        "cards/0/formula",
        "Com esta mudança, o card Metade usa Contas da Maria, que mostra mais de um valor. Escolha um card com um valor só.",
    );
    assert_eq!(api.stored().await, json!([user]));
}

#[sqlx::test(migrations = false)]
async fn the_preview_of_a_chart_takes_no_used_cards(pool: PgPool) {
    let api = api(&pool).await;
    let chart = ready("expected_cash", json!({}));

    let (status, body) = api.chart(json!({ "card": chart, "uses": [] })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    refused(
        &api.chart(json!({ "card": chart, "uses": [known()] })).await,
        "uses",
        "Um gráfico não usa outros cards.",
    );
}

#[sqlx::test(migrations = false)]
async fn the_calls_of_a_used_card_count_once_and_those_of_a_side_not_chosen_count(pool: PgPool) {
    let api = api(&pool).await;
    let account = || {
        metric(
            "finance.account_balance",
            json!({ "account_id": Uuid::now_v7() }),
        )
    };
    let mut cards: Vec<Value> = (0..6)
        .map(|_| {
            let leaves: Vec<Value> = (0..8).map(|_| account()).collect();
            card(op("add", &leaves))
        })
        .collect();
    let fixed = |text: &str| json!({ "const": text });
    let choice = |side: Value| {
        let never = compared("gt", &fixed("1"), &fixed("2"));
        card(function("if", &[never, side, used(&cards[0])]))
    };
    let (within, above) = (choice(fixed("0")), choice(account()));

    cards.push(within);
    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    cards[6] = above;
    refused(
        &api.put(1, &cards).await,
        "cards",
        "O dashboard tem dados demais para calcular de uma vez. Remova alguns cards.",
    );
}

const PAST: [Option<i128>; 6] = [
    None,
    Some(0),
    Some(20_000),
    Some(-50_000),
    Some(99_999),
    Some(100_000),
];

impl Api {
    fn past(&self, balances: [Option<i128>; 6], dated_ahead: bool) {
        let months = MonthWindow::ending(today(), Months::Six).months();
        self.world.sources.change(|figures| {
            figures.account_months = Some(AccountMonths {
                months: months
                    .zip(balances)
                    .map(|(month, balance)| AccountMonth {
                        month,
                        balance,
                        ..AccountMonth::default()
                    })
                    .collect(),
                dated_ahead,
            });
        });
    }

    async fn history(&self, body: Value) -> Value {
        let (status, answer) = self.chart(body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"].clone()
    }
}

fn points(history: &Value) -> Vec<&str> {
    history["chart"]["series"][0]["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|point| {
            point["value"]
                .as_str()
                .unwrap_or_else(|| point["reason"].as_str().unwrap())
        })
        .collect()
}

fn fixed(text: &str) -> Value {
    json!({ "const": text })
}

#[sqlx::test(migrations = false)]
async fn a_balance_answers_its_past_months_and_the_difference_from_the_last_one(pool: PgPool) {
    let api = api(&pool).await;
    api.past(PAST, false);
    let card = known();

    let history = api.history(json!({ "card": card })).await;

    assert_eq!(
        api.world.sources.calls(),
        ["account_balance", "account_months"]
    );
    assert_eq!(api.rows().await, 0);
    assert_eq!(history["state"], "ok");
    assert_eq!(history["unit"], "brl");
    assert_eq!(history["value"], "1000.00");
    let columns = history["chart"]["columns"].as_array().unwrap();
    let in_progress: Vec<&Value> = columns
        .iter()
        .map(|column| &column["in_progress"])
        .collect();
    assert_eq!(
        json!(in_progress),
        json!([false, false, false, false, false, true])
    );
    assert_eq!(
        history["comparison"],
        json!({ "month": columns[4]["month"], "value": "999.99", "difference": "0.01" })
    );
    assert_eq!(history["chart"]["series"][0]["key"], "value");
    assert_eq!(history["chart"]["notes"], json!([]));
    assert_eq!(history["chart"]["empty"], false);
    assert_eq!(
        points(&history),
        [
            "no_account",
            "0.00",
            "200.00",
            "-500.00",
            "999.99",
            "1000.00"
        ]
    );
    let chart = ready("account_balance_by_month", json!({ "months": 6 }));
    let chart = api.history(json!({ "card": chart })).await;
    assert_eq!(points(&chart), points(&history));
    assert_eq!(chart["comparison"], Value::Null);

    api.put(0, std::slice::from_ref(&card)).await;
    assert_eq!(api.history(json!({ "card_id": card["id"] })).await, history);
    assert_eq!(api.values().await[0]["value"], history["value"]);
    assert_eq!(api.stored().await, json!([card]));
}

#[sqlx::test(migrations = false)]
async fn a_formula_is_applied_to_each_month(pool: PgPool) {
    let api = api(&pool).await;
    api.past(PAST, false);
    let source = titled("Caixa", op("mul", &[balance(), fixed("3")]));
    let double = op("mul", &[balance(), fixed("2")]);
    let positive = compared("gt", &balance(), &fixed("0"));
    let itself = op("div", &[balance(), balance()]);

    for (formula, expected) in [
        (
            half(&source),
            [
                "no_account",
                "0.00",
                "300.00",
                "-750.00",
                "1499.99",
                "1500.00",
            ],
        ),
        (
            op("div", &[fixed("100"), balance()]),
            [
                "no_account",
                "division_by_zero",
                "0.5000",
                "-0.2000",
                "0.1000",
                "0.1000",
            ],
        ),
        (
            function("if_error", &[itself, fixed("7")]),
            [
                "no_account",
                "7.0000",
                "1.0000",
                "1.0000",
                "1.0000",
                "1.0000",
            ],
        ),
        (
            function("if", &[positive, double, balance()]),
            [
                "no_account",
                "0.00",
                "400.00",
                "-500.00",
                "1999.98",
                "2000.00",
            ],
        ),
    ] {
        let card = card(formula);
        let history = api.history(json!({ "card": card, "uses": [source] })).await;
        assert_eq!(points(&history), expected, "{history}");
        assert_ne!(history["comparison"], Value::Null, "{history}");
    }
    assert_eq!(api.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_difference_is_subtracted_before_it_is_rounded(pool: PgPool) {
    let api = api(&pool).await;
    api.past(PAST, false);

    let halved = card(op("div", &[balance(), fixed("2")]));
    let history = api.history(json!({ "card": halved })).await;

    assert_eq!(history["value"], "500.00");
    assert_eq!(history["comparison"]["value"], "500.00");
    assert_eq!(history["comparison"]["difference"], "0.01");
}

#[sqlx::test(migrations = false)]
async fn a_last_month_without_an_account_has_no_comparison(pool: PgPool) {
    let api = api(&pool).await;
    api.past([None, None, None, None, None, Some(100_000)], true);

    let history = api.history(json!({ "card": known() })).await;

    assert_eq!(history["value"], "1000.00");
    assert_eq!(history["comparison"], Value::Null);
    assert_eq!(history["chart"]["notes"], json!(["money_dated_ahead"]));
    assert_eq!(points(&history)[4..], ["no_account", "1000.00"]);
}

#[sqlx::test(migrations = false)]
async fn a_last_month_too_large_touches_neither_today_nor_the_other_months(pool: PgPool) {
    let api = api(&pool).await;
    let mut balances = PAST;
    balances[4] = Some(10_i128.pow(30));
    api.past(balances, false);

    let square = card(op("mul", &[balance(), balance()]));
    let history = api.history(json!({ "card": square })).await;

    assert_eq!(history["state"], "ok");
    assert_eq!(history["comparison"], Value::Null);
    let points = points(&history);
    assert_eq!(points[4], "too_large");
    assert_eq!(points[5], history["value"]);
}

#[sqlx::test(migrations = false)]
async fn each_account_of_a_card_is_read_once(pool: PgPool) {
    let api = api(&pool).await;
    let other = Uuid::now_v7();
    api.past(PAST, true);
    api.world.sources.change(|figures| {
        figures.accounts.insert(other, 5_000);
    });
    let of = |id: Uuid| metric("finance.account_balance", json!({ "account_id": id }));
    let (one, other) = (of(api.world.account), of(other));

    let sum = card(op("add", &[one.clone(), other.clone(), one, other]));
    let history = api.history(json!({ "card": sum })).await;

    assert_eq!(history["value"], "2100.00");
    assert_eq!(points(&history)[5], "4000.00");
    assert_eq!(history["chart"]["notes"], json!(["money_dated_ahead"]));
    let calls = api.world.sources.calls();
    assert_eq!(calls.len(), 4, "{calls:?}");

    let removed = card(of(Uuid::now_v7()));
    let history = api.history(json!({ "card": removed })).await;
    assert_eq!(history["state"], "unavailable");
    assert_eq!(history["reason"]["code"], "not_found");
    assert_eq!(history["chart"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_past_months_need_the_permission_of_the_entries_and_today_does_not(pool: PgPool) {
    let api = api(&pool).await;
    api.past(PAST, false);
    let card = known();
    api.store(std::slice::from_ref(&card)).await;
    let kind = CompanyKind::GrainMerchant;

    for body in [json!({ "card": card }), json!({ "card_id": card["id"] })] {
        for permissions in [&["account:read"][..], &["transaction:read"]] {
            let member = api.world.member(permissions);
            let uri = "/dashboard/charts/preview";
            let body = Some(body.clone());
            let (status, answer) = api.send(member, kind, Method::POST, uri, body).await;
            assert_eq!(status, StatusCode::OK, "{answer}");
            assert_eq!(answer["data"]["state"], "no_permission");
            for hidden in ["value", "unit", "chart", "comparison"] {
                assert_eq!(answer["data"][hidden], Value::Null, "{hidden}");
            }
        }
    }
    assert!(api.world.sources.calls().is_empty());

    let reads = async |permissions: &[&str]| {
        let member = api.world.member(permissions);
        let uri = "/dashboard/catalog";
        let (_, body) = api.send(member, kind, Method::GET, uri, None).await;
        let metrics = body["data"]["metrics"].as_array().unwrap().clone();
        let reads: Vec<Value> = metrics
            .iter()
            .map(|metric| metric["reads"].clone())
            .collect();
        json!(reads)
    };
    assert_eq!(reads(&["account:read"]).await, json!([["now"], ["now"]]));
    assert_eq!(
        reads(&["account:read", "transaction:read", "board_price:read"]).await,
        json!([["now", "month_end"], ["now"], ["now", "month_end"]])
    );
    assert_eq!(
        reads(&["account:read", "stock_balance:read"]).await,
        json!([["now"], ["now"], ["now", "month_end"], ["now"]])
    );
    let member = api.world.member(&["account:read"]);
    let uri = "/dashboard/values";
    let (_, values) = api.send(member, kind, Method::GET, uri, None).await;
    assert_eq!(values["data"]["cards"][0]["value"], "1000.00");
}

#[sqlx::test(migrations = false)]
async fn a_value_without_the_payroll_amounts_says_so(pool: PgPool) {
    let api = api(&pool).await;
    let ids = ["finance.interest_paid", "finance.interest_received"];
    let cards = ids.map(|id| card(metric(id, json!({}))));
    api.store(&cards).await;
    let hidden = json!([{ "code": "payroll_hidden", "units": [] }]);

    let without = &["finance_report:read"][..];
    let with = &["finance_report:read", "payroll_summary:read"][..];
    for (permissions, expected) in [(without, hidden), (with, json!([]))] {
        let member = api.world.member(permissions);
        let kind = CompanyKind::Farm;
        let uri = "/dashboard/values";
        let (_, values) = api.send(member, kind, Method::GET, uri, None).await;
        let cards = &values["data"]["cards"];
        assert_eq!(cards[0]["state"], "ok", "{values}");
        assert_eq!(cards[0]["warnings"], expected);
        assert_eq!(cards[1]["warnings"], json!([]));
    }
}

#[sqlx::test(migrations = false)]
async fn a_value_without_the_contracts_by_value_says_so(pool: PgPool) {
    let api = api(&pool).await;
    api.world.sources.change(|figures| {
        let open = figures
            .contracts
            .entry((api.world.soy_harvest, api.world.soy))
            .or_default();
        open.to_deliver_by_value = true;
    });
    let params = json!({ "product_id": api.world.soy, "harvest": api.world.soy_harvest });
    let ids = [
        "finance.contracts_to_deliver",
        "finance.contracts_to_receive",
    ];
    api.store(&ids.map(|id| card(metric(id, params.clone()))))
        .await;

    let values = api.values().await;

    assert_eq!(values[0]["state"], "ok");
    assert_eq!(values[0]["value"], "150.00");
    assert_eq!(
        values[0]["warnings"],
        json!([{ "code": "contracts_by_value_left_out", "units": [] }])
    );
    assert_eq!(values[1]["warnings"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn past_months_that_cannot_be_read_leave_the_number_of_today(pool: PgPool) {
    let api = api(&pool).await;
    let card = known();
    api.put(0, std::slice::from_ref(&card)).await;
    api.world.sources.change(|figures| {
        figures.failing.insert("account_months");
    });

    let history = api.history(json!({ "card_id": card["id"] })).await;

    assert_eq!(history["state"], "failed");
    assert_eq!(history["chart"], Value::Null);
    assert_eq!(history["comparison"], Value::Null);
    let values = api.values().await;
    assert_eq!(values[0]["state"], "ok");
    assert_eq!(values[0]["value"], "1000.00");
}

#[sqlx::test(migrations = false)]
async fn only_a_card_of_figures_with_dates_has_past_months(pool: PgPool) {
    let api = api(&pool).await;
    api.past(PAST, false);
    let message =
        "Só cards com o saldo das contas, o estoque próprio ou a lousa mostram os meses passados.";
    let other = titled("Vencidos", metric("finance.payable_overdue", json!({})));
    let mixed = card(op("add", &[balance(), used(&other)]));
    let removed = card(half(&known()));
    let chart = ready("expected_cash", json!({}));
    let of_chart = card(half(&chart));
    let cards = [
        other.clone(),
        mixed.clone(),
        removed.clone(),
        of_chart.clone(),
        chart,
    ];
    api.store(&cards).await;

    let of_partners = json!({ "product_id": api.world.diesel, "owner": "third_parties" });
    let of_partners = card(metric("inventory.stock", of_partners));
    let receivable = card(metric("finance.receivable_open", json!({})));
    for refusal in [other, mixed, card(numbers(2)), of_partners, receivable] {
        let answer = api.chart(json!({ "card": refusal })).await;
        refused(&answer, "card/formula", message);
    }
    for id in [&cards[0]["id"], &cards[1]["id"]] {
        refused(
            &api.chart(json!({ "card_id": id })).await,
            "card_id",
            message,
        );
    }
    for (body, code) in [
        (json!({ "card_id": removed["id"] }), "card_removed"),
        (json!({ "card": removed }), "card_removed"),
        (json!({ "card_id": of_chart["id"] }), "card_not_usable"),
    ] {
        let history = api.history(body).await;
        assert_eq!(history["state"], "unavailable");
        assert_eq!(history["reason"]["code"], code);
    }
    refused(
        &api.chart(json!({ "card": of_chart })).await,
        "card/formula",
        "Contas da Maria mostra mais de um valor. Escolha um card com um valor só.",
    );
    let percent = formatted("percent", balance());
    let (status, body) = api.chart(json!({ "card": percent })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "card/format");
    refused(
        &api.chart(json!({ "card_id": cards[0]["id"], "uses": [known()] }))
            .await,
        "uses",
        "Esta fórmula usa cards demais. Use no máximo 23.",
    );
}

fn own_stock(product: Uuid, extra: Value) -> Value {
    let mut params = json!({ "product_id": product, "owner": "company" });
    params
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    metric("inventory.stock", params)
}

#[sqlx::test(migrations = false)]
async fn the_companys_own_stock_answers_its_past_months_in_the_unit_of_the_card(pool: PgPool) {
    let api = api(&pool).await;
    let sack = crate::application::evaluation::evaluator::GRAMS_PER_SACK;
    let (soy, diesel) = (api.world.soy, api.world.diesel);
    for (product, extra, months, harvest, unit, expected) in [
        (
            soy,
            json!({ "season": "first" }),
            [0, 0, 40 * sack, 90 * sack, 80 * sack, 100 * sack],
            Some(api.world.soy_harvest),
            "sc",
            ["0.00", "0.00", "40.00", "90.00", "80.00", "100.00"],
        ),
        (
            soy,
            json!({ "harvest": api.world.old_soy_harvest, "unit": "t" }),
            [0, 0, 0, 0, 10 * sack, 7 * sack],
            Some(api.world.old_soy_harvest),
            "t",
            ["0.00", "0.00", "0.00", "0.00", "0.60", "0.42"],
        ),
        (
            diesel,
            json!({}),
            [0, 0, 0, 0, 2_000, 1_500],
            None,
            "product_unit",
            ["0.00", "0.00", "0.00", "0.00", "2.00", "1.50"],
        ),
    ] {
        api.world
            .sources
            .change(|figures| figures.stock_months = months.to_vec());
        let stock = card(own_stock(product, extra));
        let history = api.history(json!({ "card": stock })).await;

        assert_eq!(history["unit"], unit, "{history}");
        assert_eq!(points(&history), expected);
        assert_eq!(history["value"], expected[5]);
        assert_eq!(history["comparison"]["value"], expected[4]);
        assert_eq!(history["chart"]["empty"], false);
        assert_eq!(history["chart"]["notes"], json!([]));
        let asked = api
            .world
            .sources
            .read(|figures| figures.grain_asked.last().copied());
        assert_eq!(asked, Some((product, harvest)));
    }
}

#[sqlx::test(migrations = false)]
async fn the_months_of_one_stock_and_one_lousa_are_read_once(pool: PgPool) {
    let api = api(&pool).await;
    let soy = api.world.soy;
    api.world.sources.change(|figures| {
        figures.stock_months = vec![60_000; 6];
        figures.board_prices.insert(soy, 11_800);
        figures.board_months = vec![Some(11_800); 6];
    });
    let stock = |unit: &str| own_stock(soy, json!({ "season": "first", "unit": unit }));
    let lousa = metric("finance.board_price", json!({ "product_id": soy }));
    let formula = op("add", &[stock("sc"), stock("kg"), lousa.clone(), lousa]);

    let history = api.history(json!({ "card": card(formula) })).await;

    assert_eq!(history["state"], "ok", "{history}");
    let calls = api.world.sources.calls();
    for source in ["own_stock_by_month", "board_prices_by_month"] {
        let count = calls.iter().filter(|call| **call == source).count();
        assert_eq!(count, 1, "{calls:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_stock_with_a_value_for_each_harvest_has_no_past_months(pool: PgPool) {
    let api = api(&pool).await;
    let lines = card(own_stock(api.world.soy, json!({})));
    api.store(std::slice::from_ref(&lines)).await;

    let message = "Escolha uma safra para ver os meses passados.";
    refused(
        &api.chart(json!({ "card": lines })).await,
        "card/formula",
        message,
    );
    refused(
        &api.chart(json!({ "card_id": lines["id"] })).await,
        "card_id",
        message,
    );
    assert!(!api.world.sources.calls().contains(&"own_stock_by_month"));
}

#[sqlx::test(migrations = false)]
async fn a_month_without_a_lousa_says_so_and_has_no_comparison(pool: PgPool) {
    let api = api(&pool).await;
    let soy = api.world.soy;
    api.world.sources.change(|figures| {
        figures.board_prices.insert(soy, 11_800);
        figures.board_months = vec![None, None, None, None, None, Some(11_800)];
        figures.stock_months = vec![0; 6];
    });
    let price = metric("finance.board_price", json!({ "product_id": soy }));

    let alone = api.history(json!({ "card": card(price.clone()) })).await;
    assert_eq!(alone["unit"], "brl_per_sc");
    assert_eq!(points(&alone)[4..], ["no_board_price", "118.00"]);
    assert_eq!(alone["value"], "118.00");
    assert_eq!(alone["comparison"], Value::Null);

    let stock = own_stock(soy, json!({ "season": "first" }));
    let worth = card(op("mul", &[stock, price]));
    let worth = api.history(json!({ "card": worth })).await;
    assert_eq!(worth["unit"], "brl", "{worth}");
    assert_eq!(points(&worth)[4..], ["no_board_price", "0.00"]);
}

#[sqlx::test(migrations = false)]
async fn the_past_months_need_the_permission_of_each_figure(pool: PgPool) {
    let api = api(&pool).await;
    api.past(PAST, false);
    api.world
        .sources
        .change(|figures| figures.stock_months = vec![1_500; 6]);
    let stock = own_stock(api.world.diesel, json!({}));
    let both = op("div", &[balance(), stock.clone()]);
    let soy = api.world.soy;
    api.world.sources.change(|figures| {
        figures.board_prices.insert(soy, 11_800);
        figures.board_months = vec![Some(11_800); 6];
    });
    let lousa = metric("finance.board_price", json!({ "product_id": soy }));
    let with_lousa = op("add", &[stock.clone(), lousa.clone()]);
    let stock_and_lousa = &["stock_balance:read", "board_price:read"][..];
    let stock_only = &["stock_balance:read"][..];
    let without_entries = &["stock_balance:read", "account:read"][..];
    let all = &["stock_balance:read", "account:read", "transaction:read"][..];

    for (formula, permissions, state) in [
        (stock.clone(), stock_only, "ok"),
        (lousa.clone(), &["board_price:read"][..], "ok"),
        (lousa, stock_only, "no_permission"),
        (with_lousa.clone(), stock_only, "no_permission"),
        (with_lousa, stock_and_lousa, "ok"),
        (stock, &["movement:read"][..], "no_permission"),
        (both.clone(), stock_only, "no_permission"),
        (both.clone(), without_entries, "no_permission"),
        (both, all, "ok"),
    ] {
        let member = api.world.member(permissions);
        let kind = CompanyKind::GrainMerchant;
        let uri = "/dashboard/charts/preview";
        let body = Some(json!({ "card": card(formula) }));
        let (status, answer) = api.send(member, kind, Method::POST, uri, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["data"]["state"], state, "{permissions:?} {answer}");
        assert_eq!(answer["data"]["chart"].is_null(), state != "ok");
    }
}

#[sqlx::test(migrations = false)]
async fn a_chart_the_kind_does_not_have_opens_no_source(pool: PgPool) {
    let api = api(&pool).await;
    let options = json!({ "product_id": api.world.soy, "months": 6 });
    let body = json!({ "card": ready("board_price_by_month", options) });
    let uri = "/dashboard/charts/preview";
    let send = |kind| {
        api.send(
            api.world.owner(),
            kind,
            Method::POST,
            uri,
            Some(body.clone()),
        )
    };

    let (status, farm) = send(CompanyKind::Farm).await;
    assert_eq!(status, StatusCode::OK, "{farm}");
    assert_eq!(farm["data"]["state"], "unavailable");
    assert_eq!(farm["data"]["reason"], json!({ "code": "not_served" }));
    assert_eq!(farm["data"]["chart"], Value::Null);
    assert_eq!(api.world.sources.read(|figures| figures.opened), 0);

    let (_, merchant) = send(CompanyKind::GrainMerchant).await;
    assert_eq!(merchant["data"]["unit"], "brl_per_sc");
    assert_eq!(
        merchant["data"]["chart"]["chosen"],
        json!({ "product": { "text": "Soja" }, "harvest": null })
    );
    assert_eq!(
        merchant["data"]["chart"]["series"][0]["points"][0],
        json!({ "value": null, "reason": "no_board_price" })
    );
}
