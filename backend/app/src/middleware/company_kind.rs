use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::CompanyKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveCompanyKind(pub CompanyKind);

pub fn serving(router: Router, kinds: &'static [CompanyKind]) -> Router {
    router.route_layer(from_fn_with_state(kinds, check))
}

async fn check(
    State(kinds): State<&'static [CompanyKind]>,
    request: Request,
    next: Next,
) -> Response {
    match request.extensions().get::<ActiveCompanyKind>() {
        Some(ActiveCompanyKind(kind)) if !kinds.contains(kind) => {
            let mut response = UseCaseError::NotFound("route").into_response();
            response
                .extensions_mut()
                .insert(super::user_rate_limit::NoRender);
            response
        }
        _ => next.run(request).await,
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    fn router() -> Router {
        serving(
            Router::new().route("/scales", get(|| async { "ok" })),
            &[CompanyKind::GrainMerchant],
        )
    }

    async fn status(kind: Option<CompanyKind>) -> StatusCode {
        let mut request = Request::get("/scales").body(Body::empty()).unwrap();
        if let Some(kind) = kind {
            request.extensions_mut().insert(ActiveCompanyKind(kind));
        }
        router().oneshot(request).await.unwrap().status()
    }

    #[tokio::test]
    async fn a_company_of_a_kind_the_module_serves_passes() {
        assert_eq!(
            status(Some(CompanyKind::GrainMerchant)).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn a_company_of_another_kind_gets_not_found() {
        assert_eq!(status(Some(CompanyKind::Farm)).await, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_not_found_of_another_kind_is_marked_as_no_render() {
        let mut request = Request::get("/scales").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(ActiveCompanyKind(CompanyKind::Farm));

        let response = router().oneshot(request).await.unwrap();

        assert!(
            response
                .extensions()
                .get::<super::super::user_rate_limit::NoRender>()
                .is_some()
        );
    }

    #[tokio::test]
    async fn a_request_without_an_active_company_passes() {
        assert_eq!(status(None).await, StatusCode::OK);
    }
}
