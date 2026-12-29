//! ADR 0025 S1-B at the router, on Postgres: the payment with another company's offered account,
//! its reversal from either side, the refusals in their bound order, the indirect paths, the
//! labels, the reports, the races and the purges.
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

use super::{documents_router, router, sharing_router, sharing_router_offering_credit};
use crate::application::ports::fakes::fiscal_note_directory::FakeFiscalNoteDirectory;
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
use crate::application::repositories::traits::credit_card_repository::CreditCardLock;
use crate::application::repositories::traits::unit_of_work::{
    Changes, OfferUse, Stored, UnitOfWork,
};
use crate::application::usecases::fixtures::{date, inbox};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::repositories;
use crate::infra::database::testing::migrate;
use crate::infra::database::unit_of_work::PgUnitOfWork;

mod credit_card;
mod export;
mod not_charged;
mod removal;

const NOT_OFFERED: &str = "Esta conta não está disponível para esta companhia.";
const PAY: &str = "/intercompany-payments";

/// The body every reversal of a payment needs.
fn reversal() -> Option<Value> {
    Some(json!({ "reason": "Lançada em duplicidade." }))
}

#[derive(Clone, Copy)]
enum Who<'a> {
    Owner,
    Member(&'a [&'a str]),
    Key,
}

const PAYER: Who<'static> = Who::Member(&["settlement:create", "shared_account:use"]);
const REVERSER: Who<'static> = Who::Member(&["settlement:delete", "shared_account:use"]);

struct Api {
    pool: PgPool,
    sharing: Router,
    finance: Router,
    docs: Router,
    owners: Arc<FakeOwnerDirectory>,
    /// B, the expense's company.
    grain: Uuid,
    /// A, the account's company.
    farm: Uuid,
    third: Uuid,
    owner: Uuid,
    card: Uuid,
    link: Uuid,
}

/// What a refusal must leave untouched, in both companies.
#[derive(Debug, PartialEq, Eq)]
struct Rows {
    settlements: i64,
    live_settlements: i64,
    transactions: i64,
    live_transactions: i64,
    titles: i64,
    live_titles: i64,
    settled: i64,
    payments: i64,
    reversed: i64,
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let owners = Arc::new(FakeOwnerDirectory::default());
        let (grain, farm, third, owner) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        owners.company(grain, "Cerealista Pioneiro");
        owners.company(farm, "Fazenda São Carlos");
        owners.company(third, "Agro Terceira");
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
        let docs = documents_router(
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
            Arc::new(FakeFiscalNoteDirectory::default()),
            shared_kernel::nfe::TrustAnchors::empty(),
        );
        let mut api = Self {
            pool: pool.clone(),
            sharing: sharing_router_offering_credit(pool.clone(), owners.clone()),
            finance,
            docs,
            owners,
            grain,
            farm,
            third,
            owner,
            card: Uuid::nil(),
            link: Uuid::nil(),
        };
        api.card = api.account(farm, "Cartão SCVC", "2026-01-01").await;
        let (status, body) = api
            .call(
                grain,
                Who::Owner,
                Method::POST,
                "/sharing-links",
                Some(json!({ "company_id": farm })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        api.link = body["data"]["id"].as_str().unwrap().parse().unwrap();
        api.offer(api.card).await;
        api
    }

    fn actor(&self, company_id: Uuid, who: Who<'_>) -> Actor {
        match who {
            Who::Owner => Actor::user(None, self.owner, company_id, true, BTreeSet::new()),
            Who::Member(granted) => Actor::user(
                None,
                Uuid::now_v7(),
                company_id,
                false,
                granted.iter().map(|p| p.to_string()).collect(),
            ),
            Who::Key => Actor::integration(
                None,
                Uuid::now_v7(),
                company_id,
                [
                    "settlement:create".to_string(),
                    "settlement:delete".to_string(),
                    "shared_account:use".to_string(),
                ]
                .into(),
            ),
        }
    }

    async fn send(
        &self,
        router: &Router,
        company_id: Uuid,
        who: Who<'_>,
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
        let actor = self.actor(company_id, who);
        let extensions = request.extensions_mut();
        extensions.insert(actor.caller().clone());
        extensions.insert(actor);
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn call(
        &self,
        company_id: Uuid,
        who: Who<'_>,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(&self.sharing, company_id, who, method, uri, body)
            .await
    }

    async fn finance(
        &self,
        company_id: Uuid,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(&self.finance, company_id, Who::Owner, method, uri, body)
            .await
    }

    async fn read(&self, company_id: Uuid, uri: &str) -> Value {
        let (status, body) = self.finance(company_id, Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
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

    async fn account(&self, company_id: Uuid, name: &str, opening_on: &str) -> Uuid {
        let account = Account::new(
            company_id,
            name,
            AccountKind::Card,
            None,
            0,
            date(opening_on),
        )
        .unwrap();
        let mut changes = Self::audited();
        changes.accounts.push(Stored::New(account.clone()));
        self.commit(changes).await;
        account.id()
    }

    async fn title(&self, company_id: Uuid, kind: TitleKind, amount: i64) -> Uuid {
        let category_kind = match kind {
            TitleKind::Payable => CategoryKind::Expense,
            TitleKind::Receivable => CategoryKind::Income,
        };
        let category = Category::new(
            company_id,
            &format!("Peças {}", Uuid::now_v7()),
            category_kind,
        )
        .unwrap();
        let title = Title::new(TitleDraft {
            company_id,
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
        self.title(self.grain, TitleKind::Payable, amount).await
    }

    async fn offer(&self, account_id: Uuid) {
        let (status, body) = self
            .call(
                self.farm,
                Who::Owner,
                Method::POST,
                &format!("/sharing-links/{}/offers", self.link),
                Some(json!({ "account_id": account_id })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    fn body(title_id: Uuid, account_id: Uuid, amount: i64) -> Value {
        json!({
            "title_id": title_id,
            "installment_number": 1,
            "account_id": account_id,
            "amount": amount,
            "interest": 50,
            "discount": 20,
            "settled_on": "2026-11-11",
        })
    }

    async fn pay_as(&self, who: Who<'_>, body: Value) -> (StatusCode, Value) {
        self.call(self.grain, who, Method::POST, PAY, Some(body))
            .await
    }

    async fn pay(&self, amount: i64) -> (Uuid, Value) {
        let title = self.payable(amount).await;
        let (status, body) = self
            .pay_as(PAYER, Self::body(title, self.card, amount))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        (title, body["data"].clone())
    }

    async fn reverse(&self, company_id: Uuid, who: Who<'_>, id: &Value) -> (StatusCode, Value) {
        self.call(
            company_id,
            who,
            Method::DELETE,
            &format!("{PAY}/{}", id.as_str().unwrap()),
            reversal(),
        )
        .await
    }

    async fn scalar(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn rows(&self) -> Rows {
        Rows {
            settlements: self.scalar("SELECT count(*) FROM finance.settlements").await,
            live_settlements: self
                .scalar("SELECT count(*) FROM finance.settlements WHERE deleted_at IS NULL")
                .await,
            transactions: self.scalar("SELECT count(*) FROM finance.transactions").await,
            live_transactions: self
                .scalar("SELECT count(*) FROM finance.transactions WHERE deleted_at IS NULL")
                .await,
            titles: self.scalar("SELECT count(*) FROM finance.titles").await,
            live_titles: self
                .scalar("SELECT count(*) FROM finance.titles WHERE deleted_at IS NULL")
                .await,
            settled: self
                .scalar("SELECT COALESCE(SUM(settled), 0)::bigint FROM finance.installments")
                .await,
            payments: self
                .scalar("SELECT count(*) FROM finance.intercompany_payments")
                .await,
            reversed: self
                .scalar(
                    "SELECT count(*) FROM finance.intercompany_payments WHERE deleted_at IS NOT NULL",
                )
                .await,
        }
    }

    async fn balance(&self, account_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE WHEN direction = 'in' THEN amount ELSE -amount END), 0)::bigint
             FROM finance.transactions WHERE account_id = $1 AND deleted_at IS NULL",
        )
        .bind(account_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn audits(&self, action: &str) -> Vec<Value> {
        let rows: Vec<Value> = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed' ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .filter(|payload| payload["action"] == action)
            .collect()
    }

    async fn purge(&self, company_id: Uuid) {
        let purged = PgCompanyDataRepository::new(self.pool.clone())
            .purge(
                company_id,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "finance.company.purge",
                    "company",
                    company_id,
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

fn assert_absent(body: &Value, ids: &[Uuid], context: &str) {
    let text = body.to_string();
    for id in ids {
        assert!(!text.contains(&id.to_string()), "{context}: {id} in {text}");
    }
}

#[sqlx::test(migrations = false)]
async fn ac4_one_commit_writes_the_settlement_and_payable_in_b_and_the_out_and_receivable_in_a(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;

    assert_eq!(payment["side"], "expense");
    assert_eq!(payment["other_company_name"], "Fazenda São Carlos");
    assert_eq!(payment["account_name"], "Cartão SCVC");
    assert_eq!(payment["description"], "Peças do secador");
    assert_eq!(
        (
            &payment["amount"],
            &payment["interest"],
            &payment["discount"]
        ),
        (&json!(1_000), &json!(50), &json!(20))
    );
    assert_eq!(payment["net"], 1_030);
    assert_eq!(payment["expense"]["title_id"], title.to_string());
    assert_eq!(payment["account"], Value::Null);
    assert_eq!(payment["reversed"], false);
    assert_eq!(payment["other_company_purged"], false);

    let expense_title = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(expense_title["data"]["settled_amount"], 1_000);
    let payable_id = id(&payment["expense"]["payable_title_id"]);
    let payable = api.read(api.grain, &format!("/titles/{payable_id}")).await;
    assert_eq!(payable["data"]["kind"], "payable");
    assert_eq!(payable["data"]["origin"], "intercompany_payable");
    assert_eq!(payable["data"]["partner_id"], Value::Null);
    assert_eq!(payable["data"]["amount"], 1_030);
    assert_eq!(payable["data"]["status"], "open");
    assert_eq!(payable["data"]["next_due_on"], "2026-11-11");
    assert_eq!(
        payable["data"]["category_name"],
        "Acerto entre companhias (a pagar)"
    );

    let (status, account_view) = api
        .call(
            api.farm,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let account_view = &account_view["data"];
    let receivable_id = id(&account_view["account"]["receivable_title_id"]);
    let transaction_id = id(&account_view["account"]["transaction_id"]);
    let receivable = api
        .read(api.farm, &format!("/titles/{receivable_id}"))
        .await;
    assert_eq!(receivable["data"]["kind"], "receivable");
    assert_eq!(receivable["data"]["origin"], "intercompany_receivable");
    assert_eq!(receivable["data"]["partner_id"], Value::Null);
    assert_eq!(receivable["data"]["amount"], 1_030);
    assert_eq!(
        receivable["data"]["category_name"],
        "Acerto entre companhias (a receber)"
    );
    assert_eq!(api.balance(api.card).await, -1_030);
    let transaction: (Uuid, String, i64, String) = sqlx::query_as(
        "SELECT company_id, direction, amount, origin FROM finance.transactions WHERE id = $1",
    )
    .bind(transaction_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        transaction,
        (
            api.farm,
            "out".to_string(),
            1_030,
            "intercompany".to_string()
        )
    );
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.categories WHERE system_key LIKE 'intercompany%'")
            .await,
        2
    );
}

#[sqlx::test(migrations = false)]
async fn ac11_each_company_reads_its_view_with_the_other_by_name_and_none_of_its_ids(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let payment_id = payment["id"].as_str().unwrap();
    let settlement_id = id(&payment["expense"]["settlement_id"]);
    let payable_id = id(&payment["expense"]["payable_title_id"]);
    let (_, account_view) = api
        .call(
            api.farm,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{payment_id}"),
            None,
        )
        .await;
    let account_view = account_view["data"].clone();
    let transaction_id = id(&account_view["account"]["transaction_id"]);
    let receivable_id = id(&account_view["account"]["receivable_title_id"]);

    assert_eq!(account_view["side"], "account");
    assert_eq!(account_view["other_company_name"], "Cerealista Pioneiro");
    assert_eq!(account_view["description"], "Peças do secador");
    assert_eq!(account_view["net"], 1_030);
    assert_eq!(
        (
            &account_view["amount"],
            &account_view["interest"],
            &account_view["discount"]
        ),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    assert_eq!(account_view["expense"], Value::Null);
    assert_absent(
        &account_view,
        &[title, settlement_id, payable_id, api.grain],
        "A's view",
    );
    assert_absent(
        &payment,
        &[transaction_id, receivable_id, api.farm],
        "B's view",
    );

    let statement = api
        .read(api.farm, &format!("/transactions?account_id={}", api.card))
        .await;
    let line = &statement["data"][0];
    assert_eq!(line["origin"], "intercompany");
    assert_eq!(line["description"], "Peças do secador");
    assert_eq!(
        line["intercompany"],
        json!({ "payment_id": payment_id, "company_name": "Cerealista Pioneiro", "refund_id": null })
    );
    assert_absent(&statement, &[title, settlement_id], "A's statement");

    let expense_title = api.read(api.grain, &format!("/titles/{title}")).await;
    let settlement = &expense_title["data"]["settlements"][0];
    assert_eq!(settlement["kind"], "intercompany");
    assert_eq!(settlement["account_id"], Value::Null);
    assert_eq!(
        settlement["intercompany"],
        json!({ "payment_id": payment_id, "account_name": "Cartão SCVC", "company_name": "Fazenda São Carlos" })
    );
    let settlements = api.read(api.grain, "/settlements").await;
    assert_eq!(
        settlements["data"][0]["intercompany"],
        settlement["intercompany"]
    );
    assert_absent(&settlements, &[transaction_id, api.card], "B's settlements");

    let payable = api.read(api.grain, &format!("/titles/{payable_id}")).await;
    assert_eq!(
        payable["data"]["counterpart_company_name"],
        "Fazenda São Carlos"
    );
    let receivable = api
        .read(api.farm, &format!("/titles/{receivable_id}"))
        .await;
    assert_eq!(
        receivable["data"]["counterpart_company_name"],
        "Cerealista Pioneiro"
    );
    let receivables = api.read(api.farm, "/titles?kind=receivable").await;
    assert_eq!(receivables["data"][0]["id"], receivable_id.to_string());
    assert_eq!(receivables["data"][0]["partner_name"], Value::Null);

    for uri in [
        format!("/transactions?account_id={}", api.card),
        format!("/settlements?account_id={}", api.card),
        format!("/accounts/{}", api.card),
    ] {
        let (status, body) = api.finance(api.grain, Method::GET, &uri, None).await;
        assert!(
            status == StatusCode::NOT_FOUND || body["data"].as_array().is_some_and(Vec::is_empty),
            "Q4: B reads nothing of A's account through {uri}: {status} {body}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn ac7_the_payment_is_audited_in_both_companies_with_only_their_own_ids(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;

    let audits = api.audits("finance.intercompany_payment.create").await;
    assert_eq!(audits.len(), 2);
    let of = |company: Uuid| {
        audits
            .iter()
            .find(|audit| audit["company_id"] == company.to_string())
            .unwrap()
            .clone()
    };
    let expense = of(api.grain);
    let account = of(api.farm);
    assert_eq!(expense["after"]["side"], "expense");
    assert_eq!(expense["after"]["other_company_name"], "Fazenda São Carlos");
    assert_eq!(account["after"]["side"], "account");
    assert_eq!(
        account["after"]["other_company_name"],
        "Cerealista Pioneiro"
    );
    assert_eq!(account["after"]["account_id"], api.card.to_string());
    assert_absent(
        &account,
        &[
            title,
            id(&payment["expense"]["settlement_id"]),
            id(&payment["expense"]["payable_title_id"]),
            api.grain,
        ],
        "A's audit copy",
    );
    assert_absent(&expense, &[api.card, api.farm], "B's audit copy");
    assert_eq!(expense["actor"], account["actor"]);
    let categories = api.audits("finance.category.register_system").await;
    let companies: BTreeSet<String> = categories
        .iter()
        .map(|audit| audit["company_id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        companies,
        BTreeSet::from([api.grain.to_string(), api.farm.to_string()])
    );
}

#[sqlx::test(migrations = false)]
async fn ac3_ac34_without_a_permission_or_as_a_key_it_is_403_before_any_state_check(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let before = api.rows().await;

    for who in [
        Who::Member(&["settlement:create"]),
        Who::Member(&["shared_account:use"]),
        Who::Member(&["settlement:delete", "shared_account:use"]),
        Who::Key,
    ] {
        for body in [
            Api::body(title, api.card, 1_000),
            Api::body(Uuid::now_v7(), Uuid::now_v7(), 1_000),
            Api::body(title, api.card, 999_999_999),
        ] {
            let (status, response) = api.pay_as(who, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{response}");
            assert_eq!(code(&response), "forbidden");
        }
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac1_ac6_an_account_never_offered_to_b_answers_404_and_changes_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let own = api.account(api.grain, "Caixa", "2026-01-01").await;
    let not_offered = api
        .account(api.farm, "Banco da fazenda", "2026-01-01")
        .await;
    let unlinked = api
        .account(api.third, "Caixa da terceira", "2026-01-01")
        .await;
    api.owners.own(api.third, api.owner);
    let (status, link) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            "/sharing-links",
            Some(json!({ "company_id": api.third })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let to_third = api
        .account(api.farm, "Conta para a terceira", "2026-01-01")
        .await;
    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!(
                "/sharing-links/{}/offers",
                link["data"]["id"].as_str().unwrap()
            ),
            Some(json!({ "account_id": to_third })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let a_title = api.title(api.farm, TitleKind::Payable, 1_000).await;
    let before = api.rows().await;

    for (account, case) in [
        (own, "B's own account (use POST /settlements)"),
        (not_offered, "a linked company's account never offered"),
        (unlinked, "an account of a company with no link"),
        (to_third, "an account offered to a third company"),
        (Uuid::now_v7(), "a forged id"),
    ] {
        for who in [Who::Owner, PAYER] {
            let (status, body) = api.pay_as(who, Api::body(title, account, 1_000)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{case}: {body}");
            assert_eq!(code(&body), "not_found", "{case}");
            assert_absent(&body, &[api.farm, api.third], case);
        }
    }
    let (status, _) = api
        .call(
            api.farm,
            PAYER,
            Method::POST,
            PAY,
            Some(Api::body(a_title, api.card, 1_000)),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "an A-only member pays from A with A's own account: never offered to A"
    );
    let (status, _) = api
        .finance(
            api.grain,
            Method::POST,
            "/settlements",
            Some(json!({ "title_id": title, "installment_number": 1, "account_id": api.card, "amount": 1_000, "settled_on": "2026-11-11" })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the ordinary route never takes another company's account"
    );
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac6_ac21_a_withdrawn_offer_a_removed_link_or_account_answers_one_422(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, past) = api.pay(100).await;
    let title = api.payable(1_000).await;
    let before = api.rows().await;

    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::DELETE,
            &format!("/sharing-links/{}/offers/{}", api.link, api.card),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 1_000)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({ "error": { "code": "account_not_offered", "message": NOT_OFFERED } })
    );

    api.offer(api.card).await;
    let (status, _) = api
        .call(
            api.grain,
            Who::Owner,
            Method::DELETE,
            &format!("/sharing-links/{}", api.link),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, removed_link) = api.pay_as(PAYER, Api::body(title, api.card, 1_000)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(removed_link, body);

    let (status, past_view) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", past["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "the past use stays");
    assert_eq!(past_view["data"]["reversed"], false);
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac6_a_removed_account_or_a_removed_company_answers_the_same_422(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let other = api
        .account(api.farm, "Caixa da fazenda", "2026-01-01")
        .await;
    api.offer(other).await;
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    let before = api.rows().await;

    let (status, body) = api.pay_as(PAYER, Api::body(title, other, 1_000)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&body), "account_not_offered");

    let names = api.owners.clone();
    let farm = api.farm;
    names.remove_company(farm);
    let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 1_000)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["message"], NOT_OFFERED);
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_restored_account_is_not_offered_and_its_past_payments_read_the_same(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, past) = api.pay(100).await;
    let title = api.payable(1_000).await;
    let payment = format!("{PAY}/{}", past["id"].as_str().unwrap());
    let mut before = Vec::new();
    for company in [api.grain, api.farm] {
        before.push(
            api.call(company, Who::Owner, Method::GET, &payment, None)
                .await,
        );
        before.push(api.call(company, Who::Owner, Method::GET, PAY, None).await);
    }
    assert!(before.iter().all(|(status, _)| *status == StatusCode::OK));
    let (rows, balance) = (api.rows().await, api.balance(api.card).await);
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(api.card)
        .execute(&pool)
        .await
        .unwrap();
    let listed = api.read(api.farm, "/accounts/removed").await;
    assert_eq!(listed["data"][0]["shared"], true);

    let (status, body) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!("/accounts/{}/restore", api.card),
            Some(json!({ "version": listed["data"][0]["version"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, offered) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(offered["data"], json!([]));
    let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 1_000)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&body), "account_not_offered");
    let mut after = Vec::new();
    for company in [api.grain, api.farm] {
        after.push(
            api.call(company, Who::Owner, Method::GET, &payment, None)
                .await,
        );
        after.push(api.call(company, Who::Owner, Method::GET, PAY, None).await);
    }
    assert_eq!(after, before);
    assert_eq!(api.rows().await, rows);
    assert_eq!(api.balance(api.card).await, balance);
    assert_eq!(api.audits("finance.account_offer.remove").await.len(), 2);

    api.offer(api.card).await;
    let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 1_000)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test(migrations = false)]
async fn the_title_is_found_in_b_only_and_must_be_an_ordinary_payable(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, payment) = api.pay(1_000).await;
    let a_title = api.title(api.farm, TitleKind::Payable, 1_000).await;
    let c_title = api.title(api.third, TitleKind::Payable, 1_000).await;
    let receivable = api.title(api.grain, TitleKind::Receivable, 1_000).await;
    let debt = id(&payment["expense"]["payable_title_id"]);
    let before = api.rows().await;

    for (title, account, status, expected) in [
        (a_title, api.card, StatusCode::NOT_FOUND, "not_found"),
        (c_title, api.card, StatusCode::NOT_FOUND, "not_found"),
        (Uuid::now_v7(), api.card, StatusCode::NOT_FOUND, "not_found"),
        (
            receivable,
            Uuid::now_v7(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "intercompany_payable_only",
        ),
        (
            debt,
            Uuid::now_v7(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "intercompany_title_own_account",
        ),
        (
            debt,
            api.card,
            StatusCode::UNPROCESSABLE_ENTITY,
            "intercompany_title_own_account",
        ),
    ] {
        let (got, body) = api.pay_as(PAYER, Api::body(title, account, 1_000)).await;
        assert_eq!((got, code(&body)), (status, expected), "{body}");
    }
    let (_, body) = api
        .pay_as(PAYER, Api::body(receivable, Uuid::now_v7(), 1))
        .await;
    assert_eq!(
        body["error"]["message"],
        "Só contas a pagar podem ser pagas com a conta de outra companhia."
    );
    let (_, body) = api.pay_as(PAYER, Api::body(debt, api.card, 1)).await;
    assert_eq!(
        body["error"]["message"],
        "Dê baixa no acerto entre as companhias com uma conta da própria companhia."
    );
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac34_a_date_before_the_opening_answers_invalid_without_the_date(pool: PgPool) {
    let api = Api::new(&pool).await;
    let late = api.account(api.farm, "Conta nova", "2026-11-10").await;
    api.offer(late).await;
    let title = api.payable(1_000).await;
    let before = api.rows().await;

    let (status, body) = api
        .pay_as(
            PAYER,
            json!({ "title_id": title, "installment_number": 1, "account_id": late, "amount": 1_000, "settled_on": "2026-11-09" }),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({ "error": { "code": "invalid", "field": "settled_on", "message": "A data é anterior à abertura desta conta." } })
    );
    assert!(!body.to_string().contains("2026-11-10"));
    assert!(!body.to_string().contains("10/11/2026"));
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn the_refusals_come_in_the_bound_order(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let late = api.account(api.farm, "Conta nova", "2026-11-12").await;
    api.offer(late).await;
    let before = api.rows().await;
    let categories = api.scalar("SELECT count(*) FROM finance.categories").await;
    let mut body = Api::body(title, late, 5_000);
    body["version"] = json!(7);

    let (status, response) = api.pay_as(PAYER, body.clone()).await;
    assert_eq!(
        (status, code(&response)),
        (StatusCode::CONFLICT, "conflict"),
        "Delta 10: the version before the amount and the opening date: {response}"
    );
    body["version"] = json!(0);
    let (status, response) = api.pay_as(PAYER, body.clone()).await;
    assert_eq!(
        (status, code(&response)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "settlement_exceeds_installment"
        ),
        "the installment before the opening date: {response}"
    );
    body["amount"] = json!(0);
    let (status, response) = api.pay_as(PAYER, body.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
    assert_eq!(
        response["error"]["field"], "amount",
        "the amount before the opening date: {response}"
    );
    body["amount"] = json!(1_000);
    let (status, response) = api.pay_as(PAYER, body.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
    assert_eq!(
        response["error"]["field"], "settled_on",
        "the opening date last: {response}"
    );
    assert_eq!(api.rows().await, before, "a refused date writes nothing");
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.categories").await,
        categories,
        "not even A's or B's system categories"
    );
    api.owners.disown(api.farm, api.owner);
    let (status, response) = api.pay_as(PAYER, body).await;
    assert_eq!(
        (status, code(&response)),
        (StatusCode::UNPROCESSABLE_ENTITY, "account_not_offered"),
        "the shared owner before the opening date: {response}"
    );
}

#[sqlx::test(migrations = false)]
async fn sec_l1_a_stale_version_answers_the_same_for_any_date_and_tells_nothing_of_a_s_opening(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let late = api.account(api.farm, "Conta nova", "2026-11-12").await;
    api.offer(late).await;
    let before = api.rows().await;

    let mut answers = Vec::new();
    for settled_on in ["2026-11-11", "2026-11-12", "2026-11-20"] {
        let mut body = Api::body(title, late, 1_000);
        body["version"] = json!(7);
        body["settled_on"] = json!(settled_on);
        answers.push(api.pay_as(PAYER, body).await);
    }

    assert_eq!(answers[0].0, StatusCode::CONFLICT, "{}", answers[0].1);
    assert!(
        answers.iter().all(|answer| *answer == answers[0]),
        "{answers:?}"
    );
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac31_without_a_shared_owner_the_payment_is_422_until_one_is_shared_again(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let before = api.rows().await;

    api.owners.disown(api.farm, api.owner);
    let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 400)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({ "error": { "code": "account_not_offered", "message": NOT_OFFERED } })
    );
    let (_, offered) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(offered["data"], json!([]), "AC-12: not listed either");
    assert_eq!(api.rows().await, before);

    let someone = Uuid::now_v7();
    api.owners.own(api.farm, someone);
    api.owners.own(api.grain, someone);
    let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 400)).await;
    assert_eq!(status, StatusCode::CREATED, "a second common owner: {body}");
}

#[sqlx::test(migrations = false)]
async fn ac12_the_picker_lists_the_offered_account_by_name_for_holders_of_the_permission(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;

    let (status, body) = api
        .call(
            api.grain,
            Who::Member(&["shared_account:use"]),
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["data"],
        json!([{ "account_id": api.card, "account_name": "Cartão SCVC", "company_name": "Fazenda São Carlos", "credit_card": false }])
    );
    let (status, _) = api
        .call(
            api.grain,
            Who::Member(&["settlement:create"]),
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn a_body_cannot_name_a_company(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let before = api.rows().await;

    for field in ["company_id", "account_company_id", "offered_to_company_id"] {
        let mut body = Api::body(title, api.card, 1_000);
        body[field] = json!(api.farm);
        let (status, response) = api.pay_as(PAYER, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {response}");
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac10_b_reverses_and_everything_goes_in_one_commit(pool: PgPool) {
    let api = Api::new(&pool).await;
    let before = api.rows().await;
    let (title, payment) = api.pay(1_000).await;

    let (status, body) = api.reverse(api.grain, REVERSER, &payment["id"]).await;

    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let after = api.rows().await;
    assert_eq!(after.live_settlements, before.live_settlements);
    assert_eq!(after.live_transactions, before.live_transactions);
    assert_eq!(
        after.live_titles,
        before.live_titles + 1,
        "only B's expense title is new and live"
    );
    assert_eq!(after.settled, before.settled);
    assert_eq!(after.reversed, 1);
    assert_eq!(api.balance(api.card).await, 0);
    let expense_title = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(expense_title["data"]["status"], "open");
    let (_, view) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(view["data"]["reversed"], true);
    let (status, body) = api.reverse(api.grain, REVERSER, &payment["id"]).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a second reversal: {body}");

    let audits = api.audits("finance.intercompany_payment.remove").await;
    assert_eq!(audits.len(), 2);
    assert!(
        audits
            .iter()
            .all(|audit| audit["after"]["side"] == "expense")
    );
    let account_copy = audits
        .iter()
        .find(|audit| audit["company_id"] == api.farm.to_string())
        .unwrap();
    assert_absent(account_copy, &[title, api.grain], "A's reversal copy");
}

#[sqlx::test(migrations = false)]
async fn ac10_the_reversal_is_allowed_after_the_offer_and_the_link_are_gone(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, first) = api.pay(100).await;
    let (_, second) = api.pay(100).await;

    api.call(
        api.farm,
        Who::Owner,
        Method::DELETE,
        &format!("/sharing-links/{}/offers/{}", api.link, api.card),
        None,
    )
    .await;
    let (status, body) = api.reverse(api.grain, REVERSER, &first["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    api.call(
        api.grain,
        Who::Owner,
        Method::DELETE,
        &format!("/sharing-links/{}", api.link),
        None,
    )
    .await;
    let (status, body) = api.reverse(api.grain, REVERSER, &second["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

#[sqlx::test(migrations = false)]
async fn ac30_an_owner_of_a_reverses_even_without_a_shared_owner_and_no_member_of_a_can(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let before = api.rows().await;

    for who in [
        Who::Member(&["settlement:delete", "shared_account:use"]),
        Who::Member(&["settlement:delete"]),
        Who::Key,
    ] {
        let (status, body) = api.reverse(api.farm, who, &payment["id"]).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let (status, _) = api.reverse(api.third, Who::Owner, &payment["id"]).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not a side");
    assert_eq!(api.rows().await, before);

    api.owners.disown(api.grain, api.owner);
    let farm_owner = api.owner;
    let (status, body) = api.reverse(api.farm, Who::Owner, &payment["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(api.balance(api.card).await, 0);
    api.owners.own(api.grain, farm_owner);
    let expense_title = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(
        expense_title["data"]["status"], "open",
        "B's payable is open again"
    );
    let audits = api.audits("finance.intercompany_payment.remove").await;
    assert_eq!(audits.len(), 2);
    assert!(
        audits
            .iter()
            .all(|audit| audit["after"]["side"] == "account")
    );
}

#[sqlx::test(migrations = false)]
async fn ac31_b_reverses_only_while_the_companies_share_an_owner(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, payment) = api.pay(1_000).await;
    let before = api.rows().await;

    api.owners.disown(api.farm, api.owner);
    let (status, body) = api.reverse(api.grain, REVERSER, &payment["id"]).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({ "error": { "code": "account_not_offered", "message": NOT_OFFERED } })
    );
    assert_eq!(api.rows().await, before);
    for who in [
        Who::Member(&["settlement:delete"]),
        Who::Member(&["shared_account:use"]),
        Who::Key,
    ] {
        let (status, _) = api.reverse(api.grain, who, &payment["id"]).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "403 first");
    }
}

#[sqlx::test(migrations = false)]
async fn a_settled_inter_company_title_blocks_the_reversal_on_either_side(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, payment) = api.pay(1_000).await;
    let own = api.account(api.grain, "Caixa", "2026-01-01").await;
    let payable = payment["expense"]["payable_title_id"].clone();
    let (status, body) = api
        .finance(
            api.grain,
            Method::POST,
            "/settlements",
            Some(json!({ "title_id": payable, "installment_number": 1, "account_id": own, "amount": 30, "settled_on": "2026-11-12" })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "an ordinary settlement of the debt: {body}"
    );
    let before = api.rows().await;

    for (company, who) in [(api.grain, REVERSER), (api.farm, Who::Owner)] {
        let (status, body) = api.reverse(company, who, &payment["id"]).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body,
            json!({ "error": { "code": "intercompany_title_has_settlements", "message": "O acerto entre as companhias já tem baixas. Estorne-as antes." } })
        );
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac33_every_indirect_path_is_refused_and_changes_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let settlement = payment["expense"]["settlement_id"].as_str().unwrap();
    let payable = payment["expense"]["payable_title_id"].as_str().unwrap();
    let (_, account_view) = api
        .call(
            api.farm,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
            None,
        )
        .await;
    let transaction = account_view["data"]["account"]["transaction_id"]
        .as_str()
        .unwrap();
    let receivable = account_view["data"]["account"]["receivable_title_id"]
        .as_str()
        .unwrap();
    let own = api.account(api.grain, "Caixa", "2026-01-01").await;
    let farm_cash = api
        .account(api.farm, "Caixa da fazenda", "2026-01-01")
        .await;
    let expense_category: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.categories WHERE company_id = $1 AND system_key IS NULL AND kind = 'expense' LIMIT 1",
    )
    .bind(api.grain)
    .fetch_one(&pool)
    .await
    .unwrap();
    let version: i64 =
        sqlx::query_scalar("SELECT version FROM finance.transactions WHERE id = $1::uuid")
            .bind(transaction)
            .fetch_one(&pool)
            .await
            .unwrap();
    let before = api.rows().await;

    let cases = [
        (
            api.grain,
            Method::DELETE,
            format!("/settlements/{settlement}"),
            reversal(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "settlement_intercompany",
        ),
        (
            api.grain,
            Method::PATCH,
            format!("/settlements/{settlement}"),
            Some(json!({ "account_id": own })),
            StatusCode::UNPROCESSABLE_ENTITY,
            "settlement_intercompany",
        ),
        (
            api.farm,
            Method::DELETE,
            format!("/transactions/{transaction}"),
            None,
            StatusCode::UNPROCESSABLE_ENTITY,
            "transaction_from_intercompany_payment",
        ),
        (
            api.farm,
            Method::PATCH,
            format!("/transactions/{transaction}"),
            Some(json!({ "version": version, "amount": 1 })),
            StatusCode::UNPROCESSABLE_ENTITY,
            "transaction_from_intercompany_payment",
        ),
        (
            api.grain,
            Method::PATCH,
            format!("/titles/{payable}"),
            Some(json!({ "category_id": expense_category })),
            StatusCode::UNPROCESSABLE_ENTITY,
            "title_category_fixed",
        ),
        (
            api.grain,
            Method::DELETE,
            format!("/titles/{payable}"),
            None,
            StatusCode::UNPROCESSABLE_ENTITY,
            "title_generated",
        ),
        (
            api.farm,
            Method::DELETE,
            format!("/titles/{receivable}"),
            None,
            StatusCode::UNPROCESSABLE_ENTITY,
            "title_generated",
        ),
        (
            api.grain,
            Method::DELETE,
            format!("/titles/{title}"),
            None,
            StatusCode::UNPROCESSABLE_ENTITY,
            "title_has_settlements",
        ),
        (
            api.grain,
            Method::POST,
            format!("/accounts/{}/transfer", api.card),
            Some(
                json!({ "to_account_id": own, "amount": 1, "occurred_on": "2026-11-12", "description": "x" }),
            ),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            api.grain,
            Method::POST,
            format!("/accounts/{own}/transfer"),
            Some(
                json!({ "to_account_id": api.card, "amount": 1, "occurred_on": "2026-11-12", "description": "x" }),
            ),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            api.grain,
            Method::POST,
            "/settlements".to_string(),
            Some(
                json!({ "title_id": payable, "installment_number": 1, "account_id": api.card, "amount": 1, "settled_on": "2026-11-12" }),
            ),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            api.farm,
            Method::POST,
            "/settlements".to_string(),
            Some(
                json!({ "title_id": payable, "installment_number": 1, "account_id": farm_cash, "amount": 1, "settled_on": "2026-11-12" }),
            ),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
    ];
    for (company, method, uri, body, status, expected) in cases {
        let context = format!("{method} {uri}");
        let (got, response) = api.finance(company, method, &uri, body).await;
        assert_eq!(
            (got, code(&response)),
            (status, expected),
            "{context}: {response}"
        );
    }
    let (_, body) = api
        .finance(
            api.grain,
            Method::DELETE,
            &format!("/settlements/{settlement}"),
            reversal(),
        )
        .await;
    assert_eq!(
        body["error"]["message"],
        "Esta baixa foi paga com a conta de outra companhia. Estorne pelo pagamento."
    );
    let (_, body) = api
        .finance(
            api.farm,
            Method::DELETE,
            &format!("/transactions/{transaction}"),
            None,
        )
        .await;
    assert_eq!(
        body["error"]["message"],
        "Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento."
    );
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac18_ac19_the_reports_count_b_s_expense_and_never_the_inter_company_debt(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let own = api.account(api.grain, "Caixa", "2026-01-01").await;
    let farm_cash = api
        .account(api.farm, "Caixa da fazenda", "2026-01-01")
        .await;
    let payable = payment["expense"]["payable_title_id"].clone();
    let (_, account_view) = api
        .call(
            api.farm,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", payment["id"].as_str().unwrap()),
            None,
        )
        .await;
    let receivable = account_view["data"]["account"]["receivable_title_id"].clone();
    for (company, title_id, account) in
        [(api.grain, payable, own), (api.farm, receivable, farm_cash)]
    {
        let (status, body) = api
            .finance(
                company,
                Method::POST,
                "/settlements",
                Some(json!({ "title_id": title_id, "installment_number": 1, "account_id": account, "amount": 1_030, "settled_on": "2026-11-12" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "the debt settled: {body}");
    }
    let debt_categories: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.categories WHERE system_key LIKE 'intercompany%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let expense_category: Uuid =
        sqlx::query_scalar("SELECT category_id FROM finance.titles WHERE id = $1")
            .bind(title)
            .fetch_one(&pool)
            .await
            .unwrap();
    let range = "from=2026-11-01&to=2026-11-30";

    let b_expenses = api
        .read(api.grain, &format!("/finance/reports/expenses?{range}"))
        .await;
    assert_eq!(b_expenses["data"]["total"]["paid"], 1_030, "{b_expenses}");
    assert_eq!(
        b_expenses["data"]["categories"][0]["category_id"],
        expense_category.to_string()
    );
    assert_absent(&b_expenses, &debt_categories, "B's expense report");
    let a_expenses = api
        .read(api.farm, &format!("/finance/reports/expenses?{range}"))
        .await;
    assert_eq!(a_expenses["data"]["total"]["paid"], 0, "{a_expenses}");
    assert_eq!(a_expenses["data"]["categories"], json!([]));
    for company in [api.grain, api.farm] {
        let report = api
            .read(company, &format!("/finance/reports/categories?{range}"))
            .await;
        assert_absent(&report, &debt_categories, "category report");
    }
    let b_categories = api
        .read(api.grain, &format!("/finance/reports/categories?{range}"))
        .await;
    let line = b_categories["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["category_id"] == expense_category.to_string())
        .unwrap();
    assert_eq!(line["done"], 1_030);
    assert_eq!(
        api.balance(api.card).await,
        -1_030,
        "A's balance and statement show the Out"
    );
    assert_eq!(
        api.balance(own).await,
        -1_030,
        "only B's own settlement of the debt"
    );
}

#[sqlx::test(migrations = false)]
async fn the_list_answers_each_side_in_its_view_and_nothing_to_a_third(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, first) = api.pay(100).await;
    let (_, second) = api.pay(200).await;
    api.reverse(api.grain, REVERSER, &first["id"]).await;

    let (status, b_list) = api
        .call(
            api.grain,
            Who::Member(&["settlement:read"]),
            Method::GET,
            PAY,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(b_list["meta"]["total"], 2);
    assert!(
        b_list["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|payment| payment["side"] == "expense")
    );
    let reversed: Vec<bool> = b_list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|payment| payment["reversed"].as_bool().unwrap())
        .collect();
    assert_eq!(reversed.iter().filter(|reversed| **reversed).count(), 1);
    let (_, a_list) = api
        .call(
            api.farm,
            Who::Member(&["settlement:read"]),
            Method::GET,
            &format!("{PAY}?side=account&from=2026-11-01&to=2026-11-30"),
            None,
        )
        .await;
    assert_eq!(a_list["meta"]["total"], 2);
    assert!(
        a_list["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|payment| payment["side"] == "account" && payment["expense"].is_null())
    );
    let (_, none) = api
        .call(
            api.farm,
            Who::Owner,
            Method::GET,
            &format!("{PAY}?side=expense"),
            None,
        )
        .await;
    assert_eq!(none["data"], json!([]));
    let (_, third) = api
        .call(api.third, Who::Owner, Method::GET, PAY, None)
        .await;
    assert_eq!(third["data"], json!([]));
    let (status, _) = api
        .call(
            api.third,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", second["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api
        .call(
            api.grain,
            Who::Member(&["settlement:create"]),
            Method::GET,
            PAY,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn ac13_two_payments_of_one_installment_at_the_same_time_leave_one(pool: PgPool) {
    let api = Api::new(&pool).await;
    let own = api.account(api.grain, "Caixa", "2026-01-01").await;
    for round in 0..10 {
        let title = api.payable(1_000).await;
        let mut intercompany = Api::body(title, api.card, 1_000);
        intercompany["version"] = json!(0);
        intercompany["interest"] = json!(0);
        intercompany["discount"] = json!(0);
        let ordinary = json!({ "title_id": title, "version": 0, "installment_number": 1, "account_id": own, "amount": 1_000, "settled_on": "2026-11-11" });
        let before = api.rows().await;
        let audits_before: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM outbox.events")
            .fetch_all(&pool)
            .await
            .unwrap();
        let payment_audits_before = api
            .audits("finance.intercompany_payment.create")
            .await
            .len();
        let ((first_status, first_body), (second_status, second_body)) = if round % 2 == 0 {
            tokio::join!(
                api.pay_as(PAYER, intercompany.clone()),
                api.pay_as(PAYER, intercompany.clone())
            )
        } else {
            tokio::join!(
                api.pay_as(PAYER, intercompany.clone()),
                api.finance(api.grain, Method::POST, "/settlements", Some(ordinary))
            )
        };
        let mut statuses = [first_status, second_status];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::CREATED, StatusCode::CONFLICT],
            "round {round}: {first_body} {second_body}"
        );
        let settled: i64 =
            sqlx::query_scalar("SELECT settled FROM finance.installments WHERE title_id = $1")
                .bind(title)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(settled, 1_000, "round {round}");
        let intercompany_won = round % 2 == 0 || first_status == StatusCode::CREATED;
        let after = api.rows().await;
        let expected = Rows {
            settlements: before.settlements + 1,
            live_settlements: before.live_settlements + 1,
            transactions: before.transactions + 1,
            live_transactions: before.live_transactions + 1,
            titles: before.titles + if intercompany_won { 2 } else { 0 },
            live_titles: before.live_titles + if intercompany_won { 2 } else { 0 },
            settled: before.settled + 1_000,
            payments: before.payments + i64::from(intercompany_won),
            reversed: before.reversed,
        };
        assert_eq!(
            after, expected,
            "round {round}: the refused one wrote nothing"
        );
        assert_eq!(
            api.audits("finance.intercompany_payment.create")
                .await
                .len(),
            payment_audits_before + if intercompany_won { 2 } else { 0 },
            "round {round}"
        );
        let actions: Vec<String> = sqlx::query_scalar(
            "SELECT payload->'payload'->>'action' FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND NOT (id = ANY($1))
               AND payload->'payload'->>'action' NOT LIKE 'finance.category.%'
             ORDER BY id",
        )
        .bind(audits_before)
        .fetch_all(&pool)
        .await
        .unwrap();
        let winner: &[&str] = if intercompany_won {
            &[
                "finance.intercompany_payment.create",
                "finance.intercompany_payment.create",
            ]
        } else {
            &["finance.settlement.register"]
        };
        assert_eq!(actions, winner, "round {round}: only the winner is audited");
    }
    assert!(
        api.scalar("SELECT count(*) FROM finance.intercompany_payments")
            .await
            <= 10
    );
    assert_eq!(
        api.scalar(
            "SELECT count(*) FROM finance.intercompany_payments p
             WHERE NOT EXISTS (SELECT 1 FROM finance.settlements s WHERE s.id = p.settlement_id)"
        )
        .await,
        0,
        "no payment row without its settlement"
    );
}

#[sqlx::test(migrations = false)]
async fn a_payment_racing_the_withdrawal_or_the_link_removal_ends_one_way_or_the_other(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let mut link = api.link;
    let mut paid = 0;
    for round in 0..20 {
        let title = api.payable(1_000).await;
        let withdraw = round % 2 == 0;
        let (company, uri) = if withdraw {
            (
                api.farm,
                format!("/sharing-links/{link}/offers/{}", api.card),
            )
        } else {
            (api.grain, format!("/sharing-links/{link}"))
        };
        let ((pay_status, pay_body), (stop_status, stop_body)) = tokio::join!(
            api.pay_as(PAYER, Api::body(title, api.card, 1_000)),
            api.call(company, Who::Owner, Method::DELETE, &uri, None),
        );
        assert_eq!(
            stop_status,
            StatusCode::NO_CONTENT,
            "round {round}: {stop_body}"
        );
        match pay_status {
            StatusCode::CREATED => paid += 1,
            StatusCode::UNPROCESSABLE_ENTITY => {
                assert_eq!(code(&pay_body), "account_not_offered", "round {round}")
            }
            other => panic!("round {round}: {other} {pay_body}"),
        }
        let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 1)).await;
        assert_eq!(
            (status, code(&body)),
            (StatusCode::UNPROCESSABLE_ENTITY, "account_not_offered"),
            "round {round}: no use after the stop"
        );
        if withdraw {
            let (status, _) = api
                .call(
                    api.farm,
                    Who::Owner,
                    Method::POST,
                    &format!("/sharing-links/{link}/offers"),
                    Some(json!({ "account_id": api.card })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED);
        } else {
            let (status, body) = api
                .call(
                    api.grain,
                    Who::Owner,
                    Method::POST,
                    "/sharing-links",
                    Some(json!({ "company_id": api.farm })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED);
            link = id(&body["data"]["id"]);
            let (status, _) = api
                .call(
                    api.farm,
                    Who::Owner,
                    Method::POST,
                    &format!("/sharing-links/{link}/offers"),
                    Some(json!({ "account_id": api.card })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED);
        }
    }
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.intercompany_payments")
            .await,
        paid
    );
    assert_eq!(
        api.scalar(
            "SELECT count(*) FROM finance.account_offers o
             JOIN finance.sharing_links l ON l.id = o.link_id
             WHERE l.removed_at IS NOT NULL AND o.withdrawn_at IS NULL"
        )
        .await,
        0
    );
}

/// AC-13: the second of two payments of one installment answers 409 from `check_version`, because
/// the title it read is a snapshot: its `version` and its installments' `settled` come from one
/// moment. A read that took the title row, then the installments after a commit in between, would
/// pair the old version with the new `settled` and answer 422 `settlement_exceeds_installment`.
/// Here a writer flips both in one transaction, version and settled together, while the loader
/// reads: the two never disagree.
#[sqlx::test(migrations = false)]
async fn a_title_is_loaded_as_one_snapshot_whatever_commits_while_it_is_read(pool: PgPool) {
    use crate::application::repositories::traits::title_repository::TitleRepository;
    use crate::infra::database::title_repository::PgTitleRepository;

    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let writer_pool = pool.clone();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer_stop = stop.clone();
    let writer = tokio::spawn(async move {
        while !writer_stop.load(std::sync::atomic::Ordering::Relaxed) {
            let mut tx = writer_pool.begin().await.unwrap();
            sqlx::query(
                "UPDATE finance.installments SET settled = 1000 - settled WHERE title_id = $1",
            )
            .bind(title)
            .execute(&mut *tx)
            .await
            .unwrap();
            sqlx::query("UPDATE finance.titles SET version = version + 1 WHERE id = $1")
                .bind(title)
                .execute(&mut *tx)
                .await
                .unwrap();
            tx.commit().await.unwrap();
        }
    });
    let repository = PgTitleRepository::new(pool.clone());
    for round in 0..1_000 {
        let loaded = repository.find(api.grain, title).await.unwrap().unwrap();
        let settled = loaded.installments()[0].settled();
        assert_eq!(
            settled == 1_000,
            loaded.version() % 2 == 1,
            "round {round}: version {} with settled {settled}",
            loaded.version()
        );
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    writer.await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_payment_racing_the_removal_of_a_s_account_never_deadlocks(pool: PgPool) {
    let api = Api::new(&pool).await;
    for round in 0..10 {
        let account = api
            .account(api.farm, &format!("Conta {round}"), "2026-01-01")
            .await;
        api.offer(account).await;
        let title = api.payable(1_000).await;
        let uri = format!("/accounts/{account}");
        let before = api.rows().await;
        let ((pay_status, pay_body), (remove_status, remove_body)) = tokio::join!(
            api.pay_as(PAYER, Api::body(title, account, 1_000)),
            api.finance(api.farm, Method::DELETE, &uri, None),
        );
        assert!(
            [
                StatusCode::CREATED,
                StatusCode::CONFLICT,
                StatusCode::UNPROCESSABLE_ENTITY
            ]
            .contains(&pay_status),
            "round {round}: {pay_status} {pay_body}"
        );
        assert_ne!(
            remove_status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "round {round}: {remove_body}"
        );
        let paid = pay_status == StatusCode::CREATED;
        if paid {
            assert_ne!(
                remove_status,
                StatusCode::OK,
                "round {round}: removed with a non-zero balance"
            );
        }
        let expected = Rows {
            settlements: before.settlements + i64::from(paid),
            live_settlements: before.live_settlements + i64::from(paid),
            transactions: before.transactions + i64::from(paid),
            live_transactions: before.live_transactions + i64::from(paid),
            titles: before.titles + if paid { 2 } else { 0 },
            live_titles: before.live_titles + if paid { 2 } else { 0 },
            settled: before.settled + if paid { 1_000 } else { 0 },
            payments: before.payments + i64::from(paid),
            reversed: before.reversed,
        };
        assert_eq!(
            api.rows().await,
            expected,
            "round {round}: {pay_status} {pay_body}: a refused payment wrote nothing, an accepted one wrote it all"
        );
        if paid {
            assert_eq!(pay_body["data"]["net"], 1_030, "round {round}: {pay_body}");
        }
        assert_eq!(
            api.balance(account).await,
            if paid { -1_030 } else { 0 },
            "round {round}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn b_and_a_reversing_at_the_same_time_give_one_204_and_one_404(pool: PgPool) {
    let api = Api::new(&pool).await;
    for round in 0..10 {
        let (_, payment) = api.pay(100).await;
        let ((b_status, b_body), (a_status, a_body)) = tokio::join!(
            api.reverse(api.grain, REVERSER, &payment["id"]),
            api.reverse(api.farm, Who::Owner, &payment["id"]),
        );
        let mut statuses = [b_status, a_status];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::NO_CONTENT, StatusCode::NOT_FOUND],
            "round {round}: {b_body} {a_body}"
        );
    }
    assert_eq!(api.balance(api.card).await, 0);
    assert_eq!(
        api.scalar(
            "SELECT count(*) FROM finance.settlements WHERE kind = 'intercompany' AND deleted_at IS NULL"
        )
        .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversal_racing_a_settlement_of_the_debt_never_lets_both_through(pool: PgPool) {
    let api = Api::new(&pool).await;
    let own = api.account(api.grain, "Caixa", "2026-01-01").await;
    for round in 0..10 {
        let (_, payment) = api.pay(100).await;
        let payable = payment["expense"]["payable_title_id"].clone();
        let ((reverse_status, reverse_body), (settle_status, settle_body)) = tokio::join!(
            api.reverse(api.grain, REVERSER, &payment["id"]),
            api.finance(
                api.grain,
                Method::POST,
                "/settlements",
                Some(json!({ "title_id": payable, "installment_number": 1, "account_id": own, "amount": 10, "settled_on": "2026-11-12" })),
            ),
        );
        assert!(
            !(reverse_status == StatusCode::NO_CONTENT && settle_status == StatusCode::CREATED),
            "round {round}: both applied: {reverse_body} {settle_body}"
        );
        assert!(
            reverse_status == StatusCode::NO_CONTENT || settle_status == StatusCode::CREATED,
            "round {round}: one of them goes through: {reverse_body} {settle_body}"
        );
        if reverse_status != StatusCode::NO_CONTENT {
            assert!(
                [StatusCode::UNPROCESSABLE_ENTITY, StatusCode::CONFLICT].contains(&reverse_status),
                "round {round}: {reverse_body}"
            );
        }
    }
    assert_eq!(
        api.scalar(
            "SELECT count(*) FROM finance.settlements s
             JOIN finance.titles t ON t.id = s.title_id
             WHERE t.origin = 'intercompany_payable' AND t.deleted_at IS NOT NULL
               AND s.deleted_at IS NULL"
        )
        .await,
        0,
        "no live settlement on a removed debt"
    );
}

const PAYMENT_ROW: &str = "SELECT 1 FROM finance.intercompany_payments WHERE id = $1 FOR UPDATE";
const LINK_ROW: &str = "SELECT 1 FROM finance.sharing_links WHERE id = $1 FOR UPDATE";
const CARD_ROW: &str = "SELECT 1 FROM finance.credit_cards WHERE card_id = $1 FOR UPDATE";
const TITLE_ROW: &str = "SELECT 1 FROM finance.titles WHERE id = $1 FOR UPDATE";

/// Holds one row, as another commit would, until the transaction ends.
async fn held(pool: &PgPool, row: &'static str, id: Uuid) -> sqlx::PgTransaction<'static> {
    let mut holder = pool.begin().await.unwrap();
    sqlx::query(row)
        .bind(id)
        .execute(&mut *holder)
        .await
        .unwrap();
    holder
}

async fn is_taken(pool: &PgPool, row: &'static str, id: Uuid) -> bool {
    sqlx::query(sqlx::AssertSqlSafe(format!("{row} NOWAIT")))
        .bind(id)
        .execute(pool)
        .await
        .is_err()
}

/// Until so many commits wait for a row another one holds.
async fn waiting(pool: &PgPool, commits: i64) {
    let reached = async {
        while sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
            < commits
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), reached)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_card_is_taken_after_the_inter_company_rows_and_before_the_titles(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, paid) = api.pay(100).await;
    let account = api.account(api.farm, "Cartão Exemplo", "2026-01-01").await;
    let card = Uuid::now_v7();
    for sql in [
        "INSERT INTO finance.cards
           (id, company_id, kind, brand, last_digits, bank_account_id, created_at)
         VALUES ($1, $2, 'credit', 'Bandeira Exemplo', '0000', $3, now())",
        "INSERT INTO finance.credit_cards (card_id, company_id, account_id, controlled_from)
         VALUES ($1, $2, $3, '2026-01-01')",
    ] {
        sqlx::query(sql)
            .bind(card)
            .bind(api.farm)
            .bind(account)
            .execute(&pool)
            .await
            .unwrap();
    }
    let offer: Uuid = sqlx::query_scalar("SELECT id FROM finance.account_offers")
        .fetch_one(&pool)
        .await
        .unwrap();
    let repositories = repositories(&pool);
    let payment_id = id(&paid["id"]);
    let title_id = id(&paid["expense"]["payable_title_id"]);
    let title = repositories
        .titles
        .find_any(api.grain, title_id)
        .await
        .unwrap()
        .unwrap();
    let with_card = || {
        let mut changes = Api::audited();
        changes.titles.push(Stored::Changed(title.clone()));
        changes.credit.locks.push(CreditCardLock {
            card_id: card,
            company_id: api.farm,
            version: 0,
            nothing_owed: false,
        });
        changes
    };
    let mut payment = with_card();
    payment.offer_uses.push(OfferUse {
        link_id: api.link,
        offer_id: offer,
        offered_to_company_id: api.grain,
    });
    let mut reversed = repositories
        .sharing
        .intercompany_payment(api.grain, payment_id)
        .await
        .unwrap()
        .unwrap();
    reversed.reverse(api.owner, chrono::Utc::now());
    let mut reversal = with_card();
    reversal
        .intercompany_payments
        .push(Stored::Changed(reversed));

    for (row, row_id, changes) in [
        (LINK_ROW, api.link, payment),
        (PAYMENT_ROW, payment_id, reversal),
    ] {
        let first = held(&pool, row, row_id).await;
        let unit_of_work = PgUnitOfWork::new(pool.clone());
        let commit = tokio::spawn(async move { unit_of_work.commit(changes).await });
        waiting(&pool, 1).await;
        assert!(!is_taken(&pool, CARD_ROW, card).await, "{row}");

        let second = held(&pool, CARD_ROW, card).await;
        first.rollback().await.unwrap();
        let taken = async {
            while !is_taken(&pool, row, row_id).await {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), taken)
            .await
            .unwrap();
        waiting(&pool, 1).await;
        assert!(!is_taken(&pool, TITLE_ROW, title_id).await, "{row}");

        commit.abort();
        assert!(commit.await.unwrap_err().is_cancelled());
        second.rollback().await.unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn two_reversals_and_a_payment_of_one_title_at_once_end_in_both_orders(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(300).await;
    let body = || Api::body(title, api.card, 100);
    let (status, first) = api.pay_as(PAYER, body()).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let payment = &first["data"]["id"];
    let both = async || {
        let ((b, _), (a, _)) = tokio::join!(
            api.reverse(api.grain, REVERSER, payment),
            api.reverse(api.farm, Who::Owner, payment),
        );
        let mut statuses = [b, a];
        statuses.sort();
        statuses
    };

    let row = held(&pool, PAYMENT_ROW, id(payment)).await;
    let (refused, ()) = tokio::join!(both(), async {
        waiting(&pool, 2).await;
        let (status, answer) = api.pay_as(PAYER, body()).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        row.rollback().await.unwrap();
    });
    assert_eq!(refused, [StatusCode::CONFLICT, StatusCode::CONFLICT]);
    assert_eq!(api.balance(api.card).await, -260);

    let link = held(&pool, LINK_ROW, api.link).await;
    let ((status, answer), ()) = tokio::join!(api.pay_as(PAYER, body()), async {
        waiting(&pool, 1).await;
        assert_eq!(
            both().await,
            [StatusCode::NO_CONTENT, StatusCode::NOT_FOUND]
        );
        link.rollback().await.unwrap();
    });
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(api.balance(api.card).await, -130);

    let settled: i64 =
        sqlx::query_scalar("SELECT settled FROM finance.installments WHERE title_id = $1")
            .bind(title)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(settled, 100);
}

async fn paid_and_reversed(api: &Api) -> (Value, Value) {
    let (_, live) = api.pay(1_000).await;
    let (_, reversed) = api.pay(500).await;
    let (status, _) = api.reverse(api.grain, REVERSER, &reversed["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    (live, reversed)
}

#[sqlx::test(migrations = false)]
async fn ac28_after_a_s_purge_b_keeps_its_rows_by_name_and_cannot_reverse_then_b_s_purge_deletes_the_row(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let (live, _) = paid_and_reversed(&api).await;

    api.purge(api.farm).await;

    assert_eq!(
        api.scalar(&format!(
            "SELECT count(*) FROM finance.intercompany_payments
             WHERE account_company_id = '{0}' OR link_id IS NOT NULL OR account_id IS NOT NULL
                OR transaction_id IS NOT NULL OR receivable_title_id IS NOT NULL",
            api.farm
        ))
        .await,
        0,
        "no id of the purged company stays"
    );
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.intercompany_payments")
            .await,
        2
    );
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.sharing_links")
            .await,
        0
    );
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.account_offers")
            .await,
        0
    );
    let (status, body) = api.reverse(api.grain, REVERSER, &live["id"]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({ "error": { "code": "intercompany_payment_side_purged", "message": "A outra companhia foi excluída; este pagamento não pode mais ser estornado." } })
    );
    let (_, view) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", live["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(view["data"]["other_company_purged"], true);
    assert_eq!(view["data"]["other_company_name"], "Fazenda São Carlos");
    assert_eq!(view["data"]["account_name"], "Cartão SCVC");
    let payable = view["data"]["expense"]["payable_title_id"]
        .as_str()
        .unwrap();
    let title = api.read(api.grain, &format!("/titles/{payable}")).await;
    assert_eq!(
        title["data"]["counterpart_company_name"],
        "Fazenda São Carlos"
    );

    api.purge(api.grain).await;
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.intercompany_payments")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn ac28_after_b_s_purge_a_keeps_its_rows_and_cannot_reverse_then_a_s_purge_deletes_the_row(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let (live, _) = paid_and_reversed(&api).await;
    let (_, account_view) = api
        .call(
            api.farm,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{}", live["id"].as_str().unwrap()),
            None,
        )
        .await;
    let receivable = account_view["data"]["account"]["receivable_title_id"]
        .as_str()
        .unwrap()
        .to_string();

    api.purge(api.grain).await;

    assert_eq!(
        api.scalar(&format!(
            "SELECT count(*) FROM finance.intercompany_payments
             WHERE expense_company_id = '{0}' OR link_id IS NOT NULL OR settlement_id IS NOT NULL
                OR payable_title_id IS NOT NULL",
            api.grain
        ))
        .await,
        0
    );
    let (status, body) = api.reverse(api.farm, Who::Owner, &live["id"]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&body), "intercompany_payment_side_purged");
    assert_eq!(api.balance(api.card).await, -1_030, "A's Out stays");
    let title = api.read(api.farm, &format!("/titles/{receivable}")).await;
    assert_eq!(
        title["data"]["counterpart_company_name"],
        "Cerealista Pioneiro"
    );
    let statement = api
        .read(api.farm, &format!("/transactions?account_id={}", api.card))
        .await;
    assert_eq!(
        statement["data"][0]["intercompany"]["company_name"],
        "Cerealista Pioneiro"
    );

    api.purge(api.farm).await;
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.intercompany_payments")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn purging_a_and_b_at_the_same_time_deletes_every_payment_row_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    paid_and_reversed(&api).await;
    api.pay(10).await;

    tokio::join!(api.purge(api.farm), api.purge(api.grain));

    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.intercompany_payments")
            .await,
        0
    );
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.settlements").await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn delta7_titles_origin_filter_answers_only_the_caller_company_title(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, payment) = api.pay(1_000).await;
    let payment_id = payment["id"].as_str().unwrap();
    let payable_id = payment["expense"]["payable_title_id"].clone();
    let (_, account_view) = api
        .call(
            api.farm,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{payment_id}"),
            None,
        )
        .await;
    let receivable_id = account_view["data"]["account"]["receivable_title_id"].clone();
    let ids = |body: &Value| -> Vec<Value> {
        body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].clone())
            .collect()
    };

    let payable = format!("/titles?origin=intercompany_payable&origin_id={payment_id}");
    let receivable = format!("/titles?origin=intercompany_receivable&origin_id={payment_id}");
    let in_b = api.read(api.grain, &payable).await;
    assert_eq!(ids(&in_b), vec![payable_id.clone()], "{in_b}");
    assert_eq!(
        in_b["data"][0]["counterpart_company_name"],
        "Fazenda São Carlos"
    );
    assert_eq!(
        ids(&api.read(api.farm, &payable).await),
        Vec::<Value>::new()
    );

    let in_a = api.read(api.farm, &receivable).await;
    assert_eq!(ids(&in_a), vec![receivable_id], "{in_a}");
    assert_eq!(
        in_a["data"][0]["counterpart_company_name"],
        "Cerealista Pioneiro"
    );
    assert_eq!(
        ids(&api.read(api.grain, &receivable).await),
        Vec::<Value>::new()
    );
    assert_ne!(payable_id, Value::Null);
}

const BOUNDARY: &str = "scvc-boundary";

fn ids(body: &Value) -> Vec<Value> {
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].clone())
        .collect()
}

impl Api {
    async fn docs_as(
        &self,
        company_id: Uuid,
        who: Who<'_>,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(&self.docs, company_id, who, method, uri, body)
            .await
    }

    async fn docs_read(&self, company_id: Uuid, uri: &str) -> Value {
        let (status, body) = self
            .docs_as(company_id, Who::Owner, Method::GET, uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        body
    }

    async fn upload(
        &self,
        company_id: Uuid,
        doc_type: &str,
        target: &str,
        id: Uuid,
        marker: &str,
    ) -> (StatusCode, Value) {
        let links = format!("[{{\"target\":\"{target}\",\"id\":\"{id}\"}}]");
        let mut payload = Vec::new();
        for (name, value) in [("type", doc_type), ("links", links.as_str())] {
            payload.extend_from_slice(
                format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                )
                .as_bytes(),
            );
        }
        payload.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{marker}.pdf\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        payload.extend_from_slice(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n");
        payload.extend_from_slice(marker.as_bytes());
        payload.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/documents")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header("idempotency-key", Uuid::now_v7().to_string())
            .body(Body::from(payload))
            .unwrap();
        let actor = self.actor(company_id, Who::Owner);
        let extensions = request.extensions_mut();
        extensions.insert(actor.caller().clone());
        extensions.insert(actor);
        let response = self.docs.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn uploaded(
        &self,
        company_id: Uuid,
        doc_type: &str,
        target: &str,
        id: Uuid,
        marker: &str,
    ) -> Uuid {
        let (status, body) = self.upload(company_id, doc_type, target, id, marker).await;
        assert_eq!(status, StatusCode::CREATED, "{doc_type}: {body}");
        id_of(&body["data"]["id"])
    }

    async fn filtered(&self, company_id: Uuid, filter: &str) -> Vec<Value> {
        ids(&self.read(company_id, &format!("/titles?{filter}")).await)
    }

    async fn receivable_of(&self, payment_id: &str) -> (Uuid, Value) {
        let (status, view) = self
            .call(
                self.farm,
                Who::Owner,
                Method::GET,
                &format!("{PAY}/{payment_id}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        (id_of(&view["data"]["account"]["receivable_title_id"]), view)
    }
}

fn settlement_documents(body: &Value) -> Vec<Value> {
    body["data"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].clone())
        .collect()
}

fn id_of(value: &Value) -> Uuid {
    value.as_str().unwrap().parse().unwrap()
}

#[sqlx::test(migrations = false)]
async fn delta8_ac36_b_s_intercompany_settlement_counts_for_receipts_and_a_reversal_leaves_the_count(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let settlement = id_of(&payment["expense"]["settlement_id"]);
    let title_json = json!(title.to_string());

    let before = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(
        before["data"]["indicators"]["missing_receipt"], true,
        "{before}"
    );
    assert_eq!(before["data"]["settlements"][0]["kind"], "intercompany");
    assert_eq!(before["data"]["settlements"][0]["receipt_missing"], true);
    assert!(
        api.filtered(api.grain, "receipt=without")
            .await
            .contains(&title_json)
    );
    assert!(
        !api.filtered(api.grain, "receipt=with")
            .await
            .contains(&title_json)
    );

    let receipt = api
        .uploaded(api.grain, "comprovante", "settlement", settlement, "pix")
        .await;
    let recibo = api
        .uploaded(api.grain, "recibo", "settlement", settlement, "recibo")
        .await;
    let other = api
        .uploaded(api.grain, "outro", "settlement", settlement, "outro")
        .await;

    let after = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(
        after["data"]["indicators"]["missing_receipt"], false,
        "{after}"
    );
    assert_eq!(after["data"]["settlements"][0]["receipt_missing"], false);
    assert_eq!(after["data"]["documents_count"], 3);
    assert!(
        !api.filtered(api.grain, "receipt=without")
            .await
            .contains(&title_json)
    );
    assert!(
        api.filtered(api.grain, "receipt=with")
            .await
            .contains(&title_json)
    );

    let (status, body) = api.reverse(api.grain, REVERSER, &payment["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    assert!(
        !api.filtered(api.grain, "receipt=without")
            .await
            .contains(&title_json)
    );
    assert!(
        !api.filtered(api.grain, "receipt=with")
            .await
            .contains(&title_json)
    );
    let reversed = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(
        reversed["data"]["indicators"]["missing_receipt"], false,
        "{reversed}"
    );
    let kept = api
        .docs_read(api.grain, &format!("/settlements/{settlement}/documents"))
        .await;
    assert_eq!(kept["data"]["reversed"], true, "{kept}");
    let kept: BTreeSet<String> = settlement_documents(&kept)
        .iter()
        .map(|id| id.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        kept,
        [receipt, recibo, other]
            .iter()
            .map(Uuid::to_string)
            .collect::<BTreeSet<_>>()
    );
}

#[sqlx::test(migrations = false)]
async fn delta8_c6_a_differing_intercompany_receipt_is_a_mismatch_with_one_linked_net(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let settlement = id_of(&payment["expense"]["settlement_id"]);
    let receipt = api
        .uploaded(api.grain, "comprovante", "settlement", settlement, "pix")
        .await;
    sqlx::query(
        "INSERT INTO finance.document_payment_proofs (document_id, company_id, doc_type, source, amount)
         VALUES ($1, $2, 'comprovante', 'manual', 999)
         ON CONFLICT (document_id) DO UPDATE SET amount = 999",
    )
    .bind(receipt)
    .bind(api.grain)
    .execute(&pool)
    .await
    .unwrap();

    let read = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(
        read["data"]["indicators"]["receipt_mismatch"], true,
        "{read}"
    );
    assert!(
        api.filtered(api.grain, "mismatch=true")
            .await
            .contains(&json!(title.to_string()))
    );
    let document = api
        .docs_read(api.grain, &format!("/documents/{receipt}"))
        .await;
    assert_eq!(
        document["data"]["warnings"]["divergence"]["amount"], 999,
        "{document}"
    );
    assert_eq!(
        document["data"]["warnings"]["divergence"]["linked_net_total"],
        1_030
    );
    let view: i64 = sqlx::query_scalar(
        "SELECT linked_net_total FROM finance.payment_proof_balances WHERE document_id = $1",
    )
    .bind(receipt)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(view, 1_030);
}

#[sqlx::test(migrations = false)]
async fn delta8_ac37_nothing_in_a_returns_counts_or_reveals_b_s_receipt(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let payment_id = payment["id"].as_str().unwrap();
    let settlement = id_of(&payment["expense"]["settlement_id"]);
    let payable = id_of(&payment["expense"]["payable_title_id"]);
    let (receivable, view_before) = api.receivable_of(payment_id).await;
    let receivable_json = json!(receivable.to_string());
    let a_titles = api.read(api.farm, "/titles").await;
    let a_documents = api.docs_read(api.farm, "/documents").await;
    let a_receipts = api.docs_read(api.farm, "/documents?type=comprovante").await;
    let a_transactions = api.read(api.farm, "/transactions").await;
    let a_export = crate::infra::database::export::export_company(&pool, api.farm)
        .await
        .unwrap();

    let receipt = api
        .uploaded(
            api.grain,
            "comprovante",
            "settlement",
            settlement,
            "pix-da-cerealista",
        )
        .await;
    api.uploaded(
        api.grain,
        "recibo",
        "settlement",
        settlement,
        "recibo-da-cerealista",
    )
    .await;
    let receipt_text = receipt.to_string();
    let sha256: String =
        sqlx::query_scalar("SELECT sha256 FROM finance.document_versions WHERE document_id = $1")
            .bind(receipt)
            .fetch_one(&pool)
            .await
            .unwrap();

    let titles = api.read(api.farm, "/titles").await;
    assert_eq!(
        titles, a_titles,
        "point 1: A's list and totals are unchanged"
    );
    let row = titles["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == receivable_json)
        .unwrap();
    assert_eq!(row["documents_count"], 0, "{row}");
    assert_eq!(row["indicators"]["missing_receipt"], false);
    assert_eq!(row["indicators"]["receipt_mismatch"], false);
    assert!(
        !api.filtered(api.farm, "receipt=with")
            .await
            .contains(&receivable_json)
    );
    assert!(
        !api.filtered(api.farm, "receipt=without")
            .await
            .contains(&receivable_json)
    );

    let get = api.read(api.farm, &format!("/titles/{receivable}")).await;
    assert_eq!(get["data"]["settlements"], json!([]), "point 2: {get}");
    let docs = api
        .docs_read(api.farm, &format!("/titles/{receivable}/documents"))
        .await;
    assert!(!docs.to_string().contains(&receipt_text), "point 2: {docs}");

    for uri in [
        format!("/settlements/{settlement}/documents"),
        format!("/documents/{receipt}"),
        format!("/documents/{receipt}/file"),
        format!("/documents/{receipt}/preview"),
        format!("/documents/{receipt}/versions"),
        format!("/documents/{receipt}/versions/1/file"),
    ] {
        let (status, body) = api
            .docs_as(api.farm, Who::Owner, Method::GET, &uri, None)
            .await;
        let random = uri.replace(&receipt_text, &Uuid::now_v7().to_string());
        let random = random.replace(&settlement.to_string(), &Uuid::now_v7().to_string());
        let (random_status, random_body) = api
            .docs_as(api.farm, Who::Owner, Method::GET, &random, None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "point 3 {uri}: {body}");
        assert_eq!(
            (status, &body),
            (random_status, &random_body),
            "point 3 {uri}"
        );
    }

    assert_eq!(
        api.docs_read(api.farm, "/documents").await,
        a_documents,
        "point 4"
    );
    assert_eq!(
        api.docs_read(api.farm, "/documents?type=comprovante").await,
        a_receipts,
        "point 4"
    );
    let duplicates = api
        .docs_read(api.farm, &format!("/documents/duplicates?sha256={sha256}"))
        .await;
    assert!(
        !duplicates.to_string().contains(&receipt_text),
        "point 4: {duplicates}"
    );

    let links_before = api
        .scalar("SELECT count(*) FROM finance.document_links")
        .await;
    let documents_before = api.scalar("SELECT count(*) FROM finance.documents").await;
    let (status, body) = api
        .upload(api.farm, "comprovante", "settlement", settlement, "forjado")
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "point 5: {body}");
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.document_links")
            .await,
        links_before
    );
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.documents").await,
        documents_before
    );

    let (_, view_after) = api.receivable_of(payment_id).await;
    assert_eq!(view_after, view_before, "point 6");
    assert_eq!(
        api.read(api.farm, "/transactions").await,
        a_transactions,
        "point 6"
    );

    let export = crate::infra::database::export::export_company(&pool, api.farm)
        .await
        .unwrap();
    let text = |entries: Vec<shared_kernel::export::ExportEntry>| -> Vec<(String, Vec<u8>)> {
        entries
            .into_iter()
            .map(|entry| entry.into_parts())
            .collect()
    };
    let (export, a_export) = (text(export), text(a_export));
    assert_eq!(export, a_export, "point 7");
    assert!(
        export.iter().all(|(_, bytes)| {
            let content = String::from_utf8_lossy(bytes);
            !content.contains(&receipt_text) && !content.contains("pix-da-cerealista")
        }),
        "point 7"
    );

    let in_b = api
        .docs_read(api.grain, &format!("/settlements/{settlement}/documents"))
        .await;
    assert_eq!(settlement_documents(&in_b).len(), 2, "point 8: {in_b}");
    let b_title = api.read(api.grain, &format!("/titles/{title}")).await;
    assert_eq!(b_title["data"]["indicators"]["missing_receipt"], false);
    let (status, _) = api
        .docs_as(
            api.grain,
            Who::Member(&["title:read"]),
            Method::GET,
            &format!("/settlements/{settlement}/documents"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "point 8");

    let b_payable = api.read(api.grain, &format!("/titles/{payable}")).await;
    let own = api
        .uploaded(api.farm, "outro", "title", receivable, "acerto-da-fazenda")
        .await;
    let mine = api.read(api.farm, &format!("/titles/{receivable}")).await;
    assert_eq!(mine["data"]["documents_count"], 1, "point 9: {mine}");
    assert_eq!(
        api.read(api.grain, &format!("/titles/{title}")).await["data"]["documents_count"],
        b_title["data"]["documents_count"],
        "point 9"
    );
    assert_eq!(
        api.read(api.grain, &format!("/titles/{payable}")).await["data"]["documents_count"],
        b_payable["data"]["documents_count"],
        "point 9"
    );
    assert_eq!(
        settlement_documents(
            &api.docs_read(api.grain, &format!("/settlements/{settlement}/documents"))
                .await
        )
        .len(),
        2
    );

    for target in [("settlement", settlement), ("title", title)] {
        let (status, body) = api
            .docs_as(
                api.farm,
                Who::Owner,
                Method::POST,
                &format!("/documents/{own}/links"),
                Some(json!({ "links": [{ "target": target.0, "id": target.1 }] })),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "point 5 {}: {body}",
            target.0
        );
    }
    assert_eq!(
        api.scalar("SELECT count(*) FROM finance.document_links")
            .await,
        links_before + 1
    );
}

// QA [Security] (Vigia-Sec), #78 S1-B review @ bfddafd1: refusals compared with a random id, and
// what a refused request can tell B about A.

/// Status, code and message only: what a caller can compare between two refusals.
fn refusal(status: StatusCode, body: &Value) -> (StatusCode, String, String) {
    (
        status,
        code(body).to_string(),
        body["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    )
}

#[sqlx::test(migrations = false)]
async fn sec_every_forged_id_answers_like_a_random_id_and_writes_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let a_payable = api.title(api.farm, TitleKind::Payable, 1_000).await;
    let third_payable = api.title(api.third, TitleKind::Payable, 1_000).await;
    let b_own = api.account(api.grain, "Caixa B", "2026-01-01").await;
    let a_not_offered = api.account(api.farm, "Conta A", "2026-01-01").await;
    let third_account = api.account(api.third, "Conta C", "2026-01-01").await;
    let before = api.rows().await;

    let (status, body) = api
        .pay_as(PAYER, Api::body(Uuid::now_v7(), api.card, 1_000))
        .await;
    let random_title = refusal(status, &body);
    assert_eq!(random_title.0, StatusCode::NOT_FOUND, "{body}");
    for forged in [a_payable, third_payable] {
        let (status, body) = api.pay_as(PAYER, Api::body(forged, api.card, 1_000)).await;
        assert_eq!(
            refusal(status, &body),
            random_title,
            "title {forged}: {body}"
        );
    }

    let (status, body) = api
        .pay_as(PAYER, Api::body(title, Uuid::now_v7(), 1_000))
        .await;
    let random_account = refusal(status, &body);
    assert_eq!(random_account.0, StatusCode::NOT_FOUND, "{body}");
    for forged in [b_own, a_not_offered, third_account] {
        let (status, body) = api.pay_as(PAYER, Api::body(title, forged, 1_000)).await;
        assert_eq!(
            refusal(status, &body),
            random_account,
            "account {forged}: {body}"
        );
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn sec_a_third_company_reads_and_reverses_a_payment_like_a_random_id(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, payment) = api.pay(1_000).await;
    let id = payment["id"].as_str().unwrap().to_string();
    let random = Uuid::now_v7().to_string();
    for method in [Method::GET, Method::DELETE] {
        let (status, body) = api
            .call(
                api.third,
                Who::Owner,
                method.clone(),
                &format!("{PAY}/{random}"),
                reversal(),
            )
            .await;
        let expected = refusal(status, &body);
        assert_eq!(expected.0, StatusCode::NOT_FOUND, "{method} {body}");
        let (status, body) = api
            .call(
                api.third,
                Who::Owner,
                method.clone(),
                &format!("{PAY}/{id}"),
                reversal(),
            )
            .await;
        assert_eq!(refusal(status, &body), expected, "{method}: {body}");
    }
    let (status, _) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            &format!("{PAY}/{id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "the payment is still there");
}

/// Security L-1 closed by ADR 0025 Delta 10: no refusal tells B where A's opening date is. With
/// a stale version, or with more than the installment owes, a date before and a date after the
/// opening get the same answer; the opening date is refused only when everything else passes,
/// and passing it writes a real payment.
#[sqlx::test(migrations = false)]
async fn sec_no_refusal_tells_b_the_opening_date_of_a_s_account(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let account = api
        .account(api.farm, "Conta aberta em junho", "2026-06-15")
        .await;
    api.offer(account).await;
    let before = api.rows().await;
    let probe = |day: &'static str, version: Option<i64>, amount: i64| {
        let mut body = Api::body(title, account, amount);
        if let Some(version) = version {
            body["version"] = json!(version);
        }
        body["settled_on"] = json!(day);
        body
    };
    for (version, amount) in [(Some(99), 1_000), (None, 5_000)] {
        let (early_status, early) = api
            .pay_as(PAYER, probe("2026-06-14", version, amount))
            .await;
        let (late_status, late) = api
            .pay_as(PAYER, probe("2026-06-15", version, amount))
            .await;
        assert_ne!(early_status, StatusCode::CREATED, "{early}");
        assert_eq!(
            refusal(early_status, &early),
            refusal(late_status, &late),
            "version {version:?}, amount {amount}"
        );
    }
    assert_eq!(api.rows().await, before, "no probe writes");

    let (status, body) = api.pay_as(PAYER, probe("2026-06-14", None, 1_000)).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
        "{body}"
    );
    assert!(
        !body.to_string().contains("2026-06-15") && !body.to_string().contains("15/06/2026"),
        "{body}"
    );
    assert_eq!(api.rows().await, before, "the refused date writes nothing");
    let (status, body) = api.pay_as(PAYER, probe("2026-06-15", None, 1_000)).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "passing the date is a real payment: {body}"
    );
    assert_eq!(api.rows().await.payments, before.payments + 1);
}

#[sqlx::test(migrations = false)]
async fn a_restored_account_pays_and_reverses_nothing_in_a_closed_month_of_its_company(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let (_, past) = api.pay(100).await;
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, '2026-11-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(api.farm)
    .execute(&pool)
    .await
    .unwrap();
    let (_, never_removed) = api.pay(100).await;
    let (status, body) = api
        .reverse(api.farm, Who::Owner, &never_removed["id"])
        .await;
    assert!(status.is_success(), "{status} {body}");
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(api.card)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = api.reverse(api.farm, Who::Owner, &past["id"]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "removed: {body}");
    assert_eq!(code(&body), "period_closed");
    let listed = api.read(api.farm, "/accounts/removed").await;
    let (status, body) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!("/accounts/{}/restore", api.card),
            Some(json!({ "version": listed["data"][0]["version"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    api.offer(api.card).await;
    let title = api.payable(1_000).await;
    let before = api.rows().await;

    let answers = [
        api.pay_as(PAYER, Api::body(title, api.card, 1_000)).await,
        api.reverse(api.grain, Who::Owner, &past["id"]).await,
        api.reverse(api.farm, Who::Owner, &past["id"]).await,
    ];

    for (status, body) in answers {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(
            body["error"],
            json!({
                "code": "period_closed",
                "message": "O mês 11/2026 está fechado na empresa Fazenda São Carlos. Lançamentos entre empresas precisam do mês aberto nas duas.",
                "scope": "intercompany",
                "month": "2026-11",
            })
        );
    }
    assert_eq!(api.rows().await, before);
}
