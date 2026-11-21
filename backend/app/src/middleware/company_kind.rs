use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use shared_kernel::value_objects::CompanyKind;

use super::ActiveCompanyKind;

pub fn restrict_to_kinds(router: Router, kinds: &'static [CompanyKind]) -> Router {
    router
        .method_not_allowed_fallback(|| async { super::method_not_allowed() })
        .layer(from_fn_with_state(kinds, check))
}

async fn check(
    State(kinds): State<&'static [CompanyKind]>,
    request: Request,
    next: Next,
) -> Response {
    if let Some(ActiveCompanyKind(kind)) = request.extensions().get::<ActiveCompanyKind>()
        && !kinds.contains(kind)
    {
        return super::not_found();
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    async fn status(active: Option<CompanyKind>) -> StatusCode {
        let mut app = restrict_to_kinds(
            Router::new().route("/scales", get(|| async { "ok" })),
            &[CompanyKind::GrainMerchant],
        );
        if let Some(kind) = active {
            app = app.layer(axum::Extension(ActiveCompanyKind(kind)));
        }
        app.oneshot(
            axum::http::Request::builder()
                .uri("/scales")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
    }

    #[tokio::test]
    async fn serves_a_company_of_a_listed_kind() {
        assert_eq!(
            status(Some(CompanyKind::GrainMerchant)).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn answers_404_to_a_company_of_another_kind() {
        assert_eq!(status(Some(CompanyKind::Farm)).await, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn serves_requests_without_an_active_company() {
        assert_eq!(status(None).await, StatusCode::OK);
    }
}
