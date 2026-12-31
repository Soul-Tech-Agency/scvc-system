//! A payroll bill of B paid with an account or a card of A: who can't see the payroll reads
//! "Pagamento de pessoal" where its description would come, in both companies.
use std::collections::HashSet;

use shared_kernel::idempotency::RequestKey;

use super::*;
use crate::application::repositories::traits::sharing_repository::SharingRepository;
use crate::application::usecases::card::refund::{RegisterRefundRequest, RegisterRefundUseCase};
use crate::application::usecases::fixtures::WITHOUT_PAY;
use crate::infra::database::queries::find_payroll_among;
use crate::infra::database::sharing_repository::PgSharingRepository;

const CLERK: &[&str] = &["title:read", "settlement:read", "transaction:read"];
const PAYROLL: &[&str] = &[
    "title:read",
    "settlement:read",
    "transaction:read",
    "payroll:read",
];
/// Who opens the bills and may not see each person's pay.
const PAYS_BILLS: Who<'static> = Who::Member(&[
    "title:read",
    "settlement:read",
    "settlement:create",
    "settlement:delete",
    "shared_account:use",
    "transaction:read",
    WITHOUT_PAY,
]);
const NEUTRAL: &str = "Pagamento de pessoal";
const WRITTEN: &str = "Peças do secador";

/// The payment's mark, whether its title is in a payroll category now, and whether the texts of
/// the payment are hidden.
const STATES: [(Option<bool>, bool, bool); 4] = [
    (Some(true), false, true),
    (None, false, true),
    (Some(false), true, true),
    (Some(false), false, false),
];

fn of(route: &str, origin: &str) -> String {
    format!("{route}?origin={origin}")
}

/// The line as its owner reads it, without what says whose pay it is.
fn hidden(line: &Value, left_out: &[&str]) -> Value {
    let mut line = line.clone();
    for field in left_out {
        line[*field] = Value::Null;
    }
    line["description"] = json!(NEUTRAL);
    line["payroll_hidden"] = json!(true);
    line
}

fn hidden_entry(line: &Value) -> Value {
    hidden(
        line,
        &[
            "card",
            "origin_id",
            "category_id",
            "category_name",
            "title_id",
            "intercompany",
            "planting_id",
            "planting_name",
        ],
    )
}

impl Api {
    async fn lines(&self, company_id: Uuid, who: Who<'_>, uri: &str) -> Vec<Value> {
        let router = if uri.starts_with(PAY) {
            &self.sharing
        } else {
            &self.finance
        };
        let (status, body) = self
            .send(router, company_id, who, Method::GET, uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        let lines = body["data"].as_array().unwrap().clone();
        assert_eq!(body["meta"]["total"], lines.len(), "{uri}");
        lines
    }

    async fn set_payroll(&self, title: Uuid, mark: Option<bool>, category: bool) {
        sqlx::query("UPDATE finance.intercompany_payments SET payroll = $1")
            .bind(mark)
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE finance.categories SET is_payroll = $2
             WHERE id = (SELECT category_id FROM finance.titles WHERE id = $1)",
        )
        .bind(title)
        .bind(category)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// The descriptions this member reads in an answer of one row or of a list.
    async fn texts(&self, company_id: Uuid, granted: &[&str], uri: &str) -> Vec<String> {
        let router = if uri.starts_with(PAY) {
            &self.sharing
        } else {
            &self.finance
        };
        let who = Who::Member(granted);
        let (status, body) = self
            .send(router, company_id, who, Method::GET, uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        let rows = match &body["data"] {
            Value::Array(rows) => rows.clone(),
            row => vec![row.clone()],
        };
        rows.iter()
            .filter(|row| row["type"] != "card_bill")
            .map(|row| {
                let text = row
                    .pointer("/title/description")
                    .unwrap_or(&row["description"]);
                text.as_str().unwrap().to_string()
            })
            .collect()
    }

    async fn stored_description(&self, title: Uuid) -> String {
        sqlx::query_scalar("SELECT description FROM finance.titles WHERE id = $1")
            .bind(title)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_payroll_payment_and_its_refund_name_nothing_without_payroll_read(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let (_, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    api.settle_the_debt(8_000).await;
    let (status, refund) = api
        .refund(api.grain, PAYER, &paid["data"], 3_000, "2026-01-21")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");
    let payment = id(&paid["data"]["id"]);
    let (receivable, view) = api.receivable_of(&payment.to_string()).await;
    let transaction = id(&view["data"]["account"]["transaction_id"]);
    let payable = id(&paid["data"]["expense"]["payable_title_id"]);

    let reads = [
        (api.farm, "/titles".to_string(), 2),
        (api.farm, format!("/titles/{receivable}"), 1),
        (api.farm, "/payables".to_string(), 1),
        (api.farm, "/transactions".to_string(), 3),
        (api.farm, format!("/transactions/{transaction}"), 1),
        (api.farm, PAY.to_string(), 1),
        (api.farm, format!("{PAY}/{payment}"), 1),
        (api.grain, of("/titles", "intercompany_payable"), 1),
        (
            api.grain,
            of("/titles", "intercompany_refund_receivable"),
            1,
        ),
        (api.grain, of("/payables", "intercompany_payable"), 1),
        (api.grain, format!("/titles/{payable}"), 1),
        (api.grain, "/transactions".to_string(), 1),
        (api.grain, PAY.to_string(), 1),
        (api.grain, format!("{PAY}/{payment}"), 1),
    ];

    for (mark, category, hidden) in STATES {
        api.set_payroll(title, mark, category).await;
        for (company_id, uri, rows) in &reads {
            let written = api.texts(*company_id, PAYROLL, uri).await;
            let read = api.texts(*company_id, CLERK, uri).await;

            let case = format!("{uri} {mark:?} {category}: {written:?}");
            assert_eq!(written.len(), *rows, "{case}");
            assert!(written.iter().all(|text| text.ends_with(WRITTEN)), "{case}");
            if hidden {
                assert_eq!(read, vec![NEUTRAL; *rows], "{case}");
            } else {
                assert_eq!(read, written, "{case}");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn each_company_is_told_only_of_its_own_rows_of_a_payroll_payment(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let payment_id = id(&payment["id"]);
    let (receivable, view) = api.receivable_of(&payment_id.to_string()).await;
    let transaction = id(&view["data"]["account"]["transaction_id"]);
    let payable = id(&payment["expense"]["payable_title_id"]);
    let ids = [title, payable, receivable, transaction, payment_id];
    let payroll_of = async |company_id: Uuid| {
        PgSharingRepository::new(pool.clone())
            .intercompany_payroll(company_id, &ids)
            .await
            .unwrap()
    };
    api.set_payroll(title, Some(true), false).await;

    let of_a = HashSet::from([receivable, transaction, payment_id]);
    let of_b = HashSet::from([payable, payment_id]);
    assert_eq!(payroll_of(api.farm).await, of_a);
    assert_eq!(payroll_of(api.grain).await, of_b);
    assert!(payroll_of(api.third).await.is_empty());

    api.set_payroll(title, Some(false), false).await;
    assert!(payroll_of(api.farm).await.is_empty());
    api.purge(api.grain).await;
    assert_eq!(payroll_of(api.farm).await, of_a);
}

#[sqlx::test(migrations = false)]
async fn a_search_finds_a_payment_only_by_the_text_this_person_reads(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, _) = api.pay(1_000).await;

    for (mark, category, hidden) in STATES {
        api.set_payroll(title, mark, category).await;
        for (company_id, list) in [
            (api.farm, of("/titles", "intercompany_receivable")),
            (api.grain, of("/titles", "intercompany_payable")),
            (api.grain, of("/payables", "intercompany_payable")),
        ] {
            for (granted, hidden) in [(CLERK, hidden), (PAYROLL, false)] {
                for (word, found) in [("secador", !hidden), ("pessoal", hidden)] {
                    let uri = format!("{list}&q={word}");
                    let texts = api.texts(company_id, granted, &uri).await;
                    assert_eq!(
                        texts.len(),
                        usize::from(found),
                        "{uri} {mark:?} {category} {granted:?}"
                    );
                }
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn who_pays_another_company_s_payroll_bill_reads_the_neutral_text_back(pool: PgPool) {
    let api = Api::new(&pool).await;
    for (category, description) in [(false, WRITTEN), (true, NEUTRAL)] {
        let title = api.payable(1_000).await;
        api.set_payroll(title, Some(false), category).await;

        let (status, body) = api.pay_as(PAYER, Api::body(title, api.card, 1_000)).await;

        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["data"]["description"], description);
        let payable = id(&body["data"]["expense"]["payable_title_id"]);
        assert_eq!(api.stored_description(payable).await, WRITTEN);
    }
}

#[sqlx::test(migrations = false)]
async fn a_text_this_person_does_not_read_is_never_overwritten(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let (receivable, _) = api.receivable_of(payment["id"].as_str().unwrap()).await;
    let uri = format!("/titles/{receivable}");
    let edit = async |granted: &[&str], description: &str| {
        let body = Some(json!({ "description": description }));
        let who = Who::Member(granted);
        api.send(&api.finance, api.farm, who, Method::PATCH, &uri, body)
            .await
    };
    let clerk = ["title:read", "title:update"];
    let payroll = ["title:read", "title:update", "payroll:read"];
    api.set_payroll(title, Some(true), false).await;

    let (status, body) = edit(&clerk, NEUTRAL).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["description"], NEUTRAL);
    let (status, body) = edit(&clerk, "Conserto").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "description");
    assert_eq!(api.stored_description(receivable).await, WRITTEN);
    assert!(api.audits("finance.title.update").await.is_empty());

    let (status, body) = edit(&payroll, "Conserto").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.stored_description(receivable).await, "Conserto");

    api.set_payroll(title, Some(false), false).await;
    let (status, body) = edit(&clerk, WRITTEN).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["description"], WRITTEN);
    let audited = api.audits("finance.title.update").await;
    let readers: Vec<&Value> = audited
        .iter()
        .map(|copy| &copy["read_permission"])
        .collect();
    assert_eq!(readers, [&json!("payroll:read"), &Value::Null]);
}

/// What B owes A for its payroll, paid with a card of B.
#[sqlx::test(migrations = false)]
async fn a_payroll_debt_between_companies_paid_by_card_is_a_payroll_entry(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let card = api.credit_card(api.grain).await;
    let mut body = purchase(
        id(&payment["expense"]["payable_title_id"]),
        &card,
        1_030,
        "2026-11-12",
        1,
    );
    body["card_id"] = json!(card.id);
    let (status, bought) = api
        .finance(api.grain, Method::POST, "/settlements", Some(body))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    let (entry, bill): (Uuid, Uuid) =
        sqlx::query_as("SELECT entry_id, bill_id FROM finance.card_installments")
            .fetch_one(&pool)
            .await
            .unwrap();
    let send = async |granted: &[&str], method: Method, uri: String, body: Option<Value>| {
        let who = Who::Member(granted);
        api.send(&api.finance, api.grain, who, method, &uri, body)
            .await
    };

    for (mark, category, hidden) in STATES {
        api.set_payroll(title, mark, category).await;
        for (granted, hidden) in [(CLERK, hidden), (PAYROLL, false)] {
            let uri = format!("/card-bills/{bill}");
            let (status, body) = send(granted, Method::GET, uri, None).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let line = &body["data"]["lines"][0];
            let text = if hidden { NEUTRAL } else { WRITTEN };
            assert_eq!(line["description"], text, "{mark:?} {category}");
            assert!(line["title_id"].is_string() && line["settlement_id"].is_string());
        }
        let uri = format!("/card-bills/{bill}");
        let (status, body) = api
            .send(&api.finance, api.grain, PAYS_BILLS, Method::GET, &uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let line = &body["data"]["lines"][0];
        for named in ["title_id", "settlement_id"] {
            assert_eq!(line[named].is_null(), hidden, "{named} {mark:?} {category}");
        }
        for (read, hidden) in [("title:read", hidden), ("payroll:read", false)] {
            let uri = format!("/card-entries/{entry}/move");
            let shift = Some(json!({ "shift": 0 }));
            let (status, body) = send(&["settlement:update", read], Method::POST, uri, shift).await;
            let expected = if hidden {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::OK
            };
            assert_eq!(status, expected, "{read} {mark:?} {category}: {body}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn who_may_not_see_the_pay_reads_only_the_date_and_the_amount_in_either_company(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let (_, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    api.settle_the_debt(8_000).await;
    let (status, refund) = api
        .refund(api.grain, PAYER, &paid["data"], 3_000, "2026-01-21")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");
    api.set_payroll(title, Some(true), true).await;

    for (company_id, entries) in [(api.farm, 3), (api.grain, 1)] {
        let whole = api.lines(company_id, Who::Owner, "/transactions").await;
        assert_eq!(whole.len(), entries);
        let expected: Vec<Value> = whole.iter().map(hidden_entry).collect();
        assert_eq!(
            api.lines(company_id, PAYS_BILLS, "/transactions").await,
            expected
        );

        let whole = api.lines(company_id, Who::Owner, PAY).await;
        let sides = ["amount", "interest", "discount", "expense", "account"];
        assert_eq!(
            api.lines(company_id, PAYS_BILLS, PAY).await,
            [hidden(&whole[0], &sides)]
        );
        for who in [
            Who::Owner,
            Who::Member(&["settlement:read", "transaction:read"]),
        ] {
            for uri in ["/transactions", PAY] {
                for line in api.lines(company_id, who, uri).await {
                    assert!(line["payroll_hidden"].is_null(), "{uri}: {line}");
                }
            }
        }

        let owners = api.lines(company_id, Who::Owner, "/settlements").await;
        assert!(!owners.is_empty());
        assert!(
            api.lines(company_id, PAYS_BILLS, "/settlements")
                .await
                .is_empty()
        );
    }

    let before = api.rows().await;
    let mut answers = Vec::new();
    for (payment, refund) in [
        (paid["data"]["id"].clone(), refund["data"]["id"].clone()),
        (json!(Uuid::now_v7()), json!(Uuid::now_v7())),
    ] {
        let uri = format!("{PAY}/{}", id(&payment));
        answers.push([
            api.call(api.grain, PAYS_BILLS, Method::GET, &uri, None)
                .await,
            api.reverse(api.grain, PAYS_BILLS, &payment).await,
            api.refund(
                api.grain,
                PAYS_BILLS,
                &json!({ "id": payment }),
                100,
                "2026-01-22",
            )
            .await,
            api.undo_refund(api.grain, PAYS_BILLS, &json!({ "data": { "id": refund } }))
                .await,
        ]);
    }
    for (status, body) in &answers[0] {
        assert_eq!(*status, StatusCode::NOT_FOUND, "{body}");
    }
    assert_eq!(answers[0], answers[1]);
    assert_eq!(api.rows().await, before);

    api.set_payroll(title, Some(false), false).await;
    let uri = format!("{PAY}/{}", id(&paid["data"]["id"]));
    let (status, body) = api
        .call(api.grain, PAYS_BILLS, Method::GET, &uri, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test(migrations = false)]
async fn every_entry_of_pay_is_hidden_and_no_filter_tells_which_one_it_is(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.credit_card(api.grain).await;
    let title = api.payable(1_000).await;
    let mut body = purchase(title, &card, 1_000, "2026-01-20", 1);
    body["card_id"] = json!(card.id);
    let (status, bought) = api
        .finance(api.grain, Method::POST, "/settlements", Some(body))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    let entry: Uuid = sqlx::query_scalar("SELECT id FROM finance.card_entries")
        .fetch_one(&pool)
        .await
        .unwrap();
    let categories: Vec<Uuid> = {
        let ordinary = api.payable(500).await;
        sqlx::query_scalar(
            "SELECT category_id FROM finance.titles WHERE id = ANY($1) ORDER BY id = $2 DESC",
        )
        .bind(vec![title, ordinary])
        .bind(title)
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    for (entry_id, category_id, amount) in
        [(Some(entry), None, 300), (None, Some(categories[0]), 200)]
    {
        RegisterRefundUseCase::new(repositories(&pool))
            .handle(
                &api.actor(api.grain, Who::Owner),
                RegisterRefundRequest {
                    card_id: card.id,
                    amount,
                    refunded_on: date("2026-01-21"),
                    entry_id,
                    category_id,
                    retry: RequestKey {
                        key: Uuid::now_v7(),
                        request_hash: "a".repeat(64),
                    },
                },
            )
            .await
            .unwrap();
    }
    let account = api.account(api.grain, "Caixa", "2026-01-01").await;
    for category in &categories {
        let (status, body) = api
            .finance(
                api.grain,
                Method::POST,
                "/transactions",
                Some(json!({
                    "account_id": account, "direction": "out", "amount": 700,
                    "occurred_on": "2026-01-22", "description": "Conta de janeiro",
                    "category_id": category,
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let planting = Uuid::now_v7();
    sqlx::query("UPDATE finance.transactions SET planting_id = $1 WHERE origin = 'manual'")
        .bind(planting)
        .execute(&pool)
        .await
        .unwrap();
    api.set_payroll(title, Some(false), true).await;

    let whole = api.lines(api.grain, Who::Owner, "/transactions").await;
    assert_eq!(whole.len(), 5);
    let ids: Vec<Uuid> = whole.iter().map(|line| id(&line["id"])).collect();
    let pay = find_payroll_among(&pool, api.grain, &ids).await.unwrap();
    assert_eq!(pay.len(), 4);
    let expected: Vec<Value> = whole
        .iter()
        .map(|line| match pay.contains(&id(&line["id"])) {
            true => hidden_entry(line),
            false => line.clone(),
        })
        .collect();
    assert_eq!(
        api.lines(api.grain, PAYS_BILLS, "/transactions").await,
        expected
    );

    for (filter, every, seen) in [
        (format!("category_id={}", categories[0]), 2, 0),
        (format!("category_id={}", categories[1]), 1, 1),
        (format!("planting_id={planting}"), 2, 1),
    ] {
        let uri = format!("/transactions?{filter}");
        assert_eq!(
            api.lines(api.grain, Who::Owner, &uri).await.len(),
            every,
            "{uri}"
        );
        let lines = api.lines(api.grain, PAYS_BILLS, &uri).await;
        assert_eq!(lines.len(), seen, "{uri}");
        assert!(lines.iter().all(|line| line["payroll_hidden"].is_null()));
    }
}
