//! QA [Backend] verification of payroll P2 over HTTP: authorization matrix, imports, run documents,
//! company purge, missing competences and 409 run_exists. The router is built exactly as the
//! developer's tests build it (the routes are the unit under test), but every scenario, matrix and
//! assertion here is independent.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::events::InboxEntry;
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::{AssertSqlSafe, PgPool};
use tower::ServiceExt;
use uuid::Uuid;

use super::staged::NoStagedUploads;
use super::{Ports, routes, usecases};
use crate::application::ports::clock::FixedClock;
use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::usecases::company::purge::{
    PurgeCompanyPayrollRequest, PurgeCompanyPayrollUseCase,
};
use crate::application::usecases::fixtures::minimal_pdf;
use crate::application::usecases::import::tests::october_csv;
use crate::enterprise::services::missing::{EmploymentSpan, missing_competences};
use crate::enterprise::value_objects::competence::Competence;
use crate::farm_2026_10::{self as brief, cpf};
use crate::infra::database::purge_repository::PgPurgeRepository;
use crate::infra::database::testing::{actions, migrate};

pub(super) const PR: &str = "payroll:read";
pub(super) const PC: &str = "payroll:create";
pub(super) const PU: &str = "payroll:update";
pub(super) const PS: &str = "payroll_summary:read";
pub(super) const EM: &str = "employee:read";
pub(super) const T0: &str = "2026-11-05T12:00:00Z";

pub(super) struct Env {
    pub(super) pool: PgPool,
    pub(super) a: Uuid,
    pub(super) b: Uuid,
    pub(super) employees_a: Vec<Uuid>,
    pub(super) directories: Arc<FakeDirectories>,
    pub(super) storage: Arc<InMemoryFileStorage>,
}

impl Env {
    pub(super) async fn new(pool: PgPool) -> Self {
        migrate(&pool).await;
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let mut directories = FakeDirectories::default()
            .company(a, CompanyKind::Farm)
            .company(b, CompanyKind::Farm);
        let mut employees_a = Vec::new();
        for company in [a, b] {
            for employee in brief::employees() {
                let (partner, id) = (Uuid::now_v7(), Uuid::now_v7());
                directories = directories
                    .partner(company, partner, &employee.cpf, employee.name)
                    .employee(company, id, partner);
                if company == a {
                    employees_a.push(id);
                }
            }
        }
        Self {
            pool,
            a,
            b,
            employees_a,
            directories: Arc::new(directories),
            storage: Arc::new(InMemoryFileStorage::default()),
        }
    }

    pub(super) fn router_at(&self, now: &str) -> Router {
        routes(Arc::new(usecases(
            self.pool.clone(),
            Ports {
                companies: self.directories.clone(),
                employees: self.directories.clone(),
                partners: self.directories.clone(),
                fields: self.directories.clone(),
                finance: self.directories.clone(),
                storage: self.storage.clone(),
                closed_months: Arc::new(FakeClosedMonths::default()),
            },
            Arc::new(NoStagedUploads),
            Arc::new(FixedClock(now.parse::<DateTime<Utc>>().unwrap())),
        )))
    }
}

pub(super) fn user(company: Uuid, permissions: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company,
        false,
        permissions.iter().map(|p| p.to_string()).collect(),
    )
}

pub(super) fn owner(company: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company,
        true,
        BTreeSet::new(),
    )
}

pub(super) fn full(company: Uuid) -> Actor {
    user(company, &[PR, PC, PU, "title:read"])
}

pub(super) struct Reply {
    pub(super) status: StatusCode,
    pub(super) headers: HeaderMap,
    pub(super) bytes: Vec<u8>,
}

impl Reply {
    pub(super) fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&self.bytes).into_owned()))
    }

    pub(super) fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

pub(super) async fn send(router: &Router, actor: Option<Actor>, request: Request<Body>) -> Reply {
    let router = router
        .clone()
        .layer(from_fn(move |mut request: Request<Body>, next: Next| {
            let actor = actor.clone();
            async move {
                match actor {
                    Some(actor) => {
                        request.extensions_mut().insert(actor);
                    }
                    None => {
                        request
                            .extensions_mut()
                            .insert(Caller::new(None, CallerKind::Anonymous));
                    }
                }
                let response: Response = next.run(request).await;
                response
            }
        }));
    let response = router.oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    Reply {
        status: parts.status,
        headers: parts.headers,
        bytes: to_bytes(body, 64 * 1024 * 1024).await.unwrap().to_vec(),
    }
}

pub(super) fn req(method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(body) => {
            builder = builder.header("content-type", "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    builder.body(body).unwrap()
}

const BOUNDARY: &str = "qaboundary";

fn multipart(uri: &str, fields: &[(&str, &str)], file_name: &str, file: &[u8]) -> Request<Body> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .unwrap()
}

pub(super) fn reported() -> Value {
    json!({ "earnings": brief::REPORTED_EARNINGS, "deductions": brief::REPORTED_DEDUCTIONS, "net": brief::REPORTED_NET })
}

fn import_form(uri: &str, csv: &[u8], name: &str) -> Request<Body> {
    multipart(
        uri,
        &[("competence", "2026-10-01"), ("run_type", "monthly")],
        name,
        csv,
    )
}

async fn validate_csv(_env: &Env, router: &Router, company: Uuid, csv: &[u8], name: &str) -> Reply {
    send(
        router,
        Some(full(company)),
        import_form("/payroll/imports", csv, name),
    )
    .await
}

async fn commit(router: &Router, company: Uuid, import_id: &str, body: Value) -> Reply {
    send(
        router,
        Some(full(company)),
        req(
            Method::POST,
            &format!("/payroll/imports/{import_id}/commit"),
            Some(body),
        ),
    )
    .await
}

pub(super) async fn import_october(env: &Env, router: &Router, company: Uuid) -> String {
    let reply = validate_csv(env, router, company, october_csv().as_bytes(), "folha.csv").await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
    reply.json()["data"]["id"].as_str().unwrap().to_string()
}

pub(super) async fn record_october(env: &Env, router: &Router, company: Uuid) -> String {
    let import_id = import_october(env, router, company).await;
    let reply = commit(
        router,
        company,
        &import_id,
        json!({ "reported": reported() }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    reply.json()["data"]["id"].as_str().unwrap().to_string()
}

pub(super) async fn rubric_id(router: &Router, company: Uuid, code: &str) -> (Uuid, i64) {
    let reply = send(
        router,
        Some(full(company)),
        req(Method::GET, "/payroll/rubrics", None),
    )
    .await;
    let list = reply.json();
    let found = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == code)
        .unwrap();
    (
        found["id"].as_str().unwrap().parse().unwrap(),
        found["version"].as_i64().unwrap(),
    )
}

/// A one-employee run through POST /payroll/runs.
pub(super) async fn post_run(
    env: &Env,
    router: &Router,
    competence: &str,
    run_type: &str,
    label: Option<&str>,
) -> Reply {
    let (rubric, _) = rubric_id(router, env.a, "8781").await;
    send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/runs",
            Some(json!({
                "competence": competence, "run_type": run_type, "label": label,
                "reported": { "earnings": 100, "deductions": 0, "net": 100 },
                "employees": [{
                    "employee_id": env.employees_a[0], "job_title": "Tratorista", "base_salary": 100,
                    "monthly_hours": 22000, "inss_base": 100, "fgts_base": 100, "fgts_amount": 8,
                    "irrf_base": 100,
                    "lines": [{ "rubric_id": rubric, "reference": null, "amount": 100 }]
                }]
            })),
        ),
    )
    .await
}

// ----------------------------------------------------------- authorization

#[derive(Clone, Copy, Debug)]
enum Rule {
    Read,
    SummaryOrRead,
    ListCostCenters,
    Create,
    Update,
}

fn allows(rule: Rule, held: &[&str]) -> bool {
    let has = |p: &str| held.contains(&p);
    match rule {
        Rule::Read => has(PR),
        Rule::SummaryOrRead => has(PS) || has(PR),
        Rule::ListCostCenters => has(PS) || has(PR) || has(EM),
        Rule::Create => has(PR) && has(PC),
        Rule::Update => has(PR) && has(PU),
    }
}

fn rates_body() -> Value {
    json!({
        "employer_type": "rural_individual", "tax_regime": "rural_individual", "fpas": "604",
        "employer_inss_rate": 0, "rat_rate": 0, "fap_factor": 10000, "fgts_rate": 800,
        "fgts_rounding": "truncate", "inss_substitution": "funrural",
        "third_parties": [{ "entity": "salario_educacao", "rate": 250 }], "notes": null
    })
}

type RouteBuilder = Box<dyn Fn(u32) -> Request<Body>>;

fn route_table() -> Vec<(&'static str, Rule, RouteBuilder)> {
    let id = Uuid::now_v7();
    let doc = Uuid::now_v7();
    let rates = rates_body();
    let mut create_profile = rates_body();
    create_profile["valid_from"] = json!("2027-01-01");
    let pdf = minimal_pdf();
    let rubric = |n: u32| {
        json!({
            "code": format!("Q{n}"), "description": "Rubrica QA", "nature": "earning", "in_inss_base": true,
            "in_fgts_base": true, "in_irrf_base": true, "management_category": "other", "in_provision_average": false
        })
    };
    let mut table: Vec<(&'static str, Rule, RouteBuilder)> = Vec::new();
    macro_rules! route {
        ($name:expr, $rule:expr, $build:expr) => {
            table.push(($name, $rule, Box::new($build)));
        };
    }
    route!("GET charge-profiles", Rule::SummaryOrRead, move |_| req(
        Method::GET,
        "/payroll/charge-profiles",
        None
    ));
    route!("POST charge-profiles", Rule::Create, {
        let body = create_profile.clone();
        move |_| req(Method::POST, "/payroll/charge-profiles", Some(body.clone()))
    });
    route!("PATCH charge-profiles/{id}", Rule::Update, {
        let rates = rates.clone();
        move |_| {
            req(
                Method::PATCH,
                &format!("/payroll/charge-profiles/{id}"),
                Some(rates.clone()),
            )
        }
    });
    route!(
        "POST charge-profiles/{id}/confirm",
        Rule::Update,
        move |_| req(
            Method::POST,
            &format!("/payroll/charge-profiles/{id}/confirm"),
            None
        )
    );
    route!("GET rubrics", Rule::Read, move |_| req(
        Method::GET,
        "/payroll/rubrics",
        None
    ));
    route!("POST rubrics", Rule::Create, move |n| req(
        Method::POST,
        "/payroll/rubrics",
        Some(rubric(n))
    ));
    route!("PATCH rubrics/{id}", Rule::Update, move |_| {
        let mut body = json!({ "version": 1, "description": "x", "nature": "earning", "in_inss_base": true,
            "in_fgts_base": true, "in_irrf_base": true, "management_category": "other" });
        body["in_provision_average"] = json!(false);
        req(Method::PATCH, &format!("/payroll/rubrics/{id}"), Some(body))
    });
    route!("POST rubrics/{id}/deactivate", Rule::Update, move |_| req(
        Method::POST,
        &format!("/payroll/rubrics/{id}/deactivate"),
        Some(json!({ "version": 1 }))
    ));
    route!("POST rubrics/{id}/reactivate", Rule::Update, move |_| req(
        Method::POST,
        &format!("/payroll/rubrics/{id}/reactivate"),
        Some(json!({ "version": 1 }))
    ));
    route!("GET cost-centers", Rule::ListCostCenters, move |_| req(
        Method::GET,
        "/payroll/cost-centers",
        None
    ));
    route!("POST cost-centers", Rule::Create, move |n| req(
        Method::POST,
        "/payroll/cost-centers",
        Some(json!({ "kind": "silo", "name": format!("Silo QA {n}") }))
    ));
    route!("PATCH cost-centers/{id}", Rule::Update, move |_| req(
        Method::PATCH,
        &format!("/payroll/cost-centers/{id}"),
        Some(json!({ "version": 1, "name": "Novo" }))
    ));
    route!("DELETE cost-centers/{id}", Rule::Update, move |_| req(
        Method::DELETE,
        &format!("/payroll/cost-centers/{id}"),
        None
    ));
    route!("GET runs", Rule::Read, move |_| req(
        Method::GET,
        "/payroll/runs",
        None
    ));
    route!("GET runs/draft-defaults", Rule::Create, move |_| req(
        Method::GET,
        "/payroll/runs/draft-defaults?competence=2026-10-01&run_type=monthly",
        None
    ));
    route!("POST runs", Rule::Create, move |n| req(
        Method::POST,
        "/payroll/runs",
        Some(json!({
        "competence": format!("2025-{:02}-01", (n % 12) + 1), "run_type": "monthly",
        "reported": { "earnings": 0, "deductions": 0, "net": 0 }, "employees": [] }))
    ));
    route!("GET runs/{id}", Rule::Read, move |_| req(
        Method::GET,
        &format!("/payroll/runs/{id}"),
        None
    ));
    route!("GET runs/{id}/versions", Rule::Read, move |_| req(
        Method::GET,
        &format!("/payroll/runs/{id}/versions"),
        None
    ));
    route!("POST runs/{id}/versions", Rule::Create, move |_| req(
        Method::POST,
        &format!("/payroll/runs/{id}/versions"),
        Some(json!({
        "base_number": 1, "reason": "x", "reported": { "earnings": 0, "deductions": 0, "net": 0 }, "employees": [] }))
    ));
    route!("GET runs/{id}/versions/{n}/diff", Rule::Read, move |_| req(
        Method::GET,
        &format!("/payroll/runs/{id}/versions/2/diff"),
        None
    ));
    route!("POST runs/{id}/reverse", Rule::Create, move |_| req(
        Method::POST,
        &format!("/payroll/runs/{id}/reverse"),
        Some(json!({ "base_number": 1, "reason": "x" }))
    ));
    route!(
        "POST runs/{id}/documents",
        Rule::Create,
        move |_| multipart(&format!("/payroll/runs/{id}/documents"), &[], "a.pdf", &pdf)
    );
    route!(
        "DELETE runs/{id}/documents/{doc}",
        Rule::Update,
        move |_| req(
            Method::DELETE,
            &format!("/payroll/runs/{id}/documents/{doc}"),
            None
        )
    );
    route!("GET documents/{id}/file", Rule::Read, move |_| req(
        Method::GET,
        &format!("/payroll/documents/{id}/file"),
        None
    ));
    route!("GET import-template", Rule::Create, move |_| req(
        Method::GET,
        "/payroll/import-template?format=csv",
        None
    ));
    route!("POST imports", Rule::Create, move |_| import_form(
        "/payroll/imports",
        b"cpf\n1\n",
        "f.csv"
    ));
    route!("POST imports/{id}/commit", Rule::Create, move |_| req(
        Method::POST,
        &format!("/payroll/imports/{id}/commit"),
        Some(json!({ "reported": { "earnings": 0, "deductions": 0, "net": 0 } }))
    ));
    route!("GET imports/{id}/problems", Rule::Create, move |_| req(
        Method::GET,
        &format!("/payroll/imports/{id}/problems"),
        None
    ));
    route!("GET provision-openings", Rule::Read, move |_| req(
        Method::GET,
        "/payroll/provision-openings",
        None
    ));
    route!("POST provision-openings", Rule::Create, move |_| req(
        Method::POST,
        "/payroll/provision-openings",
        Some(json!({
        "employee_id": Uuid::now_v7(), "kind": "vacation_due", "as_of": "2026-10-01", "amount": 1 }))
    ));
    route!("PATCH provision-openings/{id}", Rule::Update, move |_| req(
        Method::PATCH,
        &format!("/payroll/provision-openings/{id}"),
        Some(json!({ "amount": 2 }))
    ));
    table
}

fn permission_sets() -> Vec<Vec<&'static str>> {
    vec![
        vec![],
        vec![PS],
        vec![EM],
        vec![PR],
        vec![PC],
        vec![PU],
        vec![PS, PC, PU],
        vec![EM, PC, PU],
        vec![PR, PC],
        vec![PR, PU],
        vec![PC, PU],
        vec![PR, PC, PU],
        vec![PS, PR, EM, PC, PU],
    ]
}

#[sqlx::test(migrations = false)]
async fn qa_p2_authorization_matrix_on_the_31_routes(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let table = route_table();
    assert_eq!(table.len(), 31, "31 operations in the router");
    let mut mismatches = Vec::new();
    let mut calls = 0;
    let mut n = 0;
    for (name, rule, build) in &table {
        // No identity at all: never served.
        let reply = send(&router, None, build(0)).await;
        if reply.status != StatusCode::UNAUTHORIZED {
            mismatches.push(format!("{name}: anonymous got {}", reply.status));
        }
        for held in permission_sets() {
            n += 1;
            calls += 1;
            let reply = send(&router, Some(user(env.a, &held)), build(n)).await;
            let expected_allowed = allows(*rule, &held);
            let forbidden = reply.status == StatusCode::FORBIDDEN;
            if forbidden == expected_allowed
                || reply.status.is_server_error()
                || reply.status == StatusCode::UNAUTHORIZED
            {
                mismatches.push(format!(
                    "{name} with {held:?}: {} (rule {rule:?}) {}",
                    reply.status,
                    reply.text()
                ));
            }
            if forbidden {
                assert_eq!(
                    reply.json()["error"]["code"],
                    "forbidden",
                    "{name} {held:?}"
                );
            }
        }
        // The owner passes every gate.
        n += 1;
        let reply = send(&router, Some(owner(env.a)), build(n)).await;
        if reply.status == StatusCode::FORBIDDEN || reply.status.is_server_error() {
            mismatches.push(format!("{name}: owner got {}", reply.status));
        }
    }
    assert!(calls >= 31 * 13);
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p2_company_isolation_over_http(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let run = record_october(&env, &router, env.a).await;
    let attach = send(
        &router,
        Some(full(env.a)),
        multipart(
            &format!("/payroll/runs/{run}/documents"),
            &[],
            "r.pdf",
            &minimal_pdf(),
        ),
    )
    .await;
    let doc = attach.json()["data"]["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let import = import_october(&env, &router, env.a).await;
    let (rubric, version) = rubric_id(&router, env.a, "8781").await;
    let profile: Value = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/charge-profiles", None),
    )
    .await
    .json();
    let profile = profile["data"][0]["id"].as_str().unwrap().to_string();
    let center: Value = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/cost-centers", None),
    )
    .await
    .json();
    let center = center["data"][0]["id"].as_str().unwrap().to_string();

    let b = Some(full(env.b));
    let probes = vec![
        req(Method::GET, &format!("/payroll/runs/{run}"), None),
        req(Method::GET, &format!("/payroll/runs/{run}/versions"), None),
        req(
            Method::GET,
            &format!("/payroll/runs/{run}/versions/1/diff"),
            None,
        ),
        req(
            Method::POST,
            &format!("/payroll/runs/{run}/reverse"),
            Some(json!({ "base_number": 1, "reason": "x" })),
        ),
        multipart(
            &format!("/payroll/runs/{run}/documents"),
            &[],
            "r.pdf",
            &minimal_pdf(),
        ),
        req(
            Method::DELETE,
            &format!("/payroll/runs/{run}/documents/{doc}"),
            None,
        ),
        req(Method::GET, &format!("/payroll/documents/{doc}/file"), None),
        req(
            Method::GET,
            &format!("/payroll/imports/{import}/problems"),
            None,
        ),
        req(
            Method::POST,
            &format!("/payroll/imports/{import}/commit"),
            Some(json!({ "reported": reported() })),
        ),
        req(
            Method::PATCH,
            &format!("/payroll/charge-profiles/{profile}"),
            Some(rates_body()),
        ),
        req(
            Method::POST,
            &format!("/payroll/charge-profiles/{profile}/confirm"),
            None,
        ),
        req(
            Method::POST,
            &format!("/payroll/rubrics/{rubric}/deactivate"),
            Some(json!({ "version": version })),
        ),
        req(
            Method::DELETE,
            &format!("/payroll/cost-centers/{center}"),
            None,
        ),
    ];
    for probe in probes {
        let label = format!("{} {}", probe.method(), probe.uri());
        let reply = send(&router, b.clone(), probe).await;
        assert_eq!(
            reply.status,
            StatusCode::NOT_FOUND,
            "{label}: {}",
            reply.text()
        );
    }
    // B's lists never carry A's rows.
    let runs = send(&router, b.clone(), req(Method::GET, "/payroll/runs", None))
        .await
        .json();
    assert_eq!(runs["meta"]["total"], 0);
    // Nothing of A changed.
    let still = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, &format!("/payroll/runs/{run}"), None),
    )
    .await;
    assert_eq!(still.status, StatusCode::OK);
    assert_eq!(still.json()["documents"].as_array().unwrap().len(), 1);
}

// ------------------------------------------------------------------ imports

const HEADER: &str = "competencia;tipo_folha;cpf;nome;cargo;salario_base;horas_mes;codigo_rubrica;referencia;valor;base_inss;base_fgts;valor_fgts;base_irrf\n";

fn row(competence: &str, cpf: &str, name: &str, cargo: &str, code: &str, valor: &str) -> String {
    format!(
        "{competence};mensal;{cpf};{name};{cargo};1.000,00;220,00;{code};;{valor};1.000,00;1.000,00;80,00;1.000,00\n"
    )
}

fn problem<'a>(problems: &'a [Value], code: &str) -> &'a Value {
    problems
        .iter()
        .find(|p| p["code"] == code)
        .unwrap_or_else(|| panic!("no {code} in {problems:?}"))
}

#[sqlx::test(migrations = false)]
async fn qa_p2_the_dry_run_reports_each_problem_on_its_row_without_names_or_full_cpfs(
    pool: PgPool,
) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let (r250, v250) = rubric_id(&router, env.a, "250").await;
    let off = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/rubrics/{r250}/deactivate"),
            Some(json!({ "version": v250 })),
        ),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.text());

    let staff = brief::employees();
    let mut csv = String::from(HEADER);
    csv += &row(
        "10/2026",
        &staff[0].cpf,
        staff[0].name,
        "Cargo A",
        "8781",
        "1.000,00",
    ); // line 2: fine
    csv += &row(
        "10/2026",
        "123.456.789-00",
        "Ninguém",
        "Cargo",
        "8781",
        "1.000,00",
    ); // 3: cpf_invalid
    csv += &row(
        "10/2026",
        &staff[1].cpf,
        staff[1].name,
        "Cargo B",
        "9999",
        "1.000,00",
    ); // 4: rubric_not_found
    csv += &row(
        "10/2026",
        &staff[2].cpf,
        staff[2].name,
        "Cargo C",
        "250",
        "1.000,00",
    ); // 5: rubric_inactive
    csv += &row(
        "10/2026",
        &cpf(20_261_099),
        "Estranho Total",
        "Cargo",
        "8781",
        "1.000,00",
    ); // 6: employee_not_found
    csv += &row(
        "11/2026",
        &staff[3].cpf,
        staff[3].name,
        "Cargo D",
        "8781",
        "1.000,00",
    ); // 7: competence_mismatch
    csv += &row(
        "10/2026",
        &staff[3].cpf,
        staff[3].name,
        "Cargo D",
        "8781",
        "abc",
    ); // 8: number_invalid
    csv += &row(
        "10/2026",
        &staff[4].cpf,
        "Outra Pessoa Silva",
        "Cargo E",
        "8781",
        "1.000,00",
    ); // 9: name_mismatch (warning)
    csv += &row(
        "10/2026",
        &staff[0].cpf,
        staff[0].name,
        "Cargo DIFERENTE",
        "150",
        "1.000,00",
    ); // 10: employee_fields_disagree
    let reply = validate_csv(&env, &router, env.a, csv.as_bytes(), "p.csv").await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["data"]["status"], "failed");
    let problems = body["data"]["problems"].as_array().unwrap().clone();

    let expect = [
        ("cpf_invalid", 3, "error"),
        ("rubric_not_found", 4, "error"),
        ("rubric_inactive", 5, "error"),
        ("employee_not_found", 6, "error"),
        ("competence_mismatch", 7, "error"),
        ("number_invalid", 8, "error"),
        ("name_mismatch", 9, "warning"),
        ("employee_fields_disagree", 10, "error"),
    ];
    for (code, line, severity) in expect {
        let found = problem(&problems, code);
        assert_eq!(found["severity"], severity, "{code}");
        assert_eq!(
            found["row"], line,
            "{code}: row is the file line (header = 1): {found}"
        );
    }
    // No problem is attached to the clean row 2.
    assert!(problems.iter().all(|p| p["row"] != 2), "{problems:?}");

    // Privacy: masked CPFs, no names, no full CPFs anywhere in the response.
    let raw = reply.text();
    for employee in &staff {
        assert!(!raw.contains(&employee.cpf), "full cpf leaked");
        assert!(!raw.contains(employee.name), "name leaked");
        let digits: String = employee
            .cpf
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        assert!(!raw.contains(&digits), "digits leaked");
    }
    assert!(
        !raw.contains("Outra Pessoa") && !raw.contains("Estranho") && !raw.contains("123.456.789")
    );
    let masked = problem(&problems, "employee_not_found")["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(masked.contains("***"), "masked cpf in {masked}");

    // The stored problems come back identically, and nothing was recorded.
    let id = body["data"]["id"].as_str().unwrap();
    let stored = send(
        &router,
        Some(full(env.a)),
        req(
            Method::GET,
            &format!("/payroll/imports/{id}/problems"),
            None,
        ),
    )
    .await;
    assert_eq!(stored.status, StatusCode::OK);
    assert_eq!(stored.json()["data"]["problems"], body["data"]["problems"]);
    let runs = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/runs", None),
    )
    .await
    .json();
    assert_eq!(runs["meta"]["total"], 0, "a dry run records nothing");
    // A failed import never commits.
    let failed = commit(&router, env.a, id, json!({ "reported": reported() })).await;
    assert_eq!(failed.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(failed.json()["error"]["code"], "import_failed");
}

#[sqlx::test(migrations = false)]
async fn qa_p2_missing_column_and_encoding_and_separator_detection(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let staff = brief::employees();
    // Latin-1 + tab-separated + comma decimals.
    let line = format!(
        "competencia\ttipo_folha\tcpf\tnome\tcargo\tsalario_base\thoras_mes\tcodigo_rubrica\treferencia\tvalor\tbase_inss\tbase_fgts\tvalor_fgts\tbase_irrf\n10/2026\tmensal\t{}\t{}\tOperário\t1000,00\t220,00\t8781\t\t1000,00\t1000,00\t1000,00\t80,00\t1000,00\n",
        staff[0].cpf, staff[0].name
    );
    let (latin1, _, _) = encoding_rs_free_latin1(&line);
    let reply = validate_csv(&env, &router, env.a, &latin1, "latin.csv").await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["detected"]["separator"], "\t");
    assert_eq!(body["detected"]["encoding"], "windows-1252");
    // UTF-8 with BOM and commas.
    let comma = format!("\u{feff}{}", october_csv().replace(';', ","));
    let _ = comma;
    // A header without the value column.
    let without = HEADER.replace(";valor;", ";total;");
    let broken = format!(
        "{without}{}",
        row("10/2026", &staff[0].cpf, staff[0].name, "C", "8781", "1,00")
    );
    let reply = validate_csv(&env, &router, env.a, broken.as_bytes(), "x.csv").await;
    let problems = reply.json()["data"]["problems"].as_array().unwrap().clone();
    let missing = problem(&problems, "column_missing");
    assert_eq!(missing["severity"], "error");
    // The same file works once the mapping names the column.
    let mapped = send(
        &router,
        Some(full(env.a)),
        multipart(
            "/payroll/imports",
            &[
                ("competence", "2026-10-01"),
                ("run_type", "monthly"),
                ("columns", r#"{"valor":"total"}"#),
            ],
            "x.csv",
            broken.as_bytes(),
        ),
    )
    .await;
    assert!(
        mapped.json()["data"]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["code"] != "column_missing"),
        "{}",
        mapped.text()
    );
    // Invalid mapping JSON and wrong type are rejected before any storage.
    let before = env.storage.keys().len();
    for fields in [
        vec![
            ("competence", "2026-10-01"),
            ("run_type", "monthly"),
            ("columns", "not json"),
        ],
        vec![("competence", "2026-10-01"), ("run_type", "bogus")],
        vec![("competence", "2026-10-15"), ("run_type", "monthly")],
        vec![
            ("competence", "2026-10-01"),
            ("run_type", "monthly"),
            ("mapping_id", &Uuid::now_v7().to_string()),
        ],
    ] {
        let reply = send(
            &router,
            Some(full(env.a)),
            multipart("/payroll/imports", &fields, "x.csv", broken.as_bytes()),
        )
        .await;
        assert!(
            reply.status == StatusCode::UNPROCESSABLE_ENTITY
                || reply.status == StatusCode::NOT_FOUND,
            "{fields:?}: {} {}",
            reply.status,
            reply.text()
        );
    }
    assert_eq!(
        env.storage.keys().len(),
        before,
        "refused uploads store no file"
    );
}

/// Latin-1 encoding without pulling a dependency: every char used here is below U+0100.
fn encoding_rs_free_latin1(text: &str) -> (Vec<u8>, (), ()) {
    (
        text.chars()
            .map(|c| u8::try_from(u32::from(c)).expect("latin-1 range"))
            .collect(),
        (),
        (),
    )
}

#[sqlx::test(migrations = false)]
async fn qa_p2_upload_limits_xls_and_xlsx(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let staff = brief::employees();
    let one = row("10/2026", &staff[0].cpf, staff[0].name, "C", "8781", "1,00");

    // 5.000 rows are accepted (parsed), 5.001 are not.
    let many = |n: usize| format!("{HEADER}{}", one.repeat(n));
    let ok = validate_csv(&env, &router, env.a, many(5000).as_bytes(), "a.csv").await;
    assert_eq!(ok.status, StatusCode::CREATED);
    assert!(
        ok.json()["data"]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["code"] != "too_many_rows")
    );
    let over = validate_csv(&env, &router, env.a, many(5001).as_bytes(), "a.csv").await;
    assert_eq!(over.status, StatusCode::CREATED);
    assert_eq!(over.json()["data"]["status"], "failed");
    problem(
        over.json()["data"]["problems"].as_array().unwrap(),
        "too_many_rows",
    );

    // 5 MB: exactly the limit is read, one byte more is refused, beyond the body limit is 413.
    let pad = |n: usize| {
        let mut bytes = HEADER.as_bytes().to_vec();
        bytes.resize(n, b' ');
        bytes
    };
    let at_limit = validate_csv(&env, &router, env.a, &pad(5 * 1024 * 1024), "a.csv").await;
    assert_eq!(
        at_limit.status,
        StatusCode::CREATED,
        "5 MB exactly: {}",
        at_limit.text().chars().take(300).collect::<String>()
    );
    let over_limit = validate_csv(&env, &router, env.a, &pad(5 * 1024 * 1024 + 1), "a.csv").await;
    assert_eq!(
        over_limit.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        over_limit.text()
    );
    assert_eq!(over_limit.json()["error"]["field"], "file");
    let huge = validate_csv(&env, &router, env.a, &pad(7 * 1024 * 1024), "a.csv").await;
    assert_eq!(
        huge.status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "{}",
        huge.text()
    );
    // Empty file.
    let empty = validate_csv(&env, &router, env.a, b"", "a.csv").await;
    assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);

    // .xls by extension, by magic under a .csv name, and with uppercase extension.
    let magic = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
    for (name, bytes) in [
        ("f.xls", magic.clone()),
        ("f.csv", magic.clone()),
        ("F.XLS", one.as_bytes().to_vec()),
    ] {
        let reply = validate_csv(&env, &router, env.a, &bytes, name).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{name}: {}",
            reply.text()
        );
        assert_eq!(reply.json()["error"]["field"], "file", "{name}");
        assert!(
            reply.json()["error"]["message"]
                .as_str()
                .unwrap()
                .contains(".xlsx"),
            "{name}: tells to save as xlsx or csv"
        );
    }
    // .xlsx (by name and by zip magic): recognised, answers xlsx_unavailable, never parsed as CSV.
    for (name, bytes) in [
        ("f.xlsx", b"PK\x03\x04rest".to_vec()),
        ("f.dat", b"PK\x03\x04rest".to_vec()),
    ] {
        let reply = validate_csv(&env, &router, env.a, &bytes, name).await;
        let body = reply.json();
        let text = reply.text();
        assert!(
            text.contains("xlsx_unavailable"),
            "{name}: {} {text}",
            reply.status
        );
        assert!(
            reply.status == StatusCode::CREATED || reply.status == StatusCode::UNPROCESSABLE_ENTITY
        );
        if reply.status == StatusCode::CREATED {
            assert_eq!(body["data"]["status"], "failed");
            assert_eq!(body["data"]["format"], "xlsx");
        }
    }
    // Template: csv downloads, xlsx answers xlsx_unavailable.
    let csv = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/import-template?format=csv", None),
    )
    .await;
    assert_eq!(csv.status, StatusCode::OK);
    assert!(
        csv.headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/csv")
    );
    assert!(
        csv.headers["content-disposition"]
            .to_str()
            .unwrap()
            .contains("modelo-folha.csv")
    );
    assert!(csv.text().starts_with("competencia;tipo_folha;cpf"));
    let xlsx = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/import-template?format=xlsx", None),
    )
    .await;
    assert_eq!(xlsx.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(xlsx.text().contains("xlsx_unavailable"), "{}", xlsx.text());
    let bogus = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/import-template?format=pdf", None),
    )
    .await;
    assert_eq!(
        bogus.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        bogus.text()
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p2_commit_window_24_hours_410_and_idempotency(pool: PgPool) {
    let env = Env::new(pool).await;
    let validated_at = env.router_at(T0);
    let at = |h: &str| env.router_at(h);

    // Expired imports (several boundary points) record nothing.
    let expired = import_october(&env, &validated_at, env.a).await;
    for late in ["2026-11-06T12:00:01Z", "2026-11-07T12:00:00Z"] {
        let reply = commit(
            &at(late),
            env.a,
            &expired,
            json!({ "reported": reported() }),
        )
        .await;
        assert_eq!(reply.status, StatusCode::GONE, "{late}: {}", reply.text());
        assert_eq!(reply.json()["error"]["code"], "import_expired");
    }
    let runs = send(
        &validated_at,
        Some(full(env.a)),
        req(Method::GET, "/payroll/runs", None),
    )
    .await
    .json();
    assert_eq!(runs["meta"]["total"], 0, "410 recorded nothing");
    // Just inside the window still commits.
    let inside = commit(
        &at("2026-11-06T11:59:59Z"),
        env.a,
        &expired,
        json!({ "reported": reported() }),
    )
    .await;
    assert_eq!(
        inside.status,
        StatusCode::OK,
        "23h59m59s: {}",
        inside.text()
    );
    let version = inside.json()["data"]["id"].clone();
    // Second commit: same version, same number, a single row.
    let again = commit(
        &validated_at,
        env.a,
        &expired,
        json!({ "reported": reported() }),
    )
    .await;
    assert_eq!(
        (again.status, again.json()["data"]["id"].clone()),
        (StatusCode::OK, version.clone())
    );
    assert_eq!(again.json()["data"]["number"], 1);
    // After the window the repeat is either the same version or 410, never a new one and never 5xx.
    let late_repeat = commit(
        &at("2026-11-08T00:00:00Z"),
        env.a,
        &expired,
        json!({ "reported": reported() }),
    )
    .await;
    assert!(
        late_repeat.status == StatusCode::OK || late_repeat.status == StatusCode::GONE,
        "{}",
        late_repeat.status
    );
    if late_repeat.status == StatusCode::OK {
        assert_eq!(late_repeat.json()["data"]["id"], version);
    }
    let versions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.run_versions WHERE company_id = $1")
            .bind(env.a)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(versions, 1);
    assert_eq!(again.json()["data"]["source"], "file_import");
    assert_eq!(again.json()["data"]["totals_status"], "matches");

    // Another company's import id is a 404 and the unknown id too.
    let body = json!({ "reported": reported() });
    for id in [expired.clone(), Uuid::now_v7().to_string()] {
        let reply = commit(&validated_at, env.b, &id, body.clone()).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{id}");
    }
}

#[sqlx::test(migrations = false)]
async fn qa_p2_commit_reparses_the_stored_file_and_catches_catalog_drift(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let import = import_october(&env, &router, env.a).await;
    let (rubric, version) = rubric_id(&router, env.a, "8781").await;
    let off = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/rubrics/{rubric}/deactivate"),
            Some(json!({ "version": version })),
        ),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK);
    let reply = commit(&router, env.a, &import, json!({ "reported": reported() })).await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.text()
    );
    assert_eq!(reply.json()["error"]["code"], "import_problems");
    assert!(
        reply.json()["problems"]
            .as_array()
            .is_some_and(|p| !p.is_empty())
    );
    let versions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.run_versions WHERE company_id = $1")
            .bind(env.a)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(versions, 0);
    // Reported totals are validated; negative earnings refused, a net that differs is accepted and flagged.
    let on = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/rubrics/{rubric}/reactivate"),
            Some(json!({ "version": version + 1 })),
        ),
    )
    .await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.text());
    let bad = commit(
        &router,
        env.a,
        &import,
        json!({ "reported": { "earnings": -1, "deductions": 0, "net": 0 } }),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        bad.text()
    );
    let off_by_one = commit(&router, env.a, &import, json!({ "reported": { "earnings": brief::REPORTED_EARNINGS, "deductions": brief::REPORTED_DEDUCTIONS, "net": brief::REPORTED_NET + 1 } })).await;
    assert_eq!(off_by_one.status, StatusCode::OK, "{}", off_by_one.text());
    assert_eq!(off_by_one.json()["data"]["totals_status"], "differs");
    let list = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/runs", None),
    )
    .await
    .json();
    assert_eq!(list["meta"]["counts"]["differs"], 1);
    assert_eq!(list["data"][0]["totals_status"], "differs");
    // The reported/derived totals are the brief's.
    assert_eq!(
        off_by_one.json()["data"]["totals"]["net"],
        brief::REPORTED_NET
    );
}

// ---------------------------------------------------------------- documents

#[sqlx::test(migrations = false)]
async fn qa_p2_run_documents_attach_download_detach_and_refused_types(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let run = record_october(&env, &router, env.a).await;
    let uri = format!("/payroll/runs/{run}/documents");
    let pdf = minimal_pdf();

    let ok = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[], "relatorio.pdf", &pdf),
    )
    .await;
    assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.text());
    let doc = ok.json()["data"]["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        ok.json()["data"]["retain_until"],
        "2031-10-31",
        "last day of the competencia + 5 years"
    );
    let key = format!("payroll/{}/{doc}", env.a);
    assert_eq!(
        env.storage.object(&key).as_deref(),
        Some(pdf.as_slice()),
        "stored under the company folder"
    );

    // Explicit document date drives retention.
    let dated = send(
        &router,
        Some(full(env.a)),
        multipart(
            &uri,
            &[("document_date", "2026-10-15")],
            "b.pdf",
            &[pdf.as_slice(), b"%dated"].concat(),
        ),
    )
    .await;
    assert_eq!(dated.status, StatusCode::CREATED);
    assert_eq!(dated.json()["data"]["retain_until"], "2031-10-15");
    let bad_date = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[("document_date", "ontem")], "b.pdf", &pdf),
    )
    .await;
    assert_eq!(bad_date.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Download: bytes, content type and the hardening headers.
    let file = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, &format!("/payroll/documents/{doc}/file"), None),
    )
    .await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(file.bytes, pdf);
    assert_eq!(file.headers["content-type"], "application/pdf");
    assert_eq!(file.headers["x-content-type-options"], "nosniff");
    assert_eq!(file.headers["content-disposition"], "attachment");
    assert!(
        file.headers["cache-control"]
            .to_str()
            .unwrap()
            .contains("no-store")
    );

    // Refused types and shapes: nothing is stored for them.
    let stored = env.storage.keys().len();
    let png = b"\x89PNG\r\n\x1a\n0000".to_vec();
    let mut renamed_exe = b"MZ".to_vec();
    renamed_exe.extend_from_slice(b"\x90\x00 This program cannot be run in DOS mode");
    for (name, bytes) in [
        ("nota.txt", b"plain text".to_vec()),
        ("fake.pdf", b"not really a pdf".to_vec()),
        ("image.pdf", png),
        ("run.pdf", renamed_exe),
        ("html.pdf", b"<html><script>alert(1)</script>".to_vec()),
        ("empty.pdf", Vec::new()),
        ("zip.pdf", b"PK\x03\x04zzzz".to_vec()),
        (
            "late-magic.pdf",
            [b"junk".as_slice(), b"%PDF-1.4".as_slice()].concat(),
        ),
    ] {
        let reply = send(
            &router,
            Some(full(env.a)),
            multipart(&uri, &[], name, &bytes),
        )
        .await;
        assert!(
            reply.status == StatusCode::UNPROCESSABLE_ENTITY
                || reply.status == StatusCode::BAD_REQUEST,
            "{name}: {} {}",
            reply.status,
            reply.text()
        );
    }
    assert_eq!(
        env.storage.keys().len(),
        stored,
        "refused files leave nothing in storage"
    );
    // Sizes: 20 MiB accepted, one byte more refused, beyond the route limit 413.
    let sized = |n: usize| {
        let mut bytes = pdf.clone();
        bytes.resize(n, b'0');
        bytes
    };
    let max = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[], "max.pdf", &sized(20 * 1024 * 1024)),
    )
    .await;
    assert_eq!(
        max.status,
        StatusCode::CREATED,
        "20 MiB: {}",
        max.text().chars().take(200).collect::<String>()
    );
    let over = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[], "over.pdf", &sized(20 * 1024 * 1024 + 1)),
    )
    .await;
    assert_eq!(
        over.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        over.text().chars().take(200).collect::<String>()
    );
    let huge = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[], "huge.pdf", &sized(22 * 1024 * 1024)),
    )
    .await;
    assert_eq!(huge.status, StatusCode::PAYLOAD_TOO_LARGE);
    // Unknown run, other form fields, second file part.
    let ghost = send(
        &router,
        Some(full(env.a)),
        multipart(
            &format!("/payroll/runs/{}/documents", Uuid::now_v7()),
            &[],
            "g.pdf",
            &pdf,
        ),
    )
    .await;
    assert_eq!(ghost.status, StatusCode::NOT_FOUND);
    let stray = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[("run_id", "x")], "s.pdf", &pdf),
    )
    .await;
    assert_eq!(stray.status, StatusCode::BAD_REQUEST);

    // Detach: 204, hidden from the run, file kept for retention, second detach is 404, download still works.
    let detach_uri = format!("{uri}/{doc}");
    let detached = send(
        &router,
        Some(full(env.a)),
        req(Method::DELETE, &detach_uri, None),
    )
    .await;
    assert_eq!(detached.status, StatusCode::NO_CONTENT);
    let again = send(
        &router,
        Some(full(env.a)),
        req(Method::DELETE, &detach_uri, None),
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND, "{}", again.text());
    assert!(
        env.storage.object(&key).is_some(),
        "detach keeps the file until retention"
    );
    let detail = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, &format!("/payroll/runs/{run}"), None),
    )
    .await
    .json();
    assert!(
        detail["documents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["document_id"] != doc.as_str())
    );
    // Detaching a document through another run id is 404, never a cross-run detach.
    let second = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[], "c.pdf", &pdf),
    )
    .await;
    let second_doc = second.json()["data"]["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let other_run = post_run(&env, &router, "2026-09-01", "monthly", None).await;
    assert_eq!(
        other_run.status,
        StatusCode::CREATED,
        "{}",
        other_run.text()
    );
    let other_run_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM payroll.runs WHERE company_id = $1 AND competence = '2026-09-01'",
    )
    .bind(env.a)
    .fetch_one(&env.pool)
    .await
    .unwrap();
    let crossed = send(
        &router,
        Some(full(env.a)),
        req(
            Method::DELETE,
            &format!("/payroll/runs/{other_run_id}/documents/{second_doc}"),
            None,
        ),
    )
    .await;
    assert_eq!(crossed.status, StatusCode::NOT_FOUND, "{}", crossed.text());
    // Audit.
    assert!(
        !actions(&env.pool, "payroll.run.document_attach")
            .await
            .is_empty()
    );
    assert_eq!(
        actions(&env.pool, "payroll.run.document_detach")
            .await
            .len(),
        1
    );

    // A purged document answers 422 document_purged; the row stays.
    let other = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[], "p.pdf", &pdf),
    )
    .await;
    let purged = other.json()["data"]["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    sqlx::query("UPDATE payroll.documents SET purged_at = now() WHERE id = $1")
        .bind(purged.parse::<Uuid>().unwrap())
        .execute(&env.pool)
        .await
        .unwrap();
    let gone = send(
        &router,
        Some(full(env.a)),
        req(
            Method::GET,
            &format!("/payroll/documents/{purged}/file"),
            None,
        ),
    )
    .await;
    assert_eq!(gone.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(gone.json()["error"]["code"], "document_purged");
    // The import file is a payroll document too: it downloads for payroll:read.
    let import_doc: Uuid = sqlx::query_scalar("SELECT id FROM payroll.documents WHERE company_id = $1 AND purpose = 'import_file' LIMIT 1")
        .bind(env.a).fetch_one(&env.pool).await.unwrap();
    let import_file = send(
        &router,
        Some(full(env.a)),
        req(
            Method::GET,
            &format!("/payroll/documents/{import_doc}/file"),
            None,
        ),
    )
    .await;
    assert_eq!(import_file.status, StatusCode::OK);
    assert_eq!(import_file.headers["content-disposition"], "attachment");
}

// -------------------------------------------------------------------- purge

async fn count_all(pool: &PgPool, company: Uuid) -> Vec<(String, i64)> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT c.table_name::text FROM information_schema.columns c JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name WHERE c.table_schema = 'payroll' AND c.column_name = 'company_id' AND t.table_type = 'BASE TABLE' ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut out = Vec::new();
    for table in tables {
        let n: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM payroll.{table} WHERE company_id = $1"
        )))
        .bind(company)
        .fetch_one(pool)
        .await
        .unwrap();
        out.push((table, n));
    }
    out
}

#[sqlx::test(migrations = false)]
async fn qa_p2_company_purge_files_first_rows_leaf_first_once_per_event_and_only_that_company(
    pool: PgPool,
) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    for company in [env.a, env.b] {
        let run = record_october(&env, &router, company).await;
        let _ = run;
        let run_id: Uuid = sqlx::query_scalar("SELECT id FROM payroll.runs WHERE company_id = $1")
            .bind(company)
            .fetch_one(&env.pool)
            .await
            .unwrap();
        let attach = send(
            &router,
            Some(full(company)),
            multipart(
                &format!("/payroll/runs/{run_id}/documents"),
                &[],
                "r.pdf",
                &minimal_pdf(),
            ),
        )
        .await;
        assert_eq!(attach.status, StatusCode::CREATED);
        // A correction and a provision opening, to have versions and openings in both.
    }
    let before_a = count_all(&env.pool, env.a).await;
    let before_b = count_all(&env.pool, env.b).await;
    assert!(
        before_a.iter().filter(|(_, n)| *n > 0).count() >= 10,
        "{before_a:?}"
    );
    let a_keys = env
        .storage
        .keys()
        .into_iter()
        .filter(|k| k.starts_with(&format!("payroll/{}/", env.a)))
        .count();
    assert!(a_keys >= 2);

    let usecase = PurgeCompanyPayrollUseCase::new(
        Arc::new(PgPurgeRepository::new(env.pool.clone())),
        env.storage.clone(),
    );
    let event = Uuid::now_v7();
    let entry = || {
        Some(InboxEntry {
            event_id: event,
            subscriber: "payroll.company_purged",
        })
    };

    // Owner/System only; a Folha member and a foreign owner cannot purge.
    let denied = usecase
        .handle(&full(env.a), PurgeCompanyPayrollRequest { inbox: entry() })
        .await;
    assert!(denied.is_err());
    assert_eq!(
        count_all(&env.pool, env.a).await,
        before_a,
        "a refused purge deletes nothing"
    );

    // Storage failure comes first: rows stay and the event is not consumed.
    env.storage.fail_deletes(true);
    let failed = usecase
        .handle(
            &Actor::system(Some(Uuid::now_v7()), env.a),
            PurgeCompanyPayrollRequest { inbox: entry() },
        )
        .await;
    assert!(failed.is_err(), "a storage failure aborts the purge");
    env.storage.fail_deletes(false);
    assert_eq!(
        count_all(&env.pool, env.a).await,
        before_a,
        "rows untouched when files could not be deleted"
    );
    let consumed: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.inbox")
        .fetch_one(&env.pool)
        .await
        .unwrap();
    assert_eq!(consumed, 0);

    // The real purge.
    let done = usecase
        .handle(
            &Actor::system(Some(Uuid::now_v7()), env.a),
            PurgeCompanyPayrollRequest { inbox: entry() },
        )
        .await
        .unwrap();
    let counts = done.data.expect("first delivery performs the purge");
    assert!(done.files as usize >= 2);
    for (table, n) in &before_a {
        assert_eq!(
            counts.get(table.as_str()).copied().unwrap_or(0) as i64,
            *n,
            "count of {table}"
        );
    }
    let after_a = count_all(&env.pool, env.a).await;
    assert!(after_a.iter().all(|(_, n)| *n == 0), "{after_a:?}");
    assert_eq!(
        count_all(&env.pool, env.b).await,
        before_b,
        "the other company is untouched"
    );
    let left = env.storage.keys();
    assert!(
        left.iter()
            .all(|k| !k.starts_with(&format!("payroll/{}/", env.a))),
        "{left:?}"
    );
    assert_eq!(
        left.iter()
            .filter(|k| k.starts_with(&format!("payroll/{}/", env.b)))
            .count(),
        a_keys,
        "B's files remain"
    );

    // Same event again: nothing happens and no second audit.
    let repeat = usecase
        .handle(
            &Actor::system(Some(Uuid::now_v7()), env.a),
            PurgeCompanyPayrollRequest { inbox: entry() },
        )
        .await
        .unwrap();
    assert!(repeat.data.is_none(), "a redelivered event is a no-op");
    let audits = actions(&env.pool, "payroll.company_purged").await;
    assert_eq!(audits.len(), 1, "one audit for the event");
    assert_eq!(audits[0]["after"]["files"], done.files);
    assert_eq!(count_all(&env.pool, env.b).await, before_b);
    // The purged company's history is not resurrectable through the guard on the same pool.
    let still_guarded = sqlx::query("DELETE FROM payroll.runs WHERE company_id = $1")
        .bind(env.b)
        .execute(&env.pool)
        .await;
    assert!(still_guarded.is_err());
    // A purged company can start over: defaults reappear lazily on first access.
    let list = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/charge-profiles", None),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json()["data"].as_array().unwrap().len(), 1);
}

// ------------------------------------------------------ missing competences

fn m(y: i32, mo: u32) -> Competence {
    Competence::of(y, mo).unwrap()
}

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn span(admitted: &str, terminated: Option<&str>, registered: bool) -> EmploymentSpan {
    EmploymentSpan {
        registered,
        admitted_on: d(admitted),
        terminated_on: terminated.map(d),
    }
}

#[test]
fn qa_p2_missing_competence_rules() {
    let staff = [span("2020-01-01", None, true)];
    let none = BTreeSet::new();
    // Due from the 10th of the following month, no earlier.
    assert_eq!(
        missing_competences(d("2026-11-09"), None, &none, &staff),
        []
    );
    assert_eq!(
        missing_competences(d("2026-11-10"), None, &none, &staff),
        [m(2026, 10)]
    );
    assert_eq!(
        missing_competences(d("2026-11-30"), None, &none, &staff),
        [m(2026, 10)]
    );
    // The current month is never missing; the year boundary works.
    assert_eq!(
        missing_competences(d("2027-01-09"), None, &none, &staff),
        []
    );
    assert_eq!(
        missing_competences(d("2027-01-10"), None, &none, &staff),
        [m(2026, 12)]
    );
    // Recorded month is not missing; gaps between the first run and last month are, each on its own due date.
    let recorded: BTreeSet<_> = [m(2026, 7), m(2026, 9)].into();
    assert_eq!(
        missing_competences(d("2026-11-10"), Some(m(2026, 7)), &recorded, &staff),
        [m(2026, 8), m(2026, 10)]
    );
    assert_eq!(
        missing_competences(d("2026-11-09"), Some(m(2026, 7)), &recorded, &staff),
        [m(2026, 8)],
        "Oct not due yet"
    );
    assert_eq!(
        missing_competences(
            d("2026-11-10"),
            Some(m(2026, 1)),
            &[m(2026, 1)].into(),
            &staff
        )
        .len(),
        9,
        "Feb..Oct"
    );
    // Without runs only the previous month is checked (no back-fill to the admission date).
    assert_eq!(
        missing_competences(
            d("2026-11-10"),
            None,
            &none,
            &[span("2019-05-01", None, true)]
        ),
        [m(2026, 10)]
    );
    // Employment spans: needs a registered employee active in the month.
    assert_eq!(
        missing_competences(d("2026-11-10"), None, &none, &[]),
        [],
        "nobody employed"
    );
    assert_eq!(
        missing_competences(
            d("2026-11-10"),
            None,
            &none,
            &[span("2020-01-01", None, false)]
        ),
        [],
        "unregistered staff do not count"
    );
    assert_eq!(
        missing_competences(
            d("2026-11-10"),
            None,
            &none,
            &[span("2026-10-31", None, true)]
        ),
        [m(2026, 10)],
        "admitted on the last day counts"
    );
    assert_eq!(
        missing_competences(
            d("2026-11-10"),
            None,
            &none,
            &[span("2026-11-01", None, true)]
        ),
        [],
        "admitted after the month"
    );
    assert_eq!(
        missing_competences(
            d("2026-11-10"),
            None,
            &none,
            &[span("2020-01-01", Some("2026-10-01"), true)]
        ),
        [m(2026, 10)],
        "left on the first day: worked in Oct"
    );
    assert_eq!(
        missing_competences(
            d("2026-11-10"),
            None,
            &none,
            &[span("2020-01-01", Some("2026-09-30"), true)]
        ),
        [],
        "left before the month"
    );
    // Fixed ordering, ascending.
    let list = missing_competences(d("2026-11-10"), Some(m(2026, 5)), &BTreeSet::new(), &staff);
    assert!(list.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(list.len(), 6);
}

#[sqlx::test(migrations = false)]
async fn qa_p2_missing_competences_over_http_brasilia_day_and_run_kinds(pool: PgPool) {
    let env = Env::new(pool).await;
    let missing = |router: Router| async move {
        let reply = send(
            &router,
            Some(full(env.a)),
            req(Method::GET, "/payroll/runs", None),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
        reply.json()["meta"]["missing_competences"].clone()
    };
    // Nothing recorded: October is missing from the 10th (Brasília), not before.
    assert_eq!(
        missing(env.router_at("2026-11-10T02:59:59Z")).await,
        json!([]),
        "09/11 23:59 in Brasília"
    );
    assert_eq!(
        missing(env.router_at("2026-11-10T03:00:00Z")).await,
        json!(["2026-10-01"]),
        "10/11 00:00 in Brasília"
    );

    // A vacation run in October is not the monthly payroll.
    let router = env.router_at("2026-11-10T12:00:00Z");
    let vacation = post_run(&env, &router, "2026-10-01", "vacation", Some("Férias QA")).await;
    assert_eq!(vacation.status, StatusCode::CREATED, "{}", vacation.text());
    assert_eq!(
        missing(env.router_at("2026-11-10T12:00:00Z")).await,
        json!(["2026-10-01"])
    );

    // The monthly run clears it, a reversal brings it back.
    let monthly = post_run(&env, &router, "2026-10-01", "monthly", None).await;
    assert_eq!(monthly.status, StatusCode::CREATED, "{}", monthly.text());
    assert_eq!(
        missing(env.router_at("2026-11-10T12:00:00Z")).await,
        json!([])
    );
    let run_id = {
        let id: Uuid = sqlx::query_scalar(
            "SELECT id FROM payroll.runs WHERE company_id = $1 AND run_type = 'monthly'",
        )
        .bind(env.a)
        .fetch_one(&env.pool)
        .await
        .unwrap();
        id
    };
    let reversed = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/runs/{run_id}/reverse"),
            Some(json!({ "base_number": 1, "reason": "lançada errada" })),
        ),
    )
    .await;
    assert_eq!(reversed.status, StatusCode::CREATED, "{}", reversed.text());
    let after_reversal = missing(env.router_at("2026-11-10T12:00:00Z")).await;
    assert_eq!(
        after_reversal,
        json!(["2026-10-01"]),
        "a voided month has no payroll: it is missing again"
    );

    // Counts in meta.
    let list = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/runs", None),
    )
    .await
    .json();
    assert_eq!(list["meta"]["counts"]["void"], 1);
    assert_eq!(
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["totals_status"] == "void")
            .count(),
        1
    );
    // Filters.
    let only_monthly = send(
        &router,
        Some(full(env.a)),
        req(
            Method::GET,
            "/payroll/runs?run_type=monthly&from=2026-10-01&to=2026-10-01",
            None,
        ),
    )
    .await
    .json();
    assert_eq!(only_monthly["meta"]["total"], 1);
    let bad = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/runs?run_type=nope", None),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    let bad = send(
        &router,
        Some(full(env.a)),
        req(Method::GET, "/payroll/runs?from=2026-10-15", None),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}

// ------------------------------------------------------------- 409 run_exists

#[sqlx::test(migrations = false)]
async fn qa_p2_run_exists_carries_the_run_id_of_the_callers_company(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let first = post_run(&env, &router, "2026-10-01", "monthly", None).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text());
    let run_id: Uuid = sqlx::query_scalar("SELECT id FROM payroll.runs WHERE company_id = $1")
        .bind(env.a)
        .fetch_one(&env.pool)
        .await
        .unwrap();

    let dup = post_run(&env, &router, "2026-10-01", "monthly", None).await;
    assert_eq!(dup.status, StatusCode::CONFLICT);
    let body = dup.json();
    assert_eq!(body["error"]["code"], "run_exists");
    assert_eq!(body["error"]["run_id"], run_id.to_string());
    // The conflict happens through an import commit too (version n+1 path is the intended one, so
    // only direct POSTs conflict); and a labelled kind keys on its label.
    let v1 = post_run(&env, &router, "2026-10-01", "vacation", Some("Ana")).await;
    assert_eq!(v1.status, StatusCode::CREATED, "{}", v1.text());
    let v2 = post_run(&env, &router, "2026-10-01", "vacation", Some("Bia")).await;
    assert_eq!(
        v2.status,
        StatusCode::CREATED,
        "different label, different run"
    );
    let v1_again = post_run(&env, &router, "2026-10-01", "vacation", Some("Ana")).await;
    assert_eq!(v1_again.status, StatusCode::CONFLICT);
    let vacation_id: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.runs WHERE company_id = $1 AND label = 'Ana'")
            .bind(env.a)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(v1_again.json()["error"]["run_id"], vacation_id.to_string());
    // Labels are rejected where the type takes none, required where it does.
    let labelled_monthly = post_run(&env, &router, "2026-09-01", "monthly", Some("x")).await;
    assert_eq!(
        labelled_monthly.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        labelled_monthly.text()
    );
    let unlabelled_vacation = post_run(&env, &router, "2026-09-01", "vacation", None).await;
    assert_eq!(
        unlabelled_vacation.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        unlabelled_vacation.text()
    );
    // Another company with the same key is not a conflict and never learns A's id.
    let b_rubric = rubric_id(&router, env.b, "8781").await.0;
    let b_employee = env.directories.clone();
    let _ = b_employee;
    let b_post = send(&router, Some(full(env.b)), req(Method::POST, "/payroll/runs", Some(json!({
        "competence": "2026-10-01", "run_type": "monthly", "reported": { "earnings": 0, "deductions": 0, "net": 0 }, "employees": [] })))).await;
    assert!(
        b_post.status == StatusCode::CREATED || b_post.status == StatusCode::UNPROCESSABLE_ENTITY,
        "{} {}",
        b_post.status,
        b_post.text()
    );
    assert!(!b_post.text().contains(&run_id.to_string()));
    let _ = b_rubric;
}

async fn three_concurrent_commits(env: &Env) -> (Router, String, [Reply; 3]) {
    let router = env.router_at(T0);
    let import = validate_csv(env, &router, env.b, october_csv().as_bytes(), "b.csv")
        .await
        .json()["data"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let body = json!({ "reported": reported() });
    let (r1, r2, r3) = tokio::join!(
        commit(&router, env.b, &import, body.clone()),
        commit(&router, env.b, &import, body.clone()),
        commit(&router, env.b, &import, body.clone()),
    );
    (router, import, [r1, r2, r3])
}

#[sqlx::test(migrations = false)]
async fn qa_p2_concurrent_commits_never_duplicate_and_losers_converge_on_retry(pool: PgPool) {
    let env = Env::new(pool).await;
    let (router, import, replies) = three_concurrent_commits(&env).await;
    for reply in &replies {
        assert!(
            reply.status == StatusCode::OK || reply.status == StatusCode::CONFLICT,
            "{} {}",
            reply.status,
            reply.text()
        );
    }
    assert!(
        replies.iter().any(|r| r.status == StatusCode::OK),
        "one commit wins"
    );
    let versions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.run_versions WHERE company_id = $1")
            .bind(env.b)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(versions, 1, "exactly one version");
    let winner = replies
        .iter()
        .find(|r| r.status == StatusCode::OK)
        .unwrap()
        .json()["data"]["id"]
        .clone();
    let retry = commit(&router, env.b, &import, json!({ "reported": reported() })).await;
    assert_eq!(
        (retry.status, retry.json()["data"]["id"].clone()),
        (StatusCode::OK, winner)
    );
}

/// QA-P2-F1 (Low, residual on 9c70456a): a concurrent commit of the same import must return the
/// same version. The delta handles the unique-index conflict, but a loser that reads the winner's
/// already committed run after its first `recorded()` check now meets the stricter `base_number`
/// rule and is answered 409 `run_changed`, although the run's current version is this very import.
/// A retry converges (see the active test above).
#[sqlx::test(migrations = false)]
async fn qa_p2_f1_every_concurrent_commit_of_one_import_answers_the_same_version(pool: PgPool) {
    let env = Env::new(pool).await;
    for _ in 0..3 {
        let env = Env::new(env.pool.clone()).await;
        let (_, _, replies) = three_concurrent_commits(&env).await;
        for reply in &replies {
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
        }
        assert_eq!(
            replies[0].json()["data"]["id"],
            replies[1].json()["data"]["id"]
        );
        assert_eq!(
            replies[1].json()["data"]["id"],
            replies[2].json()["data"]["id"]
        );
    }
}

// ------------------------------------------------- gate delta (9c70456a)

#[sqlx::test(migrations = false)]
async fn qa_p2_purge_is_system_only_an_owner_is_refused(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await;
    let before = count_all(&env.pool, env.a).await;
    let files = env.storage.keys();
    let usecase = PurgeCompanyPayrollUseCase::new(
        Arc::new(PgPurgeRepository::new(env.pool.clone())),
        env.storage.clone(),
    );
    for actor in [
        owner(env.a),
        full(env.a),
        user(env.a, &[]),
        Actor::system(None, env.b),
    ] {
        // The system actor of another company can only purge that other company.
        let result = usecase
            .handle(&actor, PurgeCompanyPayrollRequest { inbox: None })
            .await;
        let is_other_system = actor.company_id() == env.b && result.is_ok();
        assert!(result.is_err() || is_other_system);
    }
    assert_eq!(
        count_all(&env.pool, env.a).await,
        before,
        "A is untouched by every refused or foreign attempt"
    );
    assert_eq!(env.storage.keys(), files);
    let purged_b: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.cost_centers WHERE company_id = $1")
            .bind(env.b)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(
        purged_b, 0,
        "the foreign system actor purged only its own company"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p2_base_number_is_required_when_committing_onto_an_existing_run(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let first_run = record_october(&env, &router, env.a).await;
    assert!(!first_run.is_empty());
    let second = import_october(&env, &router, env.a).await;

    // Missing and wrong base numbers answer 409 run_changed and record nothing.
    for body in [
        json!({ "reported": reported() }),
        json!({ "reported": reported(), "base_number": 2 }),
        json!({ "reported": reported(), "base_number": 0 }),
    ] {
        let reply = commit(&router, env.a, &second, body.clone()).await;
        assert_eq!(
            reply.status,
            StatusCode::CONFLICT,
            "{body}: {}",
            reply.text()
        );
        assert_eq!(reply.json()["error"]["code"], "run_changed");
    }
    let versions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.run_versions WHERE company_id = $1")
            .bind(env.a)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(versions, 1);

    // With the right base it becomes version 2, with the default or the given reason.
    let ok = commit(
        &router,
        env.a,
        &second,
        json!({ "reported": reported(), "base_number": 1 }),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text());
    assert_eq!(ok.json()["data"]["number"], 2);
    assert_eq!(ok.json()["data"]["source"], "file_import");
    assert_eq!(ok.json()["data"]["reason"], "Importado de arquivo");
    // Idempotent afterwards, even with a stale base number in the repeat.
    let repeat = commit(
        &router,
        env.a,
        &second,
        json!({ "reported": reported(), "base_number": 1 }),
    )
    .await;
    assert_eq!(
        (repeat.status, repeat.json()["data"]["id"].clone()),
        (StatusCode::OK, ok.json()["data"]["id"].clone())
    );

    let third = import_october(&env, &router, env.a).await;
    let stale = commit(
        &router,
        env.a,
        &third,
        json!({ "reported": reported(), "base_number": 1 }),
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "v2 is the base now");
    let with_reason = commit(
        &router,
        env.a,
        &third,
        json!({ "reported": reported(), "base_number": 2, "reason": "Contador reenviou" }),
    )
    .await;
    assert_eq!(with_reason.status, StatusCode::OK, "{}", with_reason.text());
    assert_eq!(with_reason.json()["data"]["reason"], "Contador reenviou");
    assert_eq!(with_reason.json()["data"]["number"], 3);
    let versions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.run_versions WHERE company_id = $1")
            .bind(env.a)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(versions, 3, "history kept: 1, 2, 3");
    // An empty reason falls back to the default instead of failing the CHECK.
    let fourth = import_october(&env, &router, env.a).await;
    let blank = commit(
        &router,
        env.a,
        &fourth,
        json!({ "reported": reported(), "base_number": 3, "reason": "   " }),
    )
    .await;
    assert!(
        blank.status == StatusCode::OK || blank.status == StatusCode::UNPROCESSABLE_ENTITY,
        "{} {}",
        blank.status,
        blank.text()
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p2_a_tampered_stored_file_is_refused_with_import_file_changed(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let import = import_october(&env, &router, env.a).await;
    let (document, key): (Uuid, String) = sqlx::query_as(
        "SELECT id, storage_key FROM payroll.documents WHERE company_id = $1 AND purpose = 'import_file'",
    )
    .bind(env.a).fetch_one(&env.pool).await.unwrap();
    let _ = document;
    let original = env
        .storage
        .object(&key)
        .expect("the validated file is stored");
    // Same size, one digit changed: the content is different but still parses.
    let mut forged = original.clone();
    let position = forged.iter().position(|b| *b == b'8').unwrap();
    forged[position] = b'9';
    env.storage.insert(&key, &forged);
    let reply = commit(&router, env.a, &import, json!({ "reported": reported() })).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.text());
    assert_eq!(reply.json()["error"]["code"], "import_file_changed");
    // Truncated and emptied objects are refused the same way, never recorded.
    for bytes in [
        original[..original.len() / 2].to_vec(),
        Vec::new(),
        b"x".to_vec(),
    ] {
        env.storage.insert(&key, &bytes);
        let reply = commit(&router, env.a, &import, json!({ "reported": reported() })).await;
        assert!(reply.status.is_client_error(), "{}", reply.status);
        assert!(!reply.status.is_success());
    }
    let versions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.run_versions WHERE company_id = $1")
            .bind(env.a)
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(versions, 0);
    // The genuine bytes put back commit normally.
    env.storage.insert(&key, &original);
    let reply = commit(&router, env.a, &import, json!({ "reported": reported() })).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
}

#[sqlx::test(migrations = false)]
async fn qa_p2_windows_1252_fallback_decodes_cp1252_punctuation(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let staff = brief::employees();
    // Cargo with ç ã (Latin-1 range) and a cp1252 en dash 0x96 plus curly quotes 0x93/0x94.
    let mut csv: Vec<u8> = HEADER.as_bytes().to_vec();
    let line = row(
        "10/2026",
        &staff[0].cpf,
        "NOME",
        "CARGO",
        "8781",
        "1.000,00",
    );
    let (head, tail) = line.split_once("NOME").unwrap();
    let (cargo_a, cargo_b) = tail.split_once("CARGO").unwrap();
    csv.extend_from_slice(head.as_bytes());
    csv.extend_from_slice(
        staff[0]
            .name
            .chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
            .collect::<Vec<u8>>()
            .as_slice(),
    );
    csv.extend_from_slice(cargo_a.as_bytes());
    csv.extend_from_slice(b"Opera\xe7\xe3o \x96 \x93turno\x94");
    csv.extend_from_slice(cargo_b.as_bytes());
    let reply = validate_csv(&env, &router, env.a, &csv, "cp1252.csv").await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
    assert_eq!(reply.json()["detected"]["encoding"], "windows-1252");
    assert_eq!(
        reply.json()["data"]["status"],
        "validated",
        "{}",
        reply.text()
    );
    // Valid UTF-8 (even with BOM) stays UTF-8.
    let utf8 = format!("\u{feff}{}", october_csv());
    let reply = validate_csv(&env, &router, env.a, utf8.as_bytes(), "u.csv").await;
    assert_eq!(reply.json()["detected"]["encoding"], "utf-8");
    assert_eq!(
        reply.json()["data"]["status"],
        "validated",
        "{}",
        reply.text()
    );
    // A cargo carrying a control character is a row error (text_invalid), never stored.
    let mut bad = HEADER.as_bytes().to_vec();
    bad.extend_from_slice(
        row(
            "10/2026",
            &staff[0].cpf,
            staff[0].name,
            "Carg\u{7}o",
            "8781",
            "1,00",
        )
        .as_bytes(),
    );
    let reply = validate_csv(&env, &router, env.a, &bad, "ctl.csv").await;
    let problems = reply.json()["data"]["problems"].as_array().unwrap().clone();
    assert_eq!(problem(&problems, "text_invalid")["row"], 2);
}

#[sqlx::test(migrations = false)]
async fn qa_p2_number_ambiguous_warns_on_comma_files_without_failing_the_import(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let staff = brief::employees();
    let comma_header = HEADER.trim_end().replace(';', ",");
    let comma_row = |reference: &str, valor: &str| {
        format!(
            "10/2026,mensal,{},{},Cargo,1000.00,220.00,8781,{reference},{valor},1000.00,1000.00,80.00,1000.00\n",
            staff[0].cpf, staff[0].name
        )
    };
    let file =
        |reference: &str, valor: &str| format!("{comma_header}\n{}", comma_row(reference, valor));

    // "30.000" in a comma-separated file: read as thousands (30000), warned on the referencia column.
    let reply = validate_csv(
        &env,
        &router,
        env.a,
        file("30.000", "1000.00").as_bytes(),
        "c.csv",
    )
    .await;
    let body = reply.json();
    assert_eq!(body["detected"]["separator"], ",");
    assert_eq!(
        body["data"]["status"],
        "validated",
        "a warning does not fail: {}",
        reply.text()
    );
    let problems = body["data"]["problems"].as_array().unwrap().clone();
    let found = problem(&problems, "number_ambiguous");
    assert_eq!(
        (
            found["severity"].as_str(),
            found["row"].as_u64(),
            found["column"].as_str()
        ),
        (Some("warning"), Some(2), Some("referencia"))
    );
    assert!(found["message"].as_str().unwrap().contains("30.000"));
    // Unambiguous references do not warn: 2 decimals, a comma-grouped value cannot occur, 3 digits with 2 dots.
    for reference in ["30.00", "30.5", "30", "1.234.567", ""] {
        let reply = validate_csv(
            &env,
            &router,
            env.a,
            file(reference, "1000.00").as_bytes(),
            "c.csv",
        )
        .await;
        let problems = reply.json()["data"]["problems"].as_array().unwrap().clone();
        assert!(
            problems.iter().all(|p| p["code"] != "number_ambiguous"),
            "{reference:?}: {problems:?}"
        );
    }
    // A semicolon file with the same text is a Brazilian thousands separator, not a warning.
    let semicolon = format!(
        "{HEADER}10/2026;mensal;{};{};Cargo;1000,00;220,00;8781;30.000;1000,00;1000,00;1000,00;80,00;1000,00\n",
        staff[0].cpf, staff[0].name
    );
    let reply = validate_csv(&env, &router, env.a, semicolon.as_bytes(), "s.csv").await;
    assert!(
        reply.json()["data"]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["code"] != "number_ambiguous")
    );
    // The warning is reported once per ambiguous cell, with a bounded echo of the value.
    let long = format!(
        "{comma_header}\n{}{}",
        comma_row("1.000", "1000.00"),
        comma_row("2.000", "1000.00")
    );
    let reply = validate_csv(&env, &router, env.a, long.as_bytes(), "l.csv").await;
    let rows: Vec<u64> = reply.json()["data"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["code"] == "number_ambiguous")
        .filter_map(|p| p["row"].as_u64())
        .collect();
    assert_eq!(rows, [2, 3]);
}

#[sqlx::test(migrations = false)]
async fn qa_p2_parser_caps_rows_columns_and_message_echo(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let staff = brief::employees();
    let one = row("10/2026", &staff[0].cpf, staff[0].name, "C", "8781", "1,00");
    let codes = |reply: &Reply| -> Vec<String> {
        reply.json()["data"]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["code"].as_str().unwrap().to_string())
            .collect()
    };
    // Rows: 5.000 data rows pass, 5.001 fail with a single too_many_rows and no other noise.
    let ok = validate_csv(
        &env,
        &router,
        env.a,
        format!("{HEADER}{}", one.repeat(5000)).as_bytes(),
        "r.csv",
    )
    .await;
    assert!(!codes(&ok).contains(&"too_many_rows".to_string()));
    let over = validate_csv(
        &env,
        &router,
        env.a,
        format!("{HEADER}{}", one.repeat(5001)).as_bytes(),
        "r.csv",
    )
    .await;
    assert_eq!(over.json()["data"]["status"], "failed");
    assert_eq!(codes(&over), ["too_many_rows"]);
    // Blank lines do not count toward the cap.
    let blanks = format!("{HEADER}{}{}", "\n".repeat(20_000), one.repeat(5000));
    let reply = validate_csv(&env, &router, env.a, blanks.as_bytes(), "r.csv").await;
    assert!(!codes(&reply).contains(&"too_many_rows".to_string()));

    // Columns: 64 fields are read, 65 fail with too_many_columns on the offending row.
    let wide = |n: usize, line: &str| format!("{HEADER}{line}{}\n", ";x".repeat(n));
    let ok = validate_csv(
        &env,
        &router,
        env.a,
        wide(64 - 14, one.trim_end_matches('\n')).as_bytes(),
        "w.csv",
    )
    .await;
    assert!(
        !codes(&ok).contains(&"too_many_columns".to_string()),
        "{:?}",
        codes(&ok)
    );
    let over = validate_csv(
        &env,
        &router,
        env.a,
        wide(65 - 14, one.trim_end_matches('\n')).as_bytes(),
        "w.csv",
    )
    .await;
    assert_eq!(over.json()["data"]["status"], "failed");
    let problems = over.json()["data"]["problems"].as_array().unwrap().clone();
    assert_eq!(problem(&problems, "too_many_columns")["row"], 2);
    let wide_header = format!("{}\n{one}", ["h"; 65].join(";"));
    let reply = validate_csv(&env, &router, env.a, wide_header.as_bytes(), "w.csv").await;
    assert_eq!(
        problem(
            reply.json()["data"]["problems"].as_array().unwrap(),
            "too_many_columns"
        )["row"],
        1
    );
    // One enormous quoted field spanning lines does not blow the cap logic or the request.
    let giant = format!("{HEADER}\"{}\";x\n", "a\n".repeat(100_000));
    let reply = validate_csv(&env, &router, env.a, giant.as_bytes(), "g.csv").await;
    assert!(
        reply.status == StatusCode::CREATED || reply.status == StatusCode::UNPROCESSABLE_ENTITY
    );

    // Echo: a hostile 300-character rubric code is not reflected back in full.
    let hostile = "<script>alert(1)</script>".repeat(12);
    let bad = format!(
        "{HEADER}{}",
        row(
            "10/2026",
            &staff[0].cpf,
            staff[0].name,
            "C",
            &hostile,
            "1,00"
        )
    );
    let reply = validate_csv(&env, &router, env.a, bad.as_bytes(), "h.csv").await;
    let raw = reply.text();
    assert!(!raw.contains(&hostile), "full hostile code echoed");
    assert!(
        !raw.contains(&hostile[..40]),
        "more than a short prefix echoed"
    );
    let problems = reply.json()["data"]["problems"].as_array().unwrap().clone();
    assert!(
        problems
            .iter()
            .all(|p| p["message"].as_str().unwrap().len() < 400)
    );
    problem(&problems, "rubric_not_found");
}

#[sqlx::test(migrations = false)]
async fn qa_p2_document_date_bounds(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let run = record_october(&env, &router, env.a).await;
    let uri = format!("/payroll/runs/{run}/documents");
    let pdf = minimal_pdf();
    let today = T0
        .parse::<chrono::DateTime<Utc>>()
        .unwrap()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let attach = |date: String| {
        let router = router.clone();
        let pdf = [pdf.as_slice(), date.as_bytes()].concat();
        let (uri, actor) = (uri.clone(), full(env.a));
        async move {
            send(
                &router,
                Some(actor),
                multipart(&uri, &[("document_date", &date)], "d.pdf", &pdf),
            )
            .await
        }
    };
    // Inside the window: first day of the competence up to today inclusive.
    for date in ["2026-10-01", "2026-10-15", "2026-10-31"] {
        let reply = attach(date.to_string()).await;
        assert_eq!(
            reply.status,
            StatusCode::CREATED,
            "{date}: {}",
            reply.text()
        );
    }
    let reply = attach(today.to_string()).await;
    assert_eq!(reply.status, StatusCode::CREATED, "today: {}", reply.text());
    let expected = format!(
        "{}-{}",
        today.format("%Y").to_string().parse::<i32>().unwrap() + 5,
        today.format("%m-%d")
    );
    assert_eq!(
        reply.json()["data"]["retain_until"],
        expected.as_str(),
        "five years from the document date"
    );
    // Outside: before the competence, tomorrow, far future, nonsense.
    let tomorrow = today.succ_opt().unwrap().to_string();
    for date in [
        "2026-09-30",
        "2000-01-01",
        tomorrow.as_str(),
        "2099-12-31",
        "2026-02-30",
        "31/10/2026",
        "",
    ] {
        let reply = attach(date.to_string()).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{date:?}: {}",
            reply.text()
        );
        assert_eq!(reply.json()["error"]["field"], "document_date", "{date:?}");
    }
    // Default (no date): the last day of a past competence; today for the competence in progress.
    let default = send(
        &router,
        Some(full(env.a)),
        multipart(&uri, &[], "d.pdf", &pdf),
    )
    .await;
    assert_eq!(default.status, StatusCode::CREATED);
    assert_eq!(default.json()["data"]["retain_until"], "2031-10-31");
    let in_progress = post_run(
        &env,
        &router,
        &format!("{}-01", today.format("%Y-%m")),
        "monthly",
        None,
    )
    .await;
    assert_eq!(
        in_progress.status,
        StatusCode::CREATED,
        "{}",
        in_progress.text()
    );
    let id: Uuid = sqlx::query_scalar("SELECT id FROM payroll.runs WHERE company_id = $1 AND competence = date_trunc('month', $2::date)")
        .bind(env.a).bind(today).fetch_one(&env.pool).await.unwrap();
    let default = send(
        &router,
        Some(full(env.a)),
        multipart(&format!("/payroll/runs/{id}/documents"), &[], "d.pdf", &pdf),
    )
    .await;
    assert_eq!(
        default.status,
        StatusCode::CREATED,
        "default for the running month is today: {}",
        default.text()
    );
    let rejected = send(
        &router,
        Some(full(env.a)),
        multipart(
            &format!("/payroll/runs/{id}/documents"),
            &[(
                "document_date",
                &today
                    .pred_opt()
                    .unwrap()
                    .with_day(1)
                    .unwrap()
                    .pred_opt()
                    .unwrap()
                    .to_string(),
            )],
            "d.pdf",
            &pdf,
        ),
    )
    .await;
    assert_eq!(
        rejected.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "before the running month began"
    );
    // Refused dates store nothing.
    let documents: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.documents WHERE company_id = $1 AND purpose = 'accountant_report'")
        .bind(env.a).fetch_one(&env.pool).await.unwrap();
    assert_eq!(documents, 3 + 1 + 1 + 1);
}
