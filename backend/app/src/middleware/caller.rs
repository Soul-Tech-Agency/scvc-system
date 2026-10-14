use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::{Caller, CallerKind};

use crate::middleware::request_id::RequestId;

pub async fn identify(mut request: Request, next: Next) -> Response {
    let request_id = request.extensions().get::<RequestId>().map(|id| id.0);
    let caller = Caller::new(request_id, CallerKind::Anonymous);
    request.extensions_mut().insert(caller.clone());

    let mut response = next.run(request).await;
    response.extensions_mut().insert(caller);
    response
}
