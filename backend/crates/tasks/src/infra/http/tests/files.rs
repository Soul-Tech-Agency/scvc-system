use std::io::Write;

use image::ImageFormat;
use sha2::{Digest, Sha256};
use shared_kernel::export::ExportContent;
use shared_kernel::storage::{MediaType, StagedContent, StagedUploadState, UploadPurpose};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::application::usecases::attachment::test_photo::photo;
use crate::application::usecases::task_file::precheck::task_file_key;

const NOBODY: &[&str] = &[];
const PDF: &[u8] = b"%PDF-1.7 orcamento";

fn id_of(value: &Value) -> Uuid {
    value["id"].as_str().unwrap().parse().unwrap()
}

fn files_uri(task: &Value) -> String {
    format!("/tasks/{}/files", id_of(task))
}

fn file_uri(task: &Value, file: &Value) -> String {
    format!("{}/{}", files_uri(task), id_of(file))
}

fn office(part: &str) -> Vec<u8> {
    let types = format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Override PartName=\"/word/document.xml\" ContentType=\"{part}\"/></Types>"
    );
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in [
        ("[Content_Types].xml", types.as_str()),
        ("word/document.xml", "<x/>"),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

impl Api {
    fn stage(&self, user_id: Uuid, task: &Value, media_type: MediaType, bytes: &[u8]) -> Uuid {
        let actor = Actor::user(None, user_id, self.company_id, false, BTreeSet::new());
        self.uploads.stage(
            &actor,
            StagedContent {
                purpose: UploadPurpose::TasksTaskFile,
                target: task_file_key(id_of(task)),
                media_type,
                sha256: Sha256::digest(bytes).into(),
                bytes: bytes.to_vec(),
            },
        )
    }

    async fn attach(&self, who: As, task: &Value, upload_id: Uuid) -> (StatusCode, Value) {
        let body = json!({ "upload_id": upload_id, "file_name": "C:\\docs\\Orçamento.pdf" });
        self.call(who, Method::POST, &files_uri(task), Some(body))
            .await
    }

    async fn sent(&self, user_id: Uuid, task: &Value, media: MediaType, bytes: &[u8]) -> Value {
        let upload = self.stage(user_id, task, media, bytes);
        let (status, body) = self.attach(As::Member(user_id, NOBODY), task, upload).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }

    async fn get_raw(&self, who: As, uri: &str) -> axum::response::Response {
        let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        self.raw(who, request).await
    }
}

#[sqlx::test(migrations = false)]
async fn a_responsible_sends_each_kind_and_the_file_never_goes_out_by_its_name(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let joao = As::Member(api.joao, NOBODY);
    let word = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";

    let pdf = api.sent(api.joao, &task, MediaType::Pdf, PDF).await;
    let picture = photo(400, 8, ImageFormat::Png);
    let photo = api.sent(api.joao, &task, MediaType::Png, &picture).await;
    let word = api
        .sent(api.joao, &task, MediaType::Zip, &office(word))
        .await;
    let (_, listed) = api.call(joao, Method::GET, &files_uri(&task), None).await;
    let shown = api.get_raw(joao, &file_uri(&task, &photo)).await;
    let preview = api
        .get_raw(joao, &format!("{}/preview", file_uri(&task, &photo)))
        .await;
    let no_preview = api
        .get_raw(joao, &format!("{}/preview", file_uri(&task, &pdf)))
        .await;
    let downloaded = api.get_raw(joao, &file_uri(&task, &pdf)).await;

    assert_eq!(pdf["kind"], "pdf");
    assert_eq!(pdf["name"], "Orçamento.pdf");
    assert_eq!(pdf["uploaded_by"]["name"], "João");
    assert_eq!(pdf["removable"], true);
    assert_eq!(photo["kind"], "photo");
    assert_eq!(word["kind"], "word");
    assert_eq!(listed["data"], json!([pdf, photo, word]));
    assert_eq!(
        shown.headers()["content-disposition"],
        "inline; filename=\"tarefa-1.png\""
    );
    assert_eq!(preview.headers()["content-type"], "image/jpeg");
    assert_eq!(no_preview.status(), StatusCode::NOT_FOUND);
    let headers = downloaded.headers();
    assert_eq!(
        headers["content-disposition"],
        "attachment; filename=\"tarefa-1.pdf\""
    );
    assert_eq!(headers["content-security-policy"], "sandbox");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    let bytes = to_bytes(downloaded.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes, PDF);
    let key = format!("tasks/{}/{}", api.company_id, id_of(&pdf));
    assert_eq!(api.storage.object(&key).unwrap(), PDF);
    assert_eq!(api.storage.keys().len(), 4);
}

#[sqlx::test(migrations = false)]
async fn who_cannot_open_the_task_neither_sees_nor_sends_nor_removes(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let other_task = api.task(&area, vec![api.joao], None).await;
    let file = api.sent(api.joao, &task, MediaType::Pdf, PDF).await;
    let uri = file_uri(&task, &file);
    let read_only = As::Member(api.pedro, &["task:read"]);

    for (who, expected) in [
        (As::Member(api.pedro, NOBODY), StatusCode::FORBIDDEN),
        (
            As::Key(&["task:read", "task:update"]),
            StatusCode::FORBIDDEN,
        ),
        (As::Stranger, StatusCode::NOT_FOUND),
        (As::SamePersonElsewhere(api.joao), StatusCode::FORBIDDEN),
    ] {
        for uri in [files_uri(&task), uri.clone(), format!("{uri}/preview")] {
            assert_eq!(api.get_raw(who, &uri).await.status(), expected, "{uri}");
        }
        let (removed, _) = api.call(who, Method::DELETE, &uri, None).await;
        assert_eq!(removed, expected);
        let (sent, _) = api.attach(who, &task, Uuid::now_v7()).await;
        assert_ne!(sent, StatusCode::CREATED);
    }
    assert_eq!(api.get_raw(read_only, &uri).await.status(), StatusCode::OK);
    let (_, seen) = api
        .call(read_only, Method::GET, &files_uri(&task), None)
        .await;
    assert_eq!(seen["data"][0]["removable"], false);
    for method in [Method::DELETE, Method::POST] {
        let target = if method == Method::POST {
            files_uri(&task)
        } else {
            uri.clone()
        };
        let body = json!({ "upload_id": Uuid::now_v7() });
        let (status, _) = api.call(read_only, method, &target, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let elsewhere = file_uri(&other_task, &file);
    assert_eq!(
        api.get_raw(As::Owner, &elsewhere).await.status(),
        StatusCode::NOT_FOUND
    );
    let (status, _) = api.owner(Method::DELETE, &elsewhere, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(api.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_same_bytes_and_a_lost_answer_attach_once_and_the_history_and_the_audit_tell_it(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let joao = As::Member(api.joao, NOBODY);

    let file = api.sent(api.joao, &task, MediaType::Pdf, PDF).await;
    let again = api.stage(api.joao, &task, MediaType::Pdf, PDF);
    let (same, answer) = api.attach(joao, &task, again).await;
    let stored = api.storage.keys().len();
    let (removed, _) = api
        .call(joao, Method::DELETE, &file_uri(&task, &file), None)
        .await;
    let (twice, _) = api
        .call(joao, Method::DELETE, &file_uri(&task, &file), None)
        .await;
    let (_, history) = api
        .call(
            joao,
            Method::GET,
            &format!("/tasks/{}/timeline", id_of(&task)),
            None,
        )
        .await;

    assert_eq!(same, StatusCode::OK);
    assert_eq!(answer["data"], file);
    assert_eq!(api.uploads.state(again), Some(StagedUploadState::Settled));
    assert_eq!(stored, 1);
    assert_eq!(removed, StatusCode::NO_CONTENT);
    assert_eq!(twice, StatusCode::NOT_FOUND);
    assert!(api.storage.keys().is_empty());
    let entries = history["data"].as_array().unwrap();
    assert_eq!(entries[0]["kind"], "file_removed");
    assert_eq!(entries[1]["kind"], "file_added");
    assert_eq!(entries[1]["file"], json!({ "kind": "pdf", "name": null }));
    assert_eq!(entries[0]["author"]["name"], "João");
    let name: Option<String> = sqlx::query_scalar("SELECT original_name FROM tasks.task_files")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, None);
    let recorded: Vec<_> = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.entity == "task_file")
        .collect();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[0].action, "tasks.task_file.send");
    assert_eq!(recorded[1].action, "tasks.task_file.remove");
    for action in &recorded {
        assert_eq!(action.personal_fields, ["/original_name"]);
    }
}

#[sqlx::test(migrations = false)]
async fn a_refused_file_leaves_nothing_stored_and_gives_the_upload_back(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let joao = As::Member(api.joao, NOBODY);
    let macros = office("application/vnd.ms-word.document.macroEnabled.main+xml");

    for (media, bytes) in [
        (MediaType::Zip, macros),
        (MediaType::Zip, b"PK nothing".to_vec()),
        (MediaType::Png, b"not a photo".to_vec()),
    ] {
        let upload = api.stage(api.joao, &task, media, &bytes);
        let (status, answer) = api.attach(joao, &task, upload).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["field"], "file");
        assert_eq!(api.uploads.state(upload), Some(StagedUploadState::Complete));
    }
    let failing = api.stage(api.joao, &task, MediaType::Pdf, PDF);
    api.storage.fail_puts(true);
    let (status, _) = api.attach(joao, &task, failing).await;
    api.storage.fail_puts(false);
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(api.storage.keys().is_empty());
    let (status, _) = api.attach(joao, &task, failing).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn two_files_at_once_never_pass_the_20_and_more_than_100_are_exported_in_pages(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let mut tasks = Vec::new();
    for _ in 0..6 {
        tasks.push(api.task(&area, vec![api.joao], None).await);
    }
    sqlx::query(
        "INSERT INTO tasks.task_files
           (id, company_id, task_id, kind, content_type, size_bytes, sha256, original_name,
            uploaded_by, uploaded_at)
         SELECT gen_random_uuid(), company_id, id, 'pdf', 'application/pdf', 4,
                lpad(to_hex(n), 64, '0'), '=nota.pdf', requester_id, now()
         FROM tasks.tasks, generate_series(1, 19) AS n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let task = &tasks[0];
    let joao = As::Member(api.joao, NOBODY);
    let (first, second) = (
        api.stage(api.joao, task, MediaType::Pdf, PDF),
        api.stage(api.joao, task, MediaType::Pdf, b"%PDF-1.7 outro"),
    );

    let (one, other) = tokio::join!(
        api.attach(joao, task, first),
        api.attach(joao, task, second)
    );

    let refused = [&one, &other]
        .into_iter()
        .find(|(status, _)| *status != StatusCode::CREATED)
        .unwrap();
    assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&refused.1),
        ("task_file_limit", "Esta tarefa já tem 20 arquivos.")
    );
    assert_eq!(api.storage.keys().len(), 1);

    let page = |number| crate::export_company_page(&pool, api.company_id, number);
    let (tables, more) = page(1).await.unwrap();
    let (files, still_more) = page(2).await.unwrap();
    let (rest, last) = page(3).await.unwrap();
    assert!(more && still_more && !last);
    assert_eq!((files.len(), rest.len()), (100, 15));
    let csv = tables
        .iter()
        .find(|entry| entry.path() == "tarefas/arquivos.csv")
        .unwrap();
    let text = String::from_utf8_lossy(csv.bytes()).to_string();
    assert!(text.contains(";'=nota.pdf;"), "{text}");
    assert!(text.contains(files[0].path()));
    assert!(matches!(files[0].content(), ExportContent::Stored { .. }));
}
