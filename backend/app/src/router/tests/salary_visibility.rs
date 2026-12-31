//! "Ver o salário de cada pessoa" (#158), slice 1, over the whole app: who already had Contas a
//! pagar keeps the pay, and who sees the bills without the pay gives it to nobody, not even by the
//! places that show it to who has no "Ver" in Contas a pagar. Until slices 2 to 4, the bills
//! without the pay open nothing.

use super::qa_78_s1a::{Person, add_member, company, member_id, person};
use super::*;

const WITH_PAY: &str = "title:read";
const WITHOUT_PAY: &str = "title_without_salary:read";
const BESIDE_THE_BILLS: [&str; 7] = [
    "change_record:read",
    "integration_key:create",
    "integration_key:update",
    "member:create",
    "member:update",
    "settlement:read",
    "transaction:read",
];

async fn write(
    api: &Running,
    by: &Person,
    company: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let (status, _, answer) = api
        .call(method, path, Some(&by.token), Some(company), Some(body))
        .await;
    (status, answer)
}

async fn team(api: &Running) -> [Person; 3] {
    [
        person(
            api,
            "Olavo",
            "olavo@example.com",
            "(14) 97777-0001",
            "390.533.447-05",
        )
        .await,
        person(
            api,
            "Carla",
            "carla@example.com",
            "(14) 97777-0002",
            "529.982.247-25",
        )
        .await,
        person(
            api,
            "Bia",
            "bia@example.com",
            "(14) 97777-0003",
            "111.444.777-35",
        )
        .await,
    ]
}

#[sqlx::test]
async fn who_already_had_contas_a_pagar_keeps_the_pay_and_still_gives_it(pool: PgPool) {
    let api = Running::start(pool).await;
    let [olavo, carla, bia] = team(&api).await;
    let company = company(&api, &olavo, "Cerealista Um", "11.222.333/0001-81").await;
    let (status, added) = add_member(
        &api,
        &olavo,
        &company,
        "carla@example.com",
        "restricted",
        &["member:create", WITH_PAY],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(
        added["data"]["permissions"],
        json!(["member:create", WITH_PAY])
    );

    let (status, added) = add_member(
        &api,
        &carla,
        &company,
        "bia@example.com",
        "restricted",
        &[WITH_PAY],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");

    let (status, _, hers) = api
        .call("GET", "/company", Some(&bia.token), Some(&company), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{hers}");
    let membership = &hers["data"]["membership"];
    assert_eq!(membership["permissions"], json!([WITH_PAY]));
    assert_eq!(
        membership["effective_permissions"],
        json!(["salary:read", WITH_PAY, WITHOUT_PAY])
    );
}

#[sqlx::test]
async fn who_sees_the_bills_without_the_pay_gives_the_pay_to_nobody(pool: PgPool) {
    let api = Running::start(pool).await;
    let [olavo, carla, bia] = team(&api).await;
    let company = company(&api, &olavo, "Cerealista Um", "11.222.333/0001-81").await;
    let hers = [
        "integration_key:create",
        "integration_key:update",
        "member:create",
        "member:update",
        WITHOUT_PAY,
    ];
    let (status, added) = add_member(
        &api,
        &olavo,
        &company,
        "carla@example.com",
        "restricted",
        &hers,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let herself = format!(
        "/members/{}",
        member_id(&api, &olavo, &company, carla.id).await
    );

    for pay in [
        WITH_PAY,
        "employee_payment:read",
        "payroll:read",
        "salary:read",
    ] {
        let wider = [&hers[..], &[pay]].concat();
        for (method, path, body) in [
            (
                "POST",
                "/members",
                json!({ "contact": "bia@example.com", "role": "restricted", "permissions": [pay] }),
            ),
            ("PATCH", herself.as_str(), json!({ "permissions": wider })),
            (
                "POST",
                "/integration-keys",
                json!({ "name": "ERP", "permissions": [pay] }),
            ),
        ] {
            let (status, refused) = write(&api, &carla, &company, method, path, body).await;
            let context = format!("{method} {path} {pay}: {refused}");
            assert_eq!(status, StatusCode::FORBIDDEN, "{context}");
            assert_eq!(
                refused["error"]["message"], "Você não tem permissão para esta ação.",
                "{context}"
            );
        }
    }

    let (status, added) = add_member(
        &api,
        &carla,
        &company,
        "bia@example.com",
        "restricted",
        &[WITHOUT_PAY],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let (status, key) = write(
        &api,
        &carla,
        &company,
        "POST",
        "/integration-keys",
        json!({ "name": "ERP", "permissions": [WITHOUT_PAY] }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    let bia = member_id(&api, &olavo, &company, bia.id).await;
    for path in [
        format!("/members/{bia}"),
        format!("/integration-keys/{}", key["data"]["id"].as_str().unwrap()),
    ] {
        let with_pay = json!({ "permissions": [WITH_PAY] });
        let (status, refused) =
            write(&api, &carla, &company, "PATCH", &path, with_pay.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {refused}");
        let (status, given) = write(&api, &olavo, &company, "PATCH", &path, with_pay).await;
        assert_eq!(status, StatusCode::OK, "{path}: {given}");
        assert_eq!(given["data"]["permissions"], json!([WITH_PAY]), "{path}");
    }
}

/// Olavo gave Carla the bills without the pay, and Baixas, Lançamentos and Auditoria, and made a
/// key with two of these. Answers the team, the company, and the paths of Carla's membership and
/// of the key.
async fn carla_edits_members_and_keys(api: &Running) -> ([Person; 3], String, String, String) {
    let team = team(api).await;
    let [olavo, carla, _] = &team;
    let company = company(api, olavo, "Cerealista Um", "11.222.333/0001-81").await;
    let hers = [&BESIDE_THE_BILLS[..], &[WITHOUT_PAY]].concat();
    let (status, added) = add_member(
        api,
        olavo,
        &company,
        "carla@example.com",
        "restricted",
        &hers,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let herself = format!(
        "/members/{}",
        member_id(api, olavo, &company, carla.id).await
    );
    let (status, key) = write(
        api,
        olavo,
        &company,
        "POST",
        "/integration-keys",
        json!({ "name": "Banco", "permissions": ["settlement:read", WITHOUT_PAY] }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    let key = format!("/integration-keys/{}", key["data"]["id"].as_str().unwrap());
    (team, company, herself, key)
}

#[sqlx::test]
async fn who_does_not_see_the_pay_opens_no_other_way_to_it(pool: PgPool) {
    let api = Running::start(pool).await;
    let ([_, carla, _], company, herself, key) = carla_edits_members_and_keys(&api).await;
    let bia = |code: &str| json!({ "contact": "bia@example.com", "role": "restricted", "permissions": [code] });
    let not_hers = "Você não tem permissão para esta ação.";

    for (method, path, body, text) in [
        ("POST", "/members", bia("transaction:read"), not_hers),
        ("POST", "/members", bia("settlement:read"), not_hers),
        ("POST", "/members", bia("change_record:read"), not_hers),
        (
            "PATCH",
            herself.as_str(),
            json!({ "permissions": BESIDE_THE_BILLS }),
            "Estas permissões mostrariam o salário de cada pessoa",
        ),
        (
            "POST",
            "/integration-keys",
            json!({ "name": "ERP", "permissions": ["settlement:read"] }),
            not_hers,
        ),
        (
            "PATCH",
            key.as_str(),
            json!({ "permissions": ["settlement:read"] }),
            not_hers,
        ),
    ] {
        let context = format!("{method} {path} {body}");
        let (status, refused) = write(&api, &carla, &company, method, path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{context}: {refused}");
        assert_eq!(refused["error"]["code"], "forbidden", "{context}");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.starts_with(text), "{context}: {message}");
    }
}

#[sqlx::test]
async fn the_owner_opens_the_pay_and_who_already_saw_it_keeps_it(pool: PgPool) {
    let api = Running::start(pool).await;
    let ([olavo, carla, bia], company, herself, key) = carla_edits_members_and_keys(&api).await;
    let (status, added) = add_member(
        &api,
        &olavo,
        &company,
        "bia@example.com",
        "restricted",
        &["settlement:read", "transaction:read"],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let bia = format!(
        "/members/{}",
        member_id(&api, &olavo, &company, bia.id).await
    );
    let alone = json!({ "permissions": ["settlement:read"] });

    for (by, path, body) in [
        (&olavo, &key, alone.clone()),
        (&carla, &bia, alone),
        (&olavo, &herself, json!({ "permissions": BESIDE_THE_BILLS })),
        (&carla, &key, json!({ "name": "Banco do ERP" })),
        (
            &carla,
            &bia,
            json!({ "permissions": ["settlement:read", "transaction:read"] }),
        ),
    ] {
        let context = format!("{path} {body}");
        let (status, saved) = write(&api, by, &company, "PATCH", path, body).await;
        assert_eq!(status, StatusCode::OK, "{context}: {saved}");
    }
}

#[sqlx::test]
async fn the_bills_without_the_pay_open_nothing_until_the_pay_comes_with_them(pool: PgPool) {
    let api = Running::start(pool).await;
    let ([olavo, carla, _], company, herself, _) = carla_edits_members_and_keys(&api).await;
    let key = integration_key(
        &api,
        &olavo.token,
        &company,
        &["settlement:read", WITHOUT_PAY],
    )
    .await;
    let hers_answer = async |expected: StatusCode| {
        for path in [
            "/titles",
            "/settlements",
            "/transactions",
            "/change-records",
        ] {
            let (status, _, body) = api
                .call("GET", path, Some(&carla.token), Some(&company), None)
                .await;
            assert_eq!(status, expected, "{path}: {body}");
        }
    };

    hers_answer(StatusCode::FORBIDDEN).await;
    for path in ["/titles", "/settlements"] {
        let (status, _, body) = api.call("GET", path, Some(&key), None, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {body}");
    }
    let (_, _, hers) = api
        .call("GET", "/company", Some(&carla.token), Some(&company), None)
        .await;
    let membership = &hers["data"]["membership"];
    assert_eq!(membership["permissions"].as_array().unwrap().len(), 8);
    assert_eq!(
        membership["effective_permissions"],
        json!([
            "integration_key:create",
            "integration_key:update",
            "member:create",
            "member:update",
            WITHOUT_PAY,
        ])
    );

    let with_pay = [
        &BESIDE_THE_BILLS[..],
        &[WITHOUT_PAY, "employee_payment:read"],
    ]
    .concat();
    let body = json!({ "permissions": with_pay });
    let (status, saved) = write(&api, &olavo, &company, "PATCH", &herself, body).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    hers_answer(StatusCode::OK).await;
}

#[sqlx::test]
async fn a_key_that_sees_the_bills_without_the_pay_gives_it_to_nobody(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let key = integration_key(&api, &token, &company, &["member:create", WITHOUT_PAY]).await;

    for (code, expected) in [
        (WITH_PAY, StatusCode::FORBIDDEN),
        (WITHOUT_PAY, StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let (status, _, answer) = api
            .call(
                "POST",
                "/members",
                Some(&key),
                None,
                Some(json!({
                    "contact": "nobody@example.com", "role": "restricted", "permissions": [code]
                })),
            )
            .await;
        assert_eq!(status, expected, "{code}: {answer}");
    }
}
