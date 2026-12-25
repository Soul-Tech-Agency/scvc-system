//! Files sent in parts on the five upload routes (ADR 0029 D5), against the kernel's fake.
mod dropped;

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use axum::response::IntoResponse;
use bytes::Bytes;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::nfe::TrustAnchors;
use shared_kernel::storage::{
    InMemoryStagedUploads, MediaType, StagedContent, StagedUploadState, UploadPurpose,
    UploadTargetKey,
};
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{
    documents_router, router, service_contracts_router, upload_prechecks, with_staged_uploads,
};
use crate::enterprise::value_objects::doc_type::DocType;
use crate::infra::database::document_tests::{Docs, form, pdf, real_nfe};

const BOUNDARY: &str = "scvc-boundary";
const MP4: &[u8] = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1 video";
const OVERSIZE: usize = 21 * 1024 * 1024 + 1;

type Parts = Vec<(&'static str, String)>;

struct Http {
    docs: Docs,
    uploads: Arc<InMemoryStagedUploads>,
    router: Router,
    unwired: Router,
    actor: Actor,
}

/// One upload route with the record it adds a file to.
struct Target {
    uri: String,
    purpose: UploadPurpose,
    target: Value,
    parts: Parts,
}

fn long_pdf(marker: &str) -> Vec<u8> {
    let mut bytes = pdf(marker);
    bytes.resize(5_000, b'x');
    bytes
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("")
}

fn field(body: &Value) -> &str {
    body["error"]["field"].as_str().unwrap_or("")
}

async fn json_of(response: axum::response::Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn multipart(
    parts: &[(&str, String)],
    file: Option<&[u8]>,
    after: Option<(&str, &str)>,
) -> Vec<u8> {
    let text = |name: &str, value: &str| {
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
    };
    let mut out = Vec::new();
    for (name, value) in parts {
        out.extend_from_slice(text(name, value).as_bytes());
    }
    if let Some(bytes) = file {
        out.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\n\r\n")
                .as_bytes(),
        );
        out.extend_from_slice(bytes);
        out.extend_from_slice(b"\r\n");
    }
    if let Some((name, value)) = after {
        out.extend_from_slice(text(name, value).as_bytes());
    }
    out.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    out
}

impl Http {
    async fn new(pool: &PgPool) -> Self {
        let docs = Docs::new(pool).await;
        let ports = docs.kit.ports.clone();
        let all = router(
            pool.clone(),
            ports.partners.clone(),
            ports.products.clone(),
            ports.harvests.clone(),
            ports.tickets.clone(),
            ports.stock.clone(),
            ports.members.clone(),
            ports.plantings.clone(),
            ports.purchase_requests.clone(),
            docs.kit.storage.clone(),
        )
        .merge(service_contracts_router(
            pool.clone(),
            ports.partners.clone(),
            ports.products.clone(),
            ports.harvests.clone(),
            ports.tickets.clone(),
            ports.stock.clone(),
            ports.members.clone(),
            ports.plantings.clone(),
            ports.purchase_requests.clone(),
            docs.kit.storage.clone(),
        ))
        .merge(documents_router(
            pool.clone(),
            ports.partners,
            ports.products,
            ports.harvests,
            ports.tickets,
            ports.stock,
            ports.members,
            ports.plantings,
            ports.purchase_requests,
            docs.kit.storage.clone(),
            docs.fiscal.clone(),
            TrustAnchors::empty(),
        ));
        let uploads = Arc::new(InMemoryStagedUploads::default());
        let actor = docs.owner();
        Self {
            router: with_staged_uploads(all.clone(), uploads.clone()),
            unwired: all,
            docs,
            uploads,
            actor,
        }
    }

    async fn request(
        &self,
        router: &Router,
        actor: &Actor,
        mut request: Request<Body>,
    ) -> (StatusCode, Value) {
        let extensions = request.extensions_mut();
        extensions.insert(Caller::new(
            None,
            CallerKind::User(actor.user_id().unwrap_or_default()),
        ));
        extensions.insert(actor.clone());
        json_of(router.clone().oneshot(request).await.unwrap()).await
    }

    async fn created(&self, uri: &str, body: Value) -> String {
        let request = Request::post(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (status, body) = self.request(&self.router, &self.actor, request).await;
        assert_eq!(status, StatusCode::CREATED, "{uri}: {body}");
        body["data"]["id"].as_str().unwrap().to_string()
    }

    async fn post(
        &self,
        actor: &Actor,
        target: &Target,
        key: Uuid,
        form: Vec<u8>,
    ) -> (StatusCode, Value) {
        self.post_to(&self.router, actor, target, key, form).await
    }

    async fn post_to(
        &self,
        router: &Router,
        actor: &Actor,
        target: &Target,
        key: Uuid,
        form: Vec<u8>,
    ) -> (StatusCode, Value) {
        let chunks: Vec<Result<Bytes, std::convert::Infallible>> = form
            .chunks(64 * 1024)
            .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
            .collect();
        let request = Request::post(&target.uri)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header("idempotency-key", key.to_string())
            .body(Body::from_stream(futures_util::stream::iter(chunks)))
            .unwrap();
        self.request(router, actor, request).await
    }

    async fn send_staged(&self, target: &Target, key: Uuid, upload: Uuid) -> (StatusCode, Value) {
        self.post(&self.actor, target, key, staged_form(target, upload))
            .await
    }

    async fn check(
        &self,
        actor: &Actor,
        purpose: UploadPurpose,
        target: &Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError> {
        let ports = self.docs.kit.ports.clone();
        let prechecks = upload_prechecks(
            self.docs.pool.clone(),
            ports.partners,
            ports.products,
            ports.harvests,
            ports.tickets,
            ports.stock,
            ports.members,
            ports.plantings,
            ports.purchase_requests,
            self.docs.kit.storage.clone(),
            self.docs.fiscal.clone(),
            TrustAnchors::empty(),
        );
        let (_, precheck) = prechecks
            .iter()
            .find(|(found, _)| *found == purpose)
            .unwrap();
        precheck.check(actor, target, size_bytes).await
    }

    /// Opens the upload as `app` does, with the precheck's key, and leaves its parts whole.
    async fn stage(&self, target: &Target, bytes: Vec<u8>) -> Uuid {
        let key = self
            .check(
                &self.actor,
                target.purpose,
                &target.target,
                bytes.len() as u64,
            )
            .await
            .unwrap();
        self.uploads.stage(
            &self.actor,
            StagedContent {
                purpose: target.purpose,
                target: key,
                media_type: MediaType::Pdf,
                sha256: Sha256::digest(&bytes).into(),
                bytes,
            },
        )
    }

    async fn document(&self) -> Target {
        let title = self.docs.title().await;
        document_on(&[title.id()], "outro")
    }

    async fn replace(&self) -> Target {
        let title = self.docs.title().await;
        let answer = self
            .docs
            .attach(
                form(
                    DocType::Outro,
                    &[crate::enterprise::entities::document::LinkTarget::Title(
                        title.id(),
                    )],
                ),
                pdf(&Uuid::now_v7().to_string()),
            )
            .await;
        let id = answer.view.document.id();
        Target {
            uri: format!("/documents/{id}/replace"),
            purpose: UploadPurpose::FinanceDocumentReplace,
            target: json!({ "document_id": id }),
            parts: Vec::new(),
        }
    }

    async fn contract(&self) -> Target {
        let kit = &self.docs.kit;
        let id = self
            .created(
                "/contracts",
                json!({
                    "kind": "purchase", "partner_id": kit.producer, "product_id": kit.soybean.id,
                    "harvest_id": kit.harvest.id, "quantity": 6_000_000,
                    "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
                    "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery"
                }),
            )
            .await;
        Target {
            uri: format!("/contracts/{id}/attachments"),
            purpose: UploadPurpose::FinanceContractAttachment,
            target: json!({ "contract_id": id }),
            parts: Vec::new(),
        }
    }

    async fn partner_contract(&self) -> Target {
        let kit = &self.docs.kit;
        let request = Request::patch("/finance/settings")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "shareholder_ids": [kit.producer] }).to_string(),
            ))
            .unwrap();
        let (status, body) = self.request(&self.router, &self.actor, request).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let id = self
            .created(
                "/partner-contracts",
                json!({
                    "seller_id": kit.producer, "buyer_id": kit.buyer,
                    "product_id": kit.soybean.id, "harvest_id": kit.harvest.id,
                    "quantity": 60_000_000, "price_per_sack": 13_000,
                    "delivery_from": "2026-03-01", "delivery_until": "2026-05-31"
                }),
            )
            .await;
        Target {
            uri: format!("/partner-contracts/{id}/attachments"),
            purpose: UploadPurpose::FinancePartnerContractAttachment,
            target: json!({ "partner_contract_id": id }),
            parts: Vec::new(),
        }
    }

    async fn service_contract(&self) -> Target {
        let kit = &self.docs.kit;
        let id = self
            .created(
                "/service-contracts",
                json!({
                    "partner_id": kit.producer, "product_id": kit.soybean.id,
                    "harvest_id": kit.harvest.id, "payment_modality": "term",
                    "payment_term_days": 30, "delivery_from": "2026-11-01",
                    "delivery_until": "2026-11-30",
                    "lines": [{ "service_type": "cleaning", "pricing": "per_sack", "price": 150 }]
                }),
            )
            .await;
        Target {
            uri: format!("/service-contracts/{id}/attachments"),
            purpose: UploadPurpose::FinanceServiceContractAttachment,
            target: json!({ "service_contract_id": id }),
            parts: Vec::new(),
        }
    }

    async fn targets(&self) -> Vec<Target> {
        vec![
            self.document().await,
            self.replace().await,
            self.contract().await,
            self.partner_contract().await,
            self.service_contract().await,
        ]
    }

    fn member(&self, granted: &[&str]) -> Actor {
        Actor::user(
            None,
            self.actor.user_id().unwrap(),
            self.actor.company_id(),
            false,
            granted.iter().map(|value| value.to_string()).collect(),
        )
    }

    fn objects(&self) -> Vec<String> {
        self.docs.kit.storage.keys()
    }

    fn holds(&self, bytes: &[u8]) -> bool {
        self.objects()
            .iter()
            .any(|key| self.docs.kit.storage.object(key).as_deref() == Some(bytes))
    }

    /// The precheck and the route with a `file` part refuse with the same answer.
    async fn both_refuse(&self, actor: &Actor, target: &Target) -> (StatusCode, Value) {
        let refused = self
            .check(actor, target.purpose, &target.target, 100)
            .await
            .unwrap_err()
            .into_response();
        let precheck = json_of(refused).await;
        let route = self
            .post(
                actor,
                target,
                Uuid::now_v7(),
                multipart(&target.parts, Some(&pdf("agree")), None),
            )
            .await;
        assert_eq!(precheck, route, "{}", target.uri);
        route
    }
}

fn document_on(titles: &[Uuid], doc_type: &str) -> Target {
    let links: Vec<Value> = titles
        .iter()
        .map(|id| json!({ "target": "title", "id": id }))
        .collect();
    Target {
        uri: "/documents".to_string(),
        purpose: UploadPurpose::FinanceDocument,
        target: json!({ "type": doc_type, "links": links }),
        parts: vec![
            ("type", doc_type.to_string()),
            ("links", Value::from(links).to_string()),
        ],
    }
}

fn staged_parts(target: &Target, upload: Uuid) -> Parts {
    let mut parts = target.parts.clone();
    parts.push(("upload_id", upload.to_string()));
    parts.push(("file_name", "pasta/Via assinada.pdf".to_string()));
    parts
}

fn staged_form(target: &Target, upload: Uuid) -> Vec<u8> {
    multipart(&staged_parts(target, upload), None, None)
}

#[sqlx::test(migrations = false)]
async fn every_route_takes_a_file_sent_in_parts_and_settles_it(pool: PgPool) {
    let http = Http::new(&pool).await;

    for target in http.targets().await {
        let bytes = long_pdf(&target.uri);
        let upload = http.stage(&target, bytes.clone()).await;

        let (status, body) = http.send_staged(&target, Uuid::now_v7(), upload).await;

        let expected = if target.purpose == UploadPurpose::FinanceDocumentReplace {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        };
        assert_eq!(status, expected, "{}: {body}", target.uri);
        assert!(http.holds(&bytes), "{}", target.uri);
        assert_eq!(http.uploads.state(upload), Some(StagedUploadState::Settled));
        if target.purpose != UploadPurpose::FinancePartnerContractAttachment {
            assert_eq!(
                body["data"]["original_name"], "Via assinada.pdf",
                "{}",
                target.uri
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_stored_digest_is_the_bytes_own_never_the_declared_one(pool: PgPool) {
    let http = Http::new(&pool).await;
    let target = http.document().await;
    let bytes = long_pdf("declared");
    let key = http
        .check(&http.actor, target.purpose, &target.target, 5_000)
        .await
        .unwrap();
    let upload = http.uploads.stage(
        &http.actor,
        StagedContent {
            purpose: target.purpose,
            target: key,
            media_type: MediaType::Pdf,
            sha256: [0; 32],
            bytes: bytes.clone(),
        },
    );

    let (status, body) = http.send_staged(&target, Uuid::now_v7(), upload).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        body["data"]["current_version"]["sha256"],
        hex::encode(Sha256::digest(&bytes))
    );
}

#[sqlx::test(migrations = false)]
async fn an_xml_goes_in_one_part_on_create_and_on_replace(pool: PgPool) {
    let http = Http::new(&pool).await;
    let title = http.docs.title().await;
    let mut create = document_on(&[title.id()], "nota_fiscal");
    let first = real_nfe(71);
    let upload = http.stage(&create, first.clone()).await;

    let (unconfirmed, refusal) = http.send_staged(&create, Uuid::now_v7(), upload).await;
    assert_eq!(unconfirmed, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&refusal), "signature_not_verified");
    assert_eq!(
        http.uploads.state(upload),
        Some(StagedUploadState::Complete)
    );
    create
        .parts
        .push(("confirm_unverified_signature", "true".to_string()));
    let (status, created) = http.send_staged(&create, Uuid::now_v7(), upload).await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["data"]["current_version"]["media"], "xml");
    assert_eq!(created["data"]["fields"]["number"], "71");
    assert!(http.holds(&first));

    let id = created["data"]["id"].as_str().unwrap();
    let replace = Target {
        uri: format!("/documents/{id}/replace"),
        purpose: UploadPurpose::FinanceDocumentReplace,
        target: json!({ "document_id": id }),
        parts: vec![("confirm_unverified_signature", "true".to_string())],
    };
    let second = real_nfe(72);
    let upload = http.stage(&replace, second.clone()).await;
    let (status, replaced) = http.send_staged(&replace, Uuid::now_v7(), upload).await;

    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced["data"]["current_version"]["number"], 2);
    assert_eq!(replaced["data"]["fields"]["number"], "72");
    assert!(http.holds(&second));
}

#[sqlx::test(migrations = false)]
async fn the_same_key_after_a_settle_is_replayed(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in [http.document().await, http.replace().await] {
        let key = Uuid::now_v7();
        let upload = http.stage(&target, long_pdf("replay")).await;
        let (_, first) = http.send_staged(&target, key, upload).await;
        assert_eq!(http.uploads.state(upload), Some(StagedUploadState::Settled));
        let before = http.objects();

        let (status, again) = http.send_staged(&target, key, upload).await;

        assert_eq!(status, StatusCode::OK, "{}: {again}", target.uri);
        assert_eq!(first["data"]["id"], again["data"]["id"]);
        assert_eq!(
            first["data"]["current_version"],
            again["data"]["current_version"]
        );
        assert_eq!(http.objects(), before);

        let (status, body) = http.send_staged(&target, Uuid::now_v7(), upload).await;
        assert_eq!(status, StatusCode::GONE, "{body}");
        assert_eq!(code(&body), "upload_expired");
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_used_for_another_request_is_refused_and_the_file_stays_whole(pool: PgPool) {
    let http = Http::new(&pool).await;
    let key = Uuid::now_v7();
    let first = http.document().await;
    let upload = http.stage(&first, long_pdf("one")).await;
    http.send_staged(&first, key, upload).await;

    for other in [http.document().await, http.replace().await] {
        let upload = http.stage(&other, long_pdf("two")).await;
        let (status, body) = http.send_staged(&other, key, upload).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(code(&body), "idempotency_key_reused");
        assert_eq!(
            http.uploads.state(upload),
            Some(StagedUploadState::Complete)
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_used_key_with_another_file_is_refused_and_with_the_same_bytes_is_replayed(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in [http.document().await, http.replace().await] {
        let uri = &target.uri;
        let key = Uuid::now_v7();
        let upload = http.stage(&target, long_pdf("first")).await;
        let (_, first) = http.send_staged(&target, key, upload).await;
        let before = http.objects();

        let other = http.stage(&target, long_pdf("other")).await;
        let (status, body) = http.send_staged(&target, key, other).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}: {body}");
        assert_eq!(code(&body), "idempotency_key_reused", "{uri}");
        assert_eq!(http.uploads.state(other), Some(StagedUploadState::Complete));
        assert_eq!(http.objects(), before, "{uri}");

        let again = http.stage(&target, long_pdf("first")).await;
        let (status, body) = http.send_staged(&target, key, again).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        assert_eq!(first["data"]["id"], body["data"]["id"]);
        assert_eq!(
            first["data"]["current_version"],
            body["data"]["current_version"]
        );
        assert_eq!(http.uploads.state(again), Some(StagedUploadState::Settled));
        assert_eq!(http.objects(), before, "{uri}");

        let (status, _) = http.send_staged(&target, Uuid::now_v7(), other).await;
        assert!(
            status.is_success(),
            "{uri}: the refused file still attaches"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_used_key_with_another_file_already_over_answers_the_first_record(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in [http.document().await, http.replace().await] {
        let uri = &target.uri;
        let key = Uuid::now_v7();
        let upload = http.stage(&target, long_pdf("kept")).await;
        let (_, first) = http.send_staged(&target, key, upload).await;
        let before = http.objects();

        for state in [
            StagedUploadState::Expired,
            StagedUploadState::Canceled,
            StagedUploadState::Failed,
        ] {
            let other = http.stage(&target, long_pdf("over")).await;
            http.uploads.set_state(other, state);
            let (status, body) = http.send_staged(&target, key, other).await;

            assert_eq!(status, StatusCode::OK, "{uri} {state:?}: {body}");
            assert_eq!(first["data"]["id"], body["data"]["id"]);
            assert_eq!(
                first["data"]["current_version"],
                body["data"]["current_version"]
            );
            assert_eq!(http.objects(), before, "{uri} {state:?}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn exactly_one_of_the_file_and_the_upload(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        let before = http.objects();
        let upload = http.stage(&target, long_pdf("one of")).await;
        let id = upload.to_string();
        let file = pdf("file");
        let named = |parts: &[(&'static str, &str)]| {
            let mut all = target.parts.clone();
            all.extend(parts.iter().map(|(name, value)| (*name, value.to_string())));
            all
        };
        let both = multipart(&named(&[("upload_id", &id)]), Some(&file), None);
        let both_after = multipart(&target.parts, Some(&file), Some(("upload_id", &id)));
        let neither = multipart(&target.parts, None, None);
        let only_name = multipart(&named(&[("file_name", "a.pdf")]), None, None);
        for form in [both, both_after, neither, only_name] {
            let (status, body) = http.post(&http.actor, &target, Uuid::now_v7(), form).await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{}: {body}",
                target.uri
            );
            assert_eq!((code(&body), field(&body)), ("invalid", "file"));
        }

        let no_name = multipart(&named(&[("upload_id", &id)]), None, None);
        let not_an_id = multipart(
            &named(&[("upload_id", "7"), ("file_name", "a.pdf")]),
            None,
            None,
        );
        let unknown = multipart(&staged_parts(&target, upload), None, Some(("x", "1")));
        let name_with_file = multipart(&named(&[("file_name", "a.pdf")]), Some(&file), None);
        for form in [no_name, not_an_id, unknown, name_with_file] {
            let (status, body) = http.post(&http.actor, &target, Uuid::now_v7(), form).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{}: {body}", target.uri);
        }
        assert_eq!(
            http.uploads.state(upload),
            Some(StagedUploadState::Complete)
        );
        assert_eq!(http.objects(), before, "{}", target.uri);
    }
}

#[sqlx::test(migrations = false)]
async fn a_router_without_staged_uploads_keeps_answering_400(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        let upload = http.stage(&target, long_pdf("unwired")).await;
        for form in [
            staged_form(&target, upload),
            multipart(&target.parts, None, None),
        ] {
            let (status, _) = http
                .post_to(&http.unwired, &http.actor, &target, Uuid::now_v7(), form)
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{}", target.uri);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_refused_claim_passes_through_and_stores_nothing(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        let before = http.objects();
        let upload = http.stage(&target, long_pdf("refused")).await;
        for (state, status, expected) in [
            (
                StagedUploadState::Open,
                StatusCode::CONFLICT,
                "upload_incomplete",
            ),
            (
                StagedUploadState::Claimed,
                StatusCode::CONFLICT,
                "upload_in_use",
            ),
            (
                StagedUploadState::Expired,
                StatusCode::GONE,
                "upload_expired",
            ),
        ] {
            http.uploads.set_state(upload, state);
            let (answered, body) = http.send_staged(&target, Uuid::now_v7(), upload).await;
            assert_eq!(answered, status, "{}: {body}", target.uri);
            assert_eq!(code(&body), expected);
            assert_eq!(http.uploads.state(upload), Some(state));
        }

        let (status, body) = http
            .send_staged(&target, Uuid::now_v7(), Uuid::now_v7())
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{}", target.uri);
        assert_eq!((code(&body), field(&body)), ("not_found", "upload_id"));

        http.uploads.set_state(upload, StagedUploadState::Complete);
        let colleague = Actor::user(
            None,
            Uuid::now_v7(),
            http.actor.company_id(),
            true,
            BTreeSet::new(),
        );
        let (status, _) = http
            .post(
                &colleague,
                &target,
                Uuid::now_v7(),
                staged_form(&target, upload),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{}", target.uri);
        assert_eq!(http.objects(), before, "{}", target.uri);
    }
}

#[sqlx::test(migrations = false)]
async fn a_file_opened_for_another_record_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    for (mine, others) in http.targets().await.into_iter().zip(http.targets().await) {
        let upload = http.stage(&others, long_pdf("other")).await;
        let (status, body) = http.send_staged(&mine, Uuid::now_v7(), upload).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{}", mine.uri);
        assert_eq!((code(&body), field(&body)), ("invalid", "upload_id"));
        assert_eq!(
            http.uploads.state(upload),
            Some(StagedUploadState::Complete)
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_corrupt_file_leaves_nothing_stored(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        let before = http.objects();
        let upload = http.stage(&target, long_pdf("corrupt")).await;
        http.uploads.corrupt(upload);

        let (status, body) = http.send_staged(&target, Uuid::now_v7(), upload).await;

        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}: {body}",
            target.uri
        );
        assert_eq!(code(&body), "upload_corrupt");
        assert_eq!(http.objects(), before, "{}", target.uri);
        assert_eq!(http.uploads.state(upload), Some(StagedUploadState::Failed));
    }
}

#[sqlx::test(migrations = false)]
async fn a_check_that_fails_after_the_claim_gives_the_file_back(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        let before = http.objects();
        let video = http.stage(&target, MP4.to_vec()).await;
        let (status, body) = http.send_staged(&target, Uuid::now_v7(), video).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{}", target.uri);
        assert_eq!(field(&body), "file");
        assert_eq!(http.uploads.state(video), Some(StagedUploadState::Complete));

        let upload = http.stage(&target, long_pdf("storage down")).await;
        http.docs.kit.storage.fail_puts(true);
        let (status, _) = http.send_staged(&target, Uuid::now_v7(), upload).await;
        http.docs.kit.storage.fail_puts(false);
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{}", target.uri);
        assert_eq!(
            http.uploads.state(upload),
            Some(StagedUploadState::Complete)
        );
        assert_eq!(http.objects(), before, "{}", target.uri);

        let (status, body) = http.send_staged(&target, Uuid::now_v7(), upload).await;
        assert!(status.is_success(), "{}: {body}", target.uri);
    }
}

#[sqlx::test(migrations = false)]
async fn a_possible_duplicate_gives_the_file_back_for_the_confirmed_resend(pool: PgPool) {
    let http = Http::new(&pool).await;
    let bytes = long_pdf("twice");
    let first = http.document().await;
    let upload = http.stage(&first, bytes.clone()).await;
    http.send_staged(&first, Uuid::now_v7(), upload).await;
    let mut second = http.document().await;
    let upload = http.stage(&second, bytes).await;
    let key = Uuid::now_v7();

    let (status, body) = http.send_staged(&second, key, upload).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(&body), "possible_duplicate");
    assert_eq!(
        http.uploads.state(upload),
        Some(StagedUploadState::Complete)
    );

    second.parts.push(("confirm_duplicate", "true".to_string()));
    let (status, body) = http.send_staged(&second, key, upload).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(http.uploads.state(upload), Some(StagedUploadState::Settled));
}

#[sqlx::test(migrations = false)]
async fn a_failed_settle_or_release_never_changes_the_answer(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        let video = http.stage(&target, MP4.to_vec()).await;
        http.uploads.fail_releases(true);
        let (status, _) = http.send_staged(&target, Uuid::now_v7(), video).await;
        http.uploads.fail_releases(false);
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{}", target.uri);

        let key = Uuid::now_v7();
        let upload = http.stage(&target, long_pdf("settle down")).await;
        http.uploads.fail_settles(true);
        let (status, saved) = http.send_staged(&target, key, upload).await;
        http.uploads.fail_settles(false);
        assert!(status.is_success(), "{}: {saved}", target.uri);
        assert_eq!(http.uploads.state(upload), Some(StagedUploadState::Claimed));
        let before = http.objects();

        http.uploads.run_out_lease(upload);
        let (status, again) = http.send_staged(&target, key, upload).await;
        assert_eq!(status, StatusCode::OK, "{}: {again}", target.uri);
        assert_eq!(saved["data"]["id"], again["data"]["id"]);
        assert_eq!(http.objects(), before);
        assert_eq!(http.uploads.state(upload), Some(StagedUploadState::Settled));
    }
}

#[sqlx::test(migrations = false)]
async fn the_precheck_refuses_what_the_route_refuses_before_its_body(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        let (status, body) = http
            .both_refuse(&http.member(&["title:read", "settlement:read"]), &target)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{}: {body}", target.uri);

        let elsewhere = Actor::user(
            None,
            http.actor.user_id().unwrap(),
            Uuid::now_v7(),
            true,
            BTreeSet::new(),
        );
        let (status, body) = http.both_refuse(&elsewhere, &target).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{}: {body}", target.uri);
    }

    let title = http.docs.title().await;
    let settlement = http.docs.settle(&title, 100, 0, 0).await;
    let on_settlement = |id: Uuid, doc_type: &str| {
        let links = json!([{ "target": "settlement", "id": id }]);
        Target {
            uri: "/documents".to_string(),
            purpose: UploadPurpose::FinanceDocument,
            target: json!({ "type": doc_type, "links": links }),
            parts: vec![("type", doc_type.to_string()), ("links", links.to_string())],
        }
    };
    http.docs.reverse(&settlement).await;
    let payroll = http.docs.payroll_title().await;
    for (actor, target, expected) in [
        (
            http.actor.clone(),
            on_settlement(settlement.id(), "comprovante"),
            "settlement_reversed",
        ),
        (
            http.actor.clone(),
            document_on(&[title.id()], "comprovante"),
            "invalid",
        ),
        (http.actor.clone(), document_on(&[], "outro"), "invalid"),
        (
            http.actor.clone(),
            document_on(&[title.id()], "planilha"),
            "invalid",
        ),
        (
            http.member(&["title:read", "title:update"]),
            document_on(&[payroll.id()], "outro"),
            "forbidden",
        ),
    ] {
        let (_, body) = http.both_refuse(&actor, &target).await;
        assert_eq!(code(&body), expected, "{}", target.target);
    }
}

#[sqlx::test(migrations = false)]
async fn a_full_record_is_refused_when_opened_and_again_when_used(pool: PgPool) {
    let http = Http::new(&pool).await;
    for target in http.targets().await {
        if target.purpose == UploadPurpose::FinanceDocumentReplace {
            continue;
        }
        let late = http.stage(&target, long_pdf("late")).await;
        for number in 0..10 {
            let (status, body) = http
                .post(
                    &http.actor,
                    &target,
                    Uuid::now_v7(),
                    multipart(
                        &target.parts,
                        Some(&pdf(&format!("{} {number}", target.uri))),
                        None,
                    ),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{}: {body}", target.uri);
        }

        let (_, body) = http.both_refuse(&http.actor, &target).await;
        assert_eq!(code(&body), "attachment_limit", "{}", target.uri);
        let (status, body) = http.send_staged(&target, Uuid::now_v7(), late).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(code(&body), "attachment_limit", "{}", target.uri);
        assert_eq!(http.uploads.state(late), Some(StagedUploadState::Complete));
    }
}

#[sqlx::test(migrations = false)]
async fn the_precheck_takes_only_a_member_a_well_formed_target_and_a_size_in_the_limit(
    pool: PgPool,
) {
    let http = Http::new(&pool).await;
    let company_id = http.actor.company_id();
    for target in http.targets().await {
        for actor in [
            http.actor.clone().with_assistant_connection(Uuid::now_v7()),
            Actor::integration(None, Uuid::now_v7(), company_id, BTreeSet::new()),
            http.docs.system(),
        ] {
            assert!(
                matches!(
                    http.check(&actor, target.purpose, &target.target, 100)
                        .await,
                    Err(UseCaseError::Forbidden("user"))
                ),
                "{}",
                target.uri
            );
        }

        let mut extra = target.target.clone();
        extra["other"] = json!(1);
        for malformed in [json!({}), json!([]), Value::Null, extra] {
            let error = http
                .check(&http.actor, target.purpose, &malformed, 100)
                .await
                .unwrap_err();
            let (status, body) = json_of(error.into_response()).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!((code(&body), field(&body)), ("invalid", "target"));
        }

        for (size, message) in [
            (20 * 1024 * 1024 + 1, "O arquivo passa de 20 MB."),
            (0, "O arquivo está vazio."),
        ] {
            let error = http
                .check(&http.actor, target.purpose, &target.target, size)
                .await
                .unwrap_err();
            let (_, body) = json_of(error.into_response()).await;
            assert_eq!(field(&body), "size_bytes");
            assert_eq!(body["error"]["message"], message);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn an_oversize_single_request_still_answers_422(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut bytes = pdf("oversize");
    bytes.resize(OVERSIZE, b'x');
    for target in http.targets().await {
        let form = multipart(&target.parts, Some(&bytes), None);
        let (status, body) = http.post(&http.actor, &target, Uuid::now_v7(), form).await;

        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}: {body}",
            target.uri
        );
        assert_eq!(field(&body), "file");
        assert_eq!(body["error"]["message"], "O arquivo passa de 20 MB.");
    }
}

#[sqlx::test(migrations = false)]
async fn the_xml_preview_stays_a_single_request(pool: PgPool) {
    let http = Http::new(&pool).await;
    let target = http.document().await;
    let upload = http.stage(&target, real_nfe(73)).await;
    let preview = Target {
        uri: "/documents/xml-preview".to_string(),
        parts: Vec::new(),
        ..target
    };

    let (status, _) = http.send_staged(&preview, Uuid::now_v7(), upload).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        http.uploads.state(upload),
        Some(StagedUploadState::Complete)
    );
}
