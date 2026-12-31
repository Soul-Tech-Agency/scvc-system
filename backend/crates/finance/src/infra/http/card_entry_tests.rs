use super::*;
use crate::application::usecases::document::read::GetDocumentUseCase;
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::infra::database::document_tests::{Docs, form, pdf};
use crate::infra::database::payroll_queries::{find_payroll_titles, find_unlinked_payroll_titles};
use crate::infra::database::queries::{
    find_category_expenses, find_payroll_record_ids, find_planting_expenses,
};

const OVER: &str = "card_refund_over_purchase";

impl Api {
    async fn try_entry(&self, card: &Value, route: &str, body: Value) -> (StatusCode, Value) {
        self.keyed(
            None,
            &format!("{}/{route}", at("cards", card)),
            Uuid::now_v7(),
            &body,
        )
        .await
    }

    async fn charge(&self, card: &Value, amount: i64, on: &str) -> Value {
        let body = charge_body(&self.category("Energia").await, amount, on);
        let (status, answer) = self.try_entry(card, "charges", body).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer["data"].clone()
    }

    async fn refund(&self, card: &Value, entry: &str, amount: i64, on: &str) -> Value {
        let (status, answer) = self
            .try_entry(card, "refunds", refund_body(entry, amount, on))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer["data"].clone()
    }

    async fn refund_code(
        &self,
        card: &Value,
        entry: &str,
        amount: i64,
        on: &str,
    ) -> (StatusCode, String) {
        code(
            self.try_entry(card, "refunds", refund_body(entry, amount, on))
                .await,
        )
    }

    async fn moved(&self, entry: &str, shift: i16) -> (StatusCode, Value) {
        self.owner(
            Method::POST,
            &format!("/card-entries/{entry}/move"),
            Some(json!({ "shift": shift })),
        )
        .await
    }

    async fn carried(&self, bill: &Value, parts: i16, expected: i64) -> (StatusCode, Value) {
        self.owner(
            Method::POST,
            &format!("{}/carry", at("card-bills", bill)),
            Some(json!({ "parts": parts, "expected_open_amount": expected })),
        )
        .await
    }

    async fn undone(&self, entry: &str) -> (StatusCode, Value) {
        self.owner(Method::DELETE, &format!("/card-entries/{entry}"), None)
            .await
    }

    async fn bought_as(&self, category: &str, card: &Value, amount: i64, on: &str) {
        let title = self
            .created(
                "/titles",
                json!({
                    "kind": "payable", "description": "Outra conta",
                    "category_id": self.category(category).await,
                    "installments": [{ "due_on": "2026-04-10", "amount": amount }]
                }),
            )
            .await;
        self.created("/settlements", purchase(&title, card, amount, on, 1))
            .await;
    }

    async fn make_energy_payroll(&self) {
        sqlx::query(
            "UPDATE finance.categories SET is_payroll = true
             WHERE company_id = $1 AND name = 'Energia'",
        )
        .bind(self.company_id)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// The entry of a purchase, by its settlement.
    async fn entry_of(&self, bought: &Value) -> String {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT e.id FROM finance.card_entries e
             JOIN finance.transactions t ON t.id = e.transaction_id
             WHERE t.origin = 'settlement' AND t.origin_id = $1",
        )
        .bind(id(bought).parse::<Uuid>().unwrap())
        .fetch_one(&self.pool)
        .await
        .unwrap()
        .to_string()
    }

    async fn detail(&self, card: &Value, due_on: &str) -> Value {
        let bill = self.bill_due(card, due_on).await;
        self.ok(Method::GET, &at("card-bills", &bill), None).await["data"].clone()
    }

    /// "Energia" done in a month of 2026.
    async fn done(&self, month: &str) -> i64 {
        let last = if month == "02" { 28 } else { 31 };
        let report = self
            .ok(
                Method::GET,
                &format!("/finance/reports/categories?from=2026-{month}-01&to=2026-{month}-{last}"),
                None,
            )
            .await;
        report["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["category_name"] == "Energia")
            .map_or(0, |line| line["done"].as_i64().unwrap())
    }

    async fn reports(&self) -> Vec<Value> {
        let mut read = Vec::new();
        for report in ["categories", "expenses"] {
            read.push(
                self.ok(
                    Method::GET,
                    &format!("/finance/reports/{report}?from=2026-01-01&to=2026-05-31"),
                    None,
                )
                .await,
            );
        }
        read
    }
}

fn charge_body(category: &str, amount: i64, on: &str) -> Value {
    json!({
        "amount": amount, "occurred_on": on, "description": "Anuidade", "category_id": category
    })
}

fn refund_body(entry: &str, amount: i64, on: &str) -> Value {
    json!({ "amount": amount, "refunded_on": on, "entry_id": entry })
}

fn code((status, answer): (StatusCode, Value)) -> (StatusCode, String) {
    let code = answer["error"]["code"].as_str().unwrap_or_default();
    (status, code.to_string())
}

fn ok_code() -> (StatusCode, String) {
    (StatusCode::NO_CONTENT, String::new())
}

fn not_found() -> (StatusCode, String) {
    (StatusCode::NOT_FOUND, "not_found".to_string())
}

fn dues(entry: &Value) -> Vec<(&str, i64)> {
    entry["bills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bill| {
            (
                bill["due_on"].as_str().unwrap(),
                bill["amount"].as_i64().unwrap(),
            )
        })
        .collect()
}

async fn with_card(pool: &PgPool) -> (Api, Value, Value) {
    let api = closing_api(pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    (api, bank, card)
}

#[sqlx::test(migrations = false)]
async fn ac_20_the_rest_of_a_bill_goes_to_the_next_one_and_comes_back(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    api.bought(&card, 100_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    api.pay(&bill, payment(&bank, 40_000, 100_000, "2026-02-04"))
        .await;
    let owed = api.balance_of(&card["credit"]["account_id"]).await;
    let reports = api.reports().await;

    let (status, answer) = api.carried(&bill, 1, 60_000).await;

    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let carry = &answer["data"];
    assert_eq!(carry["kind"], "carry");
    assert_eq!(carry["occurred_on"], Value::Null);
    assert_eq!(dues(carry), [("2026-03-05", 60_000)]);
    let old = api.detail(&card, "2026-02-05").await;
    assert_eq!(old["bill"]["total"], 100_000);
    assert_eq!(old["bill"]["open_amount"], 0);
    assert_eq!(
        old["carries"],
        json!([{
            "entry_id": carry["id"], "amount": 60_000, "parts": 1,
            "first_due_on": "2026-03-05", "reversed": false
        }])
    );
    let next = api.detail(&card, "2026-03-05").await;
    assert_eq!(next["bill"]["open_amount"], 60_000);
    assert_eq!(
        next["lines"][0]["description"],
        "Saldo da fatura de 05/02/2026"
    );
    assert_eq!(api.balance_of(&card["credit"]["account_id"]).await, owed);
    assert_eq!(api.reports().await, reports);
    api.assert_the_bills_are_the_balance(&card).await;

    assert_eq!(code(api.undone(&id(carry)).await), ok_code());
    assert_eq!(
        api.bill_due(&card, "2026-02-05").await["open_amount"],
        60_000
    );
    assert_eq!(api.bill_due(&card, "2026-03-05").await["open_amount"], 0);
    assert_eq!(
        api.detail(&card, "2026-02-05").await["carries"][0]["reversed"],
        true
    );
    assert_eq!(code(api.undone(&id(carry)).await), not_found());
    api.assert_the_bills_are_the_balance(&card).await;
}

#[sqlx::test(migrations = false)]
async fn ac_20b_the_rest_in_three_parts_enters_three_bills(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    api.bought(&card, 60_001, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;

    let (status, answer) = api.carried(&bill, 3, 60_001).await;

    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(
        dues(&answer["data"]),
        [
            ("2026-03-05", 20_001),
            ("2026-04-05", 20_000),
            ("2026-05-05", 20_000)
        ]
    );
    assert_eq!(
        api.detail(&card, "2026-04-05").await["lines"][0]["description"],
        "Saldo da fatura de 05/02/2026 (2 de 3)"
    );
    api.assert_the_bills_are_the_balance(&card).await;

    let second = api.bill_due(&card, "2026-04-05").await;
    let paid = api
        .pay(&second, payment(&bank, 1, 20_000, "2026-04-05"))
        .await;
    assert_eq!(
        code(api.undone(&id(&answer["data"])).await),
        refused("card_bill_has_payment")
    );
    api.owner(Method::DELETE, &at("card-bill-payments", &paid), None)
        .await;
    assert_eq!(code(api.undone(&id(&answer["data"])).await), ok_code());
}

#[sqlx::test(migrations = false)]
async fn only_all_the_rest_of_a_closed_bill_goes_and_once(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let now = today();
    api.bought(&card, 1_000, "2026-01-20", 1).await;
    let current = api.bought(&card, 700, &now.to_string(), 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let open = json!({ "id": current["bills"][0]["bill_id"] });

    assert_eq!(
        code(api.carried(&open, 1, 700).await),
        refused("card_bill_open")
    );
    assert_eq!(
        code(api.carried(&bill, 1, 999).await),
        (StatusCode::CONFLICT, "conflict".to_string())
    );
    for parts in [0, 100] {
        assert_eq!(
            code(api.carried(&bill, parts, 1_000).await),
            refused("invalid")
        );
    }

    let (one, other) = tokio::join!(api.carried(&bill, 1, 1_000), api.carried(&bill, 1, 1_000));

    let mut statuses = [one.0.as_u16(), other.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    assert_eq!(api.count("card_carries").await, 1);
    assert_eq!(
        code(api.carried(&bill, 1, 0).await),
        refused("invalid"),
        "nothing is open"
    );
}

#[sqlx::test(migrations = false)]
async fn ac_21_a_purchase_moves_with_all_its_installments_and_back(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 90_000, "2026-01-24", 3).await;
    let entry = api.entry_of(&bought).await;
    let before = api.bills(&card).await;
    let reports = api.reports().await;

    let (status, answer) = api.moved(&entry, 1).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["data"]["shift"], 1);
    assert_eq!(answer["data"]["occurred_on"], "2026-01-24");
    assert_eq!(
        dues(&answer["data"]),
        [
            ("2026-03-05", 30_000),
            ("2026-04-05", 30_000),
            ("2026-05-05", 30_000)
        ]
    );
    assert_eq!(api.reports().await, reports);
    assert_eq!(
        api.detail(&card, "2026-03-05").await["lines"][0]["shift"],
        1
    );
    api.assert_the_bills_are_the_balance(&card).await;

    let audited = async || -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE payload::text LIKE '%finance.card_entry.move%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let once = audited().await;
    assert_eq!(once, 1);
    let (status, again) = api.moved(&entry, 1).await;
    assert_eq!((status, &again), (StatusCode::OK, &answer));
    assert_eq!(audited().await, once);
    for shift in [-2, 2] {
        assert_eq!(code(api.moved(&entry, shift).await), refused("invalid"));
    }

    assert_eq!(api.moved(&entry, 0).await.0, StatusCode::OK);
    let after: Vec<_> = api
        .bills(&card)
        .await
        .into_iter()
        .filter(|(_, total, _)| *total != 0)
        .collect();
    assert_eq!(after, before);
    let (status, earlier) = api.moved(&entry, -1).await;
    assert_eq!(status, StatusCode::OK, "{earlier}");
    assert_eq!(dues(&earlier["data"])[0], ("2026-01-05", 30_000));
    api.assert_the_bills_are_the_balance(&card).await;
}

#[sqlx::test(migrations = false)]
async fn a_move_leaves_no_paid_bill_and_enters_no_checked_one(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let paid = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let paid = api.entry_of(&paid).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let payment = api.pay(&bill, payment(&bank, 1, 1_000, "2026-02-05")).await;

    assert_eq!(
        code(api.moved(&paid, 1).await),
        refused("card_bill_has_payment")
    );
    api.owner(Method::DELETE, &at("card-bill-payments", &payment), None)
        .await;
    let later = api.bought(&card, 500, "2026-02-20", 1).await;
    let later = api.entry_of(&later).await;
    let account = &card["credit"]["account_id"];
    api.first_close(account, "2026-01").await;
    let (status, closed) = api.close_month(account, "2026-01", 1_000).await;
    assert_eq!(status, StatusCode::CREATED, "{closed}");

    assert_eq!(code(api.moved(&paid, 1).await), refused("period_closed"));
    assert_eq!(code(api.moved(&later, -1).await), refused("period_closed"));
    assert_eq!(api.moved(&later, 1).await.0, StatusCode::OK);
    let (status, carried) = api.carried(&bill, 1, 1_000).await;
    assert_eq!(status, StatusCode::CREATED, "{carried}");
    assert_eq!(code(api.undone(&id(&carried["data"])).await), ok_code());
    api.assert_the_bills_are_the_balance(&card).await;
}

#[sqlx::test(migrations = false)]
async fn ac_22_a_charge_is_an_expense_of_its_date_that_only_its_entry_undoes(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;

    let charge = api.charge(&card, 4_500, "2026-02-10").await;

    assert_eq!(charge["kind"], "charge");
    assert_eq!(dues(&charge), [("2026-03-05", 4_500)]);
    assert_eq!(api.done("02").await, 4_500);
    api.assert_the_bills_are_the_balance(&card).await;
    let lines = api
        .ok(
            Method::GET,
            &format!(
                "/transactions?account_id={}",
                card["credit"]["account_id"].as_str().unwrap()
            ),
            None,
        )
        .await;
    let line = &lines["data"][0];
    assert_eq!(line["origin"], "manual");
    let uri = at("transactions", line);
    assert_eq!(
        api.error(Method::DELETE, &uri, reversal()).await,
        refused("transaction_on_card")
    );
    assert_eq!(
        api.error(
            Method::PATCH,
            &uri,
            Some(json!({ "version": 0, "description": "x" }))
        )
        .await,
        refused("transaction_on_card")
    );

    assert_eq!(api.moved(&id(&charge), 1).await.0, StatusCode::OK);
    assert_eq!(code(api.undone(&id(&charge)).await), ok_code());
    assert_eq!(api.done("02").await, 0);
    assert_eq!(api.balance_of(&card["credit"]["account_id"]).await, 0);
    let shown = api.detail(&card, "2026-04-05").await;
    assert_eq!(shown["lines"][0]["reversed"], true);
    assert_eq!(shown["bill"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_wrong_charge_writes_nothing(pool: PgPool) {
    let (api, bank, _) = with_card(&pool).await;
    let card = api
        .credit_card(
            &bank,
            NewCard {
                name: "Outro cartão",
                controlled_from: "2026-01-10",
                ..NewCard::default()
            },
        )
        .await;
    let expense = api.category("Energia").await;
    let income = api.category("Venda de grão").await;

    for (body, expected) in [
        (charge_body(&expense, 0, "2026-01-20"), refused("invalid")),
        (
            charge_body(&expense, 5, "2026-01-09"),
            refused("card_before_start"),
        ),
        (
            charge_body(&expense, 5, &(today() + Duration::days(1)).to_string()),
            refused("invalid"),
        ),
        (
            charge_body(&income, 5, "2026-01-20"),
            refused("category_kind_mismatch"),
        ),
        (
            charge_body(&Uuid::now_v7().to_string(), 5, "2026-01-20"),
            not_found(),
        ),
    ] {
        assert_eq!(
            code(api.try_entry(&card, "charges", body.clone()).await),
            expected,
            "{body}"
        );
    }
    let uri = format!("{}/charges", at("cards", &card));
    assert_eq!(
        api.error(
            Method::POST,
            &uri,
            Some(charge_body(&expense, 5, "2026-01-20"))
        )
        .await,
        (StatusCode::BAD_REQUEST, "bad_request".to_string()),
        "the key is required"
    );
    api.close(&card["credit"]["account_id"], "2026-01-01", "counted")
        .await;
    assert_eq!(
        code(
            api.try_entry(&card, "charges", charge_body(&expense, 5, "2026-01-20"))
                .await
        ),
        refused("period_closed")
    );
    assert_eq!(api.count("card_entries").await, 0);
}

#[sqlx::test(migrations = false)]
async fn ac_23_a_refund_lowers_the_expense_and_never_passes_the_purchase(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 30_000, "2026-01-10", 1).await;
    let entry = api.entry_of(&bought).await;

    let tomorrow = (today() + Duration::days(1)).to_string();
    assert_eq!(
        api.refund_code(&card, &entry, 10_000, &tomorrow).await,
        refused("invalid")
    );
    let refund = api.refund(&card, &entry, 10_000, "2026-01-28").await;

    assert_eq!(refund["kind"], "credit");
    assert_eq!(refund["amount"], -10_000);
    assert_eq!(dues(&refund), [("2026-03-05", -10_000)]);
    assert_eq!(api.done("01").await, 20_000);
    assert!(json!(api.reports().await[1]).to_string().contains("20000"));
    let title = api
        .ok(
            Method::GET,
            &format!("/titles/{}", bought["title_id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(title["data"]["status"], "settled");
    assert_eq!(
        api.detail(&card, "2026-03-05").await["lines"][0]["description"],
        "Reembolso: Energia"
    );
    api.assert_the_bills_are_the_balance(&card).await;
    assert_eq!(
        api.refund_code(&card, &entry, 20_001, "2026-01-29").await,
        refused(OVER)
    );
    assert_eq!(
        api.error(Method::DELETE, &at("settlements", &bought), reversal())
            .await,
        refused("card_purchase_has_refund")
    );
    let account = card["credit"]["account_id"].as_str().unwrap();
    let lines = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={account}"),
            None,
        )
        .await;
    let line = lines["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["origin"] == "card_refund")
        .unwrap();
    assert_eq!(
        api.error(Method::DELETE, &at("transactions", line), reversal())
            .await,
        refused("transaction_on_card")
    );

    assert_eq!(code(api.undone(&id(&refund)).await), ok_code());
    assert_eq!(api.done("01").await, 30_000);
    let (status, _) = api
        .owner(Method::DELETE, &at("settlements", &bought), reversal())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(api.balance_of(&card["credit"]["account_id"]).await, 0);
}

#[sqlx::test(migrations = false)]
async fn ac_24_and_25_a_refund_after_the_payment_passes_on_as_credit(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let bought = api.bought(&card, 30_000, "2026-01-10", 1).await;
    let entry = api.entry_of(&bought).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    api.pay(&bill, payment(&bank, 30_000, 30_000, "2026-02-05"))
        .await;

    api.refund(&card, &entry, 10_000, "2026-02-10").await;

    assert_eq!(api.done("02").await, -10_000);
    let paid = api.bill_due(&card, "2026-02-05").await;
    assert_eq!(
        (&paid["total"], &paid["state"]),
        (&json!(30_000), &json!("paid"))
    );
    let in_credit = api.bill_due(&card, "2026-03-05").await;
    assert_eq!(
        (&in_credit["open_amount"], &in_credit["state"]),
        (&json!(0), &json!("paid"))
    );
    api.assert_the_bills_are_the_balance(&card).await;

    api.bought(&card, 15_000, "2026-03-10", 1).await;
    assert_eq!(
        api.bill_due(&card, "2026-04-05").await["open_amount"],
        5_000
    );
    let shown = api.preview(&card, 4_000, "2026-02-12", 1).await;
    assert_eq!(shown["bills"][0]["open_amount"], 0);
    assert_eq!(
        shown["reopened"],
        json!([{ "due_on": "2026-04-05", "open_amount": 9_000 }])
    );
    let blind = api
        .call(
            Some(PAY),
            Method::GET,
            &Api::preview_uri(&card, 4_000, "2026-02-12", 1),
            None,
        )
        .await;
    assert_eq!(blind.1["data"]["reopened"], json!([]));
    api.bought(&card, 4_000, "2026-02-12", 1).await;
    assert_eq!(
        api.bill_due(&card, "2026-04-05").await["open_amount"],
        9_000
    );
    api.assert_the_bills_are_the_balance(&card).await;
}

#[sqlx::test(migrations = false)]
async fn a_refund_takes_one_origin_of_this_card_or_a_category(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let other = api
        .credit_card(
            &bank,
            NewCard {
                name: "Outro cartão",
                ..NewCard::default()
            },
        )
        .await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let expense = api.category("Energia").await;
    let of_category = |category: &str| json!({ "amount": 300, "refunded_on": "2026-01-21", "category_id": category });
    let mut both = refund_body(&entry, 5, "2026-01-21");
    both["category_id"] = json!(expense);

    assert_eq!(
        api.refund_code(&other, &entry, 5, "2026-01-21").await,
        not_found()
    );
    for (body, expected) in [
        (both, refused("invalid")),
        (
            json!({ "amount": 5, "refunded_on": "2026-01-21" }),
            refused("invalid"),
        ),
        (
            of_category(&api.category("Venda de grão").await),
            refused("category_kind_mismatch"),
        ),
    ] {
        assert_eq!(
            code(api.try_entry(&card, "refunds", body.clone()).await),
            expected,
            "{body}"
        );
    }
    let (status, credit) = api.try_entry(&card, "refunds", of_category(&expense)).await;
    assert_eq!(status, StatusCode::CREATED, "{credit}");
    assert_eq!(api.done("01").await, 700);
    assert_eq!(
        api.refund_code(&card, &id(&credit["data"]), 5, "2026-01-21")
            .await,
        not_found(),
        "a refund isn't refunded"
    );

    let charge = api.charge(&card, 200, "2026-01-20").await;
    let back = api.refund(&card, &id(&charge), 200, "2026-01-21").await;
    assert_eq!(api.done("01").await, 700);
    assert_eq!(
        code(api.undone(&id(&charge)).await),
        refused("card_purchase_has_refund")
    );
    assert_eq!(code(api.undone(&id(&back)).await), ok_code());
    assert_eq!(code(api.undone(&id(&charge)).await), ok_code());
    assert_eq!(
        code(api.undone(&entry).await),
        not_found(),
        "a purchase leaves by its settlement"
    );
    api.assert_the_bills_are_the_balance(&card).await;
}

/// The loser of the race finds the refund of the other only under the card's lock.
#[sqlx::test(migrations = false)]
async fn two_refunds_at_once_never_pass_the_purchase(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.credit_cards WHERE card_id = $1 FOR UPDATE")
        .bind(id(&card).parse::<Uuid>().unwrap())
        .execute(&mut *held)
        .await
        .unwrap();

    let (one, other, _) = tokio::join!(
        api.refund_code(&card, &entry, 600, "2026-01-21"),
        api.refund_code(&card, &entry, 600, "2026-01-21"),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
            held.commit().await.unwrap();
        }
    );

    let mut found = [one, other];
    found.sort();
    assert_eq!(found, [(StatusCode::CREATED, String::new()), refused(OVER)]);
    assert_eq!(api.count("expense_refunds").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_same_charge_refund_and_carry_sent_again_are_saved_once(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let energia = api.category("Energia").await;
    let charges = format!("{}/charges", at("cards", &card));
    let refunds = format!("{}/refunds", at("cards", &card));
    let bill = api.bill_due(&card, "2026-02-05").await;
    let carry = format!("{}/carry", at("card-bills", &bill));

    for (uri, body) in [
        (&charges, charge_body(&energia, 500, "2026-01-21")),
        (&refunds, refund_body(&entry, 300, "2026-01-21")),
        (&carry, json!({ "expected_open_amount": 1_000 })),
    ] {
        let key = Uuid::now_v7();
        let before = api.count("card_entries").await;
        let (status, first) = api.keyed(None, uri, key, &body).await;
        assert_eq!(status, StatusCode::CREATED, "{first}");
        let again = api.keyed(None, uri, key, &body).await;
        assert_eq!(again, (StatusCode::OK, first.clone()), "{uri}");
        assert_eq!(api.count("card_entries").await, before + 1);

        assert_eq!(code(api.undone(&id(&first["data"])).await), ok_code());
        assert_eq!(
            code(api.keyed(None, uri, key, &body).await),
            refused("idempotency_record_removed"),
            "{uri}"
        );
    }

    let key = Uuid::now_v7();
    let body = charge_body(&energia, 500, "2026-01-21");
    let register: Option<&[&str]> = Some(&["transaction:create"]);
    let (_, charge) = api.keyed(register, &charges, key, &body).await;
    assert_eq!(
        code(
            api.keyed(
                register,
                &charges,
                key,
                &charge_body(&energia, 501, "2026-01-21")
            )
            .await
        ),
        refused("idempotency_key_reused")
    );
    assert_eq!(api.moved(&id(&charge["data"]), 1).await.0, StatusCode::OK);
    assert_eq!(
        code(api.keyed(register, &charges, key, &body).await),
        refused("idempotency_key_reused"),
        "where it went is for who reads the bills"
    );
}

#[sqlx::test(migrations = false)]
async fn every_entry_needs_its_permission_and_its_company(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let charge = api.charge(&card, 500, "2026-01-21").await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let purchase = api.entry_of(&bought).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let (_, carried) = api.carried(&bill, 1, 1_500).await;
    let carry = id(&carried["data"]);
    let forbidden = (StatusCode::FORBIDDEN, "forbidden".to_string());

    for (granted, entry) in [
        ("transaction:delete", &carry),
        ("settlement:update", &id(&charge)),
    ] {
        assert_eq!(
            code(
                api.call(
                    Some(&[granted]),
                    Method::DELETE,
                    &format!("/card-entries/{entry}"),
                    None
                )
                .await
            ),
            forbidden,
            "{granted}"
        );
    }

    let other = api.another_company();
    assert_eq!(code(other.moved(&purchase, 1).await), not_found());
    assert_eq!(code(other.undone(&id(&charge)).await), not_found());
    assert_eq!(code(other.carried(&bill, 1, 0).await), not_found());
    assert_eq!(
        other.refund_code(&card, &purchase, 5, "2026-01-21").await,
        not_found()
    );
    assert_eq!(
        code(
            other
                .try_entry(
                    &card,
                    "charges",
                    charge_body(&Uuid::now_v7().to_string(), 5, "2026-01-21")
                )
                .await
        ),
        not_found()
    );
}

/// AC-40 with every writer of C3 mixed with purchases and payments.
#[sqlx::test(migrations = false)]
async fn ac_40_the_new_entries_keep_the_bills_equal_to_the_balance(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let category = api.category("Energia").await;
    let mut dice = Dice(2_026);
    let mut entries: Vec<String> = Vec::new();
    let mut accepted = 0;
    for _ in 0..80 {
        let on = format!("2026-0{}-{:02}", 1 + dice.roll(4), 1 + dice.roll(28));
        let amount = 100 + dice.roll(20_000);
        let picked = if entries.is_empty() {
            Uuid::now_v7().to_string()
        } else {
            entries[dice.roll(entries.len() as u64) as usize].clone()
        };
        let due_on = format!("2026-0{}-05", 2 + dice.roll(4));
        let bill = api
            .ok(
                Method::GET,
                &format!("{}/bills?per_page=100", at("cards", &card)),
                None,
            )
            .await["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|bill| bill["due_on"] == due_on.as_str())
            .cloned();
        let (status, answer) = match dice.roll(8) {
            0 | 1 => {
                let bought = api
                    .bought(&card, amount, &on, 1 + dice.roll(4) as i16)
                    .await;
                entries.push(api.entry_of(&bought).await);
                continue;
            }
            2 => {
                api.try_entry(&card, "charges", charge_body(&category, amount, &on))
                    .await
            }
            3 => {
                api.try_entry(&card, "refunds", refund_body(&picked, amount, &on))
                    .await
            }
            4 => api.moved(&picked, dice.roll(3) as i16 - 1).await,
            5 => api.undone(&picked).await,
            roll => {
                let Some(bill) = bill else { continue };
                let owed = bill["open_amount"].as_i64().unwrap();
                if roll == 6 {
                    api.carried(&bill, 1 + dice.roll(3) as i16, owed).await
                } else {
                    api.try_pay(&bill, payment(&bank, 1 + owed / 2, owed, "2026-05-10"))
                        .await
                }
            }
        };
        assert!(
            matches!(status.as_u16(), 200 | 201 | 204 | 404 | 422),
            "{status} {answer}"
        );
        if status.is_success() {
            accepted += 1;
        }
        if status == StatusCode::CREATED && answer["data"]["kind"].is_string() {
            entries.push(id(&answer["data"]));
        }
        api.assert_the_bills_are_the_balance(&card).await;
    }

    assert!(accepted > 15, "{accepted}");
    assert!(api.count("card_carries").await > 0);
    assert!(api.count("expense_refunds").await > 0);
}

#[sqlx::test(migrations = false)]
async fn the_export_and_the_purge_know_the_refunds(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    api.refund(&card, &entry, 300, "2026-01-21").await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    assert_eq!(api.carried(&bill, 2, 700).await.0, StatusCode::CREATED);

    let files = export_company(&pool, api.company_id).await.unwrap();
    let rows = |path: &str| -> Vec<String> {
        let entry = files.iter().find(|entry| entry.path() == path).unwrap();
        String::from_utf8(entry.bytes().to_vec())
            .unwrap()
            .lines()
            .skip(1)
            .map(str::to_owned)
            .collect()
    };
    let refunds = rows("financeiro/reembolsos.csv");
    assert_eq!(refunds.len(), 1);
    assert!(refunds[0].contains(";Baixa;"), "{}", refunds[0]);
    assert!(refunds[0].contains(&id(&bought)));
    assert_eq!(
        rows("financeiro/saldos_passados_entre_faturas.csv").len(),
        1
    );

    let repository = PgCompanyDataRepository::new(pool.clone());
    assert_eq!(
        repository
            .count(api.company_id)
            .await
            .unwrap()
            .expense_refunds,
        1
    );
    let done = repository
        .purge(
            api.company_id,
            &ActionPerformed::new(
                &api.as_owner(),
                "finance.company_purged",
                "company",
                api.company_id,
            ),
            &inbox("finance.company_purged"),
        )
        .await
        .unwrap();
    assert!(done);
    assert!(repository.count(api.company_id).await.unwrap().is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_refund_of_a_payroll_expense_is_a_payroll_record(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let refund = api.refund(&card, &entry, 300, "2026-02-21").await;
    let charge = api.charge(&card, 200, "2026-01-21").await;
    let found = async || {
        find_payroll_record_ids(&pool, api.company_id)
            .await
            .unwrap()
    };
    let refund: Uuid = id(&refund).parse().unwrap();
    let charge: Uuid = id(&charge).parse().unwrap();
    assert!(!found().await.contains(&refund));

    api.make_energy_payroll().await;

    let known = found().await;
    assert!(known.contains(&refund));
    assert!(known.contains(&charge));
}

#[sqlx::test(migrations = false)]
async fn a_payroll_entry_is_removed_only_with_payroll_read(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let charge = api.charge(&card, 200, "2026-01-21").await;
    api.refund(&card, &id(&charge), 50, "2026-01-22").await;
    let free = api.charge(&card, 300, "2026-01-21").await;
    api.make_energy_payroll().await;
    let remove = async |granted: Option<&'static [&'static str]>, entry: &Value| {
        code(
            api.call(granted, Method::DELETE, &at("card-entries", entry), None)
                .await,
        )
    };
    let clerk: Option<&'static [&'static str]> = Some(&["transaction:delete"]);
    let payroll: Option<&'static [&'static str]> = Some(&["transaction:delete", "payroll:read"]);

    assert_eq!(remove(clerk, &charge).await, not_found());
    assert_eq!(remove(clerk, &free).await, not_found());
    assert_ne!(remove(payroll, &charge).await, not_found());
    assert_eq!(remove(payroll, &free).await, ok_code());
}

#[sqlx::test(migrations = false)]
async fn a_payroll_entry_is_moved_only_with_payroll_read(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let charge = api.charge(&card, 200, "2026-01-21").await;
    api.make_energy_payroll().await;
    let uri = format!("{}/move", at("card-entries", &charge));
    let moved = async |granted: Option<&'static [&'static str]>, shift: i16| {
        api.call(granted, Method::POST, &uri, Some(json!({ "shift": shift })))
            .await
    };
    let clerk: Option<&'static [&'static str]> = Some(&["settlement:update", "title:read"]);

    for shift in [0, 1] {
        assert_eq!(code(moved(clerk, shift).await), not_found());
    }
    let (status, answer) = moved(Some(&["settlement:update", "payroll:read"]), 1).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn a_refund_of_a_payroll_expense_is_a_payroll_entry(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let charge = api.charge(&card, 200, "2026-01-21").await;
    let mut refunds = Vec::new();
    for entry in [api.entry_of(&bought).await, id(&charge)] {
        refunds.push(id(&api.refund(&card, &entry, 50, "2026-01-22").await));
    }
    let of_category = json!({
        "amount": 50, "refunded_on": "2026-01-22", "category_id": api.category("Energia").await
    });
    let (status, answer) = api.try_entry(&card, "refunds", of_category).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    refunds.push(id(&answer["data"]));
    api.make_energy_payroll().await;
    let clerk: Option<&[&str]> = Some(&["transaction:delete", "settlement:update"]);
    let payroll: Option<&[&str]> = Some(&["transaction:delete", "payroll:read"]);

    for refund in &refunds {
        let uri = format!("/card-entries/{refund}");
        let shift = Some(json!({ "shift": 1 }));
        assert_eq!(
            code(
                api.call(clerk, Method::POST, &format!("{uri}/move"), shift)
                    .await
            ),
            not_found()
        );
        assert_eq!(
            code(api.call(clerk, Method::DELETE, &uri, None).await),
            not_found()
        );
        assert_eq!(
            code(api.call(payroll, Method::DELETE, &uri, None).await),
            ok_code()
        );
    }
}

#[sqlx::test(migrations = false)]
async fn only_who_sees_the_payroll_refunds_a_payroll_purchase_or_charge(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let charge = id(&api.charge(&card, 200, "2026-01-21").await);
    api.make_energy_payroll().await;
    let uri = format!("{}/refunds", at("cards", &card));
    let clerk: Option<&[&str]> = Some(&["transaction:create", "title:read"]);
    let payroll: Option<&[&str]> = Some(&["transaction:create", "payroll:read"]);

    for entry in [&entry, &charge] {
        for (amount, on) in [
            (100, "2026-02-21"),
            (5_000, "2026-02-21"),
            (100, "2020-01-01"),
        ] {
            let body = refund_body(entry, amount, on);
            assert_eq!(
                code(api.keyed(clerk, &uri, Uuid::now_v7(), &body).await),
                not_found()
            );
        }
        let body = refund_body(entry, 100, "2026-02-21");
        let (status, answer) = api.keyed(payroll, &uri, Uuid::now_v7(), &body).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
    }

    let descriptions = async |granted: Option<&'static [&'static str]>, due_on: &str| {
        let bill = api.bill_due(&card, due_on).await;
        let (_, answer) = api
            .call(granted, Method::GET, &at("card-bills", &bill), None)
            .await;
        answer["data"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["description"].as_str().unwrap().to_string())
            .collect::<BTreeSet<_>>()
    };
    let hidden = BTreeSet::from(["Pagamento de pessoal".to_string()]);
    let reads: Option<&'static [&'static str]> = Some(&["title:read"]);
    assert_eq!(descriptions(reads, "2026-02-05").await, hidden);
    assert_eq!(descriptions(reads, "2026-03-05").await, hidden);
    assert_eq!(
        descriptions(None, "2026-03-05").await,
        BTreeSet::from(["Reembolso no cartão".to_string()])
    );

    api.bought_as("Impostos", &card, 5_000, "2026-02-21").await;
    let bill = api.bill_due(&card, "2026-03-05").await;
    for (granted, refund) in [
        (reads, "Pagamento de pessoal"),
        (None, "Reembolso no cartão"),
    ] {
        let (_, answer) = api
            .call(granted, Method::GET, &at("card-bills", &bill), None)
            .await;
        let lines: BTreeSet<(&str, bool)> = answer["data"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| {
                (
                    line["description"].as_str().unwrap(),
                    line["payroll"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            BTreeSet::from([(refund, true), ("Outra conta", false)])
        );
    }
    api.pay(&bill, payment(&bank, 1, 4_800, "2026-03-05")).await;
    let restricted = async |granted: Option<&'static [&'static str]>| {
        let (_, answer) = api
            .call(granted, Method::GET, &at("card-bills", &bill), None)
            .await;
        answer["data"]["payments"][0]["documents_restricted"].clone()
    };
    assert_eq!(
        restricted(reads).await,
        true,
        "the bill holds only refunds of a payroll purchase"
    );
    assert_eq!(restricted(None).await, false);
}

#[sqlx::test(migrations = false)]
async fn a_payroll_category_is_unknown_on_a_card_to_who_does_not_see_the_payroll(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let payroll = api.category("Energia").await;
    let ordinary = api.category("Impostos").await;
    let unknown = Uuid::now_v7().to_string();
    api.make_energy_payroll().await;
    let send = async |granted: Option<&[&str]>, route: &str, body: Value| {
        let uri = format!("{}/{route}", at("cards", &card));
        api.keyed(granted, &uri, Uuid::now_v7(), &body).await
    };
    let body = |route: &str, category: &str| match route {
        "charges" => charge_body(category, 100, "2026-01-21"),
        _ => json!({ "amount": 100, "refunded_on": "2026-01-21", "category_id": category }),
    };
    let clerk: Option<&[&str]> = Some(&["transaction:create"]);
    let sees_payroll: Option<&[&str]> = Some(&["transaction:create", "payroll:read"]);

    for route in ["charges", "refunds"] {
        let refused = send(clerk, route, body(route, &payroll)).await;
        assert_eq!(refused, send(clerk, route, body(route, &unknown)).await);
        assert_eq!(code(refused), not_found());
        for (granted, category) in [(clerk, &ordinary), (sees_payroll, &payroll)] {
            let (status, answer) = send(granted, route, body(route, category)).await;
            assert_eq!(status, StatusCode::CREATED, "{route}: {answer}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_refund_never_comes_before_what_it_refunds(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let charge = api.charge(&card, 200, "2026-01-20").await;

    for entry in [api.entry_of(&bought).await, id(&charge)] {
        let (status, answer) = api
            .try_entry(&card, "refunds", refund_body(&entry, 100, "2026-01-19"))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["field"], "refunded_on", "{answer}");
        api.refund(&card, &entry, 100, "2026-01-20").await;
    }
}

#[sqlx::test(migrations = false)]
async fn a_refund_lowers_the_planting_the_category_and_the_shareholders_bill(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let title: Uuid = bought["title_id"].as_str().unwrap().parse().unwrap();
    let category: Uuid = api.category("Energia").await.parse().unwrap();
    let (planting, partner) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query("UPDATE finance.titles SET planting_id = $2, partner_id = $3 WHERE id = $1")
        .bind(title)
        .bind(planting)
        .bind(partner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
    )
    .bind(api.company_id)
    .bind(partner)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.shareholder_bill_marks
           (id, company_id, title_id, partner_id, marked_by, marked_at)
         VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid(), now())",
    )
    .bind(api.company_id)
    .bind(title)
    .bind(partner)
    .execute(&pool)
    .await
    .unwrap();
    let (from, to) = (date("2026-01-01"), date("2026-12-31"));
    let read = async || {
        let mut plantings: Vec<i64> = find_planting_expenses(&pool, api.company_id, &[planting])
            .await
            .unwrap()
            .iter()
            .map(|expense| expense.amount)
            .collect();
        plantings.sort();
        let mut conn = pool.acquire().await.unwrap();
        let of_planting =
            crate::find_totals_of_plantings(&mut conn, api.company_id, &[planting], true)
                .await
                .unwrap();
        assert_eq!(of_planting, [(planting, plantings.iter().sum())]);
        let category = find_category_expenses(&pool, api.company_id, &[category], from, to)
            .await
            .unwrap()[0]
            .amount;
        let position = repositories(&pool)
            .shareholders
            .position(api.company_id, Some(partner), 500)
            .await
            .unwrap();
        let bills = position.lines_of(partner).paid_bills;
        assert_eq!(bills.total, bills.items[0].paid_amount);
        (plantings, category, i64::try_from(bills.total).unwrap())
    };
    assert_eq!(read().await, (vec![1_000], 1_000, 1_000));

    let refund = api.refund(&card, &entry, 300, "2026-01-28").await;

    assert_eq!(read().await, (vec![-300, 1_000], 700, 700));
    api.make_energy_payroll().await;
    let known = find_payroll_titles(&pool, api.company_id, &[title])
        .await
        .unwrap();
    let unlinked = find_unlinked_payroll_titles(&pool, api.company_id, &[partner], from, to)
        .await
        .unwrap();
    assert_eq!((known[0].total, unlinked[0].total), (700, 700));

    assert_eq!(code(api.undone(&id(&refund)).await), ok_code());
    assert_eq!(read().await, (vec![1_000], 1_000, 1_000));
}

#[sqlx::test(migrations = false)]
async fn the_dashboards_charts_count_a_card_purchase_once_and_lower_its_refund(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let company = api.company_id;
    let own: Uuid = card["credit"]["account_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let (from, until) = (date("2026-01-01"), date("2026-06-01"));
    let mut conn = pool.acquire().await.unwrap();
    let before = crate::find_account_months(&mut conn, company, None, from, until)
        .await
        .unwrap()
        .unwrap();
    let bought = api.bought(&card, 10_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    api.pay(&bill, payment(&bank, 10_000, 10_000, "2026-02-04"))
        .await;
    api.refund(&card, &entry, 3_000, "2026-02-10").await;
    api.bought(&card, 5_000, "2026-03-20", 1).await;

    let after = crate::find_account_months(&mut conn, company, None, from, until)
        .await
        .unwrap()
        .unwrap();
    let moved: Vec<(i64, i64, i64)> = before
        .months
        .iter()
        .zip(&after.months)
        .map(|(before, after)| {
            (
                after.money_in - before.money_in,
                after.money_out - before.money_out,
                after.balance.unwrap_or_default() - before.balance.unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        moved,
        [
            (0, 0, 0),
            (0, 10_000, -10_000),
            (0, 0, -10_000),
            (0, 0, -10_000),
            (0, 0, -10_000)
        ],
        "the money leaves once, when the bill is paid"
    );
    let named = crate::find_account_months(&mut conn, company, Some(own), from, until)
        .await
        .unwrap();
    assert_eq!(named, Err(crate::AccountProblem::CardHasBills));
    let balances = crate::find_account_balances(&mut conn, company)
        .await
        .unwrap();
    assert!(!balances.is_empty() && balances.iter().all(|account| account.id != own));

    let expenses =
        crate::find_categories_by_month(&mut conn, company, CategoryKind::Expense, from, until)
            .await
            .unwrap();
    let by_month: Vec<(String, i64)> = expenses
        .iter()
        .find(|category| category.name == "Energia")
        .unwrap()
        .amounts
        .iter()
        .map(|amount| (amount.month.to_string(), amount.amount))
        .collect();
    assert_eq!(
        by_month,
        [
            ("2026-01-01".to_string(), 10_000),
            ("2026-02-01".to_string(), -3_000),
            ("2026-03-01".to_string(), 5_000)
        ]
    );
    let paid: i64 = crate::find_paid_by_partner(&mut conn, company, from, until)
        .await
        .unwrap()
        .iter()
        .map(|partner| partner.amount)
        .sum();
    assert_eq!(paid, 12_000);

    let open = crate::find_open_by_due(&mut conn, company, date("2026-04-01"), until)
        .await
        .unwrap()
        .payable;
    let total = crate::find_title_totals(&mut conn, company, None, today())
        .await
        .unwrap()
        .payable
        .open_amount;
    assert_eq!(total, 2_000, "the purchase less the credit of the refund");
    assert_eq!(open.by_month.values().sum::<i64>(), total);
}

#[sqlx::test(migrations = false)]
async fn a_removed_card_takes_no_charge_and_no_refund_and_says_so_to_who_sees_it(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let category = api.category("Energia").await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    api.pay(&bill, payment(&bank, 1_000, 1_000, "2026-02-05"))
        .await;
    let (status, _) = api.owner(Method::DELETE, &at("cards", &card), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let bodies = [
        ("charges", charge_body(&category, 5, "2026-01-21")),
        ("refunds", refund_body(&entry, 5, "2026-01-21")),
    ];
    let clerk: Option<&[&str]> = Some(&["transaction:create"]);
    let reader: Option<&[&str]> = Some(&["transaction:create", "title:read"]);
    let other = api.another_company();
    let answer = async |api: &Api, granted: Option<&[&str]>, (route, body): &(&str, Value)| {
        let uri = format!("{}/{route}", at("cards", &card));
        code(api.keyed(granted, &uri, Uuid::now_v7(), body).await)
    };

    for body in &bodies {
        assert_eq!(answer(&api, None, body).await, refused("card_removed"));
        assert_eq!(answer(&api, reader, body).await, refused("card_removed"));
        assert_eq!(answer(&api, clerk, body).await, not_found());
        assert_eq!(answer(&other, None, body).await, not_found());
    }

    api.make_energy_payroll().await;
    assert_eq!(answer(&api, reader, &bodies[1]).await, not_found());
    assert_eq!(
        answer(&api, None, &bodies[1]).await,
        refused("card_removed")
    );
}

#[sqlx::test(migrations = false)]
async fn the_dashboards_receiving_capacity_equals_the_report_with_a_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        !crate::has_credit_card(&mut conn, api.company_id)
            .await
            .unwrap()
    );
    let card = api.credit_card(&bank, NewCard::default()).await;
    assert!(
        crate::has_credit_card(&mut conn, api.company_id)
            .await
            .unwrap()
    );
    let mut capacities = async || {
        let report = api
            .ok(Method::GET, "/finance/reports/receiving-capacity", None)
            .await;
        let balance = crate::find_account_balance_total(&mut conn, api.company_id, None)
            .await
            .unwrap()
            .unwrap();
        let mut total = None;
        for known in [Some(balance), None] {
            total = crate::find_receiving_capacity_totals(
                &mut conn,
                api.company_id,
                known,
                &[],
                chrono::Utc::now(),
            )
            .await
            .unwrap()
            .total;
            assert_eq!(json!(total), report["data"]["capacity"]);
        }
        total.unwrap()
    };

    let before = capacities().await;
    let bought = api.bought(&card, 10_000, "2026-01-20", 1).await;
    let entry = api.entry_of(&bought).await;
    assert_eq!(capacities().await, before - 10_000);

    let bill = api.bill_due(&card, "2026-02-05").await;
    api.pay(&bill, payment(&bank, 10_000, 10_000, "2026-02-05"))
        .await;
    assert_eq!(capacities().await, before - 10_000);

    api.refund(&card, &entry, 3_000, "2026-02-10").await;
    assert_eq!(
        capacities().await,
        before - 10_000,
        "a card in credit adds no money"
    );
}

#[sqlx::test(migrations = false)]
async fn a_charge_or_a_refund_of_the_payroll_restricts_the_documents_of_its_bill(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let mut docs = Docs::new(&pool).await;
    docs.kit.company_id = api.company_id;
    let payroll = api.category("Energia").await;
    let ordinary = api.category("Impostos").await;
    let entered = async |route: &str, body: Value| {
        let (status, answer) = api.try_entry(&card, route, body).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        id(&answer["data"])
    };
    for (on, amount) in [
        ("2026-02-20", 100),
        ("2026-03-20", 100),
        ("2026-04-20", 100),
    ] {
        entered("charges", charge_body(&ordinary, amount, on)).await;
    }
    let charge = entered("charges", charge_body(&payroll, 100, "2026-01-20")).await;
    entered("refunds", refund_body(&charge, 10, "2026-02-20")).await;
    entered(
        "refunds",
        json!({ "amount": 10, "refunded_on": "2026-03-20", "category_id": payroll }),
    )
    .await;
    entered(
        "refunds",
        json!({ "amount": 10, "refunded_on": "2026-04-20", "category_id": ordinary }),
    )
    .await;

    let mut receipts = Vec::new();
    for due in ["2026-02-05", "2026-03-05", "2026-04-05", "2026-05-05"] {
        let bill = api.bill_due(&card, due).await;
        let open = bill["open_amount"].as_i64().unwrap();
        let paid = api.pay(&bill, payment(&bank, open, open, due)).await;
        let target = LinkTarget::CardBillPayment(id(&paid).parse().unwrap());
        let receipt = docs
            .attach(form(DocType::Comprovante, &[target]), pdf(due))
            .await;
        receipts.push((bill, receipt.view.document.id()));
    }
    let shown = async |granted: Option<&'static [&'static str]>| {
        let mut flags = Vec::new();
        for (bill, _) in &receipts {
            let (_, answer) = api
                .call(granted, Method::GET, &at("card-bills", bill), None)
                .await;
            flags.push(answer["data"]["payments"][0]["documents_restricted"] == true);
        }
        flags
    };
    let opened = async |actor: Actor| {
        let mut opened = Vec::new();
        for (_, document) in &receipts {
            let found = GetDocumentUseCase::new(docs.documents())
                .handle(&actor, *document)
                .await;
            opened.push(found.is_ok());
        }
        opened
    };
    let reads: Option<&[&str]> = Some(&["title:read", "settlement:read"]);
    assert_eq!(shown(reads).await, [false; 4]);
    assert_eq!(opened(docs.clerk()).await, [true; 4]);

    api.make_energy_payroll().await;

    assert_eq!(shown(reads).await, [true, true, true, false]);
    assert_eq!(opened(docs.clerk()).await, [false, false, false, true]);
    let payroll_reader: Option<&[&str]> = Some(&["title:read", "settlement:read", "payroll:read"]);
    assert_eq!(shown(payroll_reader).await, [false; 4]);
    assert_eq!(opened(docs.owner()).await, [true; 4]);
}

/// The title of a payroll payment between companies, paid with the card, and its refund.
#[sqlx::test(migrations = false)]
async fn a_payroll_payment_between_companies_restricts_the_bills_that_paid_it(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let mut docs = Docs::new(&pool).await;
    docs.kit.company_id = api.company_id;
    let salary = api.bought(&card, 100, "2026-04-20", 1).await;
    api.make_energy_payroll().await;
    let ordinary = api.category("Impostos").await;
    let owed = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "description": "Outra conta", "category_id": ordinary,
                "installments": [{ "due_on": "2026-04-10", "amount": 500 }]
            }),
        )
        .await;
    let bought = api
        .created("/settlements", purchase(&owed, &card, 500, "2026-01-20", 1))
        .await;
    let entry = api.entry_of(&bought).await;
    let refund = api.refund(&card, &entry, 10, "2026-02-20").await;
    for on in ["2026-02-20", "2026-03-20"] {
        let (status, answer) = api
            .try_entry(&card, "charges", charge_body(&ordinary, 100, on))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
    }
    let mut receipts = Vec::new();
    for due in ["2026-02-05", "2026-03-05", "2026-04-05"] {
        let bill = api.bill_due(&card, due).await;
        let open = bill["open_amount"].as_i64().unwrap();
        let paid = api.pay(&bill, payment(&bank, open, open, due)).await;
        let target = LinkTarget::CardBillPayment(id(&paid).parse().unwrap());
        let receipt = docs
            .attach(form(DocType::Comprovante, &[target]), pdf(due))
            .await;
        receipts.push((bill, receipt.view.document.id()));
    }
    let restricted = async || {
        let mut flags = Vec::new();
        for (bill, document) in &receipts {
            let (_, answer) = api
                .call(
                    Some(&["title:read", "settlement:read"]),
                    Method::GET,
                    &at("card-bills", bill),
                    None,
                )
                .await;
            let opens = GetDocumentUseCase::new(docs.documents())
                .handle(&docs.clerk(), *document)
                .await
                .is_ok();
            let told = answer["data"]["payments"][0]["documents_restricted"] == true;
            assert_eq!(told, !opens);
            flags.push(told);
        }
        flags
    };
    let entries: [Uuid; 2] = [entry.parse().unwrap(), id(&refund).parse().unwrap()];
    let hidden = async || {
        let found = find_payroll_record_ids(&pool, api.company_id)
            .await
            .unwrap();
        entries.map(|entry| found.contains(&entry))
    };
    assert_eq!(restricted().await, [false; 3]);
    assert_eq!(hidden().await, [false; 2]);

    sqlx::query(
        "INSERT INTO finance.intercompany_payments
           (id, expense_company_id, settlement_id, payable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at)
         VALUES ($1, $2, $3, $4, 'A', 'B', 'Caixa', 'Conta', 100, DATE '2026-04-20', $1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .bind(id(&salary).parse::<Uuid>().unwrap())
    .bind(id(&owed).parse::<Uuid>().unwrap())
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(restricted().await, [true, true, false]);
    assert_eq!(hidden().await, [true; 2]);
}

#[path = "paid_by_other_tests.rs"]
mod paid_by_other_tests;

#[path = "card_everywhere_tests.rs"]
mod card_everywhere_tests;

#[path = "card_preview_tests.rs"]
mod card_preview_tests;
