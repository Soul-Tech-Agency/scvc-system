use shared_kernel::idempotency::RequestKey;

use super::*;

const PAY: &[&str] = &["settlement:create"];

impl Api {
    /// A POST with an `Idempotency-Key`, by the owner or by who has only `granted`.
    async fn keyed(
        &self,
        granted: Option<&[&str]>,
        uri: &str,
        key: Uuid,
        body: &Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("content-type", "application/json")
            .header("idempotency-key", key.to_string())
            .body(Body::from(body.to_string()))
            .unwrap();
        let granted_to_user = granted
            .unwrap_or_default()
            .iter()
            .map(|one| one.to_string());
        let extensions = request.extensions_mut();
        extensions.insert(Caller::new(None, CallerKind::User(self.user_id)));
        extensions.insert(Actor::user(
            None,
            self.user_id,
            self.company_id,
            granted.is_none(),
            granted_to_user.collect(),
        ));
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }
}

fn payments_of(bill: &Value) -> String {
    format!("{}/payments", at("card-bills", bill))
}

#[sqlx::test(migrations = false)]
async fn the_same_payment_sent_again_answers_that_it_worked(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 100_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let key = Uuid::now_v7();
    let uri = payments_of(&bill);
    let body = payment(&bank, 40_000, 100_000, "2026-02-05");

    let (status, first) = api.keyed(None, &uri, key, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    for granted in [None, Some(PAY)] {
        let (status, again) = api.keyed(granted, &uri, key, &body).await;
        assert_eq!((status, &again), (StatusCode::OK, &first));
    }
    assert_eq!(api.count("card_bill_payments").await, 1);

    let (status, other) = api
        .keyed(
            None,
            &uri,
            key,
            &payment(&bank, 50_000, 60_000, "2026-02-05"),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(other["error"]["code"], "idempotency_key_reused");
    let (status, _) = api.keyed(Some(&["title:read"]), &uri, key, &body).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = api
        .owner(
            Method::DELETE,
            &at("card-bill-payments", &first["data"]),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, undone) = api.keyed(None, &uri, key, &body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(undone["error"]["code"], "idempotency_record_removed");
    assert_eq!(api.count("card_bill_payments").await, 1);
}

#[sqlx::test(migrations = false)]
async fn one_payment_sent_twice_at_once_is_saved_once_and_both_read_it(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 100_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let key = Uuid::now_v7();
    let uri = payments_of(&bill);
    let body = payment(&bank, 100_000, 100_000, "2026-02-05");

    let (one, other) = tokio::join!(
        api.keyed(None, &uri, key, &body),
        api.keyed(None, &uri, key, &body)
    );

    let mut statuses = [one.0.as_u16(), other.0.as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 201], "{} {}", one.1, other.1);
    assert_eq!(one.1, other.1);
    assert_eq!(api.count("card_bill_payments").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_same_purchase_sent_again_enters_the_bills_once(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let title = api.bill_to_pay(90_000).await;
    let key = Uuid::now_v7();
    let body = purchase(&title, &card, 90_000, "2026-01-20", 3);

    let (status, first) = api.keyed(None, "/settlements", key, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert_eq!(first["data"]["bills"].as_array().unwrap().len(), 3);
    let (status, again) = api.keyed(None, "/settlements", key, &body).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    for field in ["id", "amount", "card", "bills"] {
        assert_eq!(again["data"][field], first["data"][field], "{field}");
    }
    let clerk: &[&str] = &["settlement:create"];
    let (status, again) = api.keyed(Some(clerk), "/settlements", key, &body).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["card"], first["data"]["card"]);
    assert_eq!(api.count("card_entries").await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_sent_again_opens_its_debt_once(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let key = Uuid::now_v7();
    let register = async |actor: &Actor| {
        RegisterCardUseCase::new(repositories(&pool))
            .offering_credit()
            .handle(
                actor,
                RegisterCardRequest {
                    kind: "credit".to_string(),
                    name: "Cartão Exemplo".to_string(),
                    brand: "Bandeira Exemplo".to_string(),
                    last_digits: "0000".to_string(),
                    bank_account_id: id(&bank).parse().unwrap(),
                    credit: Some(RegisterCredit {
                        closing_day: 25,
                        due_day: 5,
                        controlled_from: date("2026-01-01"),
                        limit: None,
                        opening: vec![OpeningDebt {
                            month: date("2026-01-01"),
                            amount: 30_000,
                        }],
                    }),
                    retry: Some(RequestKey {
                        key,
                        request_hash: "a".repeat(64),
                    }),
                },
            )
            .await
    };
    let clerk = Actor::user(
        None,
        api.user_id,
        api.company_id,
        false,
        BTreeSet::from(["account:create".to_string()]),
    );

    let first = register(&api.as_owner()).await.unwrap();
    let again = register(&clerk).await.unwrap();

    assert!(!first.replayed && again.replayed);
    assert_eq!(first.data, again.data);
    assert_eq!(api.count("card_entries").await, 1);

    let card = api
        .ok(
            Method::GET,
            &format!("/cards/{}", first.data.card.id()),
            None,
        )
        .await["data"]
        .clone();
    api.bought(&card, 500, "2026-01-10", 1).await;
    assert!(register(&api.as_owner()).await.unwrap().replayed);
    assert_eq!(
        rule_code(&register(&clerk).await.err().unwrap()),
        "idempotency_key_reused"
    );
}

fn rule_code(error: &shared_kernel::UseCaseError) -> &str {
    match error {
        shared_kernel::UseCaseError::Domain(shared_kernel::DomainError::Rule { code, .. }) => code,
        other => panic!("not a rule: {other:?}"),
    }
}

#[sqlx::test(migrations = false)]
async fn a_debit_card_sent_again_is_the_same_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let key = Uuid::now_v7();
    let body = json!({
        "kind": "debit", "name": "Cartão Exemplo", "brand": "Bandeira Exemplo",
        "last_digits": "0000", "bank_account_id": bank["id"]
    });

    let (status, first) = api.keyed(None, "/cards", key, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = api.keyed(None, "/cards", key, &body).await;

    assert_eq!((status, again), (StatusCode::OK, first));
    assert_eq!(api.count("cards").await, 1);
}

impl Api {
    fn preview_uri(card: &Value, amount: i64, on: &str, installments: i16) -> String {
        format!(
            "{}/purchase-bills?amount={amount}&settled_on={on}&installments={installments}",
            at("cards", card)
        )
    }

    async fn preview(&self, card: &Value, amount: i64, on: &str, installments: i16) -> Value {
        self.ok(
            Method::GET,
            &Self::preview_uri(card, amount, on, installments),
            None,
        )
        .await["data"]
            .clone()
    }
}

#[sqlx::test(migrations = false)]
async fn the_bills_shown_before_a_purchase_are_the_ones_it_enters(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;

    for (amount, on, installments) in [
        (100_000, "2026-01-24", 3),
        (100_001, "2026-01-25", 2),
        (700, "2026-02-28", 1),
        (99, "2026-01-31", 99),
    ] {
        let shown = api.preview(&card, amount, on, installments).await;
        assert_eq!(shown["refused"], false);
        let entered = api.bought(&card, amount, on, installments).await;
        let pick = |list: &Value| -> Vec<(Value, Value, Value)> {
            list.as_array()
                .unwrap()
                .iter()
                .map(|bill| {
                    (
                        bill["installment"].clone(),
                        bill["due_on"].clone(),
                        bill["amount"].clone(),
                    )
                })
                .collect()
        };
        assert_eq!(pick(&shown["bills"]), pick(&entered["bills"]), "{on}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_open_amount_shown_is_what_the_purchase_leaves_with_a_credit_passed_on(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 100, "2026-01-20", 1).await;
    api.bought(&card, 300, "2026-02-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    credit_on(&api, &card, &bill, 1_000, "2026-01-22").await;

    for (amount, installments) in [(400, 1), (900, 3), (1_500, 2)] {
        let shown = api.preview(&card, amount, "2026-01-20", installments).await;
        api.bought(&card, amount, "2026-01-20", installments).await;
        let after = api.bills(&card).await;
        for bill in shown["bills"].as_array().unwrap() {
            let (_, _, open) = after
                .iter()
                .find(|(due_on, _, _)| bill["due_on"] == due_on.as_str())
                .unwrap();
            assert_eq!(bill["open_amount"], *open, "{amount}: {bill}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_bills_shown_say_which_is_paid_and_which_is_closed(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 1_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    api.pay(&bill, payment(&bank, 1_000, 1_000, "2026-02-05"))
        .await;
    let written = (
        api.count("card_bills").await,
        api.count("card_entries").await,
    );

    let shown = api.preview(&card, 200, "2026-01-21", 2).await;
    assert_eq!(
        shown,
        json!({
            "bills": [
                { "installment": 1, "month": "2026-01", "closes_on": "2026-01-25",
                  "due_on": "2026-02-05", "amount": 100, "open_amount": 100,
                  "paid": true, "closed": false },
                { "installment": 2, "month": "2026-02", "closes_on": "2026-02-25",
                  "due_on": "2026-03-05", "amount": 100, "open_amount": 100,
                  "paid": false, "closed": false }
            ],
            "refused": false,
            "reopened": []
        })
    );

    api.close(&card["credit"]["account_id"], "2026-01-01", "bill")
        .await;
    let shown = api.preview(&card, 200, "2026-01-21", 2).await;
    assert_eq!(shown["refused"], true);
    assert_eq!(shown["bills"][0]["closed"], true);
    assert_eq!(shown["bills"][1]["closed"], false);
    let title = api.bill_to_pay(200).await;
    assert_eq!(
        api.error(
            Method::POST,
            "/settlements",
            Some(purchase(&title, &card, 200, "2026-01-21", 2))
        )
        .await,
        refused("period_closed")
    );
    let shown = api.preview(&card, 200, "2026-01-26", 1).await;
    assert_eq!(shown["bills"][0]["closed"], false);
    assert_eq!(shown["refused"], true);
    assert_eq!(
        (
            api.count("card_bills").await,
            api.count("card_entries").await
        ),
        written
    );
}

#[sqlx::test(migrations = false)]
async fn the_bills_of_a_purchase_need_its_permission_its_company_and_a_credit_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let uri = Api::preview_uri(&card, 200, "2026-01-21", 2);

    let (status, shown) = api.call(Some(PAY), Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["data"]["bills"][0]["amount"], 100);
    assert_eq!(shown["data"]["bills"][0]["open_amount"], Value::Null);
    let reads = Some(&["settlement:create", "title:read"][..]);
    let (_, shown) = api.call(reads, Method::GET, &uri, None).await;
    assert_eq!(shown["data"]["bills"][0]["open_amount"], 100);
    let (status, _) = api
        .call(
            Some(&["title:read", "account:read"]),
            Method::GET,
            &uri,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut other = super::super::super::api(&pool).await;
    other.company_id = Uuid::now_v7();
    let missing = (StatusCode::NOT_FOUND, "not_found".to_string());
    assert_eq!(other.error(Method::GET, &uri, None).await, missing);
    let debit = api
        .created(
            "/cards",
            json!({
                "kind": "debit", "name": "Débito", "brand": "Bandeira Exemplo",
                "last_digits": "0000", "bank_account_id": bank["id"]
            }),
        )
        .await;
    let on_debit = Api::preview_uri(&debit, 200, "2026-01-21", 1);
    assert_eq!(api.error(Method::GET, &on_debit, None).await, missing);

    for (amount, on, installments, code) in [
        (200, "2025-12-31", 1, "card_before_start"),
        (0, "2026-01-21", 1, "invalid"),
        (200, "2026-01-21", 100, "invalid"),
        (200, "2026-01-21", 0, "invalid"),
    ] {
        let uri = Api::preview_uri(&card, amount, on, installments);
        assert_eq!(
            api.error(Method::GET, &uri, None).await,
            refused(code),
            "{uri}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_account_of_a_removed_credit_card_never_comes_back_by_itself(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let (status, _) = api.owner(Method::DELETE, &at("cards", &card), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let listed = repositories(&pool)
        .accounts
        .list_removed(
            api.company_id,
            &shared_kernel::PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    let found = repositories(&pool)
        .accounts
        .view_removed(
            api.company_id,
            card["credit"]["account_id"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!((listed.items.len(), listed.total), (0, 0));
    assert!(found.is_none());
}

#[path = "card_entry_tests.rs"]
mod entries;
