//! The permission "Desfazer ticket ligado a nota, contrato ou conta" (`linked_ticket:manage`) over
//! the whole app: only an owner gives it, one company at a time, and neither an integration key nor
//! the assistant gets to give or hold it.

use super::qa_78_s1a::{Person, add_member, company, member_id, person};
use super::*;

const LINKED: &str = "linked_ticket:manage";
const OWNER_ONLY: &str = "Só um dono pode dar esta permissão.";

async fn change_permissions(
    api: &Running,
    by: &Person,
    company: &str,
    member: &str,
    permissions: &[&str],
) -> (StatusCode, Value) {
    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/members/{member}"),
            Some(&by.token),
            Some(company),
            Some(json!({ "permissions": permissions })),
        )
        .await;
    (status, body)
}

#[sqlx::test]
async fn only_an_owner_gives_it_in_one_company_and_whoever_manages_the_team_takes_it_away(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let olavo = person(
        &api,
        "Olavo",
        "olavo@example.com",
        "(14) 97777-0001",
        "390.533.447-05",
    )
    .await;
    let caio = person(
        &api,
        "Caio",
        "caio@example.com",
        "(14) 97777-0002",
        "529.982.247-25",
    )
    .await;
    let lia = person(
        &api,
        "Lia",
        "lia@example.com",
        "(14) 97777-0003",
        "111.444.777-35",
    )
    .await;
    let first = company(&api, &olavo, "Cerealista Um", "11.222.333/0001-81").await;
    let second = company(&api, &olavo, "Cerealista Dois", "11.222.333/0002-62").await;
    let manager = [
        "member:create",
        "member:read",
        "member:update",
        "ticket:update",
        LINKED,
    ];
    let without = ["ticket:update"];
    let with = ["ticket:update", LINKED];

    let (status, given) = add_member(
        &api,
        &olavo,
        &first,
        "caio@example.com",
        "restricted",
        &manager,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{given}");
    let (status, elsewhere) = add_member(
        &api,
        &olavo,
        &second,
        "caio@example.com",
        "restricted",
        &without,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{elsewhere}");
    assert_eq!(
        elsewhere["data"]["effective_permissions"],
        json!(["ticket:update"])
    );

    let (status, refused) =
        add_member(&api, &caio, &first, "lia@example.com", "restricted", &with).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"]["message"], OWNER_ONLY);
    let (status, added) = add_member(
        &api,
        &caio,
        &first,
        "lia@example.com",
        "restricted",
        &without,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let member = member_id(&api, &olavo, &first, lia.id).await;

    let (status, refused) = change_permissions(&api, &caio, &first, &member, &with).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"]["message"], OWNER_ONLY);
    let (status, given) = change_permissions(&api, &olavo, &first, &member, &with).await;
    assert_eq!(status, StatusCode::OK, "{given}");
    assert_eq!(
        given["data"]["permissions"],
        json!([LINKED, "ticket:update"])
    );
    let (status, taken) = change_permissions(&api, &caio, &first, &member, &without).await;
    assert_eq!(status, StatusCode::OK, "{taken}");
    assert_eq!(taken["data"]["permissions"], json!(["ticket:update"]));
}

#[sqlx::test]
async fn an_integration_key_never_has_it(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;

    let (status, _, refused) = api
        .call(
            "POST",
            "/integration-keys",
            Some(&token),
            Some(&company),
            Some(json!({ "name": "ERP", "permissions": ["ticket:update", LINKED] })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "permissions");
    assert_eq!(
        refused["error"]["message"],
        "Chaves de integração não desfazem ticket ligado a nota, contrato ou conta."
    );
    integration_key(&api, &token, &company, &["ticket:update"]).await;
}

#[sqlx::test]
async fn not_even_an_owner_gives_it_through_the_assistant(pool: PgPool) {
    let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
    let body =
        json!({ "contact": "lia@example.com", "role": "restricted", "permissions": [LINKED] });

    for (method, path) in [
        ("POST", "/members"),
        ("PATCH", "/members/0190a8a8-7b1c-7c3e-8f00-000000000001"),
    ] {
        let (status, answer) = register_items(
            &api,
            &access,
            json!([{ "method": method, "path": path, "body": body }]),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {answer}");
    }
    assert_eq!(confirmations_stored(&api.pool).await, 0);
}
