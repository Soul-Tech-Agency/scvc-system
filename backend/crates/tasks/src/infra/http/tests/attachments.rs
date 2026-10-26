use axum::http::HeaderMap;
use image::ImageFormat;
use shared_kernel::events::{CompanyPurged, EventEnvelope};

use super::*;
use crate::application::usecases::attachment::preview::tests::photo;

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
            "Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        )
    );
    assert_eq!(part_status, StatusCode::BAD_REQUEST);
    assert_eq!(json_status, StatusCode::BAD_REQUEST);
    assert!(api.storage.keys().is_empty());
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

    let (tables, more) = crate::export_company_page(&pool, api.company_id, 1)
        .await
        .unwrap();
    let (files, last) = crate::export_company_page(&pool, api.company_id, 2)
        .await
        .unwrap();

    assert!(more);
    assert!(!last);
    let csv = tables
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
