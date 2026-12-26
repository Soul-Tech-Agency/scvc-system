use std::io::Cursor;

use image::{DynamicImage, ImageFormat, RgbImage};
use sha2::{Digest, Sha256};
use shared_kernel::AssistantReach;
use shared_kernel::export::{ExportContent, ExportEntry};
use shared_kernel::storage::{MediaType, StagedContent, StagedUploadState, UploadPurpose};

use super::*;
use crate::application::usecases::quote_file::precheck::quote_file_key;
use crate::infra::database::export::export_company_page;
use crate::infra::quote_file_precheck;

pub(super) const PDF: &[u8] = b"%PDF-1.7 orcamento";
const EDITOR: &[&str] = &["purchase_request:read", "quote:read", "quote:update"];
const QUOTER: &[&str] = &[
    "purchase_request:read",
    "purchase_request:create",
    "quote:read",
    "quote:create",
];

fn photo() -> Vec<u8> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(RgbImage::new(400, 8))
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    bytes
}

pub(super) fn files_uri(request: &str, quote: &str) -> String {
    format!("/purchase-requests/{request}/quotes/{quote}/files")
}

fn file_uri(request: &str, quote: &str, file: &Value) -> String {
    format!(
        "{}/{}",
        files_uri(request, quote),
        file["id"].as_str().unwrap()
    )
}

impl Api {
    fn stage(
        &self,
        actor: &Actor,
        request: &str,
        quote: &str,
        media_type: MediaType,
        bytes: &[u8],
    ) -> Uuid {
        self.uploads.stage(
            actor,
            StagedContent {
                purpose: UploadPurpose::ProcurementQuoteFile,
                target: quote_file_key(request.parse().unwrap(), quote.parse().unwrap()),
                media_type,
                sha256: Sha256::digest(bytes).into(),
                bytes: bytes.to_vec(),
            },
        )
    }

    async fn attach(
        &self,
        actor: &Actor,
        request: &str,
        quote: &str,
        upload_id: Uuid,
    ) -> (StatusCode, Value) {
        let body = json!({ "upload_id": upload_id, "file_name": "C:\\docs\\Orçamento.pdf" });
        self.as_actor(
            actor.clone(),
            Method::POST,
            &files_uri(request, quote),
            Some(body),
        )
        .await
    }

    pub(super) async fn sent(
        &self,
        actor: &Actor,
        request: &str,
        quote: &str,
        media: MediaType,
        bytes: &[u8],
    ) -> Value {
        let upload = self.stage(actor, request, quote, media, bytes);
        let (status, body) = self.attach(actor, request, quote, upload).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }

    async fn raw(&self, actor: &Actor, uri: &str) -> axum::response::Response {
        let mut request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor.clone());
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn status(&self, actor: &Actor, method: Method, uri: &str) -> StatusCode {
        self.as_actor(actor.clone(), method, uri, None).await.0
    }

    async fn quoted_in_task(&self, task_id: Uuid) -> (String, String) {
        let (status, body) = self
            .register_for(&self.owner(), task_id, Some(first_quote()))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let text = |value: &Value| value.as_str().unwrap().to_string();
        (
            text(&body["data"]["id"]),
            text(&body["data"]["quotes"][0]["id"]),
        )
    }

    async fn quoted_by(&self, actor: &Actor) -> (String, String) {
        let id = self.register("Areia").await["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (status, body) = self
            .as_actor(
                actor.clone(),
                Method::POST,
                &format!("/purchase-requests/{id}/quotes"),
                Some(first_quote()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let quote = body["data"]["quotes"][0]["id"].as_str().unwrap();
        (id, quote.to_string())
    }

    async fn can_send(&self, actor: &Actor, request: &str, quote: &str) -> Value {
        let (status, body) = self
            .as_actor(actor.clone(), Method::GET, &files_uri(request, quote), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["meta"]["can_send"].clone()
    }

    async fn file_actions(&self) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE payload->'payload'->>'entity' = 'quote_file'
             ORDER BY created_at, id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn the_task_s_responsible_sends_sees_and_removes_a_file_and_the_audit_keeps_it(pool: PgPool) {
    let api = api(&pool).await;
    let (joao, task_id) = api.own_task();
    api.members.named(joao.user_id().unwrap(), "João");
    let (id, quote) = api.quoted_in_task(task_id).await;

    let pdf = api.sent(&joao, &id, &quote, MediaType::Pdf, PDF).await;
    let picture = api.sent(&joao, &id, &quote, MediaType::Png, &photo()).await;
    let again = api.stage(&joao, &id, &quote, MediaType::Pdf, PDF);
    let (same, answer) = api.attach(&joao, &id, &quote, again).await;
    let (_, listed) = api
        .as_actor(joao.clone(), Method::GET, &files_uri(&id, &quote), None)
        .await;
    let shown = api.raw(&joao, &file_uri(&id, &quote, &picture)).await;
    let preview = api
        .raw(
            &joao,
            &format!("{}/preview", file_uri(&id, &quote, &picture)),
        )
        .await;
    let downloaded = api.raw(&joao, &file_uri(&id, &quote, &pdf)).await;

    assert_eq!(pdf["name"], "Orçamento.pdf");
    assert_eq!(pdf["size_bytes"], PDF.len());
    assert_eq!(pdf["details"]["kind"], "pdf");
    assert_eq!(pdf["details"]["uploaded_by_name"], "João");
    assert_eq!(pdf["details"]["removable"], true);
    assert_eq!((same, &answer["data"]), (StatusCode::OK, &pdf));
    assert_eq!(api.uploads.state(again), Some(StagedUploadState::Settled));
    assert_eq!(listed["data"], json!([pdf, picture]));
    let name = number(1).replace('/', "-");
    assert_eq!(
        shown.headers()["content-disposition"],
        format!("inline; filename=\"cotacao-{name}.png\"").as_str()
    );
    assert_eq!(preview.headers()["content-type"], "image/jpeg");
    assert_eq!(
        downloaded.headers()["content-disposition"],
        format!("attachment; filename=\"cotacao-{name}.pdf\"").as_str()
    );
    assert_eq!(downloaded.headers()["content-security-policy"], "sandbox");
    let bytes = to_bytes(downloaded.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes, PDF);
    assert_eq!(api.storage.keys().len(), 3);

    let uri = file_uri(&id, &quote, &pdf);
    assert_eq!(
        api.status(&joao, Method::DELETE, &uri).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api.status(&joao, Method::DELETE, &uri).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(api.storage.keys().len(), 2);
    let version = api
        .ok(Method::GET, &format!("/purchase-requests/{id}"), None)
        .await["version"]
        .clone();
    assert_eq!(version, 0);
    let actions = api.file_actions().await;
    let names: Vec<&str> = actions
        .iter()
        .map(|action| action["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "procurement.quote_file.send",
            "procurement.quote_file.send",
            "procurement.quote_file.remove"
        ]
    );
    for action in &actions {
        assert_eq!(action["personal_fields"], json!(["/original_name"]));
        assert_eq!(action["read_permission"], "quote:read");
    }
    assert_eq!(actions[2]["after"]["original_name"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn who_does_not_see_the_price_does_not_see_the_file(pool: PgPool) {
    let api = api(&pool).await;
    let (joao, task_id) = api.own_task();
    let (bia, other_task) = api.own_task();
    let (id, quote) = api.quoted_in_task(task_id).await;
    let (other, other_quote) = api.quoted_in_task(other_task).await;
    let file = api.sent(&joao, &id, &quote, MediaType::Pdf, PDF).await;
    let uri = file_uri(&id, &quote, &file);
    let all = [
        files_uri(&id, &quote),
        uri.clone(),
        format!("{uri}/preview"),
    ];
    let someone = Uuid::now_v7();
    let key = Actor::integration(
        None,
        Uuid::now_v7(),
        api.company_id,
        EDITOR
            .iter()
            .map(|permission| permission.to_string())
            .collect(),
    );

    for actor in [
        &bia,
        &api.member(someone, &["purchase_request:read"]),
        &api.member(someone, &["quote:read", "quote:update"]),
        &key,
    ] {
        for uri in &all {
            assert_eq!(
                api.status(actor, Method::GET, uri).await,
                StatusCode::FORBIDDEN,
                "{uri}"
            );
        }
        assert_eq!(
            api.status(actor, Method::DELETE, &uri).await,
            StatusCode::FORBIDDEN
        );
        let (status, _) = api.attach(actor, &id, &quote, Uuid::now_v7()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    let reader = api.member(someone, &["purchase_request:read", "quote:read"]);
    let (_, seen) = api
        .as_actor(reader.clone(), Method::GET, &all[0], None)
        .await;
    assert_eq!(seen["data"][0]["details"]["removable"], false);
    assert_eq!(seen["meta"]["can_send"], false);
    let (_, seen) = api.as_actor(joao.clone(), Method::GET, &all[0], None).await;
    assert_eq!(seen["meta"]["can_send"], true);
    assert_eq!(
        api.status(&reader, Method::DELETE, &uri).await,
        StatusCode::FORBIDDEN
    );
    let (status, _) = api.attach(&reader, &id, &quote, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let stranger = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());
    for (actor, uri) in [
        (&stranger, uri.clone()),
        (&api.owner(), file_uri(&other, &other_quote, &file)),
        (&api.owner(), file_uri(&id, &other_quote, &file)),
    ] {
        for method in [Method::GET, Method::DELETE] {
            assert_eq!(
                api.status(actor, method, &uri).await,
                StatusCode::NOT_FOUND,
                "{uri}"
            );
        }
    }

    api.tasks.take(task_id, joao.user_id().unwrap());
    assert_eq!(
        api.status(&joao, Method::GET, &uri).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        api.status(&joao, Method::DELETE, &uri).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(api.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_assistant_gets_only_the_name_and_the_size(pool: PgPool) {
    let api = api(&pool).await;
    let (joao, task_id) = api.own_task();
    let (id, quote) = api.quoted_in_task(task_id).await;
    let file = api.sent(&joao, &id, &quote, MediaType::Pdf, PDF).await;
    let assistant = |scope: &[&str]| {
        Actor::assistant(
            None,
            joao.user_id().unwrap(),
            api.company_id,
            false,
            BTreeSet::new(),
            AssistantReach::Only(
                scope
                    .iter()
                    .map(|permission| permission.to_string())
                    .collect(),
            ),
            Uuid::now_v7(),
        )
    };
    let uri = files_uri(&id, &quote);

    let (status, seen) = api
        .as_actor(assistant(EDITOR), Method::GET, &uri, None)
        .await;
    let blind = api
        .status(&assistant(&["purchase_request:read"]), Method::GET, &uri)
        .await;

    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(
        seen["data"],
        json!([{
            "id": file["id"],
            "name": "Orçamento.pdf",
            "size_bytes": PDF.len(),
            "details": null
        }])
    );
    assert_eq!(seen["meta"]["can_send"], false);
    assert_eq!(blind, StatusCode::FORBIDDEN);
    let file = file_uri(&id, &quote, &file);
    for (method, uri) in [
        (Method::GET, file.clone()),
        (Method::GET, format!("{file}/preview")),
        (Method::DELETE, file),
    ] {
        assert_eq!(
            api.status(&assistant(EDITOR), method, &uri).await,
            StatusCode::FORBIDDEN
        );
    }
}

#[sqlx::test(migrations = false)]
async fn once_the_store_is_chosen_only_quote_update_removes_and_a_canceled_request_takes_no_change(
    pool: PgPool,
) {
    let api = api(&pool).await;
    api.require_approval().await;
    let (joao, task_id) = api.own_task();
    let (id, quote) = api.quoted_in_task(task_id).await;
    let mine = api.sent(&joao, &id, &quote, MediaType::Pdf, PDF).await;
    let ana = api.member(Uuid::now_v7(), EDITOR);
    let hers = api
        .sent(&ana, &id, &quote, MediaType::Pdf, b"%PDF-1.7 da Ana")
        .await;
    assert_eq!(
        api.status(&joao, Method::DELETE, &file_uri(&id, &quote, &hers))
            .await,
        StatusCode::FORBIDDEN
    );
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/choose"),
        Some(json!({ "quote_id": quote, "version": 0 })),
    )
    .await;

    let late = api
        .sent(&joao, &id, &quote, MediaType::Pdf, b"%PDF-1.7 nota")
        .await;
    assert_eq!(late["details"]["removable"], false);
    let uri = file_uri(&id, &quote, &mine);
    assert_eq!(
        api.status(&joao, Method::DELETE, &uri).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        api.status(&ana, Method::DELETE, &uri).await,
        StatusCode::NO_CONTENT
    );

    let (status, canceled) = api
        .owner_call(
            Method::POST,
            &format!("/purchase-requests/{id}/undo-choice"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{canceled}");
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/cancel"),
        Some(json!({ "reason": "Não precisa" })),
    )
    .await;
    let (removed, answer) = api
        .as_actor(
            ana.clone(),
            Method::DELETE,
            &file_uri(&id, &quote, &hers),
            None,
        )
        .await;
    assert_eq!(removed, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&answer), ("purchase_request_canceled", None));
    let (sent, answer) = api.attach(&ana, &id, &quote, Uuid::now_v7()).await;
    assert_eq!(sent, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&answer), ("purchase_request_canceled", None));
    let (_, seen) = api
        .as_actor(ana.clone(), Method::GET, &files_uri(&id, &quote), None)
        .await;
    assert_eq!(seen["meta"]["can_send"], false);
    assert_eq!(
        api.status(&ana, Method::GET, &file_uri(&id, &quote, &hers))
            .await,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = false)]
async fn two_files_at_once_never_pass_the_5_and_a_refused_one_leaves_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let owner = api.owner();
    let (id, [quote, ..]) = api.quoted().await;
    for index in 0..4 {
        let bytes = format!("%PDF-1.7 {index}");
        api.sent(&owner, &id, &quote, MediaType::Pdf, bytes.as_bytes())
            .await;
    }
    for (media, bytes) in [
        (MediaType::Zip, b"PK nothing".as_slice()),
        (MediaType::Png, b"not a photo"),
    ] {
        let upload = api.stage(&owner, &id, &quote, media, bytes);
        let (status, answer) = api.attach(&owner, &id, &quote, upload).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(error(&answer), ("invalid", Some("file")));
        assert_eq!(api.uploads.state(upload), Some(StagedUploadState::Complete));
    }
    assert_eq!(api.storage.keys().len(), 4);
    let first = api.stage(&owner, &id, &quote, MediaType::Pdf, PDF);
    let second = api.stage(&owner, &id, &quote, MediaType::Pdf, b"%PDF-1.7 outro");

    let (one, other) = tokio::join!(
        api.attach(&owner, &id, &quote, first),
        api.attach(&owner, &id, &quote, second)
    );

    let refused = [&one, &other]
        .into_iter()
        .find(|(status, _)| *status != StatusCode::CREATED)
        .unwrap();
    assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&refused.1), ("quote_file_limit", None));
    assert_eq!(
        refused.1["error"]["message"],
        "Esta cotação já tem 5 arquivos."
    );
    assert_eq!(api.storage.keys().len(), 5);
}

#[sqlx::test(migrations = false)]
async fn removing_a_quote_deletes_its_files_and_the_audit_keeps_what_they_were(pool: PgPool) {
    let api = api(&pool).await;
    let owner = api.owner();
    let (id, [a, b, _]) = api.quoted().await;
    let gone = api.sent(&owner, &id, &a, MediaType::Pdf, PDF).await;
    api.sent(&owner, &id, &a, MediaType::Png, &photo()).await;
    let kept = api.sent(&owner, &id, &b, MediaType::Pdf, PDF).await;
    api.status(&owner, Method::DELETE, &file_uri(&id, &a, &gone))
        .await;

    api.ok(
        Method::DELETE,
        &format!("/purchase-requests/{id}/quotes/{a}"),
        None,
    )
    .await;

    let key = format!(
        "procurement/{}/{}",
        api.company_id,
        kept["id"].as_str().unwrap()
    );
    assert_eq!(api.storage.keys(), [key]);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM procurement.quote_files")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    let removal: Value = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'procurement.quote.remove'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let files = removal["before"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["kind"], "photo");
    assert!(
        removal["personal_fields"]
            .as_array()
            .unwrap()
            .contains(&json!("/files/0/original_name"))
    );
    assert_eq!(removal["read_permission"], "quote:read");
}

#[sqlx::test(migrations = false)]
async fn the_files_are_exported_and_the_purge_of_the_company_deletes_them(pool: PgPool) {
    let api = api(&pool).await;
    let owner = api.owner();
    let (id, [a, ..]) = api.quoted().await;
    let removed = api.sent(&owner, &id, &a, MediaType::Pdf, PDF).await;
    api.sent(&owner, &id, &a, MediaType::Png, &photo()).await;
    let late = api
        .sent(&owner, &id, &a, MediaType::Pdf, b"%PDF-1.7 outro")
        .await;
    api.status(&owner, Method::DELETE, &file_uri(&id, &a, &removed))
        .await;
    let foreign = format!("procurement/{}/{}", Uuid::now_v7(), Uuid::now_v7());
    api.storage.insert(&foreign, b"other");

    let (entries, more) = export_company_page(&pool, api.company_id, 1).await.unwrap();

    assert!(!more);
    let folder = format!(
        "compras_internas/arquivos/pedido-{}",
        number(1).replace('/', "-")
    );
    let (path, late_path) = (format!("{folder}/1.png"), format!("{folder}/2.pdf"));
    let paths = |entries: &[ExportEntry]| -> Vec<String> {
        entries
            .iter()
            .filter(|entry| matches!(entry.content(), ExportContent::Stored { .. }))
            .map(|entry| entry.path().to_string())
            .collect()
    };
    assert_eq!(paths(&entries), [path.clone(), late_path.clone()]);
    let csv = entries
        .iter()
        .find(|entry| entry.path() == "compras_internas/arquivos.csv")
        .unwrap();
    let text = String::from_utf8_lossy(csv.bytes()).to_string();
    assert_eq!(text.lines().count(), 4);
    assert!(text.contains(";PDF;;PDF;"), "{text}");
    assert!(text.contains(&path), "{text}");

    let row = text
        .lines()
        .find(|line| line.contains(late["id"].as_str().unwrap()))
        .unwrap();
    assert!(row.contains(&late_path), "{row}");

    let photo_id: Uuid =
        sqlx::query_scalar("SELECT id FROM procurement.quote_files WHERE kind = 'photo'")
            .fetch_one(&pool)
            .await
            .unwrap();
    api.status(
        &owner,
        Method::DELETE,
        &file_uri(&id, &a, &json!({ "id": photo_id })),
    )
    .await;
    let (after, more) = export_company_page(&pool, api.company_id, 2).await.unwrap();
    assert!(after.is_empty() && !more);

    api.deliver(
        "CompanyPurged",
        &EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: api.company_id,
            },
        ),
    )
    .await;
    assert_eq!(api.storage.keys(), [foreign]);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM procurement.quote_files")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrations = false)]
async fn the_upload_is_checked_when_it_opens_as_when_it_is_attached(pool: PgPool) {
    use shared_kernel::storage::UploadPrecheck;

    let api = api(&pool).await;
    let (joao, task_id) = api.own_task();
    let (bia, _) = api.own_task();
    let (id, quote) = api.quoted_in_task(task_id).await;
    let check = quote_file_precheck(pool.clone(), api.members.clone(), api.tasks.clone());
    let target = json!({ "request_id": id, "quote_id": quote });

    let key = check.check(&joao, &target, 100).await.unwrap();

    assert!(key == quote_file_key(id.parse().unwrap(), quote.parse().unwrap()));
    assert!(check.check(&bia, &target, 100).await.is_err());
    assert!(check.check(&joao, &target, 21 * 1024 * 1024).await.is_err());
    let elsewhere = json!({ "request_id": id, "quote_id": Uuid::now_v7() });
    assert!(check.check(&joao, &elsewhere, 100).await.is_err());
    let unknown = json!({ "request_id": id, "quote_id": quote, "x": 1 });
    assert!(check.check(&joao, &unknown, 100).await.is_err());
}

#[sqlx::test(migrations = false)]
async fn who_registered_the_quote_sends_to_it_and_removes_only_what_he_sent(pool: PgPool) {
    use shared_kernel::storage::UploadPrecheck;

    let api = api(&pool).await;
    let ana = api.member(Uuid::now_v7(), QUOTER);
    let (id, quote) = api.quoted_by(&ana).await;
    let check = quote_file_precheck(pool.clone(), api.members.clone(), api.tasks.clone());
    let target = json!({ "request_id": id, "quote_id": quote });

    assert_eq!(api.can_send(&ana, &id, &quote).await, true);
    assert!(check.check(&ana, &target, 100).await.is_ok());
    let mine = api.sent(&ana, &id, &quote, MediaType::Pdf, PDF).await;
    let owners = api
        .sent(&api.owner(), &id, &quote, MediaType::Pdf, b"%PDF-1.7 outro")
        .await;

    let (_, seen) = api
        .as_actor(ana.clone(), Method::GET, &files_uri(&id, &quote), None)
        .await;
    assert_eq!(seen["data"][0]["details"]["removable"], true);
    assert_eq!(seen["data"][1]["details"]["removable"], false);
    assert_eq!(
        api.status(&ana, Method::DELETE, &file_uri(&id, &quote, &owners))
            .await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        api.status(&ana, Method::DELETE, &file_uri(&id, &quote, &mine))
            .await,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test(migrations = false)]
async fn the_first_quote_of_a_new_request_takes_files_from_who_registered_it(pool: PgPool) {
    let api = api(&pool).await;
    let ana = api.member(Uuid::now_v7(), QUOTER);
    let (status, body) = api
        .as_actor(
            ana.clone(),
            Method::POST,
            "/purchase-requests",
            Some(json!({
                "item": "Areia",
                "quantity": "10",
                "unit": "bag",
                "requested_by": "Ana",
                "quote": first_quote(),
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["data"]["id"].as_str().unwrap();
    let quote = body["data"]["quotes"][0]["id"].as_str().unwrap();

    api.sent(&ana, id, quote, MediaType::Pdf, PDF).await;
}

#[sqlx::test(migrations = false)]
async fn a_quote_of_someone_else_or_with_no_author_takes_no_file_by_quote_create(pool: PgPool) {
    use shared_kernel::storage::UploadPrecheck;

    let api = api(&pool).await;
    let ana = api.member(Uuid::now_v7(), QUOTER);
    let bia = api.member(Uuid::now_v7(), QUOTER);
    let (id, quote) = api.quoted_by(&ana).await;
    let check = quote_file_precheck(pool.clone(), api.members.clone(), api.tasks.clone());
    let target = json!({ "request_id": id, "quote_id": quote });
    let (corrected, _) = api
        .as_actor(
            api.member(bia.user_id().unwrap(), &[QUOTER, EDITOR].concat()),
            Method::PATCH,
            &format!("/purchase-requests/{id}/quotes/{quote}"),
            Some(json!({ "freight": 0 })),
        )
        .await;
    assert_eq!(corrected, StatusCode::OK);

    assert_eq!(api.can_send(&bia, &id, &quote).await, false);
    assert_eq!(api.can_send(&ana, &id, &quote).await, true);
    assert!(check.check(&bia, &target, 100).await.is_err());
    let (status, _) = api.attach(&bia, &id, &quote, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    sqlx::query("UPDATE procurement.quotes SET registered_by = NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(api.can_send(&ana, &id, &quote).await, false);
    assert!(check.check(&ana, &target, 100).await.is_err());
    let (status, _) = api.attach(&ana, &id, &quote, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn a_permission_lost_between_the_upload_and_the_add_refuses_the_file(pool: PgPool) {
    let api = api(&pool).await;
    let ana = api.member(Uuid::now_v7(), QUOTER);
    let (id, quote) = api.quoted_by(&ana).await;
    let upload = api.stage(&ana, &id, &quote, MediaType::Pdf, PDF);

    for missing in ["purchase_request:read", "quote:read", "quote:create"] {
        let left: Vec<&str> = QUOTER
            .iter()
            .copied()
            .filter(|permission| *permission != missing)
            .collect();
        let now = api.member(ana.user_id().unwrap(), &left);
        let (status, _) = api.attach(&now, &id, &quote, upload).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{missing}");
    }
    assert_eq!(api.uploads.state(upload), Some(StagedUploadState::Complete));
    assert!(api.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn who_registered_the_quote_does_not_reach_it_from_another_company(pool: PgPool) {
    let api = api(&pool).await;
    let ana = api.member(Uuid::now_v7(), QUOTER);
    let (id, quote) = api.quoted_by(&ana).await;
    let elsewhere = Actor::user(
        None,
        ana.user_id().unwrap(),
        Uuid::now_v7(),
        false,
        QUOTER.iter().map(|p| p.to_string()).collect(),
    );

    let (status, _) = api.attach(&elsewhere, &id, &quote, Uuid::now_v7()).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        api.status(&elsewhere, Method::GET, &files_uri(&id, &quote))
            .await,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrations = false)]
async fn who_registered_the_quote_removes_nothing_once_the_store_is_chosen_nor_sends_when_canceled(
    pool: PgPool,
) {
    let api = api(&pool).await;
    api.require_approval().await;
    let ana = api.member(Uuid::now_v7(), QUOTER);
    let (id, quote) = api.quoted_by(&ana).await;
    let mine = api.sent(&ana, &id, &quote, MediaType::Pdf, PDF).await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/choose"),
        Some(json!({ "quote_id": quote })),
    )
    .await;

    let late = api
        .sent(&ana, &id, &quote, MediaType::Pdf, b"%PDF-1.7 nota")
        .await;
    assert_eq!(late["details"]["removable"], false);
    assert_eq!(
        api.status(&ana, Method::DELETE, &file_uri(&id, &quote, &mine))
            .await,
        StatusCode::FORBIDDEN
    );

    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/undo-choice"),
        None,
    )
    .await;
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/cancel"),
        Some(json!({ "reason": "Não precisa" })),
    )
    .await;
    assert_eq!(api.can_send(&ana, &id, &quote).await, false);
    let (status, answer) = api.attach(&ana, &id, &quote, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&answer), ("purchase_request_canceled", None));
}

#[sqlx::test(migrations = false)]
async fn the_assistant_and_a_key_send_nothing_to_a_quote_they_registered(pool: PgPool) {
    let api = api(&pool).await;
    let permissions: BTreeSet<String> = QUOTER.iter().map(|p| p.to_string()).collect();
    let assistant = Actor::assistant(
        None,
        Uuid::now_v7(),
        api.company_id,
        false,
        permissions.clone(),
        AssistantReach::Only(permissions.clone()),
        Uuid::now_v7(),
    );
    let key = Actor::integration(None, Uuid::now_v7(), api.company_id, permissions);

    let (id, quote) = api.quoted_by(&assistant).await;
    assert_eq!(api.can_send(&assistant, &id, &quote).await, false);
    let (status, _) = api.attach(&assistant, &id, &quote, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (id, quote) = api.quoted_by(&key).await;
    let (status, _) = api.attach(&key, &id, &quote, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let authors: Vec<Option<Uuid>> =
        sqlx::query_scalar("SELECT registered_by FROM procurement.quotes ORDER BY created_at, id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(authors, [assistant.user_id(), None]);
}
