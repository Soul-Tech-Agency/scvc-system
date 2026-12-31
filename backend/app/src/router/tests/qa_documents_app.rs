//! QA [Backend] of the documents' app integration (ADR 0016 slice S3): the ACs through the real
//! router, session and storage, beside the dev's `documents_app_integration.rs`.
#![allow(clippy::unwrap_used)]

use super::*;

const BOUNDARY: &str = "qa-documents-boundary";

fn pdf(n: u32) -> Vec<u8> {
    format!("%PDF-1.4\n1 0 obj<</Type/Catalog/N {n}>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n")
        .into_bytes()
}

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0xd, 0xa, 0x1a, 0xa, 0x0, 0x0, 0x0, 0xd, 0x49, 0x48, 0x44, 0x52, 0x0,
    0x0, 0x0, 0x1, 0x0, 0x0, 0x0, 0x1, 0x8, 0x6, 0x0, 0x0, 0x0, 0x1f, 0x15, 0xc4, 0x89, 0x0, 0x0,
    0x0, 0xd, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50, 0xf, 0x0, 0x4,
    0x85, 0x1, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0x0, 0x0, 0x0, 0x0, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

fn png() -> Vec<u8> {
    PNG_1X1.to_vec()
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
        format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n")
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

struct World {
    api: Running,
    token: String,
    company: String,
    title: String,
}

async fn world(pool: PgPool) -> World {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let (status, _, partner) = api
        .call(
            "POST",
            "/partners",
            Some(&token),
            Some(&company),
            Some(json!({ "name": "Maria Lima", "phone": "(14) 97777-6666", "document": "390.533.447-05", "types": ["producer"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{partner}");
    let partner = partner["data"]["id"].as_str().unwrap();
    let title = title_to(&api, &token, &company, "payable", "Energia", partner).await;
    World {
        api,
        token,
        company,
        title,
    }
}

impl World {
    async fn upload(
        &self,
        kind: &str,
        file: &str,
        bytes: &[u8],
        extra: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let links = json!([{ "target": "title", "id": self.title }]).to_string();
        let mut parts = vec![("type", kind), ("links", links.as_str())];
        parts.extend_from_slice(extra);
        post_form(
            &self.api,
            "/documents",
            &self.token,
            &self.company,
            multipart(&parts, file, bytes),
        )
        .await
    }

    async fn get(
        &self,
        path: &str,
        company: Option<&str>,
    ) -> (StatusCode, axum::http::HeaderMap, Value) {
        self.api
            .call(
                "GET",
                path,
                Some(&self.token),
                Some(company.unwrap_or(&self.company)),
                None,
            )
            .await
    }
}

#[sqlx::test]
async fn images_and_pdf_are_accepted_and_a_disguised_file_is_refused(pool: PgPool) {
    let w = world(pool).await;

    let (status, body) = w.upload("outro", "foto.png", &png(), &[]).await;
    assert_eq!(status, StatusCode::CREATED, "png {body}");
    let (status, body) = w.upload("boleto", "boleto.pdf", &pdf(1), &[]).await;
    assert_eq!(status, StatusCode::CREATED, "pdf {body}");
    // the stored type follows the bytes, never the name
    let (status, body) = w
        .upload(
            "boleto",
            "boleto.pdf",
            b"this is plain text, not a pdf",
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "sniffing {body}");
    let (status, body) = w
        .upload("boleto", "boleto.pdf", b"MZ\x90\x00 executable", &[])
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "exe {body}");
    let (status, body) = w.upload("nao_existe", "a.pdf", &pdf(2), &[]).await;
    assert!(status.is_client_error(), "unknown type {status} {body}");

    let (status, _, listed) = w.get(&format!("/titles/{}/documents", w.title), None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(
        listed["data"]["own"].as_array().unwrap().len(),
        2,
        "{listed}"
    );
}

#[sqlx::test]
async fn a_file_over_20_mb_is_refused_before_it_is_stored(pool: PgPool) {
    let w = world(pool).await;
    let mut big = pdf(1);
    big.resize(20 * 1024 * 1024 + 1, b' ');
    let (status, body) = w.upload("boleto", "big.pdf", &big, &[]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let mut huge = pdf(2);
    huge.resize(22 * 1024 * 1024, b' ');
    let (status, body) = w.upload("boleto", "huge.pdf", &huge, &[]).await;
    assert!(
        status.is_client_error(),
        "over the 21 MB body: {status} {body}"
    );

    let (_, _, listed) = w.get(&format!("/titles/{}/documents", w.title), None).await;
    assert_eq!(
        listed["data"]["own"].as_array().unwrap().len(),
        0,
        "{listed}"
    );
}

#[sqlx::test]
async fn the_same_file_makes_no_second_document_and_the_eleventh_is_refused(pool: PgPool) {
    let w = world(pool).await;
    let (status, first) = w.upload("boleto", "a.pdf", &pdf(1), &[]).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");

    // the same bytes on the same target never make a second document
    let (status, again) = w.upload("boleto", "a.pdf", &pdf(1), &[]).await;
    assert!(
        matches!(status, StatusCode::OK | StatusCode::CONFLICT),
        "{status} {again}"
    );
    let (_, _, listed) = w.get(&format!("/titles/{}/documents", w.title), None).await;
    assert_eq!(
        listed["data"]["own"].as_array().unwrap().len(),
        1,
        "{listed}"
    );

    for n in 2..=10 {
        let (status, body) = w.upload("boleto", "n.pdf", &pdf(n), &[]).await;
        assert_eq!(status, StatusCode::CREATED, "{n} {body}");
    }
    let (status, body) = w.upload("boleto", "n.pdf", &pdf(11), &[]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "attachment_limit", "{body}");
}

#[sqlx::test]
async fn a_receipt_goes_to_a_settlement_and_a_reversed_one_refuses_a_new_receipt(pool: PgPool) {
    let w = world(pool).await;
    let (t, c) = (Some(w.token.as_str()), Some(w.company.as_str()));
    let (status, _, account) = w
        .api
        .call("POST", "/accounts", t, c, Some(json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" })))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{account}");
    let (_, _, detail) = w.get(&format!("/titles/{}", w.title), None).await;
    let (status, _, settled) = w
        .api
        .call(
            "POST",
            "/settlements",
            t,
            c,
            Some(json!({ "title_id": w.title, "version": detail["data"]["version"], "installment_number": 1,
                "account_id": account["data"]["id"], "amount": 4_000, "settled_on": "2026-04-12" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{settled}");
    let (_, _, detail) = w.get(&format!("/titles/{}", w.title), None).await;
    let settlement = detail["data"]["settlements"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let links = json!([{ "target": "settlement", "id": settlement }]).to_string();

    let (status, receipt) = post_form(
        &w.api,
        "/documents",
        &w.token,
        &w.company,
        multipart(
            &[("type", "comprovante"), ("links", &links)],
            "pix.pdf",
            &pdf(7),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{receipt}");
    let (status, _, listed) = w
        .get(&format!("/settlements/{settlement}/documents"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert!(
        listed
            .to_string()
            .contains(receipt["data"]["id"].as_str().unwrap()),
        "{listed}"
    );

    let (status, _, removed) = w
        .api
        .call(
            "DELETE",
            &format!("/settlements/{settlement}"),
            t,
            c,
            Some(json!({ "reason": "Lançada em duplicidade." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let (status, refused) = post_form(
        &w.api,
        "/documents",
        &w.token,
        &w.company,
        multipart(
            &[("type", "comprovante"), ("links", &links)],
            "pix2.pdf",
            &pdf(8),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
}

#[sqlx::test]
async fn the_bytes_come_with_safe_headers_and_another_company_sees_nothing(pool: PgPool) {
    let w = world(pool).await;
    let (status, created) = w.upload("boleto", "a.pdf", &pdf(1), &[]).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["data"]["id"].as_str().unwrap().to_string();

    let request = Request::builder()
        .method("GET")
        .uri(format!("/documents/{id}/file"))
        .header("cookie", format!("session={}", w.token))
        .header("x-company-id", &w.company)
        .body(Body::empty())
        .unwrap();
    let response = w.api.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers();
    assert!(
        headers["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert!(
        headers["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("sandbox")
    );
    assert_eq!(headers["content-type"], "application/pdf");

    let (status, _, other) = w
        .api
        .call("POST", "/companies", Some(&w.token), None,
            Some(json!({ "name": "Outra Cerealista", "document": "45.723.174/0001-10", "kind": "grain_merchant" })))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{other}");
    let other = other["data"]["id"].as_str().unwrap().to_string();
    for path in [
        format!("/documents/{id}"),
        format!("/documents/{id}/file"),
        format!("/documents/{id}/versions"),
        format!("/titles/{}/documents", w.title),
    ] {
        let (status, _, body) = w.get(&path, Some(&other)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path} {body}");
    }
    let (status, _, listed) = w.get("/documents", Some(&other)).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert!(!listed.to_string().contains(&id), "{listed}");
}

#[sqlx::test]
async fn the_xml_preview_refuses_a_file_that_is_not_a_note_without_a_server_error(pool: PgPool) {
    let w = world(pool).await;

    let (status, body) = post_form(
        &w.api,
        "/documents/xml-preview",
        &w.token,
        &w.company,
        multipart(&[], "nota.xml", b"<not-a-note/>"),
    )
    .await;

    assert!(status.is_client_error(), "{status} {body}");
}
