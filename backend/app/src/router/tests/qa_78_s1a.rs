//! QA of #78 S1-A (ADR 0025 Delta 3a, spec AC-1, AC-2, AC-8, AC-9, AC-21, AC-29, AC-32, AC-34), over
//! HTTP through the whole app: real sessions, the real party ownership adapter and a real
//! PostgreSQL (`sqlx::test`). The developer's HTTP tests use a fake `OwnerDirectory`; these do not.
#![allow(clippy::unwrap_used)]

use super::*;

const DORA_A: &str = "11.222.333/0001-81";
const DORA_B: &str = "11.222.333/0002-62";
const ANA_C: &str = "11.444.777/0001-61";

pub(super) struct Person {
    pub(super) id: Uuid,
    pub(super) token: String,
}

pub(super) async fn person(
    api: &Running,
    name: &str,
    email: &str,
    phone: &str,
    document: &str,
) -> Person {
    let (status, _, body) = api
        .call(
            "POST",
            "/users",
            None,
            None,
            Some(json!({
                "name": name, "email": email, "phone": phone, "document": document,
                "confirmation_channel": "email"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id: Uuid = sqlx::query_scalar(
        "UPDATE party.users SET confirmed_at = now(), email_proven_at = now(), phone_proven_at = now()
         WHERE email = $1 RETURNING id",
    )
    .bind(email)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    let (status, _, _) = api
        .call(
            "POST",
            "/auth/codes",
            None,
            None,
            Some(json!({ "contact": email })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = code_in(api.sent_with("login_code").await.last().unwrap());
    let (status, headers, body) = api
        .call(
            "POST",
            "/auth/sessions",
            None,
            None,
            Some(json!({ "contact": email, "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    Person {
        id,
        token: session_cookie(&headers),
    }
}

pub(super) async fn company(api: &Running, who: &Person, name: &str, document: &str) -> String {
    let (status, _, body) = api
        .call(
            "POST",
            "/companies",
            Some(&who.token),
            None,
            Some(json!({ "name": name, "document": document, "kind": "grain_merchant" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

pub(super) async fn account(api: &Running, who: &Person, company: &str, name: &str) -> String {
    let (status, _, body) = api
        .call(
            "POST",
            "/accounts",
            Some(&who.token),
            Some(company),
            Some(json!({ "name": name, "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

pub(super) async fn add_member(
    api: &Running,
    by: &Person,
    company: &str,
    email: &str,
    role: &str,
    permissions: &[&str],
) -> (StatusCode, Value) {
    let (status, _, body) = api
        .call(
            "POST",
            "/members",
            Some(&by.token),
            Some(company),
            Some(json!({ "contact": email, "role": role, "permissions": permissions })),
        )
        .await;
    (status, body)
}

pub(super) async fn member_id(api: &Running, by: &Person, company: &str, user: Uuid) -> String {
    let (status, _, body) = api
        .call("GET", "/members", Some(&by.token), Some(company), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|member| member["user_id"].as_str() == Some(&user.to_string()))
        .unwrap_or_else(|| panic!("member {user} not in {body}"))["id"]
        .as_str()
        .unwrap()
        .to_string()
}

pub(super) async fn link(api: &Running, who: &Person, from: &str, to: &str) -> (StatusCode, Value) {
    let (status, _, body) = api
        .call(
            "POST",
            "/sharing-links",
            Some(&who.token),
            Some(from),
            Some(json!({ "company_id": to })),
        )
        .await;
    (status, body)
}

pub(super) async fn offer(
    api: &Running,
    who: &Person,
    company: &str,
    link: &str,
    account: &str,
) -> (StatusCode, Value) {
    let (status, _, body) = api
        .call(
            "POST",
            &format!("/sharing-links/{link}/offers"),
            Some(&who.token),
            Some(company),
            Some(json!({ "account_id": account })),
        )
        .await;
    (status, body)
}

pub(super) async fn send(
    api: &Running,
    method: &str,
    path: &str,
    credential: &str,
    company: &str,
) -> (StatusCode, Value) {
    let (status, _, body) = api
        .call(method, path, Some(credential), Some(company), None)
        .await;
    (status, body)
}

pub(super) fn error_of(body: &Value) -> (&str, &str) {
    (
        body["error"]["code"].as_str().unwrap(),
        body["error"]["message"].as_str().unwrap_or_default(),
    )
}

async fn live(api: &Running, table: &str) -> i64 {
    let filter = if table == "sharing_links" {
        "removed_at IS NULL"
    } else {
        "withdrawn_at IS NULL"
    };
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM finance.{table} WHERE {filter}"
    )))
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

/// Dora owns grain A and farm B, Ana owns C and is a restricted member of A.
pub(super) struct World {
    pub(super) api: Running,
    pub(super) dora: Person,
    pub(super) ana: Person,
    pub(super) a: String,
    pub(super) b: String,
    pub(super) c: String,
}

impl World {
    pub(super) async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let dora = person(
            &api,
            "Dora",
            "dora@example.com",
            "(14) 95555-5555",
            "390.533.447-05",
        )
        .await;
        let ana = person(
            &api,
            "Ana",
            "ana@example.com",
            "(14) 99999-9999",
            "529.982.247-25",
        )
        .await;
        let a = company(&api, &dora, "Cerealista Pioneiro", DORA_A).await;
        let b = company(&api, &dora, "Fazenda São Carlos", DORA_B).await;
        let c = company(&api, &ana, "Agro Terceira", ANA_C).await;
        let (status, body) =
            add_member(&api, &dora, &a, "ana@example.com", "restricted", &[]).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        Self {
            api,
            dora,
            ana,
            a,
            b,
            c,
        }
    }
}

#[sqlx::test]
async fn ac8_ac2_ac34_links_across_the_real_app(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    let unknown = Uuid::now_v7().to_string();

    // refused for a non-owner of either side: one 403, the same body as for an unknown company
    let (s1, not_owner_here) = link(api, &w.ana, &w.a, &w.b).await; // member (not owner) of A
    let (s2, not_owner_there) = link(api, &w.ana, &w.c, &w.a).await; // owner of C, member of A
    let (s3, not_member_there) = link(api, &w.dora, &w.a, &w.c).await; // Dora is no member of C
    let (s4, no_such_company) = link(api, &w.dora, &w.a, &unknown).await;
    for status in [s1, s2, s3, s4] {
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    assert_eq!(error_of(&not_owner_here).0, "forbidden");
    assert_eq!(not_owner_there, not_owner_here, "owner of one side only");
    assert_eq!(not_member_there, not_owner_here, "not a member there");
    assert_eq!(no_such_company, not_owner_here, "no such company");
    assert_eq!(live(api, "sharing_links").await, 0);

    // self link: 422 on company_id, no id in the message
    let (status, body) = link(api, &w.dora, &w.a, &w.a).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invalid");
    assert_eq!(body["error"]["field"], "company_id");

    // an owner of both links them; only the other company's NAME comes back
    let (status, body) = link(api, &w.dora, &w.a, &w.b).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let link_id = body["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(body["data"]["other_company"]["name"], "Fazenda São Carlos");
    assert_eq!(
        body["data"]["other_company"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["name"]
    );
    assert!(!body.to_string().contains(&w.b), "{body}");
    assert_eq!(body["data"]["shared_owner"], true);

    // duplicate from either side: 409 (and a non-owner still gets 403 first, AC-34)
    for (who, from, to) in [(&w.dora, &w.a, &w.b), (&w.dora, &w.b, &w.a)] {
        let (status, body) = link(api, who, from, to).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["error"]["code"], "company_link_exists");
    }
    let (status, _) = link(api, &w.ana, &w.a, &w.b).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(live(api, "sharing_links").await, 1);

    // both sides list it; a third company sees nothing and cannot touch it (404 after the owner check)
    for company in [&w.a, &w.b] {
        let (status, body) = send(api, "GET", "/sharing-links", &w.dora.token, company).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"].as_array().unwrap().len(), 1, "{body}");
    }
    let (status, body) = send(api, "GET", "/sharing-links", &w.ana.token, &w.c).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"], json!([]));
    let (status, body) = send(
        api,
        "DELETE",
        &format!("/sharing-links/{link_id}"),
        &w.ana.token,
        &w.c,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    // a member who is not an owner: 403 on the list and on the removal
    let (status, _) = send(api, "GET", "/sharing-links", &w.ana.token, &w.a).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        api,
        "DELETE",
        &format!("/sharing-links/{link_id}"),
        &w.ana.token,
        &w.a,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(live(api, "sharing_links").await, 1);
}

#[sqlx::test]
async fn ac9_ac1_ac21_ac22_offers_and_removal_across_the_real_app(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    let (_, created) = link(api, &w.dora, &w.a, &w.b).await;
    let link_id = created["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    let caixa_b = account(api, &w.dora, &w.b, "Caixa da Fazenda").await;

    // default none: nothing offered, nothing listed
    let (status, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.b).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"], json!([]));

    // an offer is made by the account's company only: B cannot offer A's account (404), nor its own
    // account on a link id it does not hold; an invented link or account id is 404
    let (status, body) = offer(api, &w.dora, &w.b, &link_id, &card).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &caixa_b).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, _) = offer(api, &w.dora, &w.a, &Uuid::now_v7().to_string(), &card).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = offer(api, &w.dora, &w.a, &link_id, &Uuid::now_v7().to_string()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // a non-owner of A: 403 before anything else, even with forged ids
    let (status, _) = offer(api, &w.ana, &w.a, &Uuid::now_v7().to_string(), &card).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // another company's owner holding the link id: 404, the link is not theirs
    let own_c = account(api, &w.ana, &w.c, "Caixa C").await;
    let (status, body) = offer(api, &w.ana, &w.c, &link_id, &own_c).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(live(api, "account_offers").await, 0);

    // the owner of A offers; the target is the link's other side
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        body["data"]["offered_by_us"][0]["account_name"],
        "Cartão SCVC"
    );
    assert!(!body.to_string().contains(&w.b), "{body}");
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "account_already_offered");

    // B sees the NAME of the account and of the company, nothing else
    let (status, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.b).await;
    assert_eq!(status, StatusCode::OK);
    let item = &body["data"][0];
    assert_eq!(body["data"].as_array().unwrap().len(), 1, "{body}");
    assert_eq!(item["account_name"], "Cartão SCVC");
    assert_eq!(item["company_name"], "Cerealista Pioneiro");
    let mut keys: Vec<&String> = item.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["account_id", "account_name", "company_name", "credit_card"]
    );
    assert!(!body.to_string().contains(&w.a), "{body}");
    // A does not list it as offered to it, and the link of B shows it as offered to B
    let (_, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.a).await;
    assert_eq!(body["data"], json!([]));
    let (_, body) = send(api, "GET", "/sharing-links", &w.dora.token, &w.b).await;
    assert_eq!(
        body["data"][0]["offered_to_us"][0]["account_name"],
        "Cartão SCVC"
    );
    assert_eq!(body["data"][0]["offered_by_us"], json!([]));

    // withdrawing: only the account's company (404 from B), then it is gone at once
    let path = format!("/sharing-links/{link_id}/offers/{card}");
    let (status, _) = send(api, "DELETE", &path, &w.dora.token, &w.b).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(api, "DELETE", &path, &w.ana.token, &w.a).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(api, "DELETE", &path, &w.dora.token, &w.a).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(api, "DELETE", &path, &w.dora.token, &w.a).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.b).await;
    assert_eq!(body["data"], json!([]));

    // offer again, then B's owner removes the link: the offer dies in the same commit
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(live(api, "account_offers").await, 1);
    let (status, _) = send(
        api,
        "DELETE",
        &format!("/sharing-links/{link_id}"),
        &w.dora.token,
        &w.b,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(live(api, "account_offers").await, 0);
    assert_eq!(live(api, "sharing_links").await, 0);
    let (_, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.b).await;
    assert_eq!(body["data"], json!([]));
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, _) = send(
        api,
        "DELETE",
        &format!("/sharing-links/{link_id}"),
        &w.dora.token,
        &w.a,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // the pair may be linked again afterwards, with no offer carried over
    let (status, body) = link(api, &w.dora, &w.b, &w.a).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (_, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.b).await;
    assert_eq!(body["data"], json!([]));

    // B's own account list never shows A's account (Vigia-Sec test 8)
    let (_, body) = send(api, "GET", "/accounts", &w.dora.token, &w.b).await;
    assert!(
        !body.to_string().contains(&card) && !body.to_string().contains("Cartão SCVC"),
        "{body}"
    );

    // each audit copy holds only its own company's ids (Vigia-Sec test 13)
    api.dispatcher.deliver_pending().await;
    let copies: Vec<(Uuid, Value)> = sqlx::query_as(
        "SELECT company_id, after FROM audit.change_records WHERE action = 'finance.account_offer.create'",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap();
    assert_eq!(copies.len(), 4, "two offers, two companies each");
    for (company_id, after) in copies {
        let text = after.to_string();
        let (own, other) = if company_id.to_string() == w.a {
            (&w.a, &w.b)
        } else {
            (&w.b, &w.a)
        };
        assert!(
            !text.contains(other),
            "the copy of {own} names the id of {other}: {text}"
        );
        assert_eq!(
            after.get("account_id").is_some(),
            company_id.to_string() == w.a,
            "the account id only in the account company's copy: {text}"
        );
    }

    // both companies carry the audit of the link and the offer
    for action in [
        "finance.sharing_link.create",
        "finance.account_offer.create",
        "finance.sharing_link.remove",
    ] {
        let companies: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT company_id) FROM audit.change_records WHERE action = $1",
        )
        .bind(action)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(companies, 2, "{action}");
    }
}

/// AC-22 / AC-21 wording: "the account no longer appears". S4 is where the spec files it, but the
/// S1-A list was wrong for it (QA F-1, fixed in 618f155a).
#[sqlx::test]
async fn ac22_a_removed_account_is_no_longer_listed_as_offered(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    let (_, created) = link(api, &w.dora, &w.a, &w.b).await;
    let link_id = created["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    let (status, _) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = send(
        api,
        "DELETE",
        &format!("/accounts/{card}"),
        &w.dora.token,
        &w.a,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.b).await;
    assert_eq!(
        body["data"],
        json!([]),
        "removed account still offered: {body}"
    );
}

#[sqlx::test]
async fn ac32_ac29_only_an_owner_grants_shared_account_use_and_keys_never_have_it(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    let bia = person(
        api,
        "Bia",
        "bia@example.com",
        "(14) 97777-7777",
        "111.444.777-35",
    )
    .await;
    // Ana becomes a manager of A: she may add and change members, holds partner:read
    let ana_member = member_id(api, &w.dora, &w.a, w.ana.id).await;
    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/members/{ana_member}"),
            Some(&w.dora.token),
            Some(&w.a),
            Some(json!({ "permissions": ["member:create", "member:update", "member:read", "partner:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // a manager adding the permission is refused, in both routes; a plain one is fine
    let (status, body) = add_member(
        api,
        &w.ana,
        &w.a,
        "bia@example.com",
        "restricted",
        &["shared_account:use"],
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "forbidden");
    let (status, body) = add_member(
        api,
        &w.ana,
        &w.a,
        "bia@example.com",
        "restricted",
        &["partner:read"],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let bia_member = member_id(api, &w.dora, &w.a, bia.id).await;
    let patch = |who: &Person, permissions: Value| {
        let path = format!("/members/{bia_member}");
        let credential = who.token.clone();
        let company = w.a.clone();
        async move {
            let (status, _, body) = api
                .call(
                    "PATCH",
                    &path,
                    Some(&credential),
                    Some(&company),
                    Some(json!({ "permissions": permissions })),
                )
                .await;
            (status, body)
        }
    };
    let (status, body) = patch(&w.ana, json!(["partner:read", "shared_account:use"])).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    // without the permission Bia cannot read the offered accounts
    let (status, _) = send(api, "GET", "/offered-accounts", &bia.token, &w.a).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // the owner grants it; Bia then lists offered accounts (200) but never the links (owners only)
    let (status, body) = patch(&w.dora, json!(["partner:read", "shared_account:use"])).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = send(api, "GET", "/offered-accounts", &bia.token, &w.a).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = send(api, "GET", "/sharing-links", &bia.token, &w.a).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // the manager keeping it as it is (no addition) is allowed; removing it stays possible
    let (status, body) = patch(&w.ana, json!(["partner:read", "shared_account:use"])).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = patch(&w.ana, json!(["partner:read"])).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = send(api, "GET", "/offered-accounts", &bia.token, &w.a).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // integration keys: the permission is refused at creation; any other key is refused on every route
    let (status, _, body) = api
        .call(
            "POST",
            "/integration-keys",
            Some(&w.dora.token),
            Some(&w.a),
            Some(json!({ "name": "ERP", "permissions": ["shared_account:use"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "permissions");
    let key = integration_key(
        api,
        &w.dora.token,
        &w.a,
        &["account:read", "account:create"],
    )
    .await;
    let (_, created) = link(api, &w.dora, &w.a, &w.b).await;
    let link_id = created["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    for (method, path, payload) in [
        ("GET", "/sharing-links".to_string(), None),
        ("GET", "/offered-accounts".to_string(), None),
        (
            "POST",
            "/sharing-links".to_string(),
            Some(json!({ "company_id": w.b })),
        ),
        ("DELETE", format!("/sharing-links/{link_id}"), None),
        (
            "POST",
            format!("/sharing-links/{link_id}/offers"),
            Some(json!({ "account_id": card })),
        ),
        (
            "DELETE",
            format!("/sharing-links/{link_id}/offers/{card}"),
            None,
        ),
    ] {
        let (status, _, body) = api
            .call(method, &path, Some(&key), Some(&w.a), payload)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {body}");
    }
    assert_eq!(live(api, "sharing_links").await, 1);
    assert_eq!(live(api, "account_offers").await, 0);
}

#[sqlx::test]
async fn d1_1_the_offer_follows_the_live_shared_owner_through_the_real_party_adapter(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    // Dora becomes an owner of C too, so A and C share her
    let (status, body) = add_member(api, &w.ana, &w.c, "dora@example.com", "owner", &[]).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = link(api, &w.dora, &w.a, &w.c).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let link_id = body["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    let second = account(api, &w.dora, &w.a, "Caixa A").await;
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &card).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (_, body) = send(api, "GET", "/offered-accounts", &w.ana.token, &w.c).await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1, "{body}");

    // Ana demotes Dora in C: the pair no longer shares an owner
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
    let (_, body) = send(api, "GET", "/offered-accounts", &w.ana.token, &w.c).await;
    assert_eq!(body["data"], json!([]), "hidden at once: {body}");
    let (_, body) = send(api, "GET", "/sharing-links", &w.dora.token, &w.a).await;
    assert_eq!(body["data"][0]["shared_owner"], false, "{body}");
    // Delta 6: what the other company offers is not shown once the pair shares no owner
    assert_eq!(body["data"][0]["offered_to_us"], json!([]), "{body}");
    let (_, body) = send(api, "GET", "/sharing-links", &w.ana.token, &w.c).await;
    assert_eq!(body["data"][0]["shared_owner"], false, "{body}");
    assert_eq!(
        body["data"][0]["offered_to_us"],
        json!([]),
        "C must not see A's names: {body}"
    );
    let (status, body) = offer(api, &w.dora, &w.a, &link_id, &second).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "link_owner_not_shared");
    // AC-21: an owner of either side removes the link — Dora (owner of A only) still can
    let (status, _) = send(
        api,
        "DELETE",
        &format!("/sharing-links/{link_id}"),
        &w.dora.token,
        &w.a,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(live(api, "account_offers").await, 0);
}

#[sqlx::test]
async fn concurrent_creations_leave_one_link_and_one_offer(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    for round in 0..4 {
        let (first, second) = tokio::join!(
            link(api, &w.dora, &w.a, &w.b),
            link(api, &w.dora, &w.b, &w.a)
        );
        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::CREATED, StatusCode::CONFLICT],
            "round {round}: {first:?} {second:?}"
        );
        let winner = if first.0 == StatusCode::CREATED {
            &first.1
        } else {
            &second.1
        };
        let link_id = winner["data"]["id"].as_str().unwrap().to_string();
        let loser = if first.0 == StatusCode::CONFLICT {
            &first.1
        } else {
            &second.1
        };
        assert_eq!(loser["error"]["code"], "company_link_exists");
        assert_eq!(live(api, "sharing_links").await, 1);

        let (first, second) = tokio::join!(
            offer(api, &w.dora, &w.a, &link_id, &card),
            offer(api, &w.dora, &w.a, &link_id, &card)
        );
        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::CREATED, StatusCode::CONFLICT],
            "round {round}: {first:?} {second:?}"
        );
        assert_eq!(live(api, "account_offers").await, 1);

        let (status, _) = send(
            api,
            "DELETE",
            &format!("/sharing-links/{link_id}"),
            &w.dora.token,
            &w.b,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(live(api, "sharing_links").await, 0);
        assert_eq!(live(api, "account_offers").await, 0);
    }
}

#[sqlx::test]
async fn purging_an_offered_account_removes_its_offers_and_leaves_the_link(pool: PgPool) {
    let w = World::start(pool).await;
    let api = &w.api;
    let (_, created) = link(api, &w.dora, &w.a, &w.b).await;
    let link_id = created["data"]["id"].as_str().unwrap().to_string();
    let card = account(api, &w.dora, &w.a, "Cartão SCVC").await;
    let keep = account(api, &w.dora, &w.a, "Caixa A").await;
    for id in [&card, &keep] {
        let (status, body) = offer(api, &w.dora, &w.a, &link_id, id).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, body) = send(
        api,
        "POST",
        &format!("/accounts/{card}/purge"),
        &w.dora.token,
        &w.a,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.account_offers")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(
        total, 1,
        "the purged account's offers (withdrawn too) are gone, the other stays"
    );
    assert_eq!(live(api, "sharing_links").await, 1);
    let (_, body) = send(api, "GET", "/offered-accounts", &w.dora.token, &w.b).await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1, "{body}");
    assert_eq!(body["data"][0]["account_name"], "Caixa A");
}
