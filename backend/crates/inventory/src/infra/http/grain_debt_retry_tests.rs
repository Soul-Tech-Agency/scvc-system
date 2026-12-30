use std::sync::Arc;

use axum::http::{Method, StatusCode};
use chrono::{Datelike, Utc};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use uuid::Uuid;

use super::movement_retry_tests::{Http, router_with};
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::usecases::fixtures::{member, owner};

const SACK: i64 = 60_000;
const OWED: i64 = 300 * SACK;

struct Debt {
    http: Http,
    owner: Actor,
    partner: Uuid,
    soybean: Uuid,
    harvest: Uuid,
    closed_months: Arc<FakeClosedMonths>,
}

impl Debt {
    async fn new(pool: &PgPool) -> Self {
        let mut http = Http::new(pool).await;
        let partner = Uuid::now_v7();
        let closed_months = Arc::<FakeClosedMonths>::default();
        http.router = router_with(
            pool,
            FakePartnerDirectory::default().with(http.company_id, partner, "P1"),
            FakeMembershipDirectory::default(),
            FakeCompanyDirectory::default(),
            closed_months.clone(),
        );
        let owner = owner(http.company_id);
        let mut ids = Vec::new();
        for (uri, body) in [
            (
                "/products",
                json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }),
            ),
            (
                "/harvests",
                json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }),
            ),
        ] {
            let (status, answer) = http.send(&owner, Method::POST, uri, None, &body).await;
            assert_eq!(status, StatusCode::CREATED, "{answer}");
            ids.push(answer["data"]["id"].as_str().unwrap().parse().unwrap());
        }
        let debt = Self {
            owner,
            partner,
            soybean: ids[0],
            harvest: ids[1],
            closed_months,
            http,
        };
        for (owner_id, quantity) in [(Some(partner), -OWED), (None, 2 * OWED)] {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, $4, $5, 0)",
            )
            .bind(debt.http.company_id)
            .bind(debt.soybean)
            .bind(owner_id)
            .bind(debt.harvest)
            .bind(quantity)
            .execute(pool)
            .await
            .unwrap();
        }
        debt
    }

    fn body(&self, quantity: i64, open: i64) -> Value {
        json!({
            "owner_id": self.partner, "product_id": self.soybean, "harvest_id": self.harvest,
            "quantity": quantity, "price_per_sack": 6_000, "expected_open_quantity": open,
            "confirmed": true
        })
    }

    async fn charge(&self, actor: &Actor, key: Option<Uuid>, body: &Value) -> (StatusCode, Value) {
        self.http
            .send(actor, Method::POST, "/grain-debts/charge", key, body)
            .await
    }

    async fn written(&self) -> (Vec<i64>, i64, i64) {
        (
            self.http.written().await,
            self.http
                .count("SELECT count(*) FROM inventory.grain_debt_actions")
                .await,
            self.http.keys().await,
        )
    }

    async fn at_once(&self, second: &Value) -> [(StatusCode, Value); 2] {
        let key = Some(Uuid::now_v7());
        let first = self.body(100 * SACK, OWED);
        let held = self.http.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.charge(&self.owner, key, &first),
            self.charge(&self.owner, key, second),
            async {
                self.http.until_two_wait().await;
                held.rollback().await.unwrap();
            }
        );
        let mut answers = [first, second];
        answers.sort_by_key(|(status, _)| *status);
        answers
    }
}

fn code(answer: &Value) -> &str {
    answer["error"]["code"].as_str().unwrap_or_default()
}

#[sqlx::test(migrations = false)]
async fn the_same_charge_again_answers_the_first_one_and_writes_nothing(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    for quantity in [100 * SACK, 200 * SACK] {
        let open = if quantity == 100 * SACK {
            OWED
        } else {
            200 * SACK
        };
        let (key, body) = (Some(Uuid::now_v7()), debt.body(quantity, open));
        let (created, saved) = debt.charge(&debt.owner, key, &body).await;
        assert_eq!(created, StatusCode::CREATED, "{saved}");
        let before = debt.written().await;

        let (status, again) = debt.charge(&debt.owner, key, &body).await;

        assert_eq!((status, again), (StatusCode::OK, saved));
        assert_eq!(debt.written().await, before);
    }
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_charge_is_refused_with_the_rest_of_the_debt(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    let key = Some(Uuid::now_v7());
    let first = debt.body(100 * SACK, OWED);
    assert_eq!(
        debt.charge(&debt.owner, key, &first).await.0,
        StatusCode::CREATED
    );
    let before = debt.written().await;

    let rest = debt.body(100 * SACK, 200 * SACK);
    let (status, answer) = debt.charge(&debt.owner, key, &rest).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&answer), "idempotency_key_reused");
    assert_eq!(debt.written().await, before);
}

#[sqlx::test(migrations = false)]
async fn two_charges_at_once_with_one_key_are_one_charge(pool: PgPool) {
    let debt = Debt::new(&pool).await;

    let [replayed, saved] = debt.at_once(&debt.body(100 * SACK, OWED)).await;

    assert_eq!(
        (replayed.0, saved.0),
        (StatusCode::OK, StatusCode::CREATED),
        "{} {}",
        replayed.1,
        saved.1
    );
    assert_eq!(replayed.1, saved.1);
    let (_, actions, keys) = debt.written().await;
    assert_eq!((actions, keys), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_charge_that_was_refused_leaves_its_key_free(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    let key = Some(Uuid::now_v7());
    let before = debt.written().await;

    let stale = debt.body(100 * SACK, 200 * SACK);
    let (status, answer) = debt.charge(&debt.owner, key, &stale).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(&answer), "grain_debt_changed");
    assert_eq!(debt.written().await, before);

    let fresh = debt.body(100 * SACK, OWED);
    let (status, answer) = debt.charge(&debt.owner, key, &fresh).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn a_charge_in_a_closed_month_is_refused_with_period_closed_and_writes_nothing(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    let (key, body) = (Some(Uuid::now_v7()), debt.body(100 * SACK, OWED));
    let before = debt.written().await;
    let today = Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let month = today.with_day(1).unwrap();
    debt.closed_months.close(debt.http.company_id, month);

    let (status, answer) = debt.charge(&debt.owner, key, &body).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "period_closed");
    assert_eq!(debt.written().await, before);

    debt.closed_months.reopen(debt.http.company_id, month);
    let (status, answer) = debt.charge(&debt.owner, key, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn a_debt_is_not_paid_with_other_grain_in_a_closed_month(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    sqlx::query(
        "INSERT INTO inventory.stock_balances
           (company_id, product_id, owner_id, harvest_id, quantity, value)
         VALUES ($1, $2, $3, NULL, $4, 0)",
    )
    .bind(debt.http.company_id)
    .bind(debt.soybean)
    .bind(debt.partner)
    .bind(100 * SACK)
    .execute(&pool)
    .await
    .unwrap();
    let body = json!({
        "owner_id": debt.partner, "product_id": debt.soybean, "harvest_id": debt.harvest,
        "from_harvest_id": null, "quantity": 100 * SACK, "expected_open_quantity": OWED
    });
    let offset = || {
        debt.http.send(
            &debt.owner,
            Method::POST,
            "/grain-debts/offset",
            None,
            &body,
        )
    };
    let before = debt.written().await;
    let today = Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let month = today.with_day(1).unwrap();
    debt.closed_months.close(debt.http.company_id, month);

    let (status, answer) = offset().await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(code(&answer), "period_closed");
    assert_eq!(debt.written().await, before);

    debt.closed_months.reopen(debt.http.company_id, month);
    let (status, answer) = offset().await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn only_the_owner_gets_the_answer_of_a_charge_again(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    let (key, body) = (Some(Uuid::now_v7()), debt.body(100 * SACK, OWED));
    debt.charge(&debt.owner, key, &body).await;
    let user_id = debt.owner.user_id().unwrap();
    let company_id = debt.http.company_id;

    for barred in [
        Actor::user(None, user_id, company_id, false, Default::default()),
        debt.owner.clone().with_assistant_connection(Uuid::now_v7()),
        member(company_id, &["stock_balance:read"]),
    ] {
        let (status, answer) = debt.charge(&barred, key, &body).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert!(answer["data"].is_null());
    }
}

#[sqlx::test(migrations = false)]
async fn another_owner_and_another_company_with_the_same_key_have_their_own_charge(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    let other = Debt::new(&pool).await;
    let key = Some(Uuid::now_v7());
    let second = owner(debt.http.company_id);

    let mut charges = Vec::new();
    for (debt, actor, open) in [
        (&debt, &debt.owner, OWED),
        (&debt, &second, OWED - 100 * SACK),
        (&other, &other.owner, OWED),
    ] {
        let (status, answer) = debt.charge(actor, key, &debt.body(100 * SACK, open)).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        charges.push(answer["data"]["action_id"].to_string());
    }

    charges.sort();
    charges.dedup();
    assert_eq!(charges.len(), 3);
    let (_, actions, keys) = debt.written().await;
    assert_eq!((actions, keys), (3, 3));
}

#[sqlx::test(migrations = false)]
async fn without_the_header_a_charge_follows_the_open_quantity_as_before(pool: PgPool) {
    let debt = Debt::new(&pool).await;
    let body = debt.body(100 * SACK, OWED);

    let (first, _) = debt.charge(&debt.owner, None, &body).await;
    let (again, answer) = debt.charge(&debt.owner, None, &body).await;

    assert_eq!(first, StatusCode::CREATED);
    assert_eq!(again, StatusCode::CONFLICT);
    assert_eq!(code(&answer), "grain_debt_changed");
    assert_eq!(debt.http.keys().await, 0);
}
