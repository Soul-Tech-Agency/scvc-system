use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, RequestKey, claim};
use shared_kernel::{Actor, Caller};
use sqlx::{PgPool, Postgres, Transaction};
use tower::ServiceExt;
use uuid::Uuid;

use super::{
    NotChargedPreviewKey, not_charged_router, router, service_contracts_router, shareholder_router,
    with_fiscal_notes, withholdings_router,
};
use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::repositories;
use crate::infra::database::testing::migrate;

const TABLE: &str = "finance.write_idempotency";
const UP: &str = include_str!("../../../migrations/20261225120000_add_write_idempotency.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261225120000_add_write_idempotency.down.sql");

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

pub(super) fn user(user_id: Uuid, company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(None, user_id, company_id, false, permissions(granted))
}

pub(super) fn permissions(granted: &[&str]) -> BTreeSet<String> {
    granted.iter().map(|name| name.to_string()).collect()
}

pub(super) async fn read(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

pub(super) struct Http {
    pub(super) pool: PgPool,
    pub(super) kit: Kit,
    pub(super) router: Router,
}

impl Http {
    pub(super) async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let router = with_fiscal_notes(
            router(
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
            ),
            kit.fiscal_notes.clone(),
            Arc::new(FakeFiscalNoteReader::default()),
        )
        .merge(service_contracts_router(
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
        ))
        .merge(withholdings_router(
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
        ))
        .merge(shareholder_router(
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
            Arc::new(
                crate::application::ports::fakes::owner_directory::FakeOwnerDirectory::default(),
            ),
        ))
        .merge(not_charged_router(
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
        ));
        let http = Self {
            pool: pool.clone(),
            kit,
            router,
        };
        http.save_categories(&http.kit).await;
        http
    }

    async fn save_categories(&self, kit: &Kit) {
        let mut changes = audited();
        kit.expense();
        changes.categories = kit
            .store
            .state()
            .categories
            .iter()
            .cloned()
            .map(Stored::New)
            .collect();
        repositories(&self.pool)
            .unit_of_work
            .commit(changes)
            .await
            .unwrap();
    }

    fn clerk(&self) -> Actor {
        user(Uuid::now_v7(), self.kit.company_id, &["title:create"])
    }

    pub(super) fn body(&self) -> Value {
        payable(&self.kit)
    }

    pub(super) async fn send(
        &self,
        method: Method,
        uri: &str,
        actor: &Actor,
        key: Option<Uuid>,
        body: Value,
    ) -> Response {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let mut request = request.body(Body::from(body.to_string())).unwrap();
        let extensions = request.extensions_mut();
        extensions.insert(actor.caller().clone());
        extensions.insert(actor.clone());
        extensions.insert(shared_kernel::value_objects::CompanyKind::GrainMerchant);
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn post(&self, actor: &Actor, key: Uuid, body: Value) -> (StatusCode, Value) {
        read(
            self.send(Method::POST, "/titles", actor, Some(key), body)
                .await,
        )
        .await
    }

    pub(super) async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn titles(&self) -> i64 {
        self.count("SELECT count(*) FROM finance.titles").await
    }

    pub(super) async fn keys(&self) -> i64 {
        self.count("SELECT count(*) FROM finance.write_idempotency")
            .await
    }

    async fn audits(&self) -> i64 {
        self.count(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'finance.title.register'",
        )
        .await
    }

    pub(super) async fn events(&self) -> i64 {
        self.count("SELECT count(*) FROM outbox.events").await
    }

    /// Lets every lookup through and makes every claim wait until the transaction ends.
    pub(super) async fn hold_claims(&self) -> Transaction<'static, Postgres> {
        let mut held = self.pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE finance.write_idempotency IN SHARE MODE")
            .execute(&mut *held)
            .await
            .unwrap();
        held
    }

    pub(super) async fn until_waiting(&self, requests: i64) {
        let waiting = async {
            while self
                .count(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .await
                < requests
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), waiting)
            .await
            .unwrap();
    }
}

fn payable(kit: &Kit) -> Value {
    json!({
        "kind": "payable",
        "partner_id": null,
        "description": "Energia de março",
        "category_id": kit.expense().id(),
        "installments": [
            { "due_on": "2026-04-10", "amount": 20_000 },
            { "due_on": "2026-05-10", "amount": 30_000 }
        ]
    })
}

fn other_body(mut body: Value) -> Value {
    body["installments"][0]["amount"] = json!(20_001);
    body
}

#[sqlx::test(migrations = false)]
async fn two_equal_requests_at_once_save_one_title(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let held = http.hold_claims().await;

    let (first, second, ()) = tokio::join!(
        http.post(&clerk, key, http.body()),
        http.post(&clerk, key, http.body()),
        async {
            http.until_waiting(2).await;
            held.rollback().await.unwrap();
        }
    );

    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert!(first.1["data"]["id"].is_string());
    assert_eq!(first.1["data"]["id"], second.1["data"]["id"]);
    assert_eq!((http.titles().await, http.audits().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn the_request_sent_again_after_a_dropped_answer_saves_and_publishes_nothing(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    drop(
        http.send(Method::POST, "/titles", &clerk, Some(key), http.body())
            .await,
    );
    let saved: Uuid = sqlx::query_scalar("SELECT id FROM finance.titles")
        .fetch_one(&pool)
        .await
        .unwrap();
    let events = http.events().await;

    let (status, again) = http.post(&clerk, key, http.body()).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["id"], json!(saved));
    assert_eq!((http.titles().await, http.audits().await), (1, 1));
    assert_eq!(http.events().await, events);
}

#[sqlx::test(migrations = false)]
async fn a_request_that_rolled_back_leaves_its_key_free(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    sqlx::query("ALTER TABLE finance.titles ADD CONSTRAINT refused CHECK (false) NOT VALID")
        .execute(&pool)
        .await
        .unwrap();
    let (failed, _) = http.post(&clerk, key, http.body()).await;
    assert!(!failed.is_success());
    assert_eq!((http.titles().await, http.keys().await), (0, 0));
    sqlx::query("ALTER TABLE finance.titles DROP CONSTRAINT refused")
        .execute(&pool)
        .await
        .unwrap();

    let (status, body) = http.post(&clerk, key, http.body()).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!((http.titles().await, http.audits().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_waiting_request_saves_when_the_first_rolls_back(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let attempt = Attempt::new(
        &clerk,
        RequestKey {
            key,
            request_hash: "a".repeat(64),
        },
    )
    .unwrap();
    let mut first = pool.begin().await.unwrap();
    claim(&mut first, TABLE, &attempt, Uuid::now_v7())
        .await
        .unwrap();

    let ((status, body), ()) = tokio::join!(http.post(&clerk, key, http.body()), async {
        http.until_waiting(1).await;
        first.rollback().await.unwrap();
    });

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!((http.titles().await, http.audits().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_waiting_claim_holds_no_period_lock(pool: PgPool) {
    let http = Http::new(&pool).await;
    let attempt = Attempt::new(
        &http.clerk(),
        RequestKey {
            key: Uuid::now_v7(),
            request_hash: "a".repeat(64),
        },
    )
    .unwrap();
    let mut changes = audited();
    changes.periods = vec![PeriodTouch::month(http.kit.company_id, date("2026-04-10"))];
    changes.idempotency = Some((attempt, Uuid::now_v7()));
    let unit_of_work = repositories(&pool).unit_of_work;
    let held = http.hold_claims().await;

    let (written, locks) = tokio::join!(unit_of_work.commit(changes), async {
        http.until_waiting(1).await;
        let locks = http
            .count(
                "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND database =
                   (SELECT oid FROM pg_database WHERE datname = current_database())",
            )
            .await;
        held.rollback().await.unwrap();
        locks
    });

    assert!(written.unwrap());
    assert_eq!(locks, 0);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_with_another_body_is_refused_and_saves_nothing(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    http.post(&clerk, key, http.body()).await;

    let (status, body) = http.post(&clerk, key, other_body(http.body())).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "idempotency_key_reused");
    assert_eq!((http.titles().await, http.audits().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn the_same_key_with_another_body_is_refused_while_the_first_is_in_flight(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let held = http.hold_claims().await;

    let (first, second, ()) = tokio::join!(
        http.post(&clerk, key, http.body()),
        http.post(&clerk, key, other_body(http.body())),
        async {
            http.until_waiting(2).await;
            held.rollback().await.unwrap();
        }
    );

    let (saved, refused) = if first.0 == StatusCode::CREATED {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(saved.0, StatusCode::CREATED);
    assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.1["error"]["code"], "idempotency_key_reused");
    assert_eq!((http.titles().await, http.audits().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn the_same_key_of_another_user_company_or_integration_key_saves_its_own_title(pool: PgPool) {
    let http = Http::new(&pool).await;
    let other = Kit::new();
    http.save_categories(&other).await;
    let (caller, key) = (Uuid::now_v7(), Uuid::now_v7());
    let company = http.kit.company_id;
    let create = &["title:create"];

    for (actor, body) in [
        (user(caller, company, create), http.body()),
        (user(Uuid::now_v7(), company, create), http.body()),
        (
            Actor::integration(None, caller, company, permissions(create)),
            http.body(),
        ),
        (user(caller, other.company_id, create), payable(&other)),
    ] {
        let (status, body) = http.post(&actor, key, body).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    assert_eq!((http.titles().await, http.audits().await), (4, 4));
}

#[sqlx::test(migrations = false)]
async fn without_the_header_every_request_saves_a_title(pool: PgPool) {
    let http = Http::new(&pool).await;
    let clerk = http.clerk();

    for _ in 0..2 {
        let response = http
            .send(Method::POST, "/titles", &clerk, None, http.body())
            .await;
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    assert_eq!((http.titles().await, http.audits().await), (2, 2));
    assert_eq!(http.keys().await, 0);
}

pub(super) async fn owner_posts(http: &Http, owner: &Actor, uri: &str, body: Value) -> Value {
    let (status, body) = read(http.send(Method::POST, uri, owner, None, body).await).await;
    assert!(status.is_success(), "{uri} {status} {body}");
    body["data"].clone()
}

/// Pays the first installment with money and closes the second with "Não cobrar".
async fn close(http: &Http, title: &Value) {
    let owner = http.kit.owner();
    let account = owner_posts(
        http,
        &owner,
        "/accounts",
        json!({ "name": "Caixa", "kind": "cash", "opening_balance": 1_000_000, "opening_on": "2026-01-01" }),
    )
    .await;
    owner_posts(
        http,
        &owner,
        "/settlements",
        json!({
            "title_id": title["id"],
            "installment_number": 1,
            "account_id": account["id"],
            "amount": 20_000,
            "settled_on": "2026-04-10"
        }),
    )
    .await;
    let uri = format!("/titles/{}/not-charged", title["id"].as_str().unwrap());
    let mut body = json!({
        "amount": 30_000,
        "settled_on": today().to_string(),
        "reason": "Combinado com o fornecedor.",
        "version": 1
    });
    let preview = owner_posts(http, &owner, &format!("{uri}/preview"), body.clone()).await;
    body["preview_token"] = preview["preview_token"].clone();
    owner_posts(http, &owner, &uri, body).await;
}

#[sqlx::test(migrations = false)]
async fn a_replay_after_a_settlement_shows_only_what_the_creation_shows(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let mut body = http.body();
    body["partner_id"] = json!(http.kit.supplier);
    let (_, created) = http.post(&clerk, key, body.clone()).await;
    close(&http, &created["data"]).await;

    let (status, again) = http.post(&clerk, key, body).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["settled_amount"], 0);
    assert_eq!(again["data"]["not_charged_amount"], 0);
    assert_eq!(again["data"]["open_amount"], 50_000);
    assert_eq!(again["data"]["status"], "open");
    assert_eq!(again["data"]["has_settlements"], false);
    let shown = |body: &Value| {
        let mut data = body["data"].as_object().unwrap().clone();
        assert!(data.remove("version").is_some() && data.remove("created_at").is_some());
        data
    };
    assert_eq!(shown(&again), shown(&created));
}

#[sqlx::test(migrations = false)]
async fn a_replay_by_who_reads_titles_shows_what_was_settled(pool: PgPool) {
    let http = Http::new(&pool).await;
    let clerk = user(
        Uuid::now_v7(),
        http.kit.company_id,
        &["title:create", "title:read"],
    );
    let key = Uuid::now_v7();
    let mut body = http.body();
    body["partner_id"] = json!(http.kit.supplier);
    let (_, created) = http.post(&clerk, key, body.clone()).await;
    close(&http, &created["data"]).await;

    let (status, again) = http.post(&clerk, key, body).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["settled_amount"], 20_000);
    assert_eq!(again["data"]["not_charged_amount"], 30_000);
    assert_eq!(again["data"]["status"], "settled");
    assert_eq!(again["data"]["has_settlements"], true);
    assert_eq!(again["data"]["settlements"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn without_the_permission_a_saved_key_is_forbidden(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (caller, key) = (Uuid::now_v7(), Uuid::now_v7());
    let company = http.kit.company_id;
    http.post(&user(caller, company, &["title:create"]), key, http.body())
        .await;

    let (status, body) = http
        .post(&user(caller, company, &["title:read"]), key, http.body())
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
    assert!(body.get("data").is_none());
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_title_removed_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let (_, created) = http.post(&clerk, key, http.body()).await;
    let removed = http
        .send(
            Method::DELETE,
            &format!("/titles/{}", created["data"]["id"].as_str().unwrap()),
            &http.kit.owner(),
            None,
            Value::Null,
        )
        .await;
    assert_eq!(removed.status(), StatusCode::OK);

    let (status, body) = http.post(&clerk, key, http.body()).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "idempotency_record_removed");
    assert_eq!(
        body["error"]["message"],
        "Este registro já tinha sido salvo e depois foi removido. Para registrar outra vez, toque em Registrar outro."
    );
    assert_eq!((http.titles().await, http.audits().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn the_daily_job_forgets_the_keys_older_than_seven_days(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, old, recent) = (http.clerk(), Uuid::now_v7(), Uuid::now_v7());
    for (key, age) in [(old, "7 days 1 hour"), (recent, "6 days 23 hours")] {
        http.post(&clerk, key, http.body()).await;
        sqlx::query(
            "UPDATE finance.write_idempotency SET created_at = now() - $2::text::interval
             WHERE key = $1",
        )
        .bind(key)
        .bind(age)
        .execute(&pool)
        .await
        .unwrap();
    }

    let report = crate::purge_expired_documents(
        &pool,
        http.kit.storage.clone(),
        &Actor::system(None, Uuid::nil()),
        today(),
    )
    .await
    .unwrap();

    assert_eq!(report.write_idempotency_swept, 1);
    assert_eq!(
        http.post(&clerk, recent, http.body()).await.0,
        StatusCode::OK
    );
    assert_eq!(
        http.post(&clerk, old, http.body()).await.0,
        StatusCode::CREATED
    );
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_counts_and_deletes_only_its_keys(pool: PgPool) {
    let http = Http::new(&pool).await;
    let other = Kit::new();
    http.save_categories(&other).await;
    http.post(&http.clerk(), Uuid::now_v7(), http.body()).await;
    http.post(
        &user(Uuid::now_v7(), other.company_id, &["title:create"]),
        Uuid::now_v7(),
        payable(&other),
    )
    .await;

    let purged = PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        repositories(&pool).unit_of_work,
        http.kit.storage.clone(),
    )
    .handle(
        &http.kit.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    assert_eq!(purged.data.unwrap().write_idempotency, 1);
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT company_id FROM finance.write_idempotency")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [other.company_id]);
    let recorded: Value = sqlx::query_scalar(
        "SELECT payload->'payload'->'after'->'write_idempotency' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'finance.company_purged'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(recorded, json!(1));
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_the_titles(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    http.post(&clerk, key, http.body()).await;

    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    let gone: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NULL")
        .bind(TABLE)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(gone);
    assert_eq!(http.titles().await, 1);

    sqlx::raw_sql(UP).execute(&pool).await.unwrap();
    let statuses = [
        http.post(&clerk, key, http.body()).await.0,
        http.post(&clerk, key, http.body()).await.0,
    ];
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::OK]);
    assert_eq!(http.titles().await, 2);
}
