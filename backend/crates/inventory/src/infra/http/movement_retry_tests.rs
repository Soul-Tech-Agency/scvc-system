use std::collections::BTreeSet;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::{Postgres, Transaction};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::board_price_directory::FakeBoardPriceDirectory;
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::sale_directory::FakeSaleDirectory;
use crate::application::ports::fakes::shareholder_directory::FakeShareholderDirectory;
use crate::application::ports::fakes::stock_change_directory::FakeStockChangeDirectory;
use crate::application::ports::fakes::ticket_undo_check::FakeTicketUndoCheck;
use crate::application::ports::fakes::undo_check::FakeUndoCheck;
use crate::application::ports::fakes::user_directory::FakeUserDirectory;
use crate::application::usecases::company_stock::purge::{
    PurgeCompanyStockRequest, PurgeCompanyStockUseCase,
};
use crate::application::usecases::fixtures::{inbox, owner, system};
use crate::infra::database::company_stock_repository::PgCompanyStockRepository;
use crate::infra::database::covered_tickets::fakes::FakeCoveredTickets;
use crate::infra::database::testing::migrate;

const VERSION: i64 = 20261225130000;

const WRITTEN: [&str; 4] = [
    "SELECT count(*) FROM inventory.movements",
    "SELECT COALESCE(sum(quantity), 0)::bigint FROM inventory.stock_balances",
    "SELECT COALESCE(sum(value), 0)::bigint FROM inventory.stock_balances",
    "SELECT count(*) FROM outbox.events",
];

pub(super) struct Http {
    pub(super) pool: PgPool,
    pub(super) router: Router,
    pub(super) company_id: Uuid,
}

pub(super) fn router_of(
    pool: &PgPool,
    partners: FakePartnerDirectory,
    memberships: FakeMembershipDirectory,
    companies: FakeCompanyDirectory,
) -> Router {
    router_with(pool, partners, memberships, companies, Arc::default())
}

pub(super) fn router_with(
    pool: &PgPool,
    partners: FakePartnerDirectory,
    memberships: FakeMembershipDirectory,
    companies: FakeCompanyDirectory,
    closed_months: Arc<FakeClosedMonths>,
) -> Router {
    router(
        pool.clone(),
        Arc::new(partners),
        Arc::new(memberships),
        Arc::new(companies),
        Arc::new(FakeHarvestClosingDirectory::default()),
        Arc::new(FakeCoveredTickets::default()),
        Arc::new(FakeUndoCheck::default()),
        closed_months,
        BatchLimits::default(),
        GrainDebtDirectories {
            shareholders: Arc::new(FakeShareholderDirectory::default()),
            sales: Arc::new(FakeSaleDirectory::default()),
            users: Arc::new(FakeUserDirectory::default()),
            board_prices: Arc::new(FakeBoardPriceDirectory::default()),
        },
        Arc::new(FakeStockChangeDirectory::default()),
        Arc::new(FakeTicketUndoCheck::default()),
    )
}

impl Http {
    pub(super) async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self {
            pool: pool.clone(),
            router: router_of(
                pool,
                FakePartnerDirectory::default(),
                FakeMembershipDirectory::default(),
                FakeCompanyDirectory::default(),
            ),
            company_id: Uuid::now_v7(),
        }
    }

    async fn soybean(&self, company_id: Uuid) -> Value {
        let product = json!({
            "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram"
        });
        let (status, answer) = self
            .send(
                &owner(company_id),
                Method::POST,
                "/products",
                None,
                &product,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer["data"]["id"].clone()
    }

    /// An entry of 1,000,000 g, enough for the exits and transfers of a test.
    async fn cases(&self) -> Vec<Case> {
        let soybean = self.soybean(self.company_id).await;
        let body = |kind: &str, quantity: i64| json!({ "kind": kind, "lines": [{ "product_id": soybean, "quantity": quantity }] });
        let case = |kind: &str, quantity: i64| Case {
            uri: "/movements",
            permission: "movement:create",
            body: body(kind, quantity),
            other: body(kind, quantity + 1),
        };
        vec![case("entry", 1_000_000), case("exit", 1_000)]
    }

    async fn purge(&self) -> i64 {
        PurgeCompanyStockUseCase::new(Arc::new(PgCompanyStockRepository::new(self.pool.clone())))
            .handle(
                &system(self.company_id),
                PurgeCompanyStockRequest {
                    inbox: inbox("inventory.CompanyPurged"),
                },
            )
            .await
            .unwrap()
            .data
            .unwrap()
            .write_idempotency
    }
}

struct Case {
    uri: &'static str,
    permission: &'static str,
    body: Value,
    /// Another valid body.
    other: Value,
}

fn user(user_id: Uuid, company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(None, user_id, company_id, false, permissions(granted))
}

fn permissions(granted: &[&str]) -> BTreeSet<String> {
    granted.iter().map(|name| name.to_string()).collect()
}

impl Http {
    pub(super) async fn send(
        &self,
        actor: &Actor,
        method: Method,
        uri: &str,
        key: Option<Uuid>,
        body: &Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let mut request = request.body(Body::from(body.to_string())).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor.clone());
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn post(
        &self,
        case: &Case,
        actor: &Actor,
        key: Option<Uuid>,
        body: &Value,
    ) -> (StatusCode, Value) {
        self.send(actor, Method::POST, case.uri, key, body).await
    }

    fn clerk(&self, case: &Case) -> Actor {
        user(Uuid::now_v7(), self.company_id, &[case.permission])
    }

    async fn saved(&self, case: &Case, actor: &Actor, key: Option<Uuid>) -> Value {
        let (status, answer) = self.post(case, actor, key, &case.body).await;
        assert_eq!(status, StatusCode::CREATED, "{} {answer}", case.uri);
        answer
    }

    async fn repeated(&self, case: &Case, actor: &Actor, key: Uuid) -> Value {
        let (status, answer) = self.post(case, actor, Some(key), &case.body).await;
        assert_eq!(status, StatusCode::OK, "{} {answer}", case.uri);
        answer
    }

    async fn refused(&self, case: &Case, actor: &Actor, key: Uuid, body: &Value) -> String {
        let (status, answer) = self.post(case, actor, Some(key), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        answer["error"]["code"].as_str().unwrap().to_string()
    }

    pub(super) async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    pub(super) async fn keys(&self) -> i64 {
        self.count("SELECT count(*) FROM inventory.write_idempotency")
            .await
    }

    /// Everything a register writes, but its key.
    pub(super) async fn written(&self) -> Vec<i64> {
        let mut written = Vec::new();
        for sql in WRITTEN {
            written.push(self.count(sql).await);
        }
        written
    }

    /// Lets every lookup through and makes every claim wait until the transaction ends.
    pub(super) async fn hold_claims(&self) -> Transaction<'static, Postgres> {
        let mut held = self.pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE inventory.write_idempotency IN SHARE MODE")
            .execute(&mut *held)
            .await
            .unwrap();
        held
    }

    pub(super) async fn until_two_wait(&self) {
        let waiting = async {
            while self
                .count(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .await
                < 2
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), waiting)
            .await
            .unwrap();
    }

    /// Sends two bodies with one key, both waiting at the claim.
    async fn at_once(&self, case: &Case, second: &Value) -> [(StatusCode, Value); 2] {
        let (actor, key) = (self.clerk(case), Some(Uuid::now_v7()));
        let held = self.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.post(case, &actor, key, &case.body),
            self.post(case, &actor, key, second),
            async {
                self.until_two_wait().await;
                held.rollback().await.unwrap();
            }
        );
        let mut answers = [first, second];
        answers.sort_by_key(|(status, _)| *status);
        answers
    }
}

fn reader(actor: &Actor, granted: &[&str]) -> Actor {
    user(actor.user_id().unwrap(), actor.company_id(), granted)
}

#[sqlx::test(migrations = false)]
async fn two_equal_requests_at_once_save_one_record(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        http.saved(&case, &http.clerk(&case), None).await;
        let before = http.written().await;
        http.saved(&case, &http.clerk(&case), None).await;
        let once = http.written().await;

        let [replayed, saved] = http.at_once(&case, &case.body).await;

        assert_eq!(
            (replayed.0, saved.0),
            (StatusCode::OK, StatusCode::CREATED),
            "{} {}",
            replayed.1,
            saved.1
        );
        assert!(saved.1["data"]["id"].is_string());
        assert_eq!(replayed.1["data"]["id"], saved.1["data"]["id"]);
        let added = |after: &[i64], before: &[i64]| -> Vec<i64> {
            after
                .iter()
                .zip(before)
                .map(|(after, before)| after - before)
                .collect()
        };
        assert_eq!(
            added(&http.written().await, &once),
            added(&once, &before),
            "{}",
            case.uri
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_with_another_body_is_refused_also_while_the_first_is_in_flight(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
        http.saved(&case, &clerk, Some(key)).await;
        let before = http.written().await;

        let refused = http.refused(&case, &clerk, key, &case.other).await;

        assert_eq!(refused, "idempotency_key_reused");
        assert_eq!(http.written().await, before);

        let [saved, refused] = http.at_once(&case, &case.other).await;

        assert_eq!(saved.0, StatusCode::CREATED, "{}", saved.1);
        assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused.1["error"]["code"], "idempotency_key_reused");
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_is_not_replayed_without_the_permission(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
        http.saved(&case, &clerk, Some(key)).await;

        let barred = reader(&clerk, &["movement:read"]);
        let (status, answer) = http.post(&case, &barred, Some(key), &case.body).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert!(answer["data"].is_null());
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_that_rolled_back_leaves_its_key_free(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        http.saved(&case, &http.clerk(&case), None).await;
        let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
        let before = (http.written().await, http.keys().await);
        sqlx::query("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
            .execute(&pool)
            .await
            .unwrap();
        let (failed, answer) = http.post(&case, &clerk, Some(key), &case.body).await;
        assert!(!failed.is_success(), "{answer}");
        assert_eq!((http.written().await, http.keys().await), before);
        sqlx::query("ALTER TABLE outbox.events DROP CONSTRAINT refused")
            .execute(&pool)
            .await
            .unwrap();

        http.saved(&case, &clerk, Some(key)).await;
    }
}

#[sqlx::test(migrations = false)]
async fn without_the_header_equal_requests_are_two_records(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        let clerk = http.clerk(&case);

        let first = http.saved(&case, &clerk, None).await;
        let second = http.saved(&case, &clerk, None).await;

        assert_ne!(first["data"]["id"], second["data"]["id"]);
    }
    assert_eq!(http.keys().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_of_another_user_integration_key_or_company_saves_its_own_record(
    pool: PgPool,
) {
    let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
    for (case, elsewhere) in http.cases().await.iter().zip(&other.cases().await) {
        let (key, caller) = (Some(Uuid::now_v7()), Uuid::now_v7());
        let granted = &[case.permission];

        let ids: BTreeSet<String> = [
            http.saved(case, &user(caller, http.company_id, granted), key)
                .await,
            http.saved(case, &http.clerk(case), key).await,
            http.saved(
                case,
                &Actor::integration(None, caller, http.company_id, permissions(granted)),
                key,
            )
            .await,
            other
                .saved(elsewhere, &user(caller, other.company_id, granted), key)
                .await,
        ]
        .iter()
        .map(|answer| answer["data"]["id"].to_string())
        .collect();

        assert_eq!(ids.len(), 4);
    }
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_only_its_keys(pool: PgPool) {
    let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
    for http in [&http, &other] {
        for case in http.cases().await {
            http.saved(&case, &http.clerk(&case), Some(Uuid::now_v7()))
                .await;
        }
    }

    let counted = http.purge().await;

    let left: Vec<Uuid> =
        sqlx::query_scalar("SELECT DISTINCT company_id FROM inventory.write_idempotency")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(left, [other.company_id]);
    assert_eq!(counted, http.keys().await);
    let recorded: Value = sqlx::query_scalar(
        "SELECT payload->'payload'->'after'->'write_idempotency' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'inventory.company_purged'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(recorded, json!(counted));
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_the_records(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    http.saved(&case, &clerk, Some(key)).await;
    let before = http.written().await;

    sqlx::migrate!().undo(&pool, VERSION - 1).await.unwrap();
    assert_eq!(
        http.count("SELECT count(to_regclass('inventory.write_idempotency'))")
            .await,
        0
    );
    assert_eq!(http.written().await, before);

    crate::migrate(&pool).await.unwrap();
    http.saved(&case, &clerk, Some(key)).await;
    http.repeated(&case, &clerk, key).await;
}

#[sqlx::test(migrations = false)]
async fn a_replay_shows_the_movement_without_the_read_permission_and_no_negative_balance(
    pool: PgPool,
) {
    let mut http = Http::new(&pool).await;
    let joao = Uuid::now_v7();
    http.router = router_of(
        &pool,
        FakePartnerDirectory::default().with(http.company_id, joao, "João da Silva"),
        FakeMembershipDirectory::default(),
        FakeCompanyDirectory::default(),
    );
    let mut case = http.cases().await.remove(1);
    case.body["lines"][0]["owner_id"] = json!(joao);
    case.body["confirm_negative_balance"] = json!(true);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;

    let again = http.repeated(&case, &clerk, key).await;

    assert_eq!(saved["negative_balances"].as_array().unwrap().len(), 1);
    assert_eq!(again["data"]["id"], saved["data"]["id"]);
    assert_eq!(again["data"]["lines"], saved["data"]["lines"]);
    assert_eq!(again["negative_balances"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn an_exit_that_emptied_the_stock_is_replayed(pool: PgPool) {
    let http = Http::new(&pool).await;
    let cases = http.cases().await;
    http.saved(&cases[0], &http.clerk(&cases[0]), None).await;
    let mut exit = json!(cases[1].body);
    exit["lines"][0]["quantity"] = json!(1_000_000);
    let case = Case {
        body: exit,
        other: json!({}),
        ..cases.into_iter().nth(1).unwrap()
    };
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;

    let again = http.repeated(&case, &clerk, key).await;
    let (status, answer) = http.post(&case, &clerk, None, &case.body).await;

    assert_eq!(again["data"]["id"], saved["data"]["id"]);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["code"], "negative_balance_unconfirmed");
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_movement_reversed_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut cases = http.cases().await;
    http.saved(&cases[0], &http.clerk(&cases[0]), None).await;
    let case = cases.remove(1);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    let uri = format!(
        "/movements/{}/reverse",
        saved["data"]["id"].as_str().unwrap()
    );
    let (status, answer) = http
        .send(
            &owner(http.company_id),
            Method::POST,
            &uri,
            None,
            &json!({ "reason": "Lançado errado na balança" }),
        )
        .await;
    assert!(status.is_success(), "{answer}");

    let refused = http.refused(&case, &clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}

#[sqlx::test(migrations = false)]
async fn a_replayed_transfer_hides_the_ids_of_the_other_company(pool: PgPool) {
    let mut http = Http::new(&pool).await;
    let (farm, sender, maria) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    http.router = router_of(
        &pool,
        FakePartnerDirectory::default().with(farm, maria, "Maria Souza"),
        FakeMembershipDirectory::default().allowing(farm, sender, "stock_entry_exit:create"),
        FakeCompanyDirectory::default()
            .with(http.company_id, "11222333000181")
            .with(farm, "11222333000262")
            .named(farm, "Fazenda Santa Rita"),
    );
    let entry = http.cases().await.remove(0);
    http.saved(&entry, &http.clerk(&entry), None).await;
    let here = entry.body["lines"][0]["product_id"].clone();
    let there = http.soybean(farm).await;
    let harvest = json!({
        "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30"
    });
    let (status, answer) = http
        .send(&owner(farm), Method::POST, "/harvests", None, &harvest)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let harvest = answer["data"]["id"].clone();
    let body = json!({
        "kind": "transfer",
        "lines": [
            { "product_id": here, "quantity": 400 },
            {
                "company_id": farm,
                "product_id": there,
                "owner_id": maria,
                "harvest_id": harvest,
                "quantity": 400
            }
        ]
    });
    let case = Case {
        other: body.clone(),
        body,
        ..entry
    };
    let (actor, key) = (
        user(sender, http.company_id, &["movement:create"]),
        Uuid::now_v7(),
    );
    http.saved(&case, &actor, Some(key)).await;

    let again = http.repeated(&case, &actor, key).await;

    let text = again.to_string();
    for id in [there, json!(maria), harvest] {
        assert!(!text.contains(id.as_str().unwrap()), "{again}");
    }
    assert_eq!(again["data"]["lines"][0]["product_id"], here);
    assert_eq!(
        again["data"]["lines"][1]["company_name"],
        "Fazenda Santa Rita"
    );
}

#[sqlx::test(migrations = false)]
async fn a_transfer_between_companies_is_replayed_only_with_the_permission_in_both(pool: PgPool) {
    let mut http = Http::new(&pool).await;
    let (farm, sender) = (Uuid::now_v7(), Uuid::now_v7());
    let companies = || {
        FakeCompanyDirectory::default()
            .with(http.company_id, "11222333000181")
            .with(farm, "11222333000262")
    };
    let (allowed, barred) = (
        router_of(
            &pool,
            FakePartnerDirectory::default(),
            FakeMembershipDirectory::default().allowing(farm, sender, "stock_entry_exit:create"),
            companies(),
        ),
        router_of(
            &pool,
            FakePartnerDirectory::default(),
            FakeMembershipDirectory::default(),
            companies(),
        ),
    );
    http.router = allowed;
    let entry = http.cases().await.remove(0);
    http.saved(&entry, &http.clerk(&entry), None).await;
    let body = json!({
        "kind": "transfer",
        "lines": [
            { "product_id": entry.body["lines"][0]["product_id"], "quantity": 400 },
            { "company_id": farm, "product_id": http.soybean(farm).await, "quantity": 400 }
        ]
    });
    let case = Case {
        other: body.clone(),
        body,
        ..entry
    };
    let (actor, key) = (
        user(sender, http.company_id, &["movement:create"]),
        Uuid::now_v7(),
    );
    let saved = http.saved(&case, &actor, Some(key)).await;

    let again = http.repeated(&case, &actor, key).await;
    http.router = barred;
    let (status, answer) = http.post(&case, &actor, Some(key), &case.body).await;

    assert_eq!(again["data"]["id"], saved["data"]["id"]);
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(answer["data"].is_null());
}
