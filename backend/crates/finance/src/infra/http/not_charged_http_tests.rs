use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::Duration;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{NotChargedPreviewKey, not_charged_router};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::infra::database::repositories;
use crate::infra::database::testing::migrate;

const REASON: &str = "Combinado com o dono: este serviço não será cobrado.";

struct Http {
    pool: PgPool,
    kit: Kit,
    router: axum::Router,
    title: Title,
}

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

impl Http {
    async fn new(pool: &PgPool, amounts: &[i64]) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = repositories(pool);
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.buyer),
            description: "Manutenção L200",
            category_id: kit.income().id(),
            origin: TitleOrigin::Manual,
            installments: amounts
                .iter()
                .enumerate()
                .map(|(index, amount)| InstallmentDraft {
                    due_on: today() + Duration::days(10 * (index as i64 + 1)),
                    amount: *amount,
                })
                .collect(),
        })
        .unwrap();
        let mut first = audited();
        first.categories = kit
            .store
            .state()
            .categories
            .clone()
            .into_iter()
            .map(Stored::New)
            .collect();
        assert!(repositories.unit_of_work.commit(first).await.unwrap());
        let mut second = audited();
        second.titles.push(Stored::New(title.clone()));
        assert!(repositories.unit_of_work.commit(second).await.unwrap());
        let router = not_charged_router(
            pool.clone(),
            kit.ports.partners.clone(),
            kit.ports.products.clone(),
            kit.ports.harvests.clone(),
            kit.ports.tickets.clone(),
            kit.ports.stock.clone(),
            kit.ports.members.clone(),
            kit.ports.plantings.clone(),
            kit.storage.clone(),
            NotChargedPreviewKey::new(&[3u8; 32]).unwrap(),
        )
        .merge(super::router(
            pool.clone(),
            kit.ports.partners.clone(),
            kit.ports.products.clone(),
            kit.ports.harvests.clone(),
            kit.ports.tickets.clone(),
            kit.ports.stock.clone(),
            kit.ports.members.clone(),
            kit.ports.plantings.clone(),
            kit.storage.clone(),
        ));
        Self {
            pool: pool.clone(),
            kit,
            router,
            title,
        }
    }

    async fn call(&self, actor: Actor, uri: &str, body: impl Into<Body>) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.into())
            .unwrap();
        let extensions = request.extensions_mut();
        extensions.insert(actor.caller().clone());
        extensions.insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn body(&self, amount: i64) -> Value {
        json!({
            "amount": amount,
            "settled_on": today().to_string(),
            "reason": REASON,
            "version": self.title.version(),
        })
    }

    fn preview_uri(&self) -> String {
        format!("/titles/{}/not-charged/preview", self.title.id())
    }

    fn register_uri(&self) -> String {
        format!("/titles/{}/not-charged", self.title.id())
    }

    async fn rows(&self) -> (i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.offsets),
                    (SELECT count(*) FROM finance.settlements),
                    (SELECT count(*) FROM finance.transactions)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn the_owner_previews_registers_and_reverses_over_http(pool: PgPool) {
    let http = Http::new(&pool, &[100_000, 40_500]).await;
    let owner = http.kit.owner();

    let (status, preview) = http
        .call(
            owner.clone(),
            &http.preview_uri(),
            http.body(120_000).to_string(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["data"]["open_after"], 20_500);
    assert_eq!(preview["data"]["purpose"], "not_charged");
    assert_eq!(preview["data"]["installments"][0]["closes"], 100_000);
    assert_eq!(preview["data"]["installments"][1]["closes"], 20_000);
    assert_eq!(http.rows().await, (0, 0, 0));

    let mut register = http.body(120_000);
    register["preview_token"] = preview["data"]["preview_token"].clone();
    let (status, registered) = http
        .call(owner.clone(), &http.register_uri(), register.to_string())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{registered}");
    assert_eq!(http.rows().await, (1, 2, 0));

    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    let reverse_uri = format!("/offsets/{offset_id}/reverse");
    let reverse =
        json!({"reason": "Lançado na conta errada.", "version": http.title.version() + 1});
    let (status, reversed) = http
        .call(owner.clone(), &reverse_uri, reverse.to_string())
        .await;
    assert_eq!(status, StatusCode::OK, "{reversed}");
    assert_eq!(http.rows().await, (1, 2, 0));

    let again = json!({"reason": "Lançado na conta errada.", "version": http.title.version() + 2});
    let (status, body) = http.call(owner, &reverse_uri, again.to_string()).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_non_owner_gets_403_on_every_route_even_with_an_unreadable_body(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let member = http
        .kit
        .member(&["title:read", "title:update", "settlement:create"]);
    let reverse_uri = format!("/offsets/{}/reverse", Uuid::now_v7());

    for (uri, body) in [
        (http.preview_uri(), "not json".to_string()),
        (http.register_uri(), "{}".to_string()),
        (reverse_uri, r#"{"unknown":1}"#.to_string()),
        (http.preview_uri(), http.body(9_000).to_string()),
    ] {
        let (status, body) = http.call(member.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["code"], "forbidden");
    }
    assert_eq!(http.rows().await, (0, 0, 0));
}

#[sqlx::test(migrations = false)]
async fn a_body_with_a_channel_a_list_or_an_unknown_field_is_a_400_and_writes_nothing(
    pool: PgPool,
) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();

    for extra in [
        json!({"channel": "session"}),
        json!({"assistant_connection_id": Uuid::now_v7()}),
        json!({"title_ids": [Uuid::now_v7()]}),
        json!({"reverse_commission": true}),
    ] {
        let mut body = http.body(9_000);
        body["preview_token"] = json!("x");
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let (status, response) = http
            .call(owner.clone(), &http.register_uri(), body.to_string())
            .await;
        assert!(status.is_client_error(), "{status} {response}");
        assert_ne!(status, StatusCode::CREATED);
    }
    let (status, _) = http
        .call(owner, &http.register_uri(), http.body(9_000).to_string())
        .await;
    assert!(status.is_client_error());
    assert_eq!(http.rows().await, (0, 0, 0));
}

#[sqlx::test(migrations = false)]
async fn the_assistant_gets_a_preview_without_a_token_and_cannot_register(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    let (_, preview) = http
        .call(
            owner.clone(),
            &http.preview_uri(),
            http.body(9_000).to_string(),
        )
        .await;
    let token = preview["data"]["preview_token"].clone();
    let assistant = owner.clone().with_assistant_connection(Uuid::now_v7());

    let (status, previewed) = http
        .call(
            assistant.clone(),
            &http.preview_uri(),
            http.body(9_000).to_string(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(previewed["data"]["preview_token"].is_null());

    let mut register = http.body(9_000);
    register["preview_token"] = token;
    let (status, _) = http
        .call(assistant, &http.register_uri(), register.to_string())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(http.rows().await, (0, 0, 0));
}

#[sqlx::test(migrations = false)]
async fn a_changed_amount_after_the_preview_is_409_preview_stale(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    let (_, preview) = http
        .call(
            owner.clone(),
            &http.preview_uri(),
            http.body(9_000).to_string(),
        )
        .await;

    let mut register = http.body(8_000);
    register["preview_token"] = preview["data"]["preview_token"].clone();
    let (status, body) = http
        .call(owner, &http.register_uri(), register.to_string())
        .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "preview_stale");
    assert_eq!(http.rows().await, (0, 0, 0));
}

#[sqlx::test(migrations = false)]
async fn purging_a_title_with_a_reversed_not_charged_is_422_title_has_offset_history(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    let (_, preview) = http
        .call(
            owner.clone(),
            &http.preview_uri(),
            http.body(9_000).to_string(),
        )
        .await;
    let mut register = http.body(9_000);
    register["preview_token"] = preview["data"]["preview_token"].clone();
    let (status, _) = http
        .call(owner.clone(), &http.register_uri(), register.to_string())
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    let reverse =
        json!({"reason": "Lançado na conta errada.", "version": http.title.version() + 1});
    let (status, _) = http
        .call(
            owner.clone(),
            &format!("/offsets/{offset_id}/reverse"),
            reverse.to_string(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = http
        .call(owner, &format!("/titles/{}/purge", http.title.id()), "")
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "title_has_offset_history");
    assert_eq!(http.rows().await, (1, 1, 0));
}
