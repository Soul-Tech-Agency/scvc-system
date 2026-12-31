use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use futures_util::{Stream, StreamExt, stream};
use shared_kernel::http::error_response;
use tokio::time::Instant;

const DEFAULT: Duration = Duration::from_secs(30);
const UPLOAD: Duration = Duration::from_secs(5 * 60);
const SEFAZ: Duration = Duration::from_secs(3 * 60);
const MEDIA_UPLOAD: Duration = Duration::from_secs(10 * 60);
const PART: Duration = Duration::from_secs(50);
const CODE_CONFIRMATION: Duration = Duration::from_secs(50);
const INTERNAL: Duration = Duration::from_secs(5);
const BODY_WAIT: Duration = Duration::from_secs(30);
const BODY_BYTES_PER_SECOND: u64 = 18 * 1024;

#[derive(Default)]
struct Waited {
    micros: AtomicU64,
    received: AtomicU64,
    late: AtomicBool,
}

/// How long an upload's body kept the server waiting, put in the request's extensions for the
/// layers inside.
#[derive(Clone, Default)]
pub struct BodyWait(Arc<Waited>);

impl BodyWait {
    fn waited(&self) -> Duration {
        Duration::from_micros(self.0.micros.load(Ordering::Relaxed))
    }

    fn earned(&self) -> Duration {
        let received = self.0.received.load(Ordering::Relaxed);
        Duration::from_millis(received * 1000 / BODY_BYTES_PER_SECOND)
    }

    /// The wait beyond what the bytes received take at `BODY_BYTES_PER_SECOND`.
    pub fn lag(&self) -> Duration {
        self.waited().saturating_sub(self.earned())
    }

    fn was_late(&self) -> bool {
        self.0.late.load(Ordering::Relaxed)
    }
}

/// One read of the body: its time counts also when the read is dropped before it ends.
struct Reading<'a> {
    wait: &'a BodyWait,
    since: Instant,
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        let micros = u64::try_from(self.since.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.wait.0.micros.fetch_add(micros, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy)]
pub struct Timeouts {
    default: Duration,
    upload: Duration,
    media_upload: Duration,
    sefaz: Duration,
    part: Duration,
    code_confirmation: Duration,
}

impl Timeouts {
    pub fn new() -> Self {
        Self {
            default: DEFAULT,
            upload: UPLOAD,
            media_upload: MEDIA_UPLOAD,
            sefaz: SEFAZ,
            part: PART,
            code_confirmation: CODE_CONFIRMATION,
        }
    }

    pub fn internal() -> Self {
        Self {
            default: INTERNAL,
            upload: INTERNAL,
            media_upload: INTERNAL,
            sefaz: INTERNAL,
            part: INTERNAL,
            code_confirmation: INTERNAL,
        }
    }

    #[cfg(test)]
    pub fn with_default(default: Duration) -> Self {
        Self {
            default,
            ..Self::new()
        }
    }

    fn for_request(&self, method: &Method, path: &str) -> Duration {
        if is_media_upload(method, path) {
            self.media_upload
        } else if is_file_upload(method, path) {
            self.upload
        } else if calls_sefaz(method, path) {
            self.sefaz
        } else if is_part_upload(method, path) {
            self.part
        } else if confirms_code(method, path) {
            self.code_confirmation
        } else {
            self.default
        }
    }
}

pub fn is_upload(method: &Method, path: &str) -> bool {
    is_file_upload(method, path) || is_media_upload(method, path) || is_part_upload(method, path)
}

/// One part of a file (ADR 0029 D6), at most 1 MiB held in memory.
pub fn is_part_upload(method: &Method, path: &str) -> bool {
    method == Method::PUT
        && path
            .strip_prefix("/uploads/")
            .and_then(|rest| rest.split_once("/parts/"))
            .is_some_and(|(id, number)| {
                !id.is_empty() && !id.contains('/') && !number.is_empty() && !number.contains('/')
            })
}

pub fn is_file_upload(method: &Method, path: &str) -> bool {
    method == Method::POST
        && (path == "/invoices"
            || path == "/fiscal-profile/certificate"
            || is_payroll_upload(path)
            || is_statement_upload(path)
            || is_task_file(path)
            || is_quote_file(path))
}

/// A task's file is read whole from the staging area (ADR 0054 D5, up to 20 MB).
fn is_task_file(path: &str) -> bool {
    path.strip_prefix("/tasks/")
        .and_then(|rest| rest.strip_suffix("/files"))
        .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}

/// A quote's file, read whole from the staging area as a task's.
fn is_quote_file(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    matches!(
        segments.as_slice(),
        ["", "purchase-requests", id, "quotes", quote, "files"]
            if !id.is_empty() && !quote.is_empty()
    )
}

/// The bank statement's upload holds its OFX file in memory (ADR 0045 D5, up to 2 MB).
fn is_statement_upload(path: &str) -> bool {
    path.strip_prefix("/accounts/")
        .and_then(|rest| rest.split_once("/statements/"))
        .is_some_and(|(id, month)| {
            !id.is_empty() && !id.contains('/') && !month.is_empty() && !month.contains('/')
        })
}

/// Payroll's two uploads hold their multipart body in memory (ADR 0017 Amendment 12): the
/// import file (up to 6 MB) and the accountant's PDF of a run (up to 21 MB).
fn is_payroll_upload(path: &str) -> bool {
    path == "/payroll/imports"
        || path
            .strip_prefix("/payroll/runs/")
            .and_then(|rest| rest.strip_suffix("/documents"))
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}

pub fn is_media_upload(method: &Method, path: &str) -> bool {
    method == Method::POST && (is_document_upload(path) || is_attachment_upload(path))
}

/// The finance documents' uploads (ADR 0016): the first version, a replacement and the XML
/// preview, which also receives the file.
fn is_document_upload(path: &str) -> bool {
    path == "/documents"
        || path == "/documents/xml-preview"
        || path
            .strip_prefix("/documents/")
            .and_then(|rest| rest.strip_suffix("/replace"))
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}

fn is_attachment_upload(path: &str) -> bool {
    [
        "/observations/",
        "/contracts/",
        "/partner-contracts/",
        "/service-contracts/",
        "/invoice-imports/",
    ]
    .iter()
    .any(|prefix| {
        let suffix = if *prefix == "/invoice-imports/" {
            "/files"
        } else {
            "/attachments"
        };
        path.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
    })
}

pub(super) fn calls_sefaz(method: &Method, path: &str) -> bool {
    method == Method::POST
        && (path == "/invoices/issue"
            || is_invoice_action(path, "retry")
            || is_invoice_action(path, "cancel"))
}

/// A wrong code is refused after a wait of up to 30 seconds (ADR 0014, Amendment 1, A3).
pub(super) fn confirms_code(method: &Method, path: &str) -> bool {
    method == Method::POST
        && matches!(
            path,
            "/auth/sessions" | "/auth/contact-changes" | "/auth/company-purge-confirmations"
        )
}

fn is_invoice_action(path: &str, action: &str) -> bool {
    path.strip_prefix("/invoices/")
        .and_then(|rest| rest.strip_suffix(action))
        .and_then(|rest| rest.strip_suffix('/'))
        .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}

pub async fn limit(State(timeouts): State<Timeouts>, request: Request, next: Next) -> Response {
    let timeout = timeouts.for_request(request.method(), request.uri().path());
    let wait = BodyWait::default();
    let request = if is_upload(request.method(), request.uri().path()) {
        let mut request = request.map(|body| Body::from_stream(paced(body, wait.clone())));
        request.extensions_mut().insert(wait.clone());
        request
    } else {
        request
    };

    match tokio::time::timeout(timeout, next.run(request)).await {
        Ok(_) if wait.was_late() => timeout_response(),
        Ok(response) => response,
        Err(_) => timed_out(timeout),
    }
}

/// An upload's body, ended with an error when no byte comes for `BODY_WAIT`, or when the time
/// spent waiting for it passes `BODY_WAIT` plus what its bytes take at `BODY_BYTES_PER_SECOND`.
/// The time the handler takes between two reads doesn't count, but on a form part of it does: the
/// parser asks for the next bytes before it hands over the ones it has.
fn paced(body: Body, wait: BodyWait) -> impl Stream<Item = Result<Bytes, axum::Error>> {
    stream::try_unfold(body.into_data_stream(), move |mut chunks| {
        let wait = wait.clone();
        async move {
            let left = (BODY_WAIT + wait.earned())
                .saturating_sub(wait.waited())
                .min(BODY_WAIT);
            let reading = Reading {
                wait: &wait,
                since: Instant::now(),
            };
            let next = tokio::time::timeout(left, chunks.next()).await;
            drop(reading);
            match next {
                Ok(None) => Ok(None),
                Ok(Some(chunk)) => {
                    let chunk = chunk?;
                    wait.0
                        .received
                        .fetch_add(chunk.len() as u64, Ordering::Relaxed);
                    Ok(Some((chunk, chunks)))
                }
                Err(_) => {
                    wait.0.late.store(true, Ordering::Relaxed);
                    tracing::warn!(
                        received = wait.0.received.load(Ordering::Relaxed),
                        "the upload's body stopped or came too slowly"
                    );
                    Err(axum::Error::new(std::io::Error::from(
                        std::io::ErrorKind::TimedOut,
                    )))
                }
            }
        }
    })
}

pub(super) fn timed_out(timeout: Duration) -> Response {
    tracing::warn!(
        timeout_seconds = timeout.as_secs(),
        "the request took longer than its timeout"
    );
    timeout_response()
}

fn timeout_response() -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "timeout",
        "A requisição demorou demais. Tente novamente em instantes.",
    )
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::routing::{get, post};
    use futures_util::stream;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    const SHORT: Duration = Duration::from_millis(100);
    const SLOW: Duration = Duration::from_millis(300);

    fn short_timeouts() -> Timeouts {
        Timeouts {
            default: SHORT,
            upload: Duration::from_secs(5),
            media_upload: Duration::from_secs(5),
            sefaz: Duration::from_secs(5),
            part: Duration::from_secs(5),
            code_confirmation: Duration::from_secs(5),
        }
    }

    async fn slow() -> &'static str {
        tokio::time::sleep(SLOW).await;
        "ok"
    }

    async fn streamed() -> Body {
        Body::from_stream(stream::unfold(0, |sent| async move {
            if sent == 3 {
                return None;
            }
            tokio::time::sleep(SHORT).await;
            Some((Ok::<_, std::io::Error>(format!("part {sent};")), sent + 1))
        }))
    }

    fn router() -> Router {
        Router::new()
            .route("/fast", get(|| async { "ok" }))
            .route("/slow", get(slow))
            .route("/download", get(streamed))
            .route("/invoices", post(slow))
            .route("/invoices/issue", post(slow))
            .route("/invoices/{id}/cancel", post(slow))
            .layer(axum::middleware::from_fn_with_state(
                short_timeouts(),
                limit,
            ))
    }

    async fn send(method: Method, path: &str) -> axum::response::Response {
        router()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_request_within_its_timeout_answers_normally() {
        assert_eq!(send(Method::GET, "/fast").await.status(), StatusCode::OK);
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_past_its_timeout_answers_503_with_the_error_body() {
        let response = send(Method::GET, "/slow").await;

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({ "error": {
                "code": "timeout",
                "message": "A requisição demorou demais. Tente novamente em instantes."
            } })
        );
    }

    #[tokio::test]
    async fn a_streamed_body_is_not_cut_by_the_timeout() {
        let response = send(Method::GET, "/download").await;

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&bytes[..], b"part 0;part 1;part 2;");
    }

    #[tokio::test(start_paused = true)]
    async fn the_upload_and_the_sefaz_routes_have_longer_timeouts() {
        for path in [
            "/invoices",
            "/invoices/issue",
            "/invoices/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/cancel",
        ] {
            assert_eq!(
                send(Method::POST, path).await.status(),
                StatusCode::OK,
                "{path}"
            );
        }
    }

    #[test]
    fn only_the_routes_that_confirm_a_code_have_fifty_seconds() {
        for (method, path, limit) in [
            (Method::POST, "/auth/sessions", 50),
            (Method::POST, "/auth/contact-changes", 50),
            (Method::POST, "/auth/company-purge-confirmations", 50),
            (Method::GET, "/auth/sessions", 30),
            (Method::DELETE, "/auth/sessions", 30),
            (Method::POST, "/auth/codes", 30),
        ] {
            let timeout = Timeouts::new().for_request(&method, path);
            assert_eq!(timeout, seconds(limit), "{method} {path}");
        }
    }

    const PACE: usize = BODY_BYTES_PER_SECOND as usize;

    fn sent(chunks: usize, bytes: usize, every: Duration, then_stalls: bool) -> Body {
        Body::from_stream(stream::unfold(0, move |sent| async move {
            if sent == chunks {
                if then_stalls {
                    std::future::pending::<()>().await;
                }
                return None;
            }
            tokio::time::sleep(every).await;
            Some((Ok::<_, std::io::Error>(vec![0_u8; bytes]), sent + 1))
        }))
    }

    async fn whole(body: Body) -> StatusCode {
        match to_bytes(body, usize::MAX).await {
            Ok(_) => StatusCode::CREATED,
            Err(_) => StatusCode::BAD_REQUEST,
        }
    }

    async fn slow_reader(body: Body) -> StatusCode {
        let mut chunks = body.into_data_stream();
        while let Some(chunk) = chunks.next().await {
            if chunk.is_err() {
                return StatusCode::BAD_REQUEST;
            }
            tokio::time::sleep(Duration::from_secs(40)).await;
        }
        StatusCode::CREATED
    }

    fn uploads(timeouts: Timeouts) -> Router {
        Router::new()
            .route("/invoices", post(whole))
            .route("/payroll/imports", post(whole))
            .route("/invoice-imports/{id}/files", post(whole))
            .route("/fiscal-profile/certificate", post(slow_reader))
            .route("/partners", post(whole))
            .layer(axum::middleware::from_fn_with_state(
                crate::middleware::upload_limit::UploadLimit::new(),
                crate::middleware::upload_limit::limit,
            ))
            .layer(axum::middleware::from_fn_with_state(timeouts, limit))
    }

    async fn upload(router: &Router, path: &str, body: Body) -> (StatusCode, Duration) {
        let started = Instant::now();
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .body(body)
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        (response.status(), started.elapsed())
    }

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[tokio::test(start_paused = true)]
    async fn an_upload_that_stops_ends_after_thirty_seconds_with_the_timeout_error() {
        for path in [
            "/invoices",
            "/payroll/imports",
            "/invoice-imports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/files",
        ] {
            let router = uploads(Timeouts::new());
            let (status, took) = upload(&router, path, sent(5, 1 << 20, seconds(1), true)).await;

            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
            assert!(
                took >= seconds(35) && took < seconds(36),
                "{path}: {took:?}"
            );
        }
        let request = Request::builder()
            .method(Method::POST)
            .uri("/invoices")
            .body(sent(0, 0, seconds(1), true))
            .unwrap();
        let response = uploads(Timeouts::new()).oneshot(request).await.unwrap();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()["error"]["code"],
            "timeout"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_places_of_uploads_that_stopped_are_free_again() {
        let router = uploads(Timeouts::new());
        let stopped = (0..8).map(|_| {
            let router = router.clone();
            async move { upload(&router, "/invoices", sent(1, 10, seconds(1), true)).await }
        });
        let (ended, (busy, _)) = tokio::join!(futures_util::future::join_all(stopped), async {
            tokio::time::sleep(seconds(5)).await;
            upload(&router, "/invoices", Body::empty()).await
        });

        assert_eq!(busy, StatusCode::SERVICE_UNAVAILABLE);
        assert!(ended.iter().all(|(_, took)| *took < seconds(32)));
        let (status, _) = upload(&router, "/invoices", Body::from("file")).await;
        assert_eq!(status, StatusCode::CREATED);
    }

    #[tokio::test(start_paused = true)]
    async fn an_upload_below_the_minimum_pace_ends_early() {
        let router = uploads(Timeouts::new());
        let (status, took) = upload(
            &router,
            "/invoices",
            sent(300, PACE / 10, seconds(1), false),
        )
        .await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(took >= seconds(30) && took <= seconds(35), "{took:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn an_upload_at_the_minimum_pace_arrives_whole() {
        let router = uploads(Timeouts::new());
        for megabytes in [1_usize, 5] {
            let chunks = (megabytes << 20).div_ceil(PACE);
            let (status, took) =
                upload(&router, "/invoices", sent(chunks, PACE, seconds(1), false)).await;

            assert_eq!(status, StatusCode::CREATED, "{megabytes} MB");
            assert!(took >= seconds(chunks as u64), "{megabytes} MB: {took:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_upload_with_a_pause_under_thirty_seconds_arrives_whole() {
        let router = uploads(Timeouts::new());
        let (status, _) =
            upload(&router, "/invoices", sent(4, PACE * 30, seconds(29), false)).await;

        assert_eq!(status, StatusCode::CREATED);
    }

    #[tokio::test(start_paused = true)]
    async fn the_time_the_server_takes_between_two_reads_never_ends_an_upload() {
        let router = uploads(Timeouts::new());
        let (status, took) = upload(
            &router,
            "/fiscal-profile/certificate",
            sent(4, 100, seconds(1), false),
        )
        .await;

        assert_eq!(status, StatusCode::CREATED);
        assert!(took >= seconds(160), "{took:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_route_that_is_not_an_upload_keeps_only_its_own_timeout() {
        let router = uploads(Timeouts::with_default(seconds(100)));
        let (status, took) = upload(&router, "/partners", sent(2, 10, seconds(40), false)).await;

        assert_eq!(status, StatusCode::CREATED);
        assert!(took >= seconds(80), "{took:?}");
    }

    #[test]
    fn a_part_ends_before_the_sweep_cleans_what_ended_two_minutes_ago() {
        assert!(PART < Duration::from_secs(2 * 60));
    }

    #[test]
    fn a_part_gets_fifty_seconds_and_the_other_upload_routes_the_default() {
        let timeouts = Timeouts::new();
        let id = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

        assert_eq!(PART, Duration::from_secs(50));
        assert_eq!(
            timeouts.for_request(&Method::PUT, &format!("/uploads/{id}/parts/1")),
            PART
        );
        for (method, path) in [
            (Method::POST, "/uploads".to_string()),
            (Method::GET, format!("/uploads/{id}")),
            (Method::DELETE, format!("/uploads/{id}")),
            (Method::GET, format!("/uploads/{id}/parts/1")),
            (Method::PUT, format!("/uploads/{id}/parts/")),
            (Method::PUT, "/uploads//parts/1".to_string()),
        ] {
            assert_eq!(
                timeouts.for_request(&method, &path),
                DEFAULT,
                "{method} {path}"
            );
        }
    }

    #[test]
    fn photos_and_videos_get_ten_minutes_for_60_mb_over_a_weak_4g() {
        assert_eq!(MEDIA_UPLOAD, Duration::from_secs(600));
        assert!(MEDIA_UPLOAD.as_secs() > 60 * 1024 * 1024 * 8 / 2_000_000);
    }

    #[test]
    fn the_sefaz_routes_get_three_minutes_for_two_certificate_turns_and_one_sefaz_call() {
        assert_eq!(SEFAZ, Duration::from_secs(180));
        assert!(SEFAZ >= Duration::from_secs(2 * 30 + 90));
    }

    #[test]
    fn the_document_uploads_get_the_media_timeout_and_the_other_document_routes_the_default() {
        let timeouts = Timeouts::new();
        let id = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

        for path in [
            "/documents".to_string(),
            "/documents/xml-preview".to_string(),
            format!("/documents/{id}/replace"),
        ] {
            assert_eq!(
                timeouts.for_request(&Method::POST, &path),
                MEDIA_UPLOAD,
                "{path}"
            );
        }
        for (method, path) in [
            (Method::GET, "/documents".to_string()),
            (Method::GET, format!("/documents/{id}/file")),
            (Method::PATCH, format!("/documents/{id}")),
            (Method::POST, format!("/documents/{id}/links")),
            (Method::POST, "/documents//replace".to_string()),
            (Method::POST, format!("/documents/{id}/x/replace")),
        ] {
            assert_eq!(
                timeouts.for_request(&method, &path),
                DEFAULT,
                "{method} {path}"
            );
        }
    }

    #[test]
    fn each_route_gets_its_timeout() {
        let timeouts = Timeouts::new();
        let id = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

        for (method, path) in [
            (Method::POST, "/invoices".to_string()),
            (Method::POST, "/fiscal-profile/certificate".to_string()),
            (Method::POST, "/payroll/imports".to_string()),
            (Method::POST, format!("/payroll/runs/{id}/documents")),
            (Method::POST, "/payroll/runs/{id}/documents".to_string()),
            (Method::POST, format!("/tasks/{id}/files")),
            (
                Method::POST,
                format!("/purchase-requests/{id}/quotes/{id}/files"),
            ),
            (Method::POST, format!("/accounts/{id}/statements/2026-11")),
            (
                Method::POST,
                "/accounts/{id}/statements/{month}".to_string(),
            ),
        ] {
            assert_eq!(timeouts.for_request(&method, &path), UPLOAD, "{path}");
        }
        for path in [
            format!("/observations/{id}/attachments"),
            "/observations/{id}/attachments".to_string(),
            format!("/contracts/{id}/attachments"),
            "/contracts/{id}/attachments".to_string(),
            format!("/partner-contracts/{id}/attachments"),
            "/partner-contracts/{id}/attachments".to_string(),
            format!("/service-contracts/{id}/attachments"),
            "/service-contracts/{id}/attachments".to_string(),
            format!("/invoice-imports/{id}/files"),
            "/invoice-imports/{id}/files".to_string(),
        ] {
            assert_eq!(
                timeouts.for_request(&Method::POST, &path),
                MEDIA_UPLOAD,
                "{path}"
            );
        }
        for (method, path) in [
            (Method::POST, "/invoices/issue".to_string()),
            (Method::POST, format!("/invoices/{id}/retry")),
            (Method::POST, format!("/invoices/{id}/cancel")),
        ] {
            assert_eq!(timeouts.for_request(&method, &path), SEFAZ, "{path}");
        }
        for (method, path) in [
            (Method::GET, "/invoices".to_string()),
            (Method::GET, format!("/invoices/{id}")),
            (Method::PATCH, format!("/invoices/{id}")),
            (Method::POST, "/invoices//cancel".to_string()),
            (Method::POST, format!("/invoices/{id}/x/cancel")),
            (Method::POST, "/invoices/cancel".to_string()),
            (Method::GET, format!("/company-exports/{id}/download")),
            (Method::POST, "/partners".to_string()),
            (Method::GET, format!("/observations/{id}/attachments")),
            (Method::POST, "/observations//attachments".to_string()),
            (Method::POST, format!("/observations/{id}/x/attachments")),
            (Method::GET, format!("/contracts/{id}/attachments/{id}")),
            (Method::DELETE, format!("/contracts/{id}/attachments/{id}")),
            (Method::POST, "/contracts//attachments".to_string()),
            (Method::POST, format!("/contracts/{id}/close")),
            (
                Method::GET,
                format!("/service-contracts/{id}/attachments/{id}"),
            ),
            (
                Method::DELETE,
                format!("/service-contracts/{id}/attachments/{id}"),
            ),
            (Method::POST, "/service-contracts//attachments".to_string()),
            (
                Method::POST,
                format!("/service-contracts/{id}/x/attachments"),
            ),
            (Method::POST, format!("/service-contracts/{id}/tickets")),
            (Method::GET, format!("/invoice-imports/{id}/files")),
            (Method::POST, "/invoice-imports//files".to_string()),
            (Method::POST, format!("/invoice-imports/{id}/x/files")),
            (Method::POST, format!("/invoice-imports/{id}/confirm")),
            (Method::PATCH, format!("/invoice-imports/{id}/files/{id}")),
            (Method::GET, format!("/tasks/{id}/files")),
            (
                Method::GET,
                format!("/purchase-requests/{id}/quotes/{id}/files"),
            ),
            (Method::POST, format!("/purchase-requests/{id}/quotes")),
            (Method::DELETE, format!("/tasks/{id}/files/{id}")),
            (Method::GET, format!("/payroll/runs/{id}/documents")),
            (Method::DELETE, format!("/payroll/runs/{id}/documents/{id}")),
            (Method::POST, format!("/payroll/runs/{id}/documents/{id}")),
            (Method::POST, "/payroll/runs//documents".to_string()),
            (Method::POST, format!("/payroll/runs/{id}/x/documents")),
            (Method::GET, "/payroll/imports".to_string()),
            (Method::POST, format!("/payroll/imports/{id}/commit")),
            (Method::GET, format!("/payroll/documents/{id}/file")),
            (
                Method::PUT,
                format!("/accounts/{id}/statements/2026-11/balance"),
            ),
            (
                Method::POST,
                format!("/accounts/{id}/statements/2026-11/balance"),
            ),
            (Method::POST, "/accounts//statements/2026-11".to_string()),
            (Method::POST, format!("/accounts/{id}/statements/")),
            (
                Method::GET,
                format!("/accounts/{id}/reconciliations/2026-11"),
            ),
            (Method::POST, format!("/accounts/{id}/period-closes")),
        ] {
            assert_eq!(
                timeouts.for_request(&method, &path),
                DEFAULT,
                "{method} {path}"
            );
        }
    }

    struct Dropped(std::sync::Arc<std::sync::atomic::AtomicBool>);

    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    fn router_with(timeouts: Timeouts) -> Router {
        Router::new()
            .route("/slow", get(slow))
            .route("/invoices", post(slow))
            .route("/fiscal-profile/certificate", post(slow))
            .route("/invoices/issue", post(slow))
            .route("/invoices/{id}/retry", post(slow))
            .layer(axum::middleware::from_fn_with_state(timeouts, limit))
    }

    async fn status_of(router: &Router, method: Method, path: &str) -> StatusCode {
        router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn the_handler_is_dropped_when_the_timeout_passes() {
        let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let guard = dropped.clone();
        let router = Router::new()
            .route(
                "/hang",
                get(move || {
                    let guard = Dropped(guard.clone());
                    async move {
                        let _guard = guard;
                        std::future::pending::<()>().await;
                    }
                }),
            )
            .layer(axum::middleware::from_fn_with_state(
                short_timeouts(),
                limit,
            ));

        let response = router
            .oneshot(Request::get("/hang").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn the_upload_routes_are_cut_at_their_own_limit() {
        let router = router_with(Timeouts {
            default: SHORT,
            upload: Duration::from_millis(200),
            media_upload: Duration::from_secs(5),
            sefaz: Duration::from_secs(5),
            part: Duration::from_secs(5),
            code_confirmation: Duration::from_secs(5),
        });

        for path in ["/invoices", "/fiscal-profile/certificate"] {
            let started = tokio::time::Instant::now();
            assert_eq!(
                status_of(&router, Method::POST, path).await,
                StatusCode::SERVICE_UNAVAILABLE,
                "{path}"
            );
            assert_eq!(started.elapsed(), Duration::from_millis(200), "{path}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_sefaz_routes_are_cut_at_their_own_limit() {
        let router = router_with(Timeouts {
            default: SHORT,
            upload: Duration::from_secs(5),
            media_upload: Duration::from_secs(5),
            sefaz: Duration::from_millis(200),
            part: Duration::from_secs(5),
            code_confirmation: Duration::from_secs(5),
        });
        let id = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

        for path in [
            "/invoices/issue".to_string(),
            format!("/invoices/{id}/retry"),
        ] {
            let started = tokio::time::Instant::now();
            assert_eq!(
                status_of(&router, Method::POST, &path).await,
                StatusCode::SERVICE_UNAVAILABLE,
                "{path}"
            );
            assert_eq!(started.elapsed(), Duration::from_millis(200), "{path}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_get_on_an_upload_route_keeps_the_default_limit() {
        let router = Router::new()
            .route("/invoices", get(slow).post(slow))
            .layer(axum::middleware::from_fn_with_state(
                Timeouts {
                    default: SHORT,
                    upload: Duration::from_secs(5),
                    media_upload: Duration::from_secs(5),
                    sefaz: Duration::from_secs(5),
                    part: Duration::from_secs(5),
                    code_confirmation: Duration::from_secs(5),
                },
                limit,
            ));

        assert_eq!(
            status_of(&router, Method::GET, "/invoices").await,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            status_of(&router, Method::POST, "/invoices").await,
            StatusCode::OK
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_503_carries_the_security_headers_of_the_outer_layer() {
        let router = router_with(short_timeouts()).layer(axum::middleware::from_fn_with_state(
            crate::middleware::response_headers::ResponseHeaders::new(
                crate::config::Environment::Production,
            ),
            crate::middleware::response_headers::set,
        ));

        let response = router
            .oneshot(Request::get("/slow").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(
            response.headers()["strict-transport-security"],
            "max-age=63072000; includeSubDomains"
        );
        assert_eq!(response.headers()["content-type"], "application/json");
    }

    mod over_the_wire {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::{TcpListener, TcpStream};

        use super::*;

        async fn serve_router(router: Router) -> std::net::SocketAddr {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            tokio::spawn(crate::server::serve(
                listener,
                router,
                Duration::from_secs(30),
                crate::server::SHUTDOWN_DEADLINE,
                std::future::pending::<()>(),
            ));
            address
        }

        async fn read_until_closed(stream: &mut TcpStream) -> String {
            let mut answer = Vec::new();
            let closed =
                tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut answer))
                    .await;
            assert!(matches!(closed, Ok(Ok(_))), "the connection stayed open");
            String::from_utf8_lossy(&answer).into_owned()
        }

        #[tokio::test]
        async fn a_client_that_stops_sending_the_body_gets_503_and_is_disconnected() {
            let router = Router::new()
                .route(
                    "/upload",
                    post(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .layer(axum::middleware::from_fn_with_state(
                    short_timeouts(),
                    limit,
                ));
            let address = serve_router(router).await;
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream
                .write_all(
                    b"POST /upload HTTP/1.1\r\nHost: api\r\nContent-Length: 100000\r\n\r\nabc",
                )
                .await
                .unwrap();

            let answer = read_until_closed(&mut stream).await;

            assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
            assert!(answer.contains("\"code\":\"timeout\""), "{answer}");
        }

        #[tokio::test]
        async fn a_body_that_keeps_trickling_is_cut_at_the_limit_not_waited_for() {
            let router = Router::new()
                .route(
                    "/upload",
                    post(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .layer(axum::middleware::from_fn_with_state(
                    short_timeouts(),
                    limit,
                ));
            let address = serve_router(router).await;
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream
                .write_all(b"POST /upload HTTP/1.1\r\nHost: api\r\nContent-Length: 100000\r\n\r\n")
                .await
                .unwrap();
            let (mut reader, mut writer) = stream.into_split();
            let trickle = tokio::spawn(async move {
                for _ in 0..400 {
                    if writer.write_all(b"x").await.is_err() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(40)).await;
                }
            });
            let started = std::time::Instant::now();

            let mut answer = Vec::new();
            let closed =
                tokio::time::timeout(Duration::from_secs(20), reader.read_to_end(&mut answer))
                    .await;

            assert!(matches!(closed, Ok(Ok(_))), "the connection stayed open");
            assert!(String::from_utf8_lossy(&answer).starts_with("HTTP/1.1 503"));
            assert!(started.elapsed() < Duration::from_secs(10));
            trickle.abort();
        }

        #[tokio::test]
        async fn a_streamed_download_longer_than_the_limit_reaches_the_client_whole() {
            let address = serve_router(router()).await;
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream
                .write_all(b"GET /download HTTP/1.1\r\nHost: api\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();

            let answer = read_until_closed(&mut stream).await;

            assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
            assert!(answer.contains("part 0;"), "{answer}");
            assert!(answer.contains("part 2;"), "{answer}");
        }
    }
}
