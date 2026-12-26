use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::body::Body;
use axum::extract::{MatchedPath, Request, State};
use axum::http::header::CONTENT_LENGTH;
use axum::http::{Method, StatusCode};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::Response;
use futures_util::StreamExt;
use shared_kernel::http::error_response;
use shared_kernel::{Caller, CallerKind};
use uuid::Uuid;

use super::user_rate_limit::NoRender;

pub const DEFINITION_BODY_LIMIT: usize = 512 * 1024;
pub const ISSUE_BODY_LIMIT: usize = 256 * 1024;

pub const DOCUMENT_PREVIEW_PATH: &str = "/printable-forms/templates/document-preview";
const CONVERT_PATH: &str = "/printable-forms/templates/convert-definition";
const DRAFT_PATH: &str = "/printable-forms/templates/{id}/draft";
const EDIT_PREVIEW_PATH: &str = "/printable-forms/templates/{id}/draft/edit-preview";
const PUBLISH_PATH: &str = "/printable-forms/templates/{id}/publish";
const ISSUE_PREVIEW_PATH: &str = "/printable-forms/templates/{id}/issue-preview";
const ISSUE_PATH: &str = "/printable-forms/issued";

const RENDER_BUSY_MESSAGE: &str = "O sistema está ocupado. Tente de novo em instantes.";

pub fn guarded(router: Router) -> Router {
    router
        .route_layer(from_fn(mark_no_render))
        .route_layer(from_fn_with_state(
            PreviewGate::default(),
            one_preview_per_user,
        ))
        .route_layer(from_fn(limit_body))
}

fn matched(request: &Request) -> Option<&str> {
    request
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
}

fn body_limit(method: &Method, path: &str) -> Option<usize> {
    match (method, path) {
        (&Method::PUT | &Method::PATCH, DRAFT_PATH)
        | (&Method::POST, EDIT_PREVIEW_PATH)
        | (&Method::POST, PUBLISH_PATH)
        | (&Method::POST, DOCUMENT_PREVIEW_PATH)
        | (&Method::POST, CONVERT_PATH) => Some(DEFINITION_BODY_LIMIT),
        (&Method::POST, ISSUE_PREVIEW_PATH) | (&Method::POST, ISSUE_PATH) => Some(ISSUE_BODY_LIMIT),
        _ => None,
    }
}

fn is_preview(method: &Method, path: &str) -> bool {
    method == Method::POST && matches!(path, DOCUMENT_PREVIEW_PATH | ISSUE_PREVIEW_PATH)
}

fn without_render(mut response: Response) -> Response {
    response.extensions_mut().insert(NoRender);
    response
}

fn too_large() -> Response {
    without_render(error_response(
        StatusCode::PAYLOAD_TOO_LARGE,
        "payload_too_large",
        "O pedido é grande demais.",
    ))
}

fn bad_request() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "bad_request",
        "Requisição inválida.",
    )
}

fn render_busy() -> Response {
    without_render(error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "render_busy",
        RENDER_BUSY_MESSAGE,
    ))
}

async fn mark_no_render(request: Request, next: Next) -> Response {
    let issue = request.method() == Method::POST && matched(&request) == Some(ISSUE_PATH);
    let (response, rendered) = ::printable_forms::track_renders(next.run(request)).await;
    let refused = issue
        || matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::SERVICE_UNAVAILABLE
        );
    if refused && !rendered {
        without_render(response)
    } else {
        response
    }
}

enum Read {
    Whole(Vec<u8>),
    TooLarge,
    Failed,
}

async fn read_within(body: Body, limit: usize) -> Read {
    let mut stream = body.into_data_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else {
            return Read::Failed;
        };
        if bytes.len() + chunk.len() > limit {
            return Read::TooLarge;
        }
        bytes.extend_from_slice(&chunk);
    }
    Read::Whole(bytes)
}

async fn limit_body(request: Request, next: Next) -> Response {
    let Some(limit) = matched(&request).and_then(|path| body_limit(request.method(), path)) else {
        return next.run(request).await;
    };
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared.is_some_and(|length| length > limit as u64) {
        return too_large();
    }
    let (parts, body) = request.into_parts();
    match read_within(body, limit).await {
        Read::Whole(bytes) => {
            next.run(Request::from_parts(parts, Body::from(bytes)))
                .await
        }
        Read::TooLarge => too_large(),
        Read::Failed => bad_request(),
    }
}

#[derive(Clone, Default)]
pub struct PreviewGate {
    running: Arc<Mutex<HashSet<Uuid>>>,
}

struct Running {
    user_id: Uuid,
    running: Arc<Mutex<HashSet<Uuid>>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.user_id);
    }
}

impl PreviewGate {
    fn start(&self, user_id: Uuid) -> Option<Running> {
        let started = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(user_id);
        started.then(|| Running {
            user_id,
            running: self.running.clone(),
        })
    }
}

async fn one_preview_per_user(
    State(gate): State<PreviewGate>,
    request: Request,
    next: Next,
) -> Response {
    let preview = matched(&request).is_some_and(|path| is_preview(request.method(), path));
    let user_id = match request.extensions().get::<Caller>().map(Caller::kind) {
        Some(CallerKind::User(id)) => Some(*id),
        _ => None,
    };
    let Some(user_id) = user_id.filter(|_| preview) else {
        return next.run(request).await;
    };
    let Some(_running) = gate.start(user_id) else {
        return render_busy();
    };
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::body::to_bytes;
    use axum::routing::{get, post, put};
    use serde_json::Value;
    use tokio::sync::Notify;
    use tower::ServiceExt;

    use super::*;

    fn router(release: Arc<Notify>) -> Router {
        let held = release.clone();
        guarded(
            Router::new()
                .route(
                    DOCUMENT_PREVIEW_PATH,
                    post(move |body: axum::body::Bytes| {
                        let held = held.clone();
                        async move {
                            if body.as_ref() == b"hold" {
                                held.notified().await;
                            }
                            body.len().to_string()
                        }
                    }),
                )
                .route(
                    CONVERT_PATH,
                    post(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .route(
                    ISSUE_PREVIEW_PATH,
                    post(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .route(
                    DRAFT_PATH,
                    put(|body: axum::body::Bytes| async move { body.len().to_string() })
                        .patch(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .route(
                    EDIT_PREVIEW_PATH,
                    post(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .route(
                    PUBLISH_PATH,
                    post(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .route(
                    ISSUE_PATH,
                    post(|body: axum::body::Bytes| async move { body.len().to_string() })
                        .get(|| async { "list" }),
                )
                .route(
                    "/printable-forms/templates/{id}",
                    get(|| async { "template" }),
                ),
        )
    }

    fn request(method: Method, path: &str, body: Vec<u8>, user: Option<Uuid>) -> Request {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::from(body))
            .unwrap();
        if let Some(user) = user {
            request
                .extensions_mut()
                .insert(Caller::new(None, CallerKind::User(user)));
        }
        request
    }

    async fn code_of(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice::<Value>(&bytes).unwrap()["error"]["code"].clone()
    }

    const ID: &str = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

    fn limited_routes() -> Vec<(Method, String, usize)> {
        vec![
            (
                Method::PUT,
                format!("/printable-forms/templates/{ID}/draft"),
                DEFINITION_BODY_LIMIT,
            ),
            (
                Method::PATCH,
                format!("/printable-forms/templates/{ID}/draft"),
                DEFINITION_BODY_LIMIT,
            ),
            (
                Method::POST,
                format!("/printable-forms/templates/{ID}/draft/edit-preview"),
                DEFINITION_BODY_LIMIT,
            ),
            (
                Method::POST,
                format!("/printable-forms/templates/{ID}/publish"),
                DEFINITION_BODY_LIMIT,
            ),
            (
                Method::POST,
                DOCUMENT_PREVIEW_PATH.to_string(),
                DEFINITION_BODY_LIMIT,
            ),
            (
                Method::POST,
                CONVERT_PATH.to_string(),
                DEFINITION_BODY_LIMIT,
            ),
            (
                Method::POST,
                format!("/printable-forms/templates/{ID}/issue-preview"),
                ISSUE_BODY_LIMIT,
            ),
            (Method::POST, ISSUE_PATH.to_string(), ISSUE_BODY_LIMIT),
        ]
    }

    #[test]
    fn the_definition_routes_take_512_kb_and_the_issue_routes_256_kb() {
        assert_eq!(DEFINITION_BODY_LIMIT, 524_288);
        assert_eq!(ISSUE_BODY_LIMIT, 262_144);
    }

    #[tokio::test]
    async fn a_body_at_the_route_limit_passes() {
        let router = router(Arc::new(Notify::new()));

        for (method, path, limit) in limited_routes() {
            let response = router
                .clone()
                .oneshot(request(method.clone(), &path, vec![b' '; limit], None))
                .await
                .unwrap();

            assert_eq!(response.status(), StatusCode::OK, "{method} {path}");
        }
    }

    #[tokio::test]
    async fn a_body_over_the_route_limit_is_payload_too_large() {
        let router = router(Arc::new(Notify::new()));

        for (method, path, limit) in limited_routes() {
            let response = router
                .clone()
                .oneshot(request(method.clone(), &path, vec![b' '; limit + 1], None))
                .await
                .unwrap();

            assert_eq!(
                response.status(),
                StatusCode::PAYLOAD_TOO_LARGE,
                "{method} {path}"
            );
            assert!(response.extensions().get::<NoRender>().is_some());
            assert_eq!(code_of(response).await, "payload_too_large");
        }
    }

    #[tokio::test]
    async fn a_declared_length_over_the_limit_is_refused_before_the_body_is_read() {
        let router = router(Arc::new(Notify::new()));
        let mut refused = request(Method::POST, ISSUE_PATH, Vec::new(), None);
        refused.headers_mut().insert(
            CONTENT_LENGTH,
            (ISSUE_BODY_LIMIT + 1).to_string().parse().unwrap(),
        );

        let response = router.oneshot(refused).await.unwrap();

        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn the_other_routes_keep_the_default_limit() {
        let router = router(Arc::new(Notify::new()));

        let response = router
            .oneshot(request(
                Method::GET,
                &format!("/printable-forms/templates/{ID}"),
                Vec::new(),
                None,
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_second_preview_of_the_same_user_while_the_first_runs_is_render_busy_at_once() {
        let release = Arc::new(Notify::new());
        let router = router(release.clone());
        let user = Uuid::now_v7();
        let first = tokio::spawn(router.clone().oneshot(request(
            Method::POST,
            DOCUMENT_PREVIEW_PATH,
            b"hold".to_vec(),
            Some(user),
        )));
        tokio::time::sleep(Duration::from_millis(50)).await;

        let second = router
            .clone()
            .oneshot(request(
                Method::POST,
                &format!("/printable-forms/templates/{ID}/issue-preview"),
                b"{}".to_vec(),
                Some(user),
            ))
            .await
            .unwrap();
        let other_user = router
            .clone()
            .oneshot(request(
                Method::POST,
                &format!("/printable-forms/templates/{ID}/issue-preview"),
                b"{}".to_vec(),
                Some(Uuid::now_v7()),
            ))
            .await
            .unwrap();
        release.notify_one();
        let first = first.await.unwrap().unwrap();
        let after = router
            .oneshot(request(
                Method::POST,
                DOCUMENT_PREVIEW_PATH,
                b"{}".to_vec(),
                Some(user),
            ))
            .await
            .unwrap();

        assert_eq!(second.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(second.extensions().get::<NoRender>().is_some());
        assert_eq!(code_of(second).await, "render_busy");
        assert_eq!(other_user.status(), StatusCode::OK);
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(after.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn publish_and_issue_are_not_previews() {
        let release = Arc::new(Notify::new());
        let router = router(release.clone());
        let user = Uuid::now_v7();
        let first = tokio::spawn(router.clone().oneshot(request(
            Method::POST,
            DOCUMENT_PREVIEW_PATH,
            b"hold".to_vec(),
            Some(user),
        )));
        tokio::time::sleep(Duration::from_millis(50)).await;

        let publish = router
            .clone()
            .oneshot(request(
                Method::POST,
                &format!("/printable-forms/templates/{ID}/publish"),
                b"{}".to_vec(),
                Some(user),
            ))
            .await
            .unwrap();
        let issue = router
            .clone()
            .oneshot(request(
                Method::POST,
                ISSUE_PATH,
                b"{}".to_vec(),
                Some(user),
            ))
            .await
            .unwrap();
        release.notify_one();
        first.await.unwrap().unwrap();

        assert_eq!(publish.status(), StatusCode::OK);
        assert_eq!(issue.status(), StatusCode::OK);
    }
}
