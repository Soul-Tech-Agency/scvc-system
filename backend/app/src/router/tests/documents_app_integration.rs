//! ADR 0016 slice S3: the documents routes are mounted in the real router. The incident this
//! guards: `finance::documents_router` was never merged, so every documents route answered 404.
#![allow(clippy::unwrap_used)]

use super::*;

const BOUNDARY: &str = "documents-boundary";
const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

const ID: &str = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

#[sqlx::test]
async fn every_documents_route_answers_401_to_an_anonymous_request_never_404(pool: PgPool) {
    let api = Running::start(pool).await;

    for (method, path) in [
        ("GET", "/documents".to_string()),
        ("POST", "/documents".to_string()),
        ("GET", "/documents/duplicates".to_string()),
        ("POST", "/documents/xml-preview".to_string()),
        ("GET", format!("/documents/{ID}")),
        ("PATCH", format!("/documents/{ID}")),
        ("POST", format!("/documents/{ID}/replace")),
        ("POST", format!("/documents/{ID}/links")),
        ("DELETE", format!("/documents/{ID}/links/{ID}")),
        ("GET", format!("/documents/{ID}/file")),
        ("GET", format!("/documents/{ID}/preview")),
        ("GET", format!("/documents/{ID}/versions")),
        ("GET", format!("/documents/{ID}/versions/1/file")),
        ("GET", format!("/titles/{ID}/documents")),
        ("GET", format!("/settlements/{ID}/documents")),
    ] {
        let (status, _, body) = api.call(method, &path, None, None, None).await;

        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(body["error"]["code"], "unauthenticated", "{method} {path}");
    }
}

#[test]
fn the_documents_routes_are_in_the_openapi_spec() {
    let spec = serde_json::to_value(openapi::spec()).unwrap();

    for path in ["/documents", "/titles/{id}/documents"] {
        assert!(spec["paths"][path].is_object(), "{path}");
    }
}

fn multipart(parts: &[(&str, &str)], file_name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in parts {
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
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

async fn post_form(
    api: &Running,
    path: &str,
    token: &str,
    company: &str,
    body: Vec<u8>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("origin", "https://app.example.com")
        .header("cookie", format!("session={token}"))
        .header("x-company-id", company)
        .header("idempotency-key", Uuid::now_v7().to_string())
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .header("content-length", body.len())
        .body(Body::from(body))
        .unwrap();
    let response = api.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test]
async fn a_pdf_attached_through_the_real_router_is_stored_listed_and_downloaded(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let (status, _, partner) = api
        .call(
            "POST",
            "/partners",
            Some(&token),
            Some(&company),
            Some(json!({
                "name": "Maria Lima",
                "phone": "(14) 97777-6666",
                "document": "390.533.447-05",
                "types": ["producer"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{partner}");
    let partner = partner["data"]["id"].as_str().unwrap();
    let title = title_to(&api, &token, &company, "payable", "Energia", partner).await;
    let links = json!([{ "target": "title", "id": title }]).to_string();

    let (status, created) = post_form(
        &api,
        "/documents",
        &token,
        &company,
        multipart(&[("type", "boleto"), ("links", &links)], "boleto.pdf", PDF),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    let document = created["data"]["id"].as_str().unwrap().to_string();
    let (status, _, listed) = api
        .call(
            "GET",
            &format!("/titles/{title}/documents"),
            Some(&token),
            Some(&company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["data"]["own"][0]["id"], document.as_str());
    let request = Request::builder()
        .method("GET")
        .uri(format!("/documents/{document}/file"))
        .header("cookie", format!("session={token}"))
        .header("x-company-id", &company)
        .body(Body::empty())
        .unwrap();
    let response = api.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers().clone();
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert!(
        headers["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment; filename=\"")
    );
    // The documents send `sandbox`; the middleware keeps it and adds the rest.
    assert_eq!(
        headers["content-security-policy"],
        "default-src 'none'; frame-ancestors 'none'; sandbox"
    );
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&bytes[..], PDF);
}

#[sqlx::test]
async fn a_document_of_one_company_is_not_found_from_another_company_of_the_same_user(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let (status, _, partner) = api
        .call(
            "POST",
            "/partners",
            Some(&token),
            Some(&company),
            Some(json!({
                "name": "Maria Lima",
                "phone": "(14) 97777-6666",
                "document": "390.533.447-05",
                "types": ["producer"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{partner}");
    let title = title_to(
        &api,
        &token,
        &company,
        "payable",
        "Energia",
        partner["data"]["id"].as_str().unwrap(),
    )
    .await;
    let links = json!([{ "target": "title", "id": title }]).to_string();
    let (status, created) = post_form(
        &api,
        "/documents",
        &token,
        &company,
        multipart(&[("type", "boleto"), ("links", &links)], "boleto.pdf", PDF),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let document = created["data"]["id"].as_str().unwrap().to_string();
    let (status, _, other) = api
        .call(
            "POST",
            "/companies",
            Some(&token),
            None,
            Some(json!({
                "name": "Fazenda Outra",
                "document": "45.723.174/0001-10",
                "kind": "farm"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{other}");
    let other = other["data"]["id"].as_str().unwrap().to_string();

    for path in [
        format!("/documents/{document}"),
        format!("/documents/{document}/file"),
        format!("/documents/{document}/versions"),
        format!("/titles/{title}/documents"),
    ] {
        let (status, _, body) = api
            .call("GET", &path, Some(&token), Some(&other), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path} {body}");
    }
    let (status, _, own) = api
        .call(
            "GET",
            &format!("/documents/{document}"),
            Some(&token),
            Some(&company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
}
