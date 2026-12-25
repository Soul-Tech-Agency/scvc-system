use axum::http::header::{AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderName, HeaderValue, Method};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::middleware::request_id;

pub fn layer(allowed_origins: &[HeaderValue]) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_origins.iter().cloned()))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            CONTENT_TYPE,
            AUTHORIZATION,
            HeaderName::from_static("x-company-id"),
            // Sent by the document uploads and the invoice-import file uploads to retry safely.
            HeaderName::from_static("idempotency-key"),
            HeaderName::from_static("part-sha256"),
        ])
        .expose_headers([
            HeaderName::from_static(request_id::HEADER),
            CONTENT_DISPOSITION,
        ])
}
