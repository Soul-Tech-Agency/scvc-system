//! Which finance documents each caller is answered with, through the whole app: the assistant, a
//! person without the Folha permission and a person with it (ADR 0016 Decision 9, #111 AC-8c).
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use super::qa_78_s1a::{Person, account, add_member, link, offer, person};
use super::*;

const BOUNDARY: &str = "document-answers";
const WORD: &str = "acerto";

struct Scene {
    api: Running,
    pool: PgPool,
    owner: Person,
    without: Person,
    with: Person,
    company: String,
    other: String,
    access: String,
    ours: String,
    theirs: String,
}

impl Scene {
    async fn start(pool: PgPool) -> Self {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool.clone(), "full").await;
        let owner = Person {
            id: Uuid::now_v7(),
            token: session,
        };
        let other =
            super::qa_78_s1a::company(&api, &owner, "Fazenda Sul", "11.222.333/0002-62").await;
        let (status, body) = link(&api, &owner, &company, &other).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let linked = body["data"]["id"].as_str().unwrap().to_owned();
        let ours = account(&api, &owner, &company, "Conta A").await;
        let theirs = account(&api, &owner, &other, "Conta B").await;
        for (company, account) in [(&company, &ours), (&other, &theirs)] {
            let (status, body) = offer(&api, &owner, company, &linked, account).await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
        }
        let seen = ["title:read", "settlement:read", "settlement:create"];
        let mut people = Vec::new();
        for (name, email, phone, document, permissions) in [
            (
                "Bia",
                "bia@example.com",
                "(14) 97777-0001",
                "529.982.247-25",
                seen.to_vec(),
            ),
            (
                "Caio",
                "caio@example.com",
                "(14) 97777-0002",
                "168.995.350-09",
                [&seen[..], &["payroll:read"]].concat(),
            ),
        ] {
            let someone = person(&api, name, email, phone, document).await;
            let (status, body) =
                add_member(&api, &owner, &company, email, "restricted", &permissions).await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            people.push(someone);
        }
        let with = people.pop().unwrap();
        let without = people.pop().unwrap();
        Self {
            api,
            pool,
            owner,
            without,
            with,
            company,
            other,
            access,
            ours,
            theirs,
        }
    }

    async fn post(&self, company: &str, path: &str, body: Value) -> Value {
        let (status, _, answer) = self
            .api
            .call(
                "POST",
                path,
                Some(&self.owner.token),
                Some(company),
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{path}: {answer}");
        answer["data"].clone()
    }

    async fn title(&self, company: &str, payroll: bool, partner: Option<&str>) -> String {
        let name = format!("Categoria {}", Uuid::now_v7());
        let category = self
            .post(
                company,
                "/categories",
                json!({ "name": name, "kind": "expense" }),
            )
            .await;
        let category = category["id"].as_str().unwrap();
        if payroll {
            let (status, _, body) = self
                .api
                .call(
                    "PATCH",
                    &format!("/categories/{category}"),
                    Some(&self.owner.token),
                    Some(company),
                    Some(json!({ "is_payroll": true })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
        let title = self
            .post(
                company,
                "/titles",
                json!({ "kind": "payable", "description": "Conta", "category_id": category,
                    "partner_id": partner,
                    "installments": [{ "due_on": "2026-11-20", "amount": 100_000 }] }),
            )
            .await;
        title["id"].as_str().unwrap().to_owned()
    }

    /// Pays a title of one company with the other's account: the payment and the title it made in
    /// `company`.
    async fn paid(&self, ours: bool, payroll: bool) -> (String, String) {
        let (expense, account, column) = if ours {
            (&self.company, &self.theirs, "payable_title_id")
        } else {
            (&self.other, &self.ours, "receivable_title_id")
        };
        let title = self.title(expense, payroll, None).await;
        let payment = self
            .post(
                expense,
                "/intercompany-payments",
                json!({ "title_id": title, "installment_number": 1, "account_id": account,
                    "amount": 100_000, "interest": 0, "discount": 0, "settled_on": "2026-11-11" }),
            )
            .await;
        let payment = payment["id"].as_str().unwrap().to_owned();
        let made = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT {column}::text FROM finance.intercompany_payments WHERE id = '{payment}'"
        )))
        .fetch_one(&self.pool)
        .await
        .unwrap();
        (payment, made)
    }

    async fn settle(&self, title: &str) -> String {
        let settlement = self
            .post(
                &self.company,
                "/settlements",
                json!({ "title_id": title, "installment_number": 1, "account_id": self.ours,
                    "amount": 100_000, "settled_on": "2026-11-12" }),
            )
            .await;
        settlement["id"].as_str().unwrap().to_owned()
    }

    async fn attach(&self, who: &Person, links: Value, text: &str) -> (StatusCode, Value) {
        let links = links.to_string();
        let fields = [("type", "outro"), ("links", &links), ("description", text)];
        self.send(who, "/documents", &fields).await
    }

    async fn send(&self, who: &Person, path: &str, fields: &[(&str, &str)]) -> (StatusCode, Value) {
        let mut form = String::new();
        for (name, value) in fields {
            form += &format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            );
        }
        form += &format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"papel.pdf\"\r\nContent-Type: application/pdf\r\n\r\n%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\ntrailer<</Root 1 0 R>>\n%{}\n%%EOF\n\r\n--{BOUNDARY}--\r\n",
            Uuid::now_v7()
        );
        let response = self
            .api
            .router
            .clone()
            .oneshot(
                Request::post(path)
                    .header("origin", "https://app.example.com")
                    .header("cookie", format!("session={}", who.token))
                    .header("x-company-id", &self.company)
                    .header("idempotency-key", Uuid::now_v7().to_string())
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={BOUNDARY}"),
                    )
                    .body(Body::from(form))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    async fn document(&self, links: Value, text: &str) -> String {
        let (status, body) = self.attach(&self.owner, links, text).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"]["id"].as_str().unwrap().to_owned()
    }

    async fn purge(&self, company: &str) {
        let company_id: Uuid = company.parse().unwrap();
        let mut connection = self.pool.acquire().await.unwrap();
        shared_kernel::outbox::enqueue_events(
            &mut connection,
            &[shared_kernel::events::EventEnvelope::new(
                &shared_kernel::Caller::system(None),
                &shared_kernel::events::CompanyPurged { company_id },
            )],
        )
        .await
        .unwrap();
        drop(connection);
        self.api.dispatcher.deliver_pending().await;
    }

    async fn assistant(&self, path: &str) -> (StatusCode, Value) {
        mcp_get(&self.api.router, path, &self.access, Some(MCP_SECRET)).await
    }

    async fn screen(&self, who: &Person, path: &str) -> (StatusCode, Value) {
        let (status, _, body) = self
            .api
            .call("GET", path, Some(&who.token), Some(&self.company), None)
            .await;
        (status, body)
    }
}

fn to_title(id: &str) -> Value {
    json!({ "target": "title", "id": id })
}

fn to_settlement(id: &str) -> Value {
    json!({ "target": "settlement", "id": id })
}

fn listed((status, body): (StatusCode, Value)) -> (BTreeSet<String>, u64) {
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|document| document["id"].as_str().unwrap().to_owned())
        .collect();
    (ids, body["meta"]["total"].as_u64().unwrap())
}

fn set(ids: &[&String]) -> BTreeSet<String> {
    ids.iter().map(|id| (*id).clone()).collect()
}

#[sqlx::test]
async fn documents_of_payroll_records_are_answered_only_with_the_folha_permission(pool: PgPool) {
    let scene = Scene::start(pool).await;
    let (_, payable) = scene.paid(true, true).await;
    let (_, receivable) = scene.paid(false, true).await;
    let (reversed_payment, reversed) = scene.paid(true, true).await;
    let (_, plain_payable) = scene.paid(true, false).await;
    let ordinary = scene.title(&scene.company, false, None).await;
    let settlement = scene.settle(&receivable).await;

    let own = scene
        .document(json!([to_title(&payable)]), "Acerto um")
        .await;
    let mixed = scene
        .document(
            json!([to_title(&ordinary), to_settlement(&settlement)]),
            "Acerto dois",
        )
        .await;
    let removed = scene
        .document(
            json!([to_title(&ordinary), to_title(&reversed)]),
            "Acerto tres",
        )
        .await;
    let plain = scene
        .document(
            json!([to_title(&ordinary), to_title(&plain_payable)]),
            "Pecas",
        )
        .await;
    let (status, _, body) = scene
        .api
        .call(
            "DELETE",
            &format!("/intercompany-payments/{reversed_payment}"),
            Some(&scene.owner.token),
            Some(&scene.company),
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await;
    assert!(status.is_success(), "{body}");

    let every = set(&[&own, &mixed, &removed, &plain]);
    let q = format!("/documents?q={WORD}");
    let restricted_title = format!("/titles/{payable}");
    let ordinary_title = format!("/titles/{ordinary}");
    let payments = "/intercompany-payments";

    for who in [&scene.owner, &scene.with] {
        assert_eq!(
            listed(scene.screen(who, "/documents").await),
            (every.clone(), 4)
        );
        assert_eq!(listed(scene.screen(who, &q).await).1, 3);
        let (_, body) = scene.screen(who, &ordinary_title).await;
        assert_eq!(body["data"]["documents_count"], 3, "{body}");
        assert_eq!(body["data"]["documents_restricted"], false);
    }

    for assistant in [true, false] {
        let get = async |path: &str| {
            if assistant {
                scene.assistant(path).await
            } else {
                scene.screen(&scene.without, path).await
            }
        };
        assert_eq!(
            listed(get("/documents").await),
            (set(&[&plain]), 1),
            "assistant: {assistant}"
        );
        assert_eq!(listed(get(&q).await), (BTreeSet::new(), 0));
        let unknown = get(&format!("/documents/{}", Uuid::now_v7())).await;
        assert_eq!(unknown.0, StatusCode::NOT_FOUND);
        for id in [&own, &mixed, &removed] {
            let hidden = get(&format!("/documents/{id}")).await;
            assert_eq!(hidden.0, unknown.0);
            assert_eq!(hidden.1["error"]["code"], unknown.1["error"]["code"]);
            assert_eq!(hidden.1["error"]["message"], unknown.1["error"]["message"]);
        }
        let (status, body) = get(&format!("/documents/{plain}")).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        for title in [&restricted_title, &ordinary_title] {
            let (status, body) = get(title).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(body["data"]["documents_count"], Value::Null, "{body}");
            assert_eq!(body["data"]["documents_restricted"], true);
        }
        let (status, body) = get(&format!("{ordinary_title}/documents")).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["own"].as_array().unwrap().len(), 1, "{body}");
        assert_eq!(body["data"]["own"][0]["id"], plain);
    }

    let (status, body) = scene.screen(&scene.without, payments).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"].as_array().unwrap().len() >= 3, "{body}");
    let (status, body) = scene
        .attach(&scene.without, json!([to_title(&payable)]), "Outro")
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, body) = scene
        .attach(&scene.with, json!([to_title(&payable)]), "Outro")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test]
async fn a_title_reader_s_assistant_is_not_told_of_a_document_by_its_other_link(pool: PgPool) {
    let scene = Scene::start(pool).await;
    let (_, receivable) = scene.paid(false, true).await;
    let ordinary = scene.title(&scene.company, false, None).await;
    let settlement = scene.settle(&receivable).await;
    let mixed = scene
        .document(
            json!([to_title(&ordinary), to_settlement(&settlement)]),
            "Acerto",
        )
        .await;
    let plain = scene.document(json!([to_title(&ordinary)]), "Pecas").await;
    sqlx::query(
        "WITH member AS (
           UPDATE party.members SET role = 'restricted'
           WHERE company_id = $1 AND role = 'owner' RETURNING id
         )
         INSERT INTO party.member_permissions (member_id, permission)
         SELECT id, 'title:read' FROM member",
    )
    .bind(scene.company.parse::<Uuid>().unwrap())
    .execute(&scene.pool)
    .await
    .unwrap();

    assert_eq!(
        listed(scene.assistant("/documents").await),
        (set(&[&plain]), 1)
    );
    let found = scene.assistant(&format!("/documents?q={WORD}")).await;
    assert_eq!(listed(found).1, 0);
    let (status, _) = scene.assistant(&format!("/documents/{mixed}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn the_documents_of_an_employee_s_title_are_left_out_only_for_the_assistant(pool: PgPool) {
    let scene = Scene::start(pool).await;
    let employee = scene
        .post(
            &scene.company,
            "/partners",
            json!({ "name": "José da Silva", "document": "111.444.777-35",
                "phone": "(14) 96666-6666", "types": ["employee"] }),
        )
        .await;
    let title = scene
        .title(
            &scene.company,
            false,
            Some(employee["id"].as_str().unwrap()),
        )
        .await;
    let ordinary = scene.title(&scene.company, false, None).await;
    let theirs = scene
        .document(json!([to_title(&title), to_title(&ordinary)]), "Acerto")
        .await;
    let plain = scene.document(json!([to_title(&ordinary)]), "Pecas").await;

    assert_eq!(
        listed(scene.screen(&scene.without, "/documents").await),
        (set(&[&theirs, &plain]), 2)
    );
    assert_eq!(
        listed(scene.assistant("/documents").await),
        (set(&[&plain]), 1)
    );
    let (status, _) = scene.assistant(&format!("/documents/{theirs}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    scene.api.dispatcher.deliver_pending().await;
    let changes = "/change-records?action=finance.document.create";
    assert_eq!(listed(scene.screen(&scene.owner, changes).await).1, 2);
    assert_eq!(listed(scene.assistant(changes).await).1, 0);
    let requests = "/request-records?route=/documents";
    assert!(listed(scene.screen(&scene.owner, requests).await).1 >= 2);
    assert_eq!(listed(scene.assistant(requests).await).1, 0);
}

#[sqlx::test]
async fn the_records_of_a_payment_stay_restricted_after_the_other_company_is_purged(pool: PgPool) {
    let scene = Scene::start(pool).await;
    let (_, payroll) = scene.paid(false, true).await;
    let (_, ordinary) = scene.paid(false, false).await;
    let mut made = Vec::new();
    for title in [&payroll, &ordinary] {
        made.push(scene.document(json!([to_title(title)]), "Acerto").await);
    }
    let company: Uuid = scene.company.parse().unwrap();
    let ids = async || -> BTreeSet<Uuid> {
        finance::find_payroll_record_ids(&scene.pool, company)
            .await
            .unwrap()
            .into_iter()
            .collect()
    };
    let before = ids().await;
    assert_eq!(before.len(), 3);
    assert_eq!(
        listed(scene.screen(&scene.without, "/documents").await),
        (set(&[&made[1]]), 1)
    );

    scene.purge(&scene.other).await;

    let sides: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.intercompany_payments
         WHERE expense_company_id IS NULL AND settlement_id IS NULL AND account_company_id = $1",
    )
    .bind(company)
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert_eq!(sides, 2);
    let after = ids().await;
    assert!(after.is_superset(&before));
    assert_eq!(after.len(), 6);
    let nothing = (BTreeSet::new(), 0);
    assert_eq!(
        listed(scene.screen(&scene.without, "/documents").await),
        nothing
    );
    assert_eq!(listed(scene.assistant("/documents").await), nothing);
    assert_eq!(
        listed(scene.screen(&scene.with, "/documents").await),
        (set(&[&made[0], &made[1]]), 2)
    );
}

#[sqlx::test]
async fn every_route_of_a_restricted_document_answers_as_for_an_unknown_one(pool: PgPool) {
    let scene = Scene::start(pool).await;
    let (_, receivable) = scene.paid(false, true).await;
    let settlement = scene.settle(&receivable).await;
    let ordinary = scene.title(&scene.company, false, None).await;
    let hidden = scene
        .document(
            json!([to_title(&ordinary), to_settlement(&settlement)]),
            "Acerto",
        )
        .await;
    let (_, body) = scene
        .screen(&scene.owner, &format!("/documents/{hidden}"))
        .await;
    let link = body["data"]["links"][0]["id"].as_str().unwrap();
    let sha256: String =
        sqlx::query_scalar("SELECT sha256 FROM finance.document_versions WHERE document_id = $1")
            .bind(hidden.parse::<Uuid>().unwrap())
            .fetch_one(&scene.pool)
            .await
            .unwrap();
    let unknown = Uuid::now_v7().to_string();

    for id in [&hidden, &unknown] {
        for (path, assistant) in [
            ("", StatusCode::NOT_FOUND),
            ("/file", StatusCode::FORBIDDEN),
            ("/preview", StatusCode::FORBIDDEN),
        ] {
            let path = format!("/documents/{id}{path}");
            let (status, body) = scene.screen(&scene.without, &path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
            let (status, body) = scene.assistant(&path).await;
            assert_eq!(status, assistant, "{path}: {body}");
        }
        for (method, path, body) in [
            ("PATCH", "".to_owned(), Some(json!({ "description": "x" }))),
            (
                "POST",
                "/links".to_owned(),
                Some(json!({ "links": [to_title(&ordinary)] })),
            ),
            ("DELETE", format!("/links/{link}"), None),
        ] {
            let path = format!("/documents/{id}{path}");
            let (status, _, body) = scene
                .api
                .call(
                    method,
                    &path,
                    Some(&scene.without.token),
                    Some(&scene.company),
                    body,
                )
                .await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {body}");
        }
        let path = format!("/documents/{id}/replace");
        let (status, body) = scene.send(&scene.without, &path, &[]).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }

    let same = format!("/documents/duplicates?sha256={sha256}");
    let group = format!("/settlements/{settlement}/documents");
    let (status, _) = scene.assistant(&same).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (status, body) in [
        scene.screen(&scene.without, &same).await,
        scene.screen(&scene.without, &group).await,
        scene.assistant(&group).await,
    ] {
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(!body.to_string().contains(&hidden), "{body}");
    }
    let (_, body) = scene.screen(&scene.owner, &same).await;
    assert!(body.to_string().contains(&hidden), "{body}");
    let (_, body) = scene.screen(&scene.owner, &group).await;
    assert!(body.to_string().contains(&hidden), "{body}");
}
