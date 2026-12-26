use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::value_objects::{CompanyKind, Document};
use shared_kernel::{Actor, AssistantReach};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::usecases::fixtures::{
    CATALOG, LOGO_FILE, OTHER_LOGO_FILE, anonymous, bruno, company_owned_by, no_files,
};
use crate::enterprise::entities::company::Company;
use crate::infra::database::testing::migrate;

const LOGO: &str = "/company/logo";
const FORM: &str = "multipart/form-data; boundary=limit";
const MEGABYTE: usize = 1024 * 1024;

struct Api {
    pool: PgPool,
    storage: Arc<InMemoryFileStorage>,
    owner_id: Uuid,
    company: Uuid,
    other: Uuid,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    bytes: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or(Value::Null)
    }
}

async fn api(pool: PgPool) -> Api {
    migrate(&pool).await;
    let owner = bruno();
    let action = ActionPerformed::new(&anonymous(), "test", "user", owner.id());
    PgUserRepository::new(pool.clone())
        .register(&owner, &action, &[])
        .await
        .unwrap();
    let company = company_owned_by(owner.id());
    let other = Company::new(
        "Fazenda",
        Document::new("11444777000161").unwrap(),
        CompanyKind::Farm,
        owner.id(),
    )
    .unwrap();
    for company in [&company, &other] {
        PgCompanyRepository::new(pool.clone())
            .register(company, &action)
            .await
            .unwrap();
    }
    Api {
        pool,
        storage: no_files(),
        owner_id: owner.id(),
        company: company.id(),
        other: other.id(),
    }
}

impl Api {
    fn owner(&self) -> Actor {
        self.owner_in(self.company)
    }

    fn owner_in(&self, company: Uuid) -> Actor {
        Actor::user(None, self.owner_id, company, true, BTreeSet::new())
    }

    fn member(&self, permission: &str) -> Actor {
        let granted = [permission.to_string()].into();
        Actor::user(None, Uuid::now_v7(), self.company, false, granted)
    }

    fn assistant(&self) -> Actor {
        Actor::assistant(
            None,
            self.owner_id,
            self.company,
            true,
            BTreeSet::new(),
            AssistantReach::Member,
            Uuid::now_v7(),
        )
    }

    fn key(&self) -> Actor {
        let granted = ["company:update".to_string()].into();
        Actor::integration(None, Uuid::now_v7(), self.company, granted)
    }

    async fn call(&self, actor: Actor, mut request: Request<Body>) -> Reply {
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let response = router(self.pool.clone(), CATALOG.into(), self.storage.clone())
            .oneshot(request)
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        Reply {
            status: parts.status,
            headers: parts.headers,
            bytes: to_bytes(body, usize::MAX).await.unwrap().to_vec(),
        }
    }

    async fn simple(&self, actor: Actor, method: Method, uri: &str) -> Reply {
        let request = Request::builder().method(method).uri(uri);
        self.call(actor, request.body(Body::empty()).unwrap()).await
    }

    async fn put(&self, actor: Actor, body: Body) -> Reply {
        let request = Request::put(LOGO).header("content-type", FORM);
        self.call(actor, request.body(body).unwrap()).await
    }

    async fn send(&self, actor: Actor, content: &[u8]) -> Reply {
        self.put(actor, closed(&[file(content)]).into()).await
    }

    async fn audited(&self) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE payload->'payload'->>'action' LIKE 'party.company.%_logo'
             ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

fn part(disposition: &str, content: &[u8]) -> Vec<u8> {
    let header = format!("--limit\r\nContent-Disposition: form-data; {disposition}\r\n\r\n");
    [header.as_bytes(), content, b"\r\n"].concat()
}

fn file(content: &[u8]) -> Vec<u8> {
    part("name=\"file\"; filename=\"RG de Fulano.png\"", content)
}

fn closed(parts: &[Vec<u8>]) -> Vec<u8> {
    [&parts.concat(), b"--limit--\r\n".as_slice()].concat()
}

/// The JPEG with a comment and an XMP block, and bytes after its end.
fn with_hidden_data() -> Vec<u8> {
    let block = |marker: u8, content: &[u8]| {
        let length = u16::try_from(content.len() + 2).unwrap().to_be_bytes();
        [&[0xFF, marker], length.as_slice(), content].concat()
    };
    [
        &LOGO_FILE[..2],
        &block(0xE1, b"http://ns.adobe.com/xap/1.0/\0segredo"),
        &block(0xFE, b"segredo"),
        &LOGO_FILE[2..],
        b"segredo",
    ]
    .concat()
}

fn holds_the_secret(bytes: &[u8]) -> bool {
    bytes.windows(7).any(|window| window == b"segredo")
}

#[sqlx::test(migrations = false)]
async fn the_logo_is_sent_read_replaced_and_removed(pool: PgPool) {
    let api = api(pool).await;
    assert_eq!(
        api.simple(api.owner(), Method::GET, LOGO).await.status,
        StatusCode::NOT_FOUND
    );

    let sent = api.send(api.member("company:update"), LOGO_FILE).await;
    assert_eq!(sent.status, StatusCode::OK, "{}", sent.json());
    let sent = sent.json()["data"].clone();
    assert_eq!(sent["media_type"], "image/jpeg");
    let mut fields: Vec<&String> = sent.as_object().unwrap().keys().collect();
    fields.sort();
    assert_eq!(
        fields,
        ["height_px", "media_type", "updated_at", "width_px"]
    );
    let first = api
        .simple(api.member("partner:read"), Method::GET, LOGO)
        .await;
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(first.headers["content-type"], "image/jpeg");
    assert_eq!(
        first.headers["content-disposition"],
        "inline; filename=\"logotipo.jpg\""
    );
    assert_eq!(first.headers["x-content-type-options"], "nosniff");
    assert_eq!(first.headers["cache-control"], "private, no-cache");
    let old = api.storage.keys();
    assert_eq!(old.len(), 2);
    assert_eq!(api.storage.object(&old[0]).unwrap(), first.bytes);

    let replaced = api.send(api.owner(), OTHER_LOGO_FILE).await;
    assert_eq!(replaced.status, StatusCode::OK);
    assert_eq!(replaced.json()["data"]["media_type"], "image/png");
    assert_eq!(replaced.json()["data"]["width_px"], 8);
    let second = api.simple(api.owner(), Method::GET, LOGO).await;
    assert_eq!(second.headers["content-type"], "image/png");
    assert_ne!(second.headers["etag"], first.headers["etag"]);
    assert_eq!(api.storage.keys().len(), 2);
    assert_eq!(api.storage.deleted(), old);

    let removed = api.simple(api.owner(), Method::DELETE, LOGO).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert!(api.storage.keys().is_empty());
    for method in [Method::GET, Method::DELETE] {
        let reply = api.simple(api.owner(), method, LOGO).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json()["error"]["code"], "not_found");
    }
    let audited = api.audited().await;
    let names: Vec<&Value> = audited.iter().map(|action| &action["action"]).collect();
    assert_eq!(
        names,
        [
            "party.company.update_logo",
            "party.company.update_logo",
            "party.company.remove_logo"
        ]
    );
    assert_eq!(audited[0]["before"], Value::Null);
    assert_eq!(audited[1]["before"], audited[0]["after"]);
    assert_eq!(audited[2]["before"], audited[1]["after"]);
    let tag = second.headers["etag"].to_str().unwrap();
    assert_eq!(
        audited[1]["after"],
        json!({
            "sha256": tag.trim_matches('"'),
            "media_type": "image/png",
            "width_px": 8,
            "height_px": 4,
        })
    );
    assert!(audited.iter().all(|action| {
        action["entity"] == "company"
            && action["entity_id"] == json!(api.company)
            && !action.to_string().contains("Fulano")
    }));
}

#[sqlx::test(migrations = false)]
async fn the_same_logo_again_after_a_lost_answer_changes_nothing(pool: PgPool) {
    let api = api(pool).await;

    let first = api.send(api.owner(), LOGO_FILE).await;
    let keys = api.storage.keys();
    let again = api.send(api.owner(), LOGO_FILE).await;

    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.json(), first.json());
    assert_eq!(api.storage.keys(), keys);
    assert_eq!(api.audited().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn two_logos_sent_at_once_leave_one_with_its_two_files(pool: PgPool) {
    let api = api(pool).await;

    let (one, two) = tokio::join!(
        api.send(api.owner(), LOGO_FILE),
        api.send(api.member("company:update"), OTHER_LOGO_FILE)
    );

    assert_eq!((one.status, two.status), (StatusCode::OK, StatusCode::OK));
    let kept = api.simple(api.owner(), Method::GET, LOGO).await;
    let keys = api.storage.keys();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[1], format!("{}.preview", keys[0]));
    assert_eq!(api.storage.object(&keys[0]).unwrap(), kept.bytes);
    assert_eq!(api.audited().await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn whoever_may_not_change_the_logo_is_refused_before_the_body_is_read(pool: PgPool) {
    let api = api(pool).await;
    api.send(api.owner(), LOGO_FILE).await;
    let keys = api.storage.keys();

    for actor in [api.member("member:update"), api.assistant(), api.key()] {
        let unread = Body::from_stream(futures_util::stream::poll_fn(
            |_| -> std::task::Poll<Option<Result<bytes::Bytes, std::io::Error>>> {
                panic!("the body was read")
            },
        ));
        let sent = api.put(actor.clone(), unread).await;
        let removed = api.simple(actor, Method::DELETE, LOGO).await;

        for reply in [sent, removed] {
            assert_eq!(reply.status, StatusCode::FORBIDDEN);
            assert_eq!(reply.json()["error"]["code"], "forbidden");
        }
    }
    for actor in [api.assistant(), api.key()] {
        assert_eq!(
            api.simple(actor, Method::GET, LOGO).await.status,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(api.storage.keys(), keys);
}

#[sqlx::test(migrations = false)]
async fn a_company_never_reads_changes_or_removes_the_logo_of_another(pool: PgPool) {
    let api = api(pool).await;
    api.send(api.owner(), LOGO_FILE).await;
    let keys = api.storage.keys();
    let other = || api.owner_in(api.other);

    for method in [Method::GET, Method::DELETE] {
        assert_eq!(
            api.simple(other(), method, LOGO).await.status,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(api.storage.keys(), keys);
    assert_eq!(
        api.send(other(), OTHER_LOGO_FILE).await.status,
        StatusCode::OK
    );
    assert_eq!(api.storage.keys().len(), 4);
    let own = api.simple(api.owner(), Method::GET, LOGO).await;
    assert_eq!(own.headers["content-type"], "image/jpeg");
    assert!(keys[0].starts_with(&format!("party/{}/", api.company)));
}

#[sqlx::test(migrations = false)]
async fn only_the_reads_of_the_company_carry_the_logo(pool: PgPool) {
    let api = api(pool).await;
    let company = async || {
        let reply = api.simple(api.owner(), Method::GET, "/company").await;
        reply.json()["data"].clone()
    };
    let without = company().await;
    assert!(without.as_object().unwrap().contains_key("logo"));
    assert!(without["logo"].is_null());

    let sent = api.send(api.owner(), OTHER_LOGO_FILE).await.json();

    assert_eq!(company().await["logo"], sent["data"]);
    let list = api.simple(api.owner(), Method::GET, "/companies").await;
    for item in list.json()["data"].as_array().unwrap() {
        let expected = if item["id"] == json!(api.company) {
            sent["data"].clone()
        } else {
            Value::Null
        };
        assert_eq!(item["logo"], expected);
        assert!(item.as_object().unwrap().contains_key("logo"));
    }
    let renamed = Request::patch("/company")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "name": "Nova" }).to_string()))
        .unwrap();
    let renamed = api.call(api.owner(), renamed).await;
    assert_eq!(renamed.status, StatusCode::OK);
    let renamed = renamed.json();
    assert!(!renamed["data"].as_object().unwrap().contains_key("logo"));
}

#[sqlx::test(migrations = false)]
async fn a_logo_the_browser_already_holds_answers_304(pool: PgPool) {
    let api = api(pool).await;
    api.send(api.owner(), LOGO_FILE).await;
    let tag = api.simple(api.owner(), Method::GET, LOGO).await.headers["etag"].clone();
    let ask = |tag: &str| {
        Request::get(LOGO)
            .header("if-none-match", tag)
            .body(Body::empty())
            .unwrap()
    };

    let held = api.call(api.owner(), ask(tag.to_str().unwrap())).await;
    let other = api.call(api.owner(), ask("\"other\"")).await;

    assert_eq!(held.status, StatusCode::NOT_MODIFIED);
    assert_eq!(held.headers["etag"], tag);
    assert!(held.bytes.is_empty());
    assert_eq!(other.status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn a_bad_form_or_file_keeps_the_present_logo(pool: PgPool) {
    let api = api(pool).await;
    api.send(api.owner(), LOGO_FILE).await;
    let keys = api.storage.keys();
    let large = |bytes: usize| {
        let mut photo = LOGO_FILE.to_vec();
        photo.resize(bytes, 0);
        photo
    };

    for body in [
        closed(&[]),
        closed(&[file(LOGO_FILE), file(LOGO_FILE)]),
        closed(&[part("name=\"company_id\"", b"1"), file(LOGO_FILE)]),
        file(LOGO_FILE),
        b"not a form".to_vec(),
    ] {
        let reply = api.put(api.owner(), body.into()).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{}", reply.json());
        assert_eq!(reply.json()["error"]["code"], "bad_request");
    }
    for (content, message) in [
        (b"<svg/>".to_vec(), "Envie a imagem em PNG ou JPG."),
        (Vec::new(), "Envie a imagem em PNG ou JPG."),
        (
            LOGO_FILE[..40].to_vec(),
            "Não foi possível ler esta imagem.",
        ),
        (large(MEGABYTE + 1), "O logotipo deve ter no máximo 1 MB."),
        (large(3 * MEGABYTE), "O logotipo deve ter no máximo 1 MB."),
    ] {
        let reply = api.send(api.owner(), &content).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.json()["error"]["field"], "file");
        assert_eq!(reply.json()["error"]["message"], message);
    }
    assert_eq!(api.storage.keys(), keys);
    assert_eq!(api.audited().await.len(), 1);
    assert_eq!(
        api.send(api.owner(), &large(MEGABYTE)).await.status,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = false)]
async fn nothing_hidden_in_the_file_sent_is_kept(pool: PgPool) {
    let api = api(pool).await;

    for content in [with_hidden_data(), OTHER_LOGO_FILE.to_vec()] {
        assert!(holds_the_secret(&content));
        assert_eq!(api.send(api.owner(), &content).await.status, StatusCode::OK);
        let keys = api.storage.keys();
        assert_eq!(keys.len(), 2);
        for key in keys {
            let kept = api.storage.object(&key).unwrap();
            assert!(!holds_the_secret(&kept), "{key}");
        }
    }
}
