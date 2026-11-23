use std::path::PathBuf;

use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa_scalar::{Scalar, Servable};

const COMPANY_HEADER: &str = "X-Company-Id";
const ROUTES_WITHOUT_COMPANY: [&str; 8] = [
    "/users",
    "/me",
    "/me/purge",
    "/me/purge/cancel",
    "/me/contact-changes",
    "/companies",
    "/companies/{id}/purge",
    "/companies/{id}/purge/cancel",
];
const PREFIXES_WITHOUT_COMPANY: [&str; 2] = ["/auth/", "/company-exports"];
const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

#[derive(OpenApi)]
#[openapi(info(title = "SCVC API", version = env!("CARGO_PKG_VERSION")))]
struct BaseDoc;

pub fn spec(modules: Vec<utoipa::openapi::OpenApi>) -> Value {
    let mut base = BaseDoc::openapi();
    for module in modules {
        base.merge(module);
    }
    let components = base.components.get_or_insert_with(Default::default);
    components.add_security_scheme(
        "session",
        SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("session"))),
    );
    components.add_security_scheme(
        "integration_key",
        SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
    );

    let mut value = serde_json::to_value(&base).unwrap_or_default();
    add_company_header(&mut value);
    value
}

pub fn docs_router(spec: Value) -> Router {
    let json = spec.clone();
    Router::new()
        .route("/openapi.json", get(move || async move { Json(json) }))
        .merge(Scalar::with_url("/docs", spec))
}

pub fn spec_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../openapi.json")
}

fn add_company_header(spec: &mut Value) {
    let Some(paths) = spec.get_mut("paths").and_then(Value::as_object_mut) else {
        return;
    };
    for (path, item) in paths.iter_mut() {
        if !needs_company(path) {
            continue;
        }
        for method in METHODS {
            let Some(operation) = item.get_mut(method) else {
                continue;
            };
            let authenticated = operation
                .get("security")
                .and_then(Value::as_array)
                .is_some_and(|requirements| !requirements.is_empty());
            if !authenticated {
                continue;
            }
            let parameters = operation
                .as_object_mut()
                .map(|operation| operation.entry("parameters").or_insert_with(|| json!([])));
            if let Some(Value::Array(parameters)) = parameters {
                parameters.push(json!({
                    "name": COMPANY_HEADER,
                    "in": "header",
                    "description": "The active company. Required with the session cookie; ignored with an integration key, which already belongs to a company.",
                    "required": false,
                    "schema": { "type": "string", "format": "uuid" }
                }));
            }
        }
    }
}

fn needs_company(path: &str) -> bool {
    !ROUTES_WITHOUT_COMPANY.contains(&path)
        && !PREFIXES_WITHOUT_COMPANY
            .iter()
            .any(|prefix| path.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[utoipa::path(get, path = "/partners", security(("session" = []), ("integration_key" = [])), responses((status = 200)))]
    #[allow(dead_code)]
    fn list_partners() {}

    #[utoipa::path(get, path = "/me", security(("session" = [])), responses((status = 200)))]
    #[allow(dead_code)]
    fn me() {}

    #[utoipa::path(get, path = "/me/membership", security(("session" = [])), responses((status = 200)))]
    #[allow(dead_code)]
    fn own_membership() {}

    #[utoipa::path(post, path = "/titles/{id}/purge", security(("session" = [])), responses((status = 200)))]
    #[allow(dead_code)]
    fn purge_title() {}

    #[utoipa::path(get, path = "/auth/sessions", security(("session" = [])), responses((status = 200)))]
    #[allow(dead_code)]
    fn sessions() {}

    #[utoipa::path(post, path = "/me/purge", security(("session" = [])), responses((status = 202)))]
    #[allow(dead_code)]
    fn purge_me() {}

    #[utoipa::path(post, path = "/users", responses((status = 201)))]
    #[allow(dead_code)]
    fn sign_up() {}

    #[derive(OpenApi)]
    #[openapi(paths(
        list_partners,
        me,
        own_membership,
        purge_title,
        sessions,
        purge_me,
        sign_up
    ))]
    struct ModuleDoc;

    #[tokio::test]
    async fn docs_router_serves_the_spec_and_the_reference_ui() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;

        let router = docs_router(spec(vec![]));
        let json = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/openapi.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let ui = router
            .oneshot(Request::builder().uri("/docs").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(json.status(), StatusCode::OK);
        assert_eq!(ui.status(), StatusCode::OK);
    }

    #[test]
    fn declares_both_security_schemes() {
        let spec = spec(vec![]);

        assert_eq!(
            spec["components"]["securitySchemes"]["session"]["in"],
            "cookie"
        );
        assert_eq!(
            spec["components"]["securitySchemes"]["session"]["name"],
            "session"
        );
        assert_eq!(
            spec["components"]["securitySchemes"]["integration_key"]["scheme"],
            "bearer"
        );
    }

    #[test]
    fn merges_module_paths() {
        let spec = spec(vec![ModuleDoc::openapi()]);

        assert!(spec["paths"]["/partners"]["get"].is_object());
        assert!(spec["paths"]["/me"]["get"].is_object());
    }

    #[test]
    fn adds_the_company_header_only_to_company_routes() {
        let spec = spec(vec![ModuleDoc::openapi()]);

        for (path, method) in [
            ("/partners", "get"),
            ("/me/membership", "get"),
            ("/titles/{id}/purge", "post"),
        ] {
            assert_eq!(
                spec["paths"][path][method]["parameters"][0]["name"], "X-Company-Id",
                "{path}"
            );
        }
        for (path, method) in [
            ("/me", "get"),
            ("/me/purge", "post"),
            ("/auth/sessions", "get"),
            ("/users", "post"),
        ] {
            assert!(
                spec["paths"][path][method].get("parameters").is_none(),
                "{path}"
            );
        }
    }
}
