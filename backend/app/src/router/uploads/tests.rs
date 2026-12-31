use std::collections::BTreeSet;
use std::sync::Mutex;

use async_trait::async_trait;
use axum::http::Method;
use axum::routing::post;
use serde_json::{Value, json};
use shared_kernel::storage::{FileStorage, InMemoryFileStorage, StagedUploads, UploadTargetKey};
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;

const MEGABYTE: usize = 1024 * 1024;

#[derive(Default)]
struct Precheck {
    calls: Mutex<Vec<(Value, u64)>>,
    denied: Mutex<bool>,
}

#[async_trait]
impl UploadPrecheck for Precheck {
    async fn check(
        &self,
        _actor: &Actor,
        target: &Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError> {
        self.calls
            .lock()
            .unwrap()
            .push((target.clone(), size_bytes));
        if *self.denied.lock().unwrap() {
            return Err(UseCaseError::Forbidden("contract:update"));
        }
        match target["contract_id"].as_str() {
            Some("full") => Err(DomainError::Rule {
                code: "attachment_limit",
                message: "Este contrato já tem 10 arquivos.".to_string(),
            }
            .into()),
            Some("gone") => Err(UseCaseError::NotFound("contract")),
            Some("closed") => Err(UseCaseError::Forbidden("contract:update")),
            _ => Ok(UploadTargetKey(Sha256::digest(target.to_string()).into())),
        }
    }
}

struct Api {
    pool: PgPool,
    storage: Arc<InMemoryFileStorage>,
    precheck: Arc<Precheck>,
    staged: PgStagedUploads,
    router: Router,
    actor: Actor,
}

struct Answer {
    status: StatusCode,
    body: Value,
}

impl Answer {
    fn code(&self) -> (u16, &str) {
        (
            self.status.as_u16(),
            self.body["error"]["code"].as_str().unwrap_or_default(),
        )
    }

    fn field(&self) -> &str {
        self.body["error"]["field"].as_str().unwrap_or_default()
    }
}

async fn api(pool: PgPool) -> Api {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = Arc::new(InMemoryFileStorage::default());
    let precheck = Arc::new(Precheck::default());
    let staged = PgStagedUploads::new(pool.clone(), storage.clone());
    let prechecks: UploadPrechecks = [
        UploadPurpose::FinanceDocument,
        UploadPurpose::FinanceDocumentReplace,
        UploadPurpose::FinanceContractAttachment,
        UploadPurpose::FinancePartnerContractAttachment,
        UploadPurpose::FinanceServiceContractAttachment,
        UploadPurpose::TasksTaskFile,
        UploadPurpose::ProcurementQuoteFile,
        UploadPurpose::TasksObservationAttachment,
    ]
    .into_iter()
    .map(|purpose| (purpose, precheck.clone() as Arc<dyn UploadPrecheck>))
    .collect();
    Api {
        pool,
        storage,
        precheck,
        router: router(staged.clone(), prechecks),
        staged,
        actor: Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new()),
    }
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn pdf(size: usize) -> Vec<u8> {
    let mut bytes = b"%PDF-1.7\n".to_vec();
    bytes.resize(size, 7);
    bytes
}

fn input(bytes: &[u8]) -> Value {
    json!({
        "purpose": "finance_contract_attachment",
        "target": { "contract_id": "one" },
        "size_bytes": bytes.len(),
        "sha256": hex(bytes),
    })
}

impl Api {
    async fn send_as(&self, actor: &Actor, mut request: Request) -> Answer {
        let kind = ActiveCompanyKind(CompanyKind::GrainMerchant);
        if request.extensions().get::<ActiveCompanyKind>().is_none() {
            request.extensions_mut().insert(kind);
        }
        let (mut parts, body) = request.into_parts();
        parts.extensions.insert(actor.caller().clone());
        parts.extensions.insert(actor.clone());
        let response = self
            .router
            .clone()
            .oneshot(Request::from_parts(parts, body))
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        Answer {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn open_as(&self, actor: &Actor, input: &Value) -> Answer {
        let request = Request::builder()
            .method(Method::POST)
            .uri("/uploads")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(input.to_string()))
            .unwrap();
        self.send_as(actor, request).await
    }

    async fn open(&self, input: &Value) -> Answer {
        self.open_as(&self.actor, input).await
    }

    async fn opened(&self, bytes: &[u8]) -> String {
        let answer = self.open(&input(bytes)).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.body);
        answer.body["data"]["id"].as_str().unwrap().to_string()
    }

    async fn listed(&self, actor: &Actor) -> Answer {
        let request = Request::builder()
            .uri("/uploads")
            .body(Body::empty())
            .unwrap();
        self.send_as(actor, request).await
    }

    async fn bare(&self, actor: &Actor, method: Method, id: &str) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(format!("/uploads/{id}"))
            .body(Body::empty())
            .unwrap();
        self.send_as(actor, request).await
    }

    async fn part_as(&self, actor: &Actor, id: &str, n: &str, bytes: &[u8]) -> Answer {
        self.raw_part(actor, id, n, Some(bytes.len()), &hex(bytes), bytes)
            .await
    }

    async fn part(&self, id: &str, n: i32, bytes: &[u8]) -> Answer {
        self.part_as(&self.actor, id, &n.to_string(), bytes).await
    }

    async fn raw_part(
        &self,
        actor: &Actor,
        id: &str,
        n: &str,
        length: Option<usize>,
        digest: &str,
        bytes: &[u8],
    ) -> Answer {
        let mut request = Request::builder()
            .method(Method::PUT)
            .uri(format!("/uploads/{id}/parts/{n}"))
            .header("Part-Sha256", digest);
        if let Some(length) = length {
            request = request.header(header::CONTENT_LENGTH, length);
        }
        let request = request.body(Body::from(bytes.to_vec())).unwrap();
        self.send_as(actor, request).await
    }
}

#[sqlx::test]
async fn a_file_opens_resumes_completes_and_cancels(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(MEGABYTE + 3);

    let opened = api.open(&input(&bytes)).await;

    assert_eq!(opened.status, StatusCode::CREATED);
    let data = opened.body["data"].as_object().unwrap();
    let fields: BTreeSet<&str> = data.keys().map(String::as_str).collect();
    assert_eq!(
        fields,
        BTreeSet::from([
            "id",
            "purpose",
            "size_bytes",
            "part_size",
            "parts_total",
            "received",
            "state",
            "expires_at",
        ])
    );
    assert_eq!(data["purpose"], "finance_contract_attachment");
    assert_eq!(data["part_size"], 1_048_576);
    assert_eq!(data["parts_total"], 2);
    assert_eq!(data["received"], json!([]));
    assert_eq!(data["state"], "open");
    assert!(data["expires_at"].as_str().unwrap().ends_with('Z'));
    let id = data["id"].as_str().unwrap();

    let first = api.part(id, 1, &bytes[..MEGABYTE]).await;
    assert_eq!(first.status, StatusCode::OK);
    let part = first.body["data"].as_object().unwrap();
    assert_eq!(part.len(), 3);
    assert_eq!(part["received"], json!([1]));
    assert_eq!(part["state"], "open");
    assert_ne!(part["expires_at"], data["expires_at"]);

    let resumed = api.open(&input(&bytes)).await;
    assert_eq!(resumed.status, StatusCode::OK);
    assert_eq!(resumed.body["data"]["id"], id);
    assert_eq!(resumed.body["data"]["received"], json!([1]));

    let last = api.part(id, 2, &bytes[MEGABYTE..]).await;
    assert_eq!(last.body["data"]["state"], "complete");
    let read = api.bare(&api.actor, Method::GET, id).await;
    assert_eq!(read.body["data"]["received"], json!([1, 2]));

    for _ in 0..2 {
        let canceled = api.bare(&api.actor, Method::DELETE, id).await;
        assert_eq!(canceled.status, StatusCode::NO_CONTENT);
    }
    let late = api.part(id, 2, &bytes[MEGABYTE..]).await;
    assert_eq!(late.code(), (410, "upload_expired"));
}

#[sqlx::test]
async fn only_a_user_session_reaches_the_uploads(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(100);
    let id = api.opened(&bytes).await;
    let company_id = api.actor.company_id();

    for actor in [
        api.actor.clone().with_assistant_connection(Uuid::now_v7()),
        Actor::integration(None, Uuid::now_v7(), company_id, BTreeSet::new()),
        Actor::system(None, company_id),
    ] {
        for answer in [
            api.open_as(&actor, &json!({ "malformed": true })).await,
            api.listed(&actor).await,
            api.part_as(&actor, &id, "1", &bytes).await,
            api.bare(&actor, Method::GET, &id).await,
            api.bare(&actor, Method::DELETE, &id).await,
            api.open_as(&actor, &input(&bytes)).await,
        ] {
            assert_eq!(answer.code(), (403, "forbidden"));
        }
    }
    assert_eq!(api.precheck.calls.lock().unwrap().len(), 1);
    assert!(api.storage.keys().is_empty());
}

#[sqlx::test]
async fn another_members_or_companys_upload_answers_as_unknown(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(100);
    let id = api.opened(&bytes).await;
    let member =
        |user_id, company_id| Actor::user(None, user_id, company_id, true, BTreeSet::new());
    let unknown = api
        .bare(&api.actor, Method::GET, &Uuid::now_v7().to_string())
        .await;
    assert_eq!(unknown.code(), (404, "not_found"));

    for actor in [
        member(Uuid::now_v7(), api.actor.company_id()),
        member(api.actor.user_id().unwrap(), Uuid::now_v7()),
    ] {
        for answer in [
            api.part_as(&actor, &id, "1", &bytes).await,
            api.bare(&actor, Method::GET, &id).await,
            api.bare(&actor, Method::DELETE, &id).await,
        ] {
            assert_eq!(answer.status, StatusCode::NOT_FOUND);
            assert_eq!(answer.body, unknown.body);
        }
    }
    let kept = api.bare(&api.actor, Method::GET, &id).await;
    assert_eq!(kept.body["data"]["state"], "open");
}

#[sqlx::test]
async fn a_member_lists_the_uploads_left_behind_and_cancels_them(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(2 * MEGABYTE);
    let id = api.opened(&bytes).await;
    let sent = api.part(&id, 1, &bytes[..MEGABYTE]).await;
    let company = Uuid::now_v7();
    let member = |company_id| {
        let user_id = api.actor.user_id().unwrap();
        Actor::user(None, user_id, company_id, true, BTreeSet::new())
    };

    let here = api.listed(&api.actor).await;
    let elsewhere = api.listed(&member(company)).await;

    assert_eq!(here.status, StatusCode::OK, "{}", here.body);
    let last_activity_at = here.body["data"][0]["last_activity_at"].clone();
    assert!(last_activity_at.as_str().unwrap().ends_with('Z'));
    assert_eq!(
        here.body,
        json!({
            "data": [{
                "id": id,
                "purpose": "finance_contract_attachment",
                "size_bytes": 2 * MEGABYTE,
                "received_bytes": MEGABYTE,
                "state": "open",
                "last_activity_at": last_activity_at,
                "expires_at": sent.body["data"]["expires_at"],
            }],
            "meta": {
                "limit_bytes": 104_857_600,
                "held_bytes": 2 * MEGABYTE,
                "held_elsewhere_bytes": 0,
            },
        })
    );
    assert_eq!(
        elsewhere.body,
        json!({
            "data": [],
            "meta": {
                "limit_bytes": 104_857_600,
                "held_bytes": 0,
                "held_elsewhere_bytes": 2 * MEGABYTE,
            },
        })
    );

    let canceled = api.bare(&api.actor, Method::DELETE, &id).await;
    assert_eq!(canceled.status, StatusCode::NO_CONTENT);
    assert!(api.storage.keys().is_empty());
    let after = api.listed(&api.actor).await;
    assert_eq!(after.body["data"], json!([]));
    assert_eq!(after.body["meta"]["held_bytes"], 0);
}

#[sqlx::test]
async fn an_open_is_checked_before_the_module_and_by_it(pool: PgPool) {
    let api = api(pool).await;
    let changed = |field: &str, value: Value| {
        let mut input = input(&pdf(100));
        input[field] = value;
        input
    };
    let digest = hex(b"");

    for (input, field) in [
        (changed("purpose", json!("unknown")), "purpose"),
        (changed("purpose", json!("payroll_run_document")), "purpose"),
        (changed("size_bytes", json!(0)), "size_bytes"),
        (changed("size_bytes", json!(-1)), "size_bytes"),
        (
            changed("size_bytes", json!(20 * MEGABYTE + 1)),
            "size_bytes",
        ),
        (changed("sha256", json!(digest.to_uppercase())), "sha256"),
        (changed("sha256", json!(digest[1..])), "sha256"),
        (changed("sha256", json!(format!("{digest}0"))), "sha256"),
        (
            changed("sha256", json!(format!("g{}", &digest[1..]))),
            "sha256",
        ),
    ] {
        let answer = api.open(&input).await;
        assert_eq!(answer.code(), (422, "invalid"), "{input}");
        assert_eq!(answer.field(), field, "{input}");
    }
    assert_eq!(
        api.open(&changed("size_bytes", json!(20 * MEGABYTE + 1)))
            .await
            .body["error"]["message"],
        "O arquivo passa de 20 MB."
    );
    assert_eq!(
        api.open(&changed("file_name", json!("a.pdf"))).await.code(),
        (400, "bad_request")
    );
    assert!(api.precheck.calls.lock().unwrap().is_empty());

    for (contract, code) in [
        ("full", (422, "attachment_limit")),
        ("gone", (404, "not_found")),
        ("closed", (403, "forbidden")),
    ] {
        let target = changed("target", json!({ "contract_id": contract }));
        assert_eq!(api.open(&target).await.code(), code);
    }
    let calls = api.precheck.calls.lock().unwrap().clone();
    assert_eq!(calls[0], (json!({ "contract_id": "full" }), 100));
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM upload.sessions")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
}

#[sqlx::test]
async fn a_purpose_is_unknown_to_a_company_of_a_kind_its_route_does_not_serve(pool: PgPool) {
    let api = api(pool).await;

    for purpose in UploadPurpose::ALL.iter().copied() {
        for kind in [CompanyKind::Farm, CompanyKind::GrainMerchant] {
            let served = kind == CompanyKind::GrainMerchant
                || purpose != UploadPurpose::FinanceServiceContractAttachment;
            assert_eq!(company_kinds(purpose).contains(&kind), served, "{purpose}");
            let calls = api.precheck.calls.lock().unwrap().len();
            let mut input = input(&pdf(100));
            input["purpose"] = json!(purpose.as_str());
            input["target"] = json!({ "contract_id": kind.as_str() });
            let request = Request::post("/uploads")
                .extension(ActiveCompanyKind(kind))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(input.to_string()))
                .unwrap();
            let answer = api.send_as(&api.actor, request).await;
            if !served {
                assert_eq!(answer.code(), (404, "not_found"), "{purpose} {kind:?}");
                assert_eq!(api.precheck.calls.lock().unwrap().len(), calls);
            } else if purpose == UploadPurpose::PayrollRunDocument {
                assert_eq!(answer.field(), "purpose");
            } else {
                assert_eq!(answer.status, StatusCode::CREATED, "{purpose} {kind:?}");
            }
        }
    }
}

#[sqlx::test]
async fn a_company_kind_not_served_answers_as_the_target_route_does(pool: PgPool) {
    let api = api(pool).await;
    let farm = || ActiveCompanyKind(CompanyKind::Farm);
    let mut input = input(&pdf(100));
    input["purpose"] = json!("finance_service_contract_attachment");
    let open = Request::post("/uploads")
        .extension(farm())
        .extension(api.actor.caller().clone())
        .extension(api.actor.clone())
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(input.to_string()))
        .unwrap();
    let target = Request::post("/target")
        .extension(farm())
        .body(Body::empty())
        .unwrap();
    let served = crate::middleware::company_kind::serving(
        Router::new().route("/target", post(|| async { "ok" })),
        finance::SERVICE_COMPANY_KINDS,
    );

    let mut answers = Vec::new();
    for (router, request) in [(api.router.clone(), open), (served, target)] {
        let response = router.oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        answers.push((parts.status, parts.headers, body));
    }

    assert_eq!(answers[0].0, StatusCode::NOT_FOUND);
    assert_eq!(answers[0], answers[1]);
}

#[sqlx::test]
async fn a_resume_runs_the_modules_checks_again(pool: PgPool) {
    let api = api(pool).await;
    let input = input(&pdf(100));
    assert_eq!(api.open(&input).await.status, StatusCode::CREATED);
    assert_eq!(api.open(&input).await.status, StatusCode::OK);
    assert_eq!(api.precheck.calls.lock().unwrap().len(), 2);

    *api.precheck.denied.lock().unwrap() = true;

    assert_eq!(api.open(&input).await.code(), (403, "forbidden"));
}

#[sqlx::test]
async fn an_open_takes_a_body_of_at_most_sixteen_kilobytes(pool: PgPool) {
    let api = api(pool).await;
    let mut input = input(&pdf(100));
    input["target"]["padding"] = json!("x".repeat(15 * 1024));
    assert_eq!(api.open(&input).await.status, StatusCode::CREATED);
    let calls = api.precheck.calls.lock().unwrap().len();

    input["target"]["padding"] = json!("x".repeat(16 * 1024));
    let refused = api.open(&input).await;

    assert_eq!(refused.code(), (400, "bad_request"));
    assert_eq!(api.precheck.calls.lock().unwrap().len(), calls);
}

#[sqlx::test]
async fn a_part_is_refused_by_the_state_then_the_size_then_the_order_or_the_content(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(MEGABYTE + 3);
    let id = api.opened(&bytes).await;
    let other = vec![9; MEGABYTE];

    assert_eq!(api.part(&id, 2, b"size").await.code(), (422, "invalid"));
    assert_eq!(api.part(&id, 2, b"abc").await.code(), (409, "part_order"));
    let first = api.part(&id, 1, &bytes[..MEGABYTE]).await;
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(api.part(&id, 1, b"size").await.code(), (422, "invalid"));
    assert_eq!(api.part(&id, 1, &other).await.code(), (409, "conflict"));

    api.bare(&api.actor, Method::DELETE, &id).await;
    for (number, part) in [(1, &b"size"[..]), (1, &other[..]), (9, b"abc")] {
        let ended = api.part(&id, number, part).await;
        assert_eq!(ended.code(), (410, "upload_expired"));
    }
}

#[sqlx::test]
async fn a_member_above_the_room_is_told_so(pool: PgPool) {
    let api = api(pool).await;
    for number in 0..5 {
        let mut input = input(&[number]);
        input["size_bytes"] = json!(20 * MEGABYTE);
        assert_eq!(api.open(&input).await.status, StatusCode::CREATED);
    }

    let refused = api.open(&input(b"one more")).await;

    assert_eq!(refused.code(), (429, "upload_budget"));
    assert_eq!(
        refused.body["error"]["message"],
        "Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo."
    );

    let user_id = api.actor.user_id().unwrap();
    let elsewhere = Actor::user(None, user_id, Uuid::now_v7(), true, BTreeSet::new());
    let refused = api.open_as(&elsewhere, &input(b"one more")).await;
    assert_eq!(refused.code(), (429, "upload_budget"));
    assert_eq!(
        refused.body["error"]["message"],
        "Você já tem 100 MB de arquivos sendo enviados, contando os de outra companhia. Termine ou cancele um envio e tente de novo."
    );
}

#[sqlx::test]
async fn a_part_of_another_number_size_or_digest_is_refused_and_not_stored(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(MEGABYTE + 3);
    let id = api.opened(&bytes).await;
    let first = &bytes[..MEGABYTE];
    let actor = &api.actor;
    let length = Some(MEGABYTE);
    let digest = hex(first);

    for (case, answer) in [
        ("n 0", api.part_as(actor, &id, "0", first).await),
        ("n 3", api.part_as(actor, &id, "3", first).await),
        ("short", api.part_as(actor, &id, "1", &first[1..]).await),
        ("long", api.part_as(actor, &id, "1", &bytes).await),
        (
            "no length",
            api.raw_part(actor, &id, "1", None, &digest, first).await,
        ),
        (
            "body longer than its length",
            api.raw_part(actor, &id, "1", length, &digest, &bytes).await,
        ),
        (
            "body shorter than its length",
            api.raw_part(actor, &id, "1", length, &digest, &first[1..])
                .await,
        ),
        (
            "another digest",
            api.raw_part(actor, &id, "1", length, &hex(b"other"), first)
                .await,
        ),
        (
            "malformed digest",
            api.raw_part(actor, &id, "1", length, "abc", first).await,
        ),
    ] {
        assert_eq!(answer.code(), (422, "invalid"), "{case}");
        assert_eq!(answer.field(), "part", "{case}");
    }
    assert!(api.storage.keys().is_empty());
    assert_eq!(api.part(&id, 1, first).await.status, StatusCode::OK);
}

#[sqlx::test]
async fn part_one_goes_first(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(MEGABYTE + 3);
    let id = api.opened(&bytes).await;

    let early = api.part(&id, 2, &bytes[MEGABYTE..]).await;

    assert_eq!(early.code(), (409, "part_order"));
    assert!(api.storage.keys().is_empty());
}

#[sqlx::test]
async fn a_part_already_stored_is_answered_without_writing(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(100);
    let id = api.opened(&bytes).await;
    api.part(&id, 1, &bytes).await;
    api.storage.fail_puts(true);
    let mut other = bytes.clone();
    other[50] = 0;

    let again = api.part(&id, 1, &bytes).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["data"]["state"], "complete");
    assert_eq!(api.part(&id, 1, &other).await.code(), (409, "conflict"));

    let target =
        UploadTargetKey(Sha256::digest(json!({ "contract_id": "one" }).to_string()).into());
    let purpose = UploadPurpose::FinanceContractAttachment;
    let file = api
        .staged
        .claim(&api.actor, id.parse().unwrap(), purpose, &target)
        .await
        .unwrap();
    let held = api.part(&id, 1, &bytes).await;
    assert_eq!(held.body["data"]["state"], "claimed");
    assert!(
        !held
            .body
            .to_string()
            .contains(&file.claim.lease_id.to_string())
    );
    let cancel = api.bare(&api.actor, Method::DELETE, &id).await;
    assert_eq!(cancel.code(), (409, "upload_in_use"));
    assert!(
        !cancel
            .body
            .to_string()
            .contains(&file.claim.lease_id.to_string())
    );
}

#[sqlx::test]
async fn a_first_part_of_a_refused_type_or_size_ends_the_upload_and_stores_nothing(pool: PgPool) {
    let api = api(pool).await;
    let gif = b"GIF89a and more".to_vec();
    let mut photo = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10];
    photo.resize(MEGABYTE, 1);

    let id = api.opened(&gif).await;
    let refused = api.part(&id, 1, &gif).await;
    assert_eq!(refused.code(), (422, "invalid"));
    assert_eq!(refused.field(), "file");
    assert_eq!(
        refused.body["error"]["message"],
        "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)."
    );
    assert_eq!(api.part(&id, 1, &gif).await.code(), (410, "upload_expired"));

    let mut large = input(&photo);
    large["size_bytes"] = json!(10 * MEGABYTE + 1);
    let opened = api.open(&large).await;
    let id = opened.body["data"]["id"].as_str().unwrap();
    let refused = api.part(id, 1, &photo).await;
    assert_eq!(refused.body["error"]["message"], "A foto passa de 10 MB.");
    let shown = api.bare(&api.actor, Method::GET, id).await;
    assert_eq!(shown.body["data"]["state"], "failed");
    assert!(api.storage.keys().is_empty());
}

#[sqlx::test]
async fn an_overdue_upload_takes_no_part(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(100);
    let id = api.opened(&bytes).await;
    sqlx::query("UPDATE upload.sessions SET expires_at = now() - interval '1 second'")
        .execute(&api.pool)
        .await
        .unwrap();

    assert_eq!(
        api.part(&id, 1, &bytes).await.code(),
        (410, "upload_expired")
    );
    let shown = api.bare(&api.actor, Method::GET, &id).await;
    assert_eq!(shown.body["data"]["state"], "expired");
    assert_eq!(api.open(&input(&bytes)).await.status, StatusCode::CREATED);
}

#[sqlx::test]
async fn a_storage_failure_answers_bad_gateway(pool: PgPool) {
    let api = api(pool).await;
    let bytes = pdf(100);
    let id = api.opened(&bytes).await;
    api.storage.fail_puts(true);

    let failed = api.part(&id, 1, &bytes).await;

    assert_eq!(failed.code(), (502, "gateway_error"));
    api.storage.fail_puts(false);
    assert_eq!(api.part(&id, 1, &bytes).await.status, StatusCode::OK);
    let key = format!("upload/{}/{id}.1", api.actor.company_id());
    assert!(api.storage.get(&key).await.unwrap().is_some());
}
