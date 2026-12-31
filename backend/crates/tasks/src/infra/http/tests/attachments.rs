use axum::http::HeaderMap;
use image::ImageFormat;
use shared_kernel::events::{CompanyPurged, EventEnvelope};

use super::*;
use crate::application::usecases::attachment::test_photo::photo;

mod in_parts;

const BOUNDARY: &str = "x-tasks-boundary";

fn form(part: &str, bytes: &[u8]) -> Body {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{part}\"; filename=\"foto.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    Body::from(body)
}

impl Api {
    async fn upload_part(
        &self,
        who: As,
        observation: &Value,
        part: &str,
        bytes: &[u8],
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!(
                "/observations/{}/attachments",
                observation["id"].as_str().unwrap()
            ))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(form(part, bytes))
            .unwrap();
        let response = self.raw(who, request).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn upload(&self, who: As, observation: &Value, bytes: &[u8]) -> (StatusCode, Value) {
        self.upload_part(who, observation, "file", bytes).await
    }

    async fn fetch(&self, who: As, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let request = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        let response = self.raw(who, request).await;
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, bytes.to_vec())
    }

    async fn inspection(&self) -> Value {
        let area = self.area("Barracão").await;
        let sector = self.sector(&area, "Oficina", 7, vec![]).await;
        self.observe(&sector, "ok", None).await
    }
}

fn file_uri(observation: &Value, attachment: &Value) -> String {
    format!(
        "/observations/{}/attachments/{}",
        observation["id"].as_str().unwrap(),
        attachment["id"].as_str().unwrap()
    )
}

fn mp4() -> Vec<u8> {
    let mut bytes = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1".to_vec();
    bytes.resize(2_000, 7);
    bytes
}

#[sqlx::test(migrations = false)]
async fn a_photo_is_sent_listed_on_its_observation_and_served_with_its_preview(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let jpeg = photo(2048, 1536, ImageFormat::Jpeg);

    let (status, sent) = api.upload(As::Owner, &observation, &jpeg).await;
    let (_, read) = api
        .owner(
            Method::GET,
            &format!("/observations/{}", observation["id"].as_str().unwrap()),
            None,
        )
        .await;
    let uri = file_uri(&observation, &sent["data"]);
    let (file_status, headers, file) = api.fetch(As::Owner, &uri).await;
    let (preview_status, preview_headers, preview) =
        api.fetch(As::Owner, &format!("{uri}/preview")).await;

    assert_eq!(status, StatusCode::CREATED, "{sent}");
    let data = &sent["data"];
    assert_eq!(data["kind"], "photo");
    assert_eq!(data["content_type"], "image/jpeg");
    assert_eq!(data["size_bytes"], jpeg.len());
    assert_eq!(data["uploaded_by"]["name"], "Ana");
    assert_eq!(data["removed_by"], Value::Null);
    let key = format!("tasks/{}/{}", api.company_id, data["id"].as_str().unwrap());
    assert_eq!(api.storage.keys(), [key.clone(), format!("{key}.preview")]);
    assert_eq!(read["data"]["attachments"][0]["id"], data["id"]);
    assert_eq!(file_status, StatusCode::OK);
    assert_eq!(file, jpeg);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(
        headers["content-disposition"],
        format!(
            "inline; filename=\"{}-1.jpg\"",
            observation["date"].as_str().unwrap()
        )
    );
    assert_eq!(headers["cache-control"], "private, max-age=86400");
    assert_eq!(preview_status, StatusCode::OK);
    assert_eq!(preview_headers["content-type"], "image/jpeg");
    assert_eq!(image::load_from_memory(&preview).unwrap().width(), 320);
    let sends: Vec<_> = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.action == "tasks.attachment.send")
        .collect();
    assert_eq!(sends.len(), 1);
    assert!(!sends[0].after.as_ref().unwrap().to_string().contains(&key));
}

#[sqlx::test(migrations = false)]
async fn a_video_has_no_preview(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;

    let (status, sent) = api.upload(As::Owner, &observation, &mp4()).await;
    let uri = file_uri(&observation, &sent["data"]);
    let (_, headers, bytes) = api.fetch(As::Owner, &uri).await;
    let (preview, ..) = api.fetch(As::Owner, &format!("{uri}/preview")).await;

    assert_eq!(status, StatusCode::CREATED, "{sent}");
    assert_eq!(sent["data"]["kind"], "video");
    assert_eq!(headers["content-type"], "video/mp4");
    assert_eq!(bytes, mp4());
    assert_eq!(preview, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn small_files_never_crash_the_upload(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let tiny = mp4()[..40].to_vec();
    let kilobyte = mp4()[..1024].to_vec();

    let (one_status, one) = api.upload(As::Owner, &observation, b"x").await;
    let (tiny_status, tiny_sent) = api.upload(As::Owner, &observation, &tiny).await;
    let (kilobyte_status, kilobyte_sent) = api.upload(As::Owner, &observation, &kilobyte).await;
    let (_, _, tiny_stored) = api
        .fetch(As::Owner, &file_uri(&observation, &tiny_sent["data"]))
        .await;
    let (_, _, kilobyte_stored) = api
        .fetch(As::Owner, &file_uri(&observation, &kilobyte_sent["data"]))
        .await;

    assert_eq!(one_status, StatusCode::UNPROCESSABLE_ENTITY, "{one}");
    assert_eq!(
        error_of(&one),
        (
            "file",
            "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        )
    );
    assert_eq!(tiny_status, StatusCode::CREATED, "{tiny_sent}");
    assert_eq!(tiny_sent["data"]["size_bytes"], 40);
    assert_eq!(tiny_stored, tiny);
    assert_eq!(kilobyte_status, StatusCode::CREATED, "{kilobyte_sent}");
    assert_eq!(kilobyte_sent["data"]["size_bytes"], 1024);
    assert_eq!(kilobyte_stored, kilobyte);
}

#[sqlx::test(migrations = false)]
async fn refuses_other_files_unknown_parts_and_bodies_that_are_not_multipart(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;

    let (pdf_status, pdf) = api
        .upload(
            As::Owner,
            &observation,
            b"%PDF-1.7\n%\xe2\xe3\xcf\xd3 the rest",
        )
        .await;
    let (part_status, _) = api
        .upload_part(As::Owner, &observation, "photo", &mp4())
        .await;
    let extra = [
        mp4(),
        format!("\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nx")
            .into_bytes(),
    ]
    .concat();
    let (extra_status, _) = api
        .upload_part(As::Owner, &observation, "file", &extra)
        .await;
    let (json_status, _) = api
        .owner(
            Method::POST,
            &format!(
                "/observations/{}/attachments",
                observation["id"].as_str().unwrap()
            ),
            Some(json!({ "file": "x" })),
        )
        .await;

    assert_eq!(pdf_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&pdf),
        (
            "file",
            "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        )
    );
    assert_eq!(part_status, StatusCode::BAD_REQUEST);
    assert_eq!(extra_status, StatusCode::BAD_REQUEST);
    assert_eq!(json_status, StatusCode::BAD_REQUEST);
    assert!(api.storage.keys().is_empty());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.attachments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrations = false)]
async fn an_eleventh_photo_and_a_fourth_video_answer_attachment_limit(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let png = photo(8, 8, ImageFormat::Png);
    for _ in 0..10 {
        assert_eq!(
            api.upload(As::Owner, &observation, &png).await.0,
            StatusCode::CREATED
        );
    }
    for _ in 0..3 {
        assert_eq!(
            api.upload(As::Owner, &observation, &mp4()).await.0,
            StatusCode::CREATED
        );
    }

    let (photo_status, photo_body) = api.upload(As::Owner, &observation, &png).await;
    let (video_status, video_body) = api.upload(As::Owner, &observation, &mp4()).await;

    assert_eq!(photo_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(photo_body["error"]["code"], "attachment_limit");
    assert_eq!(video_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(video_body["error"]["code"], "attachment_limit");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.attachments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 13);
}

#[sqlx::test(migrations = false)]
async fn who_cannot_read_the_observation_gets_403_and_another_company_404(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let (_, sent) = api
        .upload(As::Owner, &observation, &photo(8, 8, ImageFormat::Png))
        .await;
    let uri = file_uri(&observation, &sent["data"]);

    let (member, ..) = api.fetch(As::Member(api.joao, &[]), &uri).await;
    let (member_preview, ..) = api
        .fetch(As::Member(api.joao, &[]), &format!("{uri}/preview"))
        .await;
    let (reader, ..) = api
        .fetch(As::Member(api.joao, &["observation:read"]), &uri)
        .await;
    let (elsewhere, ..) = api.fetch(As::Stranger, &uri).await;
    let (sender, _) = api
        .upload(
            As::Member(api.joao, &["observation:read"]),
            &observation,
            &mp4(),
        )
        .await;

    assert_eq!(member, StatusCode::FORBIDDEN);
    assert_eq!(member_preview, StatusCode::FORBIDDEN);
    assert_eq!(reader, StatusCode::OK);
    assert_eq!(elsewhere, StatusCode::NOT_FOUND);
    assert_eq!(sender, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn the_sender_removes_a_photo_for_good_and_the_observation_says_who(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let (_, sent) = api
        .upload(As::Owner, &observation, &photo(8, 8, ImageFormat::Png))
        .await;
    let uri = file_uri(&observation, &sent["data"]);

    let (forbidden, _) = api
        .call(
            As::Member(api.joao, &["observation:read"]),
            Method::DELETE,
            &uri,
            None,
        )
        .await;
    let (status, removed) = api.owner(Method::DELETE, &uri, None).await;
    let (again, _) = api.owner(Method::DELETE, &uri, None).await;
    let (_, read) = api
        .owner(
            Method::GET,
            &format!("/observations/{}", observation["id"].as_str().unwrap()),
            None,
        )
        .await;
    let (file, ..) = api.fetch(As::Owner, &uri).await;

    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(removed["data"]["removed_by"]["name"], "Ana");
    assert!(removed["data"]["removed_at"].is_string());
    assert_eq!(again, StatusCode::NOT_FOUND);
    assert_eq!(read["data"]["attachments"][0]["removed_by"]["name"], "Ana");
    assert_eq!(file, StatusCode::NOT_FOUND);
    assert!(api.storage.keys().is_empty());
    let removals: Vec<_> = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.action == "tasks.attachment.remove")
        .collect();
    assert_eq!(removals.len(), 1);
    let after = removals[0].after.as_ref().unwrap();
    assert_eq!(after["removed_by"], api.ana.to_string());
    assert!(after["sha256"].is_string());
    assert!(!after.to_string().contains("tasks/"));
}

#[sqlx::test(migrations = false)]
async fn the_days_report_lists_each_observations_attachments(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    api.upload(As::Owner, &observation, &photo(8, 8, ImageFormat::Png))
        .await;

    let (status, report) = api
        .owner(
            Method::GET,
            &format!("/daily-reports/{}", observation["date"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{report}");
    let found = &report["data"]["areas"][0]["sectors"][0]["points"][0]["observations"][0];
    assert_eq!(found["attachments"][0]["kind"], "photo");
}

#[sqlx::test(migrations = false)]
async fn the_export_lists_the_files_and_streams_them_from_the_bucket(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let (_, sent) = api
        .upload(As::Owner, &observation, &photo(8, 8, ImageFormat::Png))
        .await;
    let (_, removed) = api.upload(As::Owner, &observation, &mp4()).await;
    api.owner(
        Method::DELETE,
        &file_uri(&observation, &removed["data"]),
        None,
    )
    .await;

    let (entries, more) = crate::export_company_page(&pool, api.company_id, 1)
        .await
        .unwrap();
    api.owner(Method::DELETE, &file_uri(&observation, &sent["data"]), None)
        .await;
    let (after, _) = crate::export_company_page(&pool, api.company_id, 2)
        .await
        .unwrap();

    assert!(!more);
    assert!(after.is_empty());
    let files: Vec<_> = entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.content(),
                shared_kernel::export::ExportContent::Stored { .. }
            )
        })
        .collect();
    let csv = entries
        .iter()
        .find(|entry| entry.path() == "tarefas/fotos_e_videos.csv")
        .unwrap();
    let text = String::from_utf8_lossy(csv.bytes()).to_string();
    assert_eq!(text.lines().count(), 3, "{text}");
    assert_eq!(files.len(), 1);
    let path = files[0].path();
    assert!(
        path.starts_with(&format!(
            "tarefas/fotos-e-videos/{}/Barracao/Oficina/sem-ponto/",
            observation["date"].as_str().unwrap()
        )),
        "{path}"
    );
    assert!(path.ends_with("-1.png"), "{path}");
    assert!(text.contains(path));
    let key = format!(
        "tasks/{}/{}",
        api.company_id,
        sent["data"]["id"].as_str().unwrap()
    );
    assert!(matches!(
        files[0].content(),
        shared_kernel::export::ExportContent::Stored { key: found } if *found == key
    ));
}

#[sqlx::test(migrations = false)]
async fn company_purged_deletes_the_companys_folder_and_rows(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    api.upload(As::Owner, &observation, &photo(8, 8, ImageFormat::Png))
        .await;
    let other = format!("tasks/{}/{}", Uuid::now_v7(), Uuid::now_v7());
    api.storage.insert(&other, b"other");
    let subscriber = &crate::subscribers(pool.clone(), api.storage.clone())[0];
    let event = EventEnvelope::new(
        &Caller::system(None),
        &CompanyPurged {
            company_id: api.company_id,
        },
    );

    subscriber.handle(&event).await.unwrap();

    assert_eq!(api.storage.keys(), [other]);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.attachments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

fn counted_form(
    head: Vec<u8>,
    chunk: bytes::Bytes,
    chunks: usize,
    read: Arc<std::sync::atomic::AtomicUsize>,
) -> Body {
    use futures_util::StreamExt;
    let opening = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"video.mp4\"\r\nContent-Type: video/mp4\r\n\r\n"
    )
    .into_bytes();
    let parts = std::iter::once(bytes::Bytes::from([opening, head].concat()))
        .chain(std::iter::repeat_n(chunk, chunks))
        .chain(std::iter::once(bytes::Bytes::from(format!(
            "\r\n--{BOUNDARY}--\r\n"
        ))));
    Body::from_stream(futures_util::stream::iter(parts).map(move |part| {
        read.fetch_add(part.len(), std::sync::atomic::Ordering::SeqCst);
        Ok::<_, std::io::Error>(part)
    }))
}

async fn send_counted(api: &Api, who: As, observation_id: &str, body: Body) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("/observations/{observation_id}/attachments"))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(body)
        .unwrap();
    let response = api.raw(who, request).await;
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrations = false)]
async fn a_75_mb_video_stops_at_the_limit_and_nothing_is_stored(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let read = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let body = counted_form(
        mp4(),
        bytes::Bytes::from(vec![7u8; 1024 * 1024]),
        75,
        read.clone(),
    );

    let (status, body) =
        send_counted(&api, As::Owner, observation["id"].as_str().unwrap(), body).await;

    assert!(read.load(std::sync::atomic::Ordering::SeqCst) <= 62 * 1024 * 1024);
    assert!(api.storage.keys().is_empty());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.attachments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invalid");
    assert_eq!(
        body["error"]["message"],
        "O vídeo passa de 60 MB. Grave um vídeo mais curto."
    );
}

#[sqlx::test(migrations = false)]
async fn a_caller_who_may_not_send_is_answered_before_the_body_is_read(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let chunk = bytes::Bytes::from(vec![7u8; 1024 * 1024]);
    let forbidden_read = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let unknown_read = Arc::new(std::sync::atomic::AtomicUsize::new(0));

    let (forbidden, _) = send_counted(
        &api,
        As::Member(api.joao, &["observation:read"]),
        observation["id"].as_str().unwrap(),
        counted_form(mp4(), chunk.clone(), 10, forbidden_read.clone()),
    )
    .await;
    let (unknown, _) = send_counted(
        &api,
        As::Member(api.joao, &["observation:update"]),
        &Uuid::now_v7().to_string(),
        counted_form(mp4(), chunk, 10, unknown_read.clone()),
    )
    .await;

    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(unknown, StatusCode::NOT_FOUND);
    assert_eq!(forbidden_read.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(unknown_read.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(api.storage.keys().is_empty());
}

// ---- QA (independent): sizes around the sniff window, every accepted type ----

fn qa_headers() -> Vec<(&'static str, bool, Vec<u8>)> {
    // (name, is_video, minimal valid header)
    vec![
        ("jpeg", false, vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]),
        ("png", false, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec()),
        ("webp", false, b"RIFF\x24\0\0\0WEBPVP8 ".to_vec()),
        ("mp4", true, b"\0\0\0\x18ftypisom\0\0\0\0isomavc1".to_vec()),
        ("mov", true, b"\0\0\0\x14ftypqt  \0\0\0\0qt  ".to_vec()),
        (
            "webm",
            true,
            b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x84webm".to_vec(),
        ),
    ]
}

#[sqlx::test(migrations = false)]
async fn qa_every_accepted_type_at_1_40_63_64_65_and_1024_bytes_never_crashes_the_upload(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let sector = api.sector(&area, "Oficina", 7, vec![]).await;
    for (name, is_video, header) in qa_headers() {
        for size in [1usize, 40, 63, 64, 65, 1024] {
            let mut bytes = header.clone();
            bytes.resize(size, 7);
            let observation = api.observe(&sector, "ok", None).await;

            let (status, sent) = api.upload(As::Owner, &observation, &bytes).await;

            let label = format!("{name} @ {size} B -> {status} {sent}");
            assert!(!status.is_server_error(), "{label}");
            if size < header.len() {
                assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{label}");
            } else if is_video {
                assert_eq!(status, StatusCode::CREATED, "{label}");
            } else {
                // A photo this small cannot be decoded for its preview: refused, never a crash.
                assert!(
                    status == StatusCode::CREATED || status == StatusCode::UNPROCESSABLE_ENTITY,
                    "{label}"
                );
            }
            if status == StatusCode::CREATED {
                assert_eq!(sent["data"]["size_bytes"], size, "{label}");
                let (served, _, stored) = api
                    .fetch(As::Owner, &file_uri(&observation, &sent["data"]))
                    .await;
                assert_eq!(served, StatusCode::OK, "{label}");
                assert_eq!(stored, bytes, "stored byte for byte: {label}");
            } else {
                let (_, listed) = api
                    .owner(
                        Method::GET,
                        &format!("/observations/{}", observation["id"].as_str().unwrap()),
                        None,
                    )
                    .await;
                assert!(
                    !listed.to_string().contains("size_bytes"),
                    "a refused upload leaves no attachment: {label} {listed}"
                );
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn qa_a_refused_tiny_file_does_not_use_up_the_observations_video_slots(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let header = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1".to_vec();
    for _ in 0..5 {
        let (status, _) = api.upload(As::Owner, &observation, b"x").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    for size in [40, 63, 64] {
        let mut bytes = header.clone();
        bytes.resize(size, 1);
        let (status, sent) = api.upload(As::Owner, &observation, &bytes).await;
        assert_eq!(status, StatusCode::CREATED, "{size}: {sent}");
    }
    let mut fourth = header.clone();
    fourth.resize(65, 1);

    let (status, body) = api.upload(As::Owner, &observation, &fourth).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "attachment_limit", "{body}");
}
