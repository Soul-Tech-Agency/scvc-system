use super::*;

use crate::enterprise::value_objects::card_number::{ACCOUNT_NAME_REFUSED, CARD_NAME_REFUSED};

const NUMBER: &str = "4111 1111 1111 1111";

impl Api {
    async fn bank(&self, name: &str) -> Value {
        self.created(
            "/accounts",
            json!({
                "name": name, "kind": "bank", "opening_balance": 0,
                "opening_on": "2026-01-01",
                "bank": { "bank_code": "001", "branch": "0001", "number": "0000-0" }
            }),
        )
        .await
    }

    async fn debit_card(&self, name: &str, account: &Value) -> Value {
        self.created("/cards", card_body(name, account)).await
    }

    async fn payable(&self) -> Value {
        let category = self.category("Energia").await;
        self.created(
            "/titles",
            json!({
                "kind": "payable", "description": "Energia",
                "category_id": category,
                "installments": [{ "due_on": "2026-04-10", "amount": 10_000 }]
            }),
        )
        .await
    }

    async fn paid_with(&self, account: &Value, card: &Value) -> Value {
        let title = self.payable().await;
        self.created(
            "/settlements",
            payment_body(&title, account, card["id"].clone()),
        )
        .await
    }

    async fn settlement(&self, settlement: &Value) -> Value {
        self.ok(
            Method::GET,
            &format!("/settlements/{}", id(settlement)),
            None,
        )
        .await["data"]
            .clone()
    }

    async fn rows(&self, query: &'static str) -> i64 {
        sqlx::query_scalar(query)
            .bind(self.company_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn payloads(&self) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed' ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

/// Its first digits alone also turn up by chance in a random id.
fn shows_number(answer: &Value) -> bool {
    let text = answer.to_string();
    text.contains("4111 1111") || text.contains("41111111")
}

fn card_body(name: &str, account: &Value) -> Value {
    json!({
        "kind": "debit", "name": name, "brand": "Bandeira Exemplo", "last_digits": "0042",
        "bank_account_id": account["id"]
    })
}

fn payment_body(title: &Value, account: &Value, card_id: Value) -> Value {
    json!({
        "title_id": title["id"], "installment_number": 1, "account_id": account["id"],
        "amount": 1_000, "settled_on": "2026-04-10", "card_id": card_id
    })
}

fn at(resource: &str, record: &Value) -> String {
    format!("/{resource}/{}", id(record))
}

const CLOSE_APRIL: &str = "INSERT INTO finance.account_period_closes
       (id, company_id, account_id, month, closed_by, closed_at, system_balance,
        compared_balance, compared_source, matched_lines)
     VALUES (gen_random_uuid(), $1, $2, DATE '2026-04-01', gen_random_uuid(), now(), 0, 0,
             'counted', 0)";
const CARDS: &str = "SELECT count(*) FROM finance.cards WHERE company_id = $1";
const MARKS: &str = "SELECT count(*) FROM finance.transaction_cards WHERE company_id = $1";

#[sqlx::test(migrations = false)]
async fn a_debit_card_is_registered_read_changed_and_removed(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;

    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let read = api.ok(Method::GET, &at("cards", &card), None).await;
    let listed = api.ok(Method::GET, "/cards", None).await;
    let changed = api
        .ok(
            Method::PATCH,
            &at("cards", &card),
            Some(json!({ "version": 0, "name": "Cartão do posto", "last_digits": "0007" })),
        )
        .await;
    let stale = api
        .error(
            Method::PATCH,
            &at("cards", &card),
            Some(json!({ "version": 0, "name": "Outro" })),
        )
        .await;
    let (removed, _) = api.owner(Method::DELETE, &at("cards", &card), None).await;
    let gone = api.error(Method::GET, &at("cards", &card), None).await;

    assert_eq!(read["data"], card);
    assert_eq!(listed["data"], json!([card]));
    assert_eq!(card["bank_account_name"], "Banco Exemplo");
    assert_eq!(card["last_digits"], "0042");
    assert_eq!(changed["data"]["name"], "Cartão do posto");
    assert_eq!(changed["data"]["last_digits"], "0007");
    assert_eq!(changed["data"]["version"], 1);
    assert_eq!(stale, (StatusCode::CONFLICT, "conflict".to_string()));
    assert_eq!(removed, StatusCode::NO_CONTENT);
    assert_eq!(gone, (StatusCode::NOT_FOUND, "not_found".to_string()));
    assert_eq!(api.rows(CARDS).await, 1);
    let audits: Vec<Value> = api
        .payloads()
        .await
        .into_iter()
        .filter(|payload| payload["entity"] == "card")
        .collect();
    assert_eq!(audits.len(), 3);
    for audit in &audits {
        assert_eq!(audit["personal_fields"], json!(["/name", "/last_digits"]));
    }
}

#[sqlx::test(migrations = false)]
async fn a_card_body_with_another_kind_field_or_account_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let with = |field: &str, value: Value| {
        let mut body = card_body("Cartão Exemplo", &bank);
        body[field] = value;
        body
    };

    for (field, value) in [
        ("kind", json!("credit")),
        ("last_digits", json!("42")),
        ("name", json!(" ")),
        ("brand", json!("Bandeira 2")),
        ("bank_account_id", cash["id"].clone()),
    ] {
        let (status, body) = api
            .owner(Method::POST, "/cards", Some(with(field, value)))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{field}");
        assert_eq!(body["error"]["field"], field);
    }
    for field in ["number", "cvv", "expires_on"] {
        let (status, code) = api
            .error(Method::POST, "/cards", Some(with(field, json!("1"))))
            .await;
        assert_eq!(
            (status, code.as_str()),
            (StatusCode::BAD_REQUEST, "bad_request")
        );
    }
    let missing = api
        .error(
            Method::POST,
            "/cards",
            Some(with("bank_account_id", json!(Uuid::now_v7()))),
        )
        .await;
    assert_eq!(missing, (StatusCode::NOT_FOUND, "not_found".to_string()));
    assert_eq!(api.rows(CARDS).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_full_card_number_is_refused_in_every_name_and_reaches_no_record(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let mut in_brand = card_body("Outro", &bank);
    in_brand["brand"] = json!(NUMBER);
    let mut in_digits = card_body("Outro", &bank);
    in_digits["last_digits"] = json!(NUMBER);

    for (method, uri, field, body) in [
        (
            Method::POST,
            "/cards".to_string(),
            "name",
            card_body(NUMBER, &bank),
        ),
        (Method::POST, "/cards".to_string(), "brand", in_brand),
        (Method::POST, "/cards".to_string(), "last_digits", in_digits),
        (
            Method::PATCH,
            at("cards", &card),
            "name",
            json!({ "name": NUMBER }),
        ),
        (
            Method::PATCH,
            at("cards", &card),
            "brand",
            json!({ "brand": NUMBER }),
        ),
        (
            Method::PATCH,
            at("cards", &card),
            "last_digits",
            json!({ "last_digits": NUMBER }),
        ),
        (
            Method::PATCH,
            at("accounts", &bank),
            "name",
            json!({ "name": NUMBER }),
        ),
        (
            Method::POST,
            "/accounts".to_string(),
            "name",
            json!({ "name": NUMBER, "kind": "card", "opening_balance": 0, "opening_on": "2026-01-01" }),
        ),
    ] {
        let (status, answer) = api.owner(method.clone(), &uri, Some(body)).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{method} {uri} {field}"
        );
        assert_eq!(
            answer["error"]["field"], field,
            "{method} {uri} {field}: {answer}"
        );
        if field == "name" {
            let refusal = if uri.starts_with("/accounts") {
                ACCOUNT_NAME_REFUSED
            } else {
                CARD_NAME_REFUSED
            };
            assert_eq!(answer["error"]["message"], refusal, "{method} {uri}");
        }
        assert!(!shows_number(&answer), "{method} {uri}");
    }
    assert!(!shows_number(&json!(api.payloads().await)));
}

#[sqlx::test(migrations = false)]
async fn an_account_keeps_a_stored_name_and_its_other_fields_still_change(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    sqlx::query("UPDATE finance.accounts SET name = $2 WHERE id = $1")
        .bind(id(&bank).parse::<Uuid>().unwrap())
        .bind(NUMBER)
        .execute(&pool)
        .await
        .unwrap();

    let read = api.ok(Method::GET, &at("accounts", &bank), None).await;
    let changed = api
        .ok(
            Method::PATCH,
            &at("accounts", &bank),
            Some(json!({ "opening_balance": 5, "opening_on": "2026-01-02" })),
        )
        .await;

    assert_eq!(read["data"]["name"], NUMBER);
    assert_eq!(changed["data"]["name"], NUMBER);
    assert_eq!(changed["data"]["opening_balance"], 5);
}

#[sqlx::test(migrations = false)]
async fn an_account_and_a_card_never_share_a_name(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let taken = (StatusCode::CONFLICT, "account_name_in_use".to_string());

    for (method, uri, body) in [
        (
            Method::POST,
            "/cards".to_string(),
            card_body("Banco Exemplo", &bank),
        ),
        (
            Method::POST,
            "/cards".to_string(),
            card_body("Cartão Exemplo", &bank),
        ),
        (
            Method::PATCH,
            at("cards", &card),
            json!({ "name": "Banco Exemplo" }),
        ),
        (
            Method::PATCH,
            at("accounts", &bank),
            json!({ "name": "Cartão Exemplo" }),
        ),
        (
            Method::POST,
            "/accounts".to_string(),
            json!({ "name": "Cartão Exemplo", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        ),
    ] {
        assert_eq!(
            api.error(method.clone(), &uri, Some(body)).await,
            taken,
            "{method} {uri}"
        );
    }

    for round in 0..10 {
        let name = format!("Nome {round}");
        let (account, card) = tokio::join!(
            api.owner(
                Method::POST,
                "/accounts",
                Some(json!({ "name": name, "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }))
            ),
            api.owner(Method::POST, "/cards", Some(card_body(&name, &bank))),
        );
        let mut statuses = [account.0, card.0];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::CREATED, StatusCode::CONFLICT],
            "{account:?} {card:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn an_account_a_card_debits_is_neither_removed_nor_changed_in_kind(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let has_card = (
        StatusCode::UNPROCESSABLE_ENTITY,
        "account_has_card".to_string(),
    );

    assert_eq!(
        api.error(Method::DELETE, &at("accounts", &bank), None)
            .await,
        has_card
    );
    assert_eq!(
        api.error(
            Method::PATCH,
            &at("accounts", &bank),
            Some(json!({ "kind": "cash", "bank": null }))
        )
        .await,
        has_card
    );
    api.owner(Method::DELETE, &at("cards", &card), None).await;
    let (removed, _) = api
        .owner(Method::DELETE, &at("accounts", &bank), None)
        .await;
    let (purged, refusal) = api
        .owner(
            Method::POST,
            &format!("{}/purge", at("accounts", &bank)),
            None,
        )
        .await;

    assert_eq!(removed, StatusCode::OK);
    assert_eq!(purged, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refusal["error"]["code"], "account_has_card");
    assert_eq!(
        refusal["error"]["message"],
        "Esta conta tem um cartão removido ligado a ela e não pode ser apagada."
    );
    assert_eq!(api.rows(CARDS).await, 1);
}

#[sqlx::test(migrations = false)]
async fn removing_an_account_while_a_card_is_registered_never_leaves_a_live_card_on_it(
    pool: PgPool,
) {
    let api = api(&pool).await;
    for round in 0..10 {
        let bank = api.bank(&format!("Banco {round}")).await;
        let uri = at("accounts", &bank);
        let (card, removed) = tokio::join!(
            api.owner(
                Method::POST,
                "/cards",
                Some(card_body(&format!("Cartão {round}"), &bank))
            ),
            api.owner(Method::DELETE, &uri, None),
        );
        assert_ne!(
            card.0.is_success(),
            removed.0.is_success(),
            "{card:?} {removed:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_payment_shows_its_card_and_leaves_the_bank_account(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let shown = json!({ "id": card["id"], "name": "Cartão Exemplo", "kind": "debit" });

    let settlement = api.paid_with(&bank, &card).await;
    let without = api.paid_with(&bank, &Value::Null).await;
    let read = api.settlement(&settlement).await;
    let transactions = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={}", id(&bank)),
            None,
        )
        .await;
    let account = api.ok(Method::GET, &at("accounts", &bank), None).await;
    api.owner(Method::DELETE, &at("cards", &card), None).await;
    let after_removal = api.settlement(&settlement).await;

    assert_eq!(settlement["card"], shown);
    assert_eq!(read["card"], shown);
    assert_eq!(without["card"], Value::Null);
    assert_eq!(after_removal["card"], shown);
    assert_eq!(account["data"]["balance"], -2_000);
    let marked: Vec<&Value> = transactions["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|transaction| &transaction["card"])
        .collect();
    assert_eq!(marked.len(), 2);
    assert!(marked.contains(&&shown) && marked.contains(&&Value::Null));
    assert_eq!(api.rows(MARKS).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_payment_is_refused_with_a_card_of_another_account_or_a_removed_one(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let other = api.bank("Outro banco").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let removed = api.debit_card("Cartão antigo", &bank).await;
    api.owner(Method::DELETE, &at("cards", &removed), None)
        .await;
    let credit_account = api
        .created(
            "/accounts",
            json!({ "name": "Crédito", "kind": "card", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    let title = api.payable().await;

    let of_another_account = api
        .error(
            Method::POST,
            "/settlements",
            Some(payment_body(&title, &other, card["id"].clone())),
        )
        .await;
    assert_eq!(
        of_another_account,
        (StatusCode::CONFLICT, "card_account_changed".to_string())
    );
    for card_id in [
        removed["id"].clone(),
        credit_account["id"].clone(),
        json!(Uuid::now_v7()),
    ] {
        let refused = api
            .error(
                Method::POST,
                "/settlements",
                Some(payment_body(&title, &bank, card_id)),
            )
            .await;
        assert_eq!(refused, (StatusCode::NOT_FOUND, "not_found".to_string()));
    }
    assert_eq!(api.rows(MARKS).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_correction_keeps_clears_and_changes_the_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let other = api.bank("Outro banco").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let second = api.debit_card("Cartão do outro banco", &other).await;
    let settlement = api.paid_with(&bank, &card).await;
    let uri = at("settlements", &settlement);
    let correct = async |body: Value| {
        api.ok(Method::PATCH, &uri, Some(body)).await;
        api.settlement(&settlement).await["card"]["id"].clone()
    };

    assert_eq!(correct(json!({ "amount": 2_000 })).await, card["id"]);
    assert_eq!(
        correct(json!({ "account_id": other["id"] })).await,
        Value::Null
    );
    assert_eq!(
        correct(json!({ "card_id": second["id"] })).await,
        second["id"]
    );
    assert_eq!(
        correct(json!({ "account_id": bank["id"], "card_id": card["id"] })).await,
        card["id"]
    );
    let mismatched = api
        .error(
            Method::PATCH,
            &uri,
            Some(json!({ "card_id": second["id"] })),
        )
        .await;
    assert_eq!(
        mismatched,
        (StatusCode::CONFLICT, "card_account_changed".to_string())
    );
    api.ok(
        Method::PATCH,
        &at("cards", &card),
        Some(json!({ "bank_account_id": other["id"] })),
    )
    .await;
    assert_eq!(
        correct(json!({ "amount": 3_000, "card_id": card["id"] })).await,
        card["id"]
    );
    assert_eq!(correct(json!({ "card_id": null })).await, Value::Null);
    assert_eq!(api.rows(MARKS).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_receipt_on_a_debit_card_enters_its_bank_account_and_is_income_once(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let other = api.bank("Outro banco").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let category = api.category("Outras receitas").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "receivable", "partner_id": api.supplier, "description": "Venda",
                "category_id": category,
                "installments": [{ "due_on": "2026-04-10", "amount": 10_000 }]
            }),
        )
        .await;
    let receipt = |account: &Value| {
        json!({
            "title_id": title["id"], "installment_number": 1, "account_id": account["id"],
            "amount": 10_000, "interest": 300, "discount": 100, "settled_on": "2026-04-10",
            "card_id": card["id"]
        })
    };

    let elsewhere = api
        .error(Method::POST, "/settlements", Some(receipt(&other)))
        .await;
    let settlement = api.created("/settlements", receipt(&bank)).await;
    let read = api.settlement(&settlement).await;
    let transactions = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={}", id(&bank)),
            None,
        )
        .await;
    let account = api.ok(Method::GET, &at("accounts", &bank), None).await;
    let report = api
        .ok(
            Method::GET,
            "/finance/reports/categories?from=2026-04-01&to=2026-04-30",
            None,
        )
        .await;

    assert_eq!(
        elsewhere,
        (StatusCode::CONFLICT, "card_account_changed".to_string())
    );
    assert_eq!(
        (&read["amount"], &read["net"]),
        (&json!(10_000), &json!(10_200))
    );
    assert_eq!(read["account_id"], bank["id"]);
    assert_eq!(read["card"]["id"], card["id"]);
    let listed = transactions["data"].as_array().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["direction"], "in");
    assert_eq!(listed[0]["amount"], 10_200);
    assert_eq!(listed[0]["card"]["id"], card["id"]);
    assert_eq!(account["data"]["balance"], 10_200);
    let income: Vec<&Value> = report["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["category_name"] == "Outras receitas")
        .map(|line| &line["done"])
        .collect();
    assert_eq!(income, [&json!(10_200)]);

    let corrected = api
        .ok(
            Method::PATCH,
            &at("settlements", &settlement),
            Some(json!({ "amount": 5_000 })),
        )
        .await;
    assert_eq!(corrected["data"]["card"]["id"], card["id"]);
    let account = api.ok(Method::GET, &at("accounts", &bank), None).await;
    assert_eq!(account["data"]["balance"], 5_200);
}

#[sqlx::test(migrations = false)]
async fn a_reversed_payment_gives_the_money_back_and_leaves_the_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let settlement = api.paid_with(&bank, &card).await;

    let uri = at("settlements", &settlement);
    for body in [None, Some(json!({ "reason": " " }))] {
        let (status, refusal) = api.owner(Method::DELETE, &uri, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refusal["error"]["field"], "reason");
        assert_eq!(refusal["error"]["message"], "Informe o motivo do estorno.");
    }
    let (reversed, _) = api.owner(Method::DELETE, &uri, reversal()).await;
    let kept: Option<String> =
        sqlx::query_scalar("SELECT reversal_reason FROM finance.settlements WHERE id = $1")
            .bind(id(&settlement).parse::<Uuid>().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept.as_deref(), Some("Lançada em duplicidade."));
    let account = api.ok(Method::GET, &at("accounts", &bank), None).await;
    let read = api.ok(Method::GET, &at("cards", &card), None).await;
    let title = api
        .ok(
            Method::GET,
            &format!("/titles/{}", settlement["title_id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(reversed, StatusCode::OK);
    assert_eq!(account["data"]["balance"], 0);
    assert_eq!(read["data"], card);
    assert_eq!(title["data"]["installments"][0]["open"], 10_000);
}

#[sqlx::test(migrations = false)]
async fn a_payment_moved_without_its_mark_shows_no_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let other = api.bank("Outro banco").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let settlement = api.paid_with(&bank, &card).await;
    let (settlement_id, other_id) = (
        id(&settlement).parse::<Uuid>().unwrap(),
        id(&other).parse::<Uuid>().unwrap(),
    );
    for query in [
        "UPDATE finance.settlements SET account_id = $2 WHERE id = $1",
        "UPDATE finance.transactions SET account_id = $2 WHERE origin_id = $1",
    ] {
        sqlx::query(query)
            .bind(settlement_id)
            .bind(other_id)
            .execute(&pool)
            .await
            .unwrap();
    }

    let read = api.settlement(&settlement).await;
    let transactions = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={}", id(&other)),
            None,
        )
        .await;

    assert_eq!(read["account_id"], other["id"]);
    assert_eq!(read["card"], Value::Null);
    assert_eq!(transactions["data"][0]["card"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_a_change_of_the_card_alone(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let second = api.debit_card("Outro cartão", &bank).await;
    let settlement = api.paid_with(&bank, &card).await;
    sqlx::query(CLOSE_APRIL)
        .bind(api.company_id)
        .bind(id(&bank).parse::<Uuid>().unwrap())
        .execute(&pool)
        .await
        .unwrap();

    for card_id in [second["id"].clone(), Value::Null] {
        let refused = api
            .error(
                Method::PATCH,
                &at("settlements", &settlement),
                Some(json!({ "card_id": card_id })),
            )
            .await;
        assert_eq!(refused.1, "period_closed");
    }
    assert_eq!(api.settlement(&settlement).await["card"]["id"], card["id"]);
}

#[sqlx::test(migrations = false)]
async fn a_payments_audit_names_its_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let settlement = api.paid_with(&bank, &card).await;
    api.ok(
        Method::PATCH,
        &at("settlements", &settlement),
        Some(json!({ "card_id": null })),
    )
    .await;

    let audits: Vec<Value> = api
        .payloads()
        .await
        .into_iter()
        .filter(|payload| payload["entity"] == "settlement")
        .collect();

    assert_eq!(audits.len(), 2);
    assert_eq!(audits[0]["after"]["card_id"], card["id"]);
    assert_eq!(audits[1]["before"]["card_id"], card["id"]);
    assert_eq!(audits[1]["after"]["card_id"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_payment_waits_for_the_cards_change_and_then_answers_that_it_changed(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let other = api.bank("Outro banco").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let title = api.payable().await;
    let mut change = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.cards SET bank_account_id = $2 WHERE id = $1")
        .bind(id(&card).parse::<Uuid>().unwrap())
        .bind(id(&other).parse::<Uuid>().unwrap())
        .execute(&mut *change)
        .await
        .unwrap();

    let (paid, ()) = tokio::join!(
        api.error(
            Method::POST,
            "/settlements",
            Some(payment_body(&title, &bank, card["id"].clone()))
        ),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            change.commit().await.unwrap();
        }
    );

    assert_eq!(
        paid,
        (StatusCode::CONFLICT, "card_account_changed".to_string())
    );
    assert_eq!(api.rows(MARKS).await, 0);
}

#[sqlx::test(migrations = false)]
async fn another_company_finds_no_card_and_pays_with_none(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    let stranger = api.another_company();
    stranger.ok(Method::GET, "/categories", None).await;
    let own_bank = stranger.bank("Banco Exemplo").await;
    let own_card = stranger.debit_card("Cartão Exemplo", &own_bank).await;
    let title = stranger.payable().await;
    let foreign = (StatusCode::NOT_FOUND, "not_found".to_string());

    for (method, uri, body) in [
        (Method::GET, at("cards", &card), None),
        (
            Method::PATCH,
            at("cards", &card),
            Some(json!({ "name": "Outro" })),
        ),
        (
            Method::PATCH,
            at("cards", &own_card),
            Some(json!({ "bank_account_id": bank["id"] })),
        ),
        (Method::DELETE, at("cards", &card), None),
        (
            Method::POST,
            "/cards".to_string(),
            Some(card_body("Novo", &bank)),
        ),
        (
            Method::POST,
            "/settlements".to_string(),
            Some(payment_body(&title, &own_bank, card["id"].clone())),
        ),
    ] {
        assert_eq!(
            stranger.error(method.clone(), &uri, body).await,
            foreign,
            "{method} {uri}"
        );
    }
    let listed = stranger.ok(Method::GET, "/cards", None).await;
    assert_eq!(listed["data"], json!([own_card]));
}

#[sqlx::test(migrations = false)]
async fn a_purged_company_leaves_no_card_and_the_others_keep_theirs(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.bank("Banco Exemplo").await;
    let card = api.debit_card("Cartão Exemplo", &bank).await;
    api.paid_with(&bank, &card).await;
    let other = api.another_company();
    other.ok(Method::GET, "/categories", None).await;
    let other_bank = other.bank("Banco Exemplo").await;
    let other_card = other.debit_card("Cartão Exemplo", &other_bank).await;
    other.paid_with(&other_bank, &other_card).await;

    api.deliver(&CompanyPurged {
        company_id: api.company_id,
    })
    .await;

    assert_eq!((api.rows(CARDS).await, api.rows(MARKS).await), (0, 0));
    assert_eq!((other.rows(CARDS).await, other.rows(MARKS).await), (1, 1));
}
