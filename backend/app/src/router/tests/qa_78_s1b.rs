//! QA of #78 S1-B (ADR 0025 Decision 3, spec AC-4, AC-10, AC-13, AC-30, AC-31), through the whole
//! app: real sessions and the real party ownership adapter, a real PostgreSQL (`sqlx::test`).
//! The developer's router tests use a fake `OwnerDirectory`; these do not.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use super::qa_78_s1a::{
    Person, World, account, add_member, error_of, link, member_id, offer, send,
};
use super::*;

async fn category(api: &Running, who: &Person, company: &str) -> String {
    let (status, _, body) = api
        .call(
            "POST",
            "/categories",
            Some(&who.token),
            Some(company),
            Some(json!({ "name": format!("Peças {}", Uuid::now_v7()), "kind": "expense" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

async fn payable(api: &Running, who: &Person, company: &str, amount: i64) -> String {
    let category = category(api, who, company).await;
    let (status, _, body) = api
        .call(
            "POST",
            "/titles",
            Some(&who.token),
            Some(company),
            Some(json!({ "kind": "payable", "description": "Peças do secador", "category_id": category,
                "installments": [{ "due_on": "2026-11-20", "amount": amount }] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

async fn pay(
    api: &Running,
    who: &Person,
    company: &str,
    title: &str,
    account: &str,
    amount: i64,
) -> (StatusCode, Value) {
    let (status, _, body) = api
        .call(
            "POST",
            "/intercompany-payments",
            Some(&who.token),
            Some(company),
            Some(
                json!({ "title_id": title, "installment_number": 1, "account_id": account,
                "amount": amount, "interest": 0, "discount": 0, "settled_on": "2026-11-11" }),
            ),
        )
        .await;
    (status, body)
}

async fn count(api: &Running, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

/// Ana's company `c` pays with Dora's account in `a`; Dora is made an owner of `c` so the pair
/// shares her.
#[sqlx::test]
async fn s1b_register_reverse_and_the_live_shared_owner_through_the_real_party_adapter(
    pool: PgPool,
) {
    let w = World::start(pool).await;
    let api = &w.api;
    let (status, body) = add_member(api, &w.ana, &w.c, "dora@example.com", "owner", &[]).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = link(api, &w.dora, &w.a, &w.c).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let link_id = body["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // AC-4: Ana (owner of c) pays c's payable with a's card; one commit, both companies
    let title = payable(api, &w.ana, &w.c, 100_000).await;
    let (status, body) = pay(api, &w.ana, &w.c, &title, &card, 100_000).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let payment = body["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(body["data"]["other_company_name"], "Cerealista Pioneiro");
    assert_eq!(
        count(
            api,
            "SELECT count(*) FROM finance.intercompany_payments WHERE deleted_at IS NULL"
        )
        .await,
        1
    );
    assert_eq!(count(api, "SELECT count(*) FROM finance.transactions WHERE origin = 'intercompany' AND amount = 100000 AND direction = 'out'").await, 1);
    // A's owner reads the payment in A's view and sees only c's name
    let (status, body) = send(
        api,
        "GET",
        &format!("/intercompany-payments/{payment}"),
        &w.dora.token,
        &w.a,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["side"], "account");
    assert!(
        !body.to_string().contains(&title),
        "A must not see c's title id: {body}"
    );
    // an unrelated company's owner: the payment does not exist for it
    let (status, _) = send(
        api,
        "GET",
        &format!("/intercompany-payments/{payment}"),
        &w.dora.token,
        &w.b,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // AC-13 through the full stack: two payments of one installment at the same time
    let title2 = payable(api, &w.ana, &w.c, 50_000).await;
    let (first, second) = tokio::join!(
        pay(api, &w.ana, &w.c, &title2, &card, 50_000),
        pay(api, &w.ana, &w.c, &title2, &card, 50_000)
    );
    let mut statuses = [first.0.as_u16(), second.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses[0], 201, "{first:?} {second:?}");
    assert!(matches!(statuses[1], 409 | 422), "{first:?} {second:?}");
    assert_eq!(
        count(api, "SELECT count(*) FROM finance.settlements WHERE kind = 'intercompany' AND deleted_at IS NULL").await,
        2
    );

    // AC-31: Ana demotes Dora in c; the pair shares no owner any more
    let dora_in_c = member_id(api, &w.ana, &w.c, w.dora.id).await;
    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/members/{dora_in_c}"),
            Some(&w.ana.token),
            Some(&w.c),
            Some(json!({ "role": "restricted", "permissions": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = count(api, "SELECT count(*) FROM finance.settlements").await;
    let title3 = payable(api, &w.ana, &w.c, 10_000).await;
    let (status, body) = pay(api, &w.ana, &w.c, &title3, &card, 10_000).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(error_of(&body).0, "account_not_offered");
    assert_eq!(
        count(api, "SELECT count(*) FROM finance.settlements").await,
        before
    );
    // c's owner cannot reverse (a use of the offered account) ...
    let (status, _, body) = api
        .call(
            "DELETE",
            &format!("/intercompany-payments/{payment}"),
            Some(&w.ana.token),
            Some(&w.c),
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(error_of(&body).0, "account_not_offered");
    // ... a's owner can, with no shared owner left (AC-30): everything goes together
    let (status, _, body) = api
        .call(
            "DELETE",
            &format!("/intercompany-payments/{payment}"),
            Some(&w.dora.token),
            Some(&w.a),
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(
        count(
            api,
            "SELECT count(*) FROM finance.intercompany_payments WHERE deleted_at IS NOT NULL"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            api,
            &format!("SELECT settled FROM finance.installments WHERE title_id = '{title}'")
        )
        .await,
        0,
        "c's installment is open again"
    );
    // a's restricted member Ana (member of A, not an owner) cannot reverse the other payment
    let (status, _) = send(api, "GET", "/intercompany-payments", &w.ana.token, &w.a).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a restricted member without settlement:read"
    );
}

#[sqlx::test]
async fn s0_an_integration_key_is_refused_the_shareholder_account_with_its_own_message(
    pool: PgPool,
) {
    let w = World::start(pool).await;
    let api = &w.api;
    let own = "Chaves de integração não acessam a conta corrente de sócios.";
    let shared = "Chaves de integração não usam conta de outra companhia.";
    for (permission, message) in [
        ("shareholder_account:read", own),
        ("shareholder_account:post", own),
        ("shared_account:use", shared),
    ] {
        let (status, _, body) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&w.dora.token),
                Some(&w.a),
                Some(json!({ "name": "ERP", "permissions": ["partner:read", permission] })),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{permission}: {body}"
        );
        assert_eq!(body["error"]["field"], "permissions", "{body}");
        assert_eq!(body["error"]["message"], message, "{permission}: {body}");
    }
    let (status, _, body) = api
        .call(
            "POST",
            "/integration-keys",
            Some(&w.dora.token),
            Some(&w.a),
            Some(json!({ "name": "ERP", "permissions": ["shared_account:use", "shareholder_account:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["message"], shared, "{body}");

    let (status, _, body) = api
        .call(
            "POST",
            "/integration-keys",
            Some(&w.dora.token),
            Some(&w.a),
            Some(json!({ "name": "ERP", "permissions": ["partner:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["data"]["id"].as_str().unwrap().to_string();
    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/integration-keys/{id}"),
            Some(&w.dora.token),
            Some(&w.a),
            Some(json!({ "permissions": ["partner:read", "shareholder_account:post"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["message"], own, "{body}");
}

const PAIRS: &str = "/intercompany-settlements";

async fn post(
    api: &Running,
    credential: &str,
    company: Option<&str>,
    path: &str,
    body: &Value,
) -> (StatusCode, Value) {
    let (status, _, body) = api
        .call("POST", path, Some(credential), company, Some(body.clone()))
        .await;
    (status, body)
}

/// #140 N2 through the whole app: Dora owns `a` and `b`; Ana, in `a` only, is refused as a member
/// with every permission of a title and as an owner, and so is `a`'s integration key.
#[sqlx::test]
async fn n2_only_an_owner_of_both_companies_does_not_charge_between_them(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    let (status, body) = link(api, &w.dora, &w.a, &w.b).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let link_id = body["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let expense = payable(api, &w.dora, &w.b, 100_000).await;
    let (status, body) = pay(api, &w.dora, &w.b, &expense, &card, 100_000).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let payment = body["data"]["id"].as_str().unwrap().to_string();
    let (status, body) = send(
        api,
        "GET",
        &format!("/intercompany-payments/{payment}"),
        &w.dora.token,
        &w.a,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let owed = body["data"]["account"]["receivable_title_id"]
        .as_str()
        .unwrap()
        .to_string();
    let title = async |credential: &str| {
        let (status, body) = send(api, "GET", &format!("/titles/{owed}"), credential, &w.a).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    };
    let shown = title(&w.dora.token).await;
    assert_eq!(shown["can_not_charge_pair"], true, "{shown}");
    let mut register = json!({
        "kind": "not_charged", "title_id": owed, "amount": 40_000,
        "settled_on": chrono::Utc::now()
            .with_timezone(&chrono_tz::America::Sao_Paulo)
            .date_naive()
            .to_string(),
        "reason": "Despesa que não será cobrada.", "version": shown["version"]
    });
    let preview = register.clone();
    let path = format!("{PAIRS}/preview");
    let (status, body) = post(api, &w.dora.token, Some(&w.a), &path, &preview).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    register["preview_token"] = body["data"]["preview_token"].clone();
    let (status, body) = post(api, &w.dora.token, Some(&w.a), PAIRS, &register).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let undo_path = format!("{PAIRS}/{}/reverse", body["data"]["id"].as_str().unwrap());
    let undo = json!({
        "reason": "Lançado na conta errada.",
        "version": title(&w.dora.token).await["version"]
    });

    let refused = async |credential: &str, company: Option<&str>, who: &str| {
        for (path, body) in [
            (path.as_str(), &preview),
            (PAIRS, &register),
            (undo_path.as_str(), &undo),
        ] {
            let (status, answer) = post(api, credential, company, path, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{who} {path}: {answer}");
            assert_eq!(error_of(&answer).0, "forbidden", "{who} {path}");
        }
    };
    let granted = [
        "title:read",
        "title:update",
        "settlement:create",
        "settlement:delete",
    ];
    let ana_in_a = member_id(api, &w.dora, &w.a, w.ana.id).await;
    for (role, permissions) in [("restricted", &granted[..]), ("owner", &[][..])] {
        let (status, _, body) = api
            .call(
                "PATCH",
                &format!("/members/{ana_in_a}"),
                Some(&w.dora.token),
                Some(&w.a),
                Some(json!({ "role": role, "permissions": permissions })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(title(&w.ana.token).await["can_not_charge_pair"], false);
        refused(&w.ana.token, Some(&w.a), role).await;
    }
    let (status, _, key) = api
        .call(
            "POST",
            "/integration-keys",
            Some(&w.dora.token),
            Some(&w.a),
            Some(json!({ "name": "ERP", "permissions": granted })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    let bearer = format!("Bearer {}", key["key"].as_str().unwrap());
    refused(&bearer, None, "integration key").await;
    let live = "SELECT count(*) FROM finance.intercompany_settlements WHERE deleted_at IS NULL";
    assert_eq!(count(api, live).await, 1);

    let (status, body) = post(api, &w.dora.token, Some(&w.a), &undo_path, &undo).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(count(api, live).await, 0);
}

#[sqlx::test]
async fn n2_the_assistant_of_an_owner_is_refused_every_route_of_the_pair(pool: PgPool) {
    let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
    let body = json!({
        "kind": "not_charged", "title_id": Uuid::now_v7(), "amount": 100,
        "settled_on": "2026-12-14", "reason": "Despesa que não será cobrada.", "version": 1
    });

    for path in [
        format!("{PAIRS}/preview"),
        PAIRS.to_string(),
        format!("{PAIRS}/{}/reverse", Uuid::now_v7()),
    ] {
        let (status, answer) = mcp_send(&api.router, "POST", &path, &access, None, &body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {answer}");
        assert_eq!(error_of(&answer).0, "forbidden", "{path}");
    }
}

async fn listed(api: &Running, who: &Person, company: &str, path: &str) -> Vec<Value> {
    let (status, body) = send(api, "GET", path, &who.token, company).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    body["data"].as_array().unwrap().clone()
}

/// The records of a payment made with another company's account follow the title it paid, in the
/// ids each company gets from `finance::find_payroll_record_ids`.
#[sqlx::test]
async fn the_records_of_a_payment_follow_the_title_it_paid_in_both_companies(pool: PgPool) {
    let w = World::start(pool.clone()).await;
    let api = &w.api;
    let (status, body) = add_member(api, &w.ana, &w.c, "dora@example.com", "owner", &[]).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = link(api, &w.dora, &w.a, &w.c).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let link_id = body["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão da empresa").await;
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (expense, holder) = (
        Uuid::parse_str(&w.c).unwrap(),
        Uuid::parse_str(&w.a).unwrap(),
    );

    let other = payable(api, &w.ana, &w.c, 70_000).await;
    let (status, body) = pay(api, &w.ana, &w.c, &other, &card, 70_000).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    for company in [expense, holder] {
        assert_eq!(
            finance::find_payroll_record_ids(&pool, company)
                .await
                .unwrap(),
            Vec::<Uuid>::new()
        );
    }

    let title = payable(api, &w.ana, &w.c, 100_000).await;
    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true
         WHERE id = (SELECT category_id FROM finance.titles WHERE id = $1)",
    )
    .bind(Uuid::parse_str(&title).unwrap())
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = pay(api, &w.ana, &w.c, &title, &card, 100_000).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let payment = body["data"]["id"].as_str().unwrap().to_string();

    type Rows = (Uuid, Uuid, Uuid, Uuid);
    let (settlement, own_payable, transaction, receivable): Rows = sqlx::query_as(
        "SELECT settlement_id, payable_title_id, transaction_id, receivable_title_id
         FROM finance.intercompany_payments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&payment).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    let title = Uuid::parse_str(&title).unwrap();
    let paid = Uuid::parse_str(&payment).unwrap();
    for (company, expected) in [
        (expense, vec![title, settlement, own_payable, paid]),
        (holder, vec![receivable, transaction, paid]),
    ] {
        let found = finance::find_payroll_record_ids(&pool, company)
            .await
            .unwrap();
        assert_eq!(found.len(), expected.len());
        assert_eq!(BTreeSet::from_iter(found), BTreeSet::from_iter(expected));
    }

    for (who, company, id) in [(&w.ana, &w.c, expense), (&w.dora, &w.a, holder)] {
        let ids: Vec<String> = finance::find_payroll_record_ids(&pool, id)
            .await
            .unwrap()
            .iter()
            .map(Uuid::to_string)
            .collect();
        for path in ["/titles", "/transactions", "/intercompany-payments"] {
            let records = listed(api, who, company, path).await;
            let (covered, free): (Vec<_>, Vec<_>) = records.iter().partition(|record| {
                let text = record.to_string();
                ids.iter().any(|id| text.contains(id))
            });
            assert!(
                !covered.is_empty() || (path == "/transactions" && id == expense),
                "{path}"
            );
            for record in free {
                assert!(!record.to_string().contains("100000"), "{path}: {record}");
            }
        }
    }

    let (status, _, body) = api
        .call(
            "DELETE",
            &format!("/intercompany-payments/{payment}"),
            Some(&w.ana.token),
            Some(&w.c),
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    for (company, count) in [(expense, 4), (holder, 3)] {
        let found = finance::find_payroll_record_ids(&pool, company)
            .await
            .unwrap();
        assert_eq!(found.len(), count);
    }

    let (status, body) = send(
        api,
        "POST",
        &format!("/titles/{title}/purge"),
        &w.ana.token,
        &w.c,
    )
    .await;
    assert!(status.is_success(), "{body}");
    for (company, expected) in [
        (expense, vec![own_payable, paid]),
        (holder, vec![receivable, transaction, paid]),
    ] {
        let found = finance::find_payroll_record_ids(&pool, company)
            .await
            .unwrap();
        assert_eq!(BTreeSet::from_iter(found), BTreeSet::from_iter(expected));
    }
}
