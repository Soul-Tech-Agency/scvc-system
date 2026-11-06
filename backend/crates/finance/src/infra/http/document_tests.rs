//! The documents routes over HTTP (ADR 0016 API sketch, Amendment 5 M2).
use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use image::ImageFormat;
use serde_json::Value;
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::document::outcome_response;
use super::documents_router;
use crate::application::usecases::contract_attachment::preview::tests::photo;
use crate::application::usecases::document::create::CreateOutcome;
use crate::application::usecases::document::read::{Bytes as Which, DocumentFileUseCase};
use crate::application::usecases::document::replace::{ReplaceDocumentUseCase, ReplaceForm};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::infra::database::document_tests::{Check, Docs, body, form, pdf, real_nfe, xml};

const BOUNDARY: &str = "scvc-boundary";

fn router(docs: &Docs) -> axum::Router {
    let ports = docs.kit.ports.clone();
    documents_router(
        docs.pool.clone(),
        ports.partners,
        ports.products,
        ports.harvests,
        ports.tickets,
        ports.stock,
        ports.members,
        ports.plantings,
        docs.kit.storage.clone(),
        docs.fiscal.clone(),
        shared_kernel::nfe::TrustAnchors::empty(),
    )
}

fn multipart(parts: &[(&str, &str)], file: Option<(&str, &[u8])>, after: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, value) in parts {
        out.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some((filename, bytes)) = file {
        out.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        out.extend_from_slice(bytes);
        out.extend_from_slice(b"\r\n");
    }
    if after {
        out.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"bank\"\r\n\r\nx\r\n")
                .as_bytes(),
        );
    }
    out.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    out
}

fn actor(docs: &Docs, owner: bool, granted: &[&str]) -> (Caller, Actor) {
    let user_id = Uuid::now_v7();
    (
        Caller::new(None, CallerKind::User(user_id)),
        Actor::user(
            None,
            user_id,
            docs.company_id(),
            owner,
            granted
                .iter()
                .map(|permission| permission.to_string())
                .collect::<BTreeSet<_>>(),
        ),
    )
}

async fn send(docs: &Docs, owner: bool, mut request: Request<Body>) -> Response {
    let (caller, actor) = actor(docs, owner, &["title:read", "settlement:read"]);
    request.extensions_mut().insert(caller);
    request.extensions_mut().insert(actor);
    router(docs).oneshot(request).await.unwrap()
}

async fn json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn upload(key: Option<&str>, payload: Vec<u8>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri("/documents")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        );
    if let Some(key) = key {
        builder = builder.header("idempotency-key", key);
    }
    builder.body(Body::from(payload)).unwrap()
}

fn get(uri: &str) -> Request<Body> {
    Request::builder()
        .method(Method::GET)
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_multipart_create_keeps_the_original_name_and_refuses_malformed_forms(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let links = format!("[{{\"target\":\"title\",\"id\":\"{}\"}}]", title.id());
    let parts = [
        ("type", "boleto"),
        ("beneficiary_name", "Energia SA"),
        ("links", links.as_str()),
    ];
    let key = Uuid::now_v7().to_string();

    let (status, created) = json(
        send(
            &docs,
            true,
            upload(
                Some(&key),
                multipart(&parts, Some(("pasta/Boleto Março.pdf", &pdf("a"))), false),
            ),
        )
        .await,
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["data"]["original_name"], "Boleto Março.pdf");
    assert_eq!(created["data"]["type"], "boleto");
    assert_eq!(created["data"]["fields"]["beneficiary_name"], "Energia SA");
    assert_eq!(created["data"]["links"][0]["title_kind"], "payable");
    assert_eq!(created["linked_existing"], false);
    let (status, replayed) = json(
        send(
            &docs,
            true,
            upload(
                Some(&key),
                multipart(&parts, Some(("Boleto Março.pdf", &pdf("a"))), false),
            ),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replayed}");

    let missing_key = send(
        &docs,
        true,
        upload(None, multipart(&parts, Some(("b.pdf", &pdf("b"))), false)),
    )
    .await;
    assert_eq!(missing_key.status(), StatusCode::BAD_REQUEST);
    let after_file = send(
        &docs,
        true,
        upload(
            Some(&Uuid::now_v7().to_string()),
            multipart(&parts, Some(("c.pdf", &pdf("c"))), true),
        ),
    )
    .await;
    assert_eq!(after_file.status(), StatusCode::BAD_REQUEST);
    let unknown = send(
        &docs,
        true,
        upload(
            Some(&Uuid::now_v7().to_string()),
            multipart(
                &[
                    ("type", "boleto"),
                    ("links", links.as_str()),
                    ("color", "blue"),
                ],
                Some(("d.pdf", &pdf("d"))),
                false,
            ),
        ),
    )
    .await;
    assert_eq!(unknown.status(), StatusCode::BAD_REQUEST);
    assert_eq!(docs.kit.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_possible_duplicate_answers_409_with_the_matches(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    docs.attach(
        form(DocType::Outro, &[LinkTarget::Title(first.id())]),
        pdf("dup"),
    )
    .await;
    let links = format!("[{{\"target\":\"title\",\"id\":\"{}\"}}]", second.id());

    let (status, body) = json(
        send(
            &docs,
            true,
            upload(
                Some(&Uuid::now_v7().to_string()),
                multipart(
                    &[("type", "outro"), ("links", links.as_str())],
                    Some(("x.pdf", &pdf("dup"))),
                    false,
                ),
            ),
        )
        .await,
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "possible_duplicate");
    assert_eq!(body["duplicates"][0]["reason"], "same_file");
    assert_eq!(body["restricted_count"], 0);
}

#[tokio::test]
async fn a_conflicting_xml_answers_409_with_the_message_of_the_callers_right() {
    let existing = Uuid::now_v7();
    let (status, offered) = json(outcome_response(CreateOutcome::ConflictingContent {
        existing: Some((existing, "nota-1.xml".to_string())),
        message: "com o direito",
    }))
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(offered["error"]["code"], "conflicting_content");
    assert_eq!(offered["error"]["message"], "com o direito");
    assert_eq!(offered["existing_document"]["id"], existing.to_string());

    let (status, refused) = json(outcome_response(CreateOutcome::ConflictingContent {
        existing: None,
        message: "sem o direito",
    }))
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["error"]["code"], "conflicting_content");
    assert_eq!(refused["error"]["message"], "sem o direito");
    assert!(refused["existing_document"].is_null());
}

fn assert_byte_headers(response: &Response, content_type: &str) {
    let headers = response.headers();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], content_type);
    let disposition = headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(
        disposition.starts_with("attachment; filename=\""),
        "{disposition}"
    );
    assert!(disposition.is_ascii());
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(
        headers[header::CONTENT_SECURITY_POLICY],
        "default-src 'none'; sandbox"
    );
    assert!(headers.contains_key(header::ETAG));
}

#[sqlx::test(migrations = false)]
async fn every_document_byte_route_sends_attachment_nosniff_sandbox_csp_and_the_stored_type(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let on_title = [LinkTarget::Title(title.id())];
    let picture = docs
        .attach(
            crate::application::usecases::document::create::CreateForm {
                original_name: shared_kernel::storage::OriginalName::new("recibo \"João\".png"),
                ..form(DocType::Outro, &on_title)
            },
            photo(40, 30, ImageFormat::Png),
        )
        .await;
    let paper = docs
        .attach(form(DocType::Pedido, &on_title), pdf("p"))
        .await;
    docs.nfe.set(Check::Verified, "digest");
    let note = docs
        .attach(form(DocType::NotaFiscal, &on_title), xml("n"))
        .await;
    let usecase = ReplaceDocumentUseCase::new(docs.documents());
    let permit = usecase
        .authorize(&docs.owner(), paper.view.document.id())
        .await
        .unwrap();
    usecase
        .handle(
            &docs.owner(),
            permit,
            ReplaceForm {
                captured_at: None,
                original_name: None,
                idempotency_key: Uuid::now_v7(),
                confirm_unverified_signature: false,
            },
            body(pdf("p2")),
        )
        .await
        .unwrap();

    for (uri, content_type, owner) in [
        (
            format!("/documents/{}/file", picture.view.document.id()),
            "image/png",
            false,
        ),
        (
            format!("/documents/{}/preview", picture.view.document.id()),
            "image/jpeg",
            false,
        ),
        (
            format!("/documents/{}/file", paper.view.document.id()),
            "application/pdf",
            false,
        ),
        (
            format!("/documents/{}/file", note.view.document.id()),
            "application/xml",
            false,
        ),
        (
            format!("/documents/{}/versions/1/file", paper.view.document.id()),
            "application/pdf",
            true,
        ),
    ] {
        let response = send(&docs, owner, get(&uri)).await;
        assert_byte_headers(&response, content_type);
        let disposition = response.headers()[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            !disposition.contains("João") && !disposition.contains("recibo"),
            "{disposition}"
        );
    }
    let member_version = send(
        &docs,
        false,
        get(&format!(
            "/documents/{}/versions/1/file",
            paper.view.document.id()
        )),
    )
    .await;
    assert_eq!(member_version.status(), StatusCode::FORBIDDEN);
    let no_preview = send(
        &docs,
        false,
        get(&format!("/documents/{}/preview", paper.view.document.id())),
    )
    .await;
    assert_eq!(no_preview.status(), StatusCode::NOT_FOUND);
    let file = DocumentFileUseCase::new(docs.documents())
        .handle(&docs.owner(), paper.view.document.id(), Which::Current)
        .await
        .unwrap();
    assert_eq!(file.version.number, 2);
}

#[sqlx::test(migrations = false)]
async fn the_title_documents_route_groups_own_and_settlement_documents(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    docs.attach(
        form(DocType::Boleto, &[LinkTarget::Title(title.id())]),
        pdf("b"),
    )
    .await;
    docs.receipt(&[&settlement], 10_000, "r").await;

    let (status, body) = json(
        send(
            &docs,
            false,
            get(&format!("/titles/{}/documents", title.id())),
        )
        .await,
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["own"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["data"]["settlements"][0]["documents"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(body["data"]["settlements"][0]["kind"], "payment");
    assert_eq!(body["data"]["by_type"]["boleto"], 1);
    assert_eq!(body["data"]["by_type"]["comprovante"], 1);
    assert_eq!(body["data"]["documents_restricted"], false);
}

#[sqlx::test(migrations = false)]
async fn the_xml_preview_route_takes_one_file_part(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let request = |payload: Vec<u8>| {
        Request::builder()
            .method(Method::POST)
            .uri("/documents/xml-preview")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(payload))
            .unwrap()
    };

    let (status, body) = json(
        send(
            &docs,
            true,
            request(multipart(&[], Some(("nota.xml", &real_nfe(77))), false)),
        )
        .await,
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_ne!(body["data"]["signature"], "valid");
    assert_eq!(body["data"]["verified"], false);
    assert!(body["data"]["signature_text"].is_string());
    assert_eq!(body["data"]["fields"]["number"], "77");
    assert!(body["data"]["existing_document"].is_null());
    let extra = send(
        &docs,
        true,
        request(multipart(
            &[("type", "nota_fiscal")],
            Some(("nota.xml", &real_nfe(77))),
            false,
        )),
    )
    .await;
    assert_eq!(extra.status(), StatusCode::BAD_REQUEST);
    assert!(docs.kit.storage.keys().is_empty());
}
