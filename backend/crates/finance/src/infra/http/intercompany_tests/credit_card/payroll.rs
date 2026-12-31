//! A payroll bill of B paid with an account or a card of A: who can't see the payroll reads
//! "Pagamento de pessoal" where its description would come, in both companies.
use std::collections::HashSet;

use super::*;
use crate::application::repositories::traits::sharing_repository::SharingRepository;
use crate::infra::database::sharing_repository::PgSharingRepository;

const CLERK: &[&str] = &["title:read", "settlement:read", "transaction:read"];
const PAYROLL: &[&str] = &[
    "title:read",
    "settlement:read",
    "transaction:read",
    "payroll:read",
];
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

impl Api {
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
