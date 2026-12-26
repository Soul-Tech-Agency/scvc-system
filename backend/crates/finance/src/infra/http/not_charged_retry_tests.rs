use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use uuid::Uuid;

use super::title_retry_tests::{Http, owner_posts, read, user};
use crate::enterprise::value_objects::calendar::today;

const REASON: &str = "Combinado com o dono: este serviço não será cobrado.";

struct World {
    http: Http,
    owner: Actor,
    title: Value,
    uri: String,
}

impl World {
    async fn new(pool: &PgPool) -> Self {
        let http = Http::new(pool).await;
        let owner = http.kit.owner();
        let title = owner_posts(&http, &owner, "/titles", http.body()).await;
        let uri = format!("/titles/{}/not-charged", title["id"].as_str().unwrap());
        Self {
            http,
            owner,
            title,
            uri,
        }
    }

    async fn previewed(&self, amount: i64, version: i64) -> Value {
        self.previewed_by(&self.owner, amount, version).await
    }

    async fn previewed_by(&self, owner: &Actor, amount: i64, version: i64) -> Value {
        let mut body = json!({
            "amount": amount,
            "settled_on": today().to_string(),
            "reason": REASON,
            "version": version,
        });
        let uri = format!("{}/preview", self.uri);
        let preview = owner_posts(&self.http, owner, &uri, body.clone()).await;
        body["preview_token"] = preview["preview_token"].clone();
        body
    }

    async fn post(&self, actor: &Actor, key: Option<Uuid>, body: &Value) -> (StatusCode, Value) {
        read(
            self.http
                .send(Method::POST, &self.uri, actor, key, body.clone())
                .await,
        )
        .await
    }

    fn open(&self) -> i64 {
        self.title["open_amount"].as_i64().unwrap()
    }

    fn version(&self) -> i64 {
        self.title["version"].as_i64().unwrap()
    }

    async fn offsets(&self) -> i64 {
        self.http
            .count("SELECT count(*) FROM finance.offsets")
            .await
    }

    async fn settled(&self) -> i64 {
        self.http
            .count("SELECT coalesce(sum(amount), 0)::bigint FROM finance.settlements WHERE deleted_at IS NULL")
            .await
    }
}

#[sqlx::test(migrations = false)]
async fn a_register_sent_again_answers_the_title_and_saves_nothing(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;

    let (status, first) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let events = world.http.events().await;
    let (status, again) = world.post(&world.owner, Some(key), &body).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again, first);
    assert_eq!(world.offsets().await, 1);
    assert_eq!(world.settled().await, 1_000);
    assert_eq!(world.http.events().await, events);
}

#[sqlx::test(migrations = false)]
async fn a_whole_title_sent_again_answers_it_with_nothing_open(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(world.open(), world.version()).await;

    let (status, first) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = world.post(&world.owner, Some(key), &body).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["open_amount"], 0);
    assert_eq!(world.offsets().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_new_preview_with_the_same_key_is_refused(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;
    let (status, first) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");

    let version = first["data"]["version"].as_i64().unwrap();
    let other = world.previewed(1_000, version).await;
    let (status, refused) = world.post(&world.owner, Some(key), &other).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "idempotency_key_reused");
    assert_eq!(world.offsets().await, 1);

    let (status, second) = world.post(&world.owner, Some(Uuid::now_v7()), &other).await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    assert_eq!(world.offsets().await, 2);
}

#[sqlx::test(migrations = false)]
async fn two_at_once_save_one(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;

    let (first, second) = tokio::join!(
        world.post(&world.owner, Some(key), &body),
        world.post(&world.owner, Some(key), &body),
    );

    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(world.offsets().await, 1);
    assert_eq!(world.settled().await, 1_000);
}

#[sqlx::test(migrations = false)]
async fn one_reversed_since_answers_that_it_was_removed(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;
    let (_, first) = world.post(&world.owner, Some(key), &body).await;
    let offset = first["data"]["not_charged"][0]["offset_id"]
        .as_str()
        .unwrap();
    owner_posts(
        &world.http,
        &world.owner,
        &format!("/offsets/{offset}/reverse"),
        json!({ "reason": "Lançado na conta errada.", "version": first["data"]["version"] }),
    )
    .await;

    let (status, again) = world.post(&world.owner, Some(key), &body).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{again}");
    assert_eq!(again["error"]["code"], "idempotency_record_removed");
    assert_eq!(world.offsets().await, 1);
    assert_eq!(world.settled().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_key_answers_only_its_owner_on_screen(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;
    let (status, _) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED);

    let assistant = world
        .owner
        .clone()
        .with_assistant_connection(Uuid::now_v7());
    let member = user(
        world.owner.user_id().unwrap(),
        world.http.kit.company_id,
        &["title:read", "settlement:create"],
    );
    for actor in [assistant, member] {
        let (status, refused) = world.post(&actor, Some(key), &body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    }
    assert_eq!(world.offsets().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_refused_register_leaves_the_key_free(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;
    let keys = world.http.keys().await;
    let mut stale = body.clone();
    stale["amount"] = json!(2_000);

    let (status, refused) = world.post(&world.owner, Some(key), &stale).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(world.http.keys().await, keys);

    let (status, saved) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");
}

#[sqlx::test(migrations = false)]
async fn without_the_header_a_second_send_is_refused_as_before(pool: PgPool) {
    let world = World::new(&pool).await;
    let body = world.previewed(1_000, world.version()).await;

    let (status, _) = world.post(&world.owner, None, &body).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, refused) = world.post(&world.owner, None, &body).await;

    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["error"]["code"], "conflict");
    assert_eq!(world.offsets().await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_of_another_owner_or_company_is_a_request_of_its_own(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;
    let (status, first) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");

    let elsewhere = Actor::user(
        None,
        world.owner.user_id().unwrap(),
        Uuid::now_v7(),
        true,
        BTreeSet::new(),
    );
    let (status, missing) = world.post(&elsewhere, Some(key), &body).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");

    let partner = world.http.kit.owner();
    let (status, stale) = world.post(&partner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");
    assert_eq!(world.offsets().await, 1);

    let version = first["data"]["version"].as_i64().unwrap();
    let own = world.previewed_by(&partner, 2_000, version).await;
    let (status, second) = world.post(&partner, Some(key), &own).await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    assert_eq!(world.offsets().await, 2);
    assert_eq!(world.settled().await, 3_000);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_on_another_title_is_refused(pool: PgPool) {
    let mut world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;
    let (status, first) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");

    world.title = owner_posts(&world.http, &world.owner, "/titles", world.http.body()).await;
    world.uri = format!(
        "/titles/{}/not-charged",
        world.title["id"].as_str().unwrap()
    );
    let other = world.previewed(1_000, world.version()).await;
    for sent in [&body, &other] {
        let (status, refused) = world.post(&world.owner, Some(key), sent).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "idempotency_key_reused");
    }

    assert_eq!(world.offsets().await, 1);
    assert_eq!(world.settled().await, 1_000);
}

#[sqlx::test(migrations = false)]
async fn one_sent_again_after_a_later_payment_answers_the_title_as_it_is_now(pool: PgPool) {
    let world = World::new(&pool).await;
    let key = Uuid::now_v7();
    let body = world.previewed(1_000, world.version()).await;
    let (status, first) = world.post(&world.owner, Some(key), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let account = owner_posts(
        &world.http,
        &world.owner,
        "/accounts",
        json!({ "name": "Caixa", "kind": "cash", "opening_balance": 1_000_000, "opening_on": "2026-01-01" }),
    )
    .await;
    owner_posts(
        &world.http,
        &world.owner,
        "/settlements",
        json!({
            "title_id": world.title["id"],
            "version": first["data"]["version"],
            "installment_number": 1,
            "account_id": account["id"],
            "amount": 5_000,
            "settled_on": today().to_string(),
        }),
    )
    .await;

    let (status, again) = world.post(&world.owner, Some(key), &body).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["open_amount"], world.open() - 6_000);
    assert_eq!(world.offsets().await, 1);
    assert_eq!(world.settled().await, 6_000);
}
