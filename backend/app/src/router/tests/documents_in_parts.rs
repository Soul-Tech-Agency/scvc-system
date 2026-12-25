//! ADR 0029 over the real router and Postgres: a document sent in parts, and a request cut while
//! it settles its upload, whose release runs at the same time.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use sha2::{Digest, Sha256};

use super::*;

const BOUNDARY: &str = "parts-boundary";
const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";
const SETTLE_LOCK: i64 = 81;

struct Sending {
    api: Running,
    token: String,
    company: String,
    title: String,
    key: String,
    id: String,
}

async fn sent_in_parts(pool: PgPool) -> Sending {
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
    let digest: String = Sha256::digest(PDF)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let (status, _, opened) = api
        .call(
            "POST",
            "/uploads",
            Some(&token),
            Some(&company),
            Some(json!({
                "purpose": "finance_document",
                "target": { "links": [{ "target": "title", "id": title }], "type": "boleto" },
                "size_bytes": PDF.len(),
                "sha256": digest,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{opened}");
    let id = opened["data"]["id"].as_str().unwrap().to_string();
    let part = Request::builder()
        .method("PUT")
        .uri(format!("/uploads/{id}/parts/1"))
        .header("origin", "https://app.example.com")
        .header("cookie", format!("session={token}"))
        .header("x-company-id", &company)
        .header("content-length", PDF.len())
        .header("part-sha256", digest)
        .body(Body::from(PDF))
        .unwrap();
    let stored = api.router.clone().oneshot(part).await.unwrap();
    assert_eq!(stored.status(), StatusCode::OK);
    Sending {
        api,
        token,
        company,
        title,
        key: Uuid::now_v7().to_string(),
        id,
    }
}

impl Sending {
    fn attach(&self) -> impl Future<Output = (StatusCode, Value)> + Send + 'static {
        let links = json!([{ "target": "title", "id": self.title }]).to_string();
        let fields = [
            ("type", "boleto"),
            ("links", &links),
            ("upload_id", &self.id),
            ("file_name", "boleto.pdf"),
        ]
        .map(|(name, value)| {
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
        })
        .concat();
        let request = Request::builder()
            .method("POST")
            .uri("/documents")
            .header("origin", "https://app.example.com")
            .header("cookie", format!("session={}", self.token))
            .header("x-company-id", &self.company)
            .header("idempotency-key", &self.key)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(format!("{fields}--{BOUNDARY}--\r\n")))
            .unwrap();
        let answer = self.api.router.clone().oneshot(request);
        async move {
            let response = answer.await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice(&bytes).unwrap())
        }
    }

    async fn state(&self) -> String {
        sqlx::query_scalar("SELECT state FROM upload.sessions WHERE id = $1::uuid")
            .bind(&self.id)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    async fn documents(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM finance.documents WHERE company_id = $1::uuid")
            .bind(&self.company)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    /// How many statements over the upload wait in Postgres for a lock.
    async fn wait_for(&self, statements: i64) {
        for _ in 0..2_400 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND query LIKE 'UPDATE upload.sessions%'",
            )
            .fetch_one(&self.api.pool)
            .await
            .unwrap();
            if waiting == statements {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never {statements} statements waiting");
    }

    /// Cuts the request while its settle waits in Postgres, lets the release of the dropped claim
    /// wait behind it, then lets both go: `end` is how the settle's statement ends.
    async fn cut_while_settling(&self, end: &'static str) -> String {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE FUNCTION upload.hold() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
               PERFORM pg_advisory_xact_lock({SETTLE_LOCK});
               {end};
             END $$;
             CREATE TRIGGER hold BEFORE UPDATE ON upload.sessions
               FOR EACH ROW WHEN (NEW.state = 'settled') EXECUTE FUNCTION upload.hold();"
        )))
        .execute(&self.api.pool)
        .await
        .unwrap();
        let mut gate = self.api.pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(SETTLE_LOCK)
            .execute(&mut *gate)
            .await
            .unwrap();

        let request = tokio::spawn(self.attach());
        self.wait_for(1).await;
        request.abort();
        assert!(request.await.unwrap_err().is_cancelled());
        self.wait_for(2).await;
        assert_eq!(self.state().await, "claimed");
        assert_eq!(self.documents().await, 1);
        gate.rollback().await.unwrap();
        self.wait_for(0).await;
        sqlx::raw_sql("DROP TRIGGER hold ON upload.sessions")
            .execute(&self.api.pool)
            .await
            .unwrap();
        self.state().await
    }
}

#[sqlx::test]
async fn a_document_sent_in_parts_is_attached_and_its_retry_finds_it(pool: PgPool) {
    let sending = sent_in_parts(pool).await;

    let (status, created) = sending.attach().await;
    let (again, replayed) = sending.attach().await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(again, StatusCode::OK, "{replayed}");
    assert_eq!(replayed["data"]["id"], created["data"]["id"]);
    assert_eq!(sending.state().await, "settled");
    assert_eq!(sending.documents().await, 1);
}

#[sqlx::test]
async fn a_request_cut_while_it_settles_ends_the_upload_when_the_settle_wins(pool: PgPool) {
    let sending = sent_in_parts(pool).await;

    assert_eq!(sending.cut_while_settling("RETURN NEW").await, "settled");

    let (status, replayed) = sending.attach().await;
    assert_eq!(status, StatusCode::OK, "{replayed}");
    assert_eq!(sending.state().await, "settled");
    assert_eq!(sending.documents().await, 1);
}

#[sqlx::test]
async fn a_request_cut_while_it_settles_is_ended_by_the_retry_when_the_release_wins(pool: PgPool) {
    let sending = sent_in_parts(pool).await;

    let end = "RAISE EXCEPTION 'the settle is lost'";
    assert_eq!(sending.cut_while_settling(end).await, "complete");

    let (status, replayed) = sending.attach().await;
    assert_eq!(status, StatusCode::OK, "{replayed}");
    assert_eq!(sending.state().await, "settled");
    assert_eq!(sending.documents().await, 1);
}
