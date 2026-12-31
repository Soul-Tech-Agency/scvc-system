//! QA [Backend] of #78 S1-B (ADR 0025 Decision 3, Deltas 2, 4, 7, 8): the payment that writes in two
//! companies, tested independently of the developer's file. Everything goes through the finance
//! router (and the sharing router) with an injected `Actor` over a real PostgreSQL; the stored rows
//! are read back with plain SQL, never through the code under test.
#![allow(clippy::unwrap_used)]
use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{router, sharing_router};
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::planting_directory::FakePlantingDirectory;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::fakes::purchase_request_directory::FakePurchaseRequestDirectory;
use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::fixtures::{date, inbox};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::testing::migrate;
use crate::infra::database::unit_of_work::PgUnitOfWork;

const PAY: &str = "/intercompany-payments";

#[derive(Clone, Copy)]
enum Who<'a> {
    Owner,
    Member(&'a [&'a str]),
}

const PAYER: Who<'static> = Who::Member(&["settlement:create", "shared_account:use"]);

struct Q {
    pool: PgPool,
    sharing: Router,
    finance: Router,
    owners: Arc<FakeOwnerDirectory>,
    /// B, the expense's company
    grain: Uuid,
    /// A, the account's company
    farm: Uuid,
    owner: Uuid,
    card: Uuid,
    link: Uuid,
}

impl Q {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let owners = Arc::new(FakeOwnerDirectory::default());
        let (grain, farm, owner) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        owners.company(grain, "Cerealista Pioneiro");
        owners.company(farm, "Fazenda São Carlos");
        owners.own(grain, owner);
        owners.own(farm, owner);
        let finance = router(
            pool.clone(),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeProductCatalog::default()),
            Arc::new(FakeHarvestCatalog::default()),
            Arc::new(FakeTicketDirectory::default()),
            Arc::new(FakeStockDirectory::default()),
            Arc::new(FakeMemberDirectory::default()),
            Arc::new(FakePlantingDirectory::default()),
            Arc::new(FakePurchaseRequestDirectory::default()),
            Arc::new(InMemoryFileStorage::default()),
        );
        let mut q = Self {
            pool: pool.clone(),
            sharing: sharing_router(pool.clone(), owners.clone()),
            finance,
            owners,
            grain,
            farm,
            owner,
            card: Uuid::nil(),
            link: Uuid::nil(),
        };
        q.card = q.account(farm, "Cartão SCVC", "2026-01-01").await;
        let (status, body) = q
            .sharing(
                grain,
                Who::Owner,
                Method::POST,
                "/sharing-links",
                Some(json!({ "company_id": farm })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        q.link = id(&body["data"]["id"]);
        q.offer(q.card).await;
        q
    }

    fn actor(&self, company: Uuid, who: Who<'_>) -> Actor {
        match who {
            Who::Owner => Actor::user(None, self.owner, company, true, BTreeSet::new()),
            Who::Member(granted) => Actor::user(
                None,
                Uuid::now_v7(),
                company,
                false,
                granted.iter().map(|p| p.to_string()).collect(),
            ),
        }
    }

    async fn send(
        &self,
        router: &Router,
        company: Uuid,
        who: Who<'_>,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap();
        let actor = self.actor(company, who);
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn sharing(
        &self,
        company: Uuid,
        who: Who<'_>,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(&self.sharing, company, who, method, uri, body)
            .await
    }

    async fn fin(
        &self,
        company: Uuid,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(&self.finance, company, Who::Owner, method, uri, body)
            .await
    }

    async fn get(&self, company: Uuid, uri: &str) -> Value {
        let (status, body) = self.fin(company, Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "GET {uri}: {body}");
        body
    }

    async fn commit(&self, changes: Changes) {
        PgUnitOfWork::new(self.pool.clone())
            .commit(changes)
            .await
            .unwrap();
    }

    fn audited() -> Changes {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            Uuid::now_v7(),
        ))
    }

    async fn account(&self, company: Uuid, name: &str, opening_on: &str) -> Uuid {
        let account =
            Account::new(company, name, AccountKind::Card, None, 0, date(opening_on)).unwrap();
        let mut changes = Self::audited();
        changes.accounts.push(Stored::New(account.clone()));
        self.commit(changes).await;
        account.id()
    }

    async fn title_of(&self, company: Uuid, kind: TitleKind, amount: i64) -> Uuid {
        let category = Category::new(
            company,
            &format!("Peças {}", Uuid::now_v7()),
            match kind {
                TitleKind::Payable => CategoryKind::Expense,
                TitleKind::Receivable => CategoryKind::Income,
            },
        )
        .unwrap();
        let title = Title::new(TitleDraft {
            company_id: company,
            kind,
            partner_id: (kind == TitleKind::Receivable).then(Uuid::now_v7),
            description: "Peças do secador",
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date("2026-11-20"),
                amount,
            }],
        })
        .unwrap();
        let mut changes = Self::audited();
        changes.categories.push(Stored::New(category));
        changes.titles.push(Stored::New(title.clone()));
        self.commit(changes).await;
        title.id()
    }

    async fn payable(&self, amount: i64) -> Uuid {
        self.title_of(self.grain, TitleKind::Payable, amount).await
    }

    async fn offer(&self, account: Uuid) {
        let (status, body) = self
            .sharing(
                self.farm,
                Who::Owner,
                Method::POST,
                &format!("/sharing-links/{}/offers", self.link),
                Some(json!({ "account_id": account })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    fn body(title: Uuid, account: Uuid, amount: i64) -> Value {
        json!({ "title_id": title, "installment_number": 1, "account_id": account,
                "amount": amount, "interest": 50, "discount": 20, "settled_on": "2026-11-11" })
    }

    async fn pay_body(&self, body: Value) -> (StatusCode, Value) {
        self.sharing(self.grain, PAYER, Method::POST, PAY, Some(body))
            .await
    }

    async fn pay(&self, amount: i64) -> (Uuid, Value) {
        let title = self.payable(amount).await;
        let (status, body) = self.pay_body(Self::body(title, self.card, amount)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        (title, body["data"].clone())
    }

    /// A's view of a payment: (transaction id, receivable id)
    async fn account_ids(&self, payment: &Value) -> (Uuid, Uuid) {
        let (status, view) = self
            .sharing(
                self.farm,
                Who::Owner,
                Method::GET,
                &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        (
            id(&view["data"]["account"]["transaction_id"]),
            id(&view["data"]["account"]["receivable_title_id"]),
        )
    }

    async fn reverse(&self, company: Uuid, who: Who<'_>, payment: &Value) -> (StatusCode, Value) {
        self.sharing(
            company,
            who,
            Method::DELETE,
            &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await
    }

    async fn n(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Everything a refusal must leave untouched, both companies.
    async fn snapshot(&self) -> Value {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT 'settlements', count(*) FROM finance.settlements
             UNION ALL SELECT 'settlements_live', count(*) FROM finance.settlements WHERE deleted_at IS NULL
             UNION ALL SELECT 'transactions', count(*) FROM finance.transactions
             UNION ALL SELECT 'transactions_live', count(*) FROM finance.transactions WHERE deleted_at IS NULL
             UNION ALL SELECT 'titles', count(*) FROM finance.titles
             UNION ALL SELECT 'titles_live', count(*) FROM finance.titles WHERE deleted_at IS NULL
             UNION ALL SELECT 'settled', COALESCE(SUM(settled), 0)::bigint FROM finance.installments
             UNION ALL SELECT 'installments', count(*) FROM finance.installments
             UNION ALL SELECT 'payments', count(*) FROM finance.intercompany_payments
             UNION ALL SELECT 'reversed', count(*) FROM finance.intercompany_payments WHERE deleted_at IS NOT NULL
             UNION ALL SELECT 'titles_version', COALESCE(SUM(version), 0)::bigint FROM finance.titles
             UNION ALL SELECT 'offers_live', count(*) FROM finance.account_offers WHERE withdrawn_at IS NULL
             UNION ALL SELECT 'outbox', count(*) FROM outbox.events",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        json!(rows)
    }

    async fn purge(&self, company: Uuid) {
        let purged = PgCompanyDataRepository::new(self.pool.clone())
            .purge(
                company,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "finance.company.purge",
                    "company",
                    company,
                ),
                &inbox("finance.test"),
            )
            .await
            .unwrap();
        assert!(purged);
    }
}

fn id(value: &Value) -> Uuid {
    value.as_str().unwrap().parse().unwrap()
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or_default()
}

fn absent(body: &Value, needles: &[String], context: &str) {
    let text = body.to_string();
    for needle in needles {
        assert!(
            !text.contains(needle.as_str()),
            "{context}: `{needle}` in {text}"
        );
    }
}

// ---------------------------------------------------------------- AC-4 / AC-5: what one commit writes

#[sqlx::test(migrations = false)]
async fn qa_ac4_ac5_one_commit_writes_exactly_these_rows_read_back_with_sql(pool: PgPool) {
    let q = Q::new(&pool).await;
    let before = q.snapshot().await;
    let title = q.payable(1_000).await;
    let after_title = q.snapshot().await;
    let (status, body) = q.pay_body(Q::body(title, q.card, 1_000)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let payment = body["data"].clone();
    let payment_id = id(&payment["id"]);
    let net = 1_030_i64;

    // B's settlement: B's company, kind intercompany, linked to the payment, no foreign account
    let s: (
        Uuid,
        String,
        i64,
        i64,
        i64,
        Option<Uuid>,
        Option<Uuid>,
        bool,
    ) = sqlx::query_as(
        "SELECT company_id, kind, amount, interest, discount, account_id, intercompany_payment_id,
                deleted_at IS NULL
         FROM finance.settlements WHERE title_id = $1",
    )
    .bind(title)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(s.0, q.grain);
    assert_eq!(s.1, "intercompany");
    assert_eq!((s.2, s.3, s.4), (1_000, 50, 20));
    assert_eq!(s.5, None, "B's settlement must not hold A's account id");
    assert_eq!(s.6, Some(payment_id));
    assert!(s.7);
    // B's installment is settled by amount (not net), the title keeps B's expense
    assert_eq!(
        q.n(&format!(
            "SELECT settled FROM finance.installments WHERE title_id = '{title}'"
        ))
        .await,
        1_000
    );

    // A's transaction: one Out of `net` on the offered account, A's company, origin intercompany
    let t: (Uuid, String, i64, String, chrono::NaiveDate) = sqlx::query_as(
        "SELECT company_id, direction, amount, origin, occurred_on FROM finance.transactions
         WHERE account_id = $1 AND deleted_at IS NULL",
    )
    .bind(q.card)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((t.0, t.1.as_str(), t.2), (q.farm, "out", net));
    assert_eq!(t.3, "intercompany");
    assert_eq!(t.4, date("2026-11-11"));
    // B has no transaction at all (B's money did not move)
    assert_eq!(
        q.n(&format!(
            "SELECT count(*) FROM finance.transactions WHERE company_id = '{}'",
            q.grain
        ))
        .await,
        0
    );

    // the two inter-company titles: one per company, opposite kinds, same net, open, no partner
    #[allow(clippy::type_complexity)]
    let rows: Vec<(Uuid, String, String, Option<Uuid>, i64, i64, chrono::NaiveDate)> =
        sqlx::query_as(
            "SELECT t.company_id, t.kind, t.origin, t.partner_id, i.amount, i.settled, i.due_on
             FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
             WHERE t.origin IN ('intercompany_payable', 'intercompany_receivable') AND t.deleted_at IS NULL
             ORDER BY t.kind",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (rows[0].0, rows[0].1.as_str(), rows[0].2.as_str()),
        (q.grain, "payable", "intercompany_payable")
    );
    assert_eq!(
        (rows[1].0, rows[1].1.as_str(), rows[1].2.as_str()),
        (q.farm, "receivable", "intercompany_receivable")
    );
    for row in &rows {
        assert_eq!(
            (row.3, row.4, row.5, row.6),
            (None, net, 0, date("2026-11-11"))
        );
    }
    // the debt between the companies is symmetric: what A is owed is what B owes
    assert_eq!(rows[0].4, rows[1].4);

    // the payment row holds all eight ids and the names as of the payment
    let p: (i64, bool, bool) = sqlx::query_as(
        "SELECT net_amount, expense_company_id = $2 AND account_company_id = $3 AND link_id = $4,
                settlement_id IS NOT NULL AND payable_title_id IS NOT NULL
                AND transaction_id IS NOT NULL AND receivable_title_id IS NOT NULL
         FROM finance.intercompany_payments WHERE id = $1",
    )
    .bind(payment_id)
    .bind(q.grain)
    .bind(q.farm)
    .bind(q.link)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(p, (net, true, true));

    // balances: A's card is down by net; sum of the two companies' inter-company positions is zero
    assert_eq!(
        q.n(&format!(
            "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN amount ELSE -amount END),0)::bigint
             FROM finance.transactions WHERE account_id = '{}' AND deleted_at IS NULL",
            q.card
        ))
        .await,
        -net
    );

    // audit: one copy per company, each with only its own ids
    let events: Vec<Value> = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'ActionPerformed'
         AND payload->'payload'->>'action' = 'finance.intercompany_payment.create'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 2, "{events:?}");
    let mut companies: Vec<String> = events
        .iter()
        .map(|e| e["company_id"].as_str().unwrap_or_default().to_string())
        .collect();
    companies.sort();
    let mut expected = vec![q.grain.to_string(), q.farm.to_string()];
    expected.sort();
    assert_eq!(companies, expected, "one audit copy per company");

    // one commit: nothing partial: every table moved together
    assert_ne!(before, after_title);
    let moved = q.snapshot().await;
    assert_ne!(moved, after_title);
}

// ---------------------------------------------------------------- refusals: order, one body, nothing changed

#[sqlx::test(migrations = false)]
async fn qa_ac3_ac6_ac33_ac34_delta10_the_refusals_follow_the_bound_order_and_change_nothing(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let receivable = q.title_of(q.grain, TitleKind::Receivable, 500).await;
    let payable = q.payable(1_000).await;
    let foreign = q.title_of(q.farm, TitleKind::Payable, 1_000).await;
    let own_account = q.account(q.grain, "Caixa B", "2026-01-01").await;
    let never = Uuid::now_v7();
    let late_account = q.account(q.farm, "Conta nova A", "2026-12-31").await;
    q.offer(late_account).await;
    // an inter-company payable of B, to try as the paid title
    let (_, payment) = q.pay(300).await;
    let generated = id(&payment["expense"]["payable_title_id"]);
    let before = q.snapshot().await;

    struct Case {
        name: &'static str,
        who: Who<'static>,
        body: Value,
        status: StatusCode,
        code: &'static str,
    }
    let ok = |t: Uuid, a: Uuid| Q::body(t, a, 1_000);
    let mut dated = ok(payable, late_account);
    dated["settled_on"] = json!("2026-11-11");
    let mut stale = ok(payable, q.card);
    stale["version"] = json!(999);
    let mut over = ok(payable, q.card);
    over["amount"] = json!(5_000);
    let mut zero = ok(payable, q.card);
    zero["amount"] = json!(0);
    let mut stale_and_date = dated.clone();
    stale_and_date["version"] = json!(999);
    let mut stale_and_over = over.clone();
    stale_and_over["version"] = json!(999);
    let mut bad_installment = ok(payable, q.card);
    bad_installment["installment_number"] = json!(9);
    let mut over_and_date = dated.clone();
    over_and_date["amount"] = json!(5_000);
    let mut zero_and_date = dated.clone();
    zero_and_date["amount"] = json!(0);
    let mut bad_and_date = dated.clone();
    bad_and_date["installment_number"] = json!(9);
    let cases = [
        // 403 first, whatever the state
        Case {
            name: "no perms + foreign title + unknown account",
            who: Who::Member(&[]),
            body: ok(foreign, never),
            status: StatusCode::FORBIDDEN,
            code: "forbidden",
        },
        Case {
            name: "only settlement:create",
            who: Who::Member(&["settlement:create"]),
            body: ok(foreign, never),
            status: StatusCode::FORBIDDEN,
            code: "forbidden",
        },
        Case {
            name: "only shared_account:use",
            who: Who::Member(&["shared_account:use"]),
            body: ok(foreign, never),
            status: StatusCode::FORBIDDEN,
            code: "forbidden",
        },
        // 404 title before everything after it
        Case {
            name: "foreign title + unknown account",
            who: PAYER,
            body: ok(foreign, never),
            status: StatusCode::NOT_FOUND,
            code: "not_found",
        },
        Case {
            name: "unknown title",
            who: PAYER,
            body: ok(Uuid::now_v7(), q.card),
            status: StatusCode::NOT_FOUND,
            code: "not_found",
        },
        // 422 kind before account resolution
        Case {
            name: "receivable + unknown account",
            who: PAYER,
            body: ok(receivable, never),
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "intercompany_payable_only",
        },
        Case {
            name: "inter-company payable + unknown account",
            who: PAYER,
            body: ok(generated, never),
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "intercompany_title_own_account",
        },
        // 404 account never offered, before date/version/amount
        Case {
            name: "unknown account + stale version + over",
            who: PAYER,
            body: stale_and_over.clone().tap_account(never),
            status: StatusCode::NOT_FOUND,
            code: "not_found",
        },
        Case {
            name: "own account",
            who: PAYER,
            body: ok(payable, own_account),
            status: StatusCode::NOT_FOUND,
            code: "not_found",
        },
        // Delta 10: version 409 and amounts 422 come BEFORE the opening date 422
        Case {
            name: "date before opening + stale version",
            who: PAYER,
            body: stale_and_date,
            status: StatusCode::CONFLICT,
            code: "conflict",
        },
        Case {
            name: "date before opening + over",
            who: PAYER,
            body: over_and_date,
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "settlement_exceeds_installment",
        },
        Case {
            name: "date before opening + zero amount",
            who: PAYER,
            body: zero_and_date,
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "invalid",
        },
        Case {
            name: "date before opening + no such installment",
            who: PAYER,
            body: bad_and_date,
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "",
        },
        // 409 before amount 422
        Case {
            name: "stale version + over",
            who: PAYER,
            body: stale_and_over,
            status: StatusCode::CONFLICT,
            code: "conflict",
        },
        Case {
            name: "stale version alone",
            who: PAYER,
            body: stale,
            status: StatusCode::CONFLICT,
            code: "conflict",
        },
        // amounts
        Case {
            name: "over the installment",
            who: PAYER,
            body: over,
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "settlement_exceeds_installment",
        },
        Case {
            name: "zero amount",
            who: PAYER,
            body: zero,
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "invalid",
        },
        Case {
            name: "no such installment",
            who: PAYER,
            body: bad_installment,
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "",
        },
        Case {
            name: "date before opening alone",
            who: PAYER,
            body: dated,
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "invalid",
        },
    ];
    for case in cases {
        let (status, body) = q.pay_body_as(case.who, case.body).await;
        assert_eq!(status, case.status, "{}: {body}", case.name);
        if !case.code.is_empty() {
            assert_eq!(code(&body), case.code, "{}: {body}", case.name);
        }
        assert_eq!(q.snapshot().await, before, "{}: changed state", case.name);
        // AC-34: no refusal carries A's data beyond the account's name
        absent(
            &body,
            &[
                q.farm.to_string(),
                "Fazenda São Carlos".to_string(),
                "2026-12-31".to_string(),
                "2026-01-01".to_string(),
                "Conta nova A".to_string(),
                "Cartão SCVC".to_string(),
            ],
            case.name,
        );
    }
}

trait Tap {
    fn tap_account(self, account: Uuid) -> Self;
}
impl Tap for Value {
    fn tap_account(mut self, account: Uuid) -> Self {
        self["account_id"] = json!(account);
        self
    }
}

impl Q {
    async fn pay_body_as(&self, who: Who<'_>, body: Value) -> (StatusCode, Value) {
        self.sharing(self.grain, who, Method::POST, PAY, Some(body))
            .await
    }
}

#[sqlx::test(migrations = false)]
async fn qa_ac6_ac31_every_unavailable_account_answers_one_identical_422_and_nothing_changes(
    pool: PgPool,
) {
    // each scenario on a fresh world; the 422 body must be identical for all of them (D1.4)
    let mut bodies: Vec<(String, Value)> = vec![];
    for scenario in [
        "offer_withdrawn",
        "link_removed",
        "account_removed",
        "company_removed",
        "no_shared_owner",
    ] {
        let q = Q::new(&pool).await;
        let title = q.payable(1_000).await;
        match scenario {
            "offer_withdrawn" => {
                let (status, body) = q
                    .sharing(
                        q.farm,
                        Who::Owner,
                        Method::DELETE,
                        &format!("/sharing-links/{}/offers/{}", q.link, q.card),
                        None,
                    )
                    .await;
                assert!(status.is_success(), "{status} {body}");
            }
            "link_removed" => {
                let (status, body) = q
                    .sharing(
                        q.grain,
                        Who::Owner,
                        Method::DELETE,
                        &format!("/sharing-links/{}", q.link),
                        None,
                    )
                    .await;
                assert!(status.is_success(), "{status} {body}");
            }
            "account_removed" => {
                let (status, body) = q
                    .fin(
                        q.farm,
                        Method::DELETE,
                        &format!("/accounts/{}", q.card),
                        None,
                    )
                    .await;
                assert!(status.is_success(), "{status} {body}");
            }
            "company_removed" => q.owners.remove_company(q.farm),
            _ => q.owners.disown(q.grain, q.owner),
        }
        let before = q.snapshot().await;
        let (status, body) = q.pay_body(Q::body(title, q.card, 1_000)).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{scenario}: {body}"
        );
        assert_eq!(code(&body), "account_not_offered", "{scenario}: {body}");
        assert_eq!(q.snapshot().await, before, "{scenario}");
        bodies.push((scenario.to_string(), body));
    }
    for (name, body) in &bodies[1..] {
        assert_eq!(body, &bodies[0].1, "{name} differs from {}", bodies[0].0);
    }
}

// ---------------------------------------------------------------- AC-3 / AC-34: keys and permissions, 403 before state

#[sqlx::test(migrations = false)]
async fn qa_ac3_a_key_and_a_member_without_both_permissions_are_403_even_on_a_settled_title(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let (title, _) = q.pay(1_000).await; // the installment is now fully settled
    let before = q.snapshot().await;
    let key = Actor::integration(
        None,
        Uuid::now_v7(),
        q.grain,
        [
            "settlement:create".to_string(),
            "shared_account:use".to_string(),
        ]
        .into(),
    );
    for (actor, label) in [
        (key, "key"),
        (
            q.actor(q.grain, Who::Member(&["settlement:create"])),
            "no shared_account:use",
        ),
        (
            q.actor(q.grain, Who::Member(&["shared_account:use"])),
            "no settlement:create",
        ),
    ] {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(PAY)
            .header("content-type", "application/json")
            .body(Body::from(Q::body(title, q.card, 1_000).to_string()))
            .unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let response = q.sharing.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{label}");
    }
    assert_eq!(q.snapshot().await, before);
}

// ---------------------------------------------------------------- AC-11, AC-12

#[sqlx::test(migrations = false)]
async fn qa_ac11_ac12_labels_views_and_the_picker_second_group(pool: PgPool) {
    let q = Q::new(&pool).await;
    let (title, payment) = q.pay(1_000).await;
    let (transaction, receivable) = q.account_ids(&payment).await;
    let settlement = id(&payment["expense"]["settlement_id"]);
    let payable = id(&payment["expense"]["payable_title_id"]);

    // A's statement: the entry says who paid and what for; carries B's name, none of B's ids
    let statement = q.get(q.farm, &format!("/transactions/{transaction}")).await;
    assert_eq!(statement["data"]["origin"], "intercompany");
    assert_eq!(
        statement["data"]["intercompany"]["company_name"],
        "Cerealista Pioneiro"
    );
    assert_eq!(statement["data"]["description"], "Peças do secador");
    // A's titles, list and detail, filtered by origin
    for uri in [
        format!("/titles/{receivable}"),
        format!(
            "/titles?origin=intercompany_receivable&origin_id={}",
            payment["id"].as_str().unwrap()
        ),
        "/titles".to_string(),
        "/transactions".to_string(),
        "/settlements".to_string(),
        "/accounts".to_string(),
        format!("/accounts/{}", q.card),
        PAY.to_string(),
    ] {
        let (status, body) = if uri.starts_with(PAY) {
            q.sharing(q.farm, Who::Owner, Method::GET, &uri, None).await
        } else {
            q.fin(q.farm, Method::GET, &uri, None).await
        };
        assert_eq!(status, StatusCode::OK, "A GET {uri}: {body}");
        absent(
            &body,
            &[
                title.to_string(),
                settlement.to_string(),
                payable.to_string(),
                q.grain.to_string(),
            ],
            &format!("A GET {uri}"),
        );
    }
    let receivable_view = q.get(q.farm, &format!("/titles/{receivable}")).await;
    assert_eq!(
        receivable_view["data"]["counterpart_company_name"],
        "Cerealista Pioneiro"
    );
    assert_eq!(receivable_view["data"]["partner_id"], Value::Null);
    // B reads A's name and the account's name, never A's ids
    for uri in [
        format!("/titles/{title}"),
        format!("/titles/{payable}"),
        "/titles".to_string(),
        "/settlements".to_string(),
        format!("/settlements/{settlement}"),
    ] {
        let body = q.get(q.grain, &uri).await;
        absent(
            &body,
            &[
                transaction.to_string(),
                receivable.to_string(),
                q.farm.to_string(),
                q.card.to_string(),
            ],
            &format!("B GET {uri}"),
        );
    }
    let b_title = q.get(q.grain, &format!("/titles/{title}")).await;
    assert_eq!(
        b_title["data"]["settlements"][0]["intercompany"]["account_name"],
        "Cartão SCVC"
    );
    assert_eq!(
        b_title["data"]["settlements"][0]["intercompany"]["company_name"],
        "Fazenda São Carlos"
    );
    // B cannot read A's account, balance or statement (Q4)
    let (status, _) = q
        .fin(q.grain, Method::GET, &format!("/accounts/{}", q.card), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let accounts = q.get(q.grain, "/accounts").await;
    absent(
        &accounts,
        &[q.card.to_string(), "Cartão SCVC".to_string()],
        "B /accounts",
    );
    let (status, _) = q
        .fin(
            q.grain,
            Method::GET,
            &format!("/transactions/{transaction}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // AC-12: the owner of B (no explicit permission) and a holder of the permission see the group
    for who in [Who::Owner, Who::Member(&["shared_account:use"])] {
        let (status, body) = q
            .sharing(q.grain, who, Method::GET, "/offered-accounts", None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body["data"],
            json!([{ "account_id": q.card, "account_name": "Cartão SCVC", "company_name": "Fazenda São Carlos", "credit_card": false }])
        );
    }
    // a member without it gets 403; A itself sees no offered group (it offers, it does not receive)
    let (status, _) = q
        .sharing(
            q.grain,
            Who::Member(&["settlement:create"]),
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = q
        .sharing(q.farm, Who::Owner, Method::GET, "/offered-accounts", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"], json!([]), "A is not offered anything: {body}");
    // B's own account list is separate from the group: only B's accounts
    let own = q.account(q.grain, "Caixa B", "2026-01-01").await;
    let accounts = q.get(q.grain, "/accounts").await;
    let names: Vec<&str> = accounts["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Caixa B"], "{own}");
}

// ---------------------------------------------------------------- AC-13 and reversal races

#[sqlx::test(migrations = false)]
async fn qa_ac13_two_payments_of_one_installment_give_exactly_one_409_whatever_the_account(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let own = q.account(q.grain, "Caixa B", "2026-01-01").await;
    for round in 0..6 {
        let title = q.payable(1_000).await;
        let version: i64 = sqlx::query_scalar("SELECT version FROM finance.titles WHERE id = $1")
            .bind(title)
            .fetch_one(&pool)
            .await
            .unwrap();
        let mut a = Q::body(title, q.card, 1_000);
        a["version"] = json!(version);
        a["interest"] = json!(0);
        a["discount"] = json!(0);
        let outcomes = if round % 2 == 0 {
            // two shared-account payments
            let (x, y) = tokio::join!(q.pay_body(a.clone()), q.pay_body(a.clone()));
            vec![x, y]
        } else {
            // a shared-account payment against an ordinary settlement with B's own account
            let ordinary = json!({ "title_id": title, "installment_number": 1, "account_id": own,
                "amount": 1_000, "settled_on": "2026-11-11", "version": version });
            let (x, y) = tokio::join!(
                q.pay_body(a.clone()),
                q.fin(q.grain, Method::POST, "/settlements", Some(ordinary))
            );
            vec![x, y]
        };
        let mut statuses: Vec<u16> = outcomes.iter().map(|(s, _)| s.as_u16()).collect();
        statuses.sort_unstable();
        assert_eq!(statuses, [201, 409], "round {round}: {outcomes:?}");
        let loser = outcomes
            .iter()
            .find(|(s, _)| *s == StatusCode::CONFLICT)
            .unwrap();
        assert_eq!(code(&loser.1), "conflict", "{loser:?}");
        assert_eq!(
            q.n(&format!(
                "SELECT settled FROM finance.installments WHERE title_id = '{title}'"
            ))
            .await,
            1_000,
            "round {round}: never above the installment"
        );
        assert_eq!(
            q.n(&format!(
                "SELECT count(*) FROM finance.settlements WHERE title_id = '{title}' AND deleted_at IS NULL"
            ))
            .await,
            1
        );
    }
    // without a version the loser re-reads: the usual 422, never a second settlement
    let title = q.payable(1_000).await;
    let mut a = Q::body(title, q.card, 1_000);
    a["interest"] = json!(0);
    a["discount"] = json!(0);
    let (x, y) = tokio::join!(q.pay_body(a.clone()), q.pay_body(a));
    let mut statuses = [x.0.as_u16(), y.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses[0], 201, "{x:?} {y:?}");
    assert!(statuses[1] == 409 || statuses[1] == 422, "{x:?} {y:?}");
    assert_eq!(
        q.n(&format!(
            "SELECT settled FROM finance.installments WHERE title_id = '{title}'"
        ))
        .await,
        1_000
    );
}

#[sqlx::test(migrations = false)]
async fn qa_ac13_payment_rows_match_live_settlements_after_a_race_storm(pool: PgPool) {
    let q = Q::new(&pool).await;
    for _ in 0..8 {
        let title = q.payable(1_000).await;
        let mut a = Q::body(title, q.card, 1_000);
        a["interest"] = json!(0);
        a["discount"] = json!(0);
        let _ = tokio::join!(q.pay_body(a.clone()), q.pay_body(a.clone()), q.pay_body(a));
    }
    // every live intercompany settlement has exactly one live payment row, one Out, two titles
    let live_settlements = q
        .n("SELECT count(*) FROM finance.settlements WHERE kind = 'intercompany' AND deleted_at IS NULL")
        .await;
    assert_eq!(live_settlements, 8, "exactly one winner per title");
    assert_eq!(
        q.n("SELECT count(*) FROM finance.intercompany_payments WHERE deleted_at IS NULL")
            .await,
        8
    );
    assert_eq!(
        q.n("SELECT count(*) FROM finance.transactions WHERE origin = 'intercompany' AND deleted_at IS NULL").await,
        8
    );
    assert_eq!(
        q.n("SELECT count(*) FROM finance.titles WHERE origin = 'intercompany_payable' AND deleted_at IS NULL").await,
        8
    );
    assert_eq!(
        q.n("SELECT count(*) FROM finance.titles WHERE origin = 'intercompany_receivable' AND deleted_at IS NULL").await,
        8
    );
    assert_eq!(
        q.n("SELECT count(*) FROM finance.settlements s WHERE kind = 'intercompany' AND deleted_at IS NULL
             AND NOT EXISTS (SELECT 1 FROM finance.intercompany_payments p WHERE p.settlement_id = s.id)")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn qa_ac10_ac30_three_reversals_at_once_give_one_204_and_the_rest_404_and_one_clean_state(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    for round in 0..4 {
        let (title, payment) = q.pay(1_000).await;
        let reverser = Who::Member(&["settlement:delete", "shared_account:use"]);
        let (x, y, z) = tokio::join!(
            q.reverse(q.grain, reverser, &payment),
            q.reverse(q.farm, Who::Owner, &payment),
            q.reverse(q.grain, Who::Owner, &payment)
        );
        let mut statuses = [x.0.as_u16(), y.0.as_u16(), z.0.as_u16()];
        statuses.sort_unstable();
        assert_eq!(statuses[0], 204, "round {round}: {x:?} {y:?} {z:?}");
        for (status, body) in [&x, &y, &z] {
            assert!(
                matches!(status.as_u16(), 204 | 404 | 409),
                "round {round}: never a 500 nor 422: {status} {body}"
            );
        }
        assert_eq!(
            statuses.iter().filter(|s| **s == 204).count(),
            1,
            "{x:?} {y:?} {z:?}"
        );
        assert_eq!(
            q.n(&format!(
                "SELECT settled FROM finance.installments WHERE title_id = '{title}'"
            ))
            .await,
            0,
            "the installment is open again"
        );
        assert_eq!(
            q.n(&format!(
                "SELECT count(*) FROM finance.intercompany_payments WHERE id = '{}' AND deleted_at IS NOT NULL",
                payment["id"].as_str().unwrap()
            ))
            .await,
            1
        );
    }
    // after all rounds nothing of the payments is live except B's reopened titles
    assert_eq!(
        q.n("SELECT count(*) FROM finance.settlements WHERE deleted_at IS NULL")
            .await,
        0
    );
    assert_eq!(
        q.n("SELECT count(*) FROM finance.transactions WHERE deleted_at IS NULL")
            .await,
        0
    );
    assert_eq!(
        q.n("SELECT count(*) FROM finance.titles WHERE origin LIKE 'intercompany_%' AND deleted_at IS NULL").await,
        0
    );
    // and a reversed installment can be paid again, from either kind of account
    let (title, payment) = q.pay(700).await;
    assert_eq!(
        q.reverse(q.grain, Who::Owner, &payment).await.0,
        StatusCode::NO_CONTENT
    );
    let (status, body) = q.pay_body(Q::body(title, q.card, 700)).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "pay again after the reversal: {body}"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_ac10_a_reversal_racing_a_new_payment_of_the_same_title_never_leaves_two_live(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    for round in 0..4 {
        let (title, payment) = q.pay(1_000).await;
        let mut again = Q::body(title, q.card, 1_000);
        again["interest"] = json!(0);
        again["discount"] = json!(0);
        let (rev, pay) = tokio::join!(q.reverse(q.grain, Who::Owner, &payment), q.pay_body(again));
        assert_eq!(rev.0, StatusCode::NO_CONTENT, "round {round}: {rev:?}");
        assert!(
            matches!(pay.0.as_u16(), 201 | 409 | 422),
            "round {round}: {pay:?}"
        );
        let live = q
            .n(&format!(
                "SELECT count(*) FROM finance.settlements WHERE title_id = '{title}' AND deleted_at IS NULL"
            ))
            .await;
        let settled = q
            .n(&format!(
                "SELECT settled FROM finance.installments WHERE title_id = '{title}'"
            ))
            .await;
        assert!(
            live <= 1 && settled <= 1_000,
            "round {round}: live {live} settled {settled}"
        );
        assert_eq!(
            live == 1,
            settled == 1_000,
            "round {round}: settled agrees with the live settlements"
        );
    }
}

// ---------------------------------------------------------------- AC-31 live shared owner

#[sqlx::test(migrations = false)]
async fn qa_ac31_the_shared_owner_is_checked_at_each_use_and_a_s_owner_can_always_clean_up(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let (_, p1) = q.pay(1_000).await;
    let title = q.payable(900).await;
    // the pair loses its common owner
    q.owners.disown(q.farm, q.owner);
    let before = q.snapshot().await;
    let (status, body) = q.pay_body(Q::body(title, q.card, 900)).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (422, "account_not_offered"),
        "{body}"
    );
    assert_eq!(q.snapshot().await, before);
    // B cannot reverse either (the paying company's reversal is a use) ...
    let (status, body) = q.reverse(q.grain, Who::Owner, &p1).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (422, "account_not_offered"),
        "{body}"
    );
    assert_eq!(q.snapshot().await, before);
    // ... but a (new) owner of A cleans its own books, no shared-owner check (AC-30)
    let other_owner = Uuid::now_v7();
    q.owners.own(q.farm, other_owner);
    let actor = Actor::user(None, other_owner, q.farm, true, BTreeSet::new());
    let mut request = Request::builder()
        .method(Method::DELETE)
        .uri(format!("{PAY}/{}", p1["id"].as_str().unwrap()))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "reason": "Lançada em duplicidade." }).to_string(),
        ))
        .unwrap();
    request.extensions_mut().insert(actor.caller().clone());
    request.extensions_mut().insert(actor);
    let response = q.sharing.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // ownership returns: payment works again
    q.owners.own(q.farm, q.owner);
    let (status, body) = q.pay_body(Q::body(title, q.card, 900)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test(migrations = false)]
async fn qa_ac30_a_member_of_a_who_is_not_owner_cannot_reverse_even_with_every_permission(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let (_, payment) = q.pay(1_000).await;
    let before = q.snapshot().await;
    let all = Who::Member(&[
        "settlement:create",
        "settlement:delete",
        "shared_account:use",
        "transaction:delete",
        "title:delete",
        "account:delete",
    ]);
    let (status, body) = q.reverse(q.farm, all, &payment).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    // a stranger company gets 404 and no data
    let third = Uuid::now_v7();
    q.owners.company(third, "Agro Terceira");
    q.owners.own(third, q.owner);
    let (status, body) = q.reverse(third, Who::Owner, &payment).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    absent(
        &body,
        &[q.grain.to_string(), q.farm.to_string()],
        "third company",
    );
    assert_eq!(q.snapshot().await, before);
}

// ---------------------------------------------------------------- AC-28: purge, in every order, and the neighbours of the NULL

/// Every read a company has that can touch an inter-company row. None may answer 5xx.
async fn sweep(
    q: &Q,
    company: Uuid,
    payment: &Value,
    titles: &[Uuid],
    transactions: &[Uuid],
    context: &str,
) {
    let mut uris: Vec<String> = vec![
        "/titles".into(),
        "/titles?origin=intercompany_receivable".into(),
        "/titles?origin=intercompany_payable".into(),
        "/titles?kind=receivable&status=open".into(),
        "/titles?receipt=without".into(),
        "/titles?receipt=with".into(),
        "/titles?mismatch=true".into(),
        "/transactions".into(),
        "/settlements".into(),
        "/accounts".into(),
        "/finance/reports/categories".into(),
        "/finance/reports/expenses".into(),
        "/categories".into(),
    ];
    uris.extend(titles.iter().map(|t| format!("/titles/{t}")));
    uris.extend(transactions.iter().map(|t| format!("/transactions/{t}")));
    for uri in &uris {
        let (status, body) = q.fin(company, Method::GET, uri, None).await;
        assert!(
            !status.is_server_error(),
            "{context}: GET {uri} answered {status}: {body}"
        );
    }
    let pid = payment["id"].as_str().unwrap();
    for uri in [
        format!("{PAY}/{pid}"),
        PAY.to_string(),
        format!("{PAY}?side=expense"),
        format!("{PAY}?side=account"),
        format!("{PAY}?from=2026-11-01&to=2026-11-30"),
        format!("{PAY}?per_page=1&page=1"),
        format!("{PAY}?per_page=1&page=2"),
        "/sharing-links".into(),
        "/offered-accounts".into(),
    ] {
        let (status, body) = q
            .sharing(company, Who::Owner, Method::GET, &uri, None)
            .await;
        assert!(
            !status.is_server_error(),
            "{context}: GET {uri} answered {status}: {body}"
        );
    }
    let export = crate::infra::database::export::export_company(&q.pool, company).await;
    assert!(export.is_ok(), "{context}: export {:?}", export.err());
}

#[sqlx::test(migrations = false)]
async fn qa_ac28_neighbours_of_the_null_side_every_read_of_the_survivor_answers_without_a_500(
    pool: PgPool,
) {
    for purged_first in ["expense", "account"] {
        let q = Q::new(&pool).await;
        // three payments: live, reversed (a second one by the other side), and one more live
        let (t1, live) = q.pay(1_000).await;
        let (t2, reversed) = q.pay(2_000).await;
        assert_eq!(
            q.reverse(q.grain, Who::Owner, &reversed).await.0,
            StatusCode::NO_CONTENT
        );
        let (t3, partial) = q.pay(3_000).await;
        let (a_tx1, a_rec1) = q.account_ids(&live).await;
        let (a_tx2, a_rec2) = q.account_ids(&reversed).await;
        let (a_tx3, a_rec3) = q.account_ids(&partial).await;
        let b_titles = vec![
            t1,
            t2,
            t3,
            id(&live["expense"]["payable_title_id"]),
            id(&reversed["expense"]["payable_title_id"]),
            id(&partial["expense"]["payable_title_id"]),
        ];
        let a_titles = vec![a_rec1, a_rec2, a_rec3];
        let a_txs = vec![a_tx1, a_tx2, a_tx3];
        sweep(&q, q.grain, &live, &b_titles, &[], "before purge, B").await;
        sweep(&q, q.farm, &live, &a_titles, &a_txs, "before purge, A").await;

        let (first, survivor) = if purged_first == "expense" {
            (q.grain, q.farm)
        } else {
            (q.farm, q.grain)
        };
        q.purge(first).await;
        let (s_titles, s_txs): (&[Uuid], &[Uuid]) = if survivor == q.farm {
            (&a_titles[..], &a_txs[..])
        } else {
            (&b_titles[..], &[])
        };
        for p in [&live, &reversed, &partial] {
            sweep(
                &q,
                survivor,
                p,
                s_titles,
                s_txs,
                &format!("after {purged_first} purge"),
            )
            .await;
        }
        // the survivor's rows read: other_company_purged, with the other company's name kept
        let (status, view) = q
            .sharing(
                survivor,
                Who::Owner,
                Method::GET,
                &format!("{PAY}/{}", live["id"].as_str().unwrap()),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        assert_eq!(view["data"]["other_company_purged"], true, "{view}");
        let listing = q
            .sharing(survivor, Who::Owner, Method::GET, PAY, None)
            .await
            .1;
        assert_eq!(
            listing["data"].as_array().unwrap().len(),
            3,
            "reversed one included: {listing}"
        );
        // survivor's titles of the pair still read, with the purged company's name
        let generated = if survivor == q.farm {
            s_titles[0]
        } else {
            s_titles[3]
        };
        let detail = q.get(survivor, &format!("/titles/{generated}")).await;
        assert!(
            detail["data"]["counterpart_company_name"].is_string(),
            "counterpart name survives the purge: {detail}"
        );
        // the reversal of a live payment: 422 side purged from either remaining side; reversed: 404
        let (status, body) = q.reverse(survivor, Who::Owner, &live).await;
        assert_eq!(
            (status.as_u16(), code(&body)),
            (422, "intercompany_payment_side_purged"),
            "{body}"
        );
        let (status, _) = q.reverse(survivor, Who::Owner, &reversed).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        // the purged company's id is nowhere in the survivor's reads of the pair
        let all = q
            .sharing(survivor, Who::Owner, Method::GET, PAY, None)
            .await
            .1;
        absent(&all, &[first.to_string()], "survivor list");
        // a new payment toward the purged side's account is refused and nothing is written
        if purged_first == "account" {
            let t = q.payable(500).await;
            let before = q.snapshot().await;
            let (status, body) = q.pay_body(Q::body(t, q.card, 500)).await;
            assert!(matches!(status.as_u16(), 404 | 422), "{status} {body}");
            assert_eq!(q.snapshot().await, before);
        }
        // purging the survivor deletes every payment row, once
        q.purge(survivor).await;
        assert_eq!(
            q.n("SELECT count(*) FROM finance.intercompany_payments")
                .await,
            0
        );
        assert_eq!(q.n("SELECT count(*) FROM finance.settlements").await, 0);
        assert_eq!(q.n("SELECT count(*) FROM finance.transactions").await, 0);
        assert_eq!(q.n("SELECT count(*) FROM finance.titles").await, 0);
        assert_eq!(q.n("SELECT count(*) FROM finance.sharing_links").await, 0);
        assert_eq!(q.n("SELECT count(*) FROM finance.account_offers").await, 0);
    }
}

#[sqlx::test(migrations = false)]
async fn qa_ac28_purging_both_sides_at_once_and_a_payment_racing_a_purge_end_consistent(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let (_, p1) = q.pay(1_000).await;
    let (_, p2) = q.pay(2_000).await;
    assert_eq!(
        q.reverse(q.farm, Who::Owner, &p2).await.0,
        StatusCode::NO_CONTENT
    );
    let _ = tokio::join!(q.purge_raw(q.grain), q.purge_raw(q.farm));
    assert_eq!(
        q.n("SELECT count(*) FROM finance.intercompany_payments")
            .await,
        0
    );
    for p in [&p1, &p2] {
        assert!(p["id"].is_string());
    }
    // a new world: a payment racing the purge of the account's company
    let q = Q::new(&pool).await;
    let title = q.payable(1_000).await;
    let (pay, purge) = tokio::join!(
        q.pay_body(Q::body(title, q.card, 1_000)),
        q.purge_raw(q.farm)
    );
    assert!(purge.is_ok(), "{purge:?}");
    assert!(!pay.0.is_server_error(), "payment racing a purge: {pay:?}");
    // whichever won, no row refers to a company that is gone and no payment row is half-written
    let dangling = q
        .n(&format!(
            "SELECT count(*) FROM finance.intercompany_payments
             WHERE account_company_id = '{}' OR (expense_company_id IS NULL AND account_company_id IS NULL)",
            q.farm
        ))
        .await;
    assert_eq!(dangling, 0, "pay {pay:?}");
    let transactions = q
        .n(&format!(
            "SELECT count(*) FROM finance.transactions WHERE company_id = '{}'",
            q.farm
        ))
        .await;
    assert_eq!(transactions, 0);
    let receivables = q
        .n(&format!(
            "SELECT count(*) FROM finance.titles WHERE company_id = '{}'",
            q.farm
        ))
        .await;
    assert_eq!(receivables, 0);
}

impl Q {
    async fn purge_raw(&self, company: Uuid) -> Result<bool, shared_kernel::RepositoryError> {
        PgCompanyDataRepository::new(self.pool.clone())
            .purge(
                company,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "finance.company.purge",
                    "company",
                    company,
                ),
                &inbox("finance.test"),
            )
            .await
    }
}

// ---------------------------------------------------------------- AC-33 neighbours: hard deletes and edits of the generated rows

#[sqlx::test(migrations = false)]
async fn qa_ac33_neighbours_hard_purges_and_edits_cannot_break_the_pair(pool: PgPool) {
    let q = Q::new(&pool).await;
    let (title, payment) = q.pay(1_000).await;
    let (transaction, receivable) = q.account_ids(&payment).await;
    let payable = id(&payment["expense"]["payable_title_id"]);
    let settlement = id(&payment["expense"]["settlement_id"]);
    let mut before = q.snapshot().await;
    let version = |table: &'static str, row: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
                "SELECT version FROM finance.{table} WHERE id = '{row}'"
            )))
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let cases: Vec<(Uuid, Method, String, Option<Value>)> = vec![
        // hard purges (owner only) of live generated rows and of the paid title
        (
            q.grain,
            Method::POST,
            format!("/titles/{payable}/purge"),
            None,
        ),
        (
            q.farm,
            Method::POST,
            format!("/titles/{receivable}/purge"),
            None,
        ),
        (
            q.grain,
            Method::POST,
            format!("/titles/{title}/purge"),
            None,
        ),
        // edits of the generated titles: amounts, dates, description, installments
        (
            q.grain,
            Method::PATCH,
            format!("/titles/{payable}"),
            Some(json!({ "description": "outro" })),
        ),
        (
            q.farm,
            Method::PATCH,
            format!("/titles/{receivable}"),
            Some(json!({ "description": "outro" })),
        ),
        (
            q.farm,
            Method::PATCH,
            format!("/titles/{receivable}"),
            Some(json!({ "installments": [{ "due_on": "2026-12-01", "amount": 1 }] })),
        ),
        (
            q.grain,
            Method::PATCH,
            format!("/titles/{payable}"),
            Some(json!({ "installments": [{ "due_on": "2026-12-01", "amount": 1 }] })),
        ),
        // the paid title: shrink the installment under what was settled
        (
            q.grain,
            Method::PATCH,
            format!("/titles/{title}"),
            Some(json!({ "installments": [{ "due_on": "2026-12-01", "amount": 10 }] })),
        ),
        (
            q.grain,
            Method::PATCH,
            format!("/titles/{title}"),
            Some(json!({ "category_id": Uuid::now_v7() })),
        ),
        // the account of the payment: remove / purge / edit it
        (
            q.farm,
            Method::DELETE,
            format!("/accounts/{}", q.card),
            None,
        ),
        (
            q.farm,
            Method::POST,
            format!("/accounts/{}/purge", q.card),
            None,
        ),
        (
            q.farm,
            Method::PATCH,
            format!("/accounts/{}", q.card),
            Some(json!({ "opening_on": "2026-12-31" })),
        ),
        // the settlement and the transaction by the generic routes
        (
            q.grain,
            Method::PATCH,
            format!("/settlements/{settlement}"),
            Some(json!({ "settled_on": "2026-11-05" })),
        ),
        (
            q.farm,
            Method::POST,
            format!("/transactions/{transaction}/purge"),
            None,
        ),
        (
            q.farm,
            Method::PATCH,
            format!("/transactions/{transaction}"),
            Some(
                json!({ "version": version("transactions", transaction).await, "description": "x" }),
            ),
        ),
    ];
    for (company, method, uri, body) in cases {
        let (status, response) = q.fin(company, method.clone(), &uri, body.clone()).await;
        assert!(
            !status.is_server_error(),
            "{method} {uri} {body:?}: {status} {response}"
        );
        let after = q.snapshot().await;
        // a refusal must leave everything as it was; an accepted harmless edit may bump versions
        if !status.is_success() {
            assert_eq!(
                after, before,
                "{method} {uri}: refused ({status}) but changed state"
            );
        } else {
            // accepted: it must not have broken the pair or the totals
            eprintln!("QA-NOTE accepted: {method} {uri} {body:?} -> {status}");
            before = after;
        }
    }
    // the pair is intact and reversible whatever was tried
    let (status, body) = q.reverse(q.grain, Who::Owner, &payment).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "reversal after the neighbour attempts: {body}"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_ac10_after_the_reversal_the_generated_rows_can_be_purged_without_breaking_the_payment_reads(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let (title, payment) = q.pay(1_000).await;
    let (transaction, receivable) = q.account_ids(&payment).await;
    let payable = id(&payment["expense"]["payable_title_id"]);
    assert_eq!(
        q.reverse(q.grain, Who::Owner, &payment).await.0,
        StatusCode::NO_CONTENT
    );
    for (company, uri) in [
        (q.grain, format!("/titles/{payable}/purge")),
        (q.farm, format!("/titles/{receivable}/purge")),
        (q.farm, format!("/transactions/{transaction}/purge")),
    ] {
        let (status, body) = q.fin(company, Method::POST, &uri, None).await;
        assert!(!status.is_server_error(), "{uri}: {status} {body}");
    }
    for company in [q.grain, q.farm] {
        let (status, body) = q
            .sharing(
                company,
                Who::Owner,
                Method::GET,
                &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
                None,
            )
            .await;
        assert!(
            !status.is_server_error(),
            "get after purge of the generated rows: {status} {body}"
        );
        let (status, body) = q.sharing(company, Who::Owner, Method::GET, PAY, None).await;
        assert!(
            !status.is_server_error(),
            "list after purge of the generated rows: {status} {body}"
        );
    }
    let (status, body) = q
        .fin(q.grain, Method::GET, &format!("/titles/{title}"), None)
        .await;
    assert!(!status.is_server_error(), "{status} {body}");
}

// ---------------------------------------------------------------- AC-36 / AC-37 counts (receipt indicators)

#[sqlx::test(migrations = false)]
async fn qa_ac36_ac37_the_indicators_count_b_s_intercompany_settlement_and_never_a(pool: PgPool) {
    let q = Q::new(&pool).await;
    let (title, payment) = q.pay(1_000).await;
    let (_, receivable) = q.account_ids(&payment).await;
    let settlement = id(&payment["expense"]["settlement_id"]);
    // before any receipt: B's title is missing a receipt; A's receivable is not (A has no settlement)
    let b = q.get(q.grain, &format!("/titles/{title}")).await;
    assert_eq!(b["data"]["indicators"]["missing_receipt"], true, "{b}");
    let a = q.get(q.farm, &format!("/titles/{receivable}")).await;
    assert_eq!(a["data"]["indicators"]["missing_receipt"], false, "{a}");
    let without = q.get(q.grain, "/titles?receipt=without").await;
    assert!(without.to_string().contains(&title.to_string()));
    let a_without = q.get(q.farm, "/titles?receipt=without").await;
    assert!(
        !a_without.to_string().contains(&receivable.to_string()),
        "{a_without}"
    );
    // the views the reports use agree with the router
    let in_view: i64 = q
        .n(&format!(
            "SELECT count(*) FROM finance.titles_missing_receipt WHERE title_id = '{title}'"
        ))
        .await;
    assert_eq!(in_view, 1);
    let _ = settlement;
}

// ---------------------------------------------------------------- Delta 10: a refused date writes nothing; B without a name

#[sqlx::test(migrations = false)]
async fn qa_delta10_the_opening_date_refusal_is_last_and_a_valid_date_on_the_same_request_pays(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let late = q.account(q.farm, "Conta nova A", "2026-12-15").await;
    q.offer(late).await;
    let title = q.payable(1_000).await;
    let before = q.snapshot().await;
    // the date is the only fault: 422 invalid on settled_on, no write, no audit, no outbox event
    let (status, body) = q.pay_body(Q::body(title, late, 1_000)).await;
    assert_eq!((status.as_u16(), code(&body)), (422, "invalid"), "{body}");
    assert_eq!(
        body["error"]["field"].as_str().unwrap_or("settled_on"),
        "settled_on",
        "{body}"
    );
    assert_eq!(
        q.snapshot().await,
        before,
        "a refused date writes nothing (outbox included)"
    );
    // the version of the title is untouched: the same request with a good date still works on it
    let mut ok = Q::body(title, late, 1_000);
    ok["settled_on"] = json!("2026-12-15");
    let (status, body) = q.pay_body(ok).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    // no bisection: with a stale version the answer is 409 whatever the date
    let t2 = q.payable(1_000).await;
    for day in ["2026-01-01", "2026-12-30", "2026-12-31", "2027-01-01"] {
        let mut b = Q::body(t2, late, 1_000);
        b["settled_on"] = json!(day);
        b["version"] = json!(999);
        let (status, body) = q.pay_body(b).await;
        assert_eq!(status, StatusCode::CONFLICT, "{day}: {body}");
    }
}

#[sqlx::test(migrations = false)]
async fn qa_delta10_a_paying_company_without_a_name_is_a_500_internal_and_writes_nothing(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let title = q.payable(1_000).await;
    q.owners.forget_name(q.grain);
    let before = q.snapshot().await;
    let (status, body) = q.pay_body(Q::body(title, q.card, 1_000)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(code(&body), "internal", "{body}");
    absent(
        &body,
        &[
            q.farm.to_string(),
            q.grain.to_string(),
            "Fazenda São Carlos".into(),
        ],
        "500 body",
    );
    assert_eq!(q.snapshot().await, before);
    // while A without a name is a removed company: 422 account_not_offered (AC-6), nothing written
    q.owners.company(q.grain, "Cerealista Pioneiro");
    q.owners.remove_company(q.farm);
    let before = q.snapshot().await;
    let (status, body) = q.pay_body(Q::body(title, q.card, 1_000)).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (422, "account_not_offered"),
        "{body}"
    );
    assert_eq!(q.snapshot().await, before);
}

// ---------------------------------------------------------------- migrations: down/up/down/up on a database with and without data

const M190_UP: &str =
    include_str!("../../../migrations/20261111190000_add_intercompany_payments_catalog.up.sql");
const M190_DOWN: &str =
    include_str!("../../../migrations/20261111190000_add_intercompany_payments_catalog.down.sql");
const M200_UP: &str =
    include_str!("../../../migrations/20261111200000_validate_intercompany_checks.up.sql");
const M200_DOWN: &str =
    include_str!("../../../migrations/20261111200000_validate_intercompany_checks.down.sql");
const M210_UP: &str =
    include_str!("../../../migrations/20261111210000_count_intercompany_receipts.up.sql");
const M210_DOWN: &str =
    include_str!("../../../migrations/20261111210000_count_intercompany_receipts.down.sql");

/// Every catalog object the three migrations touch, as text.
async fn fingerprint(pool: &PgPool) -> Vec<String> {
    let mut out: Vec<String> = sqlx::query_scalar(
        "SELECT c.conrelid::regclass::text || ' ' || c.conname || ' ' || pg_get_constraintdef(c.oid) || ' ' || c.convalidated
         FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace
         WHERE n.nspname = 'finance' AND c.contype = 'c'
           AND c.conrelid::regclass::text IN ('finance.settlements','finance.transactions','finance.titles','finance.categories','finance.intercompany_payments')
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    out.extend(
        sqlx::query_scalar::<_, String>(
            "SELECT schemaname || '.' || indexname || ' ' || indexdef FROM pg_indexes
             WHERE schemaname = 'finance' AND tablename IN ('settlements','intercompany_payments','titles','transactions')
             ORDER BY 1",
        )
        .fetch_all(pool)
        .await
        .unwrap(),
    );
    out.extend(
        sqlx::query_scalar::<_, String>(
            "SELECT viewname || ' ' || definition FROM pg_views WHERE schemaname = 'finance' ORDER BY 1",
        )
        .fetch_all(pool)
        .await
        .unwrap(),
    );
    out
}

async fn raw(pool: &PgPool, sql: &str) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .map(|_| ())
}

#[sqlx::test(migrations = false)]
async fn qa_migrations_down_up_down_up_restore_the_catalog_exactly_and_refuse_over_data(
    pool: PgPool,
) {
    migrate(&pool).await;
    crate::infra::database::testing::revert_latest(&pool).await;
    raw(
        &pool,
        include_str!(
            "../../../migrations/20261125100200_add_service_statement_title_origin.down.sql"
        ),
    )
    .await
    .unwrap();
    let full = fingerprint(&pool).await;
    // down in reverse order, then up again, twice
    raw(&pool, M210_DOWN).await.unwrap();
    let after210 = fingerprint(&pool).await;
    assert_ne!(after210, full, "the receipts migration changes views");
    raw(&pool, M200_DOWN).await.unwrap();
    raw(&pool, M190_DOWN).await.unwrap();
    let base = fingerprint(&pool).await;
    assert_ne!(base, full);
    assert!(
        !base.iter().any(|l| l.contains("intercompany")),
        "after the downs nothing names intercompany: {:?}",
        base.iter()
            .filter(|l| l.contains("intercompany"))
            .collect::<Vec<_>>()
    );
    for round in 0..2 {
        raw(&pool, M190_UP).await.unwrap();
        raw(&pool, M200_UP).await.unwrap();
        raw(&pool, M210_UP).await.unwrap();
        assert_eq!(
            fingerprint(&pool).await,
            full,
            "round {round}: up restores the catalog"
        );
        raw(&pool, M210_DOWN).await.unwrap();
        raw(&pool, M200_DOWN).await.unwrap();
        raw(&pool, M190_DOWN).await.unwrap();
        assert_eq!(
            fingerprint(&pool).await,
            base,
            "round {round}: down restores the base"
        );
    }
    raw(&pool, M190_UP).await.unwrap();
    raw(&pool, M200_UP).await.unwrap();
    raw(&pool, M210_UP).await.unwrap();
    assert_eq!(fingerprint(&pool).await, full);
    // the ups are not re-runnable over themselves (guards)
    assert!(
        raw(&pool, M210_UP).await.is_err(),
        "210 up twice must refuse"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_migrations_down_over_real_payments_refuses_and_changes_nothing(pool: PgPool) {
    let q = Q::new(&pool).await;
    let (_, payment) = q.pay(1_000).await;
    let (_, p2) = q.pay(500).await;
    assert_eq!(
        q.reverse(q.grain, Who::Owner, &p2).await.0,
        StatusCode::NO_CONTENT
    );
    let full = fingerprint(&pool).await;
    let rows = q.snapshot().await;
    crate::infra::database::testing::revert_latest(&pool).await;
    // 210 down is allowed over data? it only rewrites views; 190 down must refuse while rows exist
    let _ = raw(&pool, M210_DOWN).await;
    let _ = raw(&pool, M200_DOWN).await;
    let refused = raw(&pool, M190_DOWN).await;
    assert!(refused.is_err(), "190 down over real payments must refuse");
    assert_eq!(q.snapshot().await, rows, "no row changed");
    // put 200/210 back and the catalog is as before; the payment still reads
    raw(&pool, M200_UP).await.unwrap();
    raw(&pool, M210_UP).await.unwrap();
    crate::infra::database::testing::reapply_latest(&pool).await;
    assert_eq!(fingerprint(&pool).await, full);
    let (status, _) = q
        .sharing(
            q.grain,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

// ---- Delta a5221203 (F-1): the key's single owner, #78 alone, and the unreleased int-78 state ----

const OLD_180000_UP: &str = include_str!("../database/fixtures/qa/20261111180000_int78_old.up.sql");

async fn key_def(pool: &PgPool) -> Option<String> {
    sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint
         WHERE conrelid = 'finance.accounts'::regclass AND conname = 'accounts_id_company_key'",
    )
    .fetch_optional(pool)
    .await
    .unwrap()
}

async fn table_exists(pool: &PgPool, name: &str) -> bool {
    sqlx::query_scalar::<_, bool>("SELECT to_regclass($1) IS NOT NULL")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Everything on `finance.accounts` the key could disturb (constraints, indexes), as text.
async fn accounts_catalog(pool: &PgPool) -> Vec<String> {
    let mut out: Vec<String> = sqlx::query_scalar(
        "SELECT conname || ' ' || pg_get_constraintdef(oid) || ' ' || convalidated FROM pg_constraint
         WHERE conrelid = 'finance.accounts'::regclass ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    out.extend(
        sqlx::query_scalar::<_, String>(
            "SELECT indexdef FROM pg_indexes WHERE schemaname='finance' AND tablename='accounts' ORDER BY 1",
        )
        .fetch_all(pool)
        .await
        .unwrap(),
    );
    out
}

#[sqlx::test(migrations = false)]
async fn qa_delta_a5221203_key_exists_after_180000_and_through_every_down_until_its_own(
    pool: PgPool,
) {
    migrate(&pool).await;
    let migrator = sqlx::migrate!();
    let before = |version: i64| {
        migrator
            .migrations
            .iter()
            .map(|m| m.version)
            .filter(|v| *v < version)
            .max()
            .unwrap()
    };
    let key = Some("UNIQUE (id, company_id)".to_string());
    let full_catalog = accounts_catalog(&pool).await;
    let full_finger = fingerprint(&pool).await;
    assert_eq!(
        key_def(&pool).await,
        key,
        "after 180000 (and the rest) the key exists"
    );
    for round in 0..2 {
        // 210, 200, 190, then S1-A (180000) itself: the key stays at every step
        for v in [
            20261111210000_i64,
            20261111200000,
            20261111190000,
            20261111180000,
        ] {
            migrator.undo(&pool, before(v)).await.unwrap();
            assert_eq!(
                key_def(&pool).await,
                key,
                "round {round}: key after the down of {v}"
            );
        }
        assert!(
            !table_exists(&pool, "finance.sharing_links").await,
            "round {round}"
        );
        assert!(
            !table_exists(&pool, "finance.account_offers").await,
            "round {round}"
        );
        // the card-account migration (170000) too; the key is still there
        migrator.undo(&pool, before(20261111170000)).await.unwrap();
        assert_eq!(
            key_def(&pool).await,
            key,
            "round {round}: key after the card down"
        );
        // only its own down drops it
        migrator.undo(&pool, before(20261110140000)).await.unwrap();
        assert_eq!(
            key_def(&pool).await,
            None,
            "round {round}: its own down drops it"
        );
        migrator.run(&pool).await.unwrap();
        assert_eq!(key_def(&pool).await, key, "round {round}: up again");
        assert_eq!(accounts_catalog(&pool).await, full_catalog, "round {round}");
        assert_eq!(fingerprint(&pool).await, full_finger, "round {round}");
        assert!(table_exists(&pool, "finance.sharing_links").await);
    }
    // S1-A's own up neither adds nor needs to add the key: with the key present it applies cleanly,
    // and its down over empty tables leaves the key (checked above); with real offers it refuses.
}

#[sqlx::test(migrations = false)]
async fn qa_delta_a5221203_an_int78_database_with_the_old_180000_is_refused_by_checksum_and_untouched(
    pool: PgPool,
) {
    migrate(&pool).await;
    // Rebuild the int-78 @ 1aa5cf2c state: no 140000 row (that migration did not exist), the OLD
    // 180000 (which added the key itself) recorded with its old checksum.
    sqlx::query("DELETE FROM finance._sqlx_migrations WHERE version = 20261110140000")
        .execute(&pool)
        .await
        .unwrap();
    let updated = sqlx::query(
        "UPDATE finance._sqlx_migrations SET checksum = sha384(convert_to($1, 'UTF8')) WHERE version = 20261111180000",
    )
    .bind(OLD_180000_UP)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(updated.rows_affected(), 1);
    let rows_before: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT version, checksum FROM finance._sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    let catalog_before = accounts_catalog(&pool).await;
    let finger_before = fingerprint(&pool).await;

    let err = crate::migrate(&pool).await.expect_err("must refuse");
    let text = err.to_string();
    assert!(
        text.contains("20261111180000"),
        "names the edited migration: {text}"
    );
    assert!(
        matches!(&err, sqlx::Error::Migrate(m) if matches!(**m, sqlx::migrate::MigrateError::VersionMismatch(20261111180000))),
        "expected VersionMismatch(20261111180000), got {err:?}"
    );
    // sqlx 0.9 applies pending migrations in order and checks each applied one as it reaches it:
    // 140000 (pending in this state) may run before the refusal at 180000. It is idempotent and
    // accepts the existing key; nothing else may change and 180000 keeps its old checksum.
    let rows_after: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT version, checksum FROM finance._sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    let added: Vec<i64> = rows_after
        .iter()
        .filter(|r| !rows_before.iter().any(|b| b.0 == r.0))
        .map(|r| r.0)
        .collect();
    println!("int-78 refusal: versions recorded by the refused run: {added:?}");
    assert!(
        added.is_empty() || added == [20261110140000],
        "only the neutral key migration may have run: {added:?}"
    );
    assert!(
        rows_before.iter().all(|b| rows_after.contains(b)),
        "old rows untouched"
    );
    assert_eq!(accounts_catalog(&pool).await, catalog_before);
    assert_eq!(fingerprint(&pool).await, finger_before);
    assert_eq!(
        key_def(&pool).await.as_deref(),
        Some("UNIQUE (id, company_id)")
    );
    println!("int-78 refusal: {text}");
}

#[sqlx::test(migrations = false)]
async fn a_payment_from_a_removed_account_is_reversed_by_neither_side_until_the_restore(
    pool: PgPool,
) {
    let q = Q::new(&pool).await;
    let (_, by_b) = q.pay(1_000).await;
    let (_, by_a) = q.pay(1_000).await;
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(q.card)
        .execute(&pool)
        .await
        .unwrap();
    let before = q.snapshot().await;

    let (status, body) = q.reverse(q.grain, Who::Owner, &by_b).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "invalid");
    assert_eq!(
        body["error"]["message"],
        "A conta usada neste pagamento, da companhia Fazenda São Carlos, foi removida. Para desfazer, a Fazenda São Carlos precisa restaurar a conta antes."
    );
    absent(&body, &["Cartão SCVC".to_string()], "B");
    let (status, body) = q.reverse(q.farm, Who::Owner, &by_a).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        body["error"]["message"],
        "A conta Cartão SCVC foi removida. Para desfazer este lançamento, restaure a conta antes."
    );
    assert_eq!(q.snapshot().await, before);

    sqlx::query("UPDATE finance.accounts SET deleted_at = NULL, restored_at = now() WHERE id = $1")
        .bind(q.card)
        .execute(&pool)
        .await
        .unwrap();
    for (company, payment) in [(q.grain, &by_b), (q.farm, &by_a)] {
        let (status, body) = q.reverse(company, Who::Owner, payment).await;
        assert!(status.is_success(), "{status} {body}");
    }
}
