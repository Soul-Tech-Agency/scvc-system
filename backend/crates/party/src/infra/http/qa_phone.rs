//! QA [Backend] black-box tests: partner phone optional (AC-24..AC-27).
use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{CompanyKind, Document};
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::employee_history::no_employees;
use crate::application::ports::fakes::fiscal_note_directory::no_notes;
use crate::application::usecases::fixtures::{
    CATALOG, ana, anonymous, bruno, company_owned_by, no_account_changes, nothing_open,
};
use crate::enterprise::entities::company::Company;
use crate::infra::database::export::export_company;
use crate::infra::database::testing::migrate;

async fn send(
    pool: &PgPool,
    company: Uuid,
    user: Uuid,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let ext = request.extensions_mut();
    ext.insert(Caller::new(None, CallerKind::User(user)));
    ext.insert(Actor::user(None, user, company, true, BTreeSet::new()));
    let response = router(
        pool.clone(),
        CATALOG.into(),
        nothing_open(),
        no_account_changes(),
        no_employees(),
        no_notes(),
    )
    .oneshot(request)
    .await
    .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

struct Env {
    pool: PgPool,
    user: Uuid,
    company: Uuid,
    user2: Uuid,
    company2: Uuid,
}

impl Env {
    async fn call(&self, m: Method, uri: &str, b: Option<Value>) -> (StatusCode, Value) {
        send(&self.pool, self.company, self.user, m, uri, b).await
    }
    async fn call2(&self, m: Method, uri: &str, b: Option<Value>) -> (StatusCode, Value) {
        send(&self.pool, self.company2, self.user2, m, uri, b).await
    }
    async fn post(&self, b: Value) -> (StatusCode, Value) {
        self.call(Method::POST, "/partners", Some(b)).await
    }
    async fn patch(&self, id: &str, b: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, &format!("/partners/{id}"), Some(b))
            .await
    }
    async fn get(&self, id: &str) -> Value {
        self.call(Method::GET, &format!("/partners/{id}"), None)
            .await
            .1
    }
}

async fn env(pool: PgPool) -> Env {
    migrate(&pool).await;
    let (a, b) = (bruno(), ana());
    let users = PgUserRepository::new(pool.clone());
    for u in [&a, &b] {
        let action = ActionPerformed::new(&anonymous(), "test", "user", u.id());
        users.register(u, &action, &[]).await.unwrap();
    }
    let c1 = company_owned_by(a.id());
    let c2 = Company::new(
        "Outra",
        Document::new("11444777000161").unwrap(),
        CompanyKind::GrainMerchant,
        b.id(),
    )
    .unwrap();
    for c in [&c1, &c2] {
        let action = ActionPerformed::new(&anonymous(), "test", "company", c.id());
        PgCompanyRepository::new(pool.clone())
            .register(c, &action)
            .await
            .unwrap();
    }
    Env {
        pool,
        user: a.id(),
        company: c1.id(),
        user2: b.id(),
        company2: c2.id(),
    }
}

fn id(v: &Value) -> String {
    v["data"]["id"].as_str().unwrap().to_string()
}

#[sqlx::test(migrations = false)]
async fn register_without_phone_variants(pool: PgPool) {
    let e = env(pool).await;
    // no phone key at all
    let (s, a) = e
        .post(json!({"name":"A","document":"529.982.247-25","types":["producer"]}))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{a}");
    assert!(a["data"]["phone"].is_null(), "{a}");
    assert_eq!(a["data"]["phones"], json!([]));
    // phones: []
    let (s, b) = e
        .post(json!({"name":"B","document":"111.444.777-35","types":["producer"],"phones":[]}))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert!(b["data"]["phone"].is_null());
    assert_eq!(b["data"]["phones"], json!([]));
    // blank phone
    let (s, c) = e
        .post(json!({"name":"C","document":"11222333000181","types":["producer"],"phone":"   "}))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{c}");
    assert!(c["data"]["phone"].is_null());
    assert_eq!(c["data"]["phones"], json!([]));
    // phone: null
    let (s, d) = e
        .post(json!({"name":"D","document":"390.533.447-05","types":["producer"],"phone":null}))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{d}");
    assert!(d["data"]["phone"].is_null());
    // phone "" and phones [] together
    let (s, f) = e.post(json!({"name":"F","document":"123.456.789-09","types":["producer"],"phone":"","phones":[]})).await;
    assert_eq!(s, StatusCode::CREATED, "{f}");
    // GET back
    let g = e.get(&id(&a)).await;
    assert!(g["data"]["phone"].is_null());
    assert_eq!(g["data"]["phones"], json!([]));
    // document still mandatory
    let (s, x) = e.post(json!({"name":"X","types":["producer"]})).await;
    assert!(s.is_client_error(), "{s} {x}");
    let (s, x) = e
        .post(json!({"name":"X","document":"","types":["producer"]}))
        .await;
    assert!(s.is_client_error(), "{s} {x}");
    let (s, x) = e
        .post(json!({"name":"X","document":"123","types":["producer"]}))
        .await;
    assert!(s.is_client_error(), "{s} {x}");
    // list
    let (s, l) = e.call(Method::GET, "/partners", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(l["meta"]["total"], 5, "{l}");
    for p in l["data"].as_array().unwrap() {
        assert!(p["phone"].is_null());
        assert_eq!(p["phones"], json!([]));
    }
}

#[sqlx::test(migrations = false)]
async fn rules_still_hold_when_a_phone_is_given(pool: PgPool) {
    let e = env(pool).await;
    let base = |phones: Value| json!({"name":"P","document":"529.982.247-25","types":["producer"],"phones":phones});
    let p = |n: &str, m: bool| json!({"phone":n,"is_main":m});
    // two mains
    let (s, b) = e
        .post(base(json!([
            p("(14) 98888-7777", true),
            p("(14) 97777-6666", true)
        ])))
        .await;
    assert!(s.is_client_error(), "two mains {s} {b}");
    // zero mains in a non-empty list
    let (s, b) = e.post(base(json!([p("(14) 98888-7777", false)]))).await;
    assert!(s.is_client_error(), "zero mains {s} {b}");
    // duplicates
    let (s, b) = e
        .post(base(json!([
            p("(14) 98888-7777", true),
            p("(14) 98888-7777", false)
        ])))
        .await;
    assert!(s.is_client_error(), "dupes {s} {b}");
    // 6 phones
    let six: Vec<Value> = (0..6)
        .map(|i| p(&format!("(14) 9888{i}-7777"), i == 0))
        .collect();
    let (s, b) = e.post(base(json!(six))).await;
    assert!(s.is_client_error(), "six {s} {b}");
    // 5 ok
    let five: Vec<Value> = (0..5)
        .map(|i| p(&format!("(14) 9888{i}-7777"), i == 0))
        .collect();
    let (s, b) = e.post(base(json!(five))).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert_eq!(b["data"]["phones"].as_array().unwrap().len(), 5);
    assert_eq!(b["data"]["phone"], "+5514988807777");
    // nothing leaked from failed attempts
    let (_, l) = e.call(Method::GET, "/partners", None).await;
    assert_eq!(l["meta"]["total"], 1);
}

#[sqlx::test(migrations = false)]
async fn update_remove_add_and_legacy(pool: PgPool) {
    let e = env(pool).await;
    let (_, a) = e.post(json!({"name":"A","document":"529.982.247-25","types":["producer"],
        "phones":[{"phone":"(14) 98888-7777","is_main":true},{"phone":"(14) 97777-6666","is_main":false}]})).await;
    let pid = id(&a);
    // remove all
    let (s, b) = e.patch(&pid, json!({"phones":[]})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(b["data"]["phone"].is_null(), "{b}");
    assert_eq!(b["data"]["phones"], json!([]));
    let g = e.get(&pid).await;
    assert!(g["data"]["phone"].is_null());
    assert_eq!(g["data"]["phones"], json!([]));
    // add one back
    let (s, b) = e
        .patch(
            &pid,
            json!({"phones":[{"phone":"(14) 96666-5555","is_main":true}]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["phones"].as_array().unwrap().len(), 1);
    assert_eq!(b["data"]["phone"], "+5514966665555");
    // remove again then set lone legacy phone
    e.patch(&pid, json!({"phones":[]})).await;
    let (s, b) = e.patch(&pid, json!({"phone":"(14) 95555-4444"})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["phone"], "+5514955554444");
    assert_eq!(b["data"]["phones"].as_array().unwrap().len(), 1, "{b}");
    assert_eq!(b["data"]["phones"][0]["is_main"], true);
    // legacy phone null / blank clears?
    let (s, b) = e.patch(&pid, json!({"phone":null})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["phone"], "+5514955554444", "{b}");
    let (s, b) = e.patch(&pid, json!({"phone":""})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(b["data"]["phone"].is_null(), "{b}");
    assert_eq!(b["data"]["phones"], json!([]));
    // invalid sets leave it unchanged
    e.patch(
        &pid,
        json!({"phones":[{"phone":"(14) 95555-4444","is_main":true}]}),
    )
    .await;
    let before = e.get(&pid).await;
    let (s, b) = e
        .patch(
            &pid,
            json!({"phones":[{"phone":"(14) 95555-4444","is_main":false}]}),
        )
        .await;
    assert!(s.is_client_error(), "{s} {b}");
    let (s, b) = e.patch(&pid, json!({"phones":[{"phone":"(14) 95555-4444","is_main":true},{"phone":"(14) 95555-4444","is_main":false}]})).await;
    assert!(s.is_client_error(), "{s} {b}");
    assert_eq!(e.get(&pid).await, before);
    // unrelated PATCH on a phoneless partner works
    e.patch(&pid, json!({"phones":[]})).await;
    let (s, b) = e.patch(&pid, json!({"name":"Renamed"})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(b["data"]["phone"].is_null());
    for cleared in [json!(null), json!("")] {
        let (s, b) = e.patch(&pid, json!({ "document": cleared })).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(b["data"]["document"].is_null(), "{b}");
        assert_eq!(b["data"]["incomplete"], json!(true), "{b}");
    }
}

#[sqlx::test(migrations = false)]
async fn search_list_export_audit_isolation(pool: PgPool) {
    let e = env(pool).await;
    let (_, nophone) = e
        .post(json!({"name":"Sem Fone","document":"529.982.247-25","types":["producer"]}))
        .await;
    let (_, withphone) = e.post(json!({"name":"Com Fone","document":"111.444.777-35","types":["producer"],"phone":"(14) 98888-7777"})).await;
    // search by phone: with phone matches only it
    for q in ["14988887777", "98888", "(14) 98888-7777", "+5514988887777"] {
        let (s, l) = e
            .call(
                Method::GET,
                &format!(
                    "/partners?search={}",
                    q.replace(' ', "%20")
                        .replace('+', "%2B")
                        .replace('(', "%28")
                        .replace(')', "%29")
                ),
                None,
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{q}");
        let names: Vec<_> = l["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect();
        assert!(!names.contains(&"Sem Fone".to_string()), "{q}: {names:?}");
    }
    // empty / % / _ search
    for q in ["", "%25", "_", "%25%25", "+", "0"] {
        let (s, l) = e
            .call(Method::GET, &format!("/partners?search={q}"), None)
            .await;
        assert_eq!(s, StatusCode::OK, "{q}");
        let names: Vec<_> = l["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect();
        println!("search {q:?} -> {names:?}");
        if !["", "%25", "%25%25", "_", "+"].contains(&q) {
            assert!(
                !names.contains(&"Sem Fone".to_string()),
                "search {q:?} matched the phoneless partner: {names:?}"
            );
        }
    }
    // name search still finds the phoneless
    let (_, l) = e.call(Method::GET, "/partners?search=sem", None).await;
    assert_eq!(l["meta"]["total"], 1);
    // legacy-style: partner with phones before the change keeps them
    let g = e.get(&id(&withphone)).await;
    assert_eq!(g["data"]["phone"], "+5514988887777");
    assert_eq!(g["data"]["phones"].as_array().unwrap().len(), 1);

    // CSV export
    let files = export_company(&e.pool, e.company).await.unwrap();
    let entry = files
        .iter()
        .find(|f| f.path().ends_with("parceiros.csv"))
        .unwrap();
    let csv = String::from_utf8(entry.bytes().to_vec()).unwrap();
    println!("{csv}");
    let line = csv.lines().find(|l| l.contains("Sem Fone")).unwrap();
    let cols: Vec<_> = line.split(';').collect();
    assert_eq!(cols[3], "", "{line}");
    assert_eq!(cols[4], "", "{line}");
    assert!(csv.contains("(14) 98888-7777"));

    // audit/outbox records
    let _ = e
        .patch(
            &id(&nophone),
            json!({"phones":[{"phone":"(14) 96666-5555","is_main":true}]}),
        )
        .await;
    let _ = e.patch(&id(&nophone), json!({"phones":[]})).await;
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT event_type, payload FROM outbox.events ORDER BY id")
            .fetch_all(&e.pool)
            .await
            .unwrap();
    for (t, p) in &rows {
        if p.to_string().contains("party.partner") {
            println!("OUTBOX {t}: {p}");
        }
    }
    // isolation: company 2 cannot see/modify; its own phoneless partner is independent
    let pid = id(&nophone);
    let (s, _) = e
        .call2(Method::GET, &format!("/partners/{pid}"), None)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = e
        .call2(
            Method::PATCH,
            &format!("/partners/{pid}"),
            Some(json!({"phones":[{"phone":"(14) 91111-2222","is_main":true}]})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // same document may exist in company 2, no phone
    let (s, b) = e
        .call2(
            Method::POST,
            "/partners",
            Some(json!({"name":"Sem Fone","document":"529.982.247-25","types":["producer"]})),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (_, l2) = e.call2(Method::GET, "/partners", None).await;
    assert_eq!(l2["meta"]["total"], 1);
    let g = e.get(&pid).await;
    assert!(g["data"]["phone"].is_null());
    let files2 = export_company(&e.pool, e.company2).await.unwrap();
    let csv2 = String::from_utf8(
        files2
            .iter()
            .find(|f| f.path().ends_with("parceiros.csv"))
            .unwrap()
            .bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(!csv2.contains("Com Fone"));
}

#[sqlx::test(migrations = false)]
async fn pre_change_partners_keep_phones_in_the_database(pool: PgPool) {
    let e = env(pool).await;
    // simulate a partner stored by the old code: legacy column set, child rows present (and one with legacy only)
    let (_, a) = e.post(json!({"name":"Old","document":"529.982.247-25","types":["producer"],"phone":"(14) 98888-7777"})).await;
    let pid: Uuid = id(&a).parse().unwrap();
    sqlx::query("DELETE FROM party.partner_phones WHERE partner_id = $1")
        .bind(pid)
        .execute(&e.pool)
        .await
        .unwrap();
    let g = e.get(&pid.to_string()).await;
    assert_eq!(g["data"]["phone"], "+5514988887777", "{g}");
    assert_eq!(g["data"]["phones"].as_array().unwrap().len(), 1, "{g}");
    // legacy empty column + no child rows -> empty
    sqlx::query("UPDATE party.partners SET phone = '' WHERE id = $1")
        .bind(pid)
        .execute(&e.pool)
        .await
        .unwrap();
    let g = e.get(&pid.to_string()).await;
    assert!(g["data"]["phone"].is_null(), "{g}");
}
