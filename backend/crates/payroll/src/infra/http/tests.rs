use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use shared_kernel::Actor;
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::value_objects::CompanyKind;
use sqlx::PgPool;
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

use super::staged::NoStagedUploads;
use super::{Ports, routes, usecases};
use crate::application::ports::clock::FixedClock;
use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::usecases::fixtures::{folha, member, minimal_pdf};
use crate::application::usecases::import::tests::october_csv;
use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS, REPORTED_NET, employees};
use crate::infra::database::testing::migrate;

struct App {
    router: Router,
    company_id: Uuid,
    storage: Arc<InMemoryFileStorage>,
}

async fn app(pool: PgPool, now: &str) -> App {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let mut directories = FakeDirectories::default().company(company_id, CompanyKind::Farm);
    for employee in employees() {
        let partner = Uuid::now_v7();
        directories = directories
            .partner(company_id, partner, &employee.cpf, employee.name)
            .employee(company_id, Uuid::now_v7(), partner);
    }
    let directories = Arc::new(directories);
    let storage = Arc::new(InMemoryFileStorage::default());
    let state = Arc::new(usecases(
        pool,
        Ports {
            companies: directories.clone(),
            employees: directories.clone(),
            partners: directories.clone(),
            fields: directories.clone(),
            finance: directories,
            storage: storage.clone(),
            closed_months: Arc::new(FakeClosedMonths::default()),
        },
        Arc::new(NoStagedUploads),
        Arc::new(FixedClock(now.parse::<DateTime<Utc>>().unwrap())),
    ));
    App {
        router: routes(state),
        company_id,
        storage,
    }
}

async fn call(app: &App, actor: Actor, request: Request<Body>) -> (StatusCode, Value) {
    let router =
        app.router
            .clone()
            .layer(from_fn(move |mut request: Request<Body>, next: Next| {
                let actor = actor.clone();
                async move {
                    request.extensions_mut().insert(actor);
                    let response: Response = next.run(request).await;
                    response
                }
            }));
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 10 * 1024 * 1024)
        .await
        .unwrap();
    let body = serde_json::from_slice(&bytes)
        .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).to_string()));
    (status, body)
}

fn json_request(method: Method, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

const BOUNDARY: &str = "payrollboundary";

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
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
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

fn reported() -> Value {
    json!({ "earnings": REPORTED_EARNINGS, "deductions": REPORTED_DEDUCTIONS, "net": REPORTED_NET })
}

async fn import_october(app: &App) -> Value {
    let (status, body) = call(
        app,
        folha(app.company_id),
        multipart(
            "/payroll/imports",
            &[("competence", "2026-10-01"), ("run_type", "monthly")],
            "folha.csv",
            october_csv().as_bytes(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

#[sqlx::test(migrations = false)]
async fn the_first_request_seeds_the_company_defaults(pool: PgPool) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;

    let (status, body) = call(
        &app,
        member(app.company_id, &["payroll_summary:read"]),
        get("/payroll/charge-profiles"),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["fpas"], "604");
    assert_eq!(body["data"][0]["third_parties_total"], 270);
    assert_eq!(body["data"][0]["confirmed"], false);
    let (_, centers) = call(
        &app,
        member(app.company_id, &["employee:read"]),
        get("/payroll/cost-centers"),
    )
    .await;
    assert_eq!(centers["data"][0]["name"], "Administrativo");
    assert_eq!(centers["data"][0]["system"], true);
}

#[sqlx::test(migrations = false)]
async fn individual_routes_answer_403_without_folha(pool: PgPool) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;
    let summary = member(
        app.company_id,
        &["payroll_summary:read", "employee:read", "title:read"],
    );
    let id = Uuid::now_v7();
    let requests = [
        get("/payroll/rubrics"),
        get("/payroll/runs"),
        get(&format!("/payroll/runs/{id}")),
        get(&format!("/payroll/runs/{id}/versions")),
        get(&format!("/payroll/runs/{id}/versions/2/diff")),
        get("/payroll/runs/draft-defaults?competence=2026-10-01&run_type=monthly"),
        get(&format!("/payroll/documents/{id}/file")),
        get(&format!("/payroll/imports/{id}/problems")),
        get("/payroll/import-template"),
        get("/payroll/provision-openings"),
        json_request(
            Method::POST,
            "/payroll/runs",
            json!({
                "competence": "2026-10-01", "run_type": "monthly", "reported": reported(), "employees": []
            }),
        ),
        json_request(
            Method::POST,
            &format!("/payroll/runs/{id}/reverse"),
            json!({ "base_number": 1, "reason": "x" }),
        ),
        json_request(
            Method::POST,
            "/payroll/cost-centers",
            json!({ "kind": "silo", "name": "Silo 9" }),
        ),
        multipart(
            "/payroll/imports",
            &[("competence", "2026-10-01"), ("run_type", "monthly")],
            "f.csv",
            b"cpf\n1\n",
        ),
        multipart(
            &format!("/payroll/runs/{id}/documents"),
            &[],
            "f.pdf",
            &minimal_pdf(),
        ),
    ];
    for request in requests {
        let uri = request.uri().to_string();
        let (status, body) = call(&app, summary.clone(), request).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {body}");
        assert_eq!(body["error"]["code"], "forbidden", "{uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_second_run_of_the_same_key_answers_409_with_the_existing_run_id(pool: PgPool) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;
    let imported = import_october(&app).await;
    let import_id = imported["data"]["id"].as_str().unwrap().to_string();
    let (status, run) = call(
        &app,
        folha(app.company_id),
        json_request(
            Method::POST,
            &format!("/payroll/imports/{import_id}/commit"),
            json!({ "reported": reported() }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{run}");
    let run_id = run["data"]["id"].clone();
    assert_eq!(run["data"]["totals_status"], "matches");
    assert_eq!(run["data"]["source"], "file_import");

    let (status, body) = call(
        &app,
        folha(app.company_id),
        json_request(Method::POST, "/payroll/runs", json!({
            "competence": "2026-10-01", "run_type": "monthly", "reported": reported(), "employees": []
        })),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "run_exists");
    assert_eq!(body["error"]["run_id"], run_id);
}

#[sqlx::test(migrations = false)]
async fn the_import_dry_run_reports_detection_and_totals_and_the_commit_is_idempotent(
    pool: PgPool,
) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;

    let imported = import_october(&app).await;

    assert_eq!(imported["data"]["status"], "validated", "{imported}");
    assert_eq!(imported["detected"]["separator"], ";");
    assert_eq!(imported["detected"]["encoding"], "utf-8");
    assert_eq!(imported["employees"], 5);
    assert_eq!(imported["totals"]["net"], REPORTED_NET);
    let import_id = imported["data"]["id"].as_str().unwrap().to_string();
    let commit = || {
        json_request(
            Method::POST,
            &format!("/payroll/imports/{import_id}/commit"),
            json!({ "reported": reported() }),
        )
    };
    let (_, first) = call(&app, folha(app.company_id), commit()).await;
    let (status, second) = call(&app, folha(app.company_id), commit()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["data"]["id"], second["data"]["id"]);
    assert_eq!(second["data"]["number"], 1);

    let (_, list) = call(&app, folha(app.company_id), get("/payroll/runs")).await;
    assert_eq!(list["meta"]["total"], 1);
    assert_eq!(list["meta"]["counts"]["differs"], 0);
    assert_eq!(list["data"][0]["employees"], 5);
    assert_eq!(list["meta"]["missing_competences"], json!([]));

    let (status, xls) = call(
        &app,
        folha(app.company_id),
        multipart(
            "/payroll/imports",
            &[("competence", "2026-10-01"), ("run_type", "monthly")],
            "folha.xls",
            b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1",
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(xls["error"]["field"], "file");
}

#[sqlx::test(migrations = false)]
async fn an_import_committed_after_24_hours_answers_410(pool: PgPool) {
    let early = app(pool.clone(), "2026-11-01T12:00:00Z").await;
    let imported = import_october(&early).await;
    let import_id = imported["data"]["id"].as_str().unwrap().to_string();
    let (status, body) = call(
        &early,
        folha(early.company_id),
        json_request(
            Method::POST,
            &format!("/payroll/imports/{import_id}/commit"),
            json!({ "reported": reported() }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let late = App {
        router: routes(Arc::new(usecases(
            pool,
            Ports {
                companies: Arc::new(
                    FakeDirectories::default().company(early.company_id, CompanyKind::Farm),
                ),
                employees: Arc::new(FakeDirectories::default()),
                partners: Arc::new(FakeDirectories::default()),
                fields: Arc::new(FakeDirectories::default()),
                finance: Arc::new(FakeDirectories::default()),
                storage: early.storage.clone(),
                closed_months: Arc::new(FakeClosedMonths::default()),
            },
            Arc::new(NoStagedUploads),
            Arc::new(FixedClock("2026-11-03T12:00:00Z".parse().unwrap())),
        ))),
        company_id: early.company_id,
        storage: early.storage.clone(),
    };
    let second = import_october(&early).await;
    let second_id = second["data"]["id"].as_str().unwrap().to_string();
    let (status, body) = call(
        &late,
        folha(late.company_id),
        json_request(
            Method::POST,
            &format!("/payroll/imports/{second_id}/commit"),
            json!({ "reported": reported() }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::GONE, "{body}");
    assert_eq!(body["error"]["code"], "import_expired");
}

#[sqlx::test(migrations = false)]
async fn the_accountant_pdf_is_attached_listed_downloaded_and_detached(pool: PgPool) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;
    let imported = import_october(&app).await;
    let import_id = imported["data"]["id"].as_str().unwrap().to_string();
    let (_, run) = call(
        &app,
        folha(app.company_id),
        json_request(
            Method::POST,
            &format!("/payroll/imports/{import_id}/commit"),
            json!({ "reported": reported() }),
        ),
    )
    .await;
    let run_id = run["data"]["id"].as_str().unwrap().to_string();

    let (status, attached) = call(
        &app,
        folha(app.company_id),
        multipart(
            &format!("/payroll/runs/{run_id}/documents"),
            &[],
            "relatorio.pdf",
            &minimal_pdf(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{attached}");
    assert_eq!(attached["data"]["retain_until"], "2031-10-31");
    let document_id = attached["data"]["document_id"]
        .as_str()
        .unwrap()
        .to_string();

    let (_, detail) = call(
        &app,
        folha(app.company_id),
        get(&format!("/payroll/runs/{run_id}")),
    )
    .await;
    assert_eq!(detail["documents"][0]["document_id"], document_id.as_str());
    let (status, file) = call(
        &app,
        folha(app.company_id),
        get(&format!("/payroll/documents/{document_id}/file")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(file.as_str().unwrap().starts_with("%PDF"));

    let (status, refused) = call(
        &app,
        folha(app.company_id),
        multipart(
            &format!("/payroll/runs/{run_id}/documents"),
            &[],
            "nota.txt",
            b"plain text",
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");

    let detach = Request::builder()
        .method(Method::DELETE)
        .uri(format!("/payroll/runs/{run_id}/documents/{document_id}"))
        .body(Body::empty())
        .unwrap();
    let (status, _) = call(&app, folha(app.company_id), detach).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, detail) = call(
        &app,
        folha(app.company_id),
        get(&format!("/payroll/runs/{run_id}")),
    )
    .await;
    assert_eq!(detail["documents"], json!([]));
    assert_eq!(app.storage.keys().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn two_concurrent_commits_of_one_import_return_the_same_version(pool: PgPool) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;
    let imported = import_october(&app).await;
    let import_id = imported["data"]["id"].as_str().unwrap().to_string();
    let commit = || {
        json_request(
            Method::POST,
            &format!("/payroll/imports/{import_id}/commit"),
            json!({ "reported": reported() }),
        )
    };

    let (first, second) = tokio::join!(
        call(&app, folha(app.company_id), commit()),
        call(&app, folha(app.company_id), commit())
    );

    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    assert_eq!(second.0, StatusCode::OK, "{}", second.1);
    assert_eq!(first.1["data"]["id"], second.1["data"]["id"]);
    assert_eq!(first.1["data"]["number"], 1);
    assert_eq!(second.1["data"]["number"], 1);
}

#[sqlx::test(migrations = false)]
async fn two_concurrent_commits_onto_an_existing_run_return_the_same_version(pool: PgPool) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;
    let first = import_october(&app).await;
    let first_id = first["data"]["id"].as_str().unwrap().to_string();
    let (status, _) = call(
        &app,
        folha(app.company_id),
        json_request(
            Method::POST,
            &format!("/payroll/imports/{first_id}/commit"),
            json!({ "reported": reported() }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let second = import_october(&app).await;
    let second_id = second["data"]["id"].as_str().unwrap().to_string();
    let commit = || {
        json_request(
            Method::POST,
            &format!("/payroll/imports/{second_id}/commit"),
            json!({ "reported": reported(), "base_number": 1 }),
        )
    };

    let (a, b) = tokio::join!(
        call(&app, folha(app.company_id), commit()),
        call(&app, folha(app.company_id), commit())
    );

    assert_eq!(a.0, StatusCode::OK, "{}", a.1);
    assert_eq!(b.0, StatusCode::OK, "{}", b.1);
    assert_eq!(a.1["data"]["id"], b.1["data"]["id"]);
    assert_eq!(a.1["data"]["number"], 2);
}

#[sqlx::test(migrations = false)]
async fn p4_individual_routes_answer_403_without_folha_and_charges_take_the_summary(pool: PgPool) {
    let app = app(pool, "2026-11-05T12:00:00Z").await;
    let summary = member(app.company_id, &["payroll_summary:read", "employee:read"]);
    let id = Uuid::now_v7();
    let requests = [
        get("/payroll/revenue-codes"),
        get("/payroll/provisions?competence=2026-10-01"),
        get(&format!(
            "/payroll/provisions/{id}?from=2026-01-01&to=2026-10-01"
        )),
        get("/payroll/reconciliation?competence=2026-10-01"),
        get("/payroll/allocations?competence=2026-10-01"),
        json_request(
            Method::POST,
            "/payroll/revenue-codes",
            json!({ "code": "1082", "description": "x", "component": "rat" }),
        ),
        json_request(
            Method::POST,
            "/payroll/guides",
            json!({ "competence": "2026-10-01", "guide_kind": "other", "titles": [] }),
        ),
        json_request(
            Method::PUT,
            &format!("/payroll/allocations/{id}"),
            json!({ "scope": "month", "valid_from": "2026-10-01", "lines": [] }),
        ),
        json_request(
            Method::POST,
            "/payroll/allocations/bulk",
            json!({ "employee_ids": [id], "scope": "month", "valid_from": "2026-10-01", "lines": [] }),
        ),
    ];
    for request in requests {
        let uri = request.uri().to_string();
        let (status, body) = call(&app, summary.clone(), request).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {body}");
    }

    let imported = import_october(&app).await;
    let import_id = imported["data"]["id"].as_str().unwrap().to_string();
    let (status, _) = call(
        &app,
        folha(app.company_id),
        json_request(
            Method::POST,
            &format!("/payroll/imports/{import_id}/commit"),
            json!({ "reported": reported() }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, charges) = call(
        &app,
        summary.clone(),
        get("/payroll/charges?competence=2026-10-01"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{charges}");
    assert_eq!(charges["data"]["social_security"]["estimated"], 40_904);
    assert_eq!(charges["data"]["fgts"]["estimated"], 121_194);
    assert_eq!(charges["data"]["fgts"]["status"], "no_guide");
    assert_eq!(charges["data"]["fgts_by_employee"], Value::Null);
    assert_eq!(charges["data"]["social_security_thirteenth"], Value::Null);

    let (status, allocations) = call(
        &app,
        folha(app.company_id),
        get("/payroll/allocations?competence=2026-10-01&pending=true"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{allocations}");
    assert_eq!(allocations["data"].as_array().unwrap().len(), 5);
    assert!(
        allocations["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["source"] == "month")
    );

    let (status, rows) = call(
        &app,
        folha(app.company_id),
        get("/payroll/reconciliation?competence=2026-10-01"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{rows}");
    assert!(
        rows["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["action"] == "launch")
    );

    let (status, provisions) = call(
        &app,
        folha(app.company_id),
        get("/payroll/provisions?competence=2026-10-01"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{provisions}");
    assert_eq!(provisions["data"].as_array().unwrap().len(), 5);
}

#[test]
fn every_operation_is_tagged_payroll_and_takes_the_company_header() {
    let spec = serde_json::to_value(super::ApiDoc::openapi()).unwrap();
    let tags: Vec<&str> = spec["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag["name"].as_str().unwrap())
        .collect();
    assert_eq!(tags, ["payroll"]);
    let mut operations = 0;
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            operations += 1;
            assert_eq!(operation["tags"][0], "payroll", "{method} {path}");
            assert_eq!(
                operation["parameters"][0]["$ref"], "#/components/parameters/XCompanyId",
                "{method} {path}"
            );
        }
    }
    assert_eq!(operations, 46);
}

#[test]
fn every_operation_documents_400_401_and_500_with_the_error_body() {
    let spec = serde_json::to_value(super::ApiDoc::openapi()).unwrap();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            for status in ["400", "401", "500"] {
                assert_eq!(
                    operation["responses"][status]["content"]["application/json"]["schema"]["$ref"],
                    "#/components/schemas/ErrorBody",
                    "{method} {path} {status}"
                );
            }
        }
    }
}
