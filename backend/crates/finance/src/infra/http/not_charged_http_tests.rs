use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::Duration;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::period_lock::hold_periods;
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{NotChargedPreviewKey, not_charged_router};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::{first_of_month, format_month, today};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::infra::database::repositories;
use crate::infra::database::testing::migrate;

mod partial_reversal;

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
        Self::of_kind(pool, amounts, TitleKind::Receivable).await
    }

    async fn of_kind(pool: &PgPool, amounts: &[i64], kind: TitleKind) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = repositories(pool);
        let (partner_id, category) = match kind {
            TitleKind::Payable => (kit.supplier, kit.expense()),
            TitleKind::Receivable => (kit.buyer, kit.income()),
        };
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind,
            partner_id: Some(partner_id),
            description: "Manutenção L200",
            category_id: category.id(),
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
            kit.ports.purchase_requests.clone(),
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
            kit.ports.purchase_requests.clone(),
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
        self.send(Method::POST, actor, uri, body).await
    }

    async fn send(
        &self,
        method: Method,
        actor: Actor,
        uri: &str,
        body: impl Into<Body>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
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
    let http = Http::new(&pool, &[100_000, 24_000]).await;
    let owner = http.kit.owner();

    let (status, preview) = http
        .call(
            owner.clone(),
            &http.preview_uri(),
            http.body(120_000).to_string(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["data"]["open_after"], 4_000);
    assert_eq!(
        preview["data"]["title"]["partner_id"],
        http.kit.buyer.to_string()
    );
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
    let member = http.kit.member(&[
        "title:read",
        "title:update",
        "settlement:create",
        "settlement:delete",
        "contract:read",
    ]);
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
async fn reversing_the_commission_of_a_bill_without_one_is_a_422_on_its_field(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let mut body = http.body(9_000);
    body["reverse_commission"] = json!(true);

    let (status, response) = http
        .call(http.kit.owner(), &http.preview_uri(), body.to_string())
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
    assert_eq!(response["error"]["field"], "reverse_commission");
    let (_, preview) = http
        .call(
            http.kit.owner(),
            &http.preview_uri(),
            http.body(9_000).to_string(),
        )
        .await;
    assert_eq!(preview["data"]["commission"]["present"], false);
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

impl Http {
    async fn get(&self, actor: Actor, uri: &str) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .body(Body::empty())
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

    async fn not_charge(&self, owner: &Actor, amount: i64) {
        let (_, preview) = self
            .call(
                owner.clone(),
                &self.preview_uri(),
                self.body(amount).to_string(),
            )
            .await;
        let mut register = self.body(amount);
        register["preview_token"] = preview["data"]["preview_token"].clone();
        let (status, body) = self
            .call(owner.clone(), &self.register_uri(), register.to_string())
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    fn title_uri(&self) -> String {
        format!("/titles/{}", self.title.id())
    }
}

#[sqlx::test(migrations = false)]
async fn the_title_answers_its_not_charged_lines_amounts_and_flags(pool: PgPool) {
    let http = Http::new(&pool, &[100_000, 24_000]).await;
    let owner = http.kit.owner();
    http.kit
        .members
        .set(http.kit.company_id, owner.user_id().unwrap(), "Dono");
    http.not_charge(&owner, 120_000).await;

    let (status, body) = http.get(owner.clone(), &http.title_uri()).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let data = &body["data"];
    assert_eq!(data["not_charged_amount"], 120_000);
    assert_eq!(data["settled_amount"], 0);
    assert_eq!(data["open_amount"], 4_000);
    assert_eq!(data["status"], "partial");
    assert_eq!(data["installments"][0]["not_charged"], 100_000);
    assert_eq!(data["installments"][0]["settled_money"], 0);
    assert_eq!(data["installments"][1]["not_charged"], 20_000);
    assert_eq!(data["settlements"][0]["not_charged"], true);
    assert_eq!(data["settlements"][0]["offset_purpose"], "not_charged");
    let line = &data["not_charged"][0];
    assert_eq!(line["purpose"], "not_charged");
    assert_eq!(line["amount"], 120_000);
    assert_eq!(line["reason"], REASON);
    assert_eq!(line["created_by_name"], "Dono");
    assert_eq!(line["reversed"], Value::Null);
    assert_eq!(line["intercompany_settlement_id"], Value::Null);
    assert_eq!(data["can_not_charge"], true);

    let (_, read_only) = http
        .get(http.kit.member(&["title:read"]), &http.title_uri())
        .await;
    assert_eq!(read_only["data"]["can_not_charge"], false);
    assert_eq!(read_only["data"]["not_charged"][0]["reason"], REASON);
}

#[sqlx::test(migrations = false)]
async fn a_reversed_not_charged_stays_in_the_history_with_who_when_and_why(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    http.kit
        .members
        .set(http.kit.company_id, owner.user_id().unwrap(), "Dono");
    http.not_charge(&owner, 9_000).await;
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

    let (_, body) = http.get(owner, &http.title_uri()).await;

    let data = &body["data"];
    assert_eq!(data["not_charged_amount"], 0);
    assert_eq!(data["status"], "open");
    let reversed = &data["not_charged"][0]["reversed"];
    assert_eq!(reversed["by_name"], "Dono");
    assert_eq!(reversed["reason"], "Lançado na conta errada.");
    assert!(reversed["at"].is_string());
    assert_eq!(data["not_charged"][0]["amount"], 9_000);
}

#[sqlx::test(migrations = false)]
async fn a_title_closed_only_by_not_charged_has_its_own_status_and_filter(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    http.not_charge(&owner, 9_000).await;
    let ids = |body: &Value| -> Vec<String> {
        body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_string())
            .collect()
    };
    let id = http.title.id().to_string();

    let (_, detail) = http.get(owner.clone(), &http.title_uri()).await;
    assert_eq!(detail["data"]["status"], "not_charged");
    let (_, settled) = http.get(owner.clone(), "/titles?status=settled").await;
    assert!(!ids(&settled).contains(&id));
    let (_, not_charged) = http.get(owner.clone(), "/titles?status=not_charged").await;
    assert_eq!(ids(&not_charged), std::slice::from_ref(&id));
    assert_eq!(not_charged["data"][0]["not_charged_amount"], 9_000);
    assert_eq!(not_charged["data"][0]["settled_amount"], 0);
    assert!(not_charged["data"][0]["version"].is_number());
    let (_, filtered) = http.get(owner.clone(), "/titles?not_charged=true").await;
    assert_eq!(ids(&filtered), [id]);
    let (_, open) = http.get(owner, "/titles?status=open").await;
    assert_eq!(open["meta"]["totals"]["open_amount"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_title_closed_by_money_and_not_charged_is_settled_and_still_found_by_the_filter(
    pool: PgPool,
) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    http.not_charge(&owner, 4_000).await;
    let account = http.kit.account("Caixa", 0);
    let mut changes = audited();
    changes.accounts.push(Stored::New(account.clone()));
    assert!(
        crate::infra::database::repositories(&pool)
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    let (status, body) = http
        .call(
            owner.clone(),
            "/settlements",
            json!({
                "title_id": http.title.id(),
                "installment_number": 1,
                "account_id": account.id(),
                "amount": 5_000,
                "settled_on": today().to_string(),
            })
            .to_string(),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let (_, detail) = http.get(owner.clone(), &http.title_uri()).await;
    assert_eq!(detail["data"]["status"], "settled");
    assert_eq!(detail["data"]["settled_amount"], 5_000);
    assert_eq!(detail["data"]["not_charged_amount"], 4_000);
    let (_, filtered) = http.get(owner.clone(), "/titles?not_charged=true").await;
    assert_eq!(filtered["data"].as_array().unwrap().len(), 1);
    let (_, settled) = http.get(owner, "/titles?status=settled").await;
    assert_eq!(settled["data"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn another_company_never_sees_the_title_or_its_not_charged(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    http.not_charge(&owner, 9_000).await;
    let stranger = crate::application::usecases::fixtures::owner(Uuid::now_v7());

    let (status, _) = http.get(stranger.clone(), &http.title_uri()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for uri in ["/titles?not_charged=true", "/titles?status=not_charged"] {
        let (status, body) = http.get(stranger.clone(), uri).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body["data"].as_array().unwrap().is_empty(), "{uri}: {body}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_member_without_title_read_gets_403_on_the_detail(pool: PgPool) {
    let http = Http::new(&pool, &[9_000]).await;
    let owner = http.kit.owner();
    http.not_charge(&owner, 9_000).await;

    let (status, body) = http
        .get(http.kit.member(&["title:update"]), &http.title_uri())
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!body.to_string().contains(REASON));
}

const MOVED: &str = "Categoria alterada. O valor perdoado pelo credor continua registrado.";

impl Http {
    async fn forgive(&self, amount: i64) {
        let owner = self.kit.owner();
        let (_, preview) = self
            .call(
                owner.clone(),
                &self.preview_uri(),
                self.body(amount).to_string(),
            )
            .await;
        let mut register = self.body(amount);
        register["preview_token"] = preview["data"]["preview_token"].clone();
        let (status, body) = self
            .call(owner, &self.register_uri(), register.to_string())
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    async fn patch_title(&self, actor: Actor, category_id: Uuid) -> (StatusCode, Value) {
        self.send(
            Method::PATCH,
            actor,
            &format!("/titles/{}", self.title.id()),
            json!({ "category_id": category_id }).to_string(),
        )
        .await
    }

    async fn patch_category(&self, actor: Actor, id: Uuid, body: Value) -> (StatusCode, Value) {
        self.send(
            Method::PATCH,
            actor,
            &format!("/categories/{id}"),
            body.to_string(),
        )
        .await
    }

    async fn get_category(&self, actor: Actor, id: Uuid) -> (StatusCode, Value) {
        self.send(
            Method::GET,
            actor,
            &format!("/categories/{id}"),
            Body::empty(),
        )
        .await
    }

    async fn live_offsets(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM finance.offsets WHERE deleted_at IS NULL")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn moving_a_forgiven_payable_into_withheld_taxes_warns_over_http_and_never_refuses(
    pool: PgPool,
) {
    let http = Http::of_kind(&pool, &[100_000], TitleKind::Payable).await;
    http.forgive(60_000).await;
    let taxes = http.kit.category("Impostos retidos");
    let fuel = http.kit.category("Combustível");
    let editor = http.kit.member(&["title:read", "title:update"]);

    let (status, moved) = http.patch_title(editor.clone(), taxes.id()).await;
    let (out_status, out) = http.patch_title(editor, fuel.id()).await;

    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["data"]["category_id"], json!(taxes.id()));
    assert_eq!(
        moved["data"]["warnings"],
        json!([{
            "code": "forgiven_moved_to_withheld_tax",
            "amount": 60_000,
            "category_id": taxes.id(),
            "category_name": "Impostos retidos",
            "message": MOVED,
        }])
    );
    assert_eq!(out_status, StatusCode::OK, "{out}");
    assert_eq!(out["data"]["warnings"], json!([]));
    assert_eq!(http.live_offsets().await, 1);
}

#[sqlx::test(migrations = false)]
async fn moving_a_forgiven_payable_into_payroll_and_turning_its_category_payroll_warn_over_http(
    pool: PgPool,
) {
    let http = Http::of_kind(&pool, &[100_000], TitleKind::Payable).await;
    http.forgive(60_000).await;
    let energy = http.kit.expense();
    let fuel = http.kit.category("Combustível");
    let owner = http.kit.owner();
    let editor = http.kit.member(&["title:read", "title:update"]);

    let (_, empty) = http
        .patch_category(owner.clone(), fuel.id(), json!({ "is_payroll": true }))
        .await;
    let (status, into) = http.patch_title(editor.clone(), fuel.id()).await;
    let (_, off) = http
        .patch_category(owner.clone(), fuel.id(), json!({ "is_payroll": false }))
        .await;
    let (_, back) = http.patch_title(editor, energy.id()).await;
    let (made_status, made) = http
        .patch_category(owner.clone(), energy.id(), json!({ "is_payroll": true }))
        .await;
    let (_, again) = http
        .patch_category(owner.clone(), energy.id(), json!({ "is_payroll": true }))
        .await;

    assert_eq!(empty["data"]["warnings"], json!([]));
    assert_eq!(status, StatusCode::OK, "{into}");
    assert_eq!(
        into["data"]["warnings"],
        json!([{
            "code": "forgiven_moved_to_payroll",
            "amount": 60_000,
            "category_id": fuel.id(),
            "category_name": "Combustível",
            "message": MOVED,
        }])
    );
    assert_eq!(off["data"]["warnings"], json!([]));
    assert_eq!(back["data"]["warnings"], json!([]));
    assert_eq!(made_status, StatusCode::OK, "{made}");
    assert_eq!(made["data"]["is_payroll"], true);
    assert_eq!(
        made["data"]["warnings"],
        json!([{
            "code": "forgiven_category_made_payroll",
            "count": 1,
            "amount": 60_000,
            "message": "Esta categoria tem 1 conta com R$ 600,00 perdoados pelo credor, e contas de folha de pagamento não podem ser perdoadas. A mudança é permitida, e o valor perdoado continua registrado.",
        }])
    );
    assert_eq!(again["data"]["warnings"], json!([]));
    assert_eq!(http.live_offsets().await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_category_detail_shows_forgiven_payables_to_the_owner_only_over_http(pool: PgPool) {
    let http = Http::of_kind(&pool, &[100_000], TitleKind::Payable).await;
    let energy = http.kit.expense().id();
    let reader = http.kit.member(&["category:read", "title:read"]);
    let (_, before) = http.get_category(http.kit.owner(), energy).await;
    http.forgive(60_000).await;

    let (_, owner) = http.get_category(http.kit.owner(), energy).await;
    let (status, member) = http.get_category(reader, energy).await;
    let (_, other) = http
        .get_category(http.kit.owner(), http.kit.income().id())
        .await;

    assert_eq!(
        before["data"]["forgiven_payables"],
        json!({ "count": 0, "amount": 0 })
    );
    assert_eq!(
        owner["data"]["forgiven_payables"],
        json!({ "count": 1, "amount": 60_000 })
    );
    assert_eq!(status, StatusCode::OK);
    assert!(member["data"]["forgiven_payables"].is_null());
    assert_eq!(member["data"]["id"], json!(energy));
    assert_eq!(
        other["data"]["forgiven_payables"],
        json!({ "count": 0, "amount": 0 })
    );
}

#[sqlx::test(migrations = false)]
async fn only_an_owner_turns_a_category_payroll_and_another_company_sees_nothing(pool: PgPool) {
    let http = Http::of_kind(&pool, &[100_000], TitleKind::Payable).await;
    http.forgive(60_000).await;
    let energy = http.kit.expense().id();
    let editor = http
        .kit
        .member(&["category:read", "category:update", "title:update"]);
    let stranger = crate::application::usecases::fixtures::owner(Uuid::now_v7());

    let (toggle, toggle_body) = http
        .patch_category(editor.clone(), energy, json!({ "is_payroll": true }))
        .await;
    let (rename, renamed) = http
        .patch_category(editor, energy, json!({ "name": "Energia elétrica" }))
        .await;
    let (read, _) = http.get_category(stranger.clone(), energy).await;
    let (write, _) = http
        .patch_category(stranger.clone(), energy, json!({ "is_payroll": true }))
        .await;
    let (title, _) = http
        .patch_title(stranger, http.kit.category("Combustível").id())
        .await;

    assert_eq!(toggle, StatusCode::FORBIDDEN, "{toggle_body}");
    assert_eq!(rename, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["data"]["warnings"], json!([]));
    assert_eq!(read, StatusCode::NOT_FOUND);
    assert_eq!(write, StatusCode::NOT_FOUND);
    assert_eq!(title, StatusCode::NOT_FOUND);
}

const CLOSE: &str =
    "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
     VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')";

impl Http {
    async fn close(&self, conn: impl sqlx::PgExecutor<'_>, company_id: Uuid) {
        sqlx::query(CLOSE)
            .bind(company_id)
            .bind(first_of_month(today()))
            .execute(conn)
            .await
            .unwrap();
    }

    async fn reopen(&self) {
        sqlx::query(
            "UPDATE finance.month_closes
             SET reopened_at = now(), reopened_by = gen_random_uuid(), reopen_reason = 'Conferir de novo.',
                 reopen_cause = 'month_reopen'
             WHERE reopened_at IS NULL",
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn previewed(&self, owner: &Actor, amount: i64) -> Value {
        let (status, preview) = self
            .call(
                owner.clone(),
                &self.preview_uri(),
                self.body(amount).to_string(),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        let mut register = self.body(amount);
        register["preview_token"] = preview["data"]["preview_token"].clone();
        register
    }
}

fn assert_month_closed((status, body): (StatusCode, Value)) {
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "period_closed", "{body}");
    assert_eq!(
        body["error"]["message"],
        format!(
            "O mês {} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
            format_month(today())
        )
    );
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_not_charging_and_its_reversal_until_it_is_reopened(pool: PgPool) {
    let http = Http::new(&pool, &[100_000]).await;
    let owner = http.kit.owner();
    http.close(&pool, Uuid::now_v7()).await;
    let register = http.previewed(&owner, 40_000).await;
    http.close(&pool, http.kit.company_id).await;

    let preview = http.body(40_000).to_string();
    assert_month_closed(http.call(owner.clone(), &http.preview_uri(), preview).await);
    assert_month_closed(
        http.call(owner.clone(), &http.register_uri(), register.to_string())
            .await,
    );
    assert_eq!(http.rows().await, (0, 0, 0));

    http.reopen().await;
    let (status, body) = http
        .call(owner.clone(), &http.register_uri(), register.to_string())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    http.close(&pool, http.kit.company_id).await;
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    let uri = format!("/offsets/{offset_id}/reverse");
    let reverse =
        json!({"reason": "Lançado na conta errada.", "version": http.title.version() + 1})
            .to_string();
    assert_month_closed(http.call(owner.clone(), &uri, reverse.clone()).await);
    assert_eq!(http.live_offsets().await, 1);

    http.reopen().await;
    let (status, body) = http.call(owner, &uri, reverse).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(http.live_offsets().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_while_the_register_waits_refuses_it(pool: PgPool) {
    let http = Http::new(&pool, &[100_000]).await;
    let owner = http.kit.owner();
    let register = http.previewed(&owner, 40_000).await.to_string();
    let month = first_of_month(today());
    let mut closing = pool.begin().await.unwrap();
    hold_periods(&mut closing, &[(http.kit.company_id, month)])
        .await
        .unwrap();
    http.close(&mut *closing, http.kit.company_id).await;

    let uri = http.register_uri();
    let (answer, ()) = tokio::join!(http.call(owner, &uri, register), async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        closing.commit().await.unwrap();
    });

    assert_month_closed(answer);
    assert_eq!(http.rows().await, (0, 0, 0));
}
