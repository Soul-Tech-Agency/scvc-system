use std::any::Any;

use axum::http::StatusCode;
use axum::response::Response;
use shared_kernel::http::error_response;
use tower_http::catch_panic::CatchPanicLayer;

pub type Answer = fn(Box<dyn Any + Send + 'static>) -> Response;

/// Turns a panic while serving a request into the standard internal error, so it leaves through
/// CORS (and the request id and security headers) instead of dropping the connection, which the
/// proxy reports as a 502 the browser cannot read.
pub fn layer() -> CatchPanicLayer<Answer> {
    CatchPanicLayer::custom(answer as Answer)
}

/// The response never carries anything of the panic. The server log does carry its message (the
/// default panic hook still prints `file:line` to stderr), because that is what diagnoses the
/// failure; it is logged inside the `request` span, which adds the request id, the method and the
/// route template, never the query string, the body or the headers (ADR: prancheta-catch-panic-order).
fn answer(payload: Box<dyn Any + Send + 'static>) -> Response {
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown panic");
    tracing::error!(panic = %message, "the request panicked");
    error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "Erro interno. Tente novamente.",
    )
}
