//! QA (backend) acceptance tests for AC-15 to AC-17 (account of kind `card`), against the real
//! router and a real PostgreSQL (migrations applied by `api`).

use super::*;

const BANK: fn() -> Value = || json!({ "bank_code": "001", "branch": "1234", "number": "98765-0" });

/// Calls the router as the owner of another company.
async fn as_company(
    api: &Api,
    company_id: Uuid,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let user_id = Uuid::now_v7();
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let extensions = request.extensions_mut();
    extensions.insert(Caller::new(None, CallerKind::User(user_id)));
    extensions.insert(Actor::user(
        None,
        user_id,
        company_id,
        true,
        BTreeSet::new(),
    ));
    let response = api.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn card(api: &Api, name: &str, opening_balance: i64) -> Value {
    api.created(
        "/accounts",
        json!({ "name": name, "kind": "card", "opening_balance": opening_balance, "opening_on": "2026-01-01" }),
    )
    .await
}

async fn balance_of(api: &Api, account: &Value) -> i64 {
    api.ok(Method::GET, &format!("/accounts/{}", id(account)), None)
        .await["data"]["balance"]
        .as_i64()
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn ac_15_a_card_is_created_listed_and_updated_without_bank_fields(pool: PgPool) {
    let api = api(&pool).await;

    let visa = card(&api, "Cartão Visa", -120_000).await;
    let listed = api.ok(Method::GET, "/accounts", None).await;
    let fetched = api
        .ok(Method::GET, &format!("/accounts/{}", id(&visa)), None)
        .await;
    let renamed = api
        .ok(
            Method::PATCH,
            &format!("/accounts/{}", id(&visa)),
            Some(json!({ "name": "Cartão Visa Empresarial" })),
        )
        .await;
    let cleared = api
        .ok(
            Method::PATCH,
            &format!("/accounts/{}", id(&visa)),
            Some(json!({ "bank": null })),
        )
        .await;
    let with_bank = api
        .owner(
            Method::PATCH,
            &format!("/accounts/{}", id(&visa)),
            Some(json!({ "bank": BANK() })),
        )
        .await;
    let to_bank_without_bank = api
        .owner(
            Method::PATCH,
            &format!("/accounts/{}", id(&visa)),
            Some(json!({ "kind": "bank" })),
        )
        .await;

    // negative opening balance is accepted, listed and fetched as such
    assert_eq!(visa["kind"], "card");
    assert_eq!(visa["bank"], Value::Null);
    assert_eq!(visa["balance"], -120_000);
    assert_eq!(listed["data"].as_array().unwrap().len(), 1);
    assert_eq!(listed["data"][0]["kind"], "card");
    assert_eq!(listed["data"][0]["balance"], -120_000);
    assert_eq!(fetched["data"]["bank"], Value::Null);
    assert_eq!(renamed["data"]["name"], "Cartão Visa Empresarial");
    assert_eq!(renamed["data"]["kind"], "card");
    assert_eq!(cleared["data"]["bank"], Value::Null);
    // a card never carries bank details; becoming a bank account needs them
    assert_eq!(with_bank.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(with_bank.1["error"]["field"], "bank");
    assert_eq!(to_bank_without_bank.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(to_bank_without_bank.1["error"]["field"], "bank");
    assert_eq!(balance_of(&api, &visa).await, -120_000);
}

#[sqlx::test(migrations = false)]
async fn ac_15_a_card_name_is_unique_among_live_accounts_and_free_again_once_removed(pool: PgPool) {
    let api = api(&pool).await;
    let visa = card(&api, "Cartão Visa", 0).await;

    let (dup_status, dup_code) = api
        .error(
            Method::POST,
            "/accounts",
            Some(json!({ "name": "Cartão Visa", "kind": "card", "opening_balance": 0, "opening_on": "2026-01-01" })),
        )
        .await;
    let (cash_status, cash_code) = api
        .error(
            Method::POST,
            "/accounts",
            Some(json!({ "name": "Cartão Visa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" })),
        )
        .await;
    let (removed, _) = api
        .error(Method::DELETE, &format!("/accounts/{}", id(&visa)), None)
        .await;
    let again = card(&api, "Cartão Visa", 0).await;
    let listed = api.ok(Method::GET, "/accounts", None).await;

    assert_eq!(
        (dup_status, dup_code.as_str()),
        (StatusCode::CONFLICT, "account_name_in_use")
    );
    assert_eq!(
        (cash_status, cash_code.as_str()),
        (StatusCode::CONFLICT, "account_name_in_use")
    );
    assert!(removed.is_success(), "{removed}");
    assert_ne!(id(&again), id(&visa));
    assert_eq!(listed["data"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn ac_16_a_card_settles_a_payable_and_receives_the_bill_payment_as_a_transfer(pool: PgPool) {
    let api = api(&pool).await;
    let visa = card(&api, "Cartão Visa", 0).await;
    let bank = api
        .created(
            "/accounts",
            json!({ "name": "Sicredi", "kind": "bank", "opening_balance": 500_000, "opening_on": "2026-01-01", "bank": BANK() }),
        )
        .await;
    let energy = api.category("Energia").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia de março",
                "category_id": energy,
                "installments": [{ "due_on": "2999-05-10", "amount": 30_000 }]
            }),
        )
        .await;

    // a purchase paid with the card is an `out` entry: the balance goes negative while the bill is open
    let settlement = api
        .created(
            "/settlements",
            json!({
                "title_id": title["id"], "version": 0, "installment_number": 1,
                "account_id": visa["id"], "amount": 30_000, "settled_on": "2026-04-12"
            }),
        )
        .await;
    let after_purchase = balance_of(&api, &visa).await;
    let listed = api.ok(Method::GET, "/accounts", None).await;
    let card_row = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == visa["id"])
        .unwrap();

    // paying the bill: ordinary transfer bank -> card
    let paid = api
        .created(
            &format!("/accounts/{}/transfer", id(&bank)),
            json!({ "to_account_id": visa["id"], "amount": 30_000, "occurred_on": "2026-05-10", "description": "Fatura" }),
        )
        .await;
    let after_bill = balance_of(&api, &visa).await;
    let bank_after = balance_of(&api, &bank).await;
    let statement = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={}", id(&visa)),
            None,
        )
        .await;

    assert!(settlement["id"].is_string());
    assert_eq!(after_purchase, -30_000);
    assert_eq!(card_row["balance"], -30_000);
    assert_eq!(paid["incoming"]["counterpart_account_name"], "Sicredi");
    assert_eq!(after_bill, 0);
    assert_eq!(bank_after, 470_000);
    assert_eq!(statement["data"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn ac_16_a_card_can_be_the_source_of_a_transfer_and_goes_negative(pool: PgPool) {
    let api = api(&pool).await;
    let visa = card(&api, "Cartão Visa", 0).await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;

    api.created(
        &format!("/accounts/{}/transfer", id(&visa)),
        json!({ "to_account_id": cash["id"], "amount": 10_000, "occurred_on": "2026-03-11", "description": "Saque" }),
    )
    .await;

    assert_eq!(balance_of(&api, &visa).await, -10_000);
    assert_eq!(balance_of(&api, &cash).await, 10_000);
}

#[sqlx::test(migrations = false)]
async fn ac_17_the_kind_of_a_card_with_an_entry_is_locked_and_the_unmoved_one_is_free(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let used = card(&api, "Cartão Visa", 0).await;
    let free = card(&api, "Cartão Elo", 0).await;
    let energy = api.category("Energia").await;
    api.created(
        "/transactions",
        json!({ "account_id": used["id"], "direction": "out", "amount": 1_000, "occurred_on": "2026-03-10", "description": "Compra", "category_id": energy }),
    )
    .await;

    let locked = api
        .error(
            Method::PATCH,
            &format!("/accounts/{}", id(&used)),
            Some(json!({ "kind": "cash" })),
        )
        .await;
    let unmoved = api
        .ok(
            Method::PATCH,
            &format!("/accounts/{}", id(&free)),
            Some(json!({ "kind": "cash" })),
        )
        .await;
    let detail = api
        .ok(Method::GET, &format!("/accounts/{}", id(&used)), None)
        .await;
    let (delete_status, delete_code) = api
        .error(Method::DELETE, &format!("/accounts/{}", id(&used)), None)
        .await;

    assert_ne!(locked.0, StatusCode::OK, "{locked:?}");
    assert_eq!(locked.1, "account_has_transactions");
    assert_eq!(unmoved["data"]["kind"], "cash");
    assert_eq!(detail["data"]["kind"], "card");
    assert_eq!(detail["data"]["has_transactions"], true);
    // removing a card that still owes is refused by its balance (422), not by a conflict
    assert_eq!(delete_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(delete_code, "account_has_balance");
}

/// AC-17 (reworded): with an entry the kind stays locked, but the opening balance and date are
/// corrected by the owner only, and the date never goes after the first live entry.
#[sqlx::test(migrations = false)]
async fn ac_17_the_opening_of_a_card_with_an_entry_is_corrected_by_the_owner_only(pool: PgPool) {
    let api = api(&pool).await;
    let visa = card(&api, "Cartão Visa", -5_000).await;
    let energy = api.category("Energia").await;
    api.created(
        "/transactions",
        json!({ "account_id": visa["id"], "direction": "out", "amount": 1_000, "occurred_on": "2026-03-10", "description": "Compra", "category_id": energy }),
    )
    .await;
    let uri = format!("/accounts/{}", id(&visa));
    assert_eq!(balance_of(&api, &visa).await, -6_000);

    // a member with the normal account permission is refused, and nothing changes
    let (status, body) = api
        .call(
            Some(&["account:update", "account:read"]),
            Method::PATCH,
            &uri,
            Some(json!({ "opening_balance": -2_000 })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "forbidden");
    assert_eq!(
        body["error"]["message"],
        "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos."
    );
    assert_eq!(balance_of(&api, &visa).await, -6_000);

    // the opening date after the first live entry is refused, even for the owner
    let (status, body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "opening_on": "2026-03-11" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "account_has_transactions");
    assert_eq!(body["error"]["field"], "opening_on");

    // the owner corrects the opening balance (and the date up to the entry's day)
    let corrected = api
        .ok(
            Method::PATCH,
            &uri,
            Some(json!({ "opening_balance": -2_000, "opening_on": "2026-03-10" })),
        )
        .await;
    assert_eq!(corrected["data"]["kind"], "card");
    assert_eq!(corrected["data"]["opening_balance"], -2_000);
    assert_eq!(corrected["data"]["opening_on"], "2026-03-10");
    assert_eq!(corrected["data"]["balance"], -3_000);
    assert_eq!(balance_of(&api, &visa).await, -3_000);
}

#[sqlx::test(migrations = false)]
async fn the_card_of_another_company_is_never_visible_or_usable(pool: PgPool) {
    let api = api(&pool).await;
    let mine = card(&api, "Cartão Visa", -5_000).await;
    let stranger = Uuid::now_v7();
    let theirs = as_company(
        &api,
        stranger,
        Method::POST,
        "/accounts",
        Some(json!({ "name": "Cartão Visa", "kind": "card", "opening_balance": -9_000, "opening_on": "2026-01-01" })),
    )
    .await;
    // the same name in another company is not a conflict
    assert_eq!(theirs.0, StatusCode::CREATED, "{}", theirs.1);
    let theirs_id = theirs.1["data"]["id"].as_str().unwrap().to_string();
    let energy = api.category("Energia").await;
    let title = api
        .created(
            "/titles",
            json!({
                "kind": "payable", "partner_id": api.supplier, "description": "Energia",
                "category_id": energy,
                "installments": [{ "due_on": "2999-05-10", "amount": 30_000 }]
            }),
        )
        .await;
    let cash = api
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 100_000, "opening_on": "2026-01-01" }),
        )
        .await;

    let get = api
        .owner(Method::GET, &format!("/accounts/{theirs_id}"), None)
        .await;
    let patch = api
        .owner(
            Method::PATCH,
            &format!("/accounts/{theirs_id}"),
            Some(json!({ "name": "Invadido" })),
        )
        .await;
    let delete = api
        .owner(Method::DELETE, &format!("/accounts/{theirs_id}"), None)
        .await;
    let settle = api
        .owner(
            Method::POST,
            "/settlements",
            Some(json!({
                "title_id": title["id"], "version": 0, "installment_number": 1,
                "account_id": theirs_id, "amount": 1_000, "settled_on": "2026-04-12"
            })),
        )
        .await;
    let transfer_in = api
        .owner(
            Method::POST,
            &format!("/accounts/{}/transfer", id(&cash)),
            Some(json!({ "to_account_id": theirs_id, "amount": 1_000, "occurred_on": "2026-03-11", "description": "x" })),
        )
        .await;
    let transfer_out = api
        .owner(
            Method::POST,
            &format!("/accounts/{theirs_id}/transfer"),
            Some(json!({ "to_account_id": cash["id"], "amount": 1_000, "occurred_on": "2026-03-11", "description": "x" })),
        )
        .await;
    let entry = api
        .owner(
            Method::POST,
            "/transactions",
            Some(json!({ "account_id": theirs_id, "direction": "out", "amount": 1_000, "occurred_on": "2026-03-10", "description": "x", "category_id": energy })),
        )
        .await;
    let listed = api.ok(Method::GET, "/accounts", None).await;
    let theirs_listed = as_company(&api, stranger, Method::GET, "/accounts", None).await;

    for (name, (status, _)) in [
        ("get", &get),
        ("patch", &patch),
        ("delete", &delete),
        ("settle", &settle),
        ("transfer_in", &transfer_in),
        ("transfer_out", &transfer_out),
        ("entry", &entry),
    ] {
        assert!(
            *status == StatusCode::NOT_FOUND || *status == StatusCode::UNPROCESSABLE_ENTITY,
            "{name}: {status}"
        );
    }
    assert_eq!(get.0, StatusCode::NOT_FOUND);
    let own: Vec<_> = listed["data"].as_array().unwrap().iter().map(id).collect();
    assert_eq!(own.len(), 2);
    assert!(own.contains(&id(&mine)));
    assert!(!own.contains(&theirs_id));
    assert_eq!(theirs_listed.1["data"].as_array().unwrap().len(), 1);
    assert_eq!(theirs_listed.1["data"][0]["balance"], -9_000);
    // nothing leaked into the stranger's card, nothing was recorded for my title
    assert_eq!(
        as_company(
            &api,
            stranger,
            Method::GET,
            &format!("/accounts/{theirs_id}"),
            None
        )
        .await
        .1["data"]["balance"],
        -9_000
    );
    assert_eq!(balance_of(&api, &cash).await, 100_000);
}
