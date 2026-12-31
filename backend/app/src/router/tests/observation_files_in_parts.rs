//! ADR 0029 S2 over the real router and Postgres: an observation's files sent in parts.
#![allow(clippy::unwrap_used)]

use sha2::{Digest, Sha256};

use super::*;

const BOUNDARY: &str = "parts-boundary";
const PART: usize = 1024 * 1024;

struct Round {
    api: Running,
    token: String,
    company: String,
    observation: String,
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Round {
    async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let mut round = Self {
            api,
            token,
            company,
            observation: String::new(),
        };
        let area = round.created("/areas", json!({ "name": "Barracão" })).await;
        let sector = json!({
            "area_id": area,
            "name": "Oficina",
            "caretaker_ids": [],
            "frequency_days": 7
        });
        let sector = round.created("/sectors", sector).await;
        let observation = json!({
            "sector_id": sector,
            "text": "Visto na ronda",
            "situation": "ok"
        });
        round.observation = round.created("/observations", observation).await;
        round
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call(method, path, Some(&self.token), Some(&self.company), body)
            .await;
        (status, answer)
    }

    async fn created(&self, path: &str, body: Value) -> String {
        let (status, answer) = self.call("POST", path, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
        answer["data"]["id"].as_str().unwrap().to_string()
    }

    async fn open(&self, size_bytes: usize, sha256: &str) -> (StatusCode, Value) {
        let upload = json!({
            "purpose": "tasks_observation_attachment",
            "target": { "observation_id": self.observation },
            "size_bytes": size_bytes,
            "sha256": sha256,
        });
        self.call("POST", "/uploads", Some(upload)).await
    }

    async fn raw(&self, request: axum::http::request::Builder, body: Body) -> (StatusCode, Value) {
        let request = request
            .header("origin", "https://app.example.com")
            .header("cookie", format!("session={}", self.token))
            .header("x-company-id", &self.company)
            .body(body)
            .unwrap();
        let response = self.api.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn part(&self, id: &str, number: usize, bytes: &[u8]) -> (StatusCode, Value) {
        let request = Request::builder()
            .method("PUT")
            .uri(format!("/uploads/{id}/parts/{number}"))
            .header("content-length", bytes.len())
            .header("part-sha256", digest(bytes));
        self.raw(request, Body::from(bytes.to_vec())).await
    }

    async fn sent(&self, bytes: &[u8]) -> String {
        let (status, opened) = self.open(bytes.len(), &digest(bytes)).await;
        assert_eq!(status, StatusCode::CREATED, "{opened}");
        let id = opened["data"]["id"].as_str().unwrap().to_string();
        for (index, part) in bytes.chunks(PART).enumerate() {
            let (status, stored) = self.part(&id, index + 1, part).await;
            assert_eq!(status, StatusCode::OK, "{stored}");
        }
        id
    }

    async fn attach(&self, id: &str) -> (StatusCode, Value) {
        let fields = [("upload_id", id), ("file_name", "ronda.mp4")]
            .map(|(name, value)| {
                format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                )
            })
            .concat();
        let request = Request::builder()
            .method("POST")
            .uri(format!("/observations/{}/attachments", self.observation))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            );
        self.raw(request, Body::from(format!("{fields}--{BOUNDARY}--\r\n")))
            .await
    }

    async fn state(&self, id: &str) -> String {
        sqlx::query_scalar("SELECT state FROM upload.sessions WHERE id = $1::uuid")
            .bind(id)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn a_video_sent_in_parts_is_attached_once_to_its_observation(pool: PgPool) {
    let round = Round::start(pool).await;
    let mut video = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1".to_vec();
    video.resize(2 * PART + 512, 7);

    let id = round.sent(&video).await;
    let (status, attached) = round.attach(&id).await;
    let (over, ended) = round.attach(&id).await;
    let again = round.sent(&video).await;
    let (same, found) = round.attach(&again).await;

    assert_eq!(status, StatusCode::CREATED, "{attached}");
    assert_eq!(attached["data"]["kind"], "video");
    assert_eq!(attached["data"]["size_bytes"], video.len());
    assert_eq!(over, StatusCode::GONE, "{ended}");
    assert_eq!(same, StatusCode::OK, "{found}");
    assert_eq!(found["data"]["id"], attached["data"]["id"]);
    for upload in [&id, &again] {
        assert_eq!(round.state(upload).await, "settled");
    }
    let kept: Vec<(String, i64)> =
        sqlx::query_as("SELECT sha256, size_bytes FROM tasks.attachments")
            .fetch_all(&round.api.pool)
            .await
            .unwrap();
    assert_eq!(kept, [(digest(&video), video.len() as i64)]);
}

#[sqlx::test]
async fn an_observations_upload_is_refused_when_it_opens_or_at_its_first_part(pool: PgPool) {
    let mut round = Round::start(pool).await;
    let mut jpeg = b"\xFF\xD8\xFF\xE0".to_vec();
    jpeg.resize(PART, 7);
    let sha256 = digest(&jpeg);

    let (opened, upload) = round.open(10 * PART + 1, &sha256).await;
    let id = upload["data"]["id"].as_str().unwrap_or_default();
    let (big_photo, message) = round.part(id, 1, &jpeg).await;
    let (too_big, limit) = round.open(60 * PART + 1, &sha256).await;
    round.observation = Uuid::now_v7().to_string();
    let (unknown, _) = round.open(PART, &sha256).await;

    assert_eq!(opened, StatusCode::CREATED, "{upload}");
    assert_eq!(big_photo, StatusCode::UNPROCESSABLE_ENTITY, "{message}");
    assert_eq!(message["error"]["message"], "A foto passa de 10 MB.");
    assert_eq!(too_big, StatusCode::UNPROCESSABLE_ENTITY, "{limit}");
    assert_eq!(
        limit["error"]["message"],
        "O vídeo passa de 60 MB. Grave um vídeo mais curto."
    );
    assert_eq!(unknown, StatusCode::NOT_FOUND);
}
